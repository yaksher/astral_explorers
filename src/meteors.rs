//! Natural impactors share gravity, atmospheric loads, moving contact
//! geometry, thermal state and the common encounter epoch with debris.
use super::*;

impl Debris {
    pub fn natural(&self) -> bool {
        self.instances.len() == 1 && self.instances[0].part.natural()
    }

    pub(in crate::flight) fn destroyed(&self) -> bool {
        self.pressure_loss() || self.impact_joules == Some(0.)
    }

    /// A discarded trial must never touch shared terrain or the event stream.
    pub(super) fn strike_terrain(&mut self, arc: Arc) -> bool {
        let incoming = arc.local.v - arc.body.surface_velocity(arc.local.r);
        let speed2 = incoming.dot(incoming);
        if speed2 < 80_f64.powi(2) || self.impact_joules.is_some() {
            return false;
        }
        self.impact_joules = Some(0.5 * self.mass() * speed2);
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
            .any(|d| d.impact_joules.is_some_and(|j| j > 0.))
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
            let Some(joules) = d.impact_joules.filter(|&j| j > 0.) else {
                continue;
            };
            d.impact_joules = Some(0.);
            let part = d.instances[0].part;
            let body = d.body;
            let r = d.pos - body.position(self.time);
            let fixed = body.rotation().carry(r.normalized(), -self.time);
            // Game-scale cuts fit within a terrain edit. Most of the
            // energy disappears into the substrate and pulverised rock.
            let radius = (0.008 * joules.cbrt()).clamp(2., 64.);
            edited |= terrain.excavate(body, fixed, radius, radius * 0.22).is_ok();
            let kg = (0.003 * joules / blast::BURST_J_PER_KG).min(12_000_000.);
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
                    radius: part.spec().width * 0.5,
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
