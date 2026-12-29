//! Choose one sRGB skin tone per pilot. Neither animation nor the physics
//! clock consumes random numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Skin([u8; 3]);

// The first entry is the sRGB encoding of body::LILAC. The seven common
// choices divide the remaining 99% evenly.
const COMMON: [[u8; 3]; 7] = [
    [201, 135, 230], // lilac
    [222, 92, 100],  // red
    [236, 201, 85],  // yellow
    [102, 192, 133], // green
    [94, 163, 227],  // blue
    [147, 108, 210], // purple
    [235, 147, 78],  // orange
];
const RARE: Skin = Skin([0xba, 0xda, 0x55]);

impl Default for Skin {
    fn default() -> Self {
        Self(COMMON[0])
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
        Self(std::array::from_fn(|c| {
            (f64::from(COMMON[index][c]) + 255. * noise[c]).round() as u8
        }))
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
            let delta = f32::from(self.0[c]) - f32::from(COMMON[0][c]);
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
            let offset = perturbation(&mut state);
            for c in 0..3 {
                let x = offset[c];
                sum[c] += x;
                squares[c] += x * x;
                products[c] += x * offset[(c + 1) % 3];
                assert_eq!(
                    skin.0[c],
                    (f64::from(COMMON[index][c]) + 255. * x).round() as u8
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
    fn exact_rare_base_preserves_eyes_pearls_and_antenna_tips() {
        assert_eq!(RARE.paint(0xc987e6ff), 0xbada55ff);
        for color in [0x321842ff, 0xfff6eaff, 0xffd150ff, 0xffb892ff] {
            assert_eq!(RARE.paint(color), color);
        }
    }
}
