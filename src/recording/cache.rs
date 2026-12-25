//! Disposable checkpoint accelerator. The selected KMS generation and its
//! checked KMR tape remain authoritative. A miss always permits full replay.
use super::{Recording, Session, Vessel, WarpBudget, checksum};
use crate::{
    checkpoint::CheckpointStore,
    pilot::{Run, Warp},
};
use bincode::Options;

// Bump when the serialized state changes independently of the flight model.
// Never interpret an old layout, even if it happens to have the same size.
const TAG: &[u8; 4] = b"KMC\x01";
const LIMIT: usize = 256 * 1024 * 1024;

// Keep the exact canonical recording as a key. Omit its redundant CRC so
// the outer checksum covers the tape contents as well as the state.
fn key(generation: u64, tape: &Recording) -> Option<Vec<u8>> {
    let tape = tape.encode().ok()?;
    let (payload, _) = tape.split_last_chunk::<4>()?;
    let mut key = Vec::with_capacity(TAG.len() + 8 + payload.len());
    key.extend(TAG);
    key.extend(generation.to_le_bytes());
    key.extend(payload);
    Some(key)
}

fn encode(generation: u64, s: &Session) -> Option<Vec<u8>> {
    if !s.run.suspended {
        return None;
    }
    let mut bytes = key(generation, s.recording().ok()?)?;
    let capacity = LIMIT.checked_sub(bytes.len() + 4)?;
    bincode::DefaultOptions::new()
        .with_limit(capacity as u64)
        .serialize_into(&mut bytes, &(&s.run, &s.vessels))
        .ok()?;
    bytes.extend(checksum(&bytes).to_le_bytes());
    Some(bytes)
}

fn decode(generation: u64, tape: &Recording, bytes: &[u8]) -> Option<Session> {
    let (body, crc) = bytes.split_last_chunk::<4>()?;
    if checksum(body).to_le_bytes() != *crc {
        return None;
    }
    let data = body.strip_prefix(key(generation, tape)?.as_slice())?;
    let (run, vessels): (Run, Vec<Vessel>) = bincode::DefaultOptions::new()
        .with_limit(data.len() as u64)
        .deserialize(data)
        .ok()?;
    if !run.suspended
        || matches!(run.warp(), Warp::Manual(Some((mode, i))) if i >= mode.rates().len())
        || vessels.iter().any(|v| {
            super::world::name(&v.name).is_err() || !(0.0..=run.sim.time).contains(&v.launched)
        })
    {
        return None;
    }
    Some(Session {
        run,
        vessels,
        warp_budget: WarpBudget::default(),
        log: Ok(tape.clone()),
    })
}

impl CheckpointStore {
    /// Only call after a successful publication or validated replay, under
    /// the writer lock. A full disk must not invalidate a real save.
    pub fn cache_session(&self, generation: u64, session: &Session) {
        if let Some(bytes) = encode(generation, session)
            && let Err(error) = self.write_cache(generation, &bytes)
        {
            eprintln!("Could not cache checkpoint ({error})");
        }
    }

    /// Always select the generation and validate its recording first.
    pub fn cached_session(&self, generation: u64, tape: &Recording) -> Option<Session> {
        decode(generation, tape, &self.read_cache(generation, LIMIT)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        control::program::Program,
        craft::Craft,
        flight::Body,
        pilot::Command,
        recording::{Edit, Start},
    };

    #[test]
    fn resume_program_and_suit_controllers_at_the_saved_tick() {
        let craft = Craft::decode(include_str!("../../examples/vernier.craft")).unwrap();
        let mut pilot = Session::new(craft, Start::Orbit(Body::Vale)).unwrap();
        pilot.command(Command::Program {
            revision: pilot.run.sim.topology_revision(),
            code: Program::compile(include_str!("../../examples/vernier.pilot"))
                .unwrap()
                .into(),
        });
        pilot.tick();
        assert!(pilot.run.computer().active());
        let boarding = Session::new(Craft::default(), Start::Boarding).unwrap();
        assert!(boarding.run.sim.suit().is_some());
        for mut original in [pilot, boarding] {
            original.command(Command::Suspend(true));
            let tape = original.recording().unwrap();
            let mut restored = decode(1, tape, &encode(1, &original).unwrap()).unwrap();
            let mut replayed = tape.clone().resume().unwrap();
            for s in [&mut restored, &mut replayed] {
                s.command(Command::Suspend(false));
                for _ in 0..60 {
                    s.tick();
                }
                s.command(Command::Suspend(true));
            }
            assert!(encode(2, &restored).unwrap() == encode(2, &replayed).unwrap());
        }
    }

    #[test]
    fn cache_requires_the_same_generation_version_and_exact_tape() {
        let named = |name: &str| {
            let mut s = Session::new(Craft::default(), Start::Pad).unwrap();
            s.edit(Edit::Name(name.into())).unwrap();
            s.command(Command::Suspend(true));
            s
        };
        let a = named("One");
        let b = named("Two");
        let tape = a.recording().unwrap();
        let mut bytes = encode(1, &a).unwrap();
        assert!(decode(1, tape, &bytes).is_some());
        assert!(decode(1, b.recording().unwrap(), &bytes).is_none());
        assert!(decode(3, tape, &bytes).is_none());
        bytes[3] += 1;
        bytes.truncate(bytes.len() - 4);
        bytes.extend(checksum(&bytes).to_le_bytes());
        assert!(decode(1, tape, &bytes).is_none());
    }
}
