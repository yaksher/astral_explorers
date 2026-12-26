//! A 2 × 2 × 2 finite-volume approximation in the hardware's material axes.
//! Bit 0 selects +X, bit 1 +Y (nose), bit 2 +Z (outboard on a wing).
use super::{Zones, relaxation};
use crate::{craft::Instance, flight::Vec3};

fn dimensions(part: Instance) -> [f64; 3] {
    let chord = part
        .wing
        .map_or(f64::from(part.height()), |w| w.area() / w.span());
    [f64::from(part.width()), chord, f64::from(part.wall_depth())]
}

fn conductivity(part: Instance) -> f64 {
    part.wing
        .map_or(part.part, |w| w.preset)
        .spec()
        .conductivity()
}

/// Each centre-to-centre path spans half the length and a quarter
/// of the cross section. Use the envelope as an effective solid.
pub(super) fn conductances(part: Instance, share: f64) -> [f64; 3] {
    let [x, length, z] = dimensions(part);
    let y = length * share;
    let k = 0.5 * conductivity(part);
    [k * y * z / x, k * x * z / y, k * x * y / z]
}

/// Exact mixing fractions for the three material axes. Reuse these
/// for the two half steps either side of the external heat exchange.
#[inline]
pub(super) fn fractions(conductance: [f64; 3], dt_over_capacity: f64) -> [f64; 3] {
    conductance.map(|k| {
        let x = k * dt_over_capacity;
        x * relaxation(2. * x)
    })
}

/// The three one-dimensional diffusion operators commute on this
/// uniform grid. Each pair conserves heat and its difference decays
/// exponentially. No time-step limit even through a thin wing.
#[inline]
pub(super) fn diffuse(t: &mut Zones, [x, y, z]: [f64; 3]) {
    let mut sweep = |low: [usize; 4], span: usize, mix: f64| {
        for i in low {
            let delta = (t[i + span] - t[i]) * mix;
            t[i] += delta;
            t[i + span] -= delta;
        }
    };
    sweep([0, 2, 4, 6], 1, x);
    sweep([0, 1, 4, 5], 2, y);
    sweep([0, 1, 2, 3], 4, z);
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(super) struct Link {
    pub slots: [usize; 2],
    // Facing quadrants, paired at bake time in assembly coordinates.
    pub pairs: [[u8; 2]; 4],
    pub conductance: f64,
}

fn vector([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x.into(), y.into(), z.into())
}

struct Face {
    base: u8,
    bits: [u8; 2],
    axes: [Vec3; 2],
}

impl Face {
    fn at(part: Instance, anchor: Vec3) -> Self {
        let pose = part.transform();
        let axes = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]].map(|a| vector(pose.direction(a)));
        let d = anchor - vector(pose.center());
        let size = dimensions(part);
        let local = std::array::from_fn::<_, 3, _>(|i| d.dot(axes[i]) / size[i]);
        let axis = (0..3)
            .max_by(|&a, &b| local[a].abs().total_cmp(&local[b].abs()))
            .unwrap();
        let tangent = [(axis + 1) % 3, (axis + 2) % 3];
        Self {
            base: u8::from(local[axis] >= 0.) << axis,
            bits: tangent.map(|i| 1 << i),
            axes: tangent.map(|i| axes[i]),
        }
    }

    fn corner(&self, i: usize) -> u8 {
        self.base | (self.bits[0] * (i as u8 & 1)) | (self.bits[1] * (i as u8 >> 1))
    }
}

impl Link {
    pub fn new(parts: &[Instance], slots: [usize; 2], anchors: [Vec3; 2]) -> Self {
        let [a, b] = slots.map(|i| parts[i]);
        let (left, mut right) = (Face::at(a, anchors[0]), Face::at(b, anchors[1]));
        // Of the eight square symmetries, choose the one with the
        // closest pair of tangent axes. This includes mirrored mounts.
        let [u, v] = left.axes;
        let [s, t] = right.axes;
        if u.dot(t).abs() + v.dot(s).abs() > u.dot(s).abs() + v.dot(t).abs() {
            right.bits.swap(0, 1);
            right.axes.swap(0, 1);
        }
        let flip =
            usize::from(u.dot(right.axes[0]) < 0.) | (usize::from(v.dot(right.axes[1]) < 0.) << 1);
        let pairs = std::array::from_fn(|i| [left.corner(i), right.corner(i ^ flip)]);
        // Two equal path lengths in series. Full-bore seams scale with
        // diameter. Smaller radial fittings have a fixed effective A/L.
        let [ka, kb] = [a, b].map(conductivity);
        let k = if ka == 0. || kb == 0. {
            0.
        } else {
            2. * ka * kb / (ka + kb)
        };
        let geometry = if a.column == b.column {
            f64::from(a.width().min(b.width()))
        } else {
            0.5
        };
        Self {
            slots,
            pairs,
            conductance: k * geometry,
        }
    }

    /// Four parallel paths, each between two cells of possibly unequal
    /// capacities. Transfer exactly the same joules out as in.
    #[inline]
    pub fn conduct(&self, t: &mut [Zones], inverse: &[f64], dt: f64) {
        let [i, j] = self.slots;
        let scale = 0.25 * self.conductance * dt;
        let transfer = scale * relaxation(scale * (inverse[i] + inverse[j]));
        for [a, b] in self.pairs {
            let (a, b) = (usize::from(a), usize::from(b));
            let q = (t[j][b] - t[i][a]) * transfer;
            t[i][a] += q * inverse[i];
            t[j][b] -= q * inverse[j];
        }
    }
}
