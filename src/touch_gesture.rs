//! Allocation-free scene-camera routing for any ordered contact stream.
//! Ownership is chosen on touch down. UI contacts stay outside the gesture.

const CONTACTS: usize = 32;
const TAP_SLOP: f32 = 4.;
const MAX_STEP: f32 = 4096.;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Point {
    pub x: f32,
    pub y: f32,
}
impl Point {
    fn finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
    fn delta(self, old: Self) -> Option<Self> {
        let dx = self.x - old.x;
        let dy = self.y - old.y;
        (dx.abs() <= MAX_STEP && dy.abs() <= MAX_STEP).then_some(Self { x: dx, y: dy })
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Phase {
    Down,
    /// Already taken by a flight control. Suppress its pointer through
    /// release, including after a change of screen or geometry.
    Captured,
    Move,
    Up,
    Cancel,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Event {
    pub id: u64,
    pub point: Point,
    pub phase: Phase,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    /// Space Center keeps its vertical two-finger zoom.
    Overview,
    Build,
    /// The observation map owns single-finger orbits.
    Map,
    /// The flight HUD and live planner already handle single-finger input.
    Flight,
}

/// Motion is measured in logical layout coordinates, except for the
/// scale-independent ratio between successive two-finger spans.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Delta {
    pub orbit_x: f32,
    pub orbit_y: f32,
    /// Positive down. The overview maps an upward swipe to zoom in.
    pub zoom_y: f32,
    pub pan_x: f32,
    pub pan_y: f32,
    /// ln(new span / old span), positive when spreading fingers apart.
    pub pinch: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Outcome {
    pub delta: Delta,
    /// Discard the primary pointer mirror for this callback.
    pub suppress_pointer: bool,
    /// A stationary primary scene tap can be delivered as a pointer click on
    /// release; camera drags and secondary taps never generate a click.
    pub tap: Option<Point>,
    /// A primary contact began on the scene in this batch.
    pub scene_down: Option<Point>,
    /// At least two scene contacts overlapped, even if one already lifted.
    pub paired: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Owner {
    Ui,
    /// A flight contact passes through until a second scene finger joins.
    Single,
    Camera,
    Blocked,
}

impl Owner {
    fn scene(self) -> bool {
        matches!(self, Self::Single | Self::Camera)
    }
    fn suppresses_pointer(self) -> bool {
        matches!(self, Self::Camera | Self::Blocked)
    }
}

#[derive(Clone, Copy, Debug)]
struct Contact {
    id: u64,
    pos: Point,
    // Initial tap location, then the last shared baseline in a pair.
    start: Point,
    owner: Owner,
    // A fresh one-finger scene contact starts as a possible tap.
    tap: bool,
}

#[derive(Debug)]
pub(crate) struct Gesture {
    contacts: [Option<Contact>; CONTACTS],
    layout: Option<([u32; 4], Mode)>,
    overflow: bool,
}

impl Default for Gesture {
    fn default() -> Self {
        Self {
            contacts: [None; CONTACTS],
            layout: None,
            overflow: false,
        }
    }
}

impl Gesture {
    /// A lifecycle cancellation is different from a modal transition: the
    /// native host has dropped the contacts, so no old IDs may survive.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    #[cfg(test)]
    pub(crate) fn is_idle(&self) -> bool {
        !self.overflow && self.contacts.iter().all(Option::is_none)
    }

    fn find(&self, id: u64) -> Option<usize> {
        self.contacts
            .iter()
            .position(|c| c.is_some_and(|c| c.id == id))
    }

    fn camera_count(&self) -> usize {
        self.contacts
            .iter()
            .flatten()
            .filter(|c| c.owner.scene())
            .count()
    }

    fn owns_pointer(&self, id: Option<u64>) -> bool {
        id.is_some_and(|id| {
            self.find(id)
                .and_then(|i| self.contacts[i])
                .is_some_and(|c| c.owner.suppresses_pointer())
        })
    }

    /// Do not reclassify an already held contact after a modal/screen/scale
    /// change. Block camera fingers until their release, so their mirrored
    /// pointer cannot click the newly exposed UI.
    /// A suppressed frame (for example a blocking screen transition) owns
    /// every held pointer until release. Continue reading contact identities
    /// while no input is delivered to the scene, rather than forgetting them.
    pub(crate) fn block_all(&mut self) {
        for c in self.contacts.iter_mut().flatten() {
            c.owner = Owner::Blocked;
            c.tap = false;
        }
    }

    fn suspend(&mut self) {
        for c in self.contacts.iter_mut().flatten() {
            if c.owner.scene() {
                c.owner = Owner::Blocked;
                c.tap = false;
            }
        }
    }

    /// A scene finger that joined a gesture cannot become a click or resume
    /// a pointer drag. Rebase whenever the set of fingers changes.
    fn rebase_scene(&mut self) {
        for c in self.contacts.iter_mut().flatten() {
            if c.owner.scene() {
                c.owner = Owner::Camera;
                c.tap = false;
                c.start = c.pos;
            }
        }
    }

    /// Backends report each moving finger separately. Measure the pair once
    /// per uninterrupted segment of a batch so that a translation cannot
    /// briefly collapse the span or hit a zoom limit between two moves.
    fn finish_pair(&mut self, mode: Option<Mode>, delta: &mut Delta) {
        let mut fingers = self
            .contacts
            .iter_mut()
            .flatten()
            .filter(|c| c.owner.scene());
        let (Some(a), Some(b), None) = (fingers.next(), fingers.next(), fingers.next()) else {
            return;
        };
        let old_a = std::mem::replace(&mut a.start, a.pos);
        let old_b = std::mem::replace(&mut b.start, b.pos);
        let (Some(da), Some(db)) = (a.pos.delta(old_a), b.pos.delta(old_b)) else {
            return;
        };
        let dy = (da.y + db.y) * 0.5;
        match mode {
            Some(Mode::Overview) => {
                delta.zoom_y += dy;
                return;
            }
            Some(Mode::Build) => {
                delta.pan_x += (da.x + db.x) * 0.5;
                delta.pan_y += dy;
            }
            Some(Mode::Map | Mode::Flight) => {}
            None => return,
        }
        let span = |p: Point, q: Point| (p.x - q.x).hypot(p.y - q.y);
        let old = span(old_a, old_b);
        let new = span(a.pos, b.pos);
        // A near-coincident pair has no reliable scale. Rebase on separation.
        if old.is_finite() && new.is_finite() && old.min(new) > TAP_SLOP {
            delta.pinch += (new / old).ln();
        }
    }

    /// `layout` identifies the scene and its coordinate transform. A change
    /// while a finger is held invalidates its camera baseline. `scene`
    /// returns false for reserved UI, including a joystick's owned touch ID.
    pub fn route(
        &mut self,
        events: impl IntoIterator<Item = Event>,
        primary: Option<u64>,
        layout: [u32; 4],
        mode: Option<Mode>,
        cancelled: bool,
        mut scene: impl FnMut(u64, Point) -> bool,
    ) -> Outcome {
        let mut out = Outcome {
            suppress_pointer: self.owns_pointer(primary),
            paired: self.camera_count() >= 2,
            ..Outcome::default()
        };

        if cancelled {
            self.reset();
            // A cancelled frame can still contain a former primary
            // pointer. Never deliver an artificial click on cancellation.
            out.suppress_pointer |= primary.is_some();
            return out;
        }

        let layout = mode.map(|m| (layout, m));
        if self.layout != layout || mode.is_none() {
            self.suspend();
        }
        self.layout = layout;

        for event in events {
            let Event { id, point, phase } = event;

            if self.overflow {
                // A bounded overflow is fail-closed until host cancellation.
                // No camera or mirrored pointer events may leak.
                out.suppress_pointer |= primary.is_some();
                continue;
            }

            match phase {
                Phase::Down | Phase::Captured => {
                    if self.find(id).is_some() {
                        continue;
                    }
                    let Some(slot) = self.contacts.iter().position(Option::is_none) else {
                        self.suspend();
                        self.overflow = true;
                        out.delta = Delta::default();
                        out.tap = None;
                        out.scene_down = None;
                        out.suppress_pointer |= primary.is_some();
                        continue;
                    };
                    let owner = if matches!(phase, Phase::Captured) || !point.finite() {
                        Owner::Blocked
                    } else if mode.is_none() || !scene(id, point) {
                        Owner::Ui
                    } else if mode == Some(Mode::Flight) {
                        Owner::Single
                    } else {
                        Owner::Camera
                    };
                    if owner.scene() && Some(id) == primary {
                        out.scene_down = Some(point);
                    }
                    let joins = owner.scene() && self.camera_count() > 0;
                    if joins {
                        self.finish_pair(mode, &mut out.delta);
                        out.paired = true;
                    }
                    self.contacts[slot] = Some(Contact {
                        id,
                        pos: point,
                        start: point,
                        owner,
                        tap: owner == Owner::Camera && !joins,
                    });
                    if joins {
                        self.rebase_scene();
                    }
                    out.suppress_pointer |= Some(id) == primary && owner.suppresses_pointer();
                }
                Phase::Move => {
                    let Some(slot) = self.find(id) else {
                        continue;
                    };
                    let count = self.camera_count();
                    let Some(c) = self.contacts[slot].as_mut() else {
                        continue;
                    };
                    if !point.finite() {
                        if c.owner.scene() {
                            c.owner = Owner::Blocked;
                            c.tap = false;
                            self.rebase_scene();
                        }
                        continue;
                    }
                    let before = c.pos;
                    c.pos = point;
                    if c.owner != Owner::Camera {
                        continue;
                    }
                    out.suppress_pointer |= Some(id) == primary;
                    let Some(step) = point.delta(before) else {
                        // A discontinuous/invalid event rebases without jumps.
                        c.start = point;
                        c.tap = false;
                        if count == 2 {
                            self.rebase_scene();
                        }
                        continue;
                    };
                    if count == 1 && mode != Some(Mode::Flight) {
                        if c.tap {
                            let Some(from_start) = point.delta(c.start) else {
                                c.start = point;
                                c.tap = false;
                                continue;
                            };
                            let distance = from_start.x.hypot(from_start.y);
                            if distance <= TAP_SLOP {
                                continue;
                            }
                            c.tap = false;
                            // Remove the touch slop itself, rather than
                            // springing the camera by its full distance.
                            let ratio = 1. - TAP_SLOP / distance;
                            out.delta.orbit_x += from_start.x * ratio;
                            out.delta.orbit_y += from_start.y * ratio;
                        } else {
                            out.delta.orbit_x += step.x;
                            out.delta.orbit_y += step.y;
                        }
                    }
                }
                Phase::Up | Phase::Cancel => {
                    let Some(slot) = self.find(id) else {
                        continue;
                    };
                    let count = self.camera_count();
                    if count == 2
                        && self.contacts[slot].is_some_and(|c| c.owner.scene())
                        && matches!(phase, Phase::Up)
                    {
                        self.finish_pair(mode, &mut out.delta);
                    }
                    let Some(c) = self.contacts[slot].take() else {
                        continue;
                    };
                    if Some(id) == primary {
                        out.suppress_pointer |= c.owner.suppresses_pointer();
                        if matches!(phase, Phase::Cancel) {
                            out.suppress_pointer = true;
                            out.scene_down = None;
                        }
                    }
                    if c.owner != Owner::Camera {
                        continue;
                    }
                    if matches!(phase, Phase::Up)
                        && count == 1
                        && c.tap
                        && Some(id) == primary
                        && point.finite()
                        && point
                            .delta(c.start)
                            .is_some_and(|d| d.x.hypot(d.y) <= TAP_SLOP)
                    {
                        out.tap = Some(c.start);
                    }
                    // Remaining contacts start at their own current position.
                    // A finger-count transition is never an orbit or zoom.
                    self.rebase_scene();
                }
            }
        }
        if out.paired {
            self.finish_pair(mode, &mut out.delta);
        }
        out.suppress_pointer |= self.owns_pointer(primary) || (self.overflow && primary.is_some());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const LAYOUT: [u32; 4] = [1, 1000, 800, 1];
    fn ev(id: u64, phase: Phase, x: f32, y: f32) -> Event {
        Event {
            id,
            point: Point { x, y },
            phase,
        }
    }
    fn route(g: &mut Gesture, events: &[Event], primary: Option<u64>) -> Outcome {
        // x < 100 is a UI/joystick zone. Ownership persists beyond its edge.
        g.route(
            events.iter().copied(),
            primary,
            LAYOUT,
            Some(Mode::Overview),
            false,
            |_, p| p.x >= 100.,
        )
    }

    fn scene_frame(g: &mut Gesture, mode: Mode, events: &[Event]) -> Outcome {
        g.route(
            events.iter().copied(),
            Some(1),
            LAYOUT,
            Some(mode),
            false,
            |_, p| p.x >= 100.,
        )
    }

    #[test]
    fn build_pan_and_pinch_are_independent_of_event_order() {
        for reverse in [false, true] {
            let mut g = Gesture::default();
            let mut frame = |mut events: [Event; 2]| {
                if reverse {
                    events.reverse();
                }
                scene_frame(&mut g, Mode::Build, &events)
            };
            let down = frame([
                ev(1, Phase::Down, 200., 200.),
                ev(2, Phase::Down, 300., 200.),
            ]);
            assert_eq!(down.scene_down, Some(Point { x: 200., y: 200. }));
            assert!(down.paired && down.suppress_pointer);
            // One intermediate position can coincide exactly with the other
            // finger. Only the final span matters for a pan.
            let pan = frame([
                ev(1, Phase::Move, 300., 200.),
                ev(2, Phase::Move, 400., 200.),
            ]);
            assert_eq!(
                pan.delta,
                Delta {
                    pan_x: 100.,
                    ..Delta::default()
                }
            );
            let both = frame([
                ev(1, Phase::Move, 250., 180.),
                ev(2, Phase::Move, 450., 180.),
            ]);
            assert_eq!(
                both.delta,
                Delta {
                    pan_y: -20.,
                    pinch: 2_f32.ln(),
                    ..Delta::default()
                }
            );
            let end = frame([ev(1, Phase::Up, 250., 180.), ev(2, Phase::Up, 450., 180.)]);
            assert!(end.paired && end.tap.is_none() && end.suppress_pointer);
            assert!(g.is_idle());
        }
    }

    #[test]
    fn map_and_flight_zoom_by_span_and_rebase_across_count_changes() {
        for mode in [Mode::Map, Mode::Flight] {
            let mut g = Gesture::default();
            let mut frame = |events: &[Event]| scene_frame(&mut g, mode, events);
            frame(&[
                ev(1, Phase::Down, 200., 200.),
                ev(2, Phase::Down, 200., 200.),
            ]);
            // Coincident fingers establish a useful baseline on separation.
            assert_eq!(
                frame(&[ev(1, Phase::Move, 200., 300.)]).delta,
                Delta::default()
            );
            let shift = frame(&[
                ev(1, Phase::Move, 200., 250.),
                ev(2, Phase::Move, 200., 150.),
            ]);
            assert_eq!(shift.delta, Delta::default());
            let crowded = frame(&[
                ev(3, Phase::Down, 200., 300.),
                ev(1, Phase::Move, 200., 350.),
                ev(3, Phase::Up, 200., 300.),
            ]);
            assert_eq!(crowded.delta, Delta::default());
            let pinch = frame(&[ev(1, Phase::Move, 200., 250.), ev(2, Phase::Up, 200., 150.)]);
            assert_eq!(
                pinch.delta,
                Delta {
                    pinch: 0.5_f32.ln(),
                    ..Delta::default()
                }
            );
            assert!(pinch.paired && pinch.suppress_pointer);
            let up = frame(&[ev(1, Phase::Up, 200., 250.)]);
            assert!(up.tap.is_none() && up.suppress_pointer);
        }
    }

    #[test]
    fn flight_preserves_single_touches_but_a_pinch_owns_the_pointer_until_release() {
        let mut g = Gesture::default();
        let mut frame = |events: &[Event]| scene_frame(&mut g, Mode::Flight, events);
        for phase in [Phase::Down, Phase::Move, Phase::Up] {
            let out = frame(&[ev(1, phase, 200., 200.)]);
            assert!(!out.suppress_pointer && !out.paired && out.tap.is_none());
        }
        let ui = frame(&[
            ev(1, Phase::Down, 200., 200.),
            ev(2, Phase::Down, 40., 200.),
            ev(2, Phase::Move, 300., 200.),
            ev(1, Phase::Move, 210., 200.),
        ]);
        assert!(!ui.suppress_pointer && !ui.paired);
        assert_eq!(ui.delta, Delta::default());
        let pair = frame(&[ev(3, Phase::Down, 310., 200.)]);
        assert!(pair.paired && pair.suppress_pointer);
        let pinch = frame(&[ev(3, Phase::Move, 410., 200.)]);
        assert_eq!(pinch.delta.pinch, 2_f32.ln());
        assert!(frame(&[ev(3, Phase::Cancel, 410., 200.)]).suppress_pointer);
        for phase in [Phase::Move, Phase::Up] {
            let out = frame(&[ev(1, phase, 240., 200.)]);
            assert!(out.suppress_pointer && !out.paired && out.tap.is_none());
            assert_eq!(out.delta, Delta::default());
        }
    }

    #[test]
    fn captured_control_never_turns_into_a_scene_click_or_drag() {
        let mut g = Gesture::default();
        for phase in [Phase::Captured, Phase::Move, Phase::Up] {
            let out = route(&mut g, &[ev(1, phase, 220., 200.)], Some(1));
            assert!(out.suppress_pointer && out.tap.is_none());
            assert_eq!(out.delta, Delta::default());
        }
        assert!(g.is_idle());
    }

    #[test]
    fn scene_drag_and_stationary_tap_are_distinct() {
        let mut g = Gesture::default();
        let start = route(&mut g, &[ev(1, Phase::Down, 200., 200.)], Some(1));
        assert!(start.suppress_pointer);
        assert_eq!(start.delta, Delta::default());
        let drag = route(&mut g, &[ev(1, Phase::Move, 210., 200.)], Some(1));
        assert_eq!(drag.delta.orbit_x, 6.);
        let end = route(&mut g, &[ev(1, Phase::Up, 210., 200.)], Some(1));
        assert!(end.suppress_pointer && end.tap.is_none());
        let tap = route(
            &mut g,
            &[ev(2, Phase::Down, 200., 200.), ev(2, Phase::Up, 201., 200.)],
            Some(2),
        );
        assert_eq!(tap.tap, Some(Point { x: 200., y: 200. }));
        assert!(tap.suppress_pointer);
    }

    #[test]
    fn ui_thumb_never_zooms_and_independent_camera_stays_owned() {
        let mut g = Gesture::default();
        let first = route(
            &mut g,
            &[
                ev(4, Phase::Down, 20., 200.),
                ev(5, Phase::Down, 200., 200.),
            ],
            Some(4),
        );
        assert!(!first.suppress_pointer);
        let moves = route(
            &mut g,
            &[
                ev(4, Phase::Move, 300., 240.),
                ev(5, Phase::Move, 220., 200.),
            ],
            Some(4),
        );
        assert_eq!(moves.delta.orbit_x, 16.);
        assert_eq!(moves.delta.zoom_y, 0.);
        assert!(!moves.suppress_pointer);
        let crossing = route(&mut g, &[ev(5, Phase::Move, 30., 210.)], Some(4));
        assert_eq!(crossing.delta.orbit_x, -190.);
        assert_eq!(crossing.delta.orbit_y, 10.);
        assert_eq!(crossing.delta.zoom_y, 0.);
    }

    #[test]
    fn two_finger_vertical_centroid_and_count_transitions_do_not_jump() {
        let mut g = Gesture::default();
        let begin = route(
            &mut g,
            &[
                ev(1, Phase::Down, 200., 200.),
                ev(2, Phase::Down, 250., 300.),
            ],
            Some(1),
        );
        assert_eq!(begin.delta, Delta::default());
        let zoom = route(
            &mut g,
            &[
                ev(1, Phase::Move, 200., 180.),
                ev(2, Phase::Move, 250., 280.),
            ],
            Some(1),
        );
        assert_eq!(
            zoom.delta,
            Delta {
                zoom_y: -20.,
                ..Delta::default()
            }
        );
        let pinch = route(
            &mut g,
            &[
                ev(1, Phase::Move, 180., 170.),
                ev(2, Phase::Move, 270., 290.),
            ],
            Some(1),
        );
        assert_eq!(pinch.delta, Delta::default());
        let three = route(
            &mut g,
            &[
                ev(3, Phase::Down, 300., 300.),
                ev(1, Phase::Move, 190., 160.),
            ],
            Some(1),
        );
        assert_eq!(three.delta, Delta::default());
        assert_eq!(
            route(
                &mut g,
                &[ev(3, Phase::Up, 300., 300.), ev(2, Phase::Up, 270., 290.)],
                Some(1)
            )
            .delta,
            Delta::default()
        );
        let resumed = route(&mut g, &[ev(1, Phase::Move, 193., 162.)], Some(1));
        assert_eq!(
            resumed.delta,
            Delta {
                orbit_x: 3.,
                orbit_y: 2.,
                ..Delta::default()
            }
        );
        assert!(resumed.tap.is_none());
    }

    #[test]
    fn modal_resize_and_cancel_never_reclassify_held_contacts() {
        let mut g = Gesture::default();
        route(&mut g, &[ev(1, Phase::Down, 200., 200.)], Some(1));
        let changed = g.route(
            [ev(1, Phase::Move, 500., 500.)],
            Some(1),
            [2, 700, 800, 1],
            Some(Mode::Overview),
            false,
            |_, _| true,
        );
        assert!(changed.suppress_pointer);
        assert_eq!(changed.delta, Delta::default());
        let end = g.route(
            [ev(1, Phase::Up, 500., 500.)],
            Some(1),
            [2, 700, 800, 1],
            None,
            false,
            |_, _| true,
        );
        assert!(end.suppress_pointer && end.tap.is_none());
        route(&mut g, &[ev(2, Phase::Down, 200., 200.)], Some(2));
        let cancel = g.route(
            [ev(2, Phase::Move, 500., 500.)],
            Some(2),
            LAYOUT,
            Some(Mode::Overview),
            true,
            |_, _| true,
        );
        assert_eq!(cancel.delta, Delta::default());
        assert!(cancel.suppress_pointer);
        assert_eq!(
            route(&mut g, &[ev(2, Phase::Move, 600., 600.)], None).delta,
            Delta::default()
        );
    }

    #[test]
    fn blocked_frame_keeps_held_camera_and_ui_ids_until_release() {
        let mut g = Gesture::default();
        route(
            &mut g,
            &[
                ev(1, Phase::Down, 200., 200.),
                ev(2, Phase::Down, 20., 200.),
            ],
            Some(1),
        );
        g.block_all();
        let during = route(
            &mut g,
            &[
                ev(1, Phase::Move, 300., 300.),
                ev(2, Phase::Move, 400., 400.),
            ],
            Some(1),
        );
        assert!(during.suppress_pointer);
        assert_eq!(during.delta, Delta::default());
        let after = route(
            &mut g,
            &[ev(1, Phase::Up, 300., 300.), ev(2, Phase::Up, 400., 400.)],
            Some(1),
        );
        assert!(after.suppress_pointer && after.tap.is_none());
        assert_eq!(route(&mut g, &[], None).delta, Delta::default());
        assert!(g.is_idle());
        assert!(std::mem::size_of::<Gesture>() <= 2048);
    }

    #[test]
    fn malformed_and_overflow_fail_closed() {
        let mut g = Gesture::default();
        route(&mut g, &[ev(1, Phase::Down, f32::NAN, 1.)], Some(1));
        assert!(route(&mut g, &[ev(1, Phase::Move, 200., 200.)], Some(1)).suppress_pointer);
        g.reset();
        let evs = (0..CONTACTS as u64 + 1).map(|id| ev(id, Phase::Down, 200., 200.));
        let r = g.route(evs, Some(1), LAYOUT, Some(Mode::Overview), false, |_, _| {
            true
        });
        assert!(r.suppress_pointer);
        assert_eq!(r.delta, Delta::default());
        assert!(g.overflow);
        g.reset();
        assert!(!g.overflow);
        let r = route(
            &mut g,
            &[
                ev(8, Phase::Down, 200., 200.),
                ev(8, Phase::Cancel, 201., 200.),
            ],
            Some(8),
        );
        assert!(r.suppress_pointer && r.tap.is_none());
    }
}
