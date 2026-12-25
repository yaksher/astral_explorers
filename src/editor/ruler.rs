//! The normal assembly view's projected length ruler. Its complete visible
//! line and plate geometry is independent of the craft once camera and
//! dimensions are fixed. Keep text formatting and ordering in real time.
use super::*;
use crate::platform::Vertex;
use astral_explorers::craft::StackSize;

#[derive(PartialEq, Eq)]
struct Key {
    camera: [u64; 18],
    dimensions: [u32; 2],
    work: [u32; 4],
    transform: [u32; 4],
    scale: u32,
    horizontal: bool,
}

#[derive(Default)]
pub(super) struct Ruler {
    previous: Option<Key>,
    vertices: Vec<Vertex>,
    label: (f32, f32),
    ready: bool,
    #[cfg(test)]
    builds: usize,
    #[cfg(test)]
    force_fresh: bool,
}

impl Ruler {
    pub(super) fn draw(
        &mut self,
        g: &mut Canvas,
        camera: &spatial::Camera,
        work: Rect,
        size: StackSize,
        horizontal: bool,
    ) {
        let height = size.height();
        #[cfg(test)]
        if self.force_fresh {
            let p = fresh(g, camera, work, size, horizontal);
            draw_label(g, p, height);
            return;
        }
        // Small stock craft do not need a retained span. Upper bound the
        // cache to at most 4,096 metre ticks plus the endpoints and plate.
        let label = if (64. ..=4096.).contains(&height) {
            let key = Key {
                camera: camera.projection_bits(),
                dimensions: [size.axial, size.overhang].map(f32::to_bits),
                work: [work.x, work.y, work.w, work.h].map(f32::to_bits),
                transform: g.tr.bits(),
                scale: g.scale.to_bits(),
                horizontal,
            };
            let repeated = self.previous.as_ref() == Some(&key);
            if repeated && self.ready {
                g.f.vertices.extend_from_slice(&self.vertices);
                self.label
            } else {
                let begin = g.f.vertices.len();
                let p = fresh(g, camera, work, size, horizontal);
                self.vertices.clear();
                // A moving camera never has to copy or allocate a retained
                // span. Only retain once two consecutive keys match.
                if repeated {
                    let visible = &g.f.vertices[begin..];
                    self.vertices.reserve_exact(visible.len());
                    self.vertices.extend_from_slice(visible);
                    self.label = p;
                    self.ready = true;
                    #[cfg(test)]
                    {
                        self.builds += 1;
                    }
                } else {
                    self.previous = Some(key);
                    self.ready = false;
                }
                p
            }
        } else {
            if self.previous.is_some() {
                *self = Self::default();
            }
            fresh(g, camera, work, size, horizontal)
        };
        draw_label(g, label, height);
    }
}

fn draw_label(g: &mut Canvas, (x, y): (f32, f32), height: f32) {
    g.center(x, y - 8., 12., WHITE, MONO, format_args!("{height:.2} m"));
}

fn fresh(
    g: &mut Canvas,
    camera: &spatial::Camera,
    work: Rect,
    size: StackSize,
    horizontal: bool,
) -> (f32, f32) {
    let height = size.height();
    // Project each metre separately: the two ends are at different depths
    // while looking down on the vehicle.
    let project = |d| {
        let (x, y) = camera.socket(d);
        if horizontal { x } else { y }
    };
    let (lo, hi) = if horizontal {
        (work.x + 16., work.right() - 16.)
    } else {
        (work.y + 16., work.bottom() - 16.)
    };
    let point = |along, across| {
        if horizontal {
            (along, work.bottom() - 43. - across)
        } else {
            (work.x + 68. + across, along)
        }
    };
    let tip = project(-size.overhang);
    let base = project(size.axial);
    let mut mark = |a, b| {
        g.line(a, b, 2.6, 0x10182188);
        g.line(a, b, 1., 0xe0ebf6bb);
    };
    mark(point(tip.clamp(lo, hi), 0.), point(base.clamp(lo, hi), 0.));
    for t in [tip, base] {
        if (lo..=hi).contains(&t) {
            mark(point(t, -5.), point(t, 10.));
        }
    }
    for metre in 1..height.ceil() as usize {
        let t = project(metre as f32 - size.overhang);
        if (lo..=hi).contains(&t) {
            let tick = if metre % 5 == 0 { 9. } else { 4. };
            mark(point(t, 0.), point(t, tick));
        }
    }
    let (x, y) = point(project(height * 0.5 - size.overhang).clamp(lo, hi), 0.);
    g.rounded(rect(x - 36., y - 13., 72., 26.), 5., 0x101821ef);
    (x, y)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, test_input};

    fn bits(v: &Vertex) -> [u32; 3] {
        [v.x.to_bits(), v.y.to_bits(), v.color]
    }

    #[test]
    #[ignore = "native offscreen ruler capture; set ASTRAL_EDITOR_RULER_CAPTURE"]
    fn civilian_ruler_native_capture() {
        use crate::{Game, ui_scale::UiScale};
        let path = std::env::var("ASTRAL_EDITOR_RULER_CAPTURE").expect("PNG path");
        let horizontal = std::env::var_os("ASTRAL_EDITOR_RULER_HANGAR").is_some();
        let force_fresh = std::env::var_os("ASTRAL_EDITOR_RULER_FRESH").is_some();
        let mut game = Game {
            ui_scale: UiScale::MAX,
            ..Game::default()
        };
        if horizontal {
            game.open_bench(true);
        }
        game.editor
            .replace(Craft::decode(&format!("KSP7 0 Aa{}Da", "Ba".repeat(512))).unwrap());
        game.editor.ruler.force_fresh = force_fresh;
        let mut warm = Frame::default();
        let mut warmed = false;
        assert!(crate::platform::screenshot(
            &path,
            1440,
            900,
            |input, frame| {
                let mut input = input.clone();
                input.dt = 1. / 60.;
                input.mx = 0.;
                input.my = 0.;
                if !warmed {
                    for _ in 0..2 {
                        warm.vertices.clear();
                        warm.thumbnails.begin();
                        game.render(&input, &mut warm);
                        warm.thumbnails.finish();
                    }
                    warmed = true;
                }
                game.render(&input, frame);
            }
        ));
        assert!(warmed);
        if !force_fresh {
            assert!(game.editor.ruler.ready);
            assert_eq!(game.editor.ruler.builds, 1);
        }
    }

    #[test]
    fn retained_ruler_matches_fresh_projection_and_rebuilds_exact_changes() {
        let input = test_input();
        let mut frame = Frame::default();
        let mut g = Canvas::new(&mut frame, &input);
        let mut ruler = Ruler::default();
        let mut size = StackSize {
            axial: 1300.25,
            overhang: 8.75,
        };
        let bay = rect(0., 64., 1340., 742.);
        let work = rect(252., 64., 840., 742.);
        for horizontal in [false, true] {
            let mut orbit = spatial::Orbit::assembly(horizontal);
            for (turn, zoom, width, scale) in [
                (0., 1., 840., 1.2),
                (0.2, 2., 840., 1.2),
                (0.2, 2., 790., 1.2),
                (0.2, 2., 790., 1.),
                (0.2, 2., 790., 1.),
            ] {
                orbit.yaw += turn;
                orbit.zoom = zoom;
                size.axial += 0.25;
                let work = rect(work.x, work.y, width, work.h);
                let camera = BayView::assembly(size).camera(bay, &orbit);
                g.scale = scale;
                g.tr = if scale == 1. {
                    Transform::new(-0., 2., 0.15, 1.)
                } else {
                    Transform::ID
                };
                g.f.vertices.clear();
                let p = fresh(&mut g, &camera, work, size, horizontal);
                let expected: Vec<_> = g.f.vertices.iter().map(bits).collect();
                let previous = ruler.builds;
                for pass in 0..3 {
                    g.f.vertices.clear();
                    g.text_count = 0;
                    ruler.draw(&mut g, &camera, work, size, horizontal);
                    assert!(g.f.vertices.iter().map(bits).eq(expected.iter().copied()));
                    let text = &g.f.texts[0];
                    assert_eq!(text.text, format!("{:.2} m", size.height()));
                    assert_eq!(text.y.to_bits(), ((p.1 - 8.) * g.scale).to_bits());
                    assert_eq!(ruler.builds, previous + usize::from(pass > 0));
                }
            }
        }
        // A tiny craft clears retained data and takes the original path.
        size = StackSize {
            axial: 5.,
            overhang: -0.,
        };
        let camera = BayView::assembly(size).camera(bay, &spatial::Orbit::default());
        ruler.draw(&mut g, &camera, work, size, false);
        assert!(ruler.previous.is_none() && ruler.vertices.is_empty());
    }
}
