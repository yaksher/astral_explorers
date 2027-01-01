//! A complete live session at one committed boundary. The journal cursor
//! and acknowledgements belong to the enclosing LAN messages.
use super::{PILOTS, Request, Session, Sticks, Warp, wire::invalid};
use crate::{
    checkpoint::{checksum, checksum_update},
    craft::catalogue_stamp,
    recording::{IMPORTED_MODEL, STOCK_MODEL},
};
use bincode::Options;
use std::io::{self, BufWriter, Write};

const TAG: &[u8; 4] = b"ALC\x0d";
const HEADER: usize = 13;
const TRAILER: usize = 4;
pub(super) const MAX_BYTES: usize = 256 * 1024 * 1024;

fn header(imported: bool) -> [u8; HEADER] {
    let model = if imported {
        IMPORTED_MODEL
    } else {
        STOCK_MODEL
    };
    let mut header = [0; HEADER];
    header[..4].copy_from_slice(TAG);
    header[4..8].copy_from_slice(&model.to_le_bytes());
    header[8..12].copy_from_slice(&catalogue_stamp(imported).to_le_bytes());
    header[12] = u8::from(imported);
    header
}

pub(super) fn encode(session: &Session) -> io::Result<Vec<u8>> {
    encode_with_digest(session).map(|(bytes, _)| bytes)
}

// A bincode size limit walks the entire fleet before writing the first
// byte. Enforce the same bound on the destination while writing once.
struct Bounded<const LIMIT: usize>(Vec<u8>);

impl<const LIMIT: usize> Write for Bounded<LIMIT> {
    #[inline]
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.write_all(bytes)?;
        Ok(bytes.len())
    }

    #[inline]
    fn write_all(&mut self, bytes: &[u8]) -> io::Result<()> {
        if bytes.len() > LIMIT - self.0.len() {
            return Err(invalid());
        }
        self.0.extend_from_slice(bytes);
        Ok(())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

pub(super) fn encode_with_digest(session: &Session) -> io::Result<(Vec<u8>, u32)> {
    let mut out = Bounded::<{ MAX_BYTES - TRAILER }>(Vec::with_capacity(16 * 1024));
    out.write_all(&header(session.world().uses_imported_parts()))?;
    bincode::DefaultOptions::new()
        .serialize_into(&mut out, session)
        .map_err(|_| invalid())?;
    let Bounded(mut bytes) = out;
    let digest = checksum(&bytes);
    bytes.extend(digest.to_le_bytes());
    Ok((bytes, digest))
}

pub(super) fn decode(bytes: &[u8]) -> io::Result<Session> {
    if !(HEADER + TRAILER..=MAX_BYTES).contains(&bytes.len()) {
        return Err(invalid());
    }
    let (bytes, expected) = bytes.split_at(bytes.len() - TRAILER);
    let (prefix, payload) = bytes.split_at(HEADER);
    let imported = match prefix[12] {
        0 => false,
        1 => true,
        _ => return Err(invalid()),
    };
    if prefix != header(imported) || checksum(bytes).to_le_bytes() != expected {
        return Err(invalid());
    }
    let session: Session = bincode::DefaultOptions::new()
        .with_limit(payload.len() as u64)
        .deserialize(payload)
        .map_err(|_| invalid())?;
    if !valid(&session) || session.world().uses_imported_parts() != imported {
        return Err(invalid());
    }
    Ok(session)
}

fn valid(session: &Session) -> bool {
    let run = &session.run;
    let world = session.world();
    let stations = session.seats.len();
    if !(1..=PILOTS).contains(&stations)
        || session.active == 0
        || session.active >> stations != 0
        || session.vehicles.len() != world.ships().count()
        || run.suspended
        || run.sticks != Sticks::default()
        || world.eva().is_some()
        || run.stop.is_some_and(|(_, ticks)| ticks == 0)
        || matches!(run.warp(), Warp::Manual(Some((mode, index))) if index >= mode.rates().len())
        || matches!(run.warp(), Warp::ToNode(time) if !time.is_finite() || time <= world.time)
    {
        return false;
    }
    for (id, seat) in session.seats.iter().enumerate() {
        let Sticks {
            pitch,
            yaw,
            roll,
            throttle,
            translation,
            analog,
        } = seat.sticks;
        if seat.term == 0
            || session
                .vehicles
                .get(seat.ship)
                .is_none_or(|v| v.owner != id)
            || match seat.target {
                None => stations != 1,
                Some(target) => target >= stations || target == id,
            }
            || [pitch, yaw, roll, throttle]
                .iter()
                .chain(&translation)
                .any(|axis| !(-1..=1).contains(axis))
            || analog.contains(&i8::MIN)
        {
            return false;
        }
    }
    if session.vehicles.iter().any(|vehicle| {
        vehicle.owner >= stations
            || vehicle.id >= session.next_id
            || !(0.0..=world.time).contains(&vehicle.launched)
    }) || session
        .vehicles
        .windows(2)
        .any(|pair| pair[0].id >= pair[1].id)
    {
        return false;
    }
    if let Some(vote) = session.vote {
        let piloting = session.piloting();
        if vote.proposer >= stations
            || vote.agreed & (1 << vote.proposer) == 0
            || vote.agreed & !piloting != 0
            || vote.agreed == piloting
            || match vote.request {
                Request::Rate(mode, index) => index == 0 || index >= mode.rates().len(),
                Request::Node(time) => !time.is_finite() || time <= world.time,
            }
        {
            return false;
        }
    }
    true
}

struct Digest {
    crc: u32,
    bytes: usize,
}

impl Write for Digest {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.crc = checksum_update(self.crc, bytes);
        self.bytes += bytes.len();
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Match the checksum of a checkpoint without allocating the full payload.
/// Timing and disposable solver scratch are excluded by the shared serializer.
pub(super) fn digest(session: &Session) -> u32 {
    fingerprint(session).0
}

/// Reuse the digest pass to size the prediction history as ships come and go.
pub(super) fn fingerprint(session: &Session) -> (u32, usize) {
    let mut out = BufWriter::new(Digest {
        crc: u32::MAX,
        bytes: 0,
    });
    out.write_all(&header(session.world().uses_imported_parts()))
        .expect("checksum writer cannot fail");
    bincode::DefaultOptions::new()
        .serialize_into(&mut out, session)
        .expect("live fleet has a flat checkpoint layout");
    out.flush().expect("checksum writer cannot fail");
    let state = out.get_ref();
    (!state.crc, state.bytes + TRAILER)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        control::program::Program,
        craft::Craft,
        flight::{DockState, Site},
        pilot::{
            Command, WarpMode,
            multiplayer::{Input, Order},
        },
    };

    #[test]
    fn t10_checkpoint_output_limit_refuses_partial_writes() {
        let mut out = Bounded::<5>(Vec::with_capacity(16));
        assert_eq!(out.write(&[1, 2]).unwrap(), 2);
        assert!(out.write_all(&[3, 4, 5, 6]).is_err());
        assert_eq!(out.0, [1, 2]);
        out.write_all(&[3, 4, 5]).unwrap();
        out.write_all(&[]).unwrap();
        assert!(out.write(&[6]).is_err());
        assert_eq!(out.0, [1, 2, 3, 4, 5]);
    }

    fn edge(session: &Session, pilot: usize, cmd: Command) -> Order {
        Order {
            seen: session.brief(pilot).unwrap().seen,
            sequence: session.seats[pilot].sequence + 1,
            input: Input::Flight(cmd),
        }
    }

    fn pair(craft: &Craft) -> Session {
        let mut live = Session::new(craft, Site::Orbit).unwrap();
        live.join(craft, Site::Orbit).unwrap();
        live
    }

    #[track_caller]
    fn assert_same(session: &Session, expected: &[u8]) {
        let (actual, digest) = encode_with_digest(session).unwrap();
        assert_eq!(fingerprint(session), (digest, actual.len()));
        let difference = actual.iter().zip(expected).position(|(a, b)| a != b);
        assert!(
            difference.is_none() && actual.len() == expected.len(),
            "checkpoint differs at {difference:?}, sizes {} and {}",
            actual.len(),
            expected.len()
        );
    }

    #[test]
    fn t10_checkpoint_replays_live_controls_and_vote() {
        let mut live = pair(&Craft::decode("KSP7 0 AaBaDa").unwrap());
        let analog = [-61, 97];
        let input = Command::Sticks(Sticks {
            yaw: 1,
            analog,
            ..Sticks::default()
        });
        let before = digest(&live);
        assert!(live.submit(1, edge(&live, 1, input)));
        assert_ne!(before, digest(&live));
        assert!(live.submit(0, edge(&live, 0, Command::Select(WarpMode::Physics, 2))));
        let next = edge(&live, 1, Command::Select(WarpMode::Physics, 2));
        live.run.timing.record(std::time::Duration::from_millis(1));

        let bytes = encode(&live).unwrap();
        let expected = u32::from_le_bytes(bytes[bytes.len() - TRAILER..].try_into().unwrap());
        assert_eq!(expected, digest(&live));
        let mut restored = decode(&bytes).unwrap();
        let mut cloned = live.clone();
        assert_eq!(restored.seats[1].sticks.analog, analog);
        assert_eq!(restored.seats[1].sequence, live.seats[1].sequence);
        assert_eq!(restored.vote, live.vote);
        assert_eq!(restored.run.timing.steps, 0);
        assert_eq!(digest(&restored), expected);
        assert_eq!(digest(&cloned), expected);
        for session in [&mut live, &mut restored, &mut cloned] {
            assert!(session.submit(1, next.clone()));
            for _ in 0..12 {
                session.advance();
            }
        }
        let bytes = encode(&live).unwrap();
        assert_same(&restored, &bytes);
        assert_same(&cloned, &bytes);
    }

    #[test]
    fn t10_checkpoint_resumes_a_guest_program_through_its_wake() {
        let mut live = pair(&Craft::decode("KSP7 0 AaBaDa").unwrap());
        let command = Command::Program {
            revision: live.brief(1).unwrap().seen.topology,
            code: Program::compile("wait until 0.1\nthrottle = 0.2")
                .unwrap()
                .into(),
        };
        assert!(live.submit(1, edge(&live, 1, command)));
        live.advance();
        assert!(live.seats[1].computer.active());
        assert_eq!(live.world().ship(1).unwrap().throttle, 0.);

        let bytes = encode(&live).unwrap();
        let mut restored = decode(&bytes).unwrap();
        assert_same(&restored, &bytes);
        for session in [&mut live, &mut restored] {
            for _ in 0..12 {
                session.advance();
            }
            assert_eq!(session.world().ship(1).unwrap().throttle, 0.2);
        }
        assert_same(&restored, &encode(&live).unwrap());
    }

    #[test]
    fn t10_checkpoint_continues_after_docking_and_impact() {
        for dock in [false, true] {
            let mut live = pair(&Craft::docking_trainer());
            live.run.sim.docking_fixture();
            if dock {
                for pilot in 0..2 {
                    assert!(
                        live.submit(pilot, edge(&live, pilot, Command::Dock(DockState::Armed)))
                    );
                }
            }
            for _ in 0..750 {
                live.advance();
                if live.world().docked() || live.world().collision_count > 0 {
                    break;
                }
            }
            assert_eq!(live.world().docked(), dock);
            assert!(dock || live.world().collision_count > 0);
            let bytes = encode(&live).unwrap();
            let mut restored = decode(&bytes).unwrap();
            let mut cloned = live.clone();
            assert_same(&restored, &bytes);
            assert_same(&cloned, &bytes);
            for session in [&mut live, &mut restored, &mut cloned] {
                if dock {
                    assert!(session.submit(1, edge(session, 1, Command::Dock(DockState::Release))));
                }
                for _ in 0..12 {
                    session.advance();
                }
                assert!(!session.world().docked());
            }
            let bytes = encode(&live).unwrap();
            assert_same(&restored, &bytes);
            assert_same(&cloned, &bytes);
        }
    }

    #[test]
    fn t10_checkpoint_keeps_a_pressure_handoff_without_a_second_onset() {
        let mut live = Session::new(&Craft::decode("KSP7 0 AaBaDa").unwrap(), Site::Orbit).unwrap();
        live.run.sim = crate::flight::Flight::unloading_rim_fixture();
        let before = live.world().last_collision.unwrap();
        let bytes = encode(&live).unwrap();
        let mut restored = decode(&bytes).unwrap();
        assert_same(&restored, &bytes);
        for session in [&mut live, &mut restored] {
            session.advance();
            let hit = session.world().last_collision.unwrap();
            assert!(session.world().collision_starts().is_empty());
            assert_eq!(session.world().collision_count, 1);
            assert_eq!(hit.time, before.time);
            assert!((hit.impulse - before.impulse).len() > 30.);
        }
        assert_same(&restored, &encode(&live).unwrap());
    }

    #[test]
    fn t10_checkpoint_preserves_stack_separator_release() {
        let craft = Craft::decode("KSP21 0 0 AaBa~0305a[1.25:35:145]Ba").unwrap();
        let mut live = pair(&craft);
        let mut restored = decode(&encode(&live).unwrap()).unwrap();
        for session in [&mut live, &mut restored] {
            assert!(session.submit(0, edge(session, 0, Command::Stage)));
            session.advance();
            let debris = session.world().debris();
            assert_eq!(debris.len(), 1);
            let ring = debris[0].instances()[0].hardware();
            assert_eq!((ring.ejection_energy, ring.mount_strength), (3500., 1.45));
        }
        assert_same(&restored, &encode(&live).unwrap());
    }

    #[test]
    fn t10_checkpoint_resumes_a_tapered_weld() {
        let craft = Craft::decode(include_str!("../../examples/tapered-weld.craft").trim())
            .unwrap()
            .with_welds(vec![[1, 4]])
            .unwrap();
        assert_eq!(craft.welds(), [[1, 4]]);
        let mut live = pair(&craft);
        live.advance();
        let bytes = encode(&live).unwrap();
        let mut restored = decode(&bytes).unwrap();
        assert_same(&restored, &bytes);

        let start = live.world().time;
        for session in [&mut live, &mut restored] {
            for _ in 0..12 {
                session.advance();
            }
            assert!(session.world().time > start);
        }
        assert_same(&restored, &encode(&live).unwrap());
    }

    #[test]
    fn t10_checkpoint_resumes_cold_and_spooling_wren() {
        let craft = Craft::decode(include_str!("../../examples/wren-trainer.craft")).unwrap();
        let mut live = Session::new(&craft, Site::Apron).unwrap();
        assert_eq!(live.world().engine_response(0), Some(0.));
        let mut cold = decode(&encode(&live).unwrap()).unwrap();
        for session in [&mut live, &mut cold] {
            for cmd in [Command::Throttle(1.), Command::Stage] {
                assert!(session.submit(0, edge(session, 0, cmd)));
            }
            for _ in 0..12 {
                session.advance();
            }
            assert!(session.world().engine_output(0) > 0.);
            let drive = session.world().engine_response(0).unwrap();
            assert!(drive > 0. && drive < 1.);
        }
        let bytes = encode(&live).unwrap();
        assert_same(&cold, &bytes);
        let mut hot = decode(&bytes).unwrap();
        assert_same(&hot, &bytes);
        for session in [&mut live, &mut hot] {
            for _ in 0..24 {
                session.advance();
            }
        }
        assert_same(&hot, &encode(&live).unwrap());
    }

    #[test]
    fn t10_checkpoint_rejects_corruption_and_invalid_authority() {
        let mut live = pair(&Craft::decode("KSP7 0 AaBaDa").unwrap());
        let bytes = encode(&live).unwrap();
        assert!(decode(&bytes[..bytes.len() - 1]).is_err());
        let mut corrupt = bytes.clone();
        corrupt[HEADER] ^= 0b1000_0000;
        assert!(decode(&corrupt).is_err());
        assert_eq!(&bytes[..4], b"ALC\x0d");
        for previous in [10, 11, 12] {
            let mut stale = bytes[..bytes.len() - TRAILER].to_vec();
            stale[3] = previous;
            stale.extend(checksum(&stale).to_le_bytes());
            assert!(decode(&stale).is_err());
        }
        for previous in [461_u32, 462, 463, 464] {
            let mut stale = bytes[..bytes.len() - TRAILER].to_vec();
            stale[4..8].copy_from_slice(&previous.to_le_bytes());
            stale.extend(checksum(&stale).to_le_bytes());
            assert!(decode(&stale).is_err());
        }
        for offset in [0, 4, 8] {
            let mut incompatible = bytes[..bytes.len() - TRAILER].to_vec();
            incompatible[offset] ^= 1;
            incompatible.extend(checksum(&incompatible).to_le_bytes());
            assert!(decode(&incompatible).is_err());
        }
        let mut trailing = bytes[..bytes.len() - TRAILER].to_vec();
        trailing.push(0);
        trailing.extend(checksum(&trailing).to_le_bytes());
        assert!(decode(&trailing).is_err());
        live.seats[1].ship = usize::MAX;
        assert!(decode(&encode(&live).unwrap()).is_err());
    }
}
