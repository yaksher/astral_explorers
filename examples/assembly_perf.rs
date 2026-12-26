//! Time the complete staging and launch report for independent craft designs.
//! Run with cargo run --frozen --release --no-default-features --example assembly_perf.
//! Append -- --welds for the complete weld preview, including geometry and marks.
//! Append -- --joints for the elbow and inspection arm, or -- --joint-scale
//! to include synthetic assemblies with up to 500 parts and CPU time.
#[path = "common/series.rs"]
mod series;
#[path = "common/thread_clock.rs"]
mod thread_clock;

use astral_explorers::{
    craft::{Craft, EngineDesign, Part},
    flight::JointTravel,
};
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

fn measure<T>(run: impl FnMut() -> T) -> [u64; 401] {
    timed(run, None)
}

fn timed<T>(mut run: impl FnMut() -> T, mut cpu: Option<&mut [u64; 401]>) -> [u64; 401] {
    const N: usize = 401;
    for _ in 0..24 {
        black_box(run());
    }
    let mut times = [0; N];
    for (i, ns) in times.iter_mut().enumerate() {
        let start = Instant::now();
        if let Some(cpu) = cpu.as_deref_mut() {
            let before = thread_clock::thread_ns();
            black_box(run());
            cpu[i] = thread_clock::thread_ns() - before;
        } else {
            black_box(run());
        }
        *ns = start.elapsed().as_nanos() as u64;
    }
    times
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
    let n = craft.count();
    let id = hash.finish();
    let mut row_ns = measure(|| black_box(&craft).stage_rows());
    let mut check_ns = measure(|| black_box(&craft).check());
    let [rows, rows95, rows99] = series::summarize(name, "rows", n, id, 1, &mut row_ns);
    let [check, check95, check99] = series::summarize(name, "check", n, id, 1, &mut check_ns);
    println!("{name},{n},{id:016x},{rows},{rows95},{rows99},{check},{check95},{check99}");
}

fn weld_sample(name: &str, craft: Craft) {
    let sites = craft.weld_sites();
    let mut hash = DefaultHasher::new();
    for site in &sites {
        (site.slots, site.installed, site.blocked).hash(&mut hash);
        site.radius.to_bits().hash(&mut hash);
        for v in [site.socket, site.normal] {
            [v.x, v.y, v.z].map(f64::to_bits).hash(&mut hash);
        }
    }
    let n = craft.count();
    let id = hash.finish();
    let mut ns = measure(|| black_box(&craft).weld_sites());
    let [p50, p95, p99] = series::summarize(name, "weld", n, id, 1, &mut ns);
    println!("{name},{n},{id:016x},{},{p50},{p95},{p99}", sites.len());
}

fn joint_sample(name: &str, craft: &Craft, index: usize, limited: bool, scale: bool) {
    let report = craft.check();
    let result = JointTravel::check(craft, &report, 0, index);
    if limited {
        let Some(JointTravel::Limited {
            fraction,
            slots,
            contact,
        }) = result
        else {
            panic!("{name}: {result:?}");
        };
        assert_eq!(slots, [index - 1, index + 1]);
        assert!(contact.is_some());
        assert!((fraction - 0.23488).abs() < 1e-5);
    } else {
        assert_eq!(result, Some(JointTravel::Clear), "{name}");
    }
    let mut hash = DefaultHasher::new();
    format!("{result:?}").hash(&mut hash);
    let id = hash.finish();
    let n = craft.count();
    let mut cpu = [0; 401];
    let mut ns = timed(
        || JointTravel::check(black_box(craft), black_box(&report), 0, index),
        scale.then_some(&mut cpu),
    );
    if scale {
        let [p50, p95, p99] = series::summarize(name, "joint_cpu", n, id, 1, &mut cpu);
        eprintln!("{name} CPU ns {p50} {p95} {p99}");
    }
    let [p50, p95, p99] = series::summarize(name, "joint", n, id, 1, &mut ns);
    println!("{name},{n},{id:016x},{p50},{p95},{p99}");
}

fn joint_scale() {
    // Put the motor halfway down the stack to grow both sides of the
    // cut. The blocked elbow retains the capsule and cabin at the pin.
    for (name, n, mount, blocked) in [
        ("slew_32", 32, "~01C1a", false),
        ("ram_128", 128, "~01C3a", false),
        ("blocked_256", 256, "~02F1a~01C2a~02F2a", true),
        ("slew_500", 500, "~01C1a", false),
        ("elbow_500", 500, "~01C2a", false),
    ] {
        let index = n / 2;
        let tanks = index - usize::from(blocked);
        let top = "Ba".repeat(tanks);
        let bottom = "Ba".repeat(tanks - 2);
        let craft = Craft::decode(&format!("KSP7 0 {top}{mount}{bottom}~02F0a")).unwrap();
        assert_eq!(craft.count(), n);
        joint_sample(name, &craft, index, blocked, true);
    }
    // A single moving part opposite eight stacks of four fixed tanks.
    let radial = Craft::decode("KSP7 0 ~02F1a~01C2a~02F2a 2,0,0,8,0,3,BaBaBaBa").unwrap();
    assert_eq!(radial.count(), 35);
    joint_sample("radial_35", &radial, 1, true, true);
}

fn main() {
    let mode = std::env::args().nth(1);
    if matches!(mode.as_deref(), Some("--joints" | "--joint-scale")) {
        println!("case,parts,travel_hash,p50_ns,p95_ns,p99_ns");
        let elbow = Craft::decode(include_str!("elbow-fit.craft")).unwrap();
        let scale = mode.as_deref() == Some("--joint-scale");
        joint_sample("elbow_1", &elbow, 1, true, scale);
        let arm = Craft::decode(include_str!("inspection-arm.craft")).unwrap();
        for index in 1..=3 {
            joint_sample(&format!("inspection_{index}"), &arm, index, false, scale);
        }
        if scale {
            joint_scale();
        }
        return;
    }
    if mode.as_deref() == Some("--welds") {
        println!("case,parts,site_hash,sites,p50_ns,p95_ns,p99_ns");
        weld_sample("kestrel", Craft::default());
        weld_sample(
            "yard",
            Craft::decode(include_str!("weld-yard.craft")).unwrap(),
        );
        weld_sample("mixed", radial(30, 8, false));
        for height in [16, 32, 128, 256] {
            let column = "Ba".repeat(height);
            let design = format!("KSP7 0 {column} 0,90,0,1,0,0,{column}|1,{}", height + 1);
            weld_sample(&format!("pair_{height}"), Craft::decode(&design).unwrap());
        }
        return;
    }
    println!(
        "case,parts,report_hash,rows_p50_ns,rows_p95_ns,rows_p99_ns,check_p50_ns,check_p95_ns,check_p99_ns"
    );
    sample("kestrel", Craft::default());
    sample("saturn", Craft::lunar());
    sample("single", radial(1, 1, true));
    sample("eight", radial(1, 8, true));
    sample("stock_columns", radial(30, 8, false));
    sample("custom_columns", radial(30, 8, true));
    sample("many_rings", radial(166, 1, false));
}
