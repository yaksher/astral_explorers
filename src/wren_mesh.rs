//! Wren's glasshouse and engine fairing share a low, arched instrument deck.
//! X runs across the seats, +Z is up, and depth increases toward the tail.
use super::*;
use astral_explorers::craft::PropInstallation;

const IVORY: u32 = 0xfff8e6ff;
const BLUE: u32 = 0x183e69ff;
const RED: u32 = 0xe34327ff;
const GASKET: u32 = 0x102233ff;
const HOOD: f32 = 0.42;

/// A different stack member (or a turned mating plane) needs a full round
/// socket. A free nose or cabin retains its native contour after a split.
pub(super) fn round_socket(parts: &[Instance], slot: usize) -> bool {
    let part = parts[slot];
    let above = match part.part {
        Part::WrenCabin => true,
        Part::WrenProp | Part::WrenProp180 => false,
        _ => return false,
    };
    let Some(&mate) = parts.get(if above {
        slot.wrapping_sub(1)
    } else {
        slot + 1
    }) else {
        return false;
    };
    if part.floating || mate.floating || part.touching_diameter(mate, above).is_none() {
        return false;
    }
    let (nose, cabin) = if above { (mate, part) } else { (part, mate) };
    cabin.part != Part::WrenCabin
        || !nose.part.tractor()
        || !nose.exposed
        || sub(nose.direction([0., 0., 1.]), cabin.direction([0., 0., 1.]))
            .iter()
            .any(|x| x.abs() > 0.001)
}

#[derive(Clone, Copy)]
struct Ring {
    depth: f32,
    radius: f32,
    crown: f32,
}

impl Ring {
    fn point(self, a: f32) -> V {
        let mut p = at(a, self.depth, self.radius);
        if p[2] > 0. {
            p[2] *= self.crown;
        }
        p
    }

    fn normal(self, a: f32, slope: V) -> V {
        let (s, c) = a.sin_cos();
        unit(cross(
            slope,
            [c, 0., -s * if c > 0. { self.crown } else { 1. }],
        ))
    }
}

fn glass(t: f32) -> u32 {
    // Reflection of a pale horizon with a shaded brow beneath the roof.
    if t < 0.25 {
        crate::draw::mix(0x142638ff, 0x2d5064ff, 4. * t)
    } else {
        crate::draw::mix(0x5086a1ff, 0x132b46ff, (t - 0.25) / 0.75)
    }
}

impl Builder<'_> {
    fn end_plate(&mut self, ring: Ring, front: bool) {
        let center = [0., -ring.depth, 0.];
        for k in 0..48 {
            let point = |i| ring.point(i as f32 * TAU / 48.);
            let a = point(k);
            let b = point(k + 1);
            self.facet(
                if front {
                    [center, a, b]
                } else {
                    [center, b, a]
                },
                STEEL,
            );
        }
    }

    /// The cabin and both cowls use the same stripe boundaries at the joint.
    /// Narrow the broad navy band as it sweeps up into the aft shoulder.
    fn underside(&mut self, a: Ring, b: Ring, taper: [f32; 2]) {
        for side in [-1., 1.] {
            let bands = |t: f32| {
                [
                    FRAC_PI_2,
                    FRAC_PI_2 + 0.113 - t * 0.095,
                    FRAC_PI_2 + 0.168 - t * 0.135,
                    FRAC_PI_2 + 0.201 - t * 0.151,
                    FRAC_PI_2 + 0.422 - t * 0.357,
                    PI,
                ]
            };
            let start = bands(taper[0]);
            let end = bands(taper[1]);
            for (i, (color, n)) in [(IVORY, 1), (RED, 1), (IVORY, 1), (BLUE, 3), (IVORY, 10)]
                .into_iter()
                .enumerate()
            {
                let arc = |r: Ring, angles: [f32; 6]| {
                    let low = if side > 0. { angles[i] } else { -angles[i + 1] };
                    (r.depth, r.radius, low, angles[i + 1] - angles[i], color)
                };
                self.strip(arc(a, start), arc(b, end), n);
            }
        }
    }

    fn crown(&mut self, a: Ring, b: Ring, color: u32) {
        for k in -12..=12 {
            let angle = k as f32 * PI / 24.;
            let slope = sub(b.point(angle), a.point(angle));
            for ring in [a, b] {
                self.vertex(ring.point(angle), ring.normal(angle, slope), color);
            }
            if k > -12 {
                self.join(true, true);
            }
        }
    }

    pub(super) fn wren_cowl(&mut self, prop: &PropInstallation, round: bool) {
        let profile = &prop.casing[3..];
        let ring = |i| {
            let [depth, radius] = profile[i];
            let crown = if round {
                1.
            } else {
                [1., 0.72, 0.52, 0.46, HOOD, HOOD][i]
            };
            Ring {
                depth,
                radius,
                crown,
            }
        };
        self.end_plate(ring(0), true);
        for i in 0..profile.len() - 1 {
            let (a, b) = (ring(i), ring(i + 1));
            self.crown(a, b, if i == 0 { BLUE } else { IVORY });
            self.underside(a, b, [0.; 2]);
        }
        self.end_plate(ring(profile.len() - 1), false);

        // The twin scoops follow the conical nose. Each has a rolled lip,
        // a dark return and a recessed grille, ahead of the solid motor.
        for sign in [-1., 1.] {
            // Three swept cooling louvres just above the red stripe.
            // The rolled, raised edges follow the taper of the engine bay.
            let (a, b) = (ring(3), ring(4));
            for i in 0..3 {
                let vent = |t: f32, depth: f32, lift: f32| {
                    let angle = sign * (1.11 + 0.45 * t);
                    let u = 0.10 + 0.235 * i as f32 + 0.16 * t + depth;
                    let p = add(scale(a.point(angle), 1. - u), scale(b.point(angle), u));
                    add(p, [sign * lift, 0., lift * (1. - t)])
                };
                for step in 0..4 {
                    let t = step as f32 / 4.;
                    let edge = |d, h| [vent(t, d, h), vent(t + 0.25, d, h)];
                    let [p, q] = edge(0., 0.001);
                    let [r, s] = edge(0.052, 0.011);
                    let [u, v] = edge(0.127, 0.003);
                    for (mut points, color) in [([p, r, s, q], STEEL), ([r, u, v, s], GASKET)] {
                        if sign < 0. {
                            points.reverse();
                        }
                        self.face(points, color);
                    }
                }
            }
            let port = |a: f32, scale: f32, lift: f32| {
                let (s, c) = a.sin_cos();
                let x = 0.32 + 0.128 * scale * c;
                let z = 0.042 + 0.080 * scale * s;
                let r = x.hypot(z * if round { 1. } else { 1.65 });
                let d = if r < 0.345 {
                    0.30 + (r - 0.15) * (0.04 / 0.195)
                } else {
                    0.34 + (r - 0.345) * (0.13 / 0.15)
                };
                [sign * x, -(d - lift).max(0.30), z]
            };
            for j in 0..20 {
                let t = sign * TAU / 20.;
                let a = j as f32 * t;
                let b = a + t;
                let rim = |k, h| [port(a, k, h), port(b, k, h)];
                let [p, q] = rim(1., -0.02);
                let [r, s] = rim(0.95, 0.024);
                let [u, v] = rim(0.81, 0.024);
                let [w, x] = rim(0.76, 0.008);
                self.face([p, r, s, q], IVORY);
                self.face([r, u, v, s], BLUE);
                self.face([u, w, x, v], IRON);
                self.facet([port(0., 0., 0.026), x, w], BLACK);
            }
        }
    }

    fn windscreen(&mut self, hood: Ring, roof: Ring) {
        // The side post walks inboard as it rises. The triangular light
        // outboard of the post wraps onto the side of the cabin.
        for side in [-1., 1.] {
            for (lower, upper, paint, count) in [
                ([0., 0.031], [0., 0.030], Some(IVORY), 1),
                ([0.031, 0.051], [0.030, 0.048], Some(GASKET), 1),
                ([0.051, 1.301], [0.048, 0.750], None, 10),
                ([1.301, 1.324], [0.750, 0.777], Some(GASKET), 1),
                ([1.324, 1.406], [0.777, 0.859], Some(IVORY), 1),
                ([1.406, 1.431], [0.859, 0.887], Some(GASKET), 1),
                ([1.431, 1.532], [0.887, 1.532], None, 5),
                ([1.532, 1.555], [1.532, 1.555], Some(GASKET), 1),
                ([1.555, FRAC_PI_2], [1.555, FRAC_PI_2], Some(IVORY), 1),
            ] {
                let rows = [0., 0.07, 0.10, 0.25, 0.30, 0.62, 0.91, 0.94, 1.];
                for (i, pair) in rows.windows(2).enumerate() {
                    let color = |t| match i {
                        0 | 7 => IVORY,
                        1 | 6 => GASKET,
                        _ => paint.unwrap_or_else(|| glass(t)),
                    };
                    for j in 0..=count {
                        let f = if side > 0. { j } else { count - j } as f32 / count as f32;
                        let angle = |[a, b]: [f32; 2]| side * (a + (b - a) * f);
                        let (lo, hi) = (angle(lower), angle(upper));
                        let slope = sub(roof.point(hi), hood.point(lo));
                        let n = hood.normal(lo, slope);
                        let m = roof.normal(hi, slope);
                        for &t in pair {
                            let pos = add(hood.point(lo), scale(slope, t));
                            self.vertex(pos, unit(add(scale(n, 1. - t), scale(m, t))), color(t));
                        }
                        if j > 0 {
                            self.join(true, true);
                        }
                    }
                }
            }
        }
    }

    pub(super) fn wren_cabin(&mut self, radius: f32, height: f32, round: bool) {
        let front = Ring {
            depth: 0.,
            radius,
            crown: if round { 1. } else { HOOD },
        };
        let roof = Ring {
            depth: 0.60,
            radius,
            crown: 1.,
        };
        let tail = Ring {
            depth: height,
            ..roof
        };
        self.end_plate(front, true);
        self.windscreen(front, roof);
        self.crown(roof, tail, IVORY);
        self.end_plate(tail, false);
        for sign in [-1., 1.] {
            let side = Side {
                sign,
                radius,
                hinge: 0.,
                turn: (0., 1.),
            };
            if sign > 0. {
                side.window(self, 0.683, 1.517, 0.007, false);
            }
            side.window(self, 1.629, 2.30, 0.007, true);
        }
        self.underside(front, roof, [0.; 2]);
        self.underside(
            roof,
            Ring {
                depth: 1.61,
                ..roof
            },
            [0.; 2],
        );
        self.underside(
            Ring {
                depth: 1.61,
                ..roof
            },
            tail,
            [0., 1.],
        );
    }
}

// Develop the thin door skin and glazing on the cylindrical cabin, then
// swing the entire port leaf (glass and hardware included) about its post.
#[derive(Clone, Copy)]
struct Side {
    sign: f32,
    radius: f32,
    hinge: f32,
    turn: (f32, f32),
}

impl Side {
    fn point(self, d: f32, z: f32, relief: f32) -> V {
        let (s, c) = self.turn;
        let x = (self.radius * self.radius - z * z).sqrt() + relief - self.radius;
        let y = d - self.hinge;
        [
            self.sign * (self.radius + x * c + y * s),
            -(self.hinge + y * c - x * s),
            z,
        ]
    }

    fn normal(self, z: f32) -> V {
        let (s, c) = self.turn;
        let x = (self.radius * self.radius - z * z).sqrt();
        unit([self.sign * x * c, x * s, z])
    }

    fn sheet(self, b: &mut Builder<'_>, rows: &[(f32, f32, f32, u32)], relief: f32) {
        for (i, &(z, front, back, color)) in rows.iter().enumerate() {
            let ends = if self.sign < 0. {
                [front, back]
            } else {
                [back, front]
            };
            for d in ends {
                b.vertex(self.point(d, z, relief), self.normal(z), color);
            }
            if i > 0 {
                b.join(true, true);
            }
        }
    }

    fn window(self, b: &mut Builder<'_>, front: f32, back: f32, lift: f32, rear: bool) {
        let top = if rear { 0.390 } else { 0.412 };
        let aft_sweep = if rear { 0.188 } else { 0. };
        let mut rows = [(0., 0., 0., 0); 9];
        for (inset, face) in [(0., false), (0.023, true)] {
            for (row, (t, cut)) in rows.iter_mut().zip([
                (0., 0.063),
                (0.05, 0.021),
                (0.145, 0.),
                (0.24, 0.),
                (0.32, 0.),
                (0.57, 0.),
                (0.85, 0.),
                (0.95, 0.023),
                (1., 0.065),
            ]) {
                let z = 0.005 + inset + t * (top - 0.005 - 2. * inset);
                *row = (
                    z,
                    front + inset + cut,
                    back - inset - cut - t * aft_sweep,
                    if face { glass(t) } else { GASKET },
                );
            }
            self.sheet(b, &rows, lift + inset * 0.21);
        }
    }
}

impl Builder<'_> {
    pub(super) fn wren_door(&mut self, instance: Instance, open: bool) {
        let hatch = instance.boarding_hatch().unwrap();
        let front = -hatch.threshold[1] - 0.5 * hatch.panel.width;
        let rear = front + hatch.panel.width;
        let half = 0.5 * hatch.panel.height;
        let frame = Side {
            sign: -1.,
            radius: instance.width() * 0.5,
            hinge: front,
            turn: (0., 1.),
        };
        let leaf = Side {
            turn: if open { 1.94_f32.sin_cos() } else { (0., 1.) },
            ..frame
        };
        let start = self.out.vertices.len();
        let outline = |inset: f32| {
            [
                -half + inset,
                -0.419,
                -0.369,
                -0.32,
                -0.266,
                -0.204,
                -0.13,
                -0.108,
                -0.073,
                0.,
                0.08,
                0.16,
                0.23,
                0.30,
                0.368,
                0.42,
                half - inset,
            ]
            .map(|z| {
                let bevel = if z.abs() > 0.425 { 0.052 } else { 0. };
                (z, front + inset + bevel, rear - inset - bevel, GASKET)
            })
        };
        frame.sheet(self, &outline(0.), 0.006);
        let rows = outline(0.015);
        for pair in rows.windows(2) {
            let color = match pair[0].0 {
                -0.266 | -0.204 => BLUE,
                -0.108 => RED,
                _ => IVORY,
            };
            let paint = |(z, a, b, _)| (z, a, b, color);
            leaf.sheet(self, &[paint(pair[0]), paint(pair[1])], 0.012);
            if open {
                for end in [false, true] {
                    let p = |(z, a, b, _), off| leaf.point(if end { b } else { a }, z, off);
                    let [a, b] = [pair[0], pair[1]];
                    self.face([p(a, 0.012), p(b, 0.012), p(b, -0.009), p(a, -0.009)], IRON);
                }
            }
        }
        if open {
            leaf.sheet(self, &rows, -0.009);
        }
        leaf.window(self, front + 0.053, rear - 0.053, 0.019, false);
        for z in [-0.299, 0.10] {
            self.tube(
                frame.point(front, z, 0.016),
                frame.point(front, z + 0.063, 0.016),
                0.013,
                STEEL,
            );
        }
        // Offset pull, two short standoffs, and a shadowed backing plate.
        let pull = |d, off| leaf.point(d, -0.043, off);
        let (a, b) = (rear - 0.226, rear - 0.088);
        self.tube(pull(a, 0.011), pull(b, 0.011), 0.022, INK);
        for d in [a, b] {
            self.tube(pull(d, 0.015), pull(d, 0.045), 0.012, IRON);
        }
        self.tube(pull(a, 0.044), pull(b, 0.044), 0.013, HULL);
        let transform = instance.transform();
        for v in &mut self.out.vertices[start..] {
            v.pos = transform.point(v.pos);
            v.normal = transform.normal(v.normal);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "record close-ups for native replay on the main thread"]
    fn wren_hangar_views() {
        use crate::{Game, platform, touch_gesture::Delta};
        use astral_explorers::craft::Craft;
        let path = std::env::var("ASTRAL_WREN_CAPTURE").expect("KFR prefix");
        for (view, nose, yaw, elevation, zoom) in [
            ("side", "0322", -1.57, 0.06, 1.48_f32),
            ("front", "0322", -2.52, 0.26, 1.52),
            ("triple", "0324", -2.80, 0.23, 1.52),
            ("cabin", "0322", 2.05, 0.39, 1.46),
            ("trainer", "", -2.34, 0.13, 1.47),
            ("overhead", "", 2.62, 0.52, 1.39),
        ] {
            let mut game = Game::default();
            game.open_bench(true);
            let craft = if nose.is_empty() {
                let Ok(file) = std::env::var("ASTRAL_WREN_DESIGN") else {
                    continue;
                };
                crate::capture_craft(&file).unwrap()
            } else {
                Craft::decode(&format!("KSP19 0 1 ~{nose}a~0323a")).unwrap()
            };
            game.editor.replace(craft);
            let (az, el, mag) = game.editor.touch_camera_values();
            game.editor.touch_camera(Delta {
                orbit_x: ((az - yaw) / 0.008) as f32,
                orbit_y: ((elevation - el) / 0.007) as f32,
                pinch: (zoom / mag).ln(),
                ..Delta::default()
            });
            // Metal presentation needs the main thread. Export an ordinary
            // hangar packet here and replay it with the desktop executable.
            let mut input = platform::test_input();
            input.width = 1920.;
            input.height = 1200.;
            let frame = platform::test_record(&mut game, &input);
            std::fs::write(format!("{path}-{view}.kfr"), frame.encode().unwrap()).unwrap();
        }
    }

    #[test]
    fn wren_windows_and_deck_follow_the_mating_part_through_cached_edits() {
        use astral_explorers::craft::Craft;
        let c = Craft::decode("KSP19 0 1 ~0322a~0323a").unwrap();
        let mut parts = c.check().instances().to_vec();
        let cabin = parts[1];
        let mut cache = AssemblyCache::default();
        let mut mesh = Mesh::default();
        for mate in [Part::WrenCabin, Part::Fuselage, Part::WrenCabin] {
            parts[1] = Instance {
                part: mate,
                ..cabin
            };
            cache.build(&mut mesh, &parts, false);
            let crown = mesh
                .vertices
                .iter()
                .filter(|v| v.slot == 0 && (v.pos[1] + 1.2).abs() < 1e-5)
                .map(|v| v.pos[2])
                .fold(0_f32, f32::max);
            let expect = if mate == Part::WrenCabin {
                0.65 * HOOD
            } else {
                0.65
            };
            assert!((crown - expect).abs() < 1e-6);
            let mut fresh = Mesh::default();
            build(&mut fresh, &parts, false, &[], &[], None);
            assert_eq!(mesh.indices, fresh.indices);
            assert_eq!(mesh.vertices, fresh.vertices);
        }
        append_hatches(&mut mesh, &parts, &[], &[], None, None);
        let mut windows = [[false; 3]; 2];
        for v in mesh.vertices.iter().filter(|v| v.slot == 1) {
            let [x, y, z] = v.pos;
            assert!(v.normal.into_iter().all(f32::is_finite));
            if v.color == glass(0.25) || v.color == glass(0.32) {
                assert!(z > 0.);
                windows[usize::from(x > 0.)][if -y < 1.8 {
                    0
                } else if -y < 2.8 {
                    1
                } else {
                    2
                }] = true;
            }
        }
        assert_eq!(windows, [[true; 3]; 2]);
    }

    #[test]
    fn wren_blades_fill_their_own_disk_and_only_the_rotor_turns() {
        for part in [Part::WrenProp, Part::WrenProp180] {
            let prop = part.spec().prop_installation().unwrap();
            let radius = 0.5 * prop.diameter_m as f32;
            for round in [false, true] {
                let mut mesh = Mesh::default();
                let mut b = Builder {
                    out: &mut mesh,
                    origin: [0.; 3],
                    part: 0,
                    sides: 48,
                };
                b.wren_cowl(prop, round);
                b.tractor(prop, GIMBAL | 3, true);
                let mut tips: Vec<f32> = vec![];
                for v in &mesh.vertices {
                    let [x, y, z] = v.pos;
                    assert!(v.normal.iter().all(|v| v.is_finite()));
                    let r = x.hypot(z);
                    assert!((-1.20001..=0.).contains(&y));
                    if v.part == 0 {
                        assert!(
                            r <= 0.5 * prop.mount + 1e-6 && -y > prop.depth,
                            "{:?}",
                            v.pos
                        );
                    } else {
                        assert_eq!(v.part & !BLADE, GIMBAL | 3);
                        if r > 0.15 + 1e-5 {
                            assert_ne!(v.part & BLADE, 0);
                        }
                        assert!(r <= radius + 1e-6);
                        if r > 0.151 {
                            assert!((y + prop.depth).abs() <= prop.half, "{:?}", v.pos);
                        }
                        if r > radius - 1e-6 && !tips.iter().any(|a| (x.atan2(z) - a).cos() > 0.95)
                        {
                            tips.push(x.atan2(z));
                        }
                    }
                }
                assert_eq!(tips.len(), usize::from(prop.blades));
            }
        }
    }
}
