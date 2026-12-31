//! Fixed tree sites on Earth. Patches at every render resolution share one
//! scatter grid, so changing the camera never resamples or relocates a tree.
use super::*;
use astral_explorers::terrain::{biome, grove};

pub use astral_explorers::render::Tree;

#[derive(Debug, PartialEq)]
struct Root {
    pos: Vec3,
    height: f32,
    kind: u8,
    yaw: u8,
    tint: u8,
}

pub(super) struct Grove(Vec<Root>);

fn ramp(lo: f64, hi: f64, x: f64) -> f64 {
    ((x - lo) / (hi - lo)).clamp(0., 1.)
}

// Reserve the apron, proving ground and both access roads plus clearance
// for the crowns. The opposite side of Earth has the same XZ coordinates.
fn developed(p: Vec3) -> bool {
    use astral_explorers::facilities::{
        PLANE_HANGAR, PLANE_ROOF, RUNWAY_HALF_LENGTH, RUNWAY_HALF_WIDTH, RUNWAY_Z,
    };
    // Clear the crown as well as the root, for all render resolutions.
    let margin = 7.;
    let runway = p.x.abs() < f64::from(RUNWAY_HALF_LENGTH) + margin
        && (p.z - f64::from(RUNWAY_Z)).abs() < f64::from(RUNWAY_HALF_WIDTH) + margin;
    let hangar = (p.x - f64::from(PLANE_HANGAR[0])).abs()
        < f64::from(PLANE_ROOF.1[0]) * 0.5 + margin
        && (p.z - f64::from(PLANE_HANGAR[2])).abs() < f64::from(PLANE_ROOF.1[2]) * 0.5 + margin;
    p.y > 0.
        && (runway
            || hangar
            || p.x * p.x + p.z * p.z < 42. * 42.
            || (p.x - 15.).abs() < 46. && p.z.abs() < 22.
            || p.x.abs() < 9. && (-58. ..260.).contains(&p.z)
            || (p.z + 56.).abs() < 35. && p.x.abs() < 132.
            || (-35. ..20.).contains(&p.z) && p.x.abs() < 262.)
}

fn density(b: f64) -> f64 {
    let warm = 0.14 * ramp(0.1, 0.2, b) + 0.18 * ramp(0.22, 0.4, b);
    (warm + 0.63 * ramp(0.43, 0.56, b)) * (1. - ramp(0.625, 0.74, b))
}

fn treeline(height: f64) -> f64 {
    1. - ramp(550., 1200., height)
}

fn patch(unit: Vec3, b: f64, spacing: f64, grove: impl FnOnce(Vec3) -> f64) -> f64 {
    // Replace unresolved 31–84 m groves with their spatial mean. Forest
    // still has scattered trees between the denser clusters.
    let weight = 1. - ramp(12., 65., spacing);
    let local = if weight > 0. {
        0.3 + (grove(unit) - 0.3) * weight
    } else {
        0.3
    };
    local + (1. - local) * 0.23 * ramp(0.44, 0.56, b)
}

/// Expected occupancy of a tree cell, filtered for the mesh resolution.
/// The material field handles water separately.
pub(super) fn cover(pos: Vec3, biome: f64, spacing: f64, grove: impl FnOnce(Vec3) -> f64) -> f64 {
    let density = density(biome);
    if density == 0. || developed(pos) {
        return 0.;
    }
    let r = pos.len();
    density * treeline(r - Body::Earth.radius()) * patch(pos * r.recip(), biome, spacing, grove)
}

fn hash(mut n: u32) -> u32 {
    n = (n ^ (n >> 16)).wrapping_mul(0x7feb_352d);
    n = (n ^ (n >> 15)).wrapping_mul(0x846c_a68b);
    n ^ (n >> 16)
}

impl Grove {
    pub(super) fn generate(tile: Tile, terrain: &Terrain) -> Self {
        // 32 cells across 293 m. Account for the smaller ground area
        // of a unit cell near cube edges after radial projection.
        debug_assert_eq!(tile.level, 12);
        let center = tile.cube(0.5, 0.5);
        let b = biome(center.normalized());
        let budget = density(b) / center.len().powi(3);
        let mut roots = Vec::new();
        if budget == 0. {
            return Self(roots);
        }
        let key = hash((u32::from(tile.face) << 24) | (tile.y << 12) | tile.x);
        for i in 0..1024 {
            let bits = hash(key ^ i);
            let draw = f64::from(bits & 65535) / 65536.;
            if draw >= budget {
                continue;
            }
            let jitter = |cell, byte| (f64::from(cell) + 0.1 + 0.8 * f64::from(byte) / 255.) / 32.;
            let cube = tile.cube(
                jitter(i % 32, bits >> 24),
                jitter(i / 32, (bits >> 16) & 255),
            );
            let up = cube.normalized();
            let p = up * Body::Earth.radius();
            if developed(p) {
                continue;
            }
            let chance = budget * patch(up, b, 0., grove);
            if draw >= chance {
                continue;
            }
            // Only surviving candidates pay for the full terrain query.
            let site = terrain.sample(Body::Earth, up, 0.);
            if site.scar > 0. || site.material <= 0. || draw >= chance * treeline(site.height) {
                continue;
            }
            let [yaw, tint, form, size] = hash(bits ^ 0xa162_5f69).to_le_bytes();
            let latitude = up.z.abs();
            let (kind, base) = if b < 0.31 {
                (1, 5.) // savanna
            } else if latitude > 0.52 || site.height > 600. {
                (2, 9.) // conifer
            } else if latitude < 0.23 && form < if b > 0.49 { 166 } else { 48 } {
                (3, 8.) // palm
            } else {
                (0, 6.) // broadleaf
            };
            roots.push(Root {
                pos: p + up * site.height,
                height: base + 5. * f32::from(size) / 255.,
                kind,
                yaw,
                tint,
            });
        }
        Self(roots)
    }

    pub(super) fn emit(&self, observer: &Observer, near: &mut Vec<Tree>, far: &mut Vec<Tree>) {
        let view = |v: Vec3| observer.axes.map(|axis| v.dot(axis) as f32);
        for root in &self.0 {
            let delta = root.pos - observer.eye;
            let height = f64::from(root.height);
            let span = height / (delta.len() * observer.angle);
            if span <= 0.95 || !observer.visible(delta, height) {
                continue;
            }
            let up = root.pos.normalized();
            // Metal's basis faces the camera. Subtract its bearing from the
            // fixed tree heading so a camera orbit reveals different sides.
            let east = up.clockwise();
            let angle = (-delta.dot(east)).atan2(delta.dot(up.cross(east)));
            let turn = (angle * (128. / std::f64::consts::PI)).round() as i32;
            let yaw = root.yaw.wrapping_add(turn as u8);
            let fade = (255. * ramp(0.95, 1.45, span)) as u32;
            let tree = Tree {
                view: view(delta),
                up: view(up),
                height: root.height,
                style: u32::from(root.kind)
                    | u32::from(yaw) << 2
                    | u32::from(root.tint) << 10
                    | fade << 18,
            };
            if span >= 10. {
                near.push(tree);
            } else {
                far.push(tree);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retained_grove_noise_matches_fine_mesh_cover() {
        let terrain = Terrain::default();
        let mut reader = terrain.mesh_sampler(Body::Earth);
        for direction in [
            Vec3::X,
            Vec3::Y,
            Vec3::Z,
            Vec3::new(-1., 1., -1.).normalized(),
        ] {
            for i in -20..=20 {
                let d = f64::from(i) * 13.;
                let pos = (direction * Body::Earth.radius() + Vec3::new(d, 2. * d, -d))
                    .normalized()
                    * (Body::Earth.radius() + 17.);
                for b in [0.15, 0.4, 0.6, 0.7, 0.9] {
                    for spacing in [0., 11.9, 12., 12.1, 64.9, 65., 65.1, 300.] {
                        let expected = cover(pos, b, spacing, grove);
                        let actual = cover(pos, b, spacing, |u| reader.grove(u));
                        assert_eq!(actual.to_bits(), expected.to_bits());
                    }
                }
            }
        }
    }

    #[test]
    fn launch_groves_repeat_and_excavation_exposes_water() {
        let mut terrain = Terrain::default();
        let tile = Tile {
            face: 2,
            level: 12,
            x: 2048,
            y: 2047,
        };
        let Grove(roots) = Grove::generate(tile, &terrain);
        assert_eq!(Grove::generate(tile, &terrain).0, roots);
        assert!(roots.len() > 10);
        assert!(roots.iter().all(|r| !developed(r.pos)));
        let p = roots
            .iter()
            .find(|r| r.pos.x < 100. && r.pos.z > -200.)
            .unwrap()
            .pos;
        terrain.excavate(Body::Earth, p, 16., 2.).unwrap();
        let Grove(after) = Grove::generate(tile, &terrain);
        assert!(after.len() < roots.len());
        assert!(
            after
                .iter()
                .all(|r| (r.pos - p).len() > 15.99 && roots.contains(r))
        );
        for (x, z) in [
            (0., 0.),
            (55., 16.),
            (3., 200.),
            (144., -25.),
            (-85., -56.),
            (85., -56.),
            (240., 0.),
            (-225., 65.),
            (240., 77.),
            (-115., 30.),
        ] {
            assert_eq!(
                cover(Vec3::new(x, Body::Earth.radius(), z), 0.4, 1., grove),
                0.
            );
        }
        assert!(!developed(Vec3::new(3., Body::Earth.radius(), 400.)));
    }

    #[test]
    fn the_same_tree_passes_from_mesh_to_sprite_to_ground_color() {
        let terrain = Terrain::default();
        let pos = Vec3::Y * Body::Earth.radius();
        let grove = Grove(vec![Root {
            pos,
            height: 10.,
            kind: 2,
            yaw: 5,
            tint: 135,
        }]);
        let mut observer = Observer {
            damage: Default::default(),
            samples: Default::default(),
            terrain: &terrain,
            body: Body::Earth,
            axes: [Vec3::X, Vec3::Y, Vec3::Z * -1.],
            eye: pos + Vec3::Z * 80.,
            lod_eye: Vec3::Y,
            projection: 0.,
            min_facing: 1.,
            altitude: 0.,
            clip: Visibility::new(Body::Earth, pos.len(), [1.; 2], 0.),
            angle: 0.01,
        };
        let mut near = Vec::new();
        let mut far = Vec::new();
        grove.emit(&observer, &mut near, &mut far);
        assert!(far.is_empty());
        let mesh = near.pop().unwrap();
        assert_eq!(mesh.view, [0., 0., 80.]);
        assert_eq!(mesh.style, 2 | 5 << 2 | 135 << 10 | 255 << 18);
        observer.eye = pos + Vec3::X * 500.;
        observer.axes = [Vec3::Z * -1., Vec3::Y, Vec3::X * -1.];
        grove.emit(&observer, &mut near, &mut far);
        let sprite = far.pop().unwrap();
        assert_eq!(sprite.height, mesh.height);
        assert_eq!(sprite.style, mesh.style + (64 << 2));
        observer.eye = pos + Vec3::X * 1000.;
        grove.emit(&observer, &mut near, &mut far);
        assert!((1..255).contains(&(far.pop().unwrap().style >> 18)));
        observer.eye = pos + Vec3::X * 1100.;
        grove.emit(&observer, &mut near, &mut far);
        assert!(near.is_empty() && far.is_empty());
    }

    #[test]
    fn tree_heading_wraps_at_the_sprite_transition() {
        let terrain = Terrain::default();
        let pos = Vec3::Y * Body::Earth.radius();
        let grove = Grove(vec![Root {
            pos,
            height: 10.,
            kind: 3,
            yaw: 255,
            tint: 173,
        }]);
        let mut observer = Observer {
            damage: Default::default(),
            samples: Default::default(),
            terrain: &terrain,
            body: Body::Earth,
            axes: [Vec3::X, Vec3::Y, Vec3::Z * -1.],
            eye: pos,
            lod_eye: Vec3::Y,
            projection: 0.,
            min_facing: 1.,
            altitude: 0.,
            clip: Visibility::new(Body::Earth, pos.len(), [1.; 2], 0.),
            angle: 0.01,
        };
        // At this fixed root up is +Y and east is +X. Eight equispaced
        // camera bearings starting at +Z add 32 heading codes per
        // eighth turn; use literal expected bits across the 255/0 seam.
        let bearings = [
            (Vec3::Z, 255),
            (Vec3::Z + Vec3::X, 31),
            (Vec3::X, 63),
            (Vec3::X - Vec3::Z, 95),
            (Vec3::Z * -1., 127),
            ((Vec3::Z + Vec3::X) * -1., 159),
            (Vec3::X * -1., 191),
            (Vec3::Z - Vec3::X, 223),
            (Vec3::Z, 255),
        ];
        let mut near = Vec::new();
        let mut far = Vec::new();
        for (bearing, expected_heading) in bearings {
            let bearing = bearing.normalized();
            observer.axes = [Vec3::Y.cross(bearing), Vec3::Y, bearing * -1.];
            // height=10 and angle=.01 give the mesh cutoff at 100 m.
            // Bracket it tightly from both directions at every bearing.
            for (distance, mesh) in [(99., true), (101., false), (99., true)] {
                observer.eye = pos + bearing * distance;
                grove.emit(&observer, &mut near, &mut far);
                assert_eq!(near.len(), usize::from(mesh));
                assert_eq!(far.len(), usize::from(!mesh));
                let tree = if mesh {
                    near.pop().unwrap()
                } else {
                    far.pop().unwrap()
                };
                assert_eq!(tree.height, 10.);
                assert_eq!(tree.style & 3, 3);
                assert_eq!((tree.style >> 2) & 255, expected_heading);
                assert_eq!((tree.style >> 10) & 255, 173);
                assert_eq!(tree.style >> 18, 255);
            }
        }
        assert_eq!(grove.0[0].yaw, 255);
    }
}
