//! One cached forecast in the selected map view. Adjacent patches keep
//! separate endpoints so interpolation never spans a change of force or impulse.
use super::*;
use astral_explorers::flight::{Forecast, Gear, gear::GearView};
use map_camera::{CurvePoint, Projection};

#[derive(Default)]
pub(super) struct Track {
    pub data: Forecast,
    pub revision: u64,
    pub points: Vec<Vec3>,
    origin: Option<Origin>,
    gear_groups: Vec<(usize, Gear)>,
}

#[derive(Clone, Copy)]
pub(super) struct Pick {
    pub point: Point,
    pub time: f64,
    pub distance_sq: f32,
}

/// A pick accumulated from the uncut camera-space chords during the same
/// chart frame. None inside a returned result means no candidate;
/// a changed cursor does not reuse it.
#[derive(Clone, Copy)]
pub(super) struct PreparedPick {
    cursor: Point,
    hit: Option<Pick>,
}

impl PreparedPick {
    pub fn at(self, cursor: Point) -> Option<Option<Pick>> {
        (self.cursor.0.to_bits() == cursor.0.to_bits()
            && self.cursor.1.to_bits() == cursor.1.to_bits())
        .then_some(self.hit)
    }
}

struct Picker<'a> {
    map: &'a Projection,
    cursor: Point,
    now: f64,
    best: Option<Pick>,
    limit: f32,
}

impl<'a> Picker<'a> {
    fn new(map: &'a Projection, cursor: Point, now: f64) -> Self {
        Self {
            map,
            cursor,
            now,
            best: None,
            limit: f32::INFINITY,
        }
    }

    // Interpret the exact uncut chord before limb clipping or shading.
    // Preserve the order, strict nearest comparison and perspective time.
    fn consider(&mut self, a: CurvePoint, b: CurvePoint) {
        let map = self.map;
        if a.p.z < map.near || b.p.z < map.near {
            return;
        }
        let (x, y) = map.screen(a.p);
        let (bx, by) = map.screen(b.p);
        let (dx, dy) = (bx - x, by - y);
        let u = (((self.cursor.0 - x) * dx + (self.cursor.1 - y) * dy)
            / (dx * dx + dy * dy).max(1e-8))
        .clamp(0., 1.);
        let point = (x + u * dx, y + u * dy);
        let d = distance_sq(point, self.cursor);
        if d < self.limit {
            let w = f64::from(u);
            let fraction = w * a.p.z / (w * a.p.z + (1. - w) * b.p.z);
            let time = a.t + fraction * (b.t - a.t);
            if time > self.now {
                self.limit = d;
                self.best = Some(Pick {
                    point,
                    time,
                    distance_sq: d,
                });
            }
        }
    }

    fn prepared(self) -> PreparedPick {
        PreparedPick {
            cursor: self.cursor,
            hit: self.best,
        }
    }
}

pub(super) struct Encounter {
    pub patch: usize,
    pub from: Body,
    pub sample: Sample,
    pub child: Body,
    pub center: Vec3,
    pub burns: usize,
}

impl Track {
    // Two different sets of deployed feet can share the same HUD state.
    // Retain the individual strokes alongside the ordinary forecast key.
    pub fn gear_changed(&mut self, gears: GearView<'_>) -> bool {
        if self.gear_groups.iter().copied().eq(gears.independent()) {
            return false;
        }
        self.gear_groups.clear();
        self.gear_groups.extend(gears.independent());
        true
    }

    pub fn forecast(&mut self, f: &Flight, nodes: &[Maneuver]) {
        f.forecast_into(&mut self.data, nodes);
        self.invalidate_projection();
    }
    pub fn invalidate_projection(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.origin = None;
    }
    pub fn clear(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.data.samples.clear();
        self.data.patches.clear();
        self.data.nodes.clear();
        self.data.impact = None;
        self.data.closed = false;
        self.points.clear();
        self.origin = None;
    }
    /// The sphere belongs to the child on both entry and departure.
    pub fn encounters(&self) -> impl Iterator<Item = Encounter> + '_ {
        self.data
            .patches
            .windows(2)
            .enumerate()
            .filter_map(|(i, pair)| {
                let old = self.data.samples[pair[0].samples.start].body;
                let next = &pair[1];
                let s = self.data.samples[next.samples.start];
                if old == s.body {
                    return None;
                }
                let child = if old.parent() == Some(s.body) {
                    old
                } else {
                    s.body
                };
                Some(Encounter {
                    patch: i + 1,
                    from: old,
                    sample: s,
                    child,
                    center: self.origin.unwrap().center_at(child, s.time),
                    burns: next.burns,
                })
            })
    }
    pub fn layout(&mut self, frame: Reference) {
        // A cached forecast can span many frames. Parent centers and orbital
        // rotation follow the display epoch, even when no new solve is needed.
        let origin = frame.origin;
        if let Some(old) = self.origin.replace(origin)
            && (old == origin
                || old.body == origin.body
                    && self.data.patches.iter().all(|p| {
                        let body = self.data.samples[p.samples.start].body;
                        !old.time_dependent(body) && !origin.time_dependent(body)
                    }))
        {
            return;
        }
        self.points.clear();
        self.points
            .extend(self.data.samples.iter().map(|&s| frame.position(s)));
    }
    pub fn forecast_target(
        &mut self,
        t: &astral_explorers::flight::Debris,
        terrain: &astral_explorers::terrain::Terrain,
    ) {
        t.forecast_into(&mut self.data, terrain);
        self.invalidate_projection();
    }

    /// Extend a fixed conic when an apsis passes or a gap opens up.
    /// An untracked trajectory (including any thruster firing) cannot
    /// reuse the forecast from another tick.
    pub fn expired(&self, current: Sample, coasting: bool) -> bool {
        let data = &self.data;
        let Some(s) = data.samples.first() else {
            return true;
        };
        s.body != current.body
            || current.time < s.time
            || (!coasting && current.time != s.time)
            || current.time - s.time
                > ((data.samples.last().unwrap().time - s.time) * 0.012).clamp(1., 120.)
            || data.patches.first().is_some_and(|p| {
                [p.apsides.apo, p.apsides.peri]
                    .into_iter()
                    .flatten()
                    .any(|s| s.time < current.time)
            })
    }

    /// Plotting and picking share the same time-stamped, camera-space chords.
    /// Never sample across a burn or a change of primary.
    fn trace(
        &self,
        map: &Projection,
        viewport: Rect,
        index: usize,
        ship: Sample,
        mut emit: impl FnMut(CurvePoint, CurvePoint),
    ) {
        let patch = &self.data.patches[index];
        let samples = &self.data.samples[patch.samples.clone()];
        let mut arc = |a: Sample, b: Sample, offset: f64| {
            let shift = |p: CurvePoint| CurvePoint {
                t: p.t + offset,
                ..p
            };
            map.trace(
                viewport,
                [map.sample(a), map.sample(b)],
                |t| a.coast_at(t).map(|s| map.sample(s)),
                |u, v| emit(shift(u), shift(v)),
            );
        };
        let first = samples.partition_point(|s| s.time <= ship.time);
        if first > 0 && first < samples.len() {
            // At a node scheduled for this instant, the outgoing patch
            // already has its post-burn velocity. The live craft does not.
            let from = if index == 0 { ship } else { samples[first - 1] };
            arc(from, samples[first], 0.);
        }
        for pair in samples[first..].windows(2) {
            arc(pair[0], pair[1], 0.);
        }
        if self.data.closed && first > 0 && map.origin.stationary(samples[0].body) {
            // The forecast can be several seconds old. Wrap its elapsed
            // prefix into the next revolution instead of drawing a straight
            // line from the cached endpoint back to the moving ship.
            let period = samples.last().unwrap().time - samples[0].time;
            for pair in samples[..first].windows(2) {
                arc(pair[0], pair[1], period);
            }
            if samples[first - 1].time < ship.time {
                arc(samples[first - 1], ship, period);
            }
        }
    }

    /// Invert perspective on the closest visible chord. Screen distance alone
    /// isn't proportional to elapsed time when the endpoints differ in depth.
    pub fn pick(&self, map: &Projection, g: &Canvas, f: &Flight, min_burns: usize) -> Option<Pick> {
        let cursor = (g.mx, g.my);
        let viewport = rect(0., 0., g.w, g.h);
        let mut picker = Picker::new(map, cursor, f.time);
        for (i, patch) in self.data.patches.iter().enumerate() {
            if patch.burns < min_burns {
                continue;
            }
            self.trace(map, viewport, i, f.sample(), |a, b| picker.consider(a, b));
        }
        picker.best
    }

    pub fn plot(
        &self,
        g: &mut Canvas,
        view: &View,
        pins: &mut Vec<apsis_ui::Pair>,
        path: Path,
        pick_cursor: Option<Point>,
    ) -> Option<PreparedPick> {
        let map = view.map;
        let mut phase = 0.;
        // Only the full pilot path has the same patch range as the normal
        // unplanned hover pick. Planned paths can omit earlier patches.
        let mut picker = pick_cursor
            .filter(|_| path == Path::Pilot)
            .map(|cursor| Picker::new(map, cursor, view.ship.time));
        for (index, patch) in self.data.patches.iter().enumerate() {
            if let Path::Planned(burn) = path
                && patch.burns < burn
            {
                continue;
            }
            let sample = self.data.samples[patch.samples.start];
            let color = path.color(index, sample.body, map.origin.body);
            // Sample spacing changes near a boundary. Shade by flight time,
            // keeping the next segment bright and the distant end legible.
            let first = sample.time;
            let start = first.max(view.ship.time);
            let stationary = map.origin.stationary(sample.body);
            let closed = self.data.closed && stationary;
            let end = self.data.samples[patch.samples.end - 1].time;
            let span = (end - if closed { first } else { start }).max(1e-6);
            let viewport = rect(0., 0., g.w, g.h);
            self.trace(map, viewport, index, view.ship, |a, b| {
                if let Some(picker) = &mut picker {
                    picker.consider(a, b);
                }
                let progress = ((b.t - start) / span) as f32;
                view.stroke(g, [a.p, b.p], path, color, progress, &mut phase);
            });
            let peri = self.periapsis(index);
            let points = [patch.apsides.apo, peri].map(|pin| {
                pin.filter(|s| s.time >= view.ship.time)
                    .and_then(|s| map.project(map.origin.position(s)).map(|p| (p, s)))
            });
            if points.iter().any(Option::is_some) {
                pins.push(apsis_ui::Pair {
                    path,
                    patch: index,
                    points,
                    color,
                    primary: (path, index) == view.readout,
                    stationary,
                    child: sample.body.parent() == Some(map.origin.body),
                    // Keep both ends of a resolved pass, even at parent scale.
                    // Only a lone apoapsis follows the compact-orbit rule.
                    compact: points[1].is_none()
                        && patch.apsides.apo.is_some_and(|s| {
                            map.radius(map.origin.center_at(s.body, s.time), s.local_radius()) < 24.
                        }),
                });
            }
        }
        picker.map(Picker::prepared)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Path {
    Pilot,
    Planned(usize),
    Target,
}

impl Path {
    /// Color follows the primary. Path ownership still determines dashes and picking.
    pub fn color(self, patch: usize, body: Body, origin: Body) -> Color {
        if body.parent() == Some(origin) {
            return if self == Self::Target {
                mix(TARGET, CHILD, 0.45)
            } else {
                CHILD
            };
        }
        match self {
            Self::Pilot if patch == 0 => ORBIT,
            Self::Pilot => PATCH,
            Self::Planned(_) => PLAN,
            Self::Target => TARGET,
        }
    }
}

pub(super) struct View<'a> {
    pub map: &'a Projection,
    pub disks: &'a [(Vec3, f64)],
    pub ship: Sample,
    pub readout: (Path, usize),
}

fn shade(color: Color, progress: f32, behind: bool) -> Color {
    let dim = if matches!(color, PLAN | CHILD) {
        0.34
    } else {
        0.61
    };
    let tint = mix(color, 0x081a32ff, progress * dim);
    orbit_color(tint, behind)
}

#[test]
fn forecast_fades_without_losing_the_far_side() {
    for line in [ORBIT, PATCH, CHILD, PLAN, TARGET] {
        let rgb = |t| shade(line, t, false) >> 8;
        assert!(rgb(0.) > rgb(0.5) && rgb(0.5) > rgb(1.));
        assert_eq!(shade(line, 0., false), line);
        let hidden = shade(line, 1., true);
        assert_eq!(hidden & 255, 51);
        assert_eq!(hidden >> 8, rgb(1.));
    }
}

impl View<'_> {
    fn stroke(
        &self,
        g: &mut Canvas,
        [from, to]: [Vec3; 2],
        path: Path,
        color: Color,
        progress: f32,
        phase: &mut f32,
    ) {
        self.map
            .orbit_segment(g, self.disks, from, to, |g, a, b, hidden| {
                let tint = shade(color, progress, hidden);
                if path != Path::Pilot {
                    dashed(g, a, b, tint, phase, hidden);
                } else if hidden {
                    g.line(a, b, 1.3, tint);
                } else {
                    g.line(a, b, 6., alpha(tint, 28));
                    g.line(a, b, 3.45, 0x020916ac);
                    g.line(a, b, 2.1 - progress * 0.55, tint);
                }
            });
    }
}

fn dashed(g: &mut Canvas, a: Point, b: Point, color: Color, phase: &mut f32, hidden: bool) {
    const PERIOD: f32 = 11.;
    let length = distance_sq(a, b).sqrt();
    if length < 1e-5 {
        return;
    }
    let point = |s: f32| {
        (
            a.0 + (b.0 - a.0) * s / length,
            a.1 + (b.1 - a.1) * s / length,
        )
    };
    let mut d = -*phase;
    while d < length {
        let end = (d + 7.).min(length);
        if end > 0. {
            let p = point(d.max(0.));
            let q = point(end);
            if !hidden {
                g.line(p, q, 3., 0x100f09a0);
            }
            g.line(p, q, 1.65, color);
        }
        d += PERIOD;
    }
    *phase = (*phase + length) % PERIOD;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, test_input};
    use astral_explorers::{craft::Craft, flight::EARTH_G};

    fn fused_pick_matches_separate(
        track: &Track,
        map: &Projection,
        f: &Flight,
        input: &crate::platform::Input,
    ) {
        let mut separate = Frame::default();
        let mut fused = Frame::default();
        let mut a = Canvas::new(&mut separate, input);
        let mut b = Canvas::new(&mut fused, input);
        let view = View {
            map,
            disks: &[],
            ship: f.sample(),
            readout: (Path::Pilot, 0),
        };
        let cursor = (a.mx, a.my);
        let mut pins = Vec::new();
        assert!(
            track
                .plot(&mut a, &view, &mut pins, Path::Pilot, None)
                .is_none()
        );
        let independent = track.pick(map, &a, f, 0);
        pins.clear();
        let result = track
            .plot(&mut b, &view, &mut pins, Path::Pilot, Some(cursor))
            .unwrap();
        let bits = |p: Pick| {
            (
                p.point.0.to_bits(),
                p.point.1.to_bits(),
                p.time.to_bits(),
                p.distance_sq.to_bits(),
            )
        };
        assert_eq!(result.at(cursor).unwrap().map(bits), independent.map(bits));
        assert!(result.at((cursor.0 + 1., cursor.1)).is_none());
        assert_eq!(separate.vertices.len(), fused.vertices.len());
        for (a, b) in separate.vertices.iter().zip(&fused.vertices) {
            assert_eq!(
                (a.x.to_bits(), a.y.to_bits(), a.color),
                (b.x.to_bits(), b.y.to_bits(), b.color)
            );
        }
    }

    #[test]
    #[ignore = "release diagnostic, compares plotting plus hover with and without the fused chord pass"]
    fn hover_projection_work() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test();
        let mut track = Track::default();
        track.forecast(&f, &[]);
        let reference = Reference::new(&f, Focus::Craft);
        track.layout(reference);
        let area = rect(210., 105., 925., 500.);
        let mut camera = MapCamera::default();
        let mut output = [Frame::default(), Frame::default()];
        let mut pins = [Vec::new(), Vec::new()];
        let bits = |p: Pick| {
            (
                p.point.0.to_bits(),
                p.point.1.to_bits(),
                p.time.to_bits(),
                p.distance_sq.to_bits(),
            )
        };
        // Same map and cursor for both sides of each pair, including
        // varying actual perspective and resolved limb clipping.
        for block in 0..3 {
            for i in 0..390 {
                camera.set_view(20. + (i % 120) as f64, 35. + (i % 40) as f64, 12.);
                let map = camera.view(
                    area,
                    Focus::Craft,
                    reference,
                    &f,
                    &track.points,
                    track.data.closed,
                );
                let worlds = map_worlds::Worlds::new(&map, reference);
                let view = View {
                    map: &map,
                    disks: worlds.disks(),
                    ship: f.sample(),
                    readout: (Path::Pilot, 0),
                };
                let mut input = test_input();
                input.mx = 560. + (i % 200) as f32 * 1.3;
                input.my = 270. + (i % 140) as f32 * 1.2;
                let mut hits = [None, None];
                for variant in if block % 2 == 0 { [0, 1] } else { [1, 0] } {
                    output[variant].vertices.clear();
                    pins[variant].clear();
                    let mut g = Canvas::new(&mut output[variant], &input);
                    let cursor = (g.mx, g.my);
                    let start = crate::thread_clock::thread_ns();
                    let prepared = track.plot(
                        &mut g,
                        &view,
                        &mut pins[variant],
                        Path::Pilot,
                        (variant == 1).then_some(cursor),
                    );
                    hits[variant] = if variant == 1 {
                        prepared.unwrap().at(cursor).unwrap()
                    } else {
                        track.pick(&map, &g, &f, 0)
                    };
                    let ns = crate::thread_clock::thread_ns() - start;
                    if i >= 30 {
                        println!("hover,{block},{variant},{},{ns}", i - 30);
                    }
                }
                assert_eq!(hits[0].map(bits), hits[1].map(bits));
                assert_eq!(output[0].vertices, output[1].vertices);
            }
        }
    }

    #[test]
    fn planetary_and_moon_crossings_follow_the_child_in_both_frames() {
        for child in [Body::Jupiter, Body::Titan] {
            let parent = child.parent().unwrap();
            let mut f = Flight::try_new(&Craft::default()).unwrap();
            f.orbit_test();
            f.body = parent;
            f.pos = child.position(f.time) + Vec3::Z * (child.soi() + 1_000.);
            f.vel = child.velocity(f.time) - Vec3::Z * 1_000.;
            let mut track = Track::default();
            track.forecast(&f, &[]);
            for origin in [parent, child, Body::Sun] {
                let frame = Reference::new(&f, Focus::Body(origin));
                track.layout(frame);
                let event = track.encounters().next().unwrap();
                assert_eq!((event.sample.body, event.child), (child, child));
                let i = track.data.patches[event.patch].samples.start;
                let at = track.data.samples[i].time;
                assert!((at - 1.).abs() < 0.01);
                if origin == child {
                    let expected = track.data.samples[i - 1].local() + frame.center(parent);
                    assert!((track.points[i - 1] - expected).len() < 0.001);
                    assert!((track.points[i - 1] - track.points[i]).len() > 100.);
                } else {
                    assert_eq!(track.points[i - 1], track.points[i]);
                }
                let center = child.position(at) - origin.position(at);
                assert!((center - event.center).len() < 0.001);
                assert!(
                    ((frame.position(event.sample) - center).len() - child.soi()).abs() < 0.001
                );
            }
        }
    }

    #[test]
    fn connected_frames_preserve_crossing_positions_tangents_and_picks() {
        // Moon overtakes a slower craft. Its velocities relative to Earth
        // and Moon point in opposite directions at both crossings.
        let v = astral_explorers::flight::moon_vel(0.);
        for (body, offset) in [(Body::Earth, MOON_SOI), (Body::Moon, -MOON_SOI)] {
            let mut f = Flight::try_new(&Craft::default()).unwrap();
            f.launch();
            f.set_throttle(0.);
            f.body = body;
            f.pos = moon_pos(0.) + v.normalized() * (offset + 1000.);
            f.vel = v * 0.5;
            let mut track = Track::default();
            track.forecast(&f, &[]);
            for origin in [
                Origin::new(Body::Earth, f.time),
                Origin::new(Body::Moon, f.time).rotating(),
            ] {
                let mut frame = Reference::new(&f, Focus::Craft);
                frame.origin = origin;
                track.layout(frame);
                let area = rect(210., 105., 925., 500.);
                let mut camera = MapCamera::default();
                camera.set_view(15., 25., 16.);
                let map = camera.view(area, Focus::Craft, frame, &f, &track.points, false);
                let viewport = rect(0., 0., 1340., 850.);
                let mut before = None;
                let mut after = None;
                track.trace(&map, viewport, 0, f.sample(), |_, b| before = Some(b));
                track.trace(&map, viewport, 1, f.sample(), |a, _| {
                    after.get_or_insert(a);
                });
                let (a, b) = (before.unwrap(), after.unwrap());
                assert_eq!(a.t, b.t);
                assert!((a.p - b.p).len() < 1e-6);
                assert!(
                    (a.v - b.v).len() < 1e-6,
                    "{body:?} at {} s: {:?} -> {:?}",
                    a.t,
                    a.v,
                    b.v
                );

                let event = track.encounters().next().unwrap();
                assert!(
                    ((frame.position(event.sample) - event.center).len() - MOON_SOI).abs() < 1e-3
                );
                let start = track.data.patches[1].samples.start;
                let time = b.t + 120.;
                let s = track.data.samples[start].coast_at(time).unwrap();
                let expected = if origin.body == Body::Earth {
                    s.pos
                } else {
                    (s.pos - moon_pos(time))
                        .rotated(Vec3::Z, std::f64::consts::TAU * time / Body::Moon.period())
                };
                let mut input = test_input();
                (input.mx, input.my) = map.project(expected).unwrap();
                let mut output = Frame::default();
                let g = Canvas::new(&mut output, &input);
                let pick = track.pick(&map, &g, &f, 0).unwrap();
                fused_pick_matches_separate(&track, &map, &f, &input);
                assert!(pick.distance_sq.sqrt() < 0.08);
                assert!(
                    (pick.time - time).abs() < 0.1,
                    "{body:?} picked {}",
                    pick.time
                );
            }
        }
    }

    #[test]
    fn cached_transfer_follows_the_current_parent_and_switches_without_refitting() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test();
        let mut track = Track::default();
        track.forecast(
            &f,
            &[Maneuver {
                time: 900.,
                prograde: 3150.,
                ..Default::default()
            }],
        );
        let index = track.data.patches[2].samples.start;
        let arrival = track.data.samples[index];
        assert_eq!(arrival.body, Body::Moon);
        let mut frame = Reference::new(&f, Focus::Body(Body::Moon));
        for now in [0., 30.] {
            frame.origin = Origin::new(Body::Moon, now);
            track.layout(frame);
            let parent_end = arrival.pos - moon_pos(now);
            assert!((track.points[index - 1] - parent_end).len() < 1e-6);
            assert!((track.points[index] - arrival.local()).len() < 1e-6);
            assert!((track.points[index] - track.points[index - 1]).len() > 1e6);
        }
        let fixed = frame.origin;
        frame.origin = fixed.rotating();
        track.layout(frame);
        assert_eq!(track.points[index - 1], track.points[index]);
        assert!((track.points[index].len() - MOON_SOI).abs() < 0.001);
        frame.origin = fixed;
        track.layout(frame);
        assert!((track.points[index - 1] - arrival.pos + moon_pos(30.)).len() < 1e-6);
    }

    #[test]
    fn planned_earth_periapsis_survives_atmosphere_entry() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test();
        let initial = f.sample();
        let apo = initial.local_radius();
        let mut input = test_input();
        input.dt = 0.;
        for height in [151_000., 149_000., 100_000., 25_000., 1., 0., -1.] {
            let mut chart = Chart::default();
            chart.focus_body(Body::Earth);
            chart.camera.set_view(0., 0., 1.);
            let peri = EARTH_RADIUS + height;
            let speed = (Body::Earth.mu() * (2. / apo - 2. / (apo + peri))).sqrt();
            chart.add_node(Maneuver {
                time: f.time,
                prograde: speed - (initial.vel - Body::Earth.velocity(f.time)).len(),
                ..Default::default()
            });
            let mut frame = Frame::default();
            chart.draw(&mut Canvas::new(&mut frame, &input), &f, false);
            let path = &chart.planner.track.data;
            let patch = &path.patches[1];
            let event = chart
                .pins
                .iter()
                .find(|p| p.path == Path::Planned(1))
                .and_then(|p| p.points[1]);
            assert!((path.samples[patch.samples.start].orbit().periapsis - height).abs() < 1e-5);
            assert_eq!(event.is_some(), height >= 0., "planned height {height}");
            if height >= 100_000. {
                let (_, point) = event.unwrap();
                assert_eq!(patch.apsides.peri, Some(point));
                assert!(path.samples[patch.samples.clone()].contains(&point));
                assert!(path.impact.is_none());
            } else if let Some((point, pe)) = event {
                assert!(patch.apsides.peri.is_none());
                assert!(path.impact.is_some_and(|s| s.time < pe.time));
                assert!((pe.local_radius() - peri).abs() < 1e-5);
                assert!((pe.local() + Vec3::Y * peri).len() < 1e-5);
                let half_period =
                    std::f64::consts::PI * (((apo + peri) * 0.5).powi(3) / Body::Earth.mu()).sqrt();
                assert!((pe.time - half_period).abs() < 1e-6);
                let mut click = input.clone();
                (click.mx, click.my) = point;
                click.right_pressed = true;
                chart.draw(&mut Canvas::new(&mut Frame::default(), &click), &f, false);
                let mut pinned = Frame::default();
                chart.draw(&mut Canvas::new(&mut pinned, &input), &f, false);
                assert!(pinned.texts.iter().any(|t| t.text == "CONIC ONLY"));
                click.right_pressed = false;
                click.pressed = true;
                chart.draw(&mut Canvas::new(&mut Frame::default(), &click), &f, false);
                assert_eq!(chart.planner.selection().0, 1);
            }
            assert_eq!(f.sample(), initial);
        }
    }

    #[test]
    fn resolved_periapsis_over_a_vesta_basin_can_have_negative_altitude() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        let body = Body::Vesta;
        f.orbit_test_at(body);
        let mut chart = Chart::default();
        chart.refresh(&f);
        let up = Vec3::new(-0.2399747855, 0.0036814559, 0.9707721407).normalized();
        let point = Sample {
            pos: body.position(f.time) + up * (body.radius() - 40_000.),
            ..f.sample()
        };
        assert!(f.terrain().height(body, up, f.time) < -50_000.);
        chart.coast.data.patches[0].apsides.peri = Some(point);
        assert_eq!(chart.coast.periapsis(0), Some(point));
    }

    #[test]
    fn small_orbits_keep_both_apsides_down_to_zero_periapsis_altitude() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        let mut chart = Chart::default();
        let mut output = Frame::default();
        let mut input = test_input();
        input.dt = 0.;
        chart.draw(&mut Canvas::new(&mut output, &input), &f, false);
        assert!(chart.pins.is_empty());

        f.orbit_test();
        chart.focus_body(Body::Earth);
        chart.refresh(&f);
        // Isolate the map's altitude threshold from actual terrain and contact.
        let sample = f.sample();
        for (zoom, height, apo, peri) in [
            (0.05, -0.01, false, false),
            (0.05, 0., true, true),
            (0.05, 0.01, true, true),
            (1., -0.01, true, false),
        ] {
            chart.camera.set_view(0., 0., zoom);
            let pair = &mut chart.coast.data.patches[0].apsides;
            pair.apo = Some(Sample {
                pos: Vec3::X * (EARTH_RADIUS + 110_000.),
                ..sample
            });
            pair.peri = Some(Sample {
                pos: Vec3::X * -(EARTH_RADIUS + height),
                ..sample
            });
            let mut g = Canvas::new(&mut output, &input);
            chart.draw(&mut g, &f, false);
            for (caption, visible) in [("Ap", apo), ("Pe", peri)] {
                assert_eq!(
                    g.f.texts[..g.text_count]
                        .iter()
                        .any(|t| t.text == caption && t.x < g.w - 205.),
                    visible,
                    "{caption} at {height} m"
                );
            }
        }
    }

    #[test]
    fn planned_lunar_capture_preserves_the_local_burn_in_both_views() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.launch();
        f.set_throttle(0.);
        f.pos = Vec3::Y * (EARTH_RADIUS + 180_000.);
        f.vel = Vec3::X * (EARTH_G * EARTH_RADIUS.powi(2) / (EARTH_RADIUS + 180_000.)).sqrt();
        let initial = f.sample();
        let mut chart = Chart::default();
        chart.add_node(Maneuver {
            time: 900.,
            prograde: 3150.,
            ..Default::default()
        });
        chart.refresh(&f);
        let peri = chart.planner.track.data.patches[2].apsides.peri.unwrap();
        assert_eq!(peri.body, Body::Moon);
        chart.add_node(Maneuver {
            time: peri.time,
            prograde: -500.,
            ..Default::default()
        });

        // Reuse one prediction while changing between the transfer and
        // the close-up of the burn. Both patches must meet at the node.
        let input = test_input();
        let mut output = Frame::default();
        for focus in [Focus::Path, Focus::Node(1), Focus::Path] {
            chart.select_focus(focus);
            chart.draw(&mut Canvas::new(&mut output, &input), &f, false);
            let track = &chart.planner.track;
            let origin = track.origin.unwrap();
            let local = focus == Focus::Node(1);
            let expected = if local { peri.local() } else { peri.pos };
            let i = track.data.patches[3].samples.start;
            assert!((track.points[i] - expected).len() < 1e-3);
            assert_eq!(track.points[i - 1], track.points[i]);
            let velocity = |j: usize| origin.velocity(track.data.samples[j]);
            let entry = track.data.patches[2].samples.start;
            let motion = if local {
                astral_explorers::flight::moon_vel(track.data.samples[entry].time)
            } else {
                Vec3::ZERO
            };
            assert!((velocity(entry - 1) - velocity(entry) - motion).len() < 1e-6);
            assert!(((velocity(i) - velocity(i - 1)).len() - 500.).abs() < 1e-6);
            assert!(chart.pins.iter().any(|pair| {
                matches!(pair.path, Path::Planned(_))
                    && pair.stationary == local
                    && pair.points[0].is_some_and(|(_, s)| s.body == Body::Moon)
            }));
        }
        chart.focus_body(Body::Earth);
        chart.camera.set_view(0., 0., 0.032);
        for rotating in [false, true] {
            chart.set_rotating_frame(rotating);
            let mut g = Canvas::new(&mut output, &input);
            chart.draw(&mut g, &f, false);
            for label in ["Moon Ap", "Moon Pe"] {
                assert_eq!(
                    g.f.texts[..g.text_count]
                        .iter()
                        .filter(|t| t.text == label && t.color == CHILD)
                        .count(),
                    1,
                    "{label} rotating={rotating}"
                );
            }
        }
        chart.set_rotating_frame(false);
        chart.focus_body(Body::Moon);
        chart.camera.set_view(0., 0., 0.3);
        chart.draw(&mut Canvas::new(&mut output, &input), &f, false);
        let pass = chart.projected_orbit().unwrap();
        assert_eq!(pass.sample.time, peri.time);
        assert!(pass.entry < pass.sample.time);
        let apo = pass.sample.orbit().apoapsis.unwrap();
        let pair = chart.pins.iter().find(|pair| pair.primary).unwrap();
        let (point, event) = pair.points[0].unwrap();
        assert!(rect(210., 105., 925., 500.).has(point.0, point.1));
        assert!((event.local_radius() - MOON_RADIUS - apo).abs() < 1e-3);
        assert_eq!(f.sample(), initial);
    }

    #[test]
    fn map_refreshes_when_gear_groups_swap_with_the_same_summary() {
        use astral_explorers::{
            craft::Part,
            flight::PartAction,
            pilot::{Command, Run},
        };
        let craft = Craft::decode(include_str!("../examples/sonic-jet.craft")).unwrap();
        let mut run = Run::new(Flight::try_new(&craft).unwrap());
        let wheel = run
            .sim
            .display_group()
            .instances
            .iter()
            .position(|p| p.part == Part::SwiftGear)
            .unwrap();
        run.command(Command::Part {
            id: wheel as u32,
            action: PartAction::Gear(true),
        });
        run.sim.step(2.4);
        let first = run.sim.gear();
        assert!(run.sim.gears().mixed());
        let mut chart = Chart::default();
        chart.refresh(&run.sim);
        let revision = chart.coast.revision;
        chart.refresh(&run.sim);
        assert_eq!(chart.coast.revision, revision);
        run.command(Command::Gear);
        run.sim.step(2.4);
        assert_eq!(run.sim.gear(), first);
        chart.refresh(&run.sim);
        assert_ne!(chart.coast.revision, revision);
    }

    #[test]
    fn rendezvous_map_refreshes_both_coasts_at_contact() {
        use astral_explorers::flight::Approach;
        let pilot = Craft::decode(include_str!("../examples/vernier.craft")).unwrap();
        let mut f = Flight::try_new(&pilot).unwrap();
        f.rendezvous_test(&Craft::decode("KSP7 0 AaBaDa").unwrap(), Approach::Closing)
            .unwrap();
        let input = test_input();
        let mut output = Frame::default();
        let mut chart = Chart::default();
        let mut draw = |chart: &mut Chart, f: &Flight| {
            let mut g = Canvas::new(&mut output, &input);
            chart.draw(&mut g, f, false);
            g.f.texts[..g.text_count].iter().any(|t| t.text == "TARGET")
        };
        f.step(1.);
        assert!(draw(&mut chart, &f));
        assert!(chart.partner.data.closed && chart.coast.data.closed);
        assert!(chart.pins.iter().any(|p| p.color == TARGET && !p.primary));
        let predicted = chart.partner.data.samples[0].coast_at(2.).unwrap();
        f.step_to(2.);
        assert!(draw(&mut chart, &f));
        assert_eq!(chart.partner.data.samples[0].time, 1.);
        assert!((f.target().unwrap().pos - predicted.pos).len() < 1e-7);
        // Refill the two caches immediately before impact. Neither
        // forecast would expire from elapsed time alone.
        f.time_warp_to(24., 10.);
        assert!(draw(&mut chart, &f));
        assert_eq!(chart.partner.data.samples[0].time, 24.);
        f.time_warp_to(50., 10.);
        assert_eq!(f.last_collision.unwrap().time, f.time);
        assert!(draw(&mut chart, &f));
        for (track, sample) in [
            (&chart.partner, f.target().unwrap().sample()),
            (&chart.coast, f.sample()),
        ] {
            let start = track.data.samples[0];
            assert_eq!(start.time, f.time);
            assert!((start.vel - sample.vel).len() < 1e-9);
        }
    }

    #[test]
    fn only_the_hidden_section_of_each_orbit_stroke_is_faint() {
        let f = Flight::try_new(&Craft::default()).unwrap();
        let frame = Reference::new(&f, Focus::Body(Body::Earth));
        let area = rect(210., 105., 925., 500.);
        let input = test_input();
        let mut output = Frame::default();
        let mut g = Canvas::new(&mut output, &input);
        let mut camera = MapCamera::default();
        let map = camera.view(area, Focus::Body(Body::Earth), frame, &f, &[], false);
        for body in [0, 1] {
            let radius = [EARTH_RADIUS, MOON_RADIUS][body];
            let mut disks = [(Vec3::X * 1e8, 1.); 2];
            disks[body] = (Vec3::Z * (radius * 5.), radius);
            let view = View {
                map: &map,
                disks: &disks,
                ship: f.sample(),
                readout: (Path::Pilot, 0),
            };
            // Identical projections. Only the more distant chord crosses
            // the body's silhouette. Both of its endpoints are visible.
            let half_width = map.screen(Vec3::new(1., 0., 24_f64.sqrt())).0 - area.cx();
            for (depth, behind) in [(3., false), (8., true)] {
                let at = |x| Vec3::new(x, 0., 1.) * (depth * radius);
                for (path, line) in [
                    (Path::Pilot, ORBIT),
                    (Path::Pilot, PATCH),
                    (Path::Pilot, CHILD),
                    (Path::Planned(1), PLAN),
                    (Path::Planned(1), CHILD),
                    (Path::Target, TARGET),
                ] {
                    g.f.vertices.clear();
                    let mut phase = 0.;
                    view.stroke(&mut g, [at(-0.4), at(0.4)], path, line, 0., &mut phase);
                    let mut faint = false;
                    let mut bright = false;
                    for quad in g.f.vertices.chunks_exact(6) {
                        let distance = ((quad[0].x + quad[1].x) * 0.5 - area.cx()).abs();
                        let opacity = quad[0].color & 255;
                        if behind && distance < half_width {
                            // No opaque edging or glow behind the body.
                            assert_eq!(opacity, 51);
                            faint = true;
                        } else {
                            assert_ne!(opacity, 51);
                            bright |= opacity == 255;
                        }
                    }
                    assert!(bright && faint == behind);
                    if path != Path::Pilot {
                        let length = map.screen(at(0.4)).0 - map.screen(at(-0.4)).0;
                        assert!((phase - length % 11.).abs() < 0.001);
                    }
                }
            }
        }
    }

    #[test]
    fn zoomed_orbit_and_cached_seam_follow_the_conic_and_pick_the_right_pass() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.launch();
        f.set_throttle(0.);
        let radius: f64 = EARTH_RADIUS + 180_000.;
        let omega = (EARTH_G * EARTH_RADIUS.powi(2) / radius.powi(3)).sqrt();
        let at = |t: f64| {
            let (s, c) = (omega * t).sin_cos();
            Vec3::new(s, c, 0.) * radius
        };
        f.pos = at(0.);
        f.vel = f.pos.clockwise() * omega;
        let mut path = Track::default();
        path.forecast(&f, &[]);
        let samples = path.data.samples.len();
        let period = f.orbit().period.unwrap();
        // Advance within the refresh window without regenerating the forecast.
        f.time = 20.;
        f.pos = at(f.time);
        f.vel = f.pos.clockwise() * omega;
        let frame = Reference::new(&f, Focus::Path);
        path.layout(frame);
        assert!(path.data.closed);
        let mut camera = MapCamera::default();
        let viewport = rect(0., 0., 1340., 850.);
        let area = rect(210., 105., 925., 500.);
        for tilt in [0., 63., 119.] {
            camera.set_view(0., tilt, 48.);
            let map = camera.view(area, Focus::Path, frame, &f, &path.points, true);
            let mut count = 0;
            let mut worst = 0_f32;
            let mut wrapped = false;
            path.trace(&map, viewport, 0, f.sample(), |a, b| {
                let truth = map.project(at((a.t + b.t) * 0.5)).unwrap();
                let chord = map.screen((a.p + b.p) * 0.5);
                worst = worst.max(distance_sq(truth, chord).sqrt());
                wrapped |= b.t > period;
                count += 1;
            });
            assert!(wrapped && count > 5 && count < samples * 2);
            assert!(worst < 0.08, "maximum deviation {worst} px");
            for t in [f.time + 4.5, period + f.time - 4.5] {
                let mut input = test_input();
                (input.mx, input.my) = map.project(at(t)).unwrap();
                let mut output = Frame::default();
                let g = Canvas::new(&mut output, &input);
                let pick = path.pick(&map, &g, &f, 0).unwrap();
                fused_pick_matches_separate(&path, &map, &f, &input);
                assert!(pick.distance_sq.sqrt() < 0.08);
                assert!((pick.time - t).abs() < 0.01);
            }
        }
        assert_eq!(path.data.samples.len(), samples);
    }
}
