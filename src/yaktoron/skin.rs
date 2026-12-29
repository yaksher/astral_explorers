//! One coordinated sRGB palette per pilot, independent of the physics clock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Skin {
    base: [u8; 3],
    blush: [u8; 3],
    fingertips: [u8; 3],
}

const fn palette(base: u32, blush: u32, fingertips: u32) -> Skin {
    const fn rgb(hex: u32) -> [u8; 3] {
        let [_, r, g, b] = hex.to_be_bytes();
        [r, g, b]
    }
    Skin {
        base: rgb(base),
        blush: rgb(blush),
        fingertips: rgb(fingertips),
    }
}

// Base skin, centre of the cheek, end of each finger. The first row
// matches the authored lilac, rose blush and berry pigment.
const COMMON: [Skin; 7] = [
    palette(0xc987e6, 0xeb8cc7, 0xd673a0), // lilac
    palette(0xde5c64, 0xffab89, 0xa63655), // red
    palette(0xecc955, 0xf58b58, 0xc36a32), // yellow
    palette(0x66c085, 0xf4a686, 0x238578), // green
    palette(0x5ea3e3, 0xc69bea, 0x5062ac), // blue
    palette(0x936cd2, 0xeb87bd, 0x774292), // purple
    palette(0xeb934e, 0xe85f57, 0xb4493a), // orange
];
const RARE: Skin = palette(0xbada55, 0xf6a047, 0x639434);

// Only the sculpt knows where the cheeks and fingertips are. Bake these
// weights once and never infer them from other pink or orange materials.
#[derive(Clone, Copy)]
pub(super) enum Accent {
    Blush(f32),
    Fingertip { amount: f32, shade: f32 },
}

impl Default for Skin {
    fn default() -> Self {
        COMMON[0]
    }
}

// SplitMix64. Open-interval uniforms keep even the smallest draw safe
// for the natural logarithm in the Box–Muller transform.
fn uniform(state: &mut u64) -> f64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut n = *state;
    n = (n ^ (n >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    n = (n ^ (n >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (((n ^ (n >> 31)) >> 12) as f64 + 0.5) / (1u64 << 52) as f64
}

fn perturbation(state: &mut u64) -> [f64; 3] {
    std::array::from_fn(|_| {
        let radius = (-2. * uniform(state).ln()).sqrt();
        0.05 * radius * (std::f64::consts::TAU * uniform(state)).cos()
    })
}

impl Skin {
    pub(crate) fn for_pilot(mut seed: u64) -> Self {
        let roll = uniform(&mut seed);
        if roll < 0.01 {
            return RARE;
        }
        let index = ((roll - 0.01) * (COMMON.len() as f64 / 0.99)) as usize;
        let noise = perturbation(&mut seed);
        let mut skin = COMMON[index];
        for (value, offset) in skin.base.iter_mut().zip(noise) {
            *value = (f64::from(*value) + 255. * offset).round() as u8;
        }
        skin
    }

    pub(super) fn accent(self, original: u32, accent: Accent) -> u32 {
        let [r, g, b, alpha] = original.to_be_bytes();
        let (from, to, amount, shade) = match accent {
            Accent::Blush(w) => (self.base, self.blush, w, 1.),
            Accent::Fingertip { amount, shade } => ([r, g, b], self.fingertips, amount, shade),
        };
        let [r, g, b] = std::array::from_fn(|i| {
            let a = f32::from(from[i]);
            (a + amount * (f32::from(to[i]) * shade - a)).round() as u8
        });
        u32::from_be_bytes([r, g, b, alpha])
    }

    // Work from the original paint on every switch. The blue excess marks
    // the lilac pigment. Fade it out on the pale chin, warm accents, and
    // dark outlines. Preserve the sculpted shading and alpha.
    pub(super) fn paint(self, original: u32) -> u32 {
        let mut rgba = original.to_be_bytes();
        let [r, g, b, _] = rgba.map(f32::from);
        let weight = ((b - g) / 95.)
            .min(b / 230.)
            .min((b - r + 16.) / 32.)
            .min((b - 112.) / 20.)
            .clamp(0., 1.);
        for (c, value) in rgba[..3].iter_mut().enumerate() {
            let delta = f32::from(self.base[c]) - f32::from(COMMON[0].base[c]);
            *value = (f32::from(*value) + weight * delta).round() as u8;
        }
        u32::from_be_bytes(rgba)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_probabilities_and_independent_channel_noise() {
        let mut bins = [0; 8];
        let mut sum = [0.; 3];
        let mut squares = [0.; 3];
        let mut products = [0.; 3];
        for seed in 0..100_000 {
            let skin = Skin::for_pilot(seed);
            let mut state = seed;
            let roll = uniform(&mut state);
            if roll < 0.01 {
                bins[7] += 1;
                assert_eq!(skin, RARE);
                continue;
            }
            let index = ((roll - 0.01) / 0.99 * 7.) as usize;
            bins[index] += 1;
            assert_eq!(skin.blush, COMMON[index].blush);
            assert_eq!(skin.fingertips, COMMON[index].fingertips);
            let offset = perturbation(&mut state);
            for c in 0..3 {
                let x = offset[c];
                sum[c] += x;
                squares[c] += x * x;
                products[c] += x * offset[(c + 1) % 3];
                assert_eq!(
                    skin.base[c],
                    (f64::from(COMMON[index].base[c]) + 255. * x).round() as u8
                );
            }
        }
        assert!((880..1120).contains(&bins[7]));
        assert!(bins[..7].iter().all(|n| (13600..14700).contains(n)));
        let n = f64::from(100_000 - bins[7]);
        for c in 0..3 {
            assert!((sum[c] / n).abs() < 0.001);
            assert!(((squares[c] / n).sqrt() - 0.05).abs() < 0.001);
            assert!((products[c] / n).abs() < 0.00005);
        }
    }

    #[test]
    fn palette_accents_are_distinct_and_keep_the_original_alpha() {
        let mut cheeks = std::collections::BTreeSet::new();
        let mut tips = std::collections::BTreeSet::new();
        for skin in COMMON.into_iter().chain([RARE]) {
            let rgba = |[r, g, b]: [u8; 3]| u32::from_be_bytes([r, g, b, 91]);
            let vertex = rgba([34, 70, 98]);
            assert!(cheeks.insert(skin.blush));
            assert!(tips.insert(skin.fingertips));
            assert_eq!(skin.accent(vertex, Accent::Blush(0.)), rgba(skin.base));
            assert_eq!(skin.accent(vertex, Accent::Blush(1.)), rgba(skin.blush));
            let tip = |amount| Accent::Fingertip { amount, shade: 1. };
            assert_eq!(skin.accent(vertex, tip(0.)), vertex);
            assert_eq!(skin.accent(vertex, tip(1.)), rgba(skin.fingertips));
        }
    }

    #[test]
    fn exact_rare_base_preserves_eyes_pearls_and_antenna_tips() {
        assert_eq!(RARE.paint(0xc987e6ff), 0xbada55ff);
        for color in [0x321842ff, 0xfff6eaff, 0xffd150ff, 0xffb892ff] {
            assert_eq!(RARE.paint(color), color);
        }
    }
}
