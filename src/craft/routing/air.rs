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
    fixed: f64,
    granted: f64,
    peak: f64,
}

#[derive(Clone, Copy, Default)]
struct Share {
    fraction: f64,
    controlled: f64,
}

impl Flow {
    fn share(self) -> Share {
        if self.captured == 0. || self.fixed + self.granted == 0. {
            return Share::default();
        }
        // The mixer already bounded each grant by the share at full
        // demand. Recover the upstream inlet requests before applying
        // the common fraction s. In saturation C = s (M + Q/s), where
        // M is fixed demand and Q the sum of metered grants in kg/s.
        // During a transient no port can request more than its physical
        // limit, even when the previous drive is higher than the grant.
        let divisor = if self.fixed > 0. && self.granted > 0. {
            ((self.captured - self.granted) / self.fixed)
                .max(self.peak)
                .min(1.)
        } else {
            1.
        };
        let requested = self.fixed + self.granted / divisor;
        let fraction = (self.captured / requested).min(1.);
        Share {
            fraction,
            controlled: (fraction / divisor).min(1.),
        }
    }
}

pub(super) struct Allocation([Share; 3]);

impl Allocation {
    /// The caller already accounts for fuel, valve, spool and motor health
    /// in each normalized request. Only inlet health scales capture here.
    pub(super) fn new<'a>(
        atm: f64,
        air: Option<InletAir>,
        controlled_row: Option<usize>,
        sites: impl Iterator<Item = (&'a Site, f64)>,
    ) -> Self {
        // No oxygen. Skip even the caller's fuel and spool lookups.
        if air.is_none() {
            return Self([Share::default(); 3]);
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
                let demand = request * site.spec.air_demand(atm, air, site.axis);
                if let Some(row) = controlled_row
                    && site.role.reaction()
                {
                    flow.granted += demand;
                    flow.peak = flow.peak.max(request / (site.limit(row) / site.rated));
                } else {
                    flow.fixed += demand;
                }
            }
        }
        // With one fraction per class, partial commands and dissimilar
        // engines all get the same proportion of the kg/s they asked for.
        Self(flows.map(Flow::share))
    }

    /// Motors with an integral intake do not draw from these pools.
    pub(super) fn fraction(&self, site: &Site) -> f64 {
        site.spec
            .air_class()
            .map_or(1., |class| self.0[pool(class)].fraction)
    }

    /// Apply the common fraction to the inferred inlet request while
    /// keeping the engine's command, fuel meter and saved valve unchanged.
    pub(super) fn capacity(&self, site: &Site) -> f64 {
        site.spec.air_class().map_or(1., |class| {
            let share = self.0[pool(class)];
            if site.role.reaction() {
                share.controlled
            } else {
                share.fraction
            }
        })
    }
}
