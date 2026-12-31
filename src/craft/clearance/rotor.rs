//! Moving hardware cannot take the seating and clipping allowances of
//! static joints. Check the blade sweep independently of the fixed casing.
use super::{GAP, Instance, Shape, Solid, Vec3, vec};
use crate::{
    craft::PropInstallation,
    flight::gear::{FOLD_ANGLE, WheelLink, wheel::metalwork},
};

impl Solid {
    fn rotor(v: Instance, prop: &PropInstallation) -> Self {
        let t = v.transform();
        let axes = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]].map(|a| vec(t.direction(a)));
        let round = |rings| Self {
            center: vec(t.point([0.; 3])),
            axes,
            shape: Shape::Round(rings, [0.; 2]),
            recess: 0.,
        };
        let radius = 0.5 * prop.diameter_m;
        let disk = round(vec![
            [-f64::from(prop.depth - prop.half), radius],
            [-f64::from(prop.depth + prop.half), radius],
        ]);
        if !prop.tractor {
            return disk;
        }
        // A free surface mount on the tip still caps the spinner, even
        // when it ends just short of the plane of rotation.
        let mut nose = Vec::new();
        for &[depth, radius] in prop.casing {
            nose.push([-f64::from(depth), f64::from(radius)]);
            if depth >= prop.depth {
                break;
            }
        }
        nose[0][0] += GAP;
        let spinner = round(nose);
        Self {
            center: disk.center,
            axes,
            shape: Shape::Assembly(vec![disk, spinner]),
            recess: 0.,
        }
    }

    fn obstacle(v: Instance) -> Self {
        let mut solid = Self::new(v);
        let spec = v.part.spec();
        if v.part.retractable_wheel() {
            // Bound the whole arc by short chords. A capsule around the
            // axle chord includes the sagitta even between angle samples.
            let link = WheelLink::new(spec);
            let wheels = spec.wheels();
            let [x, y, z] = solid.axes;
            let pivot = solid.center - z * link.offset();
            let mut members = Vec::new();
            const STEPS: usize = 32;
            let half_step = FOLD_ANGLE / (2 * STEPS) as f64;
            let (s, c) = half_step.sin_cos();
            for i in 0..STEPS {
                let (sin, cos) = ((2 * i + 1) as f64 * half_step).sin_cos();
                let arm = z * cos - y * sin;
                let tangent = y * cos + z * sin;
                for lateral in wheels.centers(spec.width) {
                    members.push(Self {
                        center: pivot + x * f64::from(lateral) + arm * (link.length * c),
                        axes: [x, arm, tangent],
                        shape: Shape::Tyre {
                            radius: f64::from(wheels.radius) + link.length * (1. - c),
                            half_width: 0.5 * f64::from(wheels.tread),
                            travel: link.length * s,
                        },
                        recess: 0.,
                    });
                }
                metalwork(spec, |p, half| {
                    // Project each box onto the midpoint frame over ±half_step.
                    let reach = p.z + link.offset();
                    let far = reach.abs() + half.z;
                    let side = p.y.abs() + half.y;
                    members.push(Self {
                        center: pivot + x * p.x + tangent * p.y + arm * reach,
                        axes: [x, tangent, arm],
                        shape: Shape::Box(Vec3::new(
                            half.x,
                            half.y + far * s + side * (1. - c),
                            half.z + side * s + far * (1. - c),
                        )),
                        recess: 0.,
                    });
                });
            }
            solid.shape = Shape::Assembly(members);
        } else if spec.runway_wheel {
            // The axle is local X. Match the two tyre shoulders and the
            // strut in the fixed gear contact bake.
            let wheels = spec.wheels();
            let half = 0.5 * f64::from(spec.mount_depth);
            let radius = f64::from(wheels.radius);
            let hub = half - radius;
            let [x, _, z] = solid.axes;
            let mut members = Vec::new();
            for lateral in wheels.centers(spec.width) {
                members.push(Self {
                    center: solid.center + x * f64::from(lateral) + z * hub,
                    axes: solid.axes,
                    shape: Shape::Tyre {
                        radius,
                        half_width: 0.5 * f64::from(wheels.tread),
                        travel: 0.,
                    },
                    recess: 0.,
                });
            }
            let strut = f64::from(wheels.strut_half(spec.width));
            members.push(Self {
                center: solid.center + z * (0.5 * (hub - half)),
                axes: solid.axes,
                shape: Shape::Box(Vec3::new(strut, strut, 0.5 * (hub + half))),
                recess: 0.,
            });
            solid.shape = Shape::Assembly(members);
        } else if let Some(f) = v.fairing {
            // The enclosing volume matters even when the blades would
            // fit *inside* the shell. No thrust through a closed nose.
            let h = 0.5 * f64::from(v.height());
            let mut rings = vec![[-h, 0.5 * f64::from(v.width())]];
            rings.extend(f.profile().map(|(y, r)| [h + f64::from(y), f64::from(r)]));
            solid.shape = Shape::Round(rings, [0.; 2]);
        } else if v.part.bay() {
            // A closable bay must never be able to enclose a live rotor.
            let h = 0.5 * f64::from(v.height());
            let r = 0.5 * f64::from(v.width());
            let barrel = Self {
                center: solid.center,
                axes: solid.axes,
                shape: Shape::Round(vec![[h, r], [-h, r]], [0.; 2]),
                recess: 0.,
            };
            if let Shape::Assembly(members) = &mut solid.shape {
                members.push(barrel);
            }
        }
        solid
    }
}

pub(in crate::craft) fn check(parts: &[Instance]) -> Result<(), &'static str> {
    if !parts.iter().any(|v| v.part.tractor()) {
        return Ok(());
    }
    let mut rotors: Vec<(usize, bool, Solid)> = Vec::new();
    for (i, &v) in parts.iter().enumerate() {
        if v.part.tractor() && !v.exposed {
            return Err("Fit the propeller on an open nose");
        }
        if v.exposed
            && let Some(p) = v.part.spec().prop_installation()
        {
            let sweep = Solid::rotor(v, p);
            if rotors
                .iter()
                .any(|(_, tractor, other)| (*tractor || p.tractor) && sweep.overlaps(other))
            {
                return Err("Propeller disks overlap");
            }
            rotors.push((i, p.tractor, sweep));
        }
    }
    for (i, &v) in parts.iter().enumerate() {
        let body = Solid::obstacle(v);
        if rotors
            .iter()
            .any(|(slot, tractor, sweep)| *tractor && *slot != i && sweep.overlaps(&body))
        {
            return Err("Clear the propeller blades and spinner");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::{Craft, Part, Placement, Pose, Socket, Source};

    fn engine(part: Part) -> Craft {
        let mut c = Craft::empty();
        c.insert(Part::WrenCabin, 0).unwrap();
        c.insert(part, 0).unwrap();
        c
    }

    #[test]
    fn wren_rejects_a_covered_spinner_and_recessed_blades() {
        let mut c = engine(Part::WrenProp);
        let cover = Socket::pick(c.layout()[0], Vec3::ZERO, Vec3::Y, false).unwrap();
        let cap = Placement::Skin {
            host: 0,
            socket: cover,
            copies: 1,
            mirror: false,
        };
        assert!(c.placed(Source::New(Part::Spine), cap, false).is_err());
        assert!(c.insert(Part::Fairing, 2).is_err());
        let pose = Pose {
            offset: [0, -100, 0],
            ..Pose::default()
        };
        assert!(c.set_pose(0, pose).is_err());
        assert_eq!(c.pose(0), Some(Pose::default()));
        // A hand-edited craft and a stale launch report have the same guard.
        c.stack[0].pose = pose;
        assert!(Craft::decode(&c.encode()).is_err());
        assert!(c.check().stages().is_err());
    }

    #[test]
    fn wren_compares_the_actual_tip_radius_and_gear_travel() {
        // At 10 cm behind the cabin rim, the gear socket is at D=1.30 m
        // and R=0.66 m. Move it forward to D=0.24 and out to R=0.96.
        for (motor, gear, clear) in [
            (Part::WrenProp, Part::CaravanGear, true),
            (Part::WrenProp180, Part::CaravanGear, false),
            (Part::WrenProp, Part::SwiftGear, false),
        ] {
            let mut c = engine(motor);
            let wheel = c.attach(gear, 1, 180, -110, 1).unwrap();
            let shifted = |y| Pose {
                offset: [0, y, 30],
                ..Pose::default()
            };
            assert_eq!(c.set_pose(wheel, shifted(106)).is_ok(), clear);
            // Behind the disk the narrow strut clears it, despite the
            // projection of the full-width wheel box across its plane.
            c.set_pose(
                wheel,
                shifted(if gear == Part::SwiftGear { 65 } else { 85 }),
            )
            .unwrap();
            assert_eq!(Craft::decode(&c.encode()).unwrap(), c);
        }
    }

    #[test]
    fn wren_mirrored_skin_mounts_face_outward_and_require_two_clear_disks() {
        let mut c = Craft::empty();
        c.insert(Part::Fuselage, 0).unwrap();
        let pair = |offset| {
            let socket = Socket::pick(c.layout()[0], Vec3::X * offset, Vec3::Y, false).unwrap();
            c.placed(
                Source::New(Part::WrenProp),
                Placement::Skin {
                    host: 0,
                    socket,
                    copies: 2,
                    mirror: true,
                },
                false,
            )
        };
        assert!(pair(0.90).is_err());
        let (mounted, _) = pair(1.05).unwrap();
        let layout = mounted.layout();
        assert_eq!(layout.len(), 3);
        for (v, x) in layout[1..].iter().zip([1.05, -1.05]) {
            assert!(v.exposed);
            assert_eq!(v.direction([0., 1., 0.]), [0., 1., 0.]);
            assert!((vec(v.point([0., -v.height(), 0.])) - Vec3::X * x).len() < 1e-6);
        }
        assert_eq!(Craft::decode(&mounted.encode()).unwrap(), mounted);
    }
}
