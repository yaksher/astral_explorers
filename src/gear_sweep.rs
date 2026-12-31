//! Landing gear travel in one stage layout, including powered poses.
//! Use the same convex members and relative motion as flight.
//! A symmetry copy has its own slot even when it shares an edit ID.
use super::{Gear, GearView, LINK_ACCELERATION, LINK_SPEED, SECONDS};
use crate::{
    airframe::Airframe,
    craft::{Craft, Group, Report, structure::Structure},
    encounter::{self, Piece, Sweep},
    flight::{
        PartPose, Vec3,
        contact::{Hull, SKIN, Solid, WheelBay},
    },
};

/// Unloaded, extended landing geometry for one stage. The editor checks
/// travel separately before offering this static, level-ground view.
pub struct GearFootprint {
    pub center: Vec3,
    pub mass: f64,
    /// Opposite gravity in assembly axes, including any runway seating pitch.
    pub up: Vec3,
    /// Slot, foot or tyre within that slot, and site in assembly metres.
    pub contacts: Vec<(usize, u8, Vec3)>,
    /// Lowest stations on gear above the plane, for hollow map markers only.
    pub raised: Vec<Vec3>,
    pub units: usize,
    /// Another part at or below the gear contact band.
    pub obstruction: Option<usize>,
}

impl GearFootprint {
    pub fn deployed(group: &Group, runway: bool, dry: bool) -> Option<Self> {
        let parts = &group.instances;
        let units = parts
            .iter()
            .map(|v| {
                let spec = v.part.spec();
                if v.part.gear() {
                    4
                } else if spec.runway_wheel {
                    1 + usize::from(spec.wheels().twin)
                } else {
                    0
                }
            })
            .sum();
        if units == 0 {
            return None;
        }
        // Use the flight first moments, including tapered tanks, wings,
        // propellers and fairings. A pad row can differ from ignition.
        let loads = (0..parts.len()).map(|i| {
            if dry {
                0.
            } else {
                group.stage.propellant_mass(i)
            }
        });
        let props = Airframe::fragment(parts).moments(0, loads);
        let hull = Hull::new(parts);
        let up = if runway {
            let (s, c) = hull.runway_pitch(props.center).sin_cos();
            Vec3::new(0., s, c)
        } else {
            Vec3::Y
        };
        let mut sites = Vec::new();
        let mut lowest = f64::INFINITY;
        let other = hull.deployed_sites(up, |slot, unit, at| {
            lowest = lowest.min(up.dot(at));
            sites.push((slot, unit, at));
        });
        let obstruction = other.filter(|&(_, h)| h <= lowest + SKIN);
        if let Some((_, height)) = obstruction {
            lowest = lowest.min(height);
        }
        // Hull emits one sole or tyre at a time. Keep its entire grounded
        // patch, or a single marker at its low point if it cannot bear load.
        let mut contacts = Vec::new();
        let mut raised = Vec::new();
        for unit in sites.chunk_by(|a, b| (a.0, a.1) == (b.0, b.1)) {
            let before = contacts.len();
            let mut low = unit[0].2;
            for &site in unit {
                let height = up.dot(site.2);
                if height <= lowest + SKIN {
                    contacts.push(site);
                } else if height < up.dot(low) {
                    low = site.2;
                }
            }
            if contacts.len() == before {
                raised.push(low);
            }
        }
        Some(Self {
            center: props.center,
            mass: props.mass,
            up,
            contacts,
            raised,
            units,
            obstruction: obstruction.map(|(slot, _)| slot),
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Clearance {
    pub rings: usize,
    /// Folding wheels share the stroke. Their internal bays are assumed clear.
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
            .filter(|v| v.part.retractable_wheel())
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
    StrokeSweep::new(hull, &[], 0., true).trace()
}

/// Actuators change the installed motion of a linkage. Elastic
/// deflections still belong to the individual contact solve. A
/// forecast and its source can share a shape with different rigs.
struct StrokeSweep<'a> {
    hull: &'a Hull,
    rig: &'a [PartPose],
    group: Option<(&'a [usize], GearView<'a>)>,
    from: f64,
    direction: f64,
    remaining: f64,
}

pub(super) fn stop(
    hull: &Hull,
    rig: &[PartPose],
    phase: f64,
    extending: bool,
    group: Option<(&[usize], GearView<'_>)>,
) -> f64 {
    let mut sweep = StrokeSweep::new(hull, rig, phase, extending);
    sweep.group = group;
    match sweep.trace() {
        Travel::Clear => {
            if extending {
                1.
            } else {
                0.
            }
        }
        hit => (phase + sweep.direction * hit.until() / SECONDS).clamp(0., 1.),
    }
}

impl<'a> StrokeSweep<'a> {
    fn new(hull: &'a Hull, rig: &'a [PartPose], phase: f64, extending: bool) -> Self {
        Self {
            hull,
            rig,
            group: None,
            from: phase * SECONDS,
            direction: if extending { 1. } else { -1. },
            remaining: (if extending { 1. - phase } else { phase }) * SECONDS,
        }
    }

    fn selected(&self, slot: usize) -> bool {
        self.group.is_none_or(|(slots, _)| slots.contains(&slot))
    }

    fn pose(&self, solid: &Solid) -> Option<PartPose> {
        if self.rig.is_empty() {
            return None;
        }
        let pose = self.rig[self.hull.id(solid.slot)];
        (pose != PartPose::IDENTITY).then_some(pose)
    }

    fn deployed(&self, solid: &Solid) -> Piece {
        self.pose(solid)
            .map_or(solid.piece, |p| solid.piece.deformed(p))
    }

    fn frame(&self, solid: &Solid) -> Option<(Vec3, Vec3, Vec3)> {
        let (origin, axis, radial) = self.hull.gear_frame(solid)?;
        Some(match self.pose(solid) {
            Some(p) => (p.point(origin), p.direction(axis), p.direction(radial)),
            None => (origin, axis, radial),
        })
    }

    fn bay(&self, solid: &Solid) -> Option<WheelBay> {
        let mut bay = self.hull.wheel_bay(solid)?;
        if let Some(p) = self.pose(solid) {
            bay.mouth = p.point(bay.mouth);
            bay.out = p.direction(bay.out);
        }
        Some(bay)
    }

    fn trace(&self) -> Travel {
        let hull = self.hull;
        let mut first = Travel::Clear;
        for (i, a) in hull.solids().iter().enumerate() {
            if !self.selected(a.slot) {
                continue;
            }
            let Some((origin, axis, radial)) = self.frame(a) else {
                if let Some(bay) = self.bay(a) {
                    first = self.wheel_travel(i, bay, first);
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
                let peer_frame = self.frame(b);
                if a.slot == b.slot || (j < i && peer_frame.is_some() && self.selected(b.slot)) {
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
                        && self.selected(b.slot)
                        && axis.dot(other) > 0.99999
                        && d.dot(axis).abs() > 1.92
                    {
                        continue;
                    }
                } else if !b.leg() {
                    let piece = self.deployed(b);
                    let (center, radius) = piece.bounds();
                    let d = center - origin;
                    if d.dot(d) > (radius + dims.swing_radius).powi(2) {
                        continue;
                    }
                    // Test both the inner shoe edge and the root of the strut.
                    if (piece.support(radial) - origin).dot(radial) < dims.inward_extent() - 0.01 {
                        continue;
                    }
                }
                if let Some(event) = self.pair(a, b, first.until()) {
                    first = event;
                    if first.until() == 0. {
                        return first;
                    }
                }
            }
        }
        first
    }

    fn wheel_travel(&self, i: usize, bay: WheelBay, mut first: Travel) -> Travel {
        let hull = self.hull;
        let a = &hull.solids()[i];
        let (center, r) = bay.envelope(self.deployed(a));
        for (j, b) in hull.solids().iter().enumerate() {
            if a.slot == b.slot || bay.host == Some(b.slot) {
                continue;
            }
            // Test two folding wheels once. The ring loop tests wheels
            // against swinging legs in either slot order.
            if b.leg() && self.selected(b.slot) && j < i {
                continue;
            }
            // A ring on another command has no sweep of its own here.
            // Its folded links can be far from their deployed bounds.
            if self.frame(b).is_some() {
                if !self.selected(b.slot)
                    && let Some(event) = self.pair(a, b, first.until())
                {
                    first = event;
                }
                continue;
            }
            let piece = self.deployed(b);
            let (other, s) = self
                .bay(b)
                .map_or_else(|| piece.bounds(), |peer| peer.envelope(piece));
            let d = center - other;
            if d.dot(d) > (r + s + 1e-6).powi(2) {
                continue;
            }
            if let Some(event) = self.pair(a, b, first.until()) {
                first = event;
                if first.until() == 0. {
                    break;
                }
            }
        }
        first
    }

    fn pair(&self, a: &Solid, b: &Solid, until: f64) -> Option<Travel> {
        let hull = self.hull;
        let until = until.min(self.remaining);
        let slots = [a.slot, b.slot];
        let peer = self.group.and_then(|(slots, gears)| {
            (b.leg() && !slots.contains(&b.slot)).then(|| gears.at(b.slot))
        });
        if peer == Some(Gear::Missing) {
            return None;
        }
        let motion = hull.linkage(a.slot).scale
            + if b.leg() && peer.is_none_or(Gear::moving) {
                hull.linkage(b.slot).scale
            } else {
                0.
            };
        let rig = [self.pose(a), self.pose(b)];
        let pieces = |t: f64| {
            let gear = Gear::preview(self.from + self.direction * t);
            let piece = |solid, pose: Option<PartPose>, gear| {
                let p = hull.member_piece(solid, gear);
                pose.map_or(p, |transform| p.deformed(transform))
            };
            [
                piece(a, rig[0], gear),
                piece(b, rig[1], peer.map_or(gear, |s| s.after(t))),
            ]
        };
        let acceleration = motion * LINK_ACCELERATION;
        // A peer can reach a hard stop before this stroke ends. The
        // acceleration bound only applies on each side of that instant.
        let stop = peer.map_or(f64::INFINITY, Gear::obstruction_time);
        let mut start = 0.;
        // A full stroke spans 144 flight ticks. For a nearly parallel
        // face the first search can exhaust its plane budget. Continue
        // from its certified frontier, without a blind forward step.
        for _ in 0..8 {
            let end = if stop > start { until.min(stop) } else { until };
            let hit = encounter::articulated(
                Vec3::ZERO,
                end - start,
                motion * LINK_SPEED,
                acceleration,
                encounter::LINK_SKIN,
                |dt| (pieces(start + dt), Vec3::ZERO),
            );
            match hit {
                Sweep::Clear if end < until => start = end,
                Sweep::Clear => return None,
                Sweep::Hit(h) => {
                    if start == 0.
                        && h.time == 0.
                        && (!self.rig.is_empty() || self.group.is_some())
                        && let Some(dt) = opening_prefix(pieces, h.normal, acceleration, end)
                    {
                        if dt >= until {
                            return None;
                        }
                        start = dt;
                        continue;
                    }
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
}

impl WheelBay {
    // Rotating the deployed bounding sphere about the bearing encloses
    // every intermediate pose, including the recessed portion of the arc.
    fn envelope(&self, piece: Piece) -> (Vec3, f64) {
        let pivot = self.mouth - self.out * self.inset;
        let (center, r) = piece.bounds();
        (pivot, (center - pivot).len() + r)
    }
}

// Reversing from a stop can start at exactly the previous contact.
// For any two material points, their projected gap stays above the
// endpoint chord minus a·t·(dt−t)/2. Prove that the initial gap cannot
// shrink anywhere in the prefix and the end is clear. Cast the rest
// to catch a later encounter with the same fitting.
fn opening_prefix(
    pieces: impl Fn(f64) -> [Piece; 2],
    normal: Vec3,
    acceleration: f64,
    until: f64,
) -> Option<f64> {
    let gap = |t| {
        let [a, b] = pieces(t);
        (b.support(normal * -1.) - a.support(normal)).dot(normal)
    };
    let initial = gap(0.);
    if initial < -encounter::TOL {
        return None;
    }
    let mut dt = until;
    for _ in 0..32 {
        let end = gap(dt);
        if end > encounter::TOL && end - initial > 0.5 * acceleration * dt * dt {
            return Some(dt);
        }
        dt *= 0.5;
    }
    None
}

#[test]
fn swift_gear_external_tank_stops_the_tyre_in_mid_stroke() {
    use crate::{craft::Pose, flight::Flight};
    // The tank is aft of the deployed wheel and clear of its stowed
    // bay. The tyre emerges into the tank's inner wall in mid-stroke.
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
    // Independent side elevation. The wall starts 26 cm out from
    // the mount and spans 0.775 to 1.025 m aft. The 265 mm tyre just
    // reaches it from the bearing recessed by 110 mm.
    let t = seconds / 2.4;
    let angle = 103_f64.to_radians() * (1. - t * t * (3. - 2. * t));
    assert!((0.995 * angle.cos() - 0.11 + 0.265 - 0.26).abs() < 2e-6);
    let aft = 0.995 * angle.sin();
    assert!((0.775..1.025).contains(&aft));
    let station = f64::from(r.instances()[3].center()[1]);
    assert!((station - point.y - aft).abs() < 1e-5);
    assert!(matches!(
        Flight::runway(&craft),
        Err("Landing gear cannot fully extend for runway start")
    ));
    let mut f = Flight::try_new(&craft).unwrap();
    f.toggle_gear();
    f.step(SECONDS);
    let stop = f.gear();
    assert!(stop.blocked());
    assert!((stop.fraction() - Gear::preview(seconds).fraction()).abs() < 1e-6);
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
                offset: [0, -35, 140],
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
        "KSP15 0 AaBa[1.25:1.25:3:M]DaEaBaDa 1,0,0,1,0,0,~0303a",
        " 4,0,55,1,0,0,Ba[0.2:0.2:0.25:M];7,-1,0,300,26,0,0,0"
    ))
    .unwrap();
    let r = c.check();
    let Travel::Contact { seconds, slots, .. } = Clearance::check(&c, &r, 1).unwrap().travel else {
        panic!("the lower tank must block travel before the cut");
    };
    assert_eq!(slots, [6, 7]);
    assert!((seconds - 0.65948561).abs() < 1e-6);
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
    // The innermost shoulder stays at least 0.64 m from the
    // vehicle axis on this 2.5 m fuselage, even inside the bay.
    for angle in 29..=70 {
        let half = (angle as f64).to_radians() * 0.5;
        assert!(0.64 * half.sin() > 0.090 * half.cos());
        for station in (0..=55).step_by(2) {
            let design = format!(
                "KSP15 0 AaBa[2.5:2.5:4:M]Da 1,0,0,1,0,0,~0303a 1,{angle},{station},1,0,0,~0303a"
            );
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
    // Both hinges are behind the mounts. At first touch, each tyre
    // centre lies one radius from the common plane.
    let pivot = center + 0.685;
    let angle = |gear: Gear| 103_f64.to_radians() * (1. - gear.fraction());
    let reach = 0.995 * angle(Gear::preview(seconds)).cos();
    assert!(
        (pivot - reach - 0.265).abs() < 1e-6,
        "{travel:?} {pivot} {reach}"
    );
    assert!(point.z.abs() < 1e-6);

    // With one wheel parked, the other can take its full stroke. The
    // second touches its deployed peer one diameter away. Check
    // both physical orders to catch incorrectly skipped earlier peers.
    for (first, second) in [(3, 4), (4, 3)] {
        let mut f = crate::flight::Flight::try_new(&c).unwrap();
        f.command_gear(Some(first));
        f.step(SECONDS);
        assert_eq!(f.part_gear(first), Gear::Deployed);
        assert_eq!(f.part_gear(second), Gear::Stowed);
        f.command_gear(Some(second));
        f.step(SECONDS);
        let stop = f.part_gear(second);
        assert_eq!(f.part_gear(first), Gear::Deployed);
        assert!(stop.blocked());
        let (sin, cos) = angle(stop).sin_cos();
        let gap = (2. * pivot - 0.995 * (1. + cos)).hypot(0.995 * sin);
        assert!((gap - 0.53).abs() < 1e-6, "{gap} at {stop:?}");
        f.command_gear(Some(second));
        f.step(SECONDS);
        assert_eq!(f.part_gear(second), Gear::Stowed);
        assert_eq!(f.part_gear(first), Gear::Deployed);
    }
}

#[test]
fn swift_tyre_meets_a_swinging_leg_at_the_same_instant() {
    // At 45° a leg swings down past the extending wheel. At 0° the
    // same wheel passes through the gap between two legs.
    for angle in [0, 45] {
        let c = Craft::decode(&format!(
            "KSP15 0 AaCaBa[1.25:1.25:3:M]Da 2,{angle},-80,1,0,0,~0303a"
        ))
        .unwrap();
        let r = c.check();
        let check = Clearance::check(&c, &r, 0).unwrap();
        assert_eq!((check.rings, check.wheels), (1, 1));
        if angle == 0 {
            assert!(matches!(check.travel, Travel::Clear), "{check:?}");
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
        assert!((0.0..2.4).contains(&seconds), "{check:?}");
        let t = seconds / 2.4;
        let theta = 103_f64.to_radians() * (1. - t * t * (3. - 2. * t));
        let hub_radius = 0.525 + 0.995 * theta.cos();
        let hub_y = -2.65 - 0.995 * theta.sin();
        let radius = (point.x + point.z) / 2_f64.sqrt();
        let gap = (radius - hub_radius).hypot(point.y - hub_y);
        assert!((gap - 0.265).abs() < 2e-6, "{gap} at {check:?}");
    }
}

#[test]
fn manual_wheel_sweeps_against_the_actual_ring_position() {
    let c = Craft::decode("KSP15 0 AaCaBa[1.25:1.25:3:M]Da 2,45,-80,1,0,0,~0303a").unwrap();
    let mut f = crate::flight::Flight::try_new(&c).unwrap();
    f.command_gear(Some(1));
    f.step(SECONDS);
    assert_eq!(f.part_gear(1), Gear::Deployed);
    assert_eq!(f.part_gear(4), Gear::Stowed);
    f.command_gear(Some(4));
    f.step(SECONDS);
    assert!(f.part_gear(4).blocked());
    assert_eq!(f.part_gear(1), Gear::Deployed);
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
fn swift_wheel_travel_carries_both_bays_with_the_rig() {
    use crate::craft::Pose;
    use std::f64::consts::FRAC_PI_2;

    // Reuse the opposed Swift wheels that meet outside their common host.
    let mut craft = Craft::decode("KSP7 0 AaBaDa 1,0,0,1,0,0,~0303a 1,180,0,1,0,0,~0303a").unwrap();
    for (slot, x) in [(3, 200), (4, -200)] {
        craft
            .set_pose(
                slot,
                Pose {
                    offset: [x, 0, 15],
                    rotation: [0, 180, 0],
                },
            )
            .unwrap();
    }
    let report = craft.check();
    let group = &report.groups[0];
    let layout = Structure::for_group(&craft, &report, group);
    let hull = Hull::linked(&group.instances, &layout, 0);
    let Travel::Contact {
        seconds,
        slots,
        point,
    } = StrokeSweep::new(&hull, &[], 0., true).trace()
    else {
        panic!("the installed wheels must touch");
    };
    assert_eq!(slots, [3, 4]);

    let wheel = |slot| {
        hull.solids()
            .iter()
            .find(|s| s.slot == slot && s.leg())
            .unwrap()
    };
    let first_bay = hull.wheel_bay(wheel(3)).unwrap();
    // Carry the host, both wheels, and all obstacles together. The shift
    // makes a separating plane built from a stale bay especially visible.
    let shift = first_bay.out * -8.;
    let transform = PartPose::IDENTITY
        .rotated_about(Vec3::ZERO, Vec3::Y, FRAC_PI_2)
        .translated(shift);
    let rig = vec![transform; report.instances().len()];
    let turn = |v: Vec3| Vec3::new(v.z, v.y, -v.x);

    let posed = StrokeSweep::new(&hull, &rig, 0., true);
    for slot in slots {
        let solid = wheel(slot);
        let original = hull.wheel_bay(solid).unwrap();
        let moved = posed.bay(solid).unwrap();
        assert_eq!(original.host, Some(1));
        assert_eq!(moved.host, original.host);
        assert!((moved.out - turn(original.out)).len() < 1e-12);
        assert!((moved.mouth - (turn(original.mouth) + shift)).len() < 1e-12);
    }
    let Travel::Contact {
        seconds: moved,
        slots: moved_slots,
        point: witness,
    } = posed.trace()
    else {
        panic!("moving the whole layout must preserve wheel contact");
    };
    assert_eq!(moved_slots, slots);
    assert!((moved - seconds).abs() < 1e-6);
    assert!((witness - (turn(point) + shift)).len() < 1e-5);
}

#[test]
fn moving_the_side_tank_changes_only_its_own_gear_stop() {
    use crate::{
        craft::Slots,
        flight::{Flight, PartPose},
    };
    let craft = Craft::decode(include_str!("../examples/gear-fit.craft")).unwrap();
    let mut f = Flight::try_new(&craft).unwrap();
    f.orbit_test();
    let mut shifted = f.clone();
    let center = f.ground.hulls[f.stages.len() - 1].member(5).1;
    let out = Vec3::new(center.x, 0., center.z).normalized();
    let move_tank = |ship: &mut Flight, offset: Vec3| {
        let id = ship.part_id(5).unwrap();
        let pose = PartPose::IDENTITY.translated(offset);
        ship.structure.reposition_branch(&Slots::one(id), pose);
        ship.update_geometry();
    };
    move_tank(&mut shifted, out * 2.3);
    shifted.toggle_gear();
    f.toggle_gear();
    let stop = f.gear().after(SECONDS);
    assert!(stop.blocked());
    assert!((stop.fraction() - Gear::preview(1.42142147).fraction()).abs() < 1e-6);
    assert_eq!(shifted.gear().after(SECONDS), Gear::Deployed);
    move_tank(&mut shifted, out * -2.3);
    shifted.refit_gear();
    let restored = shifted.gear().after(SECONDS);
    assert!(restored.blocked());
    assert!((restored.fraction() - stop.fraction()).abs() < 1e-6);
    move_tank(&mut shifted, out * 2.3);
    shifted.refit_gear();
    assert_eq!(shifted.gear().after(SECONDS), Gear::Deployed);
    assert_eq!(f.gear().after(SECONDS), stop);
}

#[test]
fn parked_ram_can_release_a_blocked_gear() {
    use crate::flight::{CONTROL_DT, Flight};
    let craft = Craft::decode(include_str!("../examples/reach-gear.craft")).unwrap();
    let mut f = Flight::try_new(&craft).unwrap();
    f.toggle_gear();
    f.step(3.);
    assert!(f.gear.blocked());
    f.launch();
    f.set_throttle(0.);
    f.park_on_hardware();
    let before = f.gear();
    assert!(f.collider(0).rest);
    assert!(f.command_joint(2, Some(100)));
    assert!(!f.collider(0).rest);
    for _ in 0..240 {
        f.step(CONTROL_DT);
        if f.gear.fraction() > before.fraction() {
            break;
        }
    }
    assert!(
        f.gear.fraction() > before.fraction(),
        "{:?} {:?} {:?} {:?}",
        f.status,
        f.gear(),
        before,
        f.joints().next()
    );
}

#[test]
fn separating_the_side_tank_frees_a_blocked_retraction() {
    use crate::flight::{CONTROL_DT, Flight};
    let craft = Craft::decode(include_str!("../examples/reach-gear.craft")).unwrap();
    let mut f = Flight::try_new(&craft).unwrap();
    f.orbit_test();
    assert!(f.command_joint(2, Some(100)));
    f.step(4.);
    f.toggle_gear();
    f.step(3.);
    assert_eq!(f.gear(), Gear::Deployed);
    assert!(f.command_joint(2, Some(0)));
    f.step(4.);
    f.toggle_gear();
    f.step(1.);
    let stop = f.gear();
    assert!(stop.blocked() && !stop.extending());
    assert!(f.stage());
    assert!(f.gear().moving() && !f.gear().extending());
    assert_eq!(f.gear().fraction(), stop.fraction());
    let t = f.time;
    for _ in 0..160 {
        f.step(CONTROL_DT);
    }
    assert_eq!(f.gear(), Gear::Stowed);
    assert!((f.time - t - 160. * CONTROL_DT).abs() < 1e-9);
    assert_eq!(f.debris().len(), 1);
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
