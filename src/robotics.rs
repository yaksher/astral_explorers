//! Powered positioning joints. Each finite step is a locked configuration
//! of the ordinary airframe. The output face drives a whole connected branch
//! and the reaction turn is computed about the common centre of mass.
use super::*;
use crate::encounter::{self, Path};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum DriveStatus {
    Locked,
    Moving,
    NoPower,
    Blocked,
    Disabled,
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(super) struct Drive {
    id: usize,
    position: f64,
    target: f64,
    status: DriveStatus,
}

impl Drive {
    pub fn install(report: &Report) -> Vec<Self> {
        report
            .instances()
            .iter()
            .enumerate()
            .filter(|(_, p)| p.part.robotic())
            .map(|(id, _)| Self {
                id,
                position: 0.,
                target: 0.,
                status: DriveStatus::Locked,
            })
            .collect()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct JointReading {
    pub id: usize,
    pub part: Part,
    pub position: f64,
    pub target: f64,
    pub status: DriveStatus,
}

impl JointReading {
    /// SI travel, including the quarter turn of the folding plate.
    pub fn travel(self) -> f64 {
        self.position * stroke(self.part)
    }
}

fn stroke(part: Part) -> f64 {
    match part {
        Part::Slew => TAU * 0.5,
        Part::Elbow => TAU * 0.25,
        _ => 1.,
    }
}

struct Step {
    ids: Slots,
    base: usize,
    head: usize,
    pivot: Vec3,
    change: Deflection,
    pose: PartPose,
}

impl Flight {
    fn drive_slot(&self, id: usize) -> Option<usize> {
        (0..self.display_group().instances.len()).find(|&i| self.hardware_id(i) == id)
    }

    pub fn joints(&self) -> impl Iterator<Item = JointReading> + '_ {
        self.drives.iter().filter_map(|d| {
            let slot = self.drive_slot(d.id)?;
            let part = self.display_group().instances[slot].part;
            Some(JointReading {
                id: d.id,
                part,
                position: d.position,
                target: d.target,
                status: d.status,
            })
        })
    }

    pub(super) fn driving(&self) -> bool {
        self.drives
            .iter()
            .any(|d| d.status == DriveStatus::Moving && self.drive_slot(d.id).is_some())
    }

    /// Goals are absolute percentages of the stroke. None applies the brake.
    pub(crate) fn command_joint(&mut self, id: usize, goal: Option<u8>) -> bool {
        if self.status == Status::Pad
            || self.docked()
            || self.eva().is_some()
            || !self.has_control()
            || self.blacked_out()
            || goal.is_some_and(|x| x > 100)
            || self.drive_slot(id).is_none()
        {
            return false;
        }
        let Some(d) = self.drives.iter_mut().find(|d| d.id == id) else {
            return false;
        };
        d.target = goal.map_or(d.position, |v| f64::from(v) / 100.);
        d.status = if d.target == d.position {
            DriveStatus::Locked
        } else {
            DriveStatus::Moving
        };
        true
    }

    fn joint_step(&self, base: usize, amount: f64) -> Option<Step> {
        let head = base.checked_sub(1)?;
        let row = self.stages.len() - 1;
        let parts = &self.group(row).instances;
        if parts[base].column != parts[head].column || !parts[head].part.axial() {
            return None;
        }
        let ids = self.structure.branch(row, base, head)?;
        let part = parts[base];
        let rest = self
            .structure
            .rig
            .get(self.hardware_id(base))
            .copied()
            .unwrap_or(PartPose::IDENTITY);
        let vector = |[x, y, z]: [f32; 3]| Vec3::new(x.into(), y.into(), z.into());
        let top = rest.point(vector(part.transform().point([0.; 3])));
        let direction = |v| rest.direction(vector(part.direction(v))).normalized();
        let bore = direction([0., 1., 0.]);
        let (pivot, axis) = if part.part == Part::Elbow {
            // The pin lies on the +X edge. A positive stroke lifts the
            // opposite rim away from the base and swings toward +X.
            (
                top + direction([1., 0., 0.]) * f64::from(part.width()) * 0.5,
                direction([0., 0., -1.]),
            )
        } else {
            (top, bore)
        };
        let travel = stroke(part.part) * amount;
        let (pose, change) = if part.part == Part::Ram {
            (
                PartPose::IDENTITY.translated(axis * travel),
                Deflection {
                    translation: axis * travel,
                    ..Default::default()
                },
            )
        } else {
            (
                PartPose::IDENTITY.rotated_about(pivot, axis, travel),
                Deflection {
                    rotation: axis * travel,
                    ..Default::default()
                },
            )
        };
        Some(Step {
            ids,
            base,
            head,
            pivot,
            pose,
            change,
        })
    }

    /// Cast the output side against the rest of the vehicle about the
    /// actual pin. A coplanar bearing at t=0 may rotate or open freely.
    fn self_clear(&self, step: &Step) -> bool {
        let hull = &self.ground.hulls[self.stages.len() - 1];
        let path = |s: &contact::Solid, moving: bool| {
            let piece = hull.member_piece(s, self.gear).deformed(hull.pose(s.slot));
            Path {
                piece: piece.placed(step.pivot, |v| v),
                center: step.pivot,
                spin: if moving {
                    step.change.rotation
                } else {
                    Vec3::ZERO
                },
                velocity: if moving {
                    step.change.translation
                } else {
                    Vec3::ZERO
                },
            }
        };
        let on = |s: &contact::Solid| step.ids.contains(hull.id(s.slot));
        for a in hull.solids().iter().filter(|s| on(s)) {
            let p = path(a, true);
            for b in hull.solids().iter().filter(|s| !on(s)) {
                if b.slot == step.base && a.slot == step.head && hull.shaft(a) {
                    continue;
                }
                let q = path(b, false);
                if (a.slot == step.head && b.slot == step.base)
                    || encounter::support(p, q, 1e-6).is_some()
                {
                    let old = encounter::support(p, q, 0.).map_or(0., |(_, gap)| gap);
                    if encounter::support(p.at(1.), q, 0.).is_some_and(|(_, gap)| gap < old - 2e-5)
                    {
                        return false;
                    }
                } else if !matches!(encounter::sweep(p, q, 1.), encounter::Sweep::Clear) {
                    return false;
                }
            }
        }
        true
    }
}

impl Flight {
    fn surface_clear(&self, step: &Step, turn: Vec3) -> bool {
        let props = self.airframe.properties(&self.stages);
        let hull = &self.ground.hulls[self.stages.len() - 1];
        if self.center_altitude() > crate::terrain::MAX_HEIGHT + hull.radius(props.center) + 3. {
            return true;
        }
        let mut trial = hull.clone();
        let mut rig = self.structure.rig.clone();
        rig.resize(self.structure.poses().len(), PartPose::IDENTITY);
        for id in step.ids.iter() {
            rig[id] = rig[id].then(step.pose);
        }
        trial.articulate(self.structure.poses(), &rig);
        let mut attitude = self.attitude.clone();
        let mut center = props.center;
        if !self.grounded() {
            attitude.basis = attitude.basis.turn(turn);
            let mut airframe = self.airframe.clone();
            trial.update_sites(&mut airframe, self.stages.len() - 1);
            center = airframe.properties(&self.stages).center;
        }
        let after = Sweep::new(
            &trial,
            &self.terrain,
            center,
            &attitude,
            self.gear,
            props.inertia,
            None,
        );
        let old_gap = self.sweep(props, None).gap(self.arc(), 0.);
        after.gap(self.arc(), 0.) >= old_gap.min(0.) - 1e-6
    }

    fn position_joint(&mut self, d: &mut Drive, dt: f64) -> DriveStatus {
        use DriveStatus::*;
        let Some(base) = self.drive_slot(d.id) else {
            return Disabled;
        };
        if self.docked()
            || self.eva().is_some()
            || self.blacked_out()
            || self.status == Status::Crashed
            || self.overheated(base)
            || self.jammed(base)
            || self.ground.loss[d.id] >= 1.
        {
            return Disabled;
        }
        let e = self.electricity();
        if !e.control || e.charge <= 1e-8 {
            return NoPower;
        }
        // Rate drives with finite travel. The battery pays in proportion
        // to distance, even on a final fractional tick or a reversal.
        let part = self.display_group().instances[base].part;
        let (seconds, cost) = match part {
            Part::Slew => (4., 5.),
            Part::Elbow => (3., 6.),
            _ => (2.5, 8.),
        };
        let distance = d.target - d.position;
        let limit = (dt / seconds).min(e.charge / cost);
        let amount = distance.clamp(-limit, limit);
        let Some(step) = self.joint_step(base, amount) else {
            return Blocked;
        };
        if !self.self_clear(&step) {
            return Blocked;
        }
        let before = self.airframe.properties(&self.stages);
        let angular = self.structure.stroke_momentum(
            &self.stages,
            &step.ids,
            before.center,
            step.pivot,
            step.change,
        );
        let turn = self
            .attitude
            .basis
            .world(before.inertia.inverse.apply(angular))
            * -1.;
        if !self.surface_clear(&step, turn) {
            return Blocked;
        }
        self.structure.reposition_branch(&step.ids, step.pose);
        self.layout.routing.redirect(&step.ids, step.pose);
        for (row, stage) in self.stages.iter_mut().enumerate() {
            let hull = &mut self.ground.hulls[row];
            hull.articulate(self.structure.poses(), &self.structure.rig);
            hull.update_sites(&mut self.airframe, row);
            self.layout.routing.update(row, stage);
        }
        if self.ground.stationary().is_some() {
            let next = self.airframe.properties(&self.stages);
            self.ground.shift_anchor(next.center - before.center);
        } else if !self.grounded() {
            // Internal motion cannot translate the barycentre or change
            // inertial angular momentum. Counter-rotate the free base.
            self.attitude.basis = self.attitude.basis.turn(turn);
        }
        self.draw_drive(&e, amount.abs() * cost, dt);
        self.coast = None;
        d.position += amount;
        if distance.abs() <= limit {
            d.position = d.target;
            Locked
        } else {
            Moving
        }
    }

    pub(super) fn advance_drives(&mut self, dt: f64) {
        if dt <= 0. {
            return;
        }
        for index in 0..self.drives.len() {
            let mut d = self.drives[index];
            if d.status != DriveStatus::Moving {
                continue;
            }
            d.status = self.position_joint(&mut d, dt);
            self.drives[index] = d;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build(parts: &[Part]) -> Craft {
        let mut c = Craft::empty();
        for &part in parts {
            c.insert(part, c.stack_len()).unwrap();
        }
        c
    }
    fn fly(c: &Craft) -> Flight {
        let mut f = Flight::try_new(c).unwrap();
        f.orbit_test();
        f.set_sas(false);
        f
    }
    fn base() -> Part {
        Part::from_code(752).unwrap()
    }

    #[test]
    fn free_payload_turns_about_its_pin_without_changing_spin_momentum() {
        for part in [Part::Slew, Part::Elbow, Part::Ram] {
            let c = build(&[Part::Ballast, part, base()]);
            let mut f = fly(&c);
            let before = f.collider(0);
            let at = before.hull.member(0).1;
            let right = before.hull.member_right(0);
            let charge = f.electricity().charge;
            let (mass, spin, orientation) = (f.mass(), f.angular_momentum(), f.attitude.basis);
            let goal = f.joint_step(1, 1.).unwrap().pose;
            assert!(f.command_joint(1, Some(100)));
            assert_eq!(f.time_warp_limit(), (1., "Robotics"));
            f.step_to(4.5);
            let d = f.joints().next().unwrap();
            assert_eq!(d.status, DriveStatus::Locked, "{d:?}");
            assert_eq!(d.position, 1.);
            let v = f.collider(0);
            assert!((v.hull.member(0).1 - goal.point(at)).len() < 1e-6);
            assert!((v.hull.member_right(0) - goal.direction(right)).len() < 1e-6);
            assert!(
                f.angular_momentum().len() < 1e-7 && (spin - f.angular_momentum()).len() < 1e-7
            );
            assert_eq!(f.mass(), mass);
            assert!(f.electricity().charge < charge - 4.);
            if part != Part::Ram {
                assert_ne!(orientation, f.attitude.basis);
            }
            assert!(f.command_joint(1, Some(0)));
            f.step_to(9.);
            assert!((f.collider(0).hull.member(0).1 - at).len() < 1e-6);
            assert!((f.attitude.basis.nose - orientation.nose).len() < 1e-4);
        }
    }

    #[test]
    fn ram_preserves_the_parked_base_and_holds_on_power_loss() {
        let mut f = Flight::try_new(&build(&[Part::Ballast, Part::Ram, base()])).unwrap();
        f.launch();
        f.park_on_hardware();
        let anchor = |f: &Flight| {
            let view = f.collider(0);
            f.body.rotation().carry(
                view.pos - f.body.position(f.time)
                    + view.basis.world(view.hull.member(2).1 - view.props.center),
                -f.time,
            )
        };
        let p = anchor(&f);
        assert!(f.command_joint(1, Some(100)));
        f.step_to(3.);
        assert_eq!(f.joints().next().unwrap().position, 1.);
        assert!((anchor(&f) - p).len() < 1e-6);
        f.bus.drain_test();
        assert!(f.command_joint(1, Some(0)));
        f.step_to(4.);
        let d = f.joints().next().unwrap();
        assert_eq!((d.status, d.position), (DriveStatus::NoPower, 1.));
    }

    #[test]
    fn cross_braced_output_locks_without_damaging_the_strut() {
        let c = build(&[Part::Tank, Part::Elbow, Part::Tank, base()]);
        let parts = c.check();
        let foot = |i: usize| {
            let [x, y, z] = parts.instances()[i].point([0., -0.7, 0.625]);
            Vec3::new(x.into(), y.into(), z.into())
        };
        let c = c.with_strut([0, 2], [foot(0), foot(2)]).unwrap();
        let mut f = fly(&c);
        assert!(f.command_joint(1, Some(100)));
        f.step_to(0.2);
        let d = f.joints().next().unwrap();
        assert_eq!((d.status, d.position), (DriveStatus::Blocked, 0.));
        assert_eq!(f.stress.damage, 0.);
    }

    #[test]
    fn staged_robot_keeps_deployed_pose_on_either_side_of_a_cut() {
        for loose in [false, true] {
            let (parts, id, payload) = if loose {
                (
                    [
                        Part::Capsule,
                        Part::Split,
                        Part::Ballast,
                        Part::Ram,
                        Part::Tank,
                    ],
                    3,
                    2,
                )
            } else {
                (
                    [Part::Ballast, Part::Ram, base(), Part::Split, Part::Tank],
                    1,
                    0,
                )
            };
            let mut f = fly(&build(&parts));
            assert!(f.command_joint(id, Some(90)));
            f.step_to(2.5);
            let at = |body: usize, f: &Flight| {
                let v = f.collider(body);
                let i = (0..v.hull.damage.len())
                    .find(|&s| v.hull.member(s).0 == Part::Ballast)
                    .unwrap();
                v.pos + v.basis.world(v.hull.member(i).1 - v.props.center)
            };
            assert_eq!(f.joints().next().unwrap().position, 0.9);
            let before = at(0, &f);
            let start = f.part_poses()[payload].point(Vec3::ZERO);
            assert!((start.y - 0.9).abs() < 1e-7);
            let mass = f.mass();
            assert!(f.stage());
            assert_eq!(f.joints().count(), usize::from(!loose));
            let after = at(usize::from(loose), &f);
            assert!((after - before).len() < 1e-6, "{before:?} {after:?}");
            assert!((mass - f.mass() - f.debris[0].mass()).abs() < 1e-8);
        }
    }

    #[test]
    fn oversized_fold_stalls_when_the_payload_reaches_the_lower_stage() {
        let wide = Part::from_code(753).unwrap();
        let mut f = fly(&build(&[wide, Part::Elbow, wide]));
        assert!(f.command_joint(1, Some(100)));
        f.step_to(3.5);
        let d = f.joints().next().unwrap();
        assert_eq!(d.status, DriveStatus::Blocked, "{d:?}");
        assert!(d.position > 0. && d.position < 0.5);
        assert!(f.command_joint(1, Some(0)));
        f.step_to(7.);
        assert_eq!(f.joints().next().unwrap().position, 0.);
    }
}
