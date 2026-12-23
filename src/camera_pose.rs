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
        out.number(f.from_tip);
        out.number(f.span);
    }
    fn read(input: &mut Input<'_>) -> Option<Self> {
        Some(Self {
            from_tip: input.number(-1e5, 1e5)?,
            span: input.number(1., 1e5)?,
        })
    }
}

impl FlightCamera {
    pub(crate) fn save_pose(&self, out: &mut Output) {
        Follow::write(out, self.mode);
        out.optional(self.active, Follow::write);
        out.number(self.orbit.yaw);
        out.number(self.orbit.elevation);
        out.number(f64::from(self.orbit.zoom));
        out.number(self.heading);
        out.optional(self.look, Look::write);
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
        let orbit = Orbit {
            yaw: input.number(-1e12, 1e12)?,
            elevation: input.number(-1.48, 1.48)?,
            zoom: input.number(f64::from(1e-6_f32), 3.)? as f32,
            ..Orbit::default()
        };
        let heading = input.number(-std::f64::consts::PI, std::f64::consts::PI)?;
        let look = input.optional(Look::read)?;
        let transition = input.optional(|v| Some((Look::read(v)?, v.number(0., 0.45)?)))?;
        let size = (input.number(0., 1e5)? as f32, input.number(0., 1e5)? as f32);
        let fit = input.optional(Framing::read)?;
        // The last interpolation frame adds up to 0.1 s before
        // the next frame retires the transition.
        let separation = input.optional(|v| Some((Framing::read(v)?, v.number(0., 0.89)?)))?;
        Some(Self {
            mode,
            active,
            orbit,
            heading,
            look,
            transition,
            size,
            fit,
            separation,
            distance: 0.,
        })
    }
}
