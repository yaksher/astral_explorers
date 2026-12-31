//! Each fixture opens on an assembled design. From there, edit only through
//! desktop input, including catalogue search, camera movement and undo.
use super::*;
use crate::{
    Game,
    platform::{self, Frame, Input},
    ui_scale::UiScale,
};
use astral_explorers::craft::{Instance, WingControl};

type Point = (f32, f32);

struct Bench<'a> {
    game: Game,
    input: Input,
    frame: Frame,
    requested: &'a str,
    image: Option<Frame>,
}

impl<'a> Bench<'a> {
    fn new(craft: Craft, horizontal: bool, input: &Input, requested: &'a str) -> Self {
        let mut b = Self {
            game: Game {
                editor: Editor::with_design(craft, "Workshop", horizontal),
                ui_scale: UiScale::MAX,
                ..Game::default()
            },
            input: Input {
                dt: 1. / 60.,
                ..input.clone()
            },
            frame: Frame::default(),
            requested,
            image: None,
        };
        b.hover((0., 0.));
        b
    }

    fn edit(&self) -> &Editor {
        &self.game.editor
    }

    fn send(&mut self, at: Point, change: impl FnOnce(&mut Input)) {
        let mut input = self.input.clone();
        (input.mx, input.my) = at;
        change(&mut input);
        self.frame.vertices.clear();
        self.frame.thumbnails.begin();
        self.game.render(&input, &mut self.frame);
        self.frame.thumbnails.finish();
    }

    fn record(&mut self, name: &str) {
        if self.requested == name {
            self.image = Some(std::mem::take(&mut self.frame));
        }
    }

    fn hover(&mut self, at: Point) {
        self.send(at, |_| {});
    }

    fn click(&mut self, at: Point) {
        self.send(at, |i| {
            i.pressed = true;
            i.down = true;
        });
        self.send(at, |i| i.released = true);
    }

    fn key(&mut self, k: u8) {
        self.send((0., 0.), |i| i.hits[k as usize] = 1);
    }

    fn labels(&self) -> impl Iterator<Item = &platform::Text> {
        self.frame.texts[..self.frame.active_labels].iter()
    }

    fn label(&self, name: &str) -> Point {
        let t = self.labels().find(|t| t.text == name).unwrap_or_else(|| {
            panic!(
                "missing {name}: {:?}",
                self.labels().map(|t| &t.text).collect::<Vec<_>>()
            )
        });
        (t.x + 3., t.y + 4.)
    }

    fn inspect(&mut self, p: Point, index: usize) {
        self.send(p, |i| i.right_pressed = true);
        assert!(
            self.edit().part_window.is_some(),
            "missed part {index} at {p:?}"
        );
        assert_eq!(self.edit().selected, Some(index));
    }

    fn camera(&self) -> spatial::Camera {
        let area = rect(0., TOP, self.input.width, self.input.height - TOP - FOOT);
        self.edit().view.camera(area, &self.edit().orbit)
    }

    fn orbit(&mut self, yaw: f64, elevation: f64) {
        let o = self.edit().orbit;
        let end = (
            650. + ((o.yaw - yaw) / 0.008) as f32,
            350. + ((elevation - o.elevation) / 0.007) as f32,
        );
        self.send((650., 350.), |i| {
            i.right_pressed = true;
            i.right_down = true;
        });
        self.send(end, |i| i.right_down = true);
        self.hover(end);
    }

    fn find(&mut self, name: &str) {
        self.send((0., 0.), |i| {
            i.hits[b'F' as usize] = 1;
            i.keys[platform::CONTROL] = 1;
        });
        self.send((0., 0.), |i| {
            i.text_edits[..name.len()].copy_from_slice(name.as_bytes());
            i.hits[13] = 1;
        });
        self.hover((0., 0.));
        assert_eq!(self.edit().part_query, name);
    }

    fn cones(&mut self) {
        let hangar = self.edit().is_hangar();
        self.orbit(
            if hangar {
                -std::f64::consts::FRAC_PI_2
            } else {
                0.
            },
            0.,
        );
        self.record("cones");
        // 60 mm tip, 950 mm base, 80% fullness. At 1/4, 1/2 and
        // 3/4 from either tip the radii are 416, 683 and 861 mm.
        // The middle hit misses a straight cone. Each miss is still
        // inside a cylinder with the base diameter.
        for (id, start, sign) in [(0, 0., 1.), (2, 7., -1.)] {
            for (offset, radius) in [(0.5, 0.416), (1., 0.683), (1.5, 0.861)] {
                let depth = start + sign * offset;
                let point = |r| {
                    if hangar {
                        self.camera().project(0., depth, r)
                    } else {
                        self.camera().project(r, depth, 0.)
                    }
                };
                let (inside, outside) = (point(radius - 0.04), point(radius + 0.04));
                self.send(outside, |i| i.right_pressed = true);
                assert!(
                    self.edit().part_window.is_none(),
                    "false hit {id} at {outside:?}"
                );
                self.inspect(inside, id);
                self.key(27);
            }
        }
        assert!(self.edit().undo.is_empty());
    }

    fn stock(&mut self) {
        let initial = self.edit().craft.clone();
        self.inspect(self.camera().socket(2.5), 0);
        self.click(self.label("Top diameter"));
        let (x, y) = self.label("Templates  (m)");
        let values: Vec<_> = self
            .labels()
            .filter(|t| t.x > x && t.x < x + 270. && t.y > y && t.y < y + 40.)
            .filter_map(|t| {
                t.text
                    .parse::<f64>()
                    .ok()
                    .map(|d| (d, (t.x + 3., t.y + 4.)))
            })
            .collect();
        assert_eq!(values.len(), 3, "{values:?}");
        assert_eq!(values[0].0, 2.5);
        self.record("stock");
        self.click(values[1].1);
        let edited = self.edit().craft.config(0).unwrap().tank.unwrap();
        assert_eq!(edited.top_um, (values[1].0 * 1e6).round() as i32);
        assert_eq!(edited.bottom_um, 2_500_000);
        self.key(b'Z');
        assert_eq!(self.edit().craft, initial);
    }

    fn tanks(&mut self) {
        let initial = self.edit().craft.clone();
        let [x, y, z] = self.edit().report.instances()[1].center();
        self.inspect(self.camera().project(x, -y, z), 1);
        self.click(self.label("Top diameter"));
        let exact = self.label("1.112345");
        self.record("diameters");
        self.click(exact);
        let first = self.edit().craft.clone();
        assert_eq!(first.config(1).unwrap().tank.unwrap().top_um, 1_112_345);
        self.click(self.label("Bottom diameter"));
        self.click(self.label(">"));
        self.click(self.label("1.905"));
        let fitted = self.edit().craft.clone();
        let shape = fitted.config(1).unwrap().tank.unwrap();
        assert_eq!((shape.top_um, shape.bottom_um), (1_112_345, 1_905_000));
        assert_eq!(self.labels().filter(|t| t.text == "Matched").count(), 2);
        self.record("matched");
        assert_eq!(self.edit().undo.len(), 2);
        for (key, expected) in [
            (b'Z', &first),
            (b'Z', &initial),
            (b'Y', &first),
            (b'Y', &fitted),
        ] {
            self.key(key);
            assert_eq!(&self.edit().craft, expected);
        }
        assert_eq!(Craft::decode(&fitted.encode()).unwrap(), fitted);
        let yaw = self.edit().orbit.yaw;
        self.orbit(yaw, 0.55);
        self.record("tanks");
        self.orbit(yaw, -0.55);
        self.record("base");
    }

    fn panel(&self, v: Instance, chord_at: f64) -> Point {
        let wing = v.wing.unwrap();
        let t = 0.7;
        let chord = wing.root() * (1. - t) + wing.tip() * t;
        let y = ((0.5 - chord_at) * chord - t * wing.sweep_offset()) as f32;
        let z = ((t - 0.5) * wing.span()) as f32;
        let [x, y, z] = v.point([0., y - 0.5 * v.height(), z]);
        self.camera().project(x, -y, z)
    }

    fn braces(&mut self) {
        let original = self.edit().craft.clone();
        let hangar = self.edit().is_hangar();
        if hangar {
            self.orbit(-1.36, 1.45);
        } else {
            self.orbit(0., 0.);
        }
        self.find("Rigid strut");
        self.click((20., 380.)); // Structural tab
        self.label("Structural");
        self.label("Rigid strut");
        self.record("structural");
        self.click((83., 148.));
        self.label("Symmetry on");
        let parts = self.edit().report.instances();
        let [x, y, z] = parts[1].center();
        let body = self.camera().project(x, -y, z);
        let fixed = self.panel(parts[4], 0.35);
        let other = self.panel(parts[5], 0.35);
        let flap = self.panel(parts[4], 0.88);
        let fin = self.panel(parts[6], 0.5);
        for (at, id) in [(flap, 4), (fin, 5), (fixed, 4), (other, 4)] {
            let mut input = self.input.clone();
            (input.mx, input.my) = at;
            let camera = self.camera();
            let mut g = Canvas::scaled(&mut self.frame, &input, UiScale::MAX);
            assert_eq!(camera.pick(&mut g), Some(id), "panel ray {at:?}");
        }
        for at in [flap, fin] {
            self.click(at);
            self.label("Click the X to remove a strut");
        }
        self.click(body);
        for at in [flap, fin] {
            self.click(at);
            self.label("Esc   Cancel first end");
            assert_eq!(self.edit().craft, original);
        }
        self.hover(fixed);
        self.label("2 struts");
        self.record("preview");
        self.click(fixed);
        let installed = self.edit().craft.clone();
        assert_eq!(self.edit().undo.len(), 1);
        assert_eq!(installed.struts().len(), 2);
        assert_eq!(Craft::decode(&installed.encode()).unwrap(), installed);
        let parts = self.edit().report.instances();
        for (i, brace) in installed.struts().iter().enumerate() {
            assert_eq!(brace.slots, [1, 4 + i]);
            let [_, foot] = brace.points(parts);
            let socket = self.frame.model.strut_shafts[i].ends[1];
            assert!(
                (socket.z - foot.z - 0.125).abs() < 0.003,
                "raised wing fitting {i}"
            );

            let (x, y) = self
                .camera()
                .project(foot.x as f32, -foot.y as f32, foot.z as f32);
            if i == 0 {
                assert!((x - fixed.0).hypot(y - fixed.1) < 0.1);
            }
        }
        let [_, left] = installed.struts()[0].points(parts);
        let [_, right] = installed.struts()[1].points(parts);
        assert!((left.x + right.x).abs() < 1e-5);
        assert!((left.y - right.y).abs() < 1e-5 && (left.z - right.z).abs() < 1e-5);
        let [a, b] = self.frame.model.strut_shafts[1].ends;
        let mid = (a + b) * 0.5;
        let at = self
            .camera()
            .project(mid.x as f32, -mid.y as f32, mid.z as f32);
        self.hover(at);
        self.label("Click to remove");
        self.label("2 struts");
        self.record("removal");
        self.click(at);
        assert_eq!(self.edit().craft, original);
        self.key(b'Z');
        assert_eq!(self.edit().craft, installed);
        self.send(at, |i| {
            i.hits[platform::OPTION_CLICK] = 1;
            i.pressed = true;
            i.released = true;
        });
        assert_eq!(self.edit().craft.struts(), &installed.struts()[..1]);
        self.key(b'Z');
        assert_eq!(self.edit().craft, installed);
        self.key(b'Y');
        assert_eq!(self.edit().craft.struts(), &installed.struts()[..1]);
        self.key(b'Z');
        self.click(at);
        assert_eq!(self.edit().craft, original);
        self.click(fixed);
        self.click(body);
        assert_eq!(self.edit().craft, installed);
        self.key(b'L');
        self.hover((0., 0.));
        self.record("wings");
        self.inspect(other, 4);
        self.label("LINKED  2x");
        let (x, y) = self.label("Span");
        let plus = self
            .labels()
            .find(|t| t.text == "+" && t.x > x && t.y > y && t.y < y + 40.)
            .map(|t| (t.x + 3., t.y + 4.))
            .unwrap();
        self.click(plus);
        for wing in &self.edit().report.instances()[4..6] {
            assert_eq!(wing.wing.unwrap().span_cm, 776);
        }
        assert_eq!(self.edit().craft.struts().len(), 2);
        self.record("linked");
        self.key(b'Z');
        assert_eq!(self.edit().craft, installed);
        self.click(other);
        assert_eq!(
            self.edit().grip.as_ref().map(|g| g.source),
            Some(Source::Existing(4))
        );
        self.key(127);
        assert_eq!(
            self.edit().craft,
            original.remove_selection(4, false).unwrap()
        );
        self.key(b'Z');
        assert_eq!(self.edit().craft, installed);
    }

    fn placement(&mut self, blocked: bool) {
        let original = self.edit().craft.clone();
        self.find(if blocked { "Gyro XL" } else { "2.5 m upper" });
        self.click((83., 148.));
        assert!(self.edit().grip.is_some());
        if self.edit().tools.mirror {
            self.key(9);
        }
        for _ in 0..4 {
            self.key(b'X');
        }
        let [x, y, z] = self.edit().report.instances()[0].center();
        let wall = self.camera().project(x, -y, z);
        self.hover(wall);
        assert_eq!(self.edit().craft, original);
        if blocked {
            self.label("Parts overlap");
            assert_eq!(self.frame.scene[11], BLOCKED as f32);
            self.record("blocked");
            self.click(wall);
            assert!(self.edit().grip.is_some() && self.edit().undo.is_empty());
            self.key(b'X');
        } else {
            assert!(self.labels().any(|t| t.text.starts_with("Tank weld")));
            self.record("weld");
        }
        self.click(wall);
        assert!(self.edit().grip.is_none());
        assert_eq!(self.edit().craft.count(), if blocked { 2 } else { 9 });
        if !blocked {
            assert_eq!(self.edit().report.tank_welds.len(), 8);
        }
        self.key(b'Z');
        assert_eq!(self.edit().craft, original);
    }
}

fn run(input: &Input, hangar: bool, name: &str) -> Option<Frame> {
    let design = match name {
        "cones" => concat!(
            "KSP24 0 0 ~031Ba[0.12:1.9:2:M:100:80:0:0]",
            "~02D2a[1.9:1.9:3:F:100:0:0:0]~031Ca[1.9:0.12:2:M:100:80:0:0]"
        ),
        "tanks" | "base" | "diameters" | "matched" => {
            "KSP15 0 ~02AFa[0.5:1.112345:1.4:M]~02AFa[1.25:2.45:1.5:M]~02AFa[1.905:2.15:1.6:M]"
        }
        "stock" | "weld" => "KSP7 0 ~02AFa",
        "blocked" => "KSP7 0 Fa",
        _ => include_str!("../../examples/aileron-jet.craft"),
    };
    let mut craft = Craft::decode(design).unwrap();
    if let Some(mut cfg) = craft.config(4) {
        let w = cfg.wing.as_mut().unwrap();
        assert_eq!(w.control, WingControl::Aileron);
        w.sweep_deg = 15;
        craft.set_config(4, cfg).unwrap();
    }
    let mut b = Bench::new(craft, hangar, input, name);
    match name {
        "cones" => b.cones(),
        "stock" => b.stock(),
        "tanks" | "base" | "diameters" | "matched" => b.tanks(),
        "weld" | "blocked" => b.placement(name == "blocked"),
        _ => b.braces(),
    }
    b.image
}

#[test]
fn curved_nose_and_reversed_spike_hit_and_miss_in_both_rooms() {
    for horizontal in [false, true] {
        run(&platform::test_input(), horizontal, "cones");
    }
}

#[test]
fn installed_diameters_fit_both_tank_ends_in_both_rooms() {
    for horizontal in [false, true] {
        run(&platform::test_input(), horizontal, "stock");
        run(&platform::test_input(), horizontal, "tanks");
    }
}

#[test]
fn swept_skin_accepts_both_pick_orders_but_no_moving_panels() {
    for horizontal in [false, true] {
        run(&platform::test_input(), horizontal, "wings");
    }
}

#[test]
fn searched_tiles_preview_overlaps_and_welds_in_both_rooms() {
    for horizontal in [false, true] {
        for name in ["weld", "blocked"] {
            run(&platform::test_input(), horizontal, name);
        }
    }
}
