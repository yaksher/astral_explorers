//! Reuse only the tangent sphere. Clearance through the actual craft,
//! support, gear and water response are still evaluated at every pose.
use super::{Arc, Body, Journal, Terrain, Vec3};
use std::{cell::RefCell, sync::Weak};

#[derive(Clone, Copy, PartialEq)]
struct Key {
    body: Body,
    r: [u64; 3],
    time: u64,
    clearance: u64,
}

const N: usize = 128;
struct Table {
    snapshot: Option<Weak<Journal>>,
    entries: [Option<(Key, Vec3)>; N],
}

struct Cache {
    tables: [Table; 2],
    recent: usize,
}

thread_local! {
    static CACHE: RefCell<Cache> = const { RefCell::new(Cache {
        tables: [const { Table {
            snapshot: None,
            entries: [None; N],
        } }; 2],
        recent: 0,
    }) };
}

impl Terrain {
    pub(crate) fn tangent_offset(&self, body: Body, r: Vec3, time: f64, clearance: f64) -> Vec3 {
        let key = Key {
            body,
            r: [r.x, r.y, r.z].map(f64::to_bits),
            time: time.to_bits(),
            clearance: clearance.to_bits(),
        };
        let h = key.r[0] ^ key.r[1].rotate_left(22) ^ key.r[2].rotate_left(43) ^ key.time;
        let slot = (h ^ (h >> 24) ^ (h >> 48)) as usize & (N - 1);
        CACHE.with_borrow_mut(|cache| {
            // A weak handle reserves the address without keeping the
            // journal live. None is the unedited surface. Retain a second
            // table for the same world's high-energy substrate.
            let same = |t: &Table| {
                t.snapshot.as_ref().map(Weak::as_ptr) == self.0.as_ref().map(Arc::as_ptr)
            };
            if !same(&cache.tables[cache.recent]) {
                cache.recent ^= 1;
            }
            let table = &mut cache.tables[cache.recent];
            if !same(table) {
                table.entries.fill(None);
                table.snapshot = self.0.as_ref().map(Arc::downgrade);
            }
            if let Some((old, offset)) = table.entries[slot]
                && old == key
            {
                return offset;
            }
            let up = r.normalized();
            let ground = r - up * clearance;
            let offset = ground - self.normal(body, up, ground, time) * body.radius();
            table.entries[slot] = Some((key, offset));
            offset
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(t: &Terrain, body: Body, r: Vec3, time: f64, clearance: f64) -> Vec3 {
        let up = r.normalized();
        let ground = r - up * clearance;
        let expected = ground - t.normal(body, up, ground, time) * body.radius();
        let bits = |p: Vec3| [p.x, p.y, p.z].map(f64::to_bits);
        for _ in 0..2 {
            assert_eq!(
                bits(t.tangent_offset(body, r, time, clearance)),
                bits(expected)
            );
        }
        expected
    }

    #[test]
    fn exact_tangent_survives_reload_extension_eviction_and_rotation() {
        let earth = Body::Earth;
        let at = |x| Vec3::new(x, earth.radius(), 8.).normalized();
        let r = at(76.) * (earth.radius() + 4.);
        let mut t = Terrain::default();
        let plain = check(&t, earth, r, 0., 4.);
        t.crater(earth, at(55.), 4.).unwrap();
        t.trough(earth, at(56.), at(60.), 0.5, 0.08).unwrap();
        assert_eq!(plain, check(&t, earth, r, 0., 4.));
        let old = Arc::downgrade(t.0.as_ref().unwrap());
        let count = t.revision();
        // Move the trough end under just one of the normal samples.
        t.trough(earth, at(60.), at(75.), 0.5, 0.08).unwrap();
        assert_eq!(count, t.revision());
        assert!(old.upgrade().is_none());
        let changed = check(&t, earth, r, 0., 4.);
        assert_ne!(plain, changed);
        assert_eq!(plain, check(t.for_contact(true), earth, r, 0., 4.));
        let restored = Terrain::decode(&t.encode()).unwrap();
        let empty = Terrain::default();
        for terrain in [&t, &restored, &empty, &t, t.for_contact(true)] {
            for time in [0., 0.02, 0.] {
                for h in [4., 4.25, 4.] {
                    check(terrain, earth, r, time, h);
                    check(terrain, Body::Moon, r, time, h);
                }
            }
        }
        // Evict direction slots without changing the journal or epoch.
        for i in 0..2 * N {
            let q = Vec3::new(1., -2., 3.) * (i as f64 / 40.);
            check(&t, earth, r + q, 0., 4.);
        }
        assert_eq!(changed, check(&t, earth, r, 0., 4.));
    }
}
