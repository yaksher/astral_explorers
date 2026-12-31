//! A picked surface seat in the parent's frame. Store local millimetres
//! and a quantized unit normal so mirroring, undo and saves are exact.
use super::{Instance, Wing};
use crate::flight::Vec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Socket {
    pub(super) point: [i32; 3],
    pub(super) normal: [i16; 3],
}

fn vec([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x.into(), y.into(), z.into())
}
fn array(v: Vec3) -> [f32; 3] {
    [v.x as f32, v.y as f32, v.z as f32]
}

impl Socket {
    pub fn pick(host: Instance, point: Vec3, normal: Vec3, reflected: bool) -> Option<Self> {
        let transform = host.transform();
        let local = |v: Vec3| {
            [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]].map(|a| v.dot(vec(transform.direction(a))))
        };
        let mut p = local(point - vec(transform.center()));
        let mut n = local(normal.normalized());
        if host.skew() != [0.; 2] {
            // Undo the shear for storage. Normals transform by its transpose.
            let [dx, dz] = host.skew().map(f64::from);
            let h = f64::from(host.height());
            let t = (p[1] / h).clamp(-0.5, 0.5);
            p[0] += dx * t;
            p[2] += dz * t;
            n[1] -= (dx * n[0] + dz * n[2]) / h;
            let length = n[0].hypot(n[1]).hypot(n[2]);
            n = n.map(|x| x / length);
        }
        let mut socket = Self {
            point: p.map(|m| (m * 1000.).round() as i32),
            normal: n.map(|x| (x * 10000.).round() as i16),
        };
        if !socket.valid(host.wing) || (host.part.bay() && !host.fixed_bay_mount(socket.point)) {
            return None;
        }
        if reflected {
            socket.reflect();
        }
        Some(socket)
    }

    /// Seat a separate control along the actual swept trailing edge.
    /// Anchor its inboard corner and align its span with the edge tangent.
    pub fn trailing_edge(host: Instance, hit: Vec3, blade: Wing) -> Option<Self> {
        let wing = host.wing?;
        if wing.control != super::WingControl::Fixed || blade.preset != super::Part::Aileron {
            return None;
        }
        let span = vec(host.direction([0., 0., 1.]));
        let chord = vec(host.direction([0., 1., 0.]));
        let rel = hit - vec(host.center());
        let z = (rel.dot(span) + 0.5 * wing.span()).clamp(0., wing.span());
        let slope = wing.trailing_slope();
        let width = wing.root() + (wing.tip() - wing.root()) * z / wing.span();
        if rel.dot(chord) + 0.5 * wing.root() + z * slope > 0.3 * width {
            return None;
        }
        let length = blade.span() / slope.hypot(1.);
        let start = (z - 0.5 * length).clamp(0., (wing.span() - length).max(0.));
        let tangent = (span - chord * slope).normalized();
        let corner = vec(host.center()) + span * (start - 0.5 * wing.span())
            - chord * (0.5 * wing.root() + slope * start);
        // The loose blade turns about quarter chord. A flush leading face
        // would drive one corner into the wing on the very first command.
        // Allow its turning radius, plus rounding of the millimetre seat
        // and the two tangent components stored in ten-thousandths.
        let bearing = 0.25 * blade.root();
        let fit = 0.001 + 0.00008 * blade.span();
        let setback = bearing + bearing.hypot(0.5 * blade.width()) + fit;
        let seat = corner - (chord + span * slope).normalized() * setback;
        Self::pick(host, seat, tangent, false)
    }

    pub(super) fn valid(self, wing: Option<Wing>) -> bool {
        let [_, y, z] = self.point.map(|v| f64::from(v) / 1000.);
        self.point.iter().all(|v| v.unsigned_abs() <= 100_000)
            && (9998. ..=10002.).contains(&vec(self.normal.map(f32::from)).len())
            && !wing.is_some_and(|w| w.moving_skin(y, z))
    }
    pub(super) fn reflect(&mut self) {
        self.point[0] = -self.point[0];
        self.normal[0] = -self.normal[0];
    }
    pub(super) fn centered(self) -> bool {
        self.point[0] == 0 && self.normal[0] == 0
    }

    pub(super) fn frame(
        mut self,
        host: Instance,
        angle: f32,
        reflected: bool,
    ) -> ([f32; 3], [[f32; 3]; 3]) {
        if reflected {
            self.reflect();
        }
        let (s, c) = angle.sin_cos();
        let turn = |[x, y, z]: [f32; 3]| [x * c + z * s, y, z * c - x * s];
        if host.skew() != [0.; 2] {
            let [x, y, z] = turn(self.point.map(|v| v as f32 * 0.001));
            let p = host.point([x, y - 0.5 * host.height(), z]);
            let n = vec(host.transform().normal(turn(self.normal.map(f32::from))));
            let up = vec(host.direction([0., 1., 0.]));
            let x = if n.dot(up).abs() > 0.999 {
                vec(host.direction(turn([0., 0., 1.]))).cross(n) * -n.dot(up).signum()
            } else {
                up.cross(n)
            }
            .normalized();
            return (p, [x, n.cross(x), n].map(array));
        }
        let normal = vec(self.normal.map(f32::from)).normalized();
        // Keep the child's long axis parallel to the host where possible.
        // At end caps use a stable roll reference instead of a tiny cross.
        let x = if normal.y.abs() > 0.999 {
            Vec3::Z.cross(normal) * -normal.y.signum()
        } else {
            Vec3::Y.cross(normal)
        };
        let x = x.normalized();
        let rotate = |v| host.direction(turn(v));
        let offset = rotate(self.point.map(|v| v as f32 * 0.001));
        let point = std::array::from_fn(|i| host.center()[i] + offset[i]);
        (
            point,
            [x, normal.cross(x), normal].map(|axis| rotate(array(axis))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::{Airfoil, Craft, Part, Placement, Pose, Source};

    #[test]
    fn skewed_wall_keeps_both_picked_sockets_and_struts_on_the_skin() {
        use crate::craft::Strut;
        let mut craft = Craft::empty();
        let p = Part::Spine;
        craft.insert(p, 0).unwrap();
        let mut cfg = craft.config(0).unwrap();
        let mut shape = cfg.tank_shape(p).unwrap();
        shape.skew_cm = [42, 58];
        cfg.tank = Some(shape);
        craft.set_config(0, cfg).unwrap();
        let part = craft.layout()[0];
        let local = [0., -2.3, 0.625];
        let point = vec(part.point(local));
        let normal = vec(part.transform().normal([0., 0., 1.]));
        let picked = Socket::pick(part, point, normal, false).unwrap();
        let foot = Strut::anchor(part, point).unwrap();
        for offset in [[42, 58], [-65, -82], [0, 0]] {
            shape.skew_cm = offset;
            cfg.tank = Some(shape);
            craft.set_config(0, cfg).unwrap();
            let part = craft.layout()[0];
            let (hit, axes) = picked.frame(part, 0., false);
            let expected = vec(part.point(local));
            assert!((vec(hit) - expected).len() < 0.001);
            assert!((part.anchor_point(foot) - expected).len() < 0.001);
            let actual_normal = vec(part.transform().normal([0., 0., 1.]));
            assert!((vec(axes[2]) - actual_normal).len() < 0.001);
        }
    }

    #[test]
    fn elevon_sits_along_a_swept_trailing_edge_and_stays_editable() {
        let mut c = Craft::empty();
        c.insert(Part::Core, 0).unwrap();
        let i = c.attach(Part::SkyhawkWing, 0, 90, 0, 2).unwrap();
        let host = c.layout()[1];
        let w = host.wing.unwrap();
        let blade = Wing::for_preset(Part::Aileron).unwrap();
        let hit = vec(host.center())
            - vec(host.direction([0., 1., 0.])) * (0.5 * w.root() + w.sweep_offset() * 0.5);
        let socket = Socket::trailing_edge(host, hit, blade).unwrap();
        let (c, id) = c
            .placed(
                Source::New(Part::Aileron),
                Placement::Skin {
                    host: i,
                    socket,
                    copies: 2,
                    mirror: false,
                },
                false,
            )
            .unwrap();
        assert_eq!(c.config(id).unwrap().wing, Some(blade));
        assert_eq!(c.copies(id), 2);
        assert!(c.layout()[3].movable_panel());
        assert_eq!(Craft::decode(&c.encode()).unwrap(), c);
    }

    #[test]
    fn separate_panels_clear_the_edge_until_a_real_interference() {
        use crate::flight::PanelClearance;

        for (tip, sweep) in [(160, 0), (100, 25), (85, -18)] {
            let mut c = Craft::decode(&format!(
                "KSP18 0 0 Ba 0,90,0,m2,0,0,wa[w:500:160:{tip}:{sweep}:false]"
            ))
            .unwrap();
            c.tilt(1, [4, 2, 12]).unwrap();
            let host = c.layout()[1];
            let w = host.wing.unwrap();
            let blade = Wing::for_preset(Part::Aileron).unwrap();
            let hit = vec(host.center())
                - vec(host.direction([0., 1., 0.]))
                    * (0.5 * w.root() + 0.5 * w.span() * w.trailing_slope());
            let socket = Socket::trailing_edge(host, hit, blade).unwrap();
            let (mut c, id) = c
                .placed(
                    Source::New(Part::Aileron),
                    Placement::Skin {
                        host: 1,
                        socket,
                        copies: 2,
                        mirror: true,
                    },
                    false,
                )
                .unwrap();
            assert_eq!(Craft::decode(&c.encode()).unwrap(), c);
            let check = |c: &Craft| PanelClearance::check(&c.layout(), id).unwrap();
            assert_eq!(check(&c), PanelClearance::default(), "sweep {sweep}");
            // Both leading corners sit just outside the actual moving
            // envelope, including after mirroring the tilted host.
            let parts = c.layout();
            for (host, panel) in [(parts[1], parts[3]), (parts[2], parts[4])] {
                let aft = (vec(host.direction([0., -1., 0.]))
                    - vec(host.direction([0., 0., 1.])) * w.trailing_slope())
                .normalized();
                let edge = vec(host.point([0., -host.height(), -0.5 * w.span() as f32]));
                for z in [-1., 1.] {
                    let gap = (vec(panel.point([0., 0., z])) - edge).dot(aft);
                    assert!((0.0053..0.0075).contains(&gap), "{gap}");
                }
            }
            // Move the leading face 5 mm forward without moving the
            // socket. A clear neutral pose now hits before the stop.
            if sweep == 0 {
                let mut cfg = c.config(id).unwrap();
                let blade = cfg.wing.as_mut().unwrap();
                blade.root_cm += 1;
                blade.tip_cm += 1;
                c.set_config(id, cfg).unwrap();
                for limit in check(&c).limits {
                    let hit = limit.unwrap();
                    assert!(matches!(hit.slots, [3, 1] | [4, 2]));
                    assert!(hit.radians > 0. && hit.radians < PanelClearance::THROW);
                }
            }
        }
    }

    #[test]
    fn picked_seat_follows_a_swept_wing_and_its_reflection() {
        let mut c =
            Craft::decode("KSP18 0 0 Ba 0,90,0,m2,0,0,wa[w:500:240:160:15:aileron]").unwrap();
        let mut cfg = c.config(1).unwrap();
        cfg.wing.as_mut().unwrap().airfoil = Some(Airfoil::CAMBERED);
        c.set_config(1, cfg).unwrap();
        c.tilt(1, [4, 2, 12]).unwrap();
        let wing = c.layout()[1];
        let point = vec(wing.center()) + vec(wing.direction([0.1, -0.56, -0.5]));
        let normal = vec(wing.direction([1., 0., 0.]));
        let socket = Socket::pick(wing, point, normal, false).unwrap();
        let (mut fitted, id) = c
            .placed(
                Source::New(Part::Battery),
                Placement::Skin {
                    host: 1,
                    socket,
                    copies: 1,
                    mirror: false,
                },
                false,
            )
            .unwrap();
        assert_eq!(fitted.copies(id), 2);
        let check = |c: &Craft| {
            let layout = c.layout();
            for (host, child, sign) in [(1, 3, 1.), (2, 4, -1.)] {
                let h = layout[host];
                let v = layout[child];
                let point = vec(h.center()) + vec(h.direction([sign * 0.1, -0.56, -0.5]));
                assert!((vec(v.point([0., -v.height(), 0.])) - point).len() < 0.001);
                assert!(
                    (vec(v.direction([0., 1., 0.])) - vec(h.direction([sign, 0., 0.]))).len()
                        < 0.001
                );
            }
        };
        check(&fitted);
        fitted
            .set_pose(
                1,
                Pose {
                    offset: [10, 15, 20],
                    rotation: [25, 0, 14],
                },
            )
            .unwrap();
        check(&fitted);
        let text = fitted.encode();
        assert!(text.starts_with("KSP22 "));
        assert_eq!(Craft::decode(&text).unwrap(), fitted);
        assert!(Craft::decode(&text.replace(",10000,0,0", ",0,0,0")).is_err());
        let split = fitted.split_ring(id).unwrap().0;
        assert_eq!(Craft::decode(&split.encode()).unwrap(), split);
        assert!(crate::flight::Flight::try_new(&fitted).is_ok());
    }

    #[test]
    fn moved_sibling_frees_its_old_seat_and_blocks_the_new_one() {
        let mut c = Craft::decode("KSP7 0 Ba").unwrap();
        let id = c.attach(Part::Tank, 0, 0, 0, 1).unwrap();
        c.set_pose(
            id,
            Pose {
                offset: [0, 220, 0],
                rotation: [0, 30, 0],
            },
        )
        .unwrap();
        c.attach(Part::Tank, 0, 0, 0, 1).unwrap();
        assert_eq!(Craft::decode(&c.encode()).unwrap(), c);
        let mut draft = Craft::decode("KSP7 0 Ba").unwrap();
        let id = draft.attach(Part::Tank, 0, 0, 0, 1).unwrap();
        draft
            .set_pose(
                id,
                Pose {
                    offset: [0, 0, -252],
                    rotation: [0, 0, 30],
                },
            )
            .unwrap();
        assert_eq!(
            draft.attach(Part::Booster, 0, 180, 0, 1),
            Err("Parts overlap")
        );
    }

    #[test]
    fn swept_panels_fit_inside_each_others_former_bounding_boxes() {
        let mut c =
            Craft::decode("KSP18 0 0 Fa 0,90,-120,1,0,0,wa[w:500:140:40:35:false]").unwrap();
        let (mut draft, index) = c.loose_part(Part::Wing).unwrap();
        draft.set_config(index, c.config(1).unwrap()).unwrap();
        let target = |offset| Placement::Surface {
            host: 0,
            degrees: 90,
            offset,
            copies: 1,
        };
        assert!(
            draft
                .placed(Source::Existing(index), target(-90), false)
                .is_err()
        );
        c = draft
            .placed(Source::Existing(index), target(50), false)
            .unwrap()
            .0;
        assert_eq!(Craft::decode(&c.encode()).unwrap(), c);
    }
}
