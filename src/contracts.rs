//! The optional solo flight log belongs to the world, never to a ship,
//! recording or manual save. Only a committed return can add a record.
use super::{Session, Start, invalid};
use astral_explorers::flight::{Body, Elements, Flight, Status};
use bincode::Options;
use serde::{Deserialize, Serialize};
use std::io;

pub(super) const MAX_BYTES: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) struct Receipt {
    pub craft: String,
    pub flights: u32,
    pub seconds: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
enum Miss {
    Wreck,
    Low,
    Unbound,
    Atmosphere,
    Escape,
    Landing,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub(crate) struct Log {
    records: [Option<Receipt>; 3],
    active: bool,
    attempts: u32,
    last: Option<Miss>,
}

impl Log {
    pub fn completed(&self) -> usize {
        self.records.iter().take_while(|r| r.is_some()).count()
    }

    pub fn receipt(&self, index: usize) -> Option<&Receipt> {
        self.records.get(index)?.as_ref()
    }

    pub fn active(&self) -> bool {
        self.active
    }

    pub fn attempts(&self) -> u32 {
        self.attempts
    }

    pub fn last_miss(&self) -> Option<&'static str> {
        Some(match self.last? {
            Miss::Wreck => "The craft crashed.",
            Miss::Low => "The craft was below 100 m or no longer airborne.",
            Miss::Unbound => "The craft was outside a bound Earth orbit.",
            Miss::Atmosphere => "Periapsis was too low.",
            Miss::Escape => "Apoapsis reached beyond Earth's sphere of influence.",
            Miss::Landing => "The craft had not landed on the Moon.",
        })
    }

    pub(super) fn accept(&mut self, index: usize) -> Result<(), &'static str> {
        if self.active || index >= self.records.len() || index != self.completed() {
            return Err("Choose the next available mission");
        }
        self.active = true;
        Ok(())
    }

    pub(super) fn eligible(&self, start: &Start) -> bool {
        self.active
            && match start {
                Start::Runway => true,
                Start::Pad | Start::Boarding => self.completed() > 0,
                _ => false,
            }
    }

    // Called on a private candidate, after receiving the suspended writer
    // checkpoint. Publication and poll are the only route back to the UI.
    pub(super) fn record(&mut self, session: &Session) -> io::Result<()> {
        let run = session.run();
        if !self.active || !run.suspended || session.practice_craft().is_some() {
            return Err(invalid());
        }
        let pilot = session.vessels().first().ok_or_else(invalid)?;
        let index = self.completed();
        self.attempts = self.attempts.saturating_add(1);
        self.last = assess(index, &run.sim).err();
        if self.last.is_none() {
            self.records[index] = Some(Receipt {
                craft: pilot.name.clone(),
                flights: self.attempts,
                seconds: (run.sim.time - pilot.launched).round() as u64,
            });
            self.active = false;
            self.attempts = 0;
        }
        Ok(())
    }

    pub(super) fn encode(&self) -> io::Result<Vec<u8>> {
        bincode::DefaultOptions::new()
            .with_limit(MAX_BYTES as u64)
            .serialize(self)
            .map_err(|_| invalid())
    }

    pub(super) fn decode(bytes: &[u8]) -> io::Result<Self> {
        let log: Self = bincode::DefaultOptions::new()
            .with_limit(MAX_BYTES as u64)
            .deserialize(bytes)
            .map_err(|_| invalid())?;
        let next = log.completed();
        if log.records[next..].iter().any(Option::is_some)
            || log.records.iter().flatten().any(|r| {
                r.flights == 0
                    || r.craft.trim().is_empty()
                    || r.craft.len() > 48
                    || !r
                        .craft
                        .bytes()
                        .all(|b| b.is_ascii() && !b.is_ascii_control())
            })
            || log.active && next == log.records.len()
            || !log.active && log.attempts != 0
            || (log.attempts > 0) != log.last.is_some()
            || !matches!(
                (next, log.last),
                (_, None)
                    | (_, Some(Miss::Wreck))
                    | (0, Some(Miss::Low))
                    | (1, Some(Miss::Unbound | Miss::Atmosphere | Miss::Escape))
                    | (2, Some(Miss::Landing))
            )
        {
            return Err(invalid());
        }
        Ok(log)
    }
}

fn assess(index: usize, f: &Flight) -> Result<(), Miss> {
    if f.status == Status::Crashed {
        return Err(Miss::Wreck);
    }
    match index {
        0 => (f.body == Body::Earth && f.status == Status::Flying && f.altitude() >= 100.)
            .then_some(())
            .ok_or(Miss::Low),
        1 if f.body == Body::Earth && f.status == Status::Flying => earth_orbit(f.orbit()),
        1 => Err(Miss::Unbound),
        2 => (f.body == Body::Moon && f.status == Status::Landed)
            .then_some(())
            .ok_or(Miss::Landing),
        _ => unreachable!(),
    }
}

fn earth_orbit(elements: Elements) -> Result<(), Miss> {
    let Some(apo) = elements.apoapsis.filter(|a| a.is_finite()) else {
        return Err(Miss::Unbound);
    };
    // Elements are altitudes. The SOI is a radius from the primary.
    if !elements.periapsis.is_finite() || elements.periapsis <= Body::Earth.atmosphere() {
        return Err(Miss::Atmosphere);
    }
    if apo >= Body::Earth.soi() - Body::Earth.radius() {
        return Err(Miss::Escape);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::{craft::Craft, pilot::Command};

    #[test]
    fn orbit_needs_both_strict_bounds_and_a_closed_conic() {
        let near = Body::Earth.atmosphere();
        let far = Body::Earth.soi() - Body::Earth.radius();
        let ellipse = |periapsis, apoapsis| Elements {
            periapsis,
            apoapsis,
            inclination: 0.,
            period: Some(6000.),
        };
        assert!(earth_orbit(ellipse(near + 1., Some(far - 1.))).is_ok());
        for bad in [
            ellipse(near, Some(far - 1.)),
            ellipse(near - 1., Some(far - 1.)),
            ellipse(near + 1., Some(far)),
            ellipse(near + 1., Some(far + 1.)),
            ellipse(near + 1., None),
            ellipse(f64::NAN, Some(far - 1.)),
            ellipse(near + 1., Some(f64::INFINITY)),
        ] {
            assert!(earth_orbit(bad).is_err());
        }
    }

    #[test]
    fn records_are_ordered_bounded_and_do_not_unlock_a_further_mission() {
        let receipt = Receipt {
            craft: "W".repeat(48),
            flights: u32::MAX,
            seconds: u64::MAX,
        };
        let mut log = Log::default();
        assert!(!log.eligible(&Start::Runway));
        log.accept(0).unwrap();
        assert!(log.eligible(&Start::Runway) && !log.eligible(&Start::Pad));
        log.records[1] = Some(receipt.clone());
        assert!(Log::decode(&log.encode().unwrap()).is_err());
        log.records[0] = Some(receipt.clone());
        assert!(log.eligible(&Start::Boarding) && log.eligible(&Start::Pad));
        assert!(!log.eligible(&Start::Orbit(Body::Moon)) && !log.eligible(&Start::Splash));
        log.records[2] = Some(receipt);
        assert!(Log::decode(&log.encode().unwrap()).is_err());
        log.active = false;
        assert!(log.accept(3).is_err());
        let mut bytes = log.encode().unwrap();
        assert_eq!(Log::decode(&bytes).unwrap(), log);
        bytes.push(0);
        assert!(Log::decode(&bytes).is_err());
    }

    #[test]
    fn moon_requires_a_landed_craft_and_wrecks_never_count() {
        let mut landed = Flight::try_new(&Craft::lunar()).unwrap();
        landed.status = Status::Landed;
        assert_eq!(assess(2, &landed), Err(Miss::Landing));
        landed.body = Body::Moon;
        assert!(assess(2, &landed).is_ok());
        landed.status = Status::Flying;
        assert_eq!(assess(2, &landed), Err(Miss::Landing));
        landed.status = Status::Crashed;
        for index in 0..3 {
            assert_eq!(assess(index, &landed), Err(Miss::Wreck));
        }
    }

    #[test]
    #[ignore = "guided Saturn V from Earth to the Moon"]
    fn guided_flight_reaches_both_space_goals_on_the_standard_route() {
        let mut flight = Flight::try_new(&Craft::lunar()).unwrap();
        flight.set_autopilot(true);
        flight.launch();
        let mut orbit = false;
        for _ in 0..180_000 {
            if !orbit && assess(1, &flight).is_ok() {
                println!("Earth orbit at {} s, {:?}", flight.time, flight.orbit());
                orbit = true;
            }
            if flight.status != Status::Flying {
                break;
            }
            let rate = flight.time_warp_limit().0;
            if rate > 1. {
                flight.time_warp_to(flight.time + rate / 60., rate);
            } else {
                flight.step(1. / 60.);
            }
        }
        assert!(orbit);
        assert_eq!(assess(2, &flight), Ok(()));
        println!("Moon landing at {} s", flight.time);
        let mut session = Session::new(Craft::lunar(), Start::Pad).unwrap();
        session.command(Command::Suspend(true));
        let mut run = session.run().clone();
        run.sim = flight;
        let mut log = Log::default();
        for i in 0..2 {
            log.records[i] = Some(Receipt {
                craft: "Prior".into(),
                flights: 1,
                seconds: 1,
            });
        }
        log.accept(2).unwrap();
        log.record(&session.preview(run)).unwrap();
        assert_eq!(log.completed(), 3);
        assert_eq!(Log::decode(&log.encode().unwrap()).unwrap(), log);
    }
}
