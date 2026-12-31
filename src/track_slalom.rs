//! The outer strip is ordinary concrete. Markers are paint, not new contacts.
//! Judge only complete 60 Hz steps on the driving worker, never display frames.
use astral_explorers::flight::{
    Vec3,
    mechanism::RunningGear,
    road::{MountState, Pedal, Pose, TICK, Telemetry},
};

pub(crate) const LANE: f64 = 12.3;
pub(crate) const GATES: [Vec3; 4] = [
    Vec3::new(8., 0., LANE + 1.45),
    Vec3::new(18., 0., LANE - 1.45),
    Vec3::new(28., 0., LANE + 1.45),
    Vec3::new(38., 0., LANE - 1.45),
];
pub(crate) const POST_HEIGHT: f64 = 1.45;
pub(crate) const OPENING: f64 = 1.6; // half width between the inner edges
pub(crate) const STOP: Vec3 = Vec3::new(48., 0., LANE);
pub(crate) const BOX_X: f64 = 3.;
pub(crate) const BOX_Z: f64 = 2.1;
pub(super) const HOLD: u64 = 60;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Phase {
    #[default]
    Ready,
    Driving,
    Missed,
    WrongWay,
    Invalid,
    Finished,
    Practice,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Run {
    pub(super) phase: Phase,
    pub(super) next: usize,
    pub(super) ticks: u64,
    pub(super) splits: [u64; GATES.len()],
    pub(super) held: u64,
}

// Project the installed running gear's footprint into the deck axes. Even a
// diagonal approach must fit between the uprights when the chassis centre crosses.
fn extent(forward: f64, side: f64) -> f64 {
    forward.abs() * (RunningGear::HALF_BASE + RunningGear::RADIUS)
        + side.abs() * (RunningGear::HALF_TRACK + 0.5 * RunningGear::WIDTH)
}

pub(super) fn parked(pose: Pose) -> bool {
    let delta = pose.center - STOP;
    let side = pose.ahead.cross(pose.up);
    delta.x.abs() + extent(pose.ahead.x, side.x) <= BOX_X
        && delta.z.abs() + extent(pose.ahead.z, side.z) <= BOX_Z
}

impl Run {
    // Passed gates disappear from the chase camera. An untimed reload
    // keeps every marker visible without singling out a new target.
    pub(crate) fn marker(self, index: usize) -> Option<bool> {
        if self.phase == Phase::Practice {
            Some(false)
        } else {
            (index >= self.next).then_some(index == self.next)
        }
    }

    pub(super) fn step(&mut self, before: Pose, data: &Telemetry, pedal: Pedal) {
        let after = data.frame;
        let motion = after.center - before.center;
        match self.phase {
            Phase::Ready => {
                // Include unintended rolling or shuffling under steering, but
                // ignore the initial suspension settling on stationary tires.
                if !matches!(pedal, Pedal::Forward | Pedal::Reverse | Pedal::Crawl)
                    && after.center.x.abs() < 0.01
                    && (after.center.z - LANE).abs() < 0.01
                {
                    return;
                }
                self.phase = Phase::Driving;
            }
            Phase::Driving => {}
            _ => return,
        }
        self.ticks += 1;
        // The drive's unloaded wheel speed is 8 m/s. Reject discontinuities
        // well beyond it, even if the destination is a perfect gate or stop.
        if motion.len() > 20. * TICK
            || after.up.y < 0.7
            || data.wheels.iter().any(|w| w.mount == MountState::Detached)
        {
            self.phase = Phase::Invalid;
            return;
        }
        if GATES
            .iter()
            .any(|gate| before.center.x >= gate.x && after.center.x < gate.x)
        {
            self.phase = Phase::WrongWay;
            return;
        }
        if let Some(gate) = GATES.get(self.next) {
            if before.center.x < gate.x && after.center.x >= gate.x {
                let t = (gate.x - before.center.x) / motion.x;
                let at_gate = before.center + motion * t;
                let heading = (before.ahead + (after.ahead - before.ahead) * t).normalized();
                let side = heading.cross((before.up + (after.up - before.up) * t).normalized());
                if heading.x <= 0. || heading.dot(motion) <= 0. {
                    self.phase = Phase::WrongWay;
                } else if !(0.0..=POST_HEIGHT).contains(&at_gate.y)
                    || (at_gate.z - gate.z).abs() + extent(heading.z, side.z) > OPENING
                {
                    self.phase = Phase::Missed;
                } else {
                    self.splits[self.next] = self.ticks;
                    self.next += 1;
                }
            }
            return;
        }
        // Signed forward speed alone would count a sideways skid as a stop.
        if pedal == Pedal::Brake
            && parked(after)
            && motion.len() <= 0.1 * TICK
            && data.speed.abs() <= 0.1
            && (after.ahead - before.ahead).len() <= 0.1 * TICK
            && data.wheels.iter().all(|w| w.support > 1.)
        {
            self.held += 1;
            if self.held == HOLD {
                self.phase = Phase::Finished;
            }
        } else {
            self.held = 0;
        }
    }
}

/// Offscreen capture fixture. Steer with ordinary key demands and the live pose,
/// independent of the gate judge. No path corrections or direct state writes.
pub(super) fn demonstration(time: f64) -> Result<super::Trial, &'static str> {
    use super::{Input, Lane, Simulation, Trial};
    if time > 120. {
        return Err("Expected up to two minutes of driving");
    }
    let mut trial = Trial::new(Lane::Slalom, 1);
    for tick in 0..(time / TICK).round() as usize {
        if tick % 4 == 0 {
            let d = trial.world.view();
            let p = d.frame.center;
            let x = p.x + 2.;
            let dy = if x <= 8. {
                x / 8.
            } else if x >= 38. {
                ((x - 48.) / 10.).min(0.)
            } else {
                ((x - 8.) * std::f64::consts::PI / 10.).cos()
            };
            let error = Vec3::new(2., 0., LANE + dy * 1.45 - p.z).dot(d.frame.ahead.cross(Vec3::Y));
            let steering = if error.abs() < 0.13 {
                0
            } else if error > 0. {
                -1
            } else {
                1
            };
            let pedal = if p.x > 46.8 {
                Pedal::Brake
            } else if d.speed < 3.2 {
                Pedal::Forward
            } else {
                Pedal::Coast
            };
            trial.route(Input { pedal, steering }, None, trial.world.revisions());
        }
        if trial.tick() {
            return Err("Unresolved rover contact");
        }
    }
    Ok(trial)
}

#[cfg(test)]
mod tests {
    use super::super::{Lane, Trial, captured_trial};
    use super::*;

    #[test]
    fn drive_the_slalom_and_deliberately_miss() {
        let trial = demonstration(20.).unwrap();
        let result = trial.slalom.unwrap();
        eprintln!("Slalom {result:?} at {:?}", trial.world.view().frame);
        assert_eq!(result.phase, Phase::Finished);
        assert_eq!(result.held, HOLD);
        assert!(parked(trial.world.view().frame));
        assert!(result.splits[0] > 0 && result.splits.windows(2).all(|s| s[0] < s[1]));
        assert!(result.splits[3] + HOLD < result.ticks);
        let miss = captured_trial(3., Lane::Slalom).unwrap().slalom.unwrap();
        eprintln!("Straight {miss:?}");
        assert_eq!(miss.phase, Phase::Missed);
        assert_eq!(miss.next, 0);
    }

    #[test]
    fn swept_aperture_heading_direction_and_discontinuity() {
        let v = Trial::new(Lane::Slalom, 1).world.view();
        let gate = GATES[0];
        let sample = |start: Vec3, end: Vec3, ahead: Vec3| {
            let mut data = v;
            data.frame.center = end + Vec3::Y * RunningGear::RIDE_HEIGHT;
            data.frame.ahead = ahead;
            let mut run = Run::default();
            run.step(
                Pose {
                    center: start + Vec3::Y * RunningGear::RIDE_HEIGHT,
                    ..data.frame
                },
                &data,
                Pedal::Forward,
            );
            run
        };
        // The endpoints straddle the aperture limit. Test the interpolated
        // crossing in both directions, including arrival exactly on a plane.
        let edge = gate + Vec3::Z * (OPENING - extent(0., 1.));
        let from = edge - Vec3::X * 0.02 - Vec3::Z * 0.04;
        let to = edge + Vec3::X * 0.08 + Vec3::Z * 0.04;
        assert_eq!(sample(from, to, Vec3::X).next, 1);
        assert_eq!(
            sample(from + Vec3::Z * 0.08, to - Vec3::Z * 0.08, Vec3::X).phase,
            Phase::Missed
        );
        assert_eq!(sample(gate - Vec3::X * 0.1, gate, Vec3::X).next, 1);
        assert_eq!(sample(gate, gate + Vec3::X * 0.1, Vec3::X).next, 0);
        assert_eq!(sample(to, from, Vec3::X).phase, Phase::WrongWay);
        assert_eq!(sample(from, to, Vec3::X * -1.).phase, Phase::WrongWay);
        assert_eq!(
            sample(from, to, Vec3::new(0.6, 0., -0.8)).phase,
            Phase::WrongWay
        );
        assert_eq!(
            sample(from, to, Vec3::new(0.6, 0., 0.8)).phase,
            Phase::Missed
        );
        assert_eq!(sample(from, GATES[2], Vec3::X).phase, Phase::Invalid);
        assert_eq!(
            sample(from + Vec3::Y, to + Vec3::Y, Vec3::X).phase,
            Phase::Missed
        );
        assert_eq!(sample(GATES[1] - Vec3::X * 0.1, GATES[1], Vec3::X).next, 0);
    }

    #[test]
    fn brake_must_hold_with_the_whole_rover_still_inside_the_box() {
        let mut data = Trial::new(Lane::Slalom, 1).world.view();
        data.frame.center = STOP + Vec3::Y * RunningGear::RIDE_HEIGHT;
        for tire in &mut data.wheels {
            tire.support = 260.;
        }
        let mut run = Run {
            phase: Phase::Driving,
            next: GATES.len(),
            ..Default::default()
        };
        let parked = data.frame;
        for _ in 1..HOLD {
            run.step(parked, &data, Pedal::Brake);
        }
        assert_eq!(run.held, HOLD - 1);
        run.step(parked, &data, Pedal::Coast);
        assert_eq!(run.held, 0);
        run.step(
            Pose {
                center: parked.center - Vec3::Z * 0.01,
                ..parked
            },
            &data,
            Pedal::Brake,
        );
        assert_eq!(run.held, 0);
        data.frame.center.x += BOX_X - 0.4;
        run.step(data.frame, &data, Pedal::Brake);
        assert_eq!(run.held, 0);
        data.frame = parked;
        data.wheels[2].support = 0.;
        run.step(parked, &data, Pedal::Brake);
        assert_eq!(run.held, 0);
        data.wheels[2].support = 260.;
        for _ in 0..HOLD {
            run.step(parked, &data, Pedal::Brake);
        }
        assert_eq!(run.phase, Phase::Finished);
        let final_time = run.ticks;
        run.step(parked, &data, Pedal::Forward);
        assert_eq!(run.ticks, final_time);
    }

    #[test]
    fn track_menu_and_restart_work_by_key_and_pointer_at_both_scales() {
        use super::super::Track;
        use crate::{
            draw::Canvas,
            platform::{Frame, measure, test_input},
            ui_scale::UiScale,
        };
        for scale in [UiScale::MIN, UiScale::MAX] {
            let mut t = Track::default();
            let mut f = Frame::default();
            let mut i = test_input();
            i.width = 1024.;
            i.height = 640.;
            let render = |t: &mut Track, f: &mut Frame, input: &crate::platform::Input| {
                f.vertices.clear();
                let mut c = Canvas::scaled(f, input, scale);
                assert!(!t.draw(&mut c));
                let labels = &c.f.texts[..c.text_count];
                for (j, a) in labels.iter().enumerate() {
                    let right = a.x + measure(&a.text, a.size, a.font);
                    assert!(
                        a.x >= 0.
                            && right <= input.width
                            && a.y >= 0.
                            && a.y + a.size <= input.height,
                        "clipped {}",
                        a.text
                    );
                    for b in &labels[j + 1..] {
                        if b.y + b.size <= a.y || b.y >= a.y + a.size {
                            continue;
                        }
                        assert!(
                            b.x >= right || b.x + measure(&b.text, b.size, b.font) <= a.x,
                            "overlap {:?} with {:?}",
                            a.text,
                            b.text
                        );
                    }
                }
                c.f.active_labels = c.text_count;
            };
            let click = |i: &mut crate::platform::Input, f: &Frame, title: &str| {
                let item = f.texts[..f.active_labels]
                    .iter()
                    .find(|a| a.text == title)
                    .unwrap();
                i.mx = item.x + measure(&item.text, item.size, item.font) * 0.5;
                i.my = item.y + item.size * 0.5;
                i.pressed = true;
            };
            i.hits[27] = 1;
            render(&mut t, &mut f, &i);
            i.hits.fill(0);
            if scale == UiScale::MIN {
                click(&mut i, &f, "G   Slalom + precision stop");
            } else {
                i.hits[b'G' as usize] = 1;
            }
            render(&mut t, &mut f, &i);
            assert_eq!(t.lane, Lane::Slalom);
            assert!(!t.menu);
            i.hits.fill(0);
            i.pressed = false;
            render(&mut t, &mut f, &i);
            assert_eq!(f.model.draws.len(), 14);
            click(&mut i, &f, "C   Crawl");
            render(&mut t, &mut f, &i);
            assert_eq!(t.sent.pedal, Pedal::Crawl);
            click(&mut i, &f, "D   Right");
            i.down = true;
            render(&mut t, &mut f, &i);
            assert_eq!(t.sent.steering, -1);
            assert_eq!(t.sent.pedal, Pedal::Crawl);
            i.down = false;
            i.pressed = false;
            if scale == UiScale::MAX {
                click(&mut i, &f, "Restart   R");
            } else {
                i.hits[b'R' as usize] = 1;
            }
            render(&mut t, &mut f, &i);
            assert_eq!(t.world, 3);
            assert!(!t.crawl);
            assert_eq!(t.view.slalom, Some(Run::default()));
            assert_eq!(t.view.data.frame.center.z, LANE);
            i.hits.fill(0);
            i.pressed = false;
            i.hits[27] = 1;
            render(&mut t, &mut f, &i);
            i.hits.fill(0);
            click(&mut i, &f, "Step course");
            render(&mut t, &mut f, &i);
            i.pressed = false;
            render(&mut t, &mut f, &i);
            assert_eq!(t.lane, Lane::Steps);
            assert!(t.view.slalom.is_none());
            assert_eq!(f.model.draws.len(), 9);
        }
    }
}
