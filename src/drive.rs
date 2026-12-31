//! Interactive rover exercise. Only the fixed-size dashboard and poses
//! cross from physics to Metal. The rocket editor never enters this world.
use super::physics_worker::{Simulation, Visible, Worker};
use crate::{draw::*, platform, spatial::TrackCamera};
use astral_explorers::control::authority::{Order, Port, Session};
use astral_explorers::flight::road::{
    Input, InputLog, InputLogError, Pedal, Road, TICK, Telemetry,
};
#[path = "track_files.rs"]
mod files;
#[path = "road_panel.rs"]
mod panel;
#[path = "track_save.rs"]
mod save;
#[path = "track_slalom.rs"]
pub(crate) mod slalom;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Lane {
    Steps,
    Ramp,
    Slick,
    Paired,
    Slalom,
}
impl Lane {
    fn title(self) -> &'static str {
        match self {
            Self::Steps => "Step course",
            Self::Ramp => "Jump ramp",
            Self::Slick => "Low grip",
            Self::Paired => "Paired run",
            Self::Slalom => "Slalom",
        }
    }
    fn run(self) -> Road {
        match self {
            Self::Steps => Road::new(0.),
            Self::Ramp => Road::new(7.),
            Self::Slick => Road::new(-7.),
            Self::Paired => Road::paired(),
            Self::Slalom => Road::new(slalom::LANE),
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Target {
    #[default]
    Both,
    Amber,
    Blue,
}

impl Target {
    fn includes(self, slot: usize) -> bool {
        matches!(self, Self::Both) || (self == Self::Amber) == (slot == 0)
    }
}
const PILOT: u32 = 1;
pub(super) enum Command {
    Control {
        input: Input,
        select: Option<Target>,
        revisions: [u64; 2],
    },
    Suspend(bool),
    Checkpoint(TrackCamera, files::Reply),
}
#[derive(Clone, Copy)]
pub(super) struct Display {
    data: Telemetry,
    revisions: [u64; 2],
    links: [bool; 2],
    peer: Option<Telemetry>,
    target: Target,
    control: Input,
    slalom: Option<slalom::Run>,
    blocked: bool,
    suspended: bool,
}
struct Trial {
    world: Road,
    ports: [Port<Input>; 2],
    units: usize,
    sequence: u64,
    target: Target,
    control: Input,
    suspended: bool,
    slalom: Option<slalom::Run>,
    blocked: bool,
}
impl Trial {
    fn new(lane: Lane, world: u64) -> Self {
        let mut trial = Self::at_boundary(
            lane.run(),
            world,
            Target::Both,
            [true, lane == Lane::Paired],
            false,
        );
        if lane == Lane::Slalom {
            trial.slalom = Some(slalom::Run::default());
        }
        trial
    }

    fn at_boundary(
        road: Road,
        world: u64,
        target: Target,
        links: [bool; 2],
        suspended: bool,
    ) -> Self {
        let session = Session { world, timeline: 0 };
        let tick = road.control_tick();
        let revisions = road.revisions();
        let units = if road.partner().is_some() { 2 } else { 1 };
        let mut trial = Self {
            world: road,
            ports: std::array::from_fn(|i| {
                let mut p = Port::new(session, i as u32, revisions[i], tick);
                if links[i] {
                    p.grant(PILOT);
                }
                p
            }),
            units,
            sequence: 0,
            target,
            control: Input::default(),
            suspended,
            slalom: None,
            blocked: false,
        };
        // A linked rover starts with neutral steering. An unlinked
        // one has no steering effort, even when it remains selected.
        trial.route(Input::default(), None, revisions);
        trial
    }

    // This is the local input boundary. Only an explicit selection can
    // establish a new link. Tag each order with the next accepted tick
    // and the revision observed by the player when asking for control.
    fn route(&mut self, input: Input, select: Option<Target>, revisions: [u64; 2]) {
        if let Some(t) = select {
            self.target = t;
        }
        self.control = input;
        self.sequence += 1;
        for (i, p) in self.ports[..self.units].iter_mut().enumerate() {
            if !self.target.includes(i) {
                if let Some(lease) = p.lease() {
                    p.disconnect(lease, p.boundary()).expect("current driver");
                }
                continue;
            }
            if p.topology() != revisions[i] {
                continue;
            }
            let lease = match p.lease() {
                Some(lease) => lease,
                None if select.is_some() => p.grant(PILOT),
                None => continue,
            };
            let order = Order {
                lease,
                sequence: self.sequence,
                effective: p.boundary(),
                demand: input,
            };
            p.submit(PILOT, order).expect("ordered local controls");
        }
    }
    // Capture the sampled demands after revocation and same-tick
    // replacement. A rejected log write must leave both queues intact.
    fn advance(&mut self, log: Option<&mut InputLog>) -> Result<(), InputLogError> {
        let before = self.slalom.map(|_| self.world.view().frame);
        let step = if let Some(log) = log {
            let mut pending = self.ports.clone();
            let inputs = pending.each_mut().map(Port::sample);
            let result = log.record(&mut self.world, inputs);
            if !matches!(result, Ok(()) | Err(InputLogError::Unresolved(_))) {
                return result;
            }
            self.ports = pending;
            result
        } else {
            let [a, b] = &mut self.ports;
            self.world
                .drive_units(a.sample(), b.sample())
                .map_err(InputLogError::Unresolved)
        };
        if step.is_ok()
            && let (Some(run), Some(before)) = (&mut self.slalom, before)
        {
            run.step(before, &self.world.view(), self.control.pedal);
        }
        for (port, revision) in self.ports.iter_mut().zip(self.world.revisions()) {
            port.reconfigure(revision);
        }
        step
    }

    fn display(&self) -> Display {
        Display {
            data: self.world.view(),
            revisions: self.world.revisions(),
            links: self.ports.each_ref().map(|p| p.lease().is_some()),
            peer: self.world.partner(),
            target: self.target,
            control: self.control,
            suspended: self.suspended,
            slalom: self.slalom,
            blocked: self.blocked,
        }
    }
}
impl Simulation for Trial {
    type View = Display;
    type Command = Command;
    fn command(&mut self, cmd: Command) {
        match cmd {
            Command::Control {
                input,
                select,
                revisions,
            } => {
                if !self.suspended {
                    self.route(input, select, revisions);
                }
            }
            Command::Checkpoint(camera, reply) => {
                // The pause command is ahead of this one in the FIFO.
                // The one-shot mailbox is empty or its reader has left.
                let _ = reply.send(save::encode(self, camera));
            }
            Command::Suspend(open) => {
                self.suspended = open;
                self.route(Input::default(), None, self.world.revisions());
            }
        }
    }
    fn running(&self) -> bool {
        !self.suspended && !self.blocked
    }
    fn tick(&mut self) -> bool {
        if let Err(e) = self.advance(None) {
            eprintln!(
                "Rover step stopped at {:.9} s: {e:?}",
                self.world.view().time
            );
            self.blocked = true;
        }
        self.blocked
    }
    fn publish(&self, into: &mut Display) {
        *into = self.display();
    }
}

pub(crate) struct Track {
    lane: Lane,
    world: u64,
    camera: TrackCamera,
    view: Visible<Display>,
    worker: Worker<Trial>,
    sent: Input,
    menu: bool,
    crawl: bool,
    files: files::Files,
}
impl Default for Track {
    fn default() -> Self {
        Self::start(Lane::Steps, 1)
    }
}

enum Choice {
    Continue,
    Save,
    Load,
    Restart(Lane),
    Scenarios,
}

impl Track {
    fn start(lane: Lane, world: u64) -> Self {
        let trial = Trial::new(lane, world);
        let view = Visible::new(trial.display());
        let worker = Worker::<Trial>::start(&view, trial);
        Self {
            lane,
            world,
            camera: TrackCamera::for_track(lane == Lane::Slalom),
            view,
            worker,
            sent: Input::default(),
            menu: false,
            crawl: false,
            files: files::Files::new("Track"),
        }
    }
    fn input(&mut self, keys: Input, select: Option<Target>) {
        if self.sent != keys || select.is_some() {
            self.sent = keys;
            self.worker.send(Command::Control {
                input: keys,
                select,
                revisions: self.view.revisions,
            });
        }
    }
    pub fn release(&mut self) {
        self.crawl = false;
        self.input(Input::default(), None);
        self.camera.release();
    }
    fn open(&mut self, open: bool) {
        self.menu = open;
        if !open {
            self.files.cancel_load();
        }
        self.release();
        self.worker.send(Command::Suspend(open));
    }
    fn controls(&mut self, g: &Canvas) {
        if g.hit(b'F') {
            self.camera = TrackCamera::for_track(self.lane == Lane::Slalom);
        }
        let buttons = panel::pedals(g);
        let held = |index: usize| self.lane == Lane::Slalom && g.i.down && g.over(buttons[index]);
        if g.hit(b'C') || self.lane == Lane::Slalom && g.clicked(buttons[4]) {
            self.crawl = !self.crawl;
        }
        let down = |ch, key: usize| g.held(ch) || g.i.keys[key] != 0;
        let forward = down(b'W', platform::UP) || held(1);
        let reverse = down(b'S', platform::DOWN) || held(3);
        let brake = g.held(b' ') || held(5) || forward && reverse;
        if brake || forward || reverse {
            self.crawl = false;
        }
        let pedal = if brake {
            Pedal::Brake
        } else if forward {
            Pedal::Forward
        } else if reverse {
            Pedal::Reverse
        } else if self.crawl {
            Pedal::Crawl
        } else {
            Pedal::Coast
        };
        let steering = i8::from(down(b'A', platform::LEFT) || held(0))
            - i8::from(down(b'D', platform::RIGHT) || held(2));
        let target = match self.lane {
            Lane::Paired if g.hit(b'1') => Some(Target::Amber),
            Lane::Paired if g.hit(b'2') => Some(Target::Blue),
            Lane::Paired if g.hit(b'3') => Some(Target::Both),
            _ if g.hit(b'1') => Some(Target::Both),
            _ => None,
        };
        self.input(Input { pedal, steering }, target);
    }
    /// True returns to the editor without changing any craft data.
    pub fn draw(&mut self, g: &mut Canvas) -> bool {
        self.poll_files();
        self.worker.refresh(&mut self.view);
        if self.view.blocked && !self.menu {
            self.open(true);
        } else if g.hit(27) && !self.view.blocked {
            self.open(!self.menu);
        }
        if !self.menu {
            self.controls(g);
        }
        self.camera.draw(
            g,
            &self.view.data,
            self.view.peer.as_ref(),
            self.view.target,
            self.view.slalom,
            !self.menu,
        );
        if self.menu {
            match panel::menu(g, &self.view, self.lane, self.files.notice) {
                Some(Choice::Save) => self.save_run(),
                Some(Choice::Load) => self.load_run(),
                Some(Choice::Scenarios) => return true,
                Some(Choice::Restart(lane)) => *self = Self::start(lane, self.world + 1),
                Some(Choice::Continue) => self.open(false),
                None => {}
            }
        } else {
            let (open, route, retry) = panel::hud(g, &self.view, self.lane);
            if retry {
                *self = Self::start(Lane::Slalom, self.world + 1);
            } else if open {
                self.open(true);
            } else if let Some(target) = route {
                self.input(self.sent, Some(target));
            }
        }
        false
    }
}

fn captured_trial(time: f64, lane: Lane) -> Result<Trial, &'static str> {
    if time > 120. {
        return Err("Expected up to two minutes of driving");
    }
    let mut trial = Trial::new(lane, 1);
    trial.route(
        Input {
            pedal: Pedal::Forward,
            steering: 0,
        },
        None,
        [0; 2],
    );
    for _ in 0..(time / TICK).round() as usize {
        if trial.tick() {
            return Err("Unresolved rover contact");
        }
    }
    Ok(trial)
}

/// Capture the first neutral frame on either side of a process restart
/// with the same poses, panel, camera and track renderer used in play.
pub fn capture(
    path: &str,
    mut args: std::vec::IntoIter<String>,
    clouds: crate::clouds::CloudQuality,
    terrain_quality: crate::terrain_quality::TerrainQuality,
    ui_scale: crate::ui_scale::UiScale,
) -> Result<(), &'static str> {
    let menu = args.as_slice().last().is_some_and(|s| s == "--menu");
    if menu {
        args.next_back();
    }
    let first = args.next();
    let failure = |e| {
        eprintln!("Track checkpoint failed ({e})");
        "Could not use the track checkpoint"
    };
    let resume = first.as_deref() == Some("resume");
    let (lane, trial, mut camera, generation) = if resume {
        let dir = args.next().ok_or("Expected a track checkpoint directory")?;
        if args.next().is_some() {
            return Err("Expected track resume DIRECTORY");
        }
        let (n, restored) = save::load(dir.as_ref(), 2).map_err(failure)?;
        (restored.lane, restored.trial, restored.camera, Some(n))
    } else {
        let time = crate::seconds(first, 0.)?;
        let course = args.next();
        let lane = match course.as_deref() {
            None | Some("steps") => Lane::Steps,
            Some("slick") => Lane::Slick,
            Some("ramp") => Lane::Ramp,
            Some("pair") => Lane::Paired,
            Some("slalom" | "slalom-miss") => Lane::Slalom,
            _ => return Err("Expected steps, ramp, slick, pair, slalom or slalom-miss"),
        };
        let mut trial = if course.as_deref() == Some("slalom") {
            slalom::demonstration(time)?
        } else {
            captured_trial(time, lane)?
        };
        let camera = TrackCamera::for_track(lane == Lane::Slalom);
        let generation = match (args.next().as_deref(), args.next(), args.next()) {
            (None, None, None) => None,
            (Some("--save"), Some(dir), None) => {
                trial.command(Command::Suspend(true));
                let record = save::encode(&trial, camera).map_err(failure)?;
                Some(save::publish(dir.as_ref(), &record).map_err(failure)?)
            }
            _ => return Err("Expected track SECONDS LANE [--save DIRECTORY]"),
        };
        (lane, trial, camera, generation)
    };
    let view = trial.display();
    if let Some(generation) = generation {
        eprintln!(
            "track generation={generation} tick={} time={:.9} impacts={} revisions={:?} links={:?}",
            trial.world.control_tick(),
            view.data.time,
            trial.world.impact_cursor(),
            view.revisions,
            view.links
        );
    }
    platform::screenshot(path, 1440, 900, move |i, f| {
        f.terrain_quality = terrain_quality;
        let mut c = Canvas::scaled(f, i, ui_scale);
        camera.draw(
            &mut c,
            &view.data,
            view.peer.as_ref(),
            view.target,
            view.slalom,
            false,
        );
        if menu {
            let notice = match generation {
                None => files::Notice::Ready,
                Some(n) if resume => files::Notice::Loaded(n),
                Some(n) => files::Notice::Saved(n),
            };
            panel::menu(&mut c, &view, lane, notice);
        } else {
            panel::hud(&mut c, &view, lane);
        }
        c.f.scene[18] = clouds as u8 as f32;
        c.f.active_labels = c.text_count;
    })
    .then_some(())
    .ok_or("Could not draw the proving ground")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Game, Screen,
        platform::{Frame, test_input},
    };
    use std::time::{Duration, Instant};

    #[test]
    fn live_drive_pause_and_return_preserve_the_bay() {
        let mut game = Game {
            ui_scale: crate::ui_scale::UiScale::MAX,
            ..Default::default()
        };
        let mut f = Frame::default();
        let mut i = test_input();
        let design = game.editor.craft.encode();
        let wait = |game: &mut Game, test: fn(&Display) -> bool| {
            let Screen::Track(t) = &mut game.screen else {
                panic!("missing track")
            };
            let start = Instant::now();
            loop {
                t.worker.refresh(&mut t.view);
                assert!(!t.view.blocked);
                if test(&t.view) {
                    break;
                }
                assert!(start.elapsed() < Duration::from_secs(3));
                std::thread::yield_now();
            }
        };
        game.scenarios();
        i.hits[13] = 1;
        game.render(&i, &mut f);
        let bay = f.model.revision;
        i.hits.fill(0);
        i.keys[b'W' as usize] = 1;
        game.render(&i, &mut f);
        wait(&mut game, |v| v.data.speed > 0.12);
        assert!(f.model.revision > bay);
        let mesh = f.model.revision;
        assert_eq!(f.model.draws.len(), 9);
        i.focus_lost = true;
        game.render(&i, &mut f);
        wait(&mut game, |v| v.control.pedal == Pedal::Coast);
        i = test_input();
        i.hits[27] = 1;
        game.render(&i, &mut f);
        wait(&mut game, |v| v.suspended);
        i.hits.fill(0);
        i.pressed = true;
        i.mx = i.width * 0.5;
        i.my = i.height * 0.5 + 18.;
        game.render(&i, &mut f);
        wait(&mut game, |v| !v.suspended && v.data.frame.center.z == 7.);
        assert_eq!(f.model.revision, mesh);
        i.pressed = false;
        i.hits[27] = 1;
        game.render(&i, &mut f);
        i.hits.fill(0);
        i.pressed = true;
        i.my = i.height * 0.5 + 96.;
        game.render(&i, &mut f);
        wait(&mut game, |v| v.peer.is_some() && v.target == Target::Both);
        i.pressed = false;
        i.keys[b'W' as usize] = 1;
        i.hits[b'2' as usize] = 1;
        game.render(&i, &mut f);
        assert_eq!(f.model.draws.len(), 18);
        assert_eq!(f.model.revision, mesh);
        wait(&mut game, |v| {
            v.target == Target::Blue && v.peer.unwrap().speed > 0.18 && v.data.speed.abs() < 0.001
        });
        // Clicking the group button takes effect even while W stays down.
        i.hits.fill(0);
        i.pressed = true;
        i.mx = i.width * 0.5 + 116.;
        i.my = 37.;
        game.render(&i, &mut f);
        wait(&mut game, |v| {
            v.target == Target::Both && v.data.speed > 0.12
        });
        i.keys.fill(0);
        i.mx = i.width * 0.5;
        i.pressed = false;
        i.hits[27] = 1;
        game.render(&i, &mut f);
        i.hits.fill(0);
        i.pressed = true;
        i.my = i.height * 0.5 + 187.;
        game.render(&i, &mut f);
        assert!(matches!(game.screen, Screen::Menu));
        game.render(&test_input(), &mut f);
        assert!(f.model.revision > mesh && f.scene[2] == 1.);
        assert!(
            f.texts[..f.active_labels]
                .iter()
                .any(|t| t.text == "Rover Track")
        );
        assert_eq!(game.editor.craft.encode(), design);
    }

    #[test]
    fn t09_replay_effective_drive_through_revocation_and_reconnection() {
        let mut trial = Trial::new(Lane::Paired, 21);
        let mut log = InputLog::new(&trial.world);
        let go = Input {
            pedal: Pedal::Forward,
            steering: 0,
        };
        let coast = Input {
            pedal: Pedal::Coast,
            steering: 1,
        };
        trial.route(go, None, [0; 2]);
        let mut wrong = InputLog::new(&Road::default());
        assert!(matches!(
            trial.advance(Some(&mut wrong)),
            Err(InputLogError::Scene)
        ));
        assert_eq!(trial.ports.each_ref().map(Port::boundary), [0, 0]);
        let blue = &mut trial.ports[1];
        let lease = blue.lease().unwrap();
        blue.disconnect(lease, 4).unwrap();
        for _ in 0..6 {
            trial.advance(Some(&mut log)).unwrap();
        }
        let mut saved = trial.world.clone();
        assert_eq!(trial.display().links, [true, false]);
        trial.route(
            Input {
                pedal: Pedal::Brake,
                steering: 0,
            },
            Some(Target::Both),
            [0; 2],
        );
        trial.route(coast, None, [0; 2]);
        for _ in 6..12 {
            trial.advance(Some(&mut log)).unwrap();
        }

        let recorded = InputLog::decode(&log.encode()).unwrap();
        for (tick, sample) in recorded.samples().enumerate() {
            assert_eq!(
                sample,
                match tick {
                    0..4 => [Some(go); 2],
                    4..6 => [Some(go), None],
                    _ => [Some(coast); 2],
                }
            );
        }
        recorded.replay(&mut saved).unwrap();
        assert_eq!(saved.view(), trial.world.view());
        assert_eq!(saved.partner(), trial.world.partner());
        assert!(!trial.tick());
        saved.drive(coast, coast).unwrap();
        assert_eq!(saved.view(), trial.world.view());
        assert_eq!(saved.partner(), trial.world.partner());
    }

    #[test]
    fn t06_shared_inputs_expire_independently_while_rolling_and_after_a_split() {
        use astral_explorers::control::authority::Rejection;
        let go = Input {
            pedal: Pedal::Forward,
            steering: 0,
        };
        let mut t = Trial::new(Lane::Paired, 17);
        t.route(go, None, [0; 2]);
        for _ in 0..35 {
            assert!(!t.tick());
        }
        let blue = &mut t.ports[1];
        let lease = blue.lease().unwrap();
        let at = blue.boundary() + 3;
        let order = Order {
            lease,
            sequence: 10,
            effective: at,
            demand: Input {
                pedal: Pedal::Brake,
                steering: -1,
            },
        };
        blue.submit(PILOT, order).unwrap();
        blue.disconnect(lease, at).unwrap();
        for _ in 0..3 {
            assert!(!t.tick());
        }
        let a = t.world.view();
        let b = t.world.partner().unwrap();
        assert_eq!(t.display().links, [true, false]);
        for _ in 0..25 {
            assert!(!t.tick());
        }
        let free = t.world.partner().unwrap();
        assert!(free.distance > b.distance && free.speed > 0.2);
        assert_eq!(free.motor_work, b.motor_work);
        assert!(t.world.view().motor_work > a.motor_work);
        t.route(go, None, [0; 2]);
        assert_eq!(t.display().links, [true, false]);
        t.route(go, Some(Target::Both), [0; 2]);
        assert_eq!(t.display().links, [true, true]);
        let replay = Order::decode(&order.encode().unwrap()).unwrap();
        assert_eq!(t.ports[1].submit(PILOT, replay), Err(Rejection::StaleLease));
        assert!(!t.tick());
        let next = t.world.partner().unwrap();
        assert!(next.motor_work > free.motor_work);
        eprintln!(
            "free roll {:.4} m, Δwork {:.8} J, first new tick {:.3} J",
            free.distance - b.distance,
            free.motor_work - b.motor_work,
            next.motor_work - free.motor_work
        );
        let mut steps = Trial::new(Lane::Steps, 19);
        steps.route(go, None, [0; 2]);
        for _ in 0..540 {
            assert!(!steps.tick());
            if steps.world.revisions()[0] > 0 {
                break;
            }
        }
        let v = steps.display();
        assert!(!v.links[0] && v.revisions[0] > 0);
        steps.route(go, Some(Target::Both), [0; 2]);
        assert!(!steps.display().links[0]);
        steps.route(go, Some(Target::Both), v.revisions);
        assert!(steps.display().links[0]);
        eprintln!("forced revision {} at {:.4}s", v.revisions[0], v.data.time);
    }
}
