//! Binary glTF for the Yaktoron study. Game coordinates are already Y-up, in metres.
use super::{Joint, Mesh, Pose, Vec3, rotation, suit::Outfit};
use std::io::{self, Write};
use std::path::Path;
use toml::{Table, toml};

#[path = "glb/json.rs"]
mod json;

pub(super) struct Model<'a> {
    pub body: &'a Mesh,
    pub face: &'a Mesh,
    pub targets: &'a [(&'a str, Mesh)],
    pub outfit: Option<&'a Outfit>,
}

fn check_patch(bytes: &[u8]) -> io::Result<()> {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR") && bytes.len() >= 33 {
        let width = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
        let height = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
        if height > 0 && height.checked_mul(2) == Some(width) {
            return Ok(());
        }
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "yex-flag.png must be a 2:1 PNG",
    ))
}

#[test]
fn flag_requires_a_landscape_two_to_one_png() {
    let mut patch = std::fs::read("content/art/yex-flag.png").unwrap();
    check_patch(&patch).unwrap();
    assert!(check_patch(&patch[..20]).is_err());
    patch[16..20].copy_from_slice(&1_u32.to_be_bytes());
    assert!(check_patch(&patch).is_err());
    patch[16..24].fill(0);
    assert!(check_patch(&patch).is_err());
}

fn xyz(v: Vec3) -> [f32; 3] {
    [v.x as f32, v.y as f32, v.z as f32]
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
    views: Vec<Table>,
    accessors: Vec<Table>,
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
        self.views.push(toml! {
            buffer = 0
            byteOffset = offset
            byteLength = (self.bytes.len() - offset)
        });
        self.accessors.push(toml! {
            bufferView = index
            componentType = component
            count = count
            type = kind
        });
        index
    }

    fn floats<const N: usize>(&mut self, data: impl ExactSizeIterator<Item = [f32; N]>) -> usize {
        let kind = match N {
            1 => "SCALAR",
            2 => "VEC2",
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
            self.accessors[index].insert("min".into(), min.to_vec().into());
            self.accessors[index].insert("max".into(), max.to_vec().into());
        }
        index
    }

    fn mesh(
        &mut self,
        mesh: &Mesh,
        material: usize,
        targets: &[(&str, Mesh)],
        uv: Option<&[[f32; 2]]>,
    ) -> Table {
        let first_view = self.views.len();
        let v = &mesh.vertices;
        let joints = v.iter().flat_map(|p| p.joints).flat_map(u16::to_le_bytes);
        let mut attributes = toml! {
            POSITION = (self.floats(v.iter().map(|p| xyz(p.pos))))
            NORMAL = (self.floats(v.iter().map(|p| xyz(p.normal))))
            COLOR_0 = (self.floats(v.iter().map(|p| p.color)))
            JOINTS_0 = (self.add("VEC4", 5123, v.len(), joints))
            WEIGHTS_0 = (self.floats(v.iter().map(|p| p.weights)))
        };
        if let Some(uv) = uv {
            assert_eq!(uv.len(), v.len());
            let index = self.floats(uv.iter().copied());
            attributes.extend(toml! { TEXCOORD_0 = index });
        }
        // glTF applies morph offsets in bind space before skinning. Keep
        // position and normal deltas on the same vertex correspondence.
        let mut shapes = Vec::with_capacity(targets.len());
        for (name, shape) in targets {
            assert_eq!(v.len(), shape.vertices.len(), "{name} vertex count");
            assert!(mesh.indices == shape.indices, "{name} changed topology");
            let pairs = shape.vertices.iter().zip(v);
            shapes.push(toml! {
                POSITION = (self.floats(pairs.clone().map(|(p, base)| xyz(p.pos - base.pos))))
                NORMAL = (self.floats(pairs.map(|(p, base)| xyz(p.normal - base.normal))))
            });
        }
        for view in &mut self.views[first_view..] {
            view.insert("target".into(), 34962.into()); // ARRAY_BUFFER
        }
        let indices = self.add(
            "SCALAR",
            5125,
            mesh.indices.len(),
            mesh.indices.iter().copied().flat_map(u32::to_le_bytes),
        );
        self.views[indices].insert("target".into(), 34963.into()); // ELEMENT_ARRAY_BUFFER
        let mut primitive = toml! {
            attributes = attributes
            indices = indices
            material = material
        };
        let mut result = Table::new();
        if !shapes.is_empty() {
            primitive.insert("targets".into(), shapes.into());
            result.insert("weights".into(), vec![0.; targets.len()].into());
            let names: Vec<_> = targets.iter().map(|t| t.0).collect();
            result.insert("extras".into(), toml! { targetNames = names }.into());
        }
        result.insert("primitives".into(), vec![primitive].into());
        result
    }

    fn animation(
        &mut self,
        name: &str,
        duration: f64,
        frames: &[Pose],
        face_node: usize,
        weights: &[Vec<f32>],
    ) -> Table {
        assert_eq!(frames.len(), weights.len(), "{name} frame count");
        let step = duration / (frames.len() - 1) as f64;
        let time = self.floats((0..frames.len()).map(|i| [(step * i as f64) as f32]));
        let mut samplers = Vec::new();
        let mut channels = Vec::new();
        let mut channel = |node: usize, path: &str, output: usize| {
            channels.push(toml! {
                sampler = (samplers.len())
                target = { node = node, path = path }
            });
            samplers.push(toml! {
                input = time
                output = output
                interpolation = "LINEAR"
            });
        };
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
            channel(i, "translation", self.floats(positions.into_iter()));
            channel(i, "rotation", self.floats(rotations.into_iter()));
        }
        // A weights sampler packs every target for one frame before the next.
        let output = self.add(
            "SCALAR",
            5126,
            weights.len() * weights[0].len(),
            weights.iter().flatten().copied().flat_map(f32::to_le_bytes),
        );
        channel(face_node, "weights", output);
        let mut animation = toml! { name = name };
        animation.insert("samplers".into(), samplers.into());
        animation.insert("channels".into(), channels.into());
        animation
    }
}

pub(super) fn write(
    path: &Path,
    model: Model<'_>,
    rest: &Pose,
    clips: &[(&str, f64, Vec<Pose>)],
    weights: &[Vec<Vec<f32>>],
) -> io::Result<()> {
    let Model {
        body,
        face,
        targets,
        outfit,
    } = model;
    assert!(!targets.is_empty());
    assert_eq!(clips.len(), weights.len());
    assert!(weights.iter().flatten().all(|w| w.len() == targets.len()));
    let mut buffer = Buffer::default();
    let mut meshes = vec![
        buffer.mesh(body, 0, &[], None),
        buffer.mesh(face, 0, targets, None),
    ];
    let bind = buffer.floats(rest.joints.iter().map(inverse_bind));
    let mut nodes = Vec::new();
    for (i, joint) in rest.joints.iter().enumerate() {
        let (translation, rotation) = local(rest, i);
        let mut node = toml! {
            name = (joint.name)
            translation = (translation.to_vec())
            rotation = (rotation.to_vec())
        };
        let children: Vec<_> = rest
            .joints
            .iter()
            .enumerate()
            .filter_map(|(j, child)| (child.parent == Some(i)).then_some(j))
            .collect();
        if !children.is_empty() {
            node.extend(toml! { children = children });
        }
        nodes.push(node);
    }
    let joints: Vec<_> = (0..nodes.len()).collect();
    nodes.push(toml! { name = "Yaktoron" mesh = 0 skin = 0 });
    let face_node = nodes.len();
    nodes.push(toml! { name = "Face" mesh = 1 skin = 0 });
    let animations: Vec<_> = clips
        .iter()
        .zip(weights)
        .map(|((name, seconds, poses), w)| buffer.animation(name, *seconds, poses, face_node, w))
        .collect();
    let mut materials = vec![toml! {
        pbrMetallicRoughness = { roughnessFactor = 0.48, metallicFactor = 0.0 }
    }];
    let mut document = Table::new();
    if let Some(suit) = outfit {
        let png = std::fs::read("content/art/yex-flag.png")?;
        check_patch(&png)?;
        for (name, mesh, uv, roughness, opacity) in [
            ("Suit", &suit.shell, None, 0.42, 1.0),
            ("Visor", &suit.glass, None, 0.12, 0.115),
            ("Radomes", &suit.radomes, None, 0.21, 0.31),
            ("Flag", &suit.flag, Some(suit.uv.as_slice()), 0.77, 1.0),
        ] {
            let mut material = toml! { name = name };
            let mut pbr = toml! {
                roughnessFactor = roughness
                metallicFactor = 0.0
            };
            if opacity < 1.0 {
                material.insert("alphaMode".into(), "BLEND".into());
                pbr.insert("baseColorFactor".into(), vec![1., 1., 1., opacity].into());
            }
            if uv.is_some() {
                pbr.insert("baseColorTexture".into(), toml! { index = 0 }.into());
            }
            material.insert("pbrMetallicRoughness".into(), pbr.into());
            nodes.push(toml! { name = name mesh = (meshes.len()) skin = 0 });
            meshes.push(buffer.mesh(mesh, materials.len(), &[], uv));
            materials.push(material);
        }
        // Keep the image last. Its view has no accessor and excludes BIN padding.
        let image_view = buffer.views.len();
        document.extend(toml! {
            images = [{ name = "yex-flag", mimeType = "image/png", bufferView = image_view }]
            samplers = [{ wrapS = 33071, wrapT = 33071 }]
            textures = [{ source = 0, sampler = 0 }]
        });
        buffer.views.push(toml! {
            buffer = 0
            byteOffset = (buffer.bytes.len())
            byteLength = (png.len())
        });
        buffer.bytes.extend_from_slice(&png);
        buffer
            .bytes
            .resize(buffer.bytes.len().next_multiple_of(4), 0);
    }
    let roots: Vec<_> = std::iter::once(0)
        .chain(joints.len()..nodes.len())
        .collect();
    document.extend(toml! {
        asset = { version = "2.0", generator = "Astral Explorers" }
        scene = 0
        scenes = [{ nodes = roots }]
        skins = [{ skeleton = 0, joints = joints, inverseBindMatrices = bind }]
        buffers = [{ byteLength = (buffer.bytes.len()) }]
    });
    document.insert("nodes".into(), nodes.into());
    document.insert("meshes".into(), meshes.into());
    document.insert("materials".into(), materials.into());
    document.insert("bufferViews".into(), buffer.views.into());
    document.insert("accessors".into(), buffer.accessors.into());
    if !animations.is_empty() {
        document.insert("animations".into(), animations.into());
    }
    let header = json::encode(document)?;
    write_chunks(std::fs::File::create(path)?, &header, &buffer.bytes)
}

fn write_chunks(mut file: impl Write, header: &[u8], bin: &[u8]) -> io::Result<()> {
    // File header plus the length and type of each of the two chunks.
    let size = u32::try_from(12 + 8 + header.len() as u64 + 8 + bin.len() as u64)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "GLB exceeds 4 GiB"))?;
    file.write_all(b"glTF\x02\0\0\0")?;
    file.write_all(&size.to_le_bytes())?;
    for (tag, bytes) in [(b"JSON", header), (b"BIN\0", bin)] {
        file.write_all(&(bytes.len() as u32).to_le_bytes())?;
        file.write_all(tag)?;
        file.write_all(bytes)?;
    }
    Ok(())
}

#[test]
fn glb_lengths_cover_aligned_chunks_and_json_padding() {
    let header = json::encode(toml! { scene = 0 }).unwrap();
    let mut bytes = Vec::new();
    write_chunks(&mut bytes, &header, &[1, 2, 3, 0]).unwrap();
    assert_eq!(&bytes[..8], b"glTF\x02\0\0\0");
    assert_eq!(bytes.len(), 44);
    assert_eq!(&bytes[8..12], &44u32.to_le_bytes());
    assert_eq!(&bytes[12..16], &12u32.to_le_bytes());
    assert_eq!(&bytes[16..32], br#"JSON{"scene":0} "#);
    assert_eq!(&bytes[32..36], &4u32.to_le_bytes());
    assert_eq!(&bytes[36..], b"BIN\0\x01\x02\x03\0");
}
