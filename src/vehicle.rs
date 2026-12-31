//! Retained, local-space vehicle mesh. All dimensions are in metres.
use astral_explorers::craft::{EngineDesign, Fairing, Instance, Part, Profile, Spec, WingControl};
use astral_explorers::flight::gear::{HINGE_DEPTH, Linkage};
use astral_explorers::flight::{Gear, PartCrush, PartPose, ShellSection, Vec3};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};
#[path = "air_duct_mesh.rs"]
mod air_duct;
#[path = "aircraft_mesh.rs"]
mod aircraft_mesh;
#[path = "airfoil_mesh.rs"]
mod airfoil_mesh;
#[path = "assembly_mesh.rs"]
mod assembly_mesh;
#[path = "bay_mesh.rs"]
mod bay_mesh;
#[path = "eagle_mesh.rs"]
mod eagle_mesh;
#[path = "engine_mesh.rs"]
mod engine_mesh;
#[path = "fairing_mesh.rs"]
mod fairing_mesh;
pub(crate) use assembly_mesh::AssemblyCache;
pub use fairing_mesh::fairing_panel;
#[path = "folded_art.rs"]
mod folded_art;
#[path = "hatch_mesh.rs"]
mod hatch_mesh;
pub(crate) use hatch_mesh::append_hatches;
#[path = "imported_mesh.rs"]
mod imported;
pub(crate) use imported::{open_regular, render_thumbnail, render_visual_thumbnail, visual_mesh};
#[path = "propeller_mesh.rs"]
mod propeller;
pub(crate) use propeller::{blade_origin, has_rotor};
#[path = "rock_mesh.rs"]
mod rock_mesh;
#[path = "rover_mesh.rs"]
pub mod rover;
#[path = "spaceport_mesh.rs"]
pub(crate) mod spaceport;
#[path = "undercarriage_mesh.rs"]
mod undercarriage;
#[path = "workshop_mesh.rs"]
mod workshop_mesh;
#[path = "wren_mesh.rs"]
mod wren;
#[path = "yaktoron.rs"]
pub mod yaktoron;

#[derive(Default)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub imports: imported::Assets,
    pub gimbals: Vec<Bell>,
}

pub use astral_explorers::render::HullVertex as Vertex;

const HULL: u32 = 0xebece6ff;
// On moving leg vertices 8..15 give the distance back to the pivot.
const STRUT: u32 = 1 << 22;
const SOLE: u32 = 1 << 23;
const ENGINE_FIN: u32 = 1 << 27;
// Bits 0..20 select a secondary pose for a leg, rotor, aileron or bell.
pub const GIMBAL: u32 = 1 << 21;
pub(crate) const BLADE: u32 = 1 << 29;
pub const MOVING_FITTINGS: u32 = STRUT | ENGINE_FIN | GIMBAL;
const PANEL: u32 = 0xcbd1d2ff;
const STEEL: u32 = 0x98a7b6ff;
const IRON: u32 = 0x49576aff;
const INK: u32 = 0x1b2636ff;
const BLACK: u32 = 0x0c141fff;
const GOLD: u32 = 0xffa322ff;
const COPPER: u32 = 0xcf6026ff;

type V = [f32; 3];
fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn scale(a: V, k: f32) -> V {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn cross([x, y, z]: V, [a, b, c]: V) -> V {
    [y * c - z * b, z * a - x * c, x * b - y * a]
}
fn unit(a: V) -> V {
    scale(a, (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt().recip())
}

// Axial dimensions run from the tip towards the tail. Mesh positions are Y-up.
fn at(a: f32, d: f32, r: f32) -> V {
    let (s, c) = a.sin_cos();
    [s * r, -d, c * r]
}

/// Each bell in a cluster turns about its own socket. The casing and
/// bearing stay on the physical part's pose even when the frame flexes.
pub struct Bell {
    fixed: bool,
    pub slot: usize,
    pub axis: Vec3,
    pub pivot: Vec3,
}

impl Bell {
    pub(crate) fn aimed(&self, mount: PartPose, thrust: Vec3) -> PartPose {
        if self.fixed {
            return mount;
        }
        let neutral = mount.direction(self.axis);
        let turn = neutral.cross(thrust);
        let angle = turn.len().atan2(neutral.dot(thrust));
        mount.rotated_about(mount.point(self.pivot), turn.normalized(), angle)
    }
}

/// Supply identical pivots and exit planes to the retained hardware and
/// the camera-relative exhaust, including a crushed or steered cluster.
pub(crate) fn each_bell(
    slot: usize,
    part: Instance,
    fold: PartCrush,
    mut visit: impl FnMut(Bell, Vec3, f32),
) {
    let spec = part.hardware();
    let transform = part.transform();
    let vector = |[x, y, z]: V| Vec3::new(x.into(), y.into(), z.into());
    let axis = vector(transform.direction([0., 1., 0.])).normalized();
    let rim = fold.axial - spec.height;
    let mut add = |x, z, shoulder, radius| {
        visit(
            Bell {
                fixed: spec.nozzles().fixed_center && x == 0. && z == 0.,
                slot,
                axis,
                pivot: vector(transform.point([x, shoulder, z])),
            },
            vector(transform.point([x, rim, z])),
            radius,
        );
    };
    if !spec.model.is_empty() || spec.airbreathing {
        let radius = if spec.airbreathing {
            air_duct::exit_radius(&spec)
        } else {
            spec.width * 0.30
        };
        add(0., 0., rim, radius);
    } else {
        match spec.profile {
            Profile::Engine { .. } => {
                for [x, z] in part.bell_centers() {
                    add(x, z, -spec.nozzles().shoulder, part.bell_radius());
                }
            }
            Profile::Jet => add(0., 0., -spec.jet_shoulder(), spec.width * 0.315),
            Profile::Booster => {
                let shell = spec.booster_shell();
                add(
                    fold.inset[0],
                    fold.inset[1],
                    -shell[7][0],
                    shell[8][1] - fold.radial(),
                );
            }
            _ => {}
        }
    }
}

impl Mesh {
    fn bell_tag(&mut self, slot: usize, part: Instance, fold: PartCrush, count: usize) -> u32 {
        let first = self.gimbals.len();
        each_bell(slot, part, fold, |bell, _, _| self.gimbals.push(bell));
        if first == self.gimbals.len() {
            0
        } else {
            GIMBAL | (count + first) as u32
        }
    }
}

// Both halves of a joint sample the same wrinkle at their common plane.
// Carry it a short way into either shell, including its bands, clamps and
// pipework. The deformation dies off before the next socket. A cut and a
// custom offset must never sprout a connection to an unrelated neighbour.
#[derive(Clone, Copy)]
struct Collar {
    inv_radius: f32,
    phase: (f32, f32),
    strength: f32,
}

impl Collar {
    fn pair(instances: &[Instance], folds: &[PartCrush], slot: usize) -> [Option<Self>; 2] {
        [slot, slot + 1].map(|lower| Self::joint(instances, folds, lower))
    }

    fn fit(ends: [Option<Self>; 2], vertices: &mut [Vertex], base: f32) {
        let reach = (0.40 * base).min(0.46);
        for (end, d) in ends.into_iter().zip([0., base]) {
            if let Some(seam) = end {
                for vertex in &mut *vertices {
                    seam.press(vertex, -vertex.pos[1] - d, reach);
                }
            }
        }
    }

    fn joint(instances: &[Instance], folds: &[PartCrush], lower: usize) -> Option<Self> {
        if lower == 0 || lower >= instances.len() || lower >= folds.len() {
            return None;
        }
        let (a, b) = (instances[lower - 1], instances[lower]);
        let (p, q) = (folds[lower - 1], folds[lower]);
        if a.column != b.column
            || p.section != ShellSection::Whole
            || q.section != ShellSection::Whole
        {
            return None;
        }
        let (s, t) = (a.hardware(), b.hardware());
        let amount = |fold: PartCrush, profile: Profile| {
            if matches!(profile, Profile::Tank { .. }) {
                fold.axial
            } else {
                0.
            }
        };
        let crush = amount(p, s.profile).max(amount(q, t.profile));
        if crush == 0. || !s.model.is_empty() || !t.model.is_empty() || a.floating || b.floating {
            return None;
        }
        let (above, below) = (a.transform(), b.transform());
        let close = |v: V| v.iter().all(|x| x.abs() < 1e-4);
        if !close(sub(above.point([0., -s.height, 0.]), below.point([0.; 3])))
            || !close(sub(
                above.direction([1., 0., 0.]),
                below.direction([1., 0., 0.]),
            ))
            || !close(sub(
                above.direction([0., 1., 0.]),
                below.direction([0., 1., 0.]),
            ))
        {
            return None;
        }
        let radius = s.bottom_width.min(t.top_width) * 0.5;
        Some(Self {
            inv_radius: radius.recip(),
            phase: (2.399963 * b.index as f32).sin_cos(),
            strength: (crush / radius).min(1.),
        })
    }

    fn press(self, v: &mut Vertex, distance: f32, reach: f32) {
        if distance.abs() >= reach || v.part & (SOLE | STRUT) != 0 {
            return;
        }
        let [x, _, z] = v.pos;
        let u = x * self.inv_radius;
        let w = z * self.inv_radius;
        let r2 = u * u + w * w;
        if r2 > 1.44 {
            return;
        }
        let (s, c) = self.phase;
        // Low angular harmonics keep the same profile regardless of radial
        // tessellation. Fade the displacement smoothly along the surface.
        let lobe = c * (u * u - w * w) + s * (2. * u * w);
        let fold = (u * (3. * w * w - u * u) * s + w * (w * w - 3. * u * u) * c).abs();
        let t = (distance / reach).abs();
        let radial = ((1.44 - r2) / 0.29).min(1.);
        let k = self.strength * radial * (1. - t * t * (3. - 2. * t));
        let crease = (0.32 + 0.39 * lobe + 0.5 * fold).clamp(0., 1.);
        let pinch = 1. - 0.125 * crease * k;
        v.pos[0] *= pinch;
        v.pos[2] *= pinch;
        v.pos[1] += k * (0.045 * lobe + 0.06 * (c * u - s * w));
        // The color word on a textured vertex is a pair of packed UVs.
        if v.part & imported::TEXTURED == 0 {
            v.color = crate::draw::mix(v.color, 0x342c29ff, k * (0.12 + 0.56 * crease));
        }
    }
}

// The painted shell and the fitted exterior share shoulder, buckle and
// foot stations, even on a short or resized tank.
struct TankBands {
    k: f32,
    shoulder: f32,
    foot: f32,
    plain: f32,
    mark: f32,
    size: f32,
}

impl TankBands {
    fn new(banded: bool, r: f32, h: f32, crush: f32) -> Self {
        // Compress end fittings on short tanks so the two collars never cross.
        let (height, collar, base, mark, size) = if banded {
            (5.8, 1.15, 1.16, 2.45, 1.18)
        } else {
            (3.45, 0.56, 0.61, 1.31, 0.62)
        };
        let k = (h / height).min(1.);
        let crushed = (crush / r).min(1.);
        let shoulder = k * (collar - (collar - 0.35) * crushed);
        let foot = h - k * (base - (base - 0.405) * crushed);
        let plain =
            foot - (crush * 1.8).min((foot - shoulder - 0.095 * k) * (0.78 + 0.12 * crushed));
        Self {
            k,
            shoulder,
            foot,
            plain,
            mark,
            size,
        }
    }
}

struct Dent {
    top: f32,
    bottom: f32,
    r: f32,
    inward: [f32; 2],
    depth: f32,
}

impl Dent {
    fn severity(&self) -> f32 {
        (self.depth * 4. / self.r).min(1.)
    }

    fn point(&self, angle: f32, j: u32) -> (V, f32) {
        let Self {
            top,
            bottom,
            r,
            inward,
            depth,
        } = *self;
        let severity = self.severity();
        let layers = Buckle::LAYERS as u32;
        let (x, z) = angle.sin_cos();
        let facing = (0.55 - 0.6 * (x * inward[0] + z * inward[1])).clamp(0., 1.);
        let t = j as f32 / layers as f32;
        let mut d = top + (bottom - top) * t;
        let mut radius = r;
        if j != 0 && j != layers {
            let (k, l) = (angle * 5. + j as f32 * 1.73).sin_cos();
            let pinch = if j % 2 == 1 {
                0.72 + 0.28 * k
            } else {
                0.12 * (1. + l)
            };
            let ripple = (9. * angle + 3.3 * j as f32).sin();
            radius -= depth * pinch * (1.13 + 0.21 * ripple) * facing * facing;
            d += (bottom - top) * (0.052 * l + 0.014 * ripple) * facing * severity;
        }
        ([x * radius, -d, z * radius], facing)
    }
}

// A folded shell and its service lines share these stations. Only the
// inside of the collision envelope wrinkles. Keep both collars circular.
struct Buckle {
    start: (f32, f32),
    end: (f32, f32),
    depth: f32,
    phase: f32,
}

impl Buckle {
    const LAYERS: usize = 6;

    fn new(start: (f32, f32), end: (f32, f32), crush: f32, phase: f32) -> Self {
        Self {
            start,
            end,
            depth: (crush / end.1 * 0.72).min(0.31),
            phase,
        }
    }

    fn column(&self, a: f32) -> [V; 7] {
        let (top, r) = self.start;
        let (bottom, s) = self.end;
        let mut out = [[0.; 3]; 7];
        out[0] = at(a, top, r);
        out[Self::LAYERS] = at(a, bottom, s);
        let pitch = (bottom - top) / Self::LAYERS as f32;
        // Alternate the direction of collapse. Lateral dents on each
        // ridge interrupt the deep, oblique valleys between ridges.
        let (x, z) = a.sin_cos();
        let phase = self.phase;
        let (bias, bend) = (a + phase).sin_cos();
        for (j, point) in out.iter_mut().enumerate().take(Self::LAYERS).skip(1) {
            let n = j as f32;
            let t = n / Self::LAYERS as f32;
            let (wave, lobe) = (3. * a + phase + n * 0.73 + 0.75 * bias).sin_cos();
            let (crease, flank) = (7. * a - phase - n * 1.79).sin_cos();
            let slide = 0.29 * wave + 0.13 * crease + 2.05 * bend * t * (1. - t);
            let d = top + pitch * (n + slide);
            let valley = if j % 2 == 1 { 0.69 } else { 0.05 };
            let pinch = (valley + 0.25 * lobe + 0.16 * flank + 0.13 * bias).clamp(0., 1.);
            let envelope = r + (s - r) * ((d - top) / (bottom - top));
            let radius = envelope * (1. - self.depth * pinch);
            *point = [x * radius, -d, z * radius];
        }
        out
    }
}

/// Height of the surviving cone relative to its uncompressed profile.
/// Shared by the pod mesh, transparent pane and crew seat.
pub(crate) fn cabin_scale(fold: PartCrush, stroke: f32) -> f32 {
    if fold.pod_floor == 0 {
        return 1.;
    }
    let shoulder = Spec::POD_SHELL[14][0];
    (shoulder - fold.axial) / (shoulder - fold.nose_depth(stroke))
}

// Transform ribs, badges and pipes with the shell. Transform normals
// with the inverse transpose of the local radius gradient.
pub(crate) fn taper_tank(
    vertices: &mut [Vertex],
    dims: &astral_explorers::craft::Hardware,
    fold: PartCrush,
) {
    let radius = dims.width * 0.5 - fold.radial();
    let height = dims.height - fold.axial;
    let initial = (dims.top_width * 0.5 - fold.radial()) / radius;
    let slope = (dims.bottom_width - dims.top_width) * 0.5 / (radius * height);
    let [ox, oz] = fold.inset;
    for v in vertices {
        let [x, y, z] = v.pos;
        let k = (initial - slope * y).max(0.001);
        let [nx, ny, nz] = v.normal;
        let (x, z) = (x - ox, z - oz);
        v.pos = [ox + k * x, y, oz + k * z];
        v.normal = unit([nx, k * ny + slope * (x * nx + z * nz), nz]);
    }
}

struct Builder<'a> {
    out: &'a mut Mesh,
    origin: V,
    part: u32,
    sides: u32,
}

impl Builder<'_> {
    fn vertex(&mut self, p: V, normal: V, color: u32) {
        self.out.vertices.push(Vertex {
            pos: add(self.origin, p),
            normal,
            color,
            part: self.part,
            // Non-vehicle meshes use the builder's tag as their pick ID.
            // The vehicle transform below sets both IDs per instance.
            logical: self.part,
            slot: 0,
        });
    }

    fn face(&mut self, points: [V; 4], color: u32) {
        let i = self.out.vertices.len() as u32;
        let n = unit(cross(sub(points[1], points[0]), sub(points[2], points[0])));
        for p in points {
            self.vertex(p, n, color);
        }
        self.out
            .indices
            .extend_from_slice(&[i, i + 1, i + 2, i, i + 2, i + 3]);
    }

    // A bent sheet twists across each panel. Split along the shorter
    // diagonal and light each facet with its own geometric normal. Shade
    // valleys more deeply than ridges and expose metal at a hard fold.
    fn crimp(&mut self, mut panel: [V; 4], color: u32, damage: f32) {
        let squared = |v: V| v.into_iter().map(|a| a * a).sum::<f32>();
        if squared(sub(panel[1], panel[3])) < squared(sub(panel[0], panel[2])) {
            panel.rotate_left(1);
        }
        let [a, b, c, d] = panel;
        let hinge = sub(c, a);
        let first = cross(sub(b, a), hinge);
        let second = cross(hinge, sub(d, a));
        // The end of a pinched seam can converge to a single point.
        let normal = |v: V| (squared(v) > 1e-24).then(|| unit(v));
        let pair = [normal(first), normal(second)];
        let bend = match pair {
            [Some(p), Some(q)] => 0.5 * squared(sub(p, q)).sqrt(),
            _ => 1.,
        };
        let strain = damage.min(1.) * (0.15 + 0.85 * bend);
        let paint = crate::draw::mix(color, 0x41392fff, 0.64 * strain);
        let edge = crate::draw::mix(paint, 0xc7c5baff, strain.min(0.85));
        for (tri, n) in [[a, b, c], [c, d, a]].into_iter().zip(pair) {
            let Some(n) = n else { continue };
            let i = self.out.vertices.len() as u32;
            for (vertex, tint) in tri.into_iter().zip([edge, paint, edge]) {
                self.vertex(vertex, n, tint);
            }
            self.out.indices.extend_from_slice(&[i, i + 1, i + 2]);
        }
    }

    // Connect adjacent pairs in a strip. At the axis, emit a fan instead
    // of leaving degenerate triangles at engine throats and cap centers.
    fn join(&mut self, top: bool, bottom: bool) {
        let i = self.out.vertices.len() as u32 - 4;
        if bottom {
            self.out.indices.extend_from_slice(&[i, i + 1, i + 3]);
        }
        if top {
            self.out.indices.extend_from_slice(&[i, i + 3, i + 2]);
        }
    }

    // Each profile point is (depth, radius, paint for the following interval).
    // Coincident depths form ledges. Reversing the profile lines the bell interior.
    fn lathe(&mut self, profile: &[(f32, f32, u32)]) {
        for pair in profile.windows(2) {
            let (d, r, c) = pair[0];
            let (e, t, _) = pair[1];
            self.strip((d, r, 0., TAU, c), (e, t, 0., TAU, c), self.sides);
        }
    }

    // Depth, radius, starting angle, span and paint at each end. Shared
    // by revolved surfaces and curved markings.
    fn strip(&mut self, top: (f32, f32, f32, f32, u32), bottom: (f32, f32, f32, f32, u32), n: u32) {
        let (d, r, ..) = top;
        let (e, t, ..) = bottom;
        if r == t && e == d {
            return;
        }
        self.strip_normals(top, bottom, n, [unit([0., t - r, e - d]); 2]);
    }

    // Normals in the YZ profile plane, rotated around the axis below.
    fn strip_normals(
        &mut self,
        top: (f32, f32, f32, f32, u32),
        bottom: (f32, f32, f32, f32, u32),
        n: u32,
        [[_, ny, nr], [_, my, mr]]: [V; 2],
    ) {
        let (d, r, a, w, c) = top;
        let (e, t, b, v, h) = bottom;
        for k in 0..=n {
            let u = k as f32 / n as f32;
            let (x, z) = (a + w * u).sin_cos();
            self.vertex([r * x, -d, r * z], [nr * x, ny, nr * z], c);
            let (x, z) = if a == b && w == v {
                (x, z)
            } else {
                (b + v * u).sin_cos()
            };
            self.vertex([t * x, -e, t * z], [mr * x, my, mr * z], h);
            if k != 0 {
                self.join(r * w != 0., t * v != 0.);
            }
        }
    }

    fn paint(&mut self, a: f32, r: f32, d: f32, e: f32, w: f32, color: u32) {
        let n = (w * self.sides as f32 / TAU).ceil() as u32;
        let left = a - w * 0.5;
        self.strip((d, r, left, w, color), (e, r, left, w, color), n);
    }

    // Thin painted rings follow the same piecewise conic surface as the
    // load-bearing skin, so changing fullness never floats the markings.
    fn cone(&mut self, part: Part, shell: &[[f32; 2]]) {
        let aft = part == Part::TailSpike;
        let h = shell.last().unwrap()[0];
        let sides = 32;
        self.sides = sides;
        let accent = match part {
            Part::TailSpike => COPPER,
            Part::CrownNose => 0x438693ff,
            _ => GOLD,
        };
        self.lathe(&[(0., 0., IRON), (0., shell[0][1], 0)]);
        for (i, edge) in shell.windows(2).enumerate() {
            let [[d, r], [e, s]] = [edge[0], edge[1]];
            let normal = |t: f32| {
                let k = (s - r) / (e - d);
                let prior = if i > 0 { shell[i - 1] } else { [d, r] };
                let next = shell.get(i + 2).copied().unwrap_or([e, s]);
                let begin = (s - prior[1]) / (e - prior[0]);
                let end = (next[1] - r) / (next[0] - d);
                unit([0., (begin + t * (end - begin)).clamp(k - 1., k + 1.), 1.])
            };
            let band = if aft { 7 - i } else { i };
            let edge_colors: &[(f32, u32)] = match band {
                0 => &[(0.6, INK), (0.73, accent), (1., HULL)],
                7 => &[
                    (0.11, HULL),
                    (0.23, IRON),
                    (0.48, accent),
                    (0.62, IRON),
                    (0.93, STEEL),
                    (1., INK),
                ],
                6 => &[(0.92, HULL), (1., PANEL)],
                _ => &[(1., HULL)],
            };
            let mut prev = 0.;
            for &(cut, paint) in edge_colors {
                let (a, b) = if aft {
                    (1. - cut, 1. - prev)
                } else {
                    (prev, cut)
                };
                let ring = |u: f32| (d + u * (e - d), r + u * (s - r), 0., TAU, paint);
                self.strip_normals(ring(a), ring(b), sides, [normal(a), normal(b)]);
                prev = cut;
            }
        }
        self.lathe(&[(h, shell.last().unwrap()[1], IRON), (h, 0., 0)]);
    }

    fn band(&mut self, d: f32, e: f32, r: f32, c: u32) {
        self.strip((d, r, 0., TAU, c), (e, r, 0., TAU, c), self.sides);
    }

    fn tube(&mut self, p: V, q: V, r: f32, color: u32) {
        let axis = unit(sub(q, p));
        let reference = if axis[0].abs() < 0.9 {
            [1., 0., 0.]
        } else {
            [0., 0., 1.]
        };
        let u = unit(cross(axis, reference));
        let v = cross(u, axis);
        for k in 0..=8 {
            let (s, c) = (k as f32 * (TAU / 8.)).sin_cos();
            let n = add(scale(u, c), scale(v, s));
            let delta = scale(n, r);
            self.vertex(add(p, delta), n, color);
            self.vertex(add(q, delta), n, color);
            if k > 0 {
                self.join(true, true);
            }
        }
    }

    // Oriented hard-edged housings, catches and brackets.
    fn block(&mut self, a: f32, d: f32, r: f32, [width, height, depth]: V, color: u32) {
        let u = at(a + FRAC_PI_2, 0., width * 0.5);
        let corner =
            |y: f32, z: f32, sign: f32| add(at(a, d + y * height, r + z * depth), scale(u, sign));
        let edge = |z| {
            [
                corner(-0.5, z, -1.),
                corner(0.5, z, -1.),
                corner(0.5, z, 1.),
                corner(-0.5, z, 1.),
            ]
        };
        let front = edge(0.5);
        let back = edge(-0.5);
        self.face(front, color);
        self.face([back[3], back[2], back[1], back[0]], color);
        for i in 0..4 {
            let j = (i + 1) % 4;
            self.face([front[i], back[i], back[j], front[j]], color);
        }
    }

    fn box_at(&mut self, pos: V, size: V, color: u32) {
        let origin = self.origin;
        self.origin = add(origin, pos);
        self.block(0., 0., 0., size, color);
        self.origin = origin;
    }

    // Two asymmetrical swept sails and a gold horizon line.
    fn pennant(&mut self, a: f32, r: f32, d: f32, size: f32) {
        let w = size / r;
        let r = r + 0.012;
        self.strip(
            (d, r, a + 0.15 * w, 0., INK),
            (d + 0.73 * size, r, a - 0.45 * w, 0.36 * w, INK),
            5,
        );
        self.strip(
            (d + 0.21 * size, r, a + 0.17 * w, 0., INK),
            (d + 0.73 * size, r, a, 0.4 * w, INK),
            5,
        );
        self.paint(a, r, d + 0.82 * size, d + 0.94 * size, 0.86 * w, GOLD);
    }

    // Buckle the struck face and its fittings together. Work in the
    // displaced shell's coordinates so the smooth far side and central
    // hub stay put. Fade at the end rings, which carry the contact load.
    fn pressed_skin(&mut self, start: usize, fold: PartCrush, height: f32) {
        let inset = fold.radial();
        if inset == 0. {
            return;
        }
        let [u, w] = fold.inset.map(|x| x / inset);
        let inv = height.recip();
        let severity = (inset * 5.).min(1.);
        for v in &mut self.out.vertices[start..] {
            let [x, y, z] = sub(v.pos, self.origin);
            let r2 = x * x + z * z;
            if r2 < 0.04 {
                continue;
            }
            let r = r2.sqrt();
            let side = (x * u + z * w) / r;
            let hit = (0.70 - 0.78 * side).clamp(0., 1.);
            if hit == 0. {
                continue;
            }
            let t = (-y * inv).clamp(0., 1.);
            let across = (z * u - x * w) / r;
            let shear = (across * 6.2 + side * 7.8).sin();
            let (wave, slope) = (t * 14. + 4.1 * across + 1.76 * shear).sin_cos();
            let gain = 4. * t * (1. - t) * hit;
            let valley = 1. - wave.abs();
            let pinch = gain * inset.min(0.36 * r) * (0.13 + 1.26 * valley);
            // An oblique crease shears the ribs as well as indenting the
            // side. The short mount leaves very little room at either rim.
            v.pos[1] += gain * (0.70 * inset).min(0.17 * height) * shear;
            let shift = pinch / r;
            v.pos[0] -= x * shift;
            v.pos[2] -= z * shift;
            let normal = v.normal;
            let tilt = gain * (inset * inv * 16.).min(1.7) * slope * wave.signum();
            v.normal = unit([
                normal[0],
                normal[1] + tilt * (normal[0] * x + normal[2] * z) / r,
                normal[2],
            ]);
            v.color = crate::draw::mix(
                v.color,
                0x312827ff,
                severity * gain * (0.10 + 0.76 * valley),
            );
        }
    }

    // Detail stations live in the same coordinates as the profile templates.
    // Apply the inverse transpose to normals when the aspect ratio changes.
    fn resize(&mut self, start: usize, radial: f32, axial: f32) {
        for v in &mut self.out.vertices[start..] {
            let [x, y, z] = v.pos;
            v.pos = [x * radial, y * axial, z * radial];
            let [x, y, z] = v.normal;
            v.normal = unit([x * axial, y * radial, z * axial]);
        }
    }

    fn capsule(&mut self, cockpit: bool, mut fold: PartCrush, stroke: f32) {
        let start = self.out.vertices.len();
        let (sx, sy) = (Spec::POD_SCALE, Spec::POD_HEIGHT_SCALE);
        let nose = fold.nose_depth(stroke);
        let floor = (fold.axial - nose) / sy;
        fold.inset = fold.inset.map(|x| x / sx);
        let inset = fold.radial();
        self.origin = [fold.inset[0], 0., fold.inset[1]];
        let shell = &Spec::POD_TEMPLATE;
        let colors = [
            BLACK, STEEL, IRON, INK, IRON, STEEL, INK, GOLD, HULL, IRON, INK, STEEL, HULL, PANEL,
            INK, GOLD, IRON, INK, BLACK,
        ];
        // The cap and its upper panels collapse towards the shoulder.
        // Keep the undisturbed rings fixed to the lower docking collar.
        let mut seam = 0.;
        let depth = nose / sy;
        if depth > 0. {
            let [end, outer] = shell[if depth < 0.2 {
                7
            } else if depth < 0.7 {
                9
            } else if depth < 1.12 {
                12
            } else {
                13
            }];
            seam = end;
            let lip = (PartCrush::POD_TIP + depth * sy * PartCrush::CAP_SLOPE) / sx - inset;
            let sink = (0.18 * depth).min(0.09);
            self.lathe(&[
                (depth + sink, 0., BLACK),
                (depth + sink, 0.42 * lip, IRON),
                (depth + sink * 0.4, 0.62 * lip, STEEL),
                (depth, lip * 0.92, IRON),
                (depth, lip, INK),
            ]);
            self.folds((depth, lip), (end, outer - inset), depth, HULL, IRON, 1.17);
        }
        let cockpit = cockpit && seam <= 1.31;
        // Cut the opening before drawing the cockpit. The window and
        // pilot use the same offset from the sill as the inner fittings.
        for (pair, color) in shell.windows(2).zip(colors) {
            let [[d, r], [e, t]] = [pair[0], pair[1]];
            if d < seam {
                continue;
            }
            if floor > 0. && !cockpit && seam <= 2.05 && (2.05..2.79).contains(&d) {
                if d == 2.05 {
                    self.folds(
                        (d, r - inset),
                        (2.79, shell[14][1] - inset),
                        floor,
                        HULL,
                        IRON,
                        3.49,
                    );
                }
                continue;
            }
            if (inset > 0. || floor > 0.) && (2.79..3.16).contains(&d) {
                if d == 2.79 {
                    let inward = if inset > 0. {
                        fold.inset.map(|x| x / inset)
                    } else {
                        [0.; 2]
                    };
                    self.creased_wall(
                        d,
                        3.16,
                        r - inset,
                        inward,
                        (inset + floor * 0.65).min(0.6),
                        [INK, INK, GOLD, GOLD, IRON, IRON],
                    );
                }
                continue;
            }
            let edge = if cockpit && (1.31..2.66).contains(&d) {
                0.82
            } else {
                0.
            };
            self.strip(
                (d, (r - inset).max(0.), edge, TAU - 2. * edge, color),
                (e, (t - inset).max(0.), edge, TAU - 2. * edge, color),
                self.sides,
            );
        }
        if cockpit {
            self.origin[2] -= inset;
            self.block(0., 2.04, -0.17, [1.36, 1.35, 0.15], BLACK);
            self.block(0., 2.41, 0.15, [0.82, 0.55, 0.34], IRON);
            self.block(0., 2.49, 0.48, [0.76, 0.37, 0.36], INK);
            self.block(0., 2.32, 0.48, [0.74, 0.061, 0.36], STEEL);
            self.origin[2] = fold.inset[1];
            for side in [-1., 1.] {
                self.tube(
                    at(side * 0.82, 1.31, 0.79 - inset),
                    at(side * 0.82, 2.66, 1.31 - inset),
                    0.045,
                    STEEL,
                );
                self.block(side * 0.57, 2.53, 1.24 - inset, [0.055, 0.2, 0.08], GOLD);
            }
            self.origin[2] -= inset;
            // Recessed panels and grips remain in the cabin with the hatch open.
            for s in [-1., 1.] {
                self.block(s * 1.12, 1.96, 0.605, [0.32, 0.39, 0.064], IRON);
                self.block(s * 1.12, 1.95, 0.644, [0.244, 0.218, 0.02], BLACK);
                for line in 0..3 {
                    self.block(
                        s * 1.12,
                        1.89 + line as f32 * 0.056,
                        0.659,
                        [0.151, 0.016, 0.012],
                        0x75dbcdff,
                    );
                }
                self.tube(
                    [s * 0.276, -2.31, 0.598],
                    [s * 0.276, -2.045, 0.677],
                    0.032,
                    INK,
                );
                self.tube(
                    [s * 0.276, -2.065, 0.671],
                    [s * 0.276, -2.043, 0.678],
                    0.034,
                    GOLD,
                );
            }
            self.origin[2] = fold.inset[1];
            self.paint(0., 1.316 - inset, 2.63, 2.68, 1.64, GOLD);
            self.block(0., 2.70, 1.43 - inset, [1.15, 0.08, 0.34], STEEL);
        }
        for i in 0..10 {
            let a = i as f32 * TAU / 10.;
            // Chamfered smoked windows, with a bright sky reflection at the top.
            let pane = |b: &mut Self, top: f32, bot: f32, w: f32, v: f32, c: u32, h: u32| {
                let r = |d: f32| 0.826 + (d - 1.35) * (0.25 / 0.66) - inset;
                b.strip(
                    (top, r(top), a - w * 0.5, w, c),
                    (bot, r(bot), a - v * 0.5, v, h),
                    5,
                );
            };
            if seam <= 1.31 && (!cockpit || (2..=8).contains(&i)) {
                pane(self, 1.425, 1.5, 0.34, 0.49, 0xa7e6faff, 0x3884aaff);
                pane(self, 1.5, 1.86, 0.49, 0.46, 0x3477a1ff, 0x152e49ff);
                pane(self, 1.86, 1.93, 0.46, 0.32, 0x152e49ff, 0x1a425bff);
            }
            if floor == 0.
                && (inset == 0. || {
                    let (s, c) = a.sin_cos();
                    s * fold.inset[0] + c * fold.inset[1] > 0.55 * inset
                })
            {
                self.block(a, 3.015, 1.32 - inset, [0.11, 0.24, 0.06], STEEL);
            }
            if depth == 0. {
                self.block(a, 0.19, 0.34 - inset, [0.085, 0.125, 0.045], STEEL);
            }
        }
        for i in 0..4 {
            let a = i as f32 * FRAC_PI_2 + FRAC_PI_4;
            if seam < 0.79 {
                self.tube(
                    at(a, 0.79, 0.58 - inset),
                    at(a, 1.305, 0.78 - inset),
                    0.014,
                    STEEL,
                );
            }
            if seam > 2.07 || floor > 0. {
                continue;
            }
            self.tube(
                at(a, 2.07, 1.08 - inset),
                at(a, 2.67, 1.30 - inset),
                0.014,
                STEEL,
            );
        }
        if floor > 0. {
            self.cabin_floor(start, depth, cabin_scale(fold, stroke), cockpit);
        }
        self.resize(start, sx, sy);
    }

    // Keep the base fixed and move the tip by the actual floor travel.
    // The side panels bow in between those rings. Using the original
    // station and azimuth for every fitting keeps the windows attached.
    fn cabin_floor(&mut self, start: usize, tip: f32, scale: f32, cockpit: bool) {
        let shoulder = Spec::POD_TEMPLATE[14][0];
        let span = shoulder - tip;
        let travel = span * (1. - scale);
        let load = (travel / 1.8).min(1.);
        for v in &mut self.out.vertices[start..] {
            let [x, y, z] = sub(v.pos, self.origin);
            let t = (-y - tip) / span;
            if !(0.0..1.0).contains(&t) {
                continue;
            }
            v.pos[1] = -shoulder + (shoulder + y) * scale;
            let [nx, ny, nz] = v.normal;
            let r = (x * x + z * z).sqrt();
            // The open hatch follows the same taper as its separate
            // glass panel. Keep the frame straight while it still works.
            if r < 0.1 || (cockpit && z > 0.55 * r) {
                v.normal = unit([nx * scale, ny, nz * scale]);
                continue;
            }
            let (u, w) = (x / r, z / r);
            // Unequal lobes in the cone drive adjacent ribs in opposite
            // directions. Pin both joining rings and deepen the sill.
            let flank = 1.32 * u * w + 0.34 * w * (w * w - 3. * u * u);
            let (wave, slope) = (4.9 * u - 2.6 * w + 4. * flank + 7.5 * t).sin_cos();
            let gain = 4. * t * (1. - t) * load;
            let crease = 1. - wave.abs();
            let pinch = gain * (0.04 + 0.14 * crease);
            v.pos[0] -= x * pinch;
            v.pos[2] -= z * pinch;
            v.pos[1] -= gain * (span - travel) * (0.085 + 0.088 * flank + 0.048 * wave);
            let tilt = gain * (0.95 * slope * wave.signum() + 0.25 * flank);
            v.normal = unit([nx * scale, ny + tilt * (nx * u + nz * w), nz * scale]);
            v.color = crate::draw::mix(v.color, 0x261e1aff, gain * crease * 0.56);
        }
    }

    // One column per azimuth, with independent faces across each fold.
    fn folds(
        &mut self,
        start: (f32, f32),
        end: (f32, f32),
        crush: f32,
        shell: u32,
        ridge: u32,
        phase: f32,
    ) -> Buckle {
        let skin = Buckle::new(start, end, crush, phase);
        let mut left = skin.column(0.);
        for k in 1..=self.sides {
            let right = skin.column(TAU * k as f32 / self.sides as f32);
            for j in 0..Buckle::LAYERS {
                let relief =
                    (right[j][1] - right[j + 1][1]) * Buckle::LAYERS as f32 / (end.0 - start.0);
                let shadow = (1.2 - relief).clamp(0., 1.) * skin.depth;
                let tint = crate::draw::mix(if j % 2 == 0 { shell } else { STEEL }, ridge, shadow);
                self.crimp(
                    [left[j], left[j + 1], right[j + 1], right[j]],
                    tint,
                    skin.depth * 4.,
                );
            }
            left = right;
        }
        skin
    }

    // The rigid contact envelope goes through both collars. Dent the
    // intervening skin inward only, keeping the shaded creases local
    // to the struck side. Match the untouched rings at both ends.
    fn dented_wall(&mut self, top: f32, bottom: f32, r: f32, inward: [f32; 2], depth: f32) {
        self.creased_wall(top, bottom, r, inward, depth, [HULL; 6]);
    }

    fn creased_wall(
        &mut self,
        top: f32,
        bottom: f32,
        r: f32,
        inward: [f32; 2],
        depth: f32,
        bands: [u32; 6],
    ) {
        let layers = bands.len() as u32;
        let dent = Dent {
            top,
            bottom,
            r,
            inward,
            depth,
        };
        let severity = dent.severity();
        let sides = self.sides;
        let point = |i: u32, j: u32| dent.point(TAU * i as f32 / sides as f32, j);
        for i in 0..self.sides {
            let (mut a, facing) = point(i, 0);
            let mut b = point(i + 1, 0).0;
            for j in 1..=layers {
                let c = point(i, j).0;
                let d = point(i + 1, j).0;
                let paint = bands[j as usize - 1];
                let color = if j % 2 == 1 {
                    crate::draw::mix(paint, PANEL, facing)
                } else {
                    paint
                };
                let strain = severity * facing * facing;
                if strain > 0.01 {
                    let scar = crate::draw::mix(
                        color,
                        0x534b44ff,
                        strain * if j % 2 == 1 { 0.48 } else { 0.08 },
                    );
                    self.crimp([a, c, d, b], scar, strain);
                } else {
                    self.face([a, c, d, b], color);
                }
                a = c;
                b = d;
            }
        }
    }

    // Sweep one continuous feed line over the same ridges as the skin.
    // Share rings at the bends so the separate tube ends cannot gape.
    fn folded_line(&mut self, skin: &Buckle, a: f32, top: V, bottom: V) {
        let mut path = [[0.; 3]; 9];
        let offset = at(a, 0., 0.04);
        path[0] = top;
        for (j, point) in skin.column(a).into_iter().enumerate() {
            path[j + 1] = add(point, offset);
        }
        let last = Buckle::LAYERS + 2;
        path[last] = bottom;
        let u = at(a + FRAC_PI_2, 0., 1.);
        for j in 0..=last {
            let forward = unit(sub(path[(j + 1).min(last)], path[j.saturating_sub(1)]));
            let v = cross(u, forward);
            let start = self.out.vertices.len() as u32;
            for k in 0..8 {
                let (s, c) = (TAU / 8. * k as f32).sin_cos();
                let n = add(scale(u, c), scale(v, s));
                self.vertex(add(path[j], scale(n, 0.045)), n, STEEL);
                if j != 0 {
                    let p = start + k;
                    let q = start + (k + 1) % 8;
                    self.out
                        .indices
                        .extend_from_slice(&[p - 8, p, q, p - 8, q, q - 8]);
                }
            }
        }
    }

    // A torn tank retains one end fitting. Both halves use the same
    // jagged profile in tank coordinates, including on detached bodies.
    fn torn_tank(&mut self, r: f32, h: f32, mid: f32, fore: bool, banded: bool) {
        let half = mid.min(h - mid);
        let k = half.min(1.);
        let sign = if fore { 1. } else { -1. };
        let end = if fore { 0. } else { h };
        let shoulder = end + sign * 0.32 * half;
        let lip = mid - sign * 0.3 * half;
        if fore {
            self.lathe(&[
                (0., 0., IRON),
                (0., r - 0.07, STEEL),
                (0.08 * k, r, IRON),
                (0.15 * k, r, PANEL),
                (0.25 * k, r, GOLD),
                (shoulder, r, HULL),
                (lip, r, 0),
            ]);
        } else {
            self.lathe(&[
                (lip, r, PANEL),
                (shoulder, r, if banded { INK } else { IRON }),
                (h - 0.22 * k, r, STEEL),
                (h - 0.12 * k, r, IRON),
                (h - 0.05 * k, r, INK),
                (h, r - 0.05, INK),
                (h, 0., 0),
            ]);
        }
        self.torn_edge([lip, r], [mid, r], fore);
        for a in [-0.96, PI - 0.96] {
            self.tube(
                at(a, end + sign * k * 0.2, r + 0.04),
                at(a, lip, r + 0.04),
                0.045,
                STEEL,
            );
            self.tube(
                at(a, lip, r + 0.04),
                at(a + 0.11 * sign, mid - 0.1 * sign * k, r + 0.035),
                0.042,
                IRON,
            );
            self.block(a, shoulder, r + 0.04, [0.155, 0.10, 0.117], IRON);
        }
    }

    fn torn_edge(&mut self, [lip, lip_radius]: [f32; 2], [mid, r]: [f32; 2], fore: bool) {
        let sign = if fore { 1. } else { -1. };
        let band = (lip - mid).abs();
        // Fold a narrow rim back into the exposed shell. The dark
        // bulkhead behind it obscures the inside of the intact collar.
        let sides = self.sides;
        let column = |i: u32| {
            let a = TAU * i as f32 / sides as f32;
            let (wave, side) = (a * 3. + r).sin_cos();
            let (tear, kink) = (a * 9. - r + 1.6 * wave).sin_cos();
            let buckle = (a * 2. - 1.1).sin();
            // Both halves share the cut. Keep a visible jagged edge
            // even when the entire ribbed shell is less than a metre tall.
            let splinter = (17. * a - 1.3 * r).sin();
            let d = mid + band * (0.19 * wave + 0.25 * tear + 0.15 * buckle + 0.15 * splinter);
            let edge = r * (0.92 + 0.105 * side + 0.082 * kink + 0.045 * splinter);
            [
                at(a, lip, lip_radius),
                at(
                    a,
                    mid - sign * band * (0.68 + 0.10 * kink),
                    r * (0.94 - 0.07 * wave),
                ),
                at(a, d, edge),
                at(
                    a,
                    d - sign * 0.02_f32.min(0.12 * band),
                    edge - 0.055_f32.min(0.14 * r),
                ),
                at(a, mid - sign * band * 1.07, r * 0.68),
                at(a, mid - sign * band * 1.14, r * 0.60),
            ]
        };
        let mut left = column(0);
        for i in 1..=sides {
            let right = column(i % sides);
            for (j, color) in [PANEL, STEEL, HULL, IRON, INK].into_iter().enumerate() {
                let mut panel = [left[j], left[j + 1], right[j + 1], right[j]];
                if !fore {
                    panel.reverse();
                }
                if j == 2 {
                    self.crimp(panel, 0xf3ddadff, 0.34);
                } else {
                    self.crimp(panel, color, 0.86);
                }
            }
            // The severed longitudinal stringers fold back against the
            // inner wall. Leave a dark void between them and a raw end
            // on each tilted flange. Both halves keep their own ribs.
            if i % 4 == 1 {
                let a = TAU * (i as f32 - 0.7) / sides as f32;
                let (bow, roll) = (11. * a + 0.93 * sign).sin_cos();
                let w = (0.023 / r).clamp(0.01, 0.055);
                let stem = |angle: f32, d: f32, radius: f32| {
                    [at(angle - w, d, radius), at(angle + w, d, radius)]
                };
                let mut root = stem(a, mid - sign * band * 1.12, 0.65 * r);
                for (j, tip) in [
                    stem(a + roll * 0.036, mid - sign * band * 0.68, r * 0.79),
                    stem(
                        a + roll * 0.097,
                        mid - sign * band * 0.31,
                        r * (0.80 - 0.13 * bow),
                    ),
                    stem(
                        a + roll * 0.16,
                        mid - sign * band * (0.075 + 0.15 * bow),
                        r * (0.74 - 0.16 * bow),
                    ),
                ]
                .into_iter()
                .enumerate()
                {
                    let face = [root[0], tip[0], tip[1], root[1]];
                    let paint = [IRON, STEEL, 0xe4c291ff][j];
                    self.face(face, paint);
                    self.face([root[1], tip[1], tip[0], root[0]], paint);
                    root = tip;
                }
            }
            left = right;
        }
        let d = mid - sign * band * 1.14;
        self.lathe(&[
            (d, if fore { r * 0.60 } else { 0. }, BLACK),
            (d, if fore { 0. } else { r * 0.60 }, 0),
        ]);
    }

    fn tank(&mut self, r: f32, h: f32, banded: bool, fold: PartCrush, phase: f32) {
        let crush = fold.axial;
        let inset = fold.radial();
        self.origin = [fold.inset[0], 0., fold.inset[1]];
        let r = r - inset;
        let inward = if inset > 0. {
            fold.inset.map(|x| x / inset)
        } else {
            [0.; 2]
        };
        let hit = |a: f32| {
            let (s, c) = a.sin_cos();
            inset > 0. && s * inward[0] + c * inward[1] < 0.55
        };
        let bands = TankBands::new(banded, r, h, crush);
        let TankBands {
            k,
            shoulder,
            foot,
            plain,
            mark,
            size,
        } = bands;
        // A quarter-round at either end, scaled in both directions on
        // small tanks. Keep the flat contact discs on their exact planes.
        let lip = (0.08 * k).min(0.10 * r);
        let base = lip * 0.6875;
        self.lathe(&[
            (0., 0., IRON),
            (0., r - lip, STEEL),
            (0.134 * lip, r - 0.5 * lip, STEEL),
            (0.5 * lip, r - 0.134 * lip, STEEL),
            (lip, r, IRON),
            (0.16 * k, r, PANEL),
            (0.30 * k, r, GOLD),
            (shoulder, r, INK),
            (shoulder + 0.095 * k, r, HULL),
        ]);
        if inset > 0. {
            self.dented_wall(
                shoulder + 0.095 * k,
                plain,
                r,
                inward,
                (1.2 * inset).min(0.25 * r),
            );
        } else {
            self.band(shoulder + 0.095 * k, plain, r, HULL);
        }
        let skin =
            (plain < foot).then(|| self.folds((plain, r), (foot, r), crush, HULL, IRON, phase));
        self.lathe(&[
            (foot, r, if banded { PANEL } else { INK }),
            (h - 0.34 * k, r, PANEL),
            (h - 0.20 * k, r, STEEL),
            (h - 0.13 * k, r, IRON),
            (h - base, r, INK),
            (h - 0.5 * base, r - 0.134 * base, STEEL),
            (h - 0.134 * base, r - 0.5 * base, STEEL),
            (h, r - base, INK),
            (h, 0., 0),
        ]);
        // Draw the markings in material coordinates. Subdivide them at
        // every crease so a long stripe cannot bridge a collapsed panel.
        let first = self.out.vertices.len();
        let start = self.out.indices.len();
        for i in 0..16 {
            let a = i as f32 * TAU / 16.;
            self.paint(a, r + 0.008, shoulder + 0.095 * k, foot, 0.009, PANEL);
            if banded && i % 2 == 0 {
                self.paint(a + PI / 16., r + 0.011, foot, h - 0.34 * k, PI / 8., INK);
            }
            self.block(a, h - 0.135 * k, r, [0.10, 0.16 * k, 0.05], STEEL);
        }
        for d in [shoulder + 0.30 * k, foot - 0.22 * k] {
            if d > shoulder && d + 0.025 * k < foot {
                self.band(d, d + 0.025 * k, r + 0.005, STEEL);
            }
        }
        for a in [0., PI] {
            self.pennant(a, r, k * mark, (k * size).min(r));
            for j in 0..4 {
                let d = foot - (0.65 - j as f32 * 0.085) * k;
                if d > shoulder {
                    self.paint(a + 0.61, r + 0.01, d, d + 0.042 * k, 0.23, IRON);
                }
            }
        }
        if inset > 0. || crush > 0. {
            let wall = folded_art::Wall::new(&bands, r, fold, phase);
            let paint = wall
                .facets(&self.out.vertices, &self.out.indices[start..], usize::MAX)
                .expect("fixed tank markings");
            self.out.vertices.truncate(first);
            self.out.vertices.extend(paint);
            self.out.indices.truncate(start);
            self.out
                .indices
                .extend(first as u32..self.out.vertices.len() as u32);
        }
        for a in [0., PI] {
            let a = a - 0.96;
            if hit(a) {
                continue;
            }
            let top = at(a, 0.44 * k, r + 0.04);
            let bottom = at(a, h - 0.38 * k, r + 0.04);
            if let Some(skin) = &skin
                && crush > 0.045
            {
                self.folded_line(skin, a, top, bottom);
            } else {
                self.tube(top, bottom, 0.045, STEEL);
            }
            let clamp = (0.5 * h).min(plain - 0.08 * k);
            for d in [0.44 * k, clamp, h - 0.38 * k] {
                self.block(a, d, r + 0.043, [0.155, 0.10 * k, 0.117], IRON);
            }
        }
    }

    fn slew_housing(&mut self, r: f32, h: f32) {
        self.lathe(&[
            (0., 0., IRON),
            (0., r, STEEL),
            (0.10 * h, r, INK),
            (0.22 * h, r, STEEL),
            (0.27 * h, 0.83 * r, IRON),
            (0.42 * h, 0.83 * r, COPPER),
            (0.54 * h, 0.83 * r, BLACK),
            (0.62 * h, 0.91 * r, PANEL),
            (0.82 * h, 0.91 * r, STEEL),
            (h, r, IRON),
            (h, 0., 0),
        ]);
        for i in 0..16 {
            let a = i as f32 * TAU / 16.;
            self.block(a, 0.15 * h, 0.91 * r, [0.12 * r, 0.10 * h, 0.10 * r], STEEL);
            self.block(a, 0.72 * h, 0.85 * r, [0.09 * r, 0.15 * h, 0.12 * r], IRON);
        }
        // The +Z face carries the rotary index and its fixed reference.
        self.block(0., 0.49 * h, 0.86 * r, [0.38 * r, 0.24 * h, 0.08 * r], INK);
        self.block(
            0.,
            0.49 * h,
            0.91 * r,
            [0.08 * r, 0.20 * h, 0.025 * r],
            GOLD,
        );
    }

    fn elbow_housing(&mut self, r: f32, h: f32) {
        self.lathe(&[
            (0., 0., IRON),
            (0., r, STEEL),
            (0.10 * h, r, INK),
            (0.23 * h, r, STEEL),
            (0.29 * h, 0.78 * r, IRON),
            (0.70 * h, 0.78 * r, PANEL),
            (0.77 * h, 0.88 * r, GOLD),
            (0.84 * h, 0.88 * r, STEEL),
            (h, r, IRON),
            (h, 0., 0),
        ]);
        // Fork and transverse pin at the upper +X edge. The pin runs on Z.
        self.block(
            FRAC_PI_2,
            0.37 * h,
            0.64 * r,
            [0.92 * r, 0.50 * h, 0.46 * r],
            IRON,
        );
        let x = 0.69 * r;
        let y = -0.29 * h;
        let z = 0.52 * r;
        self.tube([x, y, -z], [x, y, z], 0.18 * h, STEEL);
        for sign in [-1., 1.] {
            self.tube(
                [x, y, sign * z],
                [x, y, sign * (z + 0.04 * r)],
                0.15 * h,
                GOLD,
            );
        }
        self.block(
            0.,
            0.54 * h,
            0.76 * r,
            [0.34 * r, 0.24 * h, 0.10 * r],
            STEEL,
        );
    }

    fn ram_housing(&mut self, r: f32, h: f32) {
        self.lathe(&[
            (0., 0., IRON),
            (0., r, STEEL),
            (0.015 * h, r, IRON),
            (0.045 * h, 0.73 * r, INK),
            (0.075 * h, 0.49 * r, STEEL),
            (0.37 * h, 0.49 * r, IRON),
            (0.39 * h, 0.71 * r, GOLD),
            (0.43 * h, 0.71 * r, INK),
            (0.46 * h, 0.78 * r, STEEL),
            (0.80 * h, 0.78 * r, PANEL),
            (0.83 * h, 0.86 * r, IRON),
            (0.88 * h, 0.86 * r, GOLD),
            (0.91 * h, r, STEEL),
            (h, r, IRON),
            (h, 0., 0),
        ]);
        for i in 0..8 {
            let a = i as f32 * TAU / 8.;
            self.paint(a, 0.786 * r, 0.49 * h, 0.76 * h, 0.026, IRON);
            self.block(a, 0.95 * h, 0.92 * r, [0.14 * r, 0.06 * h, 0.10 * r], STEEL);
        }
    }

    fn docking_ring(&mut self, spec: &Spec) {
        // Every vehicle carries the same sealing lands, hatch, and twelve
        // latch positions. Only the carrier below the neck changes size.
        let shell = &spec.wall_profile;
        let [end, base] = shell[3];
        let [h, _] = shell[4];
        let r = Spec::PORT_NECK;
        let seal = Spec::SEAL_RADIUS;
        self.lathe(&[
            (0.11, 0., IRON),
            (0.11, 0.35, PANEL),
            (0.11, 0.40, BLACK),
            (0.115, 0.45, INK),
            (0.02, 0.52, STEEL),
            (0., 0.59, PANEL),
            (0., 0.63, BLACK),
            (0.011, 0.65, STEEL),
            (0., seal - 0.02, HULL),
            (0., seal, BLACK),
            (0., shell[0][1], STEEL),
            (0.041, 0.738, IRON),
            (0.065, 0.738, INK),
            (0.083, 0.637, BLACK),
            (0.17, 0.637, STEEL),
            (shell[2][0], r, HULL),
            (end, base, PANEL),
            (end + 0.022, base, IRON),
            (end + 0.04, base * 0.993, STEEL),
            (h - 0.018, base, HULL),
            (h, base, INK),
            (h, 0., 0),
        ]);
        for i in 0..12 {
            let a = i as f32 * TAU / 12.;
            self.block(a, 0.133, r * 0.85, [0.104, 0.11, 0.124], IRON);
            self.block(a, 0.152, r * 0.945, [0.074, 0.08, 0.034], STEEL);
            if i % 4 == 0 {
                self.block(a, 0.058, r * 0.907, [0.172, 0.096, 0.094], HULL);
                self.block(
                    a,
                    0.058,
                    r * 0.985,
                    [0.05, 0.085, 0.018],
                    if i == 0 { GOLD } else { INK },
                );
            }
        }
        self.block(0., 0.09, 0., [0.28, 0.04, 0.036], GOLD);
    }

    fn legs(
        &mut self,
        part: Part,
        r: f32,
        h: f32,
        deployed: bool,
        destroyed: bool,
        poses: Option<usize>,
    ) {
        self.lathe(&[
            (0., 0., INK),
            (0., r - 0.022, STEEL),
            (0.12 * h, r, IRON),
            (0.34 * h, r, GOLD),
            (0.57 * h, r, INK),
            (0.88 * h, r, STEEL),
            (h, r - 0.022, IRON),
            (h, 0., 0),
        ]);
        if destroyed {
            return;
        }
        let dims = Linkage::for_part(part);
        let pose = if deployed {
            Gear::Deployed
        } else {
            Gear::Stowed
        }
        .pose();
        let pose = dims.place(pose);
        let (d, reach) = (pose.depth as f32, pose.radius as f32);
        let extent = dims.scale as f32;
        for j in 0..4 {
            let a = FRAC_PI_4 + j as f32 * FRAC_PI_2;
            let foot = at(a, d, reach);
            let mount = at(a, HINGE_DEPTH as f32, dims.hinge as f32);
            // Eagle's larger stance leaves room for a wider pair of drag braces.
            let half_span = if part == Part::EagleLandingGear {
                0.63
            } else {
                0.207
            };
            let bearing = |sign| add(mount, scale(at(a + FRAC_PI_2, 0., half_span), sign));
            let brace = add(scale(foot, 0.64), scale(mount, 0.36));
            let offset = dims.hinge as f32 - r;
            self.block(
                a,
                0.155,
                r + offset * 0.5,
                [0.245, 0.27, offset + 0.035],
                STEEL,
            );
            for dir in [-1., 1.] {
                let b = a + dir * 0.275;
                self.block(b, 0.165, r + 0.065, [0.095, 0.165, 0.15], INK);
                if part == Part::EagleLandingGear {
                    self.tube(at(b, 0.165, r + 0.065), bearing(dir), 0.048, GOLD);
                }
            }
            self.tube(bearing(-1.), bearing(1.), 0.038, IRON);
            // Two unindexed records locate the hinge and its plane after
            // the editor transform. Relative addressing also works on a
            // released stage drawn from the middle of the shared mesh.
            let pivot = self.out.vertices.len();
            // The two direction lengths scale just the ankle translation.
            // The rotation uses a normalized hinge axis.
            self.vertex(mount, at(a, 0., extent), 0);
            self.vertex(mount, [0., extent, 0.], 0);
            for dir in [-1., 1.] {
                self.tube(bearing(dir), brace, 0.0275, IRON);
            }
            self.tube(mount, foot, 0.0445, STEEL);
            self.tube(mount, brace, 0.066, GOLD);
            self.tube(
                add(scale(foot, 0.59), scale(mount, 0.41)),
                brace,
                0.072,
                INK,
            );
            let sole = self.out.vertices.len() - pivot;
            self.block(a, d, reach, [0.135, 0.09, 0.135], IRON);
            if extent == 1. {
                self.block(a, d + 0.04, reach, [0.28, 0.06, 0.23], INK);
            } else {
                let pad = dims.sole_radius as f32;
                let origin = self.origin;
                let sides = self.sides;
                self.origin = add(origin, foot);
                self.sides = 12;
                self.lathe(&[
                    (0., 0., IRON),
                    (
                        0.01,
                        pad * 0.62,
                        if part == Part::EagleLandingGear {
                            GOLD
                        } else {
                            STEEL
                        },
                    ),
                    (0.032, pad, IRON),
                    (0.07, pad * 0.94, INK),
                    (0.07, 0., 0),
                ]);
                self.sides = sides;
                self.origin = origin;
            }
            let leg = &mut self.out.vertices[pivot..];
            assert!(leg.len() <= 256 && self.part & 0xff00 == 0);
            for (offset, v) in leg.iter_mut().enumerate().skip(2) {
                if let Some(first) = poses {
                    // Separate rigid poses keep the sole level while the
                    // strut turns, even if a different ring is retracting.
                    v.part |= GIMBAL | (first + 2 * j + usize::from(offset >= sole)) as u32;
                    continue;
                }
                v.part |= STRUT | ((offset as u32) << 8);
                if offset >= sole {
                    v.part |= SOLE;
                }
            }
        }
    }

    fn adjustable_separator(
        &mut self,
        r: f32,
        h: f32,
        ring: astral_explorers::craft::SeparationRing,
    ) {
        // Thicker steel flanges grow into the striped band. Keep the
        // outside radius and both socket planes exactly at the chosen size.
        let lip = h * (0.10 + 0.0008 * f32::from(ring.reinforcement_pct));
        let waist = r - (0.06 * r).min(0.018);
        let top = lip + h * 0.07;
        let bottom = h - top;
        self.lathe(&[
            (0., 0., IRON),
            (0., r, STEEL),
            (lip, r, INK),
            (top, waist, 0),
        ]);
        self.lathe(&[
            (bottom, waist, INK),
            (h - lip, r, STEEL),
            (h, r, IRON),
            (h, 0., 0),
        ]);
        // Alternate the actual faces to avoid a second skin over the band.
        let paint = if ring.charge_g == 0 { PANEL } else { GOLD };
        let step = TAU / self.sides as f32;
        for i in 0..self.sides {
            let a = i as f32 * step;
            let color = if i % 2 == 0 { paint } else { BLACK };
            self.strip(
                (top, waist, a, step, color),
                (bottom, waist, a - step, step, color),
                1,
            );
        }
    }

    fn stack_decoupler(&mut self, r: f32, h: f32) {
        self.lathe(&[
            (0., 0., INK),
            (0., r - 0.02, STEEL),
            (0.10 * h, r, BLACK),
            (0.225 * h, r, GOLD),
            (0.775 * h, r, BLACK),
            (0.9 * h, r, STEEL),
            (h, r - 0.02, INK),
            (h, 0., 0),
        ]);
        for i in 0..24 {
            let a = i as f32 * TAU / 24.;
            self.strip(
                (0.225 * h, r + 0.006, a, 0.125, INK),
                (0.775 * h, r + 0.006, a - 0.10, 0.125, INK),
                2,
            );
            if i % 4 == 0 {
                self.block(a, h * 0.5, r, [0.055, 0.8 * h, 0.045], IRON);
                self.block(a, h * 0.5, r + 0.023, [0.04, 0.275 * h, 0.02], STEEL);
            }
        }
    }

    fn adapter(&mut self, spec: &astral_explorers::craft::Hardware, section: ShellSection) {
        let h = spec.height;
        let top = spec.top_width * 0.5;
        let r = spec.bottom_width * 0.5;
        let band = Spec::ADAPTER_COLLAR;
        if section != ShellSection::Whole {
            let fore = section == ShellSection::Fore;
            let mid = 0.5 * h;
            let sign = if fore { 1. } else { -1. };
            let (end, collar) = if fore { (0., top) } else { (h, r) };
            let lip = mid - sign * 0.62 * (mid - band);
            let radius = spec.adapter_radius(lip);
            let shoulder = end + sign * band;
            if fore {
                self.lathe(&[
                    (end, 0., IRON),
                    (end, collar, STEEL),
                    (shoulder, collar, HULL),
                    (lip, radius, 0),
                ]);
            } else {
                self.lathe(&[
                    (lip, radius, PANEL),
                    (shoulder, collar, STEEL),
                    (end, collar, IRON),
                    (end, 0., 0),
                ]);
            }
            let cut = 0.5 * (top + r);
            self.torn_edge([lip, radius], [mid, cut], fore);
            // The original stiffeners end in short bent tabs at the tear.
            for i in 0..16 {
                let a = i as f32 * TAU / 16.;
                self.tube(at(a, shoulder, collar), at(a, lip, radius), 0.034, STEEL);
                let kink = (a * 5. + cut).sin();
                let split = (a * 7. + kink).sin();
                self.tube(
                    at(a, lip, radius),
                    at(
                        a + sign * 0.085 * kink,
                        mid + (0.34 * split - sign * 0.04) * mid,
                        cut * (1.0 + 0.09 * kink),
                    ),
                    0.028,
                    IRON,
                );
            }
            return;
        }
        self.lathe(&[
            (0., 0., IRON),
            (0., top, STEEL),
            (0.07, top, IRON),
            (band, top, HULL),
            (h - band, r, PANEL),
            (h - 0.08, r, STEEL),
            (h - 0.03, r, INK),
            (h, r, IRON),
            (h, 0., 0),
        ]);
        for i in 0..16 {
            let a = i as f32 * TAU / 16.;
            self.tube(at(a, band, top), at(a, h - band, r), 0.034, STEEL);
        }
    }

    // The back and release faces lie on the two mounting planes. Scale the
    // catches to the rail so the same assembly fits compact and tall fittings.
    fn radial_decoupler(&mut self, w: f32, h: f32, depth: f32) {
        self.block(0., h * 0.5, -0.43 * depth, [w, h, 0.14 * depth], IRON);
        let catch_height = (0.20 * h).min(0.70 * w);
        for d in [0.16 * h, 0.84 * h] {
            self.block(
                0.,
                d,
                -0.055 * depth,
                [0.94 * w, catch_height, 0.61 * depth],
                GOLD,
            );
            self.block(
                0.,
                d,
                0.365 * depth,
                [0.74 * w, 0.76 * catch_height, 0.23 * depth],
                STEEL,
            );
            self.block(
                0.,
                d,
                0.49 * depth,
                [0.54 * w, 0.24 * catch_height, 0.02 * depth],
                INK,
            );
        }
        self.block(
            0.,
            h * 0.5,
            -0.06 * depth,
            [0.72 * w, 0.44 * h, 0.60 * depth],
            INK,
        );
        for i in 0..3 {
            let d = h * (0.38 + i as f32 * 0.09);
            let (x, z) = (0.24 * w, 0.245 * depth);
            self.face(
                [
                    [-x, -d, z],
                    [-x, -d - 0.035 * h, z],
                    [x, -d - 0.070 * h, z],
                    [x, -d - 0.035 * h, z],
                ],
                GOLD,
            );
        }
    }

    fn shroud(&mut self, r: f32, h: f32) {
        self.lathe(&[
            (0., 0., IRON),
            (0., r, INK),
            (0.14, r, STEEL),
            (0.22, r, HULL),
            (h - 0.17, r, IRON),
            (h, r, INK),
            (h, 0., 0),
        ]);
        for k in 0..48 {
            let a = k as f32 * TAU / 48.;
            self.paint(a, r + 0.009, 0.22, h - 0.17, 0.048, PANEL);
        }
    }

    /// Radial scoops turn in toward their mounting wall. The inner lip,
    /// guide vanes and dark throat are visible from the nose of the craft.
    fn intake(&mut self, r: f32, h: f32, dorsal: bool) {
        let first = self.out.vertices.len();
        let accent = if dorsal { 0x23516fff } else { IRON };
        self.lathe(&[
            (0.29 * h, 0., BLACK),
            (0.29 * h, 0.77 * r, INK),
            (0.05 * h, 0.79 * r, STEEL),
            (0.007 * h, 0.84 * r, PANEL),
            (0., 0.93 * r, STEEL),
            (0.025 * h, r, IRON),
            (0.074 * h, r, accent),
            (0.11 * h, r, HULL),
            (0.48 * h, 0.85 * r, PANEL),
            (0.78 * h, 0.65 * r, accent),
            (0.86 * h, 0.56 * r, STEEL),
            (h, 0.37 * r, IRON),
            (h, 0., 0),
        ]);
        for i in 0..8 {
            let a = TAU * i as f32 / 8.;
            self.face(
                [
                    at(a, 0.25 * h, 0.12 * r),
                    at(a, 0.19 * h, 0.778 * r),
                    at(a + 0.18, 0.23 * h, 0.78 * r),
                    at(a + 0.12, 0.28 * h, 0.12 * r),
                ],
                STEEL,
            );
        }
        self.lathe(&[
            (0.135 * h, 0., STEEL),
            (0.23 * h, 0.145 * r, IRON),
            (0.29 * h, 0.14 * r, BLACK),
        ]);
        for v in &mut self.out.vertices[first..] {
            let u = ((-v.pos[1] / h - 0.11) / 0.89).clamp(0., 1.);
            let sink = if dorsal { 0.62 * r } else { 0.56 * r };
            v.pos[2] -= sink * u * u * (3. - 2. * u);
            let [x, y, z] = v.normal;
            v.normal = unit([x, y - z * sink * 6. * u * (1. - u) / (0.89 * h), z]);
        }
        self.block(
            0.,
            0.55 * h,
            -0.79 * r,
            [0.63 * r, 0.82 * h, 0.42 * r],
            IRON,
        );
    }

    fn turbine(&mut self, r: f32, h: f32, part: Part) {
        if part == Part::Ghost {
            // Bare centrifugal compressor, combustion cans and long tailpipe.
            self.lathe(&[
                (0., 0., STEEL),
                (0., r * 0.62, IRON),
                (0.12 * h, r, STEEL),
                (0.22 * h, r, INK),
                (0.25 * h, 0.72 * r, IRON),
                (0.56 * h, r * 0.66, STEEL),
                (0.62 * h, r * 0.69, IRON),
                (0.66 * h, r * 0.55, STEEL),
                (0.93 * h, r * 0.48, INK),
                (h, r * 0.45, IRON),
                (h, r * 0.40, BLACK),
                (0.81 * h, r * 0.39, BLACK),
                (0.81 * h, 0., 0),
            ]);
            for i in 0..10 {
                let a = i as f32 * TAU / 10.;
                self.tube(
                    at(a, 0.22 * h, 0.82 * r),
                    at(a, 0.55 * h, 0.58 * r),
                    0.137 * r,
                    IRON,
                );
                self.tube(
                    at(a, 0.24 * h, 0.95 * r),
                    at(a, 0.5 * h, 0.78 * r),
                    0.025 * r,
                    COPPER,
                );
            }
            return;
        }
        let (blades, sweep, spinner, paint) = match part {
            Part::JT8D => (30, 0.03, 0.31, STEEL),
            Part::HF120 => (18, 0.22, 0.23, 0x862d39ff),
            _ => (20, 0.16, 0.19, 0x1c4968ff),
        };
        self.lathe(&[
            (0.14 * h, 0., INK),
            (0.14 * h, 0.84 * r, IRON),
            (0.025 * h, 0.855 * r, PANEL),
            (0., 0.89 * r, STEEL),
            (0., 0.93 * r, STEEL),
            (0.012 * h, 0.971 * r, paint),
            (0.045 * h, r, paint),
            (0.19 * h, r, 0),
        ]);
        match part {
            Part::JT8D => {
                // A narrow mixed-flow tailpipe with opposed reverser doors.
                self.lathe(&[
                    (0.19 * h, r, IRON),
                    (0.21 * h, r, PANEL),
                    (0.39 * h, 0.97 * r, STEEL),
                    (0.65 * h, 0.89 * r, INK),
                    (0.68 * h, 0.89 * r, IRON),
                    (0.82 * h, 0.84 * r, STEEL),
                    (0.94 * h, 0.71 * r, INK),
                    (h, 0.49 * r, STEEL),
                ]);
                for a in [FRAC_PI_2, -FRAC_PI_2] {
                    self.block(
                        a,
                        0.764 * h,
                        0.845 * r,
                        [0.22 * r, 0.2 * h, 0.092 * r],
                        IRON,
                    );
                    self.block(
                        a,
                        0.736 * h,
                        0.895 * r,
                        [0.12 * r, 0.11 * h, 0.02 * r],
                        STEEL,
                    );
                }
            }
            Part::HF120 => {
                // Short nacelle and an exposed, tapered hot section.
                self.lathe(&[
                    (0.19 * h, r, HULL),
                    (0.4 * h, r, paint),
                    (0.435 * h, r, HULL),
                    (0.63 * h, 0.94 * r, IRON),
                    (0.69 * h, 0.88 * r, STEEL),
                    (0.72 * h, 0.84 * r, INK),
                    (0.68 * h, 0.59 * r, IRON),
                    (0.87 * h, 0.55 * r, STEEL),
                    (h, 0.49 * r, STEEL),
                ]);
                for a in [-0.76, 0.76] {
                    self.paint(a, 1.002 * r, 0.23 * h, 0.32 * h, 0.28, STEEL);
                    self.paint(a, 1.004 * r, 0.24 * h, 0.31 * h, 0.23, IRON);
                }
            }
            _ => {
                // The geared fan has a broad bypass duct around a small core.
                self.lathe(&[
                    (0.19 * h, r, paint),
                    (0.49 * h, r, STEEL),
                    (0.5 * h, r, PANEL),
                    (0.59 * h, 0.97 * r, IRON),
                    (0.64 * h, 0.92 * r, STEEL),
                    (0.7 * h, 0.88 * r, INK),
                    (0.63 * h, 0.56 * r, IRON),
                    (0.75 * h, 0.56 * r, STEEL),
                    (0.92 * h, 0.48 * r, INK),
                    (h, 0.45 * r, STEEL),
                ]);
                for i in 0..8 {
                    let a = i as f32 * TAU / 8.;
                    self.paint(a, r * 1.002, 0.19 * h, 0.49 * h, 0.012, INK);
                    self.paint(a + 0.12, r * 1.002, 0.42 * h, 0.45 * h, 0.09, PANEL);
                    self.tube(
                        at(a, 0.64 * h, 0.56 * r),
                        at(a, 0.697 * h, 0.875 * r),
                        0.022 * r,
                        STEEL,
                    );
                }
            }
        }
        let lip = if part == Part::PW1524G { 0.45 } else { 0.49 };
        self.lathe(&[
            (h, lip * r, STEEL),
            (h, 0.42 * r, BLACK),
            (0.86 * h, 0.415 * r, BLACK),
            (0.86 * h, 0.24 * r, IRON),
            (0.98 * h, 0., 0),
        ]);
        self.lathe(&[
            (0.02 * h, 0., STEEL),
            (0.09 * h, spinner * r * 0.85, IRON),
            (0.14 * h, spinner * r, 0),
        ]);
        let pitch = TAU / blades as f32;
        for i in 0..blades {
            let a = i as f32 * pitch;
            self.face(
                [
                    at(a, 0.12 * h, spinner * r * 0.92),
                    at(a + sweep, 0.09 * h, 0.84 * r),
                    at(a + sweep + 0.78 * pitch, 0.135 * h, 0.84 * r),
                    at(a + 0.61 * pitch, 0.138 * h, spinner * r * 0.92),
                ],
                STEEL,
            );
        }
    }

    // Four all-moving fins around the exposed thrust frame. Each
    // trapezoid spans 0.8 m with chord scaled to the engine length.
    fn control_fins(&mut self, tail: f32, actuated: bool, fold: PartCrush) {
        let part = self.part;
        let k = Spec::FIN_HEIGHT_SCALE as f32;
        let hinge = tail - 1.05 * k;
        let root_radius = PartCrush::CONTROL_ROOT;
        for station in 0..4 {
            let a = FRAC_PI_4 + station as f32 * FRAC_PI_2;
            // The actuator and bearing stay fixed to the engine casting.
            self.block(
                a,
                hinge - 0.35 * k,
                root_radius - 0.21,
                [0.19, 0.84 * k, 0.22],
                IRON,
            );
            self.block(a, hinge, root_radius - 0.16, [0.32, 0.31 * k, 0.22], INK);
            let pin = |distance| at(a, hinge, root_radius + distance);
            self.tube(pin(-0.07), pin(0.05), 0.074, STEEL);
            self.tube(pin(-0.05), pin(-0.02), 0.11, GOLD);

            // Bits 25..27 select the actuator in vehicleVertex. The mesh
            // remains in its neutral pose until Metal applies the flight angle.
            if actuated {
                self.part = part | ENGINE_FIN | (station << 25);
            }
            let tangent = at(a + FRAC_PI_2, 0., 1.);
            let lost = fold.fins[station as usize];
            let span_ratio = (PartCrush::control_span(lost) / 0.8) as f32;
            // Buckle the shortened sheet between the fixed root and tip.
            // Taper the creases near the hinge as the last span collapses.
            let depth = ((1. - span_ratio) * 0.16).min(0.042).min(0.1 * span_ratio);
            let section = |span: f32, pleat: f32| {
                let span = span * span_ratio;
                let leading = hinge + (-0.70 + 0.50 * span) * k;
                let trailing = hinge + 0.50 * k;
                let p = |d, w| add(at(a, d, root_radius + span), scale(tangent, w + pleat));
                [
                    p(leading, 0.012),
                    p(leading + 0.11 * k, 0.052),
                    p(trailing - 0.16 * k, 0.052),
                    p(trailing, 0.009),
                    p(trailing, -0.009),
                    p(trailing - 0.16 * k, -0.052),
                    p(leading + 0.11 * k, -0.052),
                    p(leading, -0.012),
                ]
            };
            let root = section(0., 0.);
            let mut inner = root;
            let mut panel = |span, pleat, paint| {
                let outer = section(span, pleat);
                for j in 0..8 {
                    let k = (j + 1) % 8;
                    let color = match j {
                        1 | 5 => paint,
                        0 | 6 => STEEL,
                        2 | 4 => IRON,
                        _ => BLACK,
                    };
                    self.face([inner[j], outer[j], outer[k], inner[k]], color);
                }
                inner = outer;
            };
            if lost != 0 {
                panel(0.15, depth, HULL);
                panel(0.30, -depth, PANEL);
                panel(0.45, depth, HULL);
            }
            panel(0.60, 0., HULL);
            panel(0.75, 0., GOLD);
            panel(0.80, 0., INK);
            for j in 0..3 {
                self.face([root[j], root[j + 1], root[6 - j], root[7 - j]], IRON);
                self.face([inner[7 - j], inner[6 - j], inner[j + 1], inner[j]], INK);
            }
            self.part = part;
        }
    }

    fn lifting_panel(&mut self, wing: astral_explorers::craft::Wing, flap_tag: u32) {
        if wing.control == WingControl::Aileron {
            self.aileron_panel(wing, flap_tag);
        } else if wing.airfoil.is_some() {
            self.airfoil_panel(wing);
        } else {
            self.stock_panel(wing);
        }
        let h = wing.root() as f32;
        let span = wing.span() as f32;
        let sweep = wing.sweep_offset() as f32;
        let r = wing.width() as f32 * 0.5;
        if wing.control == WingControl::Movable {
            // Keep the quarter-chord bearing inside even a highly swept root.
            let hinge = -0.25 * h;
            let hub = r.min(0.14 * h);
            let reach = 0.09 * span / (1. + sweep.abs() / h);
            let at = |z| [0., hinge, z - 0.5 * span];
            self.tube(at(-0.01), at(reach), hub * 0.9, STEEL);
            self.tube(at(0.), at(reach * 0.67), hub * 1.15, GOLD);
        } else {
            // Seat the fixed spar across the 1 cm socket clearance.
            self.block(0., 0.5 * h, -0.5 * span, [2.2 * r, 0.6 * h, 0.03], STEEL);
        }
    }

    fn stock_panel(&mut self, wing: astral_explorers::craft::Wing) {
        let h = wing.root() as f32;
        let r = wing.width() as f32 * 0.5;
        let span = wing.span() as f32;
        let tip = wing.tip() as f32;
        let sweep = wing.sweep_offset() as f32;
        let section = |t: f32| {
            let chord = (1. - t) * h + t * tip;
            let half = r * (chord / h).min(1.);
            let center = -0.5 * h - t * sweep;
            let p = |x: f32, y: f32| [x * half, center + y * chord, (t - 0.5) * span];
            [
                p(-0.22, 0.5),
                p(-1., 0.38),
                p(-1., -0.3),
                p(-0.12, -0.5),
                p(0.12, -0.5),
                p(1., -0.3),
                p(1., 0.38),
                p(0.22, 0.5),
            ]
        };
        let skin = if wing.control == WingControl::Movable {
            PANEL
        } else {
            HULL
        };
        let root = section(0.);
        let mut a = root;
        for (t, paint) in [(0.09, IRON), (0.82, skin), (0.93, GOLD), (1., INK)] {
            let b = section(t);
            for j in 0..8 {
                let k = (j + 1) % 8;
                let color = match j {
                    0 | 6 => STEEL,
                    2 | 4 if wing.control == WingControl::Movable => IRON,
                    3 | 7 => INK,
                    _ => paint,
                };
                if t == 1. && tip == 0. {
                    // Every edge ends at one apex, with no collapsed quad or cap.
                    let i = self.out.vertices.len() as u32;
                    let n = unit(cross(sub(a[k], a[j]), sub(b[0], a[j])));
                    for p in [a[j], a[k], b[0]] {
                        self.vertex(p, n, color);
                    }
                    self.out.indices.extend_from_slice(&[i, i + 1, i + 2]);
                } else {
                    self.face([a[j], a[k], b[k], b[j]], color);
                }
            }
            a = b;
        }
        for j in 0..3 {
            self.face([root[j], root[7 - j], root[6 - j], root[j + 1]], IRON);
            if tip > 0. {
                self.face([a[j], a[j + 1], a[6 - j], a[7 - j]], INK);
            }
        }
    }

    fn booster(
        &mut self,
        mut fold: PartCrush,
        part: Part,
        [width, height]: [f32; 2],
        capped: bool,
        shrouded: bool,
    ) {
        let start = self.out.vertices.len();
        let (case, stripe) = match part {
            Part::P120C => (0x4e4d51ff, STEEL),
            Part::PSOM => (HULL, 0xcb643dff),
            _ => (HULL, GOLD),
        };
        let (sx, sy) = (
            Spec::BOOSTER_SCALE * (width / 1.25),
            Spec::BOOSTER_HEIGHT_SCALE * (height / 5.),
        );
        let origin = self.origin;
        self.origin = scale(origin, 1. / sx);
        fold.inset = fold.inset.map(|x| x / sx);
        let inset = fold.radial();
        let shell = Spec::BOOSTER_TEMPLATE;
        let r = shell[4][1] - inset;
        let [nose, neck] = shell[2];
        let tip = nose * (inset / neck);
        if capped {
            self.lathe(&[
                (0., 0., INK),
                (0., r, STEEL),
                (0.12, r, HULL),
                (1.21, r, PANEL),
                (1.47, r, IRON),
                (1.57, r, stripe),
                (2.09, r, INK),
                (2.21, r, case),
            ]);
        } else {
            self.lathe(&[
                (tip, 0., INK),
                (
                    tip + 0.09 * (1. - inset / neck),
                    shell[1][1] * (1. - inset / neck),
                    IRON,
                ),
                (nose, neck - inset, HULL),
                (1.21, shell[3][1] - inset, PANEL),
                (1.47, r, IRON),
                (1.57, r, stripe),
                (2.09, r, INK),
                (2.21, r, case),
            ]);
        }
        if inset > 0. {
            self.dented_wall(2.21, 5.05, r, fold.inset.map(|x| x / inset), inset * 1.2);
        } else {
            self.band(2.21, 5.05, r, case);
            match part {
                Part::P120C => {
                    for a in [0., PI] {
                        self.block(a, 3.58, r, [0.14, 3.68, 0.052], PANEL);
                    }
                    for d in [2.23, 4.88] {
                        self.band(d, d + 0.09, r + 0.004, STEEL);
                    }
                }
                Part::PSOM => {
                    for d in [2.25, 3.55, 4.85] {
                        self.band(d, d + 0.032, r + 0.004, IRON);
                    }
                    for i in 0..4 {
                        self.paint(i as f32 * FRAC_PI_2, r + 0.004, 4.16, 4.84, 0.79, stripe);
                    }
                }
                _ => {
                    for sign in [-1., 1.] {
                        self.pennant(sign * FRAC_PI_2, r, 2.78, 0.63);
                    }
                    self.band(3.98, 4.01, r + 0.004, STEEL);
                }
            }
        }
        if shrouded {
            self.lathe(&[
                (5.05, r, INK),
                (5.41, r, PANEL),
                (5.68, r, STEEL),
                (5.83, r, INK),
                (6.74, r, STEEL),
                (6.86, r, INK),
                (6.86, 0., 0),
            ]);
        } else {
            self.lathe(&[
                (5.05, r, INK),
                (5.41, r, PANEL),
                (5.68, r, STEEL),
                (5.94, shell[6][1] - inset, IRON),
                (6., shell[7][1] - inset, INK),
                (6., 0., 0),
            ]);
        }
        self.block(PI, 3.43, r - 0.02, [0.42, 1.5, 0.08], IRON);
        self.resize(start, sx, sy);
        self.origin = origin;
    }

    /// Xenon storage and controller drum above a shallow, screened grid.
    fn ion_grid(&mut self, r: f32, shoulder: f32, exit: f32, h: f32) {
        self.sides = 32;
        let t = |u: f32| shoulder + (h - shoulder) * u;
        self.lathe(&[
            (0., 0., IRON),
            (0., r, STEEL),
            (0.07 * shoulder, r, INK),
            (0.15 * shoulder, 0.89 * r, GOLD),
            (0.29 * shoulder, 0.89 * r, IRON),
            (0.34 * shoulder, 0.93 * r, PANEL),
            (0.60 * shoulder, 0.93 * r, STEEL),
            (0.64 * shoulder, 0.84 * r, GOLD),
            (0.88 * shoulder, 0.84 * r, IRON),
            (0.94 * shoulder, r, STEEL),
            (shoulder, r, INK),
            (shoulder, exit, STEEL),
            (t(0.15), exit, IRON),
            (t(0.24), 0.92 * exit, INK),
            (t(0.76), 0.92 * exit, GOLD),
            (t(0.80), exit, STEEL),
            (h, exit, INK),
            (h, 0.91 * exit, 0x465574ff),
            (h, 0., 0),
        ]);
        for i in 0..8 {
            let a = i as f32 * TAU / 8.;
            self.tube(
                at(a, 0.04 * shoulder, 0.96 * r),
                at(a, 0.97 * shoulder, 0.96 * r),
                r * 0.024,
                STEEL,
            );
            self.block(
                a,
                0.47 * shoulder,
                0.92 * r,
                [r * 0.29, 0.21 * shoulder, r * 0.08],
                INK,
            );
            self.paint(a, exit * 0.925, t(0.28), t(0.72), 0.095, COPPER);
        }
        // Narrow strips on the accelerator grid give the face a scale cue.
        for i in -5..=5 {
            let u = i as f32 * 0.16;
            let dz = (0.90 * 0.90 - u * u).sqrt();
            self.tube(
                [u * exit, -h, -dz * exit],
                [u * exit, -h, dz * exit],
                0.008 * exit,
                STEEL,
            );
        }
    }
}

pub fn build(
    out: &mut Mesh,
    instances: &[Instance],
    deployed: bool,
    damage: &[u8],
    folds: &[PartCrush],
    cockpit: Option<usize>,
) {
    out.vertices.clear();
    out.indices.clear();
    generate(
        out,
        instances,
        deployed,
        (damage, folds),
        Hull::Primary(cockpit),
        None,
    )
}

pub(crate) fn build_flight(
    out: &mut Mesh,
    instances: &[Instance],
    damage: &[u8],
    folds: &[PartCrush],
    cockpit: Option<usize>,
) {
    out.vertices.clear();
    out.indices.clear();
    generate(
        out,
        instances,
        false,
        (damage, folds),
        Hull::Flight(cockpit),
        None,
    )
}

/// A single ring uses the shared header stroke. Multiple rings get
/// independent fitting poses ahead of the optional rotors and bells.
pub(crate) fn leg_pose_count(instances: &[Instance]) -> usize {
    let rings = instances.iter().filter(|v| v.part.gear()).count();
    if rings > 1 { rings * 8 } else { 0 }
}

#[path = "strut_mesh.rs"]
mod strut;
pub use strut::{Brace, append_strut};
pub(crate) use strut::{Shaft, append_jet_mounts, preview_shaft};

/// Detached hardware shares the main vertex buffer and its index space.
/// Its control surfaces stay neutral, independent of the pilot's commands.
/// Return the end of the member indices, before links and drive heads.
pub fn append_debris(
    out: &mut Mesh,
    instances: &[Instance],
    damage: &[u8],
    folds: &[PartCrush],
    struts: &[Brace],
) -> usize {
    let first = out.indices.len();
    generate(out, instances, false, (damage, folds), Hull::Detached, None);
    let hull = first..out.indices.len();
    for &brace in struts {
        append_strut(out, hull.clone(), brace);
    }
    append_drive_heads(out, instances);
    hull.end
}

/// The moving output plate takes the attached member's pose, so it stays
/// aligned on the published and detached hulls without replacing the skin.
pub(crate) fn append_drive_heads(out: &mut Mesh, instances: &[Instance]) {
    for (slot, pair) in instances.windows(2).enumerate() {
        let base = pair[1];
        if !base.part.robotic() || base.part == Part::Turret || base.column != pair[0].column {
            continue;
        }
        let start = out.vertices.len();
        let mut b = Builder {
            out,
            origin: [0.; 3],
            part: 0,
            sides: 32,
        };
        match base.part {
            Part::Ram => {
                b.lathe(&[
                    (0., 0., STEEL),
                    (0., 0.57, IRON),
                    (0.042, 0.57, GOLD),
                    (0.052, 0.49, STEEL),
                    (0.078, 0.19, IRON),
                    (0.12, 0.18, STEEL),
                    (1.1, 0.18, IRON),
                    (1.1, 0., BLACK),
                ]);
                for i in 1..=9 {
                    b.band(i as f32 * 0.1 + 0.035, i as f32 * 0.1 + 0.043, 0.181, IRON);
                }
            }
            Part::Slew => {
                for a in [0., PI] {
                    b.block(a, 0.041, 0.623, [0.086, 0.075, 0.012], GOLD);
                }
            }
            _ => {
                b.lathe(&[
                    (0., 0., STEEL),
                    (0., 0.615, IRON),
                    (0.037, 0.615, GOLD),
                    (0.046, 0.47, STEEL),
                    (0.046, 0., 0),
                ]);
                b.tube([0.613, -0.008, -0.22], [0.613, -0.008, 0.22], 0.046, STEEL);
            }
        }
        let mount = base.transform();
        for v in &mut b.out.vertices[start..] {
            v.logical = base.index as u32;
            v.slot = slot as u32;
            v.normal = mount.direction(v.normal);
            v.pos = mount.point(v.pos);
        }
    }
}

// Five eight-sided tubes and one mounting block. Charge both draw budgets
// at the same time as the wheel or fall back to the complete old solid.
pub(super) const ROVER_MOUNT_COST: [usize; 2] = [5 * 18 + 24, 5 * 48 + 36];

/// The catalogue mesh is the wheel alone. A short fork seats the axle
/// beside the tread. The inboard tang extends into the round host's
/// mounting envelope to meet the flatter underside of small probe buses.
pub(crate) fn append_rover_mount(out: &mut Mesh, slot: u32, instance: Instance) {
    let spec = instance.part.spec();
    let w = spec.width * 0.5;
    let r = spec.height * 0.5;
    let hub = spec.mount_depth * 0.5 - r;
    let side = if instance.angle.sin() >= 0. { 1. } else { -1. };
    let root = -spec.mount_depth * 0.5;
    let mount = instance.transform();
    let start = out.vertices.len();
    let first = out.indices.len();
    let mut b = Builder {
        out,
        origin: [0.; 3],
        part: u32::from(instance.floating) << 28,
        sides: 12,
    };
    let fork = w * 1.18 * side;
    b.tube(
        [0., -r, root - 0.081],
        [0., -r, root + r * 0.58],
        w * 0.43,
        IRON,
    );
    b.block(
        0.,
        r,
        root + 0.05 * r,
        [1.34 * w, 1.30 * w, 0.27 * r],
        STEEL,
    );
    b.tube(
        [0., -r, root + r * 0.35],
        [fork, -r, root + r * 0.85],
        w * 0.34,
        STEEL,
    );
    b.tube(
        [fork, -r, root + r * 0.77],
        [fork, -r, hub],
        w * 0.29,
        STEEL,
    );
    b.tube([0., -r, hub], [fork * 1.08, -r, hub], r * 0.24, IRON);
    b.tube([fork, -r, hub], [fork * 1.10, -r, hub], r * 0.155, GOLD);
    debug_assert_eq!(
        [b.out.vertices.len() - start, b.out.indices.len() - first],
        ROVER_MOUNT_COST
    );
    for v in &mut b.out.vertices[start..] {
        v.pos = mount.point(v.pos);
        v.normal = mount.direction(v.normal);
        v.slot = slot;
        v.logical = instance.index as u32;
    }
}

/// One retained, unit-radius canopy for all open packs. Its local +Y axis
/// points downstream. The suspension lines meet the case at the origin.
pub fn canopy(out: &mut Mesh) -> std::ops::Range<u32> {
    let first = out.indices.len() as u32;
    let mut b = Builder {
        out,
        origin: [0.; 3],
        part: 0,
        sides: 64,
    };
    const GORES: usize = 16;
    const RED: u32 = 0xed4626ff;
    const IVORY: u32 = 0xfff6dfff;
    const NAVY: u32 = 0x24324aff;
    const SEAM: u32 = 0x894132ff;
    const SKIRT: f32 = 1.22;
    // The pressure bulge rises between adjacent seams, with an open spill
    // vent at the crown. Narrow contrasting bands reinforce the vent and hem.
    let cloth = |gore: usize, u: f32, t: f32| {
        let span = TAU / GORES as f32;
        let angle = (gore as f32 + u) * span;
        let (s, c) = (0.105 + (FRAC_PI_2 - 0.105) * t).sin_cos();
        let (bulge, slope) = (u * PI).sin_cos();
        let y = SKIRT + 0.61 * c + 0.035 * bulge * s;
        let r = s * (0.96 + 0.04 * bulge * s);
        // Use both cloth tangents to smooth out the profile while keeping
        // the fold at each seam.
        let along = at(
            angle,
            0.61 * s - 0.035 * bulge * c,
            c * (0.96 + 0.08 * bulge * s),
        );
        let across = add(
            at(angle + FRAC_PI_2, 0., span * r),
            scale(at(angle, -0.035, 0.04 * s), PI * slope * s),
        );
        (at(angle, -y, r), unit(cross(along, across)))
    };
    let rows = [
        0., 0.045, 0.16, 0.28, 0.4, 0.52, 0.64, 0.76, 0.86, 0.91, 0.96, 1.,
    ];
    b.tube([0.; 3], [0., 0.13, 0.], 0.014, NAVY);
    for g in 0..GORES {
        let riser = at(
            (g / 4) as f32 * FRAC_PI_2 + 1.5 * TAU / GORES as f32,
            -0.23,
            0.09,
        );
        if g % 4 == 0 {
            b.tube([0., 0.12, 0.], riser, 0.008, GOLD);
        }
        b.tube(riser, cloth(g, 0., 1.).0, 0.0044, PANEL);
        let ring = |t| [0., 0.035, 0.25, 0.5, 0.75, 1.].map(|u| cloth(g, u, t));
        let mut a = ring(0.);
        for pair in rows.windows(2) {
            let [top, bottom] = [pair[0], pair[1]];
            let next = ring(bottom);
            let base = if top == 0. || top == 0.91 {
                NAVY
            } else if top == 0.96 {
                GOLD
            } else if g % 4 < 2 {
                RED
            } else {
                IVORY
            };
            for j in 0..a.len() - 1 {
                let color = if j == 0 {
                    crate::draw::mix(base, SEAM, 0.47)
                } else {
                    base
                };
                for (position, normal) in [a[j], next[j], a[j + 1], next[j + 1]] {
                    b.vertex(position, normal, color);
                }
                b.join(true, true);
            }
            a = next;
        }
    }
    first..b.out.indices.len() as u32
}

// When the observer sees only detached hardware, the first mesh still
// uses the passive pose layout. No cockpit, fin hinges or bell controls.
enum Hull {
    Primary(Option<usize>),
    Flight(Option<usize>),
    Detached,
}

fn generate(
    out: &mut Mesh,
    instances: &[Instance],
    deployed: bool,
    (damage, folds): (&[u8], &[PartCrush]),
    hull: Hull,
    mut assembly: Option<&mut AssemblyCache>,
) {
    let (primary, cockpit, legs) = match hull {
        Hull::Primary(slot) => (true, slot, 0),
        Hull::Flight(slot) => (true, slot, leg_pose_count(instances)),
        Hull::Detached => (false, None, leg_pose_count(instances)),
    };
    if primary {
        out.gimbals.clear();
    }
    // Keep the center engine's four unindexed hinge records in the same buffer
    // as the neutral blades. The vertex shader reads them by station, so a
    // tilted engine still turns about its own bearings.
    if primary
        && let Some(engine) = instances
            .iter()
            .find(|v| v.exposed && v.column == 0 && !v.floating && v.part.spec().fins)
    {
        let transform = engine.transform();
        let pivot = transform.point([
            0.,
            1.05 * Spec::FIN_HEIGHT_SCALE as f32 - engine.height(),
            0.,
        ]);
        for station in 0..4 {
            let angle = FRAC_PI_4 + station as f32 * FRAC_PI_2;
            out.vertices.push(Vertex {
                pos: pivot,
                normal: transform.direction(at(angle, 0., 1.)),
                color: 0,
                part: 0,
                logical: engine.index as u32,
                slot: 0,
            });
        }
    }
    // Symmetry copies share a pick ID, but damage follows the physical slot.
    debug_assert!(folds.is_empty() || folds.len() == instances.len());
    debug_assert!(damage.is_empty() || damage.len() == instances.len());
    // Flight appends legs, rotors, ailerons and bells in order. The tunnel
    // only needs ailerons. Detached hulls keep their trailing edges neutral.
    let live = !damage.is_empty();
    let mut ring = instances.len();
    let mut rotor = ring + legs;
    let mut flap = rotor;
    let mut flaps = 0;
    if live && primary {
        for v in instances {
            flap += usize::from(has_rotor(v));
            flaps += usize::from(v.wing.is_some_and(|w| w.control == WingControl::Aileron));
        }
    }
    let bells_start = flap + flaps;
    for (slot, instance) in instances.iter().enumerate() {
        let wear = damage.get(slot).copied().unwrap_or(0);
        let destroyed = wear == 100;
        let fold = folds.get(slot).copied().unwrap_or_default();
        let bell = if primary && instance.part.spec().gimbal_degrees > 0. && !instance.floating {
            if live {
                out.bell_tag(slot, *instance, fold, bells_start)
            } else {
                // The builder keeps the fitting neutral and excludes it
                // from strut placement, even in a cached span.
                GIMBAL | slot as u32
            }
        } else {
            0
        };
        let flap_tag = if instance
            .wing
            .is_some_and(|w| w.control == WingControl::Aileron)
            && !instance.floating
        {
            let pose = if primary { flap } else { slot };
            flap += 1;
            GIMBAL | pose as u32
        } else {
            0
        };
        let part = instance.part;
        let start = out.vertices.len();
        let first_index = out.indices.len();
        if assembly
            .as_deref_mut()
            .is_some_and(|cache| cache.reuse(out, slot, instances, flap_tag))
        {
            continue;
        }
        let mut b = Builder {
            out,
            origin: [0.; 3],
            part: u32::from(instance.floating) << 28,
            sides: 48,
        };
        let spec = instance.hardware();
        let r = spec.width * 0.5;
        let h = spec.height;
        let crush = fold.axial;
        let rim = h - crush;
        match spec.profile {
            _ if matches!(
                part,
                Part::DrumCell
                    | Part::CellBank
                    | Part::BrickCell
                    | Part::GyroMini
                    | Part::GyroHeavy
                    | Part::GyroPod
            ) =>
            {
                b.power_unit(part, spec.width, h, spec.mount_depth)
            }
            _ if matches!(
                part,
                Part::TileSolar | Part::StripSolar | Part::FolioSolar | Part::FanSolar
            ) =>
            {
                b.solar_leaves(part, h, spec.mount_depth, instance.deployed)
            }
            _ if part == Part::CupolaCab => b.observation(r, h),
            _ if part == Part::Tandem => {
                b.swift_cockpit(r, h);
                for depth in [0.37 * h, 0.59 * h] {
                    b.block(0., depth, 0.985 * r, [0.63 * r, 0.016 * h, 0.05 * r], IRON);
                }
            }
            _ if part.bay() => b.clamshell(*instance),
            _ if part == Part::HeatShield => b.heat_shield(r, h),
            _ if part == Part::Lattice => {
                b.lattice(spec.top_width * 0.5, spec.bottom_width * 0.5, rim)
            }
            _ if part == Part::Girder => b.girder(spec.width, h, spec.mount_depth),
            _ if part == Part::Deck => b.deck(spec.width, h, spec.mount_depth),
            _ if part == Part::LandingSkid => b.skid(spec.width, h, spec.mount_depth),
            _ if part == Part::TrimBlock => b.trim_block(spec.width, h, spec.mount_depth),
            _ if part == Part::UnionPort => {
                b.docking_ring(&spec);
                let scale = spec.width / part.spec().width;
                for v in &mut b.out.vertices[start..] {
                    v.pos[0] *= scale;
                    v.pos[2] *= scale;
                    v.normal = unit([v.normal[0], v.normal[1] * scale, v.normal[2]]);
                }
            }
            _ if part == Part::Fairing => {
                b.fairing_ring(r);
                if let Some(fairing) = instance.fairing {
                    for panel in 0..fairing.sides {
                        b.fairing_leaf(fairing, panel, None);
                    }
                }
            }
            _ if !spec.model.is_empty() => {
                if !b.out.imports.append(
                    &spec.model,
                    &mut b.out.vertices,
                    &mut b.out.indices,
                    b.part,
                    h,
                    wear,
                ) {
                    // Keep a visible, selectable hull even if the user has
                    // removed a locally converted model since startup.
                    b.lathe(&[(0., 0., IRON), (0., r, PANEL), (h, r, IRON), (h, 0., 0)]);
                }
            }
            Profile::Jet => {
                b.sides = 16;
                let shoulder = spec.jet_shoulder();
                b.thruster_mount(part, r, shoulder);
                b.part |= bell;
                b.origin[1] = -shoulder;
                b.small_bell(part, rim - shoulder, r * 0.63, crush);
            }
            Profile::Booster => {
                b.sides = 32;
                b.origin = [fold.inset[0], 0., fold.inset[1]];
                b.booster(
                    fold,
                    part,
                    [spec.width, h],
                    instance.capped,
                    !instance.exposed,
                );
                if instance.exposed {
                    let shell = spec.booster_shell();
                    b.part |= bell;
                    b.origin[1] = -shell[7][0];
                    b.small_bell(part, rim - shell[7][0], shell[8][1] - fold.radial(), crush);
                }
            }
            Profile::Engine { .. } if spec.ion_kw > 0. && instance.exposed => {
                b.ion_grid(r, spec.nozzles().shoulder, instance.bell_radius(), rim);
            }
            Profile::Engine { .. }
                if instance.exposed
                    && let Some(prop) = spec.prop_installation() =>
            {
                let tag = if has_rotor(instance) {
                    let pose = if live { rotor } else { slot };
                    rotor += 1;
                    GIMBAL | pose as u32
                } else {
                    0
                };
                if prop.tractor {
                    b.wren_cowl(prop, wren::round_socket(instances, slot));
                    b.tractor(prop, tag, live);
                } else {
                    b.turboprop(0.5 * prop.diameter_m as f32, tag);
                }
            }
            Profile::Engine { .. }
                if instance.exposed && spec.airbreathing && crate::air_power::high_speed(&spec) =>
            {
                b.combustor(part, r, rim);
            }
            Profile::Engine { .. } if spec.airbreathing && instance.exposed => {
                b.turbine(r, rim, part);
            }
            Profile::Engine { .. } if instance.exposed => {
                let shoulder = spec.nozzles().shoulder;
                b.origin = [fold.inset[0], 0., fold.inset[1]];
                b.thrust_frame(part, r - fold.radial(), shoulder);
                b.pressed_skin(start, fold, shoulder);
                b.origin = [0.; 3];
                if spec.fins && instance.column == 0 {
                    b.control_fins(h, primary, fold);
                }
                b.sides = if spec.nozzles().count > 2 { 24 } else { 48 };
                let fixed = b.part;
                for (i, [x, z]) in instance.bell_centers().enumerate() {
                    if bell != 0 {
                        b.part = fixed | if live { bell + i as u32 } else { bell };
                    }
                    b.origin = [x, -shoulder, z];
                    b.liquid_engine(*instance, rim - shoulder, crush);
                }
            }
            Profile::Engine { .. } => {
                b.origin = [fold.inset[0], 0., fold.inset[1]];
                b.shroud(r - fold.radial(), h);
                b.pressed_skin(start, fold, h);
            }
            Profile::Nose { .. } if part.cone() && part != Part::NeedleNose => {
                b.cone(part, spec.contour(&mut [[0.; 2]; 9]))
            }
            Profile::Nose { .. } if part.docking_port() => b.docking_ring(&spec),
            Profile::Nose { .. } => {
                let mut scratch = [[0.; 2]; 9];
                let shell = spec.contour(&mut scratch);
                if part == Part::NeedleNose {
                    b.sides = 24;
                }
                b.lathe(&[(0., 0., STEEL), (0., shell[0][1], HULL)]);
                for edge in shell.windows(2) {
                    let [[d, a], [end, r]] = [edge[0], edge[1]];
                    let color = if a != r {
                        HULL
                    } else if part == Part::Spike {
                        GOLD
                    } else {
                        PANEL
                    };
                    b.lathe(&[(d, a, color), (end, r, 0)]);
                }
                b.lathe(&[(h, r, IRON), (h, 0., 0)]);
            }
            Profile::Pod => {
                b.capsule(cockpit == Some(slot), fold, spec.crush_depth);
                b.origin = [fold.inset[0], 0., fold.inset[1]];
                b.pressed_skin(start, fold, h);
            }
            Profile::Legs => {
                b.legs(part, r, h, deployed, destroyed, (legs > 0).then_some(ring));
                ring += 8;
            }
            Profile::Tank { banded } => {
                if fold.section != ShellSection::Whole {
                    b.origin = [fold.inset[0], 0., fold.inset[1]];
                    b.torn_tank(
                        r - fold.radial(),
                        rim,
                        rim * spec.split_station(fold.radial()) as f32,
                        fold.section == ShellSection::Fore,
                        banded,
                    );
                } else if part == Part::SparFuselage && fold.axial == 0. && fold.radial() == 0. {
                    b.spar_fuselage(r, rim);
                } else if part == Part::LunarDescentPlatformTank
                    && fold.axial == 0.
                    && fold.radial() == 0.
                {
                    b.eagle_deck(r, rim);
                } else {
                    b.tank(r, rim, banded, fold, 2.399963 * instance.index as f32);
                }
                if spec.tapered() {
                    taper_tank(&mut b.out.vertices[start..], &spec, fold);
                }
            }
            Profile::Separator => match instance.separator {
                Some(ring) => b.adjustable_separator(r, h, ring),
                None => b.stack_decoupler(r, h),
            },
            Profile::Adapter { .. } => b.adapter(&spec, fold.section),
            Profile::Rail if spec.ejection_energy > 0. => {
                // Leave the white bands raised on all four sides, including
                // the red launch face (+Z). They define the mounting depth.
                let d = spec.mount_depth;
                b.block(
                    0.,
                    h * 0.5,
                    -0.05 * d,
                    [spec.width * 0.94, h, d * 0.84],
                    INK,
                );
                b.block(
                    0.,
                    h * 0.5,
                    0.41 * d,
                    [spec.width * 0.76, h * 0.86, 0.12 * d],
                    0xe74b35ff,
                );
                for y in [0.18, 0.82] {
                    b.block(0., h * y, 0., [spec.width, h * 0.09, d], HULL);
                }
            }
            Profile::Rail => b.radial_decoupler(spec.width, h, spec.mount_depth),
            Profile::Module { .. } if part == Part::EagleCommand => b.eagle_cabin(h),
            Profile::Module { .. } if part.natural() => b.stone(r, h),
            Profile::Module { .. }
                if spec.intake_kg_s > 0. && crate::air_power::high_speed(&spec) =>
            {
                b.compression_inlet(part, r, h);
            }
            Profile::Module { .. } if spec.intake_kg_s > 0. => b.intake(r, h, part == Part::SDuct),
            Profile::Module { .. } if part == Part::Slew => b.slew_housing(r, h),
            Profile::Module { .. } if part == Part::Elbow => b.elbow_housing(r, h),
            Profile::Module { .. } if part == Part::Ram => b.ram_housing(r, h),
            Profile::Module { .. } if part == Part::SwiftCockpit => b.swift_cockpit(r, h),
            Profile::Module { .. } if part == Part::WrenCabin => {
                b.wren_cabin(r, h, wren::round_socket(instances, slot))
            }
            Profile::Module { .. } if instance.wing.is_some() => {
                let wing = instance.wing.unwrap();
                b.lifting_panel(wing, flap_tag);
            }
            Profile::Module { .. } if spec.runway_wheel => {
                // Contact removes the complete moving assembly at failure.
                if !destroyed || !part.retractable_wheel() {
                    b.undercarriage(&spec, part.retractable_wheel());
                }
            }
            Profile::Module { .. } if part == Part::Turret => {
                // The swivel and elevation drives share a ball bearing.
                // A gold muzzle collar and dark bore mark the firing end.
                b.lathe(&[
                    (0.15, 0., BLACK),
                    (0., 0.073, BLACK),
                    (0., 0.13, GOLD),
                    (0.046, 0.13, INK),
                    (0.12, 0.13, STEEL),
                    (0.12, 0.102, STEEL),
                    (0.30, 0.102, IRON),
                    (0.30, 0.124, IRON),
                    (0.39, 0.124, INK),
                    (0.39, 0., BLACK),
                ]);
                let mid = 0.5 * h;
                for i in -8i32..8 {
                    let edge = |j: i32| {
                        let (s, c) = (j as f32 * TAU / 32.).sin_cos();
                        (mid + r * s, r * c.max(0.))
                    };
                    let (a, x) = edge(i);
                    let (z, y) = edge(i + 1);
                    let paint = match i {
                        -8..=-6 | 5.. => INK,
                        -5 | 4 => GOLD,
                        -1 | 0 => IRON,
                        _ => HULL,
                    };
                    b.strip((a, x, 0., TAU, paint), (z, y, 0., TAU, paint), b.sides);
                }
                for sign in [-1., 1.] {
                    b.block(sign * FRAC_PI_2, mid, r - 0.01, [0.22, 0.2, 0.065], IRON);
                    b.block(sign * FRAC_PI_2, mid, r + 0.025, [0.13, 0.06, 0.012], GOLD);
                }
            }
            Profile::Module { .. } if part == Part::Cannon => {
                // Local +Y fires forward, independent of the radial station.
                b.block(0., 0.65 * h, -0.11, [0.37, 0.68 * h, 0.26], STEEL);
                b.block(0., 0.71 * h, 0., [2. * r, 0.58 * h, 0.43], INK);
                for i in 0..6 {
                    b.block(
                        0.,
                        (0.5 + 0.078 * i as f32) * h,
                        0.223,
                        [0.33, 0.044, 0.034],
                        if i == 0 { GOLD } else { IRON },
                    );
                }
                b.lathe(&[
                    (0.16, 0., BLACK),
                    (0., 0.076, BLACK),
                    (0., 0.13, STEEL),
                    (0.14, 0.13, IRON),
                    (0.14, 0.108, STEEL),
                    (0.46, 0.108, STEEL),
                    (0.47, 0.153, INK),
                    (0.55, 0.153, GOLD),
                    (0.55, 0.172, IRON),
                    (0.68, 0.172, STEEL),
                ]);
            }
            Profile::Module { .. } if part == Part::Ballast => {
                b.lathe(&[
                    (0., 0., IRON),
                    (0., 0.8 * r, STEEL),
                    (0.14 * h, r, STEEL),
                    (0.39 * h, r, GOLD),
                    (0.61 * h, r, INK),
                    (0.86 * h, r, STEEL),
                    (h, 0.8 * r, IRON),
                    (h, 0., BLACK),
                ]);
            }
            Profile::Module { radial } => {
                if instance.part == Part::Nova {
                    let d = spec.mount_depth;
                    b.block(0., 0.5 * h, -0.1 * d, [1.9 * r, h, 0.8 * d], INK);
                    b.block(0., 0.5 * h, 0.325 * d, [1.65 * r, 0.8 * h, 0.12 * d], IRON);
                    for i in [-1., 1.] {
                        b.block(
                            0.,
                            (0.5 + 0.34 * i) * h,
                            0.,
                            [2. * r, 0.12 * h, d],
                            0xd73924ff,
                        );
                    }
                    for t in [0.39, 0.5, 0.61] {
                        b.block(0., t * h, 0.43 * d, [0.9 * r, 0.056 * h, 0.14 * d], GOLD);
                    }
                } else if spec.burst_energy > 0. {
                    let d = spec.mount_depth;
                    // Raised orange bars flank the white timer mark.
                    b.block(0., 0.5 * h, -0.08 * d, [2. * r, h, 0.84 * d], INK);
                    for y in [0.2, 0.8] {
                        b.block(
                            0.,
                            y * h,
                            0.42 * d,
                            [1.78 * r, 0.18 * h, 0.16 * d],
                            0xff812eff,
                        );
                    }
                    b.block(0., 0.5 * h, 0.42 * d, [0.36 * r, 0.23 * h, 0.16 * d], HULL);
                } else if spec.beam_energy > 0. {
                    let d = spec.mount_depth;
                    b.block(0., 0.5 * h, -0.1 * d, [2. * r, h, 0.8 * d], STEEL);
                    b.block(0., 0.5 * h, 0.35 * d, [1.75 * r, 0.72 * h, 0.1 * d], INK);
                    b.block(
                        0.,
                        0.5 * h,
                        0.425 * d,
                        [1.28 * r, 0.52 * h, 0.05 * d],
                        0x22ade1ff,
                    );
                    b.block(
                        0.,
                        0.5 * h,
                        0.475 * d,
                        [0.84 * r, 0.34 * h, 0.05 * d],
                        0xdafbffff,
                    );
                } else if spec.chute_area > 0. && radial {
                    let d = spec.mount_depth;
                    b.block(0., h * 0.5, 0., [2. * r, h, d], IRON);
                    b.block(0., h * 0.48, d * 0.45, [1.84 * r, 0.88 * h, 0.26 * d], HULL);
                    for step in [0.24, 0.72] {
                        b.block(
                            0.,
                            h * step,
                            d * 0.58,
                            [1.86 * r, 0.12 * h, 0.09 * d],
                            0xed4626ff,
                        );
                    }
                    b.block(0., h * 0.48, d * 0.6, [0.64 * r, 0.15 * h, 0.08 * d], GOLD);
                } else if spec.chute_area > 0. {
                    b.lathe(&[
                        (0., 0., HULL),
                        (0., 0.35 * r, HULL),
                        (0.22 * h, 0.78 * r, 0xed4626ff),
                        (0.50 * h, 0.94 * r, PANEL),
                        (0.78 * h, r, IRON),
                        (0.91 * h, r, GOLD),
                        (h, r, IRON),
                        (h, 0., 0),
                    ]);
                } else if radial && spec.solar > 0. && spec.mount_depth > 2. * r {
                    // Keep the broad cell face on the plate when the
                    // decorative exterior is absent or damaged.
                    let span = spec.mount_depth;
                    let backing = b.out.vertices.len();
                    b.block(0., h * 0.5, 0., [1.9 * r, h, span], STEEL);
                    for v in &mut b.out.vertices[backing..] {
                        v.pos[0] -= 0.05 * r;
                    }
                    for row in 0..4 {
                        for col in 0..8 {
                            let start = b.out.vertices.len();
                            b.block(
                                0.,
                                h * (row as f32 + 0.5) / 4.,
                                span * ((col as f32 + 0.5) / 8. - 0.5),
                                [0.1 * r, 0.234 * h, 0.12 * span],
                                if (row + col) % 3 == 0 {
                                    0x214fa1ff
                                } else {
                                    0x162f73ff
                                },
                            );
                            for v in &mut b.out.vertices[start..] {
                                v.pos[0] += 0.95 * r;
                            }
                        }
                    }
                } else if radial {
                    let d = spec.mount_depth;
                    b.block(0., h * 0.5, 0., [2. * r, h, d], STEEL);
                    for i in 0..4 {
                        for j in 0..9 {
                            let start = b.out.vertices.len();
                            let cell = if (i + j) % 3 == 0 {
                                0x214fa1ff
                            } else {
                                0x162f73ff
                            };
                            b.block(
                                0.,
                                h * (j as f32 + 0.5) / 9.,
                                d * 0.5,
                                [r * 0.44, h * 0.098, 0.012],
                                cell,
                            );
                            for v in &mut b.out.vertices[start..] {
                                v.pos[0] += (i as f32 - 1.5) * 0.49 * r;
                            }
                        }
                    }
                } else {
                    let accent = if spec.probe {
                        GOLD
                    } else if spec.torque > 0. {
                        COPPER
                    } else if spec.generator > 0. {
                        IRON
                    } else if spec.crew > 0 {
                        HULL
                    } else {
                        0x73bc99ff
                    };
                    b.lathe(&[
                        (0., 0., IRON),
                        (0., 0.92 * r, STEEL),
                        (h * 0.12, r, INK),
                        (h * 0.23, r, accent),
                        (h * 0.77, r, IRON),
                        (h * 0.88, r, STEEL),
                        (h, 0.92 * r, IRON),
                        (h, 0., 0),
                    ]);
                    for i in 0..12 {
                        let angle = i as f32 * TAU / 12.;
                        if spec.crew > 0 && i % 2 == 0 {
                            b.block(angle, 0.46 * h, r, [0.42, 0.58, 0.035], INK);
                            b.block(angle, 0.46 * h, r + 0.02, [0.33, 0.48, 0.025], 0x377fa4ff);
                        } else {
                            b.block(
                                angle,
                                0.5 * h,
                                r,
                                [0.085, 0.72 * h, 0.024],
                                if i % 3 == 0 { HULL } else { IRON },
                            );
                        }
                    }
                    if spec.probe {
                        b.block(0., h * 0.5, r, [0.34, 0.23, 0.07], INK);
                        b.block(0., h * 0.5, r + 0.04, [0.2, 0.07, 0.015], 0x6fffcaff);
                    }
                }
            }
        }
        if !folds.is_empty() {
            let base = if matches!(spec.profile, Profile::Pod) {
                h
            } else {
                rim
            };
            Collar::fit(
                Collar::pair(instances, folds, slot),
                &mut out.vertices[start..],
                base,
            );
        }
        let transform = instance.transform();
        if destroyed && let Some(scale) = spec.failed_rail_scale() {
            // Local Z spans the mounting gap, even on a rotated rail.
            // Transform the normals by the inverse transpose.
            for v in &mut out.vertices[start..] {
                v.pos[2] *= scale;
                v.normal[2] /= scale;
                v.normal = unit(v.normal);
            }
        }
        let severity = f32::from(wear) * 0.01;
        for v in &mut out.vertices[start..] {
            v.logical = instance.index as u32;
            v.slot = slot as u32;
            if wear != 0 && v.part & imported::TEXTURED == 0 {
                // Fade discolored metal into soot near the lower edge.
                let [x, y, z] = v.pos;
                let edge = (-y / rim + 0.12 * x - 0.17 * z).clamp(0., 1.);
                let stain = crate::draw::mix(0x9c5732ff, 0x211b1aff, edge * edge);
                v.color = crate::draw::mix(v.color, stain, severity * (0.36 + 0.56 * edge));
            }
            v.normal = transform.normal(v.normal);
            v.pos = transform.point(v.pos);
        }
        if let Some(cache) = assembly.as_deref_mut() {
            cache.record(out, start, first_index);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::craft::stock::{Booster, Engine, Main, Radial};

    #[test]
    fn detached_hull_can_be_first_in_an_empty_scene() {
        let mut mesh = Mesh::default();
        let instance = Instance {
            part: Engine,
            exposed: true,
            ..astral_explorers::craft::Craft::default()
                .check()
                .instances()[0]
        };
        let append = |mesh: &mut Mesh| append_debris(mesh, &[instance], &[0], &[], &[]);
        let first = append(&mut mesh);
        let count = mesh.vertices.len();
        assert!(first > 0 && mesh.gimbals.is_empty());
        assert_eq!(append(&mut mesh), 2 * first);
        assert_eq!(mesh.vertices[..count], mesh.vertices[count..]);
    }

    #[test]
    fn stack_separator_mesh_stays_within_both_socket_planes() {
        use astral_explorers::craft::Craft;
        let mut mesh = Mesh::default();
        for (diameter, charge, gauge) in [(0.2, 0, 50), (1.905, 20, 100), (15., 500, 200)] {
            let text = format!("KSP21 0 0 ~0305a[{diameter}:{charge}:{gauge}]");
            let report = Craft::decode(&text).unwrap().check();
            build(&mut mesh, report.instances(), false, &[], &[], None);
            let h = report.instances()[0].height();
            for v in &mesh.vertices {
                assert!((-h..=0.).contains(&v.pos[1]));
                assert!(v.pos[0].hypot(v.pos[2]) <= diameter * 0.5 + 1e-6);
                assert!(v.normal.into_iter().all(f32::is_finite));
            }
            for y in [0., -h] {
                assert!(
                    mesh.vertices.iter().any(|v| v.pos[1] == y
                        && (v.pos[0].hypot(v.pos[2]) - diameter * 0.5).abs() < 1e-6)
                );
            }
            assert_eq!(mesh.vertices.iter().any(|v| v.color == GOLD), charge != 0);
        }
    }

    #[test]
    fn inline_case_seats_on_both_faces_until_the_separator_drops() {
        let c = astral_explorers::craft::Craft::decode(
            "KSP15 0 AaBa[1.25:3.03:2:M]~01A5a[3.03:3.03:5:M]EaFa",
        )
        .unwrap();
        let report = c.check();
        let mut mesh = Mesh::default();
        for row in [0, 1] {
            let instance = report.groups[row].instances[2];
            assert!(instance.capped);
            assert_eq!(instance.exposed, row == 0);
            build(&mut mesh, &[instance], false, &[0], &[], None);
            let radius_at = |depth: f32| {
                mesh.vertices
                    .iter()
                    .filter(|v| (-v.pos[1] - instance.depth - depth).abs() < 2e-5)
                    .map(|v| v.pos[0].hypot(v.pos[2]))
                    .fold(0_f32, f32::max)
            };
            let radius = instance.width() / 2.;
            assert!((radius_at(0.) - radius).abs() < 1e-5);
            let exit = radius_at(instance.height());
            if row == 0 {
                assert!(exit > radius * 0.5 && exit < radius * 0.9, "{exit}");
            } else {
                assert!((exit - radius).abs() < 1e-5);
            }
        }
    }

    #[test]
    fn spike_mesh_has_a_sharp_forward_tip_and_a_full_width_tail() {
        let mut craft = astral_explorers::craft::Craft::empty();
        craft.insert(Part::Spike, 0).unwrap();
        let mut mesh = Mesh::default();
        build(&mut mesh, craft.check().instances(), false, &[], &[], None);
        let spec = Part::Spike.spec();
        let radius = |depth: f32| {
            mesh.vertices
                .iter()
                .filter(|v| (v.pos[1] + depth).abs() < 1e-6)
                .map(|v| v.pos[0].hypot(v.pos[2]))
                .reduce(f32::max)
                .unwrap()
        };
        assert!(spec.height > 4. * spec.width);
        assert!(radius(0.) < 0.001);
        assert!((radius(spec.height) - 0.5 * spec.width).abs() < 1e-6);
        for &[depth, r] in &spec.wall_profile {
            assert!((radius(depth) - r).abs() < 1e-6);
        }
    }

    #[test]
    fn stock_shells_reach_their_sockets_and_motor_rims() {
        use astral_explorers::craft::{Craft, Part};
        let template = Craft::default().check().instances()[0];
        let mut mesh = Mesh::default();
        for part in [
            Part::Capsule,
            Part::Tank,
            Part::Gear,
            Engine,
            Part::Split,
            Part::Adapter,
            Part::Core,
            Main,
            Booster,
            Part::Jet,
            Part::Slew,
            Part::Elbow,
            Part::Ram,
        ] {
            let instance = Instance {
                part,
                exposed: true,
                ..template
            };
            // Inspect the gear ring alone, without the articulated outriggers.
            let wear = if part == Part::Gear { 100 } else { 0 };
            build(&mut mesh, &[instance], false, &[wear], &[], None);
            let spec = part.spec();
            let depths = mesh.vertices.iter().map(|v| -v.pos[1]);
            let top = depths.clone().fold(f32::INFINITY, f32::min);
            let bottom = depths.fold(f32::NEG_INFINITY, f32::max);
            assert!(top.abs() < 1e-5, "{part:?} top {top}");
            assert!(
                (bottom - spec.height).abs() < 1e-5,
                "{part:?} bottom {bottom}"
            );
            assert!(
                mesh.vertices
                    .iter()
                    .all(|v| v.normal.into_iter().all(f32::is_finite))
            );
            assert!(
                mesh.vertices
                    .iter()
                    .any(|v| (v.pos[0].hypot(v.pos[2]) - spec.width * 0.5).abs() < 1e-5),
                "{part:?}"
            );
        }
    }

    #[test]
    fn robotics_housings_stay_inside_their_socket_envelopes() {
        use astral_explorers::craft::{Craft, Part};
        let template = Craft::default().check().instances()[0];
        let mut mesh = Mesh::default();
        let mut counts = Vec::new();
        for part in [Part::Slew, Part::Elbow, Part::Ram] {
            let instance = Instance {
                part,
                exposed: true,
                ..template
            };
            build(&mut mesh, &[instance], false, &[], &[], None);
            let spec = part.spec();
            assert!(
                mesh.vertices.iter().all(|v| {
                    let [x, y, z] = v.pos;
                    x.hypot(z) <= spec.width * 0.5 + 1e-5 && y <= 1e-5 && y >= -spec.height - 1e-5
                }),
                "{part:?} exceeds its socket envelope"
            );
            counts.push(mesh.vertices.len());
        }
        assert_ne!(counts[0], counts[1]);
        assert_ne!(counts[1], counts[2]);
    }

    #[test]
    fn tank_shape_keeps_trim_normals_and_two_distinct_end_radii() {
        use astral_explorers::craft::Craft;
        let craft = Craft::decode("KSP15 0 Ba[1:3:5:M]").unwrap();
        let mut mesh = Mesh::default();
        build(&mut mesh, craft.check().instances(), false, &[], &[], None);
        let mut caps = [0_f32; 2];
        for v in &mesh.vertices {
            let [x, y, z] = v.pos;
            assert!((-5.001..=0.001).contains(&y));
            assert!(v.normal.into_iter().all(f32::is_finite));
            for (i, d) in [0., 5.].into_iter().enumerate() {
                if (y + d).abs() < 1e-6 {
                    caps[i] = caps[i].max(x.hypot(z));
                }
            }
        }
        assert!(
            (0.43..0.56).contains(&caps[0]) && (1.41..1.59).contains(&caps[1]),
            "{caps:?}"
        );
    }

    #[test]
    fn dented_skin_tracks_the_struck_side_and_pins_both_collars() {
        let mut mesh = Mesh::default();
        Builder {
            out: &mut mesh,
            origin: [0.; 3],
            part: 0,
            sides: 48,
        }
        .dented_wall(0., 1.8, 0.95, [1., 0.], 0.24);
        let mut dent = [0_f32; 2];
        for v in &mesh.vertices {
            let [x, y, z] = v.pos;
            let displacement = 0.95 - x.hypot(z);
            assert!((-1e-6..0.36).contains(&displacement));
            if y == 0. || y == -1.8 {
                assert!(displacement.abs() < 1e-6);
            }
            if x.abs() > 0.57 {
                let i = usize::from(x > 0.);
                dent[i] = dent[i].max(displacement);
            }
        }
        assert!(dent[0] > 0.22 && dent[1] < 0.025, "{dent:?}");
        for tri in mesh.indices.chunks_exact(3) {
            let [a, b, c] = std::array::from_fn(|i| &mesh.vertices[tri[i] as usize]);
            if a.pos[0] < -0.35 {
                let n = unit(cross(sub(b.pos, a.pos), sub(c.pos, a.pos)));
                assert!(sub(a.normal, n).iter().all(|d| d.abs() < 1e-5));
            }
        }
    }

    #[test]
    fn both_torn_halves_keep_sharp_edges_and_terminate_their_ribs_inside_the_seam() {
        for (radius, band) in [(0.1, 0.014), (0.625, 0.35), (5.03, 4.3)] {
            for fore in [false, true] {
                let mut mesh = Mesh::default();
                let lip = if fore { 5. - band } else { 5. + band };
                Builder {
                    out: &mut mesh,
                    origin: [0.; 3],
                    part: 0,
                    sides: 48,
                }
                .torn_edge([lip, radius], [5., radius], fore);
                let mut metal = 0;
                for v in &mesh.vertices {
                    let [x, y, z] = v.pos;
                    assert!(x.hypot(z) <= radius * 1.16);
                    assert!((y + 5.).abs() <= 1.15 * band);
                    assert!(v.normal.iter().all(|x| x.is_finite()));
                    if v.color == 0xe4c291ff {
                        metal += 1;
                        assert!(x.hypot(z) < 0.97 * radius);
                    }
                }
                assert_eq!(metal, 12 * 8);
            }
        }
    }

    #[test]
    fn crumpling_tank_carries_painted_emblems_into_the_folds() {
        for (axial, inset) in [(1.3, [0.; 2]), (0., [0., -0.24]), (1.3, [0.15, 0.])] {
            let fold = PartCrush {
                axial,
                inset,
                ..Default::default()
            };
            let mut mesh = Mesh::default();
            Builder {
                out: &mut mesh,
                origin: [0.; 3],
                part: 0,
                sides: 48,
            }
            .tank(1.5, 5.8 - axial, true, fold, 0.);
            // The pennant has a gold bar on each face, below the shoulder band.
            let bars = mesh
                .vertices
                .iter()
                .filter(|v| v.color == GOLD && v.pos[1] < -1.5);
            for side in [1., -1.] {
                assert!(bars.clone().any(|v| v.pos[2] * side > 0.5));
            }
            assert!(bars.clone().any(|v| {
                (v.pos[0] - inset[0]).hypot(v.pos[2] - inset[1]) < 1.5 - fold.radial() - 0.01
            }));
        }
    }

    #[test]
    fn short_tanks_keep_trim_between_their_sockets() {
        for (banded, height, axial) in [
            (false, 2., 0.),
            (true, 2., 0.),
            (false, 2., 0.95),
            (true, 2., 1.65),
            (false, 1.075, 2.375),
            (true, 1.675, 4.125),
        ] {
            let mut mesh = Mesh::default();
            Builder {
                out: &mut mesh,
                origin: [0.; 3],
                part: 0,
                sides: 48,
            }
            .tank(
                1.,
                height,
                banded,
                PartCrush {
                    axial,
                    ..PartCrush::default()
                },
                0.,
            );
            assert!(!mesh.indices.is_empty());
            assert!(
                mesh.indices
                    .iter()
                    .all(|&i| (i as usize) < mesh.vertices.len())
            );
            for v in mesh.vertices {
                assert!((-height..=0.).contains(&v.pos[1]));
                assert!(v.normal.into_iter().all(f32::is_finite));
            }
        }
    }

    #[test]
    fn bare_booster_tail_fits_the_casing() {
        let mut mesh = Mesh::default();
        Builder {
            out: &mut mesh,
            origin: [0.; 3],
            part: 0,
            sides: 32,
        }
        .booster(PartCrush::default(), Booster, [1.25, 5.], false, false);
        let tail = mesh
            .vertices
            .iter()
            .filter(|v| v.pos[1] < -4.2 * Spec::BOOSTER_HEIGHT_SCALE);
        assert!(tail.clone().any(|v| v.pos[1] <= -Spec::BOOSTER_SHELL[5][0]));
        let radius = Booster.spec().width * 0.5;
        for v in tail {
            assert!(v.pos[0].hypot(v.pos[2]) <= radius + 1e-5);
        }
    }

    #[test]
    fn radial_decoupler_art_fits_mounting_planes() {
        use astral_explorers::craft::Part;

        for part in [
            Radial,
            Part::SpringRail,
            Part::from_code(699).unwrap(),
            Part::from_code(b'K'.into()).unwrap(),
        ] {
            let spec = part.spec();
            let (w, h, depth) = (spec.width, spec.height, spec.mount_depth);
            let mut mesh = Mesh::default();
            Builder {
                out: &mut mesh,
                origin: [0.; 3],
                part: 0,
                sides: 48,
            }
            .radial_decoupler(w, h, depth);
            let mut back = false;
            let mut front = false;
            for v in &mesh.vertices {
                let [x, y, z] = v.pos;
                assert!(x.abs() <= w * 0.5 + 1e-5, "{part:?}: {x}");
                assert!(y >= -h - 1e-5 && y <= 1e-5, "{part:?}: {y}");
                assert!(z.abs() <= depth * 0.5 + 1e-5, "{part:?}: {z}");
                back |= (z + depth * 0.5).abs() < 1e-5;
                front |= (z - depth * 0.5).abs() < 1e-5;
            }
            assert!(back && front, "{part:?} must reach both mounting planes");
        }
    }

    #[test]
    fn radial_decouplers_have_no_overlapping_coplanar_faces() {
        use astral_explorers::craft::{Craft, Part};

        // Two coplanar convex faces are disjoint if either one has an
        // edge that puts the entire other face outside it. Shared edges
        // are OK, including the slanted edges of the painted stripes.
        fn separated(a: &[Vertex], b: &[Vertex]) -> bool {
            let dot = |a: V, b: V| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
            let n = a[0].normal;
            dot(n, b[0].normal) < 0.999
                || dot(n, sub(a[0].pos, b[0].pos)).abs() > 1e-6
                || (0..4).any(|i| {
                    let p = a[i].pos;
                    let inward = cross(n, sub(a[(i + 1) % 4].pos, p));
                    b.iter().all(|q| dot(inward, sub(q.pos, p)) <= 1e-6)
                })
        }

        let template = Craft::default().check().instances()[0];
        let mut mesh = Mesh::default();
        for part in [
            Radial,
            Part::SpringRail,
            Part::from_code(699).unwrap(),
            Part::from_code(b'K'.into()).unwrap(),
        ] {
            let instance = Instance { part, ..template };
            build(&mut mesh, &[instance], false, &[], &[], None);
            assert!(!mesh.vertices.is_empty());
            let faces = mesh.vertices.chunks_exact(4);
            for (i, a) in faces.clone().enumerate() {
                for b in faces.clone().skip(i + 1) {
                    assert!(
                        separated(a, b) || separated(b, a),
                        "{part:?} overlapping colors {:08x} and {:08x}",
                        a[0].color,
                        b[0].color
                    );
                }
            }
        }
    }

    #[test]
    fn rotated_latch_spans_the_gap_and_follows_its_pick_id() {
        let latch = Instance {
            index: 7,
            part: Radial,
            wing: None,
            tank: None,
            engine: None,
            fairing: None,
            separator: None,
            gimbal_limit: 100,
            x: 1.87,
            z: 0.,
            depth: 4.,
            angle: FRAC_PI_2,
            capped: false,
            shroud_width: 0.,
            exposed: true,
            firing: false,
            column: 1,
            pose: Default::default(),
            mount: None,
            deployed: false,
            floating: false,
        };
        let mut mesh = Mesh::default();
        build(&mut mesh, &[latch], false, &[], &[], None);
        assert!(mesh.vertices.iter().all(|v| v.logical == 7));
        for (axis, min, max) in [(0, 1.70, 2.04), (1, -5.60, -4.), (2, -0.29, 0.29)] {
            let values = mesh.vertices.iter().map(|v| v.pos[axis]);
            assert!((values.clone().fold(f32::INFINITY, f32::min) - min).abs() < 1e-5);
            assert!((values.fold(f32::NEG_INFINITY, f32::max) - max).abs() < 1e-5);
        }
        build(&mut mesh, &[latch], false, &[100], &[], None);
        let x = mesh.vertices.iter().map(|v| v.pos[0]);
        assert!((x.clone().fold(f32::INFINITY, f32::min) - 1.76).abs() < 1e-5);
        assert!((x.fold(f32::NEG_INFINITY, f32::max) - 1.98).abs() < 1e-5);
    }

    #[test]
    fn swept_wings_reach_the_configured_tip_without_collapsed_faces() {
        use astral_explorers::craft::{Part, Wing};
        for (sweep_deg, root_cm, tip_cm, movable) in [
            (60, 20, 0, true),
            (-30, 120, 1, false),
            (15, 120, 280, true),
        ] {
            let wing = Wing {
                span_cm: 350,
                root_cm,
                tip_cm,
                sweep_deg,
                control: if movable {
                    WingControl::Movable
                } else {
                    WingControl::Fixed
                },
                ..Wing::for_preset(Part::Wing).unwrap()
            };
            let mut mesh = Mesh::default();
            Builder {
                out: &mut mesh,
                origin: [0.; 3],
                part: 0,
                sides: 48,
            }
            .lifting_panel(wing, 0);
            let mut fore = f32::NEG_INFINITY;
            let mut aft = f32::INFINITY;
            let (min, max) = wing.limits();
            for v in &mesh.vertices {
                assert!(v.normal.into_iter().all(f32::is_finite));
                let depth = -v.pos[1] - 0.5 * wing.root() as f32;
                assert!((min - 1e-5..=max + 1e-5).contains(&depth));
                if v.pos[2] == 0.5 * wing.span() as f32 {
                    fore = fore.max(v.pos[1]);
                    aft = aft.min(v.pos[1]);
                    if tip_cm == 0 {
                        assert_eq!(v.pos[0], 0.);
                    }
                }
            }
            let center = -0.5 * wing.root() as f32 - wing.sweep_offset() as f32;
            assert!((fore - center - 0.5 * wing.tip() as f32).abs() < 1e-5);
            assert!((aft - center + 0.5 * wing.tip() as f32).abs() < 1e-5);
            for &[i, j, k] in mesh.indices.as_chunks::<3>().0 {
                let [a, b, c] = [i, j, k].map(|i| mesh.vertices[i as usize].pos);
                assert_ne!(cross(sub(b, a), sub(c, a)), [0.; 3]);
            }
        }
    }

    #[test]
    fn custom_engine_bells_and_exits_match_the_designed_profile() {
        let template = astral_explorers::craft::Craft::default()
            .check()
            .instances()[0];
        let mut mesh = Mesh::default();
        for (part, count) in [
            (Engine, 1),
            (Main, 3),
            (Part::FiveF1, 5),
            (Part::TwinRL10, 2),
            (Part::NineRutherford, 9),
            (Part::NineMerlin, 9),
        ] {
            let design = EngineDesign::for_part(part).unwrap();
            let motor = Instance {
                part,
                engine: Some(design),
                fairing: None,
                exposed: true,
                ..template
            };
            for axial in [0., motor.hardware().crush_depth] {
                let folds = [PartCrush {
                    axial,
                    ..Default::default()
                }];
                build(&mut mesh, &[motor], false, &[0], &folds, None);
                assert_eq!(mesh.gimbals.len(), count);
                assert!(
                    mesh.vertices
                        .iter()
                        .all(|v| v.normal.into_iter().all(f32::is_finite))
                );
                let rim = motor.height() - axial;
                let mut i = 0;
                each_bell(0, motor, folds[0], |bell, center, exit_radius| {
                    let retained = &mesh.gimbals[i];
                    assert_eq!(bell.fixed, retained.fixed);
                    assert_eq!(bell.slot, retained.slot);
                    assert_eq!(bell.axis, retained.axis);
                    assert_eq!(bell.pivot, retained.pivot);
                    assert!((center.y + f64::from(rim)).abs() < 1e-5);
                    assert_eq!(center.x, bell.pivot.x);
                    assert_eq!(center.z, bell.pivot.z);
                    let tag = GIMBAL | (1 + i as u32);
                    let radius = |depth: f32| {
                        mesh.vertices
                            .iter()
                            .filter(|v| v.part == tag && (v.pos[1] + depth).abs() < 1e-5)
                            .map(|v| (v.pos[0] - center.x as f32).hypot(v.pos[2] - center.z as f32))
                            .fold(0., f32::max)
                    };
                    let exit = design.exit_radius(part) as f32;
                    assert!((exit_radius - exit).abs() < 1e-5);
                    assert!((radius(rim) - exit).abs() < 1e-5);
                    if axial == 0. {
                        for t in [0., 0.5] {
                            let d = rim - (design.length(part) * (1. - t)) as f32;
                            let r = design.radius_at(part, t) as f32;
                            // A pipe or hoop may stand proud of the wall.
                            // Check the full ring of skin vertices inside it.
                            let stations = mesh.vertices.iter().filter(|v| {
                                let [x, y, z] = v.pos;
                                v.part == tag
                                    && (y + d).abs() < 1e-5
                                    && ((x - center.x as f32).hypot(z - center.z as f32) - r).abs()
                                        < 1e-5
                            });
                            assert!(stations.count() >= 24, "{part:?} at {t}");
                        }
                    }
                    i += 1;
                });
                assert_eq!(i, count);
            }
        }
    }

    #[test]
    fn stock_bell_exits_follow_displaced_and_crushed_hardware() {
        let motor = |index, part, depth| Instance {
            index,
            part,
            wing: None,
            tank: None,
            engine: None,
            fairing: None,
            separator: None,
            gimbal_limit: 100,
            depth,
            firing: true,
            x: 0.,
            z: 0.,
            angle: 0.,
            capped: false,
            shroud_width: 0.,
            exposed: true,
            column: index,
            pose: Default::default(),
            mount: None,
            deployed: false,
            floating: false,
        };
        let dent = PartCrush {
            axial: Main.crush_depth() * 0.5,
            ..PartCrush::default()
        };
        let mut mesh = Mesh::default();
        for (engine, fold, count) in [
            (motor(0, Main, 11.), PartCrush::default(), 3),
            (motor(1, Booster, 3.), PartCrush::default(), 1),
            (motor(1, Booster, 10.), PartCrush::default(), 1),
            (motor(2, Part::NSTAR, 8.), PartCrush::default(), 1),
            (motor(0, Main, 0.), dent, 3),
        ] {
            build(&mut mesh, &[engine], false, &[50], &[fold], None);
            let depth = engine.depth + engine.height() - fold.axial;
            let mut exits = 0;
            each_bell(0, engine, fold, |_, center, radius| {
                assert!((center.y + f64::from(depth)).abs() < 1e-5);
                assert!(mesh.vertices.iter().any(|v| {
                    let [x, y, z] = v.pos;
                    let radial = (x - center.x as f32).hypot(z - center.z as f32);
                    (y + depth).abs() < 1e-5 && (radial - radius).abs() < 1e-5
                }));
                exits += 1;
            });
            assert_eq!(exits, count);
        }
        let lip = Main.spec().height - dent.axial;
        let bottom = mesh.vertices.iter().map(|v| v.pos[1]).fold(0., f32::min);
        assert!((bottom + lip).abs() < 1e-5);
    }

    #[test]
    fn canted_atlas_has_no_integral_fins_and_its_bell_exits_follow_its_axis() {
        let mut atlas = Instance {
            index: 3,
            part: Main,
            wing: None,
            tank: None,
            engine: None,
            fairing: None,
            separator: None,
            gimbal_limit: 100,
            depth: 10.,
            x: 0.,
            z: 0.,
            angle: 0.,
            capped: false,
            shroud_width: 0.,
            exposed: true,
            firing: true,
            column: 0,
            pose: astral_explorers::craft::Pose {
                offset: [50, 10, -25],
                rotation: [0, 90, 90],
            },
            mount: None,
            deployed: false,
            floating: false,
        };
        let mut mesh = Mesh::default();
        build(&mut mesh, &[atlas], false, &[0], &[], None);
        assert!(mesh.indices.contains(&0));
        assert!(mesh.vertices.iter().all(|v| v.part & ENGINE_FIN == 0));
        let mut i = 0;
        each_bell(0, atlas, PartCrush::default(), |bell, center, radius| {
            assert!((bell.axis - Vec3::new(-1., 0., 0.)).len() < 1e-5);
            assert!((center.x - (0.5 + f64::from(Main.spec().height) * 0.5)).abs() < 1e-5);
            let tag = GIMBAL | (1 + i as u32);
            assert!(mesh.vertices.iter().any(|v| {
                let [x, y, z] = v.pos;
                let radial = (y - center.y as f32).hypot(z - center.z as f32);
                v.part == tag
                    && (x - center.x as f32).abs() < 1e-5
                    && (radial - radius).abs() < 1e-5
            }));
            i += 1;
        });
        assert_eq!(i, 3);
        atlas.floating = true;
        build(&mut mesh, &[atlas], false, &[0], &[], None);
        assert!(mesh.vertices.iter().all(|v| v.part & (1 << 28) != 0));
        assert!(mesh.gimbals.is_empty());
    }
}
