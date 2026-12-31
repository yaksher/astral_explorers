//! Inlet air is an instantaneous flow, never a tank or a fuel connection.
//! A schedule supplies each attached site once, in physical inventory order.
use super::{InletAir, Site};
use crate::craft::catalog::AirClass;

#[cfg(test)]
mod tests;

fn pool(class: AirClass) -> usize {
    match class {
        AirClass::Turbine => 0,
        AirClass::Ramjet => 1,
        AirClass::Scramjet => 2,
    }
}

#[derive(Clone, Copy, Default)]
struct Flow {
    captured: f64,
    requested: f64,
}

pub(super) struct Allocation([f64; 3]);

impl Allocation {
    /// The caller already accounts for fuel, valve, spool and motor health
    /// in each normalized request. Only inlet health scales capture here.
    pub(super) fn new<'a>(
        atm: f64,
        air: Option<InletAir>,
        sites: impl Iterator<Item = (&'a Site, f64)>,
    ) -> Self {
        // No oxygen. Skip even the caller's fuel and spool lookups.
        if air.is_none() {
            return Self([0.; 3]);
        }
        let mut flows = [Flow::default(); 3];
        for (site, request) in sites {
            let Some(class) = site.spec.air_class() else {
                continue;
            };
            if !site.open() || site.loss >= 100 {
                continue;
            }
            let flow = &mut flows[pool(class)];
            if site.spec.intake_kg_s > 0. {
                let health = 1. - 0.01 * f64::from(site.loss);
                flow.captured += health * site.spec.air_capture(atm, air, site.axis);
            } else if request > 0. {
                flow.requested += request * site.spec.air_demand(atm, air, site.axis);
            }
        }
        // With one fraction per class, partial commands and dissimilar
        // engines all get the same proportion of the kg/s they asked for.
        Self(flows.map(|flow| {
            if flow.requested > 0. {
                (flow.captured / flow.requested).min(1.)
            } else {
                0.
            }
        }))
    }

    /// Motors with an integral intake do not draw from these pools.
    pub(super) fn fraction(&self, site: &Site) -> f64 {
        site.spec
            .air_class()
            .map_or(1., |class| self.0[pool(class)])
    }
}
