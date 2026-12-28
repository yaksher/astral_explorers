//! Symmetric body-frame mass tensors. Store the six independent entries.
//! The same inertia must be used for a cut, contact and free rotation.
use crate::flight::Vec3;

#[derive(Debug, Default, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Tensor {
    pub diag: Vec3,
    // Matrix entries Iyz, Izx, Ixy (including the parallel-axis minus sign).
    off: Vec3,
}

/// Second moments of a tapered plate about the part's authored mass
/// station (half span, root chord center). Use the same mass station as
/// the structural node, even on a swept or tapered blade.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct PanelMass {
    chord: f64,
    thickness: f64,
    pub span: f64,
    pub sweep: f64,
    pub centroid: f64,
    variance: f64,
}

impl PanelMass {
    pub fn new(wing: crate::craft::Wing) -> Self {
        let (a, b) = (wing.root(), wing.tip());
        // A strip at u in [0,1] has mass proportional to the linear
        // chord c(u). E[c²]/12 = (a²+b²)/24, and strip centers
        // follow a straight swept line with variance Var[u].
        Self {
            chord: (a * a + b * b) / 24.,
            thickness: wing.width().powi(2) / 12.,
            span: wing.span(),
            sweep: wing.sweep_offset(),
            centroid: (a + 2. * b) / (3. * (a + b)),
            variance: (a * a + 4. * a * b + b * b) / (18. * (a + b).powi(2)),
        }
    }

    pub fn tensor(self, chord: Vec3, span: Vec3) -> Tensor {
        let normal = chord.cross(span);
        let line = span * self.span - chord * self.sweep;
        let mut tensor = Tensor::shift(line * self.centroid - span * (0.5 * self.span));
        tensor.accumulate(Tensor::shift(chord), self.chord);
        tensor.accumulate(Tensor::shift(normal), self.thickness);
        tensor.accumulate(Tensor::shift(line), self.variance);
        tensor
    }
}

impl Tensor {
    /// Sample a known symmetric linear map on an orthonormal basis.
    pub fn symmetric(apply: impl Fn(Vec3) -> Vec3) -> Self {
        let x = apply(Vec3::X);
        let y = apply(Vec3::Y);
        let z = apply(Vec3::Z);
        Self {
            diag: Vec3::new(x.x, y.y, z.z),
            off: Vec3::new(y.z, z.x, x.y),
        }
    }

    /// Inertia of a unit point mass translated by r.
    pub fn shift(Vec3 { x, y, z }: Vec3) -> Self {
        Self {
            diag: Vec3::new(y * y + z * z, x * x + z * z, x * x + y * y),
            off: Vec3::new(-y * z, -z * x, -x * y),
        }
    }

    /// Solid cylinder about its own center, per unit mass. Decompose
    /// into the axial moment and a correction perpendicular to the axis.
    pub fn cylinder(axis: Vec3, radius: f64, height: f64) -> Self {
        let axial = radius * radius * 0.5;
        let transverse = radius * radius * 0.25 + height * height / 12.;
        let mut tensor = Self {
            diag: Vec3::new(axial, axial, axial),
            off: Vec3::ZERO,
        };
        tensor.accumulate(Self::shift(axis), transverse - axial);
        tensor
    }

    /// Uniform spheroid with equatorial radius r and polar half-length b.
    pub fn spheroid(axis: Vec3, r: f64, b: f64) -> Self {
        let axial = 0.4 * r * r;
        let mut tensor = Self {
            diag: Vec3::new(axial, axial, axial),
            off: Vec3::ZERO,
        };
        tensor.accumulate(Self::shift(axis), 0.2 * (b * b - r * r));
        tensor
    }

    /// Centroid along +axis and centred inertia per kg for a uniform
    /// frustum. Integrate circular slices with weight r(t)^2 from tip
    /// to base. The axial inertia also needs the integral of r(t)^4.
    fn frustum_moments(a: f64, b: f64) -> (f64, f64, f64) {
        let (aa, ab, bb) = (a * a, a * b, b * b);
        let weight = (aa + ab + bb) / 3.;
        let mean = (aa + 2. * ab + 3. * bb) / (12. * weight);
        let second = (aa + 3. * ab + 6. * bb) / (30. * weight);
        let axial = (aa * aa + aa * ab + aa * bb + ab * bb + bb * bb) / (10. * weight);
        (mean, second - mean * mean, axial)
    }

    pub fn frustum(axis: Vec3, a: f64, b: f64, height: f64) -> (f64, Self) {
        let (mean, variance, axial) = Self::frustum_moments(a, b);
        let transverse = 0.5 * axial + height * height * variance;
        let mut tensor = Self {
            diag: Vec3::new(axial, axial, axial),
            off: Vec3::ZERO,
        };
        tensor.accumulate(Self::shift(axis), transverse - axial);
        (height * (0.5 - mean), tensor)
    }

    /// Disk normals stay parallel to the sockets, while their centers
    /// trace an inclined line. Its parallel-axis contribution includes
    /// off-diagonal terms even for equal radii.
    pub fn skewed_frustum(axis: Vec3, delta: Vec3, a: f64, b: f64, height: f64) -> (Vec3, Self) {
        let (mean, variance, axial) = Self::frustum_moments(a, b);
        let line = axis * height - delta;
        let mut tensor = Self {
            diag: Vec3::new(axial, axial, axial),
            off: Vec3::ZERO,
        };
        tensor.accumulate(Self::shift(axis), -0.5 * axial);
        tensor.accumulate(Self::shift(line), variance);
        (line * (0.5 - mean), tensor)
    }

    /// Mass properties of an uncrushable, uniform body of revolution.
    /// Combine the frusta about the profile mid-plane, then translate
    /// the result back to the actual centre of mass. Pi cancels.
    pub fn revolved(axis: Vec3, stations: &[[f32; 2]]) -> (f64, Self) {
        let half = f64::from(stations.last().unwrap()[0]) * 0.5;
        let mut mass = 0.;
        let mut first = 0.;
        let mut total = Self::default();
        for edge in stations.windows(2) {
            let [top, a] = edge[0].map(f64::from);
            let [bottom, b] = edge[1].map(f64::from);
            let length = bottom - top;
            let weight = length * (a * a + a * b + b * b);
            let (local, inner) = Self::frustum(axis, a, b, length);
            let shift = half - 0.5 * (top + bottom) + local;
            mass += weight;
            first += weight * shift;
            total.accumulate(inner, weight);
            total.accumulate(Self::shift(axis * shift), weight);
        }
        let shift = first / mass;
        let mut own = Self::default();
        own.accumulate(total, 1. / mass);
        own.accumulate(Self::shift(axis * shift), -1.);
        (shift, own)
    }

    pub fn accumulate(&mut self, other: Self, scale: f64) {
        self.diag = self.diag + other.diag * scale;
        self.off = self.off + other.off * scale;
    }

    pub fn apply(self, v: Vec3) -> Vec3 {
        let Vec3 { x, y, z } = self.diag;
        let Vec3 { x: a, y: b, z: c } = self.off;
        Vec3::new(
            x * v.x + c * v.y + b * v.z,
            c * v.x + y * v.y + a * v.z,
            b * v.x + a * v.y + z * v.z,
        )
    }

    pub fn inverse(self) -> Self {
        let Vec3 { x, y, z } = self.diag;
        let Vec3 { x: a, y: b, z: c } = self.off;
        let diag = Vec3::new(y * z - a * a, z * x - b * b, x * y - c * c);
        let off = Vec3::new(b * c - x * a, a * c - y * b, a * b - z * c);
        let det = x * diag.x + c * off.z + b * off.y;
        debug_assert!(det > 0.);
        let inv = det.recip();
        Self {
            diag: diag * inv,
            off: off * inv,
        }
    }

    /// Exact symmetry about the vehicle's longitudinal axis. Even a
    /// small imbalance can accumulate phase error over a long coast.
    pub fn axially_symmetric(self) -> bool {
        self.diag.x == self.diag.z && self.off == Vec3::ZERO
    }

    pub fn trace(self) -> f64 {
        self.diag.x + self.diag.y + self.diag.z
    }

    /// A symmetric matrix's spectral norm is at most its maximum
    /// absolute row sum. Use on I^-1 to bound angular acceleration.
    pub fn norm_bound(self) -> f64 {
        let Vec3 { x, y, z } = self.diag;
        let Vec3 { x: a, y: b, z: c } = self.off;
        (x.abs() + b.abs() + c.abs())
            .max(y.abs() + a.abs() + c.abs())
            .max(z.abs() + a.abs() + b.abs())
    }
}

/// Invert once when mass or geometry changes, never inside the attitude
/// substeps or a contact iteration.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Inertia {
    pub body: Tensor,
    pub inverse: Tensor,
}

impl Inertia {
    pub fn new(body: Tensor) -> Self {
        Self {
            body,
            inverse: body.inverse(),
        }
    }
}

#[test]
fn skewed_frustum_matches_numerical_integration_of_translated_disks() {
    let (a, b, height) = (0.4, 0.7, 2.);
    let offset = Vec3::new(0.7, 0., -0.12);
    let (center, shape) = Tensor::skewed_frustum(Vec3::Y, offset, a, b, height);
    let mut mass = 0.;
    let mut first = Vec3::ZERO;
    let mut total = Tensor::default();
    for i in 0..10000 {
        let u = (f64::from(i) + 0.5) / 10000.;
        let r = a + (b - a) * u;
        let p = (Vec3::Y * height - offset) * (0.5 - u);
        first = first + p * (r * r);
        total.accumulate(Tensor::shift(p - center), r * r);
        total.accumulate(Tensor::cylinder(Vec3::Y, r, 0.), r * r);
        mass += r * r;
    }
    total.accumulate(shape, -mass);
    assert!((first - center * mass).len() < 1e-7 * mass);
    assert!(total.norm_bound() < 1e-7 * mass);
}

#[test]
fn revolved_mass_is_invariant_under_extra_collinear_stations() {
    for axis in [Vec3::Y, Vec3::new(0.6, 0.8, 0.)] {
        let (shift, expected) = Tensor::frustum(axis, 0.125, 1.125, 2.);
        let (actual, split) = Tensor::revolved(
            axis,
            &[[0., 0.125], [0.5, 0.375], [1.5, 0.875], [2., 1.125]],
        );
        assert!((actual - shift).abs() < 1e-12);
        assert!((split.diag - expected.diag).len() < 1e-12);
        assert!((split.off - expected.off).len() < 1e-12);
    }
}
