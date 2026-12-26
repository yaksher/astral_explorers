//! One pause menu for the space center and flight. Only the session
//! controls and any live network status depend on the current location.
use crate::{clouds::CloudQuality, draw::*, frame_stats::FrameStats, graphics};

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Tab {
    #[default]
    Session,
    Graphics,
    Debug,
}

#[derive(Clone, Copy)]
pub(crate) enum Location {
    Center,
    Flight,
    NetworkFlight,
}

#[derive(Default, Clone, Copy)]
pub(crate) struct Overlays {
    pub loads: bool,
    pub aero: bool,
}

// Reserve the tallest page so the tabs stay under the pointer across changes.
// Return the content area for location-specific actions, or None on close.
pub(crate) fn draw(
    g: &mut Canvas,
    tab: &mut Tab,
    location: Location,
    clouds: &mut CloudQuality,
    overlays: &mut Overlays,
    free_cam: &mut crate::free_cam::FreeCam,
    frame_stats: &mut Option<FrameStats>,
) -> Option<Rect> {
    let network = matches!(location, Location::NetworkFlight);
    let banner = if network { 80. } else { 0. };
    let height = 114. + graphics::HEIGHT + banner;
    let r = rect(g.w * 0.5 - 204., (g.h - height) * 0.5, 408., height);
    let x = r.x + 19.;
    let w = r.w - 38.;
    let width = (w - 12.) / 3.;
    let button = |i| rect(x + i * (width + 6.), r.y + 53., width, 33.);
    let session = if matches!(location, Location::Center) {
        "WORLD"
    } else {
        "FLIGHT"
    };
    let tabs = [
        (Tab::Session, session, button(0.)),
        (Tab::Graphics, "GRAPHICS", button(1.)),
        (Tab::Debug, "DEBUG", button(2.)),
    ];
    for (page, _, area) in tabs {
        if g.clicked(area) {
            *tab = page;
        }
    }
    g.fill(rect(0., 0., g.w, g.h), 0x040c1588);
    let h = match tab {
        Tab::Graphics => graphics::HEIGHT,
        Tab::Debug => 238.,
        Tab::Session if network => 182.,
        Tab::Session => 169.,
    };
    panel(g, rect(r.x, r.y, r.w, 114. + h + banner));
    g.txt(x, r.y + 21., 15., WHITE, BOLD, "PAUSE MENU");
    if key(
        g,
        rect(r.right() - 159., r.y + 14., 140., 30.),
        "CLOSE MENU    ESC",
        false,
    ) {
        return None;
    }
    for (page, label, area) in tabs {
        key(g, area, label, *tab == page);
    }
    let body = rect(x, r.y + 96. + banner, w, h);
    match tab {
        Tab::Graphics => graphics::settings(g, body, clouds),
        Tab::Debug => {
            let row = |y| rect(x, body.y + y, w, 44.);
            overlays.loads = toggle(
                g,
                row(0.),
                "STRUCTURAL LOADS   3",
                overlays.loads,
                Some(b'3'),
            );
            overlays.aero = toggle(g, row(52.), "AERO FORCES   4", overlays.aero, Some(b'4'));
            let on = frame_stats.is_some();
            if toggle(g, row(104.), "FRAME STATS   F", on, Some(b'F')) != on {
                *frame_stats = (!on).then(FrameStats::new);
            }
            let enabled = toggle(g, row(156.), "FREE CAM", free_cam.enabled(), None);
            free_cam.set_enabled(enabled);
            g.center(
                r.cx(),
                body.y + 217.,
                13.,
                MUTED,
                NORMAL,
                "Free cam detaches here. Close the menu to fly.",
            );
        }
        Tab::Session => {}
    }
    Some(body)
}

#[cfg(test)]
#[test]
fn center_and_flight_share_pause_controls_and_block_input_behind_them() {
    use crate::{
        Game, Screen,
        platform::{Frame, measure, test_input},
        ui_scale::UiScale,
    };
    let has = |frame: &Frame, label: &str| {
        frame.texts[..frame.active_labels]
            .iter()
            .any(|t| t.text == label)
    };
    let press = |game: &mut Game, f: &mut Frame, k: u8| {
        let mut input = test_input();
        input.hits[k as usize] = 1;
        game.render(&input, f);
    };
    let click = |game: &mut Game, f: &mut Frame, label: &str| {
        let t = f.texts[..f.active_labels]
            .iter()
            .find(|t| t.text == label)
            .unwrap_or_else(|| panic!("Missing {label}"));
        let mut input = test_input();
        input.pressed = true;
        input.mx = t.x + measure(&t.text, t.size, t.font) * 0.5;
        input.my = t.y + t.size * 0.5;
        game.render(&input, f);
    };
    for scale in [UiScale::MIN, UiScale::MAX] {
        let mut game = Game {
            ui_scale: scale,
            ..Game::default()
        };
        game.home();
        let mut f = Frame::default();
        press(&mut game, &mut f, 27);
        assert!(matches!(game.screen, Screen::Center));
        assert!(has(&f, "PAUSE MENU") && has(&f, "RESUME") && has(&f, "MAIN MENU"));
        assert!(!has(&f, "New World") && !has(&f, "VAB"));
        let before = game.center.touch_camera_values();
        let mut behind = test_input();
        behind.scroll = 4.;
        behind.pressed = true;
        behind.mx = 10.;
        behind.my = 550.;
        behind.hits[b'L' as usize] = 1;
        game.render(&behind, &mut f);
        assert!(matches!(game.screen, Screen::Center));
        assert_eq!(game.center.touch_camera_values(), before);
        click(&mut game, &mut f, "GRAPHICS");
        click(&mut game, &mut f, "Fast");
        assert_eq!(f.scene[18], 1.);
        click(&mut game, &mut f, "DEBUG");
        click(&mut game, &mut f, "STRUCTURAL LOADS   3");
        click(&mut game, &mut f, "AERO FORCES   4");
        let positions = |f: &Frame| {
            [
                "GRAPHICS",
                "DEBUG",
                "STRUCTURAL LOADS   3",
                "AERO FORCES   4",
                "FRAME STATS   F",
            ]
            .map(|label| {
                let t = f.texts[..f.active_labels]
                    .iter()
                    .find(|t| t.text == label)
                    .unwrap();
                (t.x, t.y, t.size)
            })
        };
        let center = positions(&f);
        press(&mut game, &mut f, 27);
        assert!(game.center.pause.is_none() && has(&f, "VAB"));
        click(&mut game, &mut f, "Menu   Esc");
        click(&mut game, &mut f, "RESUME");
        assert!(game.center.pause.is_none());
        press(&mut game, &mut f, b'L');
        assert!(game.mission().overlays().aero && game.mission().overlays().loads);
        press(&mut game, &mut f, 27);
        assert!(has(&f, "PAUSE MENU") && has(&f, "RETURN TO SPACE CENTER"));
        assert_eq!(f.scene[18], 1.);
        click(&mut game, &mut f, "DEBUG");
        assert_eq!(center, positions(&f));
    }
}
