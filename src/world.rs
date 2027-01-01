//! Keep the committed world while a pilot flies a private copy. A return
//! waits for the writer's FIFO checkpoint and an atomic disk publication.
use super::*;
use crate::checkpoint_jobs::{Files, Notice};
use astral_explorers::{
    checkpoint::CheckpointStore,
    recording::{self, Edit},
};
use std::{
    fs, io,
    path::Path,
    sync::{Arc, Weak, mpsc},
};

type Parked = Option<Arc<Session>>;
#[path = "contracts.rs"]
mod contracts;
#[path = "station_time.rs"]
mod station_time;

const MAGIC: &[u8; 4] = b"KMW\x1d";
const LIMIT: usize = recording::MAX_SNAPSHOT_BYTES + MAGIC.len() + 2 + contracts::MAX_BYTES;

#[derive(Default)]
struct Generation {
    parked: Parked,
    missions: contracts::Log,
}

impl Generation {
    fn encode(&self) -> io::Result<Vec<u8>> {
        let mut bytes = MAGIC.to_vec();
        let log = self.missions.encode()?;
        bytes.extend((log.len() as u16).to_le_bytes());
        bytes.extend(log);
        if let Some(s) = &self.parked {
            bytes.extend(s.snapshot().map_err(|_| invalid())?);
        }
        Ok(bytes)
    }
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "Invalid persistent world")
}

// Reset publishes an empty generation. The manual save stays independent.
fn decode(bytes: &[u8]) -> io::Result<Generation> {
    let data = bytes.strip_prefix(MAGIC).ok_or_else(invalid)?;
    let (size, data) = data.split_first_chunk::<2>().ok_or_else(invalid)?;
    let size = usize::from(u16::from_le_bytes(*size));
    if size > contracts::MAX_BYTES {
        return Err(invalid());
    }
    let (log, data) = data.split_at_checked(size).ok_or_else(invalid)?;
    let missions = contracts::Log::decode(log)?;
    let parked = if data.is_empty() {
        // A player can accept the first assignment before the first launch.
        if missions.completed() != 0 || missions.attempts() != 0 {
            return Err(invalid());
        }
        None
    } else {
        let s = Session::from_snapshot(data).map_err(|_| invalid())?;
        if s.practice_craft().is_some() || !s.run().sim.can_edit_fleet() {
            return Err(invalid());
        }
        Some(Arc::new(s))
    };
    Ok(Generation { parked, missions })
}
fn publish(dir: &Path, next: Generation) -> io::Result<Generation> {
    let bytes = next.encode()?;
    CheckpointStore::open(dir)?.publish(LIMIT, &bytes, |b| decode(b).map(drop))?;
    Ok(next)
}
fn restore(dir: &Path) -> io::Result<Generation> {
    CheckpointStore::open_existing(dir)?
        .restore(LIMIT, decode)
        .map(|(_, world)| world)
}

// The first slot lives at the model root. Named siblings each have their own
// checkpoint writer, two generations and independent manual flight save.
const HOME: &str = "Home";
const PREFIX: &str = "world-";

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 48
        && name.trim() == name
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b' ' | b'-' | b'_'))
}

fn present(dir: &Path) -> io::Result<bool> {
    Ok(dir.join("0.kms").try_exists()? || dir.join("1.kms").try_exists()?)
}

fn create(dir: &Path) -> io::Result<Generation> {
    let mut store = CheckpointStore::open(dir)?;
    // Recheck under the writer lock. Even a damaged slot is never a new world.
    if present(dir)? {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    let empty = Generation::default();
    store.publish(LIMIT, &empty.encode()?, |b| decode(b).map(drop))?;
    Ok(empty)
}

pub(crate) struct World {
    pub parked: Parked,
    pub missions: contracts::Log,
    pub briefing: Option<usize>,
    // A private launch capability. A manual save can reproduce every byte
    // of the session, but it cannot restore this allocation's identity.
    attempt: Weak<Session>,
    tracking_clock: Option<station_time::Clock>,
    files: Files<Generation>,
    pub persistent: bool,
    name: String,
}
impl Default for World {
    fn default() -> Self {
        Self {
            parked: None,
            missions: Default::default(),
            briefing: None,
            attempt: Weak::new(),
            tracking_clock: None,
            files: Files::new(format!(
                "World/v29/model{}",
                astral_explorers::recording::STOCK_MODEL
            )),
            persistent: false,
            name: HOME.into(),
        }
    }
}
impl World {
    pub fn name(&self) -> &str {
        &self.name
    }

    fn root(&self) -> Result<&Path, &'static str> {
        let dir = self
            .files
            .dir
            .as_deref()
            .ok_or("No home folder for saves")?;
        if self.name == HOME {
            Ok(dir)
        } else {
            dir.parent().ok_or("World folder unavailable")
        }
    }

    pub fn names(&self) -> Result<Vec<String>, &'static str> {
        let root = self.root()?;
        let error = "Could not read the world folder";
        let entries = match fs::read_dir(root) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(_) => return Err(error),
        };
        let mut names = Vec::new();
        if present(root).map_err(|_| error)? {
            names.push(HOME.to_owned());
        }
        for entry in entries {
            let entry = entry.map_err(|_| error)?;
            if let Some(name) = entry
                .file_name()
                .to_str()
                .and_then(|n| n.strip_prefix(PREFIX))
                && valid_name(name)
                && !name.eq_ignore_ascii_case(HOME)
                && entry.file_type().map_err(|_| error)?.is_dir()
                && present(&entry.path()).map_err(|_| error)?
            {
                names.push(name.to_owned());
            }
        }
        names.sort_by_cached_key(|name| name.to_ascii_lowercase());
        Ok(names)
    }

    // Open into a candidate. The menu switches worlds only after poll succeeds.
    pub fn select(&self, name: &str, new: bool) -> Result<Self, &'static str> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Enter a world name");
        }
        if !valid_name(name) {
            return Err("Use letters, numbers, spaces, dashes or underscores");
        }
        let mut slot = Self {
            persistent: true,
            ..Self::default()
        };
        let mut dir = self.root()?.to_owned();
        if !name.eq_ignore_ascii_case(HOME) {
            slot.name = name.to_owned();
            dir.push(format!("{PREFIX}{name}"));
            if dir.is_symlink() {
                return Err("World folder unavailable");
            }
        }
        slot.files.dir = Some(dir);
        if new {
            slot.files.start(Notice::Saving, |dir, _| create(dir));
        } else {
            slot.files.start(Notice::Loading, |dir, _| restore(dir));
        }
        Ok(slot)
    }

    fn fly(
        &self,
        origin: Arc<Session>,
        realtime: bool,
        resumed: bool,
    ) -> Result<Mission, &'static str> {
        let mut flight = Mission::from_origin(origin, realtime, resumed)?;
        if self.name != HOME
            && let Some(dir) = &mut flight.files.dir
        {
            dir.push(format!("{PREFIX}{}", self.name));
        }
        Ok(flight)
    }

    pub fn busy(&self) -> bool {
        self.files.notice.busy()
    }
    pub fn progress(&self) -> &'static str {
        if self.files.notice == Notice::Loading {
            "Loading world..."
        } else {
            "Saving world..."
        }
    }
    pub fn poll(&mut self) -> Result<bool, &'static str> {
        let saving = self.files.notice == Notice::Saving;
        if let Some(change) = self.files.poll() {
            match change {
                Ok(next) => {
                    self.parked = next.parked;
                    self.missions = next.missions;
                    self.attempt = Weak::new();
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
        &mut self,
        editor: &Editor,
        from: Departure,
        realtime: bool,
    ) -> Result<Mission, &'static str> {
        if matches!(
            from,
            Departure::Rendezvous | Departure::Splash | Departure::Meteors | Departure::Asteroids
        ) {
            return Mission::depart(editor, from, realtime);
        }
        let name = editor.design_name().to_owned();
        let start = match from {
            Departure::Orbit(body) => Start::Orbit(body),
            Departure::Boarding => Start::Boarding,
            Departure::Runway => Start::Runway,
            _ => Mission::pad_start(editor),
        };
        let eligible = realtime && self.persistent && self.missions.eligible(&start);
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
        let origin = Arc::new(next);
        let flight = self.fly(origin.clone(), realtime, false)?;
        self.attempt = if eligible {
            Arc::downgrade(&origin)
        } else {
            Weak::new()
        };
        Ok(flight)
    }
    fn edited(&self, change: Edit) -> Result<Arc<Session>, &'static str> {
        let mut s = (**self.parked.as_ref().ok_or("Empty world")?).clone();
        s.edit(change)?;
        Ok(Arc::new(s))
    }
    pub fn pilot(&self, i: usize, realtime: bool) -> Result<Mission, &'static str> {
        self.fly(self.edited(Edit::Pilot(i))?, realtime, true)
    }
    pub fn edit(&mut self, change: Edit) -> Result<(), &'static str> {
        let next = self.edited(change)?;
        self.save(Some(next));
        Ok(())
    }
    pub fn save(&mut self, next: Parked) {
        let missions = if next.is_none() {
            contracts::Log::default()
        } else {
            self.missions.clone()
        };
        self.commit(Generation {
            parked: next,
            missions,
        });
    }
    fn commit(&mut self, next: Generation) {
        if self.persistent {
            self.files
                .start(Notice::Saving, move |dir, _| publish(dir, next));
        } else {
            self.parked = next.parked;
            self.missions = next.missions;
        }
    }
    pub fn accept(&mut self, index: usize) -> Result<(), &'static str> {
        if !self.persistent || self.busy() || self.tracking_clock.is_some() {
            return Err("Wait for the world save to finish");
        }
        let mut missions = self.missions.clone();
        missions.accept(index)?;
        self.commit(Generation {
            parked: self.parked.clone(),
            missions,
        });
        Ok(())
    }
    pub fn park(&mut self, flight: &Mission) -> Result<(), &'static str> {
        if self.busy() {
            return Err("Wait for the world save to finish");
        }
        if flight.network.is_some() {
            return Err("Multiplayer flights stay with the host");
        }
        if flight.in_scenario() {
            return Err("Practice flights stay separate from the fleet");
        }
        if let Some(worker) = &flight.worker {
            if !self.persistent {
                return Err("World storage is closed");
            }
            let mut missions = self.missions.clone();
            let eligible = !flight.resumed
                && self.attempt.upgrade().is_some_and(|origin| {
                    flight
                        .origin
                        .as_ref()
                        .is_some_and(|s| Arc::ptr_eq(s, &origin))
                });
            let (send, receive) = mpsc::sync_channel(1);
            worker.send(Writer::Checkpoint(send));
            self.files.start(Notice::Saving, move |dir, _| {
                let saved = receive
                    .recv()
                    .map_err(|_| io::Error::other("Flight ended"))??;
                if eligible {
                    missions.record(&saved)?;
                }
                publish(
                    dir,
                    Generation {
                        parked: Some(saved),
                        missions,
                    },
                )
            });
        } else {
            let s = flight.origin.as_ref().ok_or("No flight in progress")?;
            self.save(Some(Arc::new(s.preview((*flight.run).clone()))));
        }
        Ok(())
    }
}

impl Mission {
    pub(super) fn from_origin(
        origin: Arc<Session>,
        realtime: bool,
        resumed: bool,
    ) -> Result<Self, &'static str> {
        let mut session = (*origin).clone();
        if session.run().suspended {
            session.command(Command::Suspend(false));
        }
        let mut m = Self::from_session(&session);
        m.frame_practice(&origin);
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
