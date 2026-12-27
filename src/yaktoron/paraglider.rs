//! Retained ram-air wing. Local +Z faces the air inlets and +X is pilot left.
//! The chord and span inflate together after the lines have paid out.
use super::*;
use astral_explorers::render::MemberPose;

const CELLS: usize = 22;
const HALF: usize = CELLS / 2;
pub const RISER: f32 = 0.17;
const NAVY: u32 = 0x152e54ff;
const BLUE: u32 = 0x147cc3ff;
const ICE: u32 = 0xf1fafcff;
const ORANGE: u32 = 0xff581dff;
const JADE: u32 = 0x33e3d7ff;

// Chord fraction, camber and additional bulge between ribs. Follow the
// upper skin to the hem, back along the lower skin, then into the intake.
const FOIL: [(f32, f32, f32); 18] = [
    (0., 0.049, 0.008),
    (0.025, 0.087, 0.014),
    (0.083, 0.12, 0.019),
    (0.17, 0.135, 0.023),
    (0.32, 0.128, 0.026),
    (0.52, 0.087, 0.024),
    (0.72, 0.027, 0.021),
    (0.80, -0.003, 0.017),
    (0.95, -0.065, 0.008),
    (1., -0.085, 0.004),
    (0.95, -0.078, -0.002),
    (0.80, -0.056, -0.01),
    (0.52, -0.028, -0.017),
    (0.17, -0.013, -0.018),
    (0.045, -0.024, -0.014),
    (0.018, -0.014, -0.011),
    (0.11, 0.002, -0.004),
    (0.11, 0.05, 0.004),
];
const HEM: usize = 9;

fn section(t: f32, bulge: f32, row: usize) -> V {
    let (chord, height, puff) = FOIL[row];
    // Elliptical taper and aft sweep shorten the outer ribs. The inflated
    // cell height follows the local normal around the arch.
    let depth = 1.10 * (1. - 0.84 * t * t).sqrt();
    let (s, c) = (1.08 * t).sin_cos();
    let h = (height + puff * bulge) * depth;
    [
        (2.08 + h) * s,
        1.70 - 1.32 * (1. - c) + h * c,
        0.05 - 0.18 * t * t + depth * (0.5 - chord),
    ]
}

fn livery(cell: usize, row: usize) -> u32 {
    let i = cell.min(CELLS - 1 - cell);
    match row {
        15.. => BLACK,         // recessed inlet
        0 | 14 => GOLD,        // rolled leading edge
        8 | 9 => NAVY,         // brake tape
        _ if i <= 1 => ORANGE, // high-visibility tips
        _ if i == 2 => NAVY,
        6 | 11 => JADE,
        7 | 10 => BLUE,
        _ if i == 3 || i == 9 => BLUE,
        1..=3 | 13 => NAVY,
        _ => ICE,
    }
}

// The two trailing edges use the suit shader's two-joint blend. A brake
// line and its attachment on the hem must take exactly the same stroke.
fn brake(v: &mut Vertex, t: f32, row: usize) {
    let span = t.abs();
    let stroke =
        ((FOIL[row].0 - 0.52) / 0.48).max(0.) * (4. * span).min(1.) * (1. - 0.68 * span.powi(6));
    if stroke > 0. {
        v.part = study::live::BLEND;
        let side = if t > 0. { 1 } else { 2 };
        v.logical = side | (((stroke * 65535.).round() as u32) << 16);
    }
}

pub fn pose(flex: &mut Vec<MemberPose>, pulls: [f64; 2]) -> Span {
    let first = flex.len() as u32;
    flex.push([0., 0., 0., 0., 0., 0., 0., 3.]);
    flex.push([0., 0., 0., 1., 0., 0., 0., 0.]);
    for pull in pulls {
        // Deflect the hem down and inward around the rear suspension row.
        let theta = -0.53 * pull as f32;
        let (s, c) = theta.sin_cos();
        let (q, w) = (0.5 * theta).sin_cos();
        let (y, z) = (1.48, -0.14);
        flex.push([
            q,
            0.,
            0.,
            w,
            0.,
            y * (1. - c) + z * s,
            z * (1. - c) - y * s,
            0.,
        ]);
    }
    first..flex.len() as u32
}

fn cell(b: &mut Builder<'_>, i: usize) {
    const COLS: [f32; 6] = [0., 0.055, 0.28, 0.5, 0.76, 1.];
    let span = COLS.map(|u| (i as f32 + u) / HALF as f32 - 1.);
    let ribs: [[V; FOIL.len()]; COLS.len()] = std::array::from_fn(|j| {
        let puff = (PI * COLS[j]).sin();
        std::array::from_fn(|k| section(span[j], puff, k))
    });
    for k in 0..FOIL.len() {
        let next = (k + 1) % FOIL.len();
        let color = livery(i, k);
        for j in 0..COLS.len() - 1 {
            if k >= 15 && j == 0 {
                // Leave room for the web between adjacent inlets.
                continue;
            }
            let paint = if j == 0 {
                crate::draw::mix(color, NAVY, 0.35)
            } else {
                color
            };
            for row in [k, next] {
                for col in [j, j + 1] {
                    let across = sub(
                        ribs[(col + 1).min(COLS.len() - 1)][row],
                        ribs[col.saturating_sub(1)][row],
                    );
                    // Crisp hems and intake lips, smooth chords elsewhere.
                    let along = if matches!(row, 0 | HEM | 15..) {
                        sub(ribs[col][next], ribs[col][k])
                    } else {
                        sub(ribs[col][row + 1], ribs[col][row - 1])
                    };
                    b.vertex(ribs[col][row], unit(cross(across, along)), paint);
                    brake(b.out.vertices.last_mut().unwrap(), span[col], row);
                }
            }
            b.join(true, true);
        }
    }
    b.face([ribs[0][0], ribs[0][15], ribs[1][15], ribs[1][0]], ICE);
    b.face([ribs[1][0], ribs[1][15], ribs[1][16], ribs[1][17]], PANEL);
    for col in [0, COLS.len() - 1] {
        let p = ribs[col];
        let t = span[col];
        if t.abs() == 1. {
            // Close the tip rib from nose to tail. Preserve the brake
            // weights where the upper and lower skins meet the end plate.
            let (s, c) = (1.08 * t).sin_cos();
            let normal = scale([c, -s, 0.], t);
            let lower = [15, 14, 13, 13, 12, 12, 11, 11, 10, HEM];
            for (k, pair) in lower.windows(2).enumerate() {
                let [a, btm] = [pair[0], pair[1]];
                let quad = if t > 0. {
                    [k, a, k + 1, btm]
                } else {
                    [k + 1, btm, k, a]
                };
                for row in quad {
                    b.vertex(p[row], normal, ORANGE);
                    brake(b.out.vertices.last_mut().unwrap(), t, row);
                }
                b.join(k + 1 != HEM || t < 0., a != btm && (k + 1 != HEM || t > 0.));
            }
            continue;
        }
        if col > 0 {
            b.face([p[17], p[16], p[15], p[0]], PANEL);
        }
    }
}

fn suspension(b: &mut Builder<'_>, side: f32) {
    let ring = [side * RISER, 0., 0.];
    b.oval(ring, [0.012; 3], STEEL);
    // Cascading lines spread the weight into front and rear load tapes.
    // The independent orange brake cascade acts only on the trailing edge.
    for (row, z, paint) in [(13, 0.075, HULL), (12, -0.025, PANEL), (HEM, -0.11, GOLD)] {
        let fork = [side * 0.315, 0.24, z];
        b.tube(ring, fork, 0.006, paint);
        for i in (1..=HALF).step_by(2) {
            let t = side * i as f32 / HALF as f32;
            let end = section(t, 0., row);
            let start = b.out.vertices.len();
            b.tube(fork, end, 0.0032, paint);
            if row == HEM {
                // Builder::tube emits alternating root and tip vertices.
                for v in b.out.vertices[start..].iter_mut().skip(1).step_by(2) {
                    brake(v, t, row);
                }
            }
        }
    }
}

pub fn build(out: &mut Mesh) -> Span {
    let start = out.indices.len() as u32;
    let mut b = Builder {
        out,
        origin: [0.; 3],
        part: 0,
        sides: 8,
    };
    for i in 0..CELLS {
        cell(&mut b, i);
    }
    for side in [-1., 1.] {
        suspension(&mut b, side);
    }
    start..b.out.indices.len() as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paraglider_has_an_arched_span_tapered_tips_and_open_air_cells() {
        let mut mesh = Mesh::default();
        let wing = build(&mut mesh);
        assert!(wing.len() < 18000);
        for &i in &mesh.indices {
            let v = mesh.vertices[i as usize];
            assert!(v.pos.into_iter().chain(v.normal).all(f32::is_finite));
        }
        let chord = |t| section(t, 0., 0)[2] - section(t, 0., HEM)[2];
        assert!(section(1., 0., 3)[0] * 2. > 3. * chord(0.));
        assert!(chord(1.) < 0.5 * chord(0.));
        assert!(section(0., 0., 3)[1] - section(1., 0., 3)[1] > 0.6);
        assert!(section(0., 1., 3)[1] > section(0., 0., 3)[1]);
        assert!(section(0., 1., 0)[1] > section(0., 1., 15)[1]);
    }

    #[test]
    fn paraglider_brakes_lower_one_trailing_edge_or_both() {
        let mut mesh = Mesh::default();
        build(&mut mesh);
        for pulls in [[1., 0.], [0., 1.], [1., 1.]] {
            let mut flex = Vec::new();
            pose(&mut flex, pulls);
            for (side, pull) in [1., -1.].into_iter().zip(pulls) {
                let hem = section(side * 5. / HALF as f32, 0., HEM);
                let v = mesh
                    .vertices
                    .iter()
                    .find(|v| sub(v.pos, hem).into_iter().all(|x| x.abs() < 1e-5))
                    .unwrap();
                assert_eq!(v.part, study::live::BLEND);
                let [x, _, _, w, _, dy, _, _] = flex[1 + (v.logical & 65535) as usize];
                let shift = dy - 2. * x * (x * hem[1] + w * hem[2]);
                if pull > 0. {
                    assert!(shift < -0.12);
                } else {
                    assert_eq!(shift, 0.);
                }
            }
        }
    }
}
