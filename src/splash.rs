//! The planet carries a calm ocean in its rotating frame. Work in
//! vehicle coordinates near sea level. Space and dry terrain need no
//! displacement queries, world-space meshes or per-tick allocations.
use super::{
    Arc, Attitude, Body, Flight, FluidForce, Vec3,
    contact::{GroundPatch, Hull},
};
use crate::{
    airframe::{Loads, Properties},
    encounter::displacement::{Flow, Plane, Water},
};

/// Last physics sample, in cubic metres, newtons and vehicle axes.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct Immersion {
    pub volume: f64,
    /// Depth at the surface directly below the vehicle center, metres.
    pub depth: f64,
    /// Fraction of the sealed volume in water.
    pub fraction: f64,
    pub buoyancy: f64,
    pub force: Vec3,
    max_step: f64,
}

impl Flight {
    /// Widest upright intersection for the surface shader. Offset from
    /// the mass center in inertial axes, then radius, both in metres.
    pub fn waterline(&self) -> Option<(Vec3, f64)> {
        self.immersion()?;
        let (hull, center) = self.geometry(self.airframe.properties(&self.stages));
        let basis = self.attitude.basis;
        let n = basis.local(self.up());
        let plane = Plane::new(n, n.dot(center) - self.center_altitude());
        hull.cells()
            .iter()
            .filter_map(|&(slot, cell)| cell.deformed(hull.pose(slot)).waterline(plane))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(point, r)| (basis.world(point - center), r))
    }

    /// Bay test for the current design. Place even the parts released on
    /// first ignition over the same patch of ocean before cutting them.
    pub fn drop_offshore(&mut self) {
        if self.status != super::Status::Pad {
            return;
        }
        let up = (0..72)
            .map(|i| Vec3::Y.rotated(Vec3::Z, std::f64::consts::TAU * i as f64 / 72.))
            .find(|&up| self.terrain.sample(Body::Earth, up, 0.).material < -100.)
            .expect("Earth has an equatorial ocean")
            .rotated(Vec3::Z, -self.body.angular_speed() * self.time);
        self.set_autopilot(false);
        self.set_sas(false);
        self.set_throttle(0.);
        // The pad already placed the lowest feature at zero clearance.
        self.pos = up * (self.pos.len() + 2.5);
        self.vel = self.body.surface_velocity(self.pos);
        self.attitude.basis.nose = up;
        self.attitude.basis.right = up.clockwise();
        self.attitude
            .match_surface_spin(self.body, self.airframe.properties(&self.stages).inertia);
        self.ground.release();
        self.ignite();
    }

    pub fn immersion(&self) -> Option<Immersion> {
        self.attitude.immersion()
    }
}

impl Attitude {
    /// With the entire weight supported by water there is no static
    /// ground reaction to anchor a parked state to the sea floor.
    pub fn floats(&self, mass: f64) -> bool {
        self.water.is_some_and(|w| w.volume * 1000. >= mass)
    }

    /// Require displaced mass within 0.5% of weight, on either side
    /// of equilibrium. Sinking or rebounding through the water is dynamic.
    pub(super) fn buoyant_rest(&self, mass: f64) -> bool {
        self.water
            .is_some_and(|w| (1000. * w.volume - mass).abs() <= 0.005 * mass)
    }

    pub fn immersion(&self) -> Option<Immersion> {
        self.water.filter(|w| w.volume > 0.)
    }

    /// Use immediately after the torque solve, before the pose advances.
    pub(super) fn fluid_force(&self) -> FluidForce {
        if self.immersion().is_some() {
            FluidForce::Immersed(self.aero_force)
        } else if self.density > 0. {
            FluidForce::Initial(self.aero_force)
        } else {
            FluidForce::Sample
        }
    }

    pub fn limit_water(&self, cap: f64) -> f64 {
        self.water.map_or(cap, |w| cap.min(w.max_step))
    }

    pub fn immerse(
        &mut self,
        arc: Arc,
        hull: &Hull,
        terrain: &crate::terrain::Terrain,
        props: Properties,
        omega: Vec3,
        total: &mut Loads,
    ) -> Option<Immersion> {
        if !arc.body.has_ocean() {
            return None;
        }
        let r = arc.local.r;
        let radius = hull.radius(props.center);
        let distance = r.len();
        let h = distance - arc.body.radius();
        if h > radius + 0.1 {
            return None;
        }
        let up = r * distance.recip();
        let levels = terrain.levels(arc.body, up, arc.time);
        let bed = levels.floor;
        // An isolated depression can be below the reference radius.
        // Only a layer of water above the solid floor displaces a hull.
        if levels.height == bed
            && (bed != 0. || crate::terrain::Terrain::dry_interior(arc.body, up, arc.time))
        {
            return None;
        }
        let basis = self.basis;
        let local = |p| basis.local(p);
        let plane = |n, gap| {
            let normal = local(n);
            Plane::new(normal, normal.dot(props.center) - gap)
        };
        let bottom = if h - bed > 2. * radius + 1. {
            None
        } else {
            let (normal, gap) = GroundPatch::at(arc.into(), h - bed, terrain).tangent(r);
            // A dry, level launch apron is also at the reference radius.
            if bed == 0. && (normal - up).dot(normal - up) < 1e-18 {
                return None;
            }
            Some(plane(normal, gap))
        };
        let liquid = Water::new(plane(up, h), bottom, 1000.);
        let current = arc.body.surface_velocity(r);
        let flow = Flow {
            center: props.center,
            velocity: local(arc.local.v - current),
            spin: omega - local(arc.body.rotation().spin()),
        };
        let gravity = (arc.body.mu() / distance - current.dot(current)) / distance;
        let inv_mass = props.mass.recip();
        let inv_i = props.inertia.inverse.norm_bound();
        let mut force = Vec3::ZERO;
        let mut volume = 0.;
        let mut capacity = 0.;
        let mut rate = 0.;
        // The rings are baked contiguously per part, including after
        // separation. Convert moments to the member center once per part.
        for group in hull.cells().chunk_by(|a, b| a.0 == b.0) {
            let slot = group[0].0;
            let mut member = Loads::default();
            let mut wet = 0.;
            let mut size = 0.;
            let pose = hull.poses().get(slot);
            for (_, cell) in group {
                size += cell.volume();
                let posed;
                let element = if let Some(&p) = pose {
                    posed = cell.deformed(p);
                    &posed
                } else {
                    cell
                };
                let load = liquid.load(element, flow, gravity);
                rate += load.rate(inv_mass, inv_i);
                wet += load.volume;
                member.force = member.force + load.force;
                member.torque = member.torque + load.torque;
            }
            capacity += size;
            if wet <= 0. {
                continue;
            }
            volume += wet;
            force = force + member.force;
            let arm = hull.load_center(slot) - props.center;
            let covered = (wet / size).min(1.);
            // Replace only the covered share of the air load and heating.
            // The remaining air and water both stress the local attachment.
            self.retain_heat(slot, 1. - covered);
            let site = &mut self.parts[slot];
            let df = member.force - site.force * covered;
            let dm = member.torque - arm.cross(member.force) - site.torque * covered;
            site.force = site.force + df;
            site.torque = site.torque + dm;
            total.force = total.force + df;
            total.torque = total.torque + dm + arm.cross(df);
        }

        // Limit penetration before the very first load, then damp the
        // fastest translational or rotational mode by at most 25% per step.
        let crossing = flow.velocity.dot(local(up)).abs() + radius * flow.spin.len();
        let frequency = (crossing * 25.).max(240.).max(rate * 4.);
        Some(Immersion {
            volume,
            depth: -bed.min(0.),
            fraction: if capacity > 0. {
                (volume / capacity).min(1.)
            } else {
                0.
            },
            buoyancy: gravity * 1000. * volume,
            force,
            max_step: frequency.recip(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        craft::{Craft, Part},
        flight::{EARTH_RADIUS, Forecast, Status},
    };

    fn offshore(parts: &[Part], height: f64, descent: f64) -> Flight {
        let mut craft = Craft::empty();
        for &p in parts {
            craft.insert(p, craft.stack_len()).unwrap();
            // A full T-22 is denser than water. Use a half-load for the buoyancy tests.
            if p == Part::Tank {
                let fill = crate::craft::Config {
                    fuel: 50,
                    oxidizer: 50,
                    ..Default::default()
                };
                craft.set_config(craft.stack_len() - 1, fill).unwrap();
            }
        }
        let mut f = Flight::try_new(&craft).unwrap();
        f.drop_offshore();
        assert!((f.altitude() - 2.5).abs() < 1e-5 && !f.grounded() && !f.autopilot);
        let up = f.up();
        f.pos = up * (EARTH_RADIUS + height);
        f.vel = f.body.surface_velocity(f.pos) - up * descent;
        f
    }

    #[test]
    fn t07_splash_stage_and_shallow_support() {
        let mut f = offshore(
            &[Part::Capsule, Part::Split, Part::Tank, Part::Engine],
            7.,
            1.,
        );
        let up = f.up();
        assert!(f.stage());
        let stage = &mut f.debris[0];
        // Move the released stage clear of the capsule to isolate its
        // response to the water. Both use the same live advancing clock.
        stage.pos = stage.pos + up.clockwise() * 40.;
        stage.vel = stage.body.surface_velocity(stage.pos) - up;
        // Let the released stage resurface after its first plunge.
        f.step(8.);
        let stage = &f.debris()[0];
        let wet = stage.immersion().unwrap();
        eprintln!(
            "at {:.6} s  detached {:.2} kg, {:.5} m³  y={:.5} m  v={:.7} m/s",
            f.time,
            stage.mass(),
            wet.volume,
            stage.pos.len() - EARTH_RADIUS,
            (stage.vel - stage.body.surface_velocity(stage.pos)).len()
        );
        assert_eq!(f.time, stage.time);
        assert!(!stage.parked() && wet.fraction > 0. && wet.fraction < 1.);
        assert!(f.immersion().is_some());

        let mut f = offshore(&[Part::Capsule], 3., 0.);
        let mut dry = Vec3::Y;
        let mut deep = f.up();
        for _ in 0..44 {
            let mid = (dry + deep).normalized();
            if crate::terrain::sample(Body::Earth, mid, 0.).material < -0.05 {
                deep = mid;
            } else {
                dry = mid;
            }
        }
        f.pos = deep * (EARTH_RADIUS + f64::from(Part::Capsule.spec().height) * 0.5 + 0.175);
        f.vel = Body::Earth.surface_velocity(f.pos);
        f.attitude.basis.nose = deep;
        f.attitude.basis.right = deep.clockwise();
        f.step(3.);
        let wet = f.immersion().unwrap();
        eprintln!(
            "shore at {:.6} s {:.5} m³  y={:.5} m  v={:.7} m/s  {:.4} m/s  {:?}",
            f.time,
            wet.volume,
            f.center_altitude(),
            f.surface_velocity().len(),
            f.touchdown_speed,
            f.status
        );
        assert!(wet.volume > 0. && wet.volume < 0.5 && f.touchdown_speed > 0.);
        assert_eq!(f.status, Status::Landed);
        assert_eq!(f.guidance(), "Aground");
        let fixed = |f: &Flight| f.pos.rotated(Vec3::Z, f.body.angular_speed() * f.time);
        let parked = fixed(&f);
        f.step(43_200.);
        assert!((fixed(&f) - parked).len() < 1e-7 && f.immersion().is_some());
        assert!(f.surface_velocity().len() < 1e-8);
    }

    #[test]
    fn t07_floating_tanks_wake_when_their_displacement_changes() {
        let mut f = offshore(&[Part::Tank], 3., 1.);
        let mut d = crate::flight::debris::release_whole(&f);
        d.pos = d.pos + f.up().clockwise() * 40.;
        d.vel = d.body.surface_velocity(d.pos);
        f.debris.push(d);
        for _ in 0..60 {
            f.step(1.);
            if f.grounded() && f.debris[0].parked() {
                break;
            }
        }
        assert_eq!(f.guidance(), "Afloat");
        assert!(f.grounded() && f.debris[0].parked());
        f.drain_tank(1, 0, 0.25);
        assert!(f.grounded() && !f.debris[0].parked());
        f.drain_tank(0, 0, 0.25);
        assert!(!f.grounded());
        f.step(0.1);
        assert!(f.vertical_speed() > 0.);
    }

    #[test]
    fn t07_splash_capsule() {
        let mut f = offshore(&[Part::Capsule], 3., 3.);
        let mut map = Forecast::default();
        f.forecast_into(&mut map, &[]);
        assert!(map.impact.is_some());
        let mut min = 1e6_f64;
        let mut peak = 0_f64;
        let mut widest = 0_f64;
        for _ in 0..60 * 60 {
            f.step(1. / 60.);
            min = min.min(f.center_altitude());
            peak = peak.max(f.load_g);
            // The circular surface shader applies only while the pod is upright.
            if let Some((offset, radius)) = f.waterline() {
                assert!((f.center_altitude() + f.up().dot(offset)).abs() < 1e-7);
                widest = widest.max(radius);
            }
            if f.grounded() {
                break;
            }
        }
        let wet = f.immersion().unwrap();
        eprintln!(
            "offshore pod  y={:.5} m  min={min:.5} m  v={:.7} m/s  {wet:?}  {peak:.3} g  {:?}",
            f.center_altitude(),
            f.surface_velocity().len(),
            f.status
        );
        assert_eq!(f.status, Status::Landed);
        assert_eq!(f.guidance(), "Afloat");
        assert!(!f.eva_available());
        let anchor = f.ground.stationary().unwrap();
        f.step(43_200.);
        assert_eq!(f.pos, anchor.at(f.body, f.time).0.r);
        assert_eq!(f.immersion().unwrap().volume, wet.volume);
        let (offset, radius) = f.waterline().unwrap();
        assert!((f.center_altitude() + f.up().dot(offset)).abs() < 1e-7);
        assert!(radius > 0. && radius < widest);
        let rim = f64::from(Part::Capsule.spec().width) * 0.5;
        assert!((0.95 * rim..=rim).contains(&widest));
        assert!(min < rim && peak > 1. && peak < 10.);
        assert!(f.impact_damage().iter().all(|&d| d == 0));
        assert!(f.altitude() == 0. && f.touchdown_speed == 0.);
        assert!(f.surface_velocity().len() < 0.005);
        assert!((wet.volume * 1000. / f.mass() - 1.).abs() < 0.005);
        f.forecast_into(&mut map, &[]);
        assert!(map.impact.is_none());
    }
}
