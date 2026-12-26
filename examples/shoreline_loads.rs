//! Release CPU time per pass over 16 cells, including fluid loads and reduction.
//! Run with cargo run --frozen --release --no-default-features --example shoreline_loads.
#[path = "common/series.rs"]
mod series;
#[path = "common/thread_clock.rs"]
mod thread_clock;

use astral_explorers::{
    encounter::{
        Piece,
        displacement::{Cell, Flow, Plane, Water},
    },
    flight::Vec3,
};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    hint::black_box,
};
use thread_clock::thread_ns;

const N: usize = 16;
const SHAPES: [&str; 4] = ["tank", "box", "taper", "cone"];

struct Sample {
    cell: Cell,
    water: Water,
    flow: Flow,
}

fn sample(shape: &str, case: &str, i: usize, hash: &mut DefaultHasher) -> Sample {
    // Four shapes at four immersion states for a mixed approach.
    let (shape, case) = if case == "mixed" {
        (SHAPES[i % 4], ["dry", "shore", "tilted", "deep"][i / 4])
    } else {
        (shape, case)
    };
    let t = i as f64 / N as f64;
    let p = Vec3::new(t * 0.31, -t * 0.09, -t * 0.26);
    let axis = if case == "tilted" {
        Vec3::Y.rotated(Vec3::Z, 1.12 + 0.52 * t)
    } else {
        Vec3::Y
    };
    let cell = Cell::new(match shape {
        "tank" => Piece::tapered(p, axis, 3.45, 1.325, 1.325),
        "box" => Piece::cuboid(p, Vec3::Z, axis, Vec3::new(1., 1.725, 1.25)),
        "taper" => Piece::tapered(p, axis, 3.45, 1.325, 0.5),
        "cone" => Piece::tapered(p, axis, 3.45, 1.325, 0.),
        _ => unreachable!(),
    })
    .unwrap();
    let n = Vec3::new(0.2, 1., 0.4).normalized();
    let sea = Plane::new(
        n,
        match case {
            "dry" => -3.,
            "deep" => 3.,
            // Move up through the lower rim without leaving the end cap.
            "grazing" => n.dot(p) - 2.09 + t * 0.09,
            _ => 0.1,
        },
    );
    let bed = matches!(case, "shore" | "tilted")
        .then(|| Plane::new(Vec3::new(0.36, 1., 0.4).normalized(), 0.));
    let water = Water::new(sea, bed, 1000.);
    let flow = Flow {
        center: Vec3::new(-0.29, 0.1 + t, 0.26),
        velocity: Vec3::new(5.1 - t, -3.7, 0.52),
        spin: Vec3::new(0.23, t * 0.25, -0.26),
    };
    let w = cell.submerged(sea, bed);
    let l = water.load(&cell, flow, 9.81);
    match case {
        "dry" => assert_eq!(l.volume, 0.),
        "deep" => assert_eq!(l.fraction, 1.),
        _ => assert!(l.volume > 0. && l.fraction < 1.),
    }
    let mut observe = |x: f64| {
        assert!(x.is_finite());
        x.to_bits().hash(hash);
    };
    for x in [w.volume, l.volume, l.fraction, l.rate(0.001, 0.0004)] {
        observe(x);
    }
    for v in [w.moment, l.force, l.torque, l.drag_force, l.drag_torque] {
        for x in [v.x, v.y, v.z] {
            observe(x);
        }
    }
    Sample { cell, water, flow }
}

fn run(shape: &str, case: &str, passes: usize) {
    let mut hash = DefaultHasher::new();
    let cells: [_; N] = std::array::from_fn(|i| sample(shape, case, i, &mut hash));
    let pass = || {
        let mut force = Vec3::ZERO;
        let mut torque = Vec3::ZERO;
        let mut volume = 0.;
        let mut rate = 0.;
        for s in black_box(&cells) {
            let load = s.water.load(&s.cell, s.flow, 9.81);
            force = force + load.force;
            torque = torque + load.torque;
            volume += load.volume;
            rate += load.rate(0.001, 0.0004);
        }
        black_box((force, torque, volume, rate));
    };
    for _ in 0..32 {
        pass();
    }
    let mut ns = [0; 401];
    for n in &mut ns {
        let start = thread_ns();
        for _ in 0..passes {
            pass();
        }
        *n = (thread_ns() - start) / passes as u64;
    }
    let id = hash.finish();
    let [a, b, c] = series::summarize(shape, case, N, id, passes, &mut ns);
    println!("{shape},{case},{N},{id:016x},{passes},{a},{b},{c}");
}

fn main() {
    for shape in SHAPES {
        for case in ["shore", "tilted"] {
            run(shape, case, if shape == "box" { 8 } else { 2 });
        }
    }
    for (case, passes) in [("dry", 128), ("deep", 32), ("ocean", 32), ("grazing", 4)] {
        run("tank", case, passes);
    }
    run("landing", "mixed", 4);
}
