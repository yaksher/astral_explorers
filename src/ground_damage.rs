//! Surface work from accepted contacts and sudden releases.
use super::*;

fn target(body: Body) -> (f64, f64, f64, f64, f64) {
    use TerrainStyle::*;
    // Target density (kg/m³), effective strength (Pa), K₁, μ, ν.
    match body.style() {
        Earth | Mars => (1700., 200_000., 1.03, 0.41, 0.40),
        Moon | Phobos | Deimos | Ceres => (1500., 10_000., 1.03, 0.41, 0.40),
        Enceladus | Europa | Ganymede | Callisto | Pluto | Titan => {
            (920., 15_000_000., 0.93, 0.55, 0.33)
        }
        _ => (2650., 15_000_000., 0.93, 0.55, 0.40),
    }
}

/// Holsapple–Housen simple craters. The terrain styles are proxies for
/// homogeneous targets. See design/simulation.md for the calibration.
pub(super) fn rim_radius(body: Body, a: f64, density: f64, normal_speed: f64) -> f64 {
    if normal_speed <= 0. {
        return 0.;
    }
    let (rho, strength, k, mu, nu) = target(body);
    // Both dimensionless groups include the same density correction
    // before raising the strength term to (2 + μ) / 2.
    let gravity = body.mu() / body.radius().powi(2);
    let factor = (rho / density).powf(2. * nu / mu) / normal_speed.powi(2);
    let pi2 = gravity * a * factor;
    let pi3 = strength / rho * factor;
    let transient = k * a * (pi2 + pi3.powf(1. + mu / 2.)).powf(-mu / (2. + mu));
    1.3 * transient
}

/// Sum the work once per contact patch and take the footprint of the
/// point carrying the largest load.
#[derive(Default)]
pub(super) struct Work {
    compression: f64,
    shear: f64,
    strike: Option<(f64, Vec3, f64, f64)>,
    scrape: Option<(f64, Vec3, f64, Vec3)>,
}

impl Work {
    pub(super) fn strike(
        &mut self,
        work: f64,
        push: f64,
        arm: Vec3,
        hardware: crate::craft::Hardware,
        closing: f64,
    ) {
        self.compression += work;
        if self.strike.is_none_or(|s| push > s.0) {
            // The striking face sets density, even when the rest of a
            // stack supplies much of its inertial load.
            let volume = std::f64::consts::PI / 6.
                * f64::from(hardware.width).powi(2)
                * f64::from(hardware.height);
            self.strike = Some((
                push,
                arm,
                (hardware.dry / volume).clamp(100., 7800.),
                closing,
            ));
        }
    }

    pub(super) fn scrape(&mut self, work: f64, arm: Vec3, width: f64, travel: Vec3) {
        self.shear += work;
        if self.scrape.is_none_or(|s| work > s.0) {
            self.scrape = Some((work, arm, width, travel));
        }
    }

    pub(super) fn mark(
        self,
        body: Body,
        time: f64,
        mass: f64,
        position: Vec3,
        basis: rotation::Basis,
    ) -> Option<Mark> {
        let fixed = |r: Vec3| body.rotation().carry(r.normalized(), -time);
        if self.compression >= 250_000.
            && let Some((_, arm, density, speed)) = self.strike
        {
            let engaged = (2. * self.compression / speed.powi(2)).min(mass);
            let a = (3. * engaged / (4. * std::f64::consts::PI * density)).cbrt();
            let site = fixed(position + basis.world(arm));
            return Some(Mark::Crater(
                body,
                site,
                rim_radius(body, a, density, speed),
            ));
        }
        let (_, arm, width, travel) = self.scrape?;
        let distance = travel.len();
        if distance < 0.001 {
            return None;
        }
        let radius = (0.3 * width).clamp(0.32, 2.);
        // Shear work per metre pays to displace a rounded cross section.
        let strength = target(body).1.max(50_000.);
        let depth = (self.shear / (distance * radius * strength)).min(0.16 * radius);
        if depth < 0.002 {
            return None;
        }
        let end = position + basis.world(arm);
        // Slip is already relative to the rotating ground.
        let start = end - basis.world(travel);
        Some(Mark::Trough {
            body,
            start: fixed(start),
            end: fixed(end),
            radius,
            depth,
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) enum Mark {
    Crater(Body, Vec3, f64),
    Trough {
        body: Body,
        start: Vec3,
        end: Vec3,
        radius: f64,
        depth: f64,
    },
}

// Sliding can leave many millimetre-long strokes during one accepted
// control tick. Keep them with the private trial and publish together.
// A crater or a longer warp must still synchronize the fleet immediately.
pub(super) fn interrupts(marks: &[Mark], long: bool) -> bool {
    !marks.is_empty() && (long || marks.iter().any(|m| matches!(m, Mark::Crater(..))))
}

impl Mark {
    pub(super) fn apply(self, terrain: &mut Terrain) {
        match self {
            Self::Crater(body, site, radius) => {
                let _ = terrain.crater(body, site, radius);
            }
            Self::Trough {
                body,
                start,
                end,
                radius,
                depth,
            } => {
                if body == Body::Earth && terrain.paved_fixed(end) {
                    return;
                }
                let steps = (((end - start).len() * body.radius() / 60.).ceil() as usize).max(1);
                let mut from = start;
                for i in 1..=steps {
                    let to = start + (end - start) * (i as f64 / steps as f64);
                    if terrain.trough(body, from, to, radius, depth).is_err() {
                        break;
                    }
                    from = to;
                }
            }
        }
    }
}

/// Approximate excavation work for the game's bowl profile. Crushing
/// scales with volume, lifting displaced soil adds a gravity term in R⁴.
pub(super) fn explosion(
    terrain: &Terrain,
    body: Body,
    time: f64,
    pos: Vec3,
    released: f64,
    sink: f64,
) -> Option<Mark> {
    const MIN_WORK: f64 = 50_000.;
    let coupled = (0.05 * released).min(sink);
    if coupled < MIN_WORK || !body.is_solid() {
        return None;
    }
    let local = pos - body.position(time);
    let site = body.rotation().carry(local.normalized(), -time);
    let (rho, strength, ..) = target(body);
    let strength = if body == Body::Earth && terrain.paved_fixed(site) {
        15_000_000.
    } else {
        strength
    };
    let gravity = body.mu() / body.radius().powi(2);
    let radius = |work: f64| {
        let volume = std::f64::consts::PI * 0.22 / 3.;
        let mut r = (work / (volume * strength)).cbrt();
        for _ in 0..8 {
            let lift = rho * gravity * 0.22 * r;
            r -= (r * (strength + lift) - work / (volume * r * r)) / (3. * strength + 4. * lift);
        }
        r
    };
    let contact = radius(coupled);
    let height = local.len() - body.radius();
    let range = (height - terrain.fixed_levels(body, site).floor).max(0.) / contact;
    // Geometric spreading with a smooth cutoff at twice the contact radius.
    let work = coupled * (1. - 0.25 * range.powi(2)).max(0.).powi(2) / (1. + range.powi(2));
    (work >= MIN_WORK).then(|| Mark::Crater(body, site, radius(work)))
}

impl Flight {
    pub(super) fn earthworks_pending(&self) -> bool {
        self.earthworks_interrupt(true)
    }

    pub(super) fn earthworks_interrupt(&self, long: bool) -> bool {
        interrupts(&self.earthworks, long)
            || self
                .companions
                .iter()
                .any(|c| interrupts(&c.earthworks, long))
            || self.debris.iter().any(|d| interrupts(&d.earthworks, long))
    }

    /// Commit in stable roster order, after all independent sweeps agree
    /// on the epoch. Discarding a trial discards its marks with it.
    pub(super) fn resolve_earthworks(&mut self) -> bool {
        if !self.earthworks_pending() {
            return false;
        }
        let mut terrain = self.terrain.clone();
        let mut apply = |marks: &mut Vec<Mark>| {
            for mark in marks.drain(..) {
                mark.apply(&mut terrain);
            }
        };
        apply(&mut self.earthworks);
        for ship in &mut self.companions {
            if !ship.earthworks.is_empty() {
                apply(&mut ship.earthworks);
            }
        }
        for piece in &mut self.debris {
            apply(&mut piece.earthworks);
        }
        self.set_terrain(terrain);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site(height: f64) -> Vec3 {
        Vec3::new(90., EARTH_RADIUS, -120.).normalized() * (EARTH_RADIUS + height)
    }

    #[test]
    fn explosion_uses_remaining_energy_and_actual_floor() {
        let mut terrain = Terrain::default();
        let body = Body::Earth;
        let crater = |ground: &Terrain, height, joules, unspent| match explosion(
            ground,
            body,
            0.,
            site(height),
            joules,
            unspent,
        ) {
            Some(Mark::Crater(_, _, radius)) => radius,
            None => 0.,
            _ => unreachable!(),
        };
        let large = 220e6;
        let near = crater(&terrain, 0., large, large);
        let high = crater(&terrain, 5., large, large);
        assert!(near > high && high > 0.);
        assert!(crater(&terrain, 0., 2.2e6, 2.2e6) < near);
        assert_eq!(crater(&terrain, 0., large, 100.), 0.);
        assert_eq!(crater(&terrain, 0., 1000., 1000.), 0.);
        assert_eq!(crater(&terrain, 20., large, large), 0.);
        terrain.excavate(body, site(0.), 25., 5.).unwrap();
        assert!((crater(&terrain, 0., large, large) - high).abs() < 1e-7);
    }

    #[test]
    fn nova_excavates_once_only_near_the_surface() {
        let mut craft = Craft::decode("KSP7 0 AaBa").unwrap();
        let mut dry = craft.config(1).unwrap();
        dry.fuel = 0;
        dry.oxidizer = 0;
        craft.set_config(1, dry).unwrap();
        craft.attach(Part::Nova, 1, 90, 0, 1).unwrap();
        for (height, count) in [(3., 1), (250., 0)] {
            let mut f = Flight::try_new(&craft).unwrap();
            f.orbit_test();
            f.pos = site(height);
            f.vel = f.body.surface_velocity(f.pos);
            f.strike(intercraft::Strike {
                slot: 2,
                arm: Vec3::ZERO,
                impulse: Vec3::ZERO,
                joules: 0.,
                work: 1e6,
            });
            f.combust(0.);
            f.combust(0.);
            assert_eq!(f.terrain.revision(), count);
            assert_eq!(f.display_terrain(&Terrain::default()).revision(), 0);
            f.time += 0.1;
            assert_eq!(f.display_terrain(&Terrain::default()).revision(), count);
        }
    }

    #[test]
    fn fired_spike_cuts_one_crater_in_a_common_step() {
        let mut craft = Craft::decode("KSP7 0 AaBa").unwrap();
        craft.attach(Part::Cannon, 1, 90, 0, 1).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test();
        f.attitude.basis.nose = Vec3::Y * -1.;
        f.attitude.basis.right = Vec3::X;
        f.pos = site(14.);
        f.vel = f.body.surface_velocity(f.pos);
        assert!(f.fire_cannons());
        let mut replay = f.clone();
        f.step(CONTROL_DT);
        replay.step(CONTROL_DT);
        assert_eq!(f.terrain.revision(), 1, "{:?}", f.events());
        assert_eq!(f.terrain.encode(), replay.terrain.encode());
        assert!(!f.earthworks_pending());
        assert_eq!(f.display_terrain(&Terrain::default()).revision(), 0);
        let event = f
            .events()
            .iter()
            .find(|e| e.cue.impact_flash_kg().is_some())
            .unwrap();
        let fixed = f.body.rotation().carry(event.pos.normalized(), -event.time);
        assert!(f.terrain.fixed_levels(f.body, fixed).floor < -0.01);
    }

    #[test]
    fn skids_wait_for_the_shared_tick_but_craters_and_long_steps_interrupt() {
        let mut f = Flight::try_new(&Craft::lunar()).unwrap();
        let skid = Mark::Trough {
            body: Body::Earth,
            start: site(0.).normalized(),
            end: (site(0.) + Vec3::X).normalized(),
            radius: 0.5,
            depth: 0.05,
        };
        f.earthworks.push(skid);
        assert!(!f.earthworks_interrupt(false));
        assert!(f.earthworks_interrupt(true));
        assert_eq!(f.terrain.revision(), 0);
        assert!(f.resolve_earthworks());
        assert_eq!(f.terrain.revision(), 1);
        assert_eq!(f.terrain.for_contact(true).revision(), 0);
        f.earthworks
            .extend([skid, Mark::Crater(Body::Earth, Vec3::Y, 2.)]);
        assert!(f.earthworks_interrupt(false));
        assert!(f.resolve_earthworks());
        assert_eq!(f.terrain.for_contact(true).revision(), 1);
        assert!(!f.earthworks_pending());
    }

    #[test]
    fn sliding_tank_scores_a_path_without_losing_the_clock() {
        let tank = Craft::decode("KSP7 0 Ba").unwrap();
        let mut f = drop(&tank, 1., 18.);
        for tick in 1..=30 {
            let t = f64::from(tick) * CONTROL_DT;
            f.step_to(t);
            if f.time < t {
                f.step_to(t);
            }
            assert_eq!(f.time, t);
        }
        // A loaded tank stays on the ground. Check that at least
        // seven metres of the skid are scored without any holes.
        assert!((1..30).contains(&f.terrain.revision()));
        for x in 10..=80 {
            let along = site(0.) + Vec3::X * (f64::from(x) * 0.1);
            assert!(
                (-20..=20).any(|z| {
                    let up = (along + Vec3::Z * (f64::from(z) * 0.1)).normalized();
                    f.terrain.fixed_levels(f.body, up).floor < -0.002
                }),
                "missing track at {x} dm"
            );
        }
    }

    fn drop(craft: &Craft, speed: f64, slide: f64) -> Flight {
        let mut f = Flight::try_new(craft).unwrap();
        f.ignite();
        f.ground.release();
        let height = f.pos.len() - EARTH_RADIUS;
        f.pos = site(height + 0.001);
        f.vel = f.body.surface_velocity(f.pos) - Vec3::Y * speed + Vec3::X * slide;
        f
    }

    #[test]
    fn tank_slam_and_slide_leave_distinct_edits_but_soft_landing_is_clean() {
        let mut craft = Craft::decode("KSP7 0 AaBa").unwrap();
        let mut dry = craft.config(1).unwrap();
        dry.fuel = 0;
        dry.oxidizer = 0;
        craft.set_config(1, dry).unwrap();
        for (speed, slip, expected) in [(1., 0., None), (160., 0., Some(1)), (1., 18., Some(2))] {
            let mut f = drop(&craft, speed, slip);
            f.step(0.01);
            let bytes = f.terrain.encode();
            assert_eq!(
                bytes.get(49).copied(),
                expected,
                "{speed} {slip} mass {} {:?}",
                f.mass(),
                f.events()
            );
            assert_eq!(Terrain::decode(&bytes).unwrap().encode(), bytes);
            assert!(!f.earthworks_pending());
        }
    }
}
