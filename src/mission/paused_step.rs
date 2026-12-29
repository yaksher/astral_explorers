//! Inspect ordinary writer ticks one at a time, even at a contact stop.
use super::{Command, Mission, Session, View, Warp, Writer, physics_worker::Simulation};
use crate::draw::{Canvas, MONO, MUTED, NORMAL, Rect, key, rect, well};
use std::sync::{
    Arc, OnceLock,
    atomic::{AtomicBool, Ordering},
};

const SLOW: u8 = b'9';
const STEP: u8 = b'7';
const FLASHES: u8 = b'8';

/// Only the pilot owns the cadence. A queued request can be withdrawn up
/// to the point at which the writer accepts it. A tick in progress finishes.
#[derive(Default)]
pub(super) struct Request {
    cancelled: AtomicBool,
    completed: OnceLock<Option<u64>>,
}

impl Request {
    pub(super) fn execute(&self, session: &mut Session) {
        self.completed.get_or_init(|| {
            if self.cancelled.load(Ordering::Acquire) {
                return None;
            }
            advance(session)
        });
    }
}

#[derive(Default)]
pub(super) struct SlowMotion {
    elapsed: Option<f64>,
    pending: Option<Arc<Request>>,
}

impl SlowMotion {
    pub(super) fn active(&self) -> bool {
        self.elapsed.is_some()
    }

    pub(super) fn stop(&mut self) {
        self.elapsed = None;
        if let Some(request) = &self.pending {
            request.cancelled.store(true, Ordering::Release);
        }
    }

    fn toggle(&mut self) {
        if self.active() {
            self.stop();
        } else {
            self.elapsed = Some(0.);
        }
    }

    fn frame(&mut self, dt: f32, visible: u64) -> Option<Writer> {
        let elapsed = self.elapsed.as_mut()?;
        if let Some(request) = &self.pending {
            // Completion precedes the mailbox swap. Neither an earlier
            // manual tick nor an unrelated publication can release this gate.
            match request.completed.get()? {
                Some(step) if visible < *step => return None,
                None if !request.cancelled.load(Ordering::Acquire) => {
                    self.stop();
                    return None;
                }
                _ => self.pending = None,
            }
        }
        *elapsed += f64::from(dt.max(0.));
        if *elapsed < 1. / 6. {
            return None;
        }
        // Skip missed deadlines. No burst after a late frame or busy writer.
        *elapsed = 0.;
        let request = Arc::new(Request::default());
        self.pending = Some(request.clone());
        Some(Writer::Slow(request))
    }
}

pub(super) fn advance(session: &mut Session) -> Option<u64> {
    // The reader may still show a pause after a queued resume or suspension.
    if !session.run().can_step_paused() {
        return None;
    }
    // Commit canonical KMR edges on either side of the ordinary timed tick.
    // No intermediate running state is published. Never fill the remaining
    // interval if a contact or a program boundary cuts the tick short.
    session.command(Command::Pause);
    Simulation::tick(session);
    session.command(Command::Pause);
    Some(session.run().timing.steps)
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

    pub(super) fn can_play_slow(&self, g: &Canvas) -> bool {
        self.inspecting_pause()
            && self.run.can_step_paused()
            && !self.free_cam.enabled()
            && !self.hud.help
            && !g.i.focus_lost
    }

    pub(super) fn play_slow(&mut self, g: &Canvas) {
        if !self.can_play_slow(g) {
            self.slow.stop();
        } else if let Some(worker) = &self.worker
            && let Some(request) = self.slow.frame(g.i.dt, self.run.timing.steps)
        {
            worker.send(request);
        }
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
        let step = right(action);
        let eligible = available && self.run.can_step_paused();
        if eligible {
            let slow = left(status);
            if ready && (g.clicked(step) || !g.i.pressed && g.hit(STEP)) {
                self.slow.stop();
                if let Some(worker) = &self.worker {
                    worker.send(Writer::Step);
                }
            } else if ready && (g.clicked(slow) || !g.i.pressed && g.hit(SLOW)) {
                self.slow.toggle();
            }
            let label = if self.slow.active() {
                "STOP 0.1x  9"
            } else {
                "SLOW 0.1x  9"
            };
            key(g, slow, label, self.slow.active());
            key(g, step, "STEP 1 TICK   7", false);
        } else {
            well(g, left(status));
            g.center(
                left(status).cx(),
                status.cy() - 8.,
                14.,
                super::instruments::MINT,
                MONO,
                "PAUSED",
            );
        }
        if available {
            let toggle = flash_button(status);
            let label = if self.hide_flashes {
                "SHOW FLASHES  8"
            } else {
                "HIDE FLASHES  8"
            };
            key(g, toggle, label, self.hide_flashes);
        }
        if available && !eligible {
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
