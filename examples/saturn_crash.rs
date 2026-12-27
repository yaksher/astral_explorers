//! Time Saturn V crashes at 60 Hz. CSV goes to stdout and the summary to stderr.
//! cargo run --release --no-default-features --example saturn_crash -- fly 120 1200
//! cargo run --release --no-default-features --example saturn_crash -- parked 250 180
//! Put --trace first to compare per-tick state across ASTRAL_PHYSICS_THREADS settings.
#[path = "common/crash_trace.rs"]
mod crash_trace;
use astral_explorers::{
    craft::Craft,
    flight::{Body, Flight, Site, Status},
};
use std::{
    env,
    hash::{DefaultHasher, Hash, Hasher},
    time::Instant,
};

const DT: f64 = 1. / 60.;
const USAGE: &str = "Use [--trace] fly PITCH_TICK TICKS or [--trace] parked SPEED_M_S TICKS";

fn digest(flight: &Flight) -> u64 {
    let mut hash = DefaultHasher::new();
    // A ship's saved state includes its debris. Companions and terrain
    // are stored separately. Include transient contact starts as well.
    for ship in flight.ships() {
        bincode::serialize(ship).unwrap().hash(&mut hash);
        crash_trace::digest(ship).hash(&mut hash);
    }
    flight.terrain().encode().hash(&mut hash);
    hash.finish()
}

#[test]
fn projected_hits_do_not_consume_thousands_of_trials() {
    let craft = Craft::lunar();
    let mut flight = Flight::try_new(&craft).unwrap();
    parked(&mut flight, &craft, 160.).unwrap();
    for tick in 0..=100 {
        let before = flight.time;
        flight.step(DT);
        assert!(flight.time > before);
        // Check solver work independently of machine speed. At tick
        // 100 a projected hit repeatedly vanished on the shorter cast.
        assert!(flight.encounters.trials < 512, "tick {tick}");
    }
    assert!(flight.terrain().revision() > 0);
    assert!(flight.debris().len() > 20);
}

#[test]
fn destroyed_shells_do_not_trap_the_payload_in_a_solid_fairing() {
    let craft = Craft::lunar();
    let mut flight = Flight::try_new(&craft).unwrap();
    parked(&mut flight, &craft, 250.).unwrap();
    assert!(flight.ships().all(Flight::has_fairing));
    flight.step(DT);
    for ship in flight.ships() {
        assert_eq!(ship.fairing_release().unwrap().pieces(), 4);
        assert!(!ship.has_fairing());
    }
    assert!(flight.debris().len() >= 2);
    assert!(
        flight
            .debris()
            .iter()
            .flat_map(|d| d.instances())
            .all(|v| v.fairing.is_none())
    );
    // Count narrow-phase searches, independent of the host's wall clock.
    // The first tick used 5,661 when both payloads were embedded.
    assert!(flight.encounters.casts < 2000);
}

fn parked(flight: &mut Flight, craft: &Craft, speed: f64) -> Result<(), &'static str> {
    // Release the first stack onto the deck before adding the incoming ship.
    flight.set_autopilot(false);
    flight.launch();
    flight.set_throttle(0.);
    flight.set_sas(false);
    flight.step(DT);
    assert_eq!(flight.status, Status::Landed);
    let up = flight.pos.normalized();
    let height = f64::from(craft.check().size.height());

    let id = flight.add_ship(craft, Site::Apron)?;
    flight.focus_ship(id)?;
    flight.nose_test();
    // Put the inverted nose one metre above the standing stack.
    let nose = flight.center_altitude() - flight.altitude();
    flight.pos = up * (Body::Earth.radius() + height + nose + 1.);
    flight.vel = flight.body.surface_velocity(flight.pos) - up * speed;
    Ok(())
}

fn main() -> Result<(), &'static str> {
    let mut args = env::args().skip(1).peekable();
    let trace = args.next_if(|s| s == "--trace").is_some();
    let args = args.collect::<Vec<_>>();
    let [mode, value, count] = args.as_slice() else {
        return Err(USAGE);
    };
    let ticks = count.parse::<usize>().map_err(|_| USAGE)?;
    if ticks == 0 {
        return Err(USAGE);
    }
    let craft = Craft::lunar();
    let mut flight = Flight::try_new(&craft)?;
    let pitch = match mode.as_str() {
        "fly" => {
            let tick = value.parse::<usize>().map_err(|_| USAGE)?;
            if tick >= ticks {
                return Err("Pitch tick must be less than the tick count");
            }
            flight.launch();
            flight.set_throttle(1.);
            flight.set_sas(true);
            Some(tick)
        }
        "parked" => {
            let speed = value.parse::<f64>().map_err(|_| USAGE)?;
            if !speed.is_finite() || speed <= 0. {
                return Err("Impact speed must be finite and positive");
            }
            parked(&mut flight, &craft, speed)?;
            None
        }
        _ => return Err(USAGE),
    };

    let initial = flight.time;
    let mut total = 0.;
    let mut peak = 0.;
    let mut worst = 0;
    let mut slow = 0;
    if trace {
        println!("tick,state");
    } else {
        println!(
            "tick,time_s,step_ms,trials,refinements,casts,coupled_steps,batches,debris,edits,hits,parts_lost,altitude_m,surface_m_s,status"
        );
    }
    for tick in 0..ticks {
        if pitch == Some(tick) {
            flight.steer(1., 0., 0.);
        }
        let before = flight.time;
        let start = Instant::now();
        flight.step(DT);
        let ms = start.elapsed().as_secs_f64() * 1000.;
        let work = flight.encounters;
        // An impact can end the tick early. All bodies must reach that instant.
        assert!(
            flight.time > before
                && flight.ships().all(|s| s.time == flight.time)
                && flight.debris().iter().all(|d| d.time == flight.time),
            "{mode} {value} tick {tick} from {before} to {} s {work:?}",
            flight.time
        );
        total += ms;
        if ms > peak {
            peak = ms;
            worst = tick;
        }
        if ms > DT * 1000. {
            slow += 1;
        }
        if trace {
            println!("{tick},{:016x}", digest(&flight));
            continue;
        }
        println!(
            "{tick},{:.9},{ms:.4},{},{},{},{},{},{},{},{},{},{:.3},{:.3},{:?}",
            flight.time,
            work.trials,
            work.refinements,
            work.casts,
            work.coupled_steps,
            work.batches,
            flight.debris().len(),
            flight.terrain().revision(),
            flight.collision_count,
            flight.parts_lost,
            flight.altitude(),
            flight.surface_velocity().len(),
            flight.status
        );
    }
    eprintln!(
        "{mode} {value} {ticks} simulated_s={:.9} total_ms={total:.3} peak_ms={peak:.3} worst_tick={worst} over_budget={slow}",
        flight.time - initial
    );
    Ok(())
}
