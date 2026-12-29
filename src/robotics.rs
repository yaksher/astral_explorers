//! Powered positioning joints. Each finite step is a locked configuration
//! of the ordinary airframe. The output face drives a whole connected branch
//! and the reaction turn is computed about the common centre of mass.
use super::*;
use crate::encounter::{self, Path};

#[path = "drive_sweep.rs"]
mod clearance;
pub use clearance::{JointTravel, MountTravel};

#[cfg(test)]
#[path = "motor_fixture.rs"]
mod motor_fixture;

const BEARING_SLOP: f64 = 2e-5;

// Joint commands carry a u32. The low bits are the permanent physical
// member ordinal. Reserve the high bit for the second axis on that member.
const PITCH: usize = 1 << 31;
const SWIVEL_ZERO: f64 = 0.5;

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
    // Relative speed along the guide (m/s) or about the pin (rad/s).
    rate: f64,
    target: f64,
    status: DriveStatus,
}

impl Drive {
    pub fn install(report: &Report) -> Vec<Self> {
        let mut drives = Vec::new();
        let locked = |id, position| Self {
            id,
            position,
            rate: 0.,
            target: position,
            status: DriveStatus::Locked,
        };
        for (id, member) in report.instances().iter().enumerate() {
            if member.part == Part::Turret {
                drives.push(locked(id, SWIVEL_ZERO));
                drives.push(locked(id | PITCH, 0.));
            } else if member.part.robotic() {
                drives.push(locked(id, 0.));
            }
        }
        drives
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
    pub fn part_id(self) -> usize {
        self.id & !PITCH
    }

    pub fn label(self) -> &'static str {
        match self.part {
            Part::Turret if self.id & PITCH != 0 => "Pitch",
            Part::Turret => "Swivel",
            _ => &self.part.spec().label,
        }
    }

    /// SI travel, including the quarter turn of the folding plate.
    pub fn travel(self) -> f64 {
        let zero = if self.part == Part::Turret && self.id & PITCH == 0 {
            SWIVEL_ZERO
        } else {
            0.
        };
        (self.position - zero) * stroke(self.part, self.id)
    }
}

fn stroke(part: Part, id: usize) -> f64 {
    match part {
        Part::Turret if id & PITCH != 0 => TAU * 0.25,
        Part::Turret => TAU,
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
    down: Vec3,
    change: Deflection,
    pose: PartPose,
}

#[derive(Debug)]
enum DriveLock {
    NoOutput,
    Braced,
}

impl Step {
    // The same output branch and pin geometry drive the flight motor
    // and the static inspection of a particular staging row.
    fn axial(
        group: &Group,
        structure: &Structure,
        row: usize,
        base: usize,
        member: usize,
        amount: f64,
    ) -> Result<Self, DriveLock> {
        let head = base.checked_sub(1).ok_or(DriveLock::NoOutput)?;
        let parts = &group.instances;
        if parts[base].column != parts[head].column || !parts[head].part.axial() {
            return Err(DriveLock::NoOutput);
        }
        let ids = structure.branch(row, base, head).ok_or(DriveLock::Braced)?;
        let part = parts[base];
        let rest = structure
            .rig
            .get(member)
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
        let travel = stroke(part.part, member) * amount;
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
        Ok(Self {
            ids,
            base,
            head,
            pivot,
            down: bore * -1.,
            pose,
            change,
        })
    }

    fn mount(
        group: &Group,
        structure: &Structure,
        row: usize,
        base: usize,
        id: usize,
        pitch: f64,
        amount: f64,
    ) -> Result<Self, DriveLock> {
        // A ball mount moves its own shell and bore. A second attachment
        // (including a brace) locks it to the surrounding assembly.
        let mut seams = structure
            .attachments(row)
            .filter(|&(a, b, _)| a == base || b == base);
        seams.next().ok_or(DriveLock::NoOutput)?;
        if seams.next().is_some() {
            return Err(DriveLock::Braced);
        }
        let part = group.instances[base];
        let member = id & !PITCH;
        let rest = structure
            .rig
            .get(member)
            .copied()
            .unwrap_or(PartPose::IDENTITY);
        let vector = |[x, y, z]: [f32; 3]| Vec3::new(x.into(), y.into(), z.into());
        let pivot = rest.point(vector(part.center()));
        let axis = if id & PITCH != 0 {
            // The trunnion turns with the swivel.
            rest.direction(vector(part.direction([1., 0., 0.])))
        } else {
            // Undo the current elevation to recover the pedestal normal
            // even when the whole assembly rides on another powered joint.
            let (s, c) = (pitch * stroke(part.part, member | PITCH)).sin_cos();
            rest.direction(
                vector(part.direction([0., 1., 0.])) * s + vector(part.direction([0., 0., 1.])) * c,
            )
        }
        .normalized();
        let travel = stroke(part.part, id) * amount;
        Ok(Self {
            ids: Slots::one(member),
            base,
            head: base,
            pivot,
            down: axis * -1.,
            pose: PartPose::IDENTITY.rotated_about(pivot, axis, travel),
            change: Deflection {
                rotation: axis * travel,
                ..Default::default()
            },
        })
    }

    fn path(&self, hull: &contact::Hull, gear: Gear, s: &contact::Solid, moving: bool) -> Path {
        let piece = hull.member_piece(s, gear).deformed(hull.pose(s.slot));
        Path {
            piece: piece.placed(self.pivot, |v| v),
            center: self.pivot,
            spin: if moving {
                self.change.rotation
            } else {
                Vec3::ZERO
            },
            velocity: if moving {
                self.change.translation
            } else {
                Vec3::ZERO
            },
        }
    }
}

impl Flight {
    fn drive_slot(&self, id: usize) -> Option<usize> {
        (0..self.display_group().instances.len()).find(|&i| self.hardware_id(i) == (id & !PITCH))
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
            d.rate = 0.;
            DriveStatus::Locked
        } else {
            DriveStatus::Moving
        };
        true
    }

    fn drive_step(&self, base: usize, id: usize, amount: f64) -> Option<Step> {
        let part = self.display_group().instances[base];
        if part.part != Part::Turret {
            return self.joint_step(base, amount);
        }
        let row = self.stages.len() - 1;
        let pitch = if id & PITCH == 0 {
            self.drives.iter().find(|d| d.id == (id | PITCH))?.position
        } else {
            0.
        };
        Step::mount(
            self.display_group(),
            &self.structure,
            row,
            base,
            id,
            pitch,
            amount,
        )
        .ok()
    }

    fn joint_step(&self, base: usize, amount: f64) -> Option<Step> {
        let row = self.stages.len() - 1;
        Step::axial(
            self.group(row),
            &self.structure,
            row,
            base,
            self.hardware_id(base),
            amount,
        )
        .ok()
    }

    /// Cast the output side against the rest of the vehicle about the
    /// actual pin. A coplanar bearing at t=0 may rotate or open freely.
    fn self_clear(&self, step: &Step) -> bool {
        self.branch_clear::<true>(step)
    }

    fn branch_clear<const SCREEN: bool>(&self, step: &Step) -> bool {
        let hull = &self.ground.hulls[self.stages.len() - 1];
        let solids = hull.solids();
        let on = |s: &contact::Solid| step.ids.contains(hull.id(s.slot));
        let fixed = || solids.iter().filter(|s| !on(s));

        // Reuse fixed centers across a large output branch. Rebuild
        // these bounds on every move so they follow the current flex,
        // actuator poses and landing gear. Both paths use the same pin.
        let mut obstacles = Vec::new();
        // A single moving ring adds four shoes and four struts. Even a
        // two-part branch can otherwise rebuild every fixed tank eight
        // times at the same joint and gear pose.
        let carries_ring = || {
            self.gear != Gear::Missing
                && solids
                    .iter()
                    .any(|s| s.leg() && on(s) && hull.gear_frame(s).is_some())
        };
        if SCREEN && solids.len() >= 24 && (step.ids.len() >= 3 || carries_ring()) {
            obstacles.reserve(solids.len());
            for b in fixed() {
                let (center, radius) = step
                    .path(hull, self.gears().at(b.slot), b, false)
                    .piece
                    .bounds();
                obstacles.push((center, radius, b));
            }
        }
        for a in solids.iter().filter(|s| on(s)) {
            let p = step.path(hull, self.gears().at(a.slot), a, true);
            // Only fittings in reach need the projection along the
            // mounting axis. Reuse it for the rest of this piece.
            let mut limit = None;
            // The center travels at most the length of its arc plus
            // translation. Rotation never enlarges the enclosing ball.
            let (center, radius) = p.piece.bounds();
            let reach =
                radius + p.velocity.len() + p.spin.cross(center).len() + encounter::GRAZE_GAP;
            let nearby = |(other, size): (Vec3, f64)| {
                let d = other - center;
                d.dot(d) <= (reach + size).powi(2)
            };
            let mut clear = |b: &contact::Solid| {
                if b.slot == step.base && a.slot == step.head && hull.shaft(a) {
                    return true;
                }
                let q = step.path(hull, self.gears().at(b.slot), b, false);
                if SCREEN && obstacles.is_empty() && !nearby(q.piece.bounds()) {
                    return true;
                }
                let seat = a.slot == step.head && b.slot == step.base;
                let limit = *limit.get_or_insert_with(|| clearance::face_limit(p, step.down));
                let mode = clearance::SweepMode::Powered { seat };
                clearance::cast(p, q, step.down, limit, 1., mode).is_none()
            };
            if obstacles.is_empty() {
                if !fixed().all(clear) {
                    return false;
                }
                continue;
            }
            for &(other, size, b) in &obstacles {
                if nearby((other, size)) && !clear(b) {
                    return false;
                }
            }
        }
        true
    }
}

struct Stroke {
    distance: f64,
    rate: f64,
    turn: Vec3,
    work: f64,
}

impl Flight {
    /// Resolve the two sides of a cut in a co-moving, non-spinning frame.
    /// Ordinary flight already integrates the common orbit and angular
    /// momentum. Reconstruct only the relative motion and its reaction.
    fn solve_motor(&self, step: &Step, d: &Drive, dt: f64) -> Option<Stroke> {
        use mechanism::{JointKind, Mechanism, Rigid};
        let part = self.display_group().instances[step.base].part;
        let (seconds, rating) = match part {
            Part::Turret if d.id & PITCH != 0 => (1.5, 2400.),
            Part::Turret => (4., 3200.),
            Part::Slew => (4., 3500.), // N m
            Part::Elbow => (3., 6000.),
            _ => (2.5, 12000.), // N
        };
        let span = stroke(part, d.id);
        let unit = step.change * span.recip();
        let axis = unit.translation + unit.rotation;
        let mounted = self.grounded();
        let hull = &self.ground.hulls[self.stages.len() - 1];
        let side = |moving| {
            self.airframe
                .branch_properties(&self.stages, |i| step.ids.contains(hull.id(i)) == moving)
        };
        let (base, output) = (side(false), side(true));
        let whole = self.airframe.properties(&self.stages);
        let motion = unit * d.rate;
        let drift = motion.at(output.center - step.pivot);
        let angular = output.inertia.body.apply(motion.rotation)
            + (output.center - whole.center).cross(drift * output.mass);
        let (common, counter, gravity) = if mounted {
            let g = self.body.mu() / self.arc().local.r.dot(self.arc().local.r);
            (
                Vec3::ZERO,
                Vec3::ZERO,
                self.attitude.basis.local(self.up()) * -g,
            )
        } else {
            (
                drift * (-output.mass / whole.mass),
                whole.inertia.inverse.apply(angular) * -1.,
                Vec3::ZERO,
            )
        };
        let body = |p: crate::airframe::Properties, v, w| {
            Rigid::free(p.center, p.mass, p.inertia.body).moving(
                common + counter.cross(p.center - whole.center) + v,
                counter + w,
            )
        };
        let mut rig = Mechanism::default();
        let lower = rig.insert(if mounted {
            Rigid::fixed(base.center)
        } else {
            body(base, Vec3::ZERO, Vec3::ZERO)
        });
        let upper = rig.insert(body(output, drift, motion.rotation));
        let slider = part == Part::Ram;
        let kind = if slider {
            JointKind::Slider
        } else {
            JointKind::Hinge
        };
        let motor = rig.connect([lower, upper], kind, step.pivot, axis, rating);
        let goal = d.target - d.position;
        // Hard travel limits and a latching brake at the requested detent.
        let limits = if goal > 0. {
            [-d.position, goal]
        } else {
            [goal, 1. - d.position]
        };
        rig.limit(motor, limits[0] * span, limits[1] * span);
        rig.command(
            motor,
            mechanism::Drive::Rate(goal.signum() * span / seconds),
        );
        rig.step(dt, gravity).ok()?;
        let result = rig.reading(motor);
        let (a, b) = (rig.body(lower), rig.body(upper));
        let axis = a.direction(axis);
        let rate = if slider {
            let pin = a.point(step.pivot - base.center);
            let at_pin = |body: &Rigid| body.velocity() + body.spin().cross(pin - body.center());
            (at_pin(b) - at_pin(a)).dot(axis)
        } else {
            (b.spin() - a.spin()).dot(axis)
        };
        // Recover the short rotation vector of the base from its basis.
        let sine = (Vec3::X.cross(a.direction(Vec3::X))
            + Vec3::Y.cross(a.direction(Vec3::Y))
            + Vec3::Z.cross(a.direction(Vec3::Z)))
            * 0.5;
        let angle = sine.len().min(1.).asin();
        Some(Stroke {
            distance: result.travel / span,
            rate,
            turn: self.attitude.basis.world(sine.normalized() * angle),
            work: result.motor_work.max(0.),
        })
    }

    fn surface_clear(&self, step: &Step, turn: Vec3) -> bool {
        let props = self.airframe.properties(&self.stages);
        let hull = &self.ground.hulls[self.stages.len() - 1];
        if self.center_altitude() > self.body.terrain_bounds().1 + hull.radius(props.center) + 3. {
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
            self.gears(),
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
            || self.ground.loss[self.hardware_id(base)] >= 1.
        {
            return Disabled;
        }
        let e = self.electricity();
        if !e.control || e.charge <= 1e-8 {
            return NoPower;
        }
        let Some(plan) = self.drive_step(base, d.id, 1.) else {
            return Blocked;
        };
        let Some(motion) = self.solve_motor(&plan, d, dt) else {
            return Blocked;
        };
        let distance = d.target - d.position;
        // The brake will not let gravity back-drive an overloaded actuator.
        // On a commanded reversal the old speed takes time to arrest.
        if motion.distance * distance <= 0. && d.rate * distance >= 0. {
            return Blocked;
        }
        let cost = match self.display_group().instances[base].part {
            Part::Slew => 5.,
            Part::Elbow => 6.,
            _ => 8.,
        };
        // Unloaded travel plus positive shaft work at 80% efficiency.
        // 1 EC stores one kJ. The brake does not recover energy.
        let debit = motion.distance.abs() * cost + motion.work / 800.;
        let fraction = if debit > e.charge {
            e.charge / debit
        } else {
            1.
        };
        let amount = (motion.distance * fraction).clamp(-d.position, 1. - d.position);
        let arrived = (distance - amount) * distance.signum() <= 1e-9;
        let amount = if arrived { distance } else { amount };
        let Some(step) = self.drive_step(base, d.id, amount) else {
            return Blocked;
        };
        if !self.self_clear(&step) {
            return Blocked;
        }
        let before = self.airframe.properties(&self.stages);
        let turn = motion.turn * fraction;
        if !self.surface_clear(&step, turn) {
            return Blocked;
        }
        self.structure.reposition_branch(&step.ids, step.pose);
        self.layout.routing.redirect(&step.ids, step.pose);
        for (row, stage) in self.stages.iter_mut().enumerate() {
            let hull = &mut self.ground.hulls[row];
            hull.update_geometry(
                self.structure.poses(),
                &self.structure.rig,
                &mut self.airframe,
                row,
            );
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
        self.draw_drive(&e, debit.min(e.charge), dt);
        self.coast = None;
        d.position += amount;
        d.rate = motion.rate;
        if arrived {
            d.position = d.target;
            Locked
        } else if fraction < 1. {
            NoPower
        } else {
            Moving
        }
    }

    pub(super) fn advance_drives(&mut self, dt: f64) {
        if dt <= 0. {
            return;
        }
        let mut moved = false;
        for index in 0..self.drives.len() {
            let mut d = self.drives[index];
            if d.status != DriveStatus::Moving {
                continue;
            }
            d.status = self.position_joint(&mut d, dt);
            moved |= d.position != self.drives[index].position;
            if d.status != DriveStatus::Moving {
                d.rate = 0.;
            }
            self.drives[index] = d;
        }
        if moved && (self.gear.requested() || self.gear.blocked()) {
            self.refit_gear();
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

    fn compare_clearance(f: &Flight, id: usize, amount: f64) -> bool {
        let step = f.joint_step(id, amount).unwrap();
        let decision = f.self_clear(&step);
        let every_pair = f.branch_clear::<false>(&step);
        assert_eq!(decision, every_pair, "motor {id} travel {amount}");
        decision
    }

    #[test]
    fn slew_cannot_pass_through_a_touching_fitting_in_one_tick() {
        // At the rated speed the turntable covers π/240 in a tick.
        // Two T-22 cylinders touch at both ends of that arc. Set the
        // fixed radius from the cosine rule, then vary the moving arm.
        for sign in [-1., 1.] {
            for arm in [0.25, 0.62, 0.63, 1.] {
                let mut f = fly(&build(&[Part::Tank, Part::Slew, Part::Tank, base()]));
                let amount = sign * CONTROL_DT / 4.;
                let tick = f.joint_step(1, amount).unwrap();
                let axis = tick.change.rotation.normalized();
                let half = tick.change.rotation.len() * 0.5;
                let separation = 1.25_f64;
                let radius =
                    arm * half.cos() + (separation.powi(2) - (arm * half.sin()).powi(2)).sqrt();
                let dip = arm + separation - radius;
                // Isolate these two fittings above the mounting face.
                let mid = tick.pivot + Vec3::Y * 5.;
                let row = f.stages.len() - 1;
                let hull = &f.ground.hulls[row];
                let mut rig = vec![PartPose::IDENTITY; 4];
                rig[0] = rig[0].translated(mid + Vec3::X * arm - hull.member(0).1);
                rig[2] = rig[2]
                    .translated(mid + Vec3::X.rotated(axis, half) * radius - hull.member(2).1);
                f.structure.rig = rig;
                f.update_geometry();
                let hull = &f.ground.hulls[row];
                let path = |slot| {
                    let s = hull.solids().iter().find(|s| s.slot == slot).unwrap();
                    tick.path(hull, f.gear, s, slot == 0)
                };
                let (p, q) = (path(0), path(2));
                for (t, expected) in [(0., 0.), (0.5, -dip), (1., 0.)] {
                    let (_, gap) = encounter::support(p.at(t), q, 1e-6).unwrap();
                    assert!((gap - expected).abs() < 1e-9, "{t}: {gap} {expected}");
                }
                let clear = dip <= BEARING_SLOP;
                assert_eq!(compare_clearance(&f, 1, amount), clear, "{dip}");
                f.drives[0].position = 0.5;
                f.drives[0].rate = sign * TAU / 8.;
                assert!(f.command_joint(1, Some(if sign > 0. { 100 } else { 0 })));
                // The drive may receive several shorter steps within
                // one control tick. They share the same bearing allowance.
                for n in [2, 4, 8, 16, 32, 64] {
                    let mut split = f.clone();
                    for _ in 0..n {
                        split.advance_drives(CONTROL_DT / f64::from(n));
                        let hull = &split.ground.hulls[row];
                        let gap = (hull.member(0).1 - hull.member(2).1).len() - separation;
                        assert!(gap >= -BEARING_SLOP - 1e-9, "{arm} {n} {gap}");
                    }
                    let d = split.drives[0];
                    let expected = if clear {
                        DriveStatus::Moving
                    } else {
                        DriveStatus::Blocked
                    };
                    assert_eq!(d.status, expected, "arm {arm}, parts {n}");
                    if clear {
                        assert!((d.position - 0.5 - amount).abs() < 1e-6);
                    } else {
                        assert_eq!(d.rate, 0.);
                        assert!((d.position - 0.5).abs() < amount.abs() * 0.5);
                    }
                }
                let before = f.electricity().charge;
                let pose = f.part_poses().to_vec();
                f.advance_drives(CONTROL_DT);
                let d = f.drives[0];
                eprintln!("arm {arm} intrusion {:.3} µm {d:?}", dip * 1e6);
                if clear {
                    assert_eq!(d.status, DriveStatus::Moving);
                    assert!((d.position - 0.5 - amount).abs() < 1e-6);
                    assert!(f.electricity().charge < before);
                } else {
                    assert_eq!(
                        (d.status, d.position, d.rate),
                        (DriveStatus::Blocked, 0.5, 0.)
                    );
                    assert_eq!(f.part_poses(), pose);
                    assert_eq!(f.electricity().charge, before);
                }
            }
        }
    }

    #[test]
    fn long_arm_crosses_a_fixed_tank_and_a_deployed_foot() {
        // An offset payload swings about the turntable. A second fitting
        // on the fixed side is in its arc but far from both endpoints.
        for (part, extra, rise) in [("Ba", 0., 0.), ("Ca", 1.45, 1.3)] {
            let tower = "Ba".repeat(12);
            let craft = Craft::decode(&format!("KSP7 0 {tower}~01C1a{part}{tower}~02F0a")).unwrap();
            let mut f = fly(&craft);
            let origin = f.joint_step(12, 1.).unwrap().pivot;
            let hull = &f.ground.hulls[f.stages.len() - 1];
            let tip = hull.member(0).1;
            let obstacle = hull.member(13).1;
            for sign in [-1., 1.] {
                let mut rig = vec![PartPose::IDENTITY; craft.count()];
                let mut bends = vec![Deflection::default(); craft.count()];
                rig[0] = rig[0].translated(origin + Vec3::new(12., 5., 0.) - tip);
                rig[13] = rig[13].translated(
                    origin + Vec3::new(0., 5. + rise, -sign * (12. + extra)) - obstacle,
                );
                let row = f.stages.len() - 1;
                f.ground.hulls[row].articulate(&bends, &rig);
                if part == "Ca" {
                    f.gear = Gear::Stowed;
                    assert!(compare_clearance(&f, 12, sign));
                    f.gear = Gear::Deployed;
                } else {
                    let contact = 0.5 - 2. * (1.25_f64 / 24.).asin() / std::f64::consts::PI;
                    assert!(compare_clearance(&f, 12, sign * (contact - 1e-6)));
                    assert!(!compare_clearance(&f, 12, sign * (contact + 1e-6)));
                }
                assert!(compare_clearance(&f, 12, 0.));
                assert!(!compare_clearance(&f, 12, sign));
                assert!(compare_clearance(&f, 12, -sign));

                // Check that moving the support out of the swept region
                // takes effect on the very next query.
                bends[13].translation = Vec3::Y * 3.;
                f.ground.hulls[row].articulate(&bends, &rig);
                assert!(compare_clearance(&f, 12, sign));
            }
        }
    }

    #[test]
    fn ram_carrying_a_gear_ring_matches_every_pair() {
        // Only two parts ride the ram, but a ring has eight moving pieces.
        // Check both sides of the 24-solid threshold and a long trunk.
        for n in [6, 15, 16, 17, 128] {
            let tanks = "~02A9a".repeat(n - 3);
            let craft = Craft::decode(&format!("KSP7 0 ~02EEa~02F6a~01C3a{tanks}")).unwrap();
            let mut f = fly(&craft);
            let row = f.stages.len() - 1;
            assert_eq!(f.joint_step(2, 1.).unwrap().ids.len(), 2);
            let hull = &f.ground.hulls[row];
            let foot = hull
                .solids()
                .iter()
                .find(|s| s.slot == 1 && s.leg())
                .unwrap();
            let tank = hull.solids().iter().find(|s| s.slot == n - 1).unwrap();
            let bottom = tank.piece.support(Vec3::Y * -1.);
            let (origin, axis, radial) = hull.gear_frame(foot).unwrap();
            let dims = hull.linkage(1);
            let mut rig = vec![PartPose::IDENTITY; n];
            let bends = vec![Deflection::default(); n];
            for t in [0.9, 1.1, 1.3] {
                f.gear = Gear::preview(t);
                let pose = dims.place(f.gear.pose());
                let pin = origin + radial * pose.radius - axis * (pose.depth - gear::HINGE_DEPTH);
                for (gap, clear) in [(0.35, false), (8., true)] {
                    rig[n - 1] = PartPose::IDENTITY.translated(pin + Vec3::Y * gap - bottom);
                    f.ground.hulls[row].articulate(&bends, &rig);
                    assert!(compare_clearance(&f, 2, 0.));
                    assert_eq!(compare_clearance(&f, 2, 1.), clear, "{n} {t} {gap}");
                }
            }
        }
    }

    #[test]
    fn motor_sweeps_match_all_pairs_during_motion_and_reversal() {
        for n in [23, 24, 65, 128] {
            let id = n / 2;
            let top = "Ba".repeat(id);
            let bottom = "Ba".repeat(n - id - 2);
            for code in ["~01C1a", "~01C2a", "~01C3a"] {
                let craft = Craft::decode(&format!("KSP7 0 {top}{code}{bottom}~02F0a")).unwrap();
                let mut f = fly(&craft);
                for target in [100, 0] {
                    assert!(f.command_joint(id, Some(target)));
                    for _ in 0..6 {
                        for amount in [-0.002, 0.002] {
                            compare_clearance(&f, id, amount);
                        }
                        f.advance_drives(CONTROL_DT);
                    }
                }
            }
        }
    }

    #[test]
    fn mount_travel_follows_the_copy_and_cut() {
        let design = include_str!("../examples/mount-fit.craft");
        let c = Craft::decode(design).unwrap();
        assert_eq!(c.encode().trim(), design.trim());
        assert!(Flight::try_new(&c).is_ok());
        let report = c.check();
        let Some(MountTravel::Axes([Some(hit), None, None])) =
            MountTravel::check(&c, &report, 1, 3)
        else {
            panic!("missed the pad rail")
        };
        assert_eq!(hit.slots, [4, 5]);
        assert!(hit.point.is_some());
        assert!((hit.radians.to_degrees() - 47.62665).abs() < 1e-4);
        assert_eq!(
            MountTravel::check(&c, &report, 0, 3),
            Some(MountTravel::Axes([None; 3]))
        );
        assert_eq!(MountTravel::check(&c, &report, 2, 3), None);
        assert_eq!(MountTravel::check(&c, &report, 0, 1), None);

        // Mirror the pair and place the rail beside the first copy on
        // the opposite side of its bore.
        let mirror = design
            .replace(",2,0,0,", ",m2,0,0,")
            .replace(",301,", ",59,")
            .replace("KSP7", "KSP8");
        let c = Craft::decode(&mirror).unwrap();
        let Some(MountTravel::Axes([None, Some(other), None])) =
            MountTravel::check(&c, &c.check(), 1, 3)
        else {
            panic!("missed reflected rail")
        };
        assert_eq!(other.slots, [3, 5]);
        assert!((other.radians - hit.radians).abs() < 1e-5);

        let mut c = build(&[Part::Capsule, Part::Split, Part::Tank]);
        let index = c.attach(Part::Turret, 2, 50, 0, 1).unwrap();
        let report = c.check();
        assert!(MountTravel::check(&c, &report, 1, index).is_some());
        assert_eq!(MountTravel::check(&c, &report, 0, index), None);
    }

    #[test]
    fn mount_travel_brace_locks_both_axes_on_its_copy() {
        let mut c = Craft::decode("KSP7 0 AaFaHa").unwrap();
        c.attach(Part::Turret, 1, 90, 0, 2).unwrap();
        let report = c.check();
        let parts = report.instances();
        let c = c
            .with_strut(
                [1, 4],
                [
                    parts[1].anchor_point([-1250, 500, 0]),
                    parts[4].anchor_point([380, 0, 0]),
                ],
            )
            .unwrap();
        assert_eq!(
            MountTravel::check(&c, &c.check(), 0, 3),
            Some(MountTravel::Braced { copy: 2 })
        );
        let mut f = fly(&c);
        for id in [4, 4 | PITCH] {
            assert!(f.command_joint(id, Some(100)));
        }
        f.step_to(0.1);
        for d in f.joints().filter(|d| d.part_id() == 4) {
            assert_eq!((d.status, d.travel()), (DriveStatus::Blocked, 0.));
        }
    }

    #[test]
    fn mount_travel_checks_interior_contacts_against_powered_stops() {
        use crate::craft::Pose;
        let ranges = MountTravel::ranges();
        assert_eq!(ranges.map(f64::to_degrees), [-180., 180., 90.]);
        for (i, (azimuth, goal)) in [(299, 0), (241, 100), (90, 100)].into_iter().enumerate() {
            let mut c = Craft::decode("KSP7 0 AaFaHa").unwrap();
            let pitch = i == 2;
            let index = c.attach(Part::Turret, 1, 90, 0, 2).unwrap();
            let slot = if pitch { 3 } else { 4 };
            let id = if pitch { slot | PITCH } else { slot };
            assert_eq!(
                MountTravel::check(&c, &c.check(), 0, index),
                Some(MountTravel::Axes([None; 3]))
            );
            let mut f = fly(&c);
            assert!(f.command_joint(id, Some(goal)));
            f.step_to(2.5);
            let d = f.joints().find(|d| d.id == id).unwrap();
            assert_eq!((d.status, d.travel()), (DriveStatus::Locked, ranges[i]));

            if pitch {
                let other = c.attach(Part::Cannon, 1, azimuth, -165, 1).unwrap();
                c.set_pose(
                    other,
                    Pose {
                        offset: [0, -50, 89],
                        ..Default::default()
                    },
                )
                .unwrap();
            } else {
                c.attach(Part::Cannon, 1, azimuth, 0, 1).unwrap();
            }
            let report = c.check();
            let Some(MountTravel::Axes(mut arcs)) = MountTravel::check(&c, &report, 0, index)
            else {
                panic!()
            };
            let hit = arcs[i].take().unwrap();
            assert_eq!(arcs, [None; 3]);
            assert_eq!(hit.slots, [slot, 5]);
            if pitch {
                // The near wall lies 0.51 m outward. The leading edge of
                // the muzzle reaches it at .75 sin(a) + .13 cos(a) = .51.
                let expected = (0.51 / 0.75_f64.hypot(0.13)).asin() - 0.13_f64.atan2(0.75);
                assert!((hit.radians - expected).abs() < 1e-6);
            }
            let mut f = fly(&c);
            let hull = &f.ground.hulls[0];
            let amount = if pitch {
                1.
            } else {
                f64::from(goal) * 0.01 - 0.5
            };
            let step = f.drive_step(slot, id, amount).unwrap();
            let point = hit.point.unwrap();
            let t = hit.radians / ranges[i].abs();
            for member in hit.slots {
                assert!(hull.solids().iter().filter(|s| s.slot == member).any(|s| {
                    let path = step.path(hull, Gear::Stowed, s, member == slot).at(t);
                    path.piece.nearest(point - path.center).0.abs() < 1e-6
                }));
            }
            for a in hull.solids().iter().filter(|s| s.slot == slot) {
                let p = step.path(hull, Gear::Stowed, a, true);
                for b in hull.solids().iter().filter(|s| s.slot == 5) {
                    let q = step.path(hull, Gear::Stowed, b, false);
                    for t in [0., 1.] {
                        assert!(encounter::support(p.at(t), q, 0.).is_none());
                    }
                }
            }

            assert!(f.command_joint(id, Some(goal)));
            f.step_to(2.5);
            let d = f.joints().find(|d| d.id == id).unwrap();
            let predicted = hit.radians.copysign(ranges[i]);
            eprintln!(
                "{} preview {:.6} deg, powered {:.6} deg",
                d.label(),
                predicted.to_degrees(),
                d.travel().to_degrees()
            );
            assert_eq!(d.status, DriveStatus::Blocked);
            // Flight rejects the whole obstructed control tick. The last
            // accepted angle must be short of contact by at most one tick.
            let rate = if pitch { 60_f64 } else { 90_f64 }.to_radians();
            let remaining = (predicted - d.travel()) * predicted.signum();
            assert!(
                (0. ..=rate * CONTROL_DT).contains(&remaining),
                "{d:?} vs {predicted}"
            );
        }
    }

    #[test]
    fn axial_preview_matches_elbow_flight_and_pad_launch() {
        let text = include_str!("../examples/elbow-fit.craft");
        let craft = Craft::decode(text).unwrap();
        assert_eq!(craft.encode().trim(), text.trim());
        let report = craft.check();
        let check = JointTravel::check(&craft, &report, 0, 1).unwrap();
        let JointTravel::Limited {
            fraction,
            slots,
            contact,
        } = check
        else {
            panic!("{check:?}")
        };
        assert_eq!(slots, [0, 2]);
        assert!((fraction - 0.23488).abs() < 1e-5);
        let (point, section) = contact.unwrap();
        let encounter::CrossSection::Disk {
            center,
            axis,
            radius,
        } = section
        else {
            panic!("{section:?}")
        };
        assert!((point - center).dot(axis).abs() < 1e-6);
        assert!((point - center).len() <= radius + 1e-6);
        let group = &report.groups[0];
        let frame = Structure::for_group(&craft, &report, group);
        let hull = contact::Hull::linked(&group.instances, &frame, 0);
        let motion = Step::axial(group, &frame, 0, 1, 1, fraction).unwrap().pose;
        for slot in slots {
            assert!(hull.solids().iter().filter(|s| s.slot == slot).any(|s| {
                let part = hull.member_piece(s, Gear::Stowed);
                let surface = if slot == slots[0] {
                    part.deformed(motion)
                } else {
                    part
                };
                surface.nearest(point).0.abs() < 1e-6
            }));
        }
        let mut f = fly(&craft);
        assert!(f.command_joint(1, Some(100)));
        f.step_to(3.5);
        let joint = f.joints().next().unwrap();
        assert_eq!(joint.status, DriveStatus::Blocked);
        assert!(
            (joint.position - fraction).abs() < 0.003,
            "{joint:?} {fraction}"
        );
        let mut f = Flight::try_new(&craft).unwrap();
        f.set_throttle(1.);
        f.launch();
        f.step_to(1.);
        assert_eq!(f.status, Status::Flying);
        assert!(f.under_thrust() && !f.grounded());
    }

    #[test]
    fn axial_preview_checks_three_connected_drives() {
        let c = Craft::decode(include_str!("../examples/inspection-arm.craft")).unwrap();
        let report = c.check();
        for i in [1, 2, 3] {
            let result = JointTravel::check(&c, &report, 0, i);
            assert_eq!(result, Some(JointTravel::Clear), "drive {i}");
        }
        assert_eq!(JointTravel::check(&c, &report, 0, 0), None);
        assert_eq!(JointTravel::check(&c, &report, usize::MAX, 1), None);
        let empty = build(&[Part::Ram, base()]);
        assert_eq!(
            JointTravel::check(&empty, &empty.check(), 0, 0),
            Some(JointTravel::NoOutput)
        );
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

    fn with_payload(percent: u8, parked: bool) -> Flight {
        let mut c = build(&[Part::Tank, Part::Ram, base()]);
        let mut cfg = c.config(0).unwrap();
        cfg.fuel = percent;
        cfg.oxidizer = percent;
        c.set_config(0, cfg).unwrap();
        let mut f = if parked {
            let mut f = Flight::try_new(&c).unwrap();
            f.launch();
            f.park_on_hardware();
            f
        } else {
            fly(&c)
        };
        assert!(f.command_joint(1, Some(100)));
        f
    }

    #[test]
    fn a_loaded_ram_accelerates_slower_and_brakes_before_reversing() {
        let mut light = with_payload(0, false);
        let mut full = with_payload(100, false);
        let h = 1. / 240.;
        light.advance_drives(h);
        full.advance_drives(h);
        let d = full.drives[0];
        let empty = light.drives[0];
        assert!(
            d.position > 0. && d.position < empty.position,
            "{d:?} {empty:?}"
        );
        // F = reduced mass × relative acceleration in free fall.
        let a = 2250.;
        let b = full.mass() - a;
        let expected = 12000. * (1. / a + 1. / b) * h;
        assert!((d.rate - expected).abs() < 1e-9, "{d:?}");
        full.advance_drives(h * 2.);
        assert!(full.command_joint(1, Some(0)));
        let before = full.drives[0];
        full.advance_drives(h);
        let after = full.drives[0];
        assert!(after.position > before.position && after.rate < before.rate);
        full.advance_drives(0.1);
        assert_eq!(full.drives[0].status, DriveStatus::Locked);
        assert_eq!(full.drives[0].rate, 0.);
    }

    #[test]
    fn a_parked_ram_pays_for_lifting_and_cannot_raise_an_overweight_tank() {
        let mut heavy = with_payload(100, true);
        let mut light = with_payload(0, true);
        let mut orbit = with_payload(0, false);
        let budget = light.electricity().charge;
        heavy.advance_drives(0.1);
        assert_eq!(heavy.drives[0].status, DriveStatus::Blocked);
        assert_eq!(heavy.drives[0].position, 0.);
        for _ in 0..160 {
            light.advance_drives(1. / 60.);
            orbit.advance_drives(1. / 60.);
        }
        assert_eq!(light.drives[0].position, 1.);
        assert_eq!(orbit.drives[0].position, 1.);
        let extra = orbit.electricity().charge - light.electricity().charge;
        assert!((extra - 250. * 9.81 / 800.).abs() < 0.05, "{extra}");
        // In free fall the motor only spins up the relative motion.
        let reduced = 250. * (orbit.mass() - 250.) / orbit.mass();
        let speed = 1. / 2.5;
        let startup = 0.5 * reduced * speed * speed / 800.;
        let debit = budget - orbit.electricity().charge;
        assert!((debit - 8. - startup).abs() < 0.0001, "{debit}");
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
        assert_eq!(
            JointTravel::check(&c, &c.check(), 0, 1),
            Some(JointTravel::Braced)
        );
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
            let craft = build(&parts);
            let report = craft.check();
            assert_eq!(
                JointTravel::check(&craft, &report, 1, id),
                Some(JointTravel::Clear)
            );
            assert_eq!(
                JointTravel::check(&craft, &report, 0, id),
                (!loose).then_some(JointTravel::Clear)
            );
            let mut f = fly(&craft);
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
        // A flat upper deck stops the moving heat shield as soon as
        // the rim drops below the hinge. A tapered cabin underneath
        // gives that same rim room to pass the recovery-pack socket.
        for (base, stop) in [
            (Part::EagleCommand, 0.22..0.25),
            (Part::ColumbiaCommand, 0.79..0.86),
        ] {
            let mut f = fly(&build(&[Part::ColumbiaCommand, Part::Elbow, base]));
            assert!(f.command_joint(1, Some(100)));
            f.step_to(3.5);
            let d = f.joints().next().unwrap();
            assert_eq!(d.status, DriveStatus::Blocked, "{base:?} {d:?}");
            assert!(stop.contains(&d.position), "{base:?} {d:?}");
            assert!(f.command_joint(1, Some(0)));
            f.step_to(7.);
            assert_eq!(f.joints().next().unwrap().position, 0.);
        }
    }
}

#[cfg(test)]
#[path = "gear_fixture.rs"]
mod gear_fixture;
