//! A live session has one simulation writer. The render thread takes the newest
//! complete presentation at frame start and retains it until its next read.
//! Frames may be skipped. Commands and physics ticks are never overwritten.
use std::{
    ops::{Deref, DerefMut},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicPtr, Ordering},
        mpsc::{self, Receiver, SyncSender},
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

/// Keep authoritative state private. A session with a large solver can
/// publish only the poses and instruments needed by the render thread.
pub(super) trait Simulation: Send + 'static {
    type Command: Send + 'static;
    type View: Clone + Send + 'static;
    fn command(&mut self, command: Self::Command);
    /// A command that can advance a parked writer needs its own publication.
    fn publish_after(_command: &Self::Command) -> bool {
        false
    }
    fn running(&self) -> bool;
    fn tick(&mut self) -> bool;
    fn publish(&self, into: &mut Self::View);
}

/// Three owned buffers rotate through writer, mailbox and reader. Tag the
/// mailbox pointer's low bit on publication. A separate dirty flag could race
/// a second publication and cause the reader to swap an older frame back in.
struct Mailbox<T: Send> {
    slot: AtomicPtr<T>,
    retired: AtomicBool,
}
const READY: usize = 1;

impl<T: Send> Mailbox<T> {
    fn new(value: Box<T>) -> Self {
        // Each buffer is a distinct, taggable allocation. Send is
        // required even though AtomicPtr itself can hold any pointer.
        const { assert!(align_of::<T>() > READY && size_of::<T>() > 0) }
        Self {
            slot: AtomicPtr::new(Box::into_raw(value)),
            retired: AtomicBool::new(false),
        }
    }

    fn exchange(&self, next: Box<T>, publish: bool) -> Box<T> {
        let raw = Box::into_raw(next);
        let tagged = raw.map_addr(|a| a | usize::from(publish));
        let previous = self.slot.swap(tagged, Ordering::AcqRel);
        // SAFETY: every stored pointer came from Box::into_raw. Both
        // endpoints surrender that allocation before the swap, and only
        // the thread removing a pointer can turn it back into a Box. The
        // acquire sees all writes before the other endpoint's release.
        // map_addr preserves provenance and restores the aligned address.
        unsafe { Box::from_raw(previous.map_addr(|a| a & !READY)) }
    }

    fn ready(&self) -> bool {
        self.slot.load(Ordering::Relaxed).addr() & READY != 0
    }
}

impl<T: Send> Drop for Mailbox<T> {
    fn drop(&mut self) {
        let ptr = *self.slot.get_mut();
        // SAFETY: the last Arc owns the one remaining mailbox allocation
        // exclusively. Strip the tag exactly as in exchange.
        unsafe { drop(Box::from_raw(ptr.map_addr(|a| a & !READY))) }
    }
}

/// Ownership remains with the renderer for the entire draw call. No
/// producer can access this box until the reader explicitly returns it.
pub(crate) struct Visible<T: Send>(Option<Box<T>>);
impl<T: Send> Visible<T> {
    pub fn new(run: T) -> Self {
        Self(Some(Box::new(run)))
    }
    fn refresh(&mut self, mailbox: &Mailbox<T>) -> bool {
        if !mailbox.ready() {
            return false;
        }
        // The sole consumer may observe a newer publication between load
        // and swap. Only this consumer can remove the READY bit.
        self.0 = Some(mailbox.exchange(self.0.take().unwrap(), false));
        true
    }
}
impl<T: Send> Deref for Visible<T> {
    type Target = T;
    fn deref(&self) -> &Self::Target {
        self.0.as_deref().unwrap()
    }
}
impl<T: Send> DerefMut for Visible<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.0.as_deref_mut().unwrap()
    }
}

pub(super) struct Worker<S: Simulation> {
    mailbox: Arc<Mailbox<S::View>>,
    commands: SyncSender<S::Command>,
    thread: Option<JoinHandle<()>>,
}

impl<S: Simulation> Worker<S> {
    pub fn start(initial: &S::View, world: S) -> Self {
        Self::try_start(initial, world).expect("start live physics worker")
    }

    pub fn try_start(initial: &S::View, world: S) -> std::io::Result<Self> {
        // A bounded FIFO preserves edges even when several arrive in one
        // tick. Held inputs publish only transitions, regardless of FPS.
        let (send, receive) = mpsc::sync_channel(128);
        let mailbox = Arc::new(Mailbox::new(Box::new(initial.clone())));
        let out = Arc::clone(&mailbox);
        let back = Box::new(initial.clone());
        let mut world = Box::new(world);
        let handle = thread::Builder::new()
            .name("simulation-physics".into())
            .spawn(move || simulate(&mut *world, receive, &out, back))?;
        Ok(Self {
            mailbox,
            commands: send,
            thread: Some(handle),
        })
    }

    pub fn send(&self, command: S::Command) {
        self.commands
            .send(command)
            .expect("live physics worker stopped");
    }

    pub fn refresh(&mut self, visible: &mut Visible<S::View>) -> bool {
        if self.thread.as_ref().unwrap().is_finished() {
            self.join();
            panic!("live physics worker exited while the mission was still open");
        }
        visible.refresh(&self.mailbox)
    }

    fn join(&mut self) {
        if let Some(thread) = self.thread.take()
            && let Err(panic) = thread.join()
            && !thread::panicking()
        {
            std::panic::resume_unwind(panic);
        }
    }
}
impl<S: Simulation> Drop for Worker<S> {
    fn drop(&mut self) {
        // Reset must never wait for an in-flight crash or warp tick.
        // Dropping the sender wakes a parked receiver. A busy writer
        // owns its world and its own Arc until it returns. A new mission
        // always has a different mailbox, even if publication races us.
        // The flag only cancels work, it publishes no other data.
        self.mailbox.retired.store(true, Ordering::Relaxed);
        if self.thread.as_ref().is_some_and(JoinHandle::is_finished) {
            self.join();
        }
    }
}

fn deadline(epoch: Instant, tick: u64) -> Instant {
    epoch + astral_explorers::epoch::Epoch::tick_offset(tick, 60).unwrap()
}

fn after_tick(
    epoch: Instant,
    tick: u64,
    start_lag: Duration,
    published: Instant,
    stop: bool,
) -> (Instant, u64) {
    let next = tick + 1;
    // A stop ends queued catch-up. If the next tick isn't due yet
    // there is no debt to drop. Resetting here would add the cost of
    // every consecutive impact to the wall time of the mission.
    if start_lag > Duration::from_millis(100) || stop && published >= deadline(epoch, next) {
        (published, 1)
    } else {
        (epoch, next)
    }
}

// macOS can coalesce a timed channel wait by half its duration.
// Leave that margin until the final millisecond. Every wait still
// blocks on the command queue, including a disconnect on mission reset.
fn wait_for_tick<T>(input: &Receiver<T>, due: Instant) -> Result<T, mpsc::RecvTimeoutError> {
    loop {
        let left = due.saturating_duration_since(Instant::now());
        if !cfg!(target_os = "macos") || left <= Duration::from_millis(1) {
            return input.recv_timeout(left);
        }
        match input.recv_timeout(left * 2 / 3) {
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            result => return result,
        }
    }
}

fn simulate<S: Simulation>(
    world: &mut S,
    input: Receiver<S::Command>,
    out: &Mailbox<S::View>,
    mut back: Box<S::View>,
) {
    // Recompute from the epoch so rounding 1/60 second to nanoseconds
    // cannot accumulate. Neither a missing drawable nor a slow map pauses
    // physics. Paused missions park on the command queue without polling.
    let mut epoch = Instant::now();
    let mut tick = 1_u64;
    loop {
        let active = world.running();
        let due = deadline(epoch, tick);
        let first = if active {
            match wait_for_tick(&input, due) {
                Ok(command) => Some(command),
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
                Err(mpsc::RecvTimeoutError::Timeout) => None,
            }
        } else {
            match input.recv() {
                Ok(command) => Some(command),
                Err(_) => return,
            }
        };
        if out.retired.load(Ordering::Relaxed) {
            return;
        }
        if let Some(command) = first {
            for command in std::iter::once(command).chain(input.try_iter().take(127)) {
                if out.retired.load(Ordering::Relaxed) {
                    return;
                }
                let boundary = S::publish_after(&command);
                world.command(command);
                // Publish the paused boundary before consuming another step,
                // a save, or a resume. Resume then gets a fresh wall epoch.
                if boundary && !world.running() {
                    break;
                }
            }
        }
        if out.retired.load(Ordering::Relaxed) {
            return;
        }
        let mut completed = None;
        if !active && world.running() {
            epoch = Instant::now();
            tick = 1;
        } else if world.running() && Instant::now() >= due {
            let lag = Instant::now().saturating_duration_since(due);
            completed = Some((lag, world.tick()));
        }
        if out.retired.load(Ordering::Relaxed) {
            return;
        }
        world.publish(&mut back);
        back = out.exchange(back, true);
        if let Some((lag, stop)) = completed {
            (epoch, tick) = after_tick(epoch, tick, lag, Instant::now(), stop);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        editor::Editor,
        mission::{
            Mission,
            pilot::{Command, Sticks},
        },
    };
    use astral_explorers::flight::Status;
    use std::hint::black_box;

    #[test]
    fn waiting_for_a_tick_keeps_ordered_commands_and_disconnects() {
        let (send, receive) = mpsc::sync_channel(2);
        send.send(17).unwrap();
        send.send(42).unwrap();
        drop(send);
        let future = Instant::now() + Duration::from_secs(2);
        assert_eq!(wait_for_tick(&receive, future), Ok(17));
        assert_eq!(wait_for_tick(&receive, Instant::now()), Ok(42));
        assert_eq!(
            wait_for_tick(&receive, future),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
        let (_send, empty) = mpsc::sync_channel::<()>(1);
        assert_eq!(
            wait_for_tick(&empty, Instant::now()),
            Err(mpsc::RecvTimeoutError::Timeout)
        );
    }

    #[test]
    fn paused_step_publishes_each_boundary_and_resume_restarts_the_clock() {
        use crate::mission::Writer;
        use astral_explorers::{
            craft::Craft,
            flight::Body,
            recording::{Session, Start},
        };

        struct Observe {
            writer: Session,
            samples: mpsc::Sender<(u64, bool)>,
        }
        impl Simulation for Observe {
            type Command = Writer;
            type View = u64;

            fn command(&mut self, cmd: Writer) {
                Simulation::command(&mut self.writer, cmd);
                if self.writer.run().paused && self.writer.run().timing.steps == 0 {
                    // Make the old epoch overdue before the first step.
                    thread::sleep(Duration::from_millis(25));
                }
            }
            fn publish_after(cmd: &Writer) -> bool {
                Session::publish_after(cmd)
            }
            fn running(&self) -> bool {
                self.writer.run().running()
            }
            fn tick(&mut self) -> bool {
                Simulation::tick(&mut self.writer)
            }
            fn publish(&self, into: &mut u64) {
                *into = self.writer.run().timing.steps;
                self.samples
                    .send((*into, self.writer.run().paused))
                    .unwrap();
            }
        }

        // Feed one batch without relying on the display thread winning a race.
        // The disconnected queue terminates the worker after the final publish.
        let (send, receive) = mpsc::channel();
        for command in [
            Writer::Control(Command::Pause),
            Writer::Step,
            Writer::Step,
            Writer::Control(Command::Pause),
        ] {
            send.send(command).unwrap();
        }
        drop(send);
        let (samples, observations) = mpsc::channel();
        let mut world = Observe {
            writer: Session::new(Craft::rcs_trainer(), Start::Orbit(Body::Earth)).unwrap(),
            samples,
        };
        simulate(&mut world, receive, &Mailbox::new(Box::new(0)), Box::new(0));
        assert_eq!(
            observations.try_iter().collect::<Vec<_>>(),
            [(1, true), (2, true), (2, false)]
        );
    }

    #[test]
    fn timely_contacts_keep_cadence_and_late_stops_end_catch_up() {
        let epoch = Instant::now();
        let mut clock = (epoch, 1);
        for tick in 1..=120 {
            let published = deadline(epoch, tick) + Duration::from_millis(8);
            clock = after_tick(clock.0, clock.1, Duration::ZERO, published, tick >= 110);
            assert_eq!(clock, (epoch, tick + 1));
        }
        // At the exact boundary, publication has consumed all the slack.
        let next = deadline(epoch, 122);
        let ns = Duration::from_nanos(1);
        let advance = |lag, end, stop| after_tick(clock.0, clock.1, lag, end, stop);
        assert_eq!(advance(Duration::ZERO, next - ns, true), (epoch, 122));
        assert_eq!(advance(Duration::ZERO, next, true), (next, 1));
        assert_eq!(advance(Duration::ZERO, next, false), (epoch, 122));
        let limit = Duration::from_millis(100);
        let late = next + limit;
        assert_eq!(advance(limit, late, false), (epoch, 122));
        assert_eq!(advance(limit + ns, late, false), (late, 1));
    }

    #[test]
    fn reset_retires_a_busy_writer_without_waiting_for_the_tick() {
        // Hold the old physics tick open until Drop has returned. The
        // timeout only bounds a regression that joins the blocked writer.
        const TIMEOUT: Duration = Duration::from_secs(3);
        struct Busy {
            started: mpsc::Sender<()>,
            gate: Receiver<()>,
            stale_work: mpsc::Sender<()>,
        }
        impl Simulation for Busy {
            type Command = ();
            type View = u64;
            fn command(&mut self, (): ()) {
                self.stale_work.send(()).unwrap();
            }
            fn running(&self) -> bool {
                true
            }
            fn tick(&mut self) -> bool {
                self.started.send(()).unwrap();
                self.gate.recv_timeout(TIMEOUT).unwrap();
                false
            }
            fn publish(&self, _: &mut u64) {
                self.stale_work.send(()).unwrap();
            }
        }
        let (started, inside) = mpsc::channel();
        let (release, gate) = mpsc::channel();
        let (stale_work, finished) = mpsc::channel();
        let worker = Worker::start(
            &0,
            Busy {
                started,
                gate,
                stale_work,
            },
        );
        inside.recv_timeout(TIMEOUT).unwrap();
        worker.send(());
        drop(worker);
        release.send(()).unwrap();
        // The world and its sender are reclaimed without a late
        // publication or processing the queued command.
        assert_eq!(
            finished.recv_timeout(TIMEOUT),
            Err(mpsc::RecvTimeoutError::Disconnected)
        );
    }

    #[test]
    fn live_ticks_continue_while_drawing_and_accept_ordered_edges() {
        let mut m = Mission::new(&Editor::default()).unwrap();
        m.command(Command::Stage);
        m.command(Command::Throttle(0.62));
        m.command(Command::Sticks(Sticks {
            throttle: -1,
            ..Sticks::default()
        }));
        let mut reference = (*m.run).clone();
        m.start_live();

        // Hold the reader's buffer during several real worker ticks. Only
        // the next refresh is allowed to change its visible time.
        thread::sleep(Duration::from_millis(55));
        assert_eq!(m.run.sim.time, 0.);
        let until = Instant::now() + Duration::from_secs(3);
        while m.run.timing.steps < 3 {
            m.refresh(None);
            assert!(Instant::now() < until);
            thread::yield_now();
        }
        m.command(Command::Pause);
        while !m.run.paused {
            m.refresh(None);
            assert!(Instant::now() < until);
            thread::yield_now();
        }
        for _ in 0..m.run.timing.steps {
            reference.tick();
        }
        assert_eq!(m.run.sim.time, reference.sim.time);
        assert_eq!(m.run.sim.pos, reference.sim.pos);
        assert_eq!(m.run.sim.vel, reference.sim.vel);
        assert_eq!(m.run.sim.throttle, reference.sim.throttle);
        assert_eq!(m.run.sim.mass(), reference.sim.mass());
        let held = m.run.sim.time;
        // Issue while paused, then stage once with a clean stick sample.
        m.command(Command::Stage);
        m.command(Command::Sticks(Default::default()));
        m.command(Command::Pause);
        m.command(Command::Stage);
        m.command(Command::Pause);
        while m.run.sim.debris().is_empty() || !m.run.paused {
            m.refresh(None);
            assert!(Instant::now() < until);
            thread::yield_now();
        }
        assert!(m.run.sim.time >= held);
        assert_eq!(m.run.sim.status, Status::Flying);
        assert_eq!(m.run.sim.stages().len(), 2);
        assert!(m.run.sim.debris().iter().all(|d| d.time == m.run.sim.time));
        // Disconnect wakes an idle worker.
        drop(m);
    }

    #[test]
    fn readers_never_see_mixed_or_replayed_states() {
        let mut front = Mission::new(&Editor::default()).unwrap().run;
        let mut source = Box::new((*front).clone());
        let mut next = source.clone();
        let exchange = Mailbox::new(next.clone());
        let count = if cfg!(debug_assertions) {
            8_192
        } else {
            200_000
        };
        thread::scope(|scope| {
            let writer = scope.spawn(|| {
                let start = Instant::now();
                for n in 1..=count {
                    source.sim.time = n as f64;
                    source.sim.vel.z = -(n as f64);
                    source.timing.steps = n;
                    next.clone_from(black_box(&source));
                    next = exchange.exchange(next, true);
                }
                start.elapsed()
            });
            let mut observed = 0;
            let mut frames = 0;
            while observed < count {
                if front.refresh(&exchange) {
                    let n = front.timing.steps;
                    assert!(n > observed);
                    assert_eq!(front.sim.time, n as f64);
                    assert_eq!(front.sim.vel.z, -(n as f64));
                    frames += 1;
                    observed = n;
                } else if writer.is_finished() && !exchange.ready() {
                    break;
                } else {
                    std::hint::spin_loop();
                }
            }
            let elapsed = writer.join().unwrap();
            assert_eq!(observed, count);
            eprintln!(
                "{} complete publications, {frames} refreshes, {:.3} µs per publication with a concurrent reader",
                count,
                elapsed.as_secs_f64() * 1e6 / count as f64
            );
        });
    }
}
