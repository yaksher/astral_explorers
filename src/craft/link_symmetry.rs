//! Resolve one manual link edit against the assembled copies. Nothing
//! about a symmetry group is serialized in a weld or a brace.
use super::{Craft, Instance, Strut, assembly::Location};
use crate::flight::Vec3;
use std::f64::consts::TAU;

type Pair = [usize; 2];
const MISSING: &str = "Missing copy. Try Single copy";
const UNPAIRED: &str = "Unmatched groups. Try Single copy";

struct Copies {
    // Physical slots in the order in which layout emits the logical piece.
    slots: Vec<usize>,
    picked: usize,
    mirror: bool,
    host: usize,
}

impl Copies {
    fn new(craft: &Craft, parts: &[Instance], slot: usize) -> Result<Self, &'static str> {
        let part = parts.get(slot).ok_or(MISSING)?;
        let mut host = part.index;
        while let Some(Location::Side(b, _) | Location::Rail(b)) = craft.locate(host) {
            host = craft.rings[b].host;
        }
        let slots: Vec<_> = parts
            .iter()
            .enumerate()
            .filter_map(|(i, v)| (v.index == part.index && !v.floating).then_some(i))
            .collect();
        if slots.len() != usize::from(craft.copies(part.index)) || host >= craft.stack.len() {
            return Err(MISSING);
        }
        let picked = slots.iter().position(|&s| s == slot).ok_or(MISSING)?;
        Ok(Self {
            slots,
            picked,
            mirror: craft.mirror_group(part.index),
            host,
        })
    }

    fn at(&self, step: usize, count: usize) -> usize {
        let n = self.slots.len();
        self.slots[(self.picked + step * n / count) % n]
    }
}

fn vec([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x.into(), y.into(), z.into())
}

struct Orbit {
    ends: [Copies; 2],
    count: usize,
    mirror: bool,
    host: usize,
}

impl Orbit {
    fn new(c: &Craft, parts: &[Instance], [a, b]: Pair) -> Result<Self, &'static str> {
        if parts.len() != c.count() || a == b {
            return Err(MISSING);
        }
        let ends = [Copies::new(c, parts, a)?, Copies::new(c, parts, b)?];
        let [m, n] = ends.each_ref().map(|e| e.slots.len());
        let group = &ends[usize::from(n > m)];
        let mirror = group.mirror;
        let host = group.host;
        // Use the common turns, preserving the phase of the actual pick.
        // Two four-way branches give four corresponding pairs, never 16.
        let count = if m == 1 || n == 1 {
            m.max(n)
        } else {
            if ends[0].mirror != ends[1].mirror {
                return Err(UNPAIRED);
            }
            (2..=m.min(n))
                .rev()
                .find(|d| m % d == 0 && n % d == 0)
                .ok_or(UNPAIRED)?
        };
        let orbit = Self {
            ends,
            count,
            mirror,
            host,
        };
        for end in &orbit.ends {
            if count > 1 && end.slots.len() == 1 {
                // A singleton on the axis or mirror plane can host several
                // fittings. An independent, off-axis branch cannot.
                let center = vec(parts[end.slots[0]].center());
                if (orbit.map_point(parts[host], center, 1) - center).len() > 0.001 {
                    return Err(UNPAIRED);
                }
            }
        }
        Ok(orbit)
    }

    fn pair(&self, step: usize) -> Pair {
        self.ends.each_ref().map(|end| end.at(step, self.count))
    }

    fn map_point(&self, host: Instance, point: Vec3, step: usize) -> Vec3 {
        let pivot = vec(host.center());
        let p = point - pivot;
        if self.mirror {
            let normal = vec(host.direction([1., 0., 0.])).normalized();
            point - normal * (2. * normal.dot(p))
        } else {
            let axis = vec(host.direction([0., 1., 0.])).normalized();
            pivot + p.rotated(axis, TAU * step as f64 / self.count as f64)
        }
    }

    fn brace(&self, parts: &[Instance], source: Strut, step: usize) -> Result<Strut, &'static str> {
        let mut copy = Strut {
            slots: self.pair(step),
            ..source
        };
        for (i, foot) in copy.anchors.iter_mut().enumerate() {
            let slot = copy.slots[i];
            if slot == source.slots[i] && slot != self.host {
                let part = parts[slot];
                let point = self.map_point(parts[self.host], part.anchor_point(*foot), step);
                *foot = Strut::anchor(part, point)?;
            } else if self.mirror {
                // The second copy's right-handed axes reverse local X.
                foot[0] = -foot[0];
            } else if slot == self.host {
                // Stored local coordinates precede the host's shear.
                let (s, c) = (TAU * step as f64 / self.count as f64).sin_cos();
                let [x, _, z] = foot.map(f64::from);
                foot[0] = (c * x + s * z).round() as i32;
                foot[2] = (c * z - s * x).round() as i32;
            }
        }
        copy.order();
        copy.validate(parts)?;
        Ok(copy)
    }
}

impl Craft {
    /// Candidates only. The editor must intersect them with measured,
    /// unblocked contacts before offering a weld.
    pub fn link_copies(&self, parts: &[Instance], slots: Pair) -> Result<Vec<Pair>, &'static str> {
        let orbit = Orbit::new(self, parts, slots)?;
        let mut pairs = Vec::new();
        for step in 0..orbit.count {
            let mut pair = orbit.pair(step);
            pair.sort_unstable();
            if !pairs.contains(&pair) {
                pairs.push(pair);
            }
        }
        Ok(pairs)
    }

    /// Return additions for a new brace, or the installed matching braces
    /// for removal. Never infer other rods from just their two host IDs.
    pub fn strut_copies(
        &self,
        parts: &[Instance],
        seed: Strut,
    ) -> Result<Vec<Strut>, &'static str> {
        let orbit = Orbit::new(self, parts, seed.slots)?;
        let removing = self.struts.contains(&seed);
        let mut changes = vec![seed];
        for step in 1..orbit.count {
            let copy = orbit.brace(parts, seed, step)?;
            // A turn and its inverse can differ by one millimetre at
            // the shared foot after storing both integer coordinates.
            let mut matches = self.struts.iter().filter(|s| {
                s.slots == copy.slots
                    && (0..2).all(|i| {
                        // Cardinal turns and local reflections are exact.
                        // Never merge neighbouring asymmetric fittings on
                        // an unchanged coordinate.
                        let shared = orbit.ends[i].slots.len() == 1;
                        let local = s.slots[i] == orbit.host;
                        let oblique = !orbit.mirror && !(4 * step).is_multiple_of(orbit.count);
                        (0..3).all(|axis| {
                            let rounds = shared && (!local || (oblique && axis != 1));
                            s.anchors[i][axis].abs_diff(copy.anchors[i][axis]) <= u32::from(rounds)
                        })
                    })
            });
            let installed = matches.next().copied();
            if matches.next().is_some() {
                return Err("Ambiguous fittings. Try Single copy");
            }
            let change = match (removing, installed) {
                (true, Some(s)) => s,
                (false, None) => copy,
                _ => continue,
            };
            if !changes.contains(&change) {
                changes.push(change);
            }
        }
        if !removing && self.struts.len() + changes.len() > Strut::LIMIT {
            return Err("Strut limit reached");
        }
        Ok(changes)
    }

    /// Validate the whole change before publishing any of the new links.
    pub fn with_struts(&self, additions: &[Strut]) -> Result<Self, &'static str> {
        let parts = self.layout();
        let mut next = self.clone();
        for &brace in additions {
            let brace = next.check_strut(brace, &parts)?;
            next.struts.push(brace);
        }
        next.struts.sort_unstable();
        Ok(next)
    }

    pub fn without_struts(&self, removals: &[Strut]) -> Self {
        let mut next = self.clone();
        next.struts.retain(|s| !removals.contains(s));
        next
    }
}

#[cfg(test)]
mod tests;
