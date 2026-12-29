//! One input edge inspects one normal writer tick, even at a contact stop.
use super::{Command, Mission, Session, View, Warp, Writer, physics_worker::Simulation};
use crate::draw::{Canvas, MUTED, NORMAL, Rect, key, rect};

const STEP: u8 = b'7';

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

impl Mission {
    /// Capture the same parked writer and HUD as interactive flight.
    pub(crate) fn pause_for_capture(&mut self) -> Result<(), &'static str> {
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
        self.start_live();
        Ok(())
    }

    pub(super) fn paused_actions(&mut self, g: &mut Canvas, mut resume: Rect) {
        // Share the reserved flight-computer row with Resume. Keep the
        // second slot inert if a late publication parks the last piece.
        if self.view == View::Pilot
            && !self.menu
            && self.network.is_none()
            && !self.replaying
            && let Some(worker) = &self.worker
        {
            let step = rect(resume.x + 100., resume.y, resume.w - 100., resume.h);
            resume.w = 95.;
            if self.run.can_step_paused() && !self.hud.help {
                let click = key(g, step, "STEP 1 TICK   7", false);
                // Commands issued earlier in this frame can change the view
                // or pause state before the writer's next publication.
                if (click || !g.i.pressed && g.hit(STEP))
                    && !g.i.focus_lost
                    && !g.i.right_pressed
                    && ![27, 13, b' ', b'P', b'M', b'/', b'R', b'.', b',', b'5']
                        .into_iter()
                        .any(|key| g.hit(key))
                {
                    worker.send(Writer::Step);
                }
            } else {
                let hint = if self.run.warp() != Warp::REALTIME {
                    "Set warp to 1x"
                } else if self.hud.help || self.run.suspended {
                    ""
                } else {
                    "Clock stopped"
                };
                g.center(step.cx(), step.cy() - 7., 12., MUTED, NORMAL, hint);
            }
        }
        if key(g, resume, "RESUME    P", true) {
            self.toggle_pause();
        }
    }
}

#[cfg(test)]
mod tests;
