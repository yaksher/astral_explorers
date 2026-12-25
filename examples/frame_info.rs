//! Inspect a single captured draw without a window, graphics libraries or
//! simulation. Build with --no-default-features on the checking machine.
use astral_explorers::render::{ALBEDO_BYTES, PATCH_VERTICES, RecordedFrame, THUMBNAIL_BYTES};
use std::{env, io, time::Instant};

fn draw_summary(f: &RecordedFrame) -> String {
    let h = &f.header;
    // Count all submitted ranges, even when several draws reuse the same
    // stored mesh or pose block. Pose records include each block header.
    let drawn_indices = u64::from(h.active_count)
        + f.draws
            .iter()
            .chain(&f.portrait_draws)
            .map(|d| u64::from(d.count))
            .sum::<u64>();
    let drawn_poses =
        u64::from(h.active_flex) + f.draws.iter().map(|d| u64::from(d.flex_count)).sum::<u64>();
    format!(
        "shapes={} glyphs={} hull_vertices={} stored_indices={} active_indices={} drawn_indices={} subdraws={} stored_poses={} active_poses={} drawn_poses={}",
        f.shapes.len() / 3,
        f.glyphs.len() / 6,
        f.vertices.len(),
        f.indices.len(),
        h.active_count,
        drawn_indices,
        f.draws.len() + f.portrait_draws.len(),
        f.poses.len(),
        h.active_flex,
        drawn_poses,
    )
}

fn version(bytes: &[u8]) -> u8 {
    // Only called on the successful encoding of a validated record.
    bytes[3]
}

fn main() -> io::Result<()> {
    let mut args = env::args_os().skip(1);
    let path = args
        .next()
        .filter(|_| args.next().is_none())
        .ok_or_else(|| io::Error::other("usage: frame_info FRAME.kfr"))?;
    let start = Instant::now();
    let f = RecordedFrame::load(path)?;
    let loaded = start.elapsed();
    let start = Instant::now();
    let bytes = f.encode()?;
    let encoded = start.elapsed();
    let h = &f.header;
    println!(
        "KFR{} pixels={}x{} viewport={}x{} mode={} shader_time={} revision={}",
        version(&bytes),
        h.pixels[0],
        h.pixels[1],
        h.viewport[0],
        h.viewport[1],
        h.scene[2],
        h.scene[7],
        h.revision
    );
    println!("{}", draw_summary(&f));
    println!(
        "thumbnails={} thumbnail_pages={}",
        f.thumbnails.len(),
        f.thumbnail_pixels.len() / THUMBNAIL_BYTES,
    );
    println!(
        "patches={} trees={} sprites={} effects={} textures={} bytes={} load_us={} encode_us={}",
        f.terrain.len() / PATCH_VERTICES,
        f.trees.len(),
        f.sprites.len(),
        f.effects.len(),
        f.albedo.len() / ALBEDO_BYTES,
        bytes.len(),
        loaded.as_micros(),
        encoded.as_micros()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::render::{Draw, Header, HullVertex, Portrait};

    fn empty() -> RecordedFrame {
        let mut scene = [0.; 92];
        scene[0] = 64.;
        scene[1] = 64.;
        RecordedFrame {
            header: Header {
                pixels: [64, 64],
                viewport: [64., 64.],
                revision: 1,
                active_count: 0,
                active_flex: 0,
                scene,
            },
            shapes: vec![],
            glyphs: vec![],
            vertices: vec![],
            indices: vec![],
            draws: vec![],
            poses: vec![],
            terrain: vec![],
            trees: vec![],
            sprites: vec![],
            effects: vec![],
            albedo: vec![],
            thumbnails: vec![],
            thumbnail_pixels: vec![],
            portraits: vec![],
            portrait_draws: vec![],
        }
    }

    #[test]
    fn shared_ranges_count_each_draw() {
        let mut f = empty();
        f.header.active_count = 3;
        f.header.active_flex = 2;
        f.vertices = vec![
            HullVertex {
                pos: [0.; 3],
                normal: [0., 1., 0.],
                color: 0,
                part: 0,
                logical: 0,
                slot: 0,
            };
            3
        ];
        f.indices = vec![0, 1, 2];
        f.poses = vec![[0.; 8]; 2];
        f.poses[0][7] = 1.;
        f.draws = vec![
            Draw {
                first: 0,
                count: 3,
                pose: [0.; 12],
                flex_start: 0,
                flex_count: 2,
            };
            2
        ];
        f.portraits.push(Portrait {
            bounds: [12., 14., 30., 30.],
            before: 0,
        });
        f.portrait_draws.push(Draw {
            flex_count: 0,
            ..f.draws[0]
        });
        let bytes = f.encode().unwrap();
        let validated = RecordedFrame::decode(&bytes).unwrap();
        assert!(draw_summary(&validated).contains("stored_indices=3 active_indices=3 drawn_indices=12 subdraws=3 stored_poses=2 active_poses=2 drawn_poses=6"));
        let [b'K', b'F', b'R', expected_version, ..] = bytes.as_slice() else {
            panic!("encoded frame must begin with the KFR tag");
        };
        assert_eq!(version(&validated.encode().unwrap()), *expected_version);
    }

    #[test]
    fn empty_frame() {
        let bytes = empty().encode().unwrap();
        let validated = RecordedFrame::decode(&bytes).unwrap();
        assert!(draw_summary(&validated).contains("stored_indices=0 active_indices=0 drawn_indices=0 subdraws=0 stored_poses=0 active_poses=0 drawn_poses=0"));
    }

    #[test]
    fn damaged_checksum() {
        let mut bytes = empty().encode().unwrap();
        let tail = bytes.len() - 1;
        bytes[tail] ^= 1;
        let err = RecordedFrame::decode(&bytes).unwrap_err();
        assert_eq!(err.to_string(), "frame checksum mismatch");
    }
}
