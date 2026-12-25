//! Pure AEM1 artwork morph. No simulation/catalogue/picking dependencies.
//! The caller supplies *visual* adjacency decisions and a fresh draw-owned
//! copy of the authored bytes. The immutable asset and indices stay unchanged.
#[cfg(not(test))]
use std::io::{Read, Write};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndNormal {
    Keep,
    Radial,
    Cap,
}

#[derive(Clone, Copy, Debug)]
pub struct Run {
    pub first: u32,
    pub count: u32,
    pub weight: f32,
    pub normal: EndNormal,
}

#[derive(Debug)]
pub struct End<'a> {
    pub radius: f32,
    pub runs: &'a [Run],
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Flush {
    pub lower: bool,
    pub upper: bool,
}

fn word(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        bytes.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

fn number(bytes: &[u8], at: usize) -> Option<f32> {
    Some(f32::from_bits(word(bytes, at)?))
}

const HEADER: usize = 16;
const VERTEX: usize = 36;
const MAX_BYTES: usize = 16 << 20;

fn layout(bytes: &[u8]) -> Option<usize> {
    if bytes.len() > MAX_BYTES || bytes.get(..4)? != b"AEM1" {
        return None;
    }
    let n = word(bytes, 4)? as usize;
    let indices = word(bytes, 8)? as usize;
    let layers = word(bytes, 12)? as usize;
    let size = HEADER
        .checked_add(n.checked_mul(VERTEX)?)?
        .checked_add(indices.checked_mul(4)?)?
        .checked_add(layers.checked_mul(4)?)?;
    if n == 0 || indices == 0 || indices % 3 != 0 || layers > 255 || size != bytes.len() {
        return None;
    }
    Some(n)
}

fn validate_end(end: &End<'_>, count: usize) -> Result<(), &'static str> {
    if !end.radius.is_finite() || end.radius <= 0.0 || end.radius > 10_000.0 {
        return Err("invalid visual radius");
    }
    let mut previous = 0;
    for run in end.runs {
        let first = run.first as usize;
        let last = first
            .checked_add(run.count as usize)
            .ok_or("run overflow")?;
        if run.count == 0
            || first < previous
            || last > count
            || !run.weight.is_finite()
            || !(0.0..=1.0).contains(&run.weight)
        {
            return Err("invalid/unsorted visual vertex run");
        }
        previous = last;
    }
    Ok(())
}

fn overlap(a: &[Run], b: &[Run]) -> bool {
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        let (x, y) = (a[i], b[j]);
        let (x_end, y_end) = (
            u64::from(x.first) + u64::from(x.count),
            u64::from(y.first) + u64::from(y.count),
        );
        if x_end <= u64::from(y.first) {
            i += 1;
        } else if y_end <= u64::from(x.first) {
            j += 1;
        } else {
            return true;
        }
    }
    false
}

fn changed_vertex(
    bytes: &[u8],
    at: usize,
    end: &End<'_>,
    run: Run,
    upper: bool,
) -> Option<([f32; 3], [f32; 3])> {
    let mut p = [
        number(bytes, at)?,
        number(bytes, at + 4)?,
        number(bytes, at + 8)?,
    ];
    let old = [
        number(bytes, at + 12)?,
        number(bytes, at + 16)?,
        number(bytes, at + 20)?,
    ];
    if !p.iter().all(|x| x.is_finite() && x.abs() <= 10_000.0)
        || !(0.99..=1.01).contains(&old.iter().map(|x| x * x).sum::<f32>())
    {
        return None;
    }
    if run.weight == 0.0 {
        return Some((p, old));
    }
    let r = p[0].hypot(p[2]);
    if !r.is_finite() || r <= 0.0 {
        return None;
    }
    let radial = [p[0] / r, 0.0, p[2] / r];
    let rr = if run.weight == 1.0 {
        end.radius
    } else {
        r + (end.radius - r) * run.weight
    };
    p[0] = radial[0] * rr;
    p[2] = radial[2] * rr;
    if !p.iter().all(|x| x.is_finite() && x.abs() <= 10_000.0) {
        return None;
    }
    let dst = match run.normal {
        EndNormal::Keep => return Some((p, old)),
        EndNormal::Radial => radial,
        EndNormal::Cap => [0.0, if upper { 1.0 } else { -1.0 }, 0.0],
    };
    let mixed = if run.weight == 1.0 {
        dst
    } else {
        std::array::from_fn(|k| old[k] * (1.0 - run.weight) + dst[k] * run.weight)
    };
    let length = mixed.iter().map(|x| x * x).sum::<f32>().sqrt();
    if !length.is_finite() || length <= 1e-6 {
        return None;
    }
    Some((p, mixed.map(|x| x / length)))
}

/// Apply sparse end metadata to *fresh, draw-owned* artwork bytes only.
/// Inactive/free ends preserve every byte. Any malformed active metadata
/// returns an error before modification. Input must be a fresh copy of the
/// authored mesh on each distinct seam state; never morph an already morphed
/// buffer. No second saved AEM, no new indices, no change to y/UV/layer data.
pub fn apply(
    bytes: &mut [u8],
    lower: End<'_>,
    upper: End<'_>,
    flush: Flush,
) -> Result<(), &'static str> {
    let n = layout(bytes).ok_or("invalid AEM1 layout")?;
    validate_end(&lower, n)?;
    validate_end(&upper, n)?;
    if overlap(lower.runs, upper.runs) {
        return Err("visual end runs overlap");
    }
    let ends = [(&lower, flush.lower, false), (&upper, flush.upper, true)];
    // Preflight all active points before touching the draw buffer. The
    // temporary bytes belong to the renderer; the author source is immutable.
    for (end, active, up) in ends {
        if active {
            for &run in end.runs {
                for i in run.first as usize..run.first as usize + run.count as usize {
                    let at = HEADER + i * VERTEX;
                    changed_vertex(bytes, at, end, run, up).ok_or("invalid visual vertex morph")?;
                }
            }
        }
    }
    for (end, active, up) in ends {
        if active {
            for &run in end.runs {
                if run.weight == 0.0 {
                    continue;
                }
                for i in run.first as usize..run.first as usize + run.count as usize {
                    let at = HEADER + i * VERTEX;
                    let (p, normal) = changed_vertex(bytes, at, end, run, up).expect("validated");
                    // Do not write y, UV, layer or any indices.
                    for (offset, value) in [
                        (0, p[0]),
                        (8, p[2]),
                        (12, normal[0]),
                        (16, normal[1]),
                        (20, normal[2]),
                    ] {
                        bytes[at + offset..at + offset + 4].copy_from_slice(&value.to_le_bytes());
                    }
                }
            }
        }
    }
    Ok(())
}

// An inert stdin/stdout adapter for the authoring Python tool. No files are
// opened by this program. The sparse JSON metadata is translated to this
// bounded little-endian request before invocation.
fn request(input: &[u8]) -> Result<Vec<u8>, &'static str> {
    if input.get(..4) != Some(b"MOR1")
        || input.len() < 24
        || input[4] & !3 != 0
        || input[5..8] != [0, 0, 0]
    {
        return Err("invalid art morph request");
    }
    let n_lo = word(input, 8).ok_or("missing run count")? as usize;
    let n_hi = word(input, 12).ok_or("missing run count")? as usize;
    let count = n_lo.checked_add(n_hi).ok_or("run count overflow")?;
    let end = 24usize
        .checked_add(count.checked_mul(16).ok_or("run size overflow")?)
        .ok_or("run size overflow")?;
    if count > 100_000 || end >= input.len() {
        return Err("invalid art run count");
    }
    let mut runs = Vec::with_capacity(count);
    for at in (24..end).step_by(16) {
        if input[at + 13..at + 16] != [0, 0, 0] {
            return Err("invalid reserved run bytes");
        }
        runs.push(Run {
            first: word(input, at).ok_or("missing vertex index")?,
            count: word(input, at + 4).ok_or("missing vertex count")?,
            weight: number(input, at + 8).ok_or("missing morph weight")?,
            normal: match input[at + 12] {
                0 => EndNormal::Keep,
                1 => EndNormal::Radial,
                2 => EndNormal::Cap,
                _ => return Err("invalid end normal target"),
            },
        });
    }
    let lower = End {
        radius: number(input, 16).ok_or("missing lower radius")?,
        runs: &runs[..n_lo],
    };
    let upper = End {
        radius: number(input, 20).ok_or("missing upper radius")?,
        runs: &runs[n_lo..],
    };
    let flush = Flush {
        lower: input[4] & 1 != 0,
        upper: input[4] & 2 != 0,
    };
    let mut bytes = input[end..].to_vec();
    apply(&mut bytes, lower, upper, flush)?;
    Ok(bytes)
}

#[cfg(not(test))]
fn main() {
    let mut bytes = Vec::new();
    let limit = (MAX_BYTES + 24 + 1_600_000) as u64;
    if std::io::stdin()
        .take(limit + 1)
        .read_to_end(&mut bytes)
        .is_err()
        || bytes.len() as u64 > limit
    {
        eprintln!("art seam input too large or unreadable");
        std::process::exit(2);
    }
    match request(&bytes) {
        Ok(out) => {
            if std::io::stdout().write_all(&out).is_err() {
                std::process::exit(2);
            }
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn mesh() -> Vec<u8> {
        let mut bytes = b"AEM1".to_vec();
        for n in [6u32, 6, 1] {
            bytes.extend_from_slice(&n.to_le_bytes());
        }
        for (r, y, normal) in [
            (0.4_f32, 0., [0.6, -0.8, 0.]),
            (0.4, 0., [0., -1., 0.]),
            (0.5, 0.2, [1., 0., 0.]),
            (0.5, 0.8, [1., 0., 0.]),
            (0.4, 1., [0.6, 0.8, 0.]),
            (0.4, 1., [0., 1., 0.]),
        ] {
            for f in [r, y, 0., normal[0], normal[1], normal[2], 0.25, 0.75] {
                bytes.extend_from_slice(&f.to_le_bytes());
            }
            bytes.extend_from_slice(&1u32.to_le_bytes());
        }
        for i in [0u32, 1, 2, 3, 4, 5, 1] {
            bytes.extend_from_slice(&i.to_le_bytes());
        }
        bytes
    }
    const LOWER: [Run; 2] = [
        Run {
            first: 0,
            count: 1,
            weight: 1.,
            normal: EndNormal::Radial,
        },
        Run {
            first: 1,
            count: 1,
            weight: 1.,
            normal: EndNormal::Cap,
        },
    ];
    const UPPER: [Run; 2] = [
        Run {
            first: 4,
            count: 1,
            weight: 1.,
            normal: EndNormal::Radial,
        },
        Run {
            first: 5,
            count: 1,
            weight: 1.,
            normal: EndNormal::Cap,
        },
    ];
    fn morph(bytes: &mut [u8], lo: bool, hi: bool) {
        apply(
            bytes,
            End {
                radius: 0.5,
                runs: &LOWER,
            },
            End {
                radius: 0.6,
                runs: &UPPER,
            },
            Flush {
                lower: lo,
                upper: hi,
            },
        )
        .unwrap();
    }
    fn f(bytes: &[u8], v: usize, field: usize) -> f32 {
        number(bytes, HEADER + v * VERTEX + field * 4).unwrap()
    }

    #[test]
    fn states_reversible_independent_and_exact_untouched() {
        let authored = mesh();
        let mut free = authored.clone();
        morph(&mut free, false, false);
        assert_eq!(free, authored);
        for (lo, hi) in [(true, false), (false, true), (true, true)] {
            let mut view = authored.clone();
            morph(&mut view, lo, hi);
            assert_eq!(&view[..HEADER], &authored[..HEADER]);
            assert_eq!(
                &view[HEADER + 6 * VERTEX..],
                &authored[HEADER + 6 * VERTEX..]
            );
            for v in 0..6 {
                let touched = (lo && v < 2) || (hi && v >= 4);
                let at = HEADER + v * VERTEX;
                assert_eq!(&view[at + 4..at + 8], &authored[at + 4..at + 8]);
                assert_eq!(&view[at + 24..at + 36], &authored[at + 24..at + 36]);
                if !touched {
                    assert_eq!(&view[at..at + VERTEX], &authored[at..at + VERTEX]);
                }
            }
            if lo {
                assert_eq!(f(&view, 0, 0), 0.5);
                assert_eq!(f(&view, 1, 0), 0.5);
                assert_eq!(f(&view, 0, 3), 1.);
                assert_eq!(f(&view, 1, 4), -1.);
            }
            if hi {
                assert_eq!(f(&view, 4, 0), 0.6);
                assert_eq!(f(&view, 5, 0), 0.6);
                assert_eq!(f(&view, 4, 3), 1.);
                assert_eq!(f(&view, 5, 4), 1.);
            }
            let mut repeat = authored.clone();
            morph(&mut repeat, lo, hi);
            assert_eq!(repeat, view);
        }
    }

    #[test]
    fn partial_weight_and_keep_normal() {
        let authored = mesh();
        let mut view = authored.clone();
        let run = [Run {
            first: 0,
            count: 1,
            weight: 0.5,
            normal: EndNormal::Keep,
        }];
        apply(
            &mut view,
            End {
                radius: 0.5,
                runs: &run,
            },
            End {
                radius: 0.5,
                runs: &[],
            },
            Flush {
                lower: true,
                upper: false,
            },
        )
        .unwrap();
        assert!((f(&view, 0, 0) - 0.45).abs() < 1e-6);
        assert_eq!(
            &view[HEADER + 12..HEADER + 24],
            &authored[HEADER + 12..HEADER + 24]
        );
        let zero = [Run {
            first: 0,
            count: 1,
            weight: 0.,
            normal: EndNormal::Cap,
        }];
        let mut view = authored.clone();
        apply(
            &mut view,
            End {
                radius: 0.5,
                runs: &zero,
            },
            End {
                radius: 0.5,
                runs: &[],
            },
            Flush {
                lower: true,
                upper: false,
            },
        )
        .unwrap();
        assert_eq!(view, authored);
    }

    #[test]
    fn request_adapter_matches_api_and_rejects_truncation() {
        let original = mesh();
        let mut req = b"MOR1".to_vec();
        req.extend_from_slice(&[3, 0, 0, 0]);
        req.extend_from_slice(&2u32.to_le_bytes());
        req.extend_from_slice(&2u32.to_le_bytes());
        req.extend_from_slice(&0.5_f32.to_le_bytes());
        req.extend_from_slice(&0.6_f32.to_le_bytes());
        for r in LOWER.into_iter().chain(UPPER) {
            req.extend_from_slice(&r.first.to_le_bytes());
            req.extend_from_slice(&r.count.to_le_bytes());
            req.extend_from_slice(&r.weight.to_le_bytes());
            req.extend_from_slice(&[
                match r.normal {
                    EndNormal::Keep => 0,
                    EndNormal::Radial => 1,
                    EndNormal::Cap => 2,
                },
                0,
                0,
                0,
            ]);
        }
        req.extend_from_slice(&original);
        let mut direct = original;
        morph(&mut direct, true, true);
        assert_eq!(request(&req).unwrap(), direct);
        for n in 0..req.len() {
            assert!(
                request(&req[..n]).is_err(),
                "truncated request accepted at {n}"
            );
        }
        let mut corrupt = req.clone();
        corrupt[4] = 4;
        assert!(request(&corrupt).is_err());
    }

    #[test]
    fn invalid_metadata_is_transactional() {
        let authored = mesh();
        let bad_runs = [
            Run {
                first: 6,
                count: 1,
                weight: 1.,
                normal: EndNormal::Radial,
            },
            Run {
                first: 0,
                count: 0,
                weight: 1.,
                normal: EndNormal::Radial,
            },
            Run {
                first: 0,
                count: 1,
                weight: f32::NAN,
                normal: EndNormal::Radial,
            },
            Run {
                first: 0,
                count: 1,
                weight: 2.,
                normal: EndNormal::Radial,
            },
        ];
        for run in bad_runs {
            let mut b = authored.clone();
            assert!(
                apply(
                    &mut b,
                    End {
                        radius: 0.5,
                        runs: &[run]
                    },
                    End {
                        radius: 0.5,
                        runs: &UPPER
                    },
                    Flush {
                        lower: true,
                        upper: true
                    }
                )
                .is_err()
            );
            assert_eq!(b, authored);
        }
        let mut b = authored.clone();
        assert!(
            apply(
                &mut b,
                End {
                    radius: 0.5,
                    runs: &LOWER
                },
                End {
                    radius: 0.5,
                    runs: &LOWER
                },
                Flush {
                    lower: true,
                    upper: true
                }
            )
            .is_err()
        );
        assert_eq!(b, authored);
        // A malformed final active point must not partially mutate the first.
        let at = HEADER + 5 * VERTEX;
        b[at..at + 4].copy_from_slice(&0.0_f32.to_le_bytes());
        let invalid = b.clone();
        assert!(
            apply(
                &mut b,
                End {
                    radius: 0.5,
                    runs: &LOWER
                },
                End {
                    radius: 0.5,
                    runs: &UPPER
                },
                Flush {
                    lower: true,
                    upper: true
                }
            )
            .is_err()
        );
        assert_eq!(b, invalid);
    }
}
