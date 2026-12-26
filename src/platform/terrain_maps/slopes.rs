//! Display-only east and south slopes from each level of the height grid.
//! A native cache miss writes directly into a single upload allocation.
use astral_explorers::{
    flight::Body,
    terrain::{ElevationPyramid, elevation_pyramid},
};
use std::{f32::consts::TAU, mem::MaybeUninit};

// A linear byte would lose most of the Martian and terrestrial slopes
// when scaled to the walls of Phobos. Keep zero exact in UNORM storage.
fn encode(value: f32) -> u8 {
    (128.5 + value * 127. / (0.25 + value.abs())) as u8
}

// Split out the wrap so the compiler can vectorize the centered stencil.
fn row(
    dst: &mut [MaybeUninit<[u8; 2]>],
    grid: &[[u8; 2]],
    east: f32,
    scale: f32,
    coverage: Option<&[u8]>,
) {
    let w = dst.len();
    let north = &grid[..w];
    let mid = &grid[w..2 * w];
    let south = &grid[2 * w..3 * w];
    let h = |v| i16::from_le_bytes(v) as f32;
    let pixel = |x: usize, left: usize, right: usize, factor: f32| {
        let dx = (h(mid[right]) - h(mid[left])) * east;
        let dy = (h(south[x]) - h(north[x])) * scale;
        MaybeUninit::new([encode(dx * factor), encode(dy * factor)])
    };
    if let Some(mask) = coverage {
        let n = &mask[..w];
        let c = &mask[w..2 * w];
        let s = &mask[2 * w..3 * w];
        let masked = |x: usize, l: usize, r: usize| {
            // Avoid interpreting the edge of a survey as a cliff.
            let support = c[x].min(c[l]).min(c[r]).min(n[x]).min(s[x]);
            pixel(x, l, r, support as f32 / 255.)
        };
        dst[0] = masked(0, w - 1, 1);
        dst[w - 1] = masked(w - 1, w - 2, 0);
        for (x, out) in dst.iter_mut().enumerate().take(w - 1).skip(1) {
            *out = masked(x, x - 1, x + 1);
        }
    } else {
        dst[0] = pixel(0, w - 1, 1, 1.);
        dst[w - 1] = pixel(w - 1, w - 2, 0, 1.);
        for (x, out) in dst.iter_mut().enumerate().take(w - 1).skip(1) {
            *out = pixel(x, x - 1, x + 1, 1.);
        }
    }
}

fn generate(grid: &ElevationPyramid, radius: f32, out: &mut [MaybeUninit<[u8; 2]>]) {
    let mut width = grid.width;
    let mut offset = 0;
    while width >= 8 {
        let rows = width / 2;
        let end = offset + width * rows;
        let height = &grid.heights[offset..end];
        let dst = &mut out[offset..end];
        let step = TAU / width as f32;
        let scale = grid.scale as f32 / (2. * step * radius);
        // At each pole the CPU interpolator reflects the adjacent row.
        dst[..width].fill(MaybeUninit::new([128; 2]));
        dst[(rows - 1) * width..].fill(MaybeUninit::new([128; 2]));
        for y in 1..rows - 1 {
            let east = scale / (step * (y as f32 + 0.5)).sin();
            let base = y * width;

            let center = offset + base;
            row(
                &mut dst[base..base + width],
                &height[base - width..base + 2 * width],
                east,
                scale,
                if grid.coverage.is_empty() {
                    None
                } else {
                    Some(&grid.coverage[center - width..center + 2 * width])
                },
            );
        }
        width /= 2;
        offset = end;
    }
}

/// Query with a null pointer, then supply the exact RG8 buffer size.
/// Returns the finest width, or zero for an absent grid or invalid buffer.
///
/// # Safety
/// A non-null pointer must be writable for `bytes` bytes, with exclusive
/// access for the duration of this call. The bytes can be uninitialized.
pub(super) unsafe extern "C" fn write(body: u32, pixels: *mut u8, bytes: usize) -> u32 {
    let Some(&body) = Body::ALL.get(body as usize) else {
        return 0;
    };
    let Some(grid) = elevation_pyramid(body) else {
        return 0;
    };
    if !pixels.is_null() {
        if bytes != grid.heights.len() * 2 {
            return 0;
        }
        // SAFETY: pairs of bytes have alignment one. The host provided
        // exactly one writable pair per sample, including every level.
        let out = unsafe { std::slice::from_raw_parts_mut(pixels.cast(), grid.heights.len()) };
        generate(grid, body.radius() as f32, out);
    }
    grid.width as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(byte: u8) -> f64 {
        let signed = f64::from(byte) - 128.;
        0.25 * signed / (127. - signed.abs()).max(1.)
    }

    #[test]
    fn signed_slopes_spend_precision_near_the_origin() {
        assert_eq!(encode(0.), 128);
        for i in -2000..=2000 {
            let slope = f64::from(i) / 1000.;
            let decoded = decode(encode(slope as f32));
            assert!((decoded - slope).abs() < 0.0011 * (1. + 4. * slope.abs()).powi(2));
        }
    }

    #[test]
    fn surface_slopes_match_signed_finite_differences_across_the_seam_and_mips() {
        for body in Body::ALL {
            let slot = body as u32;
            // SAFETY: the null query performs no writes.
            let width = unsafe { write(slot, std::ptr::null_mut(), 0) } as usize;
            let Some(grid) = elevation_pyramid(body) else {
                assert_eq!(width, 0);
                continue;
            };
            assert_eq!(width, grid.width);
            let mut pixels = vec![0; 4 * (width * width - 16) / 3];
            // SAFETY: the vector owns its entire writable capacity. A short
            // buffer must be rejected before the first sample is generated.
            unsafe {
                assert_eq!(write(slot, pixels.as_mut_ptr(), pixels.len() - 1), 0);
                assert_eq!(
                    write(slot, pixels.as_mut_ptr(), pixels.len()),
                    grid.width as u32
                );
            }
            assert!(pixels.iter().all(|&byte| byte > 0));
            let mut w = width;
            let mut base = 0;
            while w >= 8 {
                let cell = std::f64::consts::TAU / w as f64;
                for y in [0, 1, w / 4, w / 2 - 2, w / 2 - 1] {
                    for x in [0, 1, w / 3, w - 1] {
                        let i = base + y * w + x;
                        let pair = [pixels[2 * i], pixels[2 * i + 1]];
                        if y == 0 || y == w / 2 - 1 {
                            assert_eq!(pair, [128; 2]);
                            continue;
                        }
                        let row = base + y * w;
                        let left = row + (x + w - 1) % w;
                        let right = row + (x + 1) % w;
                        let support = [i, left, right, i - w, i + w]
                            .into_iter()
                            .map(|j| grid.coverage.get(j).copied().unwrap_or(255))
                            .min()
                            .unwrap();
                        let height =
                            |j| f64::from(i16::from_le_bytes(grid.heights[j])) * grid.scale;
                        let span = 2. * body.radius() * cell;
                        let expected = [
                            (height(right) - height(left))
                                / (span * (cell * (y as f64 + 0.5)).sin()),
                            (height(i + w) - height(i - w)) / span,
                        ];
                        for (byte, value) in pair.into_iter().zip(expected) {
                            let slope = value * f64::from(support) / 255.;
                            let error = (decode(byte) - slope).abs();
                            assert!(
                                error < 0.0012 * (1. + 4. * slope.abs()).powi(2),
                                "{body:?} {w} ({x},{y}): {slope} vs {byte}"
                            );
                        }
                    }
                }
                base += w * w / 2;
                w /= 2;
            }
            assert_eq!(2 * base, pixels.len());
        }
    }
}
