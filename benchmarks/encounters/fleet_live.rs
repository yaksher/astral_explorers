//! Paced physics and mailbox timing for the four FLEET scenes.
//! Use the adjacent fleet-live.patch in a disposable checkout.

use super::{FIRST_CONTACT, FRAMES, SEPARATE, Scene, check_frame, fleet};
use crate::{
    epoch::Epoch,
    pilot::{Command, Run},
    recording::Session,
};
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

#[path = "../../src/physics_worker.rs"]
mod physics_worker;
use physics_worker::{Simulation, Visible, Worker};

const DISTANT: usize = 1000;
const SHIPS: usize = DISTANT + 11;
const TIMEOUT: Duration = Duration::from_secs(5);

struct Sample {
    frame: usize,
    time: f64,
    ships: usize,
    debris: usize,
    starts: usize,
    hits: u64,
    limited: bool,
    work: Duration,
    cpu: Duration,
    rebased: bool,
    start_lag: Duration,
    finish_lag: Duration,
    deadline_lag: Duration,
}

struct Probe {
    session: Session,
    scene: Scene,
    frames: usize,
    frame: usize,
    epoch: Option<Instant>,
    started: Option<(Instant, u64)>,
    samples: mpsc::Sender<Sample>,
}

impl Simulation for Probe {
    type Command = ();
    type View = Run;

    fn command(&mut self, (): ()) {
        assert!(self.epoch.replace(Instant::now()).is_none());
    }

    fn running(&self) -> bool {
        self.epoch.is_some() && self.frame < self.frames && self.session.run().running()
    }

    fn tick(&mut self) -> bool {
        let cpu = crate::thread_clock::thread_ns();
        let start = Instant::now();
        self.started = Some((start, cpu));
        self.frame += 1;
        if self.scene == Scene::Launch && self.frame == SEPARATE {
            let f = &self.session.run().sim;
            assert!(f.has_control() && f.stages().len() > 1 && f.debris().is_empty());
            self.session.command(Command::Stage);
            assert_eq!(self.session.run().sim.debris().len(), 1);
        }
        let stop = self.session.tick();
        self.session.account_step(start.elapsed());
        stop
    }

    fn publish(&self, into: &mut Run) {
        into.clone_from(self.session.run());
    }

    fn published(&mut self, epoch: Instant) {
        // Called immediately after the worker exchanges the new view.
        let finish = Instant::now();
        let Some((start, cpu)) = self.started.take() else {
            // The start command publishes once before the first tick.
            self.epoch = Some(epoch);
            return;
        };
        // Keep deadlines on the original cadence, even if Worker rebases.
        let origin = self.epoch.unwrap();
        let cpu = Duration::from_nanos(crate::thread_clock::thread_ns() - cpu);
        let frame = self.frame as u64;
        let due = origin + Epoch::tick_offset(frame, 60).unwrap();
        let next = origin + Epoch::tick_offset(frame + 1, 60).unwrap();
        let f = &self.session.run().sim;
        self.samples
            .send(Sample {
                frame: self.frame,
                time: f.time,
                ships: f.companions.len() + 1,
                debris: f.debris().len(),
                starts: f.collision_starts().len(),
                hits: f.collision_count,
                limited: f.encounters.limited,
                cpu,
                work: finish.duration_since(start),
                rebased: epoch != origin,
                start_lag: start.saturating_duration_since(due),
                finish_lag: finish.saturating_duration_since(due),
                deadline_lag: finish.saturating_duration_since(next),
            })
            .unwrap();
    }
}

fn live_scene(scene: Scene, frames: usize) -> Vec<Sample> {
    let initial = Run::new(fleet(DISTANT, scene, [500, 50]));
    let mut front = Visible::new(initial.clone());
    let (send, receive) = mpsc::channel();
    let mut worker = Worker::<Probe>::start(
        &front,
        Probe {
            session: Session::unrecorded(initial),
            scene,
            frames,
            frame: 0,
            epoch: None,
            started: None,
            samples: send,
        },
    );
    worker.send(());
    let mut samples = Vec::with_capacity(frames);
    let mut hits = 0;
    for frame in 1..=frames {
        let sample = receive.recv_timeout(TIMEOUT).unwrap();
        assert_eq!(sample.frame, frame);
        let until = Instant::now() + TIMEOUT;
        while front.timing.steps < frame as u64 {
            if !worker.refresh(&mut front) {
                assert!(Instant::now() < until, "{scene:?} did not publish {frame}");
                thread::yield_now();
            }
        }
        if front.timing.steps == frame as u64 {
            assert_eq!(front.sim.time, sample.time);
            assert_eq!(front.sim.collision_count, sample.hits);
        }

        let separated = scene == Scene::Launch && frame >= SEPARATE;
        assert_eq!(sample.ships, SHIPS);
        assert_eq!(sample.debris, usize::from(separated));
        assert!((sample.time - frame as f64 / 60.).abs() < 1e-10);
        assert!(!sample.limited);
        hits += sample.starts as u64;
        assert_eq!(sample.hits, hits);
        match scene {
            Scene::Transfer | Scene::Low => assert_eq!(hits, 0),
            Scene::Approach => assert_eq!(hits, u64::from(frame >= FIRST_CONTACT)),
            Scene::Launch if !separated => assert_eq!(hits, 0),
            Scene::Launch => {}
        }
        samples.push(sample);
    }
    assert_eq!(front.timing.steps, frames as u64);
    let f = &front.sim;
    check_frame(f, DISTANT, scene == Scene::Launch);
    match scene {
        Scene::Launch => {
            assert!(f.altitude() > 10.);
            assert_eq!(f.last_collision.unwrap().bodies, [0, SHIPS]);
        }
        Scene::Approach => {
            assert_eq!(f.last_collision.unwrap().bodies, [0, 1]);
            assert!(!f.compression_active());
        }
        _ => {}
    }
    drop(worker);
    assert!(matches!(
        receive.recv_timeout(TIMEOUT),
        Err(mpsc::RecvTimeoutError::Disconnected)
    ));
    samples
}

#[test]
#[ignore]
fn fleet_worker_live() {
    measure(&[
        (Scene::Transfer, FRAMES),
        (Scene::Launch, FRAMES),
        (Scene::Low, FRAMES),
        (Scene::Approach, FIRST_CONTACT + FRAMES - 1),
    ]);
}

#[test]
#[ignore]
fn fleet_worker_staging() {
    measure(&[(Scene::Launch, 360)]);
}

fn measure(scenes: &[(Scene, usize)]) {
    println!(
        "scene,frame,ships,debris,starts,hits,cpu_us,work_us,start_lag_us,finish_lag_us,deadline_lag_us,rebased"
    );
    let us = |time: Duration| 1e6 * time.as_secs_f64();
    for &(scene, frames) in scenes {
        for sample in live_scene(scene, frames) {
            println!(
                "{scene:?},{},{},{},{},{},{:.3},{:.3},{:.3},{:.3},{:.3},{}",
                sample.frame,
                sample.ships,
                sample.debris,
                sample.starts,
                sample.hits,
                us(sample.cpu),
                us(sample.work),
                us(sample.start_lag),
                us(sample.finish_lag),
                us(sample.deadline_lag),
                u8::from(sample.rebased),
            );
        }
    }
}
