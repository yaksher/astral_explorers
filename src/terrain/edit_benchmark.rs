//! Headless comparison of the journal and a simple tangent-plane tile model.
//! Run with `cargo test --release terrain::edits::edit_benchmark -- --ignored --nocapture`.
use super::{Body, Terrain, Vec3};
use std::{collections::HashSet, hint::black_box, time::Instant};

const PITCH: f64 = 0.5;
const SIDE: i32 = 32;
const TILE_METRES: f64 = PITCH * SIDE as f64;
const RADIUS: f64 = 12.;
const QUERIES: usize = 4096;

// Count tiles intersecting the projected circular footprint, including ejecta.
// Each modeled tile stores 32×32 independent samples of height and scar (f32).
// This is an estimate in a local tangent plane, without borders or compression.
fn dirty_tiles(sites: &[(f64, f64)]) -> usize {
    let mut tiles = HashSet::new();
    let extent = 1.5 * RADIUS;
    for &(x, z) in sites {
        let lo_x = ((x - extent) / TILE_METRES).floor() as i32;
        let hi_x = ((x + extent) / TILE_METRES).floor() as i32;
        let lo_z = ((z - extent) / TILE_METRES).floor() as i32;
        let hi_z = ((z + extent) / TILE_METRES).floor() as i32;
        for i in lo_x..=hi_x {
            for j in lo_z..=hi_z {
                let dx = x - x.clamp(i as f64 * TILE_METRES, (i + 1) as f64 * TILE_METRES);
                let dz = z - z.clamp(j as f64 * TILE_METRES, (j + 1) as f64 * TILE_METRES);
                if dx * dx + dz * dz <= extent * extent {
                    tiles.insert((i, j));
                }
            }
        }
    }
    tiles.len()
}

#[test]
#[ignore = "timing benchmark; run in release mode with --nocapture"]
fn crater_journal_vs_dirty_tile_estimate() {
    let body = Body::Earth;
    let direction = |x: f64, z: f64| Vec3::new(x, body.radius(), z).normalized();
    eprintln!("layout cuts journal_B tiles tile_MiB decode_ms query_ns");
    for count in [16usize, 128, 1024, 8192] {
        for (layout, spacing) in [("apron", 0.), ("cluster", 8.), ("sparse", 256.)] {
            let width = (count as f64).sqrt().ceil() as usize;
            let sites: Vec<_> = (0..count)
                .map(|i| {
                    if spacing == 0. {
                        // Keep hitting the same 32 m square as the journal grows.
                        ((i % 16) as f64 * 2., (i / 16 % 16) as f64 * 2.)
                    } else {
                        ((i % width) as f64 * spacing, (i / width) as f64 * spacing)
                    }
                })
                .collect();
            let mut terrain = Terrain::default();
            for &(x, z) in &sites {
                terrain.crater(body, direction(x, z), RADIUS).unwrap();
            }
            let bytes = terrain.encode();
            // Decode includes rebuilding the derived spatial index.
            let start = Instant::now();
            let decoded = Terrain::decode(black_box(&bytes)).unwrap();
            let decode_ms = start.elapsed().as_secs_f64() * 1000.;
            assert_eq!(decoded.encode(), bytes);
            // Query both occupied locations and points displaced toward the rim.
            let queries: Vec<_> = (0..QUERIES)
                .map(|i| {
                    let (x, z) = sites[i.wrapping_mul(73) % count];
                    direction(x + (i % 9) as f64 * 2., z)
                })
                .collect();
            let start = Instant::now();
            for &unit in &queries {
                black_box(decoded.sample(body, black_box(unit), 0.).height);
            }
            let ns = start.elapsed().as_secs_f64() * 1e9 / QUERIES as f64;
            let tiles = dirty_tiles(&sites);
            let tile_bytes = tiles * SIDE as usize * SIDE as usize * 2 * size_of::<f32>();
            eprintln!(
                "{layout:7} {count:4} {:9} {tiles:5} {:8.2} {decode_ms:9.3} {ns:8.1}",
                bytes.len(),
                tile_bytes as f64 / (1024. * 1024.)
            );
        }
    }
}
