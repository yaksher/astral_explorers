use super::*;
use crate::{
    Game, Screen,
    editor::Departure,
    platform::{Frame, Input, measure, test_input},
    ui_scale::UiScale,
};

#[derive(Default)]
struct Rig {
    game: Game,
    frame: Frame,
}

impl Rig {
    fn draw(&mut self, input: Input) {
        self.frame.vertices.clear();
        self.game.render(&input, &mut self.frame);
    }

    fn press(&mut self, k: u8) {
        let mut input = test_input();
        input.hits[k as usize] = 1;
        self.draw(input);
    }

    fn click(&mut self, label: &str) {
        let t = self.frame.texts[..self.frame.active_labels]
            .iter()
            .find(|t| t.text == label)
            .unwrap_or_else(|| panic!("Missing {label}"));
        let mut input = test_input();
        input.pressed = true;
        input.mx = t.x + measure(&t.text, t.size, t.font) * 0.5;
        input.my = t.y + t.size * 0.5;
        self.draw(input);
    }

    fn toggle(&mut self) {
        self.press(27);
        self.click("DEBUG");
        self.click("FREE CAM");
        self.press(27);
    }

    fn view(&self) -> View {
        let camera = match &self.game.screen {
            Screen::Flight(m) => &m.free_cam,
            Screen::Center => &self.game.center.free_cam,
            _ => panic!("Camera input changed screens"),
        };
        camera.live.as_ref().expect("Detached camera").view
    }

    fn lens(&self) -> [f32; 15] {
        self.frame.scene[20..35].try_into().unwrap()
    }

    fn paused_orbit() -> Self {
        let mut ui = Rig::default();
        ui.game.editor.load_jets();
        ui.game.start_flight(Departure::Orbit(Body::Earth));
        ui.press(b'P');
        assert!(ui.game.mission().run.paused());
        ui
    }
}

#[test]
fn campus_detaches_at_the_displayed_zoom_and_returns_from_mars() {
    let mut ui = Rig::default();
    ui.game.ui_scale = UiScale::MIN;
    ui.game.home();
    ui.draw(test_input());
    ui.toggle();
    let initial = ui.view();
    ui.click("EXIT FREE CAM");

    let mut zoom = test_input();
    (zoom.mx, zoom.my, zoom.scroll) = (600., 420., 20.);
    ui.draw(zoom);
    let campus = ui.lens();
    ui.toggle();
    assert_eq!(ui.lens(), campus);
    let near = ui.view();
    assert!(near.speed < initial.speed * 0.5);

    let mut fly = test_input();
    fly.keys[b'W' as usize] = 1;
    fly.hits[b'L' as usize] = 1;
    ui.draw(fly);
    let moved = ui.view().pose;
    assert!((moved.eye - near.pose.eye).dot(near.pose.forward) > 0.);
    ui.press(b'M');
    assert!(ui.view().map);
    assert_eq!(ui.view().pose, moved);
    ui.click("JUMP    J");
    ui.click("Mars");
    ui.draw(test_input());
    let mars = ui.view().pose;
    assert_eq!(mars.body, Body::Mars);
    assert!(mars.eye.normalized().dot(mars.forward) < -0.999999);
    let jumped = ui.lens();
    ui.press(b'M');
    assert!(!ui.view().map);
    assert_eq!(ui.view().pose, mars);
    assert_eq!(ui.lens(), jumped);

    ui.toggle();
    assert!(!ui.game.center.free_cam.enabled());
    assert_eq!(ui.lens(), campus);
    ui.press(b'L');
    assert!(matches!(ui.game.screen, Screen::Flight(_)));
}

#[test]
fn flight_speed_uses_both_range_and_optical_zoom() {
    let mut ui = Rig::paused_orbit();
    ui.game.ui_scale = UiScale::MAX;
    let mut detach = |zoom: f64, scroll: f32| {
        ui.game.mission().camera.set_view("orbital", zoom).unwrap();
        let mut lens = test_input();
        lens.keys[platform::ALT] = 1;
        lens.scroll = scroll;
        ui.draw(lens);
        let attached = ui.lens();
        ui.toggle();
        assert_eq!(ui.lens(), attached);
        let speed = ui.view().speed;
        ui.toggle();
        assert_eq!(ui.lens(), attached);
        speed
    };
    let wide = detach(0.5, 0.);
    let near = detach(2., 0.);
    let narrow = detach(2., -60.);
    assert!((wide / near - 4.).abs() < 1e-6);
    assert!(narrow < near * 0.5);
}

#[test]
fn flight_and_free_map_share_one_eye_without_sending_camera_keys_to_the_ship() {
    let mut ui = Rig::paused_orbit();
    ui.toggle();
    let before = ui.view();
    ui.press(b'4');
    assert!(ui.view().speed > 1e11);
    ui.press(b'1');
    assert_eq!(ui.view().speed, 1.);
    ui.press(b'P');
    let mut reference = ui.game.mission().run.clone();
    assert!(reference.running());
    for i in 0..16 {
        let mut fly = test_input();
        for k in [b'W', b'D', b'E', b'Z', b' ', b'='] {
            fly.keys[k as usize] = 1;
            fly.hits[k as usize] = u8::from(i == 0);
        }
        fly.keys[platform::SHIFT] = 1;
        fly.hits[b'M' as usize] = u8::from(i == 8);
        ui.draw(fly);
        reference.tick();
    }
    let moved = ui.view();
    assert!(moved.map && moved.speed > 1.);
    assert!((moved.pose.eye - before.pose.eye).len() > 1.);
    let actual = &ui.game.mission().run.sim;
    assert_eq!(actual.sample(), reference.sim.sample());
    assert_eq!(actual.stages().len(), reference.sim.stages().len());
    assert_eq!(actual.throttle, reference.sim.throttle);
    assert_eq!(actual.direction(), reference.sim.direction());
    assert_eq!(actual.angular_velocity(), reference.sim.angular_velocity());
    ui.press(b'M');
    assert_eq!(ui.view().pose, moved.pose);
    ui.click("EXIT FREE CAM");
    assert!(!ui.game.mission().free_cam.enabled());
    ui.press(b'M');
    assert_eq!(ui.frame.scene[2], 2.);
}

#[test]
fn detaching_from_the_flight_chart_preserves_its_lens_and_focus() {
    let mut ui = Rig::paused_orbit();
    ui.game.mission().chart.focus_body(Body::Mars);
    ui.press(b'M');
    let (pose, span) = ui.game.mission().chart.last_pose.unwrap();
    assert_eq!(pose.body, Body::Mars);
    ui.toggle();
    assert!(ui.view().map);
    assert_eq!(ui.view().pose, pose);
    assert_eq!(ui.view().speed, 0.25 * span);
    ui.press(b'M');
    assert!(!ui.view().map);
    assert_eq!(ui.view().pose, pose);
    ui.toggle();
    assert_eq!(ui.frame.scene[2], 2.);
    assert_eq!(ui.game.mission().chart.last_pose.unwrap().0, pose);
}

#[cfg(not(metal_host))]
#[test]
#[ignore = "native free camera capture"]
fn capture_free_cam() {
    let scene = std::env::var("ASTRAL_FREE_CAM_CAPTURE").expect("center, system, jump or orbit");
    assert!(matches!(
        scene.as_str(),
        "center" | "system" | "jump" | "orbit"
    ));
    let mut game = Game::default();
    if scene == "center" || scene == "system" {
        game.home();
    } else {
        game.start_flight(Departure::Orbit(Body::Earth));
    }
    let path = format!("target/free-cam-{scene}.png");
    assert!(platform::screenshot(&path, 1440, 900, |input, frame| {
        game.render(input, &mut Frame::default());
        let cam = match &mut game.screen {
            crate::Screen::Center => &mut game.center.free_cam,
            crate::Screen::Flight(m) => &mut m.free_cam,
            _ => unreachable!(),
        };
        cam.set_enabled(true);
        let observer = cam.live.as_mut().unwrap();
        observer.view.map = scene != "center";
        observer.jump = scene == "jump";
        if observer.view.map {
            let mut warm = Frame::default();
            let g = Canvas::scaled(&mut warm, input, game.ui_scale);
            observer
                .view
                .jump(&g, (scene != "system").then_some(Body::Earth));
        }
        game.render(input, frame);
    }));
}

#[test]
fn first_person_looks_without_dragging_and_escape_only_releases_the_mouse() {
    for flight in [false, true] {
        let mut ui = if flight {
            Rig::paused_orbit()
        } else {
            let mut ui = Rig::default();
            ui.game.home();
            ui.draw(test_input());
            ui
        };
        ui.toggle();
        let start = ui.view().pose;
        ui.click("FIRST PERSON");
        assert!(ui.frame.capture_mouse);
        let mut mouse = test_input();
        mouse.mouse_captured = true;
        mouse.mouse_dx = 80.;
        mouse.mouse_dy = 44.;
        mouse.dt = 0.;
        ui.draw(mouse.clone());
        let turned = ui.view().pose;
        assert_eq!(turned.eye, start.eye);
        assert!(turned.forward.dot(start.right) > 0.);
        assert!(turned.forward.dot(start.up) < 0.);
        mouse.mouse_dx = 0.;
        mouse.mouse_dy = 0.;
        mouse.hits[b'M' as usize] = 1;
        ui.draw(mouse.clone());
        assert!(ui.frame.capture_mouse && ui.view().map);
        assert_eq!(ui.view().pose, turned);
        mouse.hits[b'M' as usize] = 0;
        mouse.hits[27] = 1;
        ui.draw(mouse.clone());
        assert!(!ui.frame.capture_mouse);
        assert_eq!(ui.view().pose, turned);
        ui.click("FIRST PERSON");
        mouse.hits[27] = 0;
        mouse.hits[b'J' as usize] = 1;
        ui.draw(mouse);
        assert!(!ui.frame.capture_mouse);
        ui.click("Mars");
        assert_eq!(ui.view().pose.body, Body::Mars);
        ui.toggle();
    }
}

#[test]
fn first_person_map_returns_to_trail_and_eagle_with_data_still_open() {
    for scale in [UiScale::MIN, UiScale::MAX] {
        for eagle in [false, true] {
            let mut ui = Rig::default();
            ui.game.ui_scale = scale;
            if eagle {
                ui.game
                    .enter_flight(crate::mission::Mission::moon_landing(false));
            } else {
                ui.game.open_bench(true);
                let trail = include_str!("../../examples/trail-rover.craft");
                ui.game
                    .editor
                    .replace(astral_explorers::craft::Craft::decode(trail).unwrap());
                ui.game.start_flight(Departure::Runway);
                ui.press(b'P');
            }
            let has = |ui: &Rig, label: &str| {
                ui.frame.texts[..ui.frame.active_labels]
                    .iter()
                    .any(|t| t.text == label)
            };
            ui.press(b'0');
            assert!(has(&ui, "STRUCTURE") && has(&ui, "TURN RATE"));
            let epoch = ui.game.mission().run.sim.time;
            ui.toggle();
            ui.click("FIRST PERSON");
            let mut mouse = test_input();
            mouse.mouse_captured = true;
            mouse.hits[b'M' as usize] = 1;
            mouse.hits[b'0' as usize] = 1;
            ui.draw(mouse);
            assert!(ui.frame.capture_mouse && ui.view().map);
            assert!(!has(&ui, "STRUCTURE") && !has(&ui, "DATA"));
            ui.press(27);
            assert!(!ui.frame.capture_mouse);
            ui.click("EXIT FREE CAM");
            ui.draw(test_input());
            assert!(has(&ui, "STRUCTURE") && has(&ui, "TURN RATE"));
            assert!(ui.game.mission().run.paused());
            assert_eq!(ui.game.mission().run.sim.time, epoch);
        }
    }
}

#[test]
fn first_person_returns_to_drag_on_focus_loss_or_refused_capture() {
    let mut ui = Rig::paused_orbit();
    ui.toggle();
    let pose = ui.view().pose;
    for lost in [false, true] {
        ui.click("FIRST PERSON");
        assert!(ui.frame.capture_mouse);
        let mut input = test_input();
        input.focus_lost = lost;
        input.mouse_dx = 123.;
        ui.draw(input);
        assert!(!ui.frame.capture_mouse);
        ui.draw(test_input());
        assert_eq!(ui.view().pose, pose);
    }
    ui.click("EXIT FREE CAM");
    assert!(!ui.game.mission().free_cam.enabled());
}

#[test]
fn drag_keeps_the_grabbed_ray_under_the_cursor_after_roll_at_both_scales() {
    for scale in [UiScale::MIN, UiScale::MAX] {
        let mut ui = Rig::paused_orbit();
        ui.game.ui_scale = scale;
        ui.draw(test_input());
        ui.toggle();
        let initial = ui.view().pose;
        let mut input = test_input();
        input.keys[b'Q' as usize] = 1;
        input.dt = 0.1;
        ui.draw(input);
        let rolled = ui.view().pose;
        assert_eq!(rolled.eye, initial.eye);
        assert!((rolled.forward - initial.forward).len() < 1e-12);
        assert!(rolled.up.dot(initial.right) < -0.09);
        let mut input = test_input();
        let points = Canvas::layout_scale(&input, scale);
        let start = (1150., 227.);
        (input.mx, input.my) = start;
        input.down = true;
        input.pressed = true;
        ui.draw(input.clone());
        input.pressed = false;
        let ray = rolled.ray(start.0 / points, start.1 / points);
        for (x, y) in [(630., 410.), (172., 670.), (338., 132.)] {
            (input.mx, input.my) = (x, y);
            ui.draw(input.clone());
            let pose = ui.view().pose;
            assert_eq!(pose.eye, rolled.eye);
            assert!((pose.ray(x / points, y / points) - ray).len() < 1e-11);
        }
        for (k, sign) in [(b'X', 1.), (b'Z', -1.)] {
            let before = ui.view().pose;
            let mut input = test_input();
            input.keys[k as usize] = 1;
            ui.draw(input);
            let delta = ui.view().pose.eye - before.eye;
            assert!(delta.normalized().dot(before.up) * sign > 0.999999);
        }
        let before = ui.view().pose;
        let mut input = test_input();
        input.keys[b'Y' as usize] = 1;
        ui.draw(input);
        assert_eq!(ui.view().pose, before);
    }
}

#[test]
fn fine_motion_at_the_pad_stops_on_release_and_scroll_changes_only_speed() {
    let mut ui = Rig::default();
    ui.game.start_flight(Departure::Pad);
    ui.press(b'P');
    ui.toggle();
    let start = ui.view().pose;
    let mut input = test_input();
    input.hits[b'1' as usize] = 1;
    input.keys[platform::CONTROL] = 1;
    input.keys[b'D' as usize] = 1;
    input.dt = 0.1;
    ui.draw(input);
    let moved = ui.view().pose;
    let offset = moved.eye - start.eye;
    assert!((0.004..0.005).contains(&offset.len()));
    assert!(offset.normalized().dot(start.right) > 0.999999);
    let mut input = test_input();
    input.scroll = 5.;
    ui.draw(input);
    assert_eq!(ui.view().speed, 4.);
    assert_eq!(ui.view().pose, moved);
    ui.press(b'M');
    ui.press(b'M');
    assert_eq!(ui.view().pose, moved);
}

#[test]
fn movement_retains_world_focus_and_carries_the_surface_over_time() {
    let mut ui = Rig::default();
    ui.game.home();
    ui.draw(test_input());
    ui.toggle();
    let mut view = ui.view();
    let campus = view.pose;
    let input = test_input();
    let g = Canvas::new(&mut ui.frame, &input);
    view.update(&g, 1234.);
    let angle = Body::Earth.angular_speed() * view.time;
    assert!((view.pose.eye.rotated(Vec3::Z, angle) - campus.eye).len() < 1e-7);
    assert!((view.pose.forward.rotated(Vec3::Z, angle) - campus.forward).len() < 1e-12);
    for body in Body::ORBIT_ORDER {
        view.jump(&g, Some(body));
        let start = view.pose;
        view.pose.translate(start.right, view.time, None);
        assert_eq!(view.pose.body, body);
        assert!((view.pose.eye - start.eye - start.right).len() < 1e-6);
        let center = body.relative_position(Body::Sun, view.time);
        view.pose.eye = view.pose.eye + center;
        view.pose.body = Body::Sun;
        view.pose.rebase(view.time);
        assert_eq!(view.pose.body, body);
        assert!((view.pose.eye - start.eye - start.right).len() < 0.002);
    }
}

#[test]
fn touch_pad_moves_without_turning_the_camera() {
    let mut ui = Rig::paused_orbit();
    ui.toggle();
    let start = ui.view();
    let input = test_input();
    let g = Canvas::scaled(&mut ui.frame, &input, ui.game.ui_scale);
    let key = touch_key(&g, 2);
    let down = platform::TouchEvent {
        id: 7,
        phase: platform::TOUCH_DOWN,
        x: key.cx() * g.scale,
        y: key.cy() * g.scale,
        _reserved: 0,
    };
    ui.game
        .render_with_touches(&input, &mut ui.frame, &[down], Some(7), false);
    let pose = ui.view().pose;
    assert_eq!(pose.forward, start.pose.forward);
    assert!((pose.eye - start.pose.eye).dot(start.pose.forward) > 0.);
}
