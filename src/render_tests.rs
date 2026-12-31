use super::*;

fn frame() -> RecordedFrame {
    let mut scene = [0.; 92];
    scene[..3].copy_from_slice(&[1440., 900., 1.]);
    scene[34] = 725.;
    let mut vertices = vec![
        HullVertex {
            pos: [1., -0., -4.],
            normal: [0., 1., 0.],
            color: 0x7be6_e2ff,
            part: 0,
            logical: 650,
            slot: 0,
        };
        4
    ];
    vertices[0].part = 1 << 22;
    let mut poses = vec![[0.; 8]; 2];
    poses[0][7] = 1.; // One member, deployed gear and some heat.
    poses[0][1] = 1.;
    poses[1][7] = 1.25;
    let tree = Tree {
        view: [1., 2., 3.],
        up: [0., 1., 0.],
        height: 7.,
        style: 0x0302_0182,
    };
    RecordedFrame {
        header: Header {
            pixels: [2880, 1800],
            viewport: [1440., 900.],
            revision: 0xfedc_ba98_7654_3210,
            active_count: 3,
            active_flex: 2,
            scene,
        },
        shapes: vec![
            Shape {
                x: 31.,
                y: 42.,
                color: 0x1234_56ab
            };
            3
        ],
        glyphs: vec![
            Glyph {
                x: 1.,
                y: 3.,
                u: 0.5,
                v: 0.25,
                color: 0xffff_ffff
            };
            6
        ],
        vertices,
        indices: vec![0, 1, 2, 1, 2, 3],
        draws: vec![Draw {
            first: 3,
            count: 3,
            pose: [1.; 12],
            flex_start: 2,
            flex_count: 0,
        }],
        poses,
        terrain: vec![
            GroundVertex {
                view: [0.; 3],
                normal: [1., 0., 0.],
                material: 0.125,
                biome: -32767,
                cover: 0xff89
            };
            81
        ],
        trees: vec![tree],
        sprites: vec![Tree { style: 33, ..tree }],
        effects: vec![Effect {
            center: [1., 2., 3.],
            age: 0.18,
            normal: [0., 1., 0.],
            scale: 1.5,
            direction: [-1., 0., 0.],
            air: 0.3,
            kind: Effect::SPARKS,
            seed: 0x7598_5ca3,
        }],
        albedo: Vec::new(),
        thumbnails: Vec::new(),
        thumbnail_pixels: Vec::new(),
        portraits: Vec::new(),
        portrait_draws: Vec::new(),
    }
}

fn seal(mut bytes: Vec<u8>) -> Vec<u8> {
    bytes.extend_from_slice(&crate::checkpoint::checksum(&bytes).to_le_bytes());
    bytes
}

#[test]
fn t08_record_matches_fixed_byte_offsets_and_retains_float_bits() {
    let original = frame();
    let bytes = original.encode().unwrap();
    assert_eq!(bytes.len(), 3648);
    assert_eq!(&bytes[..4], b"KFR\x19");
    assert_eq!(&bytes[4..8], &2880_u32.to_le_bytes());
    assert_eq!(&bytes[20..28], &[16, 50, 84, 118, 152, 186, 220, 254]);
    assert_eq!(&bytes[404..408], &[3, 0, 0, 0]);
    assert_eq!(&bytes[416..420], &[0xab, 0x56, 0x34, 0x12]);
    assert_eq!(&bytes[576..580], &[0, 0, 0, 128]);
    assert_eq!(&bytes[764..768], &[3, 0, 0, 0]);
    assert_eq!(&bytes[604..608], &650_u32.to_le_bytes());
    assert_eq!(&bytes[860..864], &1_f32.to_le_bytes());
    assert_eq!(&bytes[892..896], &1.25_f32.to_le_bytes());
    assert_eq!(&bytes[928..932], &[1, 128, 137, 255]);
    assert_eq!(&bytes[3560..3564], &[33, 0, 0, 0]);
    assert_eq!(&bytes[3564..3568], &[1, 0, 0, 0]);
    assert_eq!(&bytes[3580..3584], &0.18f32.to_le_bytes());
    assert_eq!(&bytes[3616..3620], &[2, 0, 0, 0]);
    assert_eq!(&bytes[3620..3624], &[0xa3, 0x5c, 0x98, 0x75]);
    let decoded = RecordedFrame::decode(&bytes).unwrap();
    assert_eq!(decoded, original);
    assert_eq!(decoded.encode().unwrap(), bytes);
}

#[test]
fn chart_shadow_spheres_round_trip_only_in_a_complete_layout() {
    let mut map = frame();
    map.header.scene[2] = 2.;
    assert!(map.encode().is_ok());
    map.header.scene[49] = 6_371_000.;
    map.header.scene[56..64].copy_from_slice(&[23_481., 0., 0., 109., 60., 0., 0., 0.27]);
    assert!(map.encode().is_ok());
    map.header.scene[64..68].copy_from_slice(&[32., 0., -0.5, 0.08]);
    assert_eq!(RecordedFrame::decode(&map.encode().unwrap()).unwrap(), map);
    let good = map.header.scene;
    for (slot, bad) in [
        (49, 0.),
        (59, 0.),
        (63, 0.),
        (64, f32::MAX),
        (67, -1.),
        (67, 0.),
        (60, 1.),
    ] {
        map.header.scene = good;
        map.header.scene[slot] = bad;
        assert!(map.encode().is_err(), "slot {slot}");
        // The same positions store an unconstrained vehicle pose in flight.
        map.header.scene[2] = 1.;
        assert!(map.encode().is_ok());
    }
}

#[test]
fn t08_local_temperatures_cannot_alias_a_pose_or_the_next_draw() {
    let mut f = frame();
    f.header.active_flex = 5;
    f.poses[1][7] = 2.5; // Scorched, field one, stowed gear.
    f.poses.extend([
        [0., 0., 0., 0., 1., 0., 0., 1.],
        [0., 1., 0., 0., 0., 0., 1., 0.],
        [288., 288., 1500., 1500., 288., 288., 1500., 1500.],
    ]);
    // This would be an invalid hinge if the field index deployed gear.
    f.vertices[0].part |= 1 << 8;
    let bytes = f.encode().unwrap();
    assert_eq!(RecordedFrame::decode(&bytes).unwrap(), f);
    for bad in [0., 2.25, 3.5, 4., f32::INFINITY, f32::NAN] {
        f.poses[1][7] = bad;
        assert!(f.encode().is_err(), "tag {bad}");
    }
    f.poses[1][7] = 2.;
    f.header.active_flex = 4;
    assert!(f.encode().is_err());
    f.header.active_flex = 5;
    for bad in [-1., 12601., f32::NAN] {
        f.poses[4][0] = bad;
        assert!(f.encode().is_err(), "kelvin {bad}");
    }
    f.poses[4][0] = 288.;
    f.poses[2][1] = f32::NAN;
    assert!(f.encode().is_err());
}

#[test]
fn wide_part_ids_and_large_pose_blocks_survive_capture_and_replay() {
    let mut f = frame();
    f.header.active_flex = 514;
    f.poses.resize(514, [0.; 8]);
    f.poses[0][7] = 513.;
    f.vertices[0].slot = 512;
    f.poses[513][7] = 1.75;
    let bytes = f.encode().unwrap();
    assert_eq!(RecordedFrame::decode(&bytes).unwrap(), f);
    // A bad hinge on member 512 must not be mistaken for a cold slot zero.
    f.poses[1][7] = 0.;
    f.vertices[0].part |= 1 << 8;
    assert!(f.encode().is_err());
}

#[test]
fn t08_effect_expansion_is_bounded_even_with_a_good_checksum() {
    let mut f = frame();
    f.effects.resize(MAX_EFFECTS, f.effects[0]);
    f.effects[0].kind = Effect::FIRE;
    f.effects[1].kind = Effect::LEAK;
    f.effects[2].kind = Effect::BEAM;
    f.effects[3].kind = Effect::VAPOR;
    assert!(f.encode().is_err());
    f.effects[3] = f.effects[0];
    f.effects[4].kind = Effect::ENTRY_WAKE;
    f.effects[4].normal[0] = 1.01;
    assert!(f.encode().is_err());
    f.effects[4].normal[0] = 0.4;
    f.effects[5].kind = Effect::EJECTA;
    f.effects[8].kind = Effect::GLOW;
    let mut bytes = f.encode().unwrap();
    assert_eq!(RecordedFrame::decode(&bytes).unwrap(), f);
    f.effects.push(f.effects[0]);
    assert!(f.encode().is_err());
    bytes.truncate(bytes.len() - 4);
    bytes[3564..3568].copy_from_slice(&(MAX_EFFECTS as u32 + 1).to_le_bytes());
    bytes.splice(3624..3624, bytes[3568..3624].to_vec());
    assert!(RecordedFrame::decode(&seal(bytes)).is_err());
}

#[test]
fn t08_exhaust_has_its_own_expansion_limit_and_known_family() {
    let mut f = frame();
    let jet = Effect {
        kind: Effect::EXHAUST,
        normal: [1., 0., 0.],
        seed: 9,
        ..f.effects[0]
    };
    f.effects.resize(MAX_EFFECTS, f.effects[0]);
    f.effects.resize(MAX_EFFECTS + MAX_EXHAUST, jet);
    f.effects[MAX_EFFECTS].kind = Effect::WASH;
    assert_eq!(RecordedFrame::decode(&f.encode().unwrap()).unwrap(), f);
    f.effects.push(jet);
    assert!(f.encode().is_err());
    f.effects.pop();
    for family in 0..16 {
        f.effects.last_mut().unwrap().seed = 0xfeed_0000 | family;
        if family <= 10 {
            assert_eq!(RecordedFrame::decode(&f.encode().unwrap()).unwrap(), f);
        } else {
            assert!(f.encode().is_err());
        }
    }
    for bad in [
        Effect {
            normal: [1.1, 0., 0.],
            ..jet
        },
        Effect {
            normal: [1., -1., 0.],
            ..jet
        },
        Effect {
            normal: [1., 0., -1.1],
            ..jet
        },
    ] {
        *f.effects.last_mut().unwrap() = bad;
        assert!(f.encode().is_err());
    }
}

#[test]
fn t08_trail_prefix_is_bounded_independently_of_engines_and_shocks() {
    let mut f = frame();
    let burst = f.effects[0];
    let trail = Effect {
        kind: Effect::TRAIL,
        normal: [0.; 3],
        ..burst
    };
    f.effects = vec![trail; MAX_TRAILS];
    f.effects.resize(MAX_TRAILS + MAX_EFFECTS, burst);
    f.effects.push(Effect {
        kind: Effect::PLASMA,
        ..burst
    });
    assert_eq!(RecordedFrame::decode(&f.encode().unwrap()).unwrap(), f);
    f.effects.insert(0, trail);
    assert!(f.encode().is_err());
    f.effects.remove(0);
    f.effects.swap(0, MAX_TRAILS);
    assert!(f.encode().is_err());
    f.effects.swap(0, MAX_TRAILS);
    f.effects[0].normal[0] = 1.01;
    assert!(f.encode().is_err());
}

#[test]
fn t08_surface_samples_round_trip_with_independent_expansion_limit() {
    let mut f = frame();
    let burst = f.effects[0];
    let sample = Effect {
        kind: Effect::PLASMA,
        seed: u32::MAX,
        ..burst
    };
    f.effects.resize(MAX_EFFECTS, burst);
    f.effects.resize(MAX_EFFECTS + MAX_SURFACE_SAMPLES, sample);
    f.effects[MAX_EFFECTS].kind = Effect::VAPOR;
    f.effects[MAX_EFFECTS].direction = [0.; 3];
    assert!(f.encode().is_err());
    f.effects[MAX_EFFECTS].direction = [0., -1., 2.];
    let mut bytes = f.encode().unwrap();
    assert_eq!(RecordedFrame::decode(&bytes).unwrap(), f);
    f.effects.push(sample);
    assert!(f.encode().is_err());
    bytes.truncate(bytes.len() - 4);
    bytes[3564..3568]
        .copy_from_slice(&((MAX_EFFECTS + MAX_SURFACE_SAMPLES + 1) as u32).to_le_bytes());
    let last_sample = 3568 + (MAX_EFFECTS + MAX_SURFACE_SAMPLES - 1) * 56;
    bytes.splice(
        last_sample..last_sample,
        bytes[last_sample..last_sample + 56].to_vec(),
    );
    assert!(RecordedFrame::decode(&seal(bytes)).is_err());
}

#[test]
fn t08_surface_samples_form_a_suffix_and_obey_effect_field_limits() {
    let mut f = frame();
    let burst = f.effects[0];
    let sample = Effect {
        kind: Effect::PLASMA,
        seed: 256,
        ..burst
    };
    f.effects = vec![sample];
    assert_eq!(RecordedFrame::decode(&f.encode().unwrap()).unwrap(), f);
    f.effects.push(burst);
    assert!(f.encode().is_err());
    f.effects.swap(0, 1);
    let mut bytes = f.encode().unwrap();
    bytes.truncate(bytes.len() - 4);
    bytes[3616..3620].copy_from_slice(&Effect::PLASMA.to_le_bytes());
    bytes[3672..3676].copy_from_slice(&Effect::SPARKS.to_le_bytes());
    assert!(RecordedFrame::decode(&seal(bytes)).is_err());
    for invalid in [
        Effect {
            scale: 0.,
            ..sample
        },
        Effect { age: -1., ..sample },
        Effect { air: 1.1, ..sample },
        Effect {
            direction: [f32::NAN; 3],
            ..sample
        },
    ] {
        f.effects[1] = invalid;
        assert!(f.encode().is_err());
    }
}

#[test]
fn t08_texture_layers_are_self_contained_and_checked() {
    let mut f = frame();
    f.vertices[1].part = (1 << 24) | (1 << 8);
    assert!(f.encode().is_err());
    f.albedo.resize(ALBEDO_BYTES, 0x53);
    assert_eq!(RecordedFrame::decode(&f.encode().unwrap()).unwrap(), f);
    f.vertices[1].part = (1 << 24) | (2 << 8);
    assert!(f.encode().is_err());
    f.vertices[1].part = 0;
    f.albedo.pop();
    assert!(f.encode().is_err());
}

#[test]
fn t08_thumbnails_preserve_page_sharing_and_shape_order() {
    let mut f = frame();
    let tile = Thumbnail {
        x: 21.,
        y: 34.,
        size: 42.,
        before: 0,
        page: 0,
    };
    f.thumbnails = vec![tile, Thumbnail { before: 3, ..tile }];
    assert!(f.encode().is_err());
    f.thumbnail_pixels.resize(THUMBNAIL_BYTES, 0);
    f.thumbnail_pixels[..4].copy_from_slice(&[15, 64, 32, 128]);
    let mut bytes = f.encode().unwrap();
    assert_eq!(RecordedFrame::decode(&bytes).unwrap(), f);
    bytes.truncate(bytes.len() - 4);
    // Two 20-byte draws from offset 3632. Change one field and recompute the CRC.
    for (offset, word) in [
        (3632, f32::NAN.to_bits()),
        (3640, 0),
        (3644, 1), // splits a triangle
        (3648, 1), // missing page
        (3664, 6), // beyond the final vertex
    ] {
        let mut bad = bytes.clone();
        bad[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
        assert!(
            RecordedFrame::decode(&seal(bad)).is_err(),
            "offset {offset}"
        );
    }
    f.thumbnails.reverse();
    assert!(f.encode().is_err());
    f.thumbnails = vec![tile; MAX_THUMBNAILS];
    f.encode().unwrap();
    f.thumbnails.push(tile);
    assert!(f.encode().is_err());
    f.thumbnails.pop();
    f.thumbnail_pixels.pop();
    assert!(f.encode().is_err());
}

#[test]
fn t08_bad_ranges_never_reach_a_draw_even_with_a_good_checksum() {
    let mut body = frame().encode().unwrap();
    assert!(RecordedFrame::decode(&body[..body.len() - 1]).is_err());
    body.truncate(body.len() - 4);
    for (offset, word) in [
        (0, u32::from_le_bytes(*b"KFR\0")),
        (0, u32::from_le_bytes(*b"KFR\x17")),
        (0, u32::from_le_bytes(*b"KFR\x18")),
        (4, u32::MAX),
        (12, f32::NAN.to_bits()),
        (28, 12),
        (32, 1),
        (36, 0),
        (404, u32::MAX),
        (444, u32::MAX),
        (568, u32::MAX),
        (600, (1 << 22) | (1 << 8)), // bearing before the first vertex
        (736, 4),
        (764, 5),
        (768, 4),
        (820, 3),
        (824, 1),
        (860, 193_f32.to_bits()),
        (892, 2_f32.to_bits()),
        (896, 82),
        (900, f32::INFINITY.to_bits()),
        (3564, 2),
        (3580, (-0.1_f32).to_bits()),
        (3596, 0),
        (3612, 1.1_f32.to_bits()),
        (3616, Effect::GLOW + 1),
    ] {
        let mut bad = body.clone();
        bad[offset..offset + 4].copy_from_slice(&word.to_le_bytes());
        assert!(
            RecordedFrame::decode(&seal(bad)).is_err(),
            "offset {offset}"
        );
    }
    // Valid-sized geometric edit with the original CRC.
    let mut bad = seal(body.clone());
    bad[416] ^= 1;
    assert!(RecordedFrame::decode(&bad).is_err());
    for n in [
        0, 4, 401, 402, 403, 404, 405, 420, 570, 599, 762, 834, 1332, 3492, 3563,
    ] {
        assert!(RecordedFrame::decode(&seal(body[..n].to_vec())).is_err());
    }
    body.push(0);
    assert!(RecordedFrame::decode(&seal(body)).is_err());
}

#[test]
fn pilot_portrait_round_trips_and_rejects_invalid_draws() {
    let mut f = frame();
    f.portraits.push(Portrait {
        bounds: [32., 44., 90., 79.],
        before: 3,
    });
    let draw = Draw {
        flex_start: 0,
        ..f.draws[0]
    };
    assert!(f.encode().is_err());
    f.portrait_draws.push(draw);
    assert_eq!(RecordedFrame::decode(&f.encode().unwrap()).unwrap(), f);
    f.portraits[0].before = 1;
    assert!(f.encode().is_err());
    f.portraits[0].before = 0;
    f.portraits[0].bounds[2] = 1440.;
    assert!(f.encode().is_err());
    f.portraits[0].bounds[2] = 90.;
    f.portrait_draws[0].count = 6;
    assert!(f.encode().is_err());
    f.portrait_draws[0] = draw;
    f.portraits.push(f.portraits[0]);
    assert!(f.encode().is_err());
}

#[test]
fn t08_encoder_checks_hidden_pivot_and_draw_ranges() {
    let mut f = frame();
    f.vertices.pop();
    f.indices[5] = 0;
    f.vertices[0].part = (1 << 27) | (3 << 25);
    assert!(f.encode().is_err());
    f.vertices[0].part = 0;
    f.header.active_flex = 0;
    f.poses.clear();
    f.draws[0].flex_start = 0;
    f.encode().unwrap();
    f.terrain.pop();
    assert!(f.encode().is_err());
    f.terrain.clear();
    f.draws[0].count = u32::MAX;
    assert!(f.encode().is_err());
    f.draws.clear();
    f.shapes.pop();
    assert!(f.encode().is_err());
}

#[test]
fn t08_static_pixel_byte_batches_are_exact_and_bounded() {
    for count in [0, 1, 255, 256, 65536, ALBEDO_BYTES] {
        let data: Vec<_> = (0..count).map(|i| i.wrapping_mul(31) as u8).collect();
        let mut encoded = (count as u32).to_le_bytes().to_vec();
        u8::write_batch(&data, &mut encoded);
        assert_eq!(&encoded[4..], &data);
        encoded.extend_from_slice(b"next batch");
        let mut remaining = encoded.as_slice();
        assert_eq!(batch::<u8>(&mut remaining).unwrap(), data);
        assert_eq!(remaining, b"next batch");

        let mut short_header = &encoded[..3];
        assert_eq!(
            batch::<u8>(&mut short_header).unwrap_err().to_string(),
            "missing frame batch"
        );
        if count > 0 {
            let mut short_data = &encoded[..count + 3];
            assert_eq!(
                batch::<u8>(&mut short_data).unwrap_err().to_string(),
                "truncated frame batch"
            );
        }
    }
    let header = u32::MAX.to_le_bytes();
    let mut oversized = header.as_slice();
    assert_eq!(
        batch::<u8>(&mut oversized).unwrap_err().to_string(),
        "truncated frame batch"
    );
}

#[test]
fn fixed_record_batches_match_scalar_reads_and_leave_the_next_batch() {
    fn exact<T: Field>() {
        for count in [0, 1, 2, 7, 31, 128] {
            // Arbitrary bits include signed zero and non-finite float
            // payloads. Both paths decode bits before frame validation.
            let bytes: Vec<_> = (0..count * size_of::<T>() + 13)
                .map(|i| (i.wrapping_mul(103) ^ (i >> 2) ^ 151) as u8)
                .collect();
            let mut src = &bytes[..];
            let mut old = &bytes[..];
            let mut result = Vec::with_capacity(count);
            let mut scalar = Vec::new();
            T::read_batch(&mut src, &mut result, count);
            for _ in 0..count {
                T::read(&mut old).write(&mut scalar);
            }
            let mut actual = Vec::new();
            for v in result {
                v.write(&mut actual);
            }
            assert_eq!(actual, scalar);
            assert_eq!(actual, bytes[..count * size_of::<T>()]);
            assert_eq!(src, old);
            assert_eq!(src, &bytes[count * size_of::<T>()..]);
        }
    }
    exact::<Shape>();
    exact::<Glyph>();
    exact::<HullVertex>();
    exact::<GroundVertex>();
    exact::<Tree>();
    exact::<Thumbnail>();
    exact::<Draw>();
}

#[test]
fn pose_header_rejects_excessive_optical_ablation() {
    let mut f = frame();
    f.poses[0][4..7].copy_from_slice(&[0.6, 0.8, 0.]);
    assert!(f.encode().is_ok());
    f.poses[0][6] = 0.1;
    assert!(f.encode().is_err());
}
