//! Convert the sculpture into retained native mesh ranges once. The camera,
//! skeletal transforms and expression selection stay out of the mesh.
use super::super::{Mesh as Hull, Skin, Span, VISOR_LIGHT, Vertex as HullVertex, imported};
use super::*;
use astral_explorers::render::{ALBEDO_BYTES, MemberPose};
use motion::{CHEST, FEELER, HEAD};
use std::sync::OnceLock;

pub(in crate::vehicle::yaktoron) const BLEND: u32 = 0x4000_0004;
const LOOKS: usize = face::SHAPES.len() + 1;

pub(crate) struct Costume {
    base: usize,
    skin: Skin,
    pub body: Span,
    pub helmet: Span,
    pub antenna: [Span; 2],
    pub cover: [Span; 2],
    pub visor: Span,
    pub eyes: [Span; LOOKS],
    pub mouth: [Span; LOOKS],
}

struct Compiled {
    vertices: Vec<HullVertex>,
    indices: Vec<u32>,
    patch: std::ops::Range<usize>,
    accents: Vec<(usize, Accent)>,
    pieces: Costume,
}

fn bind() -> &'static Pose {
    static BIND: OnceLock<Pose> = OnceLock::new();
    BIND.get_or_init(motion::bind)
}

fn vertex(v: &Vertex, part: u32, alpha: u8) -> HullVertex {
    let xyz = |p: Vec3| [p.x as f32, p.y as f32, p.z as f32];
    // Native hull paints are sRGB, whereas glTF vertex colors are linear.
    let [r, g, b] = v.color.map(|x| {
        let s = if x < 0.0031308 {
            12.92 * x
        } else {
            1.055 * x.powf(1. / 2.4) - 0.055
        };
        (255. * s).round() as u8
    });
    let blended = v.weights[1] > 0.;
    HullVertex {
        pos: xyz(v.pos),
        normal: xyz(v.normal),
        color: u32::from_be_bytes([r, g, b, alpha]),
        part: if blended { BLEND } else { part },
        // A crew draw never owns an assembly pick. Carry its second
        // bone and normalised 16-bit weight here (see vehicleVertex).
        logical: if blended {
            u32::from(v.joints[1]) | ((v.weights[1] * 65535.).round() as u32) << 16
        } else {
            0
        },
        slot: u32::from(v.joints[0]),
    }
}

fn compile() -> Compiled {
    let rest = bind();
    let outfit = suit::build(rest, true);
    let mut skin = Mesh {
        live: true,
        ..Default::default()
    };
    skin.head(rest);
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    // Keep sparse paint weights on the CPU, outside the shared GPU layout.
    let mut accents = Vec::new();
    let mut bake = |mesh: &Mesh, start: usize| {
        accents.extend(
            mesh.vertices
                .iter()
                .enumerate()
                .filter_map(|(i, v)| v.accent.map(|paint| (start + i, paint))),
        );
    };
    // Group by joint for the independently pivoting head and antennae.
    // The suit from the collar down shares a single skinned draw.
    let mut batches: [Vec<u32>; 6] = Default::default();
    let mut add = |mesh: &Mesh, part: u32, alpha: u8| {
        bake(mesh, vertices.len());
        let start = vertices.len() as u32;
        vertices.extend(mesh.vertices.iter().map(|v| vertex(v, part, alpha)));
        for tri in mesh.indices.chunks_exact(3) {
            let slot = mesh.vertices[tri[0] as usize].joints[0] as usize;
            let group = if (HEAD..=FEELER + 1).contains(&slot) {
                slot - HEAD + 1
            } else {
                0
            };
            let target = if alpha < 255 { group + 2 } else { group };
            batches[target].extend(tri.iter().map(|i| i + start));
        }
    };
    add(&outfit.shell, 0, 255);
    add(&skin, VISOR_LIGHT, 255);
    add(&outfit.radomes, 0, 64);
    let patch = vertices.len()..vertices.len() + outfit.flag.vertices.len();
    for (v, [u, t]) in outfit.flag.vertices.iter().zip(outfit.uv) {
        let mut v = vertex(v, 0, 255);
        v.color = ((u * 1024.) as u32) | (((t * 1024.) as u32) << 16);
        vertices.push(v);
    }
    batches[0].extend(outfit.flag.indices.iter().map(|i| patch.start as u32 + i));
    let [body, helmet, left, right, left_cover, right_cover] = batches.map(|batch| {
        let start = indices.len() as u32;
        indices.extend(batch);
        start..indices.len() as u32
    });
    let mut append = |mesh: Mesh, part: u32, glass: bool| {
        bake(&mesh, vertices.len());
        let base = vertices.len() as u32;
        let start = indices.len() as u32;
        vertices.extend(mesh.vertices.iter().map(|v| {
            // The visor is clear at the centre with a stronger tint near the gasket.
            let alpha = if glass {
                (12. + (0.55 - v.color[0]).max(0.) * 78.) as u8
            } else {
                255
            };
            vertex(v, part, alpha)
        }));
        indices.extend(mesh.indices.iter().map(|i| i + base));
        start..indices.len() as u32
    };
    let visor = append(outfit.glass, 0, true);
    let mut eyes = std::array::from_fn(|_| 0..0);
    let mut mouth = std::array::from_fn(|_| 0..0);
    for look in std::iter::once(Look::Rest).chain(face::SHAPES.map(|(_, l)| l)) {
        let (mesh, split) = face::features(rest.joints[HEAD], look, true);
        let span = append(mesh, VISOR_LIGHT, false);
        let mid = span.start + split as u32;
        eyes[look as usize] = span.start..mid;
        mouth[look as usize] = mid..span.end;
    }
    Compiled {
        vertices,
        indices,
        patch,
        accents,
        pieces: Costume {
            base: 0,
            skin: Skin::default(),
            body,
            helmet,
            antenna: [left, right],
            cover: [left_cover, right_cover],
            visor,
            eyes,
            mouth,
        },
    }
}

fn flag_layer(out: &mut Hull) -> Option<u32> {
    let page = crate::platform::yex_flag()?;
    let images = &mut out.imports;
    if page.len() != ALBEDO_BYTES {
        return None;
    }
    if !images.pixels.ends_with(page) {
        if images.pixels.len() / ALBEDO_BYTES >= u8::MAX as usize {
            return None;
        }
        images.pixels.extend_from_slice(page);
        images.revision += 1;
    }
    Some((images.pixels.len() / ALBEDO_BYTES) as u32)
}

fn costume() -> &'static Compiled {
    static COSTUME: OnceLock<Compiled> = OnceLock::new();
    COSTUME.get_or_init(compile)
}

impl Compiled {
    fn paint_accents(&self, out: &mut [HullVertex], skin: Skin) {
        for &(index, accent) in &self.accents {
            out[index].color = skin.accent(self.vertices[index].color, accent);
        }
    }
}

impl Costume {
    // Use the shared, untinted mesh as the source, even when two pilots
    // have identical equipment and reuse one retained vertex buffer.
    pub(crate) fn recolor(&mut self, out: &mut Hull, skin: Skin) -> bool {
        if self.skin == skin {
            return false;
        }
        self.skin = skin;
        let mesh = costume();
        for (v, source) in out.vertices[self.base..].iter_mut().zip(&mesh.vertices) {
            if source.part == VISOR_LIGHT {
                v.color = skin.paint(source.color);
            }
        }
        mesh.paint_accents(&mut out.vertices[self.base..], skin);
        true
    }
}

pub(crate) fn install(out: &mut Hull) -> Costume {
    let mesh = costume();
    let base = out.vertices.len();
    let offset = out.indices.len() as u32;
    let page = flag_layer(out);
    out.vertices.extend_from_slice(&mesh.vertices);
    mesh.paint_accents(&mut out.vertices[base..], Skin::default());
    for v in &mut out.vertices[base + mesh.patch.start..base + mesh.patch.end] {
        if let Some(layer) = page {
            v.part = imported::TEXTURED | (layer << 8);
        } else {
            v.color = 0x082343ff;
        }
    }
    out.indices
        .extend(mesh.indices.iter().map(|i| i + base as u32));
    let shift = |r: &Span| r.start + offset..r.end + offset;
    let p = &mesh.pieces;
    Costume {
        base,
        skin: Skin::default(),
        body: shift(&p.body),
        helmet: shift(&p.helmet),
        antenna: p.antenna.each_ref().map(shift),
        cover: p.cover.each_ref().map(shift),
        visor: shift(&p.visor),
        eyes: p.eyes.each_ref().map(shift),
        mouth: p.mouth.each_ref().map(shift),
    }
}

pub(crate) struct Animation {
    pub head: Joint,
    pub antennae: [Joint; 2],
    pub chest: Joint,
    pub members: Span,
}

fn relative(current: Joint, rest: Joint) -> Joint {
    // Current pose times inverse bind, in mesh coordinates.
    let rotate =
        |v: Vec3| current.x * rest.x.dot(v) + current.y * rest.y.dot(v) + current.z * rest.z.dot(v);
    Joint {
        origin: current.origin - rotate(rest.origin),
        x: rotate(Vec3::X),
        y: rotate(Vec3::Y),
        z: rotate(Vec3::Z),
        ..current
    }
}

pub(crate) fn animate(
    gait: Gait,
    phase: f64,
    support: Support,
    turn: Vec3,
    load: f64,
    flex: Option<&mut Vec<MemberPose>>,
    surface: Option<&motion::Surface<'_>>,
) -> Animation {
    let mut sample = motion::sample(gait, phase, true, support, surface);
    let rest = bind();
    // A portrait is a head camera with a fixed shoulder frame, even
    // when the trunk is folded flat against the climbing surface.
    if flex.is_none() {
        sample.joints[HEAD].origin = rest.joints[HEAD].origin;
        sample.joints[CHEST] = rest.joints[CHEST];
    }
    for (n, j) in sample.joints[HEAD..=FEELER + 1].iter_mut().enumerate() {
        *j = j
            .turn(Vec3::X, turn.x)
            .turn(Vec3::Y, turn.y)
            .turn(Vec3::Z, turn.z);
        if n != 0 {
            *j = j.turn(j.z, if n == 1 { load } else { -load });
        }
    }
    suit::seat_antennae(&mut sample);
    let pose = |i: usize| relative(sample.joints[i], rest.joints[i]);
    let members = if let Some(flex) = flex {
        let start = flex.len() as u32;
        let count = sample.joints.len();
        let mut header = [0.; 8];
        header[7] = count as f32;
        flex.push(header);
        flex.extend((0..count).map(|i| {
            let j = pose(i);
            let [x, y, z, w] = rotation(j.x, j.y, j.z);
            [
                x,
                y,
                z,
                w,
                j.origin.x as f32,
                j.origin.y as f32,
                j.origin.z as f32,
                0.,
            ]
        }));
        start..flex.len() as u32
    } else {
        0..0
    };
    Animation {
        head: pose(HEAD),
        antennae: [pose(FEELER), pose(FEELER + 1)],
        chest: sample.joints[CHEST],
        members,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skin_switches_repaint_all_cheeks_and_only_the_fingertips_on_the_suit() {
        let mut hull = Hull::default();
        let mut suit = install(&mut hull);
        let original: Vec<_> = hull.vertices.iter().map(|v| v.color).collect();
        let tone = Skin::for_pilot(15);
        assert!(suit.recolor(&mut hull, tone));
        assert!(!suit.recolor(&mut hull, tone));
        for span in [&suit.helmet]
            .into_iter()
            .chain(&suit.eyes)
            .chain(&suit.mouth)
        {
            assert!(
                hull.indices[span.start as usize..span.end as usize]
                    .iter()
                    .any(|&i| hull.vertices[i as usize].color != original[i as usize])
            );
        }
        let mut fingers = std::collections::BTreeSet::new();
        let mut tips = vec![false; hull.vertices.len()];
        let mut cheeks = vec![false; hull.vertices.len()];
        for &(i, accent) in &costume().accents {
            let v = &hull.vertices[i];
            match accent {
                Accent::Fingertip { amount, .. } => {
                    tips[i] = true;
                    if amount == 1. {
                        assert_ne!(v.color, original[i]);
                        fingers.insert(v.slot as usize);
                    }
                }
                Accent::Blush(w) if w == 1. => {
                    assert_ne!(v.color, original[i]);
                    cheeks[i] = true;
                }
                _ => {}
            }
        }
        // Four digits on each palm and hand, none on the two feet.
        let first = motion::DIGITS;
        let expected = (first..first + 24).filter(|i| (i - first) % 12 >= 4);
        assert!(fingers.into_iter().eq(expected));
        for span in &suit.mouth {
            let centres = hull.indices[span.start as usize..span.end as usize]
                .iter()
                .filter(|&&i| cheeks[i as usize])
                .collect::<std::collections::BTreeSet<_>>();
            assert_eq!(centres.len(), 2);
        }
        for (i, (v, &old)) in hull.vertices.iter().zip(&original).enumerate() {
            if v.part != VISOR_LIGHT && !tips[i] {
                assert_eq!(v.color, old);
            }
        }
        assert!(suit.recolor(&mut hull, Skin::default()));
        assert!(
            hull.vertices
                .iter()
                .zip(original)
                .all(|(v, old)| v.color == old)
        );
    }

    #[test]
    fn native_skin_follows_the_same_six_limbs_as_the_export() {
        let mut hull = Hull::default();
        let suit = install(&mut hull);
        let rest = bind();
        let mut flex = vec![[0.; 8]; 3];
        let mut used = vec![false; rest.joints.len()];
        for (gait, _, _) in CLIPS {
            let phase = 0.317;
            let sample = pose(gait, phase);
            let animated = animate(
                gait,
                phase,
                Support::Plane,
                Vec3::ZERO,
                0.,
                Some(&mut flex),
                None,
            );
            let first = animated.members.start as usize;
            assert_eq!(flex[first][7] as usize, sample.joints.len());
            let members = &flex[first + 1..animated.members.end as usize];
            for id in &hull.indices[suit.body.start as usize..suit.body.end as usize] {
                let v = &hull.vertices[*id as usize];
                let [x, y, z] = v.pos.map(f64::from);
                let p = Vec3::new(x, y, z);
                let mut height = 0.;
                let weight = if v.part == BLEND {
                    f64::from(v.logical >> 16) / 65535.
                } else {
                    0.
                };
                for (joint, w) in [(v.slot, 1. - weight), (v.logical & 65535, weight)] {
                    if w == 0. {
                        continue;
                    }
                    let i = joint as usize;
                    used[i] = true;
                    let [x, y, z, q, a, b, c, _] = members[i].map(f64::from);
                    let u = Vec3::new(x, y, z);
                    let shader = p + u.cross(u.cross(p) + p * q) * 2. + Vec3::new(a, b, c);
                    let base = rest.joints[i];
                    let d = p - base.origin;
                    let local = Vec3::new(d.dot(base.x), d.dot(base.y), d.dot(base.z));
                    let expected = sample.joints[i].at(local);
                    assert!((shader - expected).len() < 1e-6, "{gait:?} {}", base.name);
                    height += shader.y * w;
                }
                assert!(height >= -1e-5, "{gait:?} at {height}");
            }
        }
        assert!(used[motion::LIMBS..].iter().all(|&v| v));
    }

    #[test]
    fn boots_and_both_pairs_of_gloves_clear_a_sloping_surface_in_the_live_skin() {
        let normal = Vec3::new(-0.12, 1., 0.075).normalized();
        let slope = |x, z| Some((0.12 * x - 0.075 * z, normal));
        let mut hull = Hull::default();
        let suit = install(&mut hull);
        let mut clearances = [f64::INFINITY; 6];
        for frame in 0..12 {
            let mut flex = Vec::new();
            animate(
                Gait::Climb,
                frame as f64 / 12.,
                Support::Plane,
                Vec3::ZERO,
                0.,
                Some(&mut flex),
                Some(&slope),
            );
            for &index in &hull.indices[suit.body.start as usize..suit.body.end as usize] {
                let v = &hull.vertices[index as usize];
                let slot = v.slot as usize;
                if !(motion::LIMBS..motion::DIGITS).contains(&slot)
                    || (slot - motion::LIMBS) % 3 != 2
                {
                    continue;
                }
                let [x, y, z] = v.pos.map(f64::from);
                let p = Vec3::new(x, y, z);
                let gap = |i: usize| {
                    let [x, y, z, w, a, b, c, _] = flex[i + 1].map(f64::from);
                    let u = Vec3::new(x, y, z);
                    (p + u.cross(u.cross(p) + p * w) * 2. + Vec3::new(a, b, c)).dot(normal)
                };
                let mut d = gap(slot);
                if v.part == BLEND {
                    let weight = f64::from(v.logical >> 16) / 65535.;
                    d += weight * (gap((v.logical & 65535) as usize) - d);
                }
                let limb = (slot - motion::LIMBS) / 3;
                clearances[limb] = clearances[limb].min(d);
            }
        }
        // The tessellated pad has a rounded underside just above the
        // ideal plane. The small gloves use the same mesh at 75% scale.
        assert!(
            clearances.iter().all(|g| (-1e-6..0.0005).contains(g)),
            "{clearances:?}"
        );
    }

    #[test]
    fn both_uniform_patches_share_a_single_retained_albedo_page() {
        let mut hull = Hull::default();
        let mut previous_revision = None;
        for _ in 0..2 {
            hull.vertices.clear();
            hull.indices.clear();
            let suit = install(&mut hull);
            let textured = hull.indices[suit.body.start as usize..suit.body.end as usize]
                .iter()
                .map(|&i| &hull.vertices[i as usize])
                .filter(|v| v.part & imported::TEXTURED != 0)
                .collect::<Vec<_>>();
            assert_eq!(textured.len(), 12);
            assert!(
                textured
                    .iter()
                    .all(|v| v.slot as usize == CHEST && v.part == imported::TEXTURED | 1 << 8)
            );
            assert_eq!(hull.imports.pixels.len(), ALBEDO_BYTES);
            assert_eq!(
                *previous_revision.get_or_insert(hull.imports.revision),
                hull.imports.revision
            );
        }
    }
}
