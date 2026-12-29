//! Shared sculpt, skeletal animation and expression shapes for the game and glTF exports.
use super::skin::Accent;
use astral_explorers::flight::Vec3;
pub(crate) use motion::Joint;
use motion::Pose;
#[path = "study/live.rs"]
pub(super) mod live;
pub(crate) use face::{Look, relaxed};
#[cfg(test)]
use motion::{CLIPS, pose};
pub(crate) use motion::{Gait, Support, toggle};

#[path = "study/body.rs"]
mod body;
#[path = "study/face.rs"]
mod face;
#[cfg(test)]
#[path = "study/glb.rs"]
mod glb;
#[path = "study/motion.rs"]
mod motion;
#[path = "study/suit.rs"]
mod suit;

struct Vertex {
    pos: Vec3,
    normal: Vec3,
    color: [f32; 3],
    accent: Option<Accent>,
    joints: [u16; 4],
    weights: [f32; 4],
}

#[derive(Default)]
struct Mesh {
    live: bool,
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
}

// Recover XYZW from the three basis columns. Pick a well-conditioned component
// before normalizing so a half-turn (zero W) works too.
fn rotation(x: Vec3, y: Vec3, z: Vec3) -> [f32; 4] {
    let trace = x.x + y.y + z.z;
    let q = if trace > 0. {
        [y.z - z.y, z.x - x.z, x.y - y.x, 1. + trace]
    } else if x.x > y.y && x.x > z.z {
        [1. + x.x - y.y - z.z, x.y + y.x, x.z + z.x, y.z - z.y]
    } else if y.y > z.z {
        [x.y + y.x, 1. + y.y - x.x - z.z, y.z + z.y, z.x - x.z]
    } else {
        [x.z + z.x, y.z + z.y, 1. + z.z - x.x - y.y, x.y - y.x]
    };
    let length = q.iter().map(|v| v * v).sum::<f64>().sqrt();
    q.map(|v| (v / length) as f32)
}

#[test]
#[ignore = "writes a skinned glTF for art review"]
fn export_yaktoron_face() -> std::io::Result<()> {
    export(false)
}

#[test]
#[ignore = "writes a suited glTF for art review"]
fn export_yaktoron_suit() -> std::io::Result<()> {
    export(true)
}

#[cfg(test)]
fn export(suited: bool) -> std::io::Result<()> {
    let rest = motion::bind();
    let outfit = suited.then(|| suit::build(&rest, false));
    let mesh = if suited {
        let mut skin = Mesh::default();
        skin.head(&rest);
        skin
    } else {
        body::build(&rest)
    };
    let head = rest.joints[motion::HEAD];
    let neutral = face::build(head, face::Look::Rest);
    let targets = face::SHAPES.map(|(name, look)| (name, face::build(head, look)));
    let mut clips = Vec::new();
    let mut weights = Vec::new();
    let mut add = |name, duration, count, gait, timing: Option<f64>| {
        let mut frames = Vec::new();
        let mut blend = Vec::new();
        for k in 0..=count {
            let phase = k as f64 / count as f64;
            let mut frame = pose(gait, phase);
            let seconds = timing.unwrap_or(phase * duration);
            if seconds != 0. {
                face::direct(&mut frame, seconds);
            }
            if suited {
                suit::seat_antennae(&mut frame);
            }
            blend.push(if suited && gait != Gait::Idle {
                in_motion(gait, phase)
            } else {
                face::performance(seconds)
            });
            frames.push(frame);
        }
        clips.push((name, duration, frames));
        weights.push(blend);
    };
    add("Performance", 8., 240, Gait::Idle, None);
    for (name, second) in face::PORTRAITS {
        add(name, 4., 72, Gait::Idle, Some(second));
    }
    for (gait, name, duration) in CLIPS {
        add(
            name,
            duration,
            if gait == Gait::Idle { 120 } else { 72 },
            gait,
            Some(0.),
        );
    }
    let dir = std::path::Path::new("target/yaktoron");
    std::fs::create_dir_all(dir)?;
    glb::write(
        &dir.join(if suited { "suit.glb" } else { "face.glb" }),
        glb::Model {
            body: &mesh,
            face: &neutral,
            targets: &targets,
            outfit: outfit.as_ref(),
        },
        &rest,
        &clips,
        &weights,
    )
}

// A runner looks ahead. On the wall the eyes search above the current
// grip, widening as each upper hand reaches for the next hold.
#[cfg(test)]
fn in_motion(gait: Gait, phase: f64) -> Vec<f32> {
    use Gait::*;
    use face::Look::*;
    use std::f64::consts::TAU;
    let (look, strength) = match gait {
        Idle => (Rest, 0.),
        Walk => (Mischief, 0.38),
        Trot => (Curious, 0.40),
        Gallop => (Focused, 0.64),
        Climb => (Curious, 0.64 + 0.23 * (TAU * (2. * phase - 0.5)).cos()),
    };
    face::SHAPES
        .iter()
        .map(|&(_, s)| if s == look { strength as f32 } else { 0. })
        .collect()
}

#[test]
fn weighted_skin_clears_the_support_surface() {
    let rest = motion::bind();
    let mesh = body::build(&rest);
    check_surface(&rest, &mesh, false);
}

#[test]
fn suit_clears_the_support_surface() {
    let rest = motion::bind();
    let outfit = suit::build(&rest, false);
    for mesh in [&outfit.shell, &outfit.glass, &outfit.radomes, &outfit.flag] {
        check_surface(&rest, mesh, true);
    }
    assert_eq!(outfit.uv.len(), outfit.flag.vertices.len());
    for panel in outfit.flag.vertices.chunks_exact(4) {
        let width = (panel[1].pos - panel[0].pos).len();
        let height = (panel[2].pos - panel[1].pos).len();
        assert!((width - 2. * height).abs() < 1e-8);
    }
}

#[cfg(test)]
fn check_surface(rest: &Pose, mesh: &Mesh, suited: bool) {
    let mut weighted = vec![false; rest.joints.len()];
    assert!(mesh.indices.len().is_multiple_of(3));
    assert!(
        mesh.indices
            .iter()
            .all(|&k| (k as usize) < mesh.vertices.len())
    );
    for v in &mesh.vertices {
        assert!((v.normal.len() - 1.).abs() < 1e-5 && v.pos.len().is_finite());
        assert!(v.color.iter().all(|c| (0.0..=1.).contains(c)));
        assert!((v.weights.iter().sum::<f32>() - 1.).abs() < 1e-6);
        for (&id, &w) in v.joints.iter().zip(&v.weights) {
            assert!((0.0..=1.).contains(&w));
            weighted[id as usize] |= w > 0.;
        }
    }
    if !suited {
        assert!(weighted.into_iter().all(|used| used));
    }
    // Follow the actual skinned toes and fingers through their swings.
    for (gait, _, _) in CLIPS {
        for frame in 0..24 {
            let mut sampled = pose(gait, frame as f64 / 24.);
            if suited {
                suit::seat_antennae(&mut sampled);
            }
            for v in &mesh.vertices {
                let mut height = 0.;
                for (&id, &w) in v.joints.iter().zip(&v.weights) {
                    if w == 0. {
                        continue;
                    }
                    let bind = rest.joints[id as usize];
                    let p = v.pos - bind.origin;
                    let local = Vec3::new(p.dot(bind.x), p.dot(bind.y), p.dot(bind.z));
                    height += f64::from(w) * sampled.joints[id as usize].at(local).y;
                }
                assert!(
                    height >= -1e-6,
                    "{gait:?} at frame {frame}, y={height}, joint {} at {:?}",
                    v.joints[0],
                    v.pos
                );
            }
        }
    }
}
