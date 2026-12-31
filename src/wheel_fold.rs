//! Trunnion, oleo and axle geometry shared by contact, rendering and the editor.
//! In the mounted frame +X is the axle, +Y points forward, +Z out of the skin.
use super::{Gear, PartPose, Vec3};
use crate::craft::Spec;

/// A little past horizontal puts both tread sizes completely inside the bay.
pub const FOLD_ANGLE: f64 = 103_f64.to_radians();

#[derive(Clone, Copy)]
pub struct WheelLink {
    /// Bearing depth inside the skin, allowing room for the sleeve to turn.
    pub inset: f64,
    /// Bearing to axle, independent of stroke.
    pub length: f64,
    /// Installed depth from the skin to the rolling contact plane.
    pub depth: f64,
}

impl WheelLink {
    pub fn new(spec: &Spec) -> Self {
        let tyre = spec.wheels();
        let inset = 1.25 * f64::from(tyre.strut_half(spec.width));
        let depth = f64::from(spec.mount_depth);
        Self {
            inset,
            length: depth + inset - f64::from(tyre.radius),
            depth,
        }
    }

    /// Distance from the installed module centre to the fixed bearing.
    pub fn offset(self) -> f64 {
        0.5 * self.depth + self.inset
    }

    pub fn pivot(self, center: Vec3, right: Vec3, axis: Vec3) -> Vec3 {
        center - right.cross(axis).normalized() * self.offset()
    }

    /// Rotate in the already flexed frame. Keep the deployed mesh bit-exact.
    pub fn pose(
        self,
        base: PartPose,
        center: Vec3,
        right: Vec3,
        axis: Vec3,
        angle: f64,
    ) -> PartPose {
        if angle == 0. {
            return base;
        }
        let pivot = self.pivot(center, right, axis);
        base.rotated_about(base.point(pivot), base.direction(right), angle)
    }

    /// Effective frontal areas above the local skin plane. Count each
    /// tread separately and the common fork only once. Measuring the
    /// projected heights leaves fully hidden hardware cold, even early
    /// in the stroke when the angle has already begun to change.
    pub(crate) fn area(spec: &Spec, angle: f64) -> f64 {
        let wheel = Self::new(spec);
        let tyre = spec.wheels();
        let r = f64::from(tyre.radius);
        let hub = wheel.reach(angle);
        let height = (hub + r).clamp(0., 2. * r);
        let count = if tyre.twin { 2. } else { 1. };
        let fork = (hub - r).max(0.) * 2. * f64::from(tyre.strut_half(spec.width));
        0.7 * height * f64::from(tyre.tread) * count + 0.9 * fork
    }

    /// Displacement of the axle along the outward normal from the skin.
    pub fn reach(self, angle: f64) -> f64 {
        self.length * angle.cos() - self.inset
    }
}

impl Gear {
    pub fn wheel_angle(self) -> f64 {
        FOLD_ANGLE * (1. - self.fraction())
    }
}

/// Local boxes for the metalwork in its deployed position, relative to the
/// module centre. Keep the opening between paired tyres and the single-wheel
/// yoke clear. The trunnion turns on its own axis in a recessed socket.
pub(crate) fn metalwork(spec: &Spec, mut add: impl FnMut(Vec3, Vec3)) {
    let link = WheelLink::new(spec);
    let tyre = spec.wheels();
    let r = f64::from(tyre.radius);
    let width = f64::from(spec.width);
    let s = f64::from(tyre.strut_half(spec.width));
    let root = -link.offset();
    let hub = 0.5 * link.depth - r;
    let stop = if tyre.twin { hub } else { hub - 1.12 * r };
    add(Vec3::Z * root, Vec3::new(0.45 * width, s, s));
    add(
        Vec3::Z * (0.5 * (root + stop)),
        Vec3::new(s, s, 0.5 * (stop - root)),
    );
    // The scissor knuckle projects behind the sleeve. Its two arms lie
    // in this envelope from the collar down to the lower fork pin.
    let collar = root + 0.62 * (stop - root);
    let top = collar - 1.22 * s;
    let bottom = stop - 0.11 * s;
    add(
        Vec3::new(0., -1.265 * s, 0.5 * (top + bottom)),
        Vec3::new(0.44 * s, 0.985 * s, 0.5 * (bottom - top)),
    );
    add(Vec3::Z * hub, Vec3::new(0.48 * width, 0.104 * r, 0.104 * r));
    if !tyre.twin {
        let x = 0.25 * (width + f64::from(tyre.tread));
        let rail = 0.21 * (width - f64::from(tyre.tread));
        add(Vec3::Z * stop, Vec3::new(x + rail, s, 0.265 * s));
        for side in [x, -x] {
            add(
                Vec3::new(side, 0., 0.5 * (stop + hub)),
                Vec3::new(rail, rail, 0.5 * (hub - stop)),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        craft::{Craft, Part},
        flight::{
            Body, Flight, PartAction,
            gear::{Clearance, Travel},
        },
        pilot::Command,
        recording::{Session, Start},
    };

    const CONDOR: &str = "KSP8 0 Pa~0195a 1,160,-500,m2,0,0,~0327a 1,160,500,m2,0,0,~0327a";

    #[test]
    fn condor_gear_has_four_independent_mounts_and_two_treads_per_axle() {
        let craft = Craft::decode(CONDOR).unwrap();
        let report = craft.check();
        let clearance = Clearance::check(&craft, &report, 0).unwrap();
        assert_eq!((clearance.rings, clearance.wheels), (0, 4));
        assert!(matches!(clearance.travel, Travel::Clear), "{clearance:?}");
        let f = Flight::runway(&craft).unwrap();
        let (hull, _) = f.geometry(f.airframe.properties(&f.stages));
        let spec = Part::CondorGear.spec();
        let link = WheelLink::new(spec);
        let area = WheelLink::area(spec, 0.);
        assert!((area - (0.7 * 1.2 * 0.4 * 2. + 0.9 * 1.65 * 0.288)).abs() < 1e-6);
        for (slot, part) in report
            .instances()
            .iter()
            .enumerate()
            .filter(|(_, v)| v.part == Part::CondorGear)
        {
            let vector = |[x, y, z]: [f32; 3]| Vec3::new(x.into(), y.into(), z.into());
            let center = vector(part.center());
            let right = vector(part.direction([1., 0., 0.])).normalized();
            let axis = vector(part.direction([0., 1., 0.])).normalized();
            let out = right.cross(axis);
            let pivot = center - out * (1.425 + 0.18);
            for i in 0..=24 {
                let t = i as f64 / 24.;
                let gear = Gear::preview(t * 2.4);
                let theta = 103_f64.to_radians() * (1. - t * t * (3. - 2. * t));
                let axle = pivot + (out * theta.cos() - axis * theta.sin()) * 2.43;
                let mut tyres = 0;
                for solid in hull.solids().iter().filter(|s| s.slot == slot) {
                    let piece = hull.member_piece(solid, gear);
                    let depth = (piece.support(out) - center).dot(out) + 1.425;
                    if i == 0 {
                        assert!(depth < 0., "proud member at {depth}");
                    }
                    let d = piece.bounds().0 - axle;
                    if d.dot(right).abs() > 0.1 {
                        assert!(
                            (d.dot(right).abs() - 0.36).abs() < 2e-6 && d.cross(right).len() < 2e-6
                        );
                        assert!((depth - (link.reach(theta) + 0.60)).abs() < 2e-6);
                        tyres += 1;
                    }
                }
                assert_eq!(tyres, 2);
            }
        }
    }

    #[test]
    fn single_condor_mounts_clear_the_same_runway_setup() {
        let mut craft = Craft::empty();
        craft.insert(Part::Probe, 0).unwrap();
        craft.insert(Part::SIVB, 1).unwrap();
        for position in [-500, 500] {
            for angle in [160, 200] {
                craft
                    .attach(Part::CondorGear, 1, angle, position, 1)
                    .unwrap();
            }
        }
        let mut ballast = craft.config(1).unwrap();
        ballast.fuel = 50;
        ballast.oxidizer = 50;
        craft.set_config(1, ballast).unwrap();
        let f = Flight::runway(&craft).unwrap();
        for slot in 2..=5 {
            assert_eq!(f.part_gear(slot), Gear::Deployed);
        }
    }

    #[test]
    fn condor_gear_reverses_in_pairs_and_a_damaged_pair_stays_jammed() {
        let craft = Craft::decode(CONDOR).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test();
        f.toggle_gear();
        f.step(2.4);
        let action = |f: &mut Flight, slot, down| {
            f.command_part(f.part_id(slot).unwrap(), PartAction::Gear(down))
        };
        assert!(action(&mut f, 2, false));
        f.step(0.8);
        let mid = f.part_gear(2);
        assert!(mid.moving() && !mid.extending());
        assert_eq!(f.part_gear(3), mid);
        assert_eq!(f.part_gear(4), Gear::Deployed);
        let mut copy: Flight = bincode::deserialize(&bincode::serialize(&f).unwrap()).unwrap();
        assert_eq!(copy.part_gear(2), mid);
        for ship in [&mut f, &mut copy] {
            assert!(action(ship, 3, true));
            assert_eq!(ship.part_gear(2).wheel_angle(), mid.wheel_angle());
            ship.step(1.);
            assert_eq!(ship.part_gear(2), Gear::Deployed);
            assert_eq!(ship.part_gear(3), Gear::Deployed);
            ship.toggle_gear();
            ship.step(0.8);
            let row = ship.stages.len() - 1;
            let failures = ship.thermal.deposit(row, 3, 0., [1e12; 8]);
            assert!(!failures.is_empty());
            ship.jam_gear();
            let jam = ship.part_gear(2);
            assert!(jam.jammed() && !jam.moving());
            ship.toggle_gear();
            ship.step(2.4);
            assert_eq!(ship.part_gear(2), jam);
            assert_eq!(ship.part_gear(3), jam);
            assert_eq!(ship.part_gear(4), Gear::Deployed);
            assert!(!action(ship, 2, true));
        }
    }

    #[test]
    fn spear_folds_its_mains_forward_after_rotation_then_extends_again() {
        use crate::flight::{Hold, Status};
        use crate::pilot::Sticks;

        // The nose folds aft. The mains fold forward to stay clear of
        // the next fuselage section. Exercise the runway departure, then
        // command a full return stroke from the clean flying state.
        let craft = Craft::decode(include_str!("../examples/sonic-jet.craft")).unwrap();
        let mut run = Session::recorded(craft, Start::Runway).unwrap();
        run.command(Command::Hold(Hold::Stability));
        run.command(Command::Throttle(1.));
        let intact = |f: &Flight| {
            assert_eq!(f.status, Status::Flying);
            assert!(f.impact_damage().iter().all(|&d| d == 0));
            assert_eq!(f.parts_lost, 0);
            assert_eq!(f.stress.damage, 0.);
            assert_eq!(f.heat_damage(), 0.);
            assert!(!f.gear_jammed());
        };
        // With a cold turbine, 95 m/s comes 63 ticks later. Keep the
        // 65-tick pull and both gear commands at the same offsets from it.
        for tick in 1..=711 {
            run.tick();
            let f = &run.run().sim;
            intact(f);
            match tick {
                250 => run.command(Command::Sticks(Sticks {
                    pitch: 1,
                    ..Default::default()
                })),
                315 => run.command(Command::Sticks(Sticks::default())),
                399 | 567 => {
                    let expected = if tick == 399 {
                        Gear::Deployed
                    } else {
                        Gear::Stowed
                    };
                    assert_eq!(f.gear(), expected);
                    assert!(f.altitude() > 20.);
                    if tick == 567 {
                        // Keep flying the clean departure in parallel with
                        // testing the return stroke on the original session.
                        let mut clean = run.checkpoint();
                        for _ in tick..1350 {
                            clean.tick();
                            intact(&clean.run().sim);
                            assert_eq!(clean.run().sim.gear(), Gear::Stowed);
                        }
                        let s = &clean.run().sim;
                        assert!(s.altitude() > 500. && s.horizontal_speed() > 390.);
                        eprintln!(
                            "Spear clean at tick 1350, {:.3} m altitude and {:.3} m/s horizontal",
                            s.altitude(),
                            s.horizontal_speed()
                        );
                    }
                    run.command(Command::Gear);
                }
                // Each free stroke takes exactly 144 ticks, including
                // the return that's still in progress at tick 660.
                400..=542 | 568..=710 => {
                    assert!(f.gear().moving());
                    assert_eq!(f.gear().extending(), tick > 567);
                    if matches!(tick, 471 | 639) {
                        assert!((f.gear().fraction() - 0.5).abs() < 1e-6);
                    }
                }
                543..=566 => assert_eq!(f.gear(), Gear::Stowed),
                711 => assert_eq!(f.gear(), Gear::Deployed),
                _ => {}
            }
        }
    }

    #[test]
    fn folding_wheel_session_restores_a_mixed_stroke_and_replays_the_reversal() {
        use crate::flight::{Gear, PartAction};
        use crate::recording::Recording;

        let craft = Craft::decode(CONDOR).unwrap();
        let mut live = Session::recorded(craft, Start::Orbit(Body::Earth)).unwrap();
        live.command(Command::Part {
            id: 2,
            action: PartAction::Gear(true),
        });
        for _ in 0..51 {
            live.tick();
        }
        let gear = live.run().sim.part_gear(2);
        assert!(gear.moving() && gear.extending());
        assert_eq!(live.run().sim.part_gear(3), gear);
        assert_eq!(live.run().sim.part_gear(4), Gear::Stowed);
        live.command(Command::Suspend(true));
        let mut restored = Session::from_snapshot(&live.snapshot().unwrap()).unwrap();
        for s in [&mut live, &mut restored] {
            s.command(Command::Suspend(false));
            s.command(Command::Gear);
            assert_eq!(s.run().sim.part_gear(3).wheel_angle(), gear.wheel_angle());
            for _ in 0..150 {
                s.tick();
            }
            assert_eq!(s.run().sim.part_gear(2), Gear::Stowed);
            assert_eq!(s.run().sim.part_gear(5), Gear::Deployed);
            s.command(Command::Suspend(true));
        }
        let expected = live.snapshot().unwrap();
        assert!(restored.snapshot().unwrap() == expected);
        let replay = Recording::decode(&live.recording().unwrap().encode().unwrap())
            .unwrap()
            .resume()
            .unwrap();
        assert!(replay.snapshot().unwrap() == expected);
    }
}
