//! Backends choose a control path, never a camera or an editor action.
//! Only touch sources synthesize a primary pointer for ordinary widgets.
use crate::{
    Game, Screen,
    draw::Canvas,
    platform::{self, Input, TouchEvent},
    touch_gesture::{Event, Gesture, Mode, Outcome, Phase, Point},
};

#[derive(Clone, Copy)]
pub(crate) enum Controls<'a> {
    KeyboardMouse,
    Touch(Touches<'a>),
}

/// Safe-area points and stable IDs in delivery order. The primary ID lives
/// through its release frame. Never promote another finger on a move.
#[derive(Clone, Copy)]
pub(crate) struct Touches<'a> {
    pub events: &'a [TouchEvent],
    pub primary: Option<u64>,
    pub cancelled: bool,
}

#[derive(Default)]
pub(crate) struct TouchControls {
    gesture: Gesture,
    pub pointer: Option<Pointer>,
    layout: Option<[u32; 4]>,
    pub build: Outcome,
}

/// Preserve both ends even if the entire gesture fits in one frame. A UI
/// press uses the original position and the drop uses the final position.
#[derive(Clone, Copy)]
pub(crate) struct Pointer {
    id: u64,
    pub start: Point,
    pub at: Point,
    age: f32,
    pub dragged: bool,
    pub released: bool,
}

impl Pointer {
    pub fn quick_tap(self) -> bool {
        self.released && !self.dragged && self.age <= 0.30
    }
}

fn clear_pointer(i: &mut Input) {
    i.mx = -1.;
    i.my = -1.;
    i.down = false;
    i.pressed = false;
    i.released = false;
    i.right_down = false;
    i.right_pressed = false;
    i.press_control = false;
    i.hits[platform::DOUBLE_CLICK] = 0;
}

impl TouchControls {
    pub fn active(&self) -> bool {
        self.layout.is_some()
    }

    pub fn reset(&mut self) {
        self.gesture.reset();
        self.pointer = None;
        self.layout = None;
        self.build = Outcome::default();
    }

    fn update_pointer(&mut self, input: &mut Input, touches: Touches<'_>, layout: [u32; 4]) {
        clear_pointer(input);
        if self.layout != Some(layout)
            || self
                .pointer
                .is_some_and(|p| Some(p.id) != touches.primary || p.released)
        {
            self.pointer = None;
        }
        self.layout = Some(layout);
        if touches.cancelled {
            self.pointer = None;
            return;
        }
        if let Some(p) = &mut self.pointer {
            p.age += input.dt.max(0.);
        }
        let mut pressed = false;
        for e in touches
            .events
            .iter()
            .filter(|e| Some(e.id) == touches.primary)
        {
            let at = Point { x: e.x, y: e.y };
            if !at.x.is_finite() || !at.y.is_finite() || e.phase == platform::TOUCH_CANCEL {
                self.pointer = None;
                break;
            }
            if e.phase == platform::TOUCH_DOWN && self.pointer.is_none() {
                self.pointer = Some(Pointer {
                    id: e.id,
                    start: at,
                    at,
                    age: 0.,
                    dragged: false,
                    released: false,
                });
                pressed = true;
            } else if let Some(p) = &mut self.pointer {
                p.at = at;
                // Slop in device points, independent of layout scale.
                p.dragged |= (at.x - p.start.x).hypot(at.y - p.start.y) > 6.;
                p.released = e.phase == platform::TOUCH_UP;
            }
        }
        if let Some(p) = self.pointer {
            let at = if pressed { p.start } else { p.at };
            (input.mx, input.my) = (at.x, at.y);
            input.pressed = pressed;
            input.down = !p.released;
            input.released = p.released;
        }
    }
}

impl Game {
    pub(crate) fn route_touch(
        &mut self,
        base: &Input,
        touches: Touches<'_>,
        blocked: bool,
    ) -> Input {
        let Touches {
            events,
            primary,
            cancelled,
        } = touches;
        let mut input = base.clone();
        let scale = Canvas::layout_scale(base, self.ui_scale);
        let (w, h) = (input.width / scale, input.height / scale);
        let area = match &self.screen {
            Screen::Flight(mission) => mission.touch_camera_area(w, h, events),
            _ => None,
        };
        let (context, mode) = match &self.screen {
            Screen::Bay => (
                if self.editor.is_hangar() { 2 } else { 1 },
                self.editor.touch_camera_enabled().then_some(Mode::Build),
            ),
            Screen::Center if self.center.pause.is_some() => (8, None),
            Screen::Center => {
                let (id, mode) = if self.center.tracking {
                    (4, Mode::Map)
                } else {
                    (3, Mode::Overview)
                };
                (id, self.center.touch_camera_enabled().then_some(mode))
            }
            Screen::Flight(_) => (
                if area.is_some_and(|a| a.is_map()) {
                    6
                } else {
                    5
                },
                area.map(|_| Mode::Flight),
            ),
            Screen::Menu => (7, None),
            Screen::Track(_) => (0, None),
        };
        let layout = [
            context,
            input.width.to_bits(),
            input.height.to_bits(),
            scale.to_bits(),
        ];
        let blocked =
            blocked || !(scale > 0. && scale.is_finite() && w.is_finite() && h.is_finite());
        let mode = mode.filter(|_| !blocked);
        self.touch.update_pointer(
            &mut input,
            Touches {
                cancelled: cancelled || blocked,
                ..touches
            },
            layout,
        );
        let mut flight = match &mut self.screen {
            Screen::Flight(mission) => {
                Some(mission.prepare_touch(&input, scale, blocked || cancelled))
            }
            _ => None,
        };
        let events = events.iter().filter_map(|e| {
            let captured = flight.as_mut().is_some_and(|f| f.handle(e, primary));
            let phase = match e.phase {
                platform::TOUCH_DOWN if captured => Phase::Captured,
                platform::TOUCH_DOWN => Phase::Down,
                platform::TOUCH_MOVE => Phase::Move,
                platform::TOUCH_UP => Phase::Up,
                platform::TOUCH_CANCEL => Phase::Cancel,
                _ => return None,
            };
            Some(Event {
                id: e.id,
                point: Point {
                    x: e.x / scale,
                    y: e.y / scale,
                },
                phase,
            })
        });
        if blocked {
            self.touch.gesture.block_all();
        }
        let routed =
            self.touch.gesture.route(
                events,
                primary,
                layout,
                mode,
                cancelled,
                |_, p| match mode {
                    Some(Mode::Build) => self.editor.touch_scene_contains(w, h, p.x, p.y),
                    Some(Mode::Overview | Mode::Map) => {
                        self.center.touch_scene_contains(w, h, p.x, p.y)
                    }
                    Some(Mode::Flight) => area.is_some_and(|a| a.contains(p.x, p.y)),
                    None => false,
                },
            );
        if blocked {
            self.touch.gesture.block_all();
        }
        if routed.suppress_pointer || flight.as_ref().is_some_and(|f| f.has_hud_finger()) {
            clear_pointer(&mut input);
            if let Some(flight) = flight {
                flight.mirror_hud(&mut input);
            }
        }
        self.touch.build = Outcome::default();
        match mode {
            Some(Mode::Build) => self.touch.build = routed,
            Some(Mode::Overview | Mode::Map) => self.center.touch_camera(routed.delta),
            Some(Mode::Flight) if routed.paired => {
                if let Screen::Flight(mission) = &mut self.screen {
                    mission.touch_pinch(routed.delta.pinch);
                }
            }
            _ => {}
        }
        if let Some(tap) = routed.tap
            && (mode != Some(Mode::Build) || !self.editor.places_parts())
        {
            (input.mx, input.my) = (tap.x * scale, tap.y * scale);
            input.pressed = true;
            input.released = true;
        }
        input
    }
}

#[derive(Clone, Copy)]
pub(crate) enum PointerSource {
    Mouse,
    Touch(Option<Pointer>),
}

impl PointerSource {
    pub fn touch(self) -> bool {
        matches!(self, Self::Touch(_))
    }

    pub fn quick_tap(self) -> bool {
        matches!(self, Self::Touch(Some(p)) if p.quick_tap())
    }

    pub fn drop_position(self, g: &Canvas) -> (f32, f32) {
        match self {
            Self::Touch(Some(p)) => (p.at.x / g.scale, p.at.y / g.scale),
            _ => (g.mx, g.my),
        }
    }

    /// Placement, moving the root and dropping onto the parts bin must agree.
    pub fn place(self, input: &Input) -> bool {
        match self {
            Self::Mouse => input.pressed,
            Self::Touch(p) => p.is_some_and(|p| p.released && p.dragged),
        }
    }
}
