//! Displacement and first moment of a closed, non-overlapping hull
//! element in calm water. All geometry shares one nearby frame in metres.
//! No vertex buffers or allocation on the partial-immersion path.
use super::{Form, Piece, Vec3};
use std::f64::consts::PI;
#[path = "fluid.rs"]
mod fluid;
pub use fluid::{Flow, Load, Water};

/// The side n·p <= h is inside. The supplied normal must be unit length.
#[derive(Clone, Copy, Debug)]
pub struct Plane {
    n: Vec3,
    h: f64,
}
impl Plane {
    pub fn new(normal: Vec3, offset: f64) -> Self {
        assert!((normal.dot(normal) - 1.).abs() < 1e-8 && offset.is_finite());
        Self {
            n: normal,
            h: offset,
        }
    }
    pub fn distance(self, p: Vec3) -> f64 {
        self.n.dot(p) - self.h
    }
    fn relative(self, center: Vec3) -> Self {
        Self {
            n: self.n,
            h: -self.distance(center),
        }
    }
    fn opposite(self) -> Self {
        Self {
            n: self.n * -1.,
            h: -self.h,
        }
    }
}

/// First moment is about the input origin, in m^4. Add contributions
/// before dividing so a dry element never needs a fictitious centroid.
#[derive(Clone, Copy, Debug, Default)]
pub struct Displaced {
    pub volume: f64,
    pub moment: Vec3,
}
impl Displaced {
    pub fn center(self) -> Option<Vec3> {
        (self.volume > 0.).then(|| self.moment * self.volume.recip())
    }
    fn scale(self, s: f64) -> Self {
        Self {
            volume: self.volume * s,
            moment: self.moment * s,
        }
    }
    fn translated(self, offset: Vec3) -> Self {
        Self {
            moment: self.moment + offset * self.volume,
            ..self
        }
    }
}
impl std::ops::Add for Displaced {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        Self {
            volume: self.volume + b.volume,
            moment: self.moment + b.moment,
        }
    }
}

/// Sealed solids use the same axes and dimensions as collision. Small
/// spherical contact probes have no independent displaced volume.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct Cell {
    center: Vec3,
    axial: Vec3,
    half: f64,
    section: Section,
    radius: f64,
    volume: f64,
    shift: f64,
}
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
enum Section {
    Rect { u: Vec3, v: Vec3 },
    Round { u: Vec3, base: f64, top: f64 },
}

impl Cell {
    pub fn new(piece: Piece) -> Option<Self> {
        let center = piece.offset;
        let (axial, half, section, volume, shift) = match piece.form {
            Form::Sphere(_) => return None,
            Form::Box {
                axes: [x, y, z],
                half: h,
            } => {
                let section = Section::Rect {
                    u: x * h.x,
                    v: z * (-h.z),
                };
                (y, h.y, section, 8. * h.x * h.y * h.z, 0.)
            }
            Form::Taper {
                axis,
                half,
                base,
                top,
            } => {
                let u = axis
                    .cross(if axis.x.abs() < 0.8 { Vec3::X } else { Vec3::Y })
                    .normalized();
                let area = base * base + base * top + top * top;
                let volume = 2. * half * PI * area / 3.;
                let shift = half * (top * top - base * base) / (2. * area);
                (axis, half, Section::Round { u, base, top }, volume, shift)
            }
        };
        Some(Self {
            center,
            axial,
            half,
            section,
            radius: piece.size(),
            volume,
            shift,
        })
    }
    pub fn volume(&self) -> f64 {
        self.volume
    }
    // For surface shading only. Near-vertical sections have a clear
    // intersection on the longitudinal axis. Omit shallow intersections
    // where a circular approximation would cross empty sea.
    pub(crate) fn waterline(&self, plane: Plane) -> Option<(Vec3, f64)> {
        let Section::Round { base, top, .. } = self.section else {
            return None;
        };
        let cosine = self.axial.dot(plane.n);
        if cosine.abs() < 0.85 {
            return None;
        }
        let t = -plane.distance(self.center) / cosine;
        if t.abs() > self.half {
            return None;
        }
        let r = base + (top - base) * (0.5 + t / (2. * self.half));
        Some((self.center + self.axial * t, r))
    }
    pub(crate) fn deformed(self, pose: crate::flight::PartPose) -> Self {
        let turn = |v| pose.direction(v);
        Self {
            center: pose.point(self.center),
            axial: turn(self.axial),
            section: match self.section {
                Section::Round { u, base, top } => Section::Round {
                    u: turn(u),
                    base,
                    top,
                },
                Section::Rect { u, v } => Section::Rect {
                    u: turn(u),
                    v: turn(v),
                },
            },
            ..self
        }
    }
    fn whole(&self) -> Displaced {
        Displaced {
            volume: self.volume,
            moment: self.axial * (self.volume * self.shift),
        }
    }

    /// Water lies below the surface and above the optional bottom.
    /// Both planes have upward normals. Clip in cell-local axes to
    /// avoid subtracting large first moments at a shallow draft.
    pub fn submerged(&self, surface: Plane, bottom: Option<Plane>) -> Displaced {
        let sea = surface.relative(self.center);
        if sea.h <= -self.radius {
            return Displaced::default();
        }
        let wet = match bottom.map(|b| b.relative(self.center)) {
            None => self.below(sea),
            Some(bed) if bed.h <= -self.radius => self.below(sea),
            Some(bed) if bed.h >= self.radius => return Displaced::default(),
            Some(bed) => {
                assert!(sea.n.dot(bed.n) > 0., "bottom must face the water surface");
                let d = sea.h - bed.h;
                let width = (sea.n - bed.n).len() * self.radius;
                if d <= -width {
                    return Displaced::default();
                }
                if d >= width || width < 1e-12 {
                    // The solid half-space lies below the sea throughout
                    // the element. Parallel planes need no intersection.
                    self.below(sea) + self.below(bed).scale(-1.)
                } else {
                    // Both clipping caps can meet the hull. Put the
                    // pyramid apex on their line of intersection so
                    // neither cap contributes any volume or moment.
                    let t = sea.n.cross(bed.n).cross(sea.n);
                    let apex = sea.n * sea.h + t * ((bed.h - sea.h * sea.n.dot(bed.n)) / t.dot(t));
                    self.clip(apex, [sea, bed.opposite()])
                }
            }
        };
        if wet.volume <= 0. {
            return Displaced::default();
        }
        wet.translated(self.center)
    }

    fn below(&self, plane: Plane) -> Displaced {
        if plane.h >= self.radius {
            return self.whole();
        }
        if plane.h <= -self.radius {
            return Displaced::default();
        }
        if let Some(result) = self.straight_sides(plane) {
            return result;
        }
        self.clip(plane.n * plane.h, [plane])
    }

    // If a plane passes between two identical end caps, wet length is
    // affine over the section. Integrate its first two moments directly.
    // Use the same normalized polygon as the general clipping path to
    // avoid a jump in lift or torque as the plane reaches a cap.
    fn straight_sides(&self, plane: Plane) -> Option<Displaced> {
        let cosine = plane.n.dot(self.axial);
        let d = cosine.abs();
        let (span, cov) = match self.section {
            Section::Rect { u, v } => {
                let a = plane.n.dot(u);
                let b = plane.n.dot(v);
                (a.abs() + b.abs(), (u * a + v * b) * (1. / 3.))
            }
            Section::Round { base, top, .. } if base == top => {
                let across = plane.n - self.axial * cosine;
                let variance = base * base * ((2. + A) / 12.);
                (base * across.len(), across * variance)
            }
            _ => return None,
        };
        let height = self.half * d;
        if plane.h >= height + span {
            return Some(self.whole());
        }
        if plane.h <= -height - span {
            return Some(Displaced::default());
        }
        if d < 1e-8 || plane.h.abs() + span > height {
            return None;
        }
        let level = plane.h / d;
        let second = level * level + plane.n.dot(cov) / (d * d);
        let area = 0.5 * self.volume / self.half;
        Some(Displaced {
            volume: area * (level + self.half),
            moment: (self.axial * (0.5 * cosine.signum() * (second - self.half * self.half))
                - cov * d.recip())
                * area,
        })
    }
    fn clip<const K: usize>(&self, apex: Vec3, planes: [Plane; K]) -> Displaced {
        let half = self.axial * self.half;
        match self.section {
            Section::Rect { u, v } => {
                let ring = [u + v, v - u, (u + v) * -1., u - v];
                prism(apex, planes, ring.map(|r| r - half), ring.map(|r| r + half))
            }
            Section::Round { u, base, top } => {
                // A 16-sided proxy, normalized to match exact volume
                // and axial centroid at every upright draft.
                let v = self.axial.cross(u);
                let ring = RING.map(|[x, y]| u * x + v * y);
                prism(
                    apex,
                    planes,
                    ring.map(|r| r * base - half),
                    ring.map(|r| r * top + half),
                )
                .scale((PI / 8.) / RING[1][1])
            }
        }
    }
}

const A: f64 = 0.9238795325112867;
const B: f64 = std::f64::consts::FRAC_1_SQRT_2;
const C: f64 = 0.3826834323650898;
const RING: [[f64; 2]; 16] = [
    [1., 0.],
    [A, C],
    [B, B],
    [C, A],
    [0., 1.],
    [-C, A],
    [-B, B],
    [-A, C],
    [-1., 0.],
    [-A, -C],
    [-B, -B],
    [-C, -A],
    [0., -1.],
    [C, -A],
    [B, -B],
    [A, -C],
];

fn prism<const N: usize, const K: usize>(
    apex: Vec3,
    planes: [Plane; K],
    base: [Vec3; N],
    top: [Vec3; N],
) -> Displaced {
    // Traverse outward faces. The base has opposite winding to the top.
    let mut storage = [[Vec3::ZERO; 18]; K];
    let mut poly = |points: &[Vec3]| face(apex, planes, points, &mut storage);
    let mut sum = poly(&top) + poly(&base).scale(-1.);
    let mut a = N - 1;
    for b in 0..N {
        sum = sum + poly(&[base[a], base[b], top[b], top[a]]);
        a = b;
    }
    sum
}

// A clipped convex face gains at most one vertex per cutting plane.
// Sum signed tetrahedra about an apex on every newly created cap.
fn face<const K: usize>(
    apex: Vec3,
    planes: [Plane; K],
    points: &[Vec3],
    storage: &mut [[Vec3; 18]; K],
) -> Displaced {
    // The original face is already contiguous. Clip straight from it
    // into one scratch polygon per plane, keeping the winding unchanged.
    let mut input = points;
    for (plane, output) in planes.into_iter().zip(storage) {
        let mut a = input[input.len() - 1];
        let mut da = plane.distance(a);
        let mut end = 0;
        for &b in input {
            let db = plane.distance(b);
            if (da < 0. && db > 0.) || (da > 0. && db < 0.) {
                output[end] = a + (b - a) * (da / (da - db));
                end += 1;
            }
            if db <= 0. {
                output[end] = b;
                end += 1;
            }
            a = b;
            da = db;
        }
        if end < 3 {
            return Displaced::default();
        }
        input = &output[..end];
    }
    let a = input[0];
    let mut result = Displaced::default();
    for i in 2..input.len() {
        let b = input[i - 1];
        let c = input[i];
        let volume = (a - apex).dot((b - a).cross(c - a)) / 6.;
        result.volume += volume;
        result.moment = result.moment + ((a + b) + (apex + c)) * (0.25 * volume);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t07_water_displacement_and_roll() {
        let sea = Plane::new(Vec3::Y, 0.);
        let block = |offset, half, roll: f64| {
            Cell::new(Piece::cuboid(
                offset,
                Vec3::X,
                Vec3::Y.rotated(Vec3::X, roll),
                half,
            ))
            .unwrap()
        };
        let single = Vec3::new(1., 0.5, 0.5);
        let heave = |draft: f64| {
            block(Vec3::Y * (0.5 - draft), single, 0.)
                .submerged(sea, None)
                .volume
        };
        let (mut lo, mut hi) = (0., 1.);
        for _ in 0..32 {
            let mid = (lo + hi) * 0.5;
            if 1000. * heave(mid) < 1000. {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        assert!((hi - 0.5).abs() < 1e-8);
        for (kg, span, expected) in [(0.5, 0., 817.5), (0.3, 0., -1144.5), (0.5, 0.75, -8992.5)] {
            let mut worst: f64 = 0.;
            for degrees in [-2_f64, -1., -0.5, 0.5, 1., 2.] {
                let angle = degrees.to_radians();
                let center = Vec3::Y * (kg - 0.5);
                let hull = |z: f64, width: f64| {
                    let offset = Vec3::new(0., 0.5 - kg, z).rotated(Vec3::X, angle);
                    block(offset + center, Vec3::new(1., 0.5, width * 0.5), angle)
                        .submerged(sea, None)
                };
                let wet = if span == 0. {
                    hull(0., 1.)
                } else {
                    hull(-span, 0.5) + hull(span, 0.5)
                };
                let torque = (wet.moment - center * wet.volume).cross(Vec3::Y * 9810.).x;
                assert!((wet.volume - 1.).abs() < 0.001);
                worst = worst.max((torque / (angle * expected) - 1.).abs());
            }
            eprintln!(
                "KG={kg:.2} spacing={} m  stiffness {expected:.1} N m/rad  worst relative error {worst:.5}",
                span * 2.
            );
            assert!(worst < 0.01);
        }

        // A box straddles the dry line. Its immersed piece is exactly
        // a triangular prism extending 1 m along the shore.
        let norm = Vec3::new(-0.25, 1., 0.);
        let bed = Plane::new(norm.normalized(), -0.75 / norm.len());
        let wet = block(Vec3::X * 3., single, 0.).submerged(sea, Some(bed));
        assert!((wet.volume - 0.125).abs() < 1e-12);
        assert!((wet.center().unwrap() - Vec3::new(7. / 3., -1. / 12., 0.)).len() < 1e-12);
        let dry = block(Vec3::X * 4., single, 0.).submerged(sea, Some(bed));
        assert!(dry.volume < 1e-14);
        // An upright inverted cone of height two is half submerged.
        let cone = Cell::new(Piece::tapered(Vec3::ZERO, Vec3::Y, 2., 0., 1.)).unwrap();
        let wet = cone.submerged(sea, None);
        assert!((wet.volume - cone.volume() / 8.).abs() < 1e-12);
        assert!((wet.center().unwrap() + Vec3::Y * 0.25).len() < 1e-12);

        // Independent face sum across the range where both algorithms
        // apply. Also reverse the tank to exercise both cap directions.
        let tank = Cell::new(Piece::tapered(Vec3::ZERO, Vec3::Y, 3.45, 1.325, 1.325)).unwrap();
        for cell in [tank, block(Vec3::ZERO, single, 0.)] {
            for tilt in [0., 0.1, 0.41, PI - 0.1, PI] {
                let n = Vec3::Y.rotated(Vec3::new(1., 0., 1.).normalized(), tilt);
                for h in [-0.22, 0., 0.11] {
                    let surface = Plane::new(n, h);
                    let direct = cell.submerged(surface, None);
                    let reference = cell.clip(n * h, [surface]);
                    assert!((direct.volume - reference.volume).abs() < 1e-11);
                    assert!((direct.moment - reference.moment).len() < 1e-11);
                }
            }
        }
    }
}
