//! Shared clamshell facets for drawing, picking, collision and mounting.
//! Angle zero is dorsal (+Z). The doors rotate around longitudinal rails.
use super::{Instance, Part};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy)]
pub struct BayPlate {
    pub center: [f32; 3],
    pub size: [f32; 3],
    pub angle: f32,
    pub door: bool,
    pub floor: bool,
}

impl Part {
    pub fn bay(self) -> bool {
        matches!(self, Self::ServiceBay | Self::CargoBay)
    }
}

impl Instance {
    pub fn bay_plates(self) -> impl Iterator<Item = BayPlate> {
        let r = 0.5 * self.width();
        let h = self.height();
        let gauge = (0.052 * r).min(0.085);
        let radius = r - 0.5 * gauge;
        const N: usize = 24;
        let step = TAU / N as f32;
        (0..N)
            .map(move |j| {
                let angle = (j as f32 + 0.5) * step - PI;
                let (s, c) = angle.sin_cos();
                let door = c > 0.;
                let swing = if door && self.deployed {
                    angle.signum() * 1.88
                } else {
                    0.
                };
                let (ds, dc) = swing.sin_cos();
                let hinge = radius * angle.signum();
                let (x, z) = (s * radius - hinge, c * radius);
                BayPlate {
                    center: [hinge + dc * x + ds * z, -0.5 * h, dc * z - ds * x],
                    size: [2. * radius * (0.5 * step).tan(), h, gauge],
                    angle: angle + swing,
                    door,
                    floor: false,
                }
            })
            .chain(std::iter::once(BayPlate {
                center: [0., -0.5 * h, -0.80 * r],
                size: [1.12 * r, h, 1.4 * gauge],
                angle: 0.,
                door: false,
                floor: true,
            }))
    }

    /// Anchors are stored relative to the body center, in millimetres.
    /// A moving door has no permanent load path to a child fitting.
    pub(super) fn fixed_bay_mount(self, local: [i32; 3]) -> bool {
        let [x, y, z] = local.map(|mm| mm as f32 * 0.001);
        self.bay_plates().filter(|p| !p.door).any(|p| {
            let dx = x - p.center[0];
            let dz = z - p.center[2];
            let (s, c) = p.angle.sin_cos();
            let [w, h, t] = p.size;
            let trim = 0.25 * t + 0.002;
            (c * dx - s * dz).abs() <= 0.5 * w + trim
                && y.abs() <= 0.5 * h + trim
                && (s * dx + c * dz).abs() <= 0.5 * t + trim
        })
    }

    /// Cargo counts as sheltered only when the actual transformed solid
    /// fits along the axis and inside the barrel. A protruding nose, fin
    /// or deployed array must still see the external flow.
    pub(crate) fn shelters(self, cargo: Instance) -> bool {
        if !self.part.bay() || self.deployed || self.index == cargo.index {
            return false;
        }
        super::clearance::inside_barrel(self, cargo)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::{Craft, Placement, Pose, Socket, Source};
    use crate::flight::{Flight, PartAction, Vec3};

    #[test]
    fn workshop_closes_and_deploys_in_orbit() {
        let design = include_str!("../../examples/workshop.craft").trim();
        let mut c = Craft::decode(design).unwrap();
        assert_eq!(c.encode(), design);
        let mut cfg = c.config(3).unwrap();
        cfg.deployed = false;
        c.set_config(3, cfg).unwrap();
        let mut f = Flight::try_new(&c).unwrap();
        f.orbit_test();
        let power = f.electricity().generation;
        assert!(power > 0.);
        assert!(f.command_part(3, PartAction::Deploy(true)));
        assert!(f.electricity().generation > power);
        assert!(f.command_part(10, PartAction::Deploy(false)));
        assert!(f.electricity().generation < power);
    }

    #[test]
    fn cargo_fittings_and_strut_feet_avoid_both_poses_of_the_doors() {
        for part in [Part::CargoBay, Part::ServiceBay] {
            let mut c = Craft::empty();
            c.insert(part, 0).unwrap();
            let mut bay = c.check().instances()[0];
            for open in [false, true] {
                bay.deployed = open;
                for plate in bay.bay_plates() {
                    let point = bay.point(plate.center);
                    let [x, y, z] = point.map(f64::from);
                    let point = Vec3::new(x, y, z);
                    assert_eq!(
                        Socket::pick(bay, point, Vec3::Z, false).is_some(),
                        !plate.door
                    );
                    assert_eq!(crate::craft::Strut::anchor(bay, point).is_ok(), !plate.door);
                }
            }
        }
    }

    #[test]
    fn cargo_inside_a_shut_bay_is_shielded_until_the_doors_open() {
        let mut c = Craft::empty();
        c.insert(Part::CargoBay, 0).unwrap();
        let bay = c.check().instances()[0];
        let socket = Socket::pick(
            bay,
            Vec3::new(0., -0.5 * f64::from(bay.height()), -0.95),
            Vec3::Z,
            false,
        )
        .unwrap();
        let (mut c, i) = c
            .placed(
                Source::New(Part::TileSolar),
                Placement::Skin {
                    host: 0,
                    socket,
                    copies: 1,
                    mirror: false,
                },
                false,
            )
            .unwrap();
        let r = c.check();
        assert!(bay.shelters(r.instances()[i]));
        let mut f = Flight::try_new(&c).unwrap();
        f.orbit_test();
        assert_eq!(f.electricity().generation, 0.);
        let slot = f.part_id(0).unwrap();
        assert!(f.command_part(slot, PartAction::Deploy(true)));
        assert!(!f.display_group().instances[0].shelters(r.instances()[i]));
        assert_eq!(
            f.electricity().generation,
            Part::TileSolar.spec().solar * f.solar_flux()
        );
        assert!(f.command_part(slot, PartAction::Deploy(false)));
        assert_eq!(f.electricity().generation, 0.);
        c.set_pose(
            i,
            Pose {
                offset: [0, 0, 250],
                ..Default::default()
            },
        )
        .unwrap();
        assert!(!bay.shelters(c.check().instances()[i]));
    }
}
