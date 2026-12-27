//! A neutral, nonrotating speed sweep used to rank airfoil edits.
//! Scratch storage belongs to one search. Nothing is cached in flight.
use super::{Airframe, Flow, Gear, Loads, Panel, Properties, Report, Vec3, exposure, wave_drag};
use crate::craft::{Airfoil, Craft, Instance};

/// Lift-to-drag evaluations at a fixed altitude and incidence. The wind
/// samples are immutable so an unchanged panel has the same force curve
/// across designs, even when surrounding hardware or the mass center moves.
pub struct LiftSweep {
    along: Vec3,
    up: Vec3,
    flows: Vec<Flow>,
    pressure: Vec<[f64; 2]>,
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
        let pressure = flows
            .iter()
            .map(|flow| {
                let v2 = flow.velocity.dot(flow.velocity);
                let wave = wave_drag(v2.sqrt() * flow.inverse_sound);
                let scale = 0.5 * flow.density * v2 * wave / along.dot(along);
                [scale, scale * (wave - 1.)]
            })
            .collect();
        Self {
            along,
            up,
            pressure,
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
        self.score(&group.instances, &group.stage.loads, false)
    }

    /// Rank a sequence of sections on a private copy of one wing. Changing
    /// only the ordinates preserves the staging and propellant routing.
    /// Clearance validation supplies the placed and mirrored instances.
    /// Body pressures share a fixed-direction calculation, so roundoff can
    /// differ from the full tunnel. Confirm the winner in the tunnel.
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
                self.score(&parts, &loads, true)
            } else {
                // The first activation may discard a branch and expose
                // a new tail. Use the normal staging path for that case.
                self.mean_lift_drag(&trial.check())
            }
        })
    }

    fn body_curve(&mut self, frame: &Airframe, props: Properties, ranking: bool) {
        let stack = &frame.stacks[0];
        if !ranking || self.flows.len() < 4 || exposure::near_tangent(&stack.sides, self.along) {
            for (force, &flow) in self.forces.iter_mut().zip(&self.flows) {
                *force = frame
                    .body_loads(props, Gear::Stowed.into(), flow, None)
                    .force;
            }
            return;
        }

        // At zero spin the projected wakes depend only on direction.
        // Every body and shoulder force scales as q W, with one extra
        // axial term in q W (W - 1) from the area rule. W is the common
        // wave multiplier. Evaluate the first coefficient at q = W = 1.
        let unit = Flow {
            density: 2.,
            inverse_sound: 0.,
            velocity: self.along,
            ..self.flows[0]
        };
        let base = frame
            .body_loads(props, Gear::Stowed.into(), unit, None)
            .force;
        let mut rise = Vec3::ZERO;
        for site in &stack.sites {
            if !site.covered && site.profile.rise != 0. {
                let u = self.along.dot(site.axis);
                rise = rise - site.axis * (f64::from(site.profile.rise) * u * u.abs());
            }
        }
        for (force, &[q, extra]) in self.forces.iter_mut().zip(&self.pressure) {
            *force = base * q + rise * extra;
        }
    }

    fn score(&mut self, parts: &[Instance], loads: &[f64], ranking: bool) -> Option<f64> {
        let frame = Airframe::fragment(parts);
        let props = frame.moments(0, loads.iter().copied());
        let stack = &frame.stacks[0];
        let exposed = || {
            stack
                .panels
                .iter()
                .filter(|panel| !stack.sites[panel.site].covered)
        };
        let count = if stack.shell.is_some() {
            exposed().count()
        } else {
            stack.panels.len()
        };
        self.wings.resize_with(count, WingCurve::default);
        for (curve, panel) in self.wings.iter_mut().zip(exposed()) {
            if !curve.sample(panel, &self.flows) {
                return None;
            }
        }

        self.body_curve(&frame, props, ranking);
        // Keep the same per-speed wing order as the full solver.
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
            if let Some(tail) = &stack.fins
                && !stack.sites[tail.site].covered
            {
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
    fn t07_fixed_direction_pressure_tracks_direct_wakes_and_wave_drag() {
        let mut worst = 0_f64;
        let mut reduced = 0;
        for craft in [
            Craft::default(),
            Craft::decode(include_str!("../examples/sonic-jet.craft")).unwrap(),
            Craft::decode(include_str!("../examples/aileron-jet.craft")).unwrap(),
            Craft::decode(include_str!("../benchmarks/air/panel-stress.craft")).unwrap(),
        ] {
            for group in craft.check().groups.iter() {
                let frame = Airframe::fragment(&group.instances);
                let props = frame.moments(0, group.stage.loads.iter().copied());
                for angle in [-178_f64, -15., 0., 4., 8., 20., 90., 150.] {
                    for roll in [0., 0.7, std::f64::consts::FRAC_PI_2] {
                        let mut sweep = LiftSweep::new(
                            10_000.,
                            angle.to_radians(),
                            roll,
                            (1..=100).map(|i| f64::from(i) / 20.),
                        )
                        .unwrap();
                        let tangent = exposure::near_tangent(&frame.stacks[0].sides, sweep.along);
                        reduced += usize::from(!tangent);
                        sweep.body_curve(&frame, props, true);
                        for (force, &flow) in sweep.forces.iter().zip(&sweep.flows) {
                            let direct = frame
                                .body_loads(props, Gear::Stowed.into(), flow, None)
                                .force;
                            if tangent {
                                assert_eq!(*force, direct);
                            }
                            let q = 0.5 * flow.density * flow.velocity.dot(flow.velocity);
                            worst = worst.max((*force - direct).len() / q.max(direct.len()));
                        }
                    }
                }
            }
        }
        eprintln!("{reduced} reduced body curves, max normalized error {worst:e}");
        assert!(reduced > 48 && worst < 1e-12);
    }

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
                match (score(foil), expected) {
                    (Some(a), Some(b)) => assert!((a - b).abs() < 1e-11),
                    (a, b) => assert_eq!(a, b),
                }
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
