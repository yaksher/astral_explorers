//! A contact group has one ordered set of body IDs. Piloted assemblies
//! occupy the first slots and retain full engines, controls and staging.
//! Released bodies from every assembly append to the same debris list.
use super::*;

#[cfg(test)]
#[path = "fleet_fixture.rs"]
mod workload;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Site {
    Apron,
    Orbit,
}

const SPACING: f64 = 80.;
const APRON_SLOTS_PER_SIDE: usize = (crate::terrain::APRON / SPACING) as usize;

fn offsets(per_side: usize) -> impl Iterator<Item = f64> {
    std::iter::once(0.).chain((1..=per_side).flat_map(|i| {
        let east = SPACING * i as f64;
        [east, -east]
    }))
}

impl Flight {
    pub(super) fn body_count(&self) -> usize {
        1 + self.companions.len() + self.debris.len()
    }

    pub(crate) fn ship(&self, id: usize) -> Option<&Self> {
        if id == 0 {
            Some(self)
        } else {
            self.companions.get(id - 1).map(|s| &**s)
        }
    }

    pub(crate) fn ship_mut(&mut self, id: usize) -> Option<&mut Self> {
        if id == 0 {
            Some(self)
        } else {
            self.companions.get_mut(id - 1).map(|s| &mut **s)
        }
    }

    pub(super) fn piece(&self, id: usize) -> &Debris {
        &self.debris[id - 1 - self.companions.len()]
    }

    pub(super) fn piece_mut(&mut self, id: usize) -> &mut Debris {
        &mut self.debris[id - 1 - self.companions.len()]
    }

    pub(super) fn below_warp_band(&self, band: usize) -> bool {
        // Even docking, active controls and contact permit the base
        // rate. A seek at 1× still observes all events in advance_to.
        if band == 0 {
            return false;
        }
        self.ships()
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
    /// the ground each launch clamp follows its own longitude on Earth.
    pub fn formation(craft: &Craft, site: Site) -> Result<Self, &'static str> {
        let mut ship = Self::try_new(craft)?;
        if site == Site::Orbit {
            ship.place(Some(Body::Earth), 0., false);
        } else {
            ship.set_autopilot(true);
        }
        Ok(ship)
    }

    /// Spawn an ordinary powered aircraft at idle on the eastbound Earth strip.
    /// The launch clamp is never involved after ignition: wheel contact and
    /// lift must carry the vehicle, including on a subsequent landing.
    pub fn runway(craft: &Craft) -> Result<Self, &'static str> {
        let mut ship = Self::try_new(craft)?;
        ship.place_runway()?;
        Ok(ship)
    }

    fn place_runway(&mut self) -> Result<(), &'static str> {
        self.set_autopilot(false);
        self.throttle = 0.;
        let props = self.airframe.properties(&self.stages);
        let (hull, _) = self.geometry(props);
        // The runway seats every rolling tyre at its extended station.
        if self
            .layout
            .instances()
            .iter()
            .any(|v| v.part == crate::craft::Part::SwiftGear)
        {
            let gear = Gear::Stowed
                .reverse()
                .fit(hull, &self.structure.rig)
                .after(gear::SECONDS);
            if gear != Gear::Deployed {
                return Err("Landing gear cannot fully extend for runway start");
            }
            self.gear = gear;
        }
        // Refuse to start in a runway excavation. Away from edits the whole
        // runway lies inside the analytic sea-level plateau.
        if !self.terrain.has_runway() {
            return Err("Runway closed: ground disturbed");
        }
        self.seat_on_runway();
        if self.launch_stands.enabled() {
            self.runway_hold = true;
        } else {
            self.ground.release();
            self.ignite();
        }
        if self.blocked_by_building() {
            return Err("Runway obstructed by a building");
        }
        Ok(())
    }

    // A clamped aircraft can wait while the planet turns in fleet time.
    pub(super) fn seat_on_runway(&mut self) {
        let [x, _, z] = crate::facilities::RUNWAY_START.map(f64::from);
        let turn = |v| Body::Earth.rotation().carry(v, self.time);
        let u = Vec3::new(x, EARTH_RADIUS, z).normalized();
        let up = turn(u);
        let east = turn((Vec3::X - u * u.x).normalized());
        let props = self.airframe.properties(&self.stages);
        let (hull, center) = self.geometry(props);
        let pitch = hull.runway_pitch(center);
        let right = east.cross(up);
        self.attitude.basis = rotation::Basis { nose: east, right }.turn(right * pitch);
        self.attitude.match_surface_spin(Body::Earth, props.inertia);
        let (hull, center) = self.geometry(props);
        let r = up * EARTH_RADIUS;
        let gap = hull.clearance(
            contact::GroundPatch::level(Body::Earth),
            r,
            self.attitude.basis,
            center,
            self.gear,
        );
        let lift = if self.launch_stands.enabled() {
            crate::craft::LaunchStands::CLEARANCE
        } else {
            // Tiny positive clearance avoids overlapping the runway.
            0.002
        };
        self.pos = r + up * (lift - gap);
        self.vel = Body::Earth.surface_velocity(self.pos);
    }

    fn blocked_by_building(&self) -> bool {
        let (hull, center) = self.geometry(self.airframe.properties(&self.stages));
        !hull
            .buildings(
                self.body,
                self.pos,
                self.time,
                self.attitude.basis,
                center,
                self.gear,
            )
            .is_empty()
    }

    /// Wide stacks can reach a service arm on the central clamp.
    pub(super) fn initial_pad(&mut self) -> Result<(), &'static str> {
        for offset in offsets(APRON_SLOTS_PER_SIDE) {
            self.ground.longitude = offset / EARTH_RADIUS;
            self.seat_on_pad();
            if !self.blocked_by_building() {
                return Ok(());
            }
        }
        Err("Launch site obstructed by a building")
    }

    fn place(&mut self, orbit: Option<Body>, offset: f64, boarding: bool) {
        if let Some(body) = orbit {
            self.body = body;
            let radius = body.radius() + body.test_altitude();
            let speed = (body.mu() / radius).sqrt();
            // Start from the orbital test's phase at world epoch zero.
            let sun = Body::Sun.relative_position(body, 0.);
            let phase = if body == Body::Earth {
                0.
            } else {
                sun.x.atan2(sun.y)
            };
            self.orbit_at(phase + (speed * self.time + offset) / radius);
        } else {
            self.ground.longitude = offset / EARTH_RADIUS;
            self.seat_on_pad();
            self.set_autopilot(true);
            if boarding {
                self.disembark(true);
            }
        }
    }

    pub fn ships(&self) -> impl Iterator<Item = &Flight> {
        std::iter::once(self).chain(self.companions.iter().map(|s| &**s))
    }

    /// The suit and practice target have special slots. Finite contact
    /// pulses likewise keep both participants until the solver hands off.
    pub fn can_edit_fleet(&self) -> bool {
        self.compression.is_none() && self.target.is_none() && self.eva().is_none()
    }

    fn check_edit(&self) -> Result<(), &'static str> {
        self.can_edit_fleet()
            .then_some(())
            .ok_or("Finish boarding, rendezvous or vehicle contact first")
    }

    /// Search from the original site outwards so a vacated berth is
    /// reusable. Check first-stage releases as well as the retained hull.
    fn launch_site(
        &self,
        craft: &Craft,
        orbit: Option<Body>,
        boarding: bool,
        replace: bool,
        runway: bool,
    ) -> Result<Self, &'static str> {
        self.check_edit()?;
        let mut template = Self::try_new(craft)?;
        template.terrain.clone_from(&self.terrain);
        template.time = self.time;
        let per_side = if runway {
            0
        } else if orbit.is_some() {
            self.body_count().max(3)
        } else {
            APRON_SLOTS_PER_SIDE
        };
        // A tall stack can occupy several 80 m berths. Only after the
        // normal search fails, try wider gaps farther along the orbit.
        // The ground and runway still have a fixed physical extent.
        let outer = orbit.into_iter().flat_map(|_| {
            let radius = |fleet: &Self, id| {
                let body = fleet.collider(id);
                body.hull.radius(body.props.center)
            };
            let largest = (0..self.body_count())
                .map(|id| radius(self, id))
                .fold(0., f64::max);
            let stride = ((largest + radius(&template, 0) + 1.) / SPACING).ceil();
            (1..=per_side).flat_map(move |i| {
                let east = SPACING * (per_side as f64 + stride * i as f64);
                [east, -east]
            })
        });
        for offset in offsets(per_side).chain(outer) {
            let mut next = template.clone();
            if runway {
                next.place_runway()?;
            } else {
                next.place(orbit, offset, boarding);
            }
            if orbit.is_none() && next.blocked_by_building() {
                continue;
            }
            let clear = (usize::from(replace)..self.body_count()).all(|a| {
                let current = self.collider(a);
                (0..next.body_count()).all(|b| {
                    let new = next.collider(b);
                    let reach = current.hull.radius(current.props.center)
                        + new.hull.radius(new.props.center);
                    (current.pos - new.pos).len() > reach + 1.
                })
            });
            if clear {
                return Ok(next);
            }
        }
        Err("Launch site occupied")
    }

    pub fn add_ship(&mut self, craft: &Craft, site: Site) -> Result<usize, &'static str> {
        self.add_vehicle(craft, (site == Site::Orbit).then_some(Body::Earth), false)
    }

    /// Insert at a committed boundary, before the shared fragments.
    pub fn add_vehicle(
        &mut self,
        craft: &Craft,
        orbit: Option<Body>,
        boarding: bool,
    ) -> Result<usize, &'static str> {
        let next = self.launch_site(craft, orbit, boarding, false, false)?;
        Ok(self.append_vehicle(next))
    }

    pub(crate) fn launch_runway(
        &mut self,
        craft: &Craft,
        replace: bool,
    ) -> Result<usize, &'static str> {
        if replace && !self.companions.is_empty() {
            return Err("Other craft still present");
        }
        let next = self.launch_site(craft, None, false, replace, true)?;
        if replace {
            self.replace_vehicle(next);
            Ok(0)
        } else {
            Ok(self.append_vehicle(next))
        }
    }

    fn append_vehicle(&mut self, next: Self) -> usize {
        let slot = 1 + self.companions.len();
        self.insert_ship_slot(slot);
        self.companions.push(next.into());
        self.gather_releases();
        slot
    }

    /// Only the primary owns the shared solver, impact cursor and releases.
    /// Leave each ship's own feedback, controls and physical history intact.
    fn exchange_primary(&mut self, next: &mut Self) {
        use std::mem::swap;
        swap(&mut self.contacts, &mut next.contacts);
        swap(&mut self.manifold, &mut next.manifold);
        swap(&mut self.supports, &mut next.supports);
        swap(&mut self.encounters, &mut next.encounters);
        swap(&mut self.last_collision, &mut next.last_collision);
        swap(&mut self.collision_count, &mut next.collision_count);
        swap(&mut self.debris, &mut next.debris);
        swap(self, next);
    }

    /// Reacquiring a parked craft resumes its contact solver once. A ship
    /// that stays idle can settle again even while a pilot holds the lease.
    pub(crate) fn wake_pilot(&mut self, index: usize) {
        let ship = self.ship_mut(index).unwrap();
        if ship.status == Status::Landed {
            ship.wake();
            self.recheck_supports();
        }
    }

    /// Swap the pilot and the selected companion. All other slots are stable.
    pub fn focus_ship(&mut self, index: usize) -> Result<(), &'static str> {
        if index == 0 {
            self.wake_pilot(0);
            return Ok(());
        }
        self.check_edit()?;
        if index > self.companions.len() {
            return Err("Unknown craft");
        }
        self.neutralize();
        self.remap_bodies(|id| {
            Some(if id == 0 {
                index
            } else if id == index {
                0
            } else {
                id
            })
        });
        let mut companions = std::mem::take(&mut self.companions);
        self.exchange_primary(&mut companions[index - 1]);
        self.companions = companions;
        self.wake_pilot(0);
        Ok(())
    }

    /// Erase one ship, leaving survivors in their original order. Debris
    /// remains in the world even when its parent ship has been removed.
    pub fn remove_ship(&mut self, index: usize) -> Result<(), &'static str> {
        self.check_edit()?;
        if self.companions.is_empty() || index > self.companions.len() {
            return Err("Cannot remove this craft");
        }
        self.remove_ship_slot(index);
        if index == 0 {
            let mut companions = std::mem::take(&mut self.companions);
            self.exchange_primary(&mut companions.remove(0));
            self.companions = companions;
        } else {
            self.companions.remove(index - 1);
        }
        Ok(())
    }

    /// Start a new vehicle in a world whose final ship was retired. Keep
    /// the stopped epoch, surface and remaining fragments, ignoring the
    /// retired hull when deciding if the launch site is clear.
    pub fn replace_last_ship(
        &mut self,
        craft: &Craft,
        orbit: Option<Body>,
        boarding: bool,
    ) -> Result<(), &'static str> {
        if !self.companions.is_empty() {
            return Err("Other craft still present");
        }
        let next = self.launch_site(craft, orbit, boarding, true, false)?;
        self.replace_vehicle(next);
        Ok(())
    }

    fn replace_vehicle(&mut self, mut next: Self) {
        self.remap_bodies(|id| (id != 0).then_some(id));
        self.debris.append(&mut next.debris);
        self.exchange_primary(&mut next);
    }

    /// Retire only at a published boundary. Dense collision IDs and a
    /// rendezvous target must still refer to the same surviving pieces.
    pub(super) fn retire_destroyed(&mut self) {
        if self.compression.is_some() || !self.debris.iter().any(Debris::destroyed) {
            return;
        }
        let first = 1 + self.companions.len();
        let mut next = first;
        let ids: Vec<_> = self
            .debris
            .iter()
            .map(|d| {
                if d.destroyed() {
                    return None;
                }
                next += 1;
                Some(next - 1)
            })
            .collect();
        if let Some(TargetSlot::Debris(i)) = self.target {
            self.target = ids[i].map(|id| TargetSlot::Debris(id - first));
        }
        self.remap_bodies(|id| {
            if id < first {
                Some(id)
            } else {
                ids[id - first]
            }
        });
        self.debris.retain(|d| !d.destroyed());
    }

    /// Indices are relative to debris(), not to the shared collision list.
    /// Validate the complete batch before remapping any surviving bodies.
    pub fn remove_debris(&mut self, indices: &[usize]) -> Result<(), &'static str> {
        if indices.is_empty() {
            return Ok(());
        }
        self.check_edit()?;
        let first = 1 + self.companions.len();
        let mut ids: Vec<_> = (0..self.body_count()).map(Some).collect();
        for &index in indices {
            if index >= self.debris.len() || ids[first + index].take().is_none() {
                return Err("Unknown or duplicate debris");
            }
        }
        for (new, slot) in ids.iter_mut().flatten().enumerate() {
            *slot = new;
        }
        self.remap_bodies(|id| ids[id]);
        let mut keep = ids[first..].iter();
        self.debris.retain(|_| keep.next().unwrap().is_some());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t07_stationary_hulls_allow_fleet_time_warp_in_either_slot() {
        use crate::pilot::{Command, Run, WarpMode};

        let craft = Craft::decode("KSP7 0 AaBa").unwrap();
        for (primary, other, parked) in
            [(Site::Apron, Site::Orbit, 0), (Site::Orbit, Site::Apron, 1)]
        {
            for wreck in [false, true] {
                let mut f = Flight::formation(&craft, primary).unwrap();
                f.add_ship(&craft, other).unwrap();
                let hull = f.ship_mut(parked).unwrap();
                hull.launch();
                hull.set_throttle(0.);
                if wreck {
                    hull.lose_control();
                }
                hull.park_on_hardware();
                assert!(hull.in_atmosphere());
                let mut run = Run::new(f);
                assert_eq!(run.warp_selection(), (WarpMode::Time, 0));
                run.command(Command::Select(WarpMode::Time, 3));
                assert_eq!(run.warp_rate(), 50.);
                assert!(!run.tick());
                assert!(run.sim.ships().all(|ship| ship.time == 50. / 60.));
                assert!(run.sim.ship(parked).unwrap().grounded());
                assert_eq!(run.warp_rate(), 50.);
            }
        }
    }

    #[test]
    fn t07_pilot_selection_wakes_a_parked_hull_without_an_impulse() {
        let mut f = Flight::try_new(&Craft::decode("KSP7 0 AaBa").unwrap()).unwrap();
        f.launch();
        f.park_on_hardware();
        let another = f.add_ship(&Craft::default(), Site::Apron).unwrap();
        let pose = (f.pos, f.vel, f.angular_momentum());
        f.focus_ship(another).unwrap();
        assert_eq!(f.status, Status::Pad);
        assert!(f.companions[0].ground.stationary().is_some());
        f.focus_ship(1).unwrap();
        assert!(f.ground.stationary().is_none());
        assert_eq!((f.pos, f.vel, f.angular_momentum()), pose);
        f.park_on_hardware();
        f.focus_ship(0).unwrap();
        assert!(f.ground.stationary().is_none());
        assert_eq!((f.pos, f.vel, f.angular_momentum()), pose);
        assert_eq!(f.companions[0].status, Status::Pad);
    }

    #[test]
    fn t10_four_lunar_stacks_can_join_the_same_orbit() {
        let craft = Craft::lunar();
        let mut flight = Flight::formation(&craft, Site::Orbit).unwrap();
        for id in 1..4 {
            assert_eq!(flight.add_ship(&craft, Site::Orbit), Ok(id));
            let ship = flight.collider(id);
            for other in 0..id {
                let peer = flight.collider(other);
                let reach =
                    ship.hull.radius(ship.props.center) + peer.hull.radius(peer.props.center);
                assert!((ship.pos - peer.pos).len() > reach + 1.);
            }
        }
    }

    #[test]
    fn persistent_apron_reuses_a_vacated_site_and_rejects_an_occupied_one() {
        let craft = Craft::default();
        let mut f = Flight::formation(&craft, Site::Apron).unwrap();
        for i in 1..7 {
            assert_eq!(f.add_ship(&craft, Site::Apron), Ok(i));
        }
        let samples = |f: &Flight| f.ships().map(Flight::sample).collect::<Vec<_>>();
        let before = samples(&f);
        assert!(f.add_ship(&craft, Site::Apron).is_err());
        assert!(f.remove_ship(7).is_err());
        assert!(f.focus_ship(7).is_err());
        assert_eq!(samples(&f), before);
        f.remove_ship(0).unwrap();
        assert_eq!(samples(&f), before[1..]);
        assert_eq!(f.add_ship(&craft, Site::Apron), Ok(6));
        assert_eq!(samples(&f)[6], before[0]);
        f.focus_ship(6).unwrap();
        f.launch();
        f.step(CONTROL_DT);
        assert_eq!(f.status, Status::Flying);
        assert!(f.ships().all(|s| s.time == CONTROL_DT));
    }

    #[test]
    fn persistent_vehicles_share_an_epoch_and_ground_across_pilot_changes() {
        let jets = Craft::decode(include_str!("../examples/vernier.craft")).unwrap();
        let mut f = Flight::formation(&jets, Site::Orbit).unwrap();
        f.step_to(12.);
        f.excavate_below(16., 1.).unwrap();
        let pilot = f.sample();
        let added = f.add_vehicle(&jets, Some(Body::Moon), false).unwrap();
        f.focus_ship(added).unwrap();
        assert_eq!(f.body, Body::Moon);
        assert_eq!(f.time, pilot.time);
        assert_eq!(f.companions[0].sample(), pilot);
        assert_eq!(f.terrain().revision(), 1);
        assert!((f.center_altitude() - Body::Moon.test_altitude()).abs() < 1e-6);
        f.excavate_below(16., 1.).unwrap();
        let pad = f.add_vehicle(&Craft::default(), None, true).unwrap();
        f.focus_ship(pad).unwrap();
        assert!(f.eva().is_some());
        assert!(f.remove_ship(0).is_err());
        for _ in 0..190 {
            f.step_suit(Vec3::Z * -1.);
        }
        assert!(f.can_board());
        f.board();
        assert_eq!(f.status, Status::Pad);
        assert!(
            f.ships()
                .all(|s| s.time == f.time && s.terrain().revision() == 2)
        );
        assert!(f.time > pilot.time + 3.);
        f.focus_ship(1).unwrap();
        assert_eq!(f.body, Body::Earth);
        assert_ne!(f.pos, pilot.pos);
        f.remove_ship(1).unwrap();
        assert_eq!(f.companions[0].body, Body::Moon);
    }

    #[test]
    fn persistent_releases_outlive_their_parent_and_keep_their_age() {
        let craft = Craft::default();
        let mut f = Flight::formation(&craft, Site::Orbit).unwrap();
        f.step_to(1.);
        let first = f.time;
        assert!(f.stage());
        assert!(!f.debris.is_empty());
        assert!(f.debris.iter().all(|d| d.born_at() == first));
        f.step(CONTROL_DT);
        let count = f.debris.len();
        let other = f.add_vehicle(&craft, Some(Body::Moon), false).unwrap();
        f.focus_ship(other).unwrap();
        f.remove_ship(1).unwrap();
        let second = f.time;
        assert!(f.stage());
        assert!(f.debris.len() > count);
        let before = f.debris.iter().map(Debris::sample).collect::<Vec<_>>();
        assert!(f.remove_debris(&[0, before.len()]).is_err());
        assert!(f.remove_debris(&[0, 0]).is_err());
        assert_eq!(f.debris.len(), before.len());
        assert_eq!(f.debris[count].born_at(), second);
        f.replace_last_ship(&craft, None, false).unwrap();
        assert_eq!(f.time, second);
        assert_eq!(
            f.debris.iter().map(Debris::sample).collect::<Vec<_>>(),
            before
        );
        f.remove_debris(&(0..count).collect::<Vec<_>>()).unwrap();
        assert_eq!(f.debris[0].sample(), before[count]);
        assert_eq!(f.debris[0].born_at(), second);
        f.launch();
        f.step(CONTROL_DT);
        assert!(f.time > second && f.debris.iter().all(|p| p.time == f.time));
    }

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

    fn approaching_tanks(tank: &Craft) -> (Flight, f64) {
        let mut start = Flight::formation(tank, Site::Orbit).unwrap();
        start.add_ship(tank, Site::Orbit).unwrap();
        start.set_sas(false);
        let other = &mut start.companions[0];
        other.set_sas(false);
        other.attitude.basis.nose = Vec3::X * -1.;
        other.attitude.basis.right = Vec3::Y;
        let span = start.collider(0).reach(Vec3::X) + start.collider(1).reach(Vec3::X * -1.);
        start.companions[0].pos = start.pos + Vec3::X * (span + 0.001);
        start.companions[0].vel = start.vel - Vec3::X * 0.5;
        (start, span)
    }

    fn loose_pair(craft: &Craft) -> Flight {
        let (pair, _) = approaching_tanks(craft);
        let mut fleet = Flight::formation(craft, Site::Orbit).unwrap();
        fleet.orbit_at(0.01);
        for ship in pair.ships() {
            let mut piece = Debris::unfired(&Flight::try_new(craft).unwrap(), ship.attitude.basis);
            piece.pos = ship.pos;
            piece.vel = ship.vel;
            fleet.debris.push(piece);
        }
        fleet
    }

    #[test]
    fn t04_detached_tanks_exchange_pressure_without_advancing_the_pilot_twice() {
        for design in ["KSP7 0 Ba", "KSP7 0 BaBaBa"] {
            let craft = Craft::decode(design).unwrap();
            let (mut reference, _) = approaching_tanks(&craft);
            let mut fleet = loose_pair(&craft);
            let mut pilots = fleet.clone();
            pilots.debris.clear();
            // Ordinary play reserves the clear pilot trajectory. Warp stops
            // as soon as the two detached surfaces touch.
            let mut warped = fleet.clone();
            warped.time_warp_to(0.1, 1.);
            assert_eq!(warped.collision_count, 1);
            assert_eq!(warped.last_collision.unwrap().impulse, Vec3::ZERO);
            assert!(warped.compression.is_some());
            let touch = warped.time;
            for i in 1..=3 {
                let end = CONTROL_DT * i as f64;
                for f in [&mut reference, &mut fleet, &mut pilots, &mut warped] {
                    f.step_to(end);
                    assert_eq!(f.time, end);
                }
                assert_eq!(fleet.sample(), pilots.sample());
                assert!(fleet.debris.iter().all(|d| d.time == end));
                let hit = fleet.last_collision.unwrap();
                assert_eq!(hit.bodies, [1, 2]);
                assert!((hit.time - touch).abs() < 1e-6);
                if i == 1 {
                    if craft.count() > 1 {
                        assert!(
                            fleet
                                .debris
                                .iter()
                                .all(|d| d.stress().unwrap().vibration_energy > 0.)
                        );
                    }
                    assert!(fleet.compression.is_some() && fleet.encounters.coupled_steps > 0);
                }
            }
            for f in [&fleet, &warped] {
                assert!(f.compression.is_none() && f.collision_count == 1);
                let mut expected = reference.last_collision.unwrap();
                expected.bodies = [1, 2];
                assert_eq!(f.last_collision, Some(expected));
            }
        }

        // A full tick of thrust has already been integrated when the two
        // pieces meet inside the pilot's reserved interval.
        let ship = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut powered = Flight::formation(&ship, Site::Orbit).unwrap();
        powered.orbit_at(0.01);
        powered.set_throttle(0.25);
        let mut free = powered.clone();
        let initial = free.mass();
        powered.debris = loose_pair(&Craft::decode("KSP7 0 Ba").unwrap()).debris;
        powered.step(CONTROL_DT);
        free.step(CONTROL_DT);
        assert!(free.mass() < initial && powered.encounters.coupled_steps > 0);
        assert_eq!(powered.sample(), free.sample());
        assert_eq!(powered.propellants(1), free.propellants(1));
    }

    enum Traffic {
        Clear,
        Crossing,
        Loose(usize),
        Both([usize; 2]),
    }

    fn pressure_traffic(n: usize, traffic: Traffic) -> Flight {
        let craft = Craft::decode("KSP7 0 Ba").unwrap();
        let (mut f, span) = approaching_tanks(&craft);
        let seed = Debris::unfired(&Flight::try_new(&craft).unwrap(), f.attitude.basis);
        for i in 0..n {
            let mut d = seed.clone();
            d.pos = f.pos + Vec3::Z * (500. + 30. * i as f64);
            d.vel = f.vel;
            // The two remote tanks hit one another 8 ms into the pulse.
            if matches!(traffic, Traffic::Crossing) && i == 1 {
                d.pos = f.debris[0].pos + Vec3::X * (span + 10.);
                d.vel = f.vel - Vec3::X * 1000.;
            }
            f.debris.push(d);
        }
        if let Traffic::Both([i, j]) = traffic {
            let mut pair = loose_pair(&craft);
            f.debris.insert(i, pair.debris.remove(0));
            f.debris.insert(j, pair.debris.remove(0));
            pair.debris = f.debris;
            f = pair;
        } else if let Traffic::Loose(i) = traffic {
            let b = f.companions.pop().unwrap();
            let mut d = Debris::unfired(&Flight::try_new(&craft).unwrap(), b.attitude.basis);
            d.pos = b.pos;
            d.vel = b.vel;
            f.debris.insert(i, d);
        }
        f.time_warp_to(0.1, 1.);
        assert!(f.compression.is_some());
        assert_eq!(
            f.debris
                .iter()
                .filter(|d| d.coasts_through(CONTROL_DT))
                .count(),
            n
        );
        f
    }

    #[test]
    fn t04_quiet_coasts_do_not_hide_a_remote_impact_during_compression() {
        let mut f = pressure_traffic(8, Traffic::Clear);
        let mut reference = pressure_traffic(0, Traffic::Clear);
        let mut ordinary = f.debris.clone();
        f.step(CONTROL_DT);
        reference.step(CONTROL_DT);
        assert_eq!(f.encounters.direct, ordinary.len());
        assert_eq!(f.last_collision, reference.last_collision);
        for (d, other) in f.debris.iter().zip(&mut ordinary) {
            other.step_to(f.time, &f.terrain);
            assert_eq!(d.sample(), other.sample());
            assert_eq!(d.coast_epoch(), other.coast_epoch());
        }
        // The participating debris slot must survive the private solve
        // and the subsequent handoff to ordinary contacts.
        let mut loose = pressure_traffic(8, Traffic::Loose(3));
        let mut alone = pressure_traffic(0, Traffic::Loose(0));
        for _ in 0..3 {
            loose.step(CONTROL_DT);
            alone.step(CONTROL_DT);
            let mut hit = alone.last_collision.unwrap();
            hit.bodies = [0, 4];
            assert_eq!(loose.last_collision, Some(hit));
            assert_eq!(loose.debris[3].sample(), alone.debris[0].sample());
        }

        // Exercise both interior slots and the two tail slots. The
        // latter takes each participant directly from the end of the list.
        for slots in [[3, 7], [8, 9], [0, 9]] {
            let mut pair = pressure_traffic(8, Traffic::Both(slots));
            let mut reference = pressure_traffic(0, Traffic::Both([0, 1]));
            let mut free = pair.debris.clone();
            for tick in 0..3 {
                pair.step(CONTROL_DT);
                reference.step(CONTROL_DT);
                if tick == 0 {
                    assert_eq!(pair.encounters.direct, 8);
                }
                let mut expected = reference.last_collision.unwrap();
                expected.bodies = slots.map(|slot| slot + 1);
                assert_eq!(pair.last_collision, Some(expected));
                assert_eq!(pair.sample(), reference.sample());
                for (i, d) in pair.debris.iter().enumerate() {
                    if let Some(side) = slots.iter().position(|&s| s == i) {
                        assert_eq!(d.sample(), reference.debris[side].sample());
                    } else {
                        free[i].step_to(pair.time, &pair.terrain);
                        assert_eq!(d.sample(), free[i].sample());
                        assert_eq!(d.coast_epoch(), free[i].coast_epoch());
                    }
                }
            }
        }

        // An unrelated pilot can run into a bystander during this pulse.
        let mut pilot = pressure_traffic(8, Traffic::Both([3, 7]));
        let start = pilot.time;
        pilot.attitude.basis = pilot.debris[0].collider().basis;
        let span = pilot.collider(0).reach(Vec3::X) + pilot.collider(1).reach(Vec3::X * -1.);
        pilot.pos = pilot.debris[0].pos - Vec3::X * (span + 8.);
        pilot.vel = pilot.debris[0].vel + Vec3::X * 1000.;
        pilot.displace(Vec3::ZERO);
        pilot.step(CONTROL_DT);
        let first = pilot
            .collision_starts()
            .iter()
            .find(|hit| hit.bodies == [0, 1])
            .unwrap();
        assert!((first.time - start - 0.008).abs() < 1e-6);
        assert!(pilot.encounters.coupled_steps > 0 && !pilot.encounters.limited);

        let mut crossing = pressure_traffic(8, Traffic::Crossing);
        crossing.step(CONTROL_DT);
        let hit = crossing
            .collision_starts()
            .iter()
            .find(|h| h.bodies == [2, 3])
            .unwrap();
        assert!((hit.time - 0.01).abs() < 1e-6);
        assert!(crossing.encounters.coupled_steps > 0 && !crossing.encounters.limited);
        assert!(crossing.debris.iter().all(|d| d.time == crossing.time));
    }

    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "release timing of the first full contact tick"]
    fn pressure_population() {
        for detached in [false, true] {
            for n in [0, 1, 8, 32, 128, 512, 1000] {
                let traffic = if detached {
                    Traffic::Both([n / 3, 2 * n / 3 + 1])
                } else {
                    Traffic::Clear
                };
                let initial = pressure_traffic(n, traffic);
                let mut f = initial.clone();
                let mut costs = [0; 15];
                for ns in &mut costs {
                    f.clone_from(&initial);
                    let start = thread_clock::thread_ns();
                    f.step(CONTROL_DT);
                    *ns = thread_clock::thread_ns() - start;
                    assert!(f.time == initial.time + CONTROL_DT && !f.encounters.limited);
                    assert!(
                        f.debris.iter().zip(&initial.debris).all(
                            |(d, old)| d.time == f.time && d.coast_epoch() == old.coast_epoch()
                        )
                    );
                }
                costs.sort_unstable();
                let w = f.encounters;
                let hit = f.last_collision.unwrap();
                println!(
                    "detached={detached}, {n} distant, {} coupled steps, {} batches, {} direct, {:.6} Ns, {:.6} J, median {:.4} ms, max {:.4} ms",
                    w.coupled_steps,
                    w.batches,
                    w.direct,
                    hit.impulse.x,
                    hit.dissipated,
                    costs[7] as f64 * 1e-6,
                    costs[14] as f64 * 1e-6
                );
            }
        }
    }

    #[test]
    fn t04_clear_pass_beside_two_loaded_columns() {
        let craft = Craft::decode("KSP7 0 BaBaBa").unwrap();
        let (mut pair, _) = approaching_tanks(&craft);
        let mut column = Flight::formation(&craft, Site::Orbit).unwrap();
        column.set_sas(false);
        let across = (Vec3::Y + Vec3::Z).normalized();
        let along = (Vec3::Z - Vec3::Y).normalized();
        let width = pair.collider(0).reach(across) + column.collider(0).reach(across * -1.);
        // Side by side, the three-tank columns have strongly overlapping
        // bounding spheres. Move the third along the side of the first.
        column.pos = pair.pos + across * (width + 0.05) - along * 0.2;
        column.vel = pair.vel + along * 10.;
        column.displace(Vec3::ZERO);
        let mut fleet = pair.clone();
        fleet.companions.push(column.clone().into());
        for f in [&mut pair, &mut fleet] {
            f.time_warp_to(0.1, 1.);
            assert_eq!(f.collision_count, 1);
            assert!(f.compression.is_some(), "{:?}", f.last_collision);
            assert_eq!(f.last_collision.unwrap().impulse, Vec3::ZERO);
        }
        let mut crossing = fleet.clone();
        for f in [&mut pair, &mut fleet] {
            f.step(0.04);
            assert!(!f.encounters.limited && f.compression.is_none());
            assert_eq!(f.collision_count, 1);
        }
        assert_eq!(pair.last_collision, fleet.last_collision);
        column.step_to(fleet.time);
        assert_eq!(fleet.companions[1].sample(), column.sample());

        let start = crossing.time;
        let third = &mut crossing.companions[1];
        third.vel = third.vel - across * 10.;
        third.displace(Vec3::ZERO);
        crossing.step(0.012);
        let hit = crossing
            .collision_starts()
            .iter()
            .find(|h| h.bodies == [0, 2])
            .unwrap();
        // The circular hulls meet when the transverse separation
        // reaches the sum of their radii. Allow 0.2 mm for flex.
        let t = hit.time - start;
        let separation = (width + 0.05 - 10. * t).hypot(10. * (start + t) - 0.2);
        eprintln!(
            "T04 pass {} N·s, {} J. Crossing at {t} s, gap {} m after {} steps",
            fleet.last_collision.unwrap().impulse.len(),
            fleet.last_collision.unwrap().dissipated,
            separation - width,
            crossing.encounters.coupled_steps
        );
        assert!(t < 0.01 && (separation - width).abs() < 0.0002 && hit.impulse.len() > 0.);
        assert!(crossing.encounters.coupled_steps > 0 && !crossing.encounters.limited);
        assert!(crossing.ships().all(|s| s.time == crossing.time));
    }

    #[test]
    fn t04_distant_pilot_preserves_a_remote_pulse_and_can_interrupt_it() {
        let craft = Craft::decode("KSP7 0 Ba").unwrap();
        let (mut pair, span) = approaching_tanks(&craft);

        // The same pair now occupies slots 1 and 2. The local pilot
        // and a detached tank are each on their own clear conic.
        let mut fleet = Flight::formation(&craft, Site::Orbit).unwrap();
        fleet.orbit_at(0.01);
        let mut tank = Debris::unfired(&Flight::try_new(&craft).unwrap(), fleet.attitude.basis);
        tank.pos = fleet.pos + Vec3::Z * 50.;
        tank.vel = fleet.vel;
        fleet.debris.push(tank);
        let mut free = fleet.clone();
        let mut left = pair.clone();
        fleet.companions = std::mem::take(&mut left.companions);
        fleet.companions.insert(0, left.into());
        for f in [&mut pair, &mut fleet] {
            f.time_warp_to(1., 1.);
            assert!(f.compression.is_some());
            assert_eq!(f.last_collision.unwrap().impulse, Vec3::ZERO);
            f.step(0.00025);
            assert!(f.compression.is_some() && f.last_collision.unwrap().impulse.x > 0.);
        }
        let mut interrupted = fleet.clone();
        for f in [&mut pair, &mut fleet] {
            f.step(0.04);
            assert!(f.compression.is_none() && f.collision_count == 1);
        }
        let mut expected = pair.last_collision.unwrap();
        expected.bodies = [1, 2];
        assert_eq!(fleet.last_collision, Some(expected));
        free.step_to(fleet.time);
        assert_eq!(fleet.sample(), free.sample());
        assert_eq!(fleet.debris[0].sample(), free.debris[0].sample());
        assert!(fleet.ships().all(|s| s.time == fleet.time));

        // At the next control boundary a third tank closes 8 m in
        // 8 ms. The ongoing contact must hand off before this impact.
        let f = &mut interrupted;
        let start = f.time;
        let target = &f.companions[0];
        f.pos = target.pos - Vec3::X * (span + 8.);
        f.vel = target.vel + Vec3::X * 1000.;
        f.attitude.basis = target.attitude.basis;
        f.displace(Vec3::ZERO);
        f.step(0.012);
        let third = f
            .collision_starts()
            .iter()
            .find(|c| c.bodies == [0, 1])
            .unwrap();
        assert!((third.time - start - 0.008).abs() < 1e-5);
        assert_eq!(f.collision_count, 2);
        assert!(third.impulse.x > 0.);
        assert!(f.encounters.coupled_steps > 0 && !f.encounters.limited);
        assert!(f.ships().all(|s| s.time == f.time));
        assert!(f.debris.iter().all(|d| d.time == f.time));
    }

    #[test]
    fn t04_spinning_tanks_share_twist_friction_without_a_sideways_kick() {
        let tank = Craft::decode("KSP7 0 Ba").unwrap();
        let (start, _) = approaching_tanks(&tank);
        let inertia = start.collider(0).props.inertia.body.apply(Vec3::Y).y;
        let initial = 0.01 * inertia;
        let run = |sign: f64, n: usize| {
            let mut f = start.clone();
            f.attitude.momentum = Vec3::X * initial;
            f.companions[0].attitude.momentum = Vec3::X * (sign * initial);
            f.time_warp_to(1., 1.);
            assert!(f.compression.is_some());
            let touch = f.time;
            for i in 1..=3 * n {
                f.step_to(touch + CONTROL_DT * (i as f64 / n as f64));
            }
            let hit = f.last_collision.unwrap();
            let a = f.angular_momentum().x;
            let b = f.companions[0].angular_momentum().x;
            assert!(f.compression.is_none() && f.collision_count == 1);
            assert!((a + b - (1. + sign) * initial).abs() < 1e-8);
            assert!(hit.impulse.y.abs() + hit.impulse.z.abs() < 1e-5);
            (a, hit.dissipated)
        };
        let (same, base) = run(1., 1);
        let (after, loss) = run(-1., 1);
        let (fine, reference) = run(-1., 128);
        assert!((same - initial).abs() < 1e-8);
        assert!(after >= 0. && after < 0.01 * initial);
        // Equal spins leave the normal work alone. Subtract that run to
        // isolate the energy taken from the two axial degrees of freedom.
        let spent = (initial * initial - after * after) / inertia;
        assert!(((loss - base) - spent).abs() < 0.001 * spent);
        assert!((after - fine).abs() < 0.001 * initial);
        assert!((loss - reference).abs() < 0.001 * loss);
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
        a.focus_ship(1).unwrap();
        assert_eq!(a.last_collision.unwrap().bodies, [1, 0]);
        assert_eq!(a.collision_starts()[0].bodies, [1, 0]);
        a.remove_ship(0).unwrap();
        assert!(a.last_collision.is_none() && a.collision_starts().is_empty());
        assert_eq!(a.collision_count, 1);
    }
}
