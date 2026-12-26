//! Swept contact between two independently moving pieces of a vehicle.
//! All inputs share an epoch and axes. Work in the first mass center's
//! translating frame, including for the contact points. No time sampling
//! based on object size or speed, and no heap allocation during a query.
use crate::flight::Vec3;
#[path = "beam_ray.rs"]
mod beam_ray;
#[path = "box_cast.rs"]
mod box_cast;
#[path = "displacement.rs"]
pub mod displacement;

/// Candidate interval for two center paths with combined bounding radius
/// `radius`. The pair must be close at the *same time*. A radius can include
/// both bodies' rotational reach or a bound on deviation from a chord.
pub fn sphere_window(offset: Vec3, velocity: Vec3, radius: f64, duration: f64) -> Option<[f64; 2]> {
    let speed2 = velocity.dot(velocity);
    let radius2 = radius * radius;
    if speed2 == 0. {
        return (offset.dot(offset) <= radius2).then_some([0., duration]);
    }
    let center = -offset.dot(velocity) / speed2;
    let closest = offset + velocity * center;
    let chord2 = radius2 - closest.dot(closest);
    if chord2 < 0. {
        return None;
    }
    let half = (chord2 / speed2).sqrt();
    let first = (center - half).max(0.);
    let last = (center + half).min(duration);
    (first <= last).then_some([first, last])
}

// Nearby poses in a wreck often separate on the same plane. Keep
// directions only. Aliasing, a cold worker, or an unrelated earlier
// encounter can change the guess. Each rejection needs a fresh proof.
const DIRECTION_BITS: u32 = 10;
const DIRECTIONS: usize = 1 << DIRECTION_BITS;
thread_local! {
    static NORMALS: [std::cell::Cell<Vec3>; DIRECTIONS] =
        const { [const { std::cell::Cell::new(Vec3::ZERO) }; DIRECTIONS] };
}

#[inline]
fn direction_slot(d: Vec3) -> usize {
    // Keep nine mantissa bits. Around the sizes of stock parts this
    // groups offsets into roughly 6–12 cm bins, on either side of zero.
    let q = |x: f64| (x + 64.).to_bits() >> 43;
    ((q(d.x) ^ q(d.y).rotate_left(19) ^ q(d.z).rotate_left(39)).wrapping_mul(0x9e3779b97f4a7c15)
        >> (64 - DIRECTION_BITS)) as usize
}

/// A convex piece in its initial orientation. Axis Y runs from base to
/// top. Offsets are relative to the mass center, in metres.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Piece {
    offset: Vec3,
    form: Form,
}

/// The collision envelope across the piece at a particular axial station.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CrossSection {
    Disk {
        center: Vec3,
        axis: Vec3,
        radius: f64,
    },
    Rectangle {
        center: Vec3,
        u: Vec3,
        v: Vec3,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
enum Form {
    Sphere(f64),
    Box {
        axes: [Vec3; 3],
        half: Vec3,
    },
    Taper {
        axis: Vec3,
        half: f64,
        base: f64,
        top: f64,
    },
}

#[derive(Clone, Copy)]
struct Cylinder {
    axis: Vec3,
    half: f64,
    radius: f64,
}

// Equal numeric poses with different signed zeros can select different
// caps. Compare the actual inputs, never enum padding or just the hash.
fn same_vector(a: Vec3, b: Vec3) -> bool {
    [a.x, a.y, a.z].map(f64::to_bits) == [b.x, b.y, b.z].map(f64::to_bits)
}

impl Piece {
    pub(crate) fn cross_section(self, point: Vec3) -> CrossSection {
        let d = point - self.offset;
        match self.form {
            Form::Box {
                axes: [x, y, z],
                half,
            } => CrossSection::Rectangle {
                center: self.offset + y * d.dot(y).clamp(-half.y, half.y),
                u: x * half.x,
                v: z * half.z,
            },
            Form::Taper {
                axis,
                half,
                base,
                top,
            } => {
                let h = d.dot(axis).clamp(-half, half);
                CrossSection::Disk {
                    center: self.offset + axis * h,
                    axis,
                    radius: base + (top - base) * (0.5 + 0.5 * h / half),
                }
            }
            Form::Sphere(r) => {
                let y = d.y.clamp(-r, r);
                CrossSection::Disk {
                    center: self.offset + Vec3::Y * y,
                    axis: Vec3::Y,
                    radius: (r * r - y * y).sqrt(),
                }
            }
        }
    }

    fn same_pose(self, other: Self) -> bool {
        same_vector(self.offset, other.offset)
            && match (self.form, other.form) {
                (
                    Form::Taper {
                        axis,
                        half,
                        base,
                        top,
                    },
                    Form::Taper {
                        axis: x,
                        half: h,
                        base: b,
                        top: t,
                    },
                ) => {
                    same_vector(axis, x)
                        && [half, base, top].map(f64::to_bits) == [h, b, t].map(f64::to_bits)
                }
                (
                    Form::Box {
                        axes: [x, y, z],
                        half,
                    },
                    Form::Box {
                        axes: [a, b, c],
                        half: d,
                    },
                ) => {
                    same_vector(half, d)
                        && same_vector(x, a)
                        && same_vector(y, b)
                        && same_vector(z, c)
                }
                _ => false,
            }
    }

    // Neighbouring bands of the same revolved shell share one rim.
    // Compare in the baked part frame. The centres came through f32
    // placement, whereas the shared radius came from the same ring.
    pub(crate) fn joins_below(&self, next: &Self) -> bool {
        let Form::Taper {
            axis, half, base, ..
        } = self.form
        else {
            return false;
        };
        let Form::Taper {
            axis: lower,
            half: depth,
            top,
            ..
        } = next.form
        else {
            return false;
        };
        if base != top || axis != lower {
            return false;
        }
        let gap = self.offset - next.offset - axis * (half + depth);
        // Allow 10 micrometres of centre rounding at assembly scale.
        gap.dot(gap) < 1e-10
    }

    fn cylinder(self) -> Option<Cylinder> {
        match self.form {
            Form::Taper {
                axis,
                half,
                base,
                top,
            } if base == top => Some(Cylinder {
                axis,
                half,
                radius: base,
            }),
            _ => None,
        }
    }

    pub fn sphere(offset: Vec3, radius: f64) -> Self {
        assert!(radius.is_finite() && radius > 0.);
        Self {
            offset,
            form: Form::Sphere(radius),
        }
    }

    /// Orthogonal right and up axes and half lengths along X, Y, Z.
    pub fn cuboid(offset: Vec3, right: Vec3, up: Vec3, half: Vec3) -> Self {
        assert!(half.x > 0. && half.y > 0. && half.z > 0. && half.dot(half).is_finite());
        let up = up.normalized();
        let front = right.cross(up).normalized();
        assert!(front.dot(front) > 0.99);
        let axes = [up.cross(front), up, front];
        Self {
            offset,
            form: Form::Box { axes, half },
        }
    }

    /// Cylinder, cone or frustum with circular end faces.
    pub fn tapered(offset: Vec3, axis: Vec3, length: f64, base: f64, top: f64) -> Self {
        assert!(axis.dot(axis) > 0. && axis.dot(axis).is_finite());
        assert!(
            length > 0.
                && base >= 0.
                && top >= 0.
                && base + top > 0.
                && (length + base + top).is_finite()
        );
        Self {
            offset,
            form: Form::Taper {
                axis: axis.normalized(),
                half: 0.5 * length,
                base,
                top,
            },
        }
    }

    pub(crate) fn bounds(self) -> (Vec3, f64) {
        (self.offset, self.size())
    }

    /// Axis-aligned enclosure of the shape about its local center.
    /// The larger cap encloses both ends of any tapered profile.
    pub(crate) fn half_extents(self) -> Vec3 {
        match self.form {
            Form::Sphere(r) => Vec3::new(r, r, r),
            Form::Box {
                axes: [x, y, z],
                half: h,
            } => {
                let extent = |i: f64, j: f64, k: f64| i.abs() * h.x + j.abs() * h.y + k.abs() * h.z;
                Vec3::new(
                    extent(x.x, y.x, z.x),
                    extent(x.y, y.y, z.y),
                    extent(x.z, y.z, z.z),
                )
            }
            Form::Taper {
                axis,
                half,
                base,
                top,
            } => {
                let r = base.max(top);
                let extent = |n: f64, m: f64, k: f64| half * n.abs() + r * (m * m + k * k).sqrt();
                let Vec3 { x, y, z } = axis;
                Vec3::new(extent(x, y, z), extent(y, x, z), extent(z, x, y))
            }
        }
    }

    pub(crate) fn translated(mut self, delta: Vec3) -> Self {
        self.offset = self.offset + delta;
        self
    }

    pub(crate) fn deformed(self, pose: crate::flight::PartPose) -> Self {
        let mut out = self.transform(|v| pose.direction(v));
        out.offset = pose.point(self.offset);
        out
    }

    pub(crate) fn placed(mut self, center: Vec3, turn: impl Fn(Vec3) -> Vec3) -> Self {
        self.offset = self.offset - center;
        self.transform(turn)
    }

    /// Fold the outer edge inward while the root stays on its bearing.
    pub(crate) fn fold_fin(&mut self, travel: f64) {
        let Form::Box { axes, half } = &mut self.form else {
            unreachable!("fin support is a box")
        };
        let d = 0.5 * travel;
        debug_assert!(d >= 0. && d < half.x);
        half.x -= d;
        self.offset = self.offset - axes[0] * d;
    }

    /// The outer jaws collapse toward the rail's center. Its material
    /// stays in the same rigid body and it keeps a finite footprint.
    pub(crate) fn fold_rail(&mut self, scale: f64) {
        let Form::Box { half, .. } = &mut self.form else {
            unreachable!("rail hull is a box")
        };
        debug_assert!(scale > 0. && scale <= 1.);
        half.z *= scale;
    }

    // A crushed tank uses an inset circular section shared with its
    // ground rings. The half-length and both socket stations stay fixed.
    pub(crate) fn narrow(&mut self, shift: Vec3, radius: f64) {
        let Form::Taper { base, top, .. } = &mut self.form else {
            unreachable!("tank wall is a circular extrusion")
        };
        debug_assert!(radius > 0. && radius <= *base && *base == *top);
        *base = radius;
        *top = radius;
        self.offset = self.offset + shift;
    }

    /// Move a casing section inward while keeping its far wall in
    /// place. A pointed tip retreats along the original cone so its
    /// new apex stays inside the old solid.
    pub(crate) fn inset_section(&mut self, shift: Vec3, shrink: f64) {
        let Form::Taper {
            axis,
            half,
            base,
            top,
        } = &mut self.form
        else {
            unreachable!("a casing consists of tapered sections")
        };
        debug_assert!(shrink >= 0. && shrink < *base);
        self.offset = self.offset + shift;
        if *top == 0. {
            let step = *half * shrink / *base;
            *half -= step;
            self.offset = self.offset - *axis * step;
        } else {
            debug_assert!(shrink < *top);
            *top -= shrink;
        }
        *base -= shrink;
    }

    /// The largest centred disc still inside a dented engine mount
    /// loses its radius by the full travel of the struck wall. The bell
    /// itself remains coaxial and its outlet keeps its original diameter.
    pub(crate) fn trim_throat(&mut self, travel: f64) {
        let Form::Taper { top, .. } = &mut self.form else {
            unreachable!("engine bell is a tapered extrusion")
        };
        debug_assert!(travel >= 0. && travel < *top);
        *top -= travel;
    }

    /// Trim the narrow end of a pod, preserving the taper and shoulder.
    pub(crate) fn crush_cap(&mut self, depth: f64, growth: f64) {
        let Form::Taper {
            axis, half, top, ..
        } = &mut self.form
        else {
            unreachable!()
        };
        assert!(depth < 2. * *half);
        *half -= depth * 0.5;
        *top += growth;
        self.offset = self.offset - *axis * (0.5 * depth);
    }

    /// The engine skirt folds up from the bottom, leaving its mount fixed.
    pub(crate) fn crush_base(&mut self, depth: f64, shrink: f64) {
        let Form::Taper {
            axis, half, base, ..
        } = &mut self.form
        else {
            unreachable!("bell is a tapered extrusion")
        };
        let shift = 0.5 * depth;
        assert!(shift < *half);
        *half -= shift;
        *base -= shrink;
        self.offset = self.offset + *axis * shift;
    }

    fn size(self) -> f64 {
        match self.form {
            Form::Sphere(r) => r,
            Form::Box { half, .. } => half.len(),
            Form::Taper {
                half, base, top, ..
            } => (half * half + base.max(top).powi(2)).sqrt(),
        }
    }

    pub(crate) fn rotated(self, spin: Vec3, t: f64) -> Self {
        let rate2 = spin.dot(spin);
        if t == 0. || rate2 == 0. {
            return self;
        }
        let speed = rate2.sqrt();
        let n = spin * speed.recip();
        let (s, c) = (speed * t).sin_cos();
        let turn = |p: Vec3| p * c + n.cross(p) * s + n * (n.dot(p) * (1. - c));
        self.transform(turn)
    }

    pub(crate) fn transform(self, turn: impl Fn(Vec3) -> Vec3) -> Self {
        let offset = turn(self.offset);
        let form = match self.form {
            Form::Sphere(r) => Form::Sphere(r),
            Form::Box { axes, half } => Form::Box {
                axes: axes.map(turn),
                half,
            },
            Form::Taper {
                axis,
                half,
                base,
                top,
            } => Form::Taper {
                axis: turn(axis),
                half,
                base,
                top,
            },
        };
        Self { offset, form }
    }

    #[inline]
    fn projection(&self, n: Vec3) -> f64 {
        match self.form {
            Form::Box {
                axes: [x, y, z],
                half: h,
            } => h.x * n.dot(x).abs() + h.y * n.dot(y).abs() + h.z * n.dot(z).abs(),
            Form::Taper {
                axis,
                half,
                base,
                top,
            } => {
                let s = n.dot(axis) * half;
                let r = n.cross(axis).len();
                (base * r - s).max(top * r + s)
            }
            Form::Sphere(r) => r * n.len(),
        }
    }

    /// Project both endpoint centers on one axis. Each supplied rotation
    /// gives the turn vector and maximum point travel over this interval.
    /// The margin covers all other motion, including departure from the
    /// chord. Scale it by the length of the (possibly non-unit) direction.
    pub(crate) fn prior_clear(
        &self,
        other: &Self,
        delta: Vec3,
        drift: Vec3,
        margin: f64,
        rotations: Option<[(Vec3, f64); 2]>,
    ) -> bool {
        let n = NORMALS.with(|entries| entries[direction_slot(delta)].get());
        let d = delta.dot(n) + drift.dot(n).min(0.);
        if d <= 0. {
            return false;
        }
        let width = self.projection(n) + other.projection(n * -1.);
        let length = n.len();
        let skin = (margin + SUPPORT_BAND + TOL) * length;
        let Some([a, b]) = rotations else {
            return d - width > skin;
        };
        if d - width > skin + (a.1 + b.1) * length {
            return true;
        }
        if delta.dot(n) - width <= skin {
            return false;
        }
        // On normalized time [0, 1], the projected velocity of any
        // point r starts at (n × turn)·r. Its derivative has magnitude
        // at most |n × turn| times maximum point travel. Bound the
        // resulting quadratic by the line joining its endpoint bounds.
        // Maximize over the entire shape, including its offset from the
        // spin center. The two ends can have different support points.
        let bound = |p: &Piece, n: Vec3, (turn, reach): (Vec3, f64)| {
            let tilt = n.cross(turn);
            p.projection(n + tilt) + tilt.dot(p.offset) + 0.5 * tilt.len() * reach
        };
        (delta + drift).dot(n) > skin + bound(self, n, a) + bound(other, n * -1., b)
    }

    /// A taper fits in a cylinder with the larger of its two radii.
    /// Delta joins the piece centers. Travel bounds the relative motion
    /// of any points over the entire trial, including the curved path.
    #[inline]
    pub(crate) fn bounds_separate(self, other: Self, delta: Vec3, travel: f64) -> bool {
        let bounds = |p: Self| match p.form {
            Form::Taper {
                axis,
                half,
                base,
                top,
            } => Some((axis, half, base.max(top))),
            _ => None,
        };
        let box_pair = match (self.form, other.form) {
            (Form::Box { axes, half }, _) => Some((axes, half, other)),
            (_, Form::Box { axes, half }) => Some((axes, half, self)),
            _ => None,
        };
        if let Some((axes, half, piece)) = box_pair {
            let Some((axis, h, radius)) = bounds(piece) else {
                return false;
            };
            // Bound the taper by a cylinder. On each box face normal
            // its half-width is h |cos| + r |sin|. Accumulate the
            // projection of the box onto the cylinder axis as well.
            let margin = travel + SUPPORT_BAND + TOL;
            let spans = [half.x, half.y, half.z];
            let mut cap = h + margin;
            for i in 0..3 {
                let n = axes[i];
                let cos = n.dot(axis).abs();
                let width = spans[i] + h * cos + margin;
                let excess = delta.dot(n).abs() - width;
                if excess > 0. {
                    let cross = n.cross(axis);
                    if excess * excess > radius * radius * cross.dot(cross) {
                        return true;
                    }
                }
                cap += spans[i] * cos;
            }
            if delta.dot(axis).abs() > cap {
                return true;
            }
            // A skew edge can miss the wall even when all four face
            // axes overlap. Project on their common perpendicular
            // without normalizing it. Ignore nearly parallel axes.
            for (i, j, k) in [(0, 1, 2), (1, 2, 0), (2, 0, 1)] {
                let n = axes[i].cross(axis);
                let length2 = n.dot(n);
                let excess = delta.dot(n).abs()
                    - spans[j] * n.dot(axes[j]).abs()
                    - spans[k] * n.dot(axes[k]).abs();
                if excess > 0.
                    && length2 > 1e-10
                    && excess * excess > (radius + margin).powi(2) * length2
                {
                    return true;
                }
            }
            return false;
        }
        let (Some((a, ha, ra)), Some((b, hb, rb))) = (bounds(self), bounds(other)) else {
            return false;
        };
        let dot = a.dot(b);
        // Keep the common perpendicular accurate for nearly parallel axes.
        let n = a.cross(b - a * 1_f64.copysign(dot));
        let sin = n.len();
        let cos = dot.abs();
        // Round outward by the solver's distance tolerance at tangency.
        let margin = travel + SUPPORT_BAND + TOL;
        let width = ra + rb + margin;
        // Test both cap normals and the common perpendicular, then
        // project onto each transverse plane. The other axis projects
        // to a segment of half length h sin(theta), padded by its radius.
        let cross_a = a.cross(delta);
        let cross_b = b.cross(delta);
        delta.dot(a).abs() > ha + hb * cos + rb * sin + margin
            || delta.dot(b).abs() > hb + ha * cos + ra * sin + margin
            || (sin > 1e-5 && delta.dot(n).abs() > width * sin)
            || cross_a.dot(cross_a) > (width + hb * sin).powi(2)
            || cross_b.dot(cross_b) > (width + ha * sin).powi(2)
    }

    pub(crate) fn reach(self, spin: Vec3) -> f64 {
        // A centered sphere cannot close a gap by spinning. For a body
        // of revolution only the angular component tilting its axis counts.
        spin.cross(self.offset).len()
            + match self.form {
                Form::Sphere(_) => 0.,
                Form::Box { .. } => spin.len() * self.size(),
                Form::Taper { axis, .. } => spin.cross(axis).len() * self.size(),
            }
    }

    // For any rotating point r, |n·(ω × (ω × r))| is bounded by
    // |n × ω| |ω × r|. Include the full rim speed here, since the
    // chord argument follows a material point even on a spinning cap.
    pub(crate) fn acceleration(self, spin: Vec3, normal: Vec3) -> f64 {
        if spin == Vec3::ZERO {
            return 0.;
        }
        let rim = if matches!(self.form, Form::Sphere(_)) {
            0.
        } else {
            spin.len() * self.size()
        };
        spin.cross(normal).len() * (spin.cross(self.offset).len() + rim)
    }

    /// Bound a material-point correspondence over every pose. For a
    /// round piece, carry the rim with the minimum rotation taking its
    /// old axis into its new axis. The corresponding angular velocity
    /// u = ω - axis (ω·axis) has constant magnitude |ω × axis|. Its
    /// derivative has magnitude |u| |ω·axis|, so a transported point
    /// accelerates by at most (|du/dt| + |u|²) times its radius.
    fn curvature(self, spin: Vec3) -> f64 {
        let omega = spin.len();
        let local = match self.form {
            Form::Sphere(_) => 0.,
            Form::Box { .. } => omega * omega,
            Form::Taper { axis, .. } => {
                let rate = spin.cross(axis).len();
                rate * (spin.dot(axis).abs() + rate)
            }
        };
        omega * spin.cross(self.offset).len() + local * self.size()
    }

    /// Signed distance and outward normal at the closest surface feature.
    /// A sphere cast only needs this point query, even at a corner or rim.
    pub(crate) fn nearest(self, point: Vec3) -> (f64, Vec3) {
        let p = point - self.offset;
        match self.form {
            Form::Sphere(r) => {
                let len = p.len();
                (len - r, if len > 0. { p * len.recip() } else { Vec3::X })
            }
            Form::Box { axes, half } => {
                let mut high = f64::NEG_INFINITY;
                let mut normal = Vec3::ZERO;
                let mut outside = Vec3::ZERO;
                for (axis, r) in axes.into_iter().zip([half.x, half.y, half.z]) {
                    let d = p.dot(axis);
                    let gap = d.abs() - r;
                    if gap > high {
                        high = gap;
                        normal = axis * 1_f64.copysign(d);
                    }
                    outside = outside + axis * gap.max(0.).copysign(d);
                }
                if high <= 0. {
                    (high, normal)
                } else {
                    let len = outside.len();
                    (len, outside * len.recip())
                }
            }
            Form::Taper {
                axis,
                half,
                base,
                top,
            } => {
                // Work in the meridian plane. The nearest point is on one
                // of two disks, their rims, or the segment between rims.
                let y = p.dot(axis);
                let flat = p - axis * y;
                let rho = flat.len();
                let radial = if rho > 1e-14 {
                    flat * rho.recip()
                } else {
                    axis.cross(if axis.x.abs() < 0.9 { Vec3::X } else { Vec3::Z })
                        .normalized()
                };
                let h = 2. * half;
                let dr = top - base;
                let len = (h * h + dr * dr).sqrt();
                let side = (h * (rho - base) - dr * (y + half)) / len;
                let cap = y.abs() - half;
                if side <= 0. && cap <= 0. {
                    return if side > cap {
                        (side, (radial * h - axis * dr) * len.recip())
                    } else {
                        (cap, axis * 1_f64.copysign(y))
                    };
                }
                let t = (((rho - base) * dr + (y + half) * h) / (len * len)).clamp(0., 1.);
                // On the sloping wall the unit normal is known directly.
                // Normalizing the difference of two almost coincident
                // points loses the direction at a near-tangent contact.
                if side >= 0. && t > 0. && t < 1. {
                    return (side, (radial * h - axis * dr) * len.recip());
                }
                let mut delta = radial * (rho - base - t * dr) + axis * (y + half - t * h);
                for (height, radius) in [(-half, base), (half, top)] {
                    let disk = radial * (rho - radius).max(0.) + axis * (y - height);
                    if disk.dot(disk) < delta.dot(delta) {
                        delta = disk;
                    }
                }
                let dist = delta.len();
                if dist < 1e-15 {
                    (0., axis * 1_f64.copysign(y))
                } else {
                    (dist, delta * dist.recip())
                }
            }
        }
    }

    fn cap(self, n: Vec3) -> Option<(Vec3, f64, Vec3)> {
        self.aligned_cap(n, CAP_ALIGNMENT)
    }

    fn aligned_cap(self, n: Vec3, min_dot: f64) -> Option<(Vec3, f64, Vec3)> {
        let Form::Taper {
            axis,
            half,
            base,
            top,
        } = self.form
        else {
            return None;
        };
        let s = axis.dot(n);
        if s.abs() < min_dot {
            return None;
        }
        let out = axis * 1_f64.copysign(s);
        let r = if s > 0. { top } else { base };
        Some((self.offset + out * half, r, out))
    }

    /// Extreme point along a unit direction. Return face centers on a
    /// tie to avoid introducing gratuitous torques at flat interfaces.
    #[inline(always)]
    pub(crate) fn support(self, d: Vec3) -> Vec3 {
        let edge = |v: f64, half: f64| {
            if v.abs() < 1e-14 {
                0.
            } else {
                half.copysign(v)
            }
        };
        self.offset
            + match self.form {
                Form::Sphere(r) => d * r,
                Form::Box {
                    axes: [x, y, z],
                    half: h,
                } => x * edge(d.dot(x), h.x) + y * edge(d.dot(y), h.y) + z * edge(d.dot(z), h.z),
                Form::Taper {
                    axis,
                    half,
                    base,
                    top,
                } => {
                    let a = d.dot(axis);
                    // A nearly axial direction is common between flat caps.
                    // Subtracting the axial component then normalizing
                    // magnifies its roundoff and puts the witness off the
                    // disk. The outer cross keeps the result in the plane.
                    let radial = axis.cross(d.cross(axis));
                    let len = radial.len();
                    let flat = if len < 1e-14 {
                        Vec3::ZERO
                    } else {
                        radial * len.recip()
                    };
                    let slope = 2. * half * a + (top - base) * len;
                    if slope.abs() <= 1e-14 {
                        flat * ((base + top) * 0.5)
                    } else if slope > 0. {
                        axis * half + flat * top
                    } else {
                        flat * base - axis * half
                    }
                }
            }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Path {
    pub piece: Piece,
    pub center: Vec3,
    pub velocity: Vec3,
    /// Inertial angular velocity, radians per second.
    pub spin: Vec3,
}

impl Path {
    /// A candidate unit normal and a lower bound on separation.
    /// Even for an overlap, only a support plane can certify the bound.
    pub(crate) fn support_plane(self, other: Self, hint: Vec3) -> (Vec3, f64) {
        let pair = Pair {
            a: self.piece,
            b: other.piece,
            delta: other.center - self.center,
        };
        let n = pair.gap(Some(hint)).normal;
        let gap = -self.overlap(other, n);
        if gap <= 0. && gap > -GRAZE_GAP {
            // The closest simplex can stop inside the numerical skin.
            // Pull the faces apart to recover a sharper normal, then
            // check the plane on the original, unshifted shapes.
            let probe = Pair {
                delta: pair.delta + n * GRAZE_GAP,
                ..pair
            };
            let m = probe.gap(Some(n)).normal;
            let exact = -self.overlap(other, m);
            if exact > gap {
                return (m, exact);
            }
        }
        (n, gap)
    }

    /// Signed overlap along a known unit normal. A positive projection
    /// alone is insufficient to establish a contact.
    pub(crate) fn overlap(self, other: Self, normal: Vec3) -> f64 {
        let delta = self.center - other.center;
        (delta + self.piece.support(normal) - other.piece.support(normal * -1.)).dot(normal)
    }

    pub(crate) fn at(self, time: f64) -> Self {
        Self {
            center: self.center + self.velocity * time,
            piece: self.piece.rotated(self.spin, time),
            ..self
        }
    }
}

// Match the ground solver's allowance for coplanar supports.
pub(crate) const PATCH_GAP: f64 = 0.00018;

/// A flat contact can support a moment across the common area. An edge
/// graze or an isolated point must retain its original witness.
pub(crate) fn patch(a: Path, b: Path, h: Touch) -> impl Iterator<Item = Touch> {
    patch_points(a, b, h, false)
}

/// The site supplies a fixed supporting edge. In free flight two
/// independently turning bodies must retain the first rim witness.
pub(crate) fn wall_patch(a: Path, b: Path, h: Touch) -> impl Iterator<Item = Touch> {
    patch_points(a, b, h, true)
}

fn patch_points(a: Path, b: Path, h: Touch, wall: bool) -> impl Iterator<Item = Touch> {
    let (points, count) = match (a.piece.form, b.piece.form) {
        (Form::Box { .. }, Form::Box { .. }) => box_cast::patch(a, b, h),
        (Form::Box { .. }, Form::Taper { .. }) => rim_patch(a, b, h, false, wall),
        (Form::Taper { .. }, Form::Box { .. }) => rim_patch(b, a, h, true, wall),
        _ => cap_patch(a, b, h)
            .map(|p| (p, 4))
            .or_else(|| barrel_patch(a, b, h)),
    }
    .unwrap_or(([h; 4], 1));
    points.into_iter().take(count)
}

/// Two parallel cylinder walls can carry pressure at both ends of
/// their overlap. A single rim witness lets the far end fall, so the
/// supporting torque reverses on the next tick. Keep the first witness
/// for impacts, skew crossings and cap grazes.
fn barrel_patch(a: Path, b: Path, h: Touch) -> Option<([Touch; 4], usize)> {
    let x = a.piece.rotated(a.spin, h.time);
    let y = b.piece.rotated(b.spin, h.time);
    let p = x.cylinder()?;
    let q = y.cylinder()?;
    let slow = |a_arm, b_arm| {
        let dv = b.velocity - a.velocity + b.spin.cross(b_arm) - a.spin.cross(a_arm);
        dv.dot(dv) <= 0.25
    };
    if !slow(h.arm_a, h.arm_b) {
        return None;
    }
    let dot = p.axis.dot(q.axis);
    if dot.abs() < 0.999999
        || p.axis.dot(h.normal).abs() > 0.001
        || q.axis.dot(h.normal).abs() > 0.001
    {
        return None;
    }
    let v = q.axis * dot.signum();
    let delta = b.center - a.center + (b.velocity - a.velocity) * h.time;
    let d = delta + (y.offset - x.offset);
    // Measure both stations on their common bisector. Divide out the
    // projection of one metre of either axis onto this direction.
    let offset = d.dot(p.axis + v) / (1. + dot.abs());
    let lo = (-p.half).max(offset - q.half);
    let hi = p.half.min(offset + q.half);
    if hi - lo <= PATCH_GAP || (hi - lo) * (p.axis - v).len() > PATCH_GAP {
        return None;
    }
    let mut out = [h; 4];
    for (i, s) in [lo, hi].into_iter().enumerate() {
        let u = p.axis * s;
        let r = d + (v * (s - offset) - u);
        let len = r.len();
        let gap = len - (p.radius + q.radius);
        if gap > PATCH_GAP || len <= 0. || r.dot(h.normal) < 0.999999 * len {
            return None;
        }
        let arm = x.offset + u + r * ((p.radius + 0.5 * gap) / len);
        if !slow(arm, arm - delta) {
            return None;
        }
        out[i] = Touch {
            arm_a: arm,
            arm_b: arm - delta,
            penetration: (-gap).max(0.),
            ..h
        };
    }
    Some((out, 2))
}

/// A straight edge against a round end can carry pressure across
/// the chord of the cap. Clip the projected edge to the real disk
/// and to both corners. Both ends have to be in contact.
fn edge_patch(
    slab: Piece,
    disk: Piece,
    delta: Vec3,
    h: Touch,
    reverse: bool,
) -> Option<([Touch; 4], usize)> {
    let Form::Box { axes, half } = slab.form else {
        unreachable!()
    };
    let n = if reverse { h.normal * -1. } else { h.normal };
    let (cap, r, out) = disk.cap(n * -1.)?;
    let widths = [half.x, half.y, half.z];
    let mut axis = 0;
    let mut offset = slab.offset;
    for i in 1..3 {
        if axes[i].dot(n).abs() < axes[axis].dot(n).abs() {
            axis = i;
        }
    }
    let t = axes[axis];
    if t.dot(n).abs() > 0.002 {
        return None;
    }
    for i in 0..3 {
        if i != axis {
            offset = offset + axes[i] * widths[i].copysign(axes[i].dot(n));
        }
    }
    // Coordinates in the plane of the disk, measured from the
    // middle of the box edge.
    let d = delta + cap - offset;
    let p = d - out * d.dot(out);
    let v = t - out * t.dot(out);
    let inv = 1. / v.dot(v);
    let mid = p.dot(v) * inv;
    let miss = p - v * mid;
    let reach = (r * r - miss.dot(miss)) * inv;
    if reach <= 0. {
        return None;
    }
    let extent = reach.sqrt();
    let lo = (mid - extent).max(-widths[axis]);
    let hi = (mid + extent).min(widths[axis]);
    if hi - lo < 1e-4 {
        return None;
    }
    let mut pts = [h; 4];
    for (point, u) in pts.iter_mut().zip([lo, hi]) {
        let gap = (t * u - d).dot(out);
        if gap > PATCH_GAP || -gap > h.penetration.max(0.) + PATCH_GAP {
            return None;
        }
        let a = offset + t * u - out * (gap * 0.5);
        let b = a - delta;
        let (arm_a, arm_b) = if reverse { (b, a) } else { (a, b) };
        *point = Touch {
            arm_a,
            arm_b,
            penetration: (-gap).max(0.),
            ..h
        };
    }
    Some((pts, 2))
}

/// Both ends of a horizontal cylinder can carry load. When it tips
/// onto a cap, sample the submerged arc instead. A single point can
/// pivot straight through the plane when the lowest rim switches.
fn rim_patch(
    panel: Path,
    round: Path,
    h: Touch,
    reverse: bool,
    wall: bool,
) -> Option<([Touch; 4], usize)> {
    let slab = panel.piece.rotated(panel.spin, h.time);
    let disk = round.piece.rotated(round.spin, h.time);
    let Form::Box { axes, half: size } = slab.form else {
        unreachable!()
    };
    let Form::Taper {
        axis,
        half,
        base,
        top,
    } = disk.form
    else {
        unreachable!()
    };
    let n = if reverse { h.normal * -1. } else { h.normal };
    let delta = round.center - panel.center + (round.velocity - panel.velocity) * h.time;
    let Some(face) = axes.iter().position(|v| v.dot(n).abs() > 1. - 1e-12) else {
        return if wall {
            edge_patch(slab, disk, delta, h, reverse)
        } else {
            None
        };
    };
    let widths = [size.x, size.y, size.z];
    let center = delta + disk.offset - slab.offset - n * widths[face];
    let s = axis.dot(n);
    let radial = axis * s - n;
    let down = if radial.dot(radial) > 1e-20 {
        radial.normalized()
    } else {
        axes[(face + 1) % 3]
    };
    let mut out = [h; 4];
    let mut count = 0;
    let mut add = |r: Vec3| {
        let gap = r.dot(n);
        if gap > PATCH_GAP || (0..3).any(|k| k != face && r.dot(axes[k]).abs() > widths[k]) {
            return;
        }
        let p = slab.offset + n * widths[face] + r - n * (gap * 0.5);
        let q = p - delta;
        let (arm_a, arm_b) = if reverse { (q, p) } else { (p, q) };
        out[count] = Touch {
            arm_a,
            arm_b,
            penetration: (-gap).max(0.),
            ..h
        };
        count += 1;
    };
    if s.abs() > 0.9 {
        let r = if s > 0. { base } else { top };
        if r < 1e-4 {
            return None;
        }
        let c = center - axis * half.copysign(s);
        let side = axis.cross(down);
        for v in [down, side, down * -1., side * -1.] {
            add(c + v * r);
        }
    } else {
        add(center - axis * half + down * base);
        add(center + axis * half + down * top);
    }
    (count > 1).then_some((out, count))
}

/// Common section of two almost parallel end caps. Arm is relative to A.
pub(crate) struct Disk {
    pub arm: Vec3,
    pub normal: Vec3,
    pub radius: f64,
    pub gap: f64,
    pub slope: Vec3,
    along: Vec3,
}

pub(crate) fn cap_disk(a: Path, b: Path, h: Touch, tolerance: f64, min_dot: f64) -> Option<Disk> {
    let face = |path: Path, n: Vec3| {
        path.piece
            .rotated(path.spin, h.time)
            .aligned_cap(n, min_dot)
    };
    let (u, ra, na) = face(a, h.normal)?;
    let (v, rb, nb) = face(b, h.normal * -1.)?;
    let delta = b.center - a.center + (b.velocity - a.velocity) * h.time;
    let n = (na - nb).normalized();
    let gap = delta + v - u;
    let d = gap - n * gap.dot(n);
    let distance = d.len();
    let r = ra.min(rb).min((ra + rb - distance) * 0.5);
    if r < 1e-4 || (na + nb).len() * (r + distance) > tolerance {
        return None;
    }
    let along = if distance > 1e-8 {
        d * distance.recip()
    } else {
        n.cross(if n.x.abs() < 0.8 { Vec3::X } else { Vec3::Y })
            .normalized()
    };
    let span = along * ((distance - rb).max(-ra) + (distance + rb).min(ra)) * 0.5;
    let slope = (na + nb) * na.dot(n).recip();
    // Along the bisector, the planes have opposite height gradients
    // (-slope/2 and +slope/2). Their mean height includes the offset
    // between the cap axes. Their separation at the centre of the
    // inscribed disk also depends on how far it lies from halfway.
    let axial = gap.dot(n);
    let center = u + span + n * (0.5 * axial - 0.25 * slope.dot(d));
    Some(Disk {
        arm: center,
        normal: n,
        radius: r,
        gap: axial + (span - d * 0.5).dot(slope),
        slope,
        along,
    })
}

/// Inscribe a disk in the overlap and take four opposing contacts.
/// Leave a tilted rim or an edge graze as a single witness.
fn cap_patch(a: Path, b: Path, h: Touch) -> Option<[Touch; 4]> {
    let disk = cap_disk(a, b, h, PATCH_GAP, CAP_ALIGNMENT)?;
    if disk.gap > PATCH_GAP {
        return None;
    }
    let along = disk.along;
    let side = disk.normal.cross(along);
    let delta = b.center - a.center + (b.velocity - a.velocity) * h.time;
    Some([along, along * -1., side, side * -1.].map(|dir| {
        let p = disk.arm + dir * (0.97 * disk.radius);
        Touch {
            normal: disk.normal,
            arm_a: p,
            arm_b: p - delta,
            penetration: (-disk.gap).max(0.),
            ..h
        }
    }))
}

#[derive(Clone, Copy, Debug)]
pub struct Touch {
    /// Seconds from the start of the query.
    pub time: f64,
    /// Points from A to B. A positive impulse along this axis acts on B.
    pub normal: Vec3,
    /// Contact arms about each mass center, both in the input frame.
    pub arm_a: Vec3,
    pub arm_b: Vec3,
    pub penetration: f64,
}

#[derive(Clone, Copy, Debug)]
pub enum Sweep {
    Clear,
    Hit(Touch),
    /// No claim of a miss beyond this time. Subdivide or stop here.
    Unresolved(f64),
}

pub(crate) const CAP_ALIGNMENT: f64 = 1. - 1e-6;
pub(crate) const TOL: f64 = 5e-8;
const ROUNDING: f64 = TOL * 0.01;
pub(crate) const LINK_SKIN: f64 = 2e-9;
pub(crate) const GRAZE_GAP: f64 = 1e-6;

#[derive(Clone, Copy, Debug, Default)]
struct Vertex {
    w: Vec3,
    a: Vec3,
}

#[derive(Clone, Copy)]
struct Pair {
    a: Piece,
    b: Piece,
    delta: Vec3,
}

impl Pair {
    // For a straight stack the Minkowski difference of two parallel
    // cylinders is another cylinder. Intersect the radial and axial time
    // intervals and use the middle of the overlapping faces as witness.
    fn cylinders(self, v: Vec3, axis: Vec3, half: [f64; 2], r: [f64; 2], end: f64) -> Sweep {
        let d = self.delta + (self.b.offset - self.a.offset);
        let height = half[0] + half[1];
        let y = axis.dot(d);
        let dy = axis.dot(v);
        let radial = d - axis * y;
        let speed = v - axis * dy;
        let Some([mut first, mut last]) = sphere_window(radial, speed, r[0] + r[1], end) else {
            return Sweep::Clear;
        };
        if dy != 0. {
            let a = (-height - y) / dy;
            let b = (height - y) / dy;
            first = first.max(a.min(b));
            last = last.min(a.max(b));
            if first > last {
                return Sweep::Clear;
            }
        } else if y.abs() > height {
            return Sweep::Clear;
        }
        let y = y + dy * first;
        let radial = radial + speed * first;
        let len = radial.len();
        let side = if len > 0. {
            radial * len.recip()
        } else {
            Vec3::ZERO
        };
        let cap = y.abs() - height;
        let wall = len - (r[0] + r[1]);
        let normal = if cap >= wall || len == 0. {
            axis * 1_f64.copysign(y)
        } else {
            side
        };
        let mid = |k: [f64; 2], x: f64| ((-k[0]).max(x - k[1]) + k[0].min(x + k[1])) * 0.5;
        let point = self.a.offset + side * mid(r, len) + axis * mid(half, y);
        let gap = cap.max(wall);
        Gap {
            point,
            normal,
            upper: gap,
            lower: gap,
        }
        .hit(first, self.delta + v * first)
    }

    #[inline(always)]
    fn vertex(self, n: Vec3) -> Vertex {
        let a = self.a.support(n);
        Vertex {
            w: a - self.delta - self.b.support(n * -1.),
            a,
        }
    }

    fn spheres(self, ra: f64, rb: f64) -> Gap {
        let d = self.delta + self.b.offset - self.a.offset;
        let len = d.len();
        let n = if len > 0. { d * len.recip() } else { Vec3::X };
        let gap = len - ra - rb;
        Gap {
            lower: gap,
            upper: gap,
            normal: n,
            point: self.a.offset + n * (ra + gap * 0.5),
        }
    }
}

#[derive(Clone, Copy)]
struct Gap {
    lower: f64,
    upper: f64,
    normal: Vec3,
    point: Vec3,
}

impl Gap {
    fn hit(self, time: f64, delta: Vec3) -> Sweep {
        Sweep::Hit(Touch {
            time,
            normal: self.normal,
            arm_a: self.point,
            arm_b: self.point - delta,
            penetration: (-self.upper).max(0.),
        })
    }
}

/// Reduce the Minkowski simplex to the feature nearest the origin. The
/// same barycentric weights recover the witness on the first piece. The
/// opposite witness is A - w, so no second set of weights is required.
#[derive(Default)]
struct Simplex {
    v: [Vertex; 3],
    len: usize,
    nearest: Vec3,
    score: f64, // Squared distance for the next search and the final upper bound.
    weights: [f64; 2],
}

impl Simplex {
    // Only the final feature needs a contact point. Reduction packs the
    // retained vertices in index order, then p, so the same barycentric
    // weights and evaluation order reconstruct the witness on A.
    fn point(&self) -> Vec3 {
        let [u, v, w] = &self.v;
        let a = match self.len {
            0 => return Vec3::ZERO,
            1 => u.a,
            2 => u.a + (v.a - u.a) * self.weights[0],
            3 => u.a + (v.a - u.a) * self.weights[0] + (w.a - u.a) * self.weights[1],
            _ => unreachable!(),
        };
        a - self.nearest * 0.5
    }

    fn push(&mut self, p: Vertex) -> bool {
        let n = self.len;
        if n == 0 {
            self.v[0] = p;
            self.len = 1;
            self.nearest = p.w;
            self.score = p.w.dot(p.w);
            return true;
        }
        // Specialize the short feature loops for each possible face size.
        match n {
            1 => self.reduce::<1>(p),
            2 => self.reduce::<2>(p),
            3 => self.reduce::<3>(p),
            _ => unreachable!(),
        }
    }

    #[inline(always)]
    fn reduce<const N: usize>(&mut self, p: Vertex) -> bool {
        // A tetrahedron containing the origin is a terminal witness.
        // Otherwise the nearest feature still needs at most three points.
        if N == 3 {
            let [u, v, w] = self.v;
            let (e, f, g) = (v.w - u.w, w.w - u.w, p.w - u.w);
            let det = e.dot(f.cross(g));
            if det != 0. {
                let rhs = u.w * -1.;
                let s = rhs.dot(f.cross(g)) / det;
                let t = rhs.dot(g.cross(e)) / det;
                let h = rhs.dot(e.cross(f)) / det;
                if s >= 0. && t >= 0. && h >= 0. && s + t + h <= 1. {
                    self.v[0] = Vertex {
                        w: Vec3::ZERO,
                        a: u.a + (v.a - u.a) * s + (w.a - u.a) * t + (p.a - u.a) * h,
                    };
                    self.len = 1;
                    self.nearest = Vec3::ZERO;
                    self.score = 0.;
                    return true;
                }
            }
        }
        // The retained face already minimizes distance over its whole
        // convex hull. Only features containing p can improve it. Keep
        // the old witness on ties and visit new features in vertex order.
        let mut closest = self.nearest;
        let mut score = self.score;
        let mut weights = [0.; 2];
        let mut keep = None;
        let mut consider = |mask: u8, q: Vec3, a: f64, b: f64| {
            let d = q.dot(q);
            if d < score {
                score = d;
                closest = q;
                weights = [a, b];
                keep = Some(mask);
            }
        };
        for i in 0..N {
            let u = self.v[i];
            let f = p.w - u.w;
            for j in i + 1..N {
                let v = self.v[j];
                let e = v.w - u.w;
                let normal = e.cross(f);
                let area = normal.dot(normal);
                let s = f.cross(u.w).dot(normal);
                let t = u.w.cross(e).dot(normal);
                if s > 0. && t > 0. && s + t < area {
                    let s = s / area;
                    let t = t / area;
                    consider((1 << i) | (1 << j), u.w + e * s + f * t, s, t);
                }
            }
            let denom = f.dot(f);
            let a = -u.w.dot(f);
            if a > 0. && a < denom {
                let t = a / denom;
                consider(1 << i, u.w + f * t, t, 0.);
            }
        }
        consider(0, p.w, 0., 0.);
        if let Some(mask) = keep {
            let mut to = 0;
            for i in 0..N {
                if mask & (1 << i) != 0 {
                    self.v[to] = self.v[i];
                    to += 1;
                }
            }
            self.v[to] = p;
            self.len = to + 1;
            self.nearest = closest;
            self.score = score;
            self.weights = weights;
        } else {
            return false;
        }
        true
    }
}

impl Pair {
    // A round rim resting on a large panel can lose the last
    // micrometre of its GJK lower bound. If the support point projects
    // inside the face, the separating plane and that point certify the
    // same distance. For overlap, the witness must be at least as
    // deeply inside the box on the other five sides as on this one.
    // Then no shorter translation can take it out of the box.
    fn face(self) -> Option<Gap> {
        let Form::Box { axes, half } = self.a.form else {
            return None;
        };
        let d = self.delta + self.b.offset - self.a.offset;
        let spans = [half.x, half.y, half.z];
        let mut face = 0;
        let mut largest = f64::NEG_INFINITY;
        for i in 0..3 {
            let separation = d.dot(axes[i]).abs() - spans[i];
            if separation > largest {
                largest = separation;
                face = i;
            }
        }
        let n = axes[face] * 1_f64.copysign(d.dot(axes[face]));
        let witness = self.delta + self.b.support(n * -1.);
        let p = witness - self.a.offset;
        let gap = p.dot(n) - spans[face];
        // The far cap of a long pipe can project inside a small
        // fitting even when the wall clears it completely.
        let depth = (-gap).max(0.);
        if depth > spans[face] {
            return None;
        }
        for i in 0..3 {
            if i != face && p.dot(axes[i]).abs() + depth > spans[i] {
                return None;
            }
        }
        Some(Gap {
            lower: gap,
            upper: gap,
            normal: n,
            point: witness - n * (0.5 * gap),
        })
    }

    // Project the box along a cylinder's axis. Its silhouette has at
    // most three pairs of parallel edges. Find the most exposed edge,
    // then check the candidate against all three box directions.
    fn flank(self) -> Option<Gap> {
        let Form::Box { axes, half } = self.a.form else {
            return None;
        };
        let tube = self.b.cylinder()?;
        let d = self.delta + self.b.offset - self.a.offset;
        let u = tube.axis;
        let h = [half.x, half.y, half.z];
        let mut score = 0.;
        let mut best = None;
        for (i, j, k) in [(0, 1, 2), (1, 2, 0), (2, 0, 1)] {
            let n = u.cross(axes[i]);
            let l2 = n.dot(n);
            let along = n.dot(d);
            let v = n.dot(axes[j]);
            let w = n.dot(axes[k]);
            let free = along.abs() - h[j] * v.abs() - h[k] * w.abs();
            if free > 0. && l2 > 1e-10 && free * free > score * l2 {
                let edge = axes[j] * h[j].copysign(along * v) + axes[k] * h[k].copysign(along * w);
                score = free * free / l2;
                best = Some((i, edge, n, l2));
            }
        }
        let (i, edge, n, l2) = best?;
        let t = ((d - edge).dot(n.cross(u)) / l2).clamp(-h[i], h[i]);
        let point = edge + axes[i] * t;
        let offset = d - point;
        let axial = offset.dot(u);
        let radial = offset - u * axial;
        let distance = radial.len();
        let depth = (tube.radius - distance).max(0.);
        // A sphere of this penetration radius about the box witness
        // must still fit between the caps. A closer rim can unload first.
        if distance < 1e-8 || axial.abs() + depth > tube.half {
            return None;
        }
        let normal = radial * distance.recip();
        let support = h[0] * normal.dot(axes[0]).abs()
            + h[1] * normal.dot(axes[1]).abs()
            + h[2] * normal.dot(axes[2]).abs();
        if support - point.dot(normal) + tube.half * normal.dot(u).abs() > 1e-11 {
            return None;
        }
        let gap = distance - tube.radius;
        Some(Gap {
            lower: gap,
            upper: gap,
            normal,
            point: self.a.offset + point + normal * (0.5 * gap),
        })
    }

    // A box corner and a round shell have a direct witness in the
    // meridian plane. The tentative direction only chooses a corner.
    // Check both support planes on the actual normal. For overlap, a
    // ball about the corner with radius -gap fits inside the shell, so
    // no shorter displacement can separate the two solids.
    fn box_taper(self, hint: Option<Vec3>) -> Option<Gap> {
        let center = self.a.offset - self.delta;
        let axis = hint.unwrap_or_else(|| self.b.nearest(center).1 * -1.);
        let point = self.a.support(axis);
        let (gap, out) = self.b.nearest(point - self.delta);
        let normal = out * -1.;
        let lower = (self.b.offset - center).dot(normal)
            - self.a.projection(normal)
            - self.b.projection(out);
        if (gap - lower).abs() > 1e-11 {
            return self.edge_rim(axis);
        }
        Some(Gap {
            lower: gap,
            upper: gap,
            normal,
            point: point + normal * (0.5 * gap),
        })
    }

    // The closest point can slide along an edge. Search for a normal
    // in the plane perpendicular to that edge. This reduces the round
    // rim to an ellipse. An unsuitable edge, an ambiguous cap or a
    // poor Newton step leaves the ordinary convex query in charge.
    fn edge_rim(self, seed: Vec3) -> Option<Gap> {
        let Form::Box { axes, half: h } = self.a.form else {
            return None;
        };
        let Form::Taper {
            axis,
            half,
            base,
            top,
        } = self.b.form
        else {
            return None;
        };
        let h = [h.x, h.y, h.z];
        let mut i = 0;
        for j in 1..3 {
            if axes[j].dot(seed).abs() < axes[i].dot(seed).abs() {
                i = j;
            }
        }
        let e = axes[i];
        let w = axis.dot(e);
        let arm = |j: usize| axes[j] * h[j].copysign(axes[j].dot(seed));
        let c = self.a.offset + arm((i + 1) % 3) + arm((i + 2) % 3);
        let mut n = (seed - e * seed.dot(e)).normalized();
        let d = self.delta + self.b.offset;
        for _ in 0..6 {
            let axial = axis.dot(n);
            let radial = n - axis * axial;
            let rho = radial.len();
            if rho < 1e-8 {
                return None;
            }
            let (y, r) = if (top - base) * rho > 2. * half * axial {
                (half, top)
            } else {
                (-half, base)
            };
            let reach = d - c + axis * y - radial * (r / rho);
            let t = e.cross(n);
            let gap = n.dot(reach);
            let error = t.dot(reach);
            if error.abs() <= 1e-11 {
                let along = reach.dot(e);
                let free = h[i] - along.abs();
                if free < 0. {
                    return None;
                }
                let point = c + e * along;
                let depth = (-gap).max(0.);
                // A negative plane gap alone cannot certify penetration.
                // The projected cap has semiaxes r and r|w|. A disk of
                // radius at most its minimum radius of curvature, r w²,
                // fits against the inside of the ellipse. A ball of that
                // radius fits in the cap swept along the edge if we have
                // enough edge left. Moving across the ball changes the
                // intersection with the cap plane by at most 2 depth/|w|
                // along the edge. Either bound can veto this witness.
                if depth > r * w * w || 2. * depth > free * w.abs() {
                    return None;
                }
                let lower = (d - self.a.offset).dot(n)
                    - self.a.projection(n)
                    - self.b.projection(n * (-1.));
                if (gap - lower).abs() > 1e-11 {
                    return None;
                }
                return Some(Gap {
                    lower: gap,
                    upper: gap,
                    normal: n,
                    point: point + n * (0.5 * gap),
                });
            }
            // With angle measured about e, the tangent error has
            // derivative -(gap + projected radius of curvature).
            let stiffness = gap + r * w * w / (rho * rho * rho);
            if stiffness <= 0. || error.abs() > 0.5 * stiffness {
                return None;
            }
            n = (n + t * (error / stiffness)).normalized();
        }
        None
    }

    // GJK distance with an explicit interval. The best separating plane
    // supplies a lower bound. The current witnesses give an upper bound.
    // An iteration cap cannot turn an ambiguous overlap into a miss.
    fn gap(self, hint: Option<Vec3>) -> Gap {
        self.gap_until(hint, f64::INFINITY)
    }

    // Once any support plane excludes the remaining sweep, the exact
    // closest point is immaterial. The witnesses still bracket the gap.
    fn gap_until(self, hint: Option<Vec3>, stop_above: f64) -> Gap {
        // Resting contacts and discarded trials often start from the
        // very same two poses, even when the velocities have changed.
        if hint.is_none()
            && !matches!(self.a.form, Form::Sphere(_))
            && !matches!(self.b.form, Form::Sphere(_))
        {
            return self.initial_gap(stop_above);
        }
        self.measure(hint, stop_above)
    }

    fn initial_gap(self, stop_above: f64) -> Gap {
        const BITS: u32 = 6;
        const N: usize = 1 << BITS;
        thread_local! {
            static LAST: std::cell::RefCell<[Option<(Pair, Gap)>; N]> =
                const { std::cell::RefCell::new([None; N]) };
        }
        let Vec3 { x, y, z } = self.delta;
        let d = [x.to_bits(), y.to_bits(), z.to_bits()];
        // Mix the relative position with the two offsets so adjacent
        // parts in one stack do not all evict each other.
        let hash = d[0]
            ^ d[1].rotate_left(21)
            ^ d[2].rotate_right(21)
            ^ self.a.offset.y.to_bits().rotate_left(30)
            ^ self.b.offset.y.to_bits().rotate_right(20);
        let slot = (hash.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> (64 - BITS)) as usize;
        LAST.with_borrow_mut(|entries| {
            let entry = &mut entries[slot];
            if let Some((old, gap)) = entry
                && gap.lower <= stop_above
                && same_vector(self.delta, old.delta)
                && self.a.same_pose(old.a)
                && self.b.same_pose(old.b)
            {
                return *gap;
            }
            let gap = self.measure(None, stop_above);
            if gap.lower > SUPPORT_BAND {
                let d = self.delta + self.b.offset - self.a.offset;
                NORMALS.with(|entries| entries[direction_slot(d)].set(gap.normal));
            }
            // The running lower bound only increases. Both searches
            // take the same path if neither would stop on that bound.
            // Never retain a partially evaluated distance.
            if gap.lower <= stop_above {
                *entry = Some((self, gap));
            }
            gap
        })
    }

    fn measure(self, hint: Option<Vec3>, stop_above: f64) -> Gap {
        let mut gap = self.interval(hint, stop_above);
        if gap.upper <= TOL && gap.lower <= 0. {
            // Analytic contacts already have a signed depth.
            if gap.lower < -GRAZE_GAP && gap.upper != gap.lower {
                gap = self.penetration(gap);
            }
            gap.upper = gap.lower;
        }
        gap
    }

    // A simplex containing the origin establishes contact but gives
    // no normal. An oblique rim can overlap every fixed face by several
    // millimetres when the true overlap is less than a micrometre.
    // Translate B just beyond a known separating translation. Its
    // nearest witnesses supply a candidate plane for the original
    // shapes. Only accept a verified smaller separating translation.
    fn penetration(self, mut best: Gap) -> Gap {
        for _ in 0..4 {
            let shift = best.normal * (GRAZE_GAP - best.lower);
            let shifted = Self {
                delta: self.delta + shift,
                ..self
            };
            let probe = shifted.interval(Some(best.normal), f64::INFINITY);
            let normal = probe.normal;
            let gap = -self.vertex(normal).w.dot(normal);
            if gap <= best.lower + TOL {
                break;
            }
            best.lower = gap;
            best.normal = normal;
            // The stored witness is the midpoint of A and B. Bring
            // B back by the trial shift while leaving A fixed.
            best.point = probe.point - shift * 0.5;
            if gap >= -GRAZE_GAP {
                break;
            }
        }
        best
    }

    // A simplex accurate to nanometres along the normal can miss
    // the contact point by tenths of a millimetre along a spinning
    // rim. Refine the lever arm only after accepting a contact.
    fn witness(self, gap: Gap) -> Gap {
        if gap.upper < 0.
            || !matches!(
                (self.a.form, self.b.form),
                (Form::Taper { .. }, Form::Taper { .. })
            )
        {
            return gap;
        }
        self.cap_gap(gap.normal).unwrap_or(gap)
    }

    // The extreme point on one part and its projection inside the other
    // cap attain the plane bound. This works throughout a sweep, even as
    // the point moves around the rim. Use only one aligned face.
    fn cap_gap(self, normal: Vec3) -> Option<Gap> {
        // Leave face-to-face patches and rim-to-rim contacts alone.
        let (center, radius, n, point, side) = match (self.a.cap(normal), self.b.cap(normal * -1.))
        {
            (Some((c, r, n)), None) => (c, r, n, self.delta + self.b.support(n * -1.), 1.),
            (None, Some((c, r, n))) => (self.delta + c, r, n, self.a.support(n * -1.), -1.),
            _ => return None,
        };
        Self::cap_projection(center, radius, n, point, side)
    }

    fn cap_projection(center: Vec3, radius: f64, n: Vec3, point: Vec3, side: f64) -> Option<Gap> {
        let arm = point - center;
        let distance = arm.dot(n);
        let radial = arm - n * distance;
        // Only a projection inside the cap certifies a closest pair.
        if distance < 0. || radial.dot(radial) > radius * radius {
            return None;
        }
        Some(Gap {
            lower: distance,
            upper: distance,
            normal: n * side,
            point: point - n * (0.5 * distance),
        })
    }

    // Nearly parallel caps can leave the simplex straddling zero even
    // for a stationary pair. Test each cap against the opposite extreme
    // point. A positive gap needs both a plane and a witness on the disk.
    fn rim_in_cap(self) -> Option<Gap> {
        let Form::Taper { axis, .. } = self.a.form else {
            return None;
        };
        let d = self.delta + self.b.offset - self.a.offset;
        let normal = axis * 1_f64.copysign(axis.dot(d));
        let point = self.delta + self.b.support(normal * -1.);
        let (center, radius, _) = self.a.cap(normal)?;
        if let Some(gap) = Self::cap_projection(center, radius, normal, point, 1.) {
            return Some(gap);
        }
        // For an intrusion, a ball of the penetration radius about the
        // point must fit inside A. This requires the cap to be nearest.
        let (depth, face) = self.a.nearest(point);
        (depth <= 0. && face == normal).then_some(Gap {
            lower: depth,
            upper: depth,
            normal,
            point: point - normal * (0.5 * depth),
        })
    }

    // A simplex can stall at a tiny gap between nearly aligned
    // booster walls even on a vanishingly short interval.
    fn walls(self, d: Vec3) -> Option<Gap> {
        let a = self.a.cylinder()?;
        let b = self.b.cylinder()?;
        let c = a.axis.dot(b.axis);
        // Subtract the nearer of the two signed axes first. This
        // preserves the cross product while reducing cancellation.
        let axis = a.axis.cross(b.axis - a.axis * 1_f64.copysign(c));
        let det = axis.dot(axis);
        if det <= 1e-10 {
            // A tiny tilt can move the line feet by metres. Try the
            // midpoint of the common span. Two points *inside* their
            // cylinders give an upper bound. A support plane bounds it
            // from below even when the surfaces are slightly tilted.
            let along = d.dot(a.axis);
            let end = b.half * c.abs();
            let t = 0.5 * ((-a.half).max(along - end) + a.half.min(along + end));
            let u = (t - along) / c;
            let line = d + b.axis * u - a.axis * t;
            let distance = line.len();
            let upper = distance - (a.radius + b.radius);
            if upper >= 0. {
                let n = line * distance.recip();
                let (x, y) = (n.dot(a.axis), n.dot(b.axis));
                let lower = n.dot(d) - (a.half * x.abs() + b.half * y.abs() + a.radius + b.radius);
                if upper - lower < 1e-10
                    && (t + a.radius * x).abs() <= a.half
                    && (u - b.radius * y).abs() <= b.half
                {
                    return Some(Gap {
                        lower: lower.min(upper),
                        upper,
                        normal: n,
                        point: self.a.offset + a.axis * t + n * (a.radius + 0.5 * upper),
                    });
                }
            }
        }
        // The common perpendicular is exact when both feet lie on
        // the finite axes. Leave cap, rim and overlap queries to GJK.
        let t = d.cross(b.axis).dot(axis);
        let u = d.cross(a.axis).dot(axis);
        if det <= 1e-26 || t.abs() > a.half * det || u.abs() > b.half * det {
            return None;
        }
        let n = axis * det.sqrt().recip().copysign(d.dot(axis));
        let gap = n.dot(d) - (a.radius + b.radius);
        if gap < 0. {
            return None;
        }
        Some(Gap {
            lower: gap,
            upper: gap,
            normal: n,
            point: self.a.offset + a.axis * (t / det) + n * (a.radius + 0.5 * gap),
        })
    }

    // The tangent of each supporting rim spans one direction of
    // the gap Hessian. Use the local curvature to refine a plane,
    // accepting only the ordinary upper/lower distance certificate.
    fn rims(self, mut n: Vec3, mut p: Vertex) -> Option<Gap> {
        let tangent = |piece: Piece, axis_n: Vec3| {
            let Form::Taper {
                axis,
                half,
                base,
                top,
            } = piece.form
            else {
                return None;
            };
            let v = axis.cross(axis_n);
            let len = v.len();
            let slope = 2. * half * axis_n.dot(axis) + (top - base) * len;
            if len < 1e-4 || slope.abs() < 1e-8 {
                return None;
            }
            let r = if slope > 0. { top } else { base };
            if r == 0. {
                return None;
            }
            Some((v * len.recip(), r / len))
        };
        for _ in 0..6 {
            let (a, u) = tangent(self.a, n)?;
            let (b, v) = tangent(self.b, n * (-1.))?;
            let y = n.cross(a);
            let c = b.dot(a);
            let s = b.dot(y);
            let gap = -p.w.dot(n);
            // In the tangent basis (a, y), the derivative of the
            // projected support is gap I + u a a^T + v b b^T.
            // Solve against the tangential separation. Neither the
            // fit nor the choice of rims constitutes a distance proof.
            let x0 = u + v * c * c + gap;
            let xy = v * c * s;
            let y0 = v * s * s + gap;
            let det = u * v * s * s + gap * (u + v + gap);
            if x0 <= 0. || det <= 1e-8 * u * v {
                return None;
            }
            let r = -p.w.dot(a);
            let t = -p.w.dot(y);
            let delta = (a * (r * y0 - t * xy) + y * (t * x0 - r * xy)) * det.recip();
            if delta.dot(delta) > 0.01 {
                return None;
            }
            n = (n + delta).normalized();
            p = self.vertex(n);
            let lower = -p.w.dot(n);
            let upper = if lower > 0. {
                let distance = p.w.len();
                if distance - lower > TOL * 0.02 {
                    continue;
                }
                distance
            } else {
                // Nearly parallel caps can overlap at the rims while
                // the simplex still spans both signs. Require tangential
                // convergence and a point inside the opposite solid.
                // A negative plane gap by itself proves no such contact.
                let residual = p.w + n * lower;
                if residual.dot(residual) > (TOL * 0.02).powi(2)
                    || (self.a.nearest(p.a - p.w).0 > 0. && self.b.nearest(p.a - self.delta).0 > 0.)
                {
                    continue;
                }
                0.
            };
            return Some(Gap {
                lower: lower.min(upper),
                upper,
                normal: n,
                point: p.a - p.w * 0.5,
            });
        }
        None
    }

    // On a conical side the unit normal n = s*a + c*r has fixed
    // axial component s. Rotate the radial direction r until the
    // opposite rim's support point projects onto this generator.
    // This includes cylinders (s = 0). Failure leaves the general
    // convex search and its original direction untouched.
    fn wall_rim(wall: &Piece, rim: &Piece, d: Vec3, hint: Option<Vec3>) -> Option<Gap> {
        let Form::Taper {
            axis: a,
            half: h,
            base: bottom,
            top: upper,
        } = wall.form
        else {
            return None;
        };
        let Form::Taper {
            axis: b,
            half,
            base,
            top,
        } = rim.form
        else {
            return None;
        };
        let slope = (bottom - upper) * 0.5;
        let radius = (bottom + upper) * 0.5;
        let inv = (h * h + slope * slope).sqrt().recip();
        let s = slope * inv;
        let c = h * inv;
        let seed = hint.filter(|n| (n.dot(a) - s).abs() < 0.12).unwrap_or(d);
        let mut r = a.cross(seed.cross(a));
        let norm = r.dot(r);
        if norm < 1e-12 {
            return None;
        }
        r = r * norm.sqrt().recip();
        for _ in 0..5 {
            let tangent = a.cross(r);
            let n = a * s + r * c;
            let k = n.dot(b);
            // Cross first. Subtraction in 1 - k² can move a nearly
            // axial rim witness outside the solver's rounding reserve.
            let transverse = b.cross(n);
            let w = transverse.dot(transverse);
            if w < 1e-6 {
                return None;
            }
            let projected = w.sqrt();
            // A tie exposes the entire opposite wall, not a unique rim.
            let end = (top - base) * projected - 2. * half * k;
            if end.abs() < 1e-12 {
                return None;
            }
            let (z, size) = if end > 0. { (half, top) } else { (-half, base) };
            let scale = size / projected;
            let arm = d + b * (z + k * scale);
            // The rim point is arm - scale*n. Its component along the
            // tangent is the remaining mismatch between the witnesses.
            let residual = tangent.dot(arm);
            if residual.abs() <= ROUNDING * 0.02 {
                let point = d + b * z - transverse.cross(b) * scale;
                let axial = a.dot(point);
                let gap = n.dot(point) - radius * c;
                if (axial - s * gap).abs() > h {
                    return None;
                }
                // For an overlap, the ball of radius -gap about the rim
                // point must fit inside the wall and between both caps.
                // Otherwise a different direction might separate sooner.
                if gap < 0. && (axial.abs() - gap > h || r.dot(point) <= 0.) {
                    return None;
                }
                return Some(Gap {
                    lower: gap,
                    upper: gap,
                    normal: n,
                    point: wall.offset + point - n * (0.5 * gap),
                });
            }
            // Newton step in azimuth. Differentiating the tangent gives
            // -r and differentiating k / sqrt(1-k*k) gives c*(t.b)/w^1.5.
            let bt = b.dot(tangent);
            let curvature = arm.dot(r) - scale * c * bt * bt / w;
            if curvature <= 1e-9 || residual.abs() > curvature {
                return None;
            }
            let turn = residual / curvature;
            r = (r + tangent * turn) * (1. + turn * turn).sqrt().recip();
        }
        None
    }

    fn interval(self, hint: Option<Vec3>, stop_above: f64) -> Gap {
        if let Form::Sphere(r) = self.a.form {
            let (distance, out) = self.b.nearest(self.a.offset - self.delta);
            let gap = distance - r;
            return Gap {
                lower: gap,
                upper: gap,
                normal: out * -1.,
                point: self.a.offset - out * (r + gap * 0.5),
            };
        }
        if let Form::Sphere(r) = self.b.form {
            let center = self.delta + self.b.offset;
            let (distance, normal) = self.a.nearest(center);
            let gap = distance - r;
            return Gap {
                lower: gap,
                upper: gap,
                normal,
                point: center - normal * (r + gap * 0.5),
            };
        }
        let d = self.delta + self.b.offset - self.a.offset;
        match (self.a.form, self.b.form) {
            (Form::Taper { axis: a, .. }, Form::Taper { axis: b, .. }) => {
                if let Some(gap) = self.walls(d) {
                    return gap;
                }
                // Try the likely face first. The previous normal changes
                // the order only. Each plane needs its own witness.
                if a.dot(b).abs() < CAP_ALIGNMENT {
                    let n = a * 1_f64.copysign(a.dot(d));
                    let m = b * 1_f64.copysign(b.dot(d));
                    let axis = hint.unwrap_or(d);
                    let (first, second) = if axis.dot(n) > axis.dot(m) {
                        (n, m)
                    } else {
                        (m, n)
                    };
                    if let Some(gap) = self.cap_gap(first).or_else(|| self.cap_gap(second)) {
                        return gap;
                    }
                }
                if let Some(gap) = Self::wall_rim(&self.a, &self.b, d, hint) {
                    return gap;
                }
                if let Some(gap) =
                    Self::wall_rim(&self.b, &self.a, d * (-1.), hint.map(|v| v * (-1.)))
                {
                    return Gap {
                        normal: gap.normal * -1.,
                        point: gap.point + self.delta,
                        ..gap
                    };
                }
            }
            (Form::Box { .. }, Form::Taper { .. }) => {
                if let Some(gap) = self
                    .face()
                    .or_else(|| self.flank())
                    .or_else(|| self.box_taper(hint))
                {
                    return gap;
                }
            }
            (Form::Taper { .. }, Form::Box { .. }) => {
                let reverse = Pair {
                    a: self.b,
                    b: self.a,
                    delta: self.delta * -1.,
                };
                if let Some(gap) = reverse
                    .face()
                    .or_else(|| reverse.flank())
                    .or_else(|| reverse.box_taper(hint.map(|n| n * -1.)))
                {
                    return Gap {
                        normal: gap.normal * -1.,
                        point: gap.point + self.delta,
                        ..gap
                    };
                }
            }
            _ => {}
        }
        let mut axis = hint.unwrap_or_else(|| {
            if d.dot(d) > 0. {
                d.normalized()
            } else {
                Vec3::Y
            }
        });
        let mut normal = axis;
        let mut simplex = Simplex::default();
        let mut lower = f64::NEG_INFINITY;
        let mut upper = f64::INFINITY;
        for _ in 0..48 {
            let p = self.vertex(axis);
            let projection = -p.w.dot(axis);
            if projection > lower {
                lower = projection;
                normal = axis;
            }
            if lower > stop_above || upper - lower <= TOL * 0.02 {
                break;
            }
            // An unchanged simplex gives exactly the same search direction.
            // This vertex has already contributed its supporting plane.
            if !simplex.push(p) {
                break;
            }
            upper = simplex.score.sqrt();
            if upper <= TOL || upper - lower <= TOL * 0.02 {
                break;
            }
            axis = simplex.nearest * (-1. / upper);
        }
        // A grazing rim can straddle zero even for a stationary sweep.
        // Try to certify the gap or depth before the wider grazing
        // allowance turns a small separation into an immediate touch.
        if lower <= ROUNDING && upper > TOL && lower <= stop_above {
            if let Some(gap) = self
                .rims(normal, self.vertex(normal))
                .or_else(|| self.rim_in_cap())
            {
                return gap;
            }
            let reverse = Self {
                a: self.b,
                b: self.a,
                delta: self.delta * -1.,
            };
            if let Some(gap) = reverse.rim_in_cap() {
                return Gap {
                    normal: gap.normal * -1.,
                    point: gap.point + self.delta,
                    ..gap
                };
            }
        }
        if upper <= TOL && lower <= 0. {
            // Existing overlaps need a stable face normal even if their
            // nearest simplex contains the origin. Try the fixed faces
            // before falling back to the best separating direction.
            for form in [self.a.form, self.b.form] {
                let mut plane = |n: Vec3| {
                    let n = if n.dot(d) < 0. { n * -1. } else { n };
                    let gap = -self.vertex(n).w.dot(n);
                    if gap > lower {
                        lower = gap;
                        normal = n;
                    }
                };
                match form {
                    Form::Box { axes, .. } => axes.into_iter().for_each(plane),
                    Form::Taper {
                        axis,
                        half,
                        base,
                        top,
                    } => {
                        plane(axis);
                        let side = axis.cross(d.cross(axis));
                        if side.dot(side) > 1e-24 {
                            let slope = axis * ((base - top) / (2. * half));
                            plane((side.normalized() + slope).normalized());
                            plane((side.normalized() - slope).normalized());
                        }
                    }
                    Form::Sphere(_) => {}
                }
            }
        }
        Gap {
            lower,
            upper,
            normal,
            point: simplex.point(),
        }
    }
}

/// Earliest contact over simultaneous linear center motion and constant
/// inertial spin. The individual convex pieces may travel on arcs around
/// their mass centers, including more than a full turn between endpoints.
pub fn sweep(a: Path, b: Path, duration: f64) -> Sweep {
    query(&a, &b, duration, TOL, None)
}

/// Static support after an articulated cast. Include small positive
/// gaps so a rounded TOI still creates the common inelastic patch. The
/// continuous query remains authoritative for all other motion.
pub(crate) fn support(a: Path, b: Path, skin: f64) -> Option<(Touch, f64)> {
    match proximity(a, b, skin) {
        Proximity::Near(h, gap) => Some((h, gap)),
        Proximity::Apart(_) => None,
    }
}

/// Retain a lower bound on separation even when a static support
/// query stops at the first plane outside the requested band.
pub(crate) enum Proximity {
    Apart(f64),
    Near(Touch, f64),
}

/// One simultaneous sweep of an immutable pair. A support check can
/// supply the initial penetration to both the wide and precise cast.
/// Neither the paths nor the witness can change independently.
pub(crate) struct UniformSweep<'a> {
    paths: [&'a Path; 2],
    overlap: Option<Touch>,
}

impl<'a> UniformSweep<'a> {
    pub(crate) fn new(a: &'a Path, b: &'a Path) -> Self {
        Self {
            paths: [a, b],
            overlap: None,
        }
    }

    pub(crate) fn paths(&self) -> [&'a Path; 2] {
        self.paths
    }

    pub(crate) fn start(&mut self) -> Proximity {
        let [a, b] = self.paths;
        let start = proximity(*a, *b, SUPPORT_BAND);
        if let Proximity::Near(h, gap) = start
            && gap < 0.
        {
            self.overlap = Some(h);
        }
        start
    }

    pub(crate) fn cast(&self, duration: f64, skin: f64) -> Sweep {
        let [a, b] = self.paths;
        query(a, b, duration, skin, self.overlap.as_ref())
    }
}

pub(crate) fn proximity(a: Path, b: Path, skin: f64) -> Proximity {
    let delta = b.center - a.center;
    let d = delta + b.piece.offset - a.piece.offset;
    let diameter = a.piece.size() + b.piece.size() + skin;
    if d.dot(d) > diameter * diameter {
        return Proximity::Apart(skin);
    }
    let pair = Pair {
        a: a.piece,
        b: b.piece,
        delta,
    };
    let gap = pair.gap_until(None, skin);
    if gap.upper > skin {
        return Proximity::Apart(gap.lower);
    }
    let gap = pair.witness(gap);
    Proximity::Near(
        Touch {
            time: 0.,
            normal: gap.normal,
            arm_a: gap.point,
            arm_b: gap.point - delta,
            penetration: (-gap.upper).max(0.),
        },
        gap.upper,
    )
}

/// Return matching witnesses for a graze confined to
/// the allowed support depth. The projected overlap along linearly
/// interpolated endpoint normals bounds penetration. As in query(),
/// (n·d)'' = n·d'' + 2n'·d' for every material point pair.
pub(crate) fn graze(
    a: Path,
    b: Path,
    normal: Vec3,
    dt: f64,
    slop: f64,
    loaded: bool,
) -> Option<(Touch, Touch)> {
    // A known support can start compressed and slide clear. In both
    // cases require an actual gap at the endpoint and bound *all* of
    // the intervening overlap by the same limit.
    let (first, gap) = support(a, b, GRAZE_GAP)?;
    if !loaded && gap <= 0. || first.normal.dot(normal) <= 0.995 {
        return None;
    }
    let (x, y) = (a.at(dt), b.at(dt));
    let (last, gap) = support(x, y, if loaded { SUPPORT_BAND } else { GRAZE_GAP })?;
    let (n, m) = (first.normal, last.normal);
    let alignment = n.dot(m);
    if gap <= 0. || alignment < 0.995 {
        return None;
    }
    // If the face stays loaded, its endpoint constraint may oppose
    // additional compression but must not stop motion across this gap.
    let last = Touch {
        time: dt,
        penetration: -gap,
        ..last
    };
    let speed = (b.velocity - a.velocity).len() + a.piece.reach(a.spin) + b.piece.reach(b.spin);
    let curvature = a.piece.curvature(a.spin) + b.piece.curvature(b.spin);
    let clear = |(n, front): (Vec3, f64), (m, back): (Vec3, f64), h: f64| {
        let error = (curvature * h + 2. * (m - n).len() * speed) * (h * 0.125);
        // The interpolated normal is shortest at the midpoint.
        let align = n.dot(m);
        align > 0.995 && front.max(back) + error < slop * (0.5 * (1. + align)).sqrt()
    };
    let mut left = (n, a.overlap(b, n));
    let right = (m, x.overlap(y, m));
    if clear(left, right, dt) {
        return Some((first, last));
    }
    if !loaded || left.1 >= slop {
        return None;
    }
    // Rapid turning can dominate the bound. Resolve just this one
    // feature pair before retrying every vehicle on a shorter step.
    // Samples supply planes only. Each full span still needs a proof.
    let h = 0.25 * dt;
    for i in 1..4 {
        let t = f64::from(i) * h;
        let (p, q) = (a.at(t), b.at(t));
        let normal = support(p, q, SUPPORT_BAND)?.0.normal;
        let mid = (normal, p.overlap(q, normal));
        if !clear(left, mid, h) {
            return None;
        }
        left = mid;
    }
    clear(left, right, h).then_some((first, last))
}

/// Maximum gap for prospective support, in metres.
pub(crate) const SUPPORT_BAND: f64 = 0.00012;

/// A second contact on a loaded, sliding pair may join the support
/// solve at the end of the chord. Require an actual hit at both the
/// swept instant and the end. The overlap along one fixed plane is
/// bounded by its endpoint maximum plus the rotation chord error.
pub(crate) fn bounded_slide(a: Path, b: Path, hit: Touch, dt: f64) -> Option<Touch> {
    let n = hit.normal;
    let first = a.overlap(b, n);
    if first.abs() > SUPPORT_BAND {
        return None;
    }
    let (x, y) = (a.at(dt), b.at(dt));
    let curvature = a.piece.curvature(a.spin) + b.piece.curvature(b.spin);
    if first.max(x.overlap(y, n)) + 0.125 * dt * dt * curvature > SUPPORT_BAND {
        return None;
    }
    let Sweep::Hit(last) = sweep(x, y, 0.) else {
        return None;
    };
    (n.dot(last.normal) > 0.995 && last.penetration <= SUPPORT_BAND)
        .then_some(Touch { time: dt, ..last })
}

/// Lower-bound the projection of every pair of material points by
/// its endpoint chord minus the maximum curvature error. Even when
/// the closest feature switches, the bound at fraction x is
/// start - (start - finish + k) x + k x². None certifies the full span.
pub(crate) fn chord_span(start: f64, finish: f64, accel: f64, duration: f64) -> Option<f64> {
    let k = 0.5 * duration * duration * accel;
    let fall = start - finish + k;
    let disc = fall * fall - 4. * k * start;
    if fall <= 0. || (fall >= 2. * k && finish > 0.) || disc < 0. {
        return None;
    }
    // Smaller root, written to avoid cancellation at small gaps.
    Some(duration * (2. * start / (fall + disc.sqrt())))
}

/// An optional penetration must come from proximity() on these
/// same initial paths. Keep the analytic casts' own contact rules.
fn query(a: &Path, b: &Path, duration: f64, skin: f64, overlap: Option<&Touch>) -> Sweep {
    debug_assert!(duration >= 0. && duration.is_finite());
    let offset = b.center - a.center;
    let v = b.velocity - a.velocity;
    if let (Form::Box { axes: ax, half: ah }, Form::Box { axes: bx, half: bh }) =
        (a.piece.form, b.piece.form)
        && a.spin == Vec3::ZERO
        && b.spin == Vec3::ZERO
    {
        return box_cast::boxes(
            Pair {
                a: a.piece,
                b: b.piece,
                delta: offset,
            },
            box_cast::BoxFrame { axes: ax, half: ah },
            box_cast::BoxFrame { axes: bx, half: bh },
            v,
            duration,
        );
    }
    let reach = a.piece.reach(a.spin) + b.piece.reach(b.spin);
    if reach == 0.
        && let (Some(x), Some(y)) = (a.piece.cylinder(), b.piece.cylinder())
        && x.axis.cross(y.axis).dot(x.axis.cross(y.axis)) < 1e-26
    {
        return Pair {
            a: a.piece,
            b: b.piece,
            delta: offset,
        }
        .cylinders(v, x.axis, [x.half, y.half], [x.radius, y.radius], duration);
    }
    if let (Form::Sphere(ra), Form::Sphere(rb)) = (a.piece.form, b.piece.form)
        && reach == 0.
    {
        let delta = offset + (b.piece.offset - a.piece.offset);
        let Some([time, _]) = sphere_window(delta, v, ra + rb, duration) else {
            return Sweep::Clear;
        };
        let pair = Pair {
            a: a.piece,
            b: b.piece,
            delta: offset + v * time,
        };
        return pair.spheres(ra, rb).hit(time, pair.delta);
    }
    // A negative gap requires the complete initial convex query
    // regardless of the early-out distance or the sweep skin.
    if let Some(h) = overlap {
        debug_assert!(h.time == 0. && h.penetration > 0.);
        return Sweep::Hit(*h);
    }
    let size = a.piece.size() + b.piece.size() + TOL;
    let (d, bound) = if reach == 0. {
        (offset + (b.piece.offset - a.piece.offset), size)
    } else {
        (offset, size + a.piece.offset.len() + b.piece.offset.len())
    };
    let Some(window) = sphere_window(d, v, bound, duration) else {
        return Sweep::Clear;
    };
    advance_convex(
        window,
        skin,
        v,
        reach,
        |time| Pair {
            a: a.piece.rotated(a.spin, time),
            b: b.piece.rotated(b.spin, time),
            delta: offset + v * time,
        },
        |n| a.piece.acceleration(a.spin, n) + b.piece.acceleration(b.spin, n),
        || a.piece.curvature(a.spin) + b.piece.curvature(b.spin),
    )
}

/// Moving pieces. Supply the local separation of the two origins
/// alongside each pose. Bound all point speeds relative to the chord
/// velocity v, and include the curvature of both base trajectories.
pub(crate) fn articulated(
    v: Vec3,
    duration: f64,
    reach: f64,
    curvature: f64,
    skin: f64,
    poses: impl Fn(f64) -> ([Piece; 2], Vec3),
) -> Sweep {
    advance_convex(
        [0., duration],
        skin,
        v,
        reach,
        |t| {
            let ([a, b], delta) = poses(t);
            Pair { a, b, delta }
        },
        |_| curvature,
        || curvature,
    )
}

fn advance_convex(
    [mut t, end]: [f64; 2],
    skin: f64,
    v: Vec3,
    reach: f64,
    pose: impl Fn(f64) -> Pair,
    acceleration: impl Fn(Vec3) -> f64,
    curvature: impl Fn() -> f64,
) -> Sweep {
    let speed_bound = v.len() + reach;
    let mut hint = None;
    let mut endpoint = None;
    let mut final_plane = None;
    let mut sample: Option<(Pair, Gap)> = None;
    for iteration in 0..80 {
        // Translation plus rotational reach bounds closure along any
        // unit normal. Keep the full skin as a margin near a tangent.
        let stop = skin + speed_bound * (end - t);
        // A short certified chord can land exactly on the previous
        // probe. Reuse only a complete search which would not have
        // stopped on this iteration's separating-plane bound.
        let tracking = sample.is_some();
        let (pair, gap) = match sample.take() {
            Some((p, g)) if g.lower <= stop => (p, g),
            _ => {
                let p = pose(t);
                (p, p.gap_until(hint, stop))
            }
        };
        hint = Some(gap.normal);
        // A tight link query can bracket its smaller skin at the
        // simplex tolerance. Keep that witness before the lower
        // bound vanishes and prevents the next positive step.
        if gap.upper <= skin || (gap.lower <= skin && gap.upper <= TOL) {
            return pair.witness(gap).hit(t, pair.delta);
        }
        let closing = reach - gap.normal.dot(v);
        if gap.lower <= ROUNDING {
            // A strictly positive support interval can still certify
            // clearance if the bodies cannot approach along this plane.
            if gap.lower > 0. && closing <= 0. {
                return Sweep::Clear;
            }
            // Below the rounding reserve there is no positive safe
            // step. Use the same witness test on either side of zero.
            // A gap over 1 µm remains unresolved.
            if gap.upper <= GRAZE_GAP {
                return pair.witness(gap).hit(t, pair.delta);
            }
            return Sweep::Unresolved(t);
        }
        // Keep this separating plane fixed in inertial space. Translation
        // contributes its signed projected speed. Rotation can contribute
        // at most |omega cross r| for each possible support point.
        if closing <= 0. || closing * (end - t) < gap.lower - ROUNDING {
            return Sweep::Clear;
        }
        let start = gap.lower - ROUNDING;
        let mut step = start / closing;
        let remaining = end - t;
        if reach > 0. && step > 0. && step < 0.5 * remaining {
            // A spinning edge can move quickly while staying parallel
            // to this plane.
            let n = gap.normal;
            let last = endpoint.get_or_insert_with(|| pose(end));
            let finish = -last.vertex(n).w.dot(n) - ROUNDING;
            let accel = acceleration(n);
            let Some(span) = chord_span(start, finish, accel, remaining) else {
                return Sweep::Clear;
            };
            step = step.max(span);
            // A plane fixed in space is a poor witness between faces
            // turning together. Interpolate endpoint normals instead.
            // For any point separation d, (n·d)'' = n·d'' + 2n'·d'.
            // The interpolated n need not be unit length. We only
            // use positivity to certify separation, and |n| <= 1.
            if step < 0.15 * remaining {
                let &(ref final_gap, speed, accel) = &*final_plane
                    .get_or_insert_with(|| (last.gap(Some(n)), speed_bound, curvature()));
                let rate = (final_gap.normal - n).len() / remaining;
                let curvature = accel + 2. * rate * speed;
                let Some(span) =
                    chord_span(start, final_gap.lower - ROUNDING, curvature, remaining)
                else {
                    return Sweep::Clear;
                };
                step = step.max(span);
                // A distant endpoint can make the curvature allowance
                // dominate the true closing speed on a sliding face.
                // Use a shorter chord with error on the scale of the
                // gap, then apply the same proof to that interval.
                let span = |probe: f64, mid: Gap, margin: f64| {
                    let rate = (mid.normal - n).len() / probe;
                    let bound = accel + 2. * rate * speed;
                    chord_span(start - margin, mid.lower - ROUNDING - margin, bound, probe)
                        .unwrap_or(probe)
                };
                // Two turning rims can slide past one another a fraction
                // of a micron apart. Try their local curvature before
                // paying for dozens of full simplex searches. At twice
                // sqrt(gap / curvature) the maximum chord error at the
                // estimated curvature is half the starting gap. Always
                // check the actual rate and the measured endpoint.
                if (tracking
                    || (iteration >= 2 && step < remaining / 32. && gap.upper <= 6. * GRAZE_GAP))
                    && matches!(
                        (pair.a.form, pair.b.form),
                        (Form::Taper { .. }, Form::Taper { .. })
                    )
                {
                    let probe = (4. * start / curvature).sqrt().min(remaining);
                    if probe > step {
                        let tested = pose((t + probe).min(end));
                        let p = tested.vertex(n);
                        // A jump across a face is a poor seed. A failed
                        // fit leaves the original sweep unchanged.
                        if p.w.dot(p.w) < 0.01_f64.powi(2)
                            && let Some(mid) = tested.rims(n, p)
                        {
                            step = step.max(span(probe, mid, 0.));
                            if step == probe {
                                sample = Some((tested, mid));
                            }
                        }
                    }
                }
                // A pair of flat caps can stay very close while rotating
                // together. A distant chord bound then permits only tiny
                // steps. With equal endpoint gaps g, a chord of duration
                // sqrt(6g / curvature) spends 3g/4 on curvature error.
                // Use that to pick a probe only. Recheck the measured turn
                // and require a full span outside the skin before jumping.
                if sample.is_none()
                    && (tracking || (iteration >= 4 && gap.upper <= 6. * GRAZE_GAP))
                    && step < remaining / 16.
                    && start > skin
                    && final_gap.lower > skin + ROUNDING
                {
                    let probe = (6. * (start - skin) / curvature)
                        .sqrt()
                        .min(remaining * 0.5);
                    if probe > step * 2. {
                        let tested = pose(t + probe);
                        let mid = tested.gap(Some(n));
                        if mid.lower > skin + ROUNDING && span(probe, mid, skin) == probe {
                            step = probe;
                            sample = Some((tested, mid));
                        }
                    }
                }
                if sample.is_none() && iteration >= 20 && step < remaining / 64. {
                    let probe = (start / curvature).sqrt().min(remaining * 0.25);
                    if probe > step * 3. {
                        let tested = pose(t + probe);
                        let mid = tested.gap(Some(n));
                        step = step.max(span(probe, mid, 0.));
                        // The probe and next iteration both start from n.
                        if step == probe {
                            sample = Some((tested, mid));
                        }
                    }
                }
            }
        }
        let next = (t + step).min(end);
        if next <= t {
            return Sweep::Unresolved(t);
        }
        t = next;
    }
    Sweep::Unresolved(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{PI, TAU};

    #[test]
    fn t04_tilted_cap_planes_agree_at_the_contact_disk() {
        let path = |axis: Vec3, length, base, top, center| Path {
            piece: Piece::tapered(Vec3::ZERO, axis, length, base, top),
            center,
            velocity: Vec3::ZERO,
            spin: Vec3::ZERO,
        };
        for tilt in [-0.0002_f64, 0.0002] {
            let axis_b = Vec3::Y.rotated(Vec3::Z, tilt);
            for (offset, radius_b) in [(0.12, 0.35), (0.75, 0.65)] {
                let a = path(Vec3::Y, 2., 0.9, 0.8, Vec3::ZERO);
                let b = path(axis_b, 1.4, radius_b, 0.5, Vec3::new(offset, 1.70005, 0.));
                let cap_a = a.center + Vec3::Y;
                let cap_b = b.center - axis_b * 0.7;
                for (first, second, normal) in [(a, b, Vec3::Y), (b, a, Vec3::Y * -1.)] {
                    let touch = Touch {
                        time: 0.,
                        normal,
                        arm_a: Vec3::ZERO,
                        arm_b: Vec3::ZERO,
                        penetration: 0.,
                    };
                    let disk = cap_disk(first, second, touch, 0.001, CAP_ALIGNMENT).unwrap();
                    let p = first.center + disk.arm;
                    // Intersect p + t*n with each original cap plane.
                    let (plane_first, plane_second) = if normal.y > 0. {
                        ((cap_a, Vec3::Y), (cap_b, axis_b))
                    } else {
                        ((cap_b, axis_b), (cap_a, Vec3::Y))
                    };
                    let intersect = |(origin, axis): (Vec3, Vec3)| {
                        (origin - p).dot(axis) / disk.normal.dot(axis)
                    };
                    let t_first = intersect(plane_first);
                    let t_second = intersect(plane_second);
                    assert!(
                        (t_first + t_second).abs() <= 1e-9,
                        "{p:?} midpoint residual {}",
                        t_first + t_second
                    );
                    assert!(
                        (disk.gap - (t_second - t_first)).abs() <= 1e-9,
                        "gap {} vs {}",
                        disk.gap,
                        t_second - t_first
                    );
                }
            }
        }
    }

    #[test]
    fn cross_sections_follow_the_local_axis_and_stop_at_the_caps() {
        let c = Vec3::new(1.5, -3., 2.);
        let panel = Piece::cuboid(c, Vec3::Y, Vec3::Z, Vec3::new(3., 1., 2.));
        assert_eq!(
            panel.cross_section(c + Vec3::Z * 1.1),
            CrossSection::Rectangle {
                center: c + Vec3::Z,
                u: Vec3::Y * 3.,
                v: Vec3::X * 2.,
            }
        );
        let cone = Piece::tapered(c, Vec3::X, 4., 3., 1.);
        assert_eq!(
            cone.cross_section(c + Vec3::X + Vec3::Z * 1.5),
            CrossSection::Disk {
                center: c + Vec3::X,
                axis: Vec3::X,
                radius: 1.5,
            }
        );
        let ball = Piece::sphere(c, 5.);
        assert_eq!(
            ball.cross_section(c + Vec3::Y * 3. + Vec3::X * 4.),
            CrossSection::Disk {
                center: c + Vec3::Y * 3.,
                axis: Vec3::Y,
                radius: 4.,
            }
        );
    }

    fn path(x: f64, v: f64, r: f64) -> Path {
        Path {
            piece: Piece::sphere(Vec3::ZERO, r),
            center: Vec3::X * x,
            velocity: Vec3::X * v,
            spin: Vec3::ZERO,
        }
    }
    fn check(hit: Sweep, time: f64, speed: f64) -> Touch {
        let Sweep::Hit(c) = hit else {
            panic!("expected contact, got {hit:?}")
        };
        let dt = (c.time - time).abs();
        assert!(dt <= 1e-6 && dt * speed <= 0.001, "{c:?} at {time}");
        c
    }

    #[test]
    fn co_rotating_rail_can_close_and_reopen_inside_a_step() {
        let mut barrel = path(0., 0., 1.);
        barrel.piece = Piece::tapered(Vec3::ZERO, Vec3::Y, 2., 1., 1.);
        let omega = 6.;
        let x = 1.1 + 12.5e-6;
        let mut rail = path(x, -0.033, 1.);
        rail.piece = Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(0.1, 2., 2.));
        rail.velocity.y = x * omega;
        barrel.spin = Vec3::Z * omega;
        rail.spin = barrel.spin;
        let separation = |t: f64| {
            let (s, c) = (omega * t).sin_cos();
            (x + rail.velocity.x * t) * c + rail.velocity.y * t * s - 1.1
        };
        let dt = 0.008;
        assert!(separation(dt) > 0.);
        assert!(separation(0.0008) < 0.);
        let Sweep::Hit(hit) = sweep(barrel, rail, dt) else {
            panic!("missed a brief contact between rotating faces");
        };
        assert!(hit.time > 0. && hit.time < 0.0008 && separation(hit.time).abs() <= TOL);
        // Back the rail off 2 µm. The minimum gap is now positive.
        rail.center.x += 2e-6;
        assert!(matches!(sweep(barrel, rail, dt), Sweep::Clear));
    }

    #[test]
    fn fin_corner_on_a_taper_and_edge_on_a_rim_keep_their_witness() {
        let h = Vec3::new(0.23, 0.06, 0.28);
        let a = Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, h);
        // The mid-wall normal follows the slope of a 1.5 m cone.
        let side = Vec3::new(0.6, 0., 0.8);
        let wall = (side * 1.5 + Vec3::Y * 0.15).normalized();
        // Place the small rim on an interior point of the Z edge.
        let edge = Vec3::new(h.x, h.y, 0.081);
        let rim = Vec3::new(0.8, 0.6, 0.);
        let axis = (rim * -0.6 + Vec3::Z * 0.8).normalized();
        let radial = (rim - axis * rim.dot(axis)).normalized();
        for (point, normal, u, arm) in [
            (h, wall, Vec3::Y * -1., side * 0.475),
            (edge, rim, axis, radial * 0.4 - axis * 0.75),
        ] {
            let b = Piece::tapered(Vec3::ZERO, u, 1.5, 0.55, 0.4);
            for gap in [0.002, 1e-6, 0., -1e-7, -0.001] {
                let delta = point + arm + normal * gap;
                let pair = Pair { a, b, delta };
                let mid = point + normal * (gap * 0.5);
                let front = pair.gap(None);
                let back = Pair {
                    a: b,
                    b: a,
                    delta: delta * -1.,
                }
                .gap(None);
                assert!((front.lower - gap).abs() < 1e-10 && (back.upper - gap).abs() < 1e-10);
                assert!(
                    (front.normal - normal).len() < 1e-9 && (back.normal + normal).len() < 1e-9
                );
                assert!(
                    (front.point - mid).len() < 1e-9 && (back.point + delta - mid).len() < 1e-9
                );
            }
        }
    }

    #[test]
    fn skew_cylinder_wall_on_an_edge_or_corner() {
        let h = Vec3::new(0.23, 0.06, 0.28);
        let u = Vec3::new(0.25, 1., 0.).normalized();
        let a = Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, h);
        let b = Piece::tapered(Vec3::ZERO, u, 2., 1., 1.);
        let out = u.cross(Vec3::Z).normalized();
        for (z, normal) in [(0.08, out), (h.z, (out + Vec3::Z * 0.4).normalized())] {
            let point = Vec3::new(h.x, -h.y, z);
            for gap in [0.002, -0.001, 0.] {
                let delta = point + normal * (1. + gap) + u * 0.135;
                let side = Pair { a, b, delta }.flank().unwrap();
                assert!((side.lower - gap).abs() < 1e-12 && (side.normal - normal).len() < 1e-12);
                let midpoint = point + normal * (0.5 * gap);
                assert!((side.point - midpoint).len() < 1e-12);
                let rev = Pair {
                    a: b,
                    b: a,
                    delta: delta * -1.,
                }
                .gap(None);
                assert!((rev.upper - gap).abs() < 1e-12);
                assert!((rev.point + delta - midpoint).len() < 1e-12);
            }
            // The same radial overlap no longer proves penetration if
            // the end of the cylinder has already cleared the fitting.
            let delta = point + normal * 0.999 + u * 1.5;
            let rim = Pair { a, b, delta };
            assert!(rim.flank().is_none() && rim.gap(None).lower > 0.);
        }

        // The end of a 15 m pipe projects through a tilted fitting.
        // Only the wall can touch it. Check either side of contact.
        let a = Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(0.27, 0.345, 0.035));
        let u = Vec3::new(0.96, 0.28, 0.);
        let b = Piece::tapered(Vec3::ZERO, u, 15., 0.25, 0.25);
        let out = Vec3::new(-0.28, 0.96, 0.);
        for gap in [1e-5, -1e-5] {
            let delta = Vec3::new(-0.27, 0.345, 0.) + out * (0.25 + gap) + u * 5.25;
            let side = Pair { a, b, delta }.gap(None);
            assert!((side.upper - gap).abs() < 1e-12 && (side.normal - out).len() < 1e-12);
        }
    }

    #[test]
    fn oblique_box_edge_has_the_radial_depth_of_a_round_wall() {
        let mut wall = path(0., 0., 1.);
        wall.piece = Piece::tapered(Vec3::ZERO, Vec3::Y, 2., 1., 1.);
        let mut rail = path(0., 0., 1.);
        let h = Vec3::new(0.08, 1.5, 0.08);
        rail.piece = Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, h);
        let (s, c) = 24_f64.to_radians().sin_cos();
        let n = Vec3::new(c, 0., s);
        // Closest vertical edge is exactly 0.1 mm inside the wall.
        let depth = 0.0001;
        rail.center = n * (1. - depth) + Vec3::new(h.x, 0., h.z);
        for (a, b, axis) in [(wall, rail, n), (rail, wall, n * -1.)] {
            let hit = check(sweep(a, b, 0.), 0., 0.);
            assert!((hit.penetration - depth).abs() < 1e-6);
            assert!(hit.normal.dot(axis) > 0.999999);
            let mut pair = UniformSweep::new(&a, &b);
            assert!(matches!(pair.start(), Proximity::Near(_, gap) if gap < 0.));
            for skin in [SUPPORT_BAND, TOL] {
                let h = check(pair.cast(0.001, skin), 0., 0.);
                assert_eq!(
                    (h.normal, h.arm_a, h.arm_b),
                    (hit.normal, hit.arm_a, hit.arm_b)
                );
                assert_eq!(h.penetration, hit.penetration);
            }
        }
        // Warm the same cache slot. Moving just the rim without changing
        // either center must clear the old contact, in either order.
        let mut narrow = rail;
        narrow.piece = Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(0.079, h.y, 0.079));
        for reverse in [false, true] {
            let cast = |p| {
                if reverse {
                    sweep(p, wall, 0.)
                } else {
                    sweep(wall, p, 0.)
                }
            };
            check(cast(rail), 0., 0.);
            assert!(matches!(cast(narrow), Sweep::Clear));
            check(cast(rail), 0., 0.);
        }
    }

    #[test]
    fn loose_wheel_near_a_large_slab() {
        // Reduced from the low-grip course. Check the finite cylinder
        // against the exact height of its lowest rim, in both orders.
        let mut slab = path(15., 0., 1.);
        slab.center.y = -0.5;
        slab.piece = Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(40., 0.5, 16.));
        let axle = Vec3::new(
            -0.9994029062305823,
            -0.011632726881965746,
            0.03253476115104345,
        );
        let mut disk = Path {
            center: Vec3::new(
                -24.722176631385796,
                0.25091484095031913,
                -12.757568219371802,
            ),
            velocity: Vec3::new(
                0.10167904645266199,
                -0.030389805727761295,
                0.12493479151089024,
            ),
            spin: Vec3::new(
                0.49752533144932953,
                -0.0004675844593214605,
                -0.40503410893868885,
            ),
            piece: Piece::tapered(Vec3::ZERO, axle, 0.16, 0.25, 0.25),
        };
        // Near the cap normal, the extreme point must stay on the rim.
        let end = disk.piece.support((axle + Vec3::Z * 1e-10).normalized());
        assert!(
            (end.dot(axle) - 0.08).abs() < 1e-12 && (end.cross(axle).len() - 0.25).abs() < 1e-12
        );
        let gap = disk.center.y - 0.08 * axle.y.abs() - 0.25 * (1. - axle.y * axle.y).sqrt();
        for (a, b) in [(slab, disk), (disk, slab)] {
            let (_, measured) = support(a, b, 2e-6).unwrap();
            assert!((gap - measured).abs() < 1e-12);
            assert!(matches!(sweep(a, b, 1e-6), Sweep::Clear));
        }
        disk.spin = Vec3::ZERO;
        disk.velocity = Vec3::Y * -1.;
        let h = check(sweep(slab, disk, 0.01), gap, 1.);
        assert!((gap - h.time).abs() < 1e-9 && h.normal.y > 0.99999);
        // The face plane alone would hit, but the wheel misses its edge.
        disk.center.x = -25.5;
        assert!(matches!(sweep(slab, disk, 0.1), Sweep::Clear));
        // Slew about the plane normal. A bound using only the rim's
        // speed used to exhaust the cast iterations in the first µs.
        disk.piece = Piece::tapered(Vec3::ZERO, Vec3::Z, 0.16, 0.25, 0.25);
        disk.center = Vec3::Y * 0.250002;
        disk.spin = Vec3::Y * 40.;
        disk.velocity = Vec3::X * 10.;
        assert!(matches!(sweep(slab, disk, 0.05), Sweep::Clear));
        disk.velocity.y = -0.0001;
        let Sweep::Hit(h) = sweep(disk, slab, 0.04) else {
            panic!("missed slow approach")
        };
        assert!((h.time - 0.02).abs() < 1e-5);
        disk.spin = Vec3::ZERO;
        // The loaded side and the flat cap need different supports.
        // Start below the plane to catch an interior GJK witness.
        for (axis, extent, count) in [(Vec3::Z, 0.25, 2), (Vec3::Y, 0.08, 4)] {
            disk.piece = Piece::tapered(Vec3::ZERO, axis, 0.16, 0.25, 0.25);
            disk.center = Vec3::Y * (extent - 0.003);
            for (a, b) in [(slab, disk), (disk, slab)] {
                let (touch, gap) = support(a, b, 0.).unwrap();
                assert!((gap + 0.003).abs() < 1e-12);
                let mut sum = Vec3::ZERO;
                assert_eq!(
                    patch(a, b, touch)
                        .inspect(|p| {
                            let pa = a.center + p.arm_a;
                            let pb = b.center + p.arm_b;
                            assert!((pa - pb).len() < 1e-12);
                            assert!((pa.y + 0.0015).abs() < 1e-12);
                            sum = sum + pa;
                        })
                        .count(),
                    count
                );
                assert!(sum.x.hypot(sum.z) < 1e-12);
            }
        }
    }

    #[test]
    fn synchronized_casts_across_fast_thin_and_tangent_targets() {
        for offset in [0., 600_000., -7_000_000., 150_000_000_000.] {
            let common = Vec3::new(7500., 120., -45.);
            let mut a = path(offset - 10., 10000., 0.5);
            let mut b = path(offset + 10., -10000., 0.5);
            a.velocity = a.velocity + common;
            b.velocity = b.velocity + common;
            let h = check(sweep(a, b, 0.001), 0.00095, 20_000.);
            assert!((h.normal - Vec3::X).len() < 1e-9);
            b.center.y = 1.;
            let h = check(sweep(a, b, 0.002), 0.001, 20_000.);
            assert!(h.normal.dot(b.velocity - a.velocity).abs() < 1e-6);
            b.center.y += 1e-5;
            assert!(matches!(sweep(a, b, 0.002), Sweep::Clear));
            a.piece = Piece::sphere(Vec3::ZERO, 0.01);
            b.center = Vec3::X * offset;
            b.piece = Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(0.001, 1., 1.));
            for hit in [sweep(a, b, 0.001), sweep(b, a, 0.001)] {
                check(hit, 0.00049945, 20_000.);
            }
            a.center.y = 1.011;
            assert!(matches!(sweep(a, b, 0.001), Sweep::Clear));
        }
        let a = path(-2.5, 10., 0.05);
        let mut b = path(0., 0., 0.05);
        b.velocity = Vec3::Y * 10.;
        b.center = Vec3::Y * -7.5;
        assert!(matches!(sweep(a, b, 1.), Sweep::Clear));
    }

    #[test]
    fn a_turn_can_close_a_gap_even_with_zero_initial_approach() {
        let a = Piece::sphere(Vec3::X * -1., 0.1);
        let b = Piece::sphere(Vec3::ZERO, 0.1);
        let d = Vec3::X * 0.201;
        NORMALS.with(|table| table[direction_slot(d)].set(Vec3::X * 0.75));
        let clear = |axis: Vec3| {
            let turns = [(axis * 0.05, 0.055), (Vec3::ZERO, 0.)];
            a.prior_clear(&b, d, Vec3::Y * -0.05, 0., Some(turns))
        };
        // A spin about the separating axis preserves the gap. Turning
        // around Z moves the offset toward B by 1 - cos(0.05) > 1 mm.
        assert!(clear(Vec3::X));
        assert!(!clear(Vec3::Z));
    }

    #[test]
    fn rail_and_turning_booster_keep_the_full_clearance_band() {
        let rail = Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(0.05, 1., 0.05));
        let axis = (Vec3::X - Vec3::Z).normalized();
        let booster = Piece::tapered(Vec3::ZERO, axis, 4., 0.5, 0.3);
        let n = axis.cross(Vec3::Y).normalized();
        for (direction, gap) in [
            (Vec3::Y, 1.5),
            (axis, 2. + 0.05 * 2f64.sqrt()),
            (n, 0.5 + 0.05 * 2f64.sqrt()),
        ] {
            // Face, cap and common perpendicular. A turn or translation
            // of 2 mm could close the remaining gap in any direction.
            let offset = direction * (gap + 0.002 + SUPPORT_BAND);
            for (a, b, d) in [(rail, booster, offset), (booster, rail, offset * -1.)] {
                assert!(a.bounds_separate(b, d, 0.0019));
                assert!(!a.bounds_separate(b, d, 0.002));
                // Exercise a warm, non-unit hint in both orientations.
                let toward = d.normalized();
                NORMALS.with(|table| table[direction_slot(d)].set(toward * 0.75));
                let drift = toward * -0.001;
                assert!(a.prior_clear(&b, d, drift, 0.0009, None));
                assert!(!a.prior_clear(&b, d, drift, 0.001, None));
                assert!(!a.prior_clear(&b, d, drift * 2., 0., None));
            }
        }
    }

    #[test]
    fn skew_booster_flanks() {
        // 60.5 nm between two spinning cylinders. Even the summed
        // tip speeds cannot close the gap in this short prefix.
        let x = Vec3::new(0.8, -0.6, 0.);
        for angle in [1e-8_f64, 1e-6, 0.0005, 0.01, 0.042] {
            let (sn, cs) = angle.sin_cos();
            let y = x * cs + Vec3::new(0.36, 0.48, 0.8) * sn;
            let n = x.cross(y).normalized();
            let mut a = path(0., 0., 0.71);
            a.piece = Piece::tapered(Vec3::ZERO, x, 4.21, 0.71, 0.71);
            let mut b = a;
            b.piece = Piece::tapered(Vec3::ZERO, y, 4.21, 0.71, 0.71);
            b.center = x * 0.84352 - y * 0.1 + n * (1.42 + 6.05e-8);
            b.velocity = n * -0.1;
            a.spin = Vec3::Y * 0.2;
            b.spin = Vec3::X * 0.4;
            let opposed = Path {
                piece: Piece::tapered(Vec3::ZERO, y * -1., 4.21, 0.71, 0.71),
                ..b
            };
            for (u, v) in [(a, b), (b, a), (a, opposed)] {
                assert!(!u.piece.bounds_separate(v.piece, v.center - u.center, 0.));
                assert!(matches!(sweep(u, v, 1e-9), Sweep::Clear));
            }
            // Translate the same pair through contact at 20 km/s.
            a.spin = Vec3::ZERO;
            b.spin = Vec3::ZERO;
            b.center = b.center + n * 10.;
            b.velocity = n * -20_000.;
            // The shorter prefix misses. Retain the first touch at
            // the edge of the support band, including at tiny angles.
            let d = b.center - a.center;
            assert!(a.piece.bounds_separate(b.piece, d, 9.99));
            let edge = 10. + 6.05e-8 - SUPPORT_BAND;
            assert!(!a.piece.bounds_separate(b.piece, d, edge));
            let h = check(sweep(a, b, 0.001), 0.0005, 20_000.);
            let along = if angle < 1e-5 {
                (0.84352 - 0.1 * cs) * 0.5
            } else {
                0.84352
            };
            assert!(
                (h.arm_a - (x * along + n * 0.71)).len() < 1e-6,
                "{angle:e} {h:?}"
            );
            assert!((h.normal - n).len() < 1e-6);
        }
    }

    #[test]
    fn an_edge_supports_only_the_portion_inside_the_cap() {
        let mut box_path = path(0., 0., 1.);
        box_path.piece = Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(0.8, 1., 1.));
        let corner = Vec3::new(0.8, 1., 1.);
        let center = corner + Vec3::new(0., -0.8, 0.6) * 0.6;
        for tilt in [0., 0.001] {
            let n = Vec3::new(tilt, 0.6, 0.8).normalized();
            let disk = Path {
                piece: Piece::tapered(Vec3::ZERO, n, 0.4, 1., 1.),
                center: center + n * 0.2,
                ..box_path
            };
            for (a, b) in [(box_path, disk), (disk, box_path)] {
                let h = check(sweep(a, b, 0.), 0., 0.);
                assert_eq!(patch(a, b, h).count(), 1);
                let mut points = wall_patch(a, b, h);
                if tilt != 0. {
                    // At the near corner the other rim stands 0.8 mm off the edge.
                    assert_eq!(points.count(), 1);
                    continue;
                }
                // Half the chord extends beyond the corner of the box.
                for x in [0., 0.8] {
                    let p = points.next().expect("flat chord endpoint");
                    let at = Vec3::new(x, 1., 1.);
                    assert!((a.center + p.arm_a - at).len() < 1e-7);
                    assert!((b.center + p.arm_b - at).len() < 1e-7);
                    assert!(p.penetration < 1e-7);
                }
                assert!(points.next().is_none());
            }
        }
    }

    #[test]
    fn co_rotating_caps_resolve_a_thin_seam() {
        // The cylinder and its neighbour turn together. Their adjacent
        // caps overlap radially but have a known axial gap throughout.
        let a = Piece::tapered(Vec3::ZERO, Vec3::Y, 4.21, 0.71, 0.71);
        let b = Piece::tapered(Vec3::ZERO, Vec3::Y, 1.18, 0.51, 0.71);
        let spin = Vec3::Z * 2.1;
        let dt = 0.008;
        let cast = |dip: f64| {
            // The measured gap is g(t) = 200 nm - dip * u * (1 - u).
            // Bound both rims, motion of the centre line and g''.
            articulated(Vec3::ZERO, dt, 14., 32., LINK_SKIN, |t| {
                let u = t / dt;
                let gap = 200e-9 - dip * u * (1. - u);
                let separation = Vec3::Z * 1.419 - Vec3::Y * (2.695 + gap);
                (
                    [a.rotated(spin, t), b.rotated(spin, t)],
                    separation.rotated(Vec3::Z, 2.1 * t),
                )
            })
        };
        assert!(matches!(cast(0.), Sweep::Clear));
        let Sweep::Hit(hit) = cast(1e-6) else {
            panic!("missed the brief contact between two clear endpoints");
        };
        let u = hit.time / dt;
        let gap = 200e-9 - 1e-6 * u * (1. - u);
        assert!(u < 0.5 && gap.abs() <= TOL, "{hit:?}");
    }

    #[test]
    fn co_rotating_rims_keep_a_real_gap_and_detect_closure() {
        // The +X extreme of each oblique cylinder is exactly at
        // sqrt(1/2) m. Turn both bodies and the centre line together.
        // The distance is therefore 200 nm - approach * t.
        let a = Piece::tapered(Vec3::ZERO, Vec3::X + Vec3::Y, 1., 0.5, 0.5);
        let b = Piece::tapered(Vec3::ZERO, Vec3::X + Vec3::Z, 1., 0.5, 0.5);
        let spin = Vec3::Z * 4.;
        let cast = |approach: f64| {
            // Upper bounds include both rims, the centre line and
            // the small velocity along the rotating normal.
            articulated(Vec3::ZERO, 0.004, 12., 48., LINK_SKIN, |t| {
                let x = std::f64::consts::SQRT_2 + 200e-9 - approach * t;
                (
                    [a.rotated(spin, t), b.rotated(spin, t)],
                    Vec3::X.rotated(Vec3::Z, 4. * t) * x,
                )
            })
        };
        let clear = cast(0.);
        assert!(matches!(clear, Sweep::Clear), "{clear:?}");
        let Sweep::Hit(hit) = cast(0.0002) else {
            panic!("missed the closing rims")
        };
        assert!((0.00075..=0.001001).contains(&hit.time), "{hit:?}");
    }

    #[test]
    fn tilted_rims_do_not_block_time_in_a_real_gap() {
        // Release 135, one booster, powered turn. Both 1.7 m rims
        // meet at an oblique angle. The simplex alone gave an interval
        // from -91 to +1172 nm on a shrinking sweep.
        let a = Path {
            piece: Piece::tapered(
                Vec3::ZERO,
                Vec3::new(0.9451808598211932, -0.10595888905562893, 0.3088783839276669),
                0.800000011920929,
                1.7000000476837158,
                1.3250000476837158,
            ),
            ..path(0., 0., 1.)
        };
        let b = Path {
            piece: Piece::tapered(
                Vec3::ZERO,
                Vec3::new(0.9494881607518971, 0.017653760250415065, 0.3133058846255538),
                5.800000190734863,
                1.7000000476837158,
                1.7000000476837158,
            ),
            center: Vec3::new(
                -3.33649231347772,
                0.0001033637672662735,
                -1.0819361142118769,
            ),
            ..a
        };
        for (x, y) in [(a, b), (b, a)] {
            let pair = Pair {
                a: x.piece,
                b: y.piece,
                delta: y.center - x.center,
            };
            let g = pair.gap(None);
            assert!((219e-9..221e-9).contains(&g.lower) && g.upper - g.lower < 1.1e-9);
            assert!(matches!(sweep(x, y, 1e-6), Sweep::Clear));
            let incoming = Path {
                velocity: g.normal * (-1.),
                ..y
            };
            let hit = check(sweep(x, incoming, 1e-6), 2.2e-7, 1.);
            assert!((1.6e-7..2.3e-7).contains(&hit.time));
        }
    }

    #[test]
    fn tilted_rim_meets_the_middle_of_a_tapered_wall() {
        // The wall runs from radius 2 to 1 over four metres. Construct
        // a rim tangent to its midpoint and approach along the normal.
        let n = Vec3::new(4., 1., 0.).normalized();
        let point = Vec3::X * 1.5;
        let b = Vec3::new(0.3, 0.9, 0.4).normalized();
        let edge = (b * b.dot(n) - n).normalized() * 0.5 - b * 0.3;
        let a = Path {
            piece: Piece::tapered(Vec3::ZERO, Vec3::Y, 4., 2., 1.),
            ..path(0., 0., 1.)
        };
        let at = |gap: f64| Path {
            piece: Piece::tapered(Vec3::ZERO, b, 0.6, 0.5, 0.3),
            center: point - edge + n * gap,
            velocity: n * (-20_000.),
            ..a
        };
        for reverse in [false, true] {
            let order = |v| if reverse { (v, a) } else { (a, v) };
            let (x, y) = order(at(2.));
            let hit = check(sweep(x, y, 0.001), 0.0001, 20_000.);
            let (arm, normal) = if reverse {
                (hit.arm_b, hit.normal * (-1.))
            } else {
                (hit.arm_a, hit.normal)
            };
            assert!(
                (arm - point).len() < 1e-7 && (normal - n).len() < 1e-8,
                "{hit:?}"
            );
            let (x, y) = order(at(-0.0002));
            let h = check(sweep(x, y, 0.), 0., 0.);
            assert!((h.penetration - 0.0002).abs() < 1e-9, "{h:?}");
        }
    }

    #[test]
    fn nearly_parallel_stage_faces_resolve_clearance_and_closure() {
        // A narrow nozzle rim projects well inside a wider release ring.
        // A small out-of-plane tilt can leave a simplex spanning both sides
        // of zero no matter how often the time interval is halved.
        let axis = Vec3::new(-1., 3., 0.).normalized();
        let across = axis.cross(Vec3::Z);
        let bell = (axis + across * 1e-6 + Vec3::Z * 1e-12).normalized();
        let a = Path {
            piece: Piece::tapered(Vec3::ZERO, bell, 3., 1., 3.3),
            ..path(0., 0., 1.)
        };
        // Project both half lengths and the tilted 1 m rim onto the ring axis.
        let touching = axis.cross(bell).len() + 1.5 * axis.dot(bell) + 0.75;
        let gap = 100e-9;
        let b = Path {
            piece: Piece::tapered(Vec3::ZERO, axis, 1.5, 3., 3.),
            center: axis * (-touching - gap) + across * 1e-5,
            ..a
        };
        for reverse in [false, true] {
            let cast = |ring: Path| {
                let (x, y) = if reverse { (ring, a) } else { (a, ring) };
                sweep(x, y, 1. / 60.)
            };
            let free = cast(b);
            assert!(matches!(free, Sweep::Clear), "{free:?}");
            let speed = 0.01;
            let closing = Path {
                velocity: axis * speed,
                ..b
            };
            let hit = check(cast(closing), gap / speed, speed);
            assert!(hit.time > 0.);
            let inside = Path {
                center: b.center + axis * (2. * gap),
                ..b
            };
            let contact = check(cast(inside), 0., 0.);
            assert!((contact.penetration - gap).abs() < TOL, "{contact:?}");
        }
    }

    #[test]
    fn a_rim_just_inside_a_cap_has_a_signed_depth() {
        // Release 176, one booster under power. A tiny tilt picked
        // opposite rims until the clock could no longer subdivide.
        let a = Path {
            piece: Piece::tapered(
                Vec3::ZERO,
                Vec3::new(-0.983678633706869, -0.093250635598138, 0.153885231744736),
                0.800000011920929,
                1.700000047683716,
                1.325000047683716,
            ),
            ..path(0., 0., 1.)
        };
        let b = Path {
            piece: Piece::tapered(
                Vec3::ZERO,
                Vec3::new(-0.988291839394961, 0.006034475852826, 0.15245597819209),
                5.709765814244747,
                1.684062600135803,
                1.684062600135803,
            ),
            center: Vec3::new(3.380401417612802, 0.01129650475923, -0.530822143403048),
            ..a
        };
        for (x, y) in [(a, b), (b, a)] {
            let h = check(sweep(x, y, 1e-6), 0., 0.);
            assert!((184e-9..185e-9).contains(&h.penetration), "{h:?}");
            let clear = Path {
                center: y.center + h.normal * 4e-7,
                ..y
            };
            assert!(matches!(sweep(x, clear, 1e-6), Sweep::Clear));
        }
    }

    #[test]
    fn shallow_rim_overlap_cannot_block_the_next_sweep() {
        // Release 342, one booster coasting straight. A and B have
        // nearly aligned end caps. Neither face covers the other rim.
        let a = Path {
            piece: Piece::tapered(
                Vec3::ZERO,
                Vec3::new(-0.986417230533, 0.003889948233, -0.164213019004),
                4.15000021458,
                1.61500000954,
                1.61500000954,
            ),
            ..path(0., 0., 1.)
        };
        let b = Path {
            piece: Piece::tapered(
                Vec3::ZERO,
                Vec3::new(-0.985410206908, -0.044446673816, -0.164290040198),
                0.80000001192,
                1.70000004768,
                1.32500004768,
            ),
            center: Vec3::new(-2.517133298601, 0.073698284664, -0.447362375999),
            ..a
        };
        for (x, y) in [(a, b), (b, a)] {
            let h = check(sweep(x, y, 1e-6), 0., 0.);
            assert!((0.99e-6..1.01e-6).contains(&h.penetration), "{h:?}");
            let clear = Path {
                center: y.center + h.normal * 2e-6,
                ..y
            };
            assert!(matches!(sweep(x, clear, 1e-6), Sweep::Clear));
        }
    }

    #[test]
    fn rotating_rim_witness_on_a_flat_cap() {
        let mut rim = path(0., 0., 1.);
        let axis = Vec3::new(0.6, -0.013, 0.8).normalized();
        rim.piece = Piece::tapered(Vec3::ZERO, axis, 3.45, 1.325, 1.325);
        rim.spin = Vec3::Z * 4.5;
        let tip = rim.piece.support(Vec3::X);
        let mut cap = path(tip.x + 1. + 1.5e-8, 0., 1.);
        cap.piece = Piece::tapered(Vec3::ZERO, Vec3::X, 2., 1., 0.25);
        cap.center.y = 0.13;
        let fwd = check(sweep(rim, cap, 0.), 0., 0.);
        let rev = check(sweep(cap, rim, 0.), 0., 0.);
        for arm in [fwd.arm_a, rev.arm_b] {
            assert!((arm - tip).len() <= TOL, "{arm:?} vs {tip:?}");
        }
        // During the approach the exact plane gives the full distance
        // even when a cast could have stopped at any separating plane.
        let gap = 4e-5;
        cap.center.x = tip.x + 1. + gap;
        for (a, b, sign) in [(rim, cap, 1.), (cap, rim, -1.)] {
            let pair = Pair {
                a: a.piece,
                b: b.piece,
                delta: b.center - a.center,
            };
            let bound = pair.gap_until(Some(Vec3::Z), 0.);
            assert_eq!(bound.normal, Vec3::X * sign);
            assert!((bound.lower - gap).abs() < 1e-12);
            assert_eq!(bound.upper, bound.lower);
            let mid = a.center + bound.point;
            assert!((mid - (tip + Vec3::X * (0.5 * gap))).len() < 1e-12);
        }
        // The same plane outside the small end of the cone is clear.
        cap.piece = Piece::tapered(Vec3::ZERO, Vec3::X, 2., 0.25, 1.);
        assert!(matches!(sweep(rim, cap, 0.), Sweep::Clear));
    }

    #[test]
    fn tip_beneath_a_flared_cap_can_still_clear_the_wall() {
        let mut flare = path(0., 0., 1.);
        flare.piece = Piece::tapered(Vec3::ZERO, Vec3::Y, 0.2, 0.02, 1.);
        let mut tip = flare;
        let axis = Vec3::new(1., 0.12, 0.).normalized();
        tip.piece = Piece::tapered(Vec3::ZERO, axis, 0.5, 0., 0.02);
        // The tip projects onto the cap 20 mm below its face. At
        // this height the wall ends at 0.902 m. The tip is outside.
        tip.center = Vec3::new(0.96, 0.08, 0.) + axis * 0.25;
        for (a, b) in [(flare, tip), (tip, flare)] {
            assert!(matches!(sweep(a, b, 0.), Sweep::Clear));
        }
    }

    #[test]
    fn t02_rotating_tip_frames() {
        let duration = 0.02;
        for turns in [0.5, 1.] {
            let spin = turns * TAU / duration;
            let expected = (PI * 0.5 - 2. * 0.025_f64.asin()) / spin;
            for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                for shift in [0., -1.5e11, 1.5e11] {
                    let mut tip = path(0., 0., 0.05);
                    tip.piece = Piece::sphere(Vec3::X * 2., 0.05);
                    tip.spin = Vec3::Z * spin;
                    tip.center = axis * shift;
                    tip.velocity = Vec3::X * 7500.;
                    let mut target = path(0., 0., 0.05);
                    target.center = tip.center + Vec3::Y * 2.;
                    target.velocity = tip.velocity;
                    for reverse in [false, true] {
                        let (a, b) = if reverse {
                            (target, tip)
                        } else {
                            (tip, target)
                        };
                        let Sweep::Hit(hit) = sweep(a, b, duration) else {
                            panic!(
                                "missed rotating tip turns={turns} axis={axis:?} shift={shift} reverse={reverse}"
                            );
                        };
                        assert!(
                            (hit.time - expected).abs() < 1e-6,
                            "{hit:?} expected {expected}"
                        );
                        let actual_tip = Vec3::X.rotated(Vec3::Z, spin * hit.time) * 2.;
                        let distance = (target.center - tip.center - actual_tip).len();
                        assert!(
                            (distance - 0.1).abs() < 0.001,
                            "distance={distance}, {hit:?}"
                        );
                        let delta = b.center - a.center + (b.velocity - a.velocity) * hit.time;
                        assert!((delta + hit.arm_b - hit.arm_a).len() < 0.001, "{hit:?}");
                        let mut far = target;
                        far.center = tip.center + Vec3::Y * 2.101;
                        let (a, b) = if reverse { (far, tip) } else { (tip, far) };
                        assert!(
                            matches!(sweep(a, b, duration), Sweep::Clear),
                            "near miss turns={turns} axis={axis:?} shift={shift} reverse={reverse}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn rotating_tip_and_translating_rocket_profiles() {
        // The near faces turn in parallel. With zero centre velocity
        // their normal separation is exactly d cos(t) - thickness.
        let mut plate = path(0., 0., 1.);
        plate.piece = Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(0.5, 0.1, 0.25));
        plate.spin = Vec3::Z;
        let mut peer = plate;
        peer.center = Vec3::Y * 0.200002;
        let touch = (0.2 / peer.center.y).acos();
        assert!(matches!(sweep(plate, peer, touch * 0.7), Sweep::Clear));
        let Sweep::Hit(h) = sweep(plate, peer, touch * 1.25) else {
            panic!("co-rotating plates lost contact")
        };
        assert!((0.2 - peer.center.y * h.time.cos()).abs() < 1e-7);
        let mut a = path(0., 0., 0.05);
        a.piece = Piece::sphere(Vec3::X * 2., 0.05);
        a.spin = Vec3::Z * (PI / 0.02);
        let mut b = path(0., 0., 0.05);
        b.center = Vec3::Y * 2.;
        let expected = (PI * 0.5 - 2. * 0.025_f64.asin()) / a.spin.z;
        check(sweep(a, b, 0.04), expected, 2. * a.spin.z);
        a.spin = Vec3::Z * -TAU;
        assert!(matches!(sweep(a, b, 0.1), Sweep::Clear));
        a.piece = Piece::tapered(Vec3::ZERO, Vec3::Y, 4., 0.5, 0.5);
        a.spin = Vec3::ZERO;
        b = path(5., -20_000., 1.);
        b.piece = Piece::tapered(Vec3::ZERO, Vec3::Y, 2., 1., 1.);
        b.center.y = 1.9;
        let hit = check(sweep(a, b, 0.001), 3.5 / 20_000., 20_000.);
        assert!(hit.normal.x > 0.99999, "{hit:?}");
        b.center.y = 3.002;
        assert!(matches!(sweep(a, b, 0.001), Sweep::Clear));
        b = path(0., 0., 0.2);
        b.center = Vec3::Y * 6.;
        b.velocity = Vec3::Y * -1.;
        b.piece = Piece::tapered(Vec3::ZERO, Vec3::Y, 1., 1., 0.2);
        let hit = check(sweep(a, b, 5.), 3.5, 1.);
        assert!((hit.arm_a - Vec3::Y * 2.).len() < 1e-6);
        // Exercise the general support-mapped path. At first contact the
        // side of the upper cylinder meets a perpendicular cylinder.
        b.piece = Piece::tapered(Vec3::ZERO, Vec3::X, 3., 0.4, 0.4);
        let hit = check(sweep(a, b, 5.), 3.6, 1.);
        assert!(hit.normal.y > 0.99999);
        // Two tapered side walls. The contact normal is inclined.
        b.center = Vec3::X * 5.;
        b.velocity = Vec3::X * -1.;
        a.piece = Piece::tapered(Vec3::ZERO, Vec3::Y, 2., 0.5, 1.);
        b.piece = Piece::tapered(Vec3::ZERO, Vec3::Y, 2., 1., 0.5);
        let hit = check(sweep(a, b, 5.), 3.5, 1.);
        assert!(hit.normal.dot(Vec3::new(1., -0.25, 0.).normalized()) > 0.99999);
    }
}
