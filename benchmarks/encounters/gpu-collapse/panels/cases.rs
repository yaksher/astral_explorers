use super::{CLEAR, Case, DISABLED, HIT, Input, REFINE, V, input, oracle};

pub const STRESS: usize = 4096;

pub struct Band {
    pub start: usize,
    pub label: &'static str,
    pub nominal: Option<f64>,
    pub padded: bool,
    angle: f64,
    offset: f64,
}

pub fn saturn(cases: &mut Vec<Case>, bands: &mut Vec<Band>, folder: &str) {
    let (wall, gap, bead) =
        input::read(&format!("{folder}/saturn-coarse-probe.scene"), "sic.panel");
    assert_eq!(wall.len(), 8);
    assert_eq!(wall[0].bonds, [387, 371, 373]);
    assert_eq!(wall[1].bonds, [380, 376, 384]);
    assert!((gap - 0.39467936).abs() < 1e-7 && bead.is_infinite());
    let (fine, _) = input::scene(&format!("{folder}/saturn-fine-probe.scene"));
    let (_, fine_time) = oracle::beads(fine[244], &fine, 244, wall[0].duration);
    assert!((fine_time - 0.0122905511).abs() < 1e-9);
    println!("S-IC bead control: coarse gap={gap:.9} m, fine hit={fine_time:.10} s");
    let shot = wall[0].bodies[0];
    assert_eq!(
        (shot.x.0, shot.x.2, shot.v.0, shot.v.1, shot.v.2),
        (8., 0., -500., 0., 0.)
    );
    let mut shoot = |name: &'static str, holes: usize, padded: bool, angle: f64, offset: f64| {
        // The cylinder and material reach come from slot 15 and the bead
        // centres. Hold them constant across all shots, including cut faces.
        let r = 10.0584 / 2.;
        let shell = r + wall[0].bodies[0].radius;
        let nominal = (offset <= shell)
            .then(|| (shot.x.0 - (shell * shell - offset * offset).sqrt()) / (-shot.v.0));
        bands.push(Band {
            start: cases.len(),
            label: name,
            nominal,
            padded,
            angle,
            offset,
        });
        for (i, &panel) in wall.iter().enumerate() {
            let mut q = panel;
            if padded {
                q.skin = r - wall[0].bodies[1].x.0;
            }
            let p = &mut q.bodies[0];
            let (s, c) = angle.sin_cos();
            p.x = V(shot.x.0 * c - offset * s, p.x.1, shot.x.0 * s + offset * c);
            p.v = V(shot.v.0 * c, 0., shot.v.0 * s);
            for &bond in &[371, 376, 370, 381, 391, 397, 402, 392][..holes] {
                q.cut(bond, 0.004);
            }
            let expected = if !padded && offset == 0. && angle == 0. {
                Some(if (holes..2).contains(&i) {
                    (HIT, 3)
                } else {
                    (CLEAR, 0)
                })
            } else if q.end() < q.duration {
                Some((CLEAR, 0))
            } else {
                None
            };
            cases.push(Case {
                name: String::new(),
                q,
                expected,
            });
        }
    };
    for (name, holes, padded) in [
        ("intact", 0, false),
        ("entry-open", 1, false),
        ("through", 2, false),
        ("skin", 0, true),
        ("skin-through", 2, true),
        ("skin-all-cut", 8, true),
    ] {
        shoot(name, holes, padded, 0., 0.);
    }
    for padded in [false, true] {
        shoot(
            if padded { "oblique-skin" } else { "oblique" },
            0,
            padded,
            0.,
            2.5,
        );
        for i in 0..16 {
            let angle = (i as f64 + 0.5) * std::f64::consts::PI / 32.;
            for offset in [0., 2.5, 4.75, 5.25, 5.2793, 5.5] {
                shoot("", 0, padded, angle, offset);
            }
        }
    }
}

pub fn walls(bands: &[Band], rows: &[super::ResultRow]) {
    if bands.is_empty() {
        return;
    }
    // Only candidates at the first event matter. If their brackets overlap,
    // report the whole set. These independent kicks cannot be accumulated.
    for padded in [false, true] {
        let (mut detected, mut early, mut missed, mut false_hit, mut clear, mut pending) =
            (0, 0, 0, 0, 0, 0);
        let mut max_late = 0_f64;
        for band in bands.iter().filter(|b| b.padded == padded) {
            let candidates = &rows[band.start..band.start + 8];
            let first = candidates
                .iter()
                .enumerate()
                .filter(|(_, r)| r.state[0] == HIT)
                .min_by(|(_, a), (_, b)| a.event[2].total_cmp(&b.event[2]));
            let time = first.map_or(f64::INFINITY, |(_, r)| f64::from(r.event[2]));
            let stalled = candidates
                .iter()
                .any(|r| r.state[0] == REFINE && f64::from(r.event[0]) <= time);
            for (i, row) in candidates.iter().enumerate() {
                if row.state[0] == REFINE {
                    println!(
                        "S-IC retained face={i} skin={padded} angle={:.6} deg offset={} m first={time:.10}",
                        band.angle.to_degrees(),
                        band.offset
                    );
                }
            }
            if !band.label.is_empty() {
                assert!(!stalled);
                let mut contenders = Vec::new();
                if let Some((_, best)) = first {
                    for (i, r) in candidates.iter().enumerate() {
                        if r.state[0] == HIT
                            && r.event[0] <= best.event[1]
                            && r.event[1] >= best.event[0]
                        {
                            contenders.push(i);
                        }
                    }
                }
                let expected: &[usize] = match band.label {
                    "intact" | "skin" => &[0],
                    "entry-open" => &[1],
                    "through" | "skin-all-cut" => &[],
                    "skin-through" => &[4, 7],
                    "oblique" | "oblique-skin" => &[4],
                    _ => unreachable!(),
                };
                assert_eq!(contenders, expected);
                println!(
                    "S-IC {} first={contenders:?} t={time:.10} candidate_J={:.6} cylinder={:.10}",
                    band.label,
                    first.map_or(0., |(_, r)| r.event[3]),
                    band.nominal.unwrap()
                );
                continue;
            }
            if stalled {
                pending += 1;
                continue;
            }
            match (band.nominal, first) {
                (Some(t), Some(_)) => {
                    detected += 1;
                    if time < t - 1e-6 {
                        early += 1
                    }
                    max_late = max_late.max(time - t);
                }
                (Some(_), None) => missed += 1,
                (None, Some(_)) => false_hit += 1,
                (None, None) => clear += 1,
            }
        }
        assert_eq!((early, false_hit, pending), (0, 0, 0));
        assert_eq!((detected + missed, clear), (64, 32));
        println!(
            "cylinder comparison skin={padded} detected={detected} missed={missed} early={early} false_hit={false_hit} clear={clear} unresolved={pending} max_late={max_late:.9}"
        );
    }
}

pub fn suite(args: &[String]) -> (Vec<Case>, Vec<Band>) {
    let mut bands = Vec::new();
    let mut cases = Vec::new();
    if let [scene, panel] = args {
        let (faces, gap, time) = input::read(scene, panel);
        println!("bead control: gap={gap:.9} m first={time:.10} s");
        return (
            faces
                .into_iter()
                .enumerate()
                .map(|(i, q)| Case {
                    name: format!("face-{i}"),
                    q,
                    expected: None,
                })
                .collect(),
            bands,
        );
    }
    let (hole, gap, first) = input::read("panel-hole.scene", "triangle.panel");
    let (bead, _, direct) = input::read("panel-bead.scene", "triangle.panel");
    assert!((gap - 0.11).abs() < 1e-12 && first.is_infinite());
    assert!((direct - 0.00442).abs() < 1e-12);
    println!("small bead control: gap={gap:.9} m, direct hit={direct:.10} s");
    let base = hole[0];
    assert!((oracle::contact(base).unwrap() - 0.00492).abs() < 1e-12);
    let mut add = |name: &str, q: Input, state, feature| {
        cases.push(Case {
            name: name.into(),
            q,
            expected: Some((state, feature)),
        })
    };
    add("center", base, HIT, 3);
    add("direct-bead", bead[0], HIT, 1);
    for (name, y, z, state, feature) in [
        ("edge", -0.22, 0., HIT, 2),
        ("corner", 0.42, 0.017, HIT, 1),
        ("grazing", -0.239, 0., HIT, 2),
        ("tangent", -0.24, 0., REFINE, 6),
        ("miss", -0.2401, 0., CLEAR, 0),
        ("subpad-miss", -0.2400005, 0., REFINE, 6),
        ("outside", 0.75, 0.4, CLEAR, 0),
    ] {
        let mut q = base;
        q.bodies[0].x = V(-2.5, y, z);
        add(name, q, state, feature);
    }
    let mut q = base;
    q.bodies[0].v = V::default();
    for b in &mut q.bodies[1..] {
        b.v.0 = -500.;
    }
    add("wall-sweeps", q, HIT, 3);
    let mut q = base;
    q.bodies[0].x.1 = 0.086;
    q.bodies[1].v = V(21., -7., -3.);
    q.bodies[2].v = V(-11., 4., 2.);
    q.bodies[3].v = V(-3., -2., 5.);
    q.bodies[1].mass = 0.125;
    q.bodies[2].mass = 4.;
    add("deforming", q, HIT, 3);
    q.bodies.swap(2, 3);
    q.bonds.swap(0, 2);
    add("reversed", q, HIT, 3);
    let mut q = base;
    q.bodies[0].mass = 1e-3;
    q.bodies[1].mass = 10.;
    q.bodies[0].x.2 = 0.12;
    add("off-axis-load", q, HIT, 3);
    let mut q = base;
    q.duration = 0.001;
    q.bodies[0].x.0 = -10.;
    q.bodies[0].v.0 = 20_000.;
    q.bodies[0].radius = 0.01;
    for b in &mut q.bodies[1..] {
        b.x.0 = -0.001;
    }
    assert!((oracle::contact(q).unwrap() - 0.00049945).abs() < 1e-12);
    add("20km-s", q, HIT, 3);
    for (i, t) in [0., 0.004, 0.00492, 0.008].into_iter().enumerate() {
        let mut q = base;
        q.cut(1, t);
        let (s, k) = [(DISABLED, 0), (CLEAR, 0), (REFINE, 6), (HIT, 3)][i];
        add(["torn", "cut-first", "cut-tie", "cut-later"][i], q, s, k);
    }
    add(
        "disabled",
        Input {
            enabled: false,
            ..base
        },
        DISABLED,
        0,
    );
    add("budget", Input { budget: 3, ..base }, REFINE, 5);
    let mut q = base;
    q.bodies[0].x.0 = -0.02;
    add("overlap", q, REFINE, 4);
    let mut q = base;
    for b in &mut q.bodies[1..] {
        b.x.2 = 0.;
    }
    add("collapsed", q, REFINE, 7);

    match args {
        [] => saturn(&mut cases, &mut bands, "../fixtures/generated"),
        [arg] if arg == "--controls-only" => (),
        [folder] => saturn(&mut cases, &mut bands, folder),
        _ => panic!("usage: run.sh [--controls-only | FIXTURES_DIR | FILE.scene FILE.panel]"),
    }

    // Independent, reproducible lanes with different speeds, mass ratios,
    // obliquities, impact parameters, window lengths and panel deformation.
    let mut state = 0xabc0826bu32;
    let mut rand = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        f64::from(state) / 2147483648. - 1.
    };
    for _ in 0..STRESS {
        let mut q = base;
        let v = 650. + 400. * rand();
        q.duration = 5. / v;
        q.bodies[0].x = V(-2.5, 0.36 * rand(), 0.32 * rand());
        q.bodies[0].v = V(v, 6. * rand(), 6. * rand());
        for b in &mut q.bodies[1..] {
            b.v = V(10. * rand(), 5. * rand(), 5. * rand());
            b.mass = 2. + 1.9 * rand();
        }
        cases.push(Case {
            name: String::new(),
            q,
            expected: None,
        });
    }
    (cases, bands)
}
