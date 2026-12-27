//! A driven contact has a finite source of angular impulse. The
//! actuator can brake passively or slow all linked feet, including
//! friction and simultaneous support by the ground.
use super::*;

struct Motor {
    id: usize,
    scale: f64,
    inv_rate: f64,
    group: usize,
}

struct Site {
    row: usize,
    motor: usize,
    slot: usize,
    // Contribution to v_b - v_a before reducing speed.
    drive: Vec3,
}

#[derive(Default)]
pub(super) struct Motors {
    axes: Vec<Motor>,
    sites: Vec<Site>,
    before: Vec<(usize, Motion)>,
}

impl Motors {
    pub(super) fn clear(&mut self) {
        self.axes.clear();
        self.sites.clear();
    }

    pub(super) fn active(&self) -> bool {
        !self.sites.is_empty()
    }

    pub(super) fn bind(&mut self, row: usize, id: usize, slot: usize, drive: Vec3) {
        if drive == Vec3::ZERO {
            return;
        }
        let motor = self
            .axes
            .iter()
            .position(|a| a.id == id)
            .unwrap_or_else(|| {
                self.axes.push(Motor {
                    id,
                    scale: 1.,
                    inv_rate: 0.,
                    group: self.axes.len(),
                });
                self.axes.len() - 1
            });
        if let Some(prev) = self.sites.last()
            && prev.row == row
        {
            let a = self.axes[prev.motor].group;
            let b = self.axes[motor].group;
            if a != b {
                for axis in &mut self.axes {
                    if axis.group == b {
                        axis.group = a;
                    }
                }
            }
        }
        self.sites.push(Site {
            row,
            motor,
            slot,
            drive,
        });
    }

    pub(super) fn save(&mut self, motion: &[Motion], frames: &[manifold::Frame]) {
        // Neither free pairs nor distant bodies need a backup.
        self.before.clear();
        for motor in &mut self.axes {
            motor.inv_rate = frames[motor.id].gear.pose().rate.abs().recip();
        }
        for (i, f) in frames.iter().enumerate() {
            if f.involved {
                self.before.push((i, motion[i]));
            }
        }
        self.sites
            .sort_unstable_by_key(|s| (s.motor, s.slot, s.row));
    }

    // A pair of driven links in the same contact must share a
    // speed reduction. Solving them one after the other lets whichever
    // link was visited last use almost all of the relative motion.
    fn rate(&mut self, group: usize, scale: f64) {
        for motor in &mut self.axes {
            if motor.group == group {
                motor.scale = scale;
            }
        }
    }

    fn demand(&self, group: usize, rows: &[Constraint]) -> f64 {
        // All feet on one ring share the same torque allowance.
        // Divide by the commanded angular speed to get angular impulse.
        let mut peak = 0_f64;
        for ring in self
            .sites
            .chunk_by(|a, b| (a.motor, a.slot) == (b.motor, b.slot))
        {
            let motor = &self.axes[ring[0].motor];
            if motor.group == group {
                let load: f64 = ring
                    .iter()
                    .map(|s| -s.drive.dot(rows[s.row].impulse()))
                    .sum();
                peak = peak.max(load * motor.inv_rate);
            }
        }
        peak
    }

    fn following(&self, group: usize, rows: &[Constraint]) -> f64 {
        // At first touch match an opening support without doing work.
        // The brake can still react to an incoming impact.
        let mut rate = 1_f64;
        for site in &self.sites {
            if self.axes[site.motor].group != group {
                continue;
            }
            let row = &rows[site.row];
            let n = row.hit.normal;
            let approach = -row.drive.dot(n);
            if approach > 0. {
                rate = rate.min(
                    (((row.before - row.drive).dot(n) - row.rebound.min(0.)) / approach).max(0.),
                );
            }
        }
        rate
    }
}

impl Workspace {
    fn retry_drives(&mut self, iterations: usize) {
        for &(id, state) in &self.motors.before {
            self.motion[id] = state;
        }
        for row in &mut self.contacts {
            row.drive = Vec3::ZERO;
            row.push = 0.;
            row.slide = Vec3::ZERO;
        }
        for s in &self.motors.sites {
            let row = &mut self.contacts[s.row];
            row.drive = row.drive + s.drive * self.motors.axes[s.motor].scale;
        }
        for row in &mut self.contacts {
            row.incident(&self.motion, HARDWARE);
        }
        velocities(
            &mut self.contacts,
            &mut self.motion,
            iterations,
            &mut self.accounts,
        );
    }

    pub(super) fn limit_drives(&mut self, world: &mut Flight, dt: f64, iterations: usize) {
        velocities(
            &mut self.contacts,
            &mut self.motion,
            iterations,
            &mut self.accounts,
        );
        let cap = gear::TORQUE * dt;
        for i in 0..self.motors.axes.len() {
            if self.motors.axes[i].group != i {
                continue;
            }
            let demand = self.motors.demand(i, &self.contacts);
            if demand <= cap {
                continue;
            }
            let rate = self.motors.following(i, &self.contacts);
            if cap == 0. {
                self.motors.rate(i, rate);
                self.retry_drives(iterations);
            } else {
                gear::limit(demand, cap, (rate < 1.).then_some(rate), |scale| {
                    self.motors.rate(i, scale);
                    self.retry_drives(iterations);
                    ((), self.motors.demand(i, &self.contacts) - cap)
                });
            }
        }
        // Two drives can load one another. If a later reduction
        // invalidates an earlier one, brake the overloaded drives and
        // repeat. Every retry parks at least one motor.
        loop {
            let mut stop = false;
            for i in 0..self.motors.axes.len() {
                let axis = &self.motors.axes[i];
                if axis.group == i
                    && axis.scale > 0.
                    && self.motors.demand(i, &self.contacts) > cap * 1.000001 + 1e-8
                {
                    self.motors.rate(i, 0.);
                    stop = true;
                }
            }
            if !stop {
                break;
            }
            self.retry_drives(iterations);
        }
        Account::settle(&mut self.contacts, &self.motion, &mut self.accounts);
        for axis in &self.motors.axes {
            if axis.scale < 1. {
                if let Some(ship) = world.ship_mut(axis.id) {
                    ship.gear_groups
                        .map(&mut ship.gear, |s| s.reduced(axis.scale));
                } else {
                    world.piece_mut(axis.id).limit_gear(axis.scale);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pushing(opposed: bool) -> (Flight, Vec3) {
        let pilot = Craft::decode("KSP7 0 AaBaBaBaBaCaBaBaBaBa").unwrap();
        let mut tank = Craft::decode("KSP7 0 Fa").unwrap();
        // Keep the reaction mass near 15 t for the driven contact.
        let mut fill = tank.config(0).unwrap();
        fill.fuel = 80;
        fill.oxidizer = 80;
        tank.set_config(0, fill).unwrap();
        let mut f = Flight::try_new(&pilot).unwrap();
        f.gear = Gear::Stowed.reverse().after(0.85);
        let mut other = if opposed {
            f.clone()
        } else {
            Flight::try_new(&tank).unwrap()
        };
        f.orbit_test();
        f.set_sas(false);
        let basis = f.attitude.basis;
        let active = f.gear;
        if opposed {
            other.gear = active;
        }
        let mut target = Debris::unfired(&other, basis);
        let radial = basis.world((Vec3::X + Vec3::Z).normalized());
        let v = f.collider(0);
        let sole = v.hull.solids().iter().position(|p| p.leg()).unwrap();
        let shoe = v.test_piece(sole).piece;
        let arm = shoe.bounds().0;
        let width = shoe.support(radial).dot(radial);
        // Leave 1 mm of free travel before the first contact.
        let center = if opposed {
            Vec3::ZERO
        } else {
            basis.nose * arm.dot(basis.nose)
        };
        let span = if opposed {
            width
        } else {
            target
                .collider()
                .test_piece(0)
                .piece
                .support(radial * -1.)
                .dot(radial * -1.)
        };
        target.pos = f.pos + center + radial * (width + span + 0.001);
        target.vel = f.vel;
        f.debris.push(target);
        (f, radial)
    }

    #[test]
    fn t05_powered_foot_pushes_without_an_impact_or_a_clock_stall() {
        let (initial, radial) = pushing(false);
        let mut f = initial.clone();
        let start = CONTROL_DT / 16.;
        f.step_to(start);
        let mut free = initial.clone();
        assert!(free.unopposed(start, None).is_none());
        let mut momentum = Vec3::ZERO;
        let mut energy = 0.;
        for id in 0..2 {
            let a = f.collider(id);
            let change = a.vel - free.collider(id).vel;
            momentum = momentum + change * a.props.mass;
            energy += 0.5 * a.props.mass * change.dot(change);
        }
        assert!(momentum.len() < 1e-4);
        assert!(energy > 0.1 && energy < gear::TORQUE * 1.625 * start);
        assert!(f.gear.under_load());
        let run = |mut f: Flight, rate: u32| {
            let mut trials = 0;
            for i in 1..=rate.div_ceil(5) {
                let end = (f64::from(i) / f64::from(rate)).min(0.2);
                f.step_to(end);
                assert_eq!(f.time, end);
                assert!(!f.encounters.limited);
                trials += f.encounters.trials;
            }
            assert_eq!((f.debris.len(), f.collision_count), (1, 0));
            let speed = (f.debris[0].vel - f.vel).dot(radial);
            eprintln!("{rate} Hz, {speed:.7} m/s, {trials} trials");
            speed
        };
        let fine = run(initial.clone(), 3840);
        for rate in [24, 30, 50, 60, 90, 120, 144, 240, 360, 480, 960, 1920] {
            let speed = run(initial.clone(), rate);
            assert!(
                speed > 1. && (speed - fine).abs() < 0.01 * fine,
                "{rate} Hz gave {speed} m/s, reference {fine} m/s"
            );
        }
    }

    #[test]
    fn t05_free_stroke_near_another_frame_keeps_the_material_step() {
        let (mut f, radial) = pushing(false);
        f.debris[0].pos = f.debris[0].pos + radial * 0.05;
        f.step_to(CONTROL_DT);
        assert!(f.gear.moving() && !f.gear.under_load());
        assert_eq!(f.time, CONTROL_DT);
        assert!(!f.encounters.limited);
        assert!((1..=16).contains(&f.encounters.trials));
    }

    #[test]
    fn t05_opposing_motors_share_the_push_and_can_reverse_under_load() {
        let (mut f, radial) = pushing(true);
        f.step_to(0.05);
        let start = f.gear.fraction();
        assert!(f.gear.under_load() && f.debris[0].gear().under_load());
        assert!((start - f.debris[0].gear().fraction()).abs() < 1e-6);
        assert!((f.debris[0].vel - f.vel).dot(radial) > 0.25);
        f.toggle_gear();
        f.step_to(0.15);
        assert_eq!(f.time, 0.15);
        assert!(f.gear.fraction() < start && f.debris[0].gear().fraction() > start);
        assert_eq!((f.debris.len(), f.collision_count), (1, 0));
    }
}
