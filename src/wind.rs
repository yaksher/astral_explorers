//! Frozen assembly flow test. One bake for all stage geometries. Every
//! sample uses the flight pressure, strip, exposure and cold skin laws.
use super::{ATMOSPHERE, Gear, Group, Report, Vec3, atmosphere::Layer};
pub use crate::airframe::WingPolar;
use crate::airframe::{Airframe, ControlSurface, Entry, Flow, Loads, Readings};
use std::sync::Arc;

/// Angles in radians. Positive incidence pitches the nose from +Y
/// toward +X. Roll selects the incidence plane, +π/2 points it at +Z.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wind {
    pub mach: f64,
    pub altitude: f64,
    pub incidence: f64,
    pub roll: f64,
    /// Pitch actuator demand from −1 to +1.
    pub control: f64,
    /// Roll demand about the nose (+Y), independent of test roll angle.
    pub roll_control: f64,
    pub gear_down: bool,
    /// Uniform fraction of the propellant carried by this stage layout.
    pub fuel: f64,
}
impl Default for Wind {
    fn default() -> Self {
        Self {
            mach: 0.8,
            altitude: 10_000.,
            incidence: 0.,
            roll: 0.,
            control: 0.,
            roll_control: 0.,
            gear_down: false,
            fuel: 1.,
        }
    }
}

impl Wind {
    /// Travel, positive lift and pitch axes in the assembly frame.
    pub fn axes(self) -> [Vec3; 3] {
        let (az, ax) = self.roll.sin_cos();
        let radial = Vec3::new(ax, 0., az);
        let (s, c) = self.incidence.sin_cos();
        [
            Vec3::Y * c - radial * s,
            radial * c + Vec3::Y * s,
            Vec3::Y.cross(radial),
        ]
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Reading {
    pub center: Vec3,
    pub mass: f64,
    pub speed: f64,
    pub pressure: f64,
    pub reynolds_per_m: f64,
    pub drag: f64,
    pub lift: f64,
    pub pitch: f64,
    /// Force in body coordinates and moment about the wet mass center.
    pub force: Vec3,
    pub moment: Vec3,
    /// Absorbed heat rate at initial skin temperature, in watts.
    pub watts: f64,
    /// Low nibble for integral engine fins, bit 4 for separate wing panels.
    pub stalled: u8,
    /// Four integral engine hinges, independent of separate wing panels.
    pub has_fins: bool,
    pub has_panels: bool,
    pub fins: [f32; 4],
}

/// Force, intrinsic couple at the part center and heat rate, in SI.
#[derive(Clone, Copy, Debug)]
pub struct Site {
    pub force: Vec3,
    pub couple: Vec3,
    pub watts: f64,
}

pub struct Tunnel {
    frame: Airframe,
    groups: Arc<Vec<Group>>,
    loads: Vec<Loads>,
    watts: Vec<f64>,
    sampled: Option<(usize, Vec3, Vec3)>,
}

impl Tunnel {
    pub fn new(report: &Report) -> Result<Self, &'static str> {
        let Some(launch) = report.groups.last() else {
            return Err("The bay is empty");
        };
        let n = launch.instances.len();
        Ok(Self {
            frame: Airframe::new(report),
            groups: Arc::clone(&report.groups),
            loads: Vec::with_capacity(n),
            watts: Vec::with_capacity(n),
            sampled: None,
        })
    }

    /// Physical slots in the sampled group's instance order. Stays
    /// available until the next successful sample.
    pub fn sites(&self) -> impl ExactSizeIterator<Item = Site> + '_ {
        self.loads.iter().zip(&self.watts).map(|(l, &watts)| Site {
            force: l.force,
            couple: l.torque,
            watts,
        })
    }

    /// Evaluate hinge poses only when displaying a sample, outside sweeps.
    pub fn control_surfaces(&self) -> impl Iterator<Item = ControlSurface> + '_ {
        self.sampled.into_iter().flat_map(|(row, center, command)| {
            self.frame.control_surfaces(row, center, command.into())
        })
    }

    /// No flight step, engine plume, spin or evolving temperature. Row
    /// indices match the bay. The largest index is the first activation.
    pub fn sample(&mut self, row: usize, w: Wind) -> Result<Reading, &'static str> {
        let group = self.groups.get(row).ok_or("Unknown stage")?;
        if !(0.0..=100.).contains(&w.mach)
            || !(0.0..ATMOSPHERE).contains(&w.altitude)
            || !w.incidence.is_finite()
            || !w.roll.is_finite()
            || !(-1.0..=1.).contains(&w.control)
            || !(-1.0..=1.).contains(&w.roll_control)
            || !(0.0..=1.).contains(&w.fuel)
        {
            return Err("Invalid wind test");
        }
        let layer = Layer::at(super::Body::Earth, w.altitude).ok_or("Outside the atmosphere")?;
        let speed = w.mach / layer.inverse_sound();
        let [along, normal, axis] = w.axes();
        let command = axis * w.control + Vec3::Y * w.roll_control;
        let props = self
            .frame
            .moments(row, group.stage.loads.iter().map(|kg| kg * w.fuel));
        let gear = if w.gear_down {
            Gear::Deployed
        } else {
            Gear::Stowed
        };
        let flow = Flow {
            density: layer.density,
            inverse_sound: layer.inverse_sound(),
            velocity: along * speed,
            omega: Vec3::ZERO,
            fins: command.into(),
        };
        self.loads.clear();
        self.watts.clear();
        self.loads.resize(group.instances.len(), Loads::default());
        self.watts.resize(group.instances.len(), 0.);
        let mut stalled = 0;
        let total = self.frame.loads(
            props,
            gear,
            flow,
            Some(Readings {
                entry: Some(Entry::cold(layer.density, layer.temperature)),
                sites: &mut self.loads,
                watts: &mut self.watts,
                stalled: &mut stalled,
            }),
        );
        self.sampled = Some((row, props.center, command));
        Ok(Reading {
            center: props.center,
            mass: props.mass,
            speed,
            pressure: 0.5 * layer.density * speed * speed,
            reynolds_per_m: layer.reynolds_per_m(speed),
            drag: -total.force.dot(along),
            lift: total.force.dot(normal),
            pitch: total.torque.dot(axis),
            force: total.force,
            moment: total.torque,
            watts: self.watts.iter().sum(),
            stalled,
            has_panels: self.frame.has_panels(row),
            has_fins: self.frame.fin_condition(row).is_some_and(|f| f.can_steer()),
            fins: self.frame.fin_angles(row, command.into()),
        })
    }
}

#[test]
fn t07_frozen_wind_sweep() {
    use super::Craft;
    let report = Craft::default().check();
    let mut tunnel = Tunnel::new(&report).unwrap();
    let launch = report.groups.len() - 1;
    let mut max_error = 0_f64;
    let mut max_parity = 0_f64;
    for (row, group) in report.groups.iter().enumerate().rev() {
        for mach in [0.3, 0.8, 1., 1.2, 2., 5.] {
            for roll in [0., std::f64::consts::FRAC_PI_4, std::f64::consts::FRAC_PI_2] {
                for control in [-1., 0., 1.] {
                    for deg in (0..=20).step_by(2) {
                        let w = Wind {
                            mach,
                            incidence: (deg as f64).to_radians(),
                            roll,
                            control,
                            ..Wind::default()
                        };
                        let a = tunnel.sample(row, w).unwrap();
                        let mut sum = Loads::default();
                        let mut heat = 0.;
                        for (p, l) in group.instances.iter().zip(tunnel.sites()) {
                            let [x, y, z] = p.center();
                            let arm = Vec3::new(x.into(), y.into(), z.into()) - a.center;
                            sum.force = sum.force + l.force;
                            sum.torque = sum.torque + l.couple + arm.cross(l.force);
                            heat += l.watts;
                        }
                        assert_eq!(heat, a.watts);
                        assert!(a.drag > 0. && a.watts >= 0. && a.watts <= 0.4 * a.speed * a.drag);
                        let scale = a.pressure;
                        let err =
                            ((sum.force - a.force).len() + (sum.torque - a.moment).len()) / scale;
                        max_error = max_error.max(err);
                        let b = tunnel
                            .sample(
                                row,
                                Wind {
                                    control: -control,
                                    incidence: -w.incidence,
                                    ..w
                                },
                            )
                            .unwrap();
                        let parity = ((a.lift + b.lift).abs()
                            + (a.pitch + b.pitch).abs()
                            + (a.drag - b.drag).abs())
                            / scale;
                        max_parity = max_parity.max(parity);
                        assert!(parity < 1e-8, "{row} {w:?} {parity}");
                        if row == launch && deg == 0 && control != 0. {
                            assert!(control * a.pitch > 0.);
                            assert!(tunnel.control_surfaces().any(|c| c.angle.abs() > 0.));
                        }
                        if row == launch && deg == 2 && control == 0. {
                            assert!(a.pitch < 0., "{row} {w:?} {}", a.pitch);
                        }
                    }
                }
            }
        }
    }
    eprintln!("parity/q {max_parity:e} load reconstruction/q {max_error:e}");
    assert!(max_error < 1e-8);
    let w = Wind::default();
    let before = tunnel.sample(launch, w).unwrap();
    let after = tunnel.sample(0, w).unwrap();
    let down = tunnel
        .sample(
            0,
            Wind {
                gear_down: true,
                ..w
            },
        )
        .unwrap();
    eprintln!(
        "axial drag {:.4} N -> {:.4} N, deployed {:.4} N",
        before.drag, after.drag, down.drag
    );
    assert!(before.drag > after.drag && down.drag > after.drag);
    let n = tunnel.sites().len();
    assert_eq!(n, report.groups[0].instances.len());
    assert!(
        tunnel
            .sample(
                launch,
                Wind {
                    mach: f64::NAN,
                    ..w
                }
            )
            .is_err()
    );
    assert_eq!(tunnel.sites().len(), n);
}

#[test]
fn t07_frozen_wind_matches_live_sites_across_staging() {
    use super::{Body, Craft, EARTH_RADIUS, Flight};
    let mut f = Flight::try_new(&Craft::default()).unwrap();
    let mut tunnel = Tunnel::new(&f.layout).unwrap();
    f.launch();
    f.set_throttle(0.);
    let mut worst = 0_f64;
    for row in (0..f.stages.len()).rev() {
        for (gear_down, degrees) in [(false, 8_f64), (true, 8.), (false, 36.)] {
            let w = Wind {
                mach: 2.,
                incidence: degrees.to_radians(),
                control: 0.5,
                gear_down,
                ..Wind::default()
            };
            let sample = tunnel.sample(row, w).unwrap();
            let props = f.airframe.properties(&f.stages);
            let (s, c) = w.incidence.sin_cos();
            let v = Vec3::new(-s, c, 0.) * sample.speed;
            f.pos = Vec3::Y * (EARTH_RADIUS + w.altitude);
            f.vel = Body::Earth.surface_velocity(f.pos) + f.attitude.basis.world(v);
            f.attitude.match_surface_spin(f.body, props.inertia);
            f.airframe
                .advance_surfaces(props, (Vec3::Z * -w.control).into());
            if gear_down {
                f.toggle_gear();
                f.gear = f.gear.after(3.);
            }
            let arc = f.arc();
            let mut air = f.attitude.air(&f.airframe, props, f.gear);
            let (moment, _, _) = f.attitude.torque(
                &mut air,
                (&arc, &f.ground.hulls[row], &f.terrain),
                &f.thermal,
                Default::default(),
                0.,
            );
            assert!((sample.mass - f.mass()).abs() < 1e-7);
            assert!((sample.center - props.center).len() < 1e-7);
            assert!((sample.force - f.attitude.basis.local(f.attitude.aero_force)).len() < 1e-6);
            assert!((sample.moment - f.attitude.basis.local(moment)).len() < 1e-6);
            assert_eq!(sample.fins, f.fin_angles());
            assert_eq!(sample.stalled, f.attitude.stalled);
            assert_eq!(f.panels_stalled(), degrees == 36. && sample.has_panels);
            for (i, p) in tunnel.sites().enumerate() {
                let live = f.attitude.parts[i];
                worst = worst
                    .max((live.force - p.force).len())
                    .max((live.torque - p.couple).len())
                    .max((f.attitude.absorbed[i] - p.watts).abs());
            }
            if gear_down {
                f.toggle_gear();
                f.gear = f.gear.after(3.);
            }
        }
        if row > 0 {
            assert!(f.stage());
        }
    }
    eprintln!("worst live force, torque or power error {worst:e}");
    assert!(worst < 1e-6);
}
