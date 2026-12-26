//! Frozen assembly flow test. One bake for all stage geometries. Every
//! sample uses the flight pressure, strip, exposure and cold skin laws.
use super::{ATMOSPHERE, Gear, Group, Report, Vec3, atmosphere::Layer};
use crate::airframe::{Airframe, ControlSurface, Entry, Flow, Loads, Properties, Readings};
pub use crate::airframe::{AreaRule, LiftSweep, WingPolar};
use std::sync::Arc;

#[path = "wind_frame.rs"]
mod frame;
pub use frame::FrameTest;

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

impl LiftSweep {
    /// Prepare one series of winds at neutral controls. Angles are in
    /// radians, using the same lift plane as [Wind::axes].
    pub fn new(
        altitude: f64,
        incidence: f64,
        roll: f64,
        speeds: impl IntoIterator<Item = f64>,
    ) -> Result<Self, &'static str> {
        if !(0.0..ATMOSPHERE).contains(&altitude) || !incidence.is_finite() || !roll.is_finite() {
            return Err("Invalid wind test");
        }
        let layer = Layer::at(super::Body::Earth, altitude).ok_or("Outside the atmosphere")?;
        let [along, up, _] = Wind {
            incidence,
            roll,
            ..Wind::default()
        }
        .axes();
        let inverse_sound = layer.inverse_sound();
        let mut flows = Vec::new();
        for mach in speeds {
            if !(0.0..=100.).contains(&mach) || mach == 0. {
                return Err("Invalid Mach number");
            }
            flows.push(Flow {
                density: layer.density,
                inverse_sound,
                velocity: along * (mach / inverse_sound),
                omega: Vec3::ZERO,
                fins: Default::default(),
            });
        }
        if flows.is_empty() {
            return Err("Empty Mach range");
        }
        Ok(Self::prepare(along, up, flows))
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

/// Force, intrinsic couple about `center` and heat rate, in SI.
#[derive(Clone, Copy, Debug)]
pub struct Site {
    /// Load reference from the model tip in body axes.
    pub center: Vec3,
    pub force: Vec3,
    pub couple: Vec3,
    pub watts: f64,
}

// Geometry and tank loads are immutable for the lifetime of a tunnel.
// An incidence or Mach sweep only changes kinematics, not mass or air.
struct SampleState {
    row: usize,
    fuel: f64,
    props: Properties,
    altitude: f64,
    layer: Layer,
    command: Vec3,
}

pub struct Tunnel {
    frame: Airframe,
    groups: Arc<Vec<Group>>,
    loads: Vec<Loads>,
    watts: Vec<f64>,
    sampled: Option<SampleState>,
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

    /// Recreate the nominal section plot only on a stage or geometry change.
    /// Flight retains only each member's share of the resulting wave area.
    pub fn area_rule(&self, row: usize) -> Option<AreaRule> {
        AreaRule::bake(&self.groups.get(row)?.instances)
    }

    /// Physical slots in the sampled group's instance order. Stays
    /// available until the next successful sample.
    pub fn sites(&self) -> impl ExactSizeIterator<Item = Site> + '_ {
        let row = self.sampled.as_ref().map_or(0, |s| s.row);
        self.loads
            .iter()
            .zip(&self.watts)
            .enumerate()
            .map(move |(slot, (l, &watts))| Site {
                center: self.frame.load_center(row, slot),
                force: l.force,
                couple: l.torque,
                watts,
            })
    }

    /// Evaluate hinge poses only when displaying a sample, outside sweeps.
    pub fn control_surfaces(&self) -> impl Iterator<Item = ControlSurface> + '_ {
        self.sampled.iter().flat_map(|s| {
            self.frame
                .control_surfaces(s.row, s.props.center, s.command.into())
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
        let layer = match &self.sampled {
            Some(s) if s.altitude == w.altitude => s.layer,
            _ => Layer::at(super::Body::Earth, w.altitude).ok_or("Outside the atmosphere")?,
        };
        let speed = w.mach / layer.inverse_sound();
        let [along, normal, axis] = w.axes();
        let command = axis * w.control + Vec3::Y * w.roll_control;
        let props = match &self.sampled {
            Some(s) if s.row == row && s.fuel == w.fuel => s.props,
            _ => self
                .frame
                .moments(row, group.stage.loads.iter().map(|kg| kg * w.fuel)),
        };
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
        // Every moving body site overwrites its force and heat before
        // panels and shoulders accumulate. Still air skips that write.
        if flow.velocity.dot(flow.velocity) == 0. {
            self.loads.clear();
            self.watts.clear();
        }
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
        self.sampled = Some(SampleState {
            row,
            fuel: w.fuel,
            props,
            altitude: w.altitude,
            layer,
            command,
        });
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
fn t07_reused_tunnel_matches_cold_samples_after_changes_and_still_air() {
    use super::Craft;
    let report = Craft::default().check();
    let mut tunnel = Tunnel::new(&report).unwrap();
    let launch = report.groups.len() - 1;
    let mut w = Wind {
        incidence: 0.12,
        control: -0.8,
        roll_control: 0.6,
        ..Wind::default()
    };
    for (row, altitude, mach, fuel) in [
        (launch, 0., 2., 1.),
        (launch, 0., 0., 1.),
        (launch, 0., 1.2, 0.3),
        (0, 0., 1.2, 0.3),
        (0, 12000., 1.2, 0.3),
        (0, 12000., 0.3, 0.3),
        (launch, 12000., 2., 0.3),
        (launch, 12000., 0., 0.3),
    ] {
        (w.altitude, w.mach, w.fuel) = (altitude, mach, fuel);
        let mut cold = Tunnel::new(&report).unwrap();
        let a = tunnel.sample(row, w).unwrap();
        let b = cold.sample(row, w).unwrap();
        assert_eq!(
            (a.mass, a.center, a.force, a.moment, a.watts, a.stalled),
            (b.mass, b.center, b.force, b.moment, b.watts, b.stalled)
        );
        assert_eq!(tunnel.sites().len(), cold.sites().len());
        for (left, right) in tunnel.sites().zip(cold.sites()) {
            assert_eq!(
                (left.force, left.couple, left.watts),
                (right.force, right.couple, right.watts)
            );
        }
        assert!(tunnel.control_surfaces().eq(cold.control_surfaces()));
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
                        assert_eq!(group.instances.len(), tunnel.sites().len());
                        for l in tunnel.sites() {
                            let arm = l.center - a.center;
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
                assert!((p.center - f.ground.hulls[row].load_center(i)).len() < 1e-7);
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

#[test]
fn t07_aircraft_tunnel_matches_held_hinges_through_mach_one() {
    use super::{AeroProbe, Body, Craft, EARTH_RADIUS, Flight};
    let mut worst = 0_f64;
    let mut cases = 0;
    let mut measure = |v: Vec3| {
        let error = v.len();
        assert!(error < 1e-6, "tunnel and flight differ by {error:e}");
        worst = worst.max(error);
    };
    for design in [
        include_str!("../examples/sonic-jet.craft"),
        include_str!("../benchmarks/air/cambered-jet.craft"),
    ] {
        let craft = Craft::decode(design).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        let mut probe = AeroProbe::default();
        let mut tunnel = Tunnel::new(&f.layout).unwrap();
        f.launch();
        f.set_throttle(0.);
        let row = f.stages.len() - 1;
        let props = f.airframe.properties(&f.stages);
        f.attitude.match_surface_spin(f.body, props.inertia);
        for step in 1..=100 {
            for (angle, roll, control, roll_control, gear_down) in [
                (4_f64, 90_f64, 0., 0., false),
                (-4., 90., -0.4, 0.5, false),
                (7., 45., 0.5, -0.75, true),
                (24., 90., 0., 0., false),
            ] {
                let w = Wind {
                    mach: f64::from(step) / 20.,
                    incidence: angle.to_radians(),
                    roll: roll.to_radians(),
                    control,
                    roll_control,
                    gear_down,
                    ..Wind::default()
                };
                let expected = tunnel.sample(row, w).unwrap();
                let [along, _, axis] = w.axes();
                f.pos = Vec3::Y * (EARTH_RADIUS + w.altitude);
                f.vel = Body::Earth.surface_velocity(f.pos)
                    + f.attitude.basis.world(along * expected.speed);
                f.gear = if gear_down {
                    Gear::Deployed
                } else {
                    Gear::Stowed
                };
                // Install the settled control poses. The live probe must
                // use those angles with no further actuator travel.
                let command = axis * control + Vec3::Y * roll_control;
                f.airframe.advance_surfaces(props, command.into());
                let sample = probe.sample(&f);
                assert!((sample.air.unwrap().mach - w.mach).abs() < 1e-11);
                let loads = sample.loads();
                assert_eq!(loads.len(), tunnel.sites().len());
                let mut moment = Vec3::ZERO;
                let mut force = Vec3::ZERO;
                for (part, site) in loads.zip(tunnel.sites()) {
                    let net = part.drag + part.lift;
                    measure(site.center - part.center);
                    force = force + net;
                    moment = moment + (part.center - props.center).cross(net) + part.couple;
                    measure(site.force - net);
                    measure(site.couple - part.couple);
                }
                measure(force - expected.force);
                measure(moment - expected.moment);
                cases += 1;
            }
        }
    }
    eprintln!("{cases} custom aircraft flow cases, worst force or moment error {worst:e}");
}
