//! Assembly-time travel of the landing gear in one stage layout.
//! Use the same convex members and relative motion as flight.
//! A symmetry copy has its own slot even when it shares an edit ID.
use super::{Gear, LINK_ACCELERATION, LINK_SPEED, SECONDS};
use crate::{
    craft::{Craft, Report, structure::Structure},
    encounter::{self, Sweep},
    flight::{
        Vec3,
        contact::{Hull, Solid, WheelBay},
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
    /// Flight rows come first, followed by the optional pad layout.
    /// Return None for a missing row or one without deployable gear.
    pub fn check(craft: &Craft, report: &Report, row: usize) -> Option<Self> {
        let group = report.groups.iter().chain(report.pad.iter()).nth(row)?;
        let rings = group.instances.iter().filter(|v| v.part.gear()).count();
        let wheels = group
            .instances
            .iter()
            .filter(|v| v.part == crate::craft::Part::SwiftGear)
            .count();
        if rings + wheels == 0 {
            return None;
        }
        let hull = if wheels == 0 {
            Hull::new(&group.instances)
        } else {
            let layout = Structure::for_group(craft, report, group);
            Hull::linked(&group.instances, &layout, 0)
        };
        Some(Self {
            rings,
            wheels,
            travel: trace(&hull),
        })
    }
}

pub(super) fn trace(hull: &Hull) -> Travel {
    let mut first = Travel::Clear;
    for (i, a) in hull.solids().iter().enumerate() {
        let Some((origin, axis, radial)) = hull.gear_frame(a) else {
            if let Some(bay) = hull.wheel_bay(a) {
                first = wheel_travel(hull, i, bay, first);
                if first.until() == 0. {
                    return first;
                }
            }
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

impl WheelBay {
    // Along the normal the exposed portion stays between the bay mouth
    // and the deployed tip. Translation preserves tangential support.
    fn reach(&self, solid: &Solid, n: Vec3) -> f64 {
        let tangent = n - self.out * n.dot(self.out);
        let side = solid.piece.support(tangent.normalized()) - self.mouth;
        let tip = solid.piece.support(self.out) - self.mouth;
        side.dot(tangent) + tip.dot(self.out).max(0.) * n.dot(self.out).max(0.)
    }
}

fn wheel_travel(hull: &Hull, i: usize, bay: WheelBay, mut first: Travel) -> Travel {
    let a = &hull.solids()[i];
    let (center, r) = a.piece.bounds();
    for (j, b) in hull.solids().iter().enumerate() {
        if a.slot == b.slot || bay.host == Some(b.slot) {
            continue;
        }
        // Test two moving cartridges once. The ring loop tests wheels
        // against swinging legs in either slot order.
        if b.leg() && j < i {
            continue;
        }
        let (other, s) = b.piece.bounds();
        let d = center - other;
        let travel = Gear::WHEEL_STROKE * if b.leg() { 2. } else { 1. };
        if d.dot(d) > (r + s + travel + 1e-6).powi(2) {
            continue;
        }
        if b.leg() {
            let Some(peer) = hull.wheel_bay(b) else {
                continue;
            };
            // Folded cartridges can share the fuselage. A plane between
            // diverging axes can separate the exterior sweeps even if the
            // two mounts are staggered along the fuselage.
            let offset = peer.mouth - bay.mouth;
            let separate =
                |n: Vec3| offset.dot(n) > bay.reach(a, n) + peer.reach(b, n * -1.) + 1e-6;
            if separate((peer.out - bay.out).normalized()) || separate(offset.normalized()) {
                continue;
            }
        }
        if let Some(event) = pair(hull, a, b, first.until()) {
            first = event;
            if first.until() == 0. {
                break;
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
fn swift_gear_external_tank_stops_the_tyre_in_mid_stroke() {
    use crate::{craft::Pose, flight::Flight};
    // The side tank is below the axle line. Its upper edge is clear of
    // the strut, but the rolling shoulder sweeps across it on deployment.
    let mut craft = Craft::decode(include_str!("../examples/wheel-fit.craft")).unwrap();
    let r = craft.check();
    let check = Clearance::check(&craft, &r, 0).unwrap();
    assert_eq!((check.rings, check.wheels), (0, 1));
    let Travel::Contact {
        seconds,
        slots,
        point,
    } = check.travel
    else {
        panic!("missed the tank {check:?}")
    };
    assert_eq!(slots, [3, 4]);
    // At first touch the near edge of the flat top lies on a circle
    // of radius 265 mm about the hub. The tank is mounted 55 cm lower,
    // raised by 27 cm and moved 26 cm out from the bay. Both ends clear.
    let dy = 0.55 - 0.27 - 0.125;
    let reach = (0.265_f64.powi(2) - dy * dy).sqrt();
    let hub = 1.15 - 0.265;
    let movement = 0.26 - reach - (hub - 1.19);
    assert!(movement > 0. && 0.26 + 0.20 < hub - reach);
    let t = seconds / 2.4;
    assert!((t * t * (3. - 2. * t) * 1.19 - movement).abs() < 1e-6);
    assert!((point.y + 2.45 + dy).abs() < 1e-6);
    assert!(matches!(
        Flight::runway(&craft),
        Err("Landing gear cannot fully extend for runway start")
    ));
    let mut f = Flight::try_new(&craft).unwrap();
    f.toggle_gear();
    f.step(SECONDS);
    let stop = f.gear();
    assert!(stop.blocked());
    assert!((stop.fraction() - movement / 1.19).abs() < 1e-6);
    // A restored hull has to recover the same limit without its cache.
    let mut copy: Flight = bincode::deserialize(&bincode::serialize(&f).unwrap()).unwrap();
    copy.toggle_gear();
    copy.step(SECONDS);
    assert_eq!(copy.gear(), Gear::Stowed);
    copy.toggle_gear();
    copy.step(SECONDS);
    assert_eq!(copy.gear(), stop);
    craft
        .set_pose(
            4,
            Pose {
                offset: [0, 27, 140],
                ..Pose::default()
            },
        )
        .unwrap();
    let clear = Clearance::check(&craft, &craft.check(), 0).unwrap();
    assert!(matches!(clear.travel, Travel::Clear));
}

#[test]
fn swift_wheel_stop_follows_the_stage_layout() {
    use crate::flight::Flight;
    // Lift the outboard tank on the lower stage through the wheel path.
    // It has the same position as wheel-fit while both stages are present.
    let c = Craft::decode(concat!(
        "KSP15 0 AaBaDaEaBaDa 1,0,0,1,0,0,~0303a",
        " 4,0,55,1,0,0,Ba[0.2:0.2:0.25:M];7,-1,0,297,26,0,0,0"
    ))
    .unwrap();
    let r = c.check();
    let Travel::Contact { seconds, slots, .. } = Clearance::check(&c, &r, 1).unwrap().travel else {
        panic!("the lower tank must block travel before the cut");
    };
    assert_eq!(slots, [6, 7]);
    assert!((seconds - 0.86170444).abs() < 1e-6);
    assert!(matches!(
        Clearance::check(&c, &r, 0).unwrap().travel,
        Travel::Clear
    ));
    let mut flight = Flight::try_new(&c).unwrap();
    flight.toggle_gear();
    flight.step(SECONDS);
    assert!(flight.gear().blocked());
    flight.orbit_test();
    assert!(flight.stage());
    assert!(flight.gear().moving());
}

#[test]
fn swift_wheels_diverging_from_a_shared_bay_clear_the_whole_stroke() {
    // Each mount is at least 625 mm from the axis. At the mouth,
    // even the inner shoulder is on its own side of the bisector.
    // The margin only grows as the wheels emerge. Offsetting one
    // wheel along the host cannot change this separation.
    for angle in 29..=70 {
        let half = (angle as f64).to_radians() * 0.5;
        assert!(0.625 * half.sin() > 0.090 * half.cos());
        for station in (0..=55).step_by(2) {
            let design =
                format!("KSP7 0 AaBaDa 1,0,0,1,0,0,~0303a 1,{angle},{station},1,0,0,~0303a");
            let c = Craft::decode(&design).unwrap();
            let travel = Clearance::check(&c, &c.check(), 0).unwrap().travel;
            assert!(matches!(travel, Travel::Clear), "{design} {travel:?}");
        }
    }
}

#[test]
fn swift_wheels_on_mirrored_tanks_use_their_own_mounts() {
    use crate::{craft::Pose, flight::Flight};
    let mut c = Craft::decode(concat!(
        "KSP15 0 AaBaDa 1,90,0,m2,0,0,Ba 3,0,0,m2,0,0,~0303a",
        " 1,0,55,1,0,0,Ba[0.2:0.2:0.25:M]"
    ))
    .unwrap();
    let r = c.check();
    let check = Clearance::check(&c, &r, 0).unwrap();
    assert_eq!(check.wheels, 2);
    assert!(matches!(check.travel, Travel::Clear), "{check:?}");
    // The small tank belongs to the central stack. Move it into the
    // path of each wheel in turn without changing the attachment tree.
    for (x, wheel) in [(225, 5), (-225, 6)] {
        c.set_pose(
            5,
            Pose {
                offset: [x, 27, -74],
                ..Pose::default()
            },
        )
        .unwrap();
        let r = c.check();
        let travel = Clearance::check(&c, &r, 0).unwrap().travel;
        let Travel::Contact { seconds, slots, .. } = travel else {
            panic!("missed wheel {wheel} {travel:?}");
        };
        assert_eq!(slots, [wheel, 7]);
        let mut flight = Flight::try_new(&c).unwrap();
        flight.toggle_gear();
        flight.step(SECONDS);
        assert!(flight.gear().blocked());
        assert!((flight.gear().fraction() - Gear::preview(seconds).fraction()).abs() < 1e-6);
    }
}

#[test]
fn swift_wheels_on_a_common_host_can_meet_outside_their_bays() {
    use crate::craft::Pose;
    // Turn two separate wall mounts toward one another, two metres
    // beside the host. Both treads emerge at the same time.
    let mut c = Craft::decode("KSP7 0 AaBaDa 1,0,0,1,0,0,~0303a 1,180,0,1,0,0,~0303a").unwrap();
    for (i, x) in [(3, 200), (4, -200)] {
        c.set_pose(
            i,
            Pose {
                offset: [x, 0, 15],
                rotation: [0, 180, 0],
            },
        )
        .unwrap();
    }
    let report = c.check();
    let travel = Clearance::check(&c, &report, 0).unwrap().travel;
    let Travel::Contact {
        seconds,
        slots,
        point,
    } = travel
    else {
        panic!("missed opposing wheels {travel:?}");
    };
    assert_eq!(slots, [3, 4]);
    let center = f64::from(report.instances()[3].center()[2]);
    let advance = 1.19 * Gear::preview(seconds).fraction();
    assert!((advance - (center + 1.19 - 1.15 * 0.5)).abs() < 1e-6);
    assert!(point.z.abs() < 1e-6);
}

#[test]
fn swift_tyre_meets_a_swinging_leg_at_the_same_instant() {
    // At 45° a leg swings down past the extending wheel. At 0° the
    // same wheel passes through the gap between two legs.
    for angle in [0, 45] {
        let c = Craft::decode(&format!("KSP7 0 AaCaBaDa 2,{angle},0,1,0,0,~0303a")).unwrap();
        let r = c.check();
        let check = Clearance::check(&c, &r, 0).unwrap();
        assert_eq!((check.rings, check.wheels), (1, 1));
        if angle == 0 {
            assert!(matches!(check.travel, Travel::Clear));
            continue;
        }
        let Travel::Contact {
            seconds,
            slots,
            point,
        } = check.travel
        else {
            panic!("missed the moving tyre {check:?}");
        };
        assert_eq!(slots, [1, 4]);
        // Independently place the hub from the mount on the diagonal.
        // The leg must touch the 265 mm tread at this time, with neither
        // mechanism frozen at the folded or fully extended pose.
        assert!((seconds - 1.91806819).abs() < 1e-6);
        let t = seconds / 2.4;
        let hub = 1.21 + 1.15 * 0.5 - 0.265 - 1.19 * (1. - t * t * (3. - 2. * t));
        let radius = point.x.hypot(point.z);
        assert!(((radius - hub).hypot(point.y + 2.8) - 0.265).abs() < 1e-6);
    }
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
    let read = |row| Clearance::check(&c, &r, row).unwrap().travel;
    let Travel::Contact {
        seconds,
        slots,
        point,
    } = read(1)
    else {
        panic!("missed the top of the tank")
    };
    assert_eq!(slots, [1, 5]);
    assert!((seconds - 1.42142147).abs() < 1e-6);
    assert!((point.y + 1.95).abs() < 1e-6);
    assert!((Gear::preview(seconds).pose().depth + 0.07 - 0.35).abs() < 1e-6);
    assert!(matches!(read(0), Travel::Clear));
    c.set_pose(5, moved(310)).unwrap();
    assert!(matches!(
        Clearance::check(&c, &c.check(), 1).unwrap().travel,
        Travel::Clear
    ));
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
    let check = |index| Clearance::check(&craft, &report, index).unwrap().travel;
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
