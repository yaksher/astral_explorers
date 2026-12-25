//! A renderer-independent, fixed-centre touch joystick for a neutral UI.
//!
//! Points use the host's logical coordinates (positive Y down). The reported
//! axes are Cartesian: positive X right, positive Y up. This module has no
//! simulation, key synthesis, device-specific event loop or native handles.
//! A touch router decides whether an initial contact may be offered here.

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}
impl Point {
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
    fn finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Insets {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Corner {
    #[default]
    LowerLeft,
    LowerRight,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layout {
    center: Point,
    radius: f32,
}

impl Layout {
    pub const MARGIN: f32 = 12.;
    pub const MIN_RADIUS: f32 = 44.;
    pub const MAX_RADIUS: f32 = 76.;

    /// Fit the complete control, including its touch area, inside the safe
    /// rectangle. The minimum target is an 88-point diameter. On a smaller
    /// or invalid viewport, hide rather than create an inaccessible target.
    /// A host whose drawable already excludes safe insets passes zero insets.
    pub fn in_viewport(width: f32, height: f32, safe: Insets, corner: Corner) -> Option<Self> {
        if ![width, height]
            .into_iter()
            .all(|v| (1. ..=32768.).contains(&v))
            || ![safe.left, safe.top, safe.right, safe.bottom]
                .into_iter()
                .all(|v| v.is_finite() && v >= 0.)
        {
            return None;
        }
        let w = width - safe.left - safe.right;
        let h = height - safe.top - safe.bottom;
        let short = w.min(h);
        if short < 2. * (Self::MIN_RADIUS + Self::MARGIN) {
            return None;
        }
        let radius = (short * 0.14)
            .clamp(Self::MIN_RADIUS, Self::MAX_RADIUS)
            .min(short * 0.5 - Self::MARGIN);
        let x = match corner {
            Corner::LowerLeft => safe.left + Self::MARGIN + radius,
            Corner::LowerRight => width - safe.right - Self::MARGIN - radius,
        };
        let y = height - safe.bottom - Self::MARGIN - radius;
        Some(Self {
            center: Point::new(x, y),
            radius,
        })
    }

    pub const fn center(self) -> Point {
        self.center
    }

    pub const fn radius(self) -> f32 {
        self.radius
    }

    pub fn travel(self) -> f32 {
        self.radius * 0.66
    }

    pub fn thumb_radius(self) -> f32 {
        self.radius * 0.24
    }

    /// Circular target, not the surrounding bounding square.
    pub fn contains(self, point: Point) -> bool {
        point.finite()
            && (f64::from(point.x) - f64::from(self.center.x))
                .hypot(f64::from(point.y) - f64::from(self.center.y))
                <= f64::from(self.radius)
    }
}

/// Host event phase codes match the generic ordered touch-event boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Phase {
    Down = 0,
    Move = 1,
    Up = 2,
    Cancel = 3,
}

impl Phase {
    pub const fn from_raw(code: u32) -> Option<Self> {
        match code {
            0 => Some(Self::Down),
            1 => Some(Self::Move),
            2 => Some(Self::Up),
            3 => Some(Self::Cancel),
            _ => None,
        }
    }
}

/// One small state object, one owned contact at most. It never queues or
/// allocates events and never promotes an unrelated contact to the owner.
#[derive(Clone, Copy, Debug)]
pub struct Joystick {
    layout: Option<Layout>,
    owner: Option<u64>,
    raw: [f32; 2],
    axes: [f32; 2],
    deadzone: f32,
}

impl Default for Joystick {
    fn default() -> Self {
        Self {
            layout: None,
            owner: None,
            raw: [0.; 2],
            axes: [0.; 2],
            deadzone: 0.14,
        }
    }
}

impl Joystick {
    /// Deadzone is a fraction of thumb travel in [0, 1), radial rather than
    /// square. Outside it, the remaining radial range maps linearly to [0,1].
    pub fn with_deadzone(deadzone: f32) -> Option<Self> {
        (0. ..1.).contains(&deadzone).then_some(Self {
            deadzone,
            ..Self::default()
        })
    }

    pub const fn layout(&self) -> Option<Layout> {
        self.layout
    }

    pub const fn owner(&self) -> Option<u64> {
        self.owner
    }

    pub const fn axes(&self) -> [f32; 2] {
        self.axes
    }

    /// A geometry change invalidates the old contact's coordinate basis.
    /// Release it and return its ID to the router, which must not reclassify
    /// that contact as a new gesture until its terminal event. Unchanged
    /// layouts (including per-frame recomputation) preserve ownership.
    pub fn set_layout(&mut self, layout: Option<Layout>) -> Option<u64> {
        if self.layout == layout {
            return None;
        }
        let released = self.cancel();
        self.layout = layout;
        released
    }

    /// On focus loss, native cancellation, overflow, screen transition, or
    /// router reset, clear the owner and return exact neutral axes immediately.
    pub fn cancel(&mut self) -> Option<u64> {
        let released = self.owner.take();
        self.raw = [0.; 2];
        self.axes = [0.; 2];
        released
    }

    /// Offer an ordered touch event. True means this widget owns the event;
    /// its router must not feed it to another recognizer or a mirrored mouse
    /// path. An unrelated contact is never swallowed just because the stick
    /// is busy. A drag stays owned even outside the visible circle.
    pub fn handle(&mut self, id: u64, point: Point, phase: Phase) -> bool {
        match self.owner {
            Some(owner) if owner == id => {
                match phase {
                    Phase::Up | Phase::Cancel => {
                        self.cancel();
                    }
                    Phase::Move => self.update(point),
                    // A duplicate Down is not an acquisition or a fresh move.
                    Phase::Down => {}
                }
                true
            }
            None if phase == Phase::Down && self.layout.is_some_and(|l| l.contains(point)) => {
                self.owner = Some(id);
                self.update(point);
                true
            }
            _ => false,
        }
    }

    /// Convenience adapter for the host's numeric touch phase. An unknown
    /// phase on the owner is consumed and neutralized, keeping the ID owned
    /// until a valid terminal event; no invalid input can leave nonzero axes.
    pub fn handle_raw(&mut self, id: u64, x: f32, y: f32, phase: u32) -> bool {
        if let Some(phase) = Phase::from_raw(phase) {
            self.handle(id, Point::new(x, y), phase)
        } else if self.owner == Some(id) {
            self.raw = [0.; 2];
            self.axes = [0.; 2];
            true
        } else {
            false
        }
    }

    fn update(&mut self, point: Point) {
        let Some(layout) = self.layout else {
            self.cancel();
            return;
        };
        if !point.finite() {
            // Do not transfer a malformed owner's contact to other gestures.
            // A valid terminal event or global reset still releases the ID.
            self.raw = [0.; 2];
            self.axes = [0.; 2];
            return;
        }
        // f64 intermediate differences/hypot also handle extreme but finite
        // host coordinates without overflow, NaNs, or a wrong direction.
        let travel = f64::from(layout.travel());
        let x = (f64::from(point.x) - f64::from(layout.center.x)) / travel;
        let y = (f64::from(layout.center.y) - f64::from(point.y)) / travel;
        let len = x.hypot(y);
        if len == 0. {
            self.raw = [0.; 2];
            self.axes = [0.; 2];
            return;
        }
        let radius = len.min(1.);
        let dir = [x / len, y / len];
        self.raw = unit_disk(dir.map(|v| (v * radius) as f32));
        let d = f64::from(self.deadzone);
        let magnitude = ((radius - d) / (1. - d)).max(0.);
        self.axes = if magnitude == 0. {
            [0.; 2]
        } else {
            unit_disk(dir.map(|v| (v * magnitude) as f32))
        };
    }

    /// Emit a small fixed number of ordinary vector primitives in paint
    /// order. The consumer owns drawing/storage. No internal Vec, cache,
    /// text formatting or per-frame allocation. RGBA is straight alpha.
    pub fn paint(&self, mut emit: impl FnMut(Primitive)) {
        let Some(l) = self.layout else { return };
        let p = l.center;
        let r = l.radius;
        let active = self.owner.is_some();
        let rim = if active { 0x74cbffe8 } else { 0xa3b2c3aa };
        let accent = if active { 0x74cbffff } else { 0xa3b2c3d0 };
        let narrow = (r * 0.023).max(1.);
        let disk = |at, radius, color| Primitive::Disk { at, radius, color };
        let ring = |at, radius, width, color| Primitive::Ring {
            at,
            radius,
            width,
            color,
        };
        emit(disk(p, r, 0x10161cba));
        emit(ring(p, r - narrow, narrow, rim));
        emit(ring(p, l.travel(), narrow * 0.65, 0x8293a675));
        // Small cardinal calibration marks stay inside the outer circle.
        for (dx, dy) in [(1., 0.), (0., 1.), (-1., 0.), (0., -1.)] {
            emit(Primitive::Line {
                from: Point::new(p.x + dx * r * 0.80, p.y + dy * r * 0.80),
                to: Point::new(p.x + dx * r * 0.90, p.y + dy * r * 0.90),
                width: narrow,
                color: 0xa3b2c3b0,
            });
        }
        let dz = l.travel() * self.deadzone;
        if dz > narrow {
            emit(ring(p, dz, narrow * 0.55, 0xa3b2c380));
        }
        let k = Point::new(
            p.x + self.raw[0] * l.travel(),
            p.y - self.raw[1] * l.travel(),
        );
        if active && k != p {
            emit(Primitive::Line {
                from: p,
                to: k,
                width: narrow,
                color: 0x74cbffb0,
            });
        }
        let thumb = l.thumb_radius();
        emit(disk(k, thumb, if active { 0x29485be8 } else { 0x25333fe8 }));
        emit(ring(k, thumb - narrow * 0.5, narrow, accent));
        emit(disk(k, (thumb * 0.22).max(1.), accent));
    }
}

// Rounding two f64 components separately can very slightly overshoot
// the f32 unit circle. Keep the exposed vector inside it, not merely close.
fn unit_disk(mut v: [f32; 2]) -> [f32; 2] {
    let r = f64::from(v[0]).hypot(f64::from(v[1]));
    if r > 1. {
        let limit = f64::from(f32::from_bits(1.0_f32.to_bits() - 1)) / r;
        v = v.map(|x| (f64::from(x) * limit) as f32);
    }
    v
}

/// A neutral draw description in the same host logical coordinates as input.
/// Consumers can feed circles/rings/lines to an existing HUD vector renderer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Primitive {
    Disk {
        at: Point,
        radius: f32,
        color: u32,
    },
    Ring {
        at: Point,
        radius: f32,
        width: f32,
        color: u32,
    },
    Line {
        from: Point,
        to: Point,
        width: f32,
        color: u32,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout() -> Layout {
        Layout::in_viewport(390., 844., Insets::default(), Corner::LowerLeft).unwrap()
    }
    fn configured() -> Joystick {
        let mut j = Joystick::with_deadzone(0.2).unwrap();
        j.set_layout(Some(layout()));
        j
    }
    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 2e-6, "{a} != {b}");
    }

    #[test]
    fn safe_area_fit_and_responsive_targets() {
        let safe = Insets {
            left: 47.,
            top: 24.,
            right: 47.,
            bottom: 34.,
        };
        for (w, h) in [
            (844.0_f32, 390.0_f32),
            (390., 844.),
            (1366., 1024.),
            (130., 130.),
        ] {
            let insets = if w.min(h) < 200. {
                Insets::default()
            } else {
                safe
            };
            for corner in [Corner::LowerLeft, Corner::LowerRight] {
                let l = Layout::in_viewport(w, h, insets, corner).unwrap();
                let p = l.center();
                let r = l.radius();
                assert!((Layout::MIN_RADIUS..=Layout::MAX_RADIUS).contains(&r));
                assert!(p.x - r >= insets.left + Layout::MARGIN - 1e-4);
                assert!(p.y - r >= insets.top + Layout::MARGIN - 1e-4);
                assert!(p.x + r <= w - insets.right - Layout::MARGIN + 1e-4);
                assert!(p.y + r <= h - insets.bottom - Layout::MARGIN + 1e-4);
                assert!(l.contains(p));
                assert!(!l.contains(Point::new(p.x + r, p.y + r)));
            }
        }
        assert!(Layout::in_viewport(95., 90., Insets::default(), Corner::LowerLeft).is_none());
        assert!(
            Layout::in_viewport(f32::NAN, 300., Insets::default(), Corner::LowerLeft).is_none()
        );
        assert!(
            Layout::in_viewport(
                400.,
                300.,
                Insets {
                    left: 500.,
                    ..Insets::default()
                },
                Corner::LowerLeft
            )
            .is_none()
        );
        assert!(
            Layout::in_viewport(
                400.,
                300.,
                Insets {
                    bottom: -1.,
                    ..Insets::default()
                },
                Corner::LowerRight
            )
            .is_none()
        );
    }

    #[test]
    fn down_only_claims_circle_and_sticks_to_owner() {
        let mut j = configured();
        let l = j.layout().unwrap();
        let p = l.center();
        let outside = Point::new(p.x + 1000., p.y - 1000.);
        assert!(!j.handle(0, outside, Phase::Down));
        assert!(!j.handle(0, p, Phase::Move));
        assert!(j.handle(0, p, Phase::Down)); // zero is a valid ID.
        assert_eq!(j.owner(), Some(0));
        assert_eq!(j.axes(), [0.; 2]);
        assert!(!j.handle(1, p, Phase::Down));
        assert!(!j.handle(1, outside, Phase::Move));
        assert!(j.handle(0, outside, Phase::Move));
        let axes = j.axes();
        near(axes[0], 0.5_f32.sqrt());
        near(axes[1], 0.5_f32.sqrt());
        assert!(!j.handle(1, p, Phase::Up));
        assert_eq!(j.axes(), axes);
        assert!(j.handle(0, p, Phase::Down)); // duplicate ignored
        assert_eq!(j.axes(), axes);
        assert!(j.handle(0, outside, Phase::Up));
        assert_eq!(j.owner(), None);
        assert_eq!(j.axes(), [0.; 2]);
        assert!(!j.handle(1, p, Phase::Move)); // no secondary promotion
        assert!(j.handle(1, p, Phase::Down));
    }

    #[test]
    fn radial_deadzone_rescales_without_axis_bias() {
        let mut j = configured();
        let l = j.layout().unwrap();
        let p = l.center();
        let r = l.travel();
        j.handle(42, p, Phase::Down);
        j.handle(42, Point::new(p.x + r * 0.1, p.y), Phase::Move);
        assert_eq!(j.axes(), [0.; 2]);
        j.handle(42, Point::new(p.x + r * 0.6, p.y), Phase::Move);
        near(j.axes()[0], 0.5);
        near(j.axes()[1], 0.);
        j.handle(42, Point::new(p.x, p.y + r * 0.6), Phase::Move);
        near(j.axes()[0], 0.);
        near(j.axes()[1], -0.5);
        j.handle(42, Point::new(p.x - r * 2., p.y - r * 2.), Phase::Move);
        near(j.axes()[0], -0.5_f32.sqrt());
        near(j.axes()[1], 0.5_f32.sqrt());
        j.handle(42, p, Phase::Move);
        assert_eq!(j.axes().map(f32::to_bits), [0, 0]);
        assert!(Joystick::with_deadzone(1.).is_none());
        assert!(Joystick::with_deadzone(-0.01).is_none());
        assert!(Joystick::with_deadzone(f32::NAN).is_none());
    }

    #[test]
    fn layout_resize_loss_and_cancel_neutralize_without_promotion() {
        let mut j = configured();
        let l = j.layout().unwrap();
        let p = l.center();
        j.handle(7, p, Phase::Down);
        j.handle(7, Point::new(p.x + 30., p.y), Phase::Move);
        assert_eq!(j.set_layout(Some(l)), None);
        assert_eq!(j.owner(), Some(7));
        assert_ne!(j.axes(), [0.; 2]);
        let changed = Layout::in_viewport(844., 390., Insets::default(), Corner::LowerRight);
        assert_eq!(j.set_layout(changed), Some(7));
        assert_eq!(j.axes().map(f32::to_bits), [0, 0]);
        assert!(!j.handle(7, p, Phase::Move));
        let new_point = changed.unwrap().center();
        assert!(j.handle(8, new_point, Phase::Down));
        assert!(j.handle(8, Point::new(f32::NAN, f32::NAN), Phase::Cancel));
        assert_eq!(j.owner(), None);
        j.handle(9, new_point, Phase::Down);
        assert_eq!(j.cancel(), Some(9));
        assert_eq!(j.cancel(), None);
        assert_eq!(j.set_layout(None), None);
        assert!(!j.handle(10, new_point, Phase::Down));
    }

    #[test]
    fn malformed_events_are_neutral_and_finite_extremes_clamp() {
        let mut j = configured();
        let p = j.layout().unwrap().center();
        assert!(!j.handle_raw(11, f32::NAN, p.y, 0));
        assert!(j.handle_raw(11, p.x, p.y, 0));
        assert!(j.handle_raw(11, f32::MAX, -f32::MAX, 1));
        near(j.axes()[0], 0.5_f32.sqrt());
        near(j.axes()[1], 0.5_f32.sqrt());
        assert!(j.handle_raw(11, f32::INFINITY, p.y, 1));
        assert_eq!(j.axes(), [0.; 2]);
        assert_eq!(j.owner(), Some(11));
        assert!(j.handle_raw(11, p.x, p.y, 99));
        assert!(!j.handle_raw(12, p.x, p.y, 99));
        assert!(j.handle_raw(11, f32::NAN, f32::NAN, 2));
        assert_eq!(j.owner(), None);
    }

    #[test]
    fn draw_primitive_stream_is_bounded_and_thumb_stays_inside() {
        let mut j = configured();
        let l = j.layout().unwrap();
        let p = l.center();
        let mut n = 0;
        j.paint(|_| n += 1);
        assert!((9..=12).contains(&n));
        j.handle(100, p, Phase::Down);
        for i in 0..10_000 {
            let angle = i as f32 * 0.031;
            j.handle(
                100,
                Point::new(p.x + angle.cos() * 1000., p.y + angle.sin() * 1000.),
                Phase::Move,
            );
            let axes = j.axes();
            assert!(f64::from(axes[0]).hypot(f64::from(axes[1])) <= 1.);
            let mut count = 0;
            j.paint(|primitive| {
                count += 1;
                match primitive {
                    Primitive::Disk { at, radius, .. } => {
                        assert!(at.finite() && radius > 0.);
                        assert!((at.x - p.x).hypot(at.y - p.y) + radius <= l.radius() + 1e-4);
                    }
                    Primitive::Ring {
                        at, radius, width, ..
                    } => {
                        assert!(at.finite() && radius > 0. && width > 0.);
                        assert!(
                            (at.x - p.x).hypot(at.y - p.y) + radius + 0.5 * width
                                <= l.radius() + 1e-4
                        );
                    }
                    Primitive::Line {
                        from, to, width, ..
                    } => {
                        assert!(from.finite() && to.finite() && width > 0.);
                        assert!(l.contains(from) && l.contains(to));
                    }
                }
            });
            assert!((10..=13).contains(&count));
        }
        assert!(std::mem::size_of::<Joystick>() <= 64);
        j.set_layout(None);
        let mut count = 0;
        j.paint(|_| count += 1);
        assert_eq!(count, 0);
    }
}
