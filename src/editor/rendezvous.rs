//! A second, session-local design. Only changes to a design or approach
//! build a new preview. Camera and pointer updates reuse the actual flight.
use super::*;
use crate::draw::handle::Perspective;
use astral_explorers::flight::{Approach, Flight, Vec3};

const VIOLET: Color = 0xe2a4ffff;
const MODES: [Approach; 4] = [
    Approach::Formation,
    Approach::Closing,
    Approach::Impact,
    Approach::Dock,
];

pub(super) fn button() -> Rect {
    rect(LEFT + 156., 11., 115., 40.)
}

fn station() -> Craft {
    Craft::decode("KSP7 0 AaBaDa").expect("rendezvous target")
}

pub(super) struct Setup {
    target: Craft,
    pub(super) target_title: Title,
    mode: Approach,
    preview: Option<Box<Preview>>,
}
impl Default for Setup {
    fn default() -> Self {
        Self {
            target: station(),
            target_title: Title::new("Target"),
            mode: Approach::default(),
            preview: None,
        }
    }
}
impl Setup {
    pub fn open(&self) -> bool {
        self.preview.is_some()
    }
}

struct Preview {
    world: Flight,
    camera: spatial::FlightCamera,
}

enum Edit {
    Back,
    Fly,
    Jets,
    Copy,
    Swap,
    Reset,
    Choose(Approach),
}

impl Editor {
    pub(crate) fn set_approach(&mut self, mode: Approach) {
        self.rendezvous.mode = mode;
        if mode == Approach::Dock {
            // Keep custom port-equipped vehicles when selecting the trainer.
            let equipped = |c: &Craft| c.check().instances().iter().any(|i| i.part.docking_port());
            if !equipped(&self.rendezvous.target) {
                self.rendezvous.target = Craft::docking_trainer();
                self.rendezvous.target_title = Title::new("Station");
            }
            if !equipped(&self.craft) {
                self.replace(Craft::docking_trainer());
                self.title = Title::new("Vernier NDS");
            }
        }
    }
    pub(crate) fn rendezvous_start(&self) -> (Craft, Approach) {
        (self.rendezvous.target.clone(), self.rendezvous.mode)
    }

    pub(crate) fn place_target(&self, flight: &mut Flight) -> Result<(), &'static str> {
        flight.rendezvous_test(&self.rendezvous.target, self.rendezvous.mode)
    }
    pub(crate) fn open_rendezvous(&mut self) -> Result<(), &'static str> {
        let mut world = Flight::try_new(&self.craft)?;
        self.place_target(&mut world)?;
        self.rendezvous.preview = Some(Box::new(Preview {
            world,
            camera: spatial::FlightCamera::default(),
        }));
        self.right_click = None;
        self.notice = None;
        Ok(())
    }

    pub(super) fn draw_rendezvous(
        &mut self,
        g: &mut Canvas,
        time: f32,
        active: bool,
    ) -> Option<Destination> {
        let setup = &mut self.rendezvous;
        let preview = setup.preview.as_mut().expect("rendezvous preview");
        let edit = preview.draw(
            g,
            time,
            setup.mode,
            &self.report,
            [&self.title.text, &setup.target_title.text],
        );
        if !active {
            return None;
        }
        match edit? {
            Edit::Back => {
                setup.preview = None;
                return None;
            }
            Edit::Fly => {
                setup.preview = None;
                return Some(Destination::Flight(Departure::Rendezvous));
            }
            Edit::Copy => {
                setup.target.clone_from(&self.craft);
                setup.target_title = Title::new(&self.title.text);
            }
            Edit::Swap => {
                let incoming = std::mem::replace(&mut setup.target, self.craft.clone());
                let title = std::mem::replace(&mut setup.target_title, self.title.clone());
                self.replace(incoming);
                self.title = title;
            }
            Edit::Reset => {
                setup.target = station();
                setup.target_title = Title::new("Target");
            }
            Edit::Jets => self.load_jets(),
            Edit::Choose(mode) => {
                if setup.mode == mode && mode != Approach::Dock {
                    return None;
                }
                self.set_approach(mode);
            }
        }
        if let Err(why) = self.open_rendezvous() {
            self.rendezvous.preview = None;
            self.notify(why);
        }
        None
    }
}

fn identify(g: &mut Canvas, area: Rect, x: f32, y: f32, label: &str, color: Color) {
    if !area.inset(58.).has(x, y) {
        return;
    }
    let base = (y - 86.).max(area.y + 26.);
    g.line((x, base), (x, y - 34.), 1.2, alpha(color, 200));
    g.circle(x, y - 34., 2.5, color);
    g.rounded(rect(x - 54., base - 24., 108., 24.), 4., 0x101820e8);
    g.center(x, base - 19., 12., color, BOLD, label);
}

fn readout(
    g: &mut Canvas,
    x: f32,
    y: f32,
    [title, name]: [&str; 2],
    color: Color,
    count: usize,
    mass: f64,
) {
    lamp(g, x + 4., y + 11., color);
    g.txt(x + 17., y + 1., 16., color, BOLD, title);
    let start = (x + 88.).max(x + 17. + crate::platform::measure(title, 16., BOLD) + 12.);
    let size = (15. * (x + 282. - start) / crate::platform::measure(name, 15., BOLD)).min(15.);
    g.txt(start, y + 1. + (16. - size) * 0.5, size, WHITE, BOLD, name);
    g.txt(
        x,
        y + 32.,
        23.,
        WHITE,
        MONO,
        format_args!("{:.2} t", mass / 1000.),
    );
    g.right(
        x + 282.,
        y + 38.,
        15.,
        STEEL,
        MONO,
        format_args!("{count} parts"),
    );
}

impl Preview {
    fn draw(
        &mut self,
        g: &mut Canvas,
        time: f32,
        mode: Approach,
        pilot: &Report,
        names: [&str; 2],
    ) -> Option<Edit> {
        let f = &self.world;
        let t = f.target().unwrap();
        let delta = t.pos - f.pos;
        let console = rect(g.w * 0.5 - 543., g.h - FOOT - 210., 1086., 184.);
        let area = rect(80., TOP + 16., g.w - 160., console.y - TOP - 28.);
        let full = rect(0., 0., g.w, g.h);
        g.scene(1, full, time);
        self.camera.update(g, false, !g.over(area));
        let group = f.group(f.stages().len() - 1);
        let cam = spatial::pilot(g, area, &mut self.camera, group, f);
        let a = cam.flight_point(f, Vec3::ZERO);
        let b = cam.flight_point(f, delta);
        if a.z > 0.1 && b.z > 0.1 {
            let (x, y) = cam.screen(a);
            let (u, v) = cam.screen(b);
            if (u - x).abs() > 120. || (v - y).abs() > 100. {
                identify(g, area, x, y, "PILOT", MINT);
                identify(g, area, u, v, "TARGET", VIOLET);
            }
        }
        rails(g);
        let close = key(g, rect(14., 11., 140., 40.), "Esc    Assembly", false);
        g.txt(179., 18., 21., WHITE, BOLD, "RENDEZVOUS");
        g.center(g.w * 0.5, 21., 16., STEEL, MONO, "EARTH    /    180 km");
        g.right(
            g.w - 24.,
            18.,
            20.,
            WHITE,
            MONO,
            format_args!("RANGE   {:.1} m", delta.len()),
        );

        panel(g, console);
        let x = console.x + 24.;
        let y = console.y + 15.;
        for dx in [300., 628.] {
            g.fill(rect(x + dx, y, 1., console.h - 30.), 0x0a1115ff);
            g.fill(rect(x + dx + 1., y, 1., console.h - 30.), 0x45505aff);
        }
        let mut action = None;
        readout(
            g,
            x,
            y,
            ["PILOT", names[0]],
            MINT,
            pilot.instances().len(),
            pilot.mass,
        );
        g.txt(
            x,
            y + 71.,
            14.,
            STEEL,
            NORMAL,
            if f.under_thrust() {
                "Engines fire at start"
            } else {
                "First stage active at zero throttle"
            },
        );
        if key(g, rect(x, y + 111., 134., 38.), "Load Jets", false) {
            action = Some(Edit::Jets);
        }
        if key(
            g,
            rect(x + 142., y + 111., 140., 38.),
            "Swap designs",
            false,
        ) {
            action = Some(Edit::Swap);
        }

        let c = x + 324.;
        readout(
            g,
            c,
            y,
            ["TARGET", names[1]],
            VIOLET,
            t.instances().len(),
            t.mass(),
        );
        g.txt(
            c,
            y + 71.,
            14.,
            STEEL,
            NORMAL,
            "Unlit    /    All stages attached",
        );
        if key(g, rect(c, y + 111., 137., 38.), "Copy pilot here", false) {
            action = Some(Edit::Copy);
        }
        if key(
            g,
            rect(c + 145., y + 111., 137., 38.),
            "Reset target",
            false,
        ) {
            action = Some(Edit::Reset);
        }

        let r = x + 652.;
        g.txt(r, y + 1., 16., WHITE, BOLD, "INITIAL APPROACH");
        for (i, label) in ["1  Orbit", "2  Slow", "3  Fast", "4  Dock"]
            .iter()
            .enumerate()
        {
            if key(
                g,
                rect(r + i as f32 * 98., y + 34., 93., 36.),
                label,
                mode == MODES[i],
            ) || g.hit(b'1' + i as u8)
            {
                action = Some(Edit::Choose(MODES[i]));
            }
        }
        let caption = match mode {
            Approach::Formation => "Same circular orbit, spaced along the track",
            Approach::Closing => "1 m/s   /   Use RCS to brake or move sideways",
            Approach::Dock => "0.3 m/s   /   Ports armed   /   H to release",
            Approach::Impact => "Head-on pass at 25 m/s",
        };
        g.txt(r, y + 79., 14., STEEL, NORMAL, caption);
        let fly = rect(r, y + 111., 387., 38.);
        let top = if g.over(fly) { 0x64cd88ff } else { 0x43975eff };
        bevel(g, fly, 4., BLACK, BLACK);
        bevel(g, fly.inset(1.), 3., top, 0x286343ff);
        g.center(
            fly.cx(),
            fly.y + 9.,
            16.,
            WHITE,
            BOLD,
            "ENTER     START FLIGHT",
        );
        g.txt(
            22.,
            g.h - 30.,
            14.,
            WHITE,
            BOLD,
            "Drag    Orbit       Scroll    Zoom       C    Reset camera",
        );
        g.right(
            g.w - 22.,
            g.h - 30.,
            14.,
            STEEL,
            NORMAL,
            "Swap designs to edit the target in Assembly",
        );
        if close || g.hit(27) || g.hit(b'K') {
            Some(Edit::Back)
        } else if g.clicked(fly) || g.hit(13) {
            Some(Edit::Fly)
        } else {
            action
        }
    }
}

#[test]
fn rendezvous_bay_keeps_both_designs_through_edit_and_launch() {
    use crate::{
        Game, Screen,
        platform::{Frame, test_input},
        ui_scale::UiScale,
    };
    let mut game = Game {
        ui_scale: UiScale::MAX,
        ..Default::default()
    };
    let original = game.editor.craft.encode();
    let mut frame = Frame::default();
    let mut act = |game: &mut Game, key: u8, x: f32, y: f32| {
        let mut input = test_input();
        input.pressed = key == 0;
        input.mx = x;
        input.my = y;
        input.hits[key as usize] = 1;
        game.render(&input, &mut frame);
        frame.scene[2]
    };
    assert_eq!(act(&mut game, 0, button().cx(), button().cy()), 1.);
    assert!(game.editor.rendezvous.open());
    act(&mut game, 0, 550., 740.); // Copy
    act(&mut game, 0, 210., 740.); // Jets
    assert_eq!(game.editor.rendezvous.target.encode(), original);
    let pilot = game.editor.craft.encode();
    assert_ne!(pilot, original);
    act(&mut game, 0, 365., 740.); // Swap
    assert_eq!(game.editor.craft.encode(), original);
    assert_eq!(game.editor.rendezvous.target.encode(), pilot);
    act(&mut game, 27, 0., 0.);
    assert!(!game.editor.rendezvous.open());
    act(&mut game, b'K', 0., 0.);
    act(&mut game, 0, 365., 740.);
    act(&mut game, b'1', 0., 0.);
    assert_eq!(game.editor.rendezvous.mode, Approach::Formation);
    act(&mut game, 13, 0., 0.);
    let Screen::Flight(mission) = &game.screen else {
        panic!("failed to launch")
    };
    assert_eq!(
        mission.run.sim.target().unwrap().instances().len(),
        Craft::default().count()
    );
    assert!(mission.run.sim.has_rcs());
    assert_eq!(act(&mut game, 0, 400., 500.), 1.);
    assert_eq!(game.mission().camera.active(), spatial::Follow::Pair);
    act(&mut game, b'V', 0., 0.);
    assert_eq!(game.mission().camera.active(), spatial::Follow::Free);
    act(&mut game, b'C', 0., 0.);
    assert_eq!(game.mission().camera.active(), spatial::Follow::Pair);
    use astral_explorers::flight::{Hold, Reference};
    for (x, mode) in [(455., Hold::Target), (489., Hold::AntiTarget)] {
        act(&mut game, 0, x, 785.);
        assert_eq!(game.mission().run.sim.hold(), mode);
    }
    for mode in [
        Reference::Auto,
        Reference::Orbit,
        Reference::Surface,
        Reference::Target,
    ] {
        act(&mut game, 0, 670., 614.);
        assert_eq!(game.mission().run.sim.reference, mode);
    }
    act(&mut game, 0, 300., 240.);
    for name in ["TARGET", "RANGE", "CLOSING", "DRIFT"] {
        assert!(
            frame.texts[..frame.active_labels]
                .iter()
                .any(|t| t.text == name),
            "{name}"
        );
    }
}

#[test]
fn rendezvous_names_follow_copy_swap_reset_and_fit_the_console() {
    use crate::platform::{Frame, Input, test_input};
    let mut e = Editor::default();
    let long = "Long Civilian Survey Vehicle With Version 123456";
    e.title = Title::new(long);
    let original = e.craft.clone();
    let default_target = e.rendezvous.target.clone();
    let draw = |e: &mut Editor, input: Input| {
        let mut f = Frame::default();
        assert!(e.draw(&mut Canvas::new(&mut f, &input), 0.).is_none());
        f
    };
    let names = |e: &mut Editor, pilot: &str, target: &str| {
        let before = (e.craft.clone(), e.rendezvous.target.clone());
        let f = draw(e, test_input());
        let x = test_input().width * 0.5 - 543. + 24.;
        for (name, column, role) in [(pilot, x, "PILOT"), (target, x + 324., "TARGET")] {
            let label = f
                .texts
                .iter()
                .find(|t| t.text == name && t.x >= column + 88. - 0.01 && t.x < column + 282.)
                .unwrap();
            assert!(
                label.x + crate::platform::measure(&label.text, label.size, label.font)
                    <= column + 282. + 0.01
            );
            let role = f
                .texts
                .iter()
                .find(|t| t.text == role && (t.x - column - 17.).abs() < 0.01)
                .unwrap();
            assert!(
                label.x
                    >= role.x + crate::platform::measure(&role.text, role.size, role.font) + 11.99
            );
        }
        assert_eq!((e.craft.clone(), e.rendezvous.target.clone()), before);
    };
    let click = |e: &mut Editor, label: &str| {
        let f = draw(e, test_input());
        let t = f.texts.iter().find(|t| t.text == label).unwrap();
        draw(
            e,
            Input {
                mx: t.x + 3.,
                my: t.y + 3.,
                pressed: true,
                ..test_input()
            },
        );
    };
    e.open_rendezvous().unwrap();
    names(&mut e, long, "Target");
    click(&mut e, "Copy pilot here");
    names(&mut e, long, long);
    assert_eq!(e.rendezvous.target, original);
    click(&mut e, "Load Jets");
    names(&mut e, "Vernier", long);
    let jets = e.craft.clone();
    click(&mut e, "Swap designs");
    names(&mut e, long, "Vernier");
    assert_eq!(e.craft, original);
    assert_eq!(e.rendezvous.target, jets);
    click(&mut e, "Reset target");
    names(&mut e, long, "Target");
    assert_eq!(e.rendezvous.target, default_target);
    let mut input = test_input();
    input.hits[27] = 1;
    draw(&mut e, input);
    assert!(!e.rendezvous.open());
    assert_eq!(e.craft, original);
    assert_eq!(e.title.text, long);
}

#[test]
fn docking_practice_launches_armed_and_releases_from_the_flight_controls() {
    use crate::{
        Game,
        platform::{Frame, test_input},
    };
    let mut game = Game::default();
    let mut frame = Frame::default();
    let mut press = |g: &mut Game, key: u8| {
        let mut input = test_input();
        input.hits[key as usize] = 1;
        g.render(&input, &mut frame);
    };
    press(&mut game, b'K');
    press(&mut game, b'4');
    assert_eq!(game.editor.rendezvous.mode, Approach::Dock);
    press(&mut game, 13);
    assert!(game.mission().run.sim.dock_telemetry().unwrap().armed);
    press(&mut game, b'H');
    game.mission().advance(0.05);
    assert!(!game.mission().run.sim.dock_telemetry().unwrap().armed);
    press(&mut game, b'H');
    game.mission().advance(30.);
    assert!(game.mission().run.sim.docked());
    press(&mut game, b'H');
    game.mission().advance(1.);
    assert!(!game.mission().run.sim.docked());
}
