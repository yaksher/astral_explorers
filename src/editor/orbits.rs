//! Launch a circular orbit test without changing the assembly or its history.
use super::*;

pub(super) fn hint(g: &mut Canvas, button: Rect) {
    let r = rect(button.right() - 252., TOP + 6., 252., 52.);
    panel(g, r);
    g.txt(r.x + 12., r.y + 7., 13., GOLD, BOLD, "Click to orbit Vale");
    g.txt(
        r.x + 12.,
        r.y + 27.,
        12.,
        WHITE,
        NORMAL,
        "Right-click or Shift+I to choose a world",
    );
}

fn destination(g: &mut Canvas, row: Rect, body: Body) -> bool {
    let planet = body.parent() == Some(Body::Solis);
    let clicked = key(g, row, "", false);
    let x = row.x + if planet { 20. } else { 42. };
    let y = row.cy();
    let [r, green, b] = body.color().map(|c| (c * 255.).round() as u8);
    let color = u32::from_be_bytes([r, green, b, 255]);
    if !planet {
        g.line((x - 22., row.y + 4.), (x - 22., y), 1., DIM);
        g.line((x - 22., y), (x - 11., y), 1., DIM);
    }
    let radius = if planet { 8. } else { 5. };
    g.circle(x, y, radius, mix(color, BLACK, 0.36));
    g.circle(x - 0.16 * radius, y - 0.16 * radius, 0.8 * radius, color);
    let ink = if g.over(row) { GOLD } else { WHITE };
    g.txt(
        x + 17.,
        y - 8.,
        14.,
        ink,
        if planet { BOLD } else { NORMAL },
        body.name(),
    );
    let air = row.right() - 105.;
    if body.atmosphere() > 0. {
        g.right(
            air,
            y - 8.,
            13.,
            BLUE,
            MONO,
            format_args!("{} km", body.atmosphere() / 1000.),
        );
    } else {
        g.right(air, y - 7., 12., STEEL, NORMAL, "Vacuum");
    }
    g.right(
        row.right() - 14.,
        y - 8.,
        13.,
        MINT,
        MONO,
        format_args!("{} km", body.test_altitude() / 1000.),
    );
    clicked
}

impl Editor {
    pub(crate) fn open_orbits(&mut self) {
        self.orbit_page = Some(0);
    }

    pub(super) fn draw_orbits(
        &mut self,
        g: &mut Canvas,
        time: f32,
        page: usize,
    ) -> Option<Destination> {
        let bay = rect(0., TOP, g.w, g.h - TOP - FOOT);
        g.scene(0, bay, time);
        self.view
            .draw_assembly(g, bay, &self.orbit, &self.craft, &self.report);
        rails(g);
        g.txt(
            26.,
            21.,
            16.,
            WHITE,
            BOLD,
            "VEHICLE ASSEMBLY    /    ORBIT TEST",
        );
        g.right(g.w - 28., 21., 16., MINT, BOLD, &self.title.text);

        // Walk the map's orbital order so each moon follows its planet.
        let worlds = &Body::ORBIT_ORDER[1..];
        // Keep hit targets readable when a larger catalog needs more pages.
        let available = bay.h - 130.;
        let rows = ((available / 29.) as usize).clamp(1, worlds.len());
        let pages = worlds.len().div_ceil(rows);
        let page = page.min(pages - 1);
        let pitch = (available / rows as f32).min(35.);
        let h = 104. + pitch * rows as f32;
        let r = rect(g.w - 418., bay.cy() - 0.5 * h, 390., h);
        panel(g, r);
        let x = r.x + 18.;
        let right = r.right() - 14.;
        g.txt(x, r.y + 15., 18., WHITE, BOLD, "Choose a world");
        g.txt(
            x,
            r.y + 47.,
            13.,
            WHITE,
            NORMAL,
            "Click to enter orbit. The first stage fires immediately.",
        );
        let back = key(
            g,
            rect(right - 95., r.y + 9., 95., 32.),
            "Back    Esc",
            false,
        );
        if pages > 1 {
            let y = r.y + 9.;
            if key(g, rect(x + 144., y, 32., 32.), "<", false) || g.hit(b'[') {
                self.orbit_page = Some((page + pages - 1) % pages);
            }
            g.center(
                x + 198.,
                y + 8.,
                13.,
                WHITE,
                MONO,
                format_args!("{}/{}", page + 1, pages),
            );
            if key(g, rect(x + 221., y, 32., 32.), ">", false) || g.hit(b']') {
                self.orbit_page = Some((page + 1) % pages);
            }
        }
        let top = r.y + 71.;
        g.txt(x, top, 11., STEEL, BOLD, "DESTINATION");
        g.right(right - 105., top, 11., STEEL, BOLD, "ATMOSPHERE");
        g.right(right - 14., top, 11., STEEL, BOLD, "ORBIT");
        if back || g.hit(27) {
            self.orbit_page = None;
            return None;
        }
        for (i, &body) in worlds.iter().skip(page * rows).take(rows).enumerate() {
            let row = rect(
                r.x + 14.,
                top + 18. + pitch * i as f32,
                r.w - 28.,
                pitch - 2.,
            );
            if destination(g, row, body) {
                self.orbit_page = None;
                return Some(Destination::Flight(Departure::Orbit(body)));
            }
        }
        None
    }
}

#[test]
fn orbit_shortcuts_and_world_rows_preserve_the_assembly() {
    use crate::mission::Mission;
    use crate::platform::{Frame, Input, SHIFT, test_input};
    let mut editor = Editor::default();
    editor.load_jets();
    let design = editor.craft.encode();
    let mut draw = |input: Input| {
        let mut frame = Frame::default();
        let action = editor.draw(&mut Canvas::new(&mut frame, &input), 0.);
        (action, frame)
    };
    let mut key = test_input();
    key.hits[b'I' as usize] = 1;
    let (action, frame) = draw(key.clone());
    assert!(matches!(
        action,
        Some(Destination::Flight(Departure::Orbit(Body::Vale)))
    ));
    let orbit = frame.texts.iter().find(|t| t.text == "I   Orbit").unwrap();
    let mut mouse = Input {
        mx: orbit.x + 5.,
        my: orbit.y + 6.,
        ..test_input()
    };
    let (_, hover) = draw(mouse.clone());
    assert!(hover.texts.iter().any(|t| t.text.contains("Shift+I")));
    mouse.right_pressed = true;
    assert!(draw(mouse).0.is_none());
    let (_, menu) = draw(test_input());
    assert!(menu.texts.iter().any(|t| t.text == "Choose a world"));
    assert!(!menu.texts.iter().any(|t| t.text == Body::Solis.name()));
    let mut escape = test_input();
    escape.hits[27] = 1;
    assert!(draw(escape).0.is_none());
    assert!(editor.orbit_page.is_none());

    key.keys[SHIFT] = 1;
    for &body in &Body::ORBIT_ORDER[1..] {
        let mut output = Frame::default();
        assert!(
            editor
                .draw(&mut Canvas::new(&mut output, &key), 0.)
                .is_none()
        );
        assert_eq!(editor.orbit_page, Some(0));
        let click = loop {
            let mut frame = Frame::default();
            editor.draw(&mut Canvas::new(&mut frame, &test_input()), 0.);
            if let Some(label) = frame.texts.iter().find(|t| t.text == body.name()) {
                assert!(label.y > TOP && label.y + label.size < key.height - FOOT);
                break Input {
                    pressed: true,
                    mx: label.x + 4.,
                    my: label.y + 5.,
                    ..test_input()
                };
            }
            let mut next = test_input();
            next.hits[b']' as usize] = 1;
            editor.draw(&mut Canvas::new(&mut frame, &next), 0.);
            assert_ne!(editor.orbit_page, Some(0), "missing {body:?}");
        };
        let Some(Destination::Flight(start)) =
            editor.draw(&mut Canvas::new(&mut Frame::default(), &click), 0.)
        else {
            panic!("could not select {body:?}");
        };
        let mission = Mission::depart(&editor, start, false).unwrap();
        let flight = &mission.run.sim;
        assert_eq!(flight.body, body);
        let radius = (flight.pos - body.position(flight.time)).len();
        assert!((radius - body.radius() - body.test_altitude()).abs() < 0.001);
        assert!(editor.orbit_page.is_none());
        assert_eq!(editor.craft.encode(), design);
    }
}
