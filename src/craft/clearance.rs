//! Clearance in the assembled frame. Sweep transformed bounds, then look
//! for a separating plane between the two actual solids. Nothing is baked
//! into the flight loop. Every socket, pose and shape edit uses this path.
use super::{Craft, Instance, WingControl};
use crate::flight::Vec3;
pub(super) mod rotor;

// Allow a small recess for seams and brackets. Limit it by the
// thinner body so a thin panel still has a solid interior.
const GAP: f64 = 0.002;
const RECESS: f64 = 0.02;
const AXES: [Vec3; 3] = [Vec3::X, Vec3::Y, Vec3::Z];

fn vec([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x.into(), y.into(), z.into())
}

// Support in any direction of a solid of revolution, a mounted equipment
// box, or a wing. Root and tip suffice along each straight spanwise rail.
enum Shape {
    Round(Vec<[f64; 2]>, [f64; 2]),
    Box(Vec3),
    Tyre {
        radius: f64,
        half_width: f64,
        travel: f64,
    },
    Panel(Vec<Vec3>),
    Assembly(Vec<Solid>),
}

pub(super) struct Solid {
    center: Vec3,
    axes: [Vec3; 3],
    shape: Shape,
    recess: f64,
}

impl Solid {
    fn new(v: Instance) -> Self {
        let t = v.transform();
        let center = vec(t.center());
        let axes = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]].map(|a| vec(t.direction(a)));
        let h = f64::from(v.height()) * 0.5;
        let r = f64::from(v.width()) * 0.5;
        let shape = if v.part.bay() {
            Shape::Assembly(
                v.bay_plates()
                    .map(|plate| {
                        let [x, y, z] = plate.center;
                        let (s, c) = plate.angle.sin_cos();
                        Solid {
                            center: center + vec(t.direction([x, y, z])),
                            axes: [
                                vec(t.direction([c, 0., -s])),
                                axes[1],
                                vec(t.direction([s, 0., c])),
                            ],
                            shape: Shape::Box(vec(plate.size) * 0.5),
                            recess: (f64::from(plate.size[2]) * 0.12).clamp(GAP, RECESS),
                        }
                    })
                    .collect(),
            )
        } else if let Some(w) = v.wing {
            let mut points = Vec::new();
            for (chord, shift, z) in [
                (w.root(), 0., -0.5 * w.span()),
                (w.tip(), w.sweep_offset(), 0.5 * w.span()),
            ] {
                let mut station = |x: f64, heights: [f64; 2]| {
                    for a in heights {
                        points.push(Vec3::new(a, (0.5 - x) * chord - shift, z));
                    }
                };
                if let Some(foil) = w.airfoil {
                    let at = foil.interpolator();
                    for i in 0..=24 {
                        let x = 0.5 * (1. - (std::f64::consts::PI * i as f64 / 24.).cos());
                        station(x, at(x).map(|y| y * chord));
                    }
                } else {
                    for (x, f) in [(0., 0.22), (0.12, 1.), (0.8, 1.), (1., 0.12)] {
                        station(x, [r * f, -r * f]);
                    }
                }
            }
            Shape::Panel(points)
        } else if v.part.wall_box() {
            Shape::Box(Vec3::new(r, h, 0.5 * f64::from(v.wall_depth())))
        } else {
            let hw = v.hardware();
            let mut scratch = [[0.; 2]; 9];
            let adapter;
            let booster;
            let contour = if v.part.adapter() {
                adapter = hw.adapter_shell();
                &adapter[..]
            } else if v.part.booster() && (v.capped || v.tank.is_some() || !v.exposed) {
                booster = hw.booster_shell();
                &booster[..]
            } else {
                hw.contour(&mut scratch)
            };
            let rings = if v.sleeved() || v.part.jet() {
                vec![[h, r], [-h, r]]
            } else if v.exposed && v.part.motor() && !hw.airbreathing && hw.ion_kw == 0. {
                let bells = hw.nozzles();
                let exit = f64::from(bells.offset)
                    + v.engine
                        .map_or(f64::from(bells.diameter) * 0.5, |e| e.exit_radius(v.part));
                vec![[h, r], [h - f64::from(bells.shoulder), r], [-h, exit]]
            } else if contour.is_empty() {
                vec![
                    [h, 0.5 * f64::from(hw.top_width)],
                    [-h, 0.5 * f64::from(hw.bottom_width)],
                ]
            } else {
                contour
                    .iter()
                    .map(|&[y, r]| [h - f64::from(y), f64::from(r)])
                    .collect()
            };
            Shape::Round(
                rings,
                v.skew().map(|d| -f64::from(d) / f64::from(v.height())),
            )
        };
        Self {
            center,
            axes,
            shape,
            recess: (0.08 * f64::from(v.width().min(v.height()).min(v.wall_depth())))
                .clamp(GAP, RECESS),
        }
    }

    fn support(&self, direction: Vec3) -> Vec3 {
        let [x, y, z] = self.axes.map(|a| a.dot(direction));
        let local = match &self.shape {
            Shape::Assembly(members) => {
                return members
                    .iter()
                    .map(|m| m.support(direction))
                    .max_by(|a, b| a.dot(direction).total_cmp(&b.dot(direction)))
                    .unwrap();
            }
            Shape::Box(half) => {
                Vec3::new(half.x.copysign(x), half.y.copysign(y), half.z.copysign(z))
            }
            Shape::Tyre {
                radius,
                half_width,
                travel,
            } => {
                let radial = y.hypot(z);
                let k = if radial > 0. { radius / radial } else { 0. };
                Vec3::new(half_width.copysign(x), y * k, z * k + travel.copysign(z))
            }
            Shape::Panel(points) => {
                let d = Vec3::new(x, y, z);
                *points
                    .iter()
                    .max_by(|a, b| a.dot(d).total_cmp(&b.dot(d)))
                    .unwrap()
            }
            Shape::Round(rings, [sx, sz]) => {
                // Project the search direction onto the inclined line of
                // disk centers. Each disk keeps its original normal.
                let y = y + x * sx + z * sz;
                let radial = x.hypot(z);
                let score = |[p, r]: [f64; 2]| y * p + radial * r;
                let &[p, r] = rings
                    .iter()
                    .max_by(|a, b| score(**a).total_cmp(&score(**b)))
                    .unwrap();
                let k = if radial > 0. { r / radial } else { 0. };
                Vec3::new(k * x + p * sx, p, k * z + p * sz)
            }
        };
        self.center + self.axes[0] * local.x + self.axes[1] * local.y + self.axes[2] * local.z
    }

    pub(super) fn bounds(&self) -> [[f64; 2]; 3] {
        AXES.map(|axis| {
            [
                self.support(axis * -1.).dot(axis),
                self.support(axis).dot(axis),
            ]
        })
    }

    pub(super) fn fixed(v: Instance) -> Self {
        let mut solid = Self::new(v);
        if v.part.bay()
            && let Shape::Assembly(members) = &mut solid.shape
        {
            let mut plates = v.bay_plates();
            members.retain(|_| !plates.next().unwrap().door);
        }
        solid
    }

    fn overlaps(&self, other: &Self) -> bool {
        self.intersects(other, false)
    }

    // The bead bridges a few millimetres. Expand the support in every
    // search direction for contact, including tangency at a curved wall.
    // Straight-wall mounts include a 10 mm stand-off in their shoe.
    // Include a millimetre for the quantized surface point.
    pub(super) const BEAD: f64 = 0.011;

    pub(super) fn contact(&self, other: &Self) -> Option<(Vec3, Vec3)> {
        if let Shape::Assembly(members) = &self.shape {
            return members.iter().find_map(|m| m.contact(other));
        }
        if let Shape::Assembly(members) = &other.shape {
            return members.iter().find_map(|m| self.contact(m));
        }
        if !self.intersects(other, true) {
            return None;
        }
        let a = self.bounds();
        let b = other.bounds();
        let delta = other.center - self.center;
        let mid = [0, 1, 2].map(|i| (a[i][0].max(b[i][0]) + a[i][1].min(b[i][1])) * 0.5);
        let mut normal = if delta.len() > 1e-6 {
            delta.normalized()
        } else {
            Vec3::Y
        };
        let mut depth = (self.support(normal) - other.support(normal * -1.)).dot(normal);
        for axis in self.axes.into_iter().chain(other.axes) {
            let axis = if axis.dot(delta) < 0. {
                axis * -1.
            } else {
                axis
            };
            let distance = (self.support(axis) - other.support(axis * -1.)).dot(axis);
            if distance < depth {
                depth = distance;
                normal = axis;
            }
        }
        Some((Vec3::new(mid[0], mid[1], mid[2]), normal))
    }

    fn intersects(&self, other: &Self, contact: bool) -> bool {
        if let Shape::Assembly(members) = &self.shape {
            return members.iter().any(|m| m.intersects(other, contact));
        }
        if let Shape::Assembly(members) = &other.shape {
            return members.iter().any(|m| self.intersects(m, contact));
        }
        let tolerance = if contact {
            0.
        } else {
            self.recess.min(other.recess)
        };
        // GJK intersection with a seating tolerance. The newest
        // support A is always on a face nearest the origin. Reduce each
        // simplex to that face, then search along its outward normal.
        let support = |d: Vec3| {
            let point = self.support(d) - other.support(d * -1.);
            if contact {
                point + d * Self::BEAD
            } else {
                point
            }
        };
        let mut b = support(Vec3::X);
        let mut c = Vec3::ZERO;
        let mut e = Vec3::ZERO;
        let mut n = 1;
        let mut d = b * -1.;
        for _ in 0..40 {
            if d.len() < 1e-12 {
                return true;
            }
            d = d.normalized();
            let a = support(d);
            if a.dot(d) < tolerance {
                return false;
            }
            let ao = a * -1.;
            let ab = b - a;
            if n == 1 {
                d = ab.cross(ao).cross(ab);
                c = b;
                b = a;
                n = 2;
                continue;
            }
            let ac = c - a;
            let abc = ab.cross(ac);
            if n == 2 {
                if ab.cross(abc).dot(ao) > 0. {
                    d = ab.cross(ao).cross(ab);
                    c = b;
                } else if abc.cross(ac).dot(ao) > 0. {
                    d = ac.cross(ao).cross(ac);
                } else {
                    if abc.dot(ao) < 0. {
                        std::mem::swap(&mut b, &mut c);
                        d = abc * -1.;
                    } else {
                        d = abc;
                    }
                    e = c;
                    c = b;
                    n = 3;
                }
                b = a;
                continue;
            }

            let mut outside = false;
            for (u, v, w) in [(b, c, e), (c, e, b), (e, b, c)] {
                let mut face = (u - a).cross(v - a);
                if face.dot(w - a) > 0. {
                    face = face * -1.;
                }
                if face.dot(ao) > 0. {
                    d = face;
                    b = a;
                    c = u;
                    e = v;
                    outside = true;
                    break;
                }
            }
            if !outside {
                return true;
            }
        }
        // A nearly tangent, indeterminate fit should not block a build.
        false
    }
}

pub(super) fn inside_barrel(bay: Instance, v: Instance) -> bool {
    let center = vec(bay.center());
    let [x, y, z] = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]].map(|axis| vec(bay.direction(axis)));
    let r = f64::from(bay.width()) * 0.49;
    let h = f64::from(bay.height()) * 0.5;
    let relative = vec(v.center()) - center;
    if relative.dot(y).abs() > h || relative.cross(y).len() > r {
        return false;
    }
    let solid = Solid::new(v);
    let reach = |axis| (solid.support(axis) - center).dot(axis);
    reach(y) <= h + GAP
        && reach(y * -1.) <= h + GAP
        && (0..24).all(|i| {
            let (s, c) = (std::f64::consts::TAU * i as f64 / 24.).sin_cos();
            reach(x * s + z * c) <= r
        })
}

pub(super) fn bounds(v: Instance) -> [[f64; 2]; 3] {
    Solid::new(v).bounds()
}

impl Craft {
    pub(super) fn clearance(&self, layout: &[Instance]) -> Result<(), &'static str> {
        self.check_fit(layout, None)
    }

    pub(super) fn check_fit(
        &self,
        layout: &[Instance],
        held: Option<&super::Slots>,
    ) -> Result<(), &'static str> {
        rotor::check(layout)?;
        if self.rings.is_empty() {
            return Ok(());
        }
        let sections = self.sections(layout.len());
        let mut seated = vec![None; layout.len()];
        let mut first = self.stack.len();
        for ring in &self.rings {
            for copy in 0..ring.copies {
                let host = self.host_slot(ring, copy);
                // Deliberate seating on the supporting skin is legal. Keep
                // checking every other copy, child and neighbouring column.
                if ring.rail.is_some() {
                    seated[first] = Some(host);
                }
                if !ring.stack.is_empty() {
                    let root = first + usize::from(ring.rail.is_some()) + ring.anchor;
                    seated[root] = Some(if ring.rail.is_some() { first } else { host });
                }
                first += ring.len();
            }
        }
        let root_joint = |panel: usize, neighbour: usize| {
            let Some(host) = seated[panel] else {
                return false;
            };
            let mount = layout[host];
            let other = layout[neighbour];
            let v = layout[panel];
            // A thin fixed wall pack can extend across a tapered shell's
            // end seam. Allow the back plate to recess
            // into the adjoining collar, but never bury the outer skin.
            if mount.column == other.column
                && v.part.radial_module()
                && v.wing.is_none()
                && mount.hardware().tapered()
                && v.wall_depth() <= 0.25
            {
                let axis = vec(other.direction([0., 1., 0.]));
                let skin = vec(v.center()) + vec(v.direction([0., 0., v.wall_depth() * 0.5]))
                    - vec(other.center());
                let end = vec(v.direction([0., v.height() * 0.5, 0.]));
                if [skin + end, skin - end]
                    .iter()
                    .all(|p| p.cross(axis).len() >= 0.5 * f64::from(other.width()) - GAP)
                {
                    return true;
                }
            }
            if mount.part != super::Part::SparFuselage
                || other.part != super::Part::SparFuselage
                || mount.column != other.column
                || !matches!(
                    v.wing.map(|w| w.control),
                    Some(WingControl::Fixed | WingControl::Aileron)
                )
            {
                return false;
            }
            let span = v.wall_depth();
            let seat =
                vec(v.center()) - vec(v.direction([0., 0., 0.5 * span])) - vec(other.center());
            let root = seat.cross(vec(other.direction([0., 1., 0.]))).len();
            0.5 * f64::from(other.width()) - root <= f64::from((0.08 * span).min(0.25))
        };
        let solids: Vec<_> = layout.iter().copied().map(Solid::new).collect();
        let mut spans: Vec<_> = solids
            .iter()
            .enumerate()
            .map(|(i, s)| (i, s.bounds()))
            .collect();
        spans.sort_unstable_by(|a, b| a.1[1][0].total_cmp(&b.1[1][0]));
        for (k, &(i, a)) in spans.iter().enumerate() {
            for &(j, b) in &spans[k + 1..] {
                if b[1][0] >= a[1][1] - GAP {
                    break;
                }
                // The transform tool explicitly permits deliberate clipping.
                // Restore such designs and compare a new group against their
                // *moved* solids without vetoing an unrelated existing joint.
                let (a_held, b_held) = held.map_or((false, false), |set| {
                    (set.contains(layout[i].index), set.contains(layout[j].index))
                });
                if a_held == b_held
                    && layout[i].index != layout[j].index
                    && (layout[i].pose != super::Pose::default()
                        || layout[j].pose != super::Pose::default())
                {
                    continue;
                }
                let tolerance = solids[i].recess.min(solids[j].recess);
                if (sections[i] == sections[j] && super::fusion::compatible(layout[i], layout[j]))
                    || layout[i].column == layout[j].column
                    || seated[i] == Some(j)
                    || seated[j] == Some(i)
                    || [0, 1, 2]
                        .into_iter()
                        .any(|x| a[x][0] >= b[x][1] - tolerance || b[x][0] >= a[x][1] - tolerance)
                {
                    continue;
                }
                if !root_joint(i, j) && !root_joint(j, i) && solids[i].overlaps(&solids[j]) {
                    return Err("Parts overlap");
                }
            }
        }
        Ok(())
    }
}
