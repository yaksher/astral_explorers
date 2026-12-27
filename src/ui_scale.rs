//! One scale for HUD geometry, labels, hit testing and the GPU's screen coordinates.
use crate::draw::*;
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

// The versioned record is six bytes at most, allowing generous whitespace.
const MAX_SETTINGS_BYTES: usize = 64;
static NEXT_SETTINGS_TEMP: AtomicU64 = AtomicU64::new(0);

fn regular_or_missing(path: &Path) -> io::Result<bool> {
    match path.symlink_metadata() {
        Ok(meta) if meta.is_file() => Ok(true),
        Ok(_) => Err(io::Error::other("Not a regular UI settings file")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

fn read_scale(path: &Path) -> Option<UiScale> {
    if !regular_or_missing(path).ok()? {
        return None;
    }
    let mut bytes = [0; MAX_SETTINGS_BYTES + 1];
    let mut file = fs::File::open(path).ok()?.take(bytes.len() as u64);
    let mut len = 0;
    while len < bytes.len() {
        match file.read(&mut bytes[len..]) {
            Ok(0) => break,
            Ok(n) => len += n,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        }
    }
    if len > MAX_SETTINGS_BYTES {
        return None;
    }
    UiScale::decode(std::str::from_utf8(&bytes[..len]).ok()?)
}

fn publish_scale(path: &Path, temp: &Path, scale: UiScale) -> io::Result<()> {
    regular_or_missing(path)?;
    let mut file = fs::File::create_new(temp)?;
    let result = (|| {
        writeln!(file, "1 {}", scale.0)?;
        file.sync_all()?;
        // Close before rename, including on platforms with mandatory sharing.
        drop(file);
        regular_or_missing(path)?;
        fs::rename(temp, path)
    })();
    if result.is_err() {
        // Only the temporary entry exclusively created by this call.
        let _ = fs::remove_file(temp);
    }
    result
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct UiScale(u8);

impl Default for UiScale {
    fn default() -> Self {
        Self(100)
    }
}

impl UiScale {
    pub const MIN: Self = Self(70);
    pub const MAX: Self = Self(120);

    // Reserve the 1340 x 850 layout for the largest setting. Even there,
    // the fixed-width toolbars and both side panels have room to fit.
    pub fn factor(self) -> f32 {
        self.0 as f32 / Self::MAX.0 as f32
    }

    fn parse(s: &str) -> Option<Self> {
        let n = s.parse::<u8>().ok()?;
        ((Self::MIN.0..=Self::MAX.0).contains(&n) && n.is_multiple_of(10)).then_some(Self(n))
    }

    fn path() -> io::Result<PathBuf> {
        crate::platform::data_dir()
            .map(|p| p.join("ui.settings"))
            .ok_or_else(|| io::Error::other("No application data folder"))
    }

    fn decode(s: &str) -> Option<Self> {
        Self::parse(s.trim().strip_prefix("1 ")?)
    }

    pub fn startup(interactive: bool) -> Result<Self, &'static str> {
        if let Some(s) = std::env::var_os("ASTRAL_EXPLORERS_UI_SCALE") {
            return s
                .to_str()
                .and_then(Self::parse)
                .ok_or("ASTRAL_EXPLORERS_UI_SCALE expects 70, 80, 90, 100, 110 or 120");
        }
        if interactive && let Ok(path) = Self::path() {
            return Ok(read_scale(&path).unwrap_or_default());
        }
        Ok(Self::default())
    }

    pub fn persist(self) -> io::Result<()> {
        let path = Self::path()?;
        fs::create_dir_all(path.parent().unwrap())?;
        let id = NEXT_SETTINGS_TEMP.fetch_add(1, Ordering::Relaxed);
        let temp = path.with_extension(format!("settings.{}.{id}.tmp", std::process::id()));
        publish_scale(&path, &temp, self)
    }
}

// The current frame keeps its original transform. Apply the change to
// the entire next frame so pressing a button cannot shift its own hit box.
pub fn selector(g: &mut Canvas, row: Rect, compact: bool) {
    let mut x = row.x;
    if compact {
        g.txt(x, row.cy() - 7., 12., MUTED, BOLD, "UI");
        x += 23.;
    } else {
        well(g, row);
        g.txt(x + 14., row.cy() - 7., 12., WHITE, BOLD, "UI SCALE");
        x += 103.;
        if key(
            g,
            rect(row.right() - 88., row.y + 5., 83., 34.),
            "Default",
            false,
        ) {
            g.ui_scale = UiScale::default();
        }
    }
    let h = row.h.min(34.);
    for (dx, label, end, step) in [(0., "-", UiScale::MIN, -10), (92., "+", UiScale::MAX, 10)] {
        let r = rect(x + dx, row.cy() - h * 0.5, 32., h);
        if g.ui_scale == end {
            g.center(r.cx(), r.cy() - 8., 12., DIM, BOLD, label);
        } else if key(g, r, label, false) {
            g.ui_scale.0 = g.ui_scale.0.saturating_add_signed(step);
        }
    }
    let percent = g.ui_scale.0;
    g.center(
        x + 62.,
        row.cy() - 8.,
        13.,
        WHITE,
        MONO,
        format_args!("{percent}%"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Game,
        platform::{Frame, measure, test_input},
    };

    #[test]
    fn scale_file_rejects_invalid_steps_and_unknown_versions() {
        assert_eq!(UiScale::decode("1 80\n"), Some(UiScale(80)));
        for s in ["", "2 80", "1 255", "1 0", "1 95", "1 70 120"] {
            assert!(UiScale::decode(s).is_none());
        }
    }

    fn click(game: &mut Game, frame: &mut Frame, title: &str) {
        game.render(&test_input(), frame);
        let button = frame.texts[..frame.active_labels]
            .iter()
            .skip_while(|t| matches!(game.screen, crate::Screen::Bay) && t.text != "UI")
            .find(|t| t.text == title)
            .unwrap();
        let mut mouse = test_input();
        mouse.mx = button.x + 0.5 * measure(&button.text, button.size, button.font);
        mouse.my = button.y + button.size * 0.5;
        mouse.pressed = true;
        game.render(&mouse, frame);
    }

    #[test]
    fn manual_boarding_is_opt_in_for_launch_enter_and_reset() {
        use crate::Screen;
        use astral_explorers::flight::Status;
        for scale in [UiScale::MIN, UiScale::MAX] {
            let mut game = Game {
                ui_scale: scale,
                ..Game::default()
            };
            let mut frame = Frame::default();
            let mut esc = test_input();
            esc.hits[27] = 1;
            let mut enter = test_input();
            enter.hits[13] = 1;

            click(&mut game, &mut frame, "LAUNCH");
            assert!(game.mission().run.sim.eva().is_none());
            let mut ignite = test_input();
            ignite.hits[32] = 1;
            game.render(&ignite, &mut frame);
            assert_eq!(game.mission().run.sim.status, Status::Flying);
            game.render(&esc, &mut frame);
            click(&mut game, &mut frame, "REVERT TO VAB");

            click(&mut game, &mut frame, "Manual boarding");
            assert!(matches!(game.screen, Screen::Bay));
            game.render(&enter, &mut frame);
            assert!(game.mission().run.sim.eva().is_some());
            game.render(&esc, &mut frame);
            click(&mut game, &mut frame, "REVERT TO LAUNCH");
            let mut walk = test_input();
            walk.keys[b'W' as usize] = 1;
            game.render(&walk, &mut frame);
            assert!(game.mission().run.sim.eva().is_some());
            game.mission().advance(3.2);
            let mut board = test_input();
            board.hits[b'B' as usize] = 1;
            game.render(&board, &mut frame);
            assert!(game.mission().run.sim.eva().is_none());

            game.render(&esc, &mut frame);
            click(&mut game, &mut frame, "REVERT TO VAB");
            click(&mut game, &mut frame, "LAUNCH");
            assert!(game.mission().run.sim.eva().is_some());
            game.render(&esc, &mut frame);
            click(&mut game, &mut frame, "REVERT TO VAB");
            click(&mut game, &mut frame, "Manual boarding");
            game.render(&enter, &mut frame);
            assert!(game.mission().run.sim.eva().is_none());
        }
    }

    #[test]
    fn crew_buttons_toggle_the_cabin_and_require_a_live_flight_for_eva() {
        use crate::spatial::Follow;
        for ui_scale in [UiScale::MIN, UiScale::MAX] {
            let mut game = Game {
                ui_scale,
                ..Game::default()
            };
            let mut frame = Frame::default();
            game.launch();
            for key in [b'F', b'N'] {
                let mut input = test_input();
                input.hits[key as usize] = 1;
                game.render(&input, &mut frame);
            }
            assert!(game.mission().run.sim.eva().is_none());
            assert_eq!(game.mission().camera.mode, Follow::Auto);
            click(&mut game, &mut frame, "CABIN");
            assert_eq!(game.mission().camera.mode, Follow::Cabin);
            click(&mut game, &mut frame, "DATA");
            click(&mut game, &mut frame, "PAUSE");
            click(&mut game, &mut frame, "CABIN");
            assert_eq!(game.mission().camera.mode, Follow::Auto);
            click(&mut game, &mut frame, "EVA");
            assert!(game.mission().run.sim.eva().is_none());
            click(&mut game, &mut frame, "PLAY");
            click(&mut game, &mut frame, "EVA");
            assert!(game.mission().run.sim.eva().is_some());
            let mut board = test_input();
            board.hits[b'B' as usize] = 1;
            game.render(&board, &mut frame);
            assert!(game.mission().run.sim.eva().is_none());

            game.editor.load_jets();
            game.start_flight(crate::Departure::Orbit(
                astral_explorers::flight::Body::Earth,
            ));
            game.mission().run.sim.set_throttle(1.);
            click(&mut game, &mut frame, "EVA");
            assert!(game.mission().run.sim.eva().is_some());
            assert_eq!(game.mission().run.sim.throttle, 0.);
            click(&mut game, &mut frame, "F    ARM CHUTE");
            assert!(game.mission().run.sim.personal_chute().unwrap().armed);
        }
    }

    #[test]
    fn scale_buttons_follow_the_rendered_labels_across_screens() {
        let mut game = Game::default();
        let mut frame = Frame::default();
        for expected in [90, 80, 70, 70] {
            click(&mut game, &mut frame, "-");
            assert_eq!(game.ui_scale, UiScale(expected));
        }
        game.launch();
        let mut esc = test_input();
        esc.hits[27] = 1;
        game.render(&esc, &mut frame);
        click(&mut game, &mut frame, "GRAPHICS");
        for expected in [80, 90, 100, 110, 120, 120] {
            click(&mut game, &mut frame, "+");
            assert_eq!(game.ui_scale, UiScale(expected));
        }
        click(&mut game, &mut frame, "Default");
        assert_eq!(game.ui_scale, UiScale(100));
        click(&mut game, &mut frame, "-");
        click(&mut game, &mut frame, "FLIGHT");
        click(&mut game, &mut frame, "REVERT TO LAUNCH");
        assert!(game.mission().run.sim.eva().is_none());
        let i = test_input();
        game.render(&i, &mut frame);
        assert_eq!(game.ui_scale, UiScale(90));
        let scale = game.ui_scale.factor();
        assert!((frame.scene[80] * scale - i.width * 0.5).abs() < 0.01);
        assert!((frame.scene[81] * scale - (i.height - 119. * scale)).abs() < 0.01);
        assert_eq!(frame.scene[82], 92.);
    }
}

#[cfg(test)]
#[path = "ui_scale_storage_tests.rs"]
mod storage_tests;
