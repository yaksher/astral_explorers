//! The command stream contains edges, in writer order. No frame numbers,
//! paths, process-local handles or native-width fields appear on disk.
use super::{Error, Reader, Result, bytes};
use crate::{
    control::program::{Program, SOURCE_LIMIT},
    craft::EngineRole,
    flight::{Hold, PartAction, Vec3, astronaut::Pace},
    pilot::{Command, MapAction, Sticks, WarpMode, valid_suit_sticks},
    terrain::Terrain,
};

const HOLDS: [Hold; 12] = [
    Hold::Inertial,
    Hold::Stability,
    Hold::Maneuver,
    Hold::Target,
    Hold::AntiTarget,
    Hold::Prograde,
    Hold::Retrograde,
    Hold::Normal,
    Hold::AntiNormal,
    Hold::RadialOut,
    Hold::RadialIn,
    Hold::Upright,
];

fn digital_axes(s: Sticks) -> [i8; 7] {
    let [x, y, z] = s.translation;
    [s.pitch, s.yaw, s.roll, s.throttle, x, y, z]
}

fn valid(cmd: &Command) -> bool {
    match cmd {
        Command::Part { action, .. } => action.valid(),
        Command::Sticks(s) => {
            digital_axes(*s).iter().all(|v| (-1..=1).contains(v)) && !s.analog.contains(&i8::MIN)
        }
        Command::SuitSticks(v) => valid_suit_sticks(*v),
        Command::Select(mode, index) => *index < mode.rates().len(),
        Command::ReducePhysics(index) => *index < WarpMode::Physics.rates().len() - 1,
        Command::Map(MapAction::Warp(time)) => time.is_finite() && *time >= 0.,
        Command::Throttle(value) => (0.0..=1.).contains(value),
        Command::ManeuverTarget(Some(v)) => v.dot(*v).is_finite(),
        _ => true,
    }
}

pub(super) fn encode(out: &mut Vec<u8>, cmd: &Command) -> Result<()> {
    use Command::*;
    if !valid(cmd) {
        return Err(Error::Command);
    }
    match *cmd {
        Stage => out.push(0),
        Fire => out.push(36),
        Part { id, action } => {
            out.push(39);
            out.extend(id.to_le_bytes());
            out.extend(match action {
                PartAction::Engine(on) => [0, on as u8],
                PartAction::Thrust(n) => [1, n],
                PartAction::Gimbal(n) => [2, n],
                PartAction::Authority(n) => [3, n],
                PartAction::Role(EngineRole::Main) => [4, 0],
                PartAction::Role(EngineRole::Reaction) => [4, 1],
                PartAction::Role(EngineRole::Shared) => [4, 2],
                PartAction::FlowPriority(n) => [5, n as u8],
                PartAction::Gear(down) => [6, down as u8],
                PartAction::Decouple => [7, 0],
                PartAction::Jettison => [8, 0],
                PartAction::ArmChute => [9, 0],
                PartAction::ArmCharge => [10, 0],
                PartAction::FireBeam => [11, 0],
                PartAction::FireCannon => [12, 0],
                PartAction::Deploy(open) => [13, open as u8],
            });
        }
        Joint { id, goal } => {
            if goal.is_some_and(|v| v > 100) {
                return Err(Error::Command);
            }
            out.push(37);
            out.extend(id.to_le_bytes());
            out.push(goal.unwrap_or(255));
        }
        Board => out.push(23),
        Eva => out.push(24),
        BrakeSuit => out.push(25),
        Grip => out.push(26),
        SuitPace(pace) => out.extend([40, pace as u8]),
        Jump => out.push(41),
        SuitChute => out.push(42),
        LogSite => out.push(43),
        CancelWarp => out.push(1),
        ResumeNode => out.push(2),
        Pause => out.push(3),
        Suspend(on) => out.extend([4, on as u8]),
        WarpStep { up, physics } => out.extend([5, up as u8, physics as u8]),
        Select(mode, i) => out.extend([6, u8::from(mode == WarpMode::Time), i as u8]),
        ReducePhysics(i) => out.extend([33, i as u8]),
        Map(MapAction::None) => out.push(7),
        Map(MapAction::Warp(time)) => {
            out.push(8);
            out.extend(time.to_le_bytes());
        }
        Map(MapAction::Cancel) => out.push(9),
        Dock(action) => {
            out.push(35);
            out.push(action as u8);
        }
        Jettison => out.push(38),
        Gear => out.push(10),
        Sas => out.push(11),
        Rcs => out.push(12),
        Priority => out.push(13),
        Autopilot => out.push(14),
        Hold(h) => {
            let index = HOLDS.iter().position(|&v| v == h).ok_or(Error::Command)?;
            out.extend([15, index as u8]);
        }
        ManeuverTarget(None) => out.push(16),
        ManeuverTarget(Some(v)) => {
            out.push(17);
            for value in [v.x, v.y, v.z] {
                out.extend(value.to_le_bytes());
            }
        }
        Reference => out.push(18),
        Throttle(t) => {
            out.push(19);
            out.extend(t.to_le_bytes());
        }
        Sticks(s) => {
            out.push(20);
            out.extend(digital_axes(s).map(|x| x as u8));
            out.extend(s.analog.map(|x| x as u8));
        }
        SuitSticks(v) => {
            out.push(34);
            for value in [v.x, v.y, v.z] {
                out.extend(value.to_le_bytes());
            }
        }
        Terrain(ref terrain) => {
            out.push(21);
            bytes(out, &terrain.encode());
        }
        Program { revision, ref code } => {
            out.push(22);
            out.extend(revision.to_le_bytes());
            bytes(out, code.source().as_bytes());
        }
    }
    Ok(())
}

pub(super) fn decode(r: &mut Reader<'_>) -> Result<Command> {
    let cmd = match r.byte()? {
        0 => Command::Stage,
        36 => Command::Fire,
        39 => Command::Part {
            id: r.count()?,
            action: match r.array()? {
                [0, on @ 0..=1] => PartAction::Engine(on != 0),
                [1, n] => PartAction::Thrust(n),
                [2, n] => PartAction::Gimbal(n),
                [3, n] => PartAction::Authority(n),
                [4, 0] => PartAction::Role(EngineRole::Main),
                [4, 1] => PartAction::Role(EngineRole::Reaction),
                [4, 2] => PartAction::Role(EngineRole::Shared),
                [5, n] => PartAction::FlowPriority(n as i8),
                [6, down @ 0..=1] => PartAction::Gear(down != 0),
                [7, 0] => PartAction::Decouple,
                [8, 0] => PartAction::Jettison,
                [9, 0] => PartAction::ArmChute,
                [10, 0] => PartAction::ArmCharge,
                [11, 0] => PartAction::FireBeam,
                [12, 0] => PartAction::FireCannon,
                [13, open @ 0..=1] => PartAction::Deploy(open != 0),
                _ => return Err(Error::Command),
            },
        },
        37 => Command::Joint {
            id: r.count()?,
            goal: match r.byte()? {
                p @ 0..=100 => Some(p),
                255 => None,
                _ => return Err(Error::Command),
            },
        },
        23 => Command::Board,
        24 => Command::Eva,
        25 => Command::BrakeSuit,
        26 => Command::Grip,
        40 => Command::SuitPace(match r.byte()? {
            0 => Pace::Walk,
            1 => Pace::Trot,
            2 => Pace::Gallop,
            _ => return Err(Error::Command),
        }),
        41 => Command::Jump,
        42 => Command::SuitChute,
        43 => Command::LogSite,
        33 => Command::ReducePhysics(r.byte()? as usize),
        35 => Command::Dock(match r.byte()? {
            0 => crate::flight::DockState::Closed,
            1 => crate::flight::DockState::Armed,
            2 => crate::flight::DockState::Release,
            _ => return Err(Error::Format),
        }),
        34 => Command::SuitSticks(Vec3::new(r.number()?, r.number()?, r.number()?)),
        1 => Command::CancelWarp,
        2 => Command::ResumeNode,
        3 => Command::Pause,
        4 => Command::Suspend(r.flag()?),
        5 => Command::WarpStep {
            up: r.flag()?,
            physics: r.flag()?,
        },
        6 => Command::Select(
            if r.flag()? {
                WarpMode::Time
            } else {
                WarpMode::Physics
            },
            r.byte()? as usize,
        ),
        7 => Command::Map(MapAction::None),
        8 => Command::Map(MapAction::Warp(r.number()?)),
        9 => Command::Map(MapAction::Cancel),
        38 => Command::Jettison,
        10 => Command::Gear,
        11 => Command::Sas,
        12 => Command::Rcs,
        13 => Command::Priority,
        14 => Command::Autopilot,
        15 => Command::Hold(*HOLDS.get(r.byte()? as usize).ok_or(Error::Command)?),
        16 => Command::ManeuverTarget(None),
        17 => Command::ManeuverTarget(Some(Vec3::new(r.number()?, r.number()?, r.number()?))),
        18 => Command::Reference,
        19 => Command::Throttle(r.number()?),
        20 => {
            let [pitch, yaw, roll, throttle, x, y, z] = r.array::<7>()?.map(|v| v as i8);
            Command::Sticks(Sticks {
                pitch,
                yaw,
                roll,
                throttle,
                translation: [x, y, z],
                analog: r.array::<2>()?.map(|v| v as i8),
            })
        }
        21 => Command::Terrain(
            Terrain::decode(r.bytes(Terrain::MAX_SAVE_BYTES)?).map_err(|_| Error::Command)?,
        ),
        22 => Command::Program {
            revision: u64::from_le_bytes(r.array()?),
            code: Program::compile(r.text(SOURCE_LIMIT)?)
                .map_err(|_| Error::Command)?
                .into(),
        },
        _ => return Err(Error::Command),
    };
    if !valid(&cmd) {
        return Err(Error::Command);
    }
    Ok(cmd)
}
