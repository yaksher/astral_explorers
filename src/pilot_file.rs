//! File selection is presentation state. The writer receives a compiled
//! program after the user asks for a run, provided the source validates
//! and the original pilot still has control.
use super::{Command, Mission};
use crate::platform::Input;
use astral_explorers::control::program::{Error, Fault, Program, SOURCE_LIMIT};
use std::{
    fs::File,
    io::Read,
    path::Path,
    sync::Arc,
    thread::{self, JoinHandle},
};

#[derive(Clone, Copy, Debug)]
pub(super) enum Notice {
    Selected,
    Reading,
    File,
    Invalid(Error),
    Busy,
}
type Loaded = Result<Arc<Program>, Notice>;
fn compile_file(path: &Path) -> Loaded {
    let meta = path.metadata().map_err(|_| Notice::File)?;
    if !meta.is_file() {
        return Err(Notice::File);
    }
    let size = Notice::Invalid(Error {
        line: 0,
        fault: Fault::Source,
    });
    if meta.len() > SOURCE_LIMIT as u64 {
        return Err(size);
    }
    let mut bytes = Vec::with_capacity(meta.len() as usize + 1);
    File::open(path)
        .map_err(|_| Notice::File)?
        .take(SOURCE_LIMIT as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Notice::File)?;
    if bytes.len() > SOURCE_LIMIT {
        return Err(size);
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| size)?;
    Program::compile(text)
        .map(Arc::new)
        .map_err(Notice::Invalid)
}

struct Request {
    worker: JoinHandle<Loaded>,
    revision: Option<u64>,
    lease: Option<(usize, u64)>,
}
#[derive(Default)]
pub(super) struct Loader {
    task: Option<Request>,
    pub notice: Option<Notice>,
    remaining: f32,
}

impl Loader {
    fn show(&mut self, notice: Notice, seconds: f32) {
        self.notice = Some(notice);
        self.remaining = seconds;
    }
    fn withdraw(&mut self) {
        if let Some(t) = &mut self.task {
            t.revision = None;
        }
        self.notice = None;
    }
    pub fn on_input(&mut self, command: &Command) {
        if self.task.is_none() && self.notice.is_none() {
            return;
        }
        use Command::*;
        if matches!(
            command,
            Stage
                | Eva
                | Program { .. }
                | Map(super::MapAction::Warp(_))
                | Throttle(_)
                | Pause
                | Suspend(true)
                | Sas
                | Hold(_)
                | Autopilot
                | Rcs
                | Priority
        ) || matches!(command,Sticks(input) if *input!=Default::default())
        {
            self.withdraw();
        }
    }

    pub(super) fn start(&mut self, path: &Path, revision: u64, lease: Option<(usize, u64)>) {
        if self.task.is_some() {
            self.show(Notice::Busy, 3.);
            return;
        }
        let path = path.to_owned();
        match thread::Builder::new()
            .name("pilot file".into())
            .spawn(move || compile_file(&path))
        {
            Ok(worker) => {
                self.task = Some(Request {
                    worker,
                    revision: Some(revision),
                    lease,
                });
                self.show(Notice::Reading, f32::INFINITY);
            }
            Err(_) => self.show(Notice::File, 6.),
        }
    }

    fn poll(&mut self, input: &Input, lease: Option<(usize, u64)>) -> Option<Command> {
        if self
            .task
            .as_ref()
            .is_some_and(|job| job.revision.is_some() && job.lease != lease)
        {
            self.withdraw();
        }
        if input.pilot_changed {
            self.withdraw();
            self.show(Notice::Selected, 4.);
        } else if self.notice.is_some() {
            self.remaining -= input.dt.clamp(0., 0.1);
            if self.remaining <= 0. {
                self.notice = None;
            }
        }
        if !self
            .task
            .as_ref()
            .is_some_and(|job| job.worker.is_finished())
        {
            return None;
        }
        let job = self.task.take().unwrap();
        let result = job.worker.join().expect("pilot loader panicked");
        let revision = job.revision?;
        self.notice = None;
        match result {
            Ok(code) => Some(Command::Program { revision, code }),
            Err(why) => {
                self.show(why, 8.);
                None
            }
        }
    }
}

impl Mission {
    /// Offline captures have no event loop during pre-roll. Read once
    /// before advancing the same authoritative control ticks.
    pub(crate) fn capture_program(&mut self, path: &Path) {
        assert!(self.worker.is_none());
        match compile_file(path) {
            Ok(code) => self.command(Command::Program {
                revision: self.run.sim.topology_revision(),
                code,
            }),
            Err(why) => self.loader.show(why, 8.),
        }
    }

    pub(super) fn pilot_files(&mut self, input: &Input) {
        let lease = self.pilot_file_lease();
        if let Some(command) = self.loader.poll(input, lease) {
            self.command(command);
        }
    }

    pub(super) fn pilot_file_lease(&self) -> Option<(usize, u64)> {
        self.brief().map(|brief| (brief.ship, brief.seen.lease))
    }
}

#[test]
fn t10_file_completion_cannot_install_on_a_new_lease() {
    let mut loader = Loader::default();
    loader.start(Path::new("examples/settle.pilot"), 1, Some((2, 3)));
    assert!(loader.task.is_some());
    assert!(
        loader
            .poll(&crate::platform::test_input(), Some((2, 4)))
            .is_none()
    );
    assert!(loader.notice.is_none());
    if let Some(job) = loader.task.take() {
        assert!(job.revision.is_none());
        assert!(job.worker.join().unwrap().is_ok());
    }
}

#[test]
fn dropped_file_needs_run_and_can_be_replaced_or_cancelled_in_flight() {
    use super::{Editor, Sticks, pilot::Computer};
    use crate::{
        draw::Canvas,
        platform::{Frame, test_input},
    };
    use std::time::{Duration, Instant};
    let mut e = Editor::default();
    e.load_jets();
    let mut m = Mission::new(&e).unwrap();
    m.run.sim.orbit_test();
    m.run.sim.set_sas(false);
    // This vehicle spins up entirely on its R-4Ds.
    m.run.sim.set_rcs(true);
    m.command(Command::Sticks(Sticks {
        pitch: 1,
        yaw: -1,
        roll: 1,
        ..Default::default()
    }));
    m.advance(0.75);
    m.command(Command::Sticks(Sticks::default()));
    let draw = |m: &mut Mission, input: &Input| {
        let mut frame = Frame::default();
        let mut g = Canvas::new(&mut frame, input);
        m.draw(&mut g, 0., &mut None, &mut Default::default());
        g.f.active_labels = g.text_count;
        frame
    };
    let mut input = test_input();
    input.dt = 0.;
    let path = b"examples/settle.pilot";
    input.pilot_path[..path.len()].copy_from_slice(path);
    input.pilot_changed = true;
    draw(&mut m, &input);
    assert!(matches!(m.loader.notice, Some(Notice::Selected)));
    assert!(!m.run.computer().active() && m.loader.task.is_none());
    input.pilot_changed = false;
    let mut hit = input.clone();
    hit.hits[b'2' as usize] = 1;
    draw(&mut m, &hit);
    assert!(m.loader.task.is_none());
    let press = |m: &mut Mission| {
        let frame = draw(m, &input);
        let button = frame.texts[..frame.active_labels]
            .iter()
            .find(|t| t.text == "RUN FILE")
            .unwrap();
        let mut click = input.clone();
        click.mx = button.x + 4.;
        click.my = button.y + 4.;
        click.pressed = true;
        draw(m, &click);
        assert!(m.loader.task.is_some());
    };
    let finish = |m: &mut Mission| {
        let until = Instant::now() + Duration::from_secs(3);
        while m.loader.task.is_some() {
            assert!(Instant::now() < until);
            std::thread::yield_now();
            m.pilot_files(&input);
        }
    };
    press(&mut m);
    let mut cut = input.clone();
    cut.hits[b'X' as usize] = 1;
    draw(&mut m, &cut);
    finish(&mut m);
    assert!(!m.run.computer().active());
    press(&mut m);
    finish(&mut m);
    assert!(m.run.computer().active());
    draw(&mut m, &cut);
    assert!(!m.run.computer().active());
    assert_eq!(m.run.sim.throttle, 0.);
    press(&mut m);
    finish(&mut m);
    assert!(m.run.computer().active());
    m.loader.start(
        Path::new("examples/vernier.craft"),
        m.run.sim.topology_revision(),
        None,
    );
    finish(&mut m);
    assert!(matches!(
        m.loader.notice,
        Some(Notice::Invalid(Error { line: 1, .. }))
    ));
    assert!(m.run.computer().active());
    let initial = m.run.sim.angular_velocity().len();
    let mass = m.run.sim.mass();
    for _ in 0..1250 {
        m.run.tick();
        if !m.run.computer().active() {
            break;
        }
    }
    let final_rate = m.run.sim.angular_velocity().len();
    eprintln!(
        "rates {initial:.6} -> {final_rate:.8} time {:.3} fuel {:.5}",
        m.run.sim.time,
        mass - m.run.sim.mass()
    );
    assert!(matches!(m.run.computer(), Computer::Finished));
    assert!(initial > 0.05 && final_rate < 1e-4 && mass > m.run.sim.mass());
    assert!(!m.run.sim.under_thrust());
}
