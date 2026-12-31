//! Optional frozen, free-flight structural check. One solve for a selected
//! tunnel sample, independent of any lift, speed or optimization sweep.
use super::{Group, Loads, Report, Tunnel, Vec3};
use crate::{
    craft::{Craft, structure::Structure},
    flight::{AttachmentLoad, Deflection, Stress},
};
use std::sync::Arc;

pub struct FrameTest {
    frame: Structure,
    groups: Arc<Vec<Group>>,
    fuel: Vec<f64>,
    loads: Vec<Loads>,
    row: Option<usize>,
    stress: Stress,
    worst: Option<AttachmentLoad>,
}

impl FrameTest {
    /// Use the craft and checked report that were used to open the tunnel.
    pub fn new(craft: &Craft, report: &Report) -> Result<Self, &'static str> {
        let n = report
            .groups
            .last()
            .ok_or("The bay is empty")?
            .instances
            .len();
        Ok(Self {
            frame: Structure::new(craft, report),
            groups: Arc::clone(&report.groups),
            fuel: Vec::with_capacity(n),
            loads: Vec::with_capacity(n),
            row: None,
            stress: Stress::default(),
            worst: None,
        })
    }

    /// Solve reactions at the selected fuel fraction. No thrust, spin,
    /// ground support, vibration or elapsed time. Thus a subsequent test
    /// inherits neither damage nor permanent deformation from this one.
    pub fn sample(&mut self, tunnel: &Tunnel) -> Result<&Stress, &'static str> {
        if !Arc::ptr_eq(&self.groups, &tunnel.groups) {
            return Err("The wind test belongs to a different assembly");
        }
        let s = tunnel.sampled.as_ref().ok_or("Set a wind speed first")?;
        self.fuel.clear();
        self.fuel
            .extend(self.groups[s.row].stage.loads.iter().map(|kg| kg * s.fuel));
        // The flight solver replaces its input with the tree reactions.
        self.loads.clone_from(&tunnel.loads);
        self.stress = self
            .frame
            .update_row((s.row, &self.fuel), Vec3::ZERO, &mut self.loads, 0.);
        self.row = Some(s.row);
        self.worst = self
            .frame
            .reactions(s.row)
            .max_by(|a, b| a.utilization().total_cmp(&b.utilization()));
        Ok(&self.stress)
    }

    pub fn stress(&self) -> &Stress {
        &self.stress
    }

    pub fn worst(&self) -> Option<AttachmentLoad> {
        self.worst
    }

    /// Physical slot indices match Tunnel::sites() for this sample.
    pub fn deflection(&self, slot: usize) -> Option<Deflection> {
        self.frame.deflection(self.row?, slot)
    }
}

#[cfg(test)]
mod tests {
    use super::super::Wind;
    use super::*;

    #[test]
    fn t07_static_frame_reuses_air_loads_without_consuming_or_damaging_them() {
        let craft = Craft::default();
        let report = craft.check();
        let mut t = Tunnel::new(&report).unwrap();
        let mut frame = FrameTest::new(&craft, &report).unwrap();
        assert!(frame.sample(&t).is_err());
        assert!(frame.deflection(0).is_none());
        let row = report.groups.len() - 1;
        let w = Wind {
            mach: 10.,
            altitude: 0.,
            incidence: 0.35,
            fuel: 0.4,
            ..Wind::default()
        };
        t.sample(row, w).unwrap();
        let sites = |t: &Tunnel| {
            t.sites()
                .map(|s| (s.force, s.couple, s.watts))
                .collect::<Vec<_>>()
        };
        let before = sites(&t);
        let first = frame.sample(&t).unwrap().clone();
        let peak = frame.worst().unwrap();
        assert!(first.utilization > 1. && first.flex > 0., "{first:?}");
        assert!((first.utilization - peak.utilization()).abs() < 1e-7 * first.utilization);
        assert_eq!(first.damage, 0.);
        assert_eq!(before, sites(&t));
        let at_tip = frame.deflection(0).unwrap();
        for r in (0..=row).rev() {
            t.sample(
                r,
                Wind {
                    mach: 0.,
                    fuel: 0.,
                    ..w
                },
            )
            .unwrap();
            let stress = frame.sample(&t).unwrap();
            assert_eq!(
                (stress.utilization, stress.flex, stress.permanent),
                (0., 0., 0.)
            );
            assert_eq!(frame.deflection(0), Some(Deflection::default()));
            assert!(frame.deflection(t.sites().len()).is_none());
        }
        t.sample(row, w).unwrap();
        assert_eq!(frame.sample(&t).unwrap().flex, first.flex);
        assert_eq!(frame.deflection(0), Some(at_tip));
        let other = Tunnel::new(&craft.check()).unwrap();
        assert!(frame.sample(&other).is_err());
    }

    #[test]
    fn saturn_fin_roots_carry_a_correction_but_can_still_overload() {
        let craft = Craft::lunar();
        let report = craft.check();
        let mut tunnel = Tunnel::new(&report).unwrap();
        let mut frame = FrameTest::new(&craft, &report).unwrap();
        let row = report.groups.len() - 1;
        // The fins are mounted at 45°. Load one opposing pair directly.
        let [correction, turn, upset] = [5_f64, 10., 45.].map(|degrees| {
            let wind = Wind {
                mach: 1.5,
                altitude: 10_000.,
                roll: std::f64::consts::FRAC_PI_4,
                incidence: degrees.to_radians(),
                ..Wind::default()
            };
            tunnel.sample(row, wind).unwrap();
            frame.sample(&tunnel).unwrap();
            let peak = frame.worst().unwrap();
            assert!(report.instances()[peak.slots[1]].wing.is_some());
            eprintln!("{:.1}% of yield at {degrees}°", peak.utilization() * 100.);
            peak.utilization()
        });
        // At 42 kPa a small trim input is safe. A larger sustained turn
        // can yield the root, and a severe upset should exceed twice yield.
        assert!(correction < 1. && (1.0..1.5).contains(&turn) && upset > 2.);
    }

    #[test]
    fn t07_tunnel_frame_responds_to_gauge_at_same_dynamic_pressure() {
        let mut results = vec![];
        for gauge in [50, 200] {
            let craft = Craft::decode(&format!(
                "KSP19 0 0 ~0300a[0.04:1.9:5:M:{gauge}:75]~0301a[1.9:1.25:5:F:{gauge}:0]~01B9a"
            ))
            .unwrap();
            let report = craft.check();
            let mut t = Tunnel::new(&report).unwrap();
            let mut frame = FrameTest::new(&craft, &report).unwrap();
            let w = Wind {
                mach: 1.2,
                incidence: 0.14,
                ..Wind::default()
            };
            let r = t.sample(0, w).unwrap();
            let s = frame.sample(&t).unwrap();
            results.push((r, s.flex, s.utilization));
        }
        let [(thin, a, x), (thick, b, y)] = results[..] else {
            unreachable!()
        };
        assert_eq!(thin.pressure, thick.pressure);
        assert_eq!(thin.force, thick.force);
        assert!(thin.mass < thick.mass && a > b && x > y, "{results:?}");
    }

    #[test]
    fn t07_spear_wing_station_gauge_moves_the_limit_from_wall_to_fitting() {
        let [light, stock, heavy] = [50, 175, 200].map(|gauge| {
            let mut craft = Craft::decode(include_str!("../examples/sonic-jet.craft")).unwrap();
            let mut config = craft.config(3).unwrap();
            config.tank.as_mut().unwrap().frame_pct = gauge;
            craft.set_config(3, config).unwrap();
            let report = craft.check();
            let mut tunnel = Tunnel::new(&report).unwrap();
            let mut frame = FrameTest::new(&craft, &report).unwrap();
            [1.05, 2.].map(|mach| {
                let wind = Wind {
                    altitude: 10_000.,
                    incidence: 3_f64.to_radians(),
                    roll: std::f64::consts::FRAC_PI_2,
                    mach,
                    ..Wind::default()
                };
                let air = tunnel.sample(0, wind).unwrap();
                let flex = frame.sample(&tunnel).unwrap().flex;
                let peak = frame.worst().unwrap();
                if gauge != 50 {
                    // A symmetric wind load can put either wing first by roundoff.
                    // Check both fittings, including the side that lost the tie.
                    let pair = [6, 7].map(|slot| {
                        let root = frame
                            .frame
                            .reactions(0)
                            .find(|r| r.slots == [3, slot])
                            .unwrap();
                        assert!(report.instances()[slot].wing.is_some());
                        assert!(root.fitting_ratio > root.wall_ratio);
                        assert!(root.utilization() < 1.);
                        root.utilization()
                    });
                    eprintln!("Wing root utilization {pair:?}");
                    assert!((pair[0] - pair[1]).abs() < 1e-6);
                    assert!(matches!(peak.slots, [3, 6 | 7]));
                }
                eprintln!(
                    "Frame {gauge}% M{mach} {:.1} kg, {:.2} mm, {:.1}% yield at {:?}",
                    air.mass,
                    1000. * flex,
                    100. * peak.utilization(),
                    peak.slots
                );
                (air, flex, peak)
            })
        });
        // Changing only the central shell leaves the external shape intact.
        for i in 0..2 {
            let [(a, x, wall), (b, y, fitting), (c, z, reinforced)] =
                [light[i], stock[i], heavy[i]];
            assert_eq!(a.force, b.force);
            assert_eq!(b.force, c.force);
            assert!(a.mass < b.mass && b.mass < c.mass);
            assert!(x > y && y > z);
            assert!(wall.wall_ratio > wall.fitting_ratio);
            assert!(fitting.fitting_ratio > fitting.wall_ratio);
            assert!(fitting.utilization() < 1.);
            assert!((fitting.utilization() - reinforced.utilization()).abs() < 0.01);
        }
        assert!(light[0].2.utilization() < 1. && light[1].2.utilization() > 1.);
    }
}
