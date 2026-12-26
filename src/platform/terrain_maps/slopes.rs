//! Display-only east and south slopes from each level of the height grid.
//! A native cache miss writes directly into a single upload allocation.
use astral_explorers::{
    flight::Body,
    terrain::{ElevationPyramid, SurveyTile, TITAN_SHORES, elevation_pyramid, lunar_surveys},
};
use std::{f32::consts::TAU, mem::MaybeUninit};

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Layout {
    width: u32,
    channels: u32,
}

type Pair = MaybeUninit<[u8; 2]>;
const FLAT: Pair = MaybeUninit::new([128; 2]);
const LUNAR_WIDTH: usize = 2048;
// Earth packs half-resolution chroma beside its global slopes. The two
// images share registration and mip offsets. No extra texture is bound.
const CHROMA: (u32, &[u8]) =
    super::unpack(include_bytes!("../../../content/terrain/earth.chroma"), 2);
pub(super) const EARTH_WIDTH: usize = CHROMA.0 as usize;
const EARTH_COLOR: &[[u8; 2]] = CHROMA.1.as_chunks().0;
const _: () = assert!(EARTH_WIDTH <= LUNAR_WIDTH);

// A linear byte would lose most of the Martian and terrestrial slopes
// when scaled to the walls of Phobos. Keep zero exact in UNORM storage.
fn encode(value: f32) -> u8 {
    (128.5 + value * 127. / (0.25 + value.abs())) as u8
}

// Split out the wrap and inline both call sites. The vectorizer needs
// to see the relationship between the destination and three input rows.
#[inline(always)]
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

// The square windows are side by side in BA. They do not wrap, and
// their two coarsest unused levels must not pick up the other survey.
fn survey_row(tile: &SurveyTile, y: usize, out: &mut [Pair]) {
    let n = out.len();
    if n < 16 || y == 0 || y == n - 1 {
        out.fill(FLAT);
        return;
    }
    let base = 4 * (tile.width * tile.width - n * n) / 3 + y * n;
    let step = tile.step * (tile.width / n) as f64;
    let north = tile.north + (0.5 * n as f64 - y as f64 - 0.5) * step / Body::Moon.radius();
    let scale = (tile.scale / (2. * step)) as f32;
    row(
        out,
        &tile.heights[base - n..base + 2 * n],
        scale / north.cos() as f32,
        scale,
        None,
    );
    out[0] = FLAT;
    out[n - 1] = FLAT;
}

fn generate(grid: &ElevationPyramid, body: Body, out: &mut [Pair]) {
    let radius = body.radius() as f32;
    let mut width = grid.width;
    let mut offset = 0;
    let lunar = body == Body::Moon;
    let titan = body == Body::Titan;
    let earth = body == Body::Earth;
    let pairs = if lunar || titan || earth { 2 } else { 1 };
    let mut global = [Pair::uninit(); LUNAR_WIDTH];
    let mut local = [Pair::uninit(); LUNAR_WIDTH];
    while width >= 8 {
        let rows = width / 2;
        let end = offset + width * rows;
        let height = &grid.heights[offset..end];
        let dst = &mut out[pairs * offset..pairs * end];
        let step = TAU / width as f32;
        let scale = grid.scale as f32 / (2. * step * radius);
        for (y, line) in dst.chunks_exact_mut(width * pairs).enumerate() {
            let base = y * width;
            let center = offset + base;
            let slopes = if pairs == 2 {
                &mut global[..width]
            } else {
                &mut *line
            };
            if y == 0 || y == rows - 1 {
                // At each pole the CPU interpolator reflects the adjacent row.
                // This applies only to RG. BA has its own coordinates.
                slopes.fill(FLAT);
            } else {
                let east = scale / (step * (y as f32 + 0.5)).sin();
                row(
                    slopes,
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
            if lunar {
                for (tile, half) in lunar_surveys()
                    .into_iter()
                    .zip(local[..width].chunks_exact_mut(rows))
                {
                    survey_row(tile, y, half);
                }
            }
            if pairs == 2 {
                for (i, pixel) in line.chunks_exact_mut(2).enumerate() {
                    pixel[0] = global[i];
                    pixel[1] = if titan {
                        Pair::new(TITAN_SHORES.texels[center + i])
                    } else if earth {
                        Pair::new(EARTH_COLOR[center + i])
                    } else {
                        local[i]
                    };
                }
            }
        }
        width /= 2;
        offset = end;
    }
}

/// Query with a null pointer, then supply the exact buffer size. A zero
/// width means an absent grid or invalid buffer.
///
/// # Safety
/// A non-null pointer must be writable for `bytes` bytes, with exclusive
/// access for the duration of this call. The bytes can be uninitialized.
pub(super) unsafe extern "C" fn write(body: u32, pixels: *mut u8, bytes: usize) -> Layout {
    let Some(&body) = Body::ALL.get(body as usize) else {
        return Layout::default();
    };
    let Some(grid) = elevation_pyramid(body) else {
        return Layout::default();
    };
    let channels = if body == Body::Moon {
        if grid.width != LUNAR_WIDTH || lunar_surveys().iter().any(|t| t.width * 2 != grid.width) {
            return Layout::default();
        }
        4
    } else if body == Body::Earth {
        if grid.width != EARTH_WIDTH || grid.heights.len() != EARTH_COLOR.len() {
            return Layout::default();
        }
        4
    } else if body == Body::Titan {
        if grid.width != 2 * TITAN_SHORES.side || grid.heights.len() != TITAN_SHORES.texels.len() {
            return Layout::default();
        }
        4
    } else {
        2
    };
    if !pixels.is_null() {
        if bytes != grid.heights.len() * channels {
            return Layout::default();
        }
        // SAFETY: pairs of bytes have alignment one. The host provided
        // one or two writable pairs per sample, including every level.
        let out = unsafe { std::slice::from_raw_parts_mut(pixels.cast(), bytes / 2) };
        generate(grid, body, out);
    }
    Layout {
        width: grid.width as u32,
        channels: channels as u32,
    }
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
    fn titan_shader_uses_the_baked_polar_windows() {
        let shader = include_str!("../../../native/terrain.metal");
        for (name, [x, y, step]) in ["titanNorth", "titanSouth"]
            .into_iter()
            .zip(TITAN_SHORES.windows)
        {
            assert!(shader.contains(&format!("{name}=float3({x}.f,{y}.f,{step}.f)")));
        }
        assert_eq!(TITAN_SHORES.side, 512);
        assert_eq!(TITAN_SHORES.quantum, 256.);
    }

    #[test]
    fn lunar_projection_matches_registration_and_preserves_subpixel_alignment() {
        let [region, descent] = lunar_surveys();
        assert_eq!(region.north, 0.);
        // The shader consumes the same two constants on Metal and Vulkan.
        let shader = include_str!("../../../native/terrain.metal");
        let (sin, cos) = region.east.sin_cos();
        for (name, x, y, tile) in [
            ("lunarRegion", cos, -sin, region),
            (
                "lunarDescent",
                descent.east - region.east,
                -descent.north,
                descent,
            ),
        ] {
            let args = format!("{x:.10}f,{y:.10}f,{:.10}f", tile.step);
            assert!(shader.contains(&format!("{name}=float3({args})")));
            let size = tile.step * tile.width as f64 / Body::Moon.radius();
            for i in -8..=8 {
                for j in -8..=8 {
                    let east = tile.east + f64::from(i) * size / 20.;
                    let south = -tile.north + f64::from(j) * size / 20.;
                    let dx = (east.sin() * south.cos()) as f32 * cos as f32
                        - (east.cos() * south.cos()) as f32 * sin as f32;
                    let dy = south.sin() as f32;
                    let u = dx + dx * (dx * dx / 6. + 0.5 * dy * dy);
                    let v = dy + dy * dy * dy / 6.;
                    let error = (f64::from(u) - (east - region.east)).hypot(f64::from(v) - south);
                    assert!(error * Body::Moon.radius() < 0.01 * tile.step);
                }
            }
        }
    }

    #[test]
    fn lunar_windows_keep_separate_edges_and_physical_slopes_at_every_level() {
        let mut pixels = vec![0; 8 * (LUNAR_WIDTH * LUNAR_WIDTH - 16) / 3];
        // SAFETY: the vector owns the complete four-channel upload.
        let layout = unsafe { write(Body::Moon as u32, pixels.as_mut_ptr(), pixels.len()) };
        assert_eq!(layout.channels, 4);
        for (side, tile) in lunar_surveys().into_iter().enumerate() {
            let mut w = tile.width;
            let mut start = 0;
            while w >= 4 {
                let at = |x, y| {
                    let i: usize = 4 * (2 * (start + y * w) + side * w + x);
                    [pixels[i + 2], pixels[i + 3]]
                };
                for i in 0..w {
                    for edge in [0, w - 1] {
                        assert_eq!(at(i, edge), [128; 2]);
                        assert_eq!(at(edge, i), [128; 2]);
                    }
                }
                let step = tile.step * (tile.width / w) as f64;
                for y in [1, w / 3, w / 2, w - 2] {
                    for x in [1, w / 4, w / 2, w - 2] {
                        if w < 16 {
                            assert_eq!(at(x, y), [128; 2]);
                            continue;
                        }
                        let h = |x, y| {
                            let i: usize = start + y * w + x;
                            f64::from(i16::from_le_bytes(tile.heights[i])) * tile.scale
                        };
                        let lat = tile.north
                            + (0.5 * w as f64 - y as f64 - 0.5) * step / Body::Moon.radius();
                        let slopes = [
                            (h(x + 1, y) - h(x - 1, y)) / (2. * step * lat.cos()),
                            (h(x, y + 1) - h(x, y - 1)) / (2. * step),
                        ];
                        for (byte, slope) in at(x, y).into_iter().zip(slopes) {
                            assert!(
                                (decode(byte) - slope).abs()
                                    < 0.0012 * (1. + 4. * slope.abs()).powi(2)
                            );
                        }
                    }
                }
                start += w * w;
                w /= 2;
            }
            assert_eq!(8 * start, pixels.len());
        }
    }

    #[test]
    fn surface_slopes_match_signed_finite_differences_across_the_seam_and_mips() {
        for body in Body::ALL {
            let slot = body as u32;
            // SAFETY: the null query performs no writes.
            let layout = unsafe { write(slot, std::ptr::null_mut(), 0) };
            let width = layout.width as usize;
            let step = layout.channels as usize;
            let Some(grid) = elevation_pyramid(body) else {
                assert_eq!(width, 0);
                continue;
            };
            assert_eq!(width, grid.width);
            assert_eq!(
                step,
                if matches!(body, Body::Moon | Body::Titan | Body::Earth) {
                    4
                } else {
                    2
                }
            );
            let mut pixels = vec![0; 2 * step * (width * width - 16) / 3];
            // SAFETY: the vector owns its entire writable capacity. A short
            // buffer must be rejected before the first sample is generated.
            unsafe {
                assert_eq!(
                    write(slot, pixels.as_mut_ptr(), pixels.len() - 1),
                    Layout::default()
                );
                assert_eq!(write(slot, pixels.as_mut_ptr(), pixels.len()), layout);
            }
            if matches!(body, Body::Earth | Body::Titan) {
                let extra = if body == Body::Earth {
                    EARTH_COLOR
                } else {
                    TITAN_SHORES.texels
                };
                assert_eq!(pixels.len(), 4 * extra.len());
                for (texel, code) in pixels.chunks_exact(4).zip(extra) {
                    assert!(texel[0] > 0 && texel[1] > 0);
                    assert_eq!(&texel[2..], code);
                }
            } else {
                assert!(pixels.iter().all(|&byte| byte > 0));
            }
            let mut w = width;
            let mut base = 0;
            while w >= 8 {
                let cell = std::f64::consts::TAU / w as f64;
                for y in [0, 1, w / 4, w / 2 - 2, w / 2 - 1] {
                    for x in [0, 1, w / 3, w - 1] {
                        let i = base + y * w + x;
                        let pair = [pixels[step * i], pixels[step * i + 1]];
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
            assert_eq!(step * base, pixels.len());
        }
    }
}
