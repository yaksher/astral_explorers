//! Curved-track screening. Only an interval proven clear can bypass
//! detailed geometry. A candidate window by itself never causes damage.
use super::{ground::Parked, *};
use crate::encounter::sphere_window;
#[path = "coast_gap.rs"]
mod coast_gap;
#[path = "orbit_band.rs"]
mod orbit_band;
use coast_gap::Gap;

pub(super) const HORIZON: f64 = 64.;

#[derive(Debug, Default, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct EncounterStats {
    pub batches: usize,
    /// Long advances cleared by whole-orbit and relative drift bounds.
    pub long_coasts: usize,
    /// Quiet released bodies sampled directly at the accepted epoch.
    pub direct: usize,
    /// Pairs that overlapped on the chosen sweep axis, before the
    /// simultaneous displacement bounds and detailed search.
    pub swept_pairs: usize,
    pub candidates: usize,
    pub curved_intervals: usize,
    /// Sphere overlaps cleared with a fixed separating plane.
    pub hull_gaps: usize,
    pub cache_hits: usize,
    pub invalidations: usize,
    pub trials: usize,
    /// Accepted substeps coupling two elastic frames at a common load.
    pub coupled_steps: usize,
    /// Largest mean force (N) and section utilization on either frame
    /// in an accepted coupled substep. A quiet endpoint can hide a peak.
    pub coupled_peak_force: f64,
    pub coupled_peak_ratio: f64,
    pub release: ReleaseEnergy,
    pub casts: usize,
    pub refinements: usize,
    pub warm_starts: usize,
    /// Warp stopped at a safe frontier before its requested endpoint.
    pub limited: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
enum Path {
    Conic(Coast),
    Surface(Parked),
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
struct Key {
    body: Body,
    path: Path,
    // This envelope contains every rotation and both gear configurations.
    radius: f64,
}

impl Arc {
    fn clearance_acceleration(self) -> f64 {
        (self.body.mu() / self.body.radius().powi(2)).max(12.)
    }

    /// A one-tick trial only needs a yes/no answer. Bound the distance
    /// to a satellite by its entire circular orbit first. Close to any
    /// boundary fall back to the usual moving-sphere calculation.
    pub(super) fn clear_through(self, hull: f64, warp_floor: f64, dt: f64) -> bool {
        if dt > 0. && dt <= HORIZON {
            let r = self.local.r.len();
            let radius = self.body.radius();
            let floor = self.body.clear_radius(hull).max(radius + warp_floor);
            let acceleration = self.clearance_acceleration();
            // Use a larger margin than horizon's millimetre to cover
            // rounding of the radial bound and the satellite position.
            let travel = (self.local.v.len() + 0.5 * dt * acceleration) * dt + 1.;
            if r - floor > travel
                && (self.body.parent().is_none() || self.body.soi() - r > travel)
                && self.body.children().iter().all(|&child| {
                    let orbit = child.orbit_radius();
                    let gap = (r - orbit).abs() - child.soi();
                    gap > travel + dt * child.mean_motion() * orbit
                })
            {
                return true;
            }
        }
        self.horizon(hull, warp_floor) >= dt
    }

    /// Until first entry, gravity is bounded by surface gravity. The
    /// boundary of each child travels at constant speed in the parent
    /// frame. The same horizon also protects longer quiet steps against
    /// any of the thresholds which would force a warp rate change.
    pub(super) fn horizon(self, hull: f64, warp_floor: f64) -> f64 {
        let speed = self.local.v.len();
        let radius = self.body.radius();
        let floor = self.body.clear_radius(hull) - radius;
        let acceleration = self.clearance_acceleration();
        let reach = |gap: f64, v: f64| {
            let distance = (gap - 0.001).max(0.);
            if distance == 0. {
                0.
            } else {
                // v t + a t²/2 = distance, rationalized.
                2. * distance / (v + (v * v + 2. * acceleration * distance).sqrt())
            }
        };
        let air_or_ground = reach(self.local.r.len() - radius - floor.max(warp_floor), speed);
        let patch = self.patch_time(reach);
        HORIZON.min(air_or_ground).min(patch)
    }
}

impl Key {
    fn new(view: &intercraft::View<'_>, time: f64) -> Option<Self> {
        if view.thrust != 0. {
            return None;
        }
        let path = if let Some(s) = view.stationary {
            Path::Surface(s)
        } else if view.rest {
            return None;
        } else {
            let arc = Arc::new(view.body, time, view.pos, view.vel, view.coast);
            if arc.in_air() {
                return None;
            }
            Path::Conic(view.coast.unwrap_or(Coast {
                initial: arc.local,
                epoch: time,
                mu: view.body.mu(),
            }))
        };
        Some(Self {
            body: view.body,
            path,
            radius: view.hull.coast_radius(view.props.center),
        })
    }

    fn at(self, time: f64) -> Option<Vec3> {
        match self.path {
            Path::Conic(c) => Some(c.at(time)?.r + self.body.center(time).r),
            Path::Surface(p) => Some(p.at(self.body, time).0.r),
        }
    }

    /// World acceleration bound and the smallest possible orbital radius.
    fn bounds(self, start: State, time: f64, dt: f64) -> (f64, Option<f64>) {
        // Includes centripetal acceleration of a moving primary.
        let primary = self.body.center_acceleration();
        let (local, floor) = match self.path {
            Path::Conic(_) => {
                // Until the common patch horizon, gravity cannot exceed
                // surface gravity. Bound inward travel using that coarse
                // limit, then evaluate gravity at the lowest possible
                // radius. Keep the moving primary's motion separate.
                let s = start.relative_to(self.body.center(time));
                let r = self.body.radius();
                let mu = self.body.mu();
                let reach = dt * (s.v.len() + 0.5 * dt * mu / (r * r));
                let floor = r.max(s.r.len() - reach - 0.001);
                (mu / (floor * floor), Some(floor))
            }
            Path::Surface(_) => (
                self.body.angular_speed().powi(2)
                    * (self.body.radius() + self.body.terrain_bounds().1 + 10_000.),
                None,
            ),
        };
        (primary + local + 1e-6, floor)
    }
}

#[derive(Debug, Clone, Copy)]
struct End {
    time: f64,
    delta: Vec3,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Span {
    Clear,
    Possible(f64),
    Exhausted(f64),
}

/// Depth-first traversal ordered by epoch. Subcalls share the midpoint
/// sample. On budget exhaustion the left boundary of the first unvisited
/// interval is the earliest instant still requiring examination.
fn first(
    a: End,
    b: End,
    accel: f64,
    radius: f64,
    sample: &impl Fn(f64) -> Option<Vec3>,
    budget: &mut usize,
) -> Span {
    if *budget == 0 {
        return Span::Exhausted(a.time);
    }
    *budget -= 1;
    let h = b.time - a.time;
    let guard = 2e-8 + 4. * f64::EPSILON * (a.delta.len() + b.delta.len() + radius);
    let r = radius + guard;
    if a.delta.dot(a.delta) <= r * r {
        return Span::Possible(a.time);
    }
    if h <= 0. {
        return Span::Clear;
    }
    // For each projection onto a unit direction, the interpolation
    // remainder is at most A*h²/8. The same holds for the norm by taking
    // the projection along the error. Enlarge all sides before rejecting.
    let sag = accel * h * h * 0.125;
    let v = (b.delta - a.delta) * h.recip();
    let Some([lo, _]) = sphere_window(a.delta, v, r + sag, h) else {
        return Span::Clear;
    };
    // If the inner chord enters the contracted sphere, the actual
    // curve is inside there. Bracket first entry in time AND distance.
    if sag < r
        && let Some([hi, _]) = sphere_window(a.delta, v, r - sag, h)
        && (hi - lo) <= 1e-6
        && (hi - lo) * v.len() + 2. * sag <= 0.0005
    {
        return Span::Possible(a.time + lo);
    }
    // A tangent need not have an interior interval. Keep it eligible.
    let t = a.time + h * 0.5;
    if h <= 0.25e-6 && v.len() * h + 2. * sag <= 0.0005 || t == a.time || t == b.time {
        return Span::Possible(a.time + lo);
    }
    let Some(delta) = sample(t) else {
        return Span::Exhausted(a.time);
    };
    let mid = End { time: t, delta };
    match first(a, mid, accel, radius, sample, budget) {
        Span::Clear => first(mid, b, accel, radius, sample, budget),
        other => other,
    }
}

// Separate tight sweep keys from the conic and ephemeris records. The
// ordering is deterministic even for several bodies sharing a location.
struct Extent {
    id: usize,
    lo: f64,
    hi: f64,
    a: Vec3,
    b: Vec3,
    inflate: f64,
    accel: f64,
}

/// For two Kepler paths outside radius r about one moving primary,
/// |a1-a2| <= K |p1-p2| with K = 2 mu/r³. In the squared distance
/// identity, the radial term obeys this by the slope of mu/x² and
/// the angular term 2 x y (1-cos(theta)) scales by mu²/(x y)³.
///
/// If M bounds relative acceleration, the maximum separation is at
/// most the larger endpoint distance D plus M h²/8. Substitution
/// gives M <= K D / (1 - K h²/8) for the true maximum. The primary
/// acceleration cancels. Never apply this across a patch change.
#[derive(Clone, Copy)]
pub(super) struct Formation(f64);

impl Formation {
    pub(super) fn bound(self, p: Vec3, q: Vec3) -> f64 {
        self.0 * p.dot(p).max(q.dot(q)).sqrt() + 1e-9
    }

    pub(super) fn new(primary: Body, floor: f64, sag: f64) -> Option<Self> {
        let k = 2. * primary.mu() / floor.powi(3);
        (k * sag < 0.5).then(|| Self(k / (1. - k * sag)))
    }

    /// Use a translating frame for the broad sweep only when each
    /// individual bound improves. The reference stays on its original
    /// orbit. Neither the coasts nor their epochs are modified.
    fn center(self, tracks: &mut [Extent], keys: &[Key], sag: f64) {
        let origin = (tracks[0].a, tracks[0].b);
        for t in &*tracks {
            let d = (t.accel - 1e-9) / self.0;
            let a = t.a - origin.0;
            let b = t.b - origin.1;
            if a.dot(a).max(b.dot(b)) > d * d {
                return;
            }
        }
        for t in tracks {
            t.a = t.a - origin.0;
            t.b = t.b - origin.1;
            t.accel = self.bound(t.a, t.b);
            t.inflate = keys[t.id].radius + t.accel * sag + 1e-5;
        }
    }
}

/// Pick an axis with a large spread of track centres relative to
/// the average swept width. Selection only affects traversal cost.
/// Skip the extra pass for the usual handful of released stages.
pub(super) fn sweep_axis(tracks: impl ExactSizeIterator<Item = (Vec3, Vec3, f64)>) -> usize {
    if tracks.len() < 8 {
        return 0;
    }
    let mut low = [f64::INFINITY; 3];
    let mut high = [f64::NEG_INFINITY; 3];
    let mut width = [0.; 3];
    for (a, b, r) in tracks {
        let p = [a.x, a.y, a.z];
        let q = [b.x, b.y, b.z];
        for i in 0..3 {
            let center = p[i] + q[i];
            low[i] = low[i].min(center);
            high[i] = high[i].max(center);
            width[i] += (p[i] - q[i]).abs() + 2. * r;
        }
    }
    let mut best = 0;
    for i in 1..3 {
        if (high[i] - low[i]) * width[best] > (high[best] - low[best]) * width[i] {
            best = i;
        }
    }
    best
}

pub(super) fn coordinate(v: Vec3, axis: usize) -> f64 {
    [v.x, v.y, v.z][axis]
}

/// Relative displacement along the simultaneous straight chords is
/// linear. If it stays outside the expanded interval on any one axis,
/// neither acceleration nor a turn of either hull can close this gap.
fn separated(p: Vec3, q: Vec3, r: f64) -> bool {
    let clear = |a: f64, b: f64| (a > r && b > r) || (a < -r && b < -r);
    clear(p.x, q.x) || clear(p.y, q.y) || clear(p.z, q.z)
}

#[derive(Default, serde::Deserialize)]
pub(super) struct Index {
    from: f64,
    through: f64,
    certified: Vec<Key>,
    gaps: Vec<Gap>,
    #[serde(skip)]
    bands: Vec<orbit_band::Band>,
    #[serde(skip)]
    keys: Vec<Key>,
    #[serde(skip)]
    extents: Vec<Extent>,
}

impl serde::Serialize for Index {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // An expired proof no longer constrains the next step. Match
        // copy_clearance so rollback clones and checkpoints hash alike.
        let (certified, gaps) = if self.through > self.from {
            (self.certified.as_slice(), self.gaps.as_slice())
        } else {
            (&[][..], &[][..])
        };
        serde::Serialize::serialize(&(self.from, self.through, certified, gaps), serializer)
    }
}

pub(super) enum Screen {
    ClearTo(f64),
    Local,
    Limit(f64),
}

impl Flight {
    // The clearance key already contains the geometry. A search rebuild
    // needs only the live position and velocity at the start of the arc.
    fn track_state(&self, id: usize) -> State {
        if let Some(s) = self.ship(id) {
            State { r: s.pos, v: s.vel }
        } else {
            let p = self.piece(id);
            State { r: p.pos, v: p.vel }
        }
    }

    // A recent pair can keep the rotation-safe spheres overlapping
    // for many ticks after the actual surfaces have separated. If a
    // ship is turning or vibrating, Gap::reach cannot certify a plane.
    // In that case a fleet-wide conic search would immediately return
    // to the local sweep. The latter still tests every body.
    fn recovering_pair(&self) -> bool {
        let Some(hit) = self.last_collision else {
            return false;
        };
        let [Some(a), Some(b)] = hit.bodies.map(|id| self.ship(id)) else {
            return false;
        };
        if a.status != Status::Flying || b.status != Status::Flying {
            return false;
        }
        let [x, y] = [a.collider(0), b.collider(0)];
        let delta = y.pos - x.pos;
        let radius = x.hull.coast_radius(x.props.center) + y.hull.coast_radius(y.props.center);
        delta.dot(delta) <= radius * radius
            && (x.spin != Vec3::ZERO
                || y.spin != Vec3::ZERO
                || a.structure.vibrating()
                || b.structure.vibrating())
    }

    // Given a clear vacuum arc, this ship cannot shorten an ordinary
    // control tick. Still run its full step for power, crew, navigation
    // and any change in command authority as the batteries run down.
    pub(super) fn quiet_in_vacuum(&self) -> bool {
        self.status == Status::Flying
            && !self.sas()
            && !self.rcs()
            && self.throttle == 0.
            && self.controls_idle()
            && self.attitude.momentum == Vec3::ZERO
            && !self.gear.requested()
            && !self.driving()
            && !self.ground.on_pad()
            && self.ground.stationary().is_none()
            && !self.ground.transmitting
            && !self.ground.crush.forming()
            && !self.thermal.active()
            && !self.structure.vibrating()
            && self.stress.elastic_energy == 0.
            && self.stress.damage < 1.
    }
}

impl Index {
    /// A cached frontier selects the first local step. Rebuilding it
    /// from a later epoch can change the rounding of a subsequent hit.
    /// Retain the proof and its validity checks, never the search scratch.
    pub fn copy_clearance(&mut self, source: &Self) {
        self.from = source.from;
        self.through = source.through;
        if source.through > source.from {
            self.certified.clone_from(&source.certified);
            self.gaps.clone_from(&source.gaps);
        } else {
            self.certified.clear();
            self.gaps.clear();
        }
    }

    /// Valid only immediately after ClearTo. A free assembly can
    /// fracture before the pilot reaches its endpoint, so the usual
    /// trial and rollback path still owns those worlds.
    pub fn advance_clear(
        &self,
        f: &mut Flight,
        target: f64,
        warp: Option<usize>,
        stats: &mut EncounterStats,
    ) -> bool {
        debug_assert!(f.time >= self.from && target <= self.through);
        // The index excludes ground, atmosphere and third-body contact.
        // When at most one ship can interrupt, its actual endpoint
        // sets the common clock without a full-fleet rollback copy.
        if !f.companions.is_empty() {
            if !f.debris.is_empty() {
                return false;
            }
            if let Some(band) = warp {
                return f.coast_fleet(target, band);
            }
            if target - f.time > CONTROL_DT + 1e-9
                || !f.companions.iter().all(|s| s.quiet_in_vacuum())
            {
                return false;
            }
            f.advance_vehicle(target, None);
            assert!(f.advance_pieces(None).is_none());
            return true;
        }
        debug_assert_eq!(f.debris.len() + 1, self.certified.len());
        if f.debris.iter().any(Debris::can_split) {
            return false;
        }
        let start = f.time;
        f.advance_vehicle(target, warp);
        if f.time <= start {
            return true;
        }
        // Even a clear interval can end early on a change of warp
        // band or pilot topology. New pieces have no certified key.
        let origin = f.body.center(f.time);
        for (i, part) in f.debris.iter_mut().enumerate() {
            if let Some(key) = self.certified.get(i + 1)
                && let Path::Conic(path) = key.path
                && part.time == start
                && part.body == key.body
                && part.coast_to(
                    path,
                    f.time,
                    if part.body == f.body {
                        origin
                    } else {
                        part.body.center(f.time)
                    },
                )
            {
                stats.direct += 1;
            } else {
                part.step_to(f.time, &f.terrain);
                assert_eq!(part.time, f.time);
            }
        }
        true
    }

    pub fn invalidate(&mut self) {
        self.through = f64::NEG_INFINITY;
    }

    pub fn screen(
        &mut self,
        f: &Flight,
        target: f64,
        stats: &mut EncounterStats,
        budget: &mut usize,
    ) -> Screen {
        let start = f.time;
        if start >= self.through && target - start <= CONTROL_DT + 1e-9 && f.recovering_pair() {
            return Screen::Local;
        }
        // An inert companion is already flying with zero thrust.
        // Autopilot can still be armed on an ordinary coast.
        let driven = |s: &Flight| s.under_thrust() || s.status == Status::Pad;
        if f.autopilot
            || driven(f)
            || f.companions
                .iter()
                .any(|s| s.autopilot || s.inert_radius().is_none() && driven(s))
        {
            return Screen::Local;
        }
        self.keys.clear();
        for id in 0..f.body_count() {
            if id > 0
                && let Some(ship) = f.companions.get(id - 1)
                && let Some(radius) = ship.inert_radius()
                && let Some(coast) = ship.coast
            {
                let arc = ship.arc();
                if arc.in_air() {
                    return Screen::Local;
                }
                self.keys.push(Key {
                    body: ship.body,
                    path: Path::Conic(coast),
                    radius,
                });
                continue;
            }
            let mut view = f.collider(id);
            if view.thrust > 0. && !view.rest && f.ship(id).is_some_and(Flight::jets_idle_in_vacuum)
            {
                // Key::new must still exclude air and the patch horizon
                // ends before any ground, air or impact torque can act.
                view.thrust = 0.;
            }
            let Some(key) = Key::new(&view, start) else {
                return Screen::Local;
            };
            self.keys.push(key);
        }
        if start >= self.from && start < self.through {
            if self.keys == self.certified && self.gaps.iter().all(|gap| gap.valid(f)) {
                stats.cache_hits += 1;
                return Screen::ClearTo(target.min(self.through));
            }
            stats.invalidations += 1;
            self.through = start;
        }
        // The certified endpoint already includes each patch and air
        // boundary. Only a rebuild needs another horizon from this
        // epoch. Reuse the live states without rebuilding their hulls.
        let mut dt = HORIZON;
        for (id, key) in self.keys.iter().enumerate() {
            if let Path::Conic(coast) = key.path {
                let state = f.track_state(id);
                let arc = Arc::new(key.body, start, state.r, state.v, Some(coast));
                dt = dt.min(arc.horizon(key.radius, 0.));
            }
        }
        if dt <= CONTROL_DT {
            return Screen::Local;
        }
        // The optional direction proofs are part of this batch. A
        // failed rebuild must never leave old paths with new proofs.
        self.invalidate();
        self.gaps.clear();
        // Try at most once per request. Unknown or intersecting bands
        // must not repeat this work on every short search window.
        let long_end = target.min(start + 2048.);
        if stats.batches == 0
            && long_end - start > HORIZON
            && orbit_band::clear(
                f,
                long_end - start,
                &self.keys,
                &mut self.bands,
                &mut stats.swept_pairs,
            )
        {
            stats.batches += 1;
            stats.long_coasts += 1;
            self.from = start;
            self.through = long_end;
            self.certified.clone_from(&self.keys);
            return Screen::ClearTo(long_end);
        }
        let end = start + dt;
        self.extents.clear();
        let mut floor = Some(f64::INFINITY);
        let sag = dt * dt * 0.125;
        for (id, &key) in self.keys.iter().enumerate() {
            let state = f.track_state(id);
            let a = state.r;
            let Some(b) = key.at(end) else {
                return Screen::Local;
            };
            let (accel, lower) = key.bounds(state, start, dt);
            floor = if key.body == f.body {
                floor.zip(lower).map(|(x, y)| x.min(y))
            } else {
                None
            };
            let inflate = key.radius + accel * sag + 1e-5;
            self.extents.push(Extent {
                id,
                lo: 0.,
                hi: 0.,
                a,
                b,
                inflate,
                accel,
            });
        }
        stats.batches += 1;
        let formation = floor.and_then(|r| Formation::new(f.body, r, sag));
        if let Some(group) = formation {
            group.center(&mut self.extents, &self.keys, sag);
        }
        let axis = sweep_axis(self.extents.iter().map(|e| (e.a, e.b, e.inflate)));
        for track in &mut self.extents {
            let a = coordinate(track.a, axis);
            let b = coordinate(track.b, axis);
            track.lo = a.min(b) - track.inflate;
            track.hi = a.max(b) + track.inflate;
        }
        self.extents
            .sort_unstable_by(|a, b| a.lo.total_cmp(&b.lo).then(a.id.cmp(&b.id)));
        let mut frontier = end;
        for (i, x) in self.extents.iter().enumerate() {
            let a = self.keys[x.id];
            for y in &self.extents[i + 1..] {
                if y.lo > x.hi {
                    break;
                }
                stats.swept_pairs += 1;
                let p = y.a - x.a;
                let q = y.b - x.b;
                if separated(p, q, x.inflate + y.inflate) {
                    continue;
                }
                let b = self.keys[y.id];
                if a.body == b.body
                    && matches!((a.path, b.path), (Path::Surface(_), Path::Surface(_)))
                {
                    continue;
                }
                let radius = a.radius + b.radius + 1e-5;
                let mut accel = x.accel + y.accel;
                if let Some(group) = formation {
                    accel = accel.min(group.bound(p, q));
                    if separated(p, q, radius + 1e-5 + accel * sag) {
                        continue;
                    }
                }
                stats.candidates += 1;
                let before = *budget;
                let result = first(
                    End {
                        time: start,
                        delta: p,
                    },
                    End {
                        time: end,
                        delta: q,
                    },
                    accel,
                    radius,
                    &|t| Some(b.at(t)? - a.at(t)?),
                    budget,
                );
                stats.curved_intervals += before - *budget;
                match result {
                    Span::Clear => {}
                    Span::Possible(t) => {
                        if t <= start + CONTROL_DT
                            && matches!((a.path, b.path), (Path::Conic(_), Path::Conic(_)))
                            && let Some((gap, h)) = Gap::check(f, [x.id, y.id], p, accel)
                            && h > CONTROL_DT
                        {
                            self.gaps.push(gap);
                            stats.hull_gaps += 1;
                            frontier = frontier.min(start + h);
                            continue;
                        }
                        frontier = frontier.min(t);
                        if frontier <= start + CONTROL_DT {
                            return Screen::Local;
                        }
                    }
                    Span::Exhausted(t) => {
                        // Unvisited pairs might meet earlier still. Only
                        // use a partial prefix after all pairs were seen.
                        let last = i + 2 == self.extents.len();
                        return Screen::Limit(if last { frontier.min(t) } else { start });
                    }
                }
            }
        }
        self.from = start;
        self.through = frontier;
        self.certified.clone_from(&self.keys);
        Screen::ClearTo(frontier.min(target))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t02_trial_clearance_matches_the_exact_horizon_at_every_boundary() {
        for body in Body::ALL {
            for time in [0., 1_234_567.89] {
                for (hull, floor) in [(3., 0.), (2_000., body.navball_altitudes().1)] {
                    let check = |r| {
                        for v in [Vec3::ZERO, Vec3::Y * 8_000.] {
                            let arc = Arc {
                                body,
                                time,
                                local: State { r, v },
                                coast: None,
                            };
                            let h = arc.horizon(hull, floor);
                            for dt in [
                                0.,
                                1. / 120.,
                                CONTROL_DT,
                                HORIZON,
                                HORIZON.next_up(),
                                h.next_down(),
                                h,
                                h.next_up(),
                            ] {
                                assert_eq!(
                                    arc.clear_through(hull, floor, dt),
                                    h >= dt,
                                    "{body:?} at {time}, r={r:?}, h={h}, dt={dt}"
                                );
                            }
                        }
                    };
                    for gap in [-1., 0.0005, 1.01, 135., 1_000., 1_000_000.] {
                        let limit = body.clear_radius(hull).max(body.radius() + floor);
                        check(Vec3::X * (limit + gap));
                        if body.parent().is_some() {
                            check(Vec3::Y * (body.soi() - gap));
                        }
                        for &child in body.children() {
                            let center = child.orbit(time).r;
                            let offset = center.normalized() * (child.soi() + gap);
                            check(center - offset);
                            check(center + offset);
                            // The broad radial test overlaps here. The actual
                            // satellite lies on the other side of the orbit.
                            check(center * -1.);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn curved_mid_arc_graze_and_budget_frontier() {
        const R: f64 = 7_000_000.;
        const MU: f64 = 3.986004418e14;
        let omega = (MU / R.powi(3)).sqrt();
        let acceleration = MU / (R * R);
        let pass = |inward: f64, reverse: bool, mut budget: usize| {
            // Direct circular solution, independent of the Kepler evaluator.
            let sample = |t: f64| {
                let t = if reverse { 60. - t } else { t };
                let (s, c) = ((t - 30.) * omega).sin_cos();
                Some(Vec3::new(R * (c - 1.) + inward, R * s, 0.))
            };
            let end = |time| End {
                time,
                delta: sample(time).unwrap(),
            };
            let (a, b) = (end(0.), end(60.));
            if inward == 0. {
                assert!((a.delta.x + 3660.297263).abs() < 1e-6);
                assert!(
                    sphere_window(a.delta, (b.delta - a.delta) * (1. / 60.), 500., 60.).is_none()
                );
            }
            first(a, b, acceleration, 500., &sample, &mut budget)
        };
        for (offset, entry) in [(0., 29.933740197573), (500., 30.)] {
            let Span::Possible(a) = pass(offset, false, 128) else {
                panic!("missed the approach")
            };
            let Span::Possible(b) = pass(offset, true, 128) else {
                panic!("missed the exit")
            };
            assert!(
                (a - entry).abs() < 1e-6 && (b - entry).abs() < 1e-6,
                "{a} {b}"
            );
            assert!((a - entry).abs() * R * omega < 0.001 || offset == 500.);
        }
        for miss in [-501., 501., 500.001] {
            assert_eq!(pass(miss, false, 128), Span::Clear);
        }
        assert!(matches!(pass(499.999,false,128),Span::Possible(t) if t<30.));
        assert_eq!(pass(0., false, 1), Span::Exhausted(0.));
        assert!(matches!(pass(0.,false,6),Span::Exhausted(t) if t>0. && t<29.933741));
    }
}

#[cfg(test)]
#[path = "warp_fixture.rs"]
mod fixture;
