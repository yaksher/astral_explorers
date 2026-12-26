//! A payload shell grows along +Y from the top socket of its permanent ring.
use super::{Instance, Report, Slots};
use crate::flight::{Gear, Vec3, gear::Linkage};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Fairing {
    pub diameter_cm: u16,
    pub barrel_cm: u16,
    pub nose_cm: u16,
    pub sides: u8,
    pub clamshell: bool,
    pub ejection: u8,
    pub staged: bool,
}

impl Default for Fairing {
    fn default() -> Self {
        Self {
            diameter_cm: 375,
            barrel_cm: 450,
            nose_cm: 300,
            sides: 2,
            clamshell: true,
            ejection: 50,
            staged: true,
        }
    }
}
impl Fairing {
    pub fn valid(self) -> bool {
        (125..=800).contains(&self.diameter_cm)
            && (25..=2000).contains(&self.barrel_cm)
            && (25..=1000).contains(&self.nose_cm)
            && (2..=6).contains(&self.sides)
            && (1..=100).contains(&self.ejection)
    }
    pub fn radius(self) -> f32 {
        f32::from(self.diameter_cm) * 0.005
    }
    /// Wide shells keep the stock 2:3 base-to-barrel ratio, rounded to the
    /// editor's centimetre grid. Small shells keep the standard 2.5 m base.
    pub(super) fn ring_width(self) -> f32 {
        let cm = (2 * self.diameter_cm + 1) / 3;
        (f32::from(cm) / 100.).max(super::Part::Fairing.spec().width)
    }
    pub fn barrel(self) -> f32 {
        f32::from(self.barrel_cm) * 0.01
    }
    pub fn nose(self) -> f32 {
        f32::from(self.nose_cm) * 0.01
    }
    pub fn height(self) -> f32 {
        self.barrel() + self.nose()
    }

    /// Stations from the top socket to the tip. The skin, the hull and
    /// the mass calculation all use these same short conical sections.
    pub fn profile(self) -> impl DoubleEndedIterator<Item = (f32, f32)> {
        const STEPS: u32 = 12;
        let shoulder = self.collar();
        (0..=STEPS)
            .map(move |i| {
                let y = shoulder * (i as f32 / STEPS as f32);
                (y, self.radius_at(y))
            })
            .chain((0..=STEPS).map(move |i| {
                let t = i as f32 / STEPS as f32;
                (
                    self.barrel() + self.nose() * t,
                    self.radius() * (1. - t * t),
                )
            }))
    }

    /// Integrate a thin skin over the same conical bands as the renderer.
    /// The resulting equivalent cylinder preserves all three moments.
    fn bands(self) -> impl Iterator<Item = (f64, f64, f64, f64)> {
        let half_base = 0.5 * f64::from(super::Part::Fairing.spec().height);
        let mut rings = self.profile().map(|(y, r)| (f64::from(y), f64::from(r)));
        let mut previous = rings.next().unwrap();
        rings.map(move |(end, b)| {
            let (y, a) = previous;
            previous = (end, b);
            let h = end - y;
            let area = std::f64::consts::PI * (a + b) * h.hypot(b - a);
            // The strip density is linear in its radius along the slant.
            let mean = (a + 2. * b) / (3. * (a + b));
            let second = (a + 3. * b) / (6. * (a + b));
            let y = y + half_base;
            (
                area,
                y + h * mean,
                y * y + 2. * y * h * mean + h * h * second,
                0.5 * (a * a + b * b),
            )
        })
    }
    pub fn skin_area(self) -> f64 {
        self.bands().map(|v| v.0).sum()
    }

    pub fn pieces(self) -> u8 {
        self.sides * if self.clamshell { 1 } else { 2 }
    }
    /// Skin and distributed fittings, including the latches on each piece.
    pub fn shell_mass(self) -> f64 {
        self.mass_for_area(self.skin_area())
    }
    fn mass_for_area(self, area: f64) -> f64 {
        area * 6. + 2. * f64::from(self.pieces())
    }
    pub(crate) fn mass_shape(self) -> [f64; 3] {
        let ring = super::Part::Fairing.spec();
        let r = f64::from(self.ring_width()) * 0.5;
        let h = f64::from(ring.height);
        let mut moments = [0.; 4];
        for (area, y, yy, rr) in self.bands() {
            for (m, x) in moments.iter_mut().zip([1., y, yy, rr]) {
                *m += area * x;
            }
        }
        let shell = self.mass_for_area(moments[0]);
        let weight = shell / (shell + ring.dry);
        let scale = weight / moments[0];
        let center = moments[1] * scale;
        let variance = moments[2] * scale + (1. - weight) * h * h / 12. - center * center;
        let radius_sq = 2. * moments[3] * scale + (1. - weight) * r * r;
        [center, radius_sq.sqrt(), (12. * variance).sqrt()]
    }

    pub fn collar(self) -> f32 {
        // Spread a large diameter change over several metres while
        // leaving at least half the barrel straight on short shells.
        let rise = (self.radius() - 0.5 * self.ring_width()).abs();
        (3.5 * rise).max(0.25).min(0.5 * self.barrel())
    }

    pub fn radius_at(self, y: f32) -> f32 {
        let blend = self.collar();
        let r = self.radius();
        if y < blend {
            let base = 0.5 * self.ring_width();
            // Zero slope where the shoulder meets the ring and barrel.
            let t = (y / blend).max(0.);
            base + (r - base) * (t * t * (3. - 2. * t))
        } else {
            let t = ((y - self.barrel()) / self.nose()).clamp(0., 1.);
            r * (1. - t * t)
        }
    }

    /// Radial change per metre above the socket, for continuous shading
    /// across skin bands and the seam between the two release pieces.
    pub fn slope_at(self, y: f32) -> f32 {
        let blend = self.collar();
        if y < blend {
            let t = (y / blend).max(0.);
            let rise = self.radius() - 0.5 * self.ring_width();
            6. * rise * t * (1. - t) / blend
        } else {
            -2. * self.radius() * (y - self.barrel()).max(0.) / self.nose().powi(2)
        }
    }

    /// Project the oriented envelope onto the mounting plane. The throat
    /// and nose are monotone with a constant radius between them.
    pub(crate) fn payload(parts: &[Instance], base: usize) -> Result<Slots, &'static str> {
        let ring = parts[base];
        let f = ring.fairing.unwrap();
        if ring.column != 0 {
            return Err("Fit the fairing on the center stack");
        }
        let vec = |[x, y, z]: [f32; 3]| Vec3::new(x.into(), y.into(), z.into());
        let origin = vec(ring.point([0.; 3]));
        let axis = vec(ring.direction([0., 1., 0.])).normalized();
        let mut inside = Slots::new();
        for (i, &v) in parts.iter().enumerate() {
            if i == base {
                continue;
            }
            if v.fairing.is_some() {
                return Err("Fit one payload fairing per craft");
            }
            let mut center = vec(v.center()) - origin;
            let up = vec(v.direction([0., 1., 0.])).normalized();
            let mut half = 0.5 * f64::from(v.height());
            let mut width = 0.5 * f64::from(v.width());
            if v.part.gear() {
                // Stowed legs fold forward. Include the outer pad corners
                // and the top of the ankle, keeping the aft rim in place.
                let dims = Linkage::for_part(v.part);
                let ankle = dims.place(Gear::Stowed.pose());
                let shift = 0.5 * (0.045 - ankle.depth);
                center = center + up * shift;
                half += shift;
                width = width.max((ankle.radius + dims.sole_radius).hypot(dims.sole_width));
            }
            let along = center.dot(axis);
            let radius = (center - axis * along).len();
            let cos = axis.dot(up).abs().min(1.);
            let sin = (1. - cos * cos).sqrt();
            if v.part.wall_box() || v.wing.is_some() {
                width = width.hypot(0.5 * f64::from(v.wall_depth()));
            }
            if let Some(wing) = v.wing {
                half = half.max(wing.sweep_offset().abs() + 0.5 * wing.tip());
            }
            let extent = half * cos + width * sin;
            let (lo, hi) = ((along - extent) as f32, (along + extent) as f32);
            let reach = (width + half * sin) as f32;
            if hi < 0.001
                || lo >= f.height()
                || radius as f32 - reach > f.radius().max(0.5 * ring.width())
            {
                if v.column == 0 && i < base {
                    return Err("Extend the fairing over the full payload");
                }
                continue;
            }
            let clearance = f.radius_at(lo).min(f.radius_at(hi));
            if lo < -0.001 || hi >= f.height() || radius as f32 + reach > clearance + 0.001 {
                return Err("Payload intersects fairing. Widen or lengthen the shell");
            }
            inside.insert(i);
        }
        Ok(inside)
    }
}

impl Report {
    pub fn fairing_clearance(&self) -> Result<(), &'static str> {
        let parts = self.instances();
        if let Some(base) = parts.iter().position(|v| v.fairing.is_some()) {
            Fairing::payload(parts, base)?;
            if let Some(first) = self.groups.last()
                && self.pad.is_some()
                && !first.instances.iter().any(|v| v.index == parts[base].index)
                && !first.actions.contains(&parts[base].index)
            {
                return Err("Cannot separate a closed payload at ignition");
            }
        }
        Ok(())
    }
}
