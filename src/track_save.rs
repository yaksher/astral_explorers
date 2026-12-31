//! KTS v1 wraps one KTR track record at a neutral, paused input boundary.
//! Keep the view and link choices. Leases and pending commands belong
//! exclusively to the worker that issued them.
use super::{Lane, Target, TrackCamera, Trial, slalom};
use astral_explorers::{checkpoint::CheckpointStore, flight::road::Road};
use std::{io, path::Path};

const TAG: &[u8; 4] = b"KTS\x01";
const HEADER: usize = 4 + 2 + 8 + 8 + 4 + 4;
const LIMIT: usize = 64 * 1024;

pub(super) struct Restored {
    pub lane: Lane,
    pub trial: Trial,
    pub camera: TrackCamera,
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "incompatible test track checkpoint",
    )
}

pub(super) fn encode(trial: &Trial, camera: TrackCamera) -> io::Result<Vec<u8>> {
    if !trial.suspended || trial.blocked || trial.control != Default::default() {
        return Err(invalid());
    }
    let road = trial.world.checkpoint().map_err(|_| invalid())?;
    if road.len() > LIMIT - HEADER {
        return Err(invalid());
    }
    let mut bytes = Vec::with_capacity(HEADER + road.len());
    bytes.extend_from_slice(TAG);
    bytes.push(match trial.target {
        Target::Both => 0,
        Target::Amber => 1,
        Target::Blue => 2,
    });
    let [lead, peer] = trial
        .ports
        .each_ref()
        .map(|p| u8::from(p.lease().is_some()));
    bytes.push(lead | peer << 1);
    let (yaw, elevation, zoom) = camera.angles();
    bytes.extend_from_slice(&yaw.to_le_bytes());
    bytes.extend_from_slice(&elevation.to_le_bytes());
    bytes.extend_from_slice(&zoom.to_le_bytes());
    bytes.extend_from_slice(&(road.len() as u32).to_le_bytes());
    bytes.extend_from_slice(&road);
    Ok(bytes)
}

fn decode(bytes: &[u8], session: u64) -> io::Result<Restored> {
    let (header, road) = bytes.split_at_checked(HEADER).ok_or_else(invalid)?;
    if &header[..4] != TAG
        || bytes.len() > LIMIT
        || road.len() != u32::from_le_bytes(header[26..30].try_into().unwrap()) as usize
    {
        return Err(invalid());
    }
    let target = match header[4] {
        0 => Target::Both,
        1 => Target::Amber,
        2 => Target::Blue,
        _ => return Err(invalid()),
    };
    let mask = header[5];
    let links = [mask & 1 != 0, mask & 2 != 0];
    if mask > 3 || (0..2).any(|i| links[i] && !target.includes(i)) {
        return Err(invalid());
    }
    let camera = TrackCamera::restore(
        f64::from_le_bytes(header[6..14].try_into().unwrap()),
        f64::from_le_bytes(header[14..22].try_into().unwrap()),
        f32::from_le_bytes(header[22..26].try_into().unwrap()),
    )
    .ok_or_else(invalid)?;
    let road = Road::from_checkpoint(road).map_err(|_| invalid())?;
    let lane = match (road.partner().is_some(), road.lane()) {
        (true, 0.) => Lane::Paired,
        (false, 0.) => Lane::Steps,
        (false, 7.) => Lane::Ramp,
        (false, -7.) => Lane::Slick,
        (false, slalom::LANE) => Lane::Slalom,
        _ => return Err(invalid()),
    };
    if lane != Lane::Paired && (target != Target::Both || links[1]) {
        return Err(invalid());
    }
    let mut trial = Trial::at_boundary(road, session, target, links, true);
    // KTS stores the physical run and camera, not a history of gate crossings.
    // Never infer a split or grant a fresh timer at the saved position.
    if lane == Lane::Slalom {
        trial.slalom = Some(slalom::Run {
            phase: slalom::Phase::Practice,
            ..Default::default()
        });
    }
    Ok(Restored {
        lane,
        trial,
        camera,
    })
}

pub(super) fn publish(dir: &Path, bytes: &[u8]) -> io::Result<u64> {
    CheckpointStore::open(dir)?.publish(LIMIT, bytes, |data| decode(data, 0).map(drop))
}

pub(super) fn load(dir: &Path, session: u64) -> io::Result<(u64, Restored)> {
    CheckpointStore::open_existing(dir)?.restore(LIMIT, |bytes| decode(bytes, session))
}

#[cfg(test)]
mod tests {
    use super::super::{Command, Input, Pedal, Simulation, captured_trial};
    use super::*;
    use astral_explorers::control::authority::{Order, Rejection};

    #[test]
    fn t09_fresh_worker_keeps_the_view_and_neutralizes_old_authority() {
        let camera = TrackCamera::restore(-1.7, 0.51, 1.9).unwrap();
        for lane in [Lane::Steps, Lane::Ramp, Lane::Slick, Lane::Paired] {
            let mut trial = captured_trial(0.5, lane).unwrap();
            let i = usize::from(lane == Lane::Paired);
            let target = if i == 1 { Target::Blue } else { Target::Both };
            let go = Input {
                pedal: Pedal::Reverse,
                steering: 1,
            };
            trial.route(go, Some(target), trial.world.revisions());
            assert!(!trial.tick());
            let stale = trial.ports[i].lease().unwrap();
            assert!(encode(&trial, camera).is_err());
            trial.command(Command::Suspend(true));
            let snapshot = encode(&trial, camera).unwrap();
            let restored = decode(&snapshot, 2).unwrap();
            assert_eq!(restored.lane, lane);
            assert_eq!(restored.camera.angles(), camera.angles());
            let mut next = restored.trial;
            assert!(!next.running());
            assert_eq!(encode(&next, restored.camera).unwrap(), snapshot);
            let boundary = trial.world.control_tick();
            assert_eq!(next.ports[i].boundary(), boundary);
            assert_eq!(
                next.ports[i].submit(
                    super::super::PILOT,
                    Order {
                        lease: stale,
                        sequence: 198,
                        effective: boundary,
                        demand: go
                    }
                ),
                Err(Rejection::WrongTarget)
            );
            for run in [&mut trial, &mut next] {
                run.command(Command::Suspend(false));
                assert!(!run.tick());
                run.route(go, None, run.world.revisions());
                for _ in 0..12 {
                    assert!(!run.tick());
                }
            }
            assert_eq!(
                trial.world.checkpoint().unwrap(),
                next.world.checkpoint().unwrap()
            );
        }
    }

    #[test]
    fn t09_a_selected_rover_can_still_be_disconnected_after_reload() {
        let mut trial = captured_trial(8.6, Lane::Paired).unwrap();
        trial.command(Command::Suspend(true));
        assert_eq!(trial.display().links, [false; 2]);
        let bytes = encode(&trial, TrackCamera::default()).unwrap();
        let mut next = decode(&bytes, 23).unwrap().trial;
        assert!(next.target == Target::Both);
        assert_eq!(next.display().links, [false; 2]);
        assert_eq!(next.world.impact_cursor(), trial.world.impact_cursor());
        let revisions = next.world.revisions();
        assert_eq!(revisions, [1; 2]);
        next.command(Command::Suspend(false));
        next.route(Input::default(), Some(Target::Blue), revisions);
        assert_eq!(next.display().links, [false, true]);
        assert_eq!(next.ports[1].topology(), revisions[1]);
        assert_eq!(next.ports[1].boundary(), 516);
    }

    #[test]
    fn t09_track_header_rejects_invalid_camera_links_and_lengths() {
        let mut trial = Trial::new(Lane::Steps, 1);
        trial.command(Command::Suspend(true));
        let original = encode(&trial, TrackCamera::default()).unwrap();
        for i in 0..=HEADER {
            assert!(decode(&original[..i], 2).is_err());
        }
        for (offset, value) in [(3, 2), (4, 1), (4, 9), (5, 3), (5, 255), (26, 0)] {
            let mut bytes = original.clone();
            bytes[offset] = value;
            assert!(decode(&bytes, 2).is_err());
        }
        for (offset, value) in [(6, f64::NAN), (14, 2.0)] {
            let mut bytes = original.clone();
            bytes[offset..offset + 8].copy_from_slice(&value.to_le_bytes());
            assert!(decode(&bytes, 2).is_err());
        }
        let mut bytes = original.clone();
        bytes[22..26].copy_from_slice(&0_f32.to_le_bytes());
        assert!(decode(&bytes, 2).is_err());
        let mut bytes = original.clone();
        let units = b"m |kg|s |rad";
        let at = bytes
            .windows(units.len())
            .position(|window| window == units)
            .unwrap();
        bytes[at..at + 2].copy_from_slice(b"cm");
        assert!(decode(&bytes, 2).is_err());
        trial.blocked = true;
        assert!(encode(&trial, TrackCamera::default()).is_err());
    }

    #[test]
    fn paused_slalom_preserves_progress_but_reloading_requires_a_fresh_start() {
        use super::super::slalom::{Phase, demonstration};
        let mut trial = demonstration(5.).unwrap();
        trial.command(Command::Suspend(true));
        assert!(!trial.running());
        let paused = trial.display();
        assert_eq!(paused.slalom.unwrap().next, 1);
        let mut frame = paused;
        for _ in 0..20 {
            trial.publish(&mut frame);
            assert_eq!(frame.slalom, paused.slalom);
        }
        let camera = TrackCamera::for_track(true);
        let bytes = encode(&trial, camera).unwrap();
        let mut restored = decode(&bytes, 2).unwrap();
        assert_eq!(restored.lane, Lane::Slalom);
        assert_eq!(restored.trial.display().data, paused.data);
        assert_eq!(encode(&restored.trial, restored.camera).unwrap(), bytes);
        restored.trial.command(Command::Suspend(false));
        trial.command(Command::Suspend(false));
        for run in [&mut trial, &mut restored.trial] {
            assert!(run.running());
            assert!(!run.tick());
        }
        assert_eq!(
            trial.slalom.unwrap().ticks,
            paused.slalom.unwrap().ticks + 1
        );
        assert_eq!(restored.trial.display().data, trial.display().data);
        assert_eq!(restored.trial.slalom.unwrap().phase, Phase::Practice);
        assert_eq!(restored.trial.slalom.unwrap().ticks, 0);
    }
}
