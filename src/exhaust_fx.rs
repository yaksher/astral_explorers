//! One camera-relative volume per firing bell. Simulation state supplies
//! the exit pose, delivered thrust and local static pressure. No retained
//! particles, wall clock or frame history enter the effect.
use super::*;
use astral_explorers::{
    craft::{Nozzle, Propellant},
    render::MAX_EXHAUST,
};
use flight::PartPose;
#[path = "trail_fx.rs"]
mod trail_fx;
pub(super) use trail_fx::Trails;

// Map the pressure ratio to optical confinement. The fourth root keeps
// intermediate expansion visible over several decades of pressure.
pub(super) fn plume_confinement(ambient_atm: f64, reference_atm: f64) -> f64 {
    (ambient_atm / reference_atm.max(1e-6))
        .clamp(0., 1.)
        .sqrt()
        .sqrt()
}

// Low four seed bits, in the same order as ExhaustFamily in effects.metal.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(u32)]
enum Flame {
    Kerosene,
    F1,
    Merlin,
    MerlinVac,
    Hydrogen,
    Methane,
    Solid,
    Storable,
    Turbine,
    Ion,
    HotDuct,
}

impl Flame {
    fn of(v: Instance, solid: bool) -> Self {
        if solid {
            return Self::Solid;
        }
        match v.engine.map(|e| e.propellant) {
            Some(Propellant::Hydrogen) => return Self::Hydrogen,
            Some(Propellant::Methane) => return Self::Methane,
            _ => {}
        }
        match v.part {
            Part::F1 | Part::FiveF1 => Self::F1,
            Part::Merlin | Part::NineMerlin => Self::Merlin,
            Part::MerlinVac => Self::MerlinVac,
            _ if v.engine.is_some() => Self::Kerosene,
            Part::J2 | Part::J2Engine | Part::FiveJ2 | Part::RS25 | Part::RL10 | Part::TwinRL10 => {
                Self::Hydrogen
            }
            Part::LMDE | Part::LMDPS | Part::LMAPS | Part::AJ10 => Self::Storable,
            p if p.spec().ion_kw > 0. => Self::Ion,
            p if crate::air_power::high_speed(p.spec()) => Self::HotDuct,
            p if p.spec().airbreathing => Self::Turbine,
            p if p.jet() => Self::Storable,
            _ => Self::Kerosene,
        }
    }

    // Optical lengths in exit radii. Stock nozzles have thrust curves
    // but no exit pressure, so use representative pressure scales in atm.
    // Custom bells supply their own isentropic exit pressure. The signed
    // mismatch distinguishes underexpansion (positive) from overexpansion.
    fn profile(self, exit_atm: Option<f64>, pressure: f64) -> (f64, f64, f64) {
        let (reach, reference) = match self {
            Self::F1 => (52., 0.65),
            Self::Merlin => (62., 0.78),
            Self::MerlinVac => (32., 0.06),
            Self::Kerosene => (43., 0.6),
            Self::Hydrogen => (29., 0.16),
            Self::Methane => (38., 0.55),
            Self::Solid => (62., 0.8),
            Self::Storable => (20., 0.18),
            Self::Turbine => return (12., 1., 0.),
            Self::HotDuct => (17., 0.12),
            Self::Ion => return (12., 0., 0.),
        };
        let exit = exit_atm.unwrap_or(reference);
        let confinement = plume_confinement(pressure, exit);
        // Vacuum has no ambient gas to confine the shock cells.
        let mismatch = if pressure > 0. {
            ((exit - pressure) / (exit + pressure)).clamp(-1., 1.)
        } else {
            0.
        };
        (reach * (0.66 + 0.34 * confinement), confinement, mismatch)
    }
}

fn xyz(v: Vec3) -> [f32; 3] {
    [v.x as f32, v.y as f32, v.z as f32]
}

#[derive(Default)]
struct Footprint {
    point: Vec3,
    thrust: f64,
    height: f64,
}

impl Footprint {
    // A tangent plane is sufficient over the short reach of ground wash.
    // Combine a cluster into a single sheet instead of multiplying the
    // brightness and draw count by the number of firing nozzles.
    fn add(&mut self, p: Vec3, axis: Vec3, height: f64, thrust: f64) {
        if axis.y > -0.5 || height < -0.25 {
            return;
        }
        let depth = height.max(0.) / -axis.y;
        let reach = (thrust.sqrt() * 0.065).clamp(1., 240.);
        if depth >= reach {
            return;
        }
        let x = depth / reach;
        let weight = thrust * (1. - x * x * (3. - 2. * x));
        self.point = self.point + (p + axis * depth) * weight;
        self.height += x * weight;
        self.thrust += weight;
    }
}

struct Emitter<'a> {
    out: &'a mut Vec<Effect>,
    limit: usize,
    cam: &'a Camera,
    size: (f32, f32),
    tip: Vec3,
    axes: [Vec3; 3],
    age: f32,
    pressure: f64,
    ground: Option<f64>,
    footprint: Footprint,
}

// Both the instantaneous flame and the retained atmospheric trail start
// at the posed bell exits. Keep visibility and camera transforms downstream.
struct Stream {
    source: Vec3,
    axis: Vec3,
    radius: f32,
    force: f64,
    power: f64,
    family: Flame,
    exit_atm: Option<f64>,
    seed: u32,
}

fn engine(
    slot: usize,
    part: Instance,
    shape: (PartPose, PartCrush),
    nozzle: Nozzle,
    steering: Option<Vec3>,
    thrust: (f64, f64),
    visit: &mut impl FnMut(Stream),
) {
    let (mount, fold) = shape;
    let (force, rated) = thrust;
    if force <= 0.
        || rated <= 0.
        || part.floating
        || !part.exposed
        || part.part.spec().shaft_power_kw() > 0.
    {
        return;
    }
    let family = Flame::of(part, nozzle.solid);
    // Map-relative thrust can be near 100% just before flameout.
    // Scale the luminous duct by delivered newtons at design rating
    // so the plume also fades when the local atmosphere thins out.
    let reference = if family == Flame::HotDuct {
        part.part.spec().thrust
    } else {
        rated
    };
    let power = (force / reference).min(1.).sqrt();
    let count = if part.part.motor() && part.part.spec().model.is_empty() {
        part.bell_centers().len().max(1)
    } else {
        1
    };
    let mut seed = (slot as u32).wrapping_mul(0x853c49e6);
    vehicle::each_bell(slot, part, fold, |bell, exit, radius| {
        if radius <= 0. {
            return;
        }
        seed = seed.wrapping_add(0x9e3779b9);
        let pose = steering.map_or(mount, |axis| bell.aimed(mount, axis));
        visit(Stream {
            source: pose.point(exit),
            axis: pose.direction(bell.axis) * -1.,
            radius,
            force: force / count as f64,
            power,
            family,
            exit_atm: nozzle.exit_atm,
            seed,
        });
    });
}

fn ship_streams(f: &Flight, steered: bool, mut visit: impl FnMut(Stream)) {
    // Companions use the passive, unsteered hull mesh.
    let steering = if steered { f.gimbal_axes() } else { &[] };
    let mut output = f.engine_outputs();
    for (slot, &part) in f.display_group().instances.iter().enumerate() {
        let force = output(slot);
        if force <= 0. {
            continue;
        }
        engine(
            slot,
            part,
            (
                f.part_poses()
                    .get(slot)
                    .copied()
                    .unwrap_or(PartPose::IDENTITY),
                f.part_crush().get(slot).copied().unwrap_or_default(),
            ),
            f.nozzle(slot),
            steering
                .iter()
                .find(|(id, _)| *id == slot)
                .map(|&(_, axis)| axis),
            (force, f.engine_rating(slot).thrust),
            &mut visit,
        );
    }
}

impl Emitter<'_> {
    fn draw(&mut self, stream: Stream) {
        if self.out.len() >= self.limit {
            return;
        }
        let Stream {
            family,
            radius,
            force,
            power,
            seed,
            ..
        } = stream;
        let (reach, confinement, mismatch) = family.profile(stream.exit_atm, self.pressure);
        let [x, y, z] = self.axes;
        let world = |v: Vec3| x * v.x + y * v.y + z * v.z;
        let source = self.tip + world(stream.source);
        let center = source - self.cam.eye;
        let axis = world(stream.axis);
        if let Some(ground) = self.ground
            && !matches!(family, Flame::Ion | Flame::Turbine | Flame::HotDuct)
        {
            self.footprint.add(source, axis, source.y - ground, force);
        }
        let r = f64::from(radius);
        let length = r * reach * power;
        let delta = axis * length;
        // A zero clearance field leaves the volume unrestricted.
        let clearance = self
            .ground
            .filter(|_| axis.y < -0.01)
            .map_or(0., |ground| ((source.y - ground) / -axis.y).max(0.05 * r));
        // Match exhaustVertex's longest reach and widest section.
        // A dry turbine can be off screen while its wake is visible.
        let (slope, extension) = match family {
            Flame::Turbine => (0.19, 2.35),
            Flame::Ion => (0.14, 1.),
            _ => (0.16 + 0.74 * (1. - confinement), 1.32),
        };
        let wake = if confinement > 0.28 { extension } else { 1. };
        let half = 0.5 * length * wake;
        let bound = half.hypot(2.5 * r + length * slope.max(0.145 * wake));
        if length <= 0.001
            || !self
                .cam
                .visible(center + axis * half, bound, self.size.0, self.size.1)
        {
            return;
        }
        self.out.push(Effect {
            center: xyz(center),
            normal: [power as f32, clearance as f32, mismatch as f32],
            direction: xyz(delta),
            air: confinement as f32,
            scale: radius,
            age: self.age,
            kind: Effect::EXHAUST,
            seed: seed & !15 | family as u32,
        });
    }
}

pub(super) fn draw(out: &mut Vec<Effect>, cam: &Camera, focus: &Flight, width: f32, height: f32) {
    let limit = out.len() + MAX_EXHAUST;
    let up = focus.up();
    let east = focus.east();
    let south = east.cross(up);
    let local = |v: Vec3| Vec3::new(v.dot(east), v.dot(up), v.dot(south));
    for f in focus.ships() {
        if !f.under_thrust() || out.len() >= limit {
            continue;
        }
        let offset = f.pos - focus.pos;
        if offset.len() > 100_000. {
            continue;
        }
        let age = f.time.rem_euclid(128.) as f32;
        let ground = (f.body.is_solid() && f.center_altitude() < 1000.).then(|| {
            offset.dot(up) - f.center_altitude() + f.terrain().height(f.body, f.up(), f.time)
        });
        let right = local(f.right());
        let nose = local(f.direction());
        let mut emitter = Emitter {
            out,
            limit,
            cam,
            size: (width, height),
            tip: local(offset + f.model_tip_offset()),
            axes: [right, nose, right.cross(nose)],
            age,
            pressure: f.pressure_atm(),
            ground,
            footprint: Footprint::default(),
        };
        ship_streams(f, std::ptr::eq(f, focus), |s| emitter.draw(s));
        let footprint = emitter.footprint;
        if footprint.thrust > 100. && out.len() < limit {
            let origin = footprint.point * (1. / footprint.thrust) - cam.eye;
            let radius = (footprint.thrust.sqrt() * 0.004).clamp(0.26, 40.);
            if cam.visible(origin, 7.5 * radius, width, height) {
                out.push(Effect {
                    center: xyz(origin),
                    normal: [0., (f.time * 0.45).clamp(0., 1.) as f32, 0.],
                    direction: [0., (footprint.height / footprint.thrust) as f32, 0.],
                    air: relative_density(f.body, f.time, f.pos).clamp(0., 1.) as f32,
                    scale: radius as f32,
                    age,
                    kind: Effect::WASH,
                    seed: 0xa113e9f1,
                });
            }
        }
    }
    detached(
        out,
        limit,
        cam,
        (width, height),
        focus.pos,
        local,
        focus.debris(),
    );
}

// The space center also draws live craft as passive hulls. Match the
// released hardware transform and use the burn command held at separation.
pub(in crate::spatial) fn detached(
    out: &mut Vec<Effect>,
    limit: usize,
    cam: &Camera,
    size: (f32, f32),
    origin: Vec3,
    local: impl Fn(Vec3) -> Vec3 + Copy,
    hulls: &[Debris],
) {
    for d in hulls {
        if out.len() >= limit {
            break;
        }
        if (d.pos - origin).len() > 100_000. || !d.instances().iter().any(|v| v.firing) {
            continue;
        }
        let axes = d.basis().map(local);
        let c = d.center_of_mass();
        let mut emitter = Emitter {
            out,
            limit,
            cam,
            size,
            axes,
            tip: local(d.pos - origin) - axes[0] * c.x - axes[1] * c.y - axes[2] * c.z,
            age: d.time.rem_euclid(128.) as f32,
            pressure: d.pressure_atm(),
            ground: None,
            footprint: Footprint::default(),
        };
        detached_streams(d, |s| emitter.draw(s));
    }
}

fn detached_streams(d: &Debris, mut visit: impl FnMut(Stream)) {
    for (slot, &part) in d.instances().iter().enumerate().filter(|(_, v)| v.firing) {
        engine(
            slot,
            part,
            (
                d.part_poses()
                    .get(slot)
                    .copied()
                    .unwrap_or(PartPose::IDENTITY),
                d.part_crush().get(slot).copied().unwrap_or_default(),
            ),
            d.nozzle(slot),
            None,
            (d.engine_output(slot), d.engine_rating(slot).thrust),
            &mut visit,
        );
    }
}

#[cfg(test)]
pub(in crate::spatial) fn capture(f: &Flight) -> Vec<Effect> {
    let mut out = Vec::new();
    draw(&mut out, &camera(), f, 1440., 900.);
    out
}

#[cfg(test)]
fn camera() -> Camera {
    Camera {
        eye: Vec3::Z * 280.,
        tip: Vec3::ZERO,
        forward: Vec3::Z * -1.,
        right: Vec3::X,
        up: Vec3::Y,
        center: (720., 450.),
        focal: 860.,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::craft::{Craft, EngineDesign, Propellant};
    #[test]
    fn confinement_tracks_ambient_and_design_pressure() {
        let profile = |ambient| Flame::Merlin.profile(Some(0.8), ambient);
        let (short, vacuum, _) = profile(0.);
        let (middle, thin, _) = profile(0.05);
        let (long, dense, _) = profile(1.);
        assert!(short < middle && middle < long);
        assert_eq!((vacuum, thin, dense), (0., 0.5, 1.));
        let (reach, confinement, _) = Flame::Merlin.profile(Some(0.04), 0.05);
        assert_eq!((reach, confinement), (long, dense));
    }

    #[test]
    fn rocket_pressure_mismatch_tracks_both_signs_and_vanishes_at_match_and_in_vacuum() {
        let mismatch = |exit, ambient| Flame::Merlin.profile(exit, ambient).2;
        assert_eq!(mismatch(Some(0.75), 0.25), 0.5);
        assert_eq!(mismatch(Some(0.25), 0.75), -0.5);
        assert_eq!(mismatch(Some(0.75), 0.75), 0.);
        assert_eq!(mismatch(None, 0.78), 0.);
        assert_eq!(mismatch(Some(0.75), 0.), 0.);
        assert_eq!(Flame::Turbine.profile(Some(0.75), 0.25).2, 0.);
        assert_eq!(Flame::Ion.profile(Some(0.75), 0.25).2, 0.);
    }

    #[test]
    fn turbine_exhaust_follows_runway_throttle() {
        use astral_explorers::{pilot::Command, recording::Start};
        let c = Craft::decode(include_str!("../examples/ducted-jet.craft")).unwrap();
        let mut run = Start::Runway.run(&c).unwrap();
        assert!(capture(&run.sim).is_empty());
        run.command(Command::Throttle(1.));
        assert!(capture(&run.sim).is_empty());
        for _ in 0..90 {
            run.tick();
        }
        let plumes = capture(&run.sim);
        assert_eq!(plumes.len(), 1);
        assert_eq!(plumes[0].seed & 15, Flame::Turbine as u32);
        assert_eq!(plumes[0].kind, Effect::EXHAUST);
        assert_eq!(plumes[0].normal[2], 0.);

        // Aim a tight side view beyond the luminous wake. Its longer
        // mixing layer still crosses the viewport at 1.65 jet lengths.
        let mut cam = camera();
        let start = cam.eye + vector(plumes[0].center);
        let delta = vector(plumes[0].direction);
        cam.right = delta.normalized();
        cam.forward = cam.right.cross(Vec3::Y).normalized();
        cam.up = cam.right.cross(cam.forward);
        cam.focal = 4000.;
        let mut out = Vec::new();
        for (distance, count) in [(1.65, 1), (4., 0)] {
            cam.eye = start + delta * distance - cam.forward * delta.len();
            out.clear();
            draw(&mut out, &cam, &run.sim, 1440., 900.);
            assert_eq!(out.len(), count);
        }
    }

    #[test]
    fn nine_merlin_cluster_keeps_all_bells_even_at_the_burst_limit() {
        let c = Craft::decode("KSP7 0 ~02F0a~02AAa~01AFa").unwrap();
        let mut f = Flight::try_new(&c).unwrap();
        f.orbit_test();
        f.set_throttle(1.);
        let packets = capture(&f);
        assert_eq!(packets.len(), 9);
        for (i, p) in packets.iter().enumerate() {
            assert_eq!(p.seed & 15, Flame::Merlin as u32);
            assert!(
                packets[..i]
                    .iter()
                    .all(|earlier| earlier.center != p.center)
            );
        }
        let mut out = vec![
            Effect {
                kind: Effect::FIRE,
                ..packets[0]
            };
            MAX_EFFECTS
        ];
        draw(&mut out, &camera(), &f, 1440., 900.);
        assert_eq!(out[MAX_EFFECTS..], packets);
    }

    #[test]
    fn fixed_and_moving_bells_share_one_footprint_and_go_cold_at_cutoff() {
        let mut f = Flight::try_new(&Craft::lunar()).unwrap();
        assert!(capture(&f).is_empty());
        f.set_autopilot(false);
        f.launch();
        f.set_sas(false);
        f.steer(1., 0., 0.);
        f.step(0.1);
        let packets = capture(&f);
        assert_eq!(packets, capture(&f));
        assert_eq!(packets.len(), 6);
        let wash = packets.last().unwrap();
        assert_eq!(wash.kind, Effect::WASH);
        assert!((f64::from(wash.center[1]) + f.center_altitude()).abs() < 0.02);
        let &[(slot, thrust)] = f.gimbal_axes() else {
            panic!("no F-1 steering")
        };
        assert_eq!(f.display_group().instances[slot].part, Part::FiveF1);
        let n = f.direction();
        let r = f.right();
        let axis = r * thrust.x + n * thrust.y + r.cross(n) * thrust.z;
        let local = |v: Vec3| {
            Vec3::new(
                v.dot(f.east()),
                v.dot(f.up()),
                v.dot(f.east().cross(f.up())),
            )
        };
        assert!((axis - n).len() > 0.005);
        for (i, p) in packets[..5].iter().enumerate() {
            assert_eq!(p.kind, Effect::EXHAUST);
            assert_eq!(p.seed & 15, Flame::F1 as u32);
            assert!(p.air > 0.97);
            assert!(p.normal[2] < 0.);
            assert!(
                packets[..i]
                    .iter()
                    .all(|earlier| earlier.center != p.center)
            );
            let [x, y, z] = p.direction.map(f64::from);
            let trail = Vec3::new(x, y, z);
            assert!(trail.len() > 50.);
            assert!(p.normal[1] > 0. && p.normal[1] < 1.);
            let expected = local(if i == 4 { n } else { axis });
            assert!(expected.dot(trail.normalized()) < -0.99999, "bell {i}");
        }
        f.set_throttle(0.);
        assert!(capture(&f).is_empty());
    }

    #[test]
    fn orbital_wake_responds_to_the_actual_motor_and_throttle_without_ground_steam() {
        for (code, family) in [
            (430, Flame::Merlin),
            (432, Flame::MerlinVac),
            (433, Flame::Hydrogen),
            (438, Flame::Storable),
        ] {
            let c = Craft::decode(&format!("KSP7 0 ~02F0a~02AAa~{code:04X}a")).unwrap();
            let mut f = Flight::try_new(&c).unwrap();
            f.orbit_test();
            f.set_throttle(1.);
            let full = capture(&f);
            let [p] = &full[..] else {
                panic!("expected one bell for {code}, got {full:?}")
            };
            assert_eq!(p.kind, Effect::EXHAUST);
            assert_eq!(p.seed & 15, family as u32);
            assert_eq!(p.air, 0.);
            assert_eq!(p.normal[2], 0.);
            f.set_throttle(0.25);
            let reduced = capture(&f);
            assert_eq!(reduced[0].center, p.center);
            for (a, b) in p.direction.into_iter().zip(reduced[0].direction) {
                assert!((b - a * 0.5).abs() < 0.0001);
            }
            let mut v = f.display_group().instances[2];
            if let Some(mut design) = EngineDesign::for_part(v.part) {
                design.propellant = Propellant::Hydrogen;
                v.engine = Some(design);
                assert_eq!(Flame::of(v, false), Flame::Hydrogen);
                design.propellant = Propellant::Methane;
                v.engine = Some(design);
                assert_eq!(Flame::of(v, false), Flame::Methane);
            }
        }
        let c = Craft::decode(include_str!("../examples/ion-probe.craft")).unwrap();
        let mut f = Flight::try_new(&c).unwrap();
        f.orbit_test();
        f.set_throttle(1.);
        assert!(f.under_thrust());
        let p = capture(&f)[0];
        assert_eq!(p.seed & 15, Flame::Ion as u32);
        assert_eq!(p.normal[2], 0.);
    }
}
