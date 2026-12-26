//! Assembly-time travel of all gear rings in one stage layout.
//! Use the same convex members and relative hinge motion as flight.
//! A symmetry copy has its own slot even when it shares an edit ID.
use super::{Gear, LINK_ACCELERATION, LINK_SPEED, SECONDS};
use crate::{
    craft::Group,
    encounter::{self, Sweep},
    flight::{
        Vec3,
        contact::{Hull, Solid},
    },
};

#[derive(Debug, Clone, Copy)]
pub struct Clearance {
    pub rings: usize,
    /// Recessed cartridges share the stroke. Their internal bays are assumed clear.
    pub wheels: usize,
    pub travel: Travel,
}

#[derive(Debug, Clone, Copy)]
pub enum Travel {
    Clear,
    /// First touch, relative to the craft's origin, in local metres.
    Contact {
        seconds: f64,
        slots: [usize; 2],
        point: Vec3,
    },
    /// The solver only certified the prefix. Never show this as clear.
    Unresolved {
        seconds: f64,
        slots: [usize; 2],
    },
}

impl Travel {
    pub fn until(self) -> f64 {
        match self {
            Self::Clear => SECONDS,
            Self::Contact { seconds, .. } | Self::Unresolved { seconds, .. } => seconds,
        }
    }
}

impl Gear {
    /// Free travel from stowed for inspection. The vehicle's command,
    /// damage and brake state are independent of the preview.
    pub fn preview(seconds: f64) -> Self {
        if seconds > 0. {
            Self::Stowed.reverse().after(seconds.min(SECONDS))
        } else {
            Self::Stowed
        }
    }
}

impl Clearance {
    /// Return None when this layout has no landing gear.
    pub fn check(group: &Group) -> Option<Self> {
        let rings = group.instances.iter().filter(|v| v.part.gear()).count();
        let wheels = group
            .instances
            .iter()
            .filter(|v| v.part == crate::craft::Part::SwiftGear)
            .count();
        if rings + wheels == 0 {
            return None;
        }
        Some(Self {
            rings,
            wheels,
            travel: if rings == 0 {
                Travel::Clear
            } else {
                trace(&Hull::new(&group.instances))
            },
        })
    }
}

pub(super) fn trace(hull: &Hull) -> Travel {
    let mut first = Travel::Clear;
    for (i, a) in hull.solids().iter().enumerate() {
        let Some((origin, axis, radial)) = hull.gear_frame(a) else {
            continue;
        };
        let dims = hull.linkage(a.slot);
        for (j, b) in hull.solids().iter().enumerate() {
            // The strut, bearing and shoe are one mechanism. Other
            // moving rings need only one simultaneous pair query.
            let peer_frame = hull.gear_frame(b);
            if a.slot == b.slot || (j < i && peer_frame.is_some()) {
                continue;
            }
            if let Some((center, other, _)) = peer_frame {
                let d = center - origin;
                let peer = hull.linkage(b.slot);
                if d.dot(d) > (dims.swing_radius + peer.swing_radius).powi(2) {
                    continue;
                }
                // All four links on each ring share one angle. At
                // that angle every point lies between the hinge and
                // pin heights, within the 0.195 m shoe radius. Even
                // with 0.26 degrees of tilt the combined axial span
                // is < 1.515 + 2 * 0.195 + 2.26 * 0.0046 < 1.92 m.
                if dims.scale == 1.
                    && peer.scale == 1.
                    && axis.dot(other) > 0.99999
                    && d.dot(axis).abs() > 1.92
                {
                    continue;
                }
            } else if !b.leg() {
                let (center, radius) = b.piece.bounds();
                let d = center - origin;
                if d.dot(d) > (radius + dims.swing_radius).powi(2) {
                    continue;
                }
                // Test both the inner shoe edge and the root of the strut.
                if (b.piece.support(radial) - origin).dot(radial) < dims.inward_extent() - 0.01 {
                    continue;
                }
            }
            if let Some(event) = pair(hull, a, b, first.until()) {
                first = event;
                if first.until() == 0. {
                    return first;
                }
            }
        }
    }
    first
}

fn pair(hull: &Hull, a: &Solid, b: &Solid, until: f64) -> Option<Travel> {
    let slots = [a.slot, b.slot];
    let motion = hull.linkage(a.slot).scale
        + if b.leg() {
            hull.linkage(b.slot).scale
        } else {
            0.
        };
    let mut start = 0.;
    // A full stroke spans 144 flight ticks. For a nearly parallel
    // face the first search can exhaust its plane budget. Continue
    // from its certified frontier, without a blind forward step.
    for _ in 0..8 {
        let hit = encounter::articulated(
            Vec3::ZERO,
            until - start,
            motion * LINK_SPEED,
            motion * LINK_ACCELERATION,
            encounter::LINK_SKIN,
            |dt| {
                let gear = Gear::preview(start + dt);
                (
                    [hull.member_piece(a, gear), hull.member_piece(b, gear)],
                    Vec3::ZERO,
                )
            },
        );
        match hit {
            Sweep::Clear => return None,
            Sweep::Hit(h) => {
                return Some(Travel::Contact {
                    seconds: start + h.time,
                    slots,
                    point: h.arm_a,
                });
            }
            Sweep::Unresolved(dt) if start + dt > start => start += dt,
            Sweep::Unresolved(_) => break,
        }
    }
    Some(Travel::Unresolved {
        seconds: start,
        slots,
    })
}

#[test]
fn t02_tank_in_the_middle_of_the_swing_clears_after_staging() {
    use crate::craft::{Craft, Pose};
    // A tank on a radial separator. The closest wall is 1.765 m
    // from the axis. Both the stowed shoe and the deployed shoe
    // (outer edge at 1.59 m) clear it. The sweep reaches the top face.
    let mut c = Craft::decode("KSP7 0 AaCaBaDa 2,45,30,1,1,0,Ba").unwrap();
    let moved = |z| Pose {
        offset: [0, 30, z],
        ..Pose::default()
    };
    c.set_pose(5, moved(80)).unwrap();
    let r = c.check();
    let read = |g: &Group| Clearance::check(g).unwrap().travel;
    let Travel::Contact {
        seconds,
        slots,
        point,
    } = read(&r.groups[1])
    else {
        panic!("missed the top of the tank")
    };
    assert_eq!(slots, [1, 5]);
    assert!((seconds - 1.42142147).abs() < 1e-6);
    assert!((point.y + 1.95).abs() < 1e-6);
    assert!((Gear::preview(seconds).pose().depth + 0.07 - 0.35).abs() < 1e-6);
    assert!(matches!(read(&r.groups[0]), Travel::Clear));
    c.set_pose(5, moved(310)).unwrap();
    assert!(matches!(read(&c.check().groups[1]), Travel::Clear));
}

#[test]
fn eagle_gear_can_hit_a_tank_outside_the_deployed_footprint() {
    use crate::craft::{Craft, Part, Pose};
    let mut craft = Craft::decode("KSP7 0 Aa~02F7aBaDa 2,45,30,1,1,0,Ba").unwrap();
    // The inboard edge of this side tank is 5.165 m from the centre,
    // beyond both end stops. A long limb reaches out to 6 m in transit.
    craft
        .set_pose(
            5,
            Pose {
                offset: [0, 30, 420],
                ..Pose::default()
            },
        )
        .unwrap();
    let report = craft.check();
    let check = |index: usize| Clearance::check(&report.groups[index]).unwrap().travel;
    let Travel::Contact { seconds, slots, .. } = check(1) else {
        panic!("missed the outboard wall: {:?}", check(1))
    };
    assert_eq!(slots, [1, 5]);
    let dims = super::Linkage::for_part(Part::EagleLandingGear);
    for pose in [Gear::Stowed, Gear::Deployed] {
        assert!(dims.place(pose.pose()).radius + dims.sole_radius < 5.165);
    }
    assert!((dims.place(Gear::preview(seconds).pose()).depth + 0.07 - 0.35).abs() < 1e-5);
    assert!(matches!(check(0), Travel::Clear));
}

#[test]
fn gear_blocked_by_the_side_stage_can_reverse_and_push_it_away_after_release() {
    use crate::{craft::Craft, flight::Flight};
    let craft = Craft::decode(include_str!("../examples/gear-fit.craft")).unwrap();
    let mut f = Flight::try_new(&craft).unwrap();
    f.toggle_gear();
    f.step(3.);
    let stop = f.gear();
    let fraction = Gear::preview(1.42142147).fraction();
    assert!((stop.fraction() - fraction).abs() < 1e-6);
    assert!(stop.blocked() && !stop.requested() && !f.gear_jammed());
    assert_eq!(stop.pose().rate, 0.);
    f.orbit_test();
    f.step(2.);
    assert_eq!(f.gear(), stop);
    assert!(f.time_warp_limit().0 > 1.);
    f.toggle_gear();
    f.step(0.5);
    assert!(f.gear().fraction() < stop.fraction());
    f.toggle_gear();
    f.step(0.6);
    assert_eq!(f.gear(), stop);
    let t = f.time;
    assert!(f.stage());
    assert!(f.gear().moving() && f.gear().fraction() == stop.fraction());
    assert_eq!(f.debris().len(), 1);
    let start = (f.debris()[0].pos - f.pos).len();
    // The shoe is still touching the released object. Every tick
    // must consume its full interval, even at zero initial separation.
    for tick in 1..=120 {
        f.step(1. / 60.);
        assert!((f.time - t - f64::from(tick) / 60.).abs() < 1e-9);
    }
    assert_eq!(f.debris().len(), 1);
    assert_eq!(f.gear(), Gear::Deployed);
    assert!((f.debris()[0].pos - f.pos).len() > start);
}
