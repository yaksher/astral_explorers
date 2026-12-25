//! Keep the committed world while a pilot flies a private copy. A return
//! waits for the writer's FIFO checkpoint and an atomic disk publication.
use super::*;
use crate::checkpoint_jobs::{Files, Notice};
use astral_explorers::{
    checkpoint::CheckpointStore,
    recording::{self, Edit, Recording},
};
use std::{
    io,
    path::Path,
    sync::{Arc, mpsc},
};

type Parked = Option<Arc<Session>>;
#[path = "station_time.rs"]
mod station_time;

const MAGIC: &[u8; 4] = b"KMW\x01";
const LIMIT: usize = recording::MAX_BYTES + MAGIC.len();

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Invalid persistent world")
}

// Reset publishes an empty generation. The manual save stays independent.
fn decode(bytes: &[u8]) -> io::Result<Option<Recording>> {
    let data = bytes.strip_prefix(MAGIC).ok_or_else(invalid)?;
    if data.is_empty() {
        return Ok(None);
    }
    Recording::decode(data).map(Some).map_err(|_| invalid())
}
fn publish(dir: &Path, session: Parked) -> io::Result<Parked> {
    let mut bytes = MAGIC.to_vec();
    if let Some(s) = &session {
        if !s.run().suspended || !s.run().sim.can_edit_fleet() {
            return Err(invalid());
        }
        bytes.extend(
            s.recording()
                .and_then(Recording::encode)
                .map_err(|_| invalid())?,
        );
    }
    let mut store = CheckpointStore::open(dir)?;
    let generation = store.publish(LIMIT, &bytes, |b| decode(b).map(drop))?;
    if let Some(s) = &session {
        store.cache_session(generation, s);
    }
    Ok(session)
}
fn restore(dir: &Path, mut progress: impl FnMut(u32, u32) -> bool) -> io::Result<Parked> {
    let store = match CheckpointStore::open_existing(dir) {
        Ok(store) => store,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let (generation, tape) = match store.restore(LIMIT, decode) {
        Ok((generation, Some(tape))) => (generation, tape),
        Ok((_, None)) => return Ok(None),
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    if let Some(s) = store.cached_session(generation, &tape)
        && s.run().sim.can_edit_fleet()
        && s.vessels().len().max(1) == s.run().sim.ships().count()
    {
        return Ok(Some(Arc::new(s)));
    }
    let total = tape.ticks();
    let s = tape
        .resume_while(|i| progress(i, total))
        .map_err(|_| invalid())?;
    if !s.run().suspended || !s.run().sim.can_edit_fleet() {
        return Err(invalid());
    }
    store.cache_session(generation, &s);
    Ok(Some(Arc::new(s)))
}

pub(crate) struct World {
    pub parked: Parked,
    tracking_clock: Option<station_time::Clock>,
    files: Files<Parked>,
    pub persistent: bool,
}
impl Default for World {
    fn default() -> Self {
        Self {
            parked: None,
            tracking_clock: None,
            files: Files::new(format!(
                "World/model{}",
                astral_explorers::recording::STOCK_MODEL
            )),
            persistent: false,
        }
    }
}
impl World {
    pub fn open(&mut self) {
        self.persistent = true;
        self.files.start(Notice::Loading, |dir, progress| {
            restore(dir, |tick, total| progress.update(tick, total))
        });
    }
    pub fn busy(&self) -> bool {
        self.files.notice.busy()
    }
    pub fn progress(&self) -> String {
        if self.files.notice == Notice::Loading {
            format!("Loading world    {}%", self.files.percent())
        } else {
            "Saving world...".into()
        }
    }
    pub fn poll(&mut self) -> Result<bool, &'static str> {
        let saving = self.files.notice == Notice::Saving;
        if let Some(change) = self.files.poll() {
            match change {
                Ok(parked) => {
                    self.parked = parked;
                    self.files.notice = Notice::Ready;
                    return Ok(saving);
                }
                Err(error) => self.files.fail(error),
            }
        }
        if let Notice::Error(message) = self.files.notice {
            self.files.notice = Notice::Ready;
            return Err(message);
        }
        Ok(false)
    }
    pub fn depart(
        &self,
        editor: &Editor,
        from: Departure,
        realtime: bool,
    ) -> Result<Mission, &'static str> {
        if matches!(from, Departure::Rendezvous | Departure::Splash) {
            return Mission::depart(editor, from, realtime);
        }
        let name = editor.design_name().to_owned();
        let start = match from {
            Departure::Orbit(body) => Start::Orbit(body),
            Departure::Boarding => Start::Boarding,
            Departure::Runway => Start::Runway,
            _ => Mission::pad_start(editor),
        };
        let next = if let Some(parked) = &self.parked {
            let mut s = (**parked).clone();
            let craft = Box::new(editor.craft.clone());
            let change = if start == Start::Runway {
                Edit::Runway { name, craft }
            } else {
                Edit::Launch {
                    name,
                    craft,
                    orbit: match start {
                        Start::Orbit(body) => Some(body),
                        _ => None,
                    },
                    boarding: start == Start::Boarding,
                }
            };
            s.edit(change)?;
            s
        } else {
            let mut s = Session::new(editor.craft.clone(), start)?;
            s.edit(Edit::Name(name))?;
            s
        };
        Mission::from_world(Arc::new(next), realtime, false)
    }
    fn edited(&self, change: Edit) -> Result<Arc<Session>, &'static str> {
        let mut s = (**self.parked.as_ref().ok_or("Empty world")?).clone();
        s.edit(change)?;
        Ok(Arc::new(s))
    }
    pub fn pilot(&self, i: usize, realtime: bool) -> Result<Mission, &'static str> {
        Mission::from_world(self.edited(Edit::Pilot(i))?, realtime, true)
    }
    pub fn edit(&mut self, change: Edit) -> Result<(), &'static str> {
        let next = self.edited(change)?;
        self.save(Some(next));
        Ok(())
    }
    pub fn save(&mut self, next: Parked) {
        if self.persistent {
            self.files
                .start(Notice::Saving, move |dir, _| publish(dir, next));
        } else {
            self.parked = next
        }
    }
    pub fn park(&mut self, flight: &Mission) -> Result<(), &'static str> {
        if let Some(worker) = &flight.worker {
            if !self.persistent {
                return Err("World storage is closed");
            }
            let (send, receive) = mpsc::sync_channel(1);
            worker.send(Writer::Checkpoint(send));
            self.files.start(Notice::Saving, move |dir, _| {
                let saved = receive
                    .recv()
                    .map_err(|_| io::Error::other("Flight ended"))??;
                publish(dir, Some(saved))
            });
        } else {
            let s = flight.origin.as_ref().ok_or("No flight in progress")?;
            self.save(Some(Arc::new(s.preview((*flight.run).clone()))));
        }
        Ok(())
    }
}

impl Mission {
    pub(super) fn from_world(
        origin: Arc<Session>,
        realtime: bool,
        resumed: bool,
    ) -> Result<Self, &'static str> {
        let mut session = (*origin).clone();
        if session.run().suspended {
            session.command(Command::Suspend(false));
        }
        let mut m = Self::from_run(session.run().clone());
        m.origin = Some(origin);
        m.resumed = resumed;
        if realtime {
            m.worker = Some(
                Worker::<Session>::try_start(&m.run, session)
                    .map_err(|_| "Could not start physics")?,
            );
        }
        Ok(m)
    }
    pub fn world_error(&mut self, message: &'static str) {
        self.files.notice = Notice::Error(message)
    }
}

#[cfg(test)]
#[path = "world_tests.rs"]
mod tests;
