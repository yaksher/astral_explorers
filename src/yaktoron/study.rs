//! Offline skinned character and facial animation study.
use astral_explorers::flight::Vec3;
use motion::{CLIPS, Gait, Joint, Pose, pose};

#[path = "study/body.rs"]
mod body;
#[path = "study/face.rs"]
mod face;
#[path = "study/glb.rs"]
mod glb;
#[path = "study/motion.rs"]
mod motion;

struct Vertex {
    pos: Vec3,
    normal: Vec3,
    color: [f32; 3],
    joints: [u16; 4],
    weights: [f32; 4],
}

#[derive(Default)]
struct Mesh {
    vertices: Vec<Vertex>,
    indices: Vec<u32>,
}

#[test]
#[ignore = "writes a skinned glTF for art review"]
fn export_yaktoron_face() -> std::io::Result<()> {
    let rest = motion::bind();
    let mesh = body::build(&rest);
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
            blend.push(face::performance(seconds));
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
        &dir.join("face.glb"),
        &mesh,
        &rest,
        &clips,
        &neutral,
        &targets,
        &weights,
    )
}

#[test]
fn weighted_skin_clears_the_support_surface() {
    let rest = motion::bind();
    let mesh = body::build(&rest);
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
    assert!(weighted.into_iter().all(|used| used));
    // Follow the actual skinned toes and fingers through their swings.
    for (gait, _, _) in CLIPS {
        for frame in 0..24 {
            let sampled = pose(gait, frame as f64 / 24.);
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
                assert!(height >= -1e-6, "{gait:?} at frame {frame}, y={height}");
            }
        }
    }
}
