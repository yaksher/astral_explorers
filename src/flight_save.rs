//! KFS v42 stores the suspended session and the pilot's display together.
//! KMS supplies the generation, checksum and atomic rotation.
use super::{Mission, View, instruments::Instruments};
use crate::{
    chart::Chart,
    spatial::{Effects, FlightCamera},
    view_bytes::{Input, Output},
};
use astral_explorers::{
    checkpoint::CheckpointStore,
    flight::Vec3,
    recording::{MAX_SNAPSHOT_BYTES, Session},
};
use std::{io, path::Path, sync::Arc};

#[cfg(test)]
#[path = "flight_save_tests.rs"]
mod tests;
const TAG: &[u8; 4] = b"KFS\x2a";
const VIEW_LIMIT: usize = 256 * 1024;
const HEADER: usize = TAG.len() + 2 * size_of::<u32>();
const LIMIT: usize = HEADER + MAX_SNAPSHOT_BYTES + VIEW_LIMIT;

pub(super) struct Display {
    pub view: View,
    pub camera: FlightCamera,
    pub chart: Chart,
    pub effects: Effects,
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
        m.effects.save_trails(&mut out);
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
        let effects = Effects::load_trails(&mut data, time)?;
        let hud = Instruments::from_flags(data.byte()?)?;
        data.0.is_empty().then_some(Self {
            view,
            camera,
            chart,
            effects,
            hud,
            burn,
            translation_keys,
        })
    }
}

fn invalid() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "incompatible flight checkpoint")
}

pub(super) fn encode(session: &Session, display: &[u8]) -> io::Result<Vec<u8>> {
    if display.len() > VIEW_LIMIT {
        return Err(invalid());
    }
    let snapshot = session.snapshot().map_err(|_| invalid())?;
    let mut bytes = Vec::with_capacity(HEADER + snapshot.len() + display.len());
    bytes.extend(TAG);
    for blob in [snapshot.as_slice(), display] {
        bytes.extend((blob.len() as u32).to_le_bytes());
        bytes.extend_from_slice(blob);
    }
    Ok(bytes)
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

fn decode(bytes: &[u8]) -> io::Result<(Session, Display)> {
    let mut data = bytes.strip_prefix(TAG).ok_or_else(invalid)?;
    let snapshot = blob(&mut data, MAX_SNAPSHOT_BYTES)?;
    let view = blob(&mut data, VIEW_LIMIT)?;
    if !data.is_empty() {
        return Err(invalid());
    }
    let session = Session::from_snapshot(snapshot).map_err(|_| invalid())?;
    let display = Display::read(view, session.run().sim.time).ok_or_else(invalid)?;
    Ok((session, display))
}

pub(super) fn publish(dir: &Path, session: &Session, display: &[u8]) -> io::Result<u64> {
    let bytes = encode(session, display)?;
    CheckpointStore::open(dir)?.publish(LIMIT, &bytes, |b| decode(b).map(drop))
}

pub(super) fn load(dir: &Path) -> io::Result<(u64, Arc<Session>, Display)> {
    let (generation, (session, display)) =
        CheckpointStore::open_existing(dir)?.restore(LIMIT, decode)?;
    Ok((generation, Arc::new(session), display))
}
