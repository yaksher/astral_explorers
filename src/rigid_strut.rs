//! A rigid strut is a massless frame member between two fixed anchors.
//! Evaluate both end twists at the midpoint so the existing six-axis
//! solver transfers balanced forces and moments, even on a long diagonal.
use super::*;
use crate::craft::Strut;

const ROD: Section = Section {
    axial: 2.0e9,
    shear: 6.0e8,
    bend: 2.5e7,
    twist: 1.5e7,
};

pub(super) fn attach(order: &mut Vec<Joint>, struts: &[Strut], parts: &[Instance]) {
    // Propagate each end toward the root in the leaves-first sweep.
    // They cancel at their common ancestor, excluding any upstream cut
    // carrying the entire brace away intact.
    let tree = parts.len() - 1;
    let mut active = vec![false; parts.len()];
    for strut in struts {
        let [parent, child] = strut.slots;
        active[parent] = true;
        active[child] = true;
        let mut release = None;
        for j in &order[..tree] {
            if std::mem::take(&mut active[j.child]) {
                active[j.parent] ^= true;
                release = release.max(j.release);
            }
        }
        let [a, b] = strut.points(parts);
        let normal = (b - a).normalized();
        let arm = (b - a) * 0.5;
        // Two half beams in series with the reinforced end fittings.
        // Equal and opposite bending couplings cancel at the midpoint.
        let shell = Compliance::socket(normal, 0.5);
        let flexibility = shell + Compliance::beam(arm, ROD) + Compliance::beam(arm * -1., ROD);
        let extension = flexibility.displacement(Loads {
            force: normal * Strut::TENSION,
            torque: Vec3::ZERO,
        });
        order.push(Joint {
            id: order.len() + 1,
            reversed: false,
            continuous: false,
            stack_separator: false,
            reseated: false,
            child,
            parent,
            part: parts[child].part,
            release,
            socket: (a + b) * 0.5,
            normal,
            strut_length: (b - a).len(),
            inv_force: 1. / 120_000.,
            inv_moment: 1. / 60_000.,
            flexibility,
            shell,
            limits: Limits {
                lever: 0.2,
                jam: f64::INFINITY,
                fracture: 3. * extension.translation.len(),
            },
            wall_scale: (2_500_000_f64).powi(-2),
            mount_crush: 0.,
        });
    }
}

impl Joint {
    pub(super) fn strut_points(&self) -> Option<[Vec3; 2]> {
        (self.strut_length > 0.).then(|| {
            let half = self.normal * (0.5 * self.strut_length);
            [self.socket - half, self.socket + half]
        })
    }

    pub(super) fn anchor(&self, slot: usize) -> Vec3 {
        match self.strut_points() {
            Some(points) => points[usize::from(slot == self.installed_slots()[1])],
            None => self.socket,
        }
    }

    // Rupture at three times elastic yield travel in either direction.
    // Keep the same elastic stiffness under push and pull.
    pub(super) fn strut_travel(&self, mut d: Deflection) -> Deflection {
        let axis = self.normal.dot(d.translation);
        let extension = if self.reversed { -axis } else { axis };
        if extension < 0. {
            d.translation =
                d.translation + self.normal * (axis * (Strut::TENSION / Strut::COMPRESSION - 1.));
        }
        d
    }

    pub(super) fn strut_sections_squared(&self, load: Loads) -> [f64; 3] {
        // This wrench acts on the first anchor in installed order.
        let axial = self.normal.dot(load.force);
        let limit = if axial < 0. {
            Strut::COMPRESSION
        } else {
            Strut::TENSION
        };
        let shear = self.normal.cross(load.force);
        let moment = |m: Vec3| m.dot(m) * self.inv_moment.powi(2);
        let rod = (axial / limit).powi(2)
            + shear.dot(shear) * self.inv_force.powi(2)
            + moment(load.torque);
        // A transverse force also bends the feet. Evaluate the actual
        // couple on each patch rather than rating only the midpoint.
        let arm = shear * (0.5 * self.strut_length);
        let direct = load.force.dot(load.force) * self.wall_scale;
        [
            rod,
            direct + moment(load.torque + arm),
            direct + moment(load.torque - arm),
        ]
    }
}

impl Structure {
    pub fn struts(&self, row: usize) -> impl Iterator<Item = ([usize; 2], [Vec3; 2])> + Clone + '_ {
        self.stacks[row].joints.iter().filter_map(|j| {
            let points = j.strut_points()?;
            (self.damage[j.id] < 1.).then(|| (j.installed_slots(), points))
        })
    }

    // A brace can carry a booster after its rail fails. It must not,
    // however, leave a piece of the core hanging from a booster that will
    // drop on a later command. Check the retained layouts after a break.
    pub(super) fn release_unsupported_struts(&mut self, row: usize) {
        let stack = &self.stacks[row];
        let quick = |j: &Joint| j.strut_length > 0. && j.release.is_some();
        if !stack.joints.iter().any(quick) {
            return;
        }
        let bare = Release::partition(stack, &self.history, |j| {
            quick(j) || self.damage[j.id] >= 1.
        });
        // Start with the final stage. Each larger layout then sees any
        // releases needed by the smaller one. Keep the stranded section's
        // own boosters and internal braces together when it breaks away.
        for future in &self.stacks[..row] {
            let lost = Release::partition(future, &self.history, |j| self.damage[j.id] >= 1.).lost;
            if lost.is_empty() {
                continue;
            }
            let mut stranded = Slots::new();
            for (slot, member) in stack.members.iter().enumerate() {
                if lost.contains(member.id) {
                    stranded.insert(slot);
                }
            }
            for component in bare.components() {
                if component.intersects(&stranded) {
                    stranded |= component;
                }
            }
            for j in stack.joints.iter().filter(|j| quick(j)) {
                if stranded.contains(j.child) != stranded.contains(j.parent) {
                    self.damage[j.id] = 1.;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brace(craft: &Craft, slots: [usize; 2]) -> Craft {
        let parts = craft.layout();
        let points = slots.map(|slot| {
            let part = parts[slot];
            vector(part.center()) + Vec3::Z * f64::from(part.part.spec().width * 0.5)
        });
        craft.with_strut(slots, points).unwrap()
    }

    #[test]
    fn strut_holds_a_booster_after_rail_failure_until_the_commanded_cut() {
        let craft = brace(
            &Craft::decode("KSP7 0 FaHa 0,90,0,1,1,0,Ga").unwrap(),
            [0, 3],
        );
        let mut report = craft.check();
        let mut frame = Structure::new(&craft, &report);
        frame.damage[2] = 1.;
        let cut = frame.failed_release(1);
        assert!(cut.components().is_empty());
        assert_eq!(frame.detach_failed(&mut report, 1, &cut), 0);
        assert_eq!(frame.struts(1).count(), 1);
        assert_eq!(frame.stage_release(1).components(), [0b1100]);
    }

    #[test]
    fn strut_shares_ignition_load_without_becoming_an_engine_mount() {
        let bare = Craft::decode("KSP7 0 BaDa").unwrap();
        let craft = brace(&bare, [0, 1]);
        let total = bare.ignition_loads().joints[0].force;
        let loads = craft.ignition_loads();
        let [mount, strut] = loads.joints[..] else {
            panic!("expected parallel links")
        };
        assert!(matches!(mount.actuator, Actuator::Margin(_)));
        assert_eq!(strut.actuator, Actuator::Passive);
        assert!(strut.strut.is_some() && !strut.weld);
        assert!(strut.force.dot(strut.normal) < 0.);
        assert!(mount.force.len() < total.len());
        assert!((total - mount.force - strut.force).len() < 1e-7);
        assert_eq!(
            loads.alternate_path(0).unwrap().next().unwrap().strut,
            strut.strut
        );
    }

    #[test]
    fn high_slot_strut_opens_only_across_the_cut() {
        // The first brace spans the separator, while the second stays with
        // the detached column. Their slots straddle the former byte boundary.
        let craft = Craft::decode(&format!(
            "KSP9 0 {}EaBaBaBa@255,261,0,0,0,0,0,0 261,263,0,0,0,0,0,0",
            "Ba".repeat(260)
        ))
        .unwrap();
        let mut frame = Structure::new(&craft, &craft.check());
        let branch = (260..264).collect::<Slots>();
        assert_eq!(
            frame.stage_release(1).components(),
            std::slice::from_ref(&branch)
        );
        frame.damage[260] = 1.;
        // Losing the separator alone leaves the cross-stage brace intact.
        assert!(frame.failed_release(1).components().is_empty());
        let cross = frame.stacks[1]
            .joints
            .iter()
            .find(|j| j.strut_length > 0. && j.release.is_some())
            .unwrap()
            .id;
        frame.damage[cross] = 1.;
        let broken = frame.failed_release(1);
        assert_eq!(broken.components(), std::slice::from_ref(&branch));
        let tail = frame.component(1, &branch);
        assert_eq!(
            tail.struts(0).map(|(slots, _)| slots).collect::<Vec<_>>(),
            [[1, 3]]
        );
    }

    #[test]
    fn strut_push_and_pull_after_rerooting_static_and_transient() {
        // Break the lower tank's original mount. Its only remaining
        // support runs backwards through the diagonal to the side tank.
        let craft = brace(
            &Craft::decode("KSP7 0 BaBa 0,90,0,1,0,0,Ba").unwrap(),
            [1, 2],
        );
        let mut report = craft.check();
        let mut frame = Structure::new(&craft, &report);
        assert!(frame.alternate_path(0, 0).is_some());
        frame.damage[1] = 1.;
        let cuts = frame.failed_release(0);
        frame.cut_feeds(&mut report, 0);
        assert_eq!(frame.detach_failed(&mut report, 0, &cuts), 0);
        assert!(
            frame.stacks[0]
                .joints
                .iter()
                .any(|j| j.strut_length > 0. && j.reversed)
        );
        assert_eq!(frame.feed_paths(0).unwrap().count(), 1);
        let mut stages = [Stage::new(false, false)];
        stages[0].resize(3);
        let ([i, j], [a, b]) = frame.struts(0).next().unwrap();
        assert_eq!([i, j], [1, 2]);
        let axis = (b - a).normalized();
        // Equal, opposite loads along the actual line of the feet.
        for (force, utilization, broken) in [
            (-400_000., 2., false),
            (400_000., 0.2, false),
            (-610_000., 3.05, true),
            (1_900_000., 0.95, false),
            (6_100_000., 3.05, true),
        ] {
            let mut trial = frame.clone();
            let mut loads = [Loads::default(); 3];
            for (slot, point, sign) in [(i, a, -1.), (j, b, 1.)] {
                let f = axis * (sign * force);
                loads[slot] = Loads {
                    force: f,
                    torque: (point - vector(report.instances()[slot].center())).cross(f),
                };
            }
            let mut scratch = loads;
            let stress = trial.update(&stages, Vec3::ZERO, &mut scratch, 0.);
            let reaction = trial.reactions(0).find(|j| j.strut.is_some()).unwrap();
            assert!((reaction.force.dot(axis) - force).abs() < 1e-6);
            assert!((reaction.fitting_ratio - utilization).abs() < 1e-9);
            assert_eq!(reaction.actuator, Actuator::Passive);
            assert_eq!(stress.damage == 1., broken);
            assert_eq!(trial.struts(0).count(), usize::from(!broken));
            if broken {
                assert_eq!(trial.failed_release(0).components(), [Slots::one(i)]);
                continue;
            }
            // Hold the equilibrium during a pulse step. Compression at
            // 400 kN must buckle plastically while the same pull stays elastic.
            let (dynamic, _) = trial.respond(
                &stages,
                Vec3::ZERO,
                &loads,
                &mut [Impact::default(); 3],
                RESPONSE_STEP.into(),
                |_, _| {},
            );
            assert!((dynamic.utilization - utilization).abs() < 1e-9);
            assert_eq!(dynamic.damage > 0., force < 0.);
            assert_eq!(dynamic.plastic_energy > 0., force < 0.);
        }
    }

    #[test]
    fn struts_release_across_radial_cuts_and_stay_on_the_same_branch() {
        let mut craft = Craft::decode("KSP7 0 BaBaDa 0,90,0,2,1,0,BaBa").unwrap();
        for slots in [[1, 4], [4, 5], [4, 7]] {
            craft = brace(&craft, slots);
        }
        let mut report = craft.check();
        let mut frame = Structure::new(&craft, &report);
        assert_eq!(frame.struts(1).count(), 3);
        assert_eq!(frame.struts(0).count(), 0);
        for (i, state) in frame.history[9..].iter_mut().enumerate() {
            state.elastic = (1 << i) as f64;
        }
        let cut = frame.stage_release(1);
        assert_eq!(cut.components(), [7 << 3, 7 << 6]);
        assert_eq!(cut.energy, 5.);
        let debris = frame.component(1, &cut.components()[0]);
        assert_eq!(debris.struts(0).next().unwrap().0, [1, 2]);
        assert_eq!(debris.struts(0).count(), 1);
        assert_eq!(debris.history.last().unwrap().elastic, 2.);
        // A broken upper mount cannot leave its hardware suspended from
        // a booster which disappears from the next flight layout.
        frame.damage[1] = 1.;
        let failed = frame.failed_release(1);
        assert_eq!(failed.components(), [0b110]);
        assert_eq!(frame.detach_failed(&mut report, 1, &failed), 2);
        assert_eq!(frame.stage_release(1).components(), [7 << 1, 7 << 4]);
    }
}
