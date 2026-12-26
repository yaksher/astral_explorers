//! A neutral, nonrotating speed sweep used to rank airfoil edits.
//! Scratch storage belongs to one search. Nothing is cached in flight.
use super::{Airframe, Flow, Gear, Loads, Panel, Report, Vec3};
use crate::craft::{Airfoil, Craft, Instance};

/// Lift-to-drag evaluations at a fixed altitude and incidence. The wind
/// samples are immutable so an unchanged panel has the same force curve
/// across designs, even when surrounding hardware or the mass center moves.
pub struct LiftSweep {
    along: Vec3,
    up: Vec3,
    flows: Vec<Flow>,
    forces: Vec<Vec3>,
    wings: Vec<WingCurve>,
}

#[derive(Default)]
struct WingCurve {
    panel: Option<Panel>,
    forces: Vec<Vec3>,
}

impl WingCurve {
    fn sample(&mut self, panel: &Panel, flows: &[Flow]) -> bool {
        if self
            .panel
            .as_ref()
            .is_some_and(|old| panel.same_neutral_force(old))
        {
            return true;
        }
        self.panel = None;
        self.forces.clear();
        for &flow in flows {
            let mut loads = Loads::default();
            if panel.resolve(flow, Vec3::ZERO, &mut loads, None) {
                return false;
            }
            self.forces.push(loads.force);
        }
        self.panel = Some(*panel);
        true
    }
}

impl LiftSweep {
    pub(crate) fn prepare(along: Vec3, up: Vec3, flows: Vec<Flow>) -> Self {
        Self {
            along,
            up,
            forces: vec![Vec3::ZERO; flows.len()],
            flows,
            wings: Vec::new(),
        }
    }

    /// Mean L/D for the first activation with gear stowed. A stall or
    /// nonpositive lift or drag at any speed disqualifies the design.
    pub fn mean_lift_drag(&mut self, report: &Report) -> Option<f64> {
        // A first-row cut can make this different from the pad. Bake only
        // the row sampled by Wind, including its new area rule and wakes.
        let group = report.groups.last()?;
        self.score(&group.instances, &group.stage.loads)
    }

    /// Fit a sequence of sections on a private copy of one wing. Changing
    /// only the ordinates preserves the staging and propellant routing.
    /// Clearance validation supplies the placed and mirrored instances.
    pub fn section_scores<'a>(
        &'a mut self,
        craft: &Craft,
        index: usize,
    ) -> Result<impl FnMut(Airfoil) -> Option<f64> + 'a, &'static str> {
        let mut trial = craft.clone();
        let mut config = trial.config(index).ok_or("Missing wing")?;
        let mut wing = config.wing.ok_or("Missing wing")?;
        let report = craft.check();
        let group = report.groups.last().ok_or("The bay is empty")?;
        let loads = group.stage.loads.clone();
        let cut = report.pad.is_some();
        Ok(move |section| {
            wing.airfoil = Some(section);
            config.wing = Some(wing);
            let layout = trial.set_config_with_layout(index, config).ok()?;
            if !cut && let Some(parts) = layout {
                self.score(&parts, &loads)
            } else {
                // The first activation may discard a branch and expose
                // a new tail. Use the normal staging path for that case.
                self.mean_lift_drag(&trial.check())
            }
        })
    }

    fn score(&mut self, parts: &[Instance], loads: &[f64]) -> Option<f64> {
        let frame = Airframe::fragment(parts);
        let props = frame.moments(0, loads.iter().copied());
        let stack = &frame.stacks[0];
        self.wings
            .resize_with(stack.panels.len(), WingCurve::default);
        for (curve, panel) in self.wings.iter_mut().zip(&stack.panels) {
            if !curve.sample(panel, &self.flows) {
                return None;
            }
        }

        for (force, &flow) in self.forces.iter_mut().zip(&self.flows) {
            *force = frame.body_loads(props, Gear::Stowed, flow, None).force;
        }
        // Keep the same per-speed addition order as the full solver.
        for curve in &self.wings {
            for (force, &wing) in self.forces.iter_mut().zip(&curve.forces) {
                *force = *force + wing;
            }
        }
        let mut sum = 0.;
        for (&force, &flow) in self.forces.iter().zip(&self.flows) {
            let mut loads = Loads {
                force,
                ..Loads::default()
            };
            if let Some(tail) = &stack.fins {
                let member = stack.sites[tail.site].center - props.center;
                if tail.resolve(flow, props.center, member, &mut loads, None) != 0 {
                    return None;
                }
            }
            let drag = -loads.force.dot(self.along);
            let lift = loads.force.dot(self.up);
            if lift <= 0. || drag <= 0. {
                return None;
            }
            sum += lift / drag;
        }
        Some(sum / self.flows.len() as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flight::wind::{Tunnel, Wind};

    #[test]
    fn t07_section_trials_use_the_validated_layout_and_leave_the_craft_alone() {
        let make = || {
            LiftSweep::new(
                10_000.,
                4_f64.to_radians(),
                std::f64::consts::FRAC_PI_2,
                (1..=100).map(|i| f64::from(i) / 20.),
            )
            .unwrap()
        };
        let mut accepted = 0;
        for craft in [
            Craft::decode(include_str!("../examples/sonic-jet.craft")).unwrap(),
            Craft::decode(include_str!("../benchmarks/air/cambered-jet.craft")).unwrap(),
            Craft::decode(include_str!("../benchmarks/air/panel-stress.craft")).unwrap(),
            Craft::default().assign_stage(4, 2).unwrap(),
        ] {
            let before = craft.encode();
            let index = craft
                .check()
                .instances()
                .iter()
                .find(|p| p.wing.is_some())
                .unwrap()
                .index;
            let mut sweep = make();
            let mut score = sweep.section_scores(&craft, index).unwrap();
            let invalid = Airfoil {
                upper: [0; 5],
                ..Airfoil::THIN
            };
            for foil in [
                Airfoil::THIN,
                invalid,
                Airfoil::CAMBERED,
                Airfoil::SYMMETRIC,
                Airfoil::THIN,
            ] {
                let mut copy = craft.clone();
                let mut config = copy.config(index).unwrap();
                config.wing.as_mut().unwrap().airfoil = Some(foil);
                let expected = copy
                    .set_config(index, config)
                    .ok()
                    .and_then(|()| make().mean_lift_drag(&copy.check()));
                assert_eq!(score(foil), expected);
                accepted += usize::from(expected.is_some());
            }
            assert_eq!(craft.encode(), before);
        }
        assert!(accepted >= 4);
    }

    #[test]
    fn t07_lift_sweep_matches_full_tunnel_after_edits_and_cuts() {
        let speeds = [0.05, 0.65, 0.8, 1., 1.05, 1.2, 1.6, 2.5, 5.];
        let mut spear = Craft::decode(include_str!("../examples/sonic-jet.craft")).unwrap();
        let original = spear.check();
        let slot = original
            .instances()
            .iter()
            .find(|p| p.wing.is_some())
            .unwrap()
            .index;
        let mut config = spear.config(slot).unwrap();
        let wing = config.wing.as_mut().unwrap();
        let previous = wing.width();
        // Same clearance envelope, new camber and area distribution.
        wing.airfoil.as_mut().unwrap().lower[1] += 3;
        assert_eq!(wing.width(), previous);
        spear.set_config(slot, config).unwrap();
        let edited = spear.check();
        let stock = Craft::default().check();
        let cut = Craft::default().assign_stage(4, 2).unwrap().check();
        let stress = Craft::decode(include_str!("../benchmarks/air/panel-stress.craft"))
            .unwrap()
            .check();
        let mut changed = false;
        let mut stalled = false;
        for angle in [4_f64, 10., 24.] {
            for roll in [0., 0.7, std::f64::consts::FRAC_PI_2] {
                let w = Wind {
                    incidence: angle.to_radians(),
                    roll,
                    ..Wind::default()
                };
                let mut sweep = LiftSweep::new(w.altitude, w.incidence, w.roll, speeds).unwrap();
                for report in [
                    &original, &edited, &edited, &cut, &stock, &stress, &original,
                ] {
                    let row = report.groups.len() - 1;
                    let mut tunnel = Tunnel::new(report).unwrap();
                    let expected = speeds
                        .into_iter()
                        .try_fold(0., |sum, mach| {
                            let p = tunnel.sample(row, Wind { mach, ..w }).unwrap();
                            stalled |= p.stalled != 0;
                            (p.stalled == 0 && p.lift > 0. && p.drag > 0.)
                                .then(|| sum + p.lift / p.drag)
                        })
                        .map(|sum| sum / speeds.len() as f64);
                    assert_eq!(
                        sweep.mean_lift_drag(report),
                        expected,
                        "angle {angle}, roll {roll}"
                    );
                }
                if let (Some(a), Some(b)) = (
                    sweep.mean_lift_drag(&original),
                    sweep.mean_lift_drag(&edited),
                ) {
                    changed |= a != b;
                }
            }
        }
        assert!(changed && stalled);
    }
}
