//! KTR v1. Capture a completed driving boundary without retaining a history
//! of every command. Rebuild the course and any extra rim contacts before
//! loading KMF, whose pair readings are in registration order.
use super::{DECK_HEIGHT, MountState, Road, TICK, Vehicle};
use crate::{
    airframe::Loads,
    craft::structure::BracketHistory,
    epoch::Epoch,
    flight::{
        Body, Deflection, EARTH_RADIUS, OrbitalState, Vec3,
        mechanism::{
            FrameKey, MotionError,
            MotionError::*,
            motion_checkpoint::{Reader, vector, write},
        },
    },
};

const TAG: &[u8; 4] = b"KTR\x01";
const HEADER_BYTES: usize = 4 + 1 + 3 * 8 + 4;
const VEHICLE_BYTES: usize = 4 * 8 + 4 * (1 + 4 * 8 + 6 * 24);
// Change on edits to the course, installed gear, masses or the order of
// collision pairs. Low 32 bits identify up to eight wheel releases.
const COURSE_REVISION: u64 = 1 << 32;

impl Road {
    /// Next control sample to apply. A restored controller starts here.
    pub fn control_tick(&self) -> u64 {
        self.control_tick
    }

    pub fn impact_cursor(&self) -> u64 {
        self.rig.impact_cursor()
    }

    pub fn lane(&self) -> f64 {
        self.lane
    }

    fn frame(&self) -> Result<OrbitalState, MotionError> {
        let dt = if self.control_tick == 0 { 0. } else { TICK };
        if self.dt != dt || self.control_tick > 1 << 53 {
            return Err(InvalidState);
        }
        if self.partner.is_some() && self.lane != 0. {
            return Err(WrongScene);
        }
        let primary = Body::Earth;
        let epoch = Epoch::ZERO
            .at_tick(self.control_tick, 60)
            .ok_or(InvalidState)?;
        let position = primary
            .rotation()
            .carry(Vec3::Y * (EARTH_RADIUS + DECK_HEIGHT), self.time);
        Ok(OrbitalState {
            primary,
            epoch,
            position,
            velocity: primary.surface_velocity(position),
        })
    }

    fn key(&self, order: u32) -> FrameKey {
        FrameKey {
            id: if self.partner.is_some() {
                u64::MAX
            } else {
                self.lane.to_bits()
            },
            revision: COURSE_REVISION | u64::from(order),
        }
    }

    fn releases(&self) -> u32 {
        // The chassis / own disk pair is installed exactly once, on release.
        // Use its order across both vehicles. No per-tick recorder needed.
        let mut releases = 0;
        let mut shift = 0;
        for [frame, wheel] in self.rig.contact_pairs() {
            for (v, unit) in std::iter::once(&self.lead)
                .chain(self.partner.as_deref())
                .enumerate()
            {
                if frame == unit.rover.frame
                    && let Some(i) = unit.rover.wheels.iter().position(|w| w.disk == wheel)
                {
                    releases |= ((1 + 4 * v + i) as u32) << shift;
                    shift += 4;
                }
            }
        }
        releases
    }

    pub fn checkpoint(&self) -> Result<Vec<u8>, MotionError> {
        let order = self.releases();
        let motion = self.rig.save_motion(self.key(order), self.frame()?)?;
        let mut bytes = Vec::new();
        let length =
            HEADER_BYTES + VEHICLE_BYTES * (1 + usize::from(self.partner.is_some())) + motion.len();
        bytes.try_reserve_exact(length).map_err(|_| Capacity)?;
        bytes.extend_from_slice(TAG);
        bytes.push(self.partner.is_some() as u8);
        write(&mut bytes, &[self.lane, self.time])?;
        bytes.extend_from_slice(&self.control_tick.to_le_bytes());
        bytes.extend_from_slice(&order.to_le_bytes());
        for unit in std::iter::once(&self.lead).chain(self.partner.as_deref()) {
            unit.save(&mut bytes)?;
        }
        bytes.extend_from_slice(&motion);
        debug_assert_eq!(bytes.len(), length);
        Ok(bytes)
    }

    /// Restore privately. No input lease or queued command is recovered
    /// from this file. Issue new authority after validating the whole run.
    pub fn from_checkpoint(bytes: &[u8]) -> Result<Self, MotionError> {
        let mut r = Reader(bytes.strip_prefix(TAG).ok_or(Format)?);
        let paired = r.flag()?;
        let lane = r.value()?;
        let time = r.value()?;
        let tick = u64::from_le_bytes(r.take()?);
        let order = u32::from_le_bytes(r.take()?);
        if lane.abs() > 13. || paired && lane != 0. {
            return Err(WrongScene);
        }
        // Preserve the original binary64 display clock, including the
        // rounding of the repeated additions in drive_units.
        let n = tick as f64;
        let expected = n * TICK;
        if time < 0. || (time - expected).abs() > expected * (n * f64::EPSILON).min(1e-6) {
            return Err(InvalidState);
        }
        let mut road = if paired {
            Self::paired()
        } else {
            Self::new(lane)
        };
        road.control_tick = tick;
        road.time = time;
        road.dt = if tick == 0 { 0. } else { TICK };
        let mut tail = order;
        while tail != 0 {
            let id = ((tail & 15) as usize).checked_sub(1).ok_or(Format)?;
            let unit = match id / 4 {
                0 => &mut road.lead,
                1 => road.partner.as_deref_mut().ok_or(WrongScene)?,
                _ => return Err(Format),
            };
            let i = id % 4;
            if unit.mounts[i].state == MountState::Detached {
                return Err(InvalidState);
            }
            unit.mounts[i].state = MountState::Detached;
            unit.detach(&mut road.rig, i);
            tail >>= 4;
        }
        for v in std::iter::once(&mut road.lead).chain(road.partner.as_deref_mut()) {
            v.load(&mut r)?;
        }
        let frame = road.rig.restore_motion(road.key(order), r.0)?;
        if frame != road.frame()? {
            return Err(InvalidState);
        }
        for v in std::iter::once(&road.lead).chain(road.partner.as_deref()) {
            for (w, m) in v.rover.wheels.iter().zip(&v.mounts) {
                if road.rig.attached(w.drive) == (m.state == MountState::Detached) {
                    return Err(InvalidState);
                }
            }
        }
        Ok(road)
    }
}

impl Vehicle {
    fn save(&self, bytes: &mut Vec<u8>) -> Result<(), MotionError> {
        bytes.extend_from_slice(&self.topology.to_le_bytes());
        write(bytes, &[self.distance, self.work, self.power])?;
        for m in &self.mounts {
            let h = m.history();
            bytes.push(match h.state {
                MountState::Sound => 0,
                MountState::Bent => 1,
                MountState::Disabled => 2,
                MountState::Detached => 3,
            });
            write(bytes, &[h.peak, h.damage, h.dissipated, h.elastic])?;
            for v in [
                h.seam.translation,
                h.seam.rotation,
                h.wall.translation,
                h.wall.rotation,
                h.tail.force,
                h.tail.torque,
            ] {
                vector(bytes, v)?;
            }
        }
        Ok(())
    }

    fn load(&mut self, r: &mut Reader<'_>) -> Result<(), MotionError> {
        self.topology = u64::from_le_bytes(r.take()?);
        self.distance = r.value()?;
        self.work = r.value()?;
        self.power = r.value()?;
        let mut detached = 0;
        for m in &mut self.mounts {
            let state = match r.take()? {
                [0] => MountState::Sound,
                [1] => MountState::Bent,
                [2] => MountState::Disabled,
                [3] => MountState::Detached,
                _ => return Err(Format),
            };
            let peak = r.value()?;
            let damage = r.value()?;
            if (state == MountState::Detached) != (m.state == MountState::Detached)
                || peak < 0.
                || !(0.0..=1. + 1e-12).contains(&damage)
            {
                return Err(InvalidState);
            }
            detached += u64::from(state == MountState::Detached);
            m.restore(BracketHistory {
                state,
                peak,
                damage,
                dissipated: r.value()?,
                elastic: r.value()?,
                seam: Deflection {
                    translation: r.vector()?,
                    rotation: r.vector()?,
                },
                wall: Deflection {
                    translation: r.vector()?,
                    rotation: r.vector()?,
                },
                tail: Loads {
                    force: r.vector()?,
                    torque: r.vector()?,
                },
            });
        }
        if self.distance < 0. || self.topology > detached || (self.topology == 0) != (detached == 0)
        {
            return Err(InvalidState);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flight::road::{Input, InputLog, Pedal};

    const DRIVE: Input = Input {
        pedal: Pedal::Forward,
        steering: 0,
    };

    #[test]
    fn t09_rebuild_the_paired_course_after_both_end_barrier_strikes() {
        let mut reference = Road::paired();
        let mut resumed = None;
        let mut changed = [0; 2];
        for tick in 1..=540 {
            reference.tick(DRIVE).unwrap();
            if let Some(other) = &mut resumed {
                Road::tick(other, DRIVE).unwrap();
                assert_eq!(other.view(), reference.view(), "lead tick {tick}");
                assert_eq!(other.partner(), reference.partner(), "peer tick {tick}");
                assert_eq!(other.impact_cursor(), reference.impact_cursor());
            }
            if tick == 140 || reference.revisions() != changed {
                changed = reference.revisions();
                let bytes = reference.checkpoint().unwrap();
                let other = Road::from_checkpoint(&bytes).unwrap();
                eprintln!(
                    "tick {tick} revisions {changed:?}, release order {:x}, cursor {}, {} bytes",
                    reference.releases(),
                    reference.impact_cursor(),
                    bytes.len()
                );
                assert_eq!(other.checkpoint().unwrap(), bytes);
                resumed = Some(other);
            }
        }
        assert!(changed.iter().all(|&n| n > 0));
        assert_eq!(
            resumed.unwrap().checkpoint().unwrap(),
            reference.checkpoint().unwrap()
        );
    }

    #[test]
    fn t09_track_restore_resumes_effective_log_at_exact_tick() {
        for lane in [-7., 7., 0.] {
            let mut live = Road::new(lane);
            let mut log = InputLog::new(&live);
            let mut saved = Vec::new();
            for i in 0..175 {
                if i == 150 {
                    saved = live.checkpoint().unwrap();
                }
                let drive = (i < 160).then_some(DRIVE);
                log.record(&mut live, [drive, None]).unwrap();
            }
            let mut restored = Road::from_checkpoint(&saved).unwrap();
            assert_eq!(restored.control_tick(), 150);
            log.replay(&mut restored).unwrap();
            assert_eq!(live.checkpoint().unwrap(), restored.checkpoint().unwrap());
        }
    }

    #[test]
    fn t09_reject_ambiguous_or_inconsistent_track_records() {
        let road = Road::new(7.);
        let saved = road.checkpoint().unwrap();
        assert_eq!(Road::from_checkpoint(&saved).unwrap().view(), road.view());
        for end in [0, 3, 10, 24, 32, 800, saved.len() - 1] {
            assert!(Road::from_checkpoint(&saved[..end]).is_err());
        }
        // Wrong version, impossible lane, mismatched clock, invalid release
        // IDs, duplicate wheels, spurious release or unknown bracket state.
        for (index, byte) in [
            (3, 0),
            (4, 1),
            (21, 1),
            (29, 9),
            (29, 0x11),
            (29, 1),
            (65, 4),
        ] {
            let mut bad = saved.clone();
            bad[index] = byte;
            assert!(
                Road::from_checkpoint(&bad).is_err(),
                "byte {index} = {byte}"
            );
        }
        let mut wrong_units = saved;
        let at = wrong_units.windows(5).position(|b| b == b"m |kg").unwrap();
        wrong_units[at..at + 2].copy_from_slice(b"cm");
        assert!(matches!(Road::from_checkpoint(&wrong_units), Err(Units)));
    }
}
