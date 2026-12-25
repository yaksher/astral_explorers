//! Full-scale lunar flight. Run `make headless` for the offline check.
use astral_explorers::{
    craft::Craft,
    flight::{Body, Flight, Status},
};

fn main() -> Result<(), &'static str> {
    let mut flight = Flight::try_new(&Craft::lunar())?;
    flight.set_autopilot(true);
    flight.launch();
    println!("scene=saturn-v pilot=guided tick_hz=60 warp=coasts");
    let mut previous = None;
    for tick in 0..=180_000 {
        if tick != 0 {
            let rate = flight.time_warp_limit().0;
            if rate > 1. {
                flight.time_warp_to(flight.time + rate / 60., rate);
            } else {
                flight.step(1. / 60.);
            }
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
                && flight.tilt() < 12.
                && flight.fuel_fraction() > 0.
            {
                Ok(())
            } else {
                Err("The lander did not land upright on the Moon with fuel remaining")
            };
        }
    }
    Err("Saturn exceeded the mission tick budget")
}
