//! KFS v15. The command tape reconstructs the solver and pilot. A second
//! record checks the accepted boundary before a private worker takes over.
//! KMS supplies the generation, checksum and atomic rotation.
use super::{Mission, View, instruments::Instruments};
use crate::{
    chart::Chart,
    spatial::FlightCamera,
    view_bytes::{Input, Output},
};
use astral_explorers::{
    checkpoint::CheckpointStore,
    flight::Vec3,
    recording::{self, Recording, Session},
};
use std::{io, path::Path, sync::Arc};

#[path = "flight_state.rs"]
mod state;
#[cfg(test)]
#[path = "flight_save_tests.rs"]
mod tests;
const TAG: &[u8; 4] = b"KFS\x0f";
const LIMIT: usize = recording::MAX_BYTES + 2 * 1024 * 1024;
const VIEW_LIMIT: usize = 256 * 1024;
const STATE_LIMIT: usize = 1024 * 1024;

pub(super) struct Display {
    pub view: View,
    pub camera: FlightCamera,
    pub chart: Chart,
    pub hud: Instruments,
    pub burn: Option<Vec3>,
    pub translation_keys: bool,
}

impl Display {
    pub fn capture(m: &Mission) -> Vec<u8> {
        let mut out = Output::default();
        out.byte(match m.view {
            View::Pilot => 0,
            View::Map => 1,
        });
        out.byte(u8::from(m.translation_keys));
        out.optional(m.burn_vector, Output::vector);
        m.camera.save_pose(&mut out);
        m.chart.save_pose(&mut out);
        out.byte(m.hud.flags());
        out.0
    }

    fn read(bytes: &[u8], time: f64) -> Option<Self> {
        let mut data = Input(bytes);
        let view = match data.byte()? {
            0 => View::Pilot,
            1 => View::Map,
            _ => return None,
        };
        let translation_keys = match data.byte()? {
            0 => false,
            1 => true,
            _ => return None,
        };
        let burn = data.optional(|v| v.vector(2e7))?;
        let camera = FlightCamera::load_pose(&mut data)?;
        let chart = Chart::load_pose(&mut data, time)?;
        let hud = Instruments::from_flags(data.byte()?)?;
        data.0.is_empty().then_some(Self {
            view,
            camera,
            chart,
            hud,
            burn,
            translation_keys,
        })
    }
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "incompatible flight checkpoint")
}

pub(super) fn encode(snapshot: &Session, display: &[u8]) -> io::Result<Vec<u8>> {
    if !snapshot.run().suspended {
        return Err(invalid());
    }
    let tape = snapshot
        .recording()
        .and_then(Recording::encode)
        .map_err(|_| invalid())?;
    let state = state::observed(snapshot.run());
    if state.len() > STATE_LIMIT || display.len() > VIEW_LIMIT {
        return Err(invalid());
    }
    let mut bytes = Vec::with_capacity(16 + tape.len() + state.len() + display.len());
    bytes.extend(TAG);
    for blob in [&tape[..], &state, display] {
        bytes.extend((blob.len() as u32).to_le_bytes());
        bytes.extend(blob);
    }
    Ok(bytes)
}

struct Saved<'a> {
    tape: Recording,
    expected: &'a [u8],
    display: Display,
}

fn blob<'a>(data: &mut &'a [u8], limit: usize) -> io::Result<&'a [u8]> {
    let (word, rest) = data.split_first_chunk::<4>().ok_or_else(invalid)?;
    let n = u32::from_le_bytes(*word) as usize;
    if n > limit {
        return Err(invalid());
    }
    let (field, rest) = rest.split_at_checked(n).ok_or_else(invalid)?;
    *data = rest;
    Ok(field)
}

fn decode(bytes: &[u8]) -> io::Result<Saved<'_>> {
    let mut data = bytes.strip_prefix(TAG).ok_or_else(invalid)?;
    let tape = Recording::decode(blob(&mut data, recording::MAX_BYTES)?).map_err(|_| invalid())?;
    let expected = blob(&mut data, STATE_LIMIT)?;
    let time = f64::from_le_bytes(*expected.first_chunk::<8>().ok_or_else(invalid)?);
    if !time.is_finite() || time < 0. {
        return Err(invalid());
    }
    let display = Display::read(blob(&mut data, VIEW_LIMIT)?, time).ok_or_else(invalid)?;
    if !data.is_empty() {
        return Err(invalid());
    }
    Ok(Saved {
        tape,
        expected,
        display,
    })
}

pub(super) fn publish(dir: &Path, snapshot: &Session, display: &[u8]) -> io::Result<u64> {
    let bytes = encode(snapshot, display)?;
    let mut store = CheckpointStore::open(dir)?;
    let generation = store.publish(LIMIT, &bytes, |b| decode(b).map(drop))?;
    store.cache_session(generation, snapshot);
    Ok(generation)
}

// The cache holds only an immutable, validated end state. Even a warm
// restore must read the latest generation, verify the entire input log,
// compare the accepted state and rebuild the camera and map.
pub(super) fn load(
    dir: &Path,
    cache: Option<Arc<Session>>,
    mut progress: impl FnMut(u32, u32) -> bool,
) -> io::Result<(u64, Arc<Session>, Display)> {
    let store = CheckpointStore::open_existing(dir)?;
    let (generation, bytes) = store.restore(LIMIT, |bytes| Ok(bytes.to_vec()))?;
    let Saved {
        tape,
        expected,
        display,
    } = decode(&bytes)?;
    let total = tape.ticks();
    let cached = cache
        .filter(|s| s.recording() == Ok(&tape))
        .or_else(|| store.cached_session(generation, &tape).map(Arc::new));
    if let Some(snapshot) = cached
        && snapshot.run().suspended
        && state::observed(snapshot.run()) == expected
    {
        return Ok((generation, snapshot, display));
    }
    let snapshot = tape
        .resume_while(|tick| progress(tick, total))
        .map_err(|e| match e {
            recording::Error::Cancelled => io::Error::from(io::ErrorKind::Interrupted),
            _ => invalid(),
        })?;
    if !snapshot.run().suspended || state::observed(snapshot.run()) != expected {
        return Err(invalid());
    }
    store.cache_session(generation, &snapshot);
    Ok((generation, Arc::new(snapshot), display))
}
