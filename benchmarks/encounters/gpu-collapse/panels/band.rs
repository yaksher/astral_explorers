//! Static material geometry trial. All four velocities are read-only here.
use super::{Body, CLEAR, HIT, Input, Query, REFINE, ResultRow, V, cases, dispatch, oracle};
use std::{
    collections::BTreeMap,
    f64::consts::{FRAC_PI_2, FRAC_PI_4},
};

const R: f64 = 5.0292;

// Each child references an original bonded face, never any artificial bonds.
struct Mesh {
    strips: i32,
    vertices: Vec<V>,
    cells: Vec<(usize, [usize; 3])>,
}

// Cut the unwrapped isosceles triangle into equal azimuth strips. On each
// strip the two vertical sides map to generators of one chord plane, so
// triangulating a quad either way gives the same surface. No axial grid.
fn tessellate(parents: &[Input], n: i32) -> Mesh {
    assert!(n >= 2 && n % 2 == 0);
    let low = parents[0].bodies[1].x.1;
    let high = parents[0].bodies[2].x.1;
    assert!(low < high);
    let mut keys = BTreeMap::new();
    let mut vertices = Vec::new();
    let mut cells = Vec::new();
    for (parent, p) in parents.iter().enumerate() {
        let [_, a, b, c] = p.bodies;
        assert!(b.x.1 == c.x.1 && a.x.1 != b.x.1);
        let octant = |node: Body| {
            assert!(node.v.len() == 0. && (node.x.1 == low || node.x.1 == high));
            let angle = node.x.2.atan2(node.x.0);
            let oct = (angle / FRAC_PI_4).round();
            assert!((angle - oct * FRAC_PI_4).abs() < 1e-9);
            oct as i32
        };
        let [tip, left, right] = [a, b, c].map(octant);
        let dir = (right - tip + 4).rem_euclid(8) - 4;
        assert_eq!(dir.abs(), 1);
        assert_eq!((left - tip + dir).rem_euclid(8), 0);
        // One integer key also spans the 0/2π seam and opposite windings.
        let mut vertex = |i: i32, sloping: bool| {
            let column = (tip * (n / 2) + dir * (i - n / 2)).rem_euclid(4 * n);
            let rise = if sloping { i.min(n - i) } else { 0 };
            let row = if a.x.1 == high { rise } else { n / 2 - rise };
            *keys.entry((column, row)).or_insert_with(|| {
                let (s, c) = (FRAC_PI_2 * f64::from(column) / f64::from(n)).sin_cos();
                let y = low + (high - low) * f64::from(2 * row) / f64::from(n);
                vertices.push(V(R * c, y, R * s));
                vertices.len() - 1
            })
        };
        for i in 0..n {
            let (a, b) = (vertex(i, false), vertex(i + 1, false));
            let (c, d) = (vertex(i + 1, true), vertex(i, true));
            if a != d {
                cells.push((parent, [a, b, d]));
            }
            if b != c {
                cells.push((parent, [b, c, d]));
            }
        }
    }
    // Require a closed wrap, opposite incidence at every interior edge and
    // exactly two open rims. Check the angular bound in physical space.
    let mut edges = BTreeMap::new();
    let apothem = R * (FRAC_PI_4 / f64::from(n)).cos();
    for &(_, [a, b, c]) in &cells {
        let [x, y, z] = [a, b, c].map(|i| vertices[i]);
        assert!((y - x).cross(z - x).dot(V(x.0, 0., x.2)) > 0.);
        for (i, j) in [(a, b), (b, c), (c, a)] {
            let m = (vertices[i] + vertices[j]) * 0.5;
            assert!(m.0.hypot(m.2) >= apothem - 1e-12);
            let entry = edges.entry((i.min(j), i.max(j))).or_insert((0, 0));
            entry.0 += 1;
            entry.1 += if i < j { 1 } else { -1 };
        }
    }
    let mut rims = 0;
    for ((i, j), uses) in edges {
        if uses.0 == 1 {
            let y = vertices[i].1;
            assert!(vertices[j].1 == y && (y == low || y == high));
            rims += 1;
        } else {
            assert_eq!(uses, (2, 0));
        }
    }
    assert_eq!(rims, 8 * n);
    assert_eq!(vertices.len(), (12 * n - 8) as usize);
    assert_eq!(cells.len(), (8 * (2 * n - 2)) as usize);
    Mesh {
        strips: n,
        vertices,
        cells,
    }
}

// The two original controls share the same measured node centres.
fn control(parents: &[Input]) -> Mesh {
    let mut vertices = Vec::new();
    let mut cells = Vec::new();
    for (p, q) in parents.iter().enumerate() {
        let ids = [1, 2, 3].map(|i| {
            let x = q.bodies[i].x;
            if let Some(j) = vertices.iter().position(|&v: &V| (v - x).len() == 0.) {
                return j;
            }
            vertices.push(x);
            vertices.len() - 1
        });
        cells.push((p, ids));
    }
    assert_eq!(vertices.len(), 8);
    Mesh {
        strips: 0,
        vertices,
        cells,
    }
}

impl Mesh {
    fn inputs(&self, parents: &[Input], skin: f64, preloaded: bool) -> Vec<Input> {
        let [p, a, b, c] = parents[0].bodies;
        let load_x = if self.strips > 0 {
            R + p.radius - 0.001
        } else {
            // Place the sphere 1 mm inside the entry plane's envelope.
            let normal = (b.x - a.x).cross(c.x - a.x);
            p.x.0 + ((p.radius + skin - 0.001) * normal.len() - normal.dot(p.x - a.x)) / normal.0
        };
        self.cells
            .iter()
            .map(|&(parent, ids)| {
                // Copies the parent's three original bond cutoffs, including for
                // children in its interior which touch no perimeter bond.
                let mut q = parents[parent];
                if preloaded {
                    q.bodies[0].x.0 = load_x;
                }
                q.skin = skin;
                for (node, i) in q.bodies[1..].iter_mut().zip(ids) {
                    node.x = self.vertices[i];
                    node.mass = 0.;
                    node.radius = 0.;
                }
                q
            })
            .collect()
    }
}

#[derive(Default)]
struct Counts {
    reference_hits: usize,
    reference_delay: f64,
    target_hits: usize,
    missed: usize,
    clear: usize,
    unresolved: usize,
    early: usize,
    false_hits: usize,
    retained: usize,
    retired: usize,
    max_delay: f64,
    mean_delay: f64,
    max_radial: f64,
    max_solver: f64,
    work: u64,
    pruned: u64,
    max_work: u32,
}

impl Counts {
    fn validate(&mut self, q: Input, r: &ResultRow) -> f64 {
        let [status, work, pruned, _] = r.state;
        self.work += u64::from(work);
        self.pruned += u64::from(pruned);
        self.max_work = self.max_work.max(work);
        assert!(work <= q.budget && pruned <= work);
        assert_eq!((r.event[3], r.bary[3]), (0., 0.));
        assert_eq!(r.after, q.bodies.map(|b| b.v.pack(0.)));
        if q.end() < q.duration {
            // All prescribed cuts precede the first possible arrival.
            self.retired += 1;
            assert_eq!(status, CLEAR);
            assert_eq!(r.event[0], 0.004);
        }
        let exact = oracle::contact(q);
        let [lo, hi, t, _] = r.event.map(f64::from);
        match status {
            CLEAR => assert!(exact.is_none(), "unreported {exact:?}"),
            REFINE => {
                self.retained += 1;
                assert!(exact.is_none_or(|time| lo <= time));
            }
            HIT => {
                let cpu = exact.expect("spurious panel hit");
                assert!(lo <= cpu && cpu <= hi && lo <= t && t <= hi && hi - lo <= 1e-6);
                let radius = q.bodies[0].radius + q.skin;
                assert!(oracle::projection(q, hi).1.len() < radius);
                assert!((oracle::projection(q, t).1.len() - radius).abs() < 0.001);
                self.max_solver = self.max_solver.max((t - cpu).abs());
            }
            _ => panic!("unexpected result {r:?}"),
        }
        exact.unwrap_or(f64::INFINITY)
    }

    fn shot(
        &mut self,
        label: &str,
        nominal: Option<f64>,
        mesh: &Mesh,
        inputs: &[Input],
        rows: &[ResultRow],
        reference: f64,
    ) {
        let first = rows
            .iter()
            .filter(|r| r.state[0] == HIT)
            .min_by(|a, b| a.event[2].total_cmp(&b.event[2]));
        let time = first.map_or(f64::INFINITY, |r| f64::from(r.event[2]));
        let upper = first_upper(rows);
        let blocked = is_blocked(rows);
        if !blocked {
            assert_eq!(time.is_finite(), reference.is_finite());
            assert!(time == reference || (time - reference).abs() < 1e-6);
        }
        if !label.is_empty() {
            let mut mask = 0_u32;
            let mut contenders = 0;
            for (i, r) in rows.iter().enumerate() {
                if r.state[0] == HIT && r.event[0] <= upper {
                    mask |= 1 << mesh.cells[i].0;
                    contenders += 1;
                }
            }
            if label == "loaded" {
                assert_eq!(reference, 0.);
                assert!(
                    blocked
                        && rows
                            .iter()
                            .any(|r| r.state[0] == REFINE && r.event[0] == 0.)
                );
            } else {
                assert!(!blocked);
            }
            println!(
                " {label} candidate_s={time:.10} parents=0x{mask:02x} contenders={contenders} blocked={blocked}"
            );
            if label == "intact" {
                assert_eq!(mask, 1);
                if mesh.strips > 0 {
                    assert!((time - nominal.unwrap()).abs() < 1e-6);
                }
            }
            if label == "entry-open" && inputs[0].skin == 0. {
                assert_eq!(mask, 2);
                if mesh.strips > 0 {
                    let n = f64::from(mesh.strips);
                    let inside = (8. + R - 0.25 / (FRAC_PI_4 / n).cos()) / 500.;
                    assert!((time - inside).abs() < 1e-6);
                }
            }
            if label == "through" && inputs[0].skin == 0. {
                assert_eq!(mask, 0)
            }
            if matches!(label, "entry-open" | "through") && inputs[0].skin > 0. {
                assert_eq!(mask, (1 << 4) | (1 << 7));
            }
            return;
        }
        if reference.is_finite() {
            self.reference_hits += 1;
            self.reference_delay = self.reference_delay.max(reference - nominal.unwrap());
        }
        if blocked {
            let p = inputs[0].bodies[0];
            let angle = (-p.v.2).atan2(-p.v.0).to_degrees();
            let b = (p.v.2 * p.x.0 - p.v.0 * p.x.2) / p.v.len();
            println!(" blocked_grid_angle_deg={angle:.4} offset_m={b:.4} oracle_s={reference:.10}");
            self.unresolved += 1;
            return;
        }
        match (nominal, first) {
            (Some(ideal), Some(_)) => {
                self.target_hits += 1;
                if time < ideal - 1e-6 {
                    self.early += 1
                }
                self.max_delay = self.max_delay.max(time - ideal);
                self.mean_delay += time - ideal;
                let p = inputs[0].bodies[0];
                let x = p.x + p.v * time;
                self.max_radial = self.max_radial.max((x.0.hypot(x.2) - R - p.radius).abs());
            }
            (Some(_), None) => self.missed += 1,
            (None, Some(_)) => self.false_hits += 1,
            (None, None) => self.clear += 1,
        }
    }
}

fn first_upper(rows: &[ResultRow]) -> f32 {
    rows.iter()
        .filter(|r| r.state[0] == HIT)
        .map(|r| r.event[1])
        .fold(f32::INFINITY, f32::min)
}

fn is_blocked(rows: &[ResultRow]) -> bool {
    let upper = first_upper(rows);
    rows.iter()
        .any(|r| r.state[0] == REFINE && r.event[0] <= upper)
}

fn ordered(inputs: &[Input]) -> Vec<ResultRow> {
    if inputs.is_empty() {
        return vec![];
    }
    let mut queries: Vec<_> = inputs
        .iter()
        .map(|q| Query {
            query_only: 1,
            ..q.pack()
        })
        .collect();
    let rows = dispatch(&queries);
    queries.reverse();
    let reverse = dispatch(&queries);
    assert!(
        rows.iter().eq(reverse.iter().rev()),
        "order changed the results"
    );
    rows
}

// One short, rebased sweep across each nonzero unresolved frontier. Revisit
// some previously excluded time so the new query starts outside the guard. A
// clear short interval cannot clear the remainder of the original sweep.
fn retry(inputs: &[Input], rows: &mut [ResultRow]) -> (usize, Counts) {
    let mut jobs = Vec::new();
    let mut indices = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        if r.state[0] != REFINE || r.event[0] <= 0. {
            continue;
        }
        let start = (f64::from(r.event[0]) - 100e-6).max(0.);
        let mut q = inputs[i];
        q.duration = (q.end() - start).min(250e-6);
        q.cuts = q.cuts.map(|cut| cut - start);
        for b in &mut q.bodies {
            b.x = b.x + b.v * start;
        }
        indices.push((i, start));
        jobs.push(q);
    }
    let mut stats = Counts::default();
    for ((i, start), (q, mut new)) in indices.into_iter().zip(jobs.iter().zip(ordered(&jobs))) {
        stats.validate(*q, &new);
        if new.state[0] == HIT {
            for v in &mut new.event[..3] {
                *v = (start + f64::from(*v)) as f32;
            }
            new.event[0] = new.event[0].next_down();
            new.event[1] = new.event[1].next_up();
            // Validate the transported bracket against the full original
            // sweep as well, without charging the readback as another dispatch.
            let mut check = Counts::default();
            check.validate(inputs[i], &new);
            stats.max_solver = stats.max_solver.max(check.max_solver);
            rows[i] = new;
        }
    }
    (jobs.len(), stats)
}

pub fn run(folder: &str) {
    let (mut cases, mut bands) = (vec![], vec![]);
    cases::saturn(&mut cases, &mut bands, folder);
    bands.retain(|b| !b.padded);
    let parents = |i: usize| std::array::from_fn::<_, 8, _>(|j| cases[i + j].q);
    let base = parents(0);
    assert_eq!(bands.len(), 100);
    for (profile, n) in [
        ("centres", 0),
        ("reach", 0),
        ("R2", 2),
        ("R4", 4),
        ("R8", 8),
        ("R16", 16),
    ] {
        let mesh = if n == 0 {
            control(&base)
        } else {
            tessellate(&base, n)
        };
        let skin = if profile == "reach" {
            R - base[0].bodies[1].x.0
        } else {
            0.
        };
        let sag = if n == 0 {
            0.
        } else {
            R * (1. - (FRAC_PI_4 / f64::from(n)).cos())
        };
        let bound = if n == 0 {
            "n/a".to_string()
        } else {
            format!("{sag:.8}")
        };
        let size = mesh.cells.len();
        println!(
            "profile={profile} vertices={} faces={size} sag_bound_m={bound}",
            mesh.vertices.len()
        );
        let mut inputs = Vec::new();
        for band in &bands {
            inputs.extend(mesh.inputs(&parents(band.start), skin, false));
        }
        inputs.extend(mesh.inputs(&base, skin, true));
        let mut rows = ordered(&inputs);
        let mut stats = Counts::default();
        let reference: Vec<_> = inputs
            .chunks_exact(size)
            .zip(rows.chunks_exact(size))
            .map(|(qs, rs)| {
                qs.iter()
                    .zip(rs)
                    .map(|(&q, r)| stats.validate(q, r))
                    .fold(f64::INFINITY, f64::min)
            })
            .collect();
        let blocked = bands
            .iter()
            .zip(rows.chunks_exact(size))
            .filter(|(b, rs)| b.label.is_empty() && is_blocked(rs))
            .count();
        let (retries, extra) = retry(&inputs, &mut rows);
        for (i, (qs, rs)) in inputs
            .chunks_exact(size)
            .zip(rows.chunks_exact(size))
            .enumerate()
        {
            let (label, nominal) = bands
                .get(i)
                .map_or(("loaded", None), |b| (b.label, b.nominal));
            stats.shot(label, nominal, &mesh, qs, rs, reference[i]);
        }
        assert_eq!(stats.retired, 3 * size / 8);
        let Counts {
            reference_hits,
            reference_delay,
            target_hits,
            missed,
            clear,
            early,
            false_hits,
            unresolved,
            retained,
            retired,
            max_delay,
            mean_delay,
            max_radial,
            max_solver,
            work,
            pruned,
            max_work,
        } = stats;
        assert_eq!((early, false_hits, clear), (0, 0, 32));
        assert_eq!(target_hits + missed + unresolved, 64);
        assert_eq!(reference_hits, target_hits + unresolved);
        if n > 0 {
            assert!(max_radial <= sag + 1e-5);
        }
        if n >= 8 {
            assert_eq!(reference_hits, 64);
            assert!(unresolved <= if n == 8 { 3 } else { 0 });
        }
        println!(" reference_hits={reference_hits} reference_max_late_s={reference_delay:.10}");
        println!(
            " hits={target_hits} missed={missed} clear={clear} false_hit={false_hits} early={early} unresolved={unresolved} mean_late_s={:.10} max_late_s={max_delay:.10} radial_m={max_radial:.8}",
            mean_delay / target_hits as f64
        );
        println!(
            " full_lanes={} work={work} pruned={pruned} peak={max_work} retained={retained} blocked_grid={blocked} clipped={retired} max_oracle_s={max_solver:.4e}",
            inputs.len()
        );
        println!(
            " retry_lanes={retries} work={} pruned={} peak={} still_retained={} max_retry_oracle_s={:.4e} order=identical",
            extra.work,
            extra.pruned,
            extra.max_work,
            rows.iter().filter(|r| r.state[0] == REFINE).count(),
            extra.max_solver
        );
    }
}
