//! The marker, its label and the matching instrument row share a hit target.
use super::*;

impl Track {
    /// A deep atmospheric pass can hit the surface before turning back up.
    /// Preserve the maneuver's geometric Pe as a map reference in that case.
    /// Never extend a path past an intervening burn or change of primary.
    pub(super) fn periapsis(&self, index: usize) -> Option<Sample> {
        let patch = &self.data.patches[index];
        if let Some(s) = patch.apsides.peri {
            // The forecast has already checked the rotating terrain.
            // A pass over a depression can be below the mean radius.
            let floor = if s.body.has_ocean() {
                0.
            } else {
                s.body.terrain_bounds().0
            };
            return (s.local_radius() >= s.body.radius() + floor).then_some(s);
        }
        if patch.burns == 0 || index + 1 != self.data.patches.len() || self.data.impact.is_none() {
            return None;
        }
        let start = self.data.samples[patch.samples.start];
        let peri = start.conic_periapsis()?;
        // Allow roundoff in the conic of an exactly surface-tangent burn.
        (peri.local_radius() + 1e-7 >= start.body.radius()).then_some(peri)
    }
}

pub(super) struct Pair {
    pub path: Path,
    pub patch: usize,
    pub points: [Option<(Point, Sample)>; 2],
    pub color: Color,
    pub primary: bool,
    pub stationary: bool,
    pub child: bool,
    pub compact: bool,
}

pub(super) fn markers(
    g: &mut Canvas,
    area: Rect,
    tags: &mut Tags,
    sets: &[Pair],
    ship: Option<Point>,
    allow_hover: bool,
) -> Option<map_details::Id> {
    let mut hover = None;
    let mut best = f32::INFINITY;
    for (index, pair) in sets.iter().enumerate() {
        let color = pair.color;
        for (i, point) in pair.points.into_iter().enumerate() {
            let Some((p, event)) = point else { continue };
            // A tangential burn can be the periapsis of both the incoming
            // and outgoing conics. Give their shared point one label and
            // prefer the pair that can show a complete apsidal line.
            if matches!(pair.path, Path::Planned(_))
                && sets.iter().enumerate().any(|(j, other)| {
                    let preferred = match (pair.points[1 - i], other.points[1 - i]) {
                        (Some(_), None) => false,
                        (None, Some(_)) => true,
                        _ => j < index,
                    };
                    preferred
                        && other.path == pair.path
                        && other.points[i].is_some_and(|(q, s)| {
                            s.body == event.body
                                && distance_sq(q, p) < 1.
                                && (s.local() - event.local()).len() < 10.
                        })
                })
            {
                continue;
            }
            let row = apsis_row(g.w, i);
            // At system scale the ship can cover the entire parking orbit.
            // The matching instrument row still reveals the event on demand.
            if pair.compact && !(pair.primary && g.over(row)) {
                continue;
            }
            let near_ship = ship.is_some_and(|s| distance_sq(s, p) < 18. * 18.);
            // Keep labels in the same place as the spacecraft flies past. Its
            // symbol fits inside the larger ring when both points coincide.
            if near_ship {
                g.ring(p.0, p.1, 17., 1.6, color);
            } else {
                let (x, y) = p;
                let sign = if i == 0 { 1. } else { -1. };
                g.circle(x, y, 7., DARK);
                g.triangle(
                    (x, y - sign * 6.),
                    (x - 5., y + sign * 4.),
                    (x + 5., y + sign * 4.),
                    color,
                );
            }
            let caption = if pair.child {
                child_caption(event.body, i, pair.path == Path::Target)
            } else if pair.path == Path::Target {
                ["Tgt Ap", "Tgt Pe"][i]
            } else {
                ["Ap", "Pe"][i]
            };
            let label = tags.callout(g, area, p, caption, color);
            if !allow_hover {
                continue;
            }
            let distance = distance_sq(p, (g.mx, g.my));
            let score = if pair.primary && g.over(row) {
                -2.
            } else if label.is_some_and(|r| g.over(r.inset(-4.))) {
                -1.
            } else if distance <= 19. * 19. && !g.over(map_panel(g.w)) {
                distance
            } else {
                continue;
            };
            if score < best {
                best = score;
                hover = Some((i, event, pair));
            }
        }
    }
    let (i, event, pair) = hover?;
    // Drag can move the next turning point off the original apsidal line.
    // Both events are still valid, but only opposing radii form one axis.
    if pair.stationary
        && let [Some((a, apo)), Some((b, peri))] = pair.points
        && (apo.local().normalized() + peri.local().normalized()).len() <= 1e-9
    {
        apsidal_line(g, tags, a, b);
    }
    Some(map_details::Id::apsis(pair.path, event.body, pair.patch, i))
}

fn child_caption(body: Body, apsis: usize, target: bool) -> &'static str {
    static LABELS: std::sync::LazyLock<[[String; 4]; Body::ALL.len()]> =
        std::sync::LazyLock::new(|| {
            Body::ALL.map(|body| {
                ["Ap", "Pe", "Tgt Ap", "Tgt Pe"].map(|s| format!("{} {s}", body.name()))
            })
        });
    &LABELS[body as usize][apsis + 2 * usize::from(target)]
}

fn apsidal_line(g: &mut Canvas, tags: &Tags, a: Point, b: Point) {
    // Perspective preserves collinearity but not the midpoint. Interpolate
    // between the actual projected apsides, leaving both markers unobscured.
    let (x, y) = (f64::from(a.0), f64::from(a.1));
    let (dx, dy) = (f64::from(b.0) - x, f64::from(b.1) - y);
    let length = dx.hypot(dy);
    if length < 22. {
        return;
    }
    let (u, v) = (dx / length, dy / length);
    let point = |d| ((x + u * d) as f32, (y + v * d) as f32);

    // An endpoint can be far beyond the camera edge. Bound dash count by
    // the screen diagonal even when the map is magnified.
    let (cx, cy) = (f64::from(g.w) * 0.5, f64::from(g.h) * 0.5);
    let center = (cx - x) * u + (cy - y) * v;
    let half = cx.hypot(cy);
    let start = (center - half).max(11.);
    let end = (center + half).min(length - 11.);
    for i in 0..((end - start) / 12.).ceil() as i32 {
        let d = start + f64::from(i) * 12.;
        let mid = point(d + 3.5);
        if !tags.used.iter().any(|r| r.has(mid.0, mid.1)) {
            g.line(point(d), point((d + 7.).min(end)), 1., alpha(GOLD, 162));
        }
    }
}

#[test]
fn compact_readout_rows_reveal_their_own_apsides_at_both_ui_limits() {
    use crate::{
        platform::{Frame, test_input},
        ui_scale::UiScale,
    };
    let mut flight = Flight::try_new(&astral_explorers::craft::Craft::lunar()).unwrap();
    flight.set_autopilot(true);
    flight.launch();
    flight.step(660.);
    let mut chart = Chart::default();
    let mut frame = Frame::default();
    for scale in [UiScale::MIN, UiScale::MAX] {
        for (i, name) in ["APOAPSIS", "PERIAPSIS"].into_iter().enumerate() {
            let mut input = test_input();
            let r = apsis_row(input.width / scale.factor(), i);
            input.mx = r.cx() * scale.factor();
            input.my = r.cy() * scale.factor();
            let mut g = Canvas::scaled(&mut frame, &input, scale);
            chart.draw(&mut g, &flight, false);
            assert!(
                g.f.texts[..g.text_count]
                    .iter()
                    .any(|label| label.text == name)
            );
        }
    }
}
