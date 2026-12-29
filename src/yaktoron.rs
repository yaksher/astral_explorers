//! Retained YEx flight suit, manoeuvring hardware and boarding gantry.
use super::*;
use astral_explorers::flight::astronaut::{ARM_LENGTH, ARM_WIDTH};
use std::ops::Range;

#[path = "yaktoron/study.rs"]
mod study;
pub(crate) use study::{Gait, Joint, Look, Support, live::animate, relaxed, toggle};

#[path = "yaktoron/skin.rs"]
mod skin;
pub(crate) use skin::Skin;

type Span = Range<u32>;
#[path = "yaktoron/paraglider.rs"]
pub(crate) mod paraglider;

pub struct Rig {
    pub suit: study::live::Costume,
    pub pack: Span,
    pub harness: Span,
    pub riser: Span,
    pub wing: Span,
    pub brake_line: Span,
    pub handle: Span,
    pub tower: Span,
    pub jet: Span,
    pub bridge: Span,
    pub ladder: Span,
    pub rail: Span,
    pub step: Span,
    pub pane: Span,
    pub surround: Span,
}

const SEAL: u32 = 0x202739ff;
const LIGHT: u32 = 0x73f9efff;
/// Centre between the left and right line groups, above both antennae.
pub const YOKE: V = [0., 1.32, -0.12];
pub fn pulley(side: f32) -> V {
    [side * 0.425, 0.77, -0.096]
}
// Helmet lamps supply soft fill for the face, even in orbital shadow.
const VISOR_LIGHT: u32 = 0x4000_0002;

/// Outlet centers and exhaust axes in upper pack coordinates.
pub fn pack_nozzles(side: f32) -> [(V, V); 5] {
    let x = side * 0.211;
    [
        ([side * 0.291, 0.074, -0.226], [side, 0., 0.]),
        ([x, 0.176, -0.226], [0., 1., 0.]),
        ([x, -0.028, -0.226], [0., -1., 0.]),
        ([x, 0.074, -0.320], [0., 0., -1.]),
        ([x, 0.074, -0.132], [0., 0., 1.]),
    ]
}

impl Builder<'_> {
    fn oval(&mut self, p: V, axes: V, color: u32) {
        let detail = if axes[0] < 0.12 {
            6
        } else if axes[0] > 0.3 {
            18
        } else {
            10
        };
        let mut prev = (-1., 0.);
        for i in 1..=detail {
            let (s, c) = (i as f32 * PI / detail as f32).sin_cos();
            let next = (-c, if i == detail { 0. } else { s });
            let first = self.out.vertices.len();
            self.strip(
                (prev.0, prev.1, 0., TAU, color),
                (next.0, next.1, 0., TAU, color),
                detail * 2,
            );
            for v in &mut self.out.vertices[first..] {
                v.normal = unit(std::array::from_fn(|j| v.pos[j] / axes[j]));
                v.pos = std::array::from_fn(|j| p[j] + v.pos[j] * axes[j]);
            }
            prev = next;
        }
    }

    fn propulsion_pack(&mut self) {
        // Clip the manoeuvring pods to the two orange rails of the upper
        // pack. Keep the recorder, both flag panels and the waist free.
        let origin = self.origin;
        for side in [-1., 1.] {
            // Two orange release eyes flank the recorder, clear of the jets.
            self.box_at([side * 0.144, 0.187, -0.242], [0.046, 0.05, 0.06], GOLD);
            self.origin = add(origin, [side * 0.211, 0.074, -0.226]);
            self.block(0., 0., 0., [0.106, 0.159, 0.133], IRON);
            self.block(0., -0.029, 0., [0.099, 0.072, 0.142], HULL);
            self.origin = origin;

            for (exit, axis) in pack_nozzles(side) {
                let x = if axis[0] == 0. {
                    [1., 0., 0.]
                } else {
                    [0., 1., 0.]
                };
                let z = cross(x, axis);
                let orient = |[u, v, w]: V| add(add(scale(x, u), scale(axis, v)), scale(z, w));
                let first = self.out.vertices.len();
                self.lathe(&[
                    (0.064, 0.029, IRON),
                    (0.017, 0.041, COPPER),
                    (0.008, 0.042, STEEL),
                    (0., 0.035, HULL),
                    (0., 0.028, SEAL),
                    (0.021, 0.018, INK),
                    (0.026, 0., INK),
                ]);
                for vertex in &mut self.out.vertices[first..] {
                    vertex.pos = add(exit, scale(orient(vertex.pos), 0.7));
                    vertex.normal = orient(vertex.normal);
                }
            }
        }
    }

    fn harness(&mut self) {
        for side in [-1., 1.] {
            // The main load bypasses the steering toggles. These dark
            // webbing straps stay taut even with both brake lines released.
            let eye = [side * 0.144, 0.187, -0.242];
            let shoulder = [side * 0.376, 0.365, -0.251];
            let top = pulley(side);
            self.tube(eye, shoulder, 0.016, SEAL);
            self.tube(shoulder, top, 0.014, SEAL);
            self.oval(shoulder, [0.022; 3], STEEL);
            self.oval(top, [0.028; 3], GOLD);
        }
    }

    fn bridge(&mut self) {
        let end = ARM_LENGTH as f32;
        let side = ARM_WIDTH as f32 / 2.;
        self.block(0., 0.085, end / 2., [side * 2., 0.17, end], IRON);
        for i in 0..26 {
            let z = i as f32 * 0.25 + 0.125;
            self.block(
                0.,
                0.009,
                z,
                [1.56, 0.026, 0.232],
                if i % 2 == 0 { 0x617484ff } else { 0x566779ff },
            );
            if i % 5 == 2 {
                for sign in [-1., 1.] {
                    self.tube(
                        [0., 0.012, z - 0.11],
                        [sign * 0.18, 0.012, z + 0.06],
                        0.022,
                        GOLD,
                    );
                }
            }
        }
        for sign in [-1., 1.] {
            let x = side * sign;
            self.tube([x, 0., 0.], [x, 0., end], 0.07, GOLD);
            self.tube([x, 0.66, 0.], [x, 0.66, end], 0.031, GOLD);
            self.tube([x, 0.3, 0.], [x, 0.3, end], 0.02, STEEL);
            self.tube([x, -0.54, 0.], [x, -0.54, end], 0.07, INK);
            for j in 0..=8 {
                let z = j as f32 * end / 8.;
                self.tube([x, -0.53, z], [x, 0.65, z], 0.032, STEEL);
                self.tube([x, 0.65, z], [x, 0.72, z], 0.04, LIGHT);
                if j < 8 {
                    self.tube([x, -0.54, z], [x, 0., z + end / 8.], 0.035, STEEL);
                }
            }
        }
        self.tube([-side, 0.66, end], [side, 0.66, end], 0.035, GOLD);
    }
}

// The stock Friendship artwork has a solid window plate over the
// tapered forward panel. Its top and bottom rings meet the side seams
// at ±45 degrees. Open only those complete triangles in the active skin.
pub(crate) fn open_friendship(mesh: &mut Mesh, pod: Instance, slot: usize) -> bool {
    if pod.part != Part::FriendshipCommand {
        return false;
    }
    let axes = pod.transform();
    let top = axes.point([0.; 3]);
    let [right, up, out] = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]].map(|v| axes.direction(v));
    let panel = |i: u32| {
        let v = &mesh.vertices[i as usize];
        if v.slot as usize != slot || v.part & imported::TEXTURED == 0 {
            return false;
        }
        let [x, y, z] = sub(v.pos, top);
        let dot = |[a, b, c]: V| a * x + b * y + c * z;
        (-1.72..-0.68).contains(&dot(up)) && dot(out) >= dot(right).abs() - 0.0001
    };
    let original = mesh.indices.len();
    let mut next = 0;
    for start in (0..original).step_by(3) {
        if mesh.indices[start..start + 3].iter().copied().all(panel) {
            continue;
        }
        if start != next {
            mesh.indices.copy_within(start..start + 3, next);
        }
        next += 3;
    }
    mesh.indices.truncate(next);
    next < original
}

pub fn build(out: &mut Mesh, inset: f32, friendship: bool) -> Rig {
    fn piece(out: &mut Mesh, make: impl FnOnce(&mut Builder<'_>)) -> Span {
        let start = out.indices.len() as u32;
        make(&mut Builder {
            out,
            origin: [0.; 3],
            part: 0,
            sides: 20,
        });
        start..out.indices.len() as u32
    }
    let suit = study::live::install(out);
    let mut part = |make: fn(&mut Builder<'_>)| piece(out, make);
    Rig {
        suit,
        pack: part(|b| b.propulsion_pack()),
        harness: part(|b| b.harness()),
        riser: part(|b| b.tube([0.; 3], [0., 1., 0.], 0.013, HULL)),
        wing: 0..0,
        brake_line: part(|b| b.tube([0.; 3], [0., 1., 0.], 0.011, GOLD)),
        handle: part(|b| {
            b.tube([0., -0.07, 0.], [0., 0.07, 0.], 0.021, IRON);
            for side in [-1., 1.] {
                b.oval([0., 0.074 * side, 0.], [0.029, 0.017, 0.029], GOLD);
            }
        }),
        jet: part(|b| {
            let ring = |depth, radius, color| (depth, radius, 0., TAU, color);
            let bloom = ring(-0.079, 0.026, 0x83d8ffd0);
            b.strip(ring(0., 0.020, 0xd4fcffff), bloom, 12);
            b.strip(bloom, ring(-0.38, 0., 0x419aff00), 12);
        }),
        bridge: part(|b| b.bridge()),
        tower: part(|b| {
            for s in [-1., 1.] {
                let x = s * 0.78;
                for z in [5.09, 6.36] {
                    b.tube([x, 0., z], [x, -1., z], 0.082, IRON);
                    b.tube([x, 0., z], [x, -0.08, z], 0.103, GOLD);
                    b.tube([x, 0., z], [-x, -1., z], 0.04, STEEL);
                }
                b.tube([x, 0., 5.09], [x, -1., 6.36], 0.05, STEEL);
                b.tube([x, -1., 5.09], [x, 0., 6.36], 0.05, STEEL);
            }
        }),
        step: part(|b| {
            // Unit depth, stretched from the top rung back to the pod.
            b.block(0., 0.034, -0.5, [0.76, 0.068, 1.], STEEL);
            for x in [-0.32, 0.32] {
                b.tube([x, -0.04, 0.], [x, -0.04, -1.], 0.04, IRON);
            }
        }),
        rail: part(|b| {
            for x in [-0.32, 0.32] {
                b.tube([x, 0., -0.26], [x, 1.03, -0.26], 0.022, GOLD);
                b.tube([x, 0., -0.26], [x, 0.12, -0.26], 0.042, STEEL);
                b.oval([x, 1.03, -0.26], [0.035; 3], SEAL);
            }
        }),
        ladder: part(|b| {
            for x in [-0.32, 0.32] {
                b.tube([x, 0., -0.26], [x, -1., -0.26], 0.034, GOLD);
            }
            for j in 0..3 {
                let y = -(j as f32 + 0.5) / 3.;
                b.tube([-0.32, y, -0.26], [0.32, y, -0.26], 0.035, STEEL);
            }
        }),
        surround: piece(out, |b| {
            if !friendship {
                return;
            }
            let at_edge = |d: f32, r: f32, c: u32| (d, r, -FRAC_PI_4, FRAC_PI_2, c);
            for (d, r) in [(0.692, 0.554), (1.707, 0.908)] {
                b.strip(
                    at_edge(d - 0.018, r + 0.002, STEEL),
                    at_edge(d + 0.018, r + 0.015, IRON),
                    10,
                );
            }
            b.block(0., 1.268, -0.065, [0.818, 0.948, 0.12], INK);
            b.block(0., 1.65, 0.443, [0.724, 0.162, 0.404], IRON);
            for side in [-1., 1.] {
                let angle = side * FRAC_PI_4;
                b.tube(
                    at(angle, 0.692, 0.554),
                    at(angle, 1.707, 0.908),
                    0.021,
                    STEEL,
                );
                let grip = |y| [0.24 * side, y, 0.502];
                b.tube(grip(-1.611), grip(-1.404), 0.028, INK);
                b.tube(grip(-1.424), grip(-1.404), 0.031, GOLD);
            }
        }),
        pane: piece(out, |b| {
            if friendship {
                b.strip(
                    (0.692, 0.554, -FRAC_PI_4, FRAC_PI_2, 0x9ae4ff41),
                    (1.707, 0.908, -FRAC_PI_4, FRAC_PI_2, 0x539fc727),
                    10,
                );
                b.block(0., 1.60, 0.888, [0.20, 0.035, 0.05], GOLD);
                return;
            }
            let inset = inset / Spec::POD_SCALE;
            b.strip(
                (2.16, 1.127 - inset, -0.82, 1.64, INK),
                (2.66, 1.31 - inset, -0.82, 1.64, IRON),
                18,
            );
            b.block(0., 2.44, 1.259 - inset, [0.31, 0.049, 0.063], GOLD);
            for (a, bottom, c, d) in [
                (1.31, 1.39, 0xb6f4ff88, 0x83dfff39),
                (1.39, 2.16, 0x72dbff32, 0x2a92bb47),
            ] {
                let edge = |y, color| (y, 0.796 + (y - 1.31) * 0.39 - inset, -0.82, 1.64, color);
                b.strip(edge(a, c), edge(bottom, d), 24);
            }
        }),
    }
}
