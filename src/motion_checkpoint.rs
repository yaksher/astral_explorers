//! Version 5 motion records for a known rigid-body scene. The immutable
//! scene supplies the mass tensors, collision geometry and pair ordering.
//! Preserve each working origin separately from the local accumulator.
use super::{Basis, ContactReading, ImpactId, Mechanism, Origin, Vec3, WaterReading};
#[path = "joint_checkpoint.rs"]
mod joint;
use crate::{
    epoch::Epoch,
    flight::{Body, OrbitalState},
};

/// Logical frame and immutable scene revision. Change the revision whenever
/// members, mass properties, pair order, shapes or materials change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FrameKey {
    pub id: u64,
    pub revision: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionError {
    WrongScene,
    Units,
    Format,
    InvalidState,
    Capacity,
}

use MotionError::*;

// Little endian. The counts fix the record length before any allocation.
// Header, frame ID and revision, counts, primary, epoch, origin, velocity and impact cursor.
const TAG: &[u8; 4] = b"KMF\x05";
// Fixed-width base units for length, mass, time and angle. Velocity,
// impulse, energy and spin use the corresponding derived units.
const UNITS: &[u8] = b"m |kg|s |rad";
const HEADER: usize = 4 + 6 * 8 + 1 + 12 + 2 * 24 + 8 + UNITS.len();
const MEMBER: usize = 6 * 24;
const CONTACT: usize = 2 + 8 + 24 + 3 * 8;
const WATER: usize = 9 * 8;

fn basis_valid(b: Basis) -> bool {
    (b.right.dot(b.right) - 1.).abs() <= 1e-10
        && (b.nose.dot(b.nose) - 1.).abs() <= 1e-10
        && b.right.dot(b.nose).abs() <= 1e-10
}

pub(crate) fn write(out: &mut Vec<u8>, values: &[f64]) -> Result<(), MotionError> {
    for &x in values {
        if !x.is_finite() {
            return Err(InvalidState);
        }
        out.extend_from_slice(&x.to_le_bytes());
    }
    Ok(())
}

pub(crate) fn vector(out: &mut Vec<u8>, v: Vec3) -> Result<(), MotionError> {
    write(out, &[v.x, v.y, v.z])
}

pub(crate) struct Reader<'a>(pub(crate) &'a [u8]);

impl Reader<'_> {
    pub(crate) fn take<const N: usize>(&mut self) -> Result<[u8; N], MotionError> {
        let (field, rest) = self.0.split_first_chunk().ok_or(Format)?;
        self.0 = rest;
        Ok(*field)
    }

    pub(crate) fn flag(&mut self) -> Result<bool, MotionError> {
        match self.take()? {
            [0] => Ok(false),
            [1] => Ok(true),
            _ => Err(Format),
        }
    }

    pub(crate) fn value(&mut self) -> Result<f64, MotionError> {
        let x = f64::from_le_bytes(self.take()?);
        x.is_finite().then_some(x).ok_or(InvalidState)
    }

    pub(crate) fn vector(&mut self) -> Result<Vec3, MotionError> {
        Ok(Vec3::new(self.value()?, self.value()?, self.value()?))
    }
}

impl Mechanism {
    fn motion_header(&self, key: FrameKey) -> [u64; 6] {
        [
            key.id,
            key.revision,
            self.bodies.len() as u64,
            self.pairs.len() as u64,
            self.joints.len() as u64,
            self.floats.len() as u64,
        ]
    }

    pub(crate) fn motion_record_size(&self) -> Result<usize, MotionError> {
        HEADER
            .checked_add(self.bodies.len().checked_mul(MEMBER).ok_or(Capacity)?)
            .and_then(|n| n.checked_add(self.pairs.len().checked_mul(CONTACT)?))
            .and_then(|n| n.checked_add(self.joints.len().checked_mul(joint::BYTES)?))
            .and_then(|n| n.checked_add(self.floats.len().checked_mul(WATER)?))
            .ok_or(Capacity)
    }

    /// Last issued impact ordinal, including earlier steps with no
    /// remaining contact reading. Zero before the first impact.
    pub fn impact_cursor(&self) -> u64 {
        self.impact_cursor
    }

    /// Capture a completed step, including prescribed supports and retained
    /// contacts, drives, joint reactions and water readings.
    pub fn save_motion(&self, key: FrameKey, frame: OrbitalState) -> Result<Vec<u8>, MotionError> {
        let size = self.motion_record_size()?;
        let mut out = Vec::new();
        out.try_reserve_exact(size).map_err(|_| Capacity)?;
        out.extend_from_slice(TAG);
        for field in self.motion_header(key) {
            out.extend_from_slice(&field.to_le_bytes());
        }
        out.push(frame.primary as u8);
        out.extend_from_slice(&frame.epoch.to_bytes());
        vector(&mut out, frame.position)?;
        vector(&mut out, frame.velocity)?;
        out.extend_from_slice(&self.impact_cursor.to_le_bytes());
        out.extend_from_slice(UNITS);
        for b in &self.bodies {
            if !basis_valid(b.basis) {
                return Err(InvalidState);
            }
            for v in [
                b.origin.0,
                b.center,
                b.velocity,
                b.basis.right,
                b.basis.nose,
                b.spin,
            ] {
                vector(&mut out, v)?;
            }
        }
        for p in &self.pairs {
            let s = p.state;
            out.extend_from_slice(&[p.retained as u8, s.touching as u8]);
            out.extend_from_slice(&s.last_impact.map_or(0, ImpactId::ordinal).to_le_bytes());
            vector(&mut out, s.impulse)?;
            write(&mut out, &[s.loss, s.penetration, s.slip])?;
        }
        for (j, reaction) in self.joints.iter().zip(&self.reactions) {
            joint::save(&mut out, j, reaction)?;
        }
        for f in &self.floats {
            let w = f.reading;
            write(&mut out, &[w.volume, w.drag_joules, w.buoyancy_joules])?;
            vector(&mut out, w.impulse)?;
            vector(&mut out, w.angular_impulse)?;
        }
        debug_assert_eq!(out.len(), size);
        Ok(out)
    }

    /// Load onto the matching immutable scene and return its moving origin.
    /// Validate all members and contact history before publishing any changes.
    pub fn restore_motion(
        &mut self,
        key: FrameKey,
        bytes: &[u8],
    ) -> Result<OrbitalState, MotionError> {
        let size = self.motion_record_size()?;
        let mut r = Reader(bytes.strip_prefix(TAG).ok_or(Format)?);
        for expected in self.motion_header(key) {
            if u64::from_le_bytes(r.take()?) != expected {
                return Err(WrongScene);
            }
        }
        if bytes.len() != size {
            return Err(Format);
        }
        let frame = OrbitalState {
            primary: Body::from_id(r.take::<1>()?[0]).ok_or(Format)?,
            epoch: Epoch::from_bytes(r.take()?).ok_or(Format)?,
            position: r.vector()?,
            velocity: r.vector()?,
        };

        let cursor = u64::from_le_bytes(r.take()?);
        r.0 = r.0.strip_prefix(UNITS).ok_or(Units)?;
        let mut bodies = Vec::new();
        bodies
            .try_reserve_exact(self.bodies.len())
            .map_err(|_| Capacity)?;
        for mut b in self.bodies.iter().copied() {
            b.origin = Origin(r.vector()?);
            b.center = r.vector()?;
            b.velocity = r.vector()?;
            b.basis = Basis {
                right: r.vector()?,
                nose: r.vector()?,
            };
            b.spin = r.vector()?;
            if !basis_valid(b.basis) {
                return Err(InvalidState);
            }
            bodies.push(b);
        }
        let mut contacts = Vec::new();
        contacts
            .try_reserve_exact(self.pairs.len())
            .map_err(|_| Capacity)?;
        for _ in &self.pairs {
            let retained = r.flag()?;
            let touching = r.flag()?;
            let ordinal = u64::from_le_bytes(r.take()?);
            if ordinal > cursor {
                return Err(InvalidState);
            }
            let state = ContactReading {
                touching,
                last_impact: std::num::NonZeroU64::new(ordinal).map(ImpactId),
                impulse: r.vector()?,
                loss: r.value()?,
                penetration: r.value()?,
                slip: r.value()?,
            };
            if state.penetration < 0. || state.slip < 0. {
                return Err(InvalidState);
            }
            contacts.push((retained, state));
        }
        let mut joints = Vec::new();
        joints
            .try_reserve_exact(self.joints.len())
            .map_err(|_| Capacity)?;
        for j in &self.joints {
            joints.push(joint::read(&mut r, *j)?);
        }
        let mut readings = Vec::new();
        readings
            .try_reserve_exact(self.floats.len())
            .map_err(|_| Capacity)?;
        for _ in &self.floats {
            let water = WaterReading {
                volume: r.value()?,
                drag_joules: r.value()?,
                buoyancy_joules: r.value()?,
                impulse: r.vector()?,
                angular_impulse: r.vector()?,
            };
            if water.volume < 0. {
                return Err(InvalidState);
            }
            readings.push(water);
        }
        debug_assert!(r.0.is_empty());
        self.impact_cursor = cursor;
        self.bodies = bodies;
        for (p, (retained, state)) in self.pairs.iter_mut().zip(contacts) {
            p.retained = retained;
            p.state = state;
        }
        for (i, (j, reaction)) in joints.into_iter().enumerate() {
            self.joints[i] = j;
            self.reactions[i] = reaction;
        }
        for (f, reading) in self.floats.iter_mut().zip(readings) {
            f.reading = reading;
        }
        self.scratch = Default::default();
        Ok(frame)
    }
}

#[test]
fn t09_reject_a_bad_frame_without_publishing_a_partial_restore() {
    use super::{JointKind, Rigid};
    use crate::encounter::Piece;
    let key = FrameKey { id: 3, revision: 5 };
    let frame = OrbitalState {
        primary: Body::Lune,
        epoch: Epoch::new(1_000_000_000_000, 999_999_900).unwrap(),
        position: Vec3::new(-0., 700_000., -2.),
        velocity: Vec3::X * 7500.,
    };
    let mut rig = Mechanism::default();
    let a = rig.insert(Rigid::fixed(Vec3::ZERO));
    let b = rig.insert(Rigid::sphere(Vec3::Y * 2., 0.5, 1.).moving(Vec3::X, Vec3::Z));
    rig.collide([a, b], [Piece::sphere(Vec3::ZERO, 0.5); 2], 0.5);
    let saved = rig.save_motion(key, frame).unwrap();
    assert_eq!(saved.len(), HEADER + MEMBER * 2 + CONTACT);
    assert_eq!(&saved[..4], b"KMF\x05");
    rig.step(0.01, Vec3::ZERO).unwrap();
    let live = rig.save_motion(key, frame).unwrap();
    assert_ne!(live, saved);

    for n in 0..saved.len() {
        assert!(rig.restore_motion(key, &saved[..n]).is_err());
    }
    let mut extra = saved.clone();
    extra.push(0);
    assert_eq!(rig.restore_motion(key, &extra), Err(Format));
    for (i, err) in [
        (3, Format),
        (4, WrongScene),
        (12, WrongScene),
        (20, WrongScene),
        (28, WrongScene),
        (36, WrongScene),
        (44, WrongScene),
        (52, Format),
        (HEADER + 2 * MEMBER, Format),
    ] {
        let mut bad = saved.clone();
        bad[i] = 255;
        assert_eq!(rig.restore_motion(key, &bad), Err(err));
    }
    // A centimetre producer would have exactly the same field sizes.
    let mut centimetres = saved.clone();
    let units = HEADER - UNITS.len();
    centimetres[units..units + 2].copy_from_slice(b"cm");
    assert_eq!(rig.restore_motion(key, &centimetres), Err(Units));
    assert_eq!(rig.save_motion(key, frame).unwrap(), live);
    let mut future = saved.clone();
    future[HEADER + 2 * MEMBER + 2] = 1;
    assert_eq!(rig.restore_motion(key, &future), Err(InvalidState));
    let mut invalid_epoch = saved.clone();
    invalid_epoch[61..65].copy_from_slice(&1_000_000_000_u32.to_le_bytes());
    assert_eq!(rig.restore_motion(key, &invalid_epoch), Err(Format));
    for (i, value) in [
        (65, f64::INFINITY),
        (HEADER + 3 * 24, 0.),
        (saved.len() - 8, f64::NAN),
    ] {
        let mut bad = saved.clone();
        bad[i..i + 8].copy_from_slice(&value.to_le_bytes());
        assert_eq!(rig.restore_motion(key, &bad), Err(InvalidState));
    }
    assert_eq!(rig.save_motion(key, frame).unwrap(), live);
    let loaded = rig.restore_motion(key, &saved).unwrap();
    assert_eq!(rig.save_motion(key, loaded).unwrap(), saved);
    for primary in Body::ALL {
        let frame = OrbitalState { primary, ..frame };
        let bytes = rig.save_motion(key, frame).unwrap();
        assert_eq!(rig.restore_motion(key, &bytes), Ok(frame));
    }

    rig.connect([a, b], JointKind::Slider, Vec3::ZERO, Vec3::X, 0.);
    assert_eq!(rig.restore_motion(key, &saved), Err(WrongScene));
    let mut old = rig.save_motion(key, frame).unwrap();
    old[3] = 4;
    assert_eq!(rig.restore_motion(key, &old), Err(Format));
}
