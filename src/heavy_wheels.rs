//! The same four-wheel test carriage carries a variable load on the Earth runway.
//! The probe supplies command and the unpowered tank supplies ballast and charge.
use crate::{
    craft::{Craft, Part},
    flight::{CONTROL_DT, EARTH_G, Flight, Fracture, Status, Vec3},
};

fn carriage(wheel: Part, fill: u8) -> Flight {
    let mut craft = Craft::empty();
    craft.insert(Part::Probe, 0).unwrap();
    craft.insert(Part::SIVB, 1).unwrap();
    let mut tank = craft.config(1).unwrap();
    tank.fuel = fill;
    tank.oxidizer = fill;
    craft.set_config(1, tank).unwrap();
    // These four single placements isolate the load path of each bearing.
    for offset in [-500, 500] {
        for degrees in [160, 200] {
            craft.attach(wheel, 1, degrees, offset, 1).unwrap();
        }
    }
    let restored = Craft::decode(&craft.encode()).unwrap();
    assert_eq!(restored, craft);
    let mut f = Flight::runway(&restored).unwrap();
    let cargo = Part::SIVB.spec();
    let mass = Part::Probe.spec().dry
        + cargo.dry
        + cargo.fuel * f64::from(fill) / 100.
        + 4. * wheel.spec().dry;
    assert!((mass - f.mass()).abs() < 1e-6);
    assert_eq!(f.attachment_loads().len(), 5);
    f.set_sas(false);
    f
}

#[derive(Default)]
struct Loads {
    peak: f64,
    wear: f64,
    forces: [f64; 4],
    loaded: [bool; 4],
    braked: [bool; 4],
}

impl Loads {
    fn advance(&mut self, f: &mut Flight, ticks: usize, drive: i8) {
        for _ in 0..ticks {
            f.drive_wheels([0, drive]);
            f.step(CONTROL_DT);
            self.peak = self.peak.max(f.stress.utilization);
            self.wear = self.wear.max(f.stress.damage);
            if f.parts_lost != 0 {
                break;
            }
            let hull = &f.ground.hulls[0];
            for point in &hull.points {
                if point.push > 0. {
                    assert_ne!(
                        point.roll,
                        Vec3::ZERO,
                        "non-wheel support on {}",
                        point.part
                    );
                    let i = point.part - 2;
                    self.loaded[i] = true;
                    let tyre = hull.shape.frames[point.part].kind.spec().wheels();
                    self.braked[i] |=
                        drive == 0 && point.grip == tyre.braking && point.motor.is_none();
                }
            }
            for load in f.attachment_loads() {
                if let [1, slot] = load.slots {
                    let peak = &mut self.forces[slot - 2];
                    *peak = peak.max(load.force.len());
                }
            }
        }
    }

    fn stopped_intact(&self, f: &Flight) {
        self.check(f);
        assert_eq!(self.braked, [true; 4]);
        assert_eq!(f.status, Status::Landed);
        assert!(f.horizontal_speed() < 1e-6);
    }

    fn check(&self, f: &Flight) {
        assert_eq!(f.parts_lost, 0);
        assert!(self.peak < 1., "peak yield {}", self.peak);
        assert_eq!(self.wear, 0.);
        assert_eq!(f.stress.permanent, 0.);
        assert!(
            f.ground.loss.iter().all(|&loss| loss == 0.),
            "{:?}",
            f.ground.loss
        );
        assert!(f.attachment_loads().all(|a| a.damage == 0.));
        assert_eq!(self.loaded, [true; 4]);
        assert!(
            self.forces
                .into_iter()
                .all(|n| n > 0.05 * f.mass() * EARTH_G),
            "{:?}",
            self.forces
        );
    }
}

fn roll(wheel: Part, fill: u8) -> (Flight, Loads) {
    let mut f = carriage(wheel, fill);
    let mut loads = Loads::default();
    assert!(!f.has_wheel_drive());
    let mass = f.mass();
    f.vel = f.vel + f.direction() * 10.;
    // Release the automatic brakes. The test carriage has no engines.
    f.set_throttle(0.001);
    loads.advance(&mut f, 90, 0);
    let speed = f.horizontal_speed();
    assert!((9.0..9.9).contains(&speed), "{wheel:?} roll {speed}");
    f.set_throttle(0.);
    loads.advance(&mut f, 210, 0);
    eprintln!(
        "{} {fill}% {:.1} kg roll {speed:.3} m/s max yield {:.3} peak N {:.0?} wear {:.6} lost {}",
        wheel.spec().name,
        mass,
        loads.peak,
        loads.forces,
        loads.wear,
        f.parts_lost
    );
    (f, loads)
}

#[test]
fn aircraft_roll_and_brake_under_load() {
    for (wheel, fill) in [
        (Part::CaravanGear, 16),
        (Part::Dash8Gear, 16),
        (Part::KestrelGear, 30),
        (Part::CondorGear, 50),
        (Part::MammothGear, 50),
    ] {
        let (f, loads) = roll(wheel, fill);
        loads.stopped_intact(&f);
    }
}

#[test]
fn loaded_rovers_draw_power_and_stop_on_release() {
    for (wheel, fill, floor) in [
        (Part::TrailWheel, 0, 5.9),
        (Part::TrailWheel, 8, 2.9),
        (Part::TrailWheel, 25, 0.5),
        (Part::QuarryWheel, 50, 3.9),
    ] {
        let mut f = carriage(wheel, fill);
        let start = f.electricity().charge;
        let mut loads = Loads::default();
        assert!(f.has_wheel_drive());
        loads.advance(&mut f, 300, 1);
        let speed = f.horizontal_speed();
        let draw = start - f.electricity().charge;
        assert!(speed > floor && speed <= wheel.spec().hub_speed + 0.01);
        assert!(
            draw > 0.5 * f.mass() * speed.powi(2) / crate::flight::rover::WORK_PER_KJ
                && draw < start
        );
        loads.advance(&mut f, 210, 0);
        loads.stopped_intact(&f);
        eprintln!(
            "{} {fill}% {:.1} kg drive {speed:.3} m/s draw {draw:.1} kJ max yield {:.3} peak N {:.0?}",
            wheel.spec().name,
            f.mass(),
            loads.peak,
            loads.forces
        );
    }
}

#[test]
fn a_loaded_rover_can_exceed_the_motor_limit_without_breaking_the_axle() {
    let mut f = carriage(Part::TrailWheel, 50);
    let mut loads = Loads::default();
    loads.advance(&mut f, 300, 1);
    loads.check(&f);
    assert!(f.has_control() && f.has_wheel_drive());
    assert!(f.horizontal_speed() < 0.02);
}

#[test]
fn excess_load_can_damage_or_detach_wheel_mounts() {
    // Repeat the 50% cargo stop on stock twins, then overload the new fittings.
    for (wheel, fill) in [(Part::Dash8Gear, 50), (Part::KestrelGear, 100)] {
        let (f, loads) = roll(wheel, fill);
        assert!(loads.peak > 1. && f.parts_lost > 0);
        assert_eq!(f.last_break, Some(Fracture::Detached(wheel)));
    }
    for wheel in [Part::MammothGear, Part::CondorGear] {
        let (f, loads) = roll(wheel, 100);
        assert!(loads.peak > 1. && (loads.wear > 0. || f.parts_lost > 0));
    }
    let perseverance = Part::from_code(731).unwrap();
    let mut f = carriage(perseverance, 50);
    Loads::default().advance(&mut f, 300, 1);
    assert_eq!(f.last_break, Some(Fracture::Detached(perseverance)));
}
