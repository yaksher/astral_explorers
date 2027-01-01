//! Exercise the displayed links through a complete pilot frame. The reference
//! comes from the two current physical slots, independently of load_path.
use super::*;
use crate::{
    platform::{Frame, Input, Text, test_input},
    ui_scale::UiScale,
};
use astral_explorers::{
    craft::Craft,
    flight::{AttachmentLoad, PartPose, Vec3},
    recording::Session,
};

const GEAR: &str = "KSP7 0 AaFaCaFaHa 3,90,0,2,0,0,Ga";
const SIDE: &str = "KSP7 0 AaFaFaFaHa 3,90,0,1,0,0,FaHa";

fn mission(craft: Craft) -> Mission {
    let mut editor = Editor::default();
    editor.replace(craft);
    Mission::new(&editor).unwrap()
}

fn draw(m: &mut Mission, scale: UiScale, mut input: Input) -> Frame {
    input.dt = 0.;
    let mut frame = Frame::default();
    let mut g = Canvas::scaled(&mut frame, &input, scale);
    m.draw(&mut g, 0., &mut None, &mut Default::default());
    g.f.active_labels = g.text_count;
    frame
}

fn labels(frame: &Frame) -> &[Text] {
    &frame.texts[..frame.active_labels]
}

fn find<'a>(frame: &'a Frame, text: &str) -> &'a Text {
    labels(frame)
        .iter()
        .find(|t| t.text == text)
        .unwrap_or_else(|| panic!("missing {text}"))
}

fn click(frame: &Frame, text: &str) -> Input {
    let t = find(frame, text);
    Input {
        mx: t.x + t.size * 0.5,
        my: t.y + t.size * 0.5,
        pressed: true,
        released: true,
        ..test_input()
    }
}

fn saved(m: &Mission) -> Vec<u8> {
    let mut s = Session::unrecorded(m.run.clone());
    s.command(Command::Suspend(true));
    s.snapshot().unwrap()
}

fn glass(frame: &Frame) -> Rect {
    let corners = frame
        .vertices
        .windows(3)
        .find(|v| v[0].color == 0x081820f5 && v[2].color == 0x0a2634ef)
        .expect("instrument glass");
    let (a, b) = (&corners[0], &corners[2]);
    rect(a.x, a.y, b.x - a.x, b.y - a.y)
}

// Recover the viewport from the emitted glass and put each anchor through
// its own member pose, including while the miniature is turned or zoomed.
fn socket(m: &Mission, scale: UiScale, frame: &mut Frame, load: &AttachmentLoad) -> (f32, f32) {
    let f = &m.run.sim;
    let s = scale.factor();
    let field = glass(frame);
    let bounds = rect(field.x / s, field.y / s, field.w / s, field.h / s);
    let [p, q] = load.strut.unwrap_or([load.socket; 2]);
    let [i, j] = load.slots;
    let point = |slot, v| {
        f.part_poses()
            .get(slot)
            .copied()
            .unwrap_or(PartPose::IDENTITY)
            .point(v)
    };
    let joint = (point(i, p) + point(j, q)) * 0.5;
    let before = frame.vertices.len();
    let input = test_input();
    let mut g = Canvas::scaled(frame, &input, scale);
    let projection = damage_shape::draw_camera(
        &mut g,
        f,
        bounds,
        |_| None,
        &f.attachment_loads().collect::<Vec<_>>(),
        &mut Default::default(),
        m.hud.inspection.camera,
    );
    g.f.vertices.truncate(before);
    let (x, y) = projection.project(joint);
    assert!(bounds.has(x, y));
    (x * s, y * s)
}

#[test]
fn loaded_mount_and_residual_wear_follow_the_physical_copy() {
    for scale in [UiScale::MIN, UiScale::MAX] {
        for (design, state, ink) in [(GEAR, "HIGH", AMBER), (SIDE, "YIELD", RED)] {
            let mut m = mission(Craft::decode(design).unwrap());
            let pad = draw(&mut m, scale, test_input());
            draw(&mut m, scale, click(&pad, "STRUCTURE"));
            assert!(m.hud.folded);
            m.run.sim.launch();
            m.advance_preview(0.1);
            let before = saved(&m);
            let mut frame = draw(&mut m, scale, test_input());
            let f = &m.run.sim;
            let ratio = |l: &AttachmentLoad| l.wall_ratio.max(l.fitting_ratio);
            let peak = f
                .attachment_loads()
                .max_by(|a, b| ratio(a).total_cmp(&ratio(b)))
                .unwrap();
            let [i, j] = peak.slots;
            let name = format!("MOUNT {}-{}", i + 1, j + 1);
            assert_eq!(find(&frame, &name).color, ink);
            assert_eq!(find(&frame, state).color, ink);
            assert!(ratio(&peak) >= 0.75 && (ratio(&peak) >= 1.) == (design == SIDE));
            let (x, y) = socket(&m, scale, &mut frame, &peak);
            let white = frame
                .vertices
                .chunks_exact(3)
                .filter(|t| t[0].color == WHITE && (t[0].x - x).hypot(t[0].y - y) < 0.01)
                .count();
            assert!(white >= 24, "missing focus at {name} ({x}, {y})");
            eprintln!(
                "{state} {name} {scale:?} {x:.3} {y:.3} live {:.5} wear {:.5}",
                ratio(&peak),
                peak.damage
            );
            let detail = draw(&mut m, scale, click(&frame, "DATA"));
            find(&detail, "FLIGHT COMPUTER");
            find(&detail, "HOTTEST PART");
            let brief = draw(&mut m, scale, click(&detail, "DATA"));
            find(&brief, &name);
            assert!(!m.hud.data && !m.hud.forces.loads && m.hud.folded);
            assert!(before == saved(&m));
            assert!(Session::from_snapshot(&before).unwrap().snapshot().unwrap() == before);
            if design == SIDE {
                m.run.sim.set_throttle(0.);
                m.advance(0.1);
                let load = m
                    .run
                    .sim
                    .attachment_loads()
                    .find(|l| l.slots == peak.slots)
                    .unwrap();
                eprintln!("unloaded live {:.5} wear {:.5}", ratio(&load), load.damage);
                assert!(ratio(&load) < 0.75 && load.damage >= peak.damage && peak.damage > 0.);
                let mut unloaded = draw(&mut m, scale, test_input());
                let (mx, my) = socket(&m, scale, &mut unloaded, &load);
                draw(
                    &mut m,
                    scale,
                    Input {
                        mx,
                        my,
                        pressed: true,
                        ..test_input()
                    },
                );
                let selected = draw(&mut m, scale, test_input());
                find(&selected, &name);
                let wear = find(&selected, "WEAR");
                let value = format!("{:.0}%", load.damage * 100.);
                assert!(
                    labels(&selected)
                        .iter()
                        .any(|t| t.text == value && t.y > wear.y && (t.x - wear.x).abs() < 30.)
                );
                assert!(m.hud.folded && !m.hud.data);
            }
        }
    }
}

#[test]
fn pointer_picks_the_posed_strut_or_weld_without_data() {
    for (source, kind) in [
        (include_str!("../../examples/struts.craft"), "STRUT"),
        (include_str!("../../examples/tapered-weld.craft"), "WELD"),
    ] {
        for scale in [UiScale::MIN, UiScale::MAX] {
            let design = Craft::decode(source).unwrap();
            // The tapered design has bare contact sites until the user welds one.
            let mut m = mission(if kind == "WELD" {
                design.with_welds(vec![[1, 4]]).unwrap()
            } else {
                design
            });
            let mut frame = draw(&mut m, scale, test_input());
            let f = &m.run.sim;
            let a = f
                .attachment_loads()
                .find(|l| {
                    if kind == "STRUT" {
                        l.strut.is_some()
                    } else {
                        l.weld
                    }
                })
                .unwrap();
            let (mx, my) = socket(&m, scale, &mut frame, &a);
            let [i, j] = a.slots;
            let name = format!("{kind} {}-{}", i + 1, j + 1);
            eprintln!("picked {name} {scale:?} at ({mx:.2}, {my:.2})");
            draw(
                &mut m,
                scale,
                Input {
                    mx,
                    my,
                    pressed: true,
                    ..test_input()
                },
            );
            let picked = draw(&mut m, scale, test_input());
            find(&picked, &name);
            assert!(!m.hud.data && !m.hud.forces.loads);
        }
    }
}

#[test]
fn stall_forces_the_folded_warning_open_without_debug() {
    for scale in [UiScale::MIN, UiScale::MAX] {
        let mut m = Mission::new(&Editor::default()).unwrap();
        m.hud.folded = true;
        let f = &mut m.run.sim;
        f.launch();
        f.set_throttle(0.);
        f.pos = Vec3::Y * (flight::EARTH_RADIUS + 5500.);
        f.vel = f.body.surface_velocity(f.pos) + Vec3::new(140., 170., 0.);
        m.advance(1. / 60.);
        let f = &m.run.sim;
        assert!(f.stalled_fins() != 0 || f.panels_stalled());
        let frame = draw(&mut m, scale, test_input());
        find(&frame, "LIVE");
        find(&frame, "FINS");
        assert_eq!(find(&frame, "STALL").color, RED);
        assert!(!m.hud.data && !m.hud.forces.loads);
    }
}

#[test]
fn compact_program_buttons_leave_steering_in_control() {
    for scale in [UiScale::MIN, UiScale::MAX] {
        let mut editor = Editor::default();
        editor.load_jets();
        let mut m = Mission::new(&editor).unwrap();
        m.run.sim.orbit_test();
        let mut input = test_input();
        let path = b"examples/rcs-slide.pilot";
        input.pilot_path[..path.len()].copy_from_slice(path);
        input.pilot_changed = true;
        let selected = draw(&mut m, scale, input.clone());
        assert!(!m.run.computer().active());
        find(&selected, "File selected");
        input.pilot_changed = false;
        let mut press = click(&selected, "RUN FILE");
        press.pilot_path = input.pilot_path;
        draw(&mut m, scale, press);
        let until = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while !m.run.computer().active() {
            assert!(std::time::Instant::now() < until);
            m.pilot_files(&input);
            std::thread::yield_now();
        }
        m.advance(1. / 60.);
        let running = draw(&mut m, scale, input.clone());
        let title = find(&running, "Program waiting");
        let button = find(&running, "RUN FILE");
        assert!(title.x + crate::platform::measure(&title.text, title.size, title.font) < button.x);
        find(&running, "Steer to take control");
        assert!(!m.hud.data);
        input.keys[b'W' as usize] = 1;
        draw(&mut m, scale, input);
        assert!(!m.run.computer().active());
    }
}

#[test]
fn paused_damage_keeps_data_reversible_at_half_size() {
    use crate::{Game, Screen, platform::test_record};
    use astral_explorers::recording::StrikeSpeed;
    for ui_scale in [UiScale::MIN, UiScale::MAX] {
        let mut game = Game {
            ui_scale,
            screen: Screen::Flight(Box::new(
                Mission::saturn_strike(StrikeSpeed::Mps500, true).unwrap(),
            )),
            ..Default::default()
        };
        let mut input = Input {
            width: 670.,
            height: 425.,
            dt: 0.,
            ..test_input()
        };
        let m = game.mission();
        let before = draw(m, ui_scale, input.clone());
        let mut step = click(&before, "STEP 1 TICK   7");
        step.width = input.width;
        step.height = input.height;
        draw(m, ui_scale, step);
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while m.run.timing.steps == 0 {
            assert!(std::time::Instant::now() < until);
            m.refresh(None);
            std::thread::yield_now();
        }
        assert!(m.run.paused && m.run.sim.collision_count > 0);
        let after = draw(m, ui_scale, input.clone());
        for text in [
            "PAUSED",
            "RESUME    P",
            "STEP 1 TICK   7",
            "HIDE FLASHES  8",
        ] {
            find(&after, text);
        }
        let original = test_record(&mut game, &input);
        input.hits[b'0' as usize] = 1;
        let detailed = test_record(&mut game, &input);
        assert!(game.mission().hud.data);
        let brief = test_record(&mut game, &input);
        assert!(!game.mission().hud.data);
        assert!(original.draws == detailed.draws && original.poses == detailed.poses);
        assert!(brief == original);
        if let Some(out) = std::env::var_os("ASTRAL_STRUCTURE_FRAMES") {
            let tag = if ui_scale == UiScale::MIN {
                "70"
            } else {
                "120"
            };
            for (name, frame) in [("compact", original), ("detailed", detailed)] {
                let path = std::path::Path::new(&out).join(format!("damage-{name}-{tag}.kfr"));
                std::fs::write(path, frame.encode().unwrap()).unwrap();
            }
        }
        assert_eq!(game.mission().run.timing.steps, 1);
    }
}

#[test]
fn hiding_the_cards_releases_their_area_for_camera_drags() {
    for scale in [UiScale::MIN, UiScale::MAX] {
        let mut m = Mission::new(&Editor::default()).unwrap();
        m.run.sim.orbit_test();
        let idle = draw(&mut m, scale, test_input());
        draw(&mut m, scale, click(&idle, "STRUCTURE"));
        let full = draw(&mut m, scale, click(&idle, "DATA"));
        let drag = |m: &mut Mission, mut press: Input| {
            press.down = true;
            press.released = false;
            let start = draw(m, scale, press.clone());
            press.pressed = false;
            press.mx -= 55.;
            let end = draw(m, scale, press);
            draw(m, scale, test_input());
            start.scene[23..26] != end.scene[23..26]
        };
        let points = ["TURN RATE", "FLIGHT COMPUTER"].map(|label| click(&full, label));
        for p in &points {
            assert!(!drag(&mut m, p.clone()));
        }
        let folded = draw(&mut m, scale, click(&full, "DATA"));
        find(&folded, "+  SHOW");
        for p in points {
            assert!(drag(&mut m, p));
        }
    }
}

#[path = "damage_camera_tests.rs"]
mod camera;
