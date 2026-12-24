//! Inspection of permanent actuator travel and the first consequence
//! of holding the wet, static ignition loads. No simulation state is
//! changed here. Each edit produces at most one local forecast.
use super::{AttachmentLoad, Deflection, Joint, Limits, Loads, Set};

/// At twice the yield load the whole damage allowance lasts 350 ms.
pub(super) const OVERLOAD_SECONDS: f64 = 0.35;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Actuator {
    Passive,
    /// Additional permanent travel to the latch, in metres.
    Margin(f64),
    Jammed,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Loss {
    Jam,
    Break,
}

#[derive(Debug, Clone, Copy)]
pub struct IgnitionLimit {
    pub index: usize,
    pub loss: Loss,
    pub seconds: f64,
}

impl Limits {
    /// First exit from the total travel limit under constant plastic
    /// drift. Solve |u + v t|² = R² in the same six-dimensional metric
    /// as rupture. Rationalize the small root near the outer surface.
    fn fracture_time(self, u: Deflection, v: Deflection) -> f64 {
        let ur = u.rotation * self.lever;
        let vr = v.rotation * self.lever;
        let c = self.fracture.powi(2) - (u.translation.dot(u.translation) + ur.dot(ur));
        if c <= 0. {
            return 0.;
        }
        let a = v.translation.dot(v.translation) + vr.dot(vr);
        if a == 0. {
            return f64::INFINITY;
        }
        let b = u.translation.dot(v.translation) + ur.dot(vr);
        let d = (b * b + a * c).sqrt();
        if b >= 0. { c / (d + b) } else { (d - b) / a }
    }
}

impl Joint {
    pub(super) fn actuator(&self) -> bool {
        self.strut_length == 0. && (self.part.gear() || self.part.spec().thrust > 0.)
    }

    /// Estimate only to the first change of source or structure.
    /// Until then hold the initial wrench fixed, including at a weld.
    pub(super) fn ignition_limit(
        &self,
        index: usize,
        load: &AttachmentLoad,
    ) -> Option<IgnitionLimit> {
        let ratio = load.utilization();
        if load.damage >= 1. {
            return Some(IgnitionLimit {
                index,
                seconds: 0.,
                loss: Loss::Break,
            });
        }
        if ratio <= 1. {
            return None;
        }
        let wrench = Loads {
            force: load.force,
            torque: load.torque,
        };
        let wall = self.shell.displacement(wrench);
        let elastic = self.flexibility.displacement(wrench);
        // With a fixed wrench, both plastic flows are linear in time.
        // Reuse the actual material law to find the rate per second.
        let mut plastic = Set::default();
        plastic.advance(
            wrench,
            elastic - wall,
            wall,
            [load.fitting_ratio, load.wall_ratio],
            1.,
            None,
        );
        let rate = plastic.rest();
        let damage_time = OVERLOAD_SECONDS / (ratio - 1.).powi(2);
        let mut limits = self.limits;
        limits.fracture += self.mount_crush;
        let mut rupture = damage_time
            .min(limits.fracture_time(self.fold_travel(elastic), self.fold_travel(rate)));
        if self.mount_crush > 0. {
            let gap = self.limits.fracture - self.normal.dot(elastic.translation);
            let speed = self.normal.dot(rate.translation);
            if gap <= 0. {
                rupture = 0.;
            } else if speed > 0. {
                rupture = rupture.min(gap / speed);
            }
        }
        if self.actuator() {
            let speed = self.limits.travel(rate);
            if speed > 0. {
                let jam = self.limits.jam / speed;
                if jam < rupture {
                    return Some(IgnitionLimit {
                        index,
                        seconds: jam,
                        loss: Loss::Jam,
                    });
                }
            }
        }
        Some(IgnitionLimit {
            index,
            seconds: rupture,
            loss: Loss::Break,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        craft::{Craft, structure::Structure},
        flight::Vec3,
    };

    #[test]
    fn fixed_ignition_loads_reach_the_predicted_latch_or_break_first() {
        for (design, expected, seconds) in [
            ("KSP7 0 AaFaFaFaHa 3,90,0,1,0,0,FaHa", Loss::Break, 14.6770),
            // Two boosters overload the 1.25 m gear ring slowly enough
            // for its actuator to jam before the mount ruptures.
            (
                "KSP7 0 AaFaFaFaFaFaFaFaFaFaCaFaHa 11,90,0,2,0,0,Ga",
                Loss::Jam,
                1.38085,
            ),
        ] {
            let craft = Craft::decode(design).unwrap();
            let preview = craft.ignition_loads();
            let first = preview.first.unwrap();
            assert_eq!(first.loss, expected);
            assert!((first.seconds - seconds).abs() < 0.0001, "{first:?}");
            let report = craft.check();
            let mut frame = Structure::new(&craft, &report);
            let group = report.groups.last().unwrap();
            let loads: Vec<_> = (0..group.instances.len())
                .map(|i| Loads {
                    force: Vec3::Y * group.stage.engine_output(i, 1.),
                    ..Loads::default()
                })
                .collect();
            // These two assemblies have upright motors, no loops and
            // no closing wall contacts. Hold fuel and attitude fixed.
            for step in 0..2 {
                let mut input = loads.clone();
                let t = if step == 0 {
                    first.seconds - 1e-5
                } else {
                    2e-5
                };
                let stress = frame.update(
                    std::slice::from_ref(&group.stage),
                    Vec3::ZERO,
                    &mut input,
                    t,
                );
                assert_eq!(stress.wall_force, 0.);
                let load = frame.reactions(0).nth(first.index).unwrap();
                let latch = load.actuator == Actuator::Jammed;
                let broken = load.damage == 1.;
                eprintln!(
                    "{expected:?} at {:.6} s, step {step}, actuator {:?}, damage {:.8}",
                    first.seconds, load.actuator, load.damage
                );
                assert_eq!(latch, step == 1 && expected == Loss::Jam);
                assert_eq!(broken, step == 1 && expected == Loss::Break);
                assert_eq!(!stress.seized.is_empty(), latch);
                assert_eq!(stress.damage == 1., broken);
            }
        }
    }
}
