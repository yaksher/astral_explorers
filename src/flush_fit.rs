//! Display-only correction from one installed socket circle to its mate.
//! The part with the fixed circle retains its full fitted rim. On the other
//! part, taper the correction away before reaching the middle of the shell.
use super::{Instance, Vertex};
use crate::vehicle::{V, add, cross, scale, sub, unit};

fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn parallel(a: V, b: V) -> bool {
    let difference = sub(a, b);
    dot(difference, difference) <= 0.0003_f32.powi(2)
}

#[derive(Clone, Copy)]
pub(super) struct FaceFit {
    station: f32,
    shift: V,
    dx: V,
    dz: V,
    axis: V,
    dw_dy: f32,
}

impl FaceFit {
    pub(super) fn between(part: Instance, mate: Instance, upper: bool) -> Option<Self> {
        let (above, below) = if upper { (mate, part) } else { (part, mate) };
        // Staging can compact a surviving column across a missing member.
        if above.column != below.column
            || above.index.checked_add(1) != Some(below.index)
            || !above.part.axial()
            || !below.part.axial()
            || !above.flush_face(false)
            || !below.flush_face(true)
        {
            return None;
        }
        let a = above.hardware();
        let b = below.hardware();
        let width = a.bottom_width.min(b.top_width);
        // A 0.2 m fitting accepts 0.6 mm of diameter error. A large stage
        // never hides a deliberate centimetre step or placement offset.
        if width <= 0. || (a.bottom_width - b.top_width).abs() > (0.003 * width).min(0.008) {
            return None;
        }
        let top = above.transform();
        let base = below.transform();
        let up = [0., 1., 0.];
        let delta = sub(top.point([0., -a.height, 0.]), base.point([0.; 3]));
        if dot(delta, delta) > (0.001 * width).min(0.003).powi(2)
            || !parallel(top.direction(up), base.direction(up))
        {
            return None;
        }
        let (own, other, shift, diameter, target, station) = if upper {
            (base, top, delta, b.top_width, a.bottom_width, 0.)
        } else {
            (
                top,
                base,
                scale(delta, -1.),
                a.bottom_width,
                b.top_width,
                -a.height,
            )
        };
        let right = own.direction([1., 0., 0.]);
        let forward = own.direction([0., 0., 1.]);
        let axis = own.direction(up);
        let normal = other.direction(up);
        let difference = sub(normal, axis);
        let n = [
            dot(right, difference),
            dot(axis, normal),
            dot(forward, difference),
        ];
        let [sx, sz] = part.skew();
        let height = part.height();
        let reach = (0.25 * height).min(0.12);
        Some(Self {
            station,
            shift: [dot(shift, right), dot(shift, axis), dot(shift, forward)],
            dx: radial_change([1., 0., 0.], n, target / diameter),
            dz: radial_change([0., 0., 1.], n, target / diameter),
            axis: [-sx / height, 1., -sz / height],
            dw_dy: if upper { reach.recip() } else { -reach.recip() },
        })
    }

    pub(super) fn displaced(&self) -> bool {
        self.shift != [0.; 3] || self.dx != [0.; 3] || self.dz != [0.; 3]
    }

    // The part transform has already placed the section centre. Add this
    // displacement in its rigid axes so a change of station never shears
    // the rim sideways a second time on an offset fuselage.
    pub(super) fn adjust(&self, v: &Vertex) -> Option<(V, V)> {
        let [x, y, z] = v.pos;
        let weight = 1. - ((y - self.station) * self.dw_dy).abs();
        if weight <= 0. {
            return None;
        }
        let delta = add(self.shift, add(scale(self.dx, x), scale(self.dz, z)));
        // The deformation gradient includes the original centre-line shear.
        // Its cofactor transports smooth surface and cap normals together.
        let dx = add([1., 0., 0.], scale(self.dx, weight));
        let dy = add(self.axis, scale(delta, self.dw_dy));
        let dz = add([0., 0., 1.], scale(self.dz, weight));
        let [nx, ny, nz] = v.normal;
        let normal = unit(add(
            add(scale(cross(dy, dz), nx), scale(cross(dz, dx), ny)),
            scale(cross(dx, dy), nz),
        ));
        Some((scale(delta, weight), normal))
    }
}

// Shortest rotation taking +Y to the mate's normal, restricted to a
// radial vector in the XZ plane. This keeps the fitted circle circular.
fn radial_change(v: V, normal: V, ratio: f32) -> V {
    let bisector = add(normal, [0., 1., 0.]);
    let rotated = sub(v, scale(bisector, dot(normal, v) / bisector[1]));
    sub(scale(rotated, ratio), v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::craft::Craft;

    #[test]
    fn flush_fit_preserves_the_circle_and_cap_normal_on_a_tilted_plane() {
        let (sin, cos) = 0.000297_f32.sin_cos();
        let normal = [0.6 * sin, cos, -0.8 * sin];
        let fit = FaceFit {
            station: 0.,
            shift: [0.0005, 0.001, 0.],
            dx: radial_change([1., 0., 0.], normal, 1.002),
            dz: radial_change([0., 0., 1.], normal, 1.002),
            axis: [-0.4, 1., 0.225],
            dw_dy: 1. / 0.12,
        };
        for i in 0..48 {
            let (s, c) = (std::f32::consts::TAU * i as f32 / 48.).sin_cos();
            let v = Vertex {
                pos: [s, 0., c],
                normal: [0., 1., 0.],
                color: 0,
                part: 0,
                logical: 0,
                slot: 0,
            };
            let (delta, n) = fit.adjust(&v).unwrap();
            let p = sub(add(v.pos, delta), fit.shift);
            assert!(dot(p, normal).abs() < 1e-6);
            assert!((dot(p, p).sqrt() - 1.002).abs() < 1e-6);
            let error = sub(n, normal);
            assert!(dot(error, error) < 1e-12);
        }
    }

    #[test]
    fn flush_fit_uses_both_joined_faces_and_bounds_displacement_at_each_scale() {
        for (angle, allowed) in [(0.000297_f32, true), (0.000303, false)] {
            let (s, c) = angle.sin_cos();
            assert_eq!(parallel([0., 1., 0.], [s, c, 0.]), allowed);
        }
        for (width, diameter_limit, center_limit) in [
            (0.2, 0.0006, 0.0002),
            (1.25, 0.00375, 0.00125),
            (12., 0.008, 0.003),
        ] {
            let craft = Craft::decode(&format!(
                "KSP15 0 ~0191a[1:{width}:2:M]~0191a[{width}:1:2:M]"
            ))
            .unwrap();
            let report = craft.check();
            let a = report.instances()[0];
            let b = report.instances()[1];
            let check = |below, expected| {
                assert_eq!(FaceFit::between(a, below, false).is_some(), expected);
                assert_eq!(FaceFit::between(below, a, true).is_some(), expected);
            };
            for (factor, expected) in [(0.99, true), (1.01, false)] {
                let mut resized = b;
                resized.tank.as_mut().unwrap().top_um += (factor * diameter_limit * 1e6) as i32;
                check(resized, expected);
                for sign in [-1., 1.] {
                    let mut axial = b;
                    axial.depth += sign * center_limit * factor;
                    check(axial, expected);
                    let mut offset = b;
                    offset.z += 0.8 * center_limit * factor;
                    offset.x += 0.6 * center_limit * factor;
                    check(offset, expected);
                }
            }
            check(
                Instance {
                    floating: true,
                    ..b
                },
                false,
            );
            if width == 12. {
                // At large diameters a residual can be visually flush while
                // still outside the editor's stricter placement magnet.
                let mut misplaced = b;
                misplaced.depth += 0.0025;
                check(misplaced, true);
                assert_eq!(a.socket_diameter_um(misplaced, false), None);
            }
            check(Instance { column: 1, ..b }, false);
            check(Instance { index: 2, ..b }, false);
            let mut tilted = b;
            tilted.pose.rotation[0] = 1;
            check(tilted, false);
        }
    }
}
