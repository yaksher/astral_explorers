//! Slider magnets follow the installed faces, including tapers. An offset
//! or rotated socket no longer touches and must not attract the cursor.
use super::*;
use astral_explorers::craft::Instance;

const STEP_CM: i32 = 25;

#[derive(Clone, Copy, Default)]
pub(super) struct Sockets {
    above: Option<i32>,
    below: Option<i32>,
}

impl Sockets {
    pub(super) fn at(parts: &[Instance], index: usize) -> Self {
        let Some(slot) = parts.iter().position(|v| v.index == index) else {
            return Self::default();
        };
        let here = parts[slot];
        let mate = |above: bool| {
            let other = *parts.get(if above {
                slot.checked_sub(1)?
            } else {
                slot + 1
            })?;
            if here.column != other.column || !other.part.axial() || other.wing.is_some() {
                return None;
            }
            let (top, base) = if above { (other, here) } else { (here, other) };
            let a = top.transform();
            let b = base.transform();
            let close =
                |p: [f32; 3], q: [f32; 3]| p.into_iter().zip(q).all(|(x, y)| (x - y).abs() < 0.002);
            let up = [0., 1., 0.];
            if !close(a.point([0., -top.height(), 0.]), b.point([0.; 3]))
                || !close(a.direction(up), b.direction(up))
            {
                return None;
            }
            let shape = other.hardware();
            let width = if above {
                shape.bottom_width
            } else if let Profile::Adapter { top_width } = shape.profile {
                top_width
            } else {
                shape.top_width
            };
            let cm = (width * 100.).round() as i32;
            TankShape::DIAMETER.contains(&cm).then_some(cm)
        };
        Self {
            above: mate(true),
            below: mate(false),
        }
    }

    pub(super) fn target(self, field: Field) -> Option<i32> {
        match field {
            TopDiameter => self.above,
            BottomDiameter => self.below,
            _ => None,
        }
    }
}

impl Field {
    pub(super) fn length(self) -> bool {
        self.dimension() || matches!(self, Span | RootChord | TipChord)
    }

    pub(super) fn position(self, value: i32) -> f32 {
        let (lo, hi) = self.range();
        let t = (value - lo) as f32 / (hi - lo) as f32;
        if self.dimension() { t.sqrt() } else { t }
    }

    pub(super) fn drag(self, t: f32, free: bool, sockets: Sockets) -> i32 {
        let (lo, hi) = self.range();
        let t = t.clamp(0., 1.);
        // Preserve the quadratic scale for short barrels.
        let t = if self.dimension() { t * t } else { t };
        let value = lo + (t * (hi - lo) as f32).round() as i32;
        if free || !self.length() {
            return value;
        }
        if let Some(cm) = sockets.target(self)
            && (value - cm).abs() <= STEP_CM / 2
        {
            return cm;
        }
        ((value + STEP_CM / 2) / STEP_CM * STEP_CM).clamp(lo, hi)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::craft::Pose;

    #[test]
    fn tapers_match_only_the_touching_socket_on_each_end() {
        let mut c = Craft::decode("KSP13 0 AaBa[125:303:200:M]Ba").unwrap();
        c.insert(Part::SIITaper, 3).unwrap();
        let fits = |c: &Craft| Sockets::at(c.check().instances(), 2);
        assert_eq!(fits(&c).above, Some(303));
        assert_eq!(fits(&c).below, Some(661));
        c.set_pose(
            3,
            Pose {
                offset: [1, 0, 0],
                ..Pose::default()
            },
        )
        .unwrap();
        assert_eq!(fits(&c).below, None);
        c.set_pose(
            2,
            Pose {
                rotation: [10, 0, 0],
                ..Pose::default()
            },
        )
        .unwrap();
        assert_eq!(fits(&c).above, None);
    }

    #[test]
    fn quarter_metres_only_apply_to_lengths() {
        let sockets = Sockets::default();
        for field in [CaseDiameter, Height, Span, RootChord, TipChord] {
            assert_eq!(field.drag(field.position(189), false, sockets), 200);
            assert_eq!(field.drag(field.position(189), true, sockets), 189);
        }
        for field in [Limit, Fuel, Sweep, Gimbal] {
            assert_eq!(field.drag(field.position(36), false, sockets), 36);
        }
        assert_eq!(CaseDiameter.drag(0., true, sockets), 20);
        assert_eq!(Height.drag(1., false, sockets), 6500);
    }
}
