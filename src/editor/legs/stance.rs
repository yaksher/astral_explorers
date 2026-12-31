//! A top view perpendicular to gravity. Keep contact sites in metres
//! relative to the centre of mass until drawing the finished polygon.
use super::*;
use astral_explorers::flight::gear::GearFootprint;

pub(super) const HEIGHT: f32 = 333.;
const EDGE: Color = 0xff9666ff;
const EPS: f64 = 1e-5; // Below the ground skin, above roundoff of ordinary f32 mounts.

#[derive(Clone, Copy, Debug, Default)]
struct Point {
    x: f64,
    y: f64,
    slot: usize,
    unit: u8,
}

impl Point {
    fn id(self) -> (usize, u8) {
        (self.slot, self.unit)
    }

    fn distance(self, b: Self) -> f64 {
        (self.x - b.x).hypot(self.y - b.y)
    }

    // Signed perpendicular distance to the directed support line.
    fn side(self, b: Self, p: Self) -> f64 {
        ((b.x - self.x) * (p.y - self.y) - (b.y - self.y) * (p.x - self.x)) / self.distance(b)
    }
}

// Monotone chains. Keep only extreme sites on a straight edge, with a
// deterministic witness when two physical copies share a station.
fn hull(mut sites: Vec<Point>) -> Vec<Point> {
    sites.sort_by(|a, b| {
        a.x.total_cmp(&b.x)
            .then(a.y.total_cmp(&b.y))
            .then(a.id().cmp(&b.id()))
    });
    sites.dedup_by(|a, b| a.distance(*b) <= EPS);
    if sites.len() < 3 {
        return sites;
    }
    let mut ring: Vec<Point> = Vec::new();
    for _ in 0..2 {
        let base = ring.len();
        for &p in &sites {
            while ring.len() >= base + 2 {
                let n = ring.len();
                if ring[n - 2].side(ring[n - 1], p) > EPS {
                    break;
                }
                ring.pop();
            }
            ring.push(p);
        }
        ring.pop();
        sites.reverse();
    }
    ring
}

#[derive(Debug)]
struct Edge {
    a: Point,
    b: Point,
    margin: f64,
}

fn tipping_edge(ring: &[Point]) -> Option<Edge> {
    if ring.len() < 3 {
        return None;
    }
    // Signed clearance to the most limiting supporting line. Outside a
    // corner this is the most violated edge, not a distance to the corner.
    ring.iter()
        .zip(ring.iter().cycle().skip(1))
        .map(|(&a, &b)| {
            let margin = a.side(b, Point::default());
            Edge {
                a,
                b,
                margin: if margin.abs() <= EPS { 0. } else { margin },
            }
        })
        .min_by(|a, b| a.margin.total_cmp(&b.margin))
}

pub(super) struct Stance {
    runway: bool,
    mass: f64,
    units: usize,
    centers: Vec<Point>,
    raised: Vec<Point>,
    ring: Vec<Point>,
    edge: Option<Edge>,
    obstruction: Option<usize>,
}

impl Stance {
    pub(super) fn new(group: &Group, runway: bool, dry: bool) -> Option<Self> {
        let footprint = GearFootprint::deployed(group, runway, dry)?;
        Some(Self::project(footprint, runway))
    }

    fn project(footprint: GearFootprint, runway: bool) -> Self {
        // X is to the right. Up the chart is the projected nose on the
        // runway, or -Z in the VAB. The gravity line lands at (0, 0).
        let forward = footprint.up.cross(Vec3::X);
        let project = |at: Vec3| {
            let arm = at - footprint.center;
            Point {
                x: arm.x,
                y: arm.dot(forward),
                ..Point::default()
            }
        };
        let sites: Vec<_> = footprint
            .contacts
            .into_iter()
            .map(|(slot, unit, at)| Point {
                slot,
                unit,
                ..project(at)
            })
            .collect();
        let centers: Vec<_> = sites
            .chunk_by(|a, b| a.id() == b.id())
            .map(|group| {
                let n = group.len() as f64;
                Point {
                    x: group.iter().map(|p| p.x).sum::<f64>() / n,
                    y: group.iter().map(|p| p.y).sum::<f64>() / n,
                    ..group[0]
                }
            })
            .collect();
        // Do not infer a tripod from two shoulders on one wheel, or rely
        // on the width of a tread when all the axles lie on one line.
        let ring = if footprint.obstruction.is_none() && hull(centers.clone()).len() >= 3 {
            hull(sites)
        } else {
            Vec::new()
        };
        let edge = tipping_edge(&ring);
        Self {
            runway,
            mass: footprint.mass,
            units: footprint.units,
            centers,
            raised: footprint.raised.into_iter().map(project).collect(),
            ring,
            edge,
            obstruction: footprint.obstruction,
        }
    }

    pub(super) fn draw(&self, g: &mut Canvas, r: Rect, dry: bool) {
        panel(g, r);
        let left = r.x + 15.;
        let right = r.right() - 15.;
        let y = r.y;
        g.txt(left, y + 13., 15., WHITE, BOLD, "Support footprint");
        g.right(
            right,
            y + 15.,
            12.,
            STEEL,
            MONO,
            if self.runway { "RUNWAY" } else { "UPRIGHT" },
        );
        self.plot(g, rect(left, y + 40., right - left, 152.));
        let touching = self.centers.len();
        // Leave a gap between the count and two long physical part IDs.
        let compact = self.units >= 100
            || self
                .edge
                .as_ref()
                .is_some_and(|e| e.a.slot.max(e.b.slot) >= 999);
        if let Some(edge) = &self.edge {
            let (state, tint) = if edge.margin > 0. {
                ("Inside", MINT)
            } else if edge.margin < 0. {
                ("Outside", RED)
            } else {
                ("On edge", AMBER)
            };
            balance::mass_icon(g, (left + 8., y + 211.), 6.);
            g.txt(left + 23., y + 201., 16., tint, BOLD, state);
            if edge.margin == 0. {
                g.right(right, y + 202., 14., tint, MONO, "Margin 0 mm");
            } else if edge.margin.abs() >= 0.1 {
                g.right(
                    right,
                    y + 202.,
                    14.,
                    tint,
                    MONO,
                    format_args!("Margin {:+.2} m", edge.margin),
                );
            } else {
                g.right(
                    right,
                    y + 202.,
                    14.,
                    tint,
                    MONO,
                    format_args!("Margin {:+.2} mm", edge.margin * 1000.),
                );
            }
            let letter = |p: Point| char::from(b'A' + p.unit);
            g.right(
                right,
                y + 228.,
                12.,
                EDGE,
                MONO,
                format_args!(
                    "{} #{}{}-#{}{}",
                    if compact { "Tip" } else { "Tip edge" },
                    edge.a.slot + 1,
                    letter(edge.a),
                    edge.b.slot + 1,
                    letter(edge.b)
                ),
            );
        } else {
            let reason = if self.obstruction.is_some() {
                "Other hardware touches"
            } else if touching < 3 {
                "Need 3 supports"
            } else {
                "Supports in line"
            };
            g.txt(left, y + 201., 16., AMBER, BOLD, reason);
            if let Some(slot) = self.obstruction {
                g.right(
                    right,
                    y + 204.,
                    13.,
                    AMBER,
                    MONO,
                    format_args!("#{:02}", slot + 1),
                );
            }
            g.right(right, y + 228., 12., AMBER, MONO, "No margin");
        }
        g.txt(
            left,
            y + 228.,
            12.,
            if touching == self.units { STEEL } else { AMBER },
            MONO,
            format_args!(
                "{touching}/{} {}",
                self.units,
                if compact { "down" } else { "touching" }
            ),
        );
        key(g, fuel_button(r), "F   Dry tanks", dry);
        let (mass, unit) = if self.mass >= 1e6 {
            (self.mass / 1000., "t")
        } else {
            (self.mass, "kg")
        };
        g.right(
            right,
            y + 263.,
            14.,
            WHITE,
            MONO,
            format_args!("{} {mass:.0} {unit}", if dry { "Dry" } else { "Loaded" }),
        );
        g.txt(
            left,
            y + 303.,
            13.,
            STEEL,
            NORMAL,
            "Static only. No load or impact check.",
        );
    }

    fn plot(&self, g: &mut Canvas, r: Rect) {
        well(g, r);
        let mut low = Point::default();
        let mut high = low;
        for p in self.ring.iter().chain(&self.centers).chain(&self.raised) {
            low.x = low.x.min(p.x);
            low.y = low.y.min(p.y);
            high.x = high.x.max(p.x);
            high.y = high.y.max(p.y);
        }
        let scale = (f64::from(r.w - 96.) / (high.x - low.x).max(0.1))
            .min(f64::from(r.h - 28.) / (high.y - low.y).max(0.1));
        let screen = |p: Point| {
            (
                r.cx() + ((p.x - 0.5 * (low.x + high.x)) * scale) as f32,
                r.cy() - ((p.y - 0.5 * (low.y + high.y)) * scale) as f32,
            )
        };
        let mass = screen(Point::default());
        let guide = 0x47555eff;
        g.line((r.x + 44., mass.1), (r.right() - 8., mass.1), 1., guide);
        g.line((mass.0, r.y + 6.), (mass.0, r.bottom() - 6.), 1., guide);
        let ax = r.x + 21.;
        let ay = r.y + 11.;
        g.line((ax, ay), (ax, ay + 17.), 1.5, STEEL);
        g.triangle((ax, ay), (ax - 4., ay + 7.), (ax + 4., ay + 7.), STEEL);
        g.center(
            ax,
            ay + 20.,
            11.,
            STEEL,
            MONO,
            if self.runway { "NOSE" } else { "-Z" },
        );
        if !self.raised.is_empty() {
            g.ring(ax, r.bottom() - 34., 4., 1.5, AMBER);
            g.center(ax + 2., r.bottom() - 24., 11., AMBER, MONO, "RAISED");
            for &p in &self.raised {
                let (x, y) = screen(p);
                g.ring(x, y, 4., 1.5, AMBER);
            }
        }
        if let Some(edge) = &self.edge {
            for pair in self.ring[1..].windows(2) {
                g.triangle(
                    screen(self.ring[0]),
                    screen(pair[0]),
                    screen(pair[1]),
                    alpha(BLUE, 46),
                );
            }
            for (&a, &b) in self.ring.iter().zip(self.ring.iter().cycle().skip(1)) {
                g.line(screen(a), screen(b), 2., BLUE);
            }
            let (a, b) = (screen(edge.a), screen(edge.b));
            g.line(a, b, 3.5, EDGE);
            // Make a short tipping line readable even when the mass icon
            // and two wheel markers cover nearly the whole segment.
            let length = (a.0 - b.0).hypot(a.1 - b.1);
            if length > 0. && length < 40. {
                for (p, q) in [(a, b), (b, a)] {
                    let along = |d: f32| {
                        (
                            p.0 + (p.0 - q.0) * d / length,
                            p.1 + (p.1 - q.1) * d / length,
                        )
                    };
                    g.line(along(5.), along(11.), 2., EDGE);
                }
            }
        }
        for &p in &self.centers {
            let (x, y) = screen(p);
            g.circle(x, y, 5., INK);
            g.circle(x, y, 3.5, BLUE);
        }
        let near = self
            .edge
            .as_ref()
            .is_some_and(|e| e.margin.abs() * scale < 10.);
        balance::mass_icon(g, mass, if near { 4. } else { 7. });
    }
}

pub(super) fn fuel_button(r: Rect) -> Rect {
    rect(r.x + 15., r.y + 252., 102., 39.)
}

#[cfg(test)]
mod tests;
