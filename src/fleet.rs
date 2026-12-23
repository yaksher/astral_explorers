//! A contact group has one ordered set of body IDs. Piloted assemblies
//! occupy the first slots and retain full engines, controls and staging.
//! Released bodies from every assembly append to the same debris list.
use super::*;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Site {
    Apron,
    Orbit,
}

impl Flight {
    pub(super) fn body_count(&self) -> usize {
        1 + self.companions.len() + self.debris.len()
    }

    pub(crate) fn ship(&self, id: usize) -> Option<&Self> {
        if id == 0 {
            Some(self)
        } else {
            self.companions.get(id - 1)
        }
    }

    pub(crate) fn ship_mut(&mut self, id: usize) -> Option<&mut Self> {
        if id == 0 {
            Some(self)
        } else {
            self.companions.get_mut(id - 1)
        }
    }

    pub(super) fn piece(&self, id: usize) -> &Debris {
        &self.debris[id - 1 - self.companions.len()]
    }

    pub(super) fn piece_mut(&mut self, id: usize) -> &mut Debris {
        &mut self.debris[id - 1 - self.companions.len()]
    }

    pub(super) fn below_warp_band(&self, band: usize) -> bool {
        std::iter::once(self)
            .chain(&self.companions)
            .any(|s| TIME_WARP_RATES[band] > s.time_warp_limit().0)
    }

    pub(crate) fn gather_releases(&mut self) {
        for ship in &mut self.companions {
            if !ship.debris.is_empty() {
                self.manifold.clear();
                self.debris.append(&mut ship.debris);
            }
        }
    }

    /// Equal speeds on a circular orbit keep a formation together. On
    /// the ground each launch clamp follows its own longitude on Vale.
    pub fn formation(craft: &Craft, site: Site) -> Result<Self, &'static str> {
        Self::placed(craft, site, 0, 0.)
    }

    fn placed(craft: &Craft, site: Site, slot: usize, time: f64) -> Result<Self, &'static str> {
        let offset = *[0., 80., -80., 160.]
            .get(slot)
            .ok_or("No free launch site")?;
        let mut ship = Self::try_new(craft)?;
        ship.time = time;
        if site == Site::Orbit {
            let speed = (VALE_MU / ORBIT_TEST_RADIUS).sqrt();
            ship.orbit_at((speed * time + offset) / ORBIT_TEST_RADIUS);
        } else {
            ship.ground.longitude = offset / VALE_RADIUS;
            ship.seat_on_pad();
            ship.set_autopilot(true);
        }
        Ok(ship)
    }

    pub fn ships(&self) -> impl Iterator<Item = &Flight> {
        std::iter::once(self).chain(&self.companions)
    }

    /// Insert before the fragments at a committed boundary. An existing
    /// contact pulse or an occupied spawn cannot be interrupted by a join.
    pub fn add_ship(&mut self, craft: &Craft, site: Site) -> Result<usize, &'static str> {
        if self.compression.is_some() || self.target.is_some() {
            return Err("Cannot add a ship during rendezvous");
        }
        let slot = 1 + self.companions.len();
        let next = Self::placed(craft, site, slot, self.time)?;
        for a in 0..self.body_count() {
            let current = self.collider(a);
            for b in 0..next.body_count() {
                let new = next.collider(b);
                let reach =
                    current.hull.radius(current.props.center) + new.hull.radius(new.props.center);
                if (current.pos - new.pos).len() <= reach + 1. {
                    return Err("Launch site occupied");
                }
            }
        }
        self.insert_ship_slot(slot);
        self.companions.push(next);
        self.gather_releases();
        Ok(slot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t10_separate_launches_keep_the_clamps_and_releases_on_one_clock() {
        let mut a = Flight::formation(&Craft::default(), Site::Apron).unwrap();
        a.add_ship(&Craft::default(), Site::Apron).unwrap();
        a.companions[0].launch();
        for _ in 0..120 {
            a.step(CONTROL_DT);
        }
        assert_eq!(a.status, Status::Pad);
        assert!(a.companions[0].altitude() > 0.);
        assert!((a.time - 2.).abs() < 1e-12);
        assert_eq!(a.time, a.companions[0].time);
        assert!((a.pos - a.companions[0].pos).len() > 79.);
        a.launch();
        for _ in 0..60 {
            a.step_to(a.time + CONTROL_DT);
        }
        assert!(a.companions[0].altitude() > a.altitude());
        assert_eq!(a.time, a.companions[0].time);
        assert!(a.companions[0].stage());
        a.gather_releases();
        assert!(!a.debris.is_empty());
        a.step_to(a.time + CONTROL_DT);
        assert_eq!(a.time, a.companions[0].time);
        assert!(a.debris.iter().all(|p| p.time == a.time));
    }

    #[test]
    fn t10_remote_pointing_jet_interrupts_coast_before_any_body_moves() {
        let craft = Craft::decode(include_str!("../examples/vernier.craft")).unwrap();
        let mut a = Flight::formation(&craft, Site::Orbit).unwrap();
        a.add_ship(&craft, Site::Orbit).unwrap();
        a.add_ship(&craft, Site::Orbit).unwrap();
        a.companions[0].set_hold(Hold::Normal);
        let initial = [a.sample(), a.companions[0].sample()];
        assert!(a.ships().all(|s| s.time_warp_limit().0 >= 5.));
        a.time_warp_to(1., 5.);
        assert_eq!(initial, [a.sample(), a.companions[0].sample()]);
        assert!(a.companions[0].under_thrust());
        assert!(a.debris.is_empty());
        assert!(a.ships().all(|s| s.time == 0.));
        a.step(CONTROL_DT);
        assert!(a.ships().all(|s| s.time == CONTROL_DT));
        a.time_warp_to(1., 5.);
        assert!(a.ships().all(|s| s.time == CONTROL_DT));
    }

    #[test]
    fn t10_two_pilots_share_compression_until_a_command_changes_the_pair() {
        let craft = Craft::decode("KSP7 0 AaEaBaDa").unwrap();
        let mut f = Flight::formation(&craft, Site::Orbit).unwrap();
        f.add_ship(&craft, Site::Orbit).unwrap();
        let b = &mut f.companions[0];
        b.pos = f.pos + Vec3::X * 20.;
        b.vel = f.vel - Vec3::X;
        b.attitude.basis.nose = Vec3::X * -1.;
        b.attitude.basis.right = Vec3::Y;
        f.time_warp_to(30., 10.);
        let event = f.last_collision.unwrap();
        assert_eq!(event.impulse, Vec3::ZERO);
        assert!(f.compression.is_some());
        let mut free = f.clone();
        free.compression = None;
        f.step(0.00025);
        let partial = f.last_collision.unwrap().impulse;
        assert!(partial.x > 0. && f.compression.is_some());
        assert!(
            f.ships()
                .all(|s| s.time == f.time && s.stress.vibration_energy > 0.)
        );
        let mut steering = f.clone();
        steering.companions[0].steer(0., 1., 0.);
        steering.step(CONTROL_DT);
        assert!(steering.encounters.coupled_steps > 0);
        assert!(steering.companions[0].angular_momentum().len() > 0.1);
        for stage in [true, false] {
            let mut changed = f.clone();
            if stage {
                assert!(changed.companions[0].stage());
                changed.gather_releases();
                assert!(!changed.debris.is_empty());
            } else {
                changed.companions[0].set_throttle(1.);
            }
            changed.step(CONTROL_DT);
            assert_eq!(changed.encounters.coupled_steps, 0);
            assert!(changed.compression.is_none() && !changed.encounters.limited);
            assert_eq!(changed.time, f.time + CONTROL_DT);
            assert_eq!(changed.companions[0].time, changed.time);
            assert!(changed.debris.iter().all(|d| d.time == changed.time));
            assert_eq!(changed.collision_count, 1);
        }

        f.step_to(event.time + 0.04);
        assert_eq!(f.collision_count, 1);
        assert!(f.compression.is_none());
        let hit = f.last_collision.unwrap();
        assert_eq!(event.time, hit.time);
        assert!(hit.impulse.x > partial.x && hit.dissipated > 0.);
        assert!(free.unopposed(f.time, None).is_none());
        let energy = |w: &Flight| 0.25 * w.mass() * (w.vel - w.companions[0].vel).len().powi(2);
        assert!((energy(&f) + hit.dissipated - energy(&free)).abs() < 0.001 * energy(&free));
        for (side, (a, b)) in f.ships().zip(free.ships()).enumerate() {
            let impulse = (a.vel - b.vel) * a.mass();
            let sign = if side == 0 { -1. } else { 1. };
            assert!((impulse - hit.impulse * sign).len() < 1e-4);
            assert_eq!(a.pending_work(), 0.);
        }
    }

    #[test]
    fn t10_two_live_pilots_share_first_contact_and_impulse() {
        let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut a = Flight::formation(&craft, Site::Orbit).unwrap();
        a.add_ship(&craft, Site::Orbit).unwrap();
        let b = &mut a.companions[0];
        b.pos = a.pos + Vec3::X * 20.;
        b.vel = a.vel - Vec3::X * 2.;
        b.attitude.basis.nose = Vec3::X * -1.;
        b.attitude.basis.right = Vec3::Y;

        let momentum = a.mass() * 2.;
        a.time_warp_to(12., 50.);
        let b = &a.companions[0];
        assert_eq!(a.time, b.time);
        assert!(a.time > 1. && a.time < 10.);
        assert_eq!(a.collision_count, 1);
        let hit = a.last_collision.unwrap();
        assert_eq!(hit.bodies, [0, 1]);
        for ship in a.ships() {
            assert!(
                ship.events().iter().any(|e| e.cockpit
                    && e.time == hit.time
                    && matches!(e.cue, Cue::Impact { .. }))
            );
        }
        assert!(hit.impulse.len() > 0.4 * momentum);
        assert!((a.vel - b.vel).dot(a.pos - b.pos) >= -1e-6);
        assert!(a.debris.is_empty());
    }
}
