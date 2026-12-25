//! Deterministic Kestrel scene. Run `make headless` for the offline check.
use astral_explorers::{
    craft::Craft,
    flight::{Body, Flight, Status},
};

fn main() -> Result<(), &'static str> {
    let mut flight = Flight::try_new(&Craft::default())?;
    flight.set_autopilot(true);
    flight.launch();
    println!("scene=kestrel-v1 pilot=guided tick_hz=60 warp=1");
    let mut previous = None;
    for tick in 0..=60 * 60_000 {
        if tick != 0 {
            flight.step(1. / 60.);
        }
        let state = (flight.body, flight.stages().len(), flight.status);
        if previous != Some(state) {
            let (body, stages, status) = state;
            println!(
                "tick={tick} time_s={} body={body:?} stages={stages} status={status:?}",
                flight.time
            );
            previous = Some(state);
        }
        if flight.status != Status::Flying {
            println!(
                "touchdown_m_s={} fuel_fraction={} peak_g={}",
                flight.touchdown_speed,
                flight.fuel_fraction(),
                flight.peak_g
            );
            return if flight.body == Body::Moon
                && flight.status == Status::Landed
                && flight.touchdown_speed < 2.
                && flight.fuel_fraction() > 0.
            {
                Ok(())
            } else {
                Err("Kestrel did not land safely on the Moon with fuel remaining")
            };
        }
    }
    Err("Kestrel exceeded the mission tick budget")
}
