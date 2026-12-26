//! Binary glTF for the Yaktoron study. Game coordinates are already Y-up, in metres.
use super::{Joint, Mesh, Pose, Vec3};
use serde_json::{Value, json};
use std::io::{self, Write};
use std::path::Path;

fn xyz(v: Vec3) -> [f32; 3] {
    [v.x as f32, v.y as f32, v.z as f32]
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

fn local(pose: &Pose, index: usize) -> ([f32; 3], [f32; 4]) {
    let joint = pose.joints[index];
    let Some(parent) = joint.parent.map(|i| pose.joints[i]) else {
        return (xyz(joint.origin), rotation(joint.x, joint.y, joint.z));
    };
    let project = |v: Vec3| Vec3::new(v.dot(parent.x), v.dot(parent.y), v.dot(parent.z));
    (
        xyz(project(joint.origin - parent.origin)),
        rotation(project(joint.x), project(joint.y), project(joint.z)),
    )
}

fn inverse_bind(joint: &Joint) -> [f32; 16] {
    let Joint {
        x, y, z, origin, ..
    } = *joint;
    // Column-major [Rᵀ | -Rᵀt] in mesh space.
    [
        x.x,
        y.x,
        z.x,
        0.,
        x.y,
        y.y,
        z.y,
        0.,
        x.z,
        y.z,
        z.z,
        0.,
        -origin.dot(x),
        -origin.dot(y),
        -origin.dot(z),
        1.,
    ]
    .map(|v| v as f32)
}

#[derive(Default)]
struct Buffer {
    bytes: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

impl Buffer {
    // Each accessor gets a tightly packed view. Every element here occupies
    // a multiple of four bytes, including the four u16 skin indices.
    fn add(
        &mut self,
        kind: &str,
        component: u32,
        count: usize,
        data: impl Iterator<Item = u8>,
    ) -> usize {
        let offset = self.bytes.len();
        self.bytes.extend(data);
        let index = self.views.len();
        self.views.push(json!({
            "buffer": 0, "byteOffset": offset, "byteLength": self.bytes.len() - offset
        }));
        self.accessors.push(json!({
            "bufferView": index, "componentType": component, "count": count, "type": kind
        }));
        index
    }

    fn floats<const N: usize>(&mut self, data: impl ExactSizeIterator<Item = [f32; N]>) -> usize {
        let kind = match N {
            1 => "SCALAR",
            3 => "VEC3",
            4 => "VEC4",
            16 => "MAT4",
            _ => unreachable!(),
        };
        let mut min = [f32::INFINITY; N];
        let mut max = [f32::NEG_INFINITY; N];
        let bytes = data.inspect(|row| {
            if N == 1 || N == 3 {
                for i in 0..N {
                    min[i] = min[i].min(row[i]);
                    max[i] = max[i].max(row[i]);
                }
            }
        });
        let index = self.add(
            kind,
            5126,
            bytes.len(),
            bytes.flatten().flat_map(f32::to_le_bytes),
        );
        if N == 1 || N == 3 {
            self.accessors[index]["min"] = json!(min.as_slice());
            self.accessors[index]["max"] = json!(max.as_slice());
        }
        index
    }

    fn animation(&mut self, name: &str, duration: f64, frames: &[Pose]) -> Value {
        let step = duration / (frames.len() - 1) as f64;
        let time = self.floats((0..frames.len()).map(|i| [(step * i as f64) as f32]));
        let mut samplers = Vec::new();
        let mut channels = Vec::new();
        for i in 0..frames[0].joints.len() {
            let (positions, mut rotations): (Vec<_>, Vec<_>) =
                frames.iter().map(|pose| local(pose, i)).unzip();
            // q and -q encode the same orientation. Stay on the same hemisphere
            // across the branch cuts of the matrix conversion.
            for k in 1..rotations.len() {
                let previous = rotations[k - 1];
                let q = &mut rotations[k];
                if previous
                    .iter()
                    .zip(q.iter())
                    .map(|(a, b)| a * b)
                    .sum::<f32>()
                    < 0.
                {
                    *q = q.map(|v| -v);
                }
            }
            for (path, output) in [
                ("translation", self.floats(positions.into_iter())),
                ("rotation", self.floats(rotations.into_iter())),
            ] {
                channels
                    .push(json!({"sampler": samplers.len(), "target": {"node": i, "path": path}}));
                samplers.push(json!({"input": time, "output": output, "interpolation": "LINEAR"}));
            }
        }
        json!({"name": name, "samplers": samplers, "channels": channels})
    }
}

pub(super) fn write(
    path: &Path,
    mesh: &Mesh,
    rest: &Pose,
    clips: &[(&str, f64, Vec<Pose>)],
) -> io::Result<()> {
    let mut buffer = Buffer::default();
    let v = &mesh.vertices;
    let attributes = json!({
        "POSITION": buffer.floats(v.iter().map(|p| xyz(p.pos))),
        "NORMAL": buffer.floats(v.iter().map(|p| xyz(p.normal))),
        "COLOR_0": buffer.floats(v.iter().map(|p| p.color)),
        "JOINTS_0": buffer.add("VEC4", 5123, v.len(), v.iter().flat_map(|p| p.joints).flat_map(u16::to_le_bytes)),
        "WEIGHTS_0": buffer.floats(v.iter().map(|p| p.weights))
    });
    for view in &mut buffer.views {
        view["target"] = json!(34962); // ARRAY_BUFFER
    }
    let indices = buffer.add(
        "SCALAR",
        5125,
        mesh.indices.len(),
        mesh.indices.iter().copied().flat_map(u32::to_le_bytes),
    );
    buffer.views[indices]["target"] = json!(34963); // ELEMENT_ARRAY_BUFFER
    let bind = buffer.floats(rest.joints.iter().map(inverse_bind));
    let mut nodes = Vec::new();
    for (i, joint) in rest.joints.iter().enumerate() {
        let (translation, rotation) = local(rest, i);
        let mut node =
            json!({"name": joint.name, "translation": translation, "rotation": rotation});
        let children: Vec<_> = rest
            .joints
            .iter()
            .enumerate()
            .filter_map(|(j, child)| (child.parent == Some(i)).then_some(j))
            .collect();
        if !children.is_empty() {
            node["children"] = json!(children);
        }
        nodes.push(node);
    }
    let joints: Vec<_> = (0..nodes.len()).collect();
    nodes.push(json!({"name": "Yaktoron", "mesh": 0, "skin": 0}));
    let animations: Vec<_> = clips
        .iter()
        .map(|(name, seconds, poses)| buffer.animation(name, *seconds, poses))
        .collect();
    let mut document = json!({
        "asset": {"version": "2.0", "generator": "Astral Explorers"},
        "scene": 0, "scenes": [{"nodes": [0, joints.len()]}], "nodes": nodes,
        "skins": [{"skeleton": 0, "joints": joints, "inverseBindMatrices": bind}],
        "meshes": [{"primitives": [{"attributes": attributes, "indices": indices, "material": 0}]}],
        "materials": [{"pbrMetallicRoughness": {"roughnessFactor": 0.48, "metallicFactor": 0.0}}],
        "buffers": [{"byteLength": buffer.bytes.len()}],
        "bufferViews": buffer.views, "accessors": buffer.accessors
    });
    if !animations.is_empty() {
        document["animations"] = Value::Array(animations);
    }
    let mut header = serde_json::to_vec(&document)?;
    header.resize(header.len().next_multiple_of(4), b' ');
    let size = 12 + 8 + header.len() + 8 + buffer.bytes.len();
    let mut file = std::fs::File::create(path)?;
    file.write_all(b"glTF\x02\0\0\0")?;
    file.write_all(&(size as u32).to_le_bytes())?;
    for (tag, bytes) in [(b"JSON", header), (b"BIN\0", buffer.bytes)] {
        file.write_all(&(bytes.len() as u32).to_le_bytes())?;
        file.write_all(tag)?;
        file.write_all(&bytes)?;
    }
    Ok(())
}
