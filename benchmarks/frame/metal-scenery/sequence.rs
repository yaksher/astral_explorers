//! Use the actual camera and exact revision source. No timing hooks.
#[allow(dead_code)]
mod landscape;
use astral_explorers::{
    flight::{Body, Vec3},
    terrain::Terrain,
};
use landscape::{Landscape, View};
use std::ffi::c_void;

unsafe extern "C" {
    fn check_start();
    fn check_end();
    fn check_packet(
        scenario: u32,
        revision: u64,
        patches: usize,
        terrain: *const c_void,
        trees: usize,
        models: *const c_void,
        sprites: usize,
        billboards: *const c_void,
    ) -> usize;
}

fn synthetic() {
    // Equal-size partitions, missing groups, overwritten slots, replay zero,
    // generation reset (including ABA in a slot), then a monotonic wrap.
    for i in 0..36 {
        let (revision, patches, models, sprites, seed) = match i {
            0..12 => (9, 1, 2, 1, 1),
            12..15 => (9, 1, 1, 2, 2),
            15..18 => (9, 0, 0, 0, 0),
            18..21 => (9, 1, 1, 2, 3),
            21..27 => (0, 1, 1, 2, i),
            27 => (8, 1, 1, 2, 4),
            28..30 => (11, 1, 1, 2, 5),
            30 => (8, 1, 1, 2, 6),
            31 => (u64::MAX, 1, 1, 2, 7),
            32 => (0, 1, 1, 2, 8),
            _ => (1, 1, 1, 2, 9),
        };
        let ground = [seed; 2592];
        let trees = [seed + 30; 64];
        let far = [seed + 60; 64];
        // SAFETY: the native driver copies the bounded slices synchronously.
        let copied = unsafe {
            check_packet(
                0,
                revision,
                patches,
                ground.as_ptr().cast(),
                models,
                trees.as_ptr().cast(),
                sprites,
                far.as_ptr().cast(),
            )
        };
        let hit = matches!(i, 3..6) || (!cfg!(original_offsets) && matches!(i, 9..12));
        assert_eq!(
            copied,
            if hit {
                0
            } else {
                patches * 2592 + (models + sprites) * 32
            }
        );
    }
}

fn main() {
    // SAFETY: only this thread owns the native fixture until check_end.
    unsafe { check_start() };
    synthetic();
    let mut land = Landscape::default();
    let body = Body::Earth;
    let base = Terrain::default();
    let mut a = base.clone();
    let mut b = base.clone();
    let r = body.radius();
    let direction = |x| Vec3::new(x, r, -150.).normalized();
    a.excavate(body, direction(19.), 32., 0.5).unwrap();
    b.excavate(body, direction(33.), 20., 3.).unwrap();
    let mut last = 0;
    let mut hit_mask = 0;
    for frame in 0..180 {
        let mut eyes = [Vec3::Z * 1e13; Body::ALL.len()];
        let map = (105..135).contains(&frame);
        let scenario = match frame {
            0..36 => 1,    // partial flight and hold
            36..39 => 2,   // HUD only
            39..48 => 3,   // restore the same geometry
            48..60 => 4,   // edits
            60..72 => 5,   // replace with equal revision
            72..90 => 6,   // fast translation
            90..105 => 7,  // orbital cut
            105..135 => 8, // changing map reach
            _ => 9,        // return and settle
        };
        let terrain = match scenario {
            4 => &a,
            5 => &b,
            _ => &base,
        };
        eyes[body as usize] = match scenario {
            6 => Vec3::new(300. * (frame - 72) as f64, r + 2800., -80.),
            7 => Vec3::Z * (r + 90000.),
            8 => Vec3::new(19., r + 2000., -80.),
            _ => Vec3::new(19., r + 10., -80.),
        };
        let view = View {
            axes: [Vec3::X, Vec3::Y, Vec3::Z * -1.],
            size: [1728., 1117.],
            focal: 1320.,
            angle: if map {
                [0.35_f64, 0.5, 0.8][(frame / 5) % 3]
            } else {
                0.5_f64
            }
            .to_radians(),
            map,
            time: 0.,
        };
        land.begin();
        if scenario != 2 {
            if map {
                land.stream_map()
            } else {
                land.stream_flight()
            }
            land.draw_system(terrain, eyes, &view);
        }
        let rev = land.output_revision();
        let models = &land.trees.models;
        let sprites = &land.trees.sprites;
        // SAFETY: counts describe complete repr(C) arrays and the call retains no pointers.
        let copied = unsafe {
            check_packet(
                scenario,
                rev,
                land.vertices.len() / 81,
                land.vertices.as_ptr().cast(),
                models.len(),
                models.as_ptr().cast(),
                sprites.len(),
                sprites.as_ptr().cast(),
            )
        };
        if !land.vertices.is_empty() {
            if rev != last || matches!(frame, 39 | 48 | 60 | 72 | 90 | 105 | 135) {
                assert!(copied > 0);
            }
            if copied == 0 {
                hit_mask |= 1 << (frame % 3);
            }
        }
        last = rev;
    }
    assert_eq!(hit_mask, 7);
    // SAFETY: waits for any remaining submitted reads.
    unsafe { check_end() };
}
