//! Read-only, clock-free observer. Leave every candidate in the original iterator.
use super::{Bucket, Cut, MERGE_WINDOW, Profile, RUN, Vec3};
use std::{cell::RefCell, io::Write, path::Path, sync::Mutex};

macro_rules! fields {
    ($($field:ident),*) => {
        #[derive(Default, Clone, Copy)]
        pub(crate) struct Row { $(pub(crate) $field: u64),* }
        impl Row {
            fn add(&mut self, other: Self) { $(self.$field += other.$field;)* }
            fn columns() -> String { [$(stringify!($field)),*].join(",") }
            fn csv(self) -> String { [$(self.$field),*].map(|n| n.to_string()).join(",") }
        }
    }
}

fields!(
    scopes, claims, pushes, extensions, id_writes, seal8, seal64,
    levels, level_hits, tile_gathers, overflow, fallback, unsafe_point, cached_ids,
    slopes, bends, slope_distances, bend_distances,
    buckets, blocks, passed, tail, visits, skids, reach_tests, rejected, cached_rejected,
    dense_buckets, dense_visits, groups, grouped_ids, grouped_skids, avoid,
    point_ids, point_skip, tile_ids, tile_skip, slope_ids, slope_skip, bend_ids, bend_skip,
    flood_ids
);

thread_local! {
    static ROW: RefCell<Row> = RefCell::default();
}

pub(crate) fn add(f: impl FnOnce(&mut Row)) {
    ROW.with_borrow_mut(f)
}

// One output row per category, including the serial part delegated to the pool
// by Flight::advance_to. A pool thread can also run a worker loop inline.
#[derive(Default)]
struct Totals {
    serial: Row,
    workers: Row,
    last: Row,
}

static TOTALS: Mutex<Option<Totals>> = Mutex::new(None);

pub(crate) fn flush() {
    let row = ROW.take();
    if let Some(t) = TOTALS.lock().unwrap().as_mut() {
        t.serial.add(row);
    }
}

pub(crate) fn worker(last: &Mutex<Row>, f: impl FnOnce()) {
    let previous = ROW.take();
    f();
    let row = ROW.replace(previous);
    if row.claims > 0 {
        *last.lock().unwrap() = row;
        if let Some(t) = TOTALS.lock().unwrap().as_mut() {
            t.workers.add(row);
        }
    }
}

pub(crate) fn joined(last: Mutex<Row>) {
    add(|r| r.scopes += 1);
    if let Some(t) = TOTALS.lock().unwrap().as_mut() {
        t.last.add(last.into_inner().unwrap());
    }
}

pub(crate) fn begin() {
    ROW.take();
    assert!(TOTALS.lock().unwrap().replace(Totals::default()).is_none());
}

pub(crate) fn end(folder: &Path, tick: usize, call: usize) {
    flush();
    let t = TOTALS.lock().unwrap().take().unwrap();
    let file = folder.join("queries.csv");
    let mut out = std::fs::OpenOptions::new().append(true).create(true).open(file).unwrap();
    if out.metadata().unwrap().len() == 0 {
        writeln!(out, "tick,call,lane,{}", Row::columns()).unwrap();
    }
    for (key, row) in [("serial", t.serial), ("workers", t.workers), ("last", t.last)] {
        writeln!(out, "{tick},{call},{key},{}", row.csv()).unwrap();
    }
}

#[derive(Clone, Copy)]
pub(super) enum Kind {
    Point,
    Tile,
    Slope,
    Bend,
    Flood,
}

// Clamp both query and stroke monotonically into 16 bins covering the 64 m
// cell on each axis. Keep exterior points in the two edge bins. Troughs
// never occupy coarser grids. Work with signed global bins before clamping.
fn bins(key: [i32; 3], lo: Vec3, hi: Vec3) -> [[usize; 2]; 3] {
    let a = [lo.x, lo.y, lo.z];
    let b = [hi.x, hi.y, hi.z];
    std::array::from_fn(|i| {
        let index = |x: f64| ((x * 0.25).floor() - f64::from(key[i]) * 16.).clamp(0., 15.) as usize;
        [index(a[i].next_down()), index(b[i].next_up())]
    })
}

fn stroke(key: [i32; 3], cut: Cut, end: Vec3) -> [[usize; 2]; 3] {
    let p = cut.center;
    let r = cut.radius + 0.101;
    let lo = Vec3::new(p.x.min(end.x) - r, p.y.min(end.y) - r, p.z.min(end.z) - r);
    let hi = Vec3::new(p.x.max(end.x) + r, p.y.max(end.y) + r, p.z.max(end.z) + r);
    bins(key, lo, hi)
}

pub(super) fn walk<'a>(
    bucket: &'a Bucket, p: Vec3, reach: f64, kind: Kind, cuts: &'a [Cut],
) -> impl Iterator<Item = u16> + 'a {
    let d = Vec3::new(reach, reach, reach);
    let (lo, hi) = (p - d, p + d);
    let (sealed, tail) = bucket.ids.split_at(bucket.blocks.len() * RUN);
    let dense = sealed.len() >= 64;
    let grouped = sealed.len() / 64 * 64;
    let key = bucket.probe_key;
    let q = dense.then(|| bins(key, lo, hi));
    add(|r| {
        r.buckets += 1;
        r.dense_buckets += u64::from(dense);
    });
    let mut group = None;
    bucket.blocks.iter().zip(sealed.chunks_exact(RUN)).enumerate()
        .filter(move |(_, (b, _))| {
            let hit = b.touches(lo, hi);
            add(|r| {
                r.blocks += 1;
                r.passed += u64::from(hit);
            });
            hit
        })
        .flat_map(|(n, (_, ids))| ids.iter().enumerate().map(move |(i, &id)| (n * RUN + i, id)))
        .chain(tail.iter().enumerate().map(move |(i, &id)| (sealed.len() + i, id)))
        .map(move |(index, id)| {
            add(|r| {
                r.visits += 1;
                r.dense_visits += u64::from(dense);
                r.tail += u64::from(index >= sealed.len());
                if matches!(kind, Kind::Flood) {
                    r.flood_ids += 1;
                    return;
                }
                let cut = cuts[id as usize];
                let skid = matches!(cut.profile, Profile::Trough(_));
                r.skids += u64::from(skid);
                let mut skip = 0;
                if index < grouped {
                    if group != Some(index / 64) {
                        r.groups += 1;
                        group = Some(index / 64);
                    }
                    r.grouped_ids += 1;
                    if let Profile::Trough(end) = cut.profile {
                        r.grouped_skids += 1;
                        let c = stroke(key, cut, end);
                        let q = q.unwrap();
                        // Equivalent to ANDing 3 min-prefix and 3 max-suffix
                        // masks. Only model IDs actually pulled before a stop.
                        if (0..3).any(|i| c[i][1] < q[i][0] || q[i][1] < c[i][0]) {
                            assert!(!cut.may_reach(p, reach));
                            skip = 1;
                        }
                    }
                }
                r.avoid += skip;
                match kind {
                    Kind::Point => { r.point_ids += 1; r.point_skip += skip; }
                    Kind::Tile => { r.tile_ids += 1; r.tile_skip += skip; }
                    Kind::Slope => { r.slope_ids += 1; r.slope_skip += skip; }
                    Kind::Bend => { r.bend_ids += 1; r.bend_skip += skip; }
                    Kind::Flood => unreachable!(),
                }
            });
            id
        })
}

// Count the real calls at their sites, excluding the observer's assertion.
// Cached tile lists bypass Bucket::candidates, so split those rejects out.
pub(super) fn reach(cut: Cut, p: Vec3, travel: f64, cached: bool) -> bool {
    let possible = cut.may_reach(p, travel);
    add(|r| {
        r.reach_tests += 1;
        r.rejected += u64::from(!possible);
        r.cached_rejected += u64::from(cached && !possible);
    });
    possible
}

pub(super) fn pushed(b: &Bucket) {
    let n = b.ids.len().saturating_sub(MERGE_WINDOW);
    add(|r| {
        r.id_writes += 1;
        r.seal8 += u64::from(n > 0 && n % RUN == 0);
        r.seal64 += u64::from(n > 0 && n % 64 == 0);
    });
}
