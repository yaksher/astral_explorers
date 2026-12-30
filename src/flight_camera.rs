//! Follow frames are inertial until the final conversion into the renderer's
//! local tangent frame. The camera never feeds a pose back to the simulation.
use super::*;
use crate::draw::{self, rect};
use flight::astronaut::Motion;
#[path = "flight_orbit.rs"]
mod controls;
use controls::{FlightOrbit, MAX_PITCH, MIN_PITCH};
const MODE_SECONDS: f64 = 2.;

#[path = "camera_pose.rs"]
mod pose;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Follow {
    #[default]
    Auto,
    Pair,
    Free,
    Orbital,
    Chase,
    Locked,
    Cabin,
}
impl Follow {
    fn next(self) -> Self {
        match self {
            Self::Auto | Self::Pair => Self::Free,
            Self::Free => Self::Orbital,
            Self::Orbital => Self::Chase,
            Self::Chase => Self::Locked,
            Self::Locked | Self::Cabin => Self::Auto,
        }
    }
    fn resolve(self, f: &Flight) -> Self {
        if self != Self::Auto {
            return self;
        }
        if let Some(t) = f.target_sample()
            && f.body == t.body
            && f.center_altitude() > 5000.
        {
            let delta = t.pos - f.pos;
            if delta.dot(delta) < 2000. * 2000. {
                return Self::Pair;
            }
        }
        Self::automatic(f)
    }
    fn automatic(f: &Flight) -> Self {
        if f.status != Status::Flying || f.grounded() {
            return Self::Free;
        }
        let orbit = f.orbit();
        let orbital = if orbit.apoapsis.is_some() {
            orbit.periapsis > 0. && f.body.pressure_at_altitude(orbit.periapsis) < 0.01
        } else {
            (f.pos - f.body.position(f.time)).len() > 1.5 * f.body.radius()
        };
        if orbital { Self::Orbital } else { Self::Free }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "AUTO",
            Self::Pair => "PAIR",
            Self::Free => "FREE",
            Self::Orbital => "ORBITAL",
            Self::Chase => "CHASE",
            Self::Locked => "LOCKED",
            Self::Cabin => "CABIN",
        }
    }
}

// Unit vectors pointing from the subject toward the eye and to screen right.
#[derive(Clone, Copy)]
struct Look {
    back: Vec3,
    right: Vec3,
}

#[derive(Clone, Copy)]
pub(crate) struct SuitAxes {
    right: Vec3,
    forward: Vec3,
    up: Vec3,
    free: bool,
}

impl SuitAxes {
    pub(crate) fn hatch_sticks(self, f: &Flight, sticks: Vec3) -> Vec3 {
        // The grip solver carries this tangent frame around corners. Keep
        // W toward the head even while the player orbits the camera.
        if f.eva().is_some_and(|eva| eva.motion == Motion::Gripping) {
            return Vec3::new(sticks.x, 0., sticks.z);
        }
        let Some(hatch) = f.suit_axes() else {
            return Vec3::ZERO;
        };
        let travel = self.right * sticks.x + self.forward * sticks.z;
        if self.free {
            let travel = travel + self.up * sticks.y;
            Vec3::new(
                travel.dot(hatch.right),
                travel.dot(hatch.up),
                travel.dot(hatch.out),
            )
        } else {
            let (right, out) = hatch.surface_axes(self.up);
            Vec3::new(travel.dot(right), sticks.y, travel.dot(out))
        }
    }

    pub(crate) fn course(self, delta: Vec3) -> Vec3 {
        Vec3::new(
            delta.dot(self.right),
            if self.free { delta.dot(self.up) } else { 0. },
            delta.dot(self.forward),
        )
    }
}

impl Camera {
    pub(crate) fn suit_axes(&self, f: &Flight) -> Option<SuitAxes> {
        let free = f.eva()?.motion == Motion::Jetpack;
        let up = f.up();
        let east = f.east();
        let south = east.cross(up);
        let world = |v: Vec3| east * v.x + up * v.y + south * v.z;
        if free {
            return Some(SuitAxes {
                right: world(self.right),
                forward: world(self.forward),
                up: world(self.up),
                free,
            });
        }
        // Preserve the movement heading when the camera looks straight down.
        let up = f.suit()?.up();
        let right = world(self.right);
        let horizontal = right - up * right.dot(up);
        let right = if horizontal.len() > 1e-6 {
            horizontal.normalized()
        } else {
            world(self.forward).cross(up).normalized()
        };
        Some(SuitAxes {
            right,
            forward: up.cross(right),
            up,
            free,
        })
    }
}
impl Look {
    fn turn(self, axis: Vec3, angle: f64) -> Self {
        Self {
            back: self.back.rotated(axis, angle),
            right: self.right.rotated(axis, angle),
        }
    }
    fn orbit(self, yaw: f64, elevation: f64) -> Self {
        let side = self.turn(self.back.cross(self.right), yaw);
        side.turn(side.right, -elevation)
    }
    // Swing the sight line on a great circle, then level the horizon.
    // Linear interpolation would collapse the axes at a half turn.
    fn blend(self, to: Self, t: f64) -> Self {
        let cross = self.back.cross(to.back);
        let angle = cross.len().atan2(self.back.dot(to.back));
        let axis = if cross.len() > 1e-10 {
            cross.normalized()
        } else {
            self.right
        };
        let end = self.turn(axis, angle);
        let roll = end
            .right
            .cross(to.right)
            .dot(to.back)
            .atan2(end.right.dot(to.right));
        let pose = self.turn(axis, angle * t);
        pose.turn(pose.back, roll * t)
    }
    // Keep the segment from the subject to the eye clear of the surface.
    // Up to the horizon use sphere intersection, beyond it use the tangent.
    fn above_ground(self, target: Vec3, f: &Flight, distance: f64) -> Self {
        let r = target.len();
        let up = target.normalized();
        let radius = f.body.radius();
        let floor = radius + f.terrain().height(f.body, up, f.time) + 0.55;
        let tangent = ((r - floor) * (r + floor)).max(0.).sqrt();
        let mut limit = if distance < tangent {
            -(tangent * tangent + distance * distance) / (2. * r * distance)
        } else {
            -tangent / r
        };
        let sine = up.dot(self.back).clamp(-1., 1.);
        // Sample the sight line from the eye inward at successively
        // shorter ranges. Only the part inside the relief shell needs
        // height queries. Lift the sight line over the highest obstruction.
        let side = (self.back - up * sine).normalized();
        let lift = |d: f64, limit: f64| {
            let s = sine.max(limit);
            let at = target + (up * s + side * (1. - s * s).max(0.).sqrt()) * d;
            if at.len() >= radius + f.body.terrain_bounds().1 + 1. {
                return limit;
            }
            let floor = radius + f.terrain().height(f.body, at.normalized(), f.time) + 0.55;
            limit
                .max(((floor - r) * (floor + r) - d * d) / (2. * r * d))
                .min(1.)
        };
        let mut d = distance;
        while d > 0.4 {
            limit = lift(d, limit);
            d *= 0.6;
        }
        if sine >= limit {
            return self;
        }
        // Lifting the sight line moves the eye sideways across sloping
        // ground. Recheck that endpoint or it can end up underground,
        // culling the entire planet for one frame of a zoom.
        for _ in 0..6 {
            let next = lift(distance, limit);
            let rise = (next - limit) * distance;
            limit = next;
            if rise < 0.001 {
                break;
            }
        }
        // On steep faces the lift can move the eye *into* a cliff
        // faster than it rises. Bracket a clear endpoint toward the
        // zenith, retaining the safe side even on a non-monotone ridge.
        if lift(distance, limit) > limit + 0.001 / distance {
            let mut blocked = limit;
            limit = 1.;
            for _ in 0..12 {
                let trial = (blocked + limit) * 0.5;
                if lift(distance, trial) > trial {
                    blocked = trial;
                } else {
                    limit = trial;
                }
            }
        }
        let axis = self.back.cross(up);
        let axis = if axis.len() > 1e-9 {
            axis.normalized()
        } else {
            self.right
        };
        self.turn(axis, limit.asin() - sine.asin())
    }
}

#[derive(Clone, Copy)]
struct Framing {
    // From the model origin to the center of mass, in craft axes.
    from_tip: Vec3,
    range: f64,
}
impl Framing {
    fn fit(size: StackSize, f: &Flight, (tip, hull): (Vec3, Vec3)) -> Self {
        let right = f.right();
        let nose = f.direction();
        let offset = tip * -1.;
        let from_tip = Vec3::new(
            offset.dot(right),
            offset.dot(nose),
            offset.dot(right.cross(nose)),
        );
        let extent =
            (f64::from(size.axial) + from_tip.y).max(f64::from(size.overhang) - from_tip.y);
        // The stack misses wings, wide arrays, offset cargo and rover
        // wheels. Keep the framing margin on the longest physical axis.
        let reach = extent.max(hull.x).max(hull.y).max(hull.z);
        Self {
            from_tip,
            range: (reach * 3.6).max((reach * 4.6).clamp(1.5, 30.)),
        }
    }
    fn blend(self, to: Self, t: f64) -> Self {
        Self {
            from_tip: self.from_tip + (to.from_tip - self.from_tip) * t,
            range: self.range + (to.range - self.range) * t,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
enum Chase {
    #[default]
    Idle,
    Velocity,
    Target,
    PolarTarget,
}

#[derive(Clone, Default)]
pub(crate) struct FlightCamera {
    pub mode: Follow,
    orbit: FlightOrbit,
    active: Option<Follow>,
    chase: Chase,
    basis: Option<Look>,
    transition: Option<(Look, f64)>,
    fit: Option<Framing>,
    size: (f32, f32),
    parts: Option<usize>,
    separation: Option<(Framing, f64)>,
    pub distance: f64,
    // Derived from the practice origin on launch, replay and load.
    strike_height: Option<f64>,
    lunar_impact: Option<flight::LunarApproach>,
}

fn ease(t: f64) -> f64 {
    t * t * (3. - 2. * t)
}

impl FlightCamera {
    pub(crate) fn frame_lunar_impact(&mut self, angle: flight::LunarApproach) {
        self.lunar_impact = Some(angle);
    }

    pub(crate) fn lunar_site(&self, f: &Flight) -> Option<Vec3> {
        self.lunar_impact?;
        if self.mode != Follow::Auto || f.body != Body::Moon || f.eva().is_some() {
            return None;
        }
        // Anchor the shot to the original terrain, even after excavation.
        let (s, c) = (f.body.angular_speed() * f.time).sin_cos();
        let radius = f.body.radius() + astral_explorers::terrain::height(f.body, Vec3::Y, 0.);
        Some((f.body.position(f.time) - f.pos) + Vec3::new(s, c, 0.) * radius)
    }

    pub(crate) fn frame_strike(&mut self, height: f32) {
        self.strike_height = Some(f64::from(height));
    }

    pub(crate) fn center_grip(&mut self) {
        let home = FlightOrbit::default();
        self.orbit.yaw = home.yaw;
        self.orbit.elevation = home.elevation;
        self.orbit.pan = home.pan;
        self.cancel_drag();
    }

    pub fn set_view(&mut self, name: &str, zoom: f64) -> Result<(), &'static str> {
        self.mode = match name {
            "auto" => Follow::Auto,
            "free" => Follow::Free,
            "orbital" => Follow::Orbital,
            "chase" => Follow::Chase,
            "locked" => Follow::Locked,
            "cabin" => Follow::Cabin,
            _ => return Err("Expected auto, free, orbital, chase, locked or cabin"),
        };
        self.orbit.zoom = zoom.clamp(1e-6, 3.) as f32;
        self.orbit.displayed = None;
        Ok(())
    }
    pub fn toggle_cabin(&mut self) {
        self.mode = if self.mode == Follow::Cabin {
            Follow::Auto
        } else {
            Follow::Cabin
        };
        self.active = None;
        self.orbit = FlightOrbit::default();
        self.basis = None;
        self.transition = None;
    }
    pub fn cancel_drag(&mut self) {
        self.orbit.release();
    }
    /// A brief kick and a slow pull back from the suit. Leave the saved
    /// camera, the player's zoom and the simulation clock alone.
    pub(crate) fn loss_shot(&self, age: f32) -> Self {
        let mut shot = self.clone();
        let t = f64::from(age);
        let ease = 1. - (-1.3 * t).exp();
        let kick = (43. * t).sin() * (-10. * t).exp();
        shot.orbit.zoom = (1.12 - 0.48 * ease + 0.08 * kick) as f32;
        shot.orbit.displayed = None;
        shot.orbit.pan = [0.; 2];
        shot.orbit.elevation = self.orbit.elevation.clamp(0.1, 0.6) + 0.30 * ease + 0.05 * kick;
        shot.orbit.yaw += 0.22 * ease + 0.045 * kick;
        shot
    }
    pub(crate) fn touch_pinch(&mut self, pinch: f32) {
        // Drop the mirrored one-finger orbit even on the frame the second
        // finger lands. Apply the same range limits and easing as wheel zoom.
        self.cancel_drag();
        if pinch != 0. && pinch.is_finite() {
            self.orbit.magnify(f64::from(pinch).clamp(-10., 10.).exp());
        }
    }
    #[cfg(test)]
    pub(crate) fn touch_camera_values(&self) -> (f64, f64, f32) {
        (self.orbit.yaw, self.orbit.elevation, self.orbit.zoom)
    }
    pub fn update(&mut self, g: &Canvas, cycle: bool, captured: bool) {
        if cycle {
            self.mode = self.mode.next();
            self.orbit.pan = [0.; 2];
        }
        if g.hit(b'C') || g.hit(b'`') {
            *self = Self {
                strike_height: self.strike_height,
                lunar_impact: self.lunar_impact,
                ..Self::default()
            };
        }
        self.orbit.navigate(g, captured);
    }
    pub fn active(&self) -> Follow {
        self.active.unwrap_or(self.mode)
    }
    fn chase_frame(&self, f: &Flight, surface: Look, orbital: Look) -> (Chase, Look) {
        let space = Follow::automatic(f) == Follow::Orbital;
        let base = if space { orbital } else { surface };
        let mut vertical = base.back.cross(base.right);
        let (source, v) = if let Some(target) = f.relative_motion() {
            let sight = target.bearing;
            let alignment = sight.dot(vertical).abs();
            // Use a different up axis near an orbital pole. Hysteresis
            // prevents alternating frames as the target crosses the cap.
            let threshold = if self.chase == Chase::PolarTarget {
                0.7
            } else {
                0.9
            };
            if space && alignment > threshold {
                vertical = orbital.back;
                (Chase::PolarTarget, sight)
            } else {
                (Chase::Target, sight)
            }
        } else {
            let v = f.reference_velocity();
            if v.len() <= 5. || v.dot(vertical).abs() >= v.len() * 0.99 {
                return (Chase::Idle, base);
            }
            (Chase::Velocity, v)
        };
        let right = v.cross(vertical);
        if right.len() < 1e-8 {
            return (Chase::Idle, base);
        }
        let right = right.normalized();
        (
            source,
            Look {
                right,
                back: right.cross(vertical),
            },
        )
    }

    /// Re-express a bearing in the new basis, keeping the eye in place.
    fn set_bearing(&mut self, frame: Look, back: Vec3) {
        self.orbit.yaw = back.dot(frame.right).atan2(back.dot(frame.back));
        let up = frame.back.cross(frame.right);
        self.orbit.elevation = back
            .dot(up)
            .clamp(-1., 1.)
            .asin()
            .clamp(MIN_PITCH, MAX_PITCH);
    }

    fn follow(&mut self, f: &Flight, dt: f64) -> Look {
        let east = f.east();
        let surface = Look {
            back: east.cross(f.up()),
            right: east,
        };
        let orbital = Look {
            back: Vec3::Y,
            right: Vec3::X,
        };
        // Only a manual request for Orbital falls back to Chase near terrain.
        if self.mode == Follow::Orbital
            && f.center_altitude() < 2000. + f.body.terrain_bounds().1
            && f.center_altitude() - f.terrain().height(f.body, f.up(), f.time) < 2000.
        {
            self.mode = Follow::Chase;
        }
        let mode = self.mode.resolve(f);
        let mut chase = Chase::Idle;
        let mut frame = match mode {
            Follow::Auto => unreachable!(),
            Follow::Free => surface,
            Follow::Cabin => f.hatch().map_or(surface, |h| Look {
                back: h.out,
                right: h.right,
            }),
            Follow::Pair => Look {
                back: Vec3::Z,
                right: Vec3::X,
            },
            Follow::Orbital => orbital,
            Follow::Chase => {
                let (source, basis) = self.chase_frame(f, surface, orbital);
                chase = source;
                basis
            }
            Follow::Locked => Look {
                back: f.direction() * -1.,
                right: f.right(),
            },
        };
        if self.active != Some(mode) || self.chase != chase {
            self.transition = self.basis.map(|prev| (prev, 0.));
            if self.basis.is_none() {
                match mode {
                    Follow::Free if self.mode == Follow::Auto && self.lunar_impact.is_some() => {
                        self.orbit.elevation = 0.62;
                        self.orbit.yaw = -0.35;
                    }
                    Follow::Cabin
                        if self.orbit.yaw == FlightOrbit::default().yaw
                            && self.orbit.elevation == FlightOrbit::default().elevation
                            && f.pilot_slot().is_some_and(|slot| {
                                f.display_group().instances[slot].part
                                    == astral_explorers::craft::Part::WrenCabin
                            }) =>
                    {
                        // A port-side aircraft door looks out beneath the
                        // wing. Start just forward of it, near sill height.
                        self.orbit.yaw = -0.72;
                        self.orbit.elevation = 0.035;
                    }
                    Follow::Pair => {
                        self.orbit.yaw = -0.32;
                        self.orbit.elevation = 0.42;
                    }
                    Follow::Orbital => {
                        // Start with the limb in view even at a small moon.
                        let r = f.body.radius();
                        let limb = (r / (r + f.center_altitude().max(0.))).acos();
                        let initial =
                            surface.orbit(self.orbit.yaw, self.orbit.elevation.max(limb - 0.10));
                        self.set_bearing(frame, initial.back);
                    }
                    _ => {}
                }
            }
            self.active = Some(mode);
            self.chase = chase;
        }
        if let Some((start, elapsed)) = self.transition {
            // Roll into the new reference axes without sweeping the eye
            // around the vehicle. Keep accepting orbit input during the turn.
            let t = ((elapsed + dt) / MODE_SECONDS).min(1.);
            let previous = self
                .basis
                .unwrap_or(start)
                .orbit(self.orbit.yaw, self.orbit.elevation);
            if t < 1. {
                frame = start.blend(frame, ease(t));
            }
            self.transition = (t < 1.).then_some((start, elapsed + dt));
            self.set_bearing(frame, previous.back);
        }
        self.basis = Some(frame);
        frame.orbit(self.orbit.yaw, self.orbit.elevation)
    }

    fn framing(&mut self, f: &Flight, size: StackSize, frame: (Vec3, Vec3), dt: f64) -> Framing {
        let dimensions = (size.axial, size.overhang);
        // Losing a wing or a side booster can move the mass center
        // without shortening the stack. Ignore fuel burn and seam damage
        // that leave the visible parts in place.
        let count = f.display_group().instances.len();
        let cut = self.parts.replace(count).is_some_and(|prev| prev != count);
        if self.size != dimensions || cut {
            // The model tip is continuous through a cut, even when the
            // mass origin jumps. A second cut starts at the displayed pose.
            self.separation = self.fit.map(|prev| (prev, 0.));
            self.size = dimensions;
        }
        let mut fit = Framing::fit(size, f, frame);
        if let Some((start, elapsed)) = self.separation {
            let t = elapsed / 0.78;
            self.separation = (t < 1.).then_some((start, elapsed + dt));
            if t < 1. {
                fit = start.blend(fit, ease(t));
            }
        } else if let Some(previous) = self.fit {
            // Burning fuel moves the pivot, never the requested range.
            fit.range = previous.range;
        }
        self.fit = Some(fit);
        fit
    }

    /// Follow a natural entry only when the observer is grounded in Auto.
    /// Keep the impact site in the rotating surface frame while the flash
    /// decays. The other camera modes still orbit the pilot normally.
    pub(crate) fn meteor_subject(&self, f: &Flight) -> Option<(Vec3, f64)> {
        if self.mode != Follow::Auto || !f.grounded() || f.eva().is_some() {
            return None;
        }
        // Frame the midpoint and pull back as the wakes diverge.
        // Leave distant entries out of the shot.
        fn pair(center: Vec3, range: f64, offsets: impl Iterator<Item = Vec3>) -> (Vec3, f64) {
            let offset = offsets
                .filter(|v| v.dot(*v) < (2. * range).powi(2))
                .min_by(|a, b| a.dot(*a).total_cmp(&b.dot(*b)))
                .unwrap_or(Vec3::ZERO);
            (center + offset * 0.5, range.hypot(1.25 * offset.len()))
        }
        for e in f.events().iter().rev() {
            if let flight::Cue::Explosion { part, .. } = e.cue
                && part.natural()
            {
                let age = f.time - e.time;
                if !(0.0..1.55).contains(&age) {
                    continue;
                }
                let site = (e.pos - f.pos) + e.vel * age;
                let others = f.events().iter().filter_map(|other| {
                    if other.id != e.id
                        && (e.time - other.time).abs() < 0.1
                        && matches!(other.cue, flight::Cue::Explosion { part: p, .. } if p == part)
                    {
                        Some(other.pos - f.pos + other.vel * (f.time - other.time) - site)
                    } else {
                        None
                    }
                });
                let pullback = (age / 0.95).clamp(0., 1.);
                let pullback = pullback * pullback * (3. - 2. * pullback);
                let (site, range) = pair(site, 135. + f64::from(e.radius) * 72., others);
                let range = range * (1. + 0.53 * pullback);
                return Some((site + f.up() * (range * (0.09 + 0.045 * pullback)), range));
            }
        }
        let mut rocks = f
            .debris()
            .iter()
            .filter(|d| d.natural() && d.body == f.body && !d.parked());
        let d = rocks.next()?;
        let position = d.pos - f.body.position(f.time);
        let h = position.len() - f.body.radius();
        if h > f.body.atmosphere() || (d.vel - f.vel).len() < 80. {
            return None;
        }
        let range = 50. + f64::from(d.instances()[0].width()) * d.rock_scale() * 26.;
        let others = rocks
            .filter(|other| other.instances()[0].part == d.instances()[0].part)
            .map(|other| other.pos - d.pos);
        let ground = 1. - (h / 2400.).clamp(0., 1.);
        let offset = (d.vel - f.vel).normalized() * (-range * 0.13);
        Some(pair(
            d.pos - f.pos + offset,
            range * (1. + 0.9 * ground),
            others,
        ))
    }

    pub(super) fn view(&mut self, area: Rect, size: StackSize, f: &Flight, dt: f64) -> Camera {
        let frame = f.model_frame();
        let tip = frame.0;
        let fit = self.framing(f, size, frame, dt);
        let offset = fit.from_tip;
        let mut target = tip
            + f.right() * offset.x
            + f.direction() * offset.y
            + f.right().cross(f.direction()) * offset.z;
        let mut near = fit.range;
        let mut suit_view = None;
        let mut riser_offset = Vec3::ZERO;
        let strike = self
            .strike_height
            .filter(|_| self.mode == Follow::Auto && f.body == Body::Earth && f.eva().is_none());
        let lunar_site = self.lunar_site(f);
        if let Some(site) = lunar_site {
            // Include the pilot and the detached tank in the opening shot.
            // At long range stay near the crater. V still follows the pilot.
            let mut extent = Vec3::ZERO - site;
            for d in f.debris() {
                let offset = (d.pos - f.pos) - site;
                if offset.len() > extent.len() {
                    extent = offset;
                }
            }
            let span = extent.len();
            let nearby = 1. - ease(((span - 12.) / 30.).clamp(0., 1.));
            target = site + extent * (0.5 * nearby);
            near = (1.85 * span + 4.).clamp(15., 42.);
        } else if let Some(height) = strike {
            // Anchor to the rotating launch deck. Tracking the pilot would
            // chase the severed nose and lose the rest of the collision.
            let (s, c) = (Body::Earth.angular_speed() * f.time).sin_cos();
            let breakup = ease(((f.time - 0.08) / 0.6).clamp(0., 1.));
            let aim = height * (1. - 0.36 * breakup);
            target = Vec3::new(s, c, 0.) * (flight::EARTH_RADIUS + aim) - f.pos;
            near = height * 2.35;
        } else if let Some((point, range)) = self.meteor_subject(f) {
            target = point;
            near = range;
        } else if let Some(eva) = f.eva()
            && eva.motion == Motion::Gripping
            && let Some(suit) = f.suit()
            && let Some(hatch) = f.hatch()
        {
            // The rail is upright until the first step onto the hull.
            // On the surface +Z runs toward the head, so screen right
            // when looking down +Z is the model's negative X axis.
            let (normal, forward, right) = if eva.on_rail() {
                (hatch.out, hatch.up, hatch.right)
            } else {
                (suit.direction(), eva.facing, suit.right() * -1.)
            };
            let frame = Look {
                back: forward * -1.,
                right,
            };
            let pitch = (self.orbit.elevation + 0.6).clamp(0.22, MAX_PITCH);
            self.orbit.elevation = pitch - 0.6;
            // A slight shoulder view reveals the handholds beside the pack.
            let yaw = self.orbit.yaw + 0.16;
            suit_view = Some(frame.orbit(yaw, pitch));
            target = eva.feet - f.pos
                + if eva.on_rail() {
                    forward * 0.71
                } else {
                    normal * 0.42 + forward * 0.15
                };
            near = 4.2;
        } else if let Some(eva) = f.eva()
            && matches!(eva.motion, Motion::Jetpack | Motion::Falling)
            && let Some(suit) = f.suit()
            && (suit.in_atmosphere() || crew_scene::tumble(suit) > 0.)
            && (eva.motion == Motion::Jetpack || f.under_canopy())
        {
            // Keep the horizon stable when the pilot tumbles away from a
            // spinning capsule. In air, track the risers as the wing fills.
            let up = suit.up();
            let right = if f.under_canopy() && eva.canopy.heading != Vec3::ZERO {
                eva.canopy.heading.cross(up).normalized()
            } else {
                suit.east()
            };
            let back = right.cross(up);
            suit_view = Some(Look { back, right }.orbit(self.orbit.yaw, self.orbit.elevation));
            let length = canopy::personal_length(f);
            target = suit.pos - f.pos;
            if length > 0. {
                riser_offset = canopy::personal_axis(f) * (0.85 * length);
            }
            near = 4.9 + 2.7 * length;
        } else if let Some(eva) = f.eva()
            && let Some(hatch) = f.suit_axes()
        {
            let (right, back) = if eva.motion == Motion::Jetpack {
                (hatch.right, hatch.out)
            } else {
                hatch.surface_axes(f.suit().unwrap().up())
            };
            let arm = eva.motion == Motion::AccessArm;
            let delta = hatch.sill - eva.feet;
            let (yaw, pitch) = match eva.motion {
                // Look from beside and just below the ladder, clear of the
                // truss directly in front of the hatch on the launch pad.
                Motion::Climbing => (1.73, -0.31),
                Motion::AccessArm => (0., 0.),
                Motion::Jetpack => (0.23, 0.),
                _ => (0.41, 0.),
            };
            let look = Look { back, right }.orbit(
                self.orbit.yaw + yaw,
                (self.orbit.elevation + pitch).clamp(MIN_PITCH, MAX_PITCH),
            );
            target = eva.feet - f.pos + back.cross(right) * 0.71;
            if arm {
                target = target + delta * 0.42;
            }
            near = if arm { 5.3 + delta.len() * 0.62 } else { 4.9 };
            suit_view = Some(look);
        } else if self.mode == Follow::Cabin
            && let Some(hatch) = f.hatch()
        {
            use astral_explorers::craft::Spec;
            let pod = f.display_group().instances[hatch.slot];
            let panel = pod.boarding_hatch().unwrap().panel;
            if pod.part.pod() {
                target = hatch.sill - f.pos + hatch.up * f64::from(1.20 * Spec::POD_HEIGHT_SCALE)
                    - hatch.out * (hatch.stand_off + f64::from(0.705 * Spec::POD_SCALE));
                near = f64::from(3.6 * Spec::POD_HEIGHT_SCALE);
            } else {
                let mid = 0.6 * panel.height;
                target = hatch.sill - f.pos + hatch.up * f64::from(mid)
                    - hatch.out * (hatch.stand_off - f64::from(panel.depth(mid)));
                near = 3.6;
            }
        } else if self.mode.resolve(f) == Follow::Pair
            && let Some(other) = f.target_sample()
            && let Some(b) = f.target_radius()
        {
            let delta = other.pos - f.pos;
            let distance = delta.len();
            // Aim between the outer ends, accounting for different
            // vehicle sizes. Keep the player's zoom and orbit controls.
            let a = f64::from(size.height()) * 0.56;
            let shift = (0.5 * (distance + b - a)).clamp(0., distance);
            target = delta.normalized() * shift;
            let span = (a + shift).max(b + distance - shift) * 2.;
            let aspect = f64::from(area.h / area.w);
            near = near.max(b * 3.1).max(span * (2.24 * aspect).max(0.96));
        }
        self.distance = self.orbit.range(near, dt);
        if let Some(site) = lunar_site {
            // Zoom towards the intact craft before impact and the site
            // afterwards, rather than through empty space between them.
            let anchor = if f.has_control() { Vec3::ZERO } else { site };
            target = anchor + (target - anchor) * (self.distance / near).min(1.);
        }
        if riser_offset != Vec3::ZERO {
            // Frame the full canopy at normal range. Follow the eased zoom
            // down the lines to the pilot's hands for close views.
            target = target + riser_offset * (1.5 * self.distance / near - 0.5).clamp(0., 1.);
        }
        let primary = f.up() * (f.body.radius() + f.center_altitude());
        let desired = suit_view.unwrap_or_else(|| self.follow(f, dt));
        let look = desired.above_ground(primary + target, f, self.distance);
        // Stop accumulating downward drag once terrain blocks a local
        // view. Reversing the gesture must lift the camera immediately.
        if desired.back != look.back
            && suit_view.is_none()
            && self.active == Some(Follow::Free)
            && self.transition.is_none()
        {
            self.orbit.elevation = look.back.dot(f.up()).clamp(-1., 1.).asin().min(MAX_PITCH);
        }
        let east = f.east();
        let up = f.up();
        let south = east.cross(up);
        let local = |v: Vec3| Vec3::new(v.dot(east), v.dot(up), v.dot(south));
        Camera {
            eye: local(target + look.back * self.distance),
            forward: local(look.back * -1.),
            right: local(look.right),
            up: local(look.back.cross(look.right)),
            // Keep the tall pair clear of the navball. The preview has
            // its own right-hand viewport and no instruments.
            center: if strike.is_some() && area.x == 0. {
                (area.w * 0.30, area.cy() + area.y)
            } else {
                (area.cx(), area.cy())
            },
            focal: 0.5 * f64::from(area.h) / (0.5 * self.orbit.fov.to_radians()).tan(),
            tip: local(tip),
        }
    }

    pub(crate) fn suit_axes(&self, area: Rect, f: &Flight, dt: f64) -> Option<SuitAxes> {
        let mut cam = self.clone().view(area, f.display_group().size, f, dt);
        self.pan(&mut cam);
        cam.suit_axes(f)
    }

    fn pan(&self, cam: &mut Camera) {
        if self.orbit.pan != [0.; 2] {
            let look = Look {
                back: cam.forward * -1.,
                right: cam.right,
            }
            .orbit(self.orbit.pan[0], self.orbit.pan[1]);
            cam.forward = look.back * -1.;
            cam.right = look.right;
            cam.up = look.back.cross(look.right);
        }
    }

    /// Apply optical controls after automatic framing, including the
    /// parachute. The HUD moves the pivot but the lens covers the full window.
    pub(super) fn aim(&self, g: &mut Canvas, cam: &mut Camera, size: StackSize, area: Rect) {
        cam.focal *= f64::from(g.h) / f64::from(area.h);
        self.pan(cam);
        let pixels = f64::from(size.height()) * cam.focal / self.distance;
        if pixels < 16. {
            let opacity = ((16. - pixels) / 9.).min(1.);
            let (x, y) = cam.screen(cam.view_vector(cam.eye * -1.));
            for (c, w) in [(draw::INK, 4.), (draw::WHITE, 1.8)] {
                let color = draw::alpha(c, (255. * opacity) as u8);
                g.ring(x, y, 7., w, color);
                for side in [-1., 1.] {
                    g.line((x + 7. * side, y), (x + 13. * side, y), w, color);
                }
            }
            g.fill(rect(x - 1.5, y - 1.5, 3., 3.), draw::GOLD);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        clouds::CloudQuality,
        editor::{Departure, Editor},
        mission::Mission,
        platform::{self, Frame, test_input},
    };
    use astral_explorers::{craft::Craft, pilot::Command};

    const AREA: Rect = rect(0., 77., 1340., 520.);

    fn suit_mission(departure: Departure) -> Mission {
        let mut editor = Editor::default();
        editor.craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        Mission::depart(&editor, departure, false).unwrap()
    }

    fn draw_suit(mission: &mut Mission, frame: &mut Frame, key: usize) {
        let mut input = test_input();
        input.keys[key] = 1;
        let mut g = Canvas::new(frame, &input);
        mission.draw(&mut g, 0., &mut None, &mut CloudQuality::default());
        g.f.active_labels = g.text_count;
    }

    #[test]
    #[ignore = "export calibrated rotor views for native Metal replay"]
    fn wren_rotor_exposures() {
        let path = std::env::var("ASTRAL_ROTOR_CAPTURE").unwrap();
        let file = std::env::var("ASTRAL_WREN_DESIGN").unwrap();
        let mut game = crate::Game::default();
        game.open_bench(true);
        game.editor.replace(crate::capture_craft(&file).unwrap());
        game.start_flight(Departure::Runway);
        let mut input = test_input();
        input.dt = 0.;
        for (label, steps, power, angle) in [
            ("idle", 0, 0., -1.39),
            ("spin", 3, 1., -1.39),
            ("nose", 80, 1., -1.39),
            ("next", 1, 1., -1.39),
            ("side", 1, 1., 0.06),
            ("against", 1, 1., -1.12),
            ("coast", 48, 0., -1.39),
            ("slow", 60, 0., -1.39),
            ("last-sweep", 0, 0., -1.39),
            ("solid", 0, 0., -1.39),
            ("next-solid", 1, 0., -1.39),
        ] {
            let m = game.mission();
            m.run.command(Command::Throttle(power));
            m.advance(steps as f64 / 60.);
            if matches!(label, "last-sweep" | "solid") {
                let target = if label == "last-sweep" { 2.05 } else { 2. };
                for _ in 0..120 {
                    if m.run.sim.propeller_hz(0).unwrap() < target {
                        break;
                    }
                    m.advance(1. / 60.);
                }
                let hz = m.run.sim.propeller_hz(0).unwrap();
                assert!(hz < target && (hz >= 2.) == (label == "last-sweep"));
            }
            let f = &m.run.sim;
            eprintln!(
                "{label} t={} hz={} angle={}",
                f.time,
                f.propeller_hz(0).unwrap(),
                f.propeller_angle(0).unwrap()
            );
            m.camera = FlightCamera::default();
            m.camera.set_view("cabin", 0.78).unwrap();
            m.camera.orbit.yaw = angle;
            m.camera.orbit.elevation = 0.04;
            let frame = platform::test_record(&mut game, &input);
            std::fs::write(format!("{path}-{label}.kfr"), frame.encode().unwrap()).unwrap();
        }
    }

    #[test]
    fn wren_cabin_view_starts_forward_of_the_door_and_keeps_manual_orbit() {
        let c = Craft::decode("KSP19 0 1 ~0322a~0323a~0301a[1.3:0.34:3.5:F:70:0]").unwrap();
        let f = Flight::try_new(&c).unwrap();
        let mut cam = FlightCamera::default();
        cam.toggle_cabin();
        let first = cam.follow(&f, 0.);
        let hatch = f.hatch().unwrap();
        assert!(first.back.dot(hatch.right) < -0.55);
        assert!(first.back.dot(hatch.out) > 0.65);
        assert!(first.back.dot(hatch.up).abs() < 0.05);
        cam.orbit.yaw = 0.3;
        assert!(cam.follow(&f, 0.).back.dot(hatch.right) > 0.2);
        cam.toggle_cabin();
        cam.toggle_cabin();
        cam.orbit.yaw = 0.58;
        cam.orbit.zoom = 1.25;
        assert!(cam.follow(&f, 0.).back.dot(hatch.right) > 0.48);
        assert_eq!(cam.orbit.zoom, 1.25);
    }

    #[test]
    fn astronaut_camera_reverses_arm_controls_and_keeps_ladder_vertical() {
        let mut mission = suit_mission(Departure::Boarding);
        let mut frame = Frame::default();
        mission.camera.orbit.yaw = std::f64::consts::PI;
        draw_suit(&mut mission, &mut frame, b'S' as usize);
        assert!(
            frame.texts[..frame.active_labels]
                .iter()
                .any(|t| t.text == "S   Walk to the hatch")
        );
        mission.advance(3.2);
        assert!(mission.run.sim.can_board());

        draw_suit(&mut mission, &mut frame, platform::CONTROL);
        mission.advance(16.);
        assert_eq!(mission.run.sim.eva().unwrap().motion, Motion::Walking);
        draw_suit(&mut mission, &mut frame, platform::SHIFT);
        mission.advance(0.2);
        assert_eq!(mission.run.sim.eva().unwrap().motion, Motion::Climbing);
        draw_suit(&mut mission, &mut frame, platform::CONTROL);
        mission.advance(0.5);
        assert_eq!(mission.run.sim.eva().unwrap().motion, Motion::Walking);

        mission.camera.orbit.elevation = MAX_PITCH;
        let start = mission.run.sim.eva().unwrap().feet;
        let (right, out) = mission
            .run
            .sim
            .hatch()
            .unwrap()
            .surface_axes(mission.run.sim.up());
        mission.camera.orbit.yaw = std::f64::consts::PI - 0.41;
        draw_suit(&mut mission, &mut frame, b'W' as usize);
        mission.advance(0.5);
        let halfway = mission.run.sim.eva().unwrap().feet;
        assert!((halfway - start).dot(out) > 0.9);
        assert!((halfway - start).dot(right).abs() < 1e-6);

        mission.camera.orbit.yaw = std::f64::consts::FRAC_PI_2 - 0.41;
        draw_suit(&mut mission, &mut frame, b'W' as usize);
        mission.advance(0.5);
        let finish = mission.run.sim.eva().unwrap().feet;
        assert!((finish - halfway).dot(right) < -0.9);
        assert!((finish - halfway).dot(out).abs() < 1e-6);
    }

    #[test]
    fn astronaut_camera_tracks_a_personal_chute_armed_in_flight() {
        let mut m = suit_mission(Departure::Splash);
        let f = &mut m.run.sim;
        let up = f.up();
        f.pos = up * (flight::EARTH_RADIUS + 600.);
        f.vel = f.body.surface_velocity(f.pos) - up * 18.;
        m.run.command(Command::Eva);
        let mut frame = Frame::default();
        let mut draw = |mission: &mut Mission, hit: u8, label: &str| {
            let mut input = test_input();
            input.hits[hit as usize] = 1;
            let mut g = Canvas::new(&mut frame, &input);
            mission.draw(&mut g, 0., &mut None, &mut CloudQuality::default());
            let labels = &g.f.texts[..g.text_count];
            assert!(labels.iter().any(|t| t.text.contains(label)), "{label}");
            assert!(labels.iter().any(|t| t.text.contains("m AGL")));
        };
        draw(&mut m, 0, "ARM CHUTE");
        let close = m.camera.distance;
        draw(&mut m, b'P', "CHUTE PACKED");
        draw(&mut m, b'F', "CHUTE PACKED");
        assert!(!m.run.sim.personal_chute().unwrap().armed);
        draw(&mut m, b'P', "ARM CHUTE");
        draw(&mut m, b'F', "CHUTE");
        assert!(m.run.sim.personal_chute().unwrap().armed);
        m.advance(0.6);
        draw(&mut m, 0, "CHUTE OPEN");
        assert!(m.camera.distance > close);
        draw(&mut m, 0, "Brake / flare");
        // Turning the lens around must leave D tied to the right line.
        m.camera.orbit.yaw = std::f64::consts::PI;
        draw_suit(&mut m, &mut frame, b'D' as usize);
        m.advance(0.65);
        let f = &m.run.sim;
        let steering = f.eva().unwrap().canopy;
        assert!(steering.turn > 0.);
        let up = f.up();
        let east = f.east();
        let world = |v: Vec3| east * v.x + up * v.y + east.cross(up) * v.z;
        let reverse = m.camera.view(AREA, f.display_group().size, f, 0.);
        assert!(world(reverse.forward).dot(steering.heading) < -0.9);
        let follow = FlightCamera::default().view(AREA, f.display_group().size, f, 0.);
        assert!(world(follow.forward).dot(steering.heading) > 0.9);
        m.camera.orbit.zoom = 3.;
        let close = m.camera.view(AREA, f.display_group().size, f, 0.);
        let aim = world(close.eye + close.forward * m.camera.distance);
        assert!((aim - (f.suit().unwrap().pos - f.pos)).len() < 1e-5);
    }

    #[test]
    fn astronaut_camera_jetpack_follows_the_panned_lens() {
        let mut mission = suit_mission(Departure::Orbit(Body::Earth));
        let mut frame = Frame::default();
        mission.run.command(Command::Eva);
        mission.camera.orbit.yaw = -1.4;
        mission.camera.orbit.elevation = 0.59;
        mission.camera.orbit.pan = [0.25, -0.14];
        let mut draw = |mission: &mut Mission, key, axis: fn(Camera) -> Vec3| {
            let f = &mission.run.sim;
            let mut camera = mission.camera.clone();
            let mut view = camera.view(AREA, f.display_group().size, f, 1. / 60.);
            camera.pan(&mut view);
            let v = axis(view);
            let up = f.up();
            let east = f.east();
            let expected = (east * v.x + up * v.y + east.cross(up) * v.z) * 2.;
            draw_suit(mission, &mut frame, key);
            let thrust = mission.run.sim.eva().unwrap().thrust;
            assert!((expected - thrust).len() < 1e-9);
        };
        draw(&mut mission, b'W' as usize, |v| v.forward);
        draw(&mut mission, b'D' as usize, |v| v.right);
        draw(&mut mission, platform::SHIFT, |v| v.up);
        mission.release_controls();
        mission.advance(1. / 60.);
        assert_eq!(mission.run.sim.eva().unwrap().thrust, Vec3::ZERO);
    }

    #[test]
    fn astronaut_camera_aligns_on_grip_and_preserves_strafing_while_orbiting() {
        let mut mission = suit_mission(Departure::Orbit(Body::Earth));
        let mut frame = Frame::default();
        mission.run.command(Command::Eva);
        mission.camera.orbit.yaw = -1.4;
        mission.camera.orbit.pan = [0.25, -0.14];
        let mut draw = |key: u8, mission: &mut Mission, label: &str| {
            let mut input = test_input();
            input.keys[key as usize] = 1;
            input.hits[key as usize] = 1;
            let mut g = Canvas::new(&mut frame, &input);
            mission.draw(&mut g, 0., &mut None, &mut CloudQuality::default());
            assert!(
                g.f.texts[..g.text_count]
                    .iter()
                    .any(|t| t.text.contains(label)),
                "{label}"
            );
        };
        draw(0, &mut mission, "G  Grip");
        draw(b'G', &mut mission, "HANDRAIL");
        assert!(mission.run.sim.eva().unwrap().on_rail());
        assert_eq!(mission.camera.orbit.pan, [0.; 2]);
        draw(b'W', &mut mission, "CLIMBING");
        let f = &mission.run.sim;
        let eva = f.eva().unwrap();
        assert_eq!(eva.motion, Motion::Gripping);
        assert!(!eva.on_rail());
        let suit = f.suit().unwrap();
        let world = |v: Vec3| f.east() * v.x + f.up() * v.y + f.east().cross(f.up()) * v.z;
        let view = mission.camera.view(AREA, f.display_group().size, f, 0.);
        assert!(world(view.forward).dot(eva.facing) > 0.6);
        assert!(world(view.up).dot(eva.facing) > 0.6);
        assert!(world(view.right).dot(suit.right()) < -0.87);
        mission.camera.orbit.elevation = MIN_PITCH;
        mission.camera.orbit.yaw += std::f64::consts::PI;
        let reverse = mission.camera.view(AREA, f.display_group().size, f, 0.);
        assert!(world(reverse.forward).dot(suit.direction()) < -0.2);
        let axes = reverse.suit_axes(f).unwrap();
        assert_eq!(axes.hatch_sticks(f, Vec3::X), Vec3::X);
        assert_eq!(axes.hatch_sticks(f, Vec3::Z), Vec3::Z);
        draw(b'D', &mut mission, "G  Release");
        assert!(mission.camera.orbit.yaw > 3.);
        draw(b'G', &mut mission, "JETPACK");
    }

    fn parking() -> Flight {
        park(&Craft::default())
    }

    fn park(craft: &Craft) -> Flight {
        let mut f = Flight::try_new(craft).unwrap();
        f.launch();
        f.set_throttle(0.);
        f.pos = Vec3::Y * (astral_explorers::flight::EARTH_RADIUS + 100_000.);
        f.vel = Vec3::X * (flight::EARTH_G * flight::EARTH_RADIUS.powi(2) / f.pos.len()).sqrt();
        f
    }

    #[test]
    fn lunar_impact_frames_the_approach_first_split_and_rotating_site() {
        use flight::LunarApproach::{Angled, Vertical};
        for angle in [Vertical, Angled] {
            let m = Mission::lunar_impact(angle, false).unwrap();
            let mut camera = m.camera.clone();
            let mut run = (*m.run).clone();
            run.command(Command::Pause);
            for tick in 0..=8 {
                let f = &run.sim;
                let site = camera.lunar_site(f).unwrap();
                let east = f.east();
                let up = f.up();
                let lens_for = |camera: &mut FlightCamera| {
                    let mut lens = camera.view(AREA, f.display_group().size, f, 0.);
                    // As in aim(), use the full window for the focal length.
                    lens.focal *= 850. / f64::from(AREA.h);
                    lens
                };
                let project = |lens: &Camera, offset: Vec3| {
                    let p = Vec3::new(offset.dot(east), offset.dot(up), offset.dot(east.cross(up)));
                    let v = lens.view_vector(p - lens.eye);
                    assert!(v.z > 0.);
                    let (x, y) = lens.screen(v);
                    assert!(
                        (250.0..1090.0).contains(&x) && (77.0..597.0).contains(&y),
                        "{angle:?} tick {tick} projected at ({x}, {y})"
                    );
                };
                let lens = &lens_for(&mut camera);
                project(lens, site);
                if tick <= 1 {
                    project(lens, Vec3::ZERO);
                    for piece in f.debris() {
                        project(lens, piece.pos - f.pos);
                    }
                }
                let mut zoom = camera.clone();
                zoom.set_view("auto", 3.).unwrap();
                project(
                    &lens_for(&mut zoom),
                    if tick == 0 { Vec3::ZERO } else { site },
                );
                run.tick();
            }
        }
    }

    #[test]
    fn auto_frames_entry_and_flash_and_releases_control_to_free_view() {
        let mut m = suit_mission(Departure::Meteors);
        let mut camera = FlightCamera::default();
        m.run.sim.step_to(1.);
        for t in [8., 9.8, 10.52, 13.1, 13.25] {
            m.run.sim.step_to(t);
            let f = &m.run.sim;
            assert_eq!(f.time, t);
            let (subject, range) = camera.meteor_subject(f).unwrap();
            let lens = camera.view(AREA, f.display_group().size, f, 0.);
            let east = f.east();
            let local = Vec3::new(
                subject.dot(east),
                subject.dot(f.up()),
                subject.dot(east.cross(f.up())),
            );
            assert!((local - lens.eye - lens.forward * range).len() < 1e-6);
            assert!(subject.len() > 700.);
            let points = if t < 10.5 {
                [0, 3].map(|i| f.debris()[i].pos - f.pos)
            } else {
                let mut flashes = f.events().iter().rev().filter(
                    |e| matches!(e.cue, flight::Cue::Explosion { part, .. } if part.natural()),
                );
                std::array::from_fn(|_| {
                    let e = flashes.next().unwrap();
                    e.pos - f.pos + e.vel * (t - e.time)
                })
            };
            for p in points {
                let point = Vec3::new(p.dot(east), p.dot(f.up()), p.dot(east.cross(f.up())));
                let v = lens.view_vector(point - lens.eye);
                assert!(v.z > 0.);
                let (x, y) = lens.screen(v);
                assert!((x - AREA.cx()).abs() < AREA.w * 0.4, "{t} {x}");
                assert!((y - AREA.cy()).abs() < AREA.h * 0.4, "{t} {y}");
            }
            let mut manual = camera.clone();
            manual.set_view("free", 1.).unwrap();
            assert!(manual.meteor_subject(f).is_none());
        }
        m.run.sim.step_to(16.);
        assert!(camera.meteor_subject(&m.run.sim).is_none());
    }

    #[test]
    fn zoom_lifts_the_eye_over_a_steep_phobos_face() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        let b = Body::Phobos;
        f.orbit_test_at(b);
        let up = Vec3::new(
            -0.6101022159104244,
            0.7768479881068716,
            -0.15582839765426523,
        );
        let east = up.clockwise().normalized();
        let target = up * (b.radius() + f.terrain().height(b, up, f.time) + 500.);
        let look = Look {
            back: up * -0.85 + east * (1. - 0.85_f64.powi(2)).sqrt(),
            right: up.cross(east),
        };
        for d in [285., 335.7776041227716, 359., 400., 590.] {
            let raised = look.above_ground(target, &f, d);
            let eye = target + raised.back * d;
            let floor = b.radius() + f.terrain().height(b, eye.normalized(), f.time);
            assert!(
                eye.len() >= floor + 0.5,
                "distance {d}: {}",
                eye.len() - floor
            );
        }
    }

    #[test]
    fn initial_orbital_camera_shows_the_limb_of_small_moons() {
        for body in [Body::Phobos, Body::Io, Body::Enceladus] {
            let mut f = Flight::try_new(&Craft::default()).unwrap();
            f.orbit_test_at(body);
            let mut camera = FlightCamera::default();
            let look = camera.follow(&f, 0.);
            let limb = (body.radius() / (body.radius() + f.center_altitude())).asin();
            let angle = look.back.dot(f.up()).acos();
            assert!((angle - limb).abs() < 0.12, "{body:?}");
        }
    }

    #[test]
    fn flight_camera_inputs_keep_their_own_view_while_paused() {
        use crate::{
            Game,
            mission::View,
            platform::{Frame, test_input},
        };

        let mut game = Game::default();
        game.launch();
        let mut frame = Frame::default();
        let mut input = test_input();
        input.hits[b'P' as usize] = 1;
        game.render(&input, &mut frame);
        let camera = |game: &Game| {
            let crate::Screen::Flight(m) = &game.screen else {
                panic!("expected flight")
            };
            let camera = &m.camera;
            (camera.mode, camera.orbit.yaw, camera.distance)
        };
        let original = camera(&game);
        input.hits.fill(0);
        input.mx = input.width - 90.;
        input.my = 70.;
        input.pressed = true;
        input.down = true;
        game.render(&input, &mut frame);
        assert_eq!(camera(&game).0, Follow::Free);
        input.mx = 44.;
        input.my = 410.;
        input.pressed = false;
        game.render(&input, &mut frame);
        assert!((camera(&game).1 - original.1).abs() < 1e-12);

        // Open sky at the left edge, outside the central framing area.
        input.down = false;
        input.right_pressed = true;
        input.right_down = true;
        input.scroll = -6.;
        game.render(&input, &mut frame);
        input.mx += 45.;
        input.right_pressed = false;
        input.scroll = 0.;
        game.render(&input, &mut frame);
        let adjusted = camera(&game);
        assert!((adjusted.1 - original.1).abs() > 0.1);
        assert!(adjusted.2 > original.2);

        input.hits[b'M' as usize] = 1;
        game.render(&input, &mut frame);
        assert!(game.mission().view == View::Map);
        input.mx += 350.;
        game.render(&input, &mut frame);
        assert!(game.mission().view == View::Pilot);
        let resumed = camera(&game);
        assert_eq!(resumed.0, adjusted.0);
        assert_eq!(resumed.1, adjusted.1);
        assert!(resumed.2 > adjusted.2); // The interrupted zoom resumes.

        // Manual orbital mode skips to Chase below 2 km.
        for (key, mode) in [
            (b'V', Follow::Chase),
            (b'V', Follow::Locked),
            (b'C', Follow::Auto),
        ] {
            let mut input = test_input();
            input.hits[key as usize] = 1;
            game.render(&input, &mut frame);
            assert_eq!(camera(&game).0, mode);
        }
        assert_eq!(camera(&game), original);
        // Recovery shortcuts open the menu without discarding the flight.
        game.mission().run.sim.launch();
        for (key, label) in [(b'R', "REVERT TO LAUNCH"), (27, "REVERT TO VAB")] {
            let mut input = test_input();
            input.hits[key as usize] = 1;
            game.render(&input, &mut frame);
            assert_eq!(
                game.mission().run.sim.status,
                if key == b'R' {
                    Status::Flying
                } else {
                    Status::Pad
                }
            );
            input.hits.fill(0);
            let button = frame.texts[..frame.active_labels]
                .iter()
                .find(|t| t.text == label)
                .unwrap();
            input.mx = button.x + 10.;
            input.my = button.y + button.size * 0.5;
            input.pressed = true;
            game.render(&input, &mut frame);
        }
        assert!(matches!(game.screen, crate::Screen::Bay));
    }

    #[test]
    fn reference_changes_preserve_bearing_then_follow_the_new_axes() {
        let mut f = park(&Craft::decode("KSP7 0 AaBaDa").unwrap());
        let mut camera = FlightCamera::default();
        let a = camera.follow(&f, 0.);
        assert_eq!(camera.active(), Follow::Orbital);
        assert!(a.right.z.abs() < 1e-12);
        f.pos = Vec3::X * (astral_explorers::flight::EARTH_RADIUS + 100_000.);
        f.vel = Vec3::Y * -f.vel.len();
        assert!((camera.follow(&f, 1.).back - a.back).len() < 1e-12);
        f.vel = f.body.surface_velocity(f.pos) + Vec3::Z * 25.;
        let halfway = camera.follow(&f, 1.);
        assert_eq!(camera.active(), Follow::Free);
        assert!(camera.transition.is_some());
        assert!((halfway.back - a.back).len() < 1e-12);
        let free = camera.follow(&f, 1.);
        assert!(camera.transition.is_none());
        assert!((free.back - a.back).len() < 1e-12);
        assert!(free.right.dot(f.up()).abs() < 1e-12);
        camera.mode = Follow::Chase;
        f.reference = flight::Reference::Surface;
        let chase = camera.follow(&f, MODE_SECONDS);
        assert!((chase.back - free.back).len() < 1e-12);
        assert_eq!(camera.chase, Chase::Velocity);
        assert!(camera.basis.unwrap().back.z < -0.999);
        f.vel = f.body.surface_velocity(f.pos);
        let slow = camera.follow(&f, MODE_SECONDS);
        assert_eq!(camera.chase, Chase::Idle);
        assert!((slow.back - chase.back).len() < 1e-12);

        camera.mode = Follow::Locked;
        let locked = camera.follow(&f, MODE_SECONDS);
        assert!((locked.back - slow.back).len() < 1e-12);
        let in_ship = |v: Vec3, f: &Flight| {
            Vec3::new(
                v.dot(f.right()),
                v.dot(f.direction()),
                v.dot(f.direction().cross(f.right())),
            )
        };
        let (bearing, right) = (in_ship(locked.back, &f), in_ship(locked.right, &f));
        f.vel = Vec3::Y * -(f.body.mu() / f.pos.len()).sqrt();
        f.steer(0., 0., 1.);
        f.step(12.);
        let rolled = camera.follow(&f, 1.);
        assert!((rolled.right - locked.right).len() > 0.01);
        assert!((in_ship(rolled.back, &f) - bearing).len() < 1e-10);
        assert!((in_ship(rolled.right, &f) - right).len() < 1e-10);
    }

    #[test]
    fn auto_uses_periapsis_pressure_or_escape_altitude_and_chase_prefers_the_target() {
        let mut f = parking();
        let radius = f.body.radius();
        for (height, mode) in [(15_000., Follow::Free), (35_000., Follow::Orbital)] {
            // Both are below the top of the atmosphere.
            f.pos = Vec3::Y * (radius + height);
            f.vel = Vec3::X * (f.body.mu() / f.pos.len()).sqrt();
            assert_eq!(Follow::automatic(&f), mode);
        }
        for (offset, mode) in [(0., Follow::Free), (1., Follow::Orbital)] {
            f.pos = Vec3::Y * (1.5 * radius + offset);
            f.vel = Vec3::X * (2.1 * f.body.mu() / f.pos.len()).sqrt();
            assert_eq!(Follow::automatic(&f), mode);
        }

        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.rendezvous_test(&Craft::default(), flight::Approach::Formation)
            .unwrap();
        let mut camera = FlightCamera::default();
        camera.set_view("chase", 1.).unwrap();
        camera.follow(&f, 0.);
        assert!(matches!(camera.chase, Chase::Target | Chase::PolarTarget));
        let base = camera.basis.unwrap();
        let sight = f.relative_motion().unwrap().bearing;
        assert!(sight.dot(base.back) < 0.);
        assert!(sight.dot(base.right).abs() < 1e-8);
    }

    #[test]
    fn compact_probes_fill_the_view_and_wide_arrays_keep_their_tips() {
        let mut camera = FlightCamera::default();
        let c = Craft::decode(include_str!("../examples/survey-rover.craft")).unwrap();
        let f = Flight::runway(&c).unwrap();
        let view = camera.view(AREA, f.display_group().size, &f, 0.);
        let span = f64::from(f.display_group().size.height()) * view.focal / camera.distance;
        assert!(span > f64::from(AREA.h) * 0.15, "{span}");
        assert_eq!(f.model_frame().0, f.model_tip_offset());
        assert!((1.5..=2.5).contains(&camera.distance));
        let c = Craft::decode("KSP7 0 ~02EEa 0,90,0,2,0,0,~026Ea").unwrap();
        let f = park(&c);
        let mut wide = FlightCamera::default();
        let size = f.display_group().size;
        wide.view(AREA, size, &f, 0.);
        let reach = f.model_frame().1;
        assert!(reach.x > 7.);
        assert!(wide.distance >= 3.6 * reach.x);
    }

    #[test]
    fn burning_fuel_moves_the_pivot_without_changing_range() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.launch();
        let mut camera = FlightCamera::default();
        let size = f.display_group().size;
        camera.view(AREA, size, &f, 0.);
        let original = camera.distance;
        let tip = f.model_tip_offset();
        f.step(10.);
        assert!((f.model_tip_offset() - tip).len() > 0.01);
        let view = camera.view(AREA, size, &f, 0.1);
        assert_eq!(camera.distance, original);
        assert!((view.eye + view.forward * original).len() < 1e-8);
    }

    #[test]
    fn landing_does_not_reframe_the_vehicle() {
        let craft = Craft::default();
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        let size = craft.check().size;
        let mut camera = FlightCamera::default();
        camera.set_view("auto", 1.4).unwrap();
        let before = camera.view(AREA, size, &f, 0.);
        let distance = camera.distance;
        f.status = Status::Landed;
        let after = camera.view(AREA, size, &f, 0.1);
        assert_eq!(camera.distance, distance);
        assert_eq!(after.eye, before.eye);
        assert_eq!(after.forward, before.forward);
    }

    #[test]
    fn radial_cut_keeps_the_camera_on_the_surviving_hull() {
        use astral_explorers::craft::Part;
        let mut craft = Craft::decode("KSP7 0 FaFaFaHa").unwrap();
        let rail = craft.attach(Part::Radial, 1, 0, 0, 1).unwrap();
        craft.mount(Part::Booster, rail).unwrap();
        let mut f = park(&craft);
        let mut camera = FlightCamera::default();
        let size = f.display_group().size;
        let before = camera.view(AREA, size, &f, 0.);
        assert!(f.stage());
        let next = f.display_group().size;
        assert_eq!((size.axial, size.overhang), (next.axial, next.overhang));
        let start = camera.view(AREA, next, &f, 0.1);
        assert!((before.tip - start.tip).len() > 0.1);
        // A lateral cut changes the local tangent frame slightly. Compare
        // the displayed location to a hundredth of a point.
        let (x, y) = before.project(0., 0., 0.);
        let (u, v) = start.project(0., 0., 0.);

        assert!((x - u).hypot(y - v) < 0.01);
        for _ in 0..8 {
            camera.view(AREA, next, &f, 0.1);
        }
        let current = Framing::fit(next, &f, f.model_frame());
        assert_eq!(camera.fit.unwrap().from_tip, current.from_tip);
    }

    #[test]
    fn cut_preserves_tip_on_screen_then_pans_and_zooms_to_survivor() {
        // A second core makes the camera move markedly closer at separation.
        let craft = Craft::decode("KSP7 0 AaBaCaDaEaIaFaFaHa").unwrap();
        let mut f = park(&craft);
        let report = craft.check();
        let size = |ship: &Flight| report.groups[ship.stages().len() - 1].size;
        let mut camera = FlightCamera::default();
        let before = camera.view(AREA, size(&f), &f, 0.);
        let distance = camera.distance;
        assert!(f.stage());
        let start = camera.view(AREA, size(&f), &f, 0.1);
        assert!((before.eye - before.tip - (start.eye - start.tip)).len() < 1e-8);
        let mut previous = distance;
        for _ in 0..8 {
            camera.view(AREA, size(&f), &f, 0.1);
            assert!(camera.distance <= previous);
            assert!(previous - camera.distance < distance * 0.25);
            previous = camera.distance;
        }
        let goal = Framing::fit(size(&f), &f, f.model_frame());
        assert!(camera.distance < distance);
        assert_eq!(camera.distance, goal.range);
        assert_eq!(camera.fit.unwrap().from_tip, goal.from_tip);
    }

    #[test]
    fn pad_zoom_keeps_the_eye_above_the_hills() {
        let f = Flight::try_new(&Craft::default()).unwrap();
        let size = Craft::default().check().size;
        let mut camera = FlightCamera::default();
        let up = f.up();
        let east = f.east();
        let south = east.cross(up);
        // The 16th wheel step used to place the eye inside the ridge
        // about 7 km from the launch pad.
        for _ in 0..40 {
            camera.orbit.zoom *= (-3. * 0.112_f32).exp();
            let eye = camera.view(AREA, size, &f, 1. / 60.).eye;
            let p =
                up * (f.body.radius() + f.center_altitude() + eye.y) + east * eye.x + south * eye.z;
            let floor = f.terrain().height(f.body, p.normalized(), f.time);
            assert!(
                p.len() - f.body.radius() - floor > 0.54,
                "{} m",
                camera.distance
            );
        }
    }

    #[test]
    fn flight_zoom_clears_surface_and_leaves_coast_unchanged() {
        let mut f = parking();
        f.step(1.);
        let state = (f.time, f.coast_epoch(), f.pos, f.vel);
        let mut camera = FlightCamera::default();
        let size = Craft::default().check().size;
        let mut input = crate::platform::test_input();
        input.mx = 540.;
        input.my = 320.;
        input.scroll = -200.;
        let mut frame = crate::platform::Frame::default();
        camera.update(&Canvas::new(&mut frame, &input), false, false);
        camera.view(AREA, size, &f, 0.);
        assert!(camera.distance < 100.);
        let view = camera.view(AREA, size, &f, 2.);
        assert!(camera.distance > 20_000_000.);
        assert!((view.eye + Vec3::Y * f.pos.len()).len() > f.body.radius());
        assert_eq!(state, (f.time, f.coast_epoch(), f.pos, f.vel));
        let pad = Flight::try_new(&Craft::default()).unwrap();
        for mode in [
            Follow::Auto,
            Follow::Free,
            Follow::Orbital,
            Follow::Chase,
            Follow::Locked,
        ] {
            camera.mode = mode;
            camera.orbit.elevation = -1.48;
            let view = camera.view(AREA, size, &pad, 1.);
            let center = view.eye + Vec3::Y * pad.pos.len();
            let nearest =
                center - view.forward * center.dot(view.forward).clamp(-camera.distance, 0.);
            assert!(nearest.len() >= pad.body.radius());
            assert!((view.forward.cross(view.up) - view.right).len() < 1e-9);
        }
    }
}
