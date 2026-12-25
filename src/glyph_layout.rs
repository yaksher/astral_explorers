//! Assemble the HUD's already laid-out labels into atlas triangles.
//! A Host owns this cache and its glyph buffer. Keep exact label stamps
//! so unchanged ranges can remain in place; rebuild the suffix if an
//! edited label changes its number of triangles.
use super::{Glyph, Text, atlas_bytes, glyph};

#[derive(Default)]
struct LabelStamp {
    position: [u32; 3],
    font: u32,
    color: u32,
    text: String,
    end: usize,
}

impl LabelStamp {
    fn position(t: &Text) -> [u32; 3] {
        [t.x.to_bits(), t.y.to_bits(), t.size.to_bits()]
    }

    fn matches(&self, t: &Text) -> bool {
        self.position == Self::position(t)
            && self.font == t.font
            && self.color == t.color
            && self.text == t.text
    }

    fn update(&mut self, t: &Text, end: usize) {
        self.position = Self::position(t);
        self.font = t.font;
        self.color = t.color;
        self.text.clear();
        self.text.push_str(&t.text);
        self.end = end;
    }
}

// The same arithmetic, whitespace and atlas fallback as a fresh layout.
// No rounding of the scale, positions or font metrics.
fn quads(t: &Text, adv: &[f32; 384], mut emit: impl FnMut([Glyph; 6])) {
    let scale = t.size / 48.;
    let mut x = t.x;
    for b in atlas_bytes(&t.text) {
        let i = glyph(b, t.font);
        if b != b' ' {
            let uv = (i % 16, i / 16);
            let make = |u: f32, v: f32| Glyph {
                x: x + (u * 64. - 6.) * scale,
                y: t.y + (v * 72. - 6.) * scale,
                u: (uv.0 as f32 + u) / 16.,
                v: (uv.1 as f32 + v) / 24.,
                color: t.color,
            };
            let (a, b, c, d) = (make(0., 0.), make(1., 0.), make(1., 1.), make(0., 1.));
            emit([a, b, c, a, c, d]);
        }
        x += adv[i] * scale;
    }
}

#[derive(Default)]
pub(super) struct GlyphLayout {
    labels: Vec<LabelStamp>,
}

impl GlyphLayout {
    pub(super) fn populate(&mut self, labels: &[Text], adv: &[f32; 384], glyphs: &mut Vec<Glyph>) {
        let mut start = 0;
        let mut prefix = 0;
        for (t, old) in labels.iter().zip(&mut self.labels) {
            if !old.matches(t) {
                let count = atlas_bytes(&t.text).filter(|&b| b != b' ').count() * 6;
                if count != old.end - start {
                    break;
                }
                // A changed label with the same glyph count cannot shift
                // any later ranges. Replace only this range.
                let mut chunks = glyphs[start..old.end].chunks_exact_mut(6);
                quads(t, adv, |quad| chunks.next().unwrap().copy_from_slice(&quad));
                debug_assert!(chunks.next().is_none());
                old.update(t, old.end);
            }
            start = old.end;
            prefix += 1;
        }
        // The first range whose length changed invalidates the offsets
        // of its suffix. Preserve the aligned prefix and rebuild only
        // the remainder. A shorter label list truncates the glyph list.
        glyphs.truncate(start);
        for (i, t) in labels.iter().enumerate().skip(prefix) {
            quads(t, adv, |quad| glyphs.extend_from_slice(&quad));
            if i == self.labels.len() {
                self.labels.push(LabelStamp::default());
            }
            self.labels[i].update(t, glyphs.len());
        }
        self.labels.truncate(labels.len());
    }
}

#[cfg(any(test, feature = "civilian-profile"))]
fn uncached(labels: &[Text], adv: &[f32; 384], out: &mut Vec<Glyph>) {
    out.clear();
    // The pre-cache implementation, independently retained for the
    // comparisons below. Match every float word, not just visuals.
    for t in labels {
        let scale = t.size / 48.;
        let mut x = t.x;
        for b in atlas_bytes(&t.text) {
            let i = glyph(b, t.font);
            if b != b' ' {
                let uv = (i % 16, i / 16);
                let make = |u: f32, v: f32| Glyph {
                    x: x + (u * 64. - 6.) * scale,
                    y: t.y + (v * 72. - 6.) * scale,
                    u: (uv.0 as f32 + u) / 16.,
                    v: (uv.1 as f32 + v) / 24.,
                    color: t.color,
                };
                let (a, b, c, d) = (make(0., 0.), make(1., 0.), make(1., 1.), make(0., 1.));
                out.extend_from_slice(&[a, b, c, a, c, d]);
            }
            x += adv[i] * scale;
        }
    }
}

#[cfg(any(test, feature = "civilian-profile"))]
fn same(a: &[Glyph], b: &[Glyph]) {
    assert_eq!(a.len(), b.len());
    let bits = |g: &Glyph| {
        [
            g.x.to_bits(),
            g.y.to_bits(),
            g.u.to_bits(),
            g.v.to_bits(),
            g.color,
        ]
    };
    assert!(a.iter().zip(b).all(|(a, b)| bits(a) == bits(b)));
}

/// Optional production CPU diagnostic. Compare the current actual label
/// batch against a fresh old-style layout, before packet submission.
#[cfg(feature = "civilian-profile")]
#[derive(Default)]
pub(super) struct GlyphProbe {
    frame: usize,
    reference: Vec<Glyph>,
}

#[cfg(feature = "civilian-profile")]
impl GlyphProbe {
    pub(super) fn requested() -> Option<Self> {
        std::env::var_os("ASTRAL_EXPLORERS_PROFILE_GLYPHS").map(|_| Self::default())
    }

    pub(super) fn populate(
        &mut self,
        cache: &mut GlyphLayout,
        labels: &[Text],
        adv: &[f32; 384],
        actual: &mut Vec<Glyph>,
    ) {
        use crate::thread_clock::thread_ns;
        let mut ns = [0; 2];
        for variant in if self.frame.is_multiple_of(2) {
            [0, 1]
        } else {
            [1, 0]
        } {
            let start = thread_ns();
            if variant == 0 {
                uncached(labels, adv, &mut self.reference);
                std::hint::black_box(&self.reference);
            } else {
                cache.populate(labels, adv, actual);
                std::hint::black_box(&actual);
            }
            ns[variant] = thread_ns() - start;
        }
        same(&self.reference, actual);
        // Match the production callback diagnostic's 30 warmups.
        if self.frame >= 30 {
            println!(
                "glyph,{},{},{},{},{}",
                self.frame - 30,
                labels.len(),
                actual.len(),
                ns[0],
                ns[1]
            );
        }
        self.frame += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn label(text: &str, font: u32) -> Text {
        Text {
            x: 32.125,
            y: -7.25,
            size: 12.5,
            color: 0xabcdef01,
            font,
            text: text.into(),
        }
    }

    #[test]
    fn catalogue_glyph_fallback_matches_measured_ascii_text() {
        use super::super::{measure, test_input};

        let _ = test_input();
        let adv = std::array::from_fn(|i| 2. + i as f32 * 0.125);
        let mut expected = Vec::new();
        let mut actual = Vec::new();
        let mut cache = GlyphLayout::default();
        for (printed, ascii) in [
            ("5 × F-1", "5 x F-1"),
            ("Rocketdyne F-1 ×5", "Rocketdyne F-1 x5"),
            ("Saturn S-IC · sea level", "Saturn S-IC | sea level"),
            ("MMH / NTO · one nozzle", "MMH / NTO | one nozzle"),
            ("−2–3\u{a0}m 🪐", "-2-3 m ?"),
        ] {
            for font in 0..3 {
                assert_eq!(measure(printed, 48., font), measure(ascii, 48., font));
                let ascii = [label(ascii, font), label("Later label", font)];
                let printed = [label(printed, font), label("Later label", font)];
                uncached(&ascii, &adv, &mut expected);
                cache.populate(&ascii, &adv, &mut actual);
                cache.populate(&printed, &adv, &mut actual);
                same(&expected, &actual);
            }
        }
    }

    #[test]
    fn exact_ranges_survive_label_changes_and_resize() {
        let adv = std::array::from_fn(|i| 2. + i as f32 * 0.125);
        let (mut expected, mut actual) = (Vec::new(), Vec::new());
        let mut cache = GlyphLayout::default();
        let mut check = |labels: &[Text]| {
            uncached(labels, &adv, &mut expected);
            cache.populate(labels, &adv, &mut actual);
            same(&expected, &actual);
        };
        let mut labels = vec![label("Heading 123", 0), label("A B", 1), label("é 9", 2)];
        check(&labels);
        check(&labels);
        // Same count, changed text, color, and position.
        labels[0].text = "Reading 456".into();
        labels[0].color ^= 0xf000;
        labels[1].x = -0.;
        labels[1].y = 0.;
        check(&labels);
        // Position signed zero and font changes must not be hidden by
        // ordinary floating-point equality.
        labels[1].x = 0.;
        labels[1].font = 2;
        labels[2].size *= 1.7;
        check(&labels);
        // Earlier length edits move later glyph ranges. Whitespace-only
        // labels and empty ranges still have their own exact stamps.
        labels[0].text = "".into();
        labels[1].text = " ".repeat(10);
        check(&labels);
        labels.swap(0, 2);
        check(&labels);
        labels.truncate(1);
        check(&labels);
        labels.push(label("UTF-8 🪐\t!", 1));
        labels.push(label("new suffix", 0));
        check(&labels);
        check(&[]);
        check(&labels);
    }

    #[cfg(feature = "civilian-profile")]
    #[test]
    #[ignore = "release diagnostic; matched actual stock label sequences"]
    fn glyph_layout_work() {
        use crate::{
            Game,
            platform::{Frame, Host, Input, test_input},
            thread_clock::thread_ns,
        };
        use astral_explorers::{flight::Body, recording::Session};
        use std::{cell::RefCell, hint::black_box};

        let mut input = test_input();
        input.width = 1440.;
        input.height = 900.;
        let adv = super::super::ADVANCE.get().unwrap();

        for case in ["ground-view", "coast-view", "map-nav", "ascent"] {
            let mut game = Game::default();
            if matches!(case, "coast-view" | "map-nav") {
                game.editor.load_jets();
                game.start_flight(crate::editor::Departure::Orbit(Body::Earth));
            } else {
                game.launch();
            }
            let mut session = Session::unrecorded((*game.mission().run).clone());
            if case == "ascent" {
                session.command(astral_explorers::pilot::Command::Stage);
            }
            if case == "map-nav" {
                game.mission().view = crate::mission::View::Map;
            }
            game.mission().publish_replay(session.run());
            let game = RefCell::new(game);
            let mut host = Host::new(Some(|i: &Input, f: &mut Frame| {
                game.borrow_mut().render(i, f)
            }));

            // Collect a sequence from the real game callbacks. Everything
            // except the label-to-glyph step is outside the matched timers.
            // Exercise changing numeric contents and moving map labels,
            // alongside the stable pad and orbital pilot views.
            let mut frames = Vec::new();
            for i in 0..150 {
                if case == "ascent" {
                    session.tick();
                    game.borrow_mut().mission().publish_replay(session.run());
                }
                let mut input = input.clone();
                if case == "map-nav" {
                    input.keys[if (i / 50) % 2 == 0 {
                        crate::platform::LEFT
                    } else {
                        crate::platform::RIGHT
                    }] = 1;
                    input.keys[if (i / 30) % 2 == 0 { b'=' } else { b'-' } as usize] = 1;
                }
                host.draw(&input);
                let labels = &host.frame.texts[..host.frame.active_labels];
                let mut expected = Vec::new();
                uncached(labels, adv, &mut expected);
                same(&expected, &host.glyphs);
                frames.push(
                    labels
                        .iter()
                        .map(|t| Text {
                            x: t.x,
                            y: t.y,
                            size: t.size,
                            color: t.color,
                            font: t.font,
                            text: t.text.clone(),
                        })
                        .collect::<Vec<_>>(),
                );
            }
            for block in 0..5 {
                let (mut a, mut b) = (Vec::new(), Vec::new());
                let mut cache = GlyphLayout::default();
                for (i, labels) in frames.iter().enumerate() {
                    let mut ns = [0; 2];
                    for variant in if block % 2 == 0 { [0, 1] } else { [1, 0] } {
                        let start = thread_ns();
                        if variant == 0 {
                            uncached(black_box(labels), adv, &mut a);
                            black_box(&a);
                        } else {
                            cache.populate(black_box(labels), adv, &mut b);
                            black_box(&b);
                        }
                        ns[variant] = thread_ns() - start;
                    }
                    same(&a, &b);
                    if i >= 30 {
                        for variant in [0, 1] {
                            println!(
                                "glyph,{case},{block},{variant},{},{},{},{}",
                                i - 30,
                                labels.len(),
                                a.len(),
                                ns[variant]
                            );
                        }
                    }
                }
            }
        }
    }
}
