//! Parachute state follows a physical pack, including releases and fractures.
//! Staging arms a barometric trigger. The cord load acts at the pack site.
use super::*;
use crate::craft::Instance;

#[derive(Debug, Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
pub struct Parachute {
    pub armed: bool,
    /// Fraction of the full canopy diameter. Drag area varies with its square.
    pub opening: f64,
    pub spent: bool,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct Recovery(Vec<(usize, Parachute)>);

impl Recovery {
    pub fn new(instances: &[Instance]) -> Self {
        Self(
            instances
                .iter()
                .enumerate()
                .filter(|(_, v)| v.part.chute())
                .map(|(i, _)| (i, Parachute::default()))
                .collect(),
        )
    }

    pub fn fragment(&self, hull: &contact::Hull, mask: &Slots) -> Self {
        if self.0.is_empty() {
            return Self::default();
        }
        let mut next = Self::default();
        for (slot, old) in mask.iter().enumerate() {
            let id = hull.id(old);
            if let Some(p) = self.get(id) {
                next.0.push((slot, p));
            }
        }
        next
    }

    fn get(&self, id: usize) -> Option<Parachute> {
        self.0.iter().find_map(|&(i, p)| (i == id).then_some(p))
    }

    /// Advance only after a trial has committed. Initial opening is reefed
    /// above the deployment height. A hard opening load tears an open canopy.
    pub fn advance(
        &mut self,
        hull: &contact::Hull,
        failed: &Slots,
        arc: Arc,
        terrain: &Terrain,
        dt: f64,
    ) {
        if self.0.is_empty() || dt <= 0. || arc.body.atmosphere() == 0. {
            return;
        }
        let r = arc.local.r;
        let height = r.len() - arc.body.radius();
        let Some(layer) = atmosphere::Layer::at(arc.body, height) else {
            return;
        };
        let velocity = arc.local.v - arc.body.surface_velocity(r);
        let q = 0.5 * layer.density * velocity.dot(velocity);
        let pressure = layer.density * 287. * layer.temperature / 101325.;
        for (slot, &damage) in hull.damage.iter().enumerate() {
            let id = hull.id(slot);
            let Some((_, p)) = self.0.iter_mut().find(|(i, _)| *i == id) else {
                continue;
            };
            if !p.armed || p.spent {
                continue;
            }
            let s = hull.member(slot).0.spec();
            if damage >= 100 || failed.contains(id) || (p.opening > 0. && q > 24000.) {
                p.spent = true;
                p.opening = 0.;
                continue;
            }
            if p.opening == 0. && (pressure < s.min_pressure || q > 12000. || velocity.dot(r) >= 0.)
            {
                continue;
            }
            let above_ground = height - terrain.levels(arc.body, r.normalized(), arc.time).height;
            let target: f64 = if above_ground <= s.deploy_altitude {
                1.
            } else {
                0.12
            };
            p.opening = p.opening.max((p.opening + dt / 6.).min(target));
        }
    }

    pub fn collapse(&mut self) {
        for (_, pack) in &mut self.0 {
            if pack.opening > 0. {
                pack.opening = 0.;
                pack.spent = true;
            }
        }
    }

    pub fn sync(&self, hull: &contact::Hull, frame: &mut Airframe, row: usize) {
        if self.0.is_empty() {
            return;
        }
        for (i, &damage) in hull.damage.iter().enumerate() {
            if let Some(p) = self.get(hull.id(i)) {
                let area = if damage >= 100 {
                    0.
                } else {
                    p.opening.powi(2) * hull.member(i).0.spec().chute_area
                };
                frame.set_canopy(row, i, area);
            }
        }
    }
}

impl Flight {
    pub fn parachute(&self, slot: usize) -> Option<Parachute> {
        let v = self.display_group().instances.get(slot)?;
        if !v.part.chute() {
            return None;
        }
        self.recovery.get(self.hardware_id(slot))
    }
    pub fn chute_opening(&self, slot: usize) -> f64 {
        self.parachute(slot).map_or(0., |p| p.opening)
    }
    pub fn arms_chutes(&self, row: usize) -> bool {
        let group = self.group(row);
        group.instances.iter().enumerate().any(|(slot, v)| {
            v.part.chute()
                && group.actions.contains(&v.index)
                && self
                    .recovery
                    .get(self.ground.hulls[row].id(slot))
                    .is_some_and(|p| !p.armed && !p.spent)
        })
    }
    pub(super) fn arm_pack(&mut self, id: usize) {
        if let Some((_, p)) = self.recovery.0.iter_mut().find(|(j, _)| *j == id) {
            p.armed = true;
        }
    }
    pub(super) fn arm_chutes(&mut self, row: usize) {
        if self.recovery.0.is_empty() {
            return;
        }
        // Commands also reach packs mounted on the hardware being released.
        for i in 0..self.display_group().instances.len() {
            let v = self.display_group().instances[i];
            if v.part.chute() && self.group(row).actions.contains(&v.index) {
                self.arm_pack(self.hardware_id(i));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn drop(parts: &str, height: f64, speed: f64) -> Flight {
        let craft = Craft::decode(&format!("KSP7 0 {parts}")).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        f.set_throttle(0.);
        f.ground.release();
        f.pos = Vec3::Y * (EARTH_RADIUS + height);
        f.vel = Body::Earth.surface_velocity(f.pos) - Vec3::Y * speed;
        f
    }

    #[test]
    fn parachute_has_its_own_stage_and_only_opens_on_safe_descent() {
        for (h, speed) in [(100000., 50.), (500., -10.), (1500., 250.), (27000., 50.)] {
            let mut f = drop("RaAa", h, speed);
            assert!(!f.parachute(0).unwrap().armed);
            assert!(f.stage());
            assert!(f.parachute(0).unwrap().armed);
            f.step(0.2);
            assert_eq!(f.chute_opening(0), 0.);
        }
        let mut f = drop("RaAa", 2500., 50.);
        f.stage();
        f.step(2.);
        assert_eq!(f.chute_opening(0), 0.12);
    }

    #[test]
    fn friendship_example_deploys_and_splashes_down() {
        let design = include_str!("../examples/friendship.craft");
        let craft = Craft::decode(design).unwrap();
        assert_eq!(craft.encode().trim(), design.trim());
        assert_eq!(
            craft.part(0).unwrap().spec().label.as_ref(),
            "Single ringsail"
        );
        assert_eq!(craft.part(1).unwrap().spec().label.as_ref(), "Friendship 7");

        let run = |dt| {
            let mut flight = Flight::try_new(&craft).unwrap();
            flight.drop_offshore();
            let up = flight.up();
            flight.pos = up * (EARTH_RADIUS + 480.);
            flight.vel = flight.body.surface_velocity(flight.pos) - up * 90.;
            assert!(!flight.parachute(0).unwrap().armed);
            assert!(flight.stage());
            assert!(flight.parachute(0).unwrap().armed);

            let mut opened_at = None;
            let mut splash = None;
            while flight.time < 80. && flight.status == Status::Flying {
                let before = flight.surface_velocity().len();
                flight.step(dt);
                if flight.chute_opening(0) == 1. {
                    opened_at.get_or_insert(flight.time);
                }
                if flight.immersion().is_some() {
                    splash.get_or_insert((flight.time, before));
                }
            }
            let (splash_at, splash_speed) = splash.expect("water contact");
            let opened_at = opened_at.expect("a fully open canopy");
            assert!((6.0..6.1).contains(&opened_at) && opened_at < splash_at);
            assert!((6.5..8.5).contains(&splash_speed));
            assert_eq!(flight.status, Status::Landed);
            assert_eq!(flight.guidance(), "Afloat");
            assert!(flight.parachute(0).unwrap().spent);
            assert!(flight.has_control() && flight.heat_damage() == 0.);
            assert_eq!(flight.display_group().instances.len(), 2);
            assert!(flight.ground.loss.iter().all(|&loss| loss == 0.));
            eprintln!(
                "{:.0} Hz: ringsail open at {opened_at:.3} s, water contact at {splash_at:.3} s and {splash_speed:.3} m/s, afloat at {:.3} s",
                1. / dt,
                flight.time,
            );
            (splash_at, splash_speed)
        };
        let (time, speed) = run(CONTROL_DT);
        let (half_time, half_speed) = run(CONTROL_DT * 0.5);
        assert!((time - half_time).abs() < 0.2 && (speed - half_speed).abs() < 0.1);
    }

    #[test]
    fn opening_slows_the_capsule_and_transmits_drag_at_the_canopy_mount() {
        for parts in ["RaAa", "Aa 0,90,0,2,0,0,Ua"] {
            let mut f = drop(parts, 480., 90.);
            assert!(f.stage());
            let mut half_steps = f.clone();
            for _ in 0..480 {
                half_steps.step(CONTROL_DT * 0.5);
            }
            f.step(2.);
            let slot = usize::from(parts.starts_with('A'));
            assert!((f.chute_opening(slot) - 1. / 3.).abs() < 1e-8);
            f.step_to(4.);
            assert!((f.vertical_speed() - half_steps.vertical_speed()).abs() < 0.3);
            f.step_to(9.);
            let drag = f.aerodynamic_loads().nth(slot).unwrap().drag.len();
            assert_eq!(f.chute_opening(slot), 1.);
            assert!(
                (4.5..7.).contains(&-f.vertical_speed()),
                "{parts}: {} {drag}",
                f.vertical_speed()
            );
            assert!(drag > 3000.);
            f.step_to(110.);
            assert_eq!(
                f.status,
                Status::Landed,
                "{parts}: {:?} {} {}",
                f.status,
                f.vertical_speed(),
                f.time
            );
            // One central pack and two side packs have the same deployed
            // area, but the second pack adds weight to the descent.
            let area = if slot == 0 {
                Part::Parachute.spec().chute_area
            } else {
                2. * Part::SideChute.spec().chute_area
            };
            let terminal = (2. * f.mass() * EARTH_G / (1.225 * area)).sqrt();
            assert!(
                f.touchdown_speed < 7. && (f.touchdown_speed - terminal).abs() < 0.2,
                "{parts} touched down at {} m/s, expected {terminal}",
                f.touchdown_speed
            );
            assert!(f.parachute(slot).unwrap().spent);
            assert_eq!(f.chute_opening(slot), 0.);
        }
    }
}
