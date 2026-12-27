//! Still, co-rotating atmospheres. Earth uses a standard reference profile.
//! Sampling the environment is independent of vehicle shape and motion.
#[cfg(test)]
use super::EARTH_RADIUS;
use super::rotation::Basis;
use super::{ATMOSPHERE, Body, Flight, Vec3};
use crate::{
    airframe::{Loads, Readings},
    craft::routing::InletAir,
};

#[path = "earth_air.rs"]
mod earth;

pub(super) fn air_density(body: Body, height: f64) -> f64 {
    if body == Body::Earth {
        return earth::sample(height).map_or(0., |layer| layer.density);
    }
    let a = body.air();
    if a.top == 0. || height >= a.top {
        return 0.;
    }
    let h = height.max(0.);
    let base = 1.225 * a.pressure * (288. / a.temperature);
    base * (-h / a.scale).exp() * (1. - (h / a.top).powi(2)).powi(2)
}

#[derive(Clone, Copy)]
pub(super) struct Layer {
    pub body: Body,
    pub density: f64,
    pub temperature: f64,
    sound: f64,
    pressure: f64,
}

impl Layer {
    pub fn at(body: Body, height: f64) -> Option<Self> {
        if body == Body::Earth {
            return earth::sample(height);
        }
        let density = air_density(body, height);
        if density <= 0. {
            return None;
        }
        // Stretch the original temperature curve to this atmosphere's
        // depth while retaining the sea-level pressure calibration.
        let h = height.max(0.) * (70_000. / body.atmosphere());
        let temperature = 288. - 0.006 * h.min(12000.) + 0.0015 * (h - 18000.).clamp(0., 26000.)
            - 0.003 * (h - 44000.).max(0.);
        let temperature = temperature * (body.air().temperature / 288.);
        Some(Self {
            body,
            density,
            temperature,
            pressure: (density * temperature) / (1.225 * 288.),
            sound: (1.4 * 287. * temperature).sqrt(),
        })
    }
    fn static_pressure_atm(self) -> f64 {
        self.pressure
    }

    pub fn inverse_sound(self) -> f64 {
        self.sound.recip()
    }

    pub fn reynolds_per_m(self, speed: f64) -> f64 {
        let ratio = self.temperature / 288.;
        let viscosity = 1.79e-5 * ratio * ratio.sqrt() * (288. + 110.) / (self.temperature + 110.);
        self.density * speed / viscosity
    }
}

/// Local flight conditions at the center of mass. The force solver
/// additionally accounts for each physical site's velocity around it.
#[derive(Clone, Copy, Debug)]
pub struct AirData {
    pub density: f64,
    pub temperature: f64,
    pub speed: f64,
    pub mach: f64,
    /// Dynamic pressure in Pa.
    pub pressure: f64,
    /// Multiply by the local chord in metres to compare reference curves.
    pub reynolds_per_m: f64,
    /// Total off-axis angle in radians. Zero at rest, π when tail first.
    pub incidence: f64,
}

/// Instantaneous heating of the gas and loss of solid material. This
/// observation never advances thermal stores or spends ablation energy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EntryHeating {
    /// Relative to the rotating air, in world axes (m/s).
    pub velocity: Vec3,
    pub recovery_kelvin: f64,
    /// Aerodynamic work remaining in the gas per reference disk area (W/m²).
    pub shock_flux: f64,
    /// Vapor production (kg/s). Zero for non-ablative materials.
    pub ablation_rate: f64,
    /// Widest surviving section's radius in metres.
    pub radius: f64,
}

/// One physical part's aerodynamic wrench in vehicle axes. Drag and lift
/// use the same air-relative velocity axis for the whole vehicle, even
/// when spin gives individual parts different local airspeeds.
#[derive(Clone, Copy, Debug)]
pub struct AerodynamicLoad {
    /// Load reference in metres from the model tip, including structural flex.
    pub center: Vec3,
    /// Force parallel to the air-relative velocity in newtons.
    pub drag: Vec3,
    /// Remaining transverse force in newtons.
    pub lift: Vec3,
    /// Intrinsic moment about this center in N·m, including fin offsets.
    pub couple: Vec3,
}

/// Reusable storage for the optional flight instruments. Each read
/// recomputes the loads once against the current, immutable flight state.
#[derive(Default)]
pub struct AeroProbe {
    sites: Vec<Loads>,
    watts: Vec<f64>,
}

pub struct AeroSample<'a> {
    pub air: Option<AirData>,
    /// Direction of travel relative to the air in model axes.
    pub along: Vec3,
    flight: &'a Flight,
    row: usize,
    sites: &'a [Loads],
}

impl AeroProbe {
    pub fn sample<'a>(&'a mut self, flight: &'a Flight) -> AeroSample<'a> {
        let row = flight.stages.len() - 1;
        let state = flight.arc().local;
        let layer = Layer::at(flight.body, state.r.len() - flight.body.radius());
        let velocity = state.v - flight.body.surface_velocity(state.r);
        let air = layer.map(|l| l.readings(velocity, flight.direction()));
        let along = flight.attitude.basis.local(velocity).normalized();
        self.sites.clear();
        self.watts.clear();
        if !flight.grounded()
            && let Some(layer) = layer
        {
            let n = flight.group(row).instances.len();
            self.sites.resize(n, Loads::default());
            self.watts.resize(n, 0.);
            let props = flight.airframe.properties(&flight.stages);
            let solver = flight.attitude.air(&flight.airframe, props, flight.gears());
            solver.loads(
                state,
                layer,
                Some(Readings {
                    entry: None,
                    sites: &mut self.sites,
                    watts: &mut self.watts,
                    stalled: &mut 0,
                }),
            );
        }
        AeroSample {
            air,
            along,
            flight,
            row,
            sites: &self.sites,
        }
    }
}

impl AeroSample<'_> {
    /// Iterate again for drawing or picking without copying the backing array.
    pub fn loads(&self) -> impl ExactSizeIterator<Item = AerodynamicLoad> + Clone + '_ {
        self.sites
            .iter()
            .enumerate()
            .map(|(slot, &load)| self.flight.air_load(self.row, slot, self.along, load))
    }
}

impl Body {
    /// Static pressure in atmospheres at a height above the reference radius.
    pub fn pressure_at_altitude(self, height: f64) -> f64 {
        Layer::at(self, height).map_or(0., Layer::static_pressure_atm)
    }
}

pub(super) fn pressure_atm(body: Body, position: Vec3) -> f64 {
    body.pressure_at_altitude(position.len() - body.radius())
}

/// Only Earth's atmosphere supplies an oxidant. Use the velocity relative
/// to its rotating air column, including for newly separated nacelles.
pub(super) fn inlet_air(body: Body, r: Vec3, v: Vec3, basis: Basis) -> Option<InletAir> {
    if body != Body::Earth {
        return None;
    }
    let layer = Layer::at(body, r.len() - body.radius())?;
    let velocity = v - body.surface_velocity(r);
    Some(InletAir {
        mach: velocity.len() * layer.inverse_sound(),
        velocity: basis.local(velocity),
        density: layer.density,
    })
}

impl Flight {
    /// Static pressure at the craft, independent of airspeed. Use the
    /// reference layer on the launch deck regardless of vehicle height.
    pub fn pressure_atm(&self) -> f64 {
        if self.body == Body::Earth && self.grounded() && self.ground.on_pad() {
            1.
        } else {
            pressure_atm(self.body, self.arc().local.r)
        }
    }

    pub(super) fn refresh_pressure(&mut self) {
        let atm = self.pressure_atm();
        let air = if self.layout.routing.turbines {
            let s = self.arc().local;
            inlet_air(self.body, s.r, s.v, self.attitude.basis)
        } else {
            self.layout.routing.inlet_air
        };
        if atm == self.layout.routing.pressure_atm && air == self.layout.routing.inlet_air {
            return;
        }
        self.layout.routing.inlet_air = air;
        self.layout.routing.pressure_atm = atm;
        for (row, stage) in self.stages.iter_mut().enumerate() {
            self.layout.routing.update(row, stage);
        }
        self.refresh_valves();
    }

    /// Sample only air forces, in the active group's physical slot order.
    /// The integration scratch also contains thrust and other forces, so
    /// replay the pressure solve on demand against this immutable snapshot.
    /// Returns no samples on the ground or in vacuum.
    pub fn aerodynamic_loads(&self) -> impl ExactSizeIterator<Item = AerodynamicLoad> + Clone + '_ {
        let mut probe = AeroProbe::default();
        let sample = probe.sample(self);
        let (row, along) = (sample.row, sample.along);
        probe
            .sites
            .into_iter()
            .enumerate()
            .map(move |(slot, load)| self.air_load(row, slot, along, load))
    }

    fn air_load(&self, row: usize, slot: usize, along: Vec3, load: Loads) -> AerodynamicLoad {
        let drag = along * load.force.dot(along);
        AerodynamicLoad {
            center: self.airframe.load_center(row, slot),
            drag,
            lift: load.force - drag,
            couple: load.torque,
        }
    }

    pub fn entry_heating(&self) -> Option<EntryHeating> {
        if self.grounded() {
            return None;
        }
        let props = self.airframe.properties(&self.stages);
        let air = self.attitude.air(&self.airframe, props, self.gears());
        let count = self.display_group().instances.len();
        air.entry_heating(self.body, self.arc().local, &self.thermal, count)
            .map(|(heating, _)| heating)
    }

    pub fn air_data(&self) -> Option<AirData> {
        let layer = Layer::at(self.body, self.center_altitude())?;
        Some(layer.readings(self.surface_velocity(), self.attitude.basis.nose))
    }
}

impl super::Debris {
    /// The same atmospheric observation for a released stage, including
    /// its independent velocity and altitude after separation.
    pub fn air_data(&self) -> Option<AirData> {
        let r = self.pos - self.body.position(self.time);
        let layer = Layer::at(self.body, r.len() - self.body.radius())?;
        let v = self.vel - self.body.velocity(self.time) - self.body.surface_velocity(r);
        Some(layer.readings(v, self.basis()[1]))
    }
}

impl Layer {
    fn readings(self, v: Vec3, nose: Vec3) -> AirData {
        let speed = v.len();
        let incidence = if speed < 1e-8 {
            0.
        } else {
            v.cross(nose).len().atan2(v.dot(nose))
        };
        AirData {
            density: self.density,
            temperature: self.temperature,
            speed,
            pressure: 0.5 * self.density * speed * speed,
            mach: speed * self.inverse_sound(),
            reynolds_per_m: self.reynolds_per_m(speed),
            incidence,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::Craft;

    #[test]
    fn turbine_oxygen_is_local_to_earth_and_uses_rotating_air() {
        let r = Vec3::X * Body::Earth.radius();
        let air = Body::Earth.surface_velocity(r);
        let basis = Basis {
            nose: Vec3::Y,
            right: Vec3::X,
        };
        let static_air = inlet_air(Body::Earth, r, air, basis).unwrap();
        assert_eq!(static_air.mach, 0.);
        assert_eq!(static_air.velocity, Vec3::ZERO);
        let sound = Layer::at(Body::Earth, 0.).unwrap().sound;
        assert!(
            (inlet_air(Body::Earth, r, air + Vec3::X * sound, basis)
                .unwrap()
                .mach
                - 1.)
                .abs()
                < 1e-10
        );
        for body in [
            Body::Mars,
            Body::Venus,
            Body::Jupiter,
            Body::Titan,
            Body::Moon,
        ] {
            assert_eq!(
                inlet_air(body, Vec3::X * body.radius(), Vec3::ZERO, basis),
                None
            );
        }
    }

    #[test]
    fn aero_probe_reuses_storage_and_clears_old_stages_and_vacuum() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        let mut probe = AeroProbe::default();
        assert_eq!(probe.sample(&f).loads().len(), 0);
        assert_eq!(probe.sites.capacity(), 0);
        f.set_autopilot(true);
        f.launch();
        f.step(32.);
        let check = |f: &Flight, probe: &mut AeroProbe| {
            let sample = probe.sample(f);
            let air = f.air_data().unwrap();
            assert_eq!(sample.air.unwrap().pressure, air.pressure);
            assert_eq!(sample.air.unwrap().mach, air.mach);
            assert_eq!(
                sample.along,
                f.attitude.basis.local(f.surface_velocity()).normalized()
            );
            assert_eq!(
                sample.loads().len(),
                f.group(f.stages.len() - 1).instances.len()
            );
            for (a, b) in sample.loads().zip(f.aerodynamic_loads()) {
                assert_eq!(a.center, b.center);
                assert_eq!(a.lift, b.lift);
                assert_eq!(a.drag, b.drag);
                assert_eq!(a.couple, b.couple);
            }
        };
        check(&f, &mut probe);
        let buffers = (probe.sites.as_ptr(), probe.watts.as_ptr());
        f.vel = f.vel + f.right() * 170.;
        check(&f, &mut probe);
        assert!(f.stage());
        check(&f, &mut probe);
        assert_eq!(buffers, (probe.sites.as_ptr(), probe.watts.as_ptr()));
        f.pos = Vec3::Y * (EARTH_RADIUS + ATMOSPHERE);
        let out = probe.sample(&f);
        assert!(out.air.is_none());
        assert_eq!(out.loads().len(), 0);
        assert_eq!(buffers, (probe.sites.as_ptr(), probe.watts.as_ptr()));
    }

    #[test]
    fn aerodynamic_loads_reconstruct_flight_forces_and_moments_across_staging() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        assert_eq!(f.aerodynamic_loads().len(), 0);
        f.set_autopilot(true);
        f.launch();
        f.step(32.);
        assert!(f.under_thrust());
        f.vel = f.vel + f.right() * 16.;
        f.airframe.advance_surfaces(
            f.airframe.properties(&f.stages),
            Vec3::new(0.1, -0.2, 0.6).into(),
        );
        let check = |f: &Flight| {
            let props = f.airframe.properties(&f.stages);
            let air = f.attitude.air(&f.airframe, props, f.gear);
            let layer = Layer::at(f.body, f.center_altitude()).unwrap();
            let expected = air.loads(f.arc().local, layer, None);
            let v = f.attitude.basis.local(f.surface_velocity()).normalized();
            let loads = f.aerodynamic_loads();
            assert_eq!(loads.len(), f.group(f.stages.len() - 1).instances.len());
            let mut force = Vec3::ZERO;
            let mut moment = Vec3::ZERO;
            for part in loads {
                assert!(part.drag.cross(v).len() < 1e-8);
                assert!(part.lift.dot(v).abs() < 1e-8);
                let net = part.drag + part.lift;
                force = force + net;
                moment = moment + (part.center - props.center).cross(net) + part.couple;
            }
            assert!(force.dot(v) < 0. && force.cross(v).len() > 1.);
            assert!((force - expected.force).len() < 1e-8);
            assert!((moment - expected.torque).len() < 1e-7);
        };
        check(&f);
        assert!(f.stage());
        check(&f);
        f.pos = Vec3::Y * (EARTH_RADIUS + ATMOSPHERE);
        assert_eq!(f.aerodynamic_loads().len(), 0);
    }

    #[test]
    fn t07_directional_top_grazes_and_brief_entries() {
        use crate::flight::{Arc, Boundary, Burn, Coast, EARTH_MU, FluidForce, Shell, State};
        let f = Flight::try_new(&Craft::default()).unwrap();
        let props = f.airframe.properties(&f.stages);
        let sweep = f.sweep(props, None);
        let idle = Burn {
            fluid: FluidForce::Sample,
            air: f.attitude.air(&f.airframe, props, f.gear),
            direction: Vec3::ZERO,
            force: 0.,
            mass: f.mass(),
            flow: 0.,
        };
        let top = EARTH_RADIUS + ATMOSPHERE;
        let speed = (EARTH_MU / top).sqrt();
        let at = |v| Arc::new(Body::Earth, 0., Vec3::Y * top, v, None);
        assert!(at(Vec3::Y * -1.).in_air());
        assert!(!at(Vec3::Y).in_air());
        assert!(at(Vec3::X * (speed * 0.9)).in_air()); // apogee
        assert!(!at(Vec3::X * (speed * 1.1)).in_air()); // perigee
        let mut circular = at(Vec3::X * speed);
        for _ in 0..1000 {
            assert_eq!(
                circular
                    .advance_to(circular.time + 2., idle, 2., &sweep, None)
                    .unwrap(),
                None
            );
            assert!(!circular.in_air());
        }
        assert_eq!(circular.coast.unwrap().epoch, 0.);

        // Reflect an outbound ellipse across the line of apsides.
        // Positive e starts at periapsis. Negative e starts at apoapsis.
        for (e, offset, half) in [(0.8, 0., 1.), (0.8, -0.05, 1.), (-0.1, 0.0001, 0.1)] {
            let r = top + offset;
            let turn = Coast {
                epoch: 0.,
                mu: EARTH_MU,
                initial: State {
                    r: Vec3::Y * r,
                    v: Vec3::X * (EARTH_MU * (1. + e) / r).sqrt(),
                },
            };
            let p = turn.at(half).unwrap();
            let start = Arc::new(
                Body::Earth,
                0.,
                Vec3::new(-p.r.x, p.r.y, 0.),
                Vec3::new(p.v.x, -p.v.y, 0.),
                None,
            );
            assert_eq!(start.in_air(), e < 0.);
            let mut arc = start;
            let limit = half * 2.;
            let first = arc.advance_to(limit, idle, limit, &sweep, None).unwrap();
            if offset == 0. {
                assert_eq!(first, None);
                assert_eq!(arc.time, limit);
                assert_eq!(arc.coast.unwrap().epoch, 0.);
                continue;
            }
            // Independent elliptical time of flight from r=a(1-e cos E).
            let a = r / (1. - e);
            let anomaly = 2. * (-offset / (2. * e * a)).sqrt().asin();
            let span = (anomaly - e * anomaly.sin()) * (a.powi(3) / EARTH_MU).sqrt();
            let shell = Some(Boundary::Radial(Shell::Air));
            assert_eq!(first, shell);
            assert_ne!(start.in_air(), arc.in_air());
            assert!((arc.time - half + span).abs() < 1e-7);
            let t1 = arc.time;
            assert_eq!(
                arc.advance_to(limit, idle, limit, &sweep, None).unwrap(),
                shell
            );
            assert_eq!(start.in_air(), arc.in_air());
            assert!((arc.time - half - span).abs() < 1e-7);
            eprintln!(
                "at {offset:+.4} m crossed at {t1:.9} s and {:.9} s (reference ±{span:.9} s)",
                arc.time
            );
            assert_eq!(
                arc.advance_to(limit, idle, limit, &sweep, None).unwrap(),
                None
            );
            assert_eq!(arc.time, limit);
        }
    }

    #[test]
    fn motors_use_static_pressure_in_earths_atmosphere() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        assert_eq!(f.pressure_atm(), 1.);
        f.orbit_test();
        assert_eq!(f.pressure_atm(), 0.);
        f.pos = Vec3::Y * (EARTH_RADIUS + 5500.);
        let atm = f.pressure_atm();
        assert!((0.49..0.51).contains(&atm));
        f.vel = Vec3::ZERO;
        assert_eq!(f.pressure_atm(), atm);
        assert_eq!(pressure_atm(Body::Moon, f.pos), 0.);
        f.pos = Vec3::Y * (EARTH_RADIUS + ATMOSPHERE);
        assert_eq!(f.pressure_atm(), 0.);
    }

    #[test]
    fn air_data_tracks_surface_velocity_and_stops_at_the_exosphere() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        assert!(f.air_data().unwrap().speed < 1e-7);
        let sea = Layer::at(Body::Earth, 0.).unwrap();
        assert!(sea.sound > 339. && sea.sound < 341.);
        let h = 12000.;
        let cold = Layer::at(Body::Earth, h).unwrap();
        assert!(cold.sound < sea.sound);
        f.pos = Vec3::Y * (EARTH_RADIUS + h);
        f.vel = f.body.surface_velocity(f.pos) + Vec3::X * cold.sound;
        let a = f.air_data().unwrap();
        assert!((a.mach - 1.).abs() < 1e-12);
        assert!((a.incidence - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        assert!(
            a.reynolds_per_m > 1e6
                && (a.pressure - 0.5 * a.density * cold.sound * cold.sound).abs() < 1e-8
        );
        f.pos = Vec3::Y * (EARTH_RADIUS + ATMOSPHERE);
        assert!(f.air_data().is_none());
    }
}
