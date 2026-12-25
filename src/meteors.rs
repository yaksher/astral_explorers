//! Natural impactors share gravity, atmospheric loads, moving contact
//! geometry, thermal state and the common encounter epoch with debris.
use super::*;

// Effective energy to heat, melt and vaporize one kg of stone.
pub(super) const ABLATION_J_PER_KG: f64 = 6_000_000.;

#[derive(Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct Strike {
    joules: f64,
    rim_radius: f64,
}

/// Holsapple–Housen simple craters. The terrain styles are proxies for
/// homogeneous targets. See design/simulation.md for the calibration.
fn rim_radius(body: Body, a: f64, density: f64, normal_speed: f64) -> f64 {
    if normal_speed <= 0. {
        return 0.;
    }
    use TerrainStyle::*;
    // Target density (kg/m³), effective strength (Pa), K₁, μ, ν.
    let (rho, strength, k, mu, nu) = match body.style() {
        Earth | Mars => (1700., 200_000., 1.03, 0.41, 0.40),
        Moon | Phobos | Deimos | Ceres => (1500., 10_000., 1.03, 0.41, 0.40),
        Enceladus | Europa | Ganymede | Callisto | Pluto | Titan => {
            (920., 15_000_000., 0.93, 0.55, 0.33)
        }
        _ => (2650., 15_000_000., 0.93, 0.55, 0.40),
    };
    // Both dimensionless groups include the same density correction
    // before raising the strength term to (2 + μ) / 2.
    let gravity = body.mu() / body.radius().powi(2);
    let factor = (rho / density).powf(2. * nu / mu) / normal_speed.powi(2);
    let pi2 = gravity * a * factor;
    let pi3 = strength / rho * factor;
    let transient = k * a * (pi2 + pi3.powf(1. + mu / 2.)).powf(-mu / (2. + mu));
    1.3 * transient
}

impl Debris {
    /// Draw the original catalogue mesh about the surviving mass center.
    pub fn rock_scale(&self) -> f64 {
        if self.natural() {
            (self.mass() / self.instances[0].part.spec().dry).cbrt()
        } else {
            1.
        }
    }

    /// The surface can vaporize while the cold interior dominates the
    /// bulk temperature. Only high incident heat flux erodes a stone.
    pub(super) fn ablation_power(&self, absorbed: f64) -> f64 {
        if !self.natural() {
            return 0.;
        }
        let radius = 0.5 * f64::from(self.instances[0].width()) * self.rock_scale();
        let area = std::f64::consts::PI * radius * radius;
        0.8 * (absorbed - 600_000. * area).max(0.)
    }

    /// Vapor departs with the local surface velocity, leaving translation
    /// and angular rate unchanged. Only spend the accepted interval's heat.
    pub(super) fn ablate(&mut self, joules: f64) {
        let kg = self.mass() - joules / ABLATION_J_PER_KG;
        if kg < 1. {
            // Entrained dust leaves the roster without a surface impact.
            self.strike = Some(Strike::default());
            return;
        }
        let ratio = (kg / self.mass()).cbrt();
        self.feed.set_rock_mass(kg);
        self.airframe.recede_rock(kg);
        let after = self.airframe.moments(0, self.feed.masses());
        self.attitude.retain_rate(self.props.inertia, after.inertia);
        self.props = after;
        self.hull.recede_rock(ratio);
        self.thermal.recede_rock(ratio);
    }

    pub fn natural(&self) -> bool {
        self.instances.len() == 1 && self.instances[0].part.natural()
    }

    pub(in crate::flight) fn destroyed(&self) -> bool {
        self.pressure_loss() || self.strike.is_some_and(|s| s.joules == 0.)
    }

    /// A discarded trial must never touch shared terrain or the event stream.
    pub(super) fn strike_terrain(&mut self, arc: Arc, terrain: &Terrain) -> bool {
        let incoming = arc.local.v - arc.body.surface_velocity(arc.local.r);
        let speed2 = incoming.dot(incoming);
        if speed2 < 80_f64.powi(2) || self.strike.is_some() {
            return false;
        }
        // Use the surviving mass and the uncut slope. A grazing strike
        // carries most of its tangential energy away in downrange debris.
        let up = arc.local.r.normalized();
        let normal = terrain.survey(arc.body, up, arc.time).normal;
        let into = (-incoming.dot(normal)).max(0.);
        // Equal-volume sphere of the surviving spheroid. Ablation changes
        // radius at fixed bulk density. Only normal motion excavates soil.
        let part = &self.instances[0];
        let diameter_cubed = f64::from(part.width()).powi(2) * f64::from(part.height());
        let density = part.part.spec().dry * 6. / (std::f64::consts::PI * diameter_cubed);
        let a = 0.5 * diameter_cubed.cbrt() * self.rock_scale();
        self.strike = Some(Strike {
            joules: 0.5 * self.mass() * (0.25 * speed2 + 0.75 * into * into),
            rim_radius: rim_radius(arc.body, a, density, into),
        });
        self.body = arc.body;
        self.settle(arc);
        self.follow_support(arc.time);
        true
    }

    fn rock(body: Body, time: f64, kind: usize, pos: Vec3, vel: Vec3, spin: Vec3) -> Self {
        let mut craft = Craft::empty();
        craft.insert(Part::rock(kind), 0).expect("natural body");
        let mut seed = Flight::try_new(&craft).expect("natural body");
        seed.body = body;
        seed.time = time;
        let basis = rotation::Basis {
            right: Vec3::X,
            nose: Vec3::Y,
        };
        let mut piece = Self::unfired(&seed, basis);
        piece.pos = pos;
        piece.vel = vel;
        piece.attitude.momentum = piece.props.inertia.body.apply(spin);
        piece.refresh_engines();
        piece
    }
}

impl Flight {
    /// Physics sees the excavation at the contact epoch. Only the view
    /// holds the old surface until the flash finishes expanding.
    pub fn display_terrain(&self, previous: &Terrain) -> Terrain {
        let sites = self.events().iter().rev().filter_map(|event| {
            if let Cue::Explosion { part, .. } = event.cue
                && part.natural()
                && self.time >= event.time
                && self.time < event.time + Self::IMPACT_FLASH_RISE
            {
                let r = event.pos - self.body.position(event.time);
                Some(self.body.rotation().carry(r.normalized(), -event.time))
            } else {
                None
            }
        });
        self.terrain.during_flashes(previous, self.body, sites)
    }

    // Seconds to full ground flash radius. See BlastFront in effects.metal.
    const IMPACT_FLASH_RISE: f64 = 0.09;

    pub(crate) fn meteor_watch(&mut self) {
        self.set_autopilot(false);
        self.throttle = 0.;
        self.ignite();
        let body = self.body;
        let up = self.up();
        let east = self.east();
        let north = up.cross(east);
        // Aim clear of the launch deck. These are initial states. Drag,
        // lift, spin and the actual terrain determine the impact epoch.
        let site = up * body.radius() + north * 580. + east * 190.;
        let entry = east * 4700. - up * 8700. + north * 300.;
        let center = body.center(self.time);
        let wind = body.surface_velocity(site);
        for (kind, offset, t, spin) in [
            (0, Vec3::ZERO, 10., Vec3::new(0.38, -0.12, 0.19)),
            (
                1,
                east * -290. + north * 410.,
                10.36,
                Vec3::new(-0.4, 1.4, 0.22),
            ),
            (
                1,
                east * 630. + north * 175.,
                10.78,
                Vec3::new(0.57, -0.3, 0.98),
            ),
        ] {
            self.debris.push(Debris::rock(
                body,
                self.time,
                kind,
                center.r + site + offset - entry * t + up * (4.9 * t * t),
                center.v + entry + wind,
                spin,
            ));
        }
    }

    pub(crate) fn asteroid_flyby(&mut self) {
        self.orbit_test();
        let (hull, center) = self.geometry(self.airframe.properties(&self.stages));
        let clearance = hull.radius(center).max(6.);
        self.target = Some(TargetSlot::Debris(self.debris.len()));
        for (kind, offset, relative, spin) in [
            (
                2,
                Vec3::new(25., 3., -41.),
                Vec3::new(-0.84, 0.06, 0.26),
                Vec3::new(0.05, -0.032, 0.086),
            ),
            (
                0,
                Vec3::new(-16., 8., -22.),
                Vec3::new(0.17, 0.1, -0.33),
                Vec3::new(-0.21, 0.043, 0.09),
            ),
            (
                1,
                Vec3::new(-7., -5., -9.),
                Vec3::new(0.48, 0.04, -0.1),
                Vec3::new(0.1, 0.3, -0.11),
            ),
            (
                0,
                Vec3::new(65., -18., -64.),
                Vec3::new(-0.85, 0.2, -0.18),
                Vec3::new(0.08, 0., 0.23),
            ),
        ] {
            self.debris.push(Debris::rock(
                self.body,
                self.time,
                kind,
                self.pos + offset - Vec3::Z * clearance,
                self.vel + relative,
                spin,
            ));
        }
        self.reference = Reference::Target;
    }

    pub(in crate::flight) fn impact_pending(&self) -> bool {
        self.debris
            .iter()
            .any(|d| d.strike.is_some_and(|s| s.joules > 0.))
    }

    pub(in crate::flight) fn resolve_impacts(&mut self) -> bool {
        if !self.impact_pending() {
            return false;
        }
        let mut terrain = self.terrain.clone();
        let mut batch = blast::Batch::default();
        let mut edited = false;
        for i in 0..self.debris.len() {
            let d = &mut self.debris[i];
            let Some(strike) = d.strike.filter(|s| s.joules > 0.) else {
                continue;
            };
            d.strike = Some(Strike::default());
            let part = d.instances[0].part;
            let body = d.body;
            let r = d.pos - body.position(self.time);
            let fixed = body.rotation().carry(r.normalized(), -self.time);
            if strike.rim_radius > 0. {
                edited |= terrain.crater(body, fixed, strike.rim_radius).is_ok();
            }
            let kg = (0.003 * strike.joules / blast::BURST_J_PER_KG).min(12_000_000.);
            let index = 1 + self.companions.len() + i;
            self.feedback.share(
                &mut self.companions,
                &[index],
                Event {
                    id: 0,
                    time: self.time,
                    pos: d.pos,
                    vel: d.vel,
                    cockpit: false,
                    radius: d.hull.release_radius(0),
                    cue: Cue::Explosion { part, kg },
                },
            );
            self.burst(&mut batch, index, 0, kg, true);
        }
        if edited {
            self.set_terrain(terrain);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn observer() -> Flight {
        Flight::try_new(&Craft::decode("KSP7 0 AaBa").unwrap()).unwrap()
    }

    #[test]
    fn ablation_spends_drag_heat_and_shrinks_the_whole_profile() {
        let mut f = observer();
        f.meteor_watch();
        let initial = f.debris[0].clone();
        let mut rock = initial.clone();
        let spin = rock.angular_velocity();
        let momentum = rock.angular_momentum();
        let mass = rock.mass();
        rock.ablate(0.875 * mass * ABLATION_J_PER_KG);
        assert_eq!(rock.mass(), mass / 8.);
        assert_eq!(rock.mass(), rock.feed.dry_mass(0));
        assert!((rock.rock_scale() - 0.5).abs() < 1e-12);
        assert!((rock.angular_velocity() - spin).len() < 1e-10);
        assert!((rock.angular_momentum() * 32. - momentum).len() < 1e-6);
        assert!(rock.radius() < initial.radius() * 0.6);
        assert_eq!(
            rock.hull.release_radius(0),
            initial.hull.release_radius(0) * 0.5
        );
        assert_eq!(initial.mass(), mass);
        assert_eq!(initial.rock_scale(), 1.);
        assert_eq!(rock.pos, initial.pos);
        assert_eq!(rock.vel, initial.vel);
        let area = |d: &Debris| d.airframe.pressure_bound(d.props);
        assert!((area(&rock) / area(&initial) - 0.25).abs() < 1e-7);
        rock.ablate(rock.mass() * ABLATION_J_PER_KG);
        assert!(rock.destroyed());
        f.debris = vec![rock];
        assert!(!f.resolve_impacts());
        f.retire_destroyed();
        assert!(f.debris.is_empty());
        assert_eq!(f.terrain().revision(), 0);
    }

    #[test]
    fn entry_readings_match_mass_loss_and_distinguish_inert_hardware() {
        let mut f = observer();
        let mut hardware = Debris::unfired(&f, f.attitude.basis);
        f.meteor_watch();
        f.step_to(8.);
        let rock = &f.debris[0];
        let sample = rock.entry_heating().unwrap();
        assert_eq!(rock.entry_heating(), Some(sample));
        assert!(sample.shock_flux > 0. && sample.ablation_rate > 0.);
        let mut trial = rock.clone();
        let dt = 0.00001;
        trial.step_to(rock.time + dt, f.terrain());
        let measured = (rock.mass() - trial.mass()) / dt;
        assert!((sample.ablation_rate - measured).abs() < 1e-4);
        assert!(trial.entry_heating().unwrap().radius < sample.radius);

        hardware.pos = rock.pos;
        hardware.vel = rock.vel;
        hardware.time = rock.time;
        assert!(!hardware.natural());
        let inert = hardware.entry_heating().unwrap();
        assert_eq!(inert.velocity, sample.velocity);
        assert!(inert.shock_flux > 0.);
        assert_eq!(inert.ablation_rate, 0.);
        // Neither a hot skin nor stale integration scratch emits a shock.
        trial.pos = trial.body.position(trial.time) + Vec3::Y * (EARTH_RADIUS + ATMOSPHERE);
        assert!(trial.entry_heating().is_none());
    }

    #[test]
    fn entry_loses_mass_only_in_hot_air() {
        let mut f = observer();
        f.meteor_watch();
        let mass = f.debris[0].mass();
        f.step_to(9.);
        let entry = f.debris[0].mass();
        f.step_to(10.);
        let end = f.debris[0].mass();
        assert!(mass > entry && entry > end && end > 0.);
        let mut flyby = observer();
        flyby.asteroid_flyby();
        flyby.step_to(10.);
        assert!(flyby.debris.iter().all(|d| d.rock_scale() == 1.));
    }

    #[test]
    fn ground_release_uses_surviving_mass_and_rotating_surface_incidence() {
        let mut f = observer();
        f.meteor_watch();
        let body = f.body;
        let pos = Vec3::Y * (body.radius() + 2.);
        let release = |relative, lost| {
            let mut d = f.debris[0].clone();
            d.ablate(lost * ABLATION_J_PER_KG);
            let arc = Arc::new(
                body,
                0.,
                body.position(0.) + pos,
                body.velocity(0.) + body.surface_velocity(pos) + relative,
                None,
            );
            assert!(d.strike_terrain(arc, f.terrain()));
            d.strike.unwrap().joules
        };
        let mass = f.debris[0].mass();
        let normal = release(Vec3::Y * -1000., 0.);
        let oblique = release(Vec3::Y * -600. + Vec3::X * 800., 0.);
        assert!((normal - 0.5 * mass * 1e6).abs() < 0.01);
        assert!((oblique / normal - 0.52).abs() < 1e-10);
        assert!((release(Vec3::Y * -1000., mass * 0.5) / normal - 0.5).abs() < 1e-10);
    }

    #[test]
    fn impact_scaling_uses_normal_speed_material_gravity_and_surviving_size() {
        // Independent, expanded diameter equation with Meteor Watch's
        // observed normal speeds and equivalent-sphere dimensions.
        for (a, density, speed, diameter) in [
            (2.12317, 2843., 5596.86, 72.00),
            (0.75978, 2967., 1948.13, 19.58),
            (0.76376, 2967., 2353.33, 21.15),
        ] {
            assert!((2. * rim_radius(Body::Earth, a, density, speed) - diameter).abs() < 0.02);
        }
        let on = |body| rim_radius(body, 2., 2800., 6000.);
        assert!(on(Body::Mars) > on(Body::Earth));
        assert!(on(Body::Moon) > on(Body::Mars));
        assert!(on(Body::Mercury) < on(Body::Mars));
        assert_eq!(rim_radius(Body::Earth, 2., 2800., 0.), 0.);
        assert!(rim_radius(Body::Earth, 13., 2600., 8000.) > 128.);

        let mut f = observer();
        f.meteor_watch();
        let strike = |tangent: f64, lost: f64| {
            let mut d = f.debris[0].clone();
            d.ablate(lost * d.mass() * ABLATION_J_PER_KG);
            let r = Vec3::Y * (f.body.radius() + 2.);
            let v = f.body.surface_velocity(r) + Vec3::X * tangent - Vec3::Y * 6000.;
            let arc = Arc::new(
                f.body,
                0.,
                f.body.position(0.) + r,
                f.body.velocity(0.) + v,
                None,
            );
            assert!(d.strike_terrain(arc, f.terrain()));
            d.strike.unwrap().rim_radius
        };
        let r = strike(0., 0.);
        assert!((strike(5000., 0.) - r).abs() < 1e-8);
        assert!(strike(0., 0.875) < 0.6 * r);
    }

    #[test]
    fn a_hot_fragment_can_burn_up_without_excavating() {
        let mut f = observer();
        f.meteor_watch();
        let body = f.body;
        let site = Vec3::X * (body.radius() + 40_000.);
        for speed in [150., 45_000.] {
            f.debris = vec![Debris::rock(
                body,
                f.time,
                1,
                body.position(f.time) + site,
                body.velocity(f.time) + body.surface_velocity(site) - Vec3::X * speed,
                Vec3::ZERO,
            )];
            f.step_to(f.time + 1.5);
            if speed < 200. {
                assert_eq!(f.debris[0].rock_scale(), 1.);
            } else {
                assert!(f.debris.is_empty());
            }
            assert_eq!(f.terrain().revision(), 0);
            assert_eq!(f.encounters.release.released, 0.);
        }
    }

    #[test]
    fn crater_reveal_waits_for_peak_flash_without_delaying_contact() {
        let mut f = observer();
        let old = Terrain::default();
        f.meteor_watch();
        f.step_to(10.41);
        let impact = f
            .events()
            .iter()
            .find(|e| matches!(e.cue, Cue::Explosion { part, .. } if part.natural()))
            .unwrap();
        let peak = impact.time + Flight::IMPACT_FLASH_RISE;
        assert_eq!(f.terrain().revision(), 1);
        assert!(f.display_terrain(&old).same_snapshot(&old));
        f.step_to(peak - 0.0001);
        assert_eq!(f.display_terrain(f.terrain()).revision(), 0);
        assert!(f.display_terrain(&old).same_snapshot(&old));
        f.step_to(peak);
        assert!(f.display_terrain(&old).same_snapshot(f.terrain()));
        let first = f.terrain().clone();
        f.step_to(12.31);
        assert_eq!(f.terrain().revision(), 2);
        assert!(f.display_terrain(&first).same_snapshot(&first));
        assert_eq!(f.display_terrain(&old).encode(), first.encode());
        f.step_to(12.7);
        assert_eq!(f.display_terrain(&old).revision(), 3);
    }

    #[test]
    fn meteor_watch_retains_only_committed_craters() {
        let mut f = observer();
        f.meteor_watch();
        let mut hits = vec![];
        for tick in 1..=1200 {
            let t = tick as f64 / 60.;
            f.step_to(t);
            for &event in f.events() {
                if let Cue::Explosion { part, kg } = event.cue
                    && part.natural()
                    && !hits.contains(&event.id)
                {
                    assert!((10.1..12.6).contains(&event.time));
                    assert!(kg > 10_000. && event.radius > 0.8);
                    hits.push(event.id);
                }
            }
        }
        assert_eq!(hits.len(), 3);
        assert!(f.debris.is_empty());
        assert_eq!(f.terrain().revision(), 3);
    }

    #[test]
    fn long_meteor_step_resolves_the_first_contact_and_keeps_a_surviving_target() {
        let mut f = observer();
        f.meteor_watch();
        f.target = Some(TargetSlot::Debris(2));
        f.step_to(10.7);
        assert_eq!(f.terrain().revision(), 1);
        assert_eq!(f.target, Some(TargetSlot::Debris(1)));
        assert_eq!(f.debris.len(), 2);
        let strike = f
            .events()
            .iter()
            .find(|e| matches!(e.cue, Cue::Explosion { .. }))
            .unwrap();
        assert!((10.1..10.6).contains(&strike.time));
        let up = (strike.pos - f.body.position(strike.time)).normalized();
        let uncut = Terrain::default().height(f.body, up, strike.time);
        let level = f.terrain().height(f.body, up, strike.time);
        assert!(level < uncut - 3., "{level} vs {uncut}");
        f.step_to(16.);
        assert_eq!(f.time, 16.);
        assert_eq!(f.terrain().revision(), 3);
        assert!(f.target().is_none());
    }

    #[test]
    fn a_slow_lunar_contact_retains_the_stone_but_fast_arrivals_excavate_in_vacuum() {
        let body = Body::Moon;
        let up = Vec3::Y;
        let height = Terrain::default().height(body, up, 0.);
        let site = up * (body.radius() + height + 4.);
        for speed in [0.5, 2300.] {
            let mut f = observer();
            f.orbit_test_at(body);
            f.debris.push(Debris::rock(
                body,
                0.,
                1,
                body.position(0.) + site,
                body.velocity(0.) + body.surface_velocity(site) - up * speed,
                Vec3::ZERO,
            ));
            f.step_to(3.);
            if speed < 1. {
                assert_eq!(f.debris.len(), 1);
                assert_eq!(f.terrain().revision(), 0);
            } else {
                assert!(f.debris.is_empty());
                assert_eq!(f.terrain().revision(), 1);
                assert!(f.encounters.release.released > 0.);
            }
        }
    }

    #[test]
    fn flyby_targets_a_tumbling_free_body() {
        let mut f = observer();
        f.asteroid_flyby();
        assert_eq!(f.debris.len(), 4);
        let target = f.target().unwrap();
        assert!(target.natural());
        assert_eq!(target.mass(), 22_650_000.);
        let (basis, spin) = (target.basis(), target.angular_momentum());
        f.step_to(6.);
        assert_ne!(basis, f.target().unwrap().basis());
        assert_eq!(spin, f.target().unwrap().angular_momentum());
        assert_eq!(f.collision_count, 0);
    }
}
