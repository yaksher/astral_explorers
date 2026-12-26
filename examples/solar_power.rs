//! Release CPU cost of querying the station bus and advancing a powered orbit.
//! Run with cargo run --frozen --release --no-default-features --example solar_power.
#[path = "common/series.rs"]
mod series;
#[path = "common/thread_clock.rs"]
mod thread_clock;

use astral_explorers::{
    craft::Craft,
    flight::{Body, Flight, Status, Vec3},
};
use std::{
    f64::consts::TAU,
    hash::{DefaultHasher, Hash, Hasher},
    hint::black_box,
};
use thread_clock::thread_ns;

fn report(case: &str, metric: &str, parts: usize, id: u64, batch: usize, ns: &mut [u64]) {
    let [a, b, c] = series::summarize(case, metric, parts, id, batch, ns);
    println!("{case},{metric},{parts},{id:016x},{batch},{a},{b},{c}");
}

fn orbit(craft: &Craft, body: Body) -> Flight {
    let mut f = Flight::try_new(craft).unwrap();
    f.orbit_test_at(body);
    f.set_sas(false);
    f
}

fn observe(f: &Flight, hash: &mut DefaultHasher) {
    let bus = f.electricity();
    f.time.to_bits().hash(hash);
    for x in [
        f.pos.x,
        f.pos.y,
        f.pos.z,
        f.solar_flux(),
        bus.charge,
        bus.generation,
        bus.demand,
    ] {
        x.to_bits().hash(hash);
    }
    (bus.sunlight, bus.control).hash(hash);
}

fn queries(craft: &Craft, case: &str, body: Body, dark: bool) {
    // Vary both the time and the station's phase. Only the bus is queried
    // on these poses, without propagating from one to the next.
    const N: usize = 128;
    let mut f = orbit(craft, body);
    let mut hash = DefaultHasher::new();
    let poses: [_; N] = std::array::from_fn(|i| {
        let t = 19_837. * i as f64;
        let center = body.position(t);
        let away = (center - Body::Sun.position(t)).normalized();
        let angle = TAU * i as f64 / N as f64;
        let radial = if dark {
            away
        } else {
            Vec3::X.rotated(Vec3::Z, angle)
        };
        f.time = t;
        f.pos = center + radial * (body.radius() + body.test_altitude());
        if dark {
            assert!(!f.sunlit());
        }
        observe(&f, &mut hash);
        (t, f.pos)
    });
    let mut sample = || {
        for &(t, pos) in black_box(&poses) {
            f.time = t;
            f.pos = pos;
            black_box(black_box(&f).electricity());
        }
    };
    sample();
    let mut ns = [0; 401];
    for n in &mut ns {
        let start = thread_ns();
        sample();
        *n = (thread_ns() - start) / N as u64;
    }
    report(case, "bus", craft.count(), hash.finish(), N, &mut ns);
}

fn coast(craft: &Craft) {
    const N: usize = 16;
    let mut f = orbit(craft, Body::Earth);
    let mut hash = DefaultHasher::new();
    let mut ns = [0; 401];
    for _ in 0..N {
        f.step(2.);
    }
    for n in &mut ns {
        let start = thread_ns();
        for _ in 0..N {
            black_box(&mut f).step(2.);
        }
        *n = (thread_ns() - start) / N as u64;
        assert_eq!(f.status, Status::Flying);
        observe(&f, &mut hash);
    }
    assert_eq!(f.time, (ns.len() + 1) as f64 * (2 * N) as f64);
    report("earth", "coast", craft.count(), hash.finish(), N, &mut ns);
}

fn main() {
    use Body::{Charon, Earth, Io, Moon, Titan};
    let station = Craft::solar_station();
    println!("case,metric,parts,hash,batch,p50_ns,p95_ns,p99_ns");
    queries(&station, "umbra", Earth, true);
    for body in [Earth, Moon, Io, Titan, Charon] {
        queries(&station, &body.name().to_ascii_lowercase(), body, false);
    }
    coast(&station);
}
