//! Space center dimensions in the original deck's tangent frame.
//! Metres, +X east, +Y up, +Z south. The deck itself belongs to the terrain.
use crate::{encounter::Piece, flight::Vec3};
use std::sync::LazyLock;

type Point = [f32; 3];

/// Center and full dimensions, relative to the building's origin.
#[derive(Clone, Copy)]
pub struct Block(pub Point, pub Point);

pub const VAB: Point = [-85., 0., -56.];
// The guided launch stack stands about 110 m above the apron. Leave
// vertical clearance for transport through the door and a crane deck.
pub const HALL_HEIGHT: f32 = 132.;
pub const DOOR_HEIGHT: f32 = 116.;
pub const HALL: Block = Block([0., HALL_HEIGHT * 0.5, 0.], [44., HALL_HEIGHT, 35.]);
pub const HALL_BASE: Block = Block([0., 2., 0.], [44.5, 4., 35.5]);
pub const HALL_ROOF: Block = Block([0., HALL_HEIGHT + 0.8, 0.], [45.5, 0.65, 36.5]);
pub const DOOR: Block = Block([0., DOOR_HEIGHT * 0.5, 17.6], [26., DOOR_HEIGHT, 1.25]);
pub const LINTEL: Block = Block([0., DOOR_HEIGHT - 0.2, 18.3], [27., 0.95, 1.8]);
pub const ANNEX_X: f32 = 27.;
pub const ANNEX_SIZE: Point = [12., 12., 25.];

/// A 480 m survey strip follows the unedited Earth apron, not a second collision floor.
pub const RUNWAY_HALF_LENGTH: f32 = 240.;
pub const RUNWAY_HALF_WIDTH: f32 = 12.;
pub const RUNWAY_Z: f32 = 65.;
pub const RUNWAY_START: Point = [-225., 0., RUNWAY_Z];
pub const PLANE_HANGAR: Point = [-100., 0., 20.];
pub const PLANE_SHED: Block = Block([0., 5., 0.], [35., 10., 20.]);
pub const PLANE_ROOF: Block = Block([0., 10.3, 0.], [36., 0.6, 21.]);
pub const PLANE_DOOR: Block = Block([0., 4.5, 10.15], [27., 9., 0.3]);

pub const STATION: Point = [85., 0., -56.];
pub const OFFICES: Block = Block([0., 4.4, 0.], [39., 8.8, 26.]);
pub const OFFICE_BASE: Block = Block([0., 0.75, 0.], [40., 1.5, 27.]);
pub const OFFICE_TRIM: Block = Block([0., 8.6, 0.], [40., 0.7, 27.]);
pub const OFFICE_ROOF: Block = Block([0., 9.2, 0.], [41., 0.65, 28.]);
pub const ENTRANCE: Block = Block([0., 2.2, 13.2], [6., 4.4, 0.7]);
pub const CANOPY: Block = Block([0., 4.6, 14.5], [10., 0.45, 4.]);

#[derive(Clone, Copy)]
pub struct Dish {
    pub center: Point,
    pub radius: f32,
    pub direction: Point,
}
pub const MAIN_DISH: Dish = Dish {
    center: [0., 19., 0.],
    radius: 14.,
    direction: [-0.65, 0.69, 0.49],
};
pub const CURVATURE: f32 = 0.29;

pub fn side_dish(side: f32) -> Dish {
    Dish {
        center: [16.6 * side, 13.5, 4.],
        radius: 3.4,
        direction: [0.47 * side, 0.63, 0.55],
    }
}

// Leave a 9.5 m clear radius for the S-IC fins, including the rail ends.
pub const TOWER: Point = [-13.5, 0., -11.5];
pub const FOOTING: Block = Block([0., 0.6, 0.], [7.6, 1.2, 7.6]);
pub const LEVELS: usize = 14;
pub const DECK_STEP: f32 = 8.;
pub const TOWER_HEIGHT: f32 = LEVELS as f32 * DECK_STEP;
pub const POST: f32 = 3.;
pub const SHAFT: Block = Block([0., TOWER_HEIGHT * 0.5, 0.], [2.1, TOWER_HEIGHT, 2.1]);
pub const ARM_HEIGHTS: [f32; 9] = [8., 24., 40., 48., 64., 72., 80., 96., 104.];
// Includes roof equipment, antennae and off-axis curvature allowance.
pub(crate) const SITE_HEIGHT: f64 = HALL_HEIGHT.max(TOWER_HEIGHT) as f64 + 7.;

pub fn tower_post(x: f32, z: f32) -> Block {
    Block([x, 0.5 * TOWER_HEIGHT, z], [0.55, TOWER_HEIGHT, 0.55])
}
pub fn platform(level: usize) -> Block {
    Block([0., level as f32 * DECK_STEP, 0.], [6.9, 0.48, 6.9])
}
pub fn door_column(side: f32) -> Block {
    let h = DOOR_HEIGHT + 0.4;
    Block([side * 12.9, 0.5 * h, 18.2], [1.8, h, 2.])
}
pub fn corner_column(side: f32) -> Block {
    let h = HALL_HEIGHT - 0.8;
    Block([side * 20.9, 0.5 * h, 17.8], [1.5, h, 1.5])
}
pub const ARM_ANGLE: f32 = 0.87;
pub const ARM_REACH: f32 = 4.7;
pub const ARM_SIZE: Point = [1.55, 0.85, 6.];
pub const ARM_RAIL: Point = [1.72, 0.2, ARM_SIZE[2]];
pub const RAIL_HEIGHT: f32 = 0.5;
pub const TANK_BANK: Point = [22., 0., -9.];
pub const TANK_OFFSETS: [f32; 3] = [-5., 0., 5.];
pub const TANK_RADIUS: f32 = 2.;
pub const TANK_HEIGHT: f32 = 8.8;

struct Site {
    pieces: Vec<Piece>,
    groups: [std::ops::Range<usize>; 5],
}

static SITE: LazyLock<Site> = LazyLock::new(|| {
    let mut pieces = Vec::new();
    let groups = [hangar, station, tower, tanks, plane_shed].map(|build| {
        let start = pieces.len();
        build(&mut pieces);
        start..pieces.len()
    });
    Site { pieces, groups }
});

/// Immutable convex pieces, grouped by facility. All offsets are relative
/// to the same pad origin, including those on the tilted antenna assembly.
pub fn solids() -> &'static [Piece] {
    &SITE.pieces
}

pub(crate) fn groups() -> [std::ops::Range<usize>; 5] {
    SITE.groups.clone()
}

fn point(p: Point) -> Vec3 {
    let [x, y, z] = p.map(f64::from);
    Vec3::new(x, y, z)
}

fn block(origin: Vec3, Block(center, size): Block) -> Piece {
    Piece::cuboid(origin + point(center), Vec3::X, Vec3::Y, point(size) * 0.5)
}

fn tube(a: Vec3, b: Vec3, radius: f64) -> Piece {
    Piece::tapered((a + b) * 0.5, b - a, (b - a).len(), radius, radius)
}

fn hangar(out: &mut Vec<Piece>) {
    let o = point(VAB);
    out.extend([HALL, HALL_BASE, LINTEL].map(|b| block(o, b)));
    // Merge the fascia and roof, the two door skins and each row of vents.
    let Block([_, y, _], [width, height, depth]) = HALL_ROOF;
    let top = f64::from(y + height * 0.5);
    let half = (top - (f64::from(HALL_HEIGHT) - 0.55)) * 0.5;
    out.push(Piece::cuboid(
        o + Vec3::Y * (top - half),
        Vec3::X,
        Vec3::Y,
        Vec3::new(f64::from(width) * 0.5, half, f64::from(depth) * 0.5),
    ));
    let Block(center, [w, h, d]) = DOOR;
    out.push(block(o, Block(center, [w, h, d + 0.6])));
    for s in [-1., 1.] {
        let x = s * ANNEX_X;
        out.extend(
            [
                door_column(s),
                corner_column(s),
                Block([s * 9., HALL_HEIGHT + 1.4, 0.], [6., 0.8, 28.]),
                Block([x, 6., 1.], ANNEX_SIZE),
                Block([x, 12., 1.], [13., 0.8, 26.]),
                Block([x, 13., -1.], [6., 1.5, 13.5]),
            ]
            .map(|b| block(o, b)),
        );
        let mast = o + point([19. * s, HALL_HEIGHT + 1., -12.]);
        out.push(tube(mast, mast + Vec3::Y * 4.8, 0.18));
    }
}

fn plane_shed(out: &mut Vec<Piece>) {
    out.extend([PLANE_SHED, PLANE_ROOF, PLANE_DOOR].map(|b| block(point(PLANE_HANGAR), b)));
}

fn station(out: &mut Vec<Piece>) {
    let o = point(STATION);
    out.extend(
        [
            OFFICES,
            OFFICE_BASE,
            OFFICE_TRIM,
            OFFICE_ROOF,
            ENTRANCE,
            CANOPY,
        ]
        .map(|b| block(o, b)),
    );
    out.push(Piece::tapered(o + Vec3::Y * 10.5, Vec3::Y, 3., 6., 5.));
    for side in [-1., 1.] {
        let s = f64::from(side);
        out.push(block(o, Block([side * 4., 2.2, 16.], [0.35, 4.4, 0.35])));
        for dir in [Vec3::X, Vec3::Z] {
            out.push(tube(
                o + dir * (4. * s) + Vec3::Y * 11.,
                o + Vec3::Y * 17.,
                0.82,
            ));
        }
        let dish = side_dish(side);
        let x = dish.center[0];
        out.push(block(o, Block([x, 10., 4.], [4., 1., 4.])));
        let center = o + point(dish.center);
        out.push(tube(center - Vec3::Y * 3., center, 0.48));
        let axis = point(dish.direction).normalized();
        let r = f64::from(dish.radius);
        out.push(Piece::tapered(
            center + axis * (0.12 * r),
            axis,
            0.34 * r,
            0.34 * r,
            r,
        ));
        let mast = o + point([side * 18., 9.5, -10.]);
        out.push(tube(mast, mast + Vec3::Y * 6.3, 0.18));
    }
    reflector(out, o, MAIN_DISH);
}

fn reflector(out: &mut Vec<Piece>, origin: Vec3, dish: Dish) {
    let center = origin + point(dish.center);
    let axis = point(dish.direction).normalized();
    let x = Vec3::Y.cross(axis).normalized();
    let z = x.cross(axis);
    let r = f64::from(dish.radius);
    let k = f64::from(CURVATURE);
    // A solid frustum would put a false lid four metres above the vertex.
    // Keep the bowl open with a central plate and two overlapping rings of
    // panels following y = k * radius² / r, in the dish's own frame.
    let lap = 0.04;
    out.push(tube(
        center - axis * 0.35,
        center + axis * (k * r / 9. + lap),
        r / 3. + lap,
    ));
    for (lo, hi, count) in [(1. / 3., 2. / 3., 8), (2. / 3., 1., 12)] {
        let angle = std::f64::consts::TAU / f64::from(count);
        let (sine, cosine) = (angle * 0.5).sin_cos();
        let width = r * hi * sine;
        for i in 0..count {
            let (s, c) = (angle * f64::from(i)).sin_cos();
            let radial = x * s + z * c;
            // Span the inner chord and the outer arc. At a sector
            // boundary the inner edge is closer to the axis by cos(θ/2).
            let inner = (radial * cosine + axis * (k * lo)) * (lo * r);
            let outer = (radial + axis * (k * hi)) * (hi * r);
            let right = axis.cross(radial);
            let normal = (outer - inner).cross(right).normalized();
            out.push(Piece::cuboid(
                center + (inner + outer) * 0.5 - normal * 0.15,
                right,
                normal,
                Vec3::new(width + lap, 0.42, (outer - inner).len() * 0.5 + lap),
            ));
        }
    }
    out.push(Piece::tapered(
        center - axis * (0.08 * r),
        axis,
        0.12 * r,
        0.11 * r,
        0.15 * r,
    ));
    let feed = center + axis * (r / (4. * k));
    for dir in [x, z, x * -1., z * -1.] {
        let rim = center + (dir + axis * (k * 0.92)) * (0.92 * r);
        out.push(tube(rim, feed, 0.013 * r));
    }
    out.push(tube(
        center + axis * (0.8 * r),
        center + axis * (0.94 * r),
        0.075 * r,
    ));
}

fn tower(out: &mut Vec<Piece>) {
    let o = point(TOWER);
    out.extend([FOOTING, SHAFT].map(|b| block(o, b)));
    for x in [-POST, POST] {
        for z in [-POST, POST] {
            out.push(block(o, tower_post(x, z)));
        }
    }
    for i in 1..=LEVELS {
        out.push(block(o, platform(i)));
    }
    let mast = o + point([-1., TOWER_HEIGHT, -1.]);
    out.push(tube(mast, mast + Vec3::Y * 5.1, 0.18));
    let (s, c) = f64::from(ARM_ANGLE).sin_cos();
    let radial = Vec3::new(s, 0., c);
    // Each arm and its top rail share one oriented collision box.
    let top = f64::from(RAIL_HEIGHT + ARM_RAIL[1] * 0.5);
    let bottom = -f64::from(ARM_SIZE[1]) * 0.5;
    let half = Vec3::new(f64::from(ARM_RAIL[0]), top - bottom, f64::from(ARM_SIZE[2])) * 0.5;
    for height in ARM_HEIGHTS {
        let h = o + Vec3::Y * f64::from(height);
        out.push(Piece::cuboid(
            h + radial * f64::from(ARM_REACH) + Vec3::Y * ((top + bottom) * 0.5),
            Vec3::Y.cross(radial),
            Vec3::Y,
            half,
        ));
        out.push(tube(
            h + radial * 2. - Vec3::Y * 2.5,
            h + radial * 5.8 - Vec3::Y * 0.35,
            0.24,
        ));
    }
}

fn tanks(out: &mut Vec<Piece>) {
    let o = point(TANK_BANK);
    out.push(block(o, Block([0., 0.33, 0.], [16., 0.66, 6.])));
    for x in TANK_OFFSETS {
        let p = o + Vec3::X * f64::from(x);
        let r = f64::from(TANK_RADIUS);
        let cap = f64::from(TANK_HEIGHT) - 8.;
        out.push(Piece::tapered(p + Vec3::Y * 0.5, Vec3::Y, 1., 2.2, 2.2));
        out.push(Piece::tapered(p + Vec3::Y * 4.5, Vec3::Y, 7., r, r));
        out.push(Piece::tapered(
            p + Vec3::Y * (8. + cap * 0.5),
            Vec3::Y,
            cap,
            r,
            1.,
        ));
    }
    let pipe = o + Vec3::new(-9., 0., 2.5);
    out.push(tube(pipe, pipe + Vec3::Y * 1.95, 0.24));
    for y in [1.1, 1.95] {
        let end = pipe + Vec3::Y * y;
        out.push(tube(end, end + Vec3::X * 15., 0.24));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        craft::Craft,
        encounter::{Path, Sweep, sweep},
        flight::Flight,
    };

    fn gap(p: Vec3) -> f64 {
        solids()
            .iter()
            .map(|s| s.nearest(p).0)
            .fold(f64::INFINITY, f64::min)
    }

    #[test]
    fn walls_roofs_and_service_equipment_follow_the_site_plan() {
        for p in [
            [-100., 10.6, 20.],    // plane hangar roof
            [-100., 4.5, 30.3],    // plane hangar door
            [-85., 133.125, -56.], // central high bay roof
            [-85., 18., -37.475],  // door skin
            [-118., 7., -55.],
            [-52., 7., -55.], // outer annex walls
            [104.5, 5., -56.],
            [85., 4.825, -40.],     // station wall and canopy
            [-11.5, 112.24, -11.5], // top platform
            [15., 5., -9.],
            [22., 8.8, -9.],
            [29., 5., -9.], // tank sides and dome
        ]
        .map(point)
        {
            assert!(gap(p).abs() < 1e-5, "{p:?} gap {}", gap(p));
        }
        assert!(gap(Vec3::new(-58., 18., -55.)) > 3.);
        assert!(gap(Vec3::new(85., 2., -40.)) > 2.);
        assert!(gap(Vec3::new(19.5, 4., -9.)) > 0.49);
        for y in ARM_HEIGHTS {
            assert!(gap(point([-7.9, y, -6.8])) < 0.);
            assert!(gap(point([-7.9, y - 3., -6.8])) > 2.);
        }
    }

    #[test]
    fn angled_dish_catches_impacts_without_filling_its_bowl() {
        let center = point(STATION) + point(MAIN_DISH.center);
        let axis = point(MAIN_DISH.direction).normalized();
        assert!(gap(center + axis * 3.) > 2.);
        let x = Vec3::Y.cross(axis).normalized();
        for i in 0..72 {
            let ray = x.rotated(axis, std::f64::consts::TAU * f64::from(i) / 72.);
            for j in 0..=28 {
                let r = 0.5 * f64::from(j);
                let p = center + ray * r + axis * (0.29 * r * r / 14.);
                assert!(
                    gap(p) < 0.01,
                    "uncovered dish at {i}, radius {r}: {}",
                    gap(p)
                );
            }
        }
    }

    #[test]
    fn saturn_kestrel_and_all_apron_launch_corridors_are_clear() {
        const CLEAR: f32 = 9.5;
        for craft in [Craft::default(), Craft::lunar()] {
            let ship = Flight::try_new(&craft).unwrap();
            assert!(craft.check().size.height() < DOOR_HEIGHT);
            for part in &ship.display_group().instances {
                let [x, _, z] = part.center();
                let envelope = part.wall_depth().hypot(part.width());
                assert!(x.hypot(z) + envelope * 0.5 < CLEAR);
            }
        }
        for slot in -3..=3 {
            let ascent = Path {
                piece: Piece::sphere(Vec3::ZERO, f64::from(CLEAR)),
                center: Vec3::X * (80. * f64::from(slot)),
                velocity: Vec3::Y * SITE_HEIGHT,
                spin: Vec3::ZERO,
            };
            for &piece in solids() {
                let fixed = Path {
                    piece,
                    center: Vec3::ZERO,
                    velocity: Vec3::ZERO,
                    spin: Vec3::ZERO,
                };
                assert!(
                    matches!(sweep(ascent, fixed, 1.), Sweep::Clear),
                    "slot {slot} obstructed by {piece:?}"
                );
            }
        }
    }
}
