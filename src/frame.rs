//! Six-axis small-displacement flexibility in the transported craft frame.
//! Baked once for each half-member and fitting. SI throughout.
use super::{Loads, Tensor, Vec3};
use std::ops::{Add, Mul, Sub};

/// Displacement of a member center and infinitesimal rotation about that
/// center. The bulk translation and attitude live in Flight.
#[derive(Debug, Default, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Deflection {
    pub translation: Vec3,
    pub rotation: Vec3,
}

impl Deflection {
    /// Evaluate this twist at a point offset by arm.
    pub fn at(self, arm: Vec3) -> Vec3 {
        self.translation + self.rotation.cross(arm)
    }
    pub(super) fn shifted(self, arm: Vec3) -> Self {
        Self {
            translation: self.at(arm),
            ..self
        }
    }
    pub(super) fn work(self, wrench: Loads) -> f64 {
        self.translation.dot(wrench.force) + self.rotation.dot(wrench.torque)
    }
}

impl Add for Deflection {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self {
            translation: self.translation + rhs.translation,
            rotation: self.rotation + rhs.rotation,
        }
    }
}

impl Sub for Deflection {
    type Output = Self;
    fn sub(self, rhs: Self) -> Self {
        Self {
            translation: self.translation - rhs.translation,
            rotation: self.rotation - rhs.rotation,
        }
    }
}

impl Mul<f64> for Deflection {
    type Output = Self;
    fn mul(self, k: f64) -> Self {
        Self {
            translation: self.translation * k,
            rotation: self.rotation * k,
        }
    }
}

/// A finite, orthogonal part transform relative to the baked mesh.
/// The rigid body still carries all world-space rotation and translation.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PartPose {
    vector: Vec3,
    scalar: f64,
    offset: Vec3,
}

impl PartPose {
    // Even the sign of zero can propagate to a force component in a replay.
    pub(crate) fn same_bits(self, other: Self) -> bool {
        let bits = |pose: Self| {
            [
                pose.vector.x,
                pose.vector.y,
                pose.vector.z,
                pose.scalar,
                pose.offset.x,
                pose.offset.y,
                pose.offset.z,
            ]
            .map(f64::to_bits)
        };
        bits(self) == bits(other)
    }

    pub const IDENTITY: Self = Self {
        vector: Vec3::ZERO,
        scalar: 1.,
        offset: Vec3::ZERO,
    };

    pub(crate) fn new(center: Vec3, deflection: Deflection) -> Self {
        // A normalized [angle/2, 1] quaternion matches the small-angle
        // frame kinematics through second order and cannot shear a rim.
        let half = deflection.rotation * 0.5;
        let scalar = (1. + half.dot(half)).sqrt().recip();
        let mut pose = Self {
            vector: half * scalar,
            scalar,
            offset: Vec3::ZERO,
        };
        pose.offset = center - pose.direction(center) + deflection.translation;
        pose
    }

    pub fn direction(self, v: Vec3) -> Vec3 {
        let u = self.vector;
        v + u.cross(u.cross(v) + v * self.scalar) * 2.
    }

    pub(crate) fn inverse_direction(self, v: Vec3) -> Vec3 {
        let u = self.vector;
        v + u.cross(u.cross(v) - v * self.scalar) * 2.
    }

    /// Translate in the deformed vehicle frame, leaving the rotation intact.
    pub fn translated(mut self, delta: Vec3) -> Self {
        self.offset = self.offset + delta;
        self
    }

    /// Apply a hinge rotation in the already deformed assembly frame.
    pub fn rotated_about(self, pivot: Vec3, axis: Vec3, angle: f64) -> Self {
        let (s, c) = (0.5 * angle).sin_cos();
        let u = axis * s;
        let relative = self.offset - pivot;
        Self {
            vector: self.vector * c + u * self.scalar + u.cross(self.vector),
            scalar: self.scalar * c - u.dot(self.vector),
            offset: self.offset + u.cross(u.cross(relative) + relative * c) * 2.,
        }
    }

    /// Apply a second finite transform in vehicle coordinates. Normalize
    /// the product so repeated incremental actuator steps stay orthogonal.
    pub(crate) fn then(self, next: Self) -> Self {
        let u =
            self.vector * next.scalar + next.vector * self.scalar + next.vector.cross(self.vector);
        let w = self.scalar * next.scalar - next.vector.dot(self.vector);
        let norm = (w * w + u.dot(u)).sqrt().recip();
        Self {
            vector: u * norm,
            scalar: w * norm,
            offset: next.point(self.offset),
        }
    }

    pub(crate) fn reach_change(self, radius: f64) -> f64 {
        2. * radius * self.vector.len()
    }

    pub(crate) fn turn_tensor(self, t: Tensor) -> Tensor {
        Tensor::symmetric(|v| self.direction(t.apply(self.inverse_direction(v))))
    }

    pub fn point(self, p: Vec3) -> Vec3 {
        self.offset + self.direction(p)
    }

    /// Two aligned float4 values consumed by the vertex shader.
    pub fn packed(self) -> [f32; 8] {
        let q = self.vector;
        let d = self.offset;
        [
            q.x as f32,
            q.y as f32,
            q.z as f32,
            self.scalar as f32,
            d.x as f32,
            d.y as f32,
            d.z as f32,
            0.,
        ]
    }

    pub(crate) fn angle_to(self, end: Self) -> Vec3 {
        (end.vector * self.scalar - self.vector * end.scalar + self.vector.cross(end.vector)) * 2.
    }
}

/// Thin shell section rigidities EA, kGA, EI, GJ. These effective values
/// cover lightweight walls and internal bracing in a gameplay model.
#[derive(Clone, Copy)]
pub(super) struct Section {
    pub axial: f64,
    pub shear: f64,
    pub bend: f64,
    pub twist: f64,
}

impl Section {
    pub fn shell(radius: f64, flex: f32) -> Self {
        // All four compliances scale together. Keep bending and twist
        // proportional to the inverse cube of radius at a given flex.
        let axial = 1.65e9 * radius / f64::from(flex);
        Self {
            axial,
            shear: 0.31 * axial,
            bend: 0.5 * axial * radius * radius,
            twist: 0.38 * axial * radius * radius,
        }
    }
}

/// Symmetric 6 by 6 compliance at a socket. The off-diagonal blocks
/// are a skew cross product and its transpose. Store only three entries
/// for this force/rotation coupling, keeping the hot solve matrix-free.
#[derive(Debug, Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct Compliance {
    linear: Tensor,
    angular: Tensor,
    coupling: Vec3,
}

/// Block elimination of a socket compliance. Inverting the two
/// symmetric 3x3 blocks once saves a 6x6 solve on each pulse iteration.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(super) struct Stiffness {
    inverse: Tensor,
    schur: Tensor,
    coupling: Vec3,
}

// On a straight stack the socket arms and force coupling are parallel
// to Y and both matrix blocks are diagonal. Test exact alignment once
// per solve. No tilt, twist or lateral degree of freedom is dropped.
pub(super) fn moment<const AXIAL: bool>(r: Vec3, v: Vec3) -> Vec3 {
    if AXIAL {
        Vec3::new(r.y * v.z, 0., -r.y * v.x)
    } else {
        r.cross(v)
    }
}

pub(super) fn product<const AXIAL: bool>(m: Tensor, v: Vec3) -> Vec3 {
    if AXIAL {
        Vec3::new(m.diag.x * v.x, m.diag.y * v.y, m.diag.z * v.z)
    } else {
        m.apply(v)
    }
}

impl Stiffness {
    pub fn axial(self) -> bool {
        self.coupling.x == 0.
            && self.coupling.z == 0.
            && self.inverse.axially_symmetric()
            && self.schur.axially_symmetric()
    }

    pub fn axial_blocks(self) -> (Vec3, Vec3, f64) {
        debug_assert!(self.axial());
        (self.inverse.diag, self.schur.diag, self.coupling.y)
    }

    pub fn load(self, d: Deflection) -> Loads {
        self.response::<false>(d)
    }

    pub fn response<const AXIAL: bool>(self, d: Deflection) -> Loads {
        let f = product::<AXIAL>(self.inverse, d.translation);
        let torque = product::<AXIAL>(self.schur, d.rotation - moment::<AXIAL>(self.coupling, f));
        let force = f + product::<AXIAL>(self.inverse, moment::<AXIAL>(self.coupling, torque));
        Loads { force, torque }
    }
}

// n n^T times axial, plus the orthogonal projector times transverse.
fn directional(n: Vec3, axial: f64, transverse: f64) -> Tensor {
    let mut m = Tensor::default();
    m.diag = Vec3::new(axial, axial, axial);
    m.accumulate(Tensor::shift(n), transverse - axial);
    m
}

impl Compliance {
    pub fn stiffness(self) -> Stiffness {
        let inverse = self.linear.inverse();
        let c = self.coupling;
        let schur =
            Tensor::symmetric(|v| self.angular.apply(v) + c.cross(inverse.apply(c.cross(v))));
        Stiffness {
            inverse,
            schur: schur.inverse(),
            coupling: c,
        }
    }

    #[cfg(test)]
    pub(super) fn springs(linear: f64, angular: f64) -> Self {
        Self {
            linear: directional(Vec3::X, linear.recip(), linear.recip()),
            angular: directional(Vec3::X, angular.recip(), angular.recip()),
            coupling: Vec3::ZERO,
        }
    }

    /// Integrate the section curvature along a straight cantilever from
    /// the member center to the fitting. Force is constant along it and
    /// bending moment varies linearly with distance from the fitting.
    pub fn beam(arm: Vec3, section: Section) -> Self {
        let l = arm.len();
        if l < 1e-9 {
            return Self::default();
        }
        let n = arm * l.recip();
        let bend = l / section.bend;
        Self {
            linear: directional(n, l / section.axial, l / section.shear + l * l * bend / 3.),
            angular: directional(n, l / section.twist, bend),
            coupling: arm * (0.5 * bend),
        }
    }
    /// A socket itself has independent translation and rotation limits.
    pub fn socket(normal: Vec3, radius: f64) -> Self {
        let x = (1.8e9 * radius).recip();
        let turn = x / (radius * radius);
        Self {
            linear: directional(normal, x, 2.6 * x),
            angular: directional(normal, 2.8 * turn, 2. * turn),
            coupling: Vec3::ZERO,
        }
    }
    pub fn displacement(self, w: Loads) -> Deflection {
        Deflection {
            translation: self.linear.apply(w.force) + w.torque.cross(self.coupling),
            rotation: self.angular.apply(w.torque) + self.coupling.cross(w.force),
        }
    }
}

impl Compliance {
    pub(super) fn reorient(&mut self, turn: PartPose) {
        self.linear = turn.turn_tensor(self.linear);
        self.angular = turn.turn_tensor(self.angular);
        self.coupling = turn.direction(self.coupling);
    }
}

impl Add for Compliance {
    type Output = Self;
    fn add(mut self, rhs: Self) -> Self {
        self.linear.accumulate(rhs.linear, 1.);
        self.angular.accumulate(rhs.angular, 1.);
        self.coupling = self.coupling + rhs.coupling;
        self
    }
}

/// Irreversible travel at a fitting and in its adjacent shell sections.
/// Returned work is positive even when a reversed load straightens a part.
#[derive(Debug, Default, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(super) struct Set {
    pub seam: Deflection,
    pub wall: Deflection,
    pub dissipated: f64,
    pub elastic: f64,
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(super) struct Limits {
    pub lever: f64,
    pub jam: f64,
    pub fracture: f64,
}

impl Limits {
    pub fn travel(self, d: Deflection) -> f64 {
        let r = d.rotation * self.lever;
        (d.translation.dot(d.translation) + r.dot(r)).sqrt()
    }
    pub fn reached(self, d: Deflection, threshold: f64) -> bool {
        let r = d.rotation * self.lever;
        d.translation.dot(d.translation) + r.dot(r) >= threshold * threshold
    }
}

impl Set {
    // Return toward yield along the loading ray. Shell and seam can
    // have different elastic strains and relaxation times.
    fn flow(trial: Deflection, ratio: f64, amount: f64) -> Deflection {
        if ratio > 1. {
            trial * ((1. - ratio.recip()) * amount)
        } else {
            Deflection::default()
        }
    }
    pub fn advance(
        &mut self,
        load: Loads,
        seam: Deflection,
        wall: Deflection,
        ratios: [f64; 2],
        dt: f64,
        at_fixed_pose: Option<&Stiffness>,
    ) {
        let seam = Self::flow(seam, ratios[0], dt / 0.045);
        let wall = Self::flow(wall, ratios[1], dt / 0.075);
        self.seam = self.seam + seam;
        self.wall = self.wall + wall;
        self.dissipated += if let Some(k) = at_fixed_pose {
            // The transient has already advanced the poses. At fixed
            // total strain a change p in rest length reduces the load
            // from F to F - Kp. Integrate their mean over p, including
            // the coupling between the wall and seam displacements.
            let p = seam + wall;
            let work = p.work(load) - 0.5 * p.work(k.load(p));
            debug_assert!(work >= -1e-12);
            work.max(0.)
        } else {
            // Quasistatic force control counts work at the two yield
            // surfaces. A full return gives ideal plasticity.
            seam.work(load) / ratios[0].max(1.) + wall.work(load) / ratios[1].max(1.)
        };
    }
    pub fn rest(&self) -> Deflection {
        self.seam + self.wall
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t07_exposure_reuse_preserves_signed_zero() {
        let a = PartPose::IDENTITY;
        let mut b = a;
        b.offset.z = -0.;
        assert_eq!(a, b);
        assert!(a.same_bits(a));
        assert!(!a.same_bits(b));
        b = a;
        b.vector.x = -0.;
        assert!(!a.same_bits(b));
    }

    #[test]
    fn cantilever_displacement_slope_energy_and_reciprocity() {
        let section = Section {
            axial: 1e6,
            shear: f64::INFINITY,
            bend: 2000.,
            twist: 600.,
        };
        let span = Vec3::X * 2.;
        let beam = Compliance::beam(span, section);
        let a = Loads {
            force: Vec3::Y * 15.,
            torque: Vec3::ZERO,
        };
        let b = Loads {
            force: Vec3::ZERO,
            torque: Vec3::Z * 12.,
        };
        let tip = beam.displacement(a);
        assert!((tip.translation - Vec3::Y * 0.02).len() < 1e-12);
        assert!((tip.rotation - Vec3::Z * 0.015).len() < 1e-12);
        assert!((span.cross(a.force).z - 30.).abs() < 1e-12);
        assert!((0.5 * tip.work(a) - 0.15).abs() < 1e-12);
        assert!((tip.work(b) - beam.displacement(b).work(a)).abs() < 1e-12);
        assert_eq!(beam.displacement(Loads::default()), Deflection::default());
    }

    #[test]
    fn plastic_return_keeps_work_and_a_latched_actuator_after_unload() {
        let law = Limits {
            lever: 1.,
            jam: 0.004,
            fracture: 0.020,
        };
        for steps in [1, 4, 40] {
            let mut state = Set::default();
            let mut jammed = false;
            let mut energy = 0.;
            for i in 1..=steps {
                let total = Deflection {
                    translation: Vec3::X * (0.016 * i as f64 / steps as f64),
                    ..Deflection::default()
                };
                let trial = total - state.rest();
                let load = Loads {
                    force: trial.translation * 1000.,
                    torque: Vec3::ZERO,
                };
                state.advance(
                    load,
                    trial,
                    Deflection::default(),
                    [load.force.len() / 10., 0.],
                    0.045,
                    None,
                );
                jammed |= law.reached(state.rest(), law.jam);
                assert!(!law.reached(total, law.fracture));
                energy = 500. * law.travel(total - state.rest()).powi(2);
            }
            assert!((energy + state.dissipated - 0.11).abs() < 1e-12);
            state.advance(
                Loads::default(),
                Deflection::default(),
                Deflection::default(),
                [0., 0.],
                1.,
                None,
            );
            assert!(jammed && (law.travel(state.rest()) - 0.006).abs() < 1e-12);
            let reapplied = Deflection {
                translation: Vec3::X * 0.020,
                ..Deflection::default()
            };
            assert!(law.reached(reapplied, law.fracture));
        }
    }
}
