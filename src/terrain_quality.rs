//! Terrain detail is a visual preference shared by flight, map and track.
use crate::draw::*;

/// The angular size in degrees at which a feature needs a finer mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TerrainQuality(f64);

impl Default for TerrainQuality {
    fn default() -> Self {
        Self(0.5)
    }
}

impl TerrainQuality {
    const OPTIONS: [(Self, &'static str); 4] = [
        (Self(1.2), "Low"),
        (Self(0.8), "Medium"),
        (Self(0.5), "High"),
        (Self(0.35), "Ultra"),
    ];

    pub fn radians(self) -> f64 {
        self.0.to_radians()
    }

    fn parse(value: &str) -> Option<Self> {
        let degrees = value.parse::<f64>().ok()?;
        Self::OPTIONS
            .into_iter()
            .find_map(|(q, _)| (q.0 == degrees).then_some(q))
    }

    pub fn startup() -> Result<Self, &'static str> {
        let Some(value) = std::env::var_os("ASTRAL_EXPLORERS_TERRAIN") else {
            return Ok(Self::default());
        };
        value
            .to_str()
            .and_then(Self::parse)
            .ok_or("ASTRAL_EXPLORERS_TERRAIN expects 1.2, 0.8, 0.5 or 0.35 degrees")
    }
}

pub fn selector(g: &mut Canvas, row: Rect) {
    well(g, row);
    g.txt(row.x + 14., row.y + 14., 12., WHITE, BOLD, "TERRAIN");
    let mut x = row.x + 84.;
    let options = TerrainQuality::OPTIONS.map(|(quality, label)| {
        let button = rect(x, row.y + 5., 62., 34.);
        x = button.right() + 4.;
        if g.clicked(button) {
            g.f.terrain_quality = quality;
        }
        (quality, label, button)
    });
    for (quality, label, button) in options {
        key(g, button, label, g.f.terrain_quality == quality);
    }
    g.center(
        row.cx(),
        row.y + 43.,
        12.,
        MUTED,
        NORMAL,
        "Higher settings show distant terrain in more detail.",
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
    fn terrain_angles_match_captures_and_persist_independently_of_clouds() {
        let mut game = Game::default();
        game.launch();
        let mut escape = test_input();
        escape.hits[27] = 1;
        let mut frame = Frame::default();
        game.render(&escape, &mut frame);
        assert_eq!(frame.terrain_quality.radians(), 0.5_f64.to_radians());
        let clouds = game.clouds;
        let time = game.mission().run.sim.time;
        let click = |frame: &Frame, label: &str| {
            let button = frame.texts[..frame.active_labels]
                .iter()
                .rfind(|t| t.text == label) // Terrain follows Clouds, which also has High.
                .unwrap();
            let mut click = test_input();
            click.mx = button.x + measure(label, button.size, button.font) * 0.5;
            click.my = button.y + button.size * 0.5;
            click.pressed = true;
            click
        };
        game.render(&click(&frame, "GRAPHICS"), &mut frame);
        for (label, value) in [
            ("Low", "1.2"),
            ("Medium", "0.8"),
            ("High", "0.5"),
            ("Ultra", "0.35"),
        ] {
            game.render(&click(&frame, label), &mut frame);
            assert_eq!(TerrainQuality::parse(value), Some(frame.terrain_quality));
            assert_eq!(game.clouds, clouds);
            assert_eq!(game.mission().run.sim.time, time);
        }
        assert_eq!(TerrainQuality::parse("NaN"), None);
        assert_eq!(TerrainQuality::parse("0"), None);
        game.render(&escape, &mut frame);
        let mut map = test_input();
        map.hits[b'M' as usize] = 1;
        game.render(&map, &mut frame);
        assert_eq!(frame.scene[2], 2.);
        assert_eq!(frame.terrain_quality.radians(), 0.35_f64.to_radians());
        game.launch();
        let mut frame = Frame::default();
        game.render(&test_input(), &mut frame);
        assert_eq!(frame.terrain_quality.radians(), 0.35_f64.to_radians());
    }
}
