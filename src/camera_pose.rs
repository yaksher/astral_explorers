//! Keep inertial follow and separation interpolation across a restart.
//! The viewport, zoom distance and pointer are supplied by the new frame.
use super::*;
use crate::view_bytes::{Input, Output};

impl Follow {
    fn write(out: &mut Output, mode: Self) {
        out.byte(match mode {
            Self::Auto => 0,
            Self::Pair => 1,
            Self::Free => 2,
            Self::Orbital => 3,
            Self::Chase => 4,
            Self::Locked => 5,
            Self::Cabin => 6,
        });
    }
    fn read(input: &mut Input<'_>) -> Option<Self> {
        [
            Self::Auto,
            Self::Pair,
            Self::Free,
            Self::Orbital,
            Self::Chase,
            Self::Locked,
            Self::Cabin,
        ]
        .get(input.byte()? as usize)
        .copied()
    }
}

impl Look {
    fn write(out: &mut Output, v: Self) {
        out.vector(v.back);
        out.vector(v.right);
    }
    fn read(input: &mut Input<'_>) -> Option<Self> {
        let back = input.vector(1.01)?;
        let right = input.vector(1.01)?;
        ((back.len() - 1.).abs() < 1e-6
            && (right.len() - 1.).abs() < 1e-6
            && back.dot(right).abs() < 1e-6)
            .then_some(Self { back, right })
    }
}
impl Framing {
    fn write(out: &mut Output, f: Self) {
        out.vector(f.from_tip);
        out.number(f.range);
    }
    fn read(input: &mut Input<'_>) -> Option<Self> {
        Some(Self {
            from_tip: input.vector(1e5)?,
            range: input.number(1., 1e6)?,
        })
    }
}

impl FlightCamera {
    pub(crate) fn save_pose(&self, out: &mut Output) {
        Follow::write(out, self.mode);
        out.optional(self.active, Follow::write);
        self.orbit.write(out);
        out.byte(self.chase as u8);
        out.optional(self.basis, Look::write);
        out.optional(self.transition, |out, (v, t)| {
            Look::write(out, v);
            out.number(t)
        });
        out.number(f64::from(self.size.0));
        out.number(f64::from(self.size.1));
        out.optional(self.fit, Framing::write);
        out.optional(self.separation, |out, (v, t)| {
            Framing::write(out, v);
            out.number(t)
        });
    }

    pub(crate) fn load_pose(input: &mut Input<'_>) -> Option<Self> {
        let mode = Follow::read(input)?;
        let active = input.optional(Follow::read)?;
        if active == Some(Follow::Auto) || mode == Follow::Pair {
            return None;
        }
        let orbit = FlightOrbit::read(input)?;
        let chase = match input.byte()? {
            0 => Chase::Idle,
            1 => Chase::Velocity,
            2 => Chase::Target,
            3 => Chase::PolarTarget,
            _ => return None,
        };
        let basis = input.optional(Look::read)?;
        let transition = input.optional(|v| Some((Look::read(v)?, v.number(0., MODE_SECONDS)?)))?;
        let size = (input.number(0., 1e5)? as f32, input.number(0., 1e5)? as f32);
        let fit = input.optional(Framing::read)?;
        // The last interpolation frame adds up to 0.1 s before
        // the next frame retires the transition.
        let separation = input.optional(|v| Some((Framing::read(v)?, v.number(0., 0.89)?)))?;
        Some(Self {
            mode,
            active,
            orbit,
            chase,
            basis,
            transition,
            size,
            // Seed the comparison from the first resumed frame. The
            // saved interpolation above already includes any recent cut.
            parts: None,
            fit,
            separation,
            distance: 0.,
            strike_height: None,
            lunar_impact: None,
        })
    }
}
