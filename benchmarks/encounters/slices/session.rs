//! Exercise a recorded writer, using the same FIFO limit and command semantics
//! as live solo flight. No clock or renderer is needed for this check.
use super::digest;
use astral_explorers::{
    craft::Craft,
    gate::Budget,
    pilot::{Command, Sticks},
    recording::{Recording, Session, Start, StrikeSpeed},
};
use std::{
    sync::mpsc::{TrySendError, sync_channel},
    task::Poll,
    time::Duration,
};

enum Request {
    Control(Command),
    Save,
}

fn command(i: usize) -> Request {
    match i {
        127 => Request::Save,
        126 => Request::Control(Command::Suspend(true)),
        125 => Request::Control(Command::Sticks(Sticks::default())),
        _ => Request::Control(Command::Sticks(Sticks {
            pitch: if i % 2 == 0 { 1 } else { -1 },
            ..Default::default()
        })),
    }
}

fn dispatch(s: &mut Session, request: Request) -> Option<Vec<u8>> {
    match request {
        Request::Control(cmd) => {
            s.command(cmd);
            None
        }
        Request::Save => Some(s.snapshot().unwrap()),
    }
}

fn same(a: &Session, b: &Session) {
    assert!(bincode::serialize(a.run()).unwrap() == bincode::serialize(b.run()).unwrap());
    assert_eq!(digest(&a.run().sim), digest(&b.run().sim));
    assert_eq!(a.recording().unwrap(), b.recording().unwrap());
    assert_eq!(a.run().timing.steps, b.run().timing.steps);
}

pub fn run() {
    let threads: usize = std::env::var("ASTRAL_PHYSICS_THREADS")
        .unwrap()
        .parse()
        .unwrap();
    for (speed, target) in [(StrikeSpeed::Mps500, 32), (StrikeSpeed::Mps250, 100)] {
        let new = || {
            let mut s = Session::recorded(Craft::lunar(), Start::SaturnStrike(speed)).unwrap();
            s.command(Command::Pause);
            s
        };
        let mut reference = new();
        let mut writer = Box::new(new());
        let mut visible = writer.run().clone();
        let (send, input) = sync_channel(128);
        let mut pending = 0;
        let mut bytes = 0;
        for tick in 0..=target {
            let old = bincode::serialize(&visible).unwrap();
            let mut job = writer.job(Budget::new(1, None, true));
            bytes = bytes.max(job.bytes());
            let mut issued = false;
            loop {
                match job.service() {
                    Poll::Pending => {
                        assert!(old == bincode::serialize(&visible).unwrap());
                        if tick == target && !issued {
                            issued = true;
                            for i in 0..128 {
                                send.try_send(command(i)).unwrap();
                            }
                            assert!(matches!(
                                send.try_send(Request::Control(Command::Suspend(false))),
                                Err(TrySendError::Full(_))
                            ));
                            // The job owns the writer. It has already left
                            // the pool, even when a retry made no progress.
                            assert_eq!(
                                visible.sim.check_pool(),
                                if threads == 1 { 0 } else { threads }
                            );
                        }
                        pending += 1;
                    }
                    Poll::Ready((done, stop, _)) => {
                        writer = done;
                        assert_eq!(stop, reference.tick());
                        let charge = Duration::from_millis(7); // synthetic, once per tick
                        writer.account_step(charge);
                        reference.account_step(charge);
                        same(&writer, &reference);
                        visible.clone_from(writer.run());
                        assert_eq!(writer.recording().unwrap().ticks() as usize, tick + 1);
                        assert_eq!(visible.timing.steps as usize, tick + 1);
                        break;
                    }
                }
            }
            assert_eq!(issued, tick == target);
        }
        // Compare the queued edges against dispatch directly after the
        // unsliced tick. No command can enter a provisional recording.
        let mut snapshot = None;
        for i in 0..128 {
            snapshot = dispatch(&mut writer, input.try_recv().unwrap());
            assert!(snapshot == dispatch(&mut reference, command(i)));
        }
        assert!(input.try_recv().is_err());
        same(&writer, &reference);
        let snapshot = snapshot.unwrap();
        assert!(!writer.run().running());
        let tape = writer.recording().unwrap().encode().unwrap();
        let mut replay = Recording::decode(&tape).unwrap().resume().unwrap();
        let mut restored = Session::from_snapshot(&snapshot).unwrap();
        assert!(replay.snapshot().unwrap() == snapshot);
        assert!(restored.snapshot().unwrap() == snapshot);
        assert_eq!(replay.recording().unwrap().encode().unwrap(), tape);

        // A paused request publishes no additional tick or recorded input.
        let mut paused = writer.job(Budget::new(1, None, true));
        let Poll::Ready((mut writer, true, counts)) = paused.service() else {
            panic!()
        };
        assert_eq!(counts.units, 0);
        same(&writer, &reference);
        send.try_send(Request::Control(Command::Suspend(false)))
            .unwrap();
        dispatch(&mut writer, input.try_recv().unwrap());
        for s in [&mut reference, &mut replay, &mut restored] {
            s.command(Command::Suspend(false));
        }
        for _ in 0..8 {
            let mut job = writer.job(Budget::new(3, None, true));
            let (next, stop, _) = loop {
                if let Poll::Ready(result) = job.service() {
                    break result;
                }
            };
            writer = next;
            assert_eq!(stop, reference.tick());
            assert_eq!(stop, replay.tick());
            assert_eq!(stop, restored.tick());
            same(&writer, &reference);
            for other in [&replay, &restored] {
                assert!(
                    bincode::serialize(writer.run()).unwrap()
                        == bincode::serialize(other.run()).unwrap()
                );
                assert_eq!(digest(&writer.run().sim), digest(&other.run().sim));
            }
        }

        // Cancel at a joined boundary with a pending command and hold the
        // old snapshot. A fresh mission has a distinct writer and mailbox.
        visible.clone_from(writer.run());
        let held = bincode::serialize(&visible).unwrap();
        let mut retired = writer.job(Budget::new(1, None, true));
        assert!(retired.service().is_pending());
        send.try_send(command(0)).unwrap();
        drop(retired);
        drop(input);
        assert!(matches!(
            send.try_send(command(1)),
            Err(TrySendError::Disconnected(_))
        ));
        let mut fresh = new();
        assert_eq!(fresh.recording().unwrap().ticks(), 0);
        fresh.tick();
        assert!(held == bincode::serialize(&visible).unwrap());
        println!(
            "{speed:?} tick={target} threads={threads} pending={pending} bytes={bytes} fifo=128 replay={} save={} follow=8 reset=ok",
            tape.len(),
            snapshot.len()
        );
    }
}
