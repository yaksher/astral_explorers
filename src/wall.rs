//! Frictionless bearing between neighbouring parallel tank walls.
//! Two end points resolve transverse force and bending at each common
//! span. This uses the same small-displacement kinematics as the frame.
//! A contact never connects components or opens a propellant route.
use super::{
    Deflection, Instance, Loads, Scratch, Set, Slots, Stack, Stress, Structure, Vec3,
    transient::{Ends, Normal},
};
use crate::craft::weld::Panel;

/// Separation in metres or the compression and reaction at one end
/// of the common span. Contact may occur at only one end under bending.
#[derive(Clone, Copy, Debug)]
pub enum WallBand {
    Gap(f64),
    Bearing { compression: f64, newtons: f64 },
}

#[derive(Clone, Copy, Debug)]
pub struct WallLoad {
    pub slots: [usize; 2],
    /// Midpoint in the same design coordinates as an attachment socket.
    pub socket: Vec3,
    pub bands: [WallBand; 2],
}

impl WallLoad {
    pub fn newtons(self) -> f64 {
        self.bands
            .into_iter()
            .map(|band| match band {
                WallBand::Gap(_) => 0.,
                WallBand::Bearing { newtons, .. } => newtons,
            })
            .sum()
    }
}

impl Structure {
    pub fn wall_loads(&self, row: usize) -> impl ExactSizeIterator<Item = WallLoad> + '_ {
        let stack = &self.stacks[row];
        // Rebuild emits exactly two end bands for each common span.
        let (pairs, rest) = stack.walls.rows.as_chunks::<2>();
        debug_assert!(rest.is_empty());
        pairs.iter().map(|pair| {
            let e = pair[0].ends;
            let band = |r: &Normal| {
                let gap = stack.clearance(r, &self.pose);
                if gap < 0. {
                    WallBand::Bearing {
                        compression: -gap,
                        newtons: -gap * r.stiffness,
                    }
                } else {
                    WallBand::Gap(gap)
                }
            };
            WallLoad {
                slots: [e.a, e.b],
                socket: stack.members[e.a].center + (e.ra + pair[1].ends.ra) * 0.5,
                bands: [band(&pair[0]), band(&pair[1])],
            }
        })
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct Walls {
    panels: Vec<(usize, Panel)>,
    pub rows: Vec<Normal>,
    compliance: Vec<f64>,
}

impl Walls {
    pub(super) fn move_branch(
        &mut self,
        parts: &[super::Member],
        ids: &Slots,
        pose: super::PartPose,
    ) {
        for (slot, panel) in &mut self.panels {
            if ids.contains(parts[*slot].id) {
                panel.reframe(pose);
            }
        }
    }

    pub(super) fn reframe(&mut self, parts: &[super::Member], poses: &[super::PartPose]) {
        if poses.is_empty() {
            return;
        }
        for (slot, panel) in &mut self.panels {
            panel.reframe(poses[parts[*slot].id]);
        }
    }

    pub fn from_parts(parts: &[Instance]) -> Self {
        Self {
            panels: parts
                .iter()
                .copied()
                .enumerate()
                .filter_map(|(i, v)| Some((i, Panel::tank(v)?)))
                .collect(),
            ..Default::default()
        }
    }

    /// Only remap the cold panel data. Surviving walls may now be
    /// free to press together after a redundant weld has failed.
    pub fn remap(&self, slots: &[usize]) -> Self {
        Self {
            panels: self
                .panels
                .iter()
                .filter_map(|&(i, p)| {
                    let next = slots[i];
                    (next != usize::MAX).then_some((next, p))
                })
                .collect(),
            ..Default::default()
        }
    }

    pub fn rebuild(&mut self, stack: &Stack) {
        self.rows.clear();
        self.compliance.clear();
        if self.panels.len() < 2 {
            return;
        }
        // A remote brace does not bond the two facing tank walls.
        let mut linked: Vec<_> = stack
            .joints
            .iter()
            .filter(|j| j.strut_length == 0.)
            .map(|j| (j.child.min(j.parent), j.child.max(j.parent)))
            .collect();
        linked.sort_unstable();
        for (slot, &(a, p)) in self.panels.iter().enumerate() {
            for &(b, q) in &self.panels[slot + 1..] {
                let Some(span) = p.overlap(q) else {
                    continue;
                };
                if linked.binary_search(&(a, b)).is_ok() {
                    continue;
                }
                // Split the bearing stiffness between two end bands.
                // A metre of common tank wall takes 200 kN per mm.
                let stiffness = 2e8 * span.half;
                for (sign, gap) in [-1., 1.].into_iter().zip(span.gaps) {
                    let point = span.midpoint + span.axis * (sign * span.half);
                    self.rows.push(Normal {
                        ends: Ends {
                            a,
                            b,
                            ra: point - stack.members[a].center,
                            rb: point - stack.members[b].center,
                        },
                        normal: span.normal,
                        // The editor permits sub-mm fit tolerance. Never
                        // introduce a preload solely from that tolerance.
                        gap: gap.max(0.),
                        stiffness,
                    });
                }
            }
        }
        if self.rows.is_empty() {
            return;
        }
        // For each unit separating load recover motion at every wall.
        // These forces self-equilibrate, so no fuel or spin belongs in
        // the baked compliance. Include all redundant welds.
        let n = self.rows.len();
        let size = stack.joints.iter().map(|j| j.id + 1).max().unwrap_or(0);
        let history = vec![Set::default(); size];
        let mut welds = vec![0.; 6 * stack.links().1.len()];
        let mut motion = vec![Deflection::default(); stack.members.len()];
        let mut loads = vec![Loads::default(); stack.members.len()];
        self.compliance.reserve_exact(n * n);
        for (i, source) in self.rows.iter().enumerate() {
            loads.fill(Loads::default());
            source.ends.scatter(
                &mut loads,
                Loads {
                    force: source.normal,
                    ..Default::default()
                },
                1.,
            );
            stack.reactions(&mut loads, &history, &mut welds);
            stack.relative_poses(&loads, &history, &mut motion);
            for (j, target) in self.rows.iter().enumerate() {
                let movement = target.distance(&motion);
                self.compliance.push(if i == j {
                    movement + source.stiffness.recip()
                } else {
                    movement
                });
            }
        }
    }
}

impl Stack {
    pub(super) fn with_walls(mut self, mut walls: Walls) -> Self {
        walls.rebuild(&self);
        self.walls = walls;
        self
    }

    fn relative_poses(&self, loads: &[Loads], history: &[Set], motion: &mut [Deflection]) {
        for j in self.links().0.iter().rev() {
            let p = self.members[j.parent].center;
            let c = self.members[j.child].center;
            let travel = j.flexibility.displacement(loads[j.child]) + j.rest(&history[j.id]);
            motion[j.child] = motion[j.parent].shifted(c - p) + travel.shifted(c - j.socket);
        }
    }

    /// Read the actual elastic compression, including on a retained or
    /// released branch whose physical slots have been renumbered.
    pub(super) fn wall_energy(&self, pose: &[Deflection], stress: &mut Stress) {
        for row in &self.walls.rows {
            let (force, energy) = self.bearing(row, pose);
            stress.wall_force += force;
            stress.elastic_energy += energy;
        }
    }

    fn clearance(&self, row: &Normal, pose: &[Deflection]) -> f64 {
        let e = row.ends;
        let a = pose[self.members[e.a].id].at(e.ra);
        let b = pose[self.members[e.b].id].at(e.rb);
        row.gap + row.normal.dot(b - a)
    }

    fn bearing(&self, row: &Normal, pose: &[Deflection]) -> (f64, f64) {
        let compression = (-self.clearance(row, pose)).max(0.);
        let force = compression * row.stiffness;
        (force, 0.5 * force * compression)
    }

    /// A pressure shared by two pieces remains internal only if both
    /// pieces stay in the same connected component. On separation the
    /// external solver takes over at their current poses with no kick.
    pub(super) fn unseat(&self, pose: &[Deflection], masks: &[Slots]) -> f64 {
        let mut lost = 0.;
        for row in &self.walls.rows {
            if masks
                .iter()
                .any(|m| m.contains(row.ends.a) != m.contains(row.ends.b))
            {
                lost += self.bearing(row, pose).1;
            }
        }
        lost
    }

    /// Solve gap + (frame compliance + local indentation) * pressure >= 0
    /// with nonnegative pressures. Most flights never get past the gap
    /// check. A pressure change updates every residual along one dense row.
    #[inline(never)]
    pub(super) fn press(
        &self,
        loads: &mut [Loads],
        history: &[Set],
        q: &mut [f64],
        scratch: &mut [f64],
    ) -> bool {
        let walls = &self.walls;
        let n = walls.rows.len();
        let (force, gap) = scratch[..2 * n].split_at_mut(n);
        let mut motion = Scratch::new(self.members.len(), Deflection::default());
        self.relative_poses(loads, history, &mut motion);
        let mut closed = false;
        for (r, d) in walls.rows.iter().zip(&mut *gap) {
            *d = r.gap + r.distance(&motion);
            closed |= *d < 0.;
        }
        if !closed {
            return false;
        }
        force.fill(0.);
        for _ in 0..96 {
            let mut change = 0_f64;
            for (i, row) in walls.compliance.chunks_exact(n).enumerate() {
                if force[i] == 0. && gap[i] >= 0. {
                    continue;
                }
                let next = (force[i] - gap[i] / row[i]).max(0.);
                let delta = next - force[i];
                force[i] = next;
                if delta == 0. {
                    continue;
                }
                change = change.max((delta * row[i]).abs());
                for (r, c) in gap.iter_mut().zip(row) {
                    *r += delta * c;
                }
            }
            if change < 1e-9 {
                break;
            }
        }
        self.adjust(loads, history, q, force, 1.);
        true
    }

    /// The original load sweep already includes the weld reactions.
    /// Undo those first, add the wall pair loads once and close the
    /// weld loops again. After plastic flow a negative pass removes the
    /// old wall loads before recomputing compatibility at the new rest.
    pub(super) fn adjust(
        &self,
        loads: &mut [Loads],
        history: &[Set],
        q: &mut [f64],
        force: &[f64],
        sign: f64,
    ) {
        let (tree, extra) = self.links();
        if !extra.is_empty() {
            self.closure.apply(tree, loads, q, 1.);
        }
        let mut delta = Scratch::new(self.members.len(), Loads::default());
        for (r, &p) in self.walls.rows.iter().zip(force) {
            if p > 0. {
                r.ends.scatter(
                    &mut delta,
                    Loads {
                        force: r.normal,
                        ..Default::default()
                    },
                    p * sign,
                );
            }
        }
        self.gather(&mut delta);
        for j in tree {
            let r = &mut loads[j.child];
            let d = delta[j.child];
            r.force = r.force + d.force;
            r.torque = r.torque + d.torque;
        }
        if !extra.is_empty() {
            self.closure.enforce(tree, extra, loads, history, q);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::{Craft, structure::Structure};
    use crate::flight::Vec3;

    #[test]
    fn t03_tapered_bearing_returns_after_the_weld_breaks() {
        let craft = Craft::decode(include_str!("../examples/tapered-weld.craft")).unwrap();
        let site = craft.weld_sites()[0];
        let craft = craft.with_welds(vec![[1, 4], [1, 6]]).unwrap();
        let mut report = craft.check();
        let mut frame = Structure::new(&craft, &report);
        assert_eq!(frame.wall_loads(0).len(), 0);
        // Seven parts, followed by the two extra seams. Only the
        // first seam breaks. Both placement paths are still attached.
        frame.damage[7] = 1.;
        let cut = frame.failed_release(0);
        assert!(cut.components().is_empty());
        assert_eq!(frame.detach_failed(&mut report, 0, &cut), 0);
        let wall = frame.wall_loads(0).next().unwrap();
        assert_eq!(frame.wall_loads(0).len(), 1);
        assert_eq!(wall.slots, site.slots);
        assert!((wall.socket - site.socket).len() < 1e-7);
        let pressure = frame.stacks[0].walls.rows[0];
        assert!((pressure.normal - site.normal).len() < 1e-7);
        let gap = 0.01 * 17. / 290_f64.sqrt();
        assert!((pressure.gap - gap).abs() < 1e-7);
        let stages = report.stages().unwrap();
        let solve = |frame: &mut Structure, f: f64| {
            let mut loads = [Loads::default(); 7];
            pressure.ends.scatter(
                &mut loads,
                Loads {
                    force: pressure.normal,
                    ..Default::default()
                },
                -f,
            );
            frame.update(&stages, Vec3::ZERO, &mut loads, 0.)
        };
        assert_eq!(solve(&mut frame, 1000.).wall_force, 0.);
        let threshold = -1000. * pressure.gap / pressure.distance(&frame.pose);
        assert!(threshold > 1000.);
        assert_eq!(solve(&mut frame, -threshold).wall_force, 0.);
        assert_eq!(solve(&mut frame, 0.9 * threshold).wall_force, 0.);
        assert!(solve(&mut frame, 1.1 * threshold).wall_force > 0.);
    }

    #[test]
    fn t03_tank_walls_only_carry_compression_across_a_closed_gap() {
        let craft = Craft::decode("KSP7 0 BaBaDa 0,90,0,1,0,0,BaBa").unwrap();
        let mut report = craft.check();
        let mut frame = Structure::new(&craft, &report);
        let stages = report.stages().unwrap();
        let panel = &frame.stacks[0].walls;
        assert_eq!(panel.rows.len(), 2);
        let r = panel.rows[0];
        assert!((r.gap - 0.01).abs() < 1e-6);
        let k = r.stiffness;
        let bearing = |f: f64| {
            let mut loads = [Loads::default(); 5];
            r.ends.scatter(
                &mut loads,
                Loads {
                    force: r.normal,
                    ..Default::default()
                },
                -f,
            );
            loads
        };
        let solve =
            |frame: &mut Structure, f| frame.update(&stages, Vec3::ZERO, &mut bearing(f), 0.);
        let free = solve(&mut frame, 1000.);
        let compliance = -r.distance(&frame.pose) / 1000.;
        assert_eq!(free.wall_force, 0.);
        let touch = r.gap / compliance;
        for scale in [-1.2, 0.9, 1.05] {
            let applied = scale * touch;
            let stress = solve(&mut frame, applied);
            let force = ((applied * compliance - r.gap) / (compliance + 1. / k)).max(0.);
            eprintln!(
                "press {applied:.3} N, bearing {:.3} N, expected {force:.3} N",
                stress.wall_force
            );
            assert!((stress.wall_force - force).abs() < 1e-6);
            let wall = frame.wall_loads(0).next().unwrap();
            assert_eq!(wall.slots, [r.ends.a, r.ends.b]);
            assert_eq!(wall.newtons(), stress.wall_force);
            assert_eq!(
                matches!(wall.bands[0], WallBand::Bearing { .. }),
                scale > 1.
            );
            let travel = -r.distance(&frame.pose);
            assert!((travel - (applied - force) * compliance).abs() < 1e-10);
            let energy = 0.5 * ((applied - force) * travel + force * force / k);
            assert!((stress.elastic_energy - energy).abs() < 1e-6);
        }
        // A brief impact can engage the panel only partway through
        // a step. An exhausted pulse must not borrow future work.
        for (load, impulse, available) in [
            (1.05, 0., 0.),
            (0.9999, 10_000., 0.001),
            (0.9999, 10_000., 1.),
            (0.9999, 10_000., 50.),
            (0.9999, 10_000., 1e6),
        ] {
            let mut hit = frame.clone();
            let start = solve(&mut hit, load * touch);
            let mut tail = bearing(impulse).map(|w| crate::craft::structure::Impact {
                force: w.force,
                torque: w.torque,
                joules: 0.,
            });
            tail[r.ends.a].joules = available;
            let (s, h) = hit.respond(
                &stages,
                Vec3::ZERO,
                &[Loads::default(); 5],
                &mut tail,
                (1. / 960.).into(),
                |_, _| {},
            );
            let end = s.elastic_energy + s.damping_loss + s.plastic_energy + s.vibration_energy;
            let residual = end - start.elastic_energy - s.pulse_work;
            eprintln!(
                "budget {available} J, wall {:.4}->{:.4} N, work {:.9}, residual {residual:.3e}, h {h}",
                start.wall_force, s.wall_force, s.pulse_work
            );
            assert!((h - 1. / 960.).abs() < 1e-12);
            assert!(residual.abs() < 1e-8);
            assert_eq!(s.wall_force > 0., available >= 1.);
            assert_eq!(hit.wall_loads(0).next().unwrap().newtons(), s.wall_force);
            assert!(s.pulse_work <= available + 1e-9);
            if available <= 50. {
                assert!((s.pulse_work - available).abs() < 1e-8);
            }
            let left = tail[r.ends.a].joules;
            assert!((s.pulse_work + s.pulse_loss + left - available).abs() < 1e-8);
        }
        let pressure = solve(&mut frame, 1.05 * touch).wall_force;
        frame.damage[3] = 1.;
        let cut = frame.failed_release(0);
        assert!(
            (cut.energy - frame.history[3].elastic - 0.5 * pressure * pressure / k).abs() < 1e-9
        );
        let branch = frame.component(0, &cut.components()[0]);
        assert!(branch.stacks[0].walls.rows.is_empty());
        frame.detach_failed(&mut report, 0, &cut);
        assert!(frame.stacks[0].walls.rows.is_empty());
        let welded = craft.with_welds(vec![[1, 4]]).unwrap();
        let mut report = welded.check();
        let mut frame = Structure::new(&welded, &report);
        assert!(frame.stacks[0].walls.rows.is_empty());
        frame.damage[5] = 1.;
        let cut = frame.failed_release(0);
        assert!(cut.components().is_empty());
        frame.detach_failed(&mut report, 0, &cut);
        assert_eq!(frame.stacks[0].walls.rows.len(), 2);
        assert!(solve(&mut frame, 1.05 * touch).wall_force > 0.);
    }
}
