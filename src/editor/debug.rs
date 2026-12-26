//! Workbench diagnostics and the shortcut for deploying into a live fleet.
//! Practice starts have their own copy of the craft in the Scenarios menu.
use super::*;

impl Editor {
    pub(crate) fn open_debug(&mut self) {
        self.debug_menu = true;
    }

    pub(super) fn draw_debug(&mut self, g: &mut Canvas, time: f32) -> Option<Destination> {
        self.preview_craft(g, time);
        let r = rect(48., g.h * 0.5 - 169., 402., 338.);
        panel(g, r);
        let (x, y, w) = (r.x + 20., r.y, r.w - 40.);
        g.txt(x, y + 20., 20., WHITE, BOLD, "Debug");
        if key(
            g,
            rect(x + w - 128., y + 14., 128., 36.),
            "Close    Esc",
            false,
        ) || g.hit(27)
            || (g.i.pressed && !g.over(r))
        {
            self.debug_menu = false;
            return None;
        }
        self.balance.loads = toggle(
            g,
            rect(x, y + 68., w, 44.),
            "IGNITION LOADS   U",
            self.balance.loads,
            Some(b'U'),
        );
        g.txt(
            x,
            y + 120.,
            13.,
            MUTED,
            NORMAL,
            "Show fitting and wall loads during assembly.",
        );
        g.fill(rect(x, y + 157., w, 1.), INK);
        g.txt(x, y + 177., 14., GOLD, BOLD, "DEPLOY TO ORBIT");
        if self.craft.is_empty() {
            g.txt(
                x,
                y + 207.,
                14.,
                MUTED,
                NORMAL,
                "Build or load a craft first.",
            );
            return None;
        }
        g.txt(
            x,
            y + 204.,
            14.,
            WHITE,
            NORMAL,
            if self.connected {
                "Add this craft to the multiplayer session."
            } else {
                "Add this craft to your current fleet."
            },
        );
        g.txt(
            x,
            y + 226.,
            14.,
            WHITE,
            NORMAL,
            "The first stage fires immediately.",
        );
        let shift = g.i.keys[crate::platform::SHIFT] != 0;
        let earth = rect(x, y + 267., if self.connected { w } else { 161. }, 46.);
        if key(g, earth, "Earth orbit    I", false) || g.hit(b'I') && !shift {
            self.debug_menu = false;
            return Some(Destination::Flight(Departure::Orbit(Body::Earth)));
        }
        if !self.connected
            && (key(
                g,
                rect(x + 169., earth.y, w - 169., earth.h),
                "Choose orbit    Shift+I",
                false,
            ) || g.hit(b'I') && shift)
        {
            self.open_orbits();
        }
        None
    }
}
