//! Flight-menu terrain fixture. Editing uses a suspended snapshot, and
//! the simulation writer accepts a whole replacement in command order.
use super::{Action, Command, Mission};
use crate::draw::*;
use astral_explorers::{
    flight::{Body, Flight, Vec3},
    terrain::Terrain,
};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    thread::{self, JoinHandle},
};

const DEPTH: [f64; 3] = [0.5, 2., 4.];
const RADIUS: f64 = 16.;
const LIGHT: Color = 0x95f0bcff;
const AMBER: Color = 0xffc262ff;
type Finished = Result<Option<Terrain>, &'static str>;

fn file() -> Result<PathBuf, &'static str> {
    let home = std::env::var_os("HOME").ok_or("Save folder unavailable")?;
    Ok(PathBuf::from(home).join("Library/Application Support/Astral Explorers/surface.ter"))
}

fn write(path: &Path, terrain: &Terrain) -> std::io::Result<()> {
    fs::create_dir_all(path.parent().expect("terrain directory"))?;
    let tmp = path.with_extension(format!("ter.{}.tmp", std::process::id()));
    let mut file = fs::File::create_new(&tmp)?;
    let result = (|| {
        file.write_all(&terrain.encode())?;
        file.sync_all()?;
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        // Only this job's newly created temporary file may be discarded.
        let _ = fs::remove_file(tmp);
    }
    result
}

fn read(path: &Path) -> Result<Terrain, &'static str> {
    let file = fs::File::open(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            "No saved ground yet"
        } else {
            "Cannot open ground file"
        }
    })?;
    let mut bytes = Vec::new();
    file.take(Terrain::MAX_SAVE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Cannot read ground file")?;
    Terrain::decode(&bytes).map_err(|_| "Ground file is invalid")
}

#[derive(Default)]
pub(super) struct Tools {
    pub open: bool,
    depth: usize,
    undo: Option<Terrain>,
    redo: bool,
    pending: Option<Terrain>,
    job: Option<JoinHandle<Finished>>,
    loading: bool,
    status: &'static str,
    profile: Option<Profile>,
}

impl Tools {
    pub fn close(&mut self) {
        self.open = false;
        self.profile = None;
        if self.loading {
            // The reader owns no world state. Dismissing the panel
            // cancels publication even if the read is still in progress.
            self.job = None;
            self.loading = false;
            self.status = "";
        }
    }

    fn transfer(&mut self, path: PathBuf, save: Option<Terrain>) {
        let loading = save.is_none();
        match thread::Builder::new()
            .name("terrain-file".into())
            .spawn(move || match save {
                Some(terrain) => write(&path, &terrain)
                    .map(|()| None)
                    .map_err(|_| "Could not save ground"),
                None => read(&path).map(Some),
            }) {
            Ok(job) => {
                self.job = Some(job);
                self.loading = loading;
                self.status = if loading {
                    "Loading ground..."
                } else {
                    "Saving ground..."
                };
            }
            Err(_) => self.status = "Cannot start file operation",
        }
    }

    fn poll(&mut self, world: &Terrain) -> Option<Terrain> {
        if self
            .pending
            .as_ref()
            .is_some_and(|t| world.same_snapshot(t))
        {
            self.pending = None;
            self.profile = None;
        }
        if !self.job.as_ref().is_some_and(JoinHandle::is_finished) {
            return None;
        }
        self.loading = false;
        let result = self
            .job
            .take()
            .unwrap()
            .join()
            .expect("terrain file worker");
        match result {
            Ok(Some(terrain)) => {
                self.status = "Ground loaded";
                return Some(terrain);
            }
            Ok(None) => self.status = "Ground saved",
            Err(message) => self.status = message,
        }
        None
    }
}

struct Profile {
    floor: [f64; 65],
    slope: f64,
}

impl Profile {
    fn new(f: &Flight) -> Self {
        let up = f.up();
        let site = f.terrain().survey(f.body, up, f.time);
        let origin = up * f.body.radius();
        let across = if up.z.abs() < 0.9 {
            up.clockwise()
        } else {
            up.cross(Vec3::X)
        }
        .normalized();
        let floor = std::array::from_fn(|i| {
            let p = origin + across * ((i as f64 - 32.) * 0.75);
            f.terrain()
                .surface(f.body, p.normalized(), f.time)
                .floor(f.body)
        });
        Self {
            floor,
            slope: site.normal.dot(up).clamp(-1., 1.).acos().to_degrees(),
        }
    }

    fn draw(&self, g: &mut Canvas, r: Rect, body: Body) {
        well(g, r);
        let x = r.x + 12.;
        let width = r.w - 24.;
        let base = self.floor[32];
        let lo = self.floor.iter().copied().fold(base - 0.5, f64::min);
        let hi = self.floor.iter().copied().fold(base + 0.5, f64::max);
        let lower = r.y + r.h - 24.;
        let y = |v: f64| lower - 6. - ((v - lo) / (hi - lo)) as f32 * (r.h - 69.);
        let point = |i: usize| (x + width * i as f32 / 64., y(self.floor[i]));
        g.txt(x, r.y + 10., 13., LIGHT, MONO, format_args!("{base:+.2} m"));
        g.right(
            r.right() - 12.,
            r.y + 10.,
            12.,
            MUTED,
            MONO,
            format_args!("SLOPE  {:.1} deg", self.slope),
        );
        for i in 0..=8 {
            let tick = x + width * i as f32 / 8.;
            g.line((tick, r.y + 33.), (tick, lower), 1., 0x36515fff);
        }
        for i in 0..64 {
            let (a, b) = (point(i), point(i + 1));
            g.quad(
                [a, b, (b.0, lower), (a.0, lower)],
                [0x397264ff, 0x397264ff, 0x163735ff, 0x163735ff],
            );
            if body.has_ocean() && lo < 0. {
                let sea = y(0.).max(r.y + 33.);
                g.quad(
                    [(a.0, sea.min(a.1)), (b.0, sea.min(b.1)), b, a],
                    [0x439ad2a0; 4],
                );
            }
            g.line(a, b, 1.5, LIGHT);
        }
        let center = point(32);
        g.line((center.0, r.y + 30.), center, 1., AMBER);
        g.circle(center.0, center.1, 3.5, AMBER);
        g.txt(x, lower + 4., 10., MUTED, MONO, "-24 m");
        g.center(r.cx(), lower + 4., 10., AMBER, BOLD, "BELOW CRAFT");
        g.right(r.right() - 12., lower + 4., 10., MUTED, MONO, "+24 m");
    }
}

impl Mission {
    fn change_ground(&mut self, terrain: Terrain, reversing: bool) {
        let tools = &mut self.tools;
        tools.undo = Some(self.run.sim.terrain().clone());
        tools.redo = reversing && !tools.redo;
        tools.profile = None;
        tools.pending = Some(terrain.clone());
        self.command(Command::Terrain(terrain));
    }

    fn cut_ground(&mut self) {
        let f = &self.run.sim;
        let mut edited = f.terrain().clone();
        let up = f.up().rotated(Vec3::Z, f.body.angular_speed() * f.time);
        let depth = DEPTH[self.tools.depth];
        if edited.excavate(f.body, up, RADIUS, depth).is_ok() {
            self.change_ground(edited, false);
            self.tools.status = "Ground lowered";
        } else {
            self.tools.status = "Cannot lower ground here";
        }
    }

    pub(crate) fn preview_ground(&mut self) {
        self.set_menu(true);
        self.tools.open = true;
        self.cut_ground();
    }

    pub(super) fn ground_menu(&mut self, g: &mut Canvas) -> Action {
        if let Some(next) = self.tools.poll(self.run.sim.terrain()) {
            self.change_ground(next, false);
        }
        let f = &self.run.sim;
        let tools = &mut self.tools;
        let ready = self.run.suspended && tools.job.is_none() && tools.pending.is_none();
        let r = rect(30., g.h * 0.5 - 225., 356., 450.);
        let x = r.x + 17.;
        let w = r.w - 34.;
        let row = |y| rect(x, r.y + y, w, 38.);
        let half = |y, side| rect(x + (w + 8.) * 0.5 * side, r.y + y, (w - 8.) * 0.5, 38.);
        panel(g, r);
        screw(g, r.x + 14., r.y + 16.);
        screw(g, r.right() - 14., r.y + 16.);
        g.center(r.cx(), r.y + 12., 15., WHITE, BOLD, "GROUND TEST");
        g.txt(
            x + 2.,
            r.y + 42.,
            11.,
            MUTED,
            BOLD,
            f.body.name().to_uppercase(),
        );
        g.right(
            r.right() - 18.,
            r.y + 42.,
            11.,
            MUTED,
            MONO,
            format_args!("EDITS  {}", f.terrain().revision()),
        );
        tools.profile.get_or_insert_with(|| Profile::new(f)).draw(
            g,
            rect(x, r.y + 64., w, 130.),
            f.body,
        );
        if !self.run.suspended {
            // The worker may still advance before accepting the pause.
            tools.profile = None;
        }
        g.txt(x, r.y + 207., 11., MUTED, BOLD, "CUT DEPTH");
        g.right(
            r.right() - 18.,
            r.y + 207.,
            11.,
            MUTED,
            MONO,
            "RADIUS  16 m",
        );
        for (i, depth) in DEPTH.iter().enumerate() {
            let a = rect(
                x + (w + 8.) * i as f32 / 3.,
                r.y + 227.,
                (w - 16.) / 3.,
                32.,
            );
            if key(g, a, format_args!("{depth} m"), tools.depth == i) {
                tools.depth = i;
            }
        }
        let lower = key(g, half(270., 0.), "EXCAVATE", true);
        let undo = key(
            g,
            half(270., 1.),
            if tools.redo { "REDO" } else { "UNDO" },
            false,
        );
        let save = key(g, half(317., 0.), "SAVE GROUND", false);
        let load = key(g, half(317., 1.), "LOAD GROUND", false);
        g.center(
            r.cx(),
            r.y + 367.,
            12.,
            if ready { LIGHT } else { AMBER },
            BOLD,
            if !self.run.suspended {
                "Pausing..."
            } else if tools.status.is_empty() {
                "Changes apply to this flight"
            } else {
                tools.status
            },
        );
        if key(g, row(395.), "BACK TO FLIGHT MENU   ESC", false) {
            tools.close();
        } else if ready {
            if undo {
                if let Some(terrain) = tools.undo.take() {
                    tools.status = if tools.redo {
                        "Change restored"
                    } else {
                        "Change undone"
                    };
                    self.change_ground(terrain, true);
                } else {
                    tools.status = "No previous change";
                }
            } else if lower {
                self.cut_ground();
            } else if save || load {
                match file() {
                    Ok(path) => tools.transfer(path, save.then(|| f.terrain().clone())),
                    Err(message) => tools.status = message,
                }
            }
        }
        Action::Stay
    }
}

#[test]
fn t07_live_surface_menu_save_undo_reload_and_launch() {
    use crate::{
        Game,
        platform::{Frame, Input, test_input},
    };
    use std::time::{Duration, Instant};
    let mut game = Game {
        realtime: true,
        ..Game::default()
    };
    game.launch();
    let mut frame = Frame::default();
    let press = |key: u8| {
        let mut i = test_input();
        i.hits[key as usize] = 1;
        i
    };
    let click = |x, y| Input {
        mx: x,
        my: y,
        pressed: true,
        ..test_input()
    };
    let wait = |game: &mut Game, frame: &mut Frame, until: fn(&Mission) -> bool| {
        let stop = Instant::now() + Duration::from_secs(3);
        loop {
            game.render(&test_input(), frame);
            if until(game.mission()) {
                break;
            }
            assert!(Instant::now() < stop, "surface command timeout");
            thread::yield_now();
        }
    };
    game.render(&press(27), &mut frame);
    game.render(&press(b'G'), &mut frame);
    assert!(!game.mission().tools.open);
    let ground = frame.texts[..frame.active_labels]
        .iter()
        .find(|t| t.text == "GROUND TEST")
        .unwrap();
    game.render(&click(ground.x + 4., ground.y + 4.), &mut frame);
    wait(&mut game, &mut frame, |m| m.tools.open && m.run.suspended);
    game.render(&click(130., 489.), &mut frame);
    wait(&mut game, &mut frame, |m| {
        m.tools.pending.is_none() && m.run.sim.terrain().revision() == 1
    });
    let first = game.mission().run.sim.terrain().clone();
    assert!(!first.has_launch_deck());
    assert_eq!(
        first.sample(Body::Vale, Vec3::Y, 0.).floor(Body::Vale),
        -0.5
    );
    let dir = std::env::temp_dir().join(format!(
        "astral-explorers-surface-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let path = dir.join("surface.ter");
    game.mission()
        .tools
        .transfer(path.clone(), Some(first.clone()));
    wait(&mut game, &mut frame, |m| m.tools.job.is_none());
    assert_eq!(fs::read(&path).unwrap(), first.encode());
    game.render(&click(275., 489.), &mut frame);
    wait(&mut game, &mut frame, |m| m.tools.pending.is_none());
    assert_eq!(game.mission().run.sim.terrain().revision(), 0);
    assert!(game.mission().run.sim.grounded());
    game.mission().tools.transfer(path.clone(), None);
    wait(&mut game, &mut frame, |m| {
        m.tools.job.is_none() && m.tools.pending.is_none()
    });
    assert_eq!(game.mission().run.sim.terrain().encode(), first.encode());
    fs::write(&path, b"TER").unwrap();
    game.mission().tools.transfer(path.clone(), None);
    wait(&mut game, &mut frame, |m| m.tools.job.is_none());
    assert_eq!(game.mission().tools.status, "Ground file is invalid");
    assert_eq!(game.mission().run.sim.terrain().encode(), first.encode());
    fs::remove_file(path).unwrap();
    fs::remove_dir(dir).unwrap();
    assert_eq!(game.mission().run.sim.time, 0.);
    game.render(&press(27), &mut frame);
    assert!(game.mission().menu && !game.mission().tools.open);
    game.render(&press(27), &mut frame);
    wait(&mut game, &mut frame, |m| !m.run.suspended);
    game.render(&press(b' '), &mut frame);
    wait(&mut game, &mut frame, |m| m.run.sim.time > 0.);
    assert!(!game.mission().run.sim.grounded());
}
