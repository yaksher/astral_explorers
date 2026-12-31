// Replaces only main in a private copy of examples/saturn_crash.rs.
use astral_explorers::{flight::Vec3, terrain::Terrain};

fn elapsed(t: Option<Instant>) -> u128 {
    t.map_or(0, |a| a.elapsed().as_nanos())
}

fn read_snapshot(t: &Terrain, tick: usize, timed: bool) {
    // Read immutable snapshots after the simulation. Same near-pad lattice
    // on every arm. Retain outputs for validation outside the read clock.
    let earth = Body::Earth;
    let sites: Vec<Vec3> = (-16..=16)
        .flat_map(|x| {
            (-16..=16).map(move |z| {
                Vec3::new((x * 4) as f64, earth.radius(), (z * 4) as f64).normalized()
            })
        })
        .collect();
    let mut heights = Vec::with_capacity(sites.len());
    let mut colors = Vec::with_capacity(sites.len());
    let clock = timed.then(Instant::now);
    for &p in &sites {
        let v = t.survey(earth, p, 0.);
        heights.push([
            v.surface.height,
            v.surface.material,
            v.normal.x,
            v.normal.y,
            v.normal.z,
        ]);
    }
    let survey = elapsed(clock);
    let clock = timed.then(Instant::now);
    let mut sampler = t.mesh_sampler(earth);
    for &p in &sites {
        let s = sampler.sample(p, 0.5);
        colors.push([s.height, s.material, s.biome, s.scar]);
    }
    let mesh = elapsed(clock);
    let clock = timed.then(Instant::now);
    let bytes = t.encode();
    let save = elapsed(clock);
    let clock = timed.then(Instant::now);
    let restored = Terrain::decode(&bytes).unwrap();
    let load = elapsed(clock);
    assert_eq!(restored.encode(), bytes);
    let mut hash = DefaultHasher::new();
    bytes.hash(&mut hash);
    for v in heights {
        v.map(f64::to_bits).hash(&mut hash);
    }
    for v in colors {
        v.map(f64::to_bits).hash(&mut hash);
    }
    eprintln!(
        "{tick},{},{:016x},{survey},{mesh},{save},{load}",
        t.revision(),
        hash.finish()
    );
}

fn slow() -> Flight {
    let mut craft = Craft::decode("KSP7 0 AaBa").unwrap();
    let mut tank = craft.config(1).unwrap();
    tank.fuel = 0;
    tank.oxidizer = 0;
    craft.set_config(1, tank).unwrap();
    let mut flight = Flight::try_new(&craft).unwrap();
    flight.nose_test();
    flight.vel = flight.body.surface_velocity(flight.pos) - Vec3::Y * 0.5;
    flight
}

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    let [action, mode, case] = args.as_slice() else {
        panic!("check|measure natural|common 500|250|fly|slow")
    };
    assert!(matches!(mode.as_str(), "natural" | "common"));
    let timed = match action.as_str() {
        "check" => false,
        "measure" => true,
        _ => panic!(),
    };
    let low = case == "slow";
    let craft = Craft::lunar();
    let mut flight = Flight::try_new(&craft).unwrap();
    match case.as_str() {
        "500" | "250" => parked(&mut flight, &craft, case.parse().unwrap()).unwrap(),
        "fly" => {
            flight.launch();
            flight.set_throttle(1.);
            flight.set_sas(true);
        }
        "slow" => flight = slow(),
        _ => panic!(),
    }
    let ticks = if low { 480 } else { 1800 };
    let mut views = [flight.clone(), flight.clone(), flight.clone()];
    let mut saved = Vec::with_capacity(4);
    let mut rows = Vec::with_capacity(ticks + 32);
    let mut target = flight.time;
    for tick in 0..ticks {
        if low && tick > 0 && tick % 6 == 0 {
            flight = slow();
        }
        if case == "fly" && tick == 120 {
            flight.steer(1., 0., 0.);
        }
        target = if mode == "common" {
            target + DT
        } else {
            flight.time + DT
        };
        let mut call = 0;
        loop {
            let start = flight.time;
            let clock = timed.then(Instant::now);
            flight.step_to(target);
            let step = elapsed(clock);
            let view = &mut views[rows.len() % 3];
            let clock = timed.then(Instant::now);
            view.clone_from(&flight);
            let publish = elapsed(clock);
            let end = flight.time;
            let e = flight.encounters;
            assert!(start < end && end <= target && !e.limited);
            assert!(
                flight.ships().all(|s| s.time == end)
                    && flight.debris().iter().all(|d| d.time == end)
            );
            if low {
                assert_eq!(flight.terrain().revision(), 0);
                if tick % 6 == 0 {
                    assert!((0.4..0.6).contains(&flight.touchdown_speed));
                }
            }
            let done = mode != "common" || end == target;
            let state = if !timed || (done && tick + 1 == ticks) {
                digest(&flight)
            } else {
                0
            };
            rows.push((
                tick,
                call,
                start,
                target,
                end,
                e.trials,
                e.refinements,
                e.casts,
                e.batches,
                e.candidates,
                flight.collision_starts().len(),
                flight.terrain().revision(),
                state,
                step,
                publish,
            ));
            if done {
                if matches!(tick, 180 | 599 | 1199 | 1799) {
                    saved.push((tick, view.terrain().clone()));
                }
                break;
            }
            call += 1;
            assert!(call < 32);
        }
    }
    eprintln!("tick,edits,hash,survey_ns,mesh_ns,encode_ns,decode_ns");
    for (tick, snapshot) in saved {
        read_snapshot(&snapshot, tick, timed);
    }
    println!(
        "tick,call,start,request,end,trials,refinements,casts,batches,candidates,starts,edits,state,step_ns,publish_ns"
    );
    for (
        tick,
        call,
        start,
        target,
        end,
        trials,
        refines,
        casts,
        batches,
        candidates,
        starts,
        edits,
        state,
        step,
        publish,
    ) in rows
    {
        println!(
            "{tick},{call},{start},{target},{end},{trials},{refines},{casts},{batches},{candidates},{starts},{edits},{state:016x},{step},{publish}"
        );
    }
}
