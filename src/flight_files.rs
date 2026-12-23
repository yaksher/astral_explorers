//! The simulation writer owns the launch history. The UI owns the view
//! and file requests. A load constructs a complete, parked replacement
//! off the render thread before handing it back at a frame boundary.
use super::{Mission, Session, Worker, Writer, save};
use crate::checkpoint_jobs::Notice;
use std::{
    io,
    sync::{
        Arc,
        mpsc::{self, SyncSender},
    },
};

#[path = "flight_capture.rs"]
mod capture;
#[cfg(test)]
#[path = "flight_file_tests.rs"]
mod tests;

pub(super) type Files = crate::checkpoint_jobs::Files<Change>;
pub(super) type Reply = SyncSender<io::Result<Arc<Session>>>;

pub(super) enum Change {
    Saved(u64, Arc<Session>),
    Replace(u64, Box<Mission>),
}

pub(super) fn snapshot(session: &Session, reply: Reply) {
    let result = if session.run().suspended {
        session.checkpoint().map(Arc::new).map_err(io::Error::other)
    } else {
        Err(io::Error::other("save requested before flight suspension"))
    };
    let _ = reply.send(result);
}

impl Mission {
    pub(super) fn save_run(&mut self) {
        if !self.menu || self.tools.open || self.files.notice.busy() {
            return;
        }
        let Some(worker) = &self.worker else { return };
        let display = save::Display::capture(self);
        let (reply, receive) = mpsc::sync_channel(1);
        // FIFO puts this after suspension even if the last visible
        // snapshot was still flying when the player pressed Save.
        worker.send(Writer::Checkpoint(reply));
        self.files.start(Notice::Saving, move |dir, _| {
            let saved = receive
                .recv()
                .map_err(|_| io::Error::other("flight retired"))??;
            let generation = save::publish(dir, &saved, &display)?;
            Ok(Change::Saved(generation, saved))
        });
    }

    fn restored(saved: Arc<Session>, display: save::Display, realtime: bool) -> io::Result<Self> {
        let mut m = Self::from_run(saved.run().clone());
        if realtime {
            m.worker = Some(Worker::<Session>::try_start(&m.run, (*saved).clone())?);
        }
        if saved.recording().is_ok_and(|t| {
            !matches!(
                t.start(),
                super::Start::Rendezvous(..) | super::Start::Splash
            )
        }) {
            m.origin = Some(saved.clone());
            m.resumed = true;
        }
        m.cached = Some(saved);
        m.menu = true;
        m.view = display.view;
        m.camera = display.camera;
        m.chart = display.chart;
        m.hud = display.hud;
        m.burn_vector = display.burn;
        m.translation_keys = display.translation_keys;
        Ok(m)
    }

    pub(super) fn load_run(&mut self) {
        if !self.menu || self.tools.open || self.files.notice.busy() {
            return;
        }
        let cached = self.cached.clone();
        self.files.start(Notice::Loading, move |dir, progress| {
            let (n, saved, view) = save::load(dir, cached, |i, count| progress.update(i, count))?;
            if !progress.update(1, 1) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let next = Self::restored(saved, view, true)?;
            Ok(Change::Replace(n, Box::new(next)))
        });
    }

    pub(super) fn poll_files(&mut self) {
        let Some(result) = self.files.poll() else {
            return;
        };
        match result {
            Ok(Change::Saved(generation, saved)) => {
                self.cached = Some(saved);
                self.files.notice = Notice::Saved(generation);
            }
            Ok(Change::Replace(generation, mut next)) => {
                // Keep the same storage directory. Dropping the old
                // mission retires its physics, forecast and file jobs.
                std::mem::swap(&mut next.files, &mut self.files);
                *self = *next;
                self.files.notice = Notice::Loaded(generation);
            }
            Err(error) => self.files.fail(error),
        }
    }
}
