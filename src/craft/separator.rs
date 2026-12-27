//! One circular fitting on the discarded side of a vertical stage cut.
use super::{Hardware, Part, TankShape};
use std::ops::RangeInclusive;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SeparationRing {
    pub diameter_um: i32,
    pub charge_g: u16,
    pub reinforcement_pct: u8,
}

impl Default for SeparationRing {
    fn default() -> Self {
        Self {
            diameter_um: TankShape::micrometres(Part::StackSeparator.spec().width),
            charge_g: Self::STANDARD_CHARGE_G,
            reinforcement_pct: 100,
        }
    }
}

impl SeparationRing {
    const STANDARD_CHARGE_G: u16 = 20;
    pub const CHARGE_G: RangeInclusive<i32> = 0..=500;
    pub const REINFORCEMENT: RangeInclusive<i32> = 50..=200;

    pub(super) fn valid(self) -> bool {
        TankShape::DIAMETER.contains(&self.diameter_um)
            && Self::CHARGE_G.contains(&i32::from(self.charge_g))
            && Self::REINFORCEMENT.contains(&i32::from(self.reinforcement_pct))
    }

    pub fn diameter(self) -> f32 {
        TankShape::metres(self.diameter_um) as f32
    }

    pub(super) fn reinforcement(self) -> f64 {
        f64::from(self.reinforcement_pct) * 0.01
    }

    pub(crate) fn fit(self, hardware: &mut Hardware) {
        // Fixed-height band. The fittings follow circumference, as does
        // the load-bearing 65% of the shell, scaled by the chosen gauge.
        let width = self.diameter();
        let scale =
            f64::from(width) / f64::from(hardware.width) * (0.35 + 0.65 * self.reinforcement());
        let standard = f64::from(Self::STANDARD_CHARGE_G);
        let charge = f64::from(self.charge_g);
        hardware.dry = (hardware.dry - standard * 0.001) * scale + charge * 0.001;
        hardware.impact *= scale;
        hardware.mount_strength *= self.reinforcement() as f32;
        hardware.ejection_energy *= charge / standard;
        hardware.set_diameter(width);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::{Config, Craft, PartCategory, Placement, Source, parts};

    const RING: Part = Part::StackSeparator;

    #[test]
    fn stack_separator_fits_new_sockets_and_preserves_parked_settings() {
        assert!(parts().contains(&RING));
        assert_eq!(RING.category(), PartCategory::Coupling);
        assert!(RING.inline() && RING.stageable() && !RING.surface());
        let mut craft = Craft::empty();
        craft.insert(Part::FriendshipCommand, 0).unwrap();
        let node = Placement::Node {
            index: 0,
            top: false,
        };
        let (mut craft, index) = craft.placed(Source::New(RING), node, false).unwrap();
        let mut cfg = craft.config(index).unwrap();
        assert!(!cfg.crossfeed);
        assert_eq!(cfg.separator.unwrap().diameter_um, 1_905_000);
        cfg.separator = Some(SeparationRing {
            diameter_um: 2_500_000,
            charge_g: 75,
            reinforcement_pct: 150,
        });
        craft.set_config(index, cfg).unwrap();
        let report = craft.check();
        let ring = report.instances()[index];
        let hardware = ring.hardware();
        assert_eq!(
            [
                ring.width(),
                ring.wall_depth(),
                hardware.top_width,
                hardware.bottom_width
            ],
            [2.5; 4]
        );
        assert_eq!(ring.height(), RING.spec().height);
        assert_eq!(hardware.ejection_energy, 7500.);
        assert_eq!(hardware.mount_strength, 1.5);
        assert!((ring.dry() - (39.98 * 2. * 1.325 + 0.075)).abs() < 1e-10);
        assert!((report.mass - ring.dry() - report.instances()[0].dry()).abs() < 1e-8);
        let (mut parked, id) = Craft::empty().loose_part(RING).unwrap();
        parked.set_config(id, cfg).unwrap();
        assert_eq!(parked.floating_instances(0.)[0].width(), 2.5);
        let parked = Craft::decode(&parked.encode()).unwrap();
        let (attached, at) = parked
            .placed(Source::Existing(id), Placement::First, false)
            .unwrap();
        assert_eq!(attached.config(at), Some(cfg));
    }

    #[test]
    fn stack_separator_round_trips_staging_and_crossfeed_and_rejects_invalid_settings() {
        let mut craft = Craft::decode("KSP21 0 0 BaDa~0305a[0.432308:0:50]BaDa").unwrap();
        let mut tank = craft.config(3).unwrap();
        tank.oxidizer = 0;
        craft.set_config(3, tank).unwrap();
        assert_eq!(craft.check().groups[1].dv, 0.);
        let mut cfg = craft.config(2).unwrap();
        cfg.crossfeed = true;
        craft.set_config(2, cfg).unwrap();
        assert!(craft.check().groups[1].dv > 0.);
        let mut craft = craft.assign_stage(2, 0).unwrap();
        let text = craft.encode();
        assert!(text.starts_with("KSP21 ") && text.contains("~0305a[0.432308:0:50]"));
        assert_eq!(Craft::decode(&text).unwrap(), craft);
        for bad in [
            "",
            "[0.432308:0]",
            "[1:2:3:4]",
            "[1:501:100]",
            "[1:0:49]",
            "[1:0:201]",
            "[0.199999:1:100]",
            "[15.000001:1:100]",
            "[NaN:0:100]",
        ] {
            assert!(
                Craft::decode(&text.replace("[0.432308:0:50]", bad)).is_err(),
                "{bad}"
            );
        }
        assert!(Craft::decode(&text.replace("KSP21", "KSP20")).is_err());
        assert!(craft.set_config(0, Config::for_part(RING)).is_err());
        assert!(craft.set_config(2, Config::default()).is_err());
        cfg.separator.as_mut().unwrap().charge_g = 501;
        assert!(craft.set_config(2, cfg).is_err());
        assert_eq!(craft.encode(), text);
    }

    #[test]
    fn stack_separator_resize_rechecks_booster_clearance() {
        let mut craft =
            Craft::decode("KSP21 0 0 Ba~0305a[1.25:20:100]Fa 2,90,-150,2,0,0,Ga").unwrap();
        let original = craft.clone();
        let mut cfg = craft.config(1).unwrap();
        cfg.separator.as_mut().unwrap().diameter_um = 4_000_000;
        assert_eq!(craft.set_config(1, cfg), Err("Parts overlap"));
        assert_eq!(craft, original);
    }
}
