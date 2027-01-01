//! An orthographic instrument view of the active hardware. The pilot mesh
//! already knows the neutral shape, damage, motion tags and hinge transforms.
//! Sample it in slot order, retaining only a small envelope per moving piece.
use super::damage::{Focus, Target};
use crate::{
    draw::{Canvas, Color, Rect, alpha, load_path, mix},
    platform::Vertex,
    spatial::Model,
    vehicle,
};
use astral_explorers::{
    craft::{Instance, Part},
    flight::{AttachmentLoad, Flight, PartPose, Vec3},
};

#[path = "damage_clip.rs"]
mod clip;

type Point = (f32, f32);

// Looking over the starboard quarter. +Y is the nose, +Z the dorsal side.
// Keep this basis independent of attitude, staging and the outside camera.
fn view(p: Vec3) -> Vec3 {
    let side = 0.8 * p.x - 0.6 * p.y;
    Vec3::new(
        0.6 * p.x + 0.8 * p.y,
        0.72 * side - 0.694 * p.z,
        0.694 * side + 0.72 * p.z,
    )
}

fn vector([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x.into(), y.into(), z.into())
}

#[derive(Clone, Copy, Default)]
pub(super) struct Camera {
    pub yaw: f64,
    pub pitch: f64,
    pub focus: Option<Focus>,
}

// Keep only the framing when a damaged part leaves the current topology.
// Fractions of the glass survive a resize and cannot refer to a reused slot.
struct Framing {
    dx: f64,
    dy: f64,
    zoom: f64,
}

// Rotate in the instrument frame. Positive yaw pulls the near side right,
// positive pitch pulls it down. Preserve the original arithmetic at rest.
#[derive(Clone, Copy)]
enum View {
    Fixed,
    Turned { yaw: (f64, f64), pitch: (f64, f64) },
}

impl View {
    fn new(camera: Camera) -> Self {
        if camera.yaw == 0. && camera.pitch == 0. {
            Self::Fixed
        } else {
            Self::Turned {
                yaw: camera.yaw.sin_cos(),
                pitch: camera.pitch.sin_cos(),
            }
        }
    }

    fn apply(self, point: Vec3) -> Vec3 {
        let p = view(point);
        let Self::Turned {
            yaw: (sy, cy),
            pitch: (sp, cp),
        } = self
        else {
            return p;
        };
        let z = cy * p.z - sy * p.x;
        Vec3::new(cy * p.x + sy * p.z, cp * p.y + sp * z, cp * z - sp * p.y)
    }
}

pub(super) struct Projection {
    view: View,
    center: Vec3,
    origin: Point,
    scale: f64,
    glass: Rect,
}

impl Projection {
    fn screen(&self, p: Vec3) -> Point {
        let d = (p - self.center) * self.scale;
        (self.origin.0 + d.x as f32, self.origin.1 + d.y as f32)
    }

    pub(super) fn project(&self, p: Vec3) -> Point {
        self.screen(self.view.apply(p))
    }

    pub(super) fn depth(&self, p: Vec3) -> f64 {
        self.view.apply(p).z
    }

    pub(super) fn contains(&self, (x, y): Point) -> bool {
        self.glass.has(x, y)
    }

    pub(super) fn clip(&self, g: &mut Canvas, start: usize, scratch: &mut Scratch) {
        clip::triangles(g, start, self.glass, &mut scratch.clipped);
    }

    fn focus(&mut self, focus: Focus, f: &Flight, links: &[AttachmentLoad], scratch: &mut Scratch) {
        if focus.amount <= 0. || self.scale <= 0. {
            return;
        }
        let width = f64::from(self.glass.w) / self.scale;
        let height = f64::from(self.glass.h) / self.scale;
        let (target, zoom) = match focus.target {
            Target::Lost => {
                let Some(last) = &scratch.framing else { return };
                (
                    self.center + Vec3::new(last.dx * width, last.dy * height, 0.),
                    last.zoom,
                )
            }
            Target::Joint(index) => {
                let Some(link) = links.get(index) else { return };
                let (joint, _) =
                    load_path::geometry(link.into(), f.display_group(), f.part_poses());
                (self.view.apply(joint), 2.5)
            }
            Target::Part(slot) => {
                let Some(part) = f.display_group().instances.get(slot) else {
                    return;
                };
                let pose = f
                    .part_poses()
                    .get(slot)
                    .copied()
                    .unwrap_or(PartPose::IDENTITY);
                let mut part_fit = Extent::default();
                for piece in scratch.pieces.iter().filter(|p| p.slot == slot) {
                    // The four cardinal samples include every screen extremum.
                    for i in [0, 4, 8, 12] {
                        part_fit.include(piece.points[i]);
                    }
                }
                if part_fit.0.is_none() {
                    fit_mount(&mut part_fit, part, pose, self.view);
                }
                part_fit.rotor(part, pose, self.view);
                let (lo, hi) = part_fit.0.unwrap();
                let size = hi - lo;
                // Leave some neighboring structure visible around the failure.
                let zoom = (width / size.x.max(1e-9)).min(height / size.y.max(1e-9));
                ((lo + hi) * 0.5, (0.72 * zoom).clamp(1.25, 3.))
            }
        };
        if !matches!(focus.target, Target::Lost) {
            scratch.framing = Some(Framing {
                dx: (target.x - self.center.x) / width,
                dy: (target.y - self.center.y) / height,
                zoom,
            });
        }
        // Interpolate in screen space. Simply lerping the world center as
        // scale grows would initially push an edge target *away* from center.
        let t = focus.amount.clamp(0., 1.);
        let factor = 1. + (zoom - 1.) * t;
        self.center = target + (self.center - target) * ((1. - t) / factor);
        self.scale *= factor;
    }
}

#[derive(Default)]
struct Extent(Option<(Vec3, Vec3)>);

impl Extent {
    fn include(&mut self, p: Vec3) {
        let (lo, hi) = self.0.get_or_insert((p, p));
        *lo = Vec3::new(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
        *hi = Vec3::new(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
    }

    // A fast blade crossing a screen extremum must not make the entire
    // airframe pulse. Fit the full swept disk about the posed bearing.
    fn rotor(&mut self, part: &Instance, pose: PartPose, view: View) {
        if !vehicle::has_rotor(part) {
            return;
        }
        let prop = part.part.spec().prop_installation().unwrap();
        let mount = part.transform();
        let hub = view.apply(pose.point(vector(mount.point([0., -prop.depth, 0.]))));
        let direction = |d| view.apply(pose.direction(vector(mount.direction(d))));
        let axis = direction([0., 1., 0.]);
        let reach = if matches!(view, View::Fixed) {
            let axis = axis.normalized();
            let radius = |d: f64| {
                0.5 * prop.diameter_m * (1. - d * d).max(0.).sqrt() + f64::from(prop.half) * d.abs()
            };
            Vec3::new(radius(axis.x), radius(axis.y), radius(axis.z))
        } else {
            // The original quarter-view coefficients are rounded. Project
            // both radial axes to keep the complete disk even nearly edge-on.
            let u = direction([1., 0., 0.]);
            let v = direction([0., 0., 1.]);
            let radius = |a: f64, b: f64, d: f64| {
                0.5 * prop.diameter_m * a.hypot(b) + f64::from(prop.half) * d.abs()
            };
            Vec3::new(
                radius(u.x, v.x, axis.x),
                radius(u.y, v.y, axis.y),
                radius(u.z, v.z, axis.z),
            )
        };
        self.include(hub - reach);
        self.include(hub + reach);
    }

    fn fit(&self, field: Rect, view: View) -> Projection {
        let bounds = field.inset(9.);
        let (lo, hi) = self.0.unwrap_or_default();
        let size = hi - lo;
        // Keep the halo inside the instrument glass, including in compact mode.
        let scale = (f64::from(bounds.w - 3.) / size.x.max(1e-9))
            .min(f64::from(bounds.h - 3.) / size.y.max(1e-9))
            .max(0.);
        Projection {
            view,
            center: (lo + hi) * 0.5,
            origin: (bounds.cx(), bounds.cy()),
            scale,
            glass: field.inset(1.),
        }
    }
}

const RIM: usize = 16;
const SAMPLES: usize = RIM + 8 + 1;

// Screen-plane extremes give a clean, closed outline in angular order.
// Oblique extremes pick out the nearby shoulders, end caps and panel faces.
fn directions() -> [Vec3; SAMPLES] {
    std::array::from_fn(|i| {
        if i == SAMPLES - 1 {
            return Vec3::Z;
        }
        let flat = i < RIM;
        let n = if flat { RIM } else { 8 };
        let (y, x) = (std::f64::consts::TAU * (i % n) as f64 / n as f64).sin_cos();
        Vec3::new(x, y, if flat { 0. } else { 0.95 })
    })
}

struct Piece {
    slot: usize,
    tag: u32,
    points: [Vec3; SAMPLES],
    depth: f64,
}

impl Piece {
    fn add(&mut self, p: Vec3, directions: &[Vec3; SAMPLES]) {
        for (best, &axis) in self.points.iter_mut().zip(directions) {
            if (p - *best).dot(axis) > 0. {
                *best = p;
            }
        }
    }
}

// Keep the fins, each moving leg, propeller and hinged fittings separate.
// Otherwise e.g. the outline between four extended legs becomes a solid cone.
fn fitting(tag: u32, index: u32) -> u32 {
    if tag & vehicle::GIMBAL != 0 {
        tag & (vehicle::BLADE | (2 * vehicle::GIMBAL - 1))
    } else if tag & (1 << 22) != 0 {
        // Single-ring leg offsets address the first of two hinge records.
        (1 << 31) | (index - ((tag >> 8) & 255))
    } else if tag & (1 << 27) != 0 {
        tag & (1 << 27 | 3 << 25)
    } else {
        0
    }
}

fn add_piece(
    pieces: &mut Vec<Piece>,
    start: usize,
    tag: u32,
    slot: usize,
    p: Vec3,
    axes: &[Vec3; SAMPLES],
) {
    if let Some(piece) = pieces[start..].iter_mut().find(|item| item.tag == tag) {
        piece.add(p, axes);
    } else {
        pieces.push(Piece {
            slot,
            tag,
            points: [p; SAMPLES],
            depth: p.z,
        });
    }
}

// A readout can be drawn without a pilot scene (including a newly emptied
// frame). Keep a reference for its sites. Don't draw boxes or borrow a
// previous ship's mesh while the actual hardware is unavailable.
fn fit_mount(extent: &mut Extent, part: &Instance, pose: PartPose, view: View) {
    let transform = part.transform();
    for x in [-0.5, 0.5] {
        for y in [0., -part.height()] {
            for z in [-0.5, 0.5] {
                let p = transform.point([x * part.width(), y, z * part.wall_depth()]);
                extent.include(view.apply(pose.point(vector(p))));
            }
        }
    }
}

const PLATE: u32 = 1 << 30;
const SHAFT: u32 = PLATE | 1;
const FOLD: u32 = 1 << 29;

// The output plate rides the part above the actuator. A ram also has a
// thin rod behind the plate. Retain both silhouettes during extension.
fn head_tag(part: &Instance, position: [f32; 3]) -> u32 {
    if part.part == Part::Slew {
        // Opposed registration tabs sit on the two rims of the body.
        let t = part.transform();
        let offset = vector(position) - vector(t.point([0.; 3]));
        return PLATE | (u32::from(offset.dot(vector(t.direction([0., 0., 1.]))) > 0.) << 1);
    }
    if part.part == Part::Ram {
        let t = part.transform();
        let offset = vector(position) - vector(t.point([0., -0.07, 0.]));
        if offset.dot(vector(t.direction([0., 1., 0.]))) < 0. {
            return SHAFT;
        }
    }
    PLATE
}

fn sample_limit(count: usize) -> usize {
    (16_384 / count.max(1)).clamp(16, 768)
}

fn collect(
    model: &Model,
    f: &Flight,
    links: &[AttachmentLoad],
    pieces: &mut Vec<Piece>,
    view: View,
) -> Extent {
    let group = f.display_group();
    let poses = f.part_poses();
    let count = group.instances.len();
    let mut extent = Extent::default();
    pieces.clear();
    if f.pressure_loss() {
        // The retained loss marker has a history but no surviving hardware.
        return extent;
    }
    pieces.reserve(count);
    let axes = directions();
    let hardware = model.pilot_hardware(f);
    let mut remaining = hardware.as_ref().map_or([&[][..]; 2], |(ids, _)| *ids);
    // The builder emits a contiguous triangle span per physical copy. Jump
    // over dense models without scanning or projecting the entire mesh.
    let limit = sample_limit(count);
    for (slot, part) in group.instances.iter().enumerate() {
        let pose = poses.get(slot).copied().unwrap_or(PartPose::IDENTITY);
        extent.rotor(part, pose, view);
        // A convex outer rim bridges a dent between two round collars.
        // Trace the actual inset vertices as a second, much fainter rim.
        let fold = f
            .part_crush()
            .get(slot)
            .filter(|fold| {
                (fold.axial > 0. || fold.radial() > 0.)
                    && part.part.tank()
                    && fold.section == astral_explorers::flight::ShellSection::Whole
            })
            .map(|fold| {
                let t = part.transform();
                let axis = vector(t.direction([0., -1., 0.]));
                let top = vector(t.point([0.; 3]));
                let s = part.hardware();
                let inset = fold.radial();
                move |pos| {
                    let p = vector(pos);
                    let depth = (p - top).dot(axis) as f32;
                    let k = depth / (s.height - fold.axial);
                    if !(0.05..0.95).contains(&k) {
                        return false;
                    }
                    let center = vector(t.point([fold.inset[0], -depth, fold.inset[1]]));
                    let radius = (s.top_width + k * (s.bottom_width - s.top_width)) * 0.5 - inset;
                    let ratio = (p - center).len() / f64::from(radius);
                    (0.5..0.95).contains(&ratio)
                }
            });
        let start = pieces.len();
        let mut offer = |tag, point| {
            let p = view.apply(point);
            extent.include(p);
            add_piece(pieces, start, tag, slot, p, &axes);
        };
        if let Some((_, point)) = &hardware {
            for (offset, rest) in remaining.iter_mut().enumerate() {
                // A drive's plate uses the previous slot's transform, but
                // belongs to the actuator for damage and highlighting.
                let Some(owner) = slot.checked_sub(offset) else {
                    continue;
                };
                let n = rest
                    .partition_point(|&id| model.mesh.vertices[id as usize].slot as usize <= owner);
                let (ids, tail) = rest.split_at(n);
                *rest = tail;
                let samples = if offset == 0 { limit } else { limit.min(192) }.min(ids.len());
                for i in 0..samples {
                    // Jitter within bins to avoid repeated lathe and panel strides.
                    let jitter = (i * 151) % 257;
                    let id = ids[(i * 257 + jitter) * ids.len() / (samples * 257)];
                    let v = model.mesh.vertices[id as usize];
                    let tag = if offset == 0 {
                        fitting(v.part, id)
                    } else {
                        head_tag(part, v.pos)
                    };
                    let posed = point(id);
                    offer(tag, posed);
                    if tag == 0 && fold.as_ref().is_some_and(|inside| inside(v.pos)) {
                        offer(FOLD, posed);
                    }
                }
            }
        } else {
            fit_mount(&mut extent, part, pose, view);
        }
        for piece in &mut pieces[start..] {
            piece.depth = piece.points[..RIM].iter().map(|p| p.z).sum::<f64>() / RIM as f64;
        }
    }
    debug_assert!(remaining.iter().all(|s| s.is_empty()));
    // A bent or severed shell can leave its socket outside the skin. Always
    // include the real joint and both endpoints in the same fit as the hull.
    for load in links {
        let (joint, [a, b]) = load_path::geometry(load.into(), group, poses);
        for point in [joint, a, b] {
            extent.include(view.apply(point));
        }
    }
    // Keep ordinary flights allocation-free after warmup. Release excess
    // storage when a much smaller stage succeeds a very large assembly.
    if pieces.capacity() > 512 && pieces.len() < pieces.capacity() / 4 {
        pieces.shrink_to(2 * pieces.len().max(64));
    }
    pieces.sort_unstable_by(|a, b| {
        a.depth
            .total_cmp(&b.depth)
            .then_with(|| a.slot.cmp(&b.slot))
            .then_with(|| a.tag.cmp(&b.tag))
    });
    extent
}

// Tiny convex surface over the direction samples. Start with a two-sided
// triangle. Each new extreme replaces its visible faces by a fan around
// their boundary. Interior diagonals cancel in opposite directions. Keep
// only the lit facets, never draw a triangle wireframe over the instrument.
type Face = [usize; 3];

#[derive(Default)]
struct Surface {
    faces: Vec<Face>,
    edges: Vec<(usize, usize)>,
}

impl Surface {
    fn build(&mut self, points: &[Vec3; SAMPLES]) {
        self.faces.clear();
        let normal = |[a, b, c]: Face| (points[b] - points[a]).cross(points[c] - points[a]);
        let farthest = |distance: &dyn Fn(usize) -> f64| {
            (1..SAMPLES)
                .max_by(|&a, &b| distance(a).total_cmp(&distance(b)))
                .unwrap()
        };
        let b = farthest(&|i| {
            let d = points[i] - points[0];
            d.dot(d)
        });
        let c = farthest(&|i| {
            let n = normal([0, b, i]);
            n.dot(n)
        });
        self.faces.extend([[0, b, c], [0, c, b]]);
        for (i, &p) in points.iter().enumerate() {
            if i == b || i == c || points[..i].contains(&p) {
                continue;
            }
            self.edges.clear();
            self.faces.retain(|&face| {
                let [a, b, c] = face;
                let n = normal(face);
                if (p - points[a]).dot(n) <= 1e-9 * n.len() {
                    return true;
                }
                for (u, v) in [(a, b), (b, c), (c, a)] {
                    if let Some(j) = self.edges.iter().position(|&e| e == (v, u)) {
                        self.edges.swap_remove(j);
                    } else {
                        self.edges.push((u, v));
                    }
                }
                false
            });
            self.faces
                .extend(self.edges.iter().map(|&(a, b)| [a, b, i]));
            // A nondegenerate closed hull has at most 2N - 4 triangles.
            if self.faces.len() > 2 * SAMPLES {
                self.faces.clear();
                break;
            }
        }
    }
}

fn paint(
    g: &mut Canvas,
    piece: &Piece,
    projection: &Projection,
    surface: &mut Surface,
    detail: usize,
    accent: Option<Color>,
    light: f32,
) {
    let points = &piece.points;
    let projected = points.map(|p| projection.screen(p));
    // Cull entire pieces outside the magnified view, including the widest glow.
    let visible = projection.glass.inset(-1.3);
    if projected[0].0 < visible.x
        || projected[8].0 > visible.right()
        || projected[4].1 < visible.y
        || projected[12].1 > visible.bottom()
    {
        return;
    }
    let extent = (projected[0].0 - projected[8].0).max(projected[4].1 - projected[12].1);
    let lit = accent.unwrap_or(0x91f4ffff);
    if piece.tag == FOLD {
        if extent >= 7. && detail == 1 {
            for i in 0..RIM {
                let j = (i + 1) % RIM;
                let near = points[i].z + points[j].z >= 2. * piece.depth;
                g.line(
                    projected[i],
                    projected[j],
                    1.,
                    alpha(lit, if near { 190 } else { 72 }),
                );
            }
        }
        return;
    }
    let shadow = mix(0x0b283eff, lit, 0.11);
    let bright = mix(0x1b7993ff, lit, if accent.is_some() { 0.85 } else { 0.45 });
    let opacity = if accent.is_some() { 190. } else { 158. } * light;
    let color = |t| alpha(mix(shadow, bright, t), opacity as u8);
    let detailed = detail == 1 && extent >= 4.;
    if detailed {
        surface.build(points);
    }
    if detailed && surface.faces.len() > 2 {
        for &face in &surface.faces {
            let [a, b, c] = face.map(|i| points[i]);
            let n = (b - a).cross(c - a);
            if n.z > 0. {
                let illumination = n.normalized().dot(Vec3::new(-0.35, -0.8, 0.48));
                let [a, b, c] = face.map(|i| projected[i]);
                g.triangle(
                    a,
                    b,
                    c,
                    color((0.27 + 0.7 * illumination as f32).clamp(0., 1.)),
                );
            }
        }
    } else {
        for i in (detail..RIM - detail).step_by(detail) {
            g.triangle(
                projected[0],
                projected[i],
                projected[i + detail],
                color(0.45),
            );
        }
    }

    let glow = alpha(lit, if accent.is_some() { 68 } else { 31 });
    let width = if accent.is_some() { 1.35 } else { 1.05 };
    for i in (0..RIM).step_by(detail) {
        let a = projected[i];
        let b = projected[(i + detail) % RIM];
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length = dx.hypot(dy);
        if length < 0.08 {
            continue;
        }
        if detailed && length > 1. {
            g.line(a, b, 2.6, glow);
        }
        let glint = (0.86 * dx - 0.5 * dy) / length;
        let rim = if accent.is_some() {
            alpha(lit, 244)
        } else {
            alpha(
                mix(0x4ab5ddff, lit, 0.5 + 0.5 * glint),
                ((199. + 43. * glint) * light) as u8,
            )
        };
        g.line(a, b, width, rim);
    }
}

/// The instrument owns the allocations. Rebuild every point from the
/// current frame, even when the mesh revision is unchanged.
#[derive(Default)]
pub(super) struct Scratch {
    pieces: Vec<Piece>,
    surface: Surface,
    clipped: Vec<Vertex>,
    framing: Option<Framing>,
}

#[cfg(test)]
pub(super) fn draw(
    g: &mut Canvas,
    f: &Flight,
    bounds: Rect,
    accent: impl Fn(usize) -> Option<Color>,
    links: &[AttachmentLoad],
    scratch: &mut Scratch,
) -> Projection {
    draw_camera(
        g,
        f,
        bounds.inset(-9.),
        accent,
        links,
        scratch,
        Camera::default(),
    )
}

pub(super) fn draw_camera(
    g: &mut Canvas,
    f: &Flight,
    field: Rect,
    accent: impl Fn(usize) -> Option<Color>,
    links: &[AttachmentLoad],
    scratch: &mut Scratch,
    camera: Camera,
) -> Projection {
    let view = View::new(camera);
    let extent = collect(&g.f.model, f, links, &mut scratch.pieces, view);
    let mut projection = extent.fit(field, view);
    if projection.scale == 0. {
        return projection;
    }
    if let Some(focus) = camera.focus {
        projection.focus(focus, f, links, scratch);
    } else {
        scratch.framing = None;
    }
    let start = g.f.vertices.len();
    let Scratch {
        pieces, surface, ..
    } = scratch;
    let (lo, hi) = extent.0.unwrap_or_default();
    let detail = match pieces.len() {
        0..=60 => 1,
        61..=160 => 2,
        _ => 4,
    };
    for piece in pieces {
        let depth = (piece.depth - lo.z) / (hi.z - lo.z).max(1e-9);
        paint(
            g,
            piece,
            &projection,
            surface,
            detail,
            accent(piece.slot),
            0.71 + 0.29 * depth as f32,
        );
    }
    if camera.focus.is_some() {
        projection.clip(g, start, scratch);
    }
    projection
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        draw::rect,
        platform::{Frame, test_input},
        spatial,
        ui_scale::UiScale,
    };
    use astral_explorers::craft::Craft;

    fn scene(g: &mut Canvas, f: &Flight) {
        let area = rect(0., 0., g.w, g.h);
        g.scene(1, area, 0.);
        spatial::pilot(g, area, &mut Default::default(), f.display_group(), f);
        let model = &g.f.model;
        let ([ids, heads], _) = model.pilot_hardware(f).expect("live pilot pick mesh");
        let parts = &f.display_group().instances;
        let count = parts.len();
        assert!(
            heads
                .iter()
                .map(|&i| model.mesh.vertices[i as usize].slot)
                .is_sorted()
        );
        for &id in heads {
            let v = model.mesh.vertices[id as usize];
            let base = parts[v.slot as usize + 1];
            assert!(base.part.robotic());
            assert_eq!(base.index, v.logical as usize);
        }
        let mut sizes = vec![0; count];
        let mut previous = 0;
        for &id in ids {
            let slot = model.mesh.vertices[id as usize].slot as usize;
            assert!(
                slot >= previous,
                "out-of-order physical slot {slot} after {previous}"
            );
            sizes[slot] += 1;
            previous = slot;
        }
        assert!(sizes.iter().all(|&n| n > 0), "missing hardware {sizes:?}");
        let mut head_sizes = vec![0usize; count];
        for &id in heads {
            head_sizes[model.mesh.vertices[id as usize].slot as usize] += 1;
        }
        let limit = sample_limit(count);
        let samples = sizes.iter().map(|&n| n.min(limit)).sum::<usize>()
            + head_sizes
                .iter()
                .map(|&n| n.min(limit.min(192)))
                .sum::<usize>();
        eprintln!(
            "{count} slots, {} hardware indices, {samples} posed samples",
            ids.len() + heads.len()
        );
    }

    fn turned() -> Camera {
        Camera {
            yaw: 1.13,
            pitch: -0.61,
            focus: None,
        }
    }

    #[test]
    fn quarter_view_is_exact_and_rear_depth_reverses() {
        let fixed = View::new(Camera::default());
        let camera = turned();
        let oblique = View::new(camera);
        let rear = View::new(Camera {
            yaw: std::f64::consts::PI,
            ..Camera::default()
        });
        for p in [Vec3::X, Vec3::Y, Vec3::Z, Vec3::new(-4.5, 7., 0.023)] {
            let q = view(p);
            assert_eq!(fixed.apply(p), q);
            let expected = q
                .rotated(Vec3::Y, camera.yaw)
                .rotated(Vec3::X, -camera.pitch);
            assert!((oblique.apply(p) - expected).len() < 1e-12);
            assert!((rear.apply(p) - Vec3::new(-q.x, q.y, -q.z)).len() < 1e-12);
        }
    }

    #[test]
    fn turned_rotor_encloses_the_sweep_of_a_displaced_bearing() {
        let craft = Craft::decode(include_str!("../../examples/wren-trainer.craft")).unwrap();
        let f = Flight::try_new(&craft).unwrap();
        let part = f
            .display_group()
            .instances
            .iter()
            .find(|v| vehicle::has_rotor(v))
            .unwrap();
        let mount = part.transform();
        let prop = part.part.spec().prop_installation().unwrap();
        let pose = PartPose::IDENTITY
            .rotated_about(Vec3::X, Vec3::Z, 0.23)
            .translated(Vec3::new(0.9, 0.4, -0.1));
        let turn = View::new(turned());
        let mut swept = Extent::default();
        swept.rotor(part, pose, turn);
        let (lo, hi) = swept.0.unwrap();
        let hub = pose.point(vector(mount.point([0., -prop.depth, 0.])));
        assert!(((lo + hi) * 0.5 - turn.apply(hub)).len() < 1e-12);
        let mut sampled = Extent::default();
        for i in 0..720 {
            let (s, c) = (std::f64::consts::TAU * i as f64 / 720.).sin_cos();
            let r = prop.diameter_m as f32 * 0.5;
            for z in [-prop.half, prop.half] {
                let pos = mount.point([r * c as f32, z - prop.depth, r * s as f32]);
                sampled.include(turn.apply(pose.point(vector(pos))));
            }
        }
        let (a, b) = sampled.0.unwrap();
        assert!((a - lo).len() < 0.00003 && (b - hi).len() < 0.00003);
    }

    #[test]
    fn off_axis_focus_follows_a_socket_to_center_and_releases_across_resize() {
        let craft = Craft::decode(&format!("KSP7 0 Aa{}Da", "Ba".repeat(128))).unwrap();
        let f = Flight::try_new(&craft).unwrap();
        let links: Vec<_> = f.attachment_loads().collect();
        assert_eq!(links.len(), 129);
        let socket =
            |i: usize| load_path::geometry((&links[i]).into(), f.display_group(), f.part_poses()).0;
        let camera = turned();
        let field = rect(311., 83., 232., 116.);
        let mut frame = Frame::default();
        for size in [1., 0.5] {
            let mut input = test_input();
            input.width *= size;
            input.height *= size;
            for scale in [UiScale::MIN, UiScale::MAX] {
                let mut g = Canvas::scaled(&mut frame, &input, scale);
                scene(&mut g, &f);
                let mut scratch = Scratch::default();
                let mut render = |g: &mut Canvas, area, focus| {
                    let start = g.f.vertices.len();
                    let p = draw_camera(
                        g,
                        &f,
                        area,
                        |_| None,
                        &links,
                        &mut scratch,
                        Camera { focus, ..camera },
                    );
                    let vertices = &g.f.vertices[start..];
                    assert!(!vertices.is_empty());
                    assert!(
                        vertices
                            .iter()
                            .all(|v| area.has(v.x / g.scale, v.y / g.scale))
                    );
                    g.f.vertices.truncate(start);
                    p
                };
                let fit = render(&mut g, field, None);
                for link in &links {
                    let (joint, [a, b]) =
                        load_path::geometry(link.into(), f.display_group(), f.part_poses());
                    for site in [joint, a, b] {
                        let ref_site = view(site)
                            .rotated(Vec3::Y, camera.yaw)
                            .rotated(Vec3::X, -camera.pitch);
                        assert!((fit.depth(site) - ref_site.z).abs() < 1e-10);
                        assert_eq!(fit.project(site), fit.screen(ref_site));
                        assert!(fit.contains(fit.project(site)));
                    }
                }
                let first = socket(0);
                let far = socket(links.len() - 1);
                let (x, y) = fit.project(first);
                let focused = |amount| {
                    Some(Focus {
                        target: Target::Joint(0),
                        amount,
                    })
                };
                for amount in [0., 0.25, 0.5, 1.] {
                    let p = render(&mut g, field, focused(amount));
                    let (u, v) = p.project(first);
                    let t = amount as f32;
                    assert!((u - (x + t * (field.cx() - x))).abs() < 0.0001);
                    assert!((v - (y + t * (field.cy() - y))).abs() < 0.0001);
                    assert!((p.scale / fit.scale - (1. + 1.5 * amount)).abs() < 1e-12);
                    if amount == 1. {
                        assert!(!p.contains(p.project(far)));
                    }
                }
                let lost = |amount| {
                    Some(Focus {
                        target: Target::Lost,
                        amount,
                    })
                };
                let hold = render(&mut g, field, lost(1.));
                assert_eq!(hold.project(first), fit.origin);
                let resized = rect(5., 2., 194., 85.);
                let release = render(&mut g, resized, lost(0.5));
                let returned = render(&mut g, resized, None);
                let (u, v) = release.screen(returned.center);
                let pan =
                    |delta: f32, old: f32, new: f32| 0.5 * 2.5 * delta * (new - 2.) / (old - 2.);
                assert!(
                    (u - resized.cx() - pan(field.cx() - x, field.w, resized.w)).abs() < 0.0001
                );
                assert!(
                    (v - resized.cy() - pan(field.cy() - y, field.h, resized.h)).abs() < 0.0001
                );
                assert_eq!(render(&mut g, resized, lost(1.)).scale, returned.scale);
            }
        }
    }

    #[test]
    fn edge_clip_intersects_the_stroke_and_keeps_existing_paint_order() {
        let mut frame = Frame::default();
        for size in [1., 0.5] {
            let mut input = test_input();
            input.width *= size;
            input.height *= size;
            for scale in [UiScale::MIN, UiScale::MAX] {
                let mut g = Canvas::scaled(&mut frame, &input, scale);
                let field = rect(9., 4., 42., 42.);
                let projection = Extent::default().fit(field, View::Fixed);
                let mut scratch = Scratch::default();
                g.fill(rect(90., 20., 15., 25.), 1);
                let start = g.f.vertices.len();
                g.triangle((0., 10.), (20., 10.), (20., 30.), 2);
                g.line((-50., 29.), (90., 29.), 2.6, 3);
                g.ring(50., 44., 7., 1.1, 4);
                g.circle(60., 26., 4., 5);
                projection.clip(&mut g, start, &mut scratch);
                assert_eq!(g.f.vertices[start - 1].color, 1);
                let v = &g.f.vertices[start..];
                assert!(v.iter().all(|p| field.has(p.x / g.scale, p.y / g.scale)));
                assert!(v.iter().map(|p| p.color).is_sorted());
                assert_eq!(v.last().unwrap().color, 4);
                let area = |color| {
                    v.as_chunks::<3>()
                        .0
                        .iter()
                        .filter(|tri| tri[0].color == color)
                        .map(|[a, b, c]| {
                            ((b.x - a.x) * (c.y - a.y) - (c.x - a.x) * (b.y - a.y)).abs() * 0.5
                        })
                        .sum::<f32>()
                        / g.scale.powi(2)
                };
                assert!((area(2) - 150.).abs() < 0.001);
                assert!((area(3) - 40. * 2.6).abs() < 0.001);
            }
        }
    }

    #[test]
    fn posed_hulls_and_joint_anchors_fit_after_a_change_of_vehicle() {
        let input = test_input();
        let mut frame = Frame::default();
        let wren = include_str!("../../examples/wren-trainer.craft");
        for source in [
            include_str!("../../examples/saturn-v.craft"),
            wren,
            include_str!("../../examples/inspection-arm.craft"),
            include_str!("../../examples/weld-yard.craft"),
            &format!("KSP7 0 Aa{}Da", "Ba".repeat(128)),
            "KSP7 0 Aa",
        ] {
            let mut f = Flight::try_new(&Craft::decode(source).unwrap()).unwrap();
            if source == wren {
                f.orbit_test();
                f.set_sas(false);
                f.steer(1., 0., 1.);
                f.step(3. / 60.);
                assert!(f.control_surfaces().any(|c| c.angle.abs() > 0.01));
            }
            assert!(frame.model.pilot_hardware(&f).is_none());
            for (scale, area) in [
                (UiScale::MIN, rect(5., 10., 135., 100.)),
                (UiScale::MAX, rect(345., 82., 216., 146.)),
            ] {
                let mut g = Canvas::scaled(&mut frame, &input, scale);
                scene(&mut g, &f);
                let start = g.f.vertices.len();
                let mut scratch = Scratch::default();
                let links: Vec<_> = f.attachment_loads().collect();
                let projection = draw(&mut g, &f, area, |_| None, &links, &mut scratch);
                let vertices = &g.f.vertices[start..];
                assert!((12..20_000).contains(&vertices.len()), "{}", vertices.len());
                for v in vertices {
                    assert!(area.has(v.x / g.scale, v.y / g.scale));
                }
                let (spans, point) = g.f.model.pilot_hardware(&f).unwrap();
                let mut margin = f32::INFINITY;
                let mut groups = std::collections::BTreeSet::new();
                for (offset, ids) in spans.into_iter().enumerate() {
                    for &id in ids {
                        let v = g.f.model.mesh.vertices[id as usize];
                        let slot = v.slot as usize + offset;
                        let tag = if offset == 0 {
                            fitting(v.part, id)
                        } else {
                            head_tag(&f.display_group().instances[slot], v.pos)
                        };
                        groups.insert((slot, tag));
                        let (x, y) = projection.project(point(id));
                        margin = margin
                            .min(x - area.x)
                            .min(area.right() - x)
                            .min(y - area.y)
                            .min(area.bottom() - y);
                    }
                }
                assert!(
                    margin >= 0.,
                    "hardware outside the miniature by {} pt",
                    -margin
                );
                let pieces = &mut scratch.pieces;
                for piece in &*pieces {
                    assert!(groups.remove(&(piece.slot, piece.tag)));
                    assert!(piece.points.iter().any(|&p| p != piece.points[0]));
                }
                assert!(groups.is_empty(), "missed hardware groups {groups:?}");
                eprintln!(
                    "{} pieces, {} B storage, {} canvas vertices",
                    pieces.len(),
                    pieces.capacity() * size_of::<Piece>(),
                    vertices.len()
                );
                let extent = collect(&g.f.model, &f, &links, pieces, View::Fixed);
                let (lo, hi) = extent.0.unwrap();
                let (x, y) = projection.screen((lo + hi) * 0.5);
                assert_eq!((x, y), (area.cx(), area.cy()));
                let (x, y) = projection.screen(hi);
                assert!((area.right() - x).min(area.bottom() - y) < 1.51);
                for slot in 0..f.display_group().instances.len() {
                    assert!(pieces.iter().any(|p| p.slot == slot));
                }
                for load in f.attachment_loads() {
                    let (joint, [a, b]) =
                        load_path::geometry((&load).into(), f.display_group(), f.part_poses());
                    for p in [joint, a, b] {
                        let (x, y) = projection.project(p);
                        assert!(area.has(x, y));
                    }
                }
            }
        }
    }

    #[test]
    fn telescoping_arm_moves_its_own_plate_and_leaves_no_drive_heads_on_switch() {
        use astral_explorers::{
            flight::Body,
            pilot::Command,
            recording::{Session, Start},
        };
        let craft = Craft::decode(include_str!("../../examples/inspection-arm.craft")).unwrap();
        let mut session = Session::recorded(craft, Start::Orbit(Body::Earth)).unwrap();
        let mut frame = Frame::default();
        let input = test_input();
        let mut g = Canvas::new(&mut frame, &input);
        let mut pieces = Vec::new();
        let mut measure = |g: &mut Canvas, f: &Flight| {
            scene(g, f);
            let ([body, heads], _) = g.f.model.pilot_hardware(f).unwrap();
            assert!(!heads.is_empty());
            assert!(body.iter().max().unwrap() < heads.iter().min().unwrap());
            collect(&g.f.model, f, &[], &mut pieces, View::Fixed);
            let slot = f
                .display_group()
                .instances
                .iter()
                .position(|p| p.part == Part::Ram)
                .unwrap();
            let center = |tag| {
                let mut found = pieces.iter().filter(|p| p.tag == tag && p.slot == slot);
                let p = found.next().expect("ram head");
                assert!(found.next().is_none());
                p.points.iter().fold(Vec3::ZERO, |s, &v| s + v) * (1. / SAMPLES as f64)
            };
            (
                (center(PLATE) - center(0)).len(),
                (center(SHAFT) - center(0)).len(),
            )
        };
        let before = measure(&mut g, &session.run().sim);
        let revision = g.f.model.revision;
        let id = session
            .run()
            .sim
            .joints()
            .find(|j| j.part == Part::Ram)
            .unwrap()
            .id as u32;
        for goal in [100, 0] {
            session.command(Command::Joint {
                id,
                goal: Some(goal),
            });
            for _ in 0..270 {
                session.tick();
            }
            let f = &session.run().sim;
            assert_eq!(
                f.joints().find(|j| j.part == Part::Ram).unwrap().position,
                goal as f64 / 100.
            );
            let (plate, rod) = measure(&mut g, f);
            assert_eq!(g.f.model.revision, revision);
            if goal == 100 {
                assert!(plate > before.0 + 0.8 && rod > before.1 + 0.5);
            } else {
                assert!((plate - before.0).abs() < 0.05 && (rod - before.1).abs() < 0.05);
            }
        }
        let f = Flight::try_new(&Craft::default()).unwrap();
        scene(&mut g, &f);
        let ([_, heads], _) = g.f.model.pilot_hardware(&f).unwrap();
        assert!(heads.is_empty());
        collect(&g.f.model, &f, &[], &mut pieces, View::Fixed);
        assert!(pieces.iter().all(|p| p.tag & PLATE == 0));
    }

    #[test]
    fn nose_strike_replaces_the_intact_skin_with_the_shortened_capsule() {
        let mut f = Flight::try_new(&Craft::decode("KSP7 0 AaBaDa").unwrap()).unwrap();
        f.nose_test();
        let input = test_input();
        let mut frame = Frame::default();
        let mut g = Canvas::new(&mut frame, &input);
        let mut pieces = Vec::new();
        scene(&mut g, &f);
        collect(&g.f.model, &f, &[], &mut pieces, View::Fixed);
        let span = |pieces: &[Piece]| {
            let nose = pieces.iter().find(|p| p.slot == 0).unwrap();
            let y = view(Vec3::Y);
            let limits = nose.points.map(|p| y.dot(p));
            limits.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                - limits.iter().copied().fold(f64::INFINITY, f64::min)
        };
        let before = span(&pieces);
        for _ in 0..120 {
            f.step(1. / 60.);
        }
        assert!(f.part_crush()[0].axial > 0.);
        assert!(g.f.model.pilot_hardware(&f).is_none());
        scene(&mut g, &f);
        collect(&g.f.model, &f, &[], &mut pieces, View::Fixed);
        assert!(span(&pieces) < before);
    }

    #[test]
    fn a_cut_drops_old_hardware_and_ignores_the_debris_draws() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test();
        let input = test_input();
        let mut frame = Frame::default();
        let mut g = Canvas::new(&mut frame, &input);
        let mut pieces = Vec::new();
        scene(&mut g, &f);
        collect(&g.f.model, &f, &[], &mut pieces, View::Fixed);
        let initial = f.display_group().instances.len();
        assert!(pieces.iter().any(|p| p.slot == initial - 1));
        while f.display_group().instances.len() == initial {
            assert!(f.stage());
        }
        assert!(!f.debris().is_empty());
        assert!(g.f.model.pilot_hardware(&f).is_none());
        scene(&mut g, &f);
        collect(&g.f.model, &f, &[], &mut pieces, View::Fixed);
        let active = f.display_group().instances.len();
        assert_eq!(pieces.iter().map(|p| p.slot).max(), Some(active - 1));
    }

    #[test]
    fn symmetric_boosters_have_distinct_sites_and_only_the_selected_one_lights() {
        let f = Flight::try_new(&Craft::default()).unwrap();
        let mut frame = Frame::default();
        let input = test_input();
        let mut g = Canvas::new(&mut frame, &input);
        scene(&mut g, &f);
        let parts = &f.display_group().instances;
        let copies: Vec<_> = parts
            .iter()
            .enumerate()
            .filter(|(_, v)| v.part.booster())
            .collect();
        let [(a, first), (_, second)] = copies[..] else {
            panic!("twin boosters")
        };
        assert_eq!(first.index, second.index);
        let start = g.f.vertices.len();
        let area = rect(0., 0., 210., 145.);
        let selected = 0xff5533ff;
        let projection = draw(
            &mut g,
            &f,
            area,
            |i| (i == a).then_some(selected),
            &f.attachment_loads().collect::<Vec<_>>(),
            &mut Scratch::default(),
        );
        let [left, right] = [first, second].map(|part| projection.project(vector(part.center())));
        assert_ne!(left, right);
        let distance = |p: Point, x: f32, y: f32| (p.0 - x).hypot(p.1 - y);
        let lit: Vec<_> = g.f.vertices[start..]
            .iter()
            .filter(|v| v.color == alpha(selected, 244))
            .collect();
        assert!(!lit.is_empty());
        let (x, y) = lit.iter().fold((0., 0.), |(x, y), v| (x + v.x, y + v.y));
        let scale = lit.len() as f32 * g.scale;
        assert!(distance(left, x / scale, y / scale) < distance(right, x / scale, y / scale));
    }

    #[test]
    fn the_same_mesh_follows_all_four_landing_legs_through_deployment() {
        let mut craft = Craft::empty();
        for part in [
            Part::Capsule,
            Part::Tank,
            Part::Engine,
            Part::Split,
            Part::Gear,
        ] {
            craft.insert(part, craft.stack_len()).unwrap();
        }
        let mut f = Flight::try_new(&craft).unwrap();
        let mut frame = Frame::default();
        let input = test_input();
        let mut g = Canvas::new(&mut frame, &input);
        let legs = |g: &mut Canvas, f: &Flight| {
            scene(g, f);
            let mut scratch = Scratch::default();
            let camera = Camera {
                focus: Some(Focus {
                    target: Target::Part(4),
                    amount: 1.,
                }),
                ..turned()
            };
            let field = rect(50., 28., 232., 109.);
            let p = draw_camera(g, f, field, |_| None, &[], &mut scratch, camera);
            let mut fittings = Extent::default();
            assert!(
                scratch
                    .pieces
                    .windows(2)
                    .all(|pair| pair[0].depth <= pair[1].depth)
            );
            for piece in scratch.pieces.iter().filter(|p| p.slot == 4) {
                for point in piece.points {
                    fittings.include(point);
                }
            }
            let (lo, hi) = fittings.0.unwrap();
            assert_eq!(p.screen((lo + hi) * 0.5), (field.cx(), field.cy()));
            let mut pieces = Vec::new();
            collect(&g.f.model, f, &[], &mut pieces, View::Fixed);
            let mut legs: Vec<_> = pieces
                .into_iter()
                .filter(|p| p.slot == 4 && p.tag != 0)
                .collect();
            legs.sort_by_key(|p| p.tag);
            assert_eq!(legs.len(), 4);
            legs
        };
        let stowed = legs(&mut g, &f);
        let revision = g.f.model.revision;
        f.toggle_gear();
        f.step(2.4);
        let deployed = legs(&mut g, &f);
        assert_eq!(g.f.model.revision, revision);
        for (a, b) in stowed.iter().zip(deployed) {
            assert_eq!(a.tag, b.tag);
            assert_ne!(a.points, b.points);
        }
    }
}
