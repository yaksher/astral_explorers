//! Launch stands use the actual exterior geometry. Their indices are
//! outside the pickable hardware and they never enter a vehicle's inertia.
use super::{Instance, Mesh, Model, Vec3, Vertex, vector};
use astral_explorers::craft::LaunchStands;

#[derive(PartialEq)]
pub(super) struct Plan {
    up: Vec3,
    floor: Option<f64>,
    automatic: bool,
    feet: Vec<Vec3>,
}

impl Model {
    pub(crate) fn plan_stands(
        &mut self,
        stands: &LaunchStands,
        parts: &[Instance],
        up: Vec3,
        floor: Option<f64>,
    ) {
        self.planned_stands = stands.enabled().then(|| Plan {
            // A rotating site changes these values by roundoff only.
            // Display quantization keeps the retained mesh stable.
            up: Vec3::new(
                (up.x * 1e6).round(),
                (up.y * 1e6).round(),
                (up.z * 1e6).round(),
            )
            .normalized(),
            floor: floor.map(|h| (h * 10_000.).round() * 0.0001),
            automatic: stands.automatic(),
            feet: stands.manual_points(parts).collect(),
        });
    }
}

#[derive(Clone, Copy)]
struct Stand {
    pad: Vec3,
    out: Vec3,
}

fn skin<'a>(
    parts: &'a [Instance],
    mesh: &'a Mesh,
) -> impl Iterator<Item = (Vec3, Vec3, bool)> + Clone + 'a {
    mesh.indices.iter().filter_map(|&i| {
        let v = &mesh.vertices[i as usize];
        if v.part == 0x4000_0003 || v.part == 1 << 30 || v.logical == 0x3fff_ffff {
            return None;
        }
        let p = parts.get(v.slot as usize)?;
        if p.floating {
            return None;
        }
        let fixed = p.part.axial()
            && !p.part.motor()
            && !p.part.deployable_gear()
            && !p.part.bay()
            && !p.part.rail();
        Some((vector(v.pos), vector(v.normal), fixed))
    })
}

#[derive(Clone, Copy)]
pub(super) struct Bounds {
    up: Vec3,
    x: Vec3,
    along: Vec3,
    mid: Vec3,
    floor: f64,
    length: f64,
    has_fixed: bool,
}

impl Bounds {
    fn measure(up: Vec3, parts: &[Instance], mesh: &Mesh) -> Option<Self> {
        let horizontal = up.z.abs() > 0.5;
        let transverse = |d: Vec3| (d - up * up.dot(d)).normalized();
        let x = transverse(Vec3::X);
        let along = if horizontal {
            transverse(Vec3::Y)
        } else {
            transverse(Vec3::Z)
        };
        let mut floor = f64::INFINITY;
        let mut low = [f64::INFINITY; 2];
        let mut high = [f64::NEG_INFINITY; 2];
        let mut has_fixed = false;
        for (p, _, fixed) in skin(parts, mesh) {
            floor = floor.min(up.dot(p));
            has_fixed |= fixed;
            for (i, axis) in [x, along].into_iter().enumerate() {
                low[i] = low[i].min(p.dot(axis));
                high[i] = high[i].max(p.dot(axis));
            }
        }
        if !floor.is_finite() {
            return None;
        }
        let mid = x * (0.5 * (low[0] + high[0])) + along * (0.5 * (low[1] + high[1]));
        Some(Self {
            up,
            x,
            along,
            mid,
            floor: floor - LaunchStands::CLEARANCE,
            length: high[1] - low[1],
            has_fixed,
        })
    }

    fn manual(self, pad: Vec3) -> Stand {
        let delta = pad - self.mid;
        let away = (delta - self.up * self.up.dot(delta)).normalized();
        let out = if self.up.z.abs() > 0.5 || away == Vec3::ZERO {
            if delta.dot(self.x) < 0. {
                self.x * -1.
            } else {
                self.x
            }
        } else {
            away
        };
        Stand { pad, out }
    }
}

impl Plan {
    fn layout(&self, parts: &[Instance], mesh: &Mesh) -> Option<(Vec<Stand>, f64)> {
        let bounds = Bounds::measure(self.up, parts, mesh)?;
        let Bounds {
            up,
            x,
            along,
            mid,
            floor,
            length,
            has_fixed,
        } = bounds;
        let floor = self.floor.unwrap_or(floor);
        let horizontal = up.z.abs() > 0.5;
        let mut stands: Vec<_> = self.feet.iter().map(|&p| bounds.manual(p)).collect();

        // Four low perimeter contacts. Aircraft get a pair toward each
        // end of the fuselage, bypassing the thinner wing and gear skins.
        if self.automatic {
            for side in [-1., 1.] {
                for end in [-1., 1.] {
                    let out = if horizontal {
                        x * side
                    } else {
                        (x * side + along * end).normalized()
                    };
                    let target = length * end * 0.29;
                    let mut best = None;
                    let mut score = f64::NEG_INFINITY;
                    for (p, n, fixed) in skin(parts, mesh) {
                        if has_fixed && !fixed {
                            continue;
                        }
                        let d = p - mid;
                        let raised = up.dot(p) - floor;
                        let merit = if horizontal {
                            0.72 * d.dot(out) - raised - 1.2 * (d.dot(along) - target).abs()
                        } else {
                            d.dot(out) - 0.42 * raised
                        } + 0.08 * n.dot(out);
                        if merit > score {
                            best = Some(p);
                            score = merit;
                        }
                    }
                    if let Some(pad) = best
                        && !stands.iter().any(|s| (s.pad - pad).len() < 0.065)
                    {
                        stands.push(Stand { pad, out });
                    }
                }
            }
        }
        Some((stands, floor))
    }

    pub(super) fn append(&self, mesh: &mut Mesh, parts: &[Instance]) {
        if let Some((stands, floor)) = self.layout(parts, mesh) {
            for stand in stands {
                stand.append(mesh, self.up, floor);
            }
        }
    }
}

impl Model {
    /// Project the proposed support in the same frame as the finished
    /// mesh, without adding triangles to the cached pickable hull.
    pub(crate) fn stand_guide(&self, pad: Vec3, horizontal: bool) -> Option<[Vec3; 5]> {
        let up = if horizontal { Vec3::Z } else { Vec3::Y };
        let bounds = self
            .stand_bounds
            .get_or_init(|| Bounds::measure(up, &self.instances, &self.mesh))
            .as_ref()?;
        let stand = bounds.manual(pad);
        let (head, foot, width) = stand.geometry(up, bounds.floor);
        let rim = stand.out.cross(up) * (2.2 * width);
        Some([pad, head, foot, foot - rim, foot + rim])
    }
}

impl Stand {
    fn geometry(self, up: Vec3, floor: f64) -> (Vec3, Vec3, f64) {
        let rise = (self.pad.dot(up) - floor).max(0.12);
        let w = (rise * 0.068).clamp(0.057, 0.28);
        let head = self.pad + self.out * (3.6 * w);
        (head, head - up * rise, w)
    }

    fn append(self, mesh: &mut Mesh, up: Vec3, floor: f64) {
        const STEEL: u32 = 0x505e6cff;
        const FOOT: u32 = 0x29343eff;
        const WHITE: u32 = 0xd5dbdcff;
        const SAFETY: u32 = 0xffac27ff;
        let (head, foot, w) = self.geometry(up, floor);
        let rise = (head - foot).len();
        let side = self.out.cross(up);
        let mut beam = |a: Vec3, b: Vec3, width: f64, paint: u32| {
            let axis = (b - a).normalized();
            let x = side;
            let z = axis.cross(x);
            let r = width * 0.5;
            for n in [x, z, x * -1., z * -1., axis, axis * -1.] {
                let tips = n.dot(axis).abs() > 0.5;
                let (center, u, v) = if tips {
                    (if n.dot(axis) > 0. { b } else { a }, x * r, n.cross(x) * r)
                } else {
                    (
                        (a + b) * 0.5 + n * r,
                        axis * (0.5 * (b - a).len()),
                        n.cross(axis) * r,
                    )
                };
                let first = mesh.vertices.len() as u32;
                for p in [
                    center - u - v,
                    center + u - v,
                    center + u + v,
                    center - u + v,
                ] {
                    let xyz = |p: Vec3| [p.x as f32, p.y as f32, p.z as f32];
                    mesh.vertices.push(Vertex {
                        pos: xyz(p),
                        normal: xyz(n),
                        color: paint,
                        part: 0x4000_0003,
                        logical: 0x3fff_ffff,
                        slot: 0,
                    });
                }
                mesh.indices.extend([0, 1, 2, 0, 2, 3].map(|i| first + i));
            }
        };
        beam(foot, foot + up * (0.42 * w), 4.4 * w, FOOT);
        beam(
            foot + up * (0.42 * w),
            foot + up * (0.63 * w),
            3.9 * w,
            SAFETY,
        );
        beam(foot, head, 1.45 * w, STEEL);
        for s in [-1., 1.] {
            let offset = side * (0.74 * w * s);
            beam(foot + offset, head + offset, 0.24 * w, WHITE);
        }
        let sections = ((rise / (5. * w)).round() as usize).clamp(1, 12);
        for j in 0..sections {
            let p = foot + up * (rise * (j as f64 + 0.55) / sections as f64);
            beam(p, p + up * (0.28 * w), 1.84 * w, SAFETY);
        }
        let collar = self.pad + self.out * (0.72 * w);
        beam(
            head - up * (rise * 0.56).min(3.6 * w),
            collar,
            0.48 * w,
            WHITE,
        );
        beam(head, self.pad, 1.04 * w, SAFETY);
        beam(
            head - up * (0.81 * w),
            head + up * (0.81 * w),
            2.04 * w,
            FOOT,
        );
        beam(collar, self.pad - self.out * (0.08 * w), 1.68 * w, STEEL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::{craft::Craft, flight::Flight};

    #[test]
    fn launch_stand_mesh_fits_four_low_contacts_and_disappears_at_launch() {
        for horizontal in [false, true] {
            let mut craft = if horizontal {
                Craft::decode(include_str!("../examples/survey-plane.craft")).unwrap()
            } else {
                Craft::default()
            };
            craft.toggle_auto_stands();
            let mut flight = if horizontal {
                Flight::runway(&craft)
            } else {
                Flight::try_new(&craft)
            }
            .unwrap();
            let (stands, up, floor) = flight.launch_stands().unwrap();
            let parts = &flight.display_group().instances;
            let mut model = Box::<Model>::default();
            model.plan_stands(stands, parts, up, Some(floor));
            let plan = model.planned_stands.as_ref().unwrap();
            let mut mesh = Mesh::default();
            crate::vehicle::build(&mut mesh, parts, false, &[], &[], None);
            let (supports, _) = plan.layout(parts, &mesh).unwrap();
            assert_eq!(supports.len(), 4);
            for support in supports {
                let (_, base, _) = support.geometry(up, floor);
                assert!((base.dot(up) - floor).abs() < 1e-5);
            }
            let before = mesh.vertices.len();
            plan.append(&mut mesh, parts);
            assert!(mesh.vertices.len() > before + 100);
            flight.launch();
            assert!(flight.launch_stands().is_none());
        }
    }
}
