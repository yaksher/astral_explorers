//! Slider magnets follow the installed faces, including tapers. An offset
//! or rotated socket no longer touches and must not attract the cursor.
use super::*;
use astral_explorers::craft::Instance;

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
            here.socket_diameter_um(other, above)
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

    pub(super) fn targets(self, field: Field) -> [Option<i32>; 2] {
        if matches!(field, CaseDiameter | RingDiameter) {
            [
                self.above,
                self.below.filter(|fit| Some(*fit) != self.above),
            ]
        } else {
            [self.target(field), None]
        }
    }
}

/// A long tank can span more 25 cm steps than there are pixels in the
/// window. Pull away vertically to adjust relative to the last valid
/// size. Keep fractional motion between frames until it crosses a step.
#[derive(Clone, Copy)]
pub(super) struct Fine {
    x: f32,
    raw: f64,
}

impl Fine {
    pub(super) fn new(x: f32, value: i32) -> Self {
        Self {
            x,
            raw: f64::from(value),
        }
    }

    pub(super) fn slide(&mut self, field: Field, x: f32, free: bool, sockets: Sockets) -> i32 {
        let (lo, hi) = field.range();
        let rate = if field == NoseTip {
            if free { 100. } else { 1_000. }
        } else if field.dimension() {
            if free { 1_000. } else { 25_000. }
        } else if free {
            1.
        } else {
            2.5
        };
        self.raw = (self.raw + f64::from(x - self.x) * rate).clamp(lo.into(), hi.into());
        self.x = x;
        field.snap(self.raw.round() as i32, free, sockets)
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
        self.snap(value, free, sockets)
    }

    fn snap(self, value: i32, free: bool, sockets: Sockets) -> i32 {
        let (lo, hi) = self.range();
        if matches!(self, SkewX | SkewZ) && !free {
            return (value as f32 / 5.).round() as i32 * 5;
        }
        if !self.length() {
            return value;
        }
        // The wing editor stores centimetres. Circular parts preserve
        // precise preset faces and use millimetres during a free drag.
        let step = if self == NoseTip {
            10_000
        } else if self.dimension() {
            250_000
        } else {
            25
        };
        let quantize = |by: i32| ((value + by / 2) / by * by).clamp(lo, hi);
        if free {
            return if self.dimension() {
                quantize(1_000)
            } else {
                value
            };
        }
        if let Some(fit) = sockets
            .targets(self)
            .into_iter()
            .flatten()
            .min_by_key(|fit| (value - fit).abs())
            && (value - fit).abs() <= step / 2
        {
            return fit;
        }
        quantize(step)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::craft::Pose;

    #[test]
    fn tapers_match_only_the_touching_socket_on_each_end() {
        let mut c = Craft::decode("KSP15 0 AaBa[1.25:3.03:2:M]Ba").unwrap();
        c.insert(Part::SIITaper, 3).unwrap();
        let fits = |c: &Craft| Sockets::at(c.check().instances(), 2);
        assert_eq!(fits(&c).above, Some(3_030_000));
        assert_eq!(fits(&c).below, Some(6_614_160));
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
    fn turboprop_magnet_uses_the_mount_inside_the_rotor() {
        let c = Craft::decode("KSP15 0 ~025Da~02D1a[1.9:1.1:5:F]~02FEa").unwrap();
        let fits = Sockets::at(c.check().instances(), 1);
        assert_eq!(fits.below, Some(900_000));
        let t = BottomDiameter.position(870_000);
        assert_eq!(BottomDiameter.drag(t, false, fits), 900_000);
        assert_eq!(BottomDiameter.drag(t, true, fits), 870_000);
    }

    #[test]
    fn cylindrical_case_uses_nearest_round_touch() {
        let c = Craft::decode("KSP15 0 AaBa[1.25:3.03:2:M]~01A5a[3.1:3.1:2:M]Ia[3.2:1.25:2:M]Da")
            .unwrap();
        let mut parts = c.check().instances().to_vec();
        let sockets = Sockets::at(&parts, 2);
        assert_eq!(
            sockets.targets(CaseDiameter),
            [Some(3_030_000), Some(3_200_000)]
        );
        for (value, expected) in [(305, 303), (312, 320), (330, 320), (340, 350)] {
            assert_eq!(
                CaseDiameter.drag(CaseDiameter.position(value * 10_000), false, sockets),
                expected * 10_000
            );
        }
        assert_eq!(
            CaseDiameter.drag(CaseDiameter.position(3_120_000), true, sockets),
            3_120_000
        );
        // A radial-only part cannot supply a stack socket.
        parts.iter_mut().find(|p| p.index == 3).unwrap().part = Part::Jet;
        let sockets = Sockets::at(&parts, 2);
        assert_eq!(sockets.targets(CaseDiameter), [Some(3_030_000), None]);
        assert_eq!(sockets.target(BottomDiameter), None);
    }

    #[test]
    fn every_quarter_metre_and_precise_socket_survives_slider_projection() {
        for field in [Height, TopDiameter, BottomDiameter, CaseDiameter] {
            let (_, hi) = field.range();
            for step in (250_000..=hi).step_by(250_000) {
                let t = field.position(step);
                assert_eq!(field.drag(t, false, Sockets::default()), step);
            }
        }
        let craft = Craft::decode("KSP7 0 ~02B8aBa~02B7a").unwrap();
        let sockets = Sockets::at(craft.check().instances(), 1);
        assert_eq!(sockets.above, Some(432_308));
        let t = TopDiameter.position(455_000);
        assert_eq!(TopDiameter.drag(t, false, sockets), 432_308);
        assert_eq!(TopDiameter.drag(t, true, sockets), 455_000);
        for mm in [251, 643, 1905, 6221, 14523, 59112] {
            let um = mm * 1_000;
            assert_eq!(Height.drag(Height.position(um), true, sockets), um);
        }
    }

    #[test]
    fn quarter_metres_only_apply_to_lengths() {
        let sockets = Sockets::default();
        for field in [CaseDiameter, Height, Span, RootChord, TipChord] {
            let cm = if field.dimension() { 10_000 } else { 1 };
            assert_eq!(
                field.drag(field.position(189 * cm), false, sockets),
                200 * cm
            );
            assert_eq!(
                field.drag(field.position(189 * cm), true, sockets),
                189 * cm
            );
        }
        for field in [Limit, Fuel, Sweep, Gimbal] {
            assert_eq!(field.drag(field.position(36), false, sockets), 36);
        }
        assert_eq!(CaseDiameter.drag(0., true, sockets), 200_000);
        assert_eq!(Height.drag(1., false, sockets), 65_000_000);
    }
}
