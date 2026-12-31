//! API-independent draw data and single-frame capture (KFR v25).
//! Coordinates and shader bindings are described in benchmarks/frame/FORMAT.md.
//! No native handles, persistent buffer addresses, clocks or simulation state.
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

const TAG: &[u8; 4] = b"KFR\x19";
const LIMIT: usize = 128 << 20;
pub const ALBEDO_BYTES: usize = 512 * 512 * 4;
pub const THUMBNAIL_BYTES: usize = 128 * 128 * 4;
pub const MAX_THUMBNAILS: usize = 512;
pub const PATCH_VERTICES: usize = 81;
pub type Scene = [f32; 92];
pub type MemberPose = [f32; 8];

fn invalid(why: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, why)
}

// The public repr(C) records also feed the GPU. Encode individual fields
// in little endian, never native padding. Read only after checking the full
// byte count of the containing record or batch.
trait Field: Sized {
    fn write(&self, out: &mut Vec<u8>);
    fn read(src: &mut &[u8]) -> Self;
    fn finite(&self) -> bool;

    fn write_batch(items: &[Self], out: &mut Vec<u8>) {
        for item in items {
            item.write(out);
        }
    }

    // The caller has checked the complete input size and reserved count
    // elements. Ordinary records retain their field-by-field codec.
    fn read_batch(src: &mut &[u8], data: &mut Vec<Self>, count: usize) {
        for _ in 0..count {
            data.push(Self::read(src));
        }
    }
}

macro_rules! scalar {
    ($ty:ty, $valid:expr) => {
        impl Field for $ty {
            fn write(&self, out: &mut Vec<u8>) {
                out.extend_from_slice(&self.to_le_bytes());
            }
            fn read(src: &mut &[u8]) -> Self {
                let (head, rest) = src.split_first_chunk().unwrap();
                *src = rest;
                Self::from_le_bytes(*head)
            }
            fn finite(&self) -> bool {
                ($valid)(*self)
            }
        }
    };
}
scalar!(i16, |_| true);
// The two raw RGBA byte arrays have no alignment, padding, endian or
// numeric conversion. Copy their complete, already bounded byte ranges.
impl Field for u8 {
    fn write(&self, out: &mut Vec<u8>) {
        out.push(*self);
    }

    fn read(src: &mut &[u8]) -> Self {
        let (&head, rest) = src.split_first().unwrap();
        *src = rest;
        head
    }

    fn finite(&self) -> bool {
        true
    }

    fn write_batch(items: &[Self], out: &mut Vec<u8>) {
        out.extend_from_slice(items);
    }

    fn read_batch(src: &mut &[u8], data: &mut Vec<Self>, count: usize) {
        let (bytes, rest) = src.split_at(count);
        data.extend_from_slice(bytes);
        *src = rest;
    }
}
scalar!(u16, |_| true);
scalar!(u32, |_| true);
scalar!(u64, |_| true);
scalar!(f32, f32::is_finite);

impl<T: Field, const N: usize> Field for [T; N] {
    fn write(&self, out: &mut Vec<u8>) {
        for v in self {
            v.write(out);
        }
    }
    fn read(src: &mut &[u8]) -> Self {
        std::array::from_fn(|_| T::read(src))
    }
    fn finite(&self) -> bool {
        self.iter().all(Field::finite)
    }
}

macro_rules! record {
    ($name:ident { $($field:ident: $ty:ty),+ $(,)? }) => {
        #[repr(C)]
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub struct $name { $(pub $field: $ty),+ }
        const _: () = assert!(size_of::<$name>() == 0 $(+ size_of::<$ty>())+);
        impl Field for $name {
            fn write(&self, out: &mut Vec<u8>) {
                $(self.$field.write(out);)+
            }
            fn read(src: &mut &[u8]) -> Self {
                Self { $($field: <$ty>::read(src)),+ }
            }
            // The batch boundary is already checked. Keep a fixed-size
            // source per record so field reads specialize to known offsets.
            // No reinterpret casts, padding, or native-endian copies.
            fn read_batch(src: &mut &[u8], data: &mut Vec<Self>, count: usize) {
                let (bytes, rest) = src.split_at(count * size_of::<$name>());
                *src = rest;
                for record in bytes.as_chunks::<{size_of::<$name>()}>().0 {
                    let mut input = &record[..];
                    data.push(Self::read(&mut input));
                }
            }
            fn finite(&self) -> bool {
                $(self.$field.finite())&&+
            }
        }
    }
}

record!(Header {
    pixels: [u32; 2],
    viewport: [f32; 2],
    revision: u64,
    active_count: u32,
    active_flex: u32,
    scene: Scene,
});
record!(Shape {
    x: f32,
    y: f32,
    color: u32
});
// Insert the square before a shape vertex, preserving the UI's paint order.
record!(Thumbnail {
    x: f32,
    y: f32,
    size: f32,
    before: u32,
    page: u32
});
// Draw the portrait after the preceding shapes, in its own depth range.
record!(Portrait {
    bounds: [f32; 4],
    before: u32
});
record!(Glyph {
    x: f32,
    y: f32,
    u: f32,
    v: f32,
    color: u32
});
record!(HullVertex {
    pos: [f32; 3],
    normal: [f32; 3],
    color: u32,
    part: u32,    // material, animation and surface flags
    logical: u32, // assembly selection, shared by symmetry copies
    slot: u32,    // pose and flight inspection, unique within the draw
});
record!(GroundVertex {
    view: [f32; 3],
    normal: [f32; 3],
    material: f32,
    biome: i16,
    cover: u16, // high byte tree cover or palette blend, low byte impact scar
});
record!(Tree {
    view: [f32; 3],
    up: [f32; 3],
    height: f32,
    style: u32
});
// Ordinary effects expand to up to 32 quads each. A contiguous suffix of
// windward samples expands to two quads per sample.
pub const MAX_EFFECTS: usize = 64;
// A busy scene must not displace the active vehicle’s engine streams.
pub const MAX_EXHAUST: usize = 128;
// A prefix of one quad per retained trail segment.
pub const MAX_TRAILS: usize = 384;
pub const MAX_SURFACE_SAMPLES: usize = 4096;
record!(Effect {
    center: [f32; 3], // camera-relative metres, east/up/south
    age: f32,         // seconds
    normal: [f32; 3],
    scale: f32,          // part radius or scrape intensity
    direction: [f32; 3], // preferred spark travel or beam displacement
    air: f32,            // density, confinement for exhaust, temperature for glow
    kind: u32,
    seed: u32
});
impl Effect {
    pub const EXPLOSION: u32 = 0;
    pub const FRAGMENTS: u32 = 1;
    pub const SPARKS: u32 = 2;
    pub const FIRE: u32 = 3;
    pub const LEAK: u32 = 4;
    pub const BEAM: u32 = 5;
    pub const PLASMA: u32 = 6;
    pub const VAPOR: u32 = 7;
    pub const DUST: u32 = 8;
    pub const METAL: u32 = 9;
    pub const ENTRY_WAKE: u32 = 10;
    pub const EJECTA: u32 = 11;
    pub const EXHAUST: u32 = 12;
    pub const WASH: u32 = 13;
    pub const GLOW: u32 = 14;
    pub const TRAIL: u32 = 15;
    pub const ROTOR: u32 = 16;

    pub fn surface_sample(&self) -> bool {
        matches!(self.kind, Self::PLASMA | Self::VAPOR)
    }
}
// A subrange of the shared mesh, its local origin and three axes, and
// a subrange of the pose array. The two ranges can differ across draws.
record!(Draw {
    first: u32,
    count: u32,
    pose: [f32; 12],
    flex_start: u32,
    flex_count: u32,
});

fn batch<T: Field>(src: &mut &[u8]) -> io::Result<Vec<T>> {
    if src.len() < 4 {
        return Err(invalid("missing frame batch"));
    }
    let count = u32::read(src) as usize;
    if count > src.len() / size_of::<T>() {
        return Err(invalid("truncated frame batch"));
    }
    let mut data = Vec::new();
    data.try_reserve_exact(count).map_err(io::Error::other)?;
    T::read_batch(src, &mut data, count);
    Ok(data)
}

macro_rules! batches {
    ($($name:ident: $ty:ty),+ $(,)?) => {
        #[derive(Debug, PartialEq)]
        pub struct RecordedFrame {
            pub header: Header,
            $(pub $name: Vec<$ty>),+
        }
        impl RecordedFrame {
            fn checked_len(&self) -> io::Result<usize> {
                let mut size = TAG.len() + size_of::<Header>() + 4;
                if !self.header.finite() {
                    return Err(invalid("non-finite frame header"));
                }
                $(
                    size = size.saturating_add(4).saturating_add(size_of_val(&self.$name[..]));
                    if size > LIMIT { return Err(invalid("frame too large")); }
                    if !self.$name.iter().all(Field::finite) {
                        return Err(invalid(concat!("non-finite ", stringify!($name))));
                    }
                )+
                self.validate()?;
                Ok(size)
            }

            pub fn encode(&self) -> io::Result<Vec<u8>> {
                let len = self.checked_len()?;
                let mut out = Vec::new();
                out.try_reserve_exact(len).map_err(io::Error::other)?;
                out.extend_from_slice(TAG);
                self.header.write(&mut out);
                $(
                    (self.$name.len() as u32).write(&mut out);
                    <$ty>::write_batch(&self.$name, &mut out);
                )+
                crate::checkpoint::checksum(&out).write(&mut out);
                debug_assert_eq!(len, out.len());
                Ok(out)
            }

            pub fn decode(bytes: &[u8]) -> io::Result<Self> {
                if bytes.len() > LIMIT || bytes.len() < TAG.len() + size_of::<Header>() + 4 {
                    return Err(invalid("invalid frame size"));
                }
                let (body, crc) = bytes.split_at(bytes.len()-4);
                let mut src = body.strip_prefix(TAG).ok_or_else(|| invalid("unknown frame version"))?;
                if crate::checkpoint::checksum(body).to_le_bytes() != crc {
                    return Err(invalid("frame checksum mismatch"));
                }
                let frame = Self {
                    header: Header::read(&mut src),
                    $($name: batch::<$ty>(&mut src)?),+
                };
                if !src.is_empty() { return Err(invalid("trailing frame data")); }
                frame.checked_len()?;
                Ok(frame)
            }
        }
    };
}
batches! {
    shapes: Shape,
    glyphs: Glyph,
    vertices: HullVertex,
    indices: u32,
    draws: Draw,
    poses: MemberPose,
    terrain: GroundVertex,
    trees: Tree,
    sprites: Tree,
    effects: Effect,
    albedo: u8,
    thumbnails: Thumbnail,
    thumbnail_pixels: u8,
    portraits: Portrait,
    portrait_draws: Draw,
}

impl RecordedFrame {
    pub fn load(path: impl AsRef<Path>) -> io::Result<Self> {
        let file = File::open(path)?;
        if file.metadata()?.len() > LIMIT as u64 {
            return Err(invalid("frame too large"));
        }
        let mut bytes = Vec::new();
        file.take(LIMIT as u64 + 1).read_to_end(&mut bytes)?;
        Self::decode(&bytes)
    }

    fn validate(&self) -> io::Result<()> {
        let h = &self.header;
        if h.pixels.iter().any(|&d| !(1..=8192).contains(&d))
            || h.pixels[0] * h.pixels[1] > 16_777_216
            || h.viewport.iter().any(|&d| !(1.0..=8192.).contains(&d))
            || h.scene[0] <= 0.
            || h.scene[1] <= 0.
        {
            return Err(invalid("invalid frame viewport"));
        }
        // In a chart the vehicle pose block holds a source and up to two
        // shadow casters. Each sphere must lie outside the receiving globe.
        let s = &h.scene;
        if s[2] == 2. && s[56..68] != [0.; 12] {
            if s[49] <= 0. || s[59] <= 0. || s[63] <= 0. {
                return Err(invalid("missing eclipse source, blocker or receiver"));
            }
            for &[x, y, z, r] in s[56..68].as_chunks::<4>().0 {
                if [x, y, z, r] == [0.; 4] {
                    continue;
                }
                let range2 = x * x + y * y + z * z;
                if r <= 0. || !range2.is_finite() || range2 <= (1. + r).powi(2) {
                    return Err(invalid("invalid eclipse sphere"));
                }
            }
        }
        if !self.shapes.len().is_multiple_of(3)
            || !self.glyphs.len().is_multiple_of(6)
            || !self.terrain.len().is_multiple_of(PATCH_VERTICES)
            || !self.indices.len().is_multiple_of(3)
            || self
                .indices
                .iter()
                .any(|&i| i as usize >= self.vertices.len())
            || (h.active_count > 0 && h.revision == 0)
            || self.draws.len() > 65_536
        {
            return Err(invalid("invalid frame geometry"));
        }
        let pages = self.thumbnail_pixels.len() / THUMBNAIL_BYTES;
        if !self.thumbnail_pixels.len().is_multiple_of(THUMBNAIL_BYTES)
            || pages > MAX_THUMBNAILS
            || self.thumbnails.len() > MAX_THUMBNAILS
            || !self.thumbnails.is_sorted_by_key(|t| t.before)
            || self.thumbnails.iter().any(|t| {
                t.size <= 0.
                    || !t.before.is_multiple_of(3)
                    || t.before as usize > self.shapes.len()
                    || t.page as usize >= pages
            })
        {
            return Err(invalid("invalid thumbnail batch"));
        }
        if self.portraits.len() > 1
            || self.portraits.is_empty() != self.portrait_draws.is_empty()
            || self.portrait_draws.len() > 32
            || self.portraits.iter().any(|p| {
                let [x, y, w, h] = p.bounds;
                x < 0.
                    || y < 0.
                    || w <= 0.
                    || h <= 0.
                    || x + w > self.header.viewport[0]
                    || y + h > self.header.viewport[1]
                    || !p.before.is_multiple_of(3)
                    || p.before as usize > self.shapes.len()
                    || self.header.revision == 0
            })
            || self
                .portrait_draws
                .iter()
                .any(|d| d.count == 0 || d.flex_start != 0 || d.flex_count != 0)
        {
            return Err(invalid("invalid pilot portrait"));
        }
        let layers = self.albedo.len() / ALBEDO_BYTES;
        if !self.albedo.len().is_multiple_of(ALBEDO_BYTES)
            || self.vertices.iter().any(|v| {
                v.part & (1 << 24) != 0 && !(1..=layers).contains(&((v.part as usize >> 8) & 255))
            })
        {
            return Err(invalid("invalid hull texture layer"));
        }
        let bursts = self
            .effects
            .iter()
            .position(Effect::surface_sample)
            .unwrap_or(self.effects.len());
        let samples = &self.effects[bursts..];
        let trails = self.effects[..bursts]
            .iter()
            .take_while(|e| e.kind == Effect::TRAIL)
            .count();
        let ordinary = &self.effects[trails..bursts];
        let jets = ordinary
            .iter()
            .filter(|e| matches!(e.kind, Effect::EXHAUST | Effect::WASH))
            .count();
        if jets > MAX_EXHAUST
            || trails > MAX_TRAILS
            || ordinary.iter().any(|e| e.kind == Effect::TRAIL)
            || ordinary.len() - jets > MAX_EFFECTS
            || samples.len() > MAX_SURFACE_SAMPLES
            || samples.iter().any(|e| !e.surface_sample())
            || self.effects.iter().any(|e| {
                e.kind > Effect::ROTOR
                    || (e.kind == Effect::ROTOR
                        && (!matches!(e.seed, 2 | 3)
                            || e.air <= 0.
                            || e.normal == [0.; 3]
                            || e.direction == [0.; 3]))
                    || (e.kind == Effect::TRAIL
                        && (!(0.0..=1.).contains(&e.normal[0])
                            || !(0.0..=0.5).contains(&e.normal[1])))
                    || (e.kind == Effect::EXHAUST
                        && (e.seed & 15 > 10
                            || !(0.0..=1.).contains(&e.normal[0])
                            || e.normal[1] < 0.
                            || !(-1.0..=1.).contains(&e.normal[2])))
                    || (e.kind == Effect::ENTRY_WAKE
                        && (!(0.0..=1.).contains(&e.normal[0]) || e.direction == [0.; 3]))
                    || (e.kind == Effect::VAPOR && e.direction == [0.; 3])
                    || e.age < 0.
                    || e.scale <= 0.
                    || !(0.0..=1.).contains(&e.air)
            })
        {
            return Err(invalid("invalid effect batch"));
        }
        // Shared meshes may repeat a range. Bound expanded draw work
        // before visiting the indices so a tiny record cannot fan out
        // into unbounded validation or GPU work.
        let draws = self.draws.iter().chain(&self.portrait_draws);
        let total =
            u64::from(h.active_count) + draws.clone().map(|d| u64::from(d.count)).sum::<u64>();
        if total > 24_000_000 {
            return Err(invalid("too many drawn indices"));
        }
        let total_poses = u64::from(h.active_flex)
            + self
                .draws
                .iter()
                .map(|d| u64::from(d.flex_count))
                .sum::<u64>();
        if total_poses > 24_000_000 {
            return Err(invalid("too many drawn poses"));
        }
        self.validate_draw(0, h.active_count, 0, h.active_flex)?;
        for draw in draws {
            self.validate_draw(draw.first, draw.count, draw.flex_start, draw.flex_count)?;
        }
        Ok(())
    }

    fn validate_draw(&self, first: u32, count: u32, start: u32, len: u32) -> io::Result<()> {
        let range = |i: u32, n: u32| (i as usize)..(i as usize).saturating_add(n as usize);
        let indices = self
            .indices
            .get(range(first, count))
            .ok_or_else(|| invalid("draw outside mesh"))?;
        let poses = self
            .poses
            .get(range(start, len))
            .ok_or_else(|| invalid("draw outside pose table"))?;
        if !count.is_multiple_of(3) {
            return Err(invalid("invalid draw size"));
        }
        // Only the prefix can act as poses. A hot member references
        // three records after that prefix, in physical member order.
        let members = if let Some((header, records)) = poses.split_first() {
            let n = header[7] as usize;
            if n == 0 || n > records.len() || header[7] != n as f32 {
                return Err(invalid("invalid member count"));
            }
            let (members, data) = records.split_at(n);
            let mut fields = 0;
            for pose in members {
                let tag = pose[7];
                if !tag.is_finite() || tag < 0. {
                    return Err(invalid("invalid pose tag"));
                }
                if tag >= 2. {
                    fields += 1;
                    if (tag as usize >> 1) != fields || (2. * tag).fract() != 0. {
                        return Err(invalid("invalid temperature field index"));
                    }
                }
            }
            if data.len() != fields * 3
                || data.chunks_exact(3).any(|field| {
                    !field[..2].iter().flatten().all(|v| v.is_finite())
                        || field[0][7] < 0.
                        || field[2].iter().any(|t| !(0. ..=12_600.).contains(t))
                })
            {
                return Err(invalid("invalid temperature field"));
            }
            let ablation = header[4].hypot(header[5]).hypot(header[6]);
            if !ablation.is_finite() || ablation > 1.0 + 4.0 * f32::EPSILON {
                return Err(invalid("invalid optical ablation direction"));
            }
            members
        } else {
            poses
        };
        // The hull shader can also read unindexed fin pivots and bearings.
        for &index in indices {
            let i = index as usize;
            let part = self.vertices[i].part;
            if part & (1 << 27) != 0
                && part & (1 << 28) == 0
                && ((part >> 25) & 3) as usize >= self.vertices.len()
            {
                return Err(invalid("fin pivot outside mesh"));
            }
            let slot = self.vertices[i].slot as usize;
            if part & (1 << 22) != 0 && slot < members.len() && members[slot][7] as u32 & 1 != 0 {
                let offset = (part as usize >> 8) & 255;
                if offset > i || i - offset + 1 >= self.vertices.len() {
                    return Err(invalid("missing gear pivot"));
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[path = "render_tests.rs"]
mod tests;
