//! Narrow optimized equality test for the actual glyph layout module.
//! The two small record mirrors match the fields consumed by the module;
//! this does not exercise the game host, native ABI, or font loader.
#[derive(Clone, Copy)]
struct Glyph {
    x: f32,
    y: f32,
    u: f32,
    v: f32,
    color: u32,
}
struct Text {
    x: f32,
    y: f32,
    size: f32,
    color: u32,
    font: u32,
    text: String,
}
fn glyph(b: u8, font: u32) -> usize {
    (font * 128) as usize
        + if (32..127).contains(&b) {
            b as usize
        } else {
            63
        }
}
#[path = "../../../src/glyph_layout.rs"]
mod glyph_layout;
fn uncached(labels: &[Text], adv: &[f32; 384], out: &mut Vec<Glyph>) {
    out.clear();
    for t in labels {
        let scale = t.size / 48.;
        let mut x = t.x;
        for b in t.text.bytes() {
            let i = glyph(b, t.font);
            if b != b' ' {
                let uv = (i % 16, i / 16);
                let make = |u: f32, v: f32| Glyph {
                    x: x + (u * 64. - 6.) * scale,
                    y: t.y + (v * 72. - 6.) * scale,
                    u: (uv.0 as f32 + u) / 16.,
                    v: (uv.1 as f32 + v) / 24.,
                    color: t.color,
                };
                let (a, b, c, d) = (make(0., 0.), make(1., 0.), make(1., 1.), make(0., 1.));
                out.extend_from_slice(&[a, b, c, a, c, d]);
            }
            x += adv[i] * scale;
        }
    }
}
fn equivalent(a: &[Glyph], b: &[Glyph]) {
    assert_eq!(a.len(), b.len());
    let bits = |g: &Glyph| {
        [
            g.x.to_bits(),
            g.y.to_bits(),
            g.u.to_bits(),
            g.v.to_bits(),
            g.color,
        ]
    };
    assert!(a.iter().zip(b).all(|(a, b)| bits(a) == bits(b)));
}
fn step(s: &mut u64) -> u64 {
    *s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
    *s >> 32
}
fn main() {
    let adv = std::array::from_fn(|i| 2. + i as f32 * 0.125);
    let words = [
        "",
        "  ",
        "abc",
        "A B",
        "change",
        "123456",
        "é ⚙️",
        "a\tb\nc",
        "same length",
        "odd  spaces",
        "  tail  ",
    ];
    let mut cache = glyph_layout::GlyphLayout::default();
    let (mut a, mut b) = (Vec::new(), Vec::new());
    let mut labels: Vec<Text> = Vec::new();
    let mut seed = 12345;
    for frame in 0..20000 {
        let k = step(&mut seed) as usize;
        match k % 11 {
            0 => {
                if !labels.is_empty() {
                    labels.remove(k % labels.len());
                }
            }
            1 => {
                if labels.len() < 128 {
                    labels.insert(
                        k % (labels.len() + 1),
                        Text {
                            x: k as f32 * 0.25,
                            y: -0.,
                            size: 12.5,
                            color: k as u32,
                            font: (k % 3) as u32,
                            text: words[k % words.len()].into(),
                        },
                    );
                }
            }
            2 => {
                if !labels.is_empty() {
                    let n = labels.len();
                    labels.swap(k % n, (k / 13) % n);
                }
            }
            3 => {
                if !labels.is_empty() {
                    let n = labels.len();
                    labels[k % n].text = words[(k / 7) % words.len()].into();
                }
            }
            4 => {
                if !labels.is_empty() {
                    let n = labels.len();
                    labels[k % n].x = if k % 2 == 0 { 0. } else { -0. };
                }
            }
            5 => {
                if !labels.is_empty() {
                    let n = labels.len();
                    labels[k % n].color ^= k as u32;
                }
            }
            6 => {
                if !labels.is_empty() {
                    let n = labels.len();
                    labels[k % n].font = (k % 3) as u32;
                }
            }
            7 => {
                if !labels.is_empty() {
                    let n = labels.len();
                    labels[k % n].size = (k % 33) as f32 * 0.5;
                }
            }
            8 => {
                if frame % 19 == 0 {
                    labels.clear();
                }
            }
            _ => {}
        }
        uncached(&labels, &adv, &mut a);
        cache.populate(&labels, &adv, &mut b);
        equivalent(&a, &b);
    }
    println!(
        "20000 exact label mutation sequences passed; production glyph_layout.rs included unchanged"
    );
}
