//! Static scenery in the launch pad's tangent plane. The VAB doors face
//! south (+Z). The flight deck and the vehicle are separate draws.
use super::*;
use astral_explorers::facilities::{self as site, Block, Dish};

const APRON: u32 = 0x72818aff;
const GLASS: u32 = 0x235678ff;
const SKY: u32 = 0x65b4dcff;
const ORANGE: u32 = 0xef6126ff;
const RED: u32 = 0xff4242ff;
const SHADOW_RECEIVER: u32 = 0x4000_0003;

pub(crate) fn append(mesh: &mut Mesh, strip: bool) {
    let first = mesh.vertices.len();
    let mut b = Builder {
        out: mesh,
        part: 2,
        origin: [0.; 3],
        sides: 36,
    };
    pad(&mut b);
    b.part = 1;
    b.origin = site::VAB;
    hangar(&mut b);
    b.part = 3;
    b.origin = site::STATION;
    station(&mut b);
    b.part = 4;
    b.origin = site::PLANE_HANGAR;
    b.section(site::PLANE_SHED, HULL);
    b.section(site::PLANE_ROOF, IRON);
    b.section(site::PLANE_DOOR, STEEL);
    for i in -4..=4 {
        b.slab([3. * i as f32, 4.5, 10.31], [0.12, 8.8, 0.04], INK);
    }
    b.slab([0., 9.5, 10.1], [31., 0.6, 0.3], GOLD);
    b.origin = [0.; 3];
    if strip {
        runway(&mut b);
    }
    // Keep Builder's facility IDs in logical for picking.
    for v in &mut b.out.vertices[first..] {
        v.part = SHADOW_RECEIVER;
    }
}

fn runway(b: &mut Builder) {
    use site::{RUNWAY_HALF_LENGTH as L, RUNWAY_HALF_WIDTH as W, RUNWAY_Z as Z};
    // Paint on the actual rotating terrain. Tessellate the spherical apron
    // so distant threshold markings do not float on the original tangent.
    let mut paint = |x0: f32, x1: f32, z0: f32, z1: f32, height: f32, color: u32| {
        let point = |x: f32, z: f32| {
            let r = astral_explorers::flight::EARTH_RADIUS;
            let rr = f64::from(x).powi(2) + f64::from(z).powi(2);
            [x, height - (rr / (r + (r * r - rr).sqrt())) as f32, z]
        };
        b.face(
            [point(x0, z0), point(x0, z1), point(x1, z1), point(x1, z0)],
            color,
        );
    };
    for i in 0..48 {
        let x = -L + 10. * i as f32;
        paint(x, x + 10., Z - W, Z + W, 0.035, 0x303b45ff);
        for edge in [-W + 0.7, W - 1.] {
            paint(x, x + 10., Z + edge, Z + edge + 0.3, 0.055, HULL);
        }
        if i % 2 == 0 {
            paint(x + 2., x + 9., Z - 0.24, Z + 0.24, 0.055, HULL);
        }
    }
    for x in [-L + 3., L - 12.] {
        for i in -3..=3 {
            let z = Z + i as f32 * 2.5;
            paint(x, x + 9., z - 0.55, z + 0.55, 0.065, HULL);
        }
    }
}

impl Builder<'_> {
    fn section(&mut self, Block(center, size): Block, color: u32) {
        self.slab(center, size, color);
    }

    fn slab(&mut self, center: V, size: V, color: u32) {
        let origin = self.origin;
        self.origin = add(origin, center);
        self.block(0., 0., 0., size, color);
        self.origin = origin;
    }

    fn ribbon(&mut self, [x, y, z]: V, width: f32, panes: usize) {
        self.slab([x, y, z], [width, 1.75, 0.3], INK);
        let pitch = width / panes as f32;
        for i in 0..panes {
            let a = x - width * 0.5 + pitch * (i as f32 + 0.5);
            self.pane([a, y, z + 0.19], pitch - 0.28, 1.32);
        }
    }

    fn pane(&mut self, [x, y, z]: V, width: f32, height: f32) {
        let i = self.out.vertices.len() as u32;
        for (level, color) in [(-0.5, INK), (0.28, GLASS), (0.5, SKY)] {
            for side in [-0.5, 0.5] {
                self.vertex(
                    [x + side * width, y + level * height, z],
                    [0., 0., 1.],
                    color,
                );
            }
        }
        self.out.indices.extend([
            i,
            i + 1,
            i + 3,
            i,
            i + 3,
            i + 2,
            i + 2,
            i + 3,
            i + 5,
            i + 2,
            i + 5,
            i + 4,
        ]);
    }

    fn mast(&mut self, [x, y, z]: V, height: f32) {
        self.tube([x, y, z], [x, y + height, z], 0.16, INK);
        self.slab([x, y + height, z], [0.6, 0.65, 0.6], RED);
    }
}

fn hangar(b: &mut Builder) {
    let h = site::HALL_HEIGHT;
    b.section(site::HALL, HULL);
    b.section(site::HALL_BASE, IRON);
    b.slab([0., h - 3.5, 0.], [44.4, 2.1, 35.4], ORANGE);
    b.slab([0., h, 0.], [45., 1.1, 36.], INK);
    b.section(site::HALL_ROOF, PANEL);
    for i in -3..=3 {
        b.slab(
            [5.2 * i as f32, 0.5 * h, -17.55],
            [0.55, h - 0.4, 0.7],
            STEEL,
        );
    }
    b.section(site::DOOR, INK);
    let panels = 24;
    let pitch = (site::DOOR_HEIGHT - 1.) / panels as f32;
    for s in [-1., 1.] {
        for i in 0..panels {
            let y = 0.5 + pitch * (i as f32 + 0.5);
            b.slab(
                [s * 5.65, y, 18.3],
                [10.9, pitch - 0.2, 0.32],
                if i % 4 == 0 { IRON } else { 0x687f95ff },
            );
            b.slab(
                [s * 5.65, y + 0.40 * pitch, 18.45],
                [10.9, 0.19, 0.18],
                STEEL,
            );
        }
        b.section(site::door_column(s), PANEL);
        b.section(site::corner_column(s), STEEL);
        let windows = site::DOOR_HEIGHT - 5.;
        b.slab(
            [s * 17., 5. + 0.5 * windows, 17.65],
            [4.6, windows, 0.45],
            INK,
        );
        for i in 0..30 {
            b.pane(
                [s * 17., 5. + windows * (i as f32 + 0.5) / 30., 18.],
                3.8,
                2.8,
            );
        }
        for i in -3..=3 {
            b.slab(
                [22. * s, 0.5 * h, 4.7 * i as f32],
                [0.7, h - 0.4, 0.55],
                STEEL,
            );
        }
        for y in [0.25 * h, 0.5 * h, 0.75 * h] {
            b.slab([22. * s, y, 0.], [0.76, 1.6, 35.], PANEL);
        }
        b.slab([22.5 * s, h - 22., 0.], [0.6, 19., 19.], PANEL);
        insignia(b, [22.9 * s, h - 22., 0.], [0., 0., -s], 2.8);
        b.slab([s * 9., h + 1.25, 0.], [6., 0.5, 28.], IRON);
        for i in -3..=3 {
            b.slab([s * 9., h + 1.65, 4. * i as f32], [5.4, 0.3, 3.5], SKY);
        }
        let x = site::ANNEX_X * s;
        b.slab([x, 6., 1.], site::ANNEX_SIZE, PANEL);
        b.slab([x, 12., 1.], [13., 0.8, 26.], IRON);
        b.ribbon([x, 9., 13.6], 11., 5);
        b.slab([x, 2.5, 13.6], [6., 5., 0.5], INK);
        b.slab([x, 5.2, 14.], [7., 0.4, 1.5], GOLD);
        for z in [-6., -1., 4.] {
            b.slab([x, 13., z], [6., 1.4, 3.5], STEEL);
            for dz in [-0.9, 0., 0.9] {
                b.slab([x, 13.7, z + dz], [4.7, 0.2, 0.5], IRON);
            }
        }
        b.mast([19. * s, h + 1., -12.], 4.5);
    }
    b.section(site::LINTEL, GOLD);
    let sign = 0.5 * (h + site::DOOR_HEIGHT) - 1.;
    b.slab([0., sign, 17.9], [15., 10., 0.8], HULL);
    insignia(b, [0., sign, 18.35], [1., 0., 0.], 1.9);
}

fn insignia(b: &mut Builder, p: V, right: V, k: f32) {
    let normal = cross(right, [0., 1., 0.]);
    let point = |x, y| add(add(p, scale(right, x * k)), [0., y * k, 0.]);
    let i = b.out.vertices.len() as u32;
    for (x, y) in [
        (-3., -1.45),
        (0.9, 2.5),
        (0., -1.),
        (0.86, 1.5),
        (2.9, -1.45),
        (1.1, -1.),
    ] {
        b.vertex(point(x, y), normal, INK);
    }
    b.out.indices.extend([i, i + 2, i + 1, i + 3, i + 5, i + 4]);
    b.face(
        [
            point(-2.8, -2.25),
            point(2.8, -2.25),
            point(2.8, -1.75),
            point(-2.8, -1.75),
        ],
        GOLD,
    );
}

fn station(b: &mut Builder) {
    b.section(site::OFFICES, HULL);
    b.section(site::OFFICE_BASE, IRON);
    b.section(site::OFFICE_TRIM, ORANGE);
    b.section(site::OFFICE_ROOF, STEEL);
    b.ribbon([0., 6.75, 13.1], 38., 16);
    for s in [-1., 1.] {
        b.ribbon([s * 12., 3.4, 13.1], 12., 5);
        b.slab([s * 19.55, 6.65, 0.], [0.3, 1.7, 25.], GLASS);
    }
    b.section(site::ENTRANCE, INK);
    b.section(site::CANOPY, GOLD);
    for x in [-4., 4.] {
        b.slab([x, 2.2, 16.], [0.35, 4.4, 0.35], IRON);
    }
    b.lathe(&[
        (-12., 0., IRON),
        (-12., 5., STEEL),
        (-10., 6., INK),
        (-9., 6., 0),
    ]);
    for s in [-1., 1.] {
        b.tube([4. * s, 11., 0.], [0., 17., 0.], 0.82, HULL);
        b.tube([0., 11., 4. * s], [0., 17., 0.], 0.82, PANEL);
    }
    reflector(b, site::MAIN_DISH, 36);
    for side in [-1., 1.] {
        let dish = site::side_dish(side);
        let x = dish.center[0];
        b.slab([x, 10., 4.], [4., 1., 4.], IRON);
        b.tube([x, 10., 4.], [x, 13., 4.], 0.48, STEEL);
        reflector(b, dish, 16);
        b.mast([side * 18., 9.5, -10.], 6.);
    }
}

// Build about the vertical axis at unit radius, including the feed at
// the focus of y = 0.29 r². Transform the entire assembly in one pass.
fn reflector(parent: &mut Builder, dish: Dish, sides: u32) {
    let Dish {
        center,
        radius,
        direction,
    } = dish;
    let start = parent.out.vertices.len();
    let mut b = Builder {
        out: parent.out,
        origin: [0.; 3],
        part: parent.part,
        sides,
    };
    let depth = |t: f32| -site::CURVATURE * t * t;
    let focus = [0., 1. / (4. * site::CURVATURE), 0.];
    // Keep the collecting panels below clipping even in full sunlight.
    // Alternate sectors and shade the centre around the receiver mount.
    let sector = 2. * TAU / sides as f32;
    let rings = [
        INK, 0x63717fff, 0x798b9cff, 0x899bacff, 0x94a5b5ff, 0x9eafbeff, 0xa4b4c4ff, 0xb2c0d1ff,
    ];
    for j in 0..7 {
        let t = j as f32 / 7.;
        let end = (j + 1) as f32 / 7.;
        for i in 0..sides / 2 {
            let a = i as f32 * sector;
            let tint = if i % 2 == 0 { 0x10101000 } else { 0 };
            b.strip(
                (depth(t), t, a, sector, rings[j] - tint),
                (depth(end), end, a, sector, rings[j + 1] - tint),
                2,
            );
        }
        b.strip(
            (depth(end) + 0.025, end, 0., TAU, IRON),
            (depth(t) + 0.025, t, 0., TAU, STEEL),
            sides,
        );
    }
    b.lathe(&[
        (-0.28, 0.97, INK),
        (-0.305, 0.985, STEEL),
        (-0.305, 1.01, IRON),
        (-0.265, 1.01, IRON),
        (-0.265, 1., 0),
    ]);
    b.lathe(&[(0.025, 0.15, STEEL), (0.14, 0.11, INK), (0.14, 0., 0)]);
    for i in 0..sides / 2 {
        let a = i as f32 * 2. * TAU / sides as f32;
        let p = |r, offset| at(a, depth(r) + offset, r);
        // Radial ribs follow the back of the dish. A straight chord
        // between hub and rim would jut through its collecting surface.
        b.tube([0., -0.12, 0.], p(0.57, 0.08), 0.014, INK);
        b.tube(p(0.57, 0.08), p(1., 0.025), 0.014, INK);
    }
    for i in 0..4 {
        b.tube(
            at(i as f32 * FRAC_PI_2, depth(0.92), 0.92),
            focus,
            0.013,
            IRON,
        );
    }
    b.lathe(&[
        (-0.94, 0., GOLD),
        (-0.94, 0.047, ORANGE),
        (-0.82, 0.075, INK),
        (-0.8, 0.075, INK),
        (-0.8, 0., 0),
    ]);
    let y = unit(direction);
    let x = unit(cross([0., 1., 0.], y));
    let z = cross(x, y);
    let rotate = |p: V| add(add(scale(x, p[0]), scale(y, p[1])), scale(z, p[2]));
    let origin = add(parent.origin, center);
    for v in &mut b.out.vertices[start..] {
        v.pos = add(origin, scale(rotate(v.pos), radius));
        v.normal = rotate(v.normal);
    }
}

fn pad(b: &mut Builder) {
    b.sides = 64;
    // Leave the apron visible around the collar so the tower and tanks
    // cast shadows on the same concrete as the rest of the launch site.
    b.lathe(&[
        (0., 5.55, IRON),
        (-0.09, 5.75, APRON),
        (-0.09, 6.1, GOLD),
        (-0.09, 6.42, INK),
        (-0.09, 7.4, IRON),
        (0., 7.55, 0),
    ]);
    for i in 0..28 {
        let a = i as f32 * TAU / 28.;
        b.block(
            a,
            -0.12,
            6.9,
            [0.98, 0.07, 0.47],
            if i % 2 == 0 { GOLD } else { STEEL },
        );
    }
    b.sides = 24;
    b.origin = site::TOWER;
    b.section(site::FOOTING, IRON);
    b.section(site::SHAFT, INK);
    let span = site::POST;
    for x in [-span, span] {
        for z in [-span, span] {
            b.section(site::tower_post(x, z), ORANGE);
        }
    }
    // Slender truss members use fewer facets than the storage spheres.
    b.sides = 8;
    for i in 1..=site::LEVELS {
        let top = site::DECK_STEP * i as f32;
        let y = top - site::DECK_STEP;
        for s in [-span, span] {
            b.tube([s, y, -span], [s, top, span], 0.17, STEEL);
            b.tube([s, y, span], [s, top, -span], 0.17, STEEL);
            b.tube([-span, y, s], [span, top, s], 0.17, PANEL);
            b.tube([span, y, s], [-span, top, s], 0.17, PANEL);
        }
        b.section(site::platform(i), if i % 4 == 0 { ORANGE } else { IRON });
    }
    b.sides = 24;
    b.mast([-1., site::TOWER_HEIGHT, -1.], 4.8);
    for y in site::ARM_HEIGHTS {
        let a = site::ARM_ANGLE;
        b.block(a, -y, site::ARM_REACH, site::ARM_SIZE, ORANGE);
        b.block(
            a,
            -y - site::RAIL_HEIGHT,
            site::ARM_REACH,
            site::ARM_RAIL,
            GOLD,
        );
        b.tube(at(a, -y + 2.5, 2.), at(a, -y + 0.35, 5.8), 0.24, IRON);
    }
    b.origin = site::TANK_BANK;
    b.slab([0., 0.33, 0.], [16., 0.66, 6.], IRON);
    for y in [1.1, 1.95] {
        b.tube([-9., y, 2.5], [6., y, 2.5], 0.24, STEEL);
        b.tube([-9., y, 2.5], [-9., 0., 2.5], 0.24, STEEL);
    }
    for x in site::TANK_OFFSETS {
        b.origin = add(site::TANK_BANK, [x, 0., 0.]);
        b.lathe(&[
            (-site::TANK_HEIGHT, 0., HULL),
            (-8.7, 1., PANEL),
            (-8., site::TANK_RADIUS, HULL),
            (-6., site::TANK_RADIUS, ORANGE),
            (-5.3, site::TANK_RADIUS, HULL),
            (-1., site::TANK_RADIUS, IRON),
            (-1., 2.2, IRON),
            (0., 2.2, 0),
        ]);
        b.tube([0., 1.95, 2.56], [0., 1.95, 1.65], 0.32, ORANGE);
        b.tube([0., 1.1, 2.56], [0., 1.1, 1.65], 0.32, IRON);
    }
}

#[test]
fn site_has_four_pickable_facilities_and_keeps_launch_positions_clear() {
    let mut mesh = Mesh::default();
    append(&mut mesh, true);
    let mut heights = [0_f32; 5];
    for v in &mesh.vertices {
        assert!(matches!(v.logical, 1..=4));
        heights[v.logical as usize] = heights[v.logical as usize].max(v.pos[1]);
        assert_eq!(v.color & 255, 255);
        assert!(v.pos.into_iter().all(f32::is_finite));
        assert!((v.normal.into_iter().map(|x| x * x).sum::<f32>() - 1.).abs() < 1e-4);
        let [x, y, z] = v.pos;
        if y > 0.2 {
            for i in -3..=3 {
                assert!((x - 80. * i as f32).hypot(z) > 6.);
            }
        }
    }
    assert!(heights[1] > 45. && heights[2] > 30. && heights[3] > 30. && heights[4] > 10.);
    for &[a, b, c] in mesh.indices.as_chunks::<3>().0 {
        let [p, q, r] = [a, b, c].map(|i| &mesh.vertices[i as usize]);
        assert!(p.logical == q.logical && p.logical == r.logical);
        let n = cross(sub(q.pos, p.pos), sub(r.pos, p.pos));
        assert!(n.into_iter().map(|x| x * x).sum::<f32>() > 1e-12);
    }
}

#[test]
fn spaceport_tags_only_appended_vertices_as_shadow_receivers() {
    let mut without_runway = Mesh::default();
    append(&mut without_runway, false);
    let hull = [[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]].map(|pos| Vertex {
        pos,
        normal: [0., 0., 1.],
        color: HULL,
        part: GIMBAL,
        logical: 12,
        slot: 2,
    });
    let mut mesh = Mesh {
        vertices: hull.to_vec(),
        indices: vec![0, 1, 2],
        ..Default::default()
    };
    append(&mut mesh, true);

    let (original, site) = mesh.vertices.split_at(hull.len());
    assert_eq!(original, hull.as_slice());
    assert_eq!(&mesh.indices[..3], &[0, 1, 2]);
    assert!(site.iter().all(|v| v.part == SHADOW_RECEIVER));
    let (buildings, runway) = site.split_at(without_runway.vertices.len());
    assert_eq!(buildings, without_runway.vertices.as_slice());
    assert!(!runway.is_empty());
    assert!(runway.iter().all(|v| v.logical == 4));
}
