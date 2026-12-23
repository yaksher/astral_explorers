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
        };
        4
    ];
    vertices[0].part = 1 << 22;
    let mut poses = vec![[0.; 8]; 2];
    poses[0][7] = 129.25; // One member, deployed gear and some heat.
    poses[1][1] = 1.;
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
    assert_eq!(bytes.len(), 3608);
    assert_eq!(&bytes[..4], b"KFR\x05");
    assert_eq!(&bytes[4..8], &2880_u32.to_le_bytes());
    assert_eq!(&bytes[20..28], &[16, 50, 84, 118, 152, 186, 220, 254]);
    assert_eq!(&bytes[404..408], &[3, 0, 0, 0]);
    assert_eq!(&bytes[416..420], &[0xab, 0x56, 0x34, 0x12]);
    assert_eq!(&bytes[576..580], &[0, 0, 0, 128]);
    assert_eq!(&bytes[732..736], &[3, 0, 0, 0]);
    assert_eq!(&bytes[828..832], &129.25_f32.to_le_bytes());
    assert_eq!(&bytes[896..900], &[1, 128, 137, 255]);
    assert_eq!(&bytes[3528..3532], &[33, 0, 0, 0]);
    assert_eq!(&bytes[3532..3536], &[1, 0, 0, 0]);
    assert_eq!(&bytes[3548..3552], &0.18f32.to_le_bytes());
    assert_eq!(&bytes[3584..3588], &[2, 0, 0, 0]);
    assert_eq!(&bytes[3588..3592], &[0xa3, 0x5c, 0x98, 0x75]);
    let decoded = RecordedFrame::decode(&bytes).unwrap();
    assert_eq!(decoded, original);
    assert_eq!(decoded.encode().unwrap(), bytes);
}

#[test]
fn t08_effect_expansion_is_bounded_even_with_a_good_checksum() {
    let mut f = frame();
    f.effects.resize(MAX_EFFECTS, f.effects[0]);
    f.effects[0].kind = Effect::FIRE;
    f.effects[1].kind = Effect::LEAK;
    f.effects[2].kind = Effect::BEAM;
    let mut bytes = f.encode().unwrap();
    assert_eq!(RecordedFrame::decode(&bytes).unwrap(), f);
    f.effects.push(f.effects[0]);
    assert!(f.encode().is_err());
    bytes.truncate(bytes.len() - 4);
    bytes[3532..3536].copy_from_slice(&(MAX_EFFECTS as u32 + 1).to_le_bytes());
    bytes.splice(3592..3592, bytes[3536..3592].to_vec());
    assert!(RecordedFrame::decode(&seal(bytes)).is_err());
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
    // Two 20-byte draws from offset 3600. Change one field and recompute the CRC.
    for (offset, word) in [
        (3600, f32::NAN.to_bits()),
        (3608, 0),
        (3612, 1), // splits a triangle
        (3616, 1), // missing page
        (3632, 6), // beyond the final vertex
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
        (4, u32::MAX),
        (12, f32::NAN.to_bits()),
        (28, 12),
        (32, 1),
        (36, 0),
        (404, u32::MAX),
        (444, u32::MAX),
        (568, u32::MAX),
        (600, (1 << 22) | (1 << 8)), // bearing before the first vertex
        (704, 4),
        (732, 5),
        (736, 4),
        (788, 3),
        (792, 1),
        (828, 193_f32.to_bits()),
        (864, 82),
        (868, f32::INFINITY.to_bits()),
        (3532, 2),
        (3548, (-0.1_f32).to_bits()),
        (3564, 0),
        (3580, 1.1_f32.to_bits()),
        (3584, Effect::BEAM + 1),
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
        0, 4, 401, 402, 403, 404, 405, 420, 570, 599, 730, 802, 1300, 3460, 3531,
    ] {
        assert!(RecordedFrame::decode(&seal(body[..n].to_vec())).is_err());
    }
    body.push(0);
    assert!(RecordedFrame::decode(&seal(body)).is_err());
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
