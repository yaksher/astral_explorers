//! One input edge inspects one normal writer tick, even at a contact stop.
use super::{Command, Mission, Session, View, Warp, Writer, physics_worker::Simulation};
use crate::draw::{Canvas, MONO, MUTED, NORMAL, Rect, key, rect, well};

const STEP: u8 = b'7';
const FLASHES: u8 = b'8';

pub(super) fn advance(session: &mut Session) {
    // The reader may still show a pause after a queued resume or suspension.
    if !session.run().can_step_paused() {
        return;
    }
    // Commit canonical KMR edges on either side of the ordinary timed tick.
    // No intermediate running state is published. Never fill the remaining
    // interval if a contact or a program boundary cuts the tick short.
    session.command(Command::Pause);
    Simulation::tick(session);
    session.command(Command::Pause);
}

fn flash_button(status: Rect) -> Rect {
    rect(status.x + 100., status.y, status.w - 100., status.h)
}

impl Mission {
    /// Capture the same parked writer and HUD as interactive flight.
    pub(crate) fn pause_for_capture(&mut self, hide_flashes: bool) -> Result<(), &'static str> {
        if self.worker.is_some()
            || self.network.is_some()
            || self.replaying
            || self.view != View::Pilot
            || self.run.warp() != Warp::REALTIME
        {
            return Err("--paused requires a solo pilot view at 1x");
        }
        if !self.run.paused {
            self.command(Command::Pause);
        }
        if !self.run.can_step_paused() {
            return Err("Choose an active solo flight at 1x for --paused");
        }
        self.hide_flashes = hide_flashes;
        self.start_live();
        Ok(())
    }

    pub(super) fn inspecting_pause(&self) -> bool {
        self.run.paused
            && self.view == View::Pilot
            && !self.menu
            && self.network.is_none()
            && !self.replaying
            && self.worker.is_some()
    }

    // Navigation keys have already run, but the writer may still present
    // the paused publication after a resume was queued.
    fn paused_input_ready(&self, g: &Canvas) -> bool {
        !self.run.suspended
            && !self.hud.help
            && !g.i.focus_lost
            && !g.i.right_pressed
            && ![27, 13, b' ', b'P', b'M', b'/', b'R', b'.', b',', b'5']
                .into_iter()
                .any(|k| g.hit(k))
    }

    pub(super) fn inspection_terrain(&mut self, g: &Canvas) -> super::spatial::PilotTerrain {
        use super::spatial::PilotTerrain;
        if !self.inspecting_pause() || self.run.sim.eva().is_some() {
            return PilotTerrain::Flight;
        }
        let button = flash_button(self.flight_computer_status(g));
        let click = g.clicked(button)
            && (self.camera.mode == super::spatial::Follow::Cabin || !self.hud.parts.captures(g));
        let toggle = self.paused_input_ready(g) && (click || !g.i.pressed && g.hit(FLASHES));
        if toggle {
            self.hide_flashes = !self.hide_flashes;
        }
        if self.hide_flashes {
            PilotTerrain::RevealCraters
        } else if toggle {
            PilotTerrain::RestoreFlashTerrain
        } else {
            PilotTerrain::Flight
        }
    }

    pub(super) fn paused_actions(&mut self, g: &mut Canvas, status: Rect, action: Rect) {
        // Reuse both reserved flight-computer rows. Keep Resume in place
        // even if the last piece comes to rest between pointer events.
        let left = |row: Rect| rect(row.x, row.y, 95., row.h);
        let right = |row: Rect| rect(row.x + 100., row.y, row.w - 100., row.h);
        let available = !self.run.suspended && !self.hud.help;
        let ready = self.paused_input_ready(g);
        well(g, left(status));
        g.center(
            left(status).cx(),
            status.cy() - 8.,
            14.,
            super::instruments::MINT,
            MONO,
            "PAUSED",
        );
        if available {
            let toggle = flash_button(status);
            let label = if self.hide_flashes {
                "SHOW FLASHES  8"
            } else {
                "HIDE FLASHES  8"
            };
            key(g, toggle, label, self.hide_flashes);
        }
        let step = right(action);
        if available && self.run.can_step_paused() {
            key(g, step, "STEP 1 TICK   7", false);
            if ready
                && (g.clicked(step) || !g.i.pressed && g.hit(STEP))
                && let Some(worker) = &self.worker
            {
                worker.send(Writer::Step);
            }
        } else if available {
            let hint = if self.run.warp() != Warp::REALTIME {
                "Set warp to 1x"
            } else {
                "Clock stopped"
            };
            g.center(step.cx(), step.cy() - 7., 12., MUTED, NORMAL, hint);
        }
        if key(g, left(action), "RESUME    P", true) {
            self.toggle_pause();
        }
    }
}

#[cfg(test)]
mod tests;
