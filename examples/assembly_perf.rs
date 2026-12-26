//! Time the complete staging and launch report for independent craft designs.
//! Run with cargo run --frozen --release --no-default-features --example assembly_perf.
use astral_explorers::craft::{Craft, EngineDesign, Part};
use std::{
    fmt::Write,
    hash::{DefaultHasher, Hash, Hasher},
    hint::black_box,
    time::Instant,
};

fn radial(rings: usize, copies: usize, custom: bool) -> Craft {
    let mut text = format!("KSP7 0 Aa{}Ha", "Fa".repeat(rings));
    for host in 1..=rings {
        write!(text, " {host},0,0,{copies},0,0,BaDa").unwrap();
    }
    let mut craft = Craft::decode(&text).unwrap();
    if custom {
        for i in 0..rings {
            let motor = craft.stack_len() + 2 * i + 1;
            let mut config = craft.config(motor).unwrap();
            config.engine = Some(EngineDesign {
                pressure_bar: 60 + (i % 40) as u16,
                ..EngineDesign::for_part(Part::Engine).unwrap()
            });
            craft.set_config(motor, config).unwrap();
        }
    }
    assert_eq!(craft.count(), 2 + rings * (1 + 2 * copies));
    craft
}

fn measure<T>(mut run: impl FnMut() -> T) -> (u128, u128) {
    const N: usize = 401;
    for _ in 0..24 {
        black_box(run());
    }
    let mut times = [0; N];
    for ns in &mut times {
        let start = Instant::now();
        black_box(run());
        *ns = start.elapsed().as_nanos();
    }
    times.sort_unstable();
    (times[N / 2], times[N * 95 / 100])
}

fn sample(name: &str, craft: Craft) {
    let report = craft.check();
    assert_eq!(report.instances().len(), craft.count());
    assert!(report.mass.is_finite() && report.dv > 0.);
    let mut hash = DefaultHasher::new();
    for atm in [0., 0.5, 1., 5.] {
        bincode::serialize(&report.at_pressure(atm))
            .unwrap()
            .hash(&mut hash);
    }
    let (rows, rows95) = measure(|| black_box(&craft).stage_rows());
    let (check, check95) = measure(|| black_box(&craft).check());
    println!(
        "{name},{},{:016x},{rows},{rows95},{check},{check95}",
        craft.count(),
        hash.finish()
    );
}

fn main() {
    println!("case,parts,report_hash,rows_p50_ns,rows_p95_ns,check_p50_ns,check_p95_ns");
    sample("kestrel", Craft::default());
    sample("saturn", Craft::lunar());
    sample("single", radial(1, 1, true));
    sample("eight", radial(1, 8, true));
    sample("stock_columns", radial(30, 8, false));
    sample("custom_columns", radial(30, 8, true));
    sample("many_rings", radial(166, 1, false));
}
