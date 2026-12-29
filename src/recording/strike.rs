//! Two copies of the stock lunar launcher, as in examples/saturn_crash.rs.
//! The first deck-settling tick belongs to setup, before control tick zero.
use super::{Body, Craft, Flight};
use crate::flight::{Site, Status};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StrikeSpeed {
    Mps500,
    Mps250,
}

impl StrikeSpeed {
    pub fn metres_per_second(self) -> u16 {
        match self {
            Self::Mps500 => 500,
            Self::Mps250 => 250,
        }
    }

    pub(super) fn place(self, sim: &mut Flight, craft: &Craft) -> Result<(), &'static str> {
        // Only the stock geometry has a verified one-metre nose gap.
        if *craft != Craft::lunar() {
            return Err("Saturn V impact requires the stock lunar craft");
        }
        sim.launch();
        sim.set_throttle(0.);
        sim.set_sas(false);
        sim.step(1. / 60.);
        if sim.status != Status::Landed {
            return Err("First Saturn V did not settle on the deck");
        }
        let up = sim.pos.normalized();
        let height = f64::from(craft.check().size.height());
        let id = sim.add_ship(craft, Site::Apron)?;
        sim.focus_ship(id)?;
        sim.nose_test();
        let nose = sim.center_altitude() - sim.altitude();
        sim.pos = up * (Body::Earth.radius() + height + nose + 1.);
        sim.vel = sim.body.surface_velocity(sim.pos) - up * f64::from(self.metres_per_second());
        Ok(())
    }
}
