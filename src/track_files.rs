//! The editor owns the checkpoint directory and the active worker.
//! The only communication with a file job is its own one-shot mailbox.
use super::{Command, Display, Input, Lane, Track, TrackCamera, Trial, Visible, Worker, save};
pub(super) use crate::checkpoint_jobs::Notice;
use std::{
    io,
    sync::mpsc::{self, SyncSender},
};
pub(super) type Files = crate::checkpoint_jobs::Files<Change>;
pub(super) type Reply = SyncSender<io::Result<Vec<u8>>>;

pub(super) enum Change {
    Saved(u64),
    Replace {
        generation: u64,
        worker: Worker<Trial>,
        view: Visible<Display>,
        lane: Lane,
        camera: TrackCamera,
    },
}

impl Track {
    pub(super) fn save_run(&mut self) {
        if !self.menu || self.view.blocked || self.files.notice.busy() {
            return;
        }
        let (reply, record) = mpsc::sync_channel(1);
        self.worker.send(Command::Checkpoint(self.camera, reply));
        self.files.start(Notice::Saving, move |dir, _| {
            let bytes = record
                .recv()
                .map_err(|_| io::Error::other("track retired"))??;
            save::publish(dir, &bytes).map(Change::Saved)
        });
    }

    pub(super) fn load_run(&mut self) {
        if !self.menu || self.files.notice.busy() {
            return;
        }
        let session = self.world + 1;
        self.files.start(Notice::Loading, move |dir, request| {
            let (generation, run) = save::load(dir, session)?;
            if !request.active() {
                return Err(io::ErrorKind::Interrupted.into());
            }
            // Start in private so a failed thread creation cannot retire
            // the live run. The new worker parks until the player resumes.
            let view = Visible::new(run.trial.display());
            let worker = Worker::<Trial>::try_start(&view, run.trial)?;
            Ok(Change::Replace {
                generation,
                worker,
                view,
                lane: run.lane,
                camera: run.camera,
            })
        });
    }

    pub(super) fn poll_files(&mut self) {
        let Some(result) = self.files.poll() else {
            return;
        };
        match result {
            Ok(Change::Saved(n)) => self.files.notice = Notice::Saved(n),
            Ok(Change::Replace {
                generation,
                worker,
                view,
                lane,
                camera,
            }) => {
                self.worker = worker;
                self.view = view;
                self.world += 1;
                self.lane = lane;
                self.camera = camera;
                self.sent = Input::default();
                self.crawl = false;
                self.files.notice = Notice::Loaded(generation);
            }
            Err(error) => self.files.fail(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Pedal, Target};
    use super::*;
    use crate::{
        draw::Canvas,
        platform::{self, Frame, test_input},
    };
    use astral_explorers::checkpoint::CheckpointStore;
    use std::{
        fs,
        path::Path,
        thread,
        time::{Duration, Instant},
    };

    fn with_store(name: &str, test: impl FnOnce(&Path)) {
        let dir = std::env::temp_dir().join(format!(
            "astral-explorers-track-{name}-{}",
            std::process::id()
        ));
        fs::create_dir(&dir).unwrap();
        test(&dir);
        fs::remove_dir_all(dir).unwrap();
    }

    fn wait(t: &mut Track, done: impl Fn(&Track) -> bool) {
        let start = Instant::now();
        loop {
            t.poll_files();
            t.worker.refresh(&mut t.view);
            if done(t) {
                return;
            }
            assert!(
                start.elapsed() < Duration::from_secs(4),
                "{:?}",
                t.files.notice
            );
            thread::yield_now();
        }
    }

    fn draw(t: &mut Track, i: &platform::Input) {
        assert!(!t.draw(&mut Canvas::new(&mut Frame::default(), i)));
    }

    #[test]
    fn t09_menu_restores_a_moving_pair_from_another_course() {
        with_store("pair", |dir| {
            let mut t = Track::start(Lane::Paired, 4);
            t.files.dir = Some(dir.into());
            t.camera = TrackCamera::restore(-1.7, 0.33, 1.73).unwrap();
            t.input(
                Input {
                    pedal: Pedal::Forward,
                    steering: 0,
                },
                Some(Target::Blue),
            );
            wait(&mut t, |t| t.view.peer.unwrap().speed > 0.12);
            let mut i = test_input();
            i.hits[27] = 1;
            i.hits[b'S' as usize] = 1;
            draw(&mut t, &i);
            assert!(t.menu);
            assert_eq!(t.files.notice, Notice::Ready);
            // Issue Save without waiting for the worker to observe pause.
            i.hits.fill(0);
            i.pressed = true;
            i.mx = i.width * 0.5 - 77.;
            i.my = i.height * 0.5 - 108.;
            draw(&mut t, &i);
            assert_eq!(t.files.notice, Notice::Saving);
            t.load_run();
            assert_eq!(t.files.notice, Notice::Saving);
            wait(&mut t, |t| t.view.suspended && !t.files.notice.busy());
            assert_eq!(t.files.notice, Notice::Saved(1));
            let saved = *t.view;
            let angles = t.camera.angles();
            drop(t);

            let mut t = Track::start(Lane::Ramp, 5);
            t.files.dir = Some(dir.into());
            t.open(true);
            i = test_input();
            i.hits[b'L' as usize] = 1;
            draw(&mut t, &i);
            assert_eq!(t.files.notice, Notice::Loading);
            t.save_run();
            wait(&mut t, |t| !t.files.notice.busy());
            assert_eq!(t.files.notice, Notice::Loaded(1));
            assert_eq!(t.world, 6);
            assert_eq!(t.lane, Lane::Paired);
            assert!(t.menu && t.view.suspended);
            assert!(t.view.target == Target::Blue);
            assert_eq!(t.view.links, [false, true]);
            assert_eq!(t.view.control, Input::default());
            assert_eq!(t.view.data, saved.data);
            assert_eq!(t.view.peer, saved.peer);
            assert_eq!(t.camera.angles(), angles);
            i.hits.fill(0);
            i.hits[27] = 1;
            i.keys[b'W' as usize] = 1;
            draw(&mut t, &i);
            wait(&mut t, |t| t.view.data.time > saved.data.time);
            assert!(!t.menu && !t.view.suspended);
            assert_eq!(t.view.control.pedal, Pedal::Forward);
            assert!(t.view.peer.unwrap().speed > saved.peer.unwrap().speed);
        });
    }

    #[test]
    fn t09_failed_load_preserves_the_paused_worker_and_a_torn_slot_recovers() {
        with_store("failure", |dir| {
            let mut t = Track::start(Lane::Slick, 8);
            t.files.dir = Some(dir.into());
            t.open(true);
            wait(&mut t, |t| t.view.suspended);
            let saved = t.view.data;
            let finish = |t: &mut Track| wait(t, |t| !t.files.notice.busy());
            t.load_run();
            finish(&mut t);
            assert_eq!(t.files.notice, Notice::Error("No saved run found"));
            let lock = CheckpointStore::open(dir).unwrap();
            t.save_run();
            finish(&mut t);
            assert_eq!(
                t.files.notice,
                Notice::Error("Save in use by another session")
            );
            drop(lock);
            assert_eq!(t.world, 8);
            assert_eq!(t.view.data, saved);
            for n in 1..=2 {
                t.save_run();
                finish(&mut t);
                assert_eq!(t.files.notice, Notice::Saved(n));
            }
            fs::write(dir.join("0.kms"), b"torn").unwrap();
            t.load_run();
            finish(&mut t);
            assert_eq!(t.files.notice, Notice::Loaded(1));
            assert_eq!(t.world, 9);

            fs::write(dir.join("1.kms"), b"damaged").unwrap();
            t.load_run();
            finish(&mut t);
            assert_eq!(
                t.files.notice,
                Notice::Error("Damaged or incompatible save")
            );
            assert_eq!(t.world, 9);
            assert_eq!(t.view.data, saved);
            t.open(false);
            wait(&mut t, |t| t.view.data.time > saved.time);
        });
    }

    #[test]
    #[ignore = "release timing and resident memory, run in isolation"]
    fn t09_live_track_reloads() {
        use super::super::{Simulation, captured_trial};
        with_store("timing", |dir| {
            let scenes = [2.78, 8.6].map(|time| {
                let mut trial = captured_trial(time, Lane::Paired).unwrap();
                trial.command(Command::Suspend(true));
                let record = save::encode(&trial, TrackCamera::default()).unwrap();
                (trial.display(), record)
            });
            assert_ne!(scenes[0].0.revisions, scenes[1].0.revisions);
            let mut t = Track::start(Lane::Steps, 1);
            t.files.dir = Some(dir.into());
            t.open(true);
            wait(&mut t, |t| t.view.suspended);
            let count = std::env::var("ASTRAL_EXPLORERS_RELOADS")
                .map(|n| n.parse::<usize>().expect("reload count"))
                .unwrap_or(100);
            assert!((1..=10_000).contains(&count));
            let mut samples = Vec::with_capacity(count);
            let initial = platform::resident_bytes();
            assert_ne!(initial, 0);
            for i in 0..count {
                let (view, bytes) = &scenes[i % 2];
                let generation = save::publish(dir, bytes).unwrap();
                let begin = Instant::now();
                t.load_run();
                let request = begin.elapsed();
                let publish = loop {
                    let poll = Instant::now();
                    t.poll_files();
                    if !t.files.notice.busy() {
                        break poll.elapsed();
                    }
                    assert!(begin.elapsed() < Duration::from_secs(4));
                    thread::yield_now();
                };
                let total = begin.elapsed();
                assert_eq!(t.files.notice, Notice::Loaded(generation));
                assert_eq!(t.world, 2 + i as u64);
                assert_eq!(t.view.data, view.data);
                assert_eq!(t.view.peer, view.peer);
                assert_eq!(t.view.links, view.links);
                // Check hidden state on the replacement worker, independently
                // of the initial visible snapshot. Include both wheel histories.
                let (reply, read) = mpsc::sync_channel(1);
                t.worker.send(Command::Checkpoint(t.camera, reply));
                let actual = read.recv_timeout(Duration::from_secs(4)).unwrap().unwrap();
                assert_eq!(&actual, bytes);
                samples.push((request, publish, total, platform::resident_bytes()));
            }
            eprintln!("initial_rss={initial}");
            println!("\nreload,request_ns,publish_ns,load_ns,rss");
            for (i, (request, publish, total, rss)) in samples.iter().enumerate() {
                println!(
                    "{},{},{},{},{rss}",
                    i + 1,
                    request.as_nanos(),
                    publish.as_nanos(),
                    total.as_nanos()
                );
            }
        });
    }

    #[test]
    fn t09_resuming_discards_a_late_result_even_if_paused_again() {
        let mut t = Track::default();
        t.files.dir = None;
        t.open(true);
        wait(&mut t, |t| t.view.suspended);
        t.view.blocked = true;
        t.save_run();
        assert_eq!(t.files.notice, Notice::Ready);
        t.view.blocked = false;
        t.files.dir = Some(std::env::temp_dir());
        let (send, receive) = mpsc::sync_channel(1);
        let (done, stopped) = mpsc::sync_channel(1);
        let timeout = Duration::from_secs(5);
        t.files.start(Notice::Loading, move |_, request| {
            receive.recv_timeout(timeout).unwrap();
            done.send(request.active()).unwrap();
            Err(io::ErrorKind::NotFound.into())
        });
        t.open(false);
        t.open(true);
        send.send(()).unwrap();
        assert!(!stopped.recv_timeout(timeout).unwrap());
        t.poll_files();
        assert_eq!(t.world, 1);
        assert_eq!(t.files.notice, Notice::Ready);
    }
}
