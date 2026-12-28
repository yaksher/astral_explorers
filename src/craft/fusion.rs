//! Capacity belongs to the union of compatible pressure shells. Integrate
//! once at assembly, before any engine consumes from the pad inventories.
use super::{Craft, Instance};
use crate::flight::Vec3;
use std::f64::consts::{PI, TAU};

#[derive(Clone, Debug)]
pub struct TankWeld {
    pub slot: usize,
    pub usable: f64,
    pub seams: Vec<[Vec3; 2]>,
}

fn vec([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x.into(), y.into(), z.into())
}

#[derive(Clone, Copy)]
struct Shell {
    top: Vec3,
    down: Vec3,
    drift: Vec3,
    x: Vec3,
    z: Vec3,
    h: f64,
    r: f64,
    dr: f64,
}

impl Shell {
    fn new(v: Instance) -> Self {
        let hw = v.hardware();
        let [dx, dz] = v.skew();
        Self {
            top: vec(v.point([0.; 3])),
            down: vec(v.direction([0., -1., 0.])).normalized(),
            drift: vec(v.direction([dx, 0., dz])) * f64::from(hw.height).recip(),
            x: vec(v.direction([1., 0., 0.])).normalized(),
            z: vec(v.direction([0., 0., 1.])).normalized(),
            h: f64::from(hw.height),
            r: f64::from(hw.top_width) * 0.5,
            dr: f64::from(hw.bottom_width - hw.top_width) * 0.5,
        }
    }
    fn line(self, angle: f64, radius: f64) -> (Vec3, Vec3) {
        let (s, c) = angle.sin_cos();
        let outward = (self.x * c + self.z * s) * radius;
        (
            self.top + outward * self.r,
            (self.down + self.drift) * self.h + outward * self.dr,
        )
    }

    // For a straight segment P+tD, first clip to the end planes. Inside
    // those planes the cone inequality is a quadratic in t. Its admissible
    // subinterval is connected, even for a reverse taper.
    fn clip(self, (p, d): (Vec3, Vec3)) -> Option<(f64, f64)> {
        let q = p - self.top;
        let y = q.dot(self.down);
        let dy = d.dot(self.down);
        let (mut lo, mut hi) = (0f64, 1f64);
        if dy.abs() > 1e-10 {
            let a = -y / dy;
            let b = (self.h - y) / dy;
            lo = lo.max(a.min(b));
            hi = hi.min(a.max(b));
        } else if y < 0. || y > self.h {
            return None;
        }
        if lo >= hi {
            return None;
        }
        let r = self.r + self.dr * y / self.h;
        let dr = self.dr * dy / self.h;
        let x = q - (self.down + self.drift) * y;
        let dx = d - (self.down + self.drift) * dy;
        let a = dx.dot(dx) - dr * dr;
        let b = x.dot(dx) - r * dr;
        let c = x.dot(x) - r * r;
        if a.abs() < 1e-12 {
            if b.abs() < 1e-12 {
                if c > 1e-10 {
                    return None;
                }
            } else if b > 0. {
                hi = hi.min(-0.5 * c / b);
            } else {
                lo = lo.max(-0.5 * c / b);
            }
        } else {
            let disc = b * b - a * c;
            if disc <= 0. {
                if a > 0. {
                    return None;
                }
            } else {
                let start = (-b - disc.sqrt()) / a;
                let end = (-b + disc.sqrt()) / a;
                if a > 0. {
                    lo = lo.max(start);
                    hi = hi.min(end);
                } else if lo <= end {
                    hi = hi.min(end);
                } else {
                    lo = lo.max(start);
                }
            }
        }
        (hi > lo).then_some((lo, hi))
    }

    // Exact disk lens for the overwhelmingly common parallel cylinders.
    fn lens(self, other: Self) -> Option<f64> {
        if self.dr != 0.
            || other.dr != 0.
            || self.drift != Vec3::ZERO
            || other.drift != Vec3::ZERO
            || self.down.cross(other.down).len() > 1e-6
        {
            return None;
        }
        let delta = other.top - self.top;
        let y = delta.dot(self.down);
        let end = y + other.h * other.down.dot(self.down);
        let overlap = self.h.min(y.max(end)) - 0f64.max(y.min(end));
        if overlap <= 1e-6 {
            return Some(0.);
        }
        let d = delta.cross(self.down).len();
        let (a, b) = (self.r, other.r);
        if d >= a + b - 1e-6 {
            return Some(0.);
        }
        let area = if d <= (a - b).abs() + 1e-6 {
            PI * a.min(b).powi(2)
        } else {
            let cap = |r: f64, x: f64| {
                r * r * (x / r).clamp(-1., 1.).acos() - x * (r * r - x * x).max(0.).sqrt()
            };
            let x = (d * d + a * a - b * b) / (2. * d);
            cap(a, x) + cap(b, d - x)
        };
        Some((area / (PI * a * a)) * (overlap / self.h))
    }

    /// Each ray is fixed in normalized disk coordinates. Integrate its
    /// square-radius Jacobian analytically over the union of cut intervals.
    fn shared(self, previous: &[Self]) -> f64 {
        if let [other] = previous
            && let Some(v) = self.lens(*other)
        {
            return v;
        }
        let volume = |t: f64| t * (self.r * self.r + t * self.dr * (self.r + t * self.dr / 3.));
        let mut total = 0.;
        let mut cuts = Vec::new();
        const N: usize = 2048;
        for i in 0..N {
            let line = self.line(
                i as f64 * 2.399963229728653,
                ((i as f64 + 0.5) / N as f64).sqrt(),
            );
            cuts.clear();
            cuts.extend(previous.iter().filter_map(|old| old.clip(line)));
            cuts.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            let mut last = 0.;
            for &(a, b) in &cuts {
                if b > last {
                    total += volume(b) - volume(a.max(last));
                    last = b;
                }
            }
        }
        total / (volume(1.) * N as f64)
    }

    fn seam(self, other: Self, edges: &mut Vec<[Vec3; 2]>) {
        let mut last = [None; 2];
        for i in 0..=64 {
            let line = self.line(i as f64 * TAU / 64., 1.);
            let cuts = other.clip(line);
            for (j, prev) in last.iter_mut().enumerate() {
                let next = cuts.and_then(|(a, b)| {
                    let t = if j == 0 { a } else { b };
                    (t > 1e-5 && t < 1. - 1e-5).then_some(line.0 + line.1 * t)
                });
                if let (Some(a), Some(b)) = (*prev, next) {
                    edges.push([a, b]);
                }
                *prev = next;
            }
        }
    }
}

pub(super) fn compatible(a: Instance, b: Instance) -> bool {
    a.part.tank()
        && b.part.tank()
        && a.hardware().fuel > 0.
        && b.hardware().fuel > 0.
        && a.hardware().contents == b.hardware().contents
}

impl Craft {
    /// Physical IDs of the rigid sections. Never weld across a release.
    pub(super) fn sections(&self, len: usize) -> Vec<usize> {
        let mut sections = Vec::with_capacity(len);
        let mut current = 0;
        for (i, p) in self.stack.iter().enumerate() {
            if p.part.separator() || p.part.robotic() {
                current = i + 1;
            }
            sections.push(current);
        }
        for r in &self.rings {
            for copy in 0..r.copies {
                let section = if r.rail.is_some() {
                    sections.len() + 1
                } else {
                    sections[self.host_slot(r, copy)]
                };
                sections.extend(std::iter::repeat_n(section, r.len()));
            }
        }
        sections
    }

    pub(super) fn tank_welds(&self, parts: &[Instance]) -> Vec<TankWeld> {
        // Parent shells own their volume first. End insertions on either
        // side of the root, then mounts in construction order, take the rest.
        if parts.iter().filter(|p| p.part.tank()).take(2).count() < 2 {
            return vec![];
        }
        let sections = self.sections(parts.len());
        let mut order = Vec::with_capacity(parts.len());
        let mut start = 0;
        let mut stack = |root: usize, len: usize| {
            order.extend((start..=start + root).rev());
            order.extend(start + root + 1..start + len);
            start += len;
        };
        stack(self.root, self.stack.len());
        for r in &self.rings {
            for _ in 0..r.copies {
                stack(
                    (r.anchor + usize::from(r.rail.is_some())).min(r.len() - 1),
                    r.len(),
                );
            }
        }
        let mut tanks = Vec::new();
        for (rank, &slot) in order.iter().enumerate() {
            let v = parts[slot];
            if v.part.tank() && v.hardware().fuel > 0. {
                tanks.push((rank, slot, Shell::new(v), super::clearance::bounds(v)));
            }
        }
        tanks.sort_unstable_by(|a, b| a.3[1][0].total_cmp(&b.3[1][0]));
        let mut hits = vec![Vec::new(); parts.len()];
        let mut connected = std::collections::BTreeMap::new();
        let group = |i: usize| (parts[i].index, sections[i]);
        for (i, &(rank, slot, shell, a)) in tanks.iter().enumerate() {
            for &(rank2, other, old, b) in &tanks[i + 1..] {
                if b[1][0] >= a[1][1] - 1e-6 {
                    break;
                }
                if [0, 2]
                    .into_iter()
                    .any(|k| a[k][1] <= b[k][0] + 1e-6 || b[k][1] <= a[k][0] + 1e-6)
                    || sections[slot] != sections[other]
                    || !compatible(parts[slot], parts[other])
                    || shell.lens(old) == Some(0.)
                {
                    continue;
                }
                if group(slot) == group(other) {
                    connected.entry(group(slot)).or_insert((0., 0usize));
                }
                if rank > rank2 {
                    hits[slot].push(old);
                } else {
                    hits[other].push(shell);
                }
            }
        }
        let mut welds = Vec::new();
        for &(_, slot, shell, _) in &tanks {
            let old = &hits[slot];
            if old.is_empty() {
                continue;
            }
            let shared = shell.shared(old);
            if shared < 1e-6 {
                continue;
            }
            let mut seams = Vec::new();
            for &other in old {
                let n = seams.len();
                shell.seam(other, &mut seams);
                other.seam(shell, &mut seams);
                if seams.len() == n {
                    // Parallel sides cross in straight beads. For fully
                    // nested shells, draw the perimeter of the socket.
                    let mut before = other.clip(shell.line(0., 1.)).is_some();
                    for i in 1..=96 {
                        let theta = TAU * i as f64 / 96.;
                        let now = other.clip(shell.line(theta, 1.)).is_some();
                        if now != before {
                            let (mut lo, mut hi) = (theta - TAU / 96., theta);
                            for _ in 0..12 {
                                let m = 0.5 * (lo + hi);
                                if other.clip(shell.line(m, 1.)).is_some() == before {
                                    lo = m;
                                } else {
                                    hi = m;
                                }
                            }
                            let line = shell.line(if before { lo } else { hi }, 1.);
                            if let Some((a, b)) = other.clip(line) {
                                seams.push([line.0 + line.1 * a, line.0 + line.1 * b]);
                            }
                        }
                        before = now;
                    }
                    if seams.len() == n {
                        let ring = |i: usize| shell.line(TAU * i as f64 / 40., 1.).0;
                        for i in 0..40 {
                            seams.push([ring(i), ring(i + 1)]);
                        }
                    }
                }
            }
            welds.push(TankWeld {
                slot,
                usable: if shared > 1. - 1e-7 { 0. } else { 1. - shared },
                seams,
            });
        }
        // One placement owns the *combined* new volume. An arbitrary
        // enumeration of the copies must never shift its center of mass.
        // Share only within a connected rigid section, never across rails.
        if !connected.is_empty() {
            let mut record = vec![None; parts.len()];
            for (id, w) in welds.iter().enumerate() {
                record[w.slot] = Some(id);
                if let Some((loss, _)) = connected.get_mut(&group(w.slot)) {
                    *loss += 1. - w.usable;
                }
            }
            for &(_, slot, _, _) in &tanks {
                if let Some((_, count)) = connected.get_mut(&group(slot)) {
                    *count += 1;
                }
            }
            for &(_, slot, _, _) in &tanks {
                if let Some(&(loss, count)) = connected.get(&group(slot))
                    && loss > 0.
                {
                    let usable = (1. - loss / count as f64).max(0.);
                    if let Some(id) = record[slot] {
                        welds[id].usable = usable;
                    } else {
                        // The other end already drew the shared bead.
                        welds.push(TankWeld {
                            slot,
                            usable,
                            seams: Vec::new(),
                        });
                    }
                }
            }
        }
        welds
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::{Part, Pose};
    use crate::flight::Flight;
    fn kg(r: &super::super::Report, i: usize) -> f64 {
        r.loaded_amounts(i).unwrap().iter().sum()
    }
    #[test]
    fn half_tank_weld_is_charged_once_and_survives_launch() {
        let mut c = Craft::empty();
        c.insert(Part::Tank, 0).unwrap();
        c.insert(Part::Tank, 1).unwrap();
        c.set_pose(
            1,
            Pose {
                offset: [0, 85, 0],
                ..Default::default()
            },
        )
        .unwrap();
        let c = Craft::decode(&c.encode()).unwrap();
        let r = c.check();
        assert!((kg(&r, 0) - 2000.).abs() < 1e-3);
        assert!((kg(&r, 1) - 1000.).abs() < 1e-3);
        assert_eq!(r.tank_welds.len(), 1);
        assert!(!r.tank_welds[0].seams.is_empty());
        assert!((r.mass - 3500.).abs() < 1e-3);
        assert!((Flight::try_new(&c).unwrap().mass() - r.mass).abs() < 1e-6);
    }
    #[test]
    fn welded_ring_shares_the_new_volume_without_moving_the_center_of_mass() {
        let mut c = Craft::empty();
        c.insert(Part::Core, 0).unwrap();
        let added = c.attach(Part::Core, 0, 0, 0, 8).unwrap();
        let report = c.check();
        let shells: Vec<_> = report
            .instances()
            .iter()
            .copied()
            .filter(|v| v.index == added)
            .map(Shell::new)
            .collect();
        let fraction = 1. - shells[0].lens(shells[1]).unwrap();
        assert!(fraction > 0.8 && fraction < 0.99);
        assert_eq!(report.tank_welds.len(), 8);
        for w in &report.tank_welds {
            assert!((w.usable - fraction).abs() < 0.001);
        }
        assert_eq!(kg(&report, 0), 16_000.);
        assert!((kg(&report, added) / 16_000. - fraction).abs() < 0.001);
    }

    #[test]
    fn overlapping_symmetric_tanks_use_union_and_oblique_rays() {
        let mut c = Craft::empty();
        c.insert(Part::Core, 0).unwrap();
        c.attach(Part::Tank, 0, 0, 0, 2).unwrap();
        let b = c.attach(Part::Tank, 0, 0, 85, 2).unwrap();
        let d = c.attach(Part::Tank, 0, 0, 42, 2).unwrap();
        let r = c.check();
        assert!((kg(&r, b) - 1000.).abs() < 1e-3);
        assert_eq!(kg(&r, d), 0.);
        assert_eq!(r.tank_welds.len(), 4);
        c.set_pose(
            d,
            Pose {
                rotation: [36, 0, 0],
                ..Default::default()
            },
        )
        .unwrap();
        let r = c.check();
        let amount = kg(&r, d);
        assert!(amount > 0. && amount < 2000., "{amount}");
        assert_eq!(amount, kg(&Craft::decode(&c.encode()).unwrap().check(), d));
    }
}
