//! Rigid hulls against the rotating terrain. Profile rings and
//! point features are baked in the same model space as the mass moments.
//! Only the current contact set needs planetary precision.
use super::{
    Attitude, Body, Deflection, Gear, LAND_HORIZONTAL, LAND_VERTICAL, PartPose, State, Vec3,
    gear::{
        DEPLOYED_DEPTH, DEPLOYED_RADIUS, GearGroups, GearView, HINGE_DEPTH, LegPose, Linkage,
        SOLE_DROP, SOLE_HEIGHT, WheelLink,
    },
    impulse::{Field, Motion, friction, normal_step},
    rotation::Basis,
};
use crate::{
    airframe::{Loads, Properties},
    craft::{Instance, Part, Profile, Spec, Undercarriage, structure::Structure},
    encounter::{Piece, displacement::Cell},
};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

#[path = "crumple.rs"]
mod crumple;
use crumple::Yield;
pub(super) use crumple::{Blow, Crush, Fin, FoldTrial, HitTarget};
pub use crumple::{PartCrush, ShellSection};

// Include coplanar contacts across a foot, even on the smaller primary.
pub(super) const SKIN: f64 = 0.00018;
pub(super) const RESPONSE_GAP: f64 = 1e-7;
const FOOT_GRIP: f64 = 0.9;
const HULL_RESISTANCE: f64 = 0.08;
pub(super) const HULL_CUSHION: f64 = 2.;

/// The profile solver uses an analytic sphere. Translate its center to match
/// the height and tangent of the ground under this craft. This resolves a
/// sloping footprint with four extra samples regardless of the part count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct GroundPatch {
    body: Body,
    offset: Vec3,
}

impl GroundPatch {
    pub fn level(body: Body) -> Self {
        Self {
            body,
            offset: Vec3::ZERO,
        }
    }

    pub fn at(
        arc: super::ground::Location,
        clearance: f64,
        terrain: &crate::terrain::Terrain,
    ) -> Self {
        let body = arc.body;
        Self {
            body,
            offset: terrain.tangent_offset(body, arc.r, arc.time, clearance),
        }
    }

    pub fn tangent(self, center: Vec3) -> (Vec3, f64) {
        let r = center - self.offset;
        (r.normalized(), r.len() - self.body.radius())
    }

    fn project(
        self,
        pos: Vec3,
        basis: Basis,
        gap: f64,
        buildings: &[super::ground::BuildingPoint],
    ) -> Vec3 {
        let mut position = if gap < 0. {
            pos + (pos - self.offset).normalized() * (1e-9 - gap)
        } else {
            pos
        };
        // A flat rim can yield several witnesses on the same wall.
        // Correct only the overlap left by previous projections.
        for p in buildings {
            let normal = basis.world(p.normal);
            let missing = p.penetration - (position - pos).dot(normal);
            if missing > 0. {
                position = position + normal * (missing + 1e-9);
            }
        }
        position
    }
}

#[path = "contact/rim.rs"]
mod rim;
pub(super) use rim::RimStart;

#[derive(Debug, Default)]
pub(super) struct Contact {
    pub touching: bool,
    pub damaged: bool,
    /// Excess compression above the struck hardware's remaining work
    /// rating, per local slot. Nonpositive balances leave all mounts alone.
    pub overloads: Vec<(usize, f64)>,
    pub supported: bool,
    pub seated: bool,
    pub drive_idle: bool,
    pub speed: f64,
    pub remaining: f64,
    pub wheel_work: f64,
    pub feedback: Option<super::feedback::Contact>,
    pub terrain: Option<super::ground_damage::Mark>,
    #[cfg(test)]
    reused: bool,
}

/// A static friction reaction can be large even while a foot is planted.
/// Only report a scrape if the solved surface still moves against friction.
/// An impact instead uses the incoming normal speed, before any rebound.
pub(super) fn feedback_slip(
    velocity: Vec3,
    normal: Vec3,
    friction: Vec3,
    closing: f64,
) -> Option<Vec3> {
    let slip = velocity - normal * velocity.dot(normal);
    if slip.dot(slip) > super::feedback::MIN_SLIP.powi(2) && slip.dot(friction) < 0. {
        Some(slip)
    } else {
        (closing > super::feedback::MIN_CLOSING).then_some(Vec3::ZERO)
    }
}

pub(super) struct Surface<'a> {
    pub terrain: &'a crate::terrain::Terrain,
    /// Exact swept clearance when no contact sites moved after the sweep.
    pub end_gap: Option<f64>,
    /// Idle-throttle toe brakes on fixed runway wheels only.
    pub wheel_brake: bool,
    pub rover: Option<&'a super::rover::Drive>,
    pub time: f64,
    pub dt: f64,
    pub loss: &'a mut [f64],
    pub crush: &'a mut Crush,
    pub pulses: &'a mut [super::Impact],
    pub gear: &'a mut Gear,
    pub groups: &'a mut GearGroups,
    pub applied: Vec3,
    pub field: Field<'a>,
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
struct Frame {
    column: usize,
    exposed: bool,
    nose: bool,
    host: Option<usize>,
    center: Vec3,
    axis: Vec3,
    right: Vec3,
    kind: Part,
    fit: Fit,
    reach: f64,
    id: usize,
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
enum Fit {
    Stock,
    // A rigid shell or tractor has its elastic node off the mid-plane.
    AxialMass {
        offset: f64,
        dry: f64,
    },
    Tank(crate::craft::TankShape),
    Separator(crate::craft::SeparationRing),
    // Avoid integrating a custom bell's mass in every contact iteration.
    Engine {
        height: f32,
        crush_depth: f32,
        dry: f64,
    },
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
struct Leg(u8);

impl Frame {
    fn flex_center(self) -> Vec3 {
        if let Fit::AxialMass { offset, .. } = self.fit {
            self.center + self.axis * offset
        } else {
            self.center
        }
    }

    /// Structural forces and twists are referred to the shell mass
    /// centre. The collision pieces keep the geometric design pivot.
    fn load_offset(self, fold: PartCrush) -> Vec3 {
        if fold.section != ShellSection::Whole {
            return fold.torn_mass(self.hardware(), self.right, self.axis).0;
        }
        if let Fit::AxialMass { offset, .. } = self.fit {
            return self.axis * offset;
        }
        if !self.kind.can_tear() {
            return Vec3::ZERO;
        }
        let spec = self.hardware();
        if spec.tapered() {
            self.axis
                * crate::inertia::Tensor::frustum(
                    self.axis,
                    0.5 * f64::from(spec.top_width),
                    0.5 * f64::from(spec.bottom_width),
                    f64::from(spec.height),
                )
                .0
        } else {
            Vec3::ZERO
        }
    }

    fn hardware(self) -> crate::craft::Hardware {
        if let Fit::Tank(shape) = self.fit {
            return crate::craft::Hardware::new(self.kind, Some(shape));
        }
        let mut hardware = crate::craft::Hardware::new(self.kind, None);
        if let Fit::Separator(ring) = self.fit {
            ring.fit(&mut hardware);
        }
        if let Fit::AxialMass { dry, .. } = self.fit {
            hardware.dry = dry;
            if let Some(prop) = hardware.prop_installation() {
                hardware.top_width = prop.mount;
                hardware.bottom_width = prop.mount;
            }
        }
        if let Fit::Engine {
            height,
            crush_depth,
            dry,
        } = self.fit
        {
            hardware.height = height;
            hardware.crush_depth = crush_depth;
            hardware.dry = dry;
        }
        hardware
    }
}

#[cfg(test)]
use super::gear::{FOOT_DEPTH, SOLE_RADIUS, SOLE_WIDTH};

impl Leg {
    fn radial(self, frame: Frame) -> Vec3 {
        let right = frame.right;
        let out = right.cross(frame.axis);
        let x = if self.0 < 2 { right } else { right * -1. };
        let z = if matches!(self.0, 0 | 3) {
            out
        } else {
            out * -1.
        };
        (x + z) * std::f64::consts::FRAC_1_SQRT_2
    }
    fn shift(self, frame: Frame, pose: LegPose) -> Vec3 {
        (self.radial(frame) * (pose.radius - DEPLOYED_RADIUS)
            - frame.axis * (pose.depth - DEPLOYED_DEPTH))
            * Linkage::for_part(frame.kind).scale
    }
    fn speed(self, frame: Frame, pose: LegPose) -> Vec3 {
        (self.radial(frame) * pose.radial_speed - frame.axis * pose.descent)
            * Linkage::for_part(frame.kind).scale
    }

    fn hinge(self, frame: Frame) -> Vec3 {
        let half = f64::from(frame.kind.spec().height) * 0.5;
        frame.center
            + frame.axis * (half - HINGE_DEPTH)
            + self.radial(frame) * Linkage::for_part(frame.kind).hinge
    }
    fn pin(self, frame: Frame, pose: LegPose) -> Vec3 {
        let pose = Linkage::for_part(frame.kind).place(pose);
        let half = f64::from(frame.kind.spec().height) * 0.5;
        frame.center + frame.axis * (half - pose.depth) + self.radial(frame) * pose.radius
    }
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
enum Link {
    Sole(Leg),
    Strut(Leg),
    Wheel,
    Tyre,
}

impl Frame {
    fn wheel_pivot(self) -> Vec3 {
        WheelLink::new(self.kind.spec()).pivot(self.center, self.right, self.axis)
    }

    fn wheel_motion(self, pose: LegPose) -> PartPose {
        WheelLink::new(self.kind.spec()).pose(
            PartPose::IDENTITY,
            self.center,
            self.right,
            self.axis,
            pose.wheel_angle,
        )
    }

    fn axle_arm(self, pose: LegPose) -> Vec3 {
        let (sin, cos) = pose.wheel_angle.sin_cos();
        (self.right.cross(self.axis) * cos - self.axis * sin)
            * WheelLink::new(self.kind.spec()).length
    }
}

impl Link {
    fn point(self, frame: Frame, pose: LegPose, at: Vec3) -> Vec3 {
        match self {
            Self::Sole(leg) | Self::Strut(leg) => at + leg.shift(frame, pose),
            Self::Wheel | Self::Tyre if pose.wheel_angle == 0. => at,
            Self::Wheel => frame.wheel_motion(pose).point(at),
            // The rolling tyre is free on the axle. Keep the shoulder
            // samples vertical as the carrier turns, avoiding a polygonal
            // rise and fall of the loaded wheel on a flat runway.
            Self::Tyre => {
                let (sin, cos) = pose.wheel_angle.sin_cos();
                at + (frame.right.cross(frame.axis) * (cos - 1.) - frame.axis * sin)
                    * WheelLink::new(frame.kind.spec()).length
            }
        }
    }

    fn speed(self, frame: Frame, pose: LegPose, at: Vec3) -> Vec3 {
        match self {
            Self::Sole(leg) | Self::Strut(leg) => leg.speed(frame, pose),
            Self::Wheel | Self::Tyre if pose.wheel_rate == 0. => Vec3::ZERO,
            Self::Wheel => frame.right.cross(at - frame.wheel_pivot()) * pose.wheel_rate,
            Self::Tyre => frame.right.cross(frame.axle_arm(pose)) * pose.wheel_rate,
        }
    }
}

impl Leg {
    fn sole(self, frame: Frame, pose: LegPose) -> Piece {
        let dims = Linkage::for_part(frame.kind);
        Piece::cuboid(
            self.pin(frame, pose) - frame.axis * SOLE_DROP,
            self.radial(frame),
            frame.axis,
            Vec3::new(dims.sole_radius, SOLE_HEIGHT, dims.sole_width),
        )
    }

    fn strut(self, frame: Frame, pose: LegPose) -> Piece {
        let root = self.hinge(frame);
        let pin = self.pin(frame, pose);
        let rod = pin - root;
        Piece::cuboid(
            (root + pin) * 0.5,
            frame.axis.cross(self.radial(frame)),
            rod,
            Vec3::new(0.04, rod.len() * 0.5, 0.04),
        )
    }
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
struct Feature {
    at: Vec3,
    radius: f64,
    part: usize,
    gear: Option<Link>,
    moving_end: bool,
    fin: Option<Fin>,
}

impl Feature {
    /// Closest point on this rim to the center of the planet. The cardinal
    /// fallback also fixes a deterministic ordering for a level touchdown.
    fn nearest(&self, origin: Vec3, frame: &Frame) -> Vec3 {
        if self.radius == 0. {
            return self.at;
        }
        self.rim(origin, self.at, frame.axis, || frame.right)
    }

    #[inline]
    fn rim(&self, origin: Vec3, at: Vec3, axis: Vec3, fallback: impl FnOnce() -> Vec3) -> Vec3 {
        let p = origin + at;
        // The double cross removes axial cancellation error before a
        // nearly level ring's tiny projected offset is normalized.
        let radial = axis.cross(p.cross(axis));
        let len = radial.len();
        let dir = if len < 1e-8 {
            fallback()
        } else {
            radial * (-1. / len)
        };
        at + dir * self.radius
    }
}

/// Which end of this tapered section can move under an axial load.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum End {
    Fixed,
    Bell,
    Shell,
    Nose,
    Ram,
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(super) struct Solid {
    pub slot: usize,
    pub piece: Piece,
    gear: Option<Link>,
    end: End,
    pub fin: Option<Fin>,
}

pub(super) struct WheelBay {
    pub inset: f64,
    pub host: Option<usize>,
    pub mouth: Vec3,
    pub out: Vec3,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Shape {
    folds: Vec<PartCrush>,
    shifts: Vec<Vec3>,
    frames: Vec<Frame>,
    features: Vec<Feature>,
    solids: Vec<Solid>,
    coast_extent: f64,
    half: Vec3,
    #[serde(skip)]
    gear_stop: std::sync::OnceLock<f64>,
    cells: Vec<(usize, Cell)>,
}

/// Keep the previous impulse only on the same moving support and for
/// consecutive comparable steps. Orientation and feature checks use the
/// vehicle frame, so a long equatorial launch need not slide over its pad.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
struct Stamp {
    time: f64,
    dt: f64,
    body: Body,
    mass: f64,
    gear: Gear,
    position: Vec3,
    basis: Basis,
}
impl Stamp {
    fn follows(&self, prev: &Self) -> bool {
        if self.body != prev.body
            || self.gear != prev.gear
            || self.mass != prev.mass
            || self.dt < 1e-6
            || (self.dt - prev.dt).abs() > 0.01 * prev.dt
            || (self.time - self.dt - prev.time).abs() > 1e-9
        {
            return false;
        }
        let angle = -self.body.angular_speed() * self.dt;
        let close = |a: Vec3, b: Vec3, limit: f64| {
            let d = a.rotated(Vec3::Z, angle) - b;
            d.dot(d) < limit * limit
        };
        close(prev.position, self.position, 0.00015)
            && close(prev.basis.right, self.basis.right, 0.00005)
            && close(prev.basis.nose, self.basis.nose, 0.00005)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) enum Recheck {
    First,
    Repeated,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Hull {
    shape: std::sync::Arc<Shape>,
    pub damage: Vec<u8>,
    midpoint: Vec3,
    extent: f64,
    points: Vec<Point>,
    stamp: Option<Stamp>,
    last_push: f64,
    onset: f64,
    // Origin for a cast ending at a plastic collapse. The pose at that
    // instant must be advanced before changing the mass distribution.
    fold_center: Option<Vec3>,
    // Inertial change of the tracked point due to fuel leaving during
    // this sweep. A change of local fitting geometry does not move it.
    pub(super) fuel_shift: Vec3,
    pub(super) excursion: [f64; 2],
    last_probe: Option<(f64, Recheck)>,
    poses: Vec<PartPose>,
    growth: f64,
    dirty_sites: bool,
    // Elastic motion and powered joints both override the permanent shape.
    transient_pose: bool,
}

reuse_clone!(Hull {
    shape,
    damage,
    midpoint,
    extent,
    points,
    stamp,
    last_push,
    onset,
    fold_center,
    fuel_shift,
    excursion,
    last_probe,
    poses,
    growth,
    dirty_sites,
    transient_pose,
});

fn percent(loss: f64) -> u8 {
    if loss > 0. {
        (loss * 100.).max(1.) as u8
    } else {
        0
    }
}

fn vec3([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x.into(), y.into(), z.into())
}

impl Shape {
    /// The two collars and intervening taper are baked in depth order.
    /// Keep one collar and half the taper, with a new rim on the cut.
    fn cut_adapter(&mut self, slot: usize, section: ShellSection) {
        let frame = self.frames[slot];
        let spec = frame.hardware();
        let fore = section == ShellSection::Fore;
        if matches!(frame.fit, Fit::Tank(t) if t.skew_cm != [0;2]) {
            // Offset spines have a station exactly on the separation
            // plane. Drop the unwanted half without cutting another
            // collar or counting its displaced water twice.
            let k = self.features.partition_point(|f| f.part < slot);
            let n = self.features.partition_point(|f| f.part <= slot) - k;
            let mid = n / 2;
            self.features[k + mid].moving_end = fore;
            let remove = if fore { mid..n - 1 } else { 0..mid };
            let i = self.solids.partition_point(|s| s.slot < slot);
            let j = self.cells.partition_point(|&(s, _)| s < slot);
            self.solids.drain(i + remove.start..i + remove.end);
            self.cells.drain(j + remove.start..j + remove.end);
            let begin = k + usize::from(fore);
            self.features
                .drain(begin + remove.start..begin + remove.end);
            return;
        }
        let half = 0.5 * f64::from(spec.height - Spec::ADAPTER_COLLAR - Spec::ADAPTER_COLLAR);
        let radius = f64::from(spec.adapter_radius(spec.height * 0.5));
        let drop = if fore { 2 } else { 0 };
        let i = self.solids.partition_point(|s| s.slot < slot);
        let taper = &mut self.solids[i + 1].piece;
        if fore {
            taper.crush_base(half, 0.5 * f64::from(spec.bottom_width) - radius);
        } else {
            taper.crush_cap(half, radius - f64::from(spec.adapter_radius(0.)));
        }
        let j = self.cells.partition_point(|&(s, _)| s < slot);
        self.cells[j + 1].1 = Cell::new(*taper).unwrap();
        self.cells.remove(j + drop);
        self.solids.remove(i + drop);

        let k = self.features.partition_point(|f| f.part < slot);
        self.features.remove(k + if fore { 3 } else { 0 });
        let rim = &mut self.features[k + drop];
        rim.at = frame.center;
        rim.radius = radius;
        rim.moving_end = fore;
    }

    fn posed(&self, f: &Feature, poses: &[PartPose], leg_pose: LegPose) -> (Feature, Frame) {
        let mut frame = self.frames[f.part];
        let mut site = *f;
        if let Some(leg) = site.gear {
            site.at = leg.point(frame, leg_pose, site.at);
        }
        if let Some(&motion) = poses.get(f.part) {
            site.at = motion.point(site.at);
            if matches!(site.gear, Some(Link::Wheel)) {
                frame.center = motion.point(frame.center);
            }
            frame.axis = motion.direction(frame.axis);
            frame.right = motion.direction(frame.right);
        }
        (site, frame)
    }

    fn visit(
        &self,
        body: Body,
        origin: Vec3,
        center: Vec3,
        gear: GearView<'_>,
        poses: &[PartPose],
        mut accept: impl FnMut(Vec3, Vec3, &Feature, Vec3),
    ) {
        let limit_sq = (body.radius() + SKIN).powi(2);
        let common = gear.summary().pose();
        for feature in &self.features {
            let leg_pose = if feature.gear.is_some() {
                if gear.summary() == Gear::Missing {
                    continue;
                }
                if gear.mixed() {
                    gear.at(feature.part).pose()
                } else {
                    common
                }
            } else {
                common
            };
            let (feature, frame) = self.posed(feature, poses, leg_pose);
            let first = feature.nearest(origin, &frame);
            let p = origin + first;
            if p.dot(p) > limit_sq {
                continue;
            }
            // A flat rim carries moments. Use its other three quadrants
            // only when they really are within the same thin contact band.
            let a = first - feature.at;
            let b = frame.axis.cross(a);
            let count = if feature.radius == 0. { 1 } else { 4 };
            for radial in [a, b, a * -1., b * -1.].into_iter().take(count) {
                let pos = feature.at + radial;
                let surface = origin + pos;
                if surface.dot(surface) > limit_sq {
                    continue;
                }
                let drive = feature
                    .gear
                    .map_or(Vec3::ZERO, |leg| leg.speed(frame, leg_pose, pos));
                accept(pos - center, surface.normalized(), &feature, drive);
            }
        }
    }
}

impl Solid {
    pub fn leg(&self) -> bool {
        self.gear.is_some()
    }
}

impl Instance {
    /// XZ offsets in nozzle order. A gimbal pivots above each rim.
    pub fn bell_centers(self) -> impl ExactSizeIterator<Item = [f32; 2]> {
        self.part.spec().nozzles().centers()
    }

    /// Radius of each exposed procedural rocket bell, shared by the
    /// contact profile, visible rim and exhaust.
    pub fn bell_radius(self) -> f32 {
        if let Some(design) = self.engine {
            design.exit_radius(self.part) as f32
        } else {
            self.part.spec().nozzles().diameter * 0.5
        }
    }
}

impl Hull {
    /// Recede a single natural body's concentric profile about its fixed center.
    pub(super) fn recede_rock(&mut self, ratio: f64) {
        debug_assert!(ratio > 0. && ratio <= 1.);
        debug_assert!(self.shape.frames.len() == 1 && self.shape.frames[0].kind.natural());
        if ratio == 1. {
            return;
        }
        let shape = std::sync::Arc::make_mut(&mut self.shape);
        let frame = shape.frames[0];
        for feature in &mut shape.features {
            feature.at = frame.center + (feature.at - frame.center) * ratio;
            feature.radius *= ratio;
        }
        // Rings are stored from top to base, and each intervening solid
        // uses the lower ring as its base. Natural profiles are sealed.
        debug_assert_eq!(shape.solids.len() + 1, shape.features.len());
        debug_assert_eq!(shape.cells.len(), shape.solids.len());
        for ((solid, (_, cell)), rings) in shape
            .solids
            .iter_mut()
            .zip(&mut shape.cells)
            .zip(shape.features.windows(2))
        {
            let [top, base] = [rings[0], rings[1]];
            solid.piece = Piece::tapered(
                (top.at + base.at) * 0.5,
                frame.axis,
                (top.at - base.at).len(),
                base.radius,
                top.radius,
            );
            *cell = Cell::new(solid.piece).unwrap();
        }
        self.midpoint = frame.center + (self.midpoint - frame.center) * ratio;
        self.extent = (self.extent - 0.4) * ratio + 0.4;
        shape.half = shape.half * ratio;
        shape.coast_extent = shape
            .solids
            .iter()
            .map(|solid| {
                let (offset, radius) = solid.piece.bounds();
                (offset - self.midpoint).len() + radius
            })
            .fold(0., f64::max)
            + crate::encounter::SUPPORT_BAND;
        shape.gear_stop.take();
        // Cached impulses refer to the old surface. Keep the swept probe
        // epoch, onset and excursion history intact.
        self.stamp = None;
        self.last_push = f64::NEG_INFINITY;
        self.points.clear();
    }

    pub fn new(instances: &[Instance]) -> Self {
        let mut frames = Vec::with_capacity(instances.len());
        let mut features = Vec::with_capacity(instances.len() * 4);
        let mut solids = Vec::with_capacity(instances.len() * 2);
        let mut cells = Vec::with_capacity(instances.len() + 1);
        // A detached bell can be many metres away from the old tip.
        // Include only the component in its sweep bound.
        let mut low = vec3(instances[0].center());
        let mut high = low;
        let mut capacity = 0;
        for (part, v) in instances.iter().enumerate() {
            let spec = v.hardware();
            let h = v.height();
            let r = v.width() * 0.5;
            // Every point of the profile shares this transform and bell state.
            let pose = v.transform();
            let axis = vec3(pose.direction([0., 1., 0.])).normalized();
            let prop = spec.prop_installation().filter(|_| v.exposed);
            let exposed_bell = v.exposed && spec.thrust > 0. && prop.is_none();
            let nose = matches!(spec.profile, Profile::Pod)
                && spec.crush_depth > 0.
                && spec.model.is_empty();
            frames.push(Frame {
                column: v.column,
                exposed: v.exposed,
                nose,
                host: None,
                kind: v.part,
                fit: if let Some(shell) = v.fairing {
                    Fit::AxialMass {
                        offset: shell.mass_shape()[0],
                        dry: v.dry(),
                    }
                } else if let Some((offset, _)) = spec.tractor_frame(axis) {
                    Fit::AxialMass {
                        offset,
                        dry: v.dry(),
                    }
                } else if let Some(ring) = v.separator {
                    Fit::Separator(ring)
                } else if v.engine.is_some() {
                    Fit::Engine {
                        height: spec.height,
                        crush_depth: spec.crush_depth,
                        dry: spec.dry,
                    }
                } else {
                    v.tank.map_or(Fit::Stock, Fit::Tank)
                },
                reach: if let Some(shell) = v.fairing {
                    f64::from(shell.height() + h).hypot(f64::from(shell.radius().max(r)))
                } else {
                    v.wing
                        .map_or_else(
                            || {
                                let [dx, dz] = v.skew();
                                f64::from(
                                    spec.height.max(spec.width).max(spec.mount_depth)
                                        + 0.5 * dx.hypot(dz),
                                )
                            },
                            |w| {
                                let (a, b) = w.limits();
                                f64::from(a.abs().max(b))
                                    .hypot(w.span() * 0.5)
                                    .hypot(w.width() * 0.5)
                            },
                        )
                        .max(6.)
                },
                id: part,
                center: vec3(pose.center()),
                axis,
                right: vec3(pose.direction([1., 0., 0.])).normalized(),
            });
            let mut add = |local, radius: f32, gear, fin| {
                let at = vec3(pose.point(local));
                let radius = f64::from(radius);
                low.x = low.x.min(at.x - radius);
                low.y = low.y.min(at.y - radius);
                low.z = low.z.min(at.z - radius);
                high.x = high.x.max(at.x + radius);
                high.y = high.y.max(at.y + radius);
                high.z = high.z.max(at.z + radius);
                capacity += if radius == 0. { 1 } else { 4 };
                features.push(Feature {
                    at,
                    radius,
                    part,
                    gear,
                    moving_end: local[1] == if nose { 0. } else { -h },
                    fin,
                });
            };
            // Envelope of the load-bearing profiles in vehicle.rs. Cosmetic
            // detail and steering leave the contact shape unchanged.
            let frame = frames[part];
            let at = |x: f32, depth: f32, z: f32| vec3(pose.point([x, -depth, z]));
            let mut solid = |piece, gear, end, fin| {
                solids.push(Solid {
                    slot: part,
                    piece,
                    gear,
                    end,
                    fin,
                })
            };
            // Ground rings and body sweeps share the same profile, including
            // changes of diameter and the voids between individual bells.
            let mut prev = None;
            let mut ring = |depth: f32, radius: f32| {
                add([0., -depth, 0.], radius, None, None);
                if let Some((d, top)) = prev {
                    let piece = Piece::tapered(
                        at(0., (d + depth) * 0.5, 0.),
                        axis,
                        f64::from(depth - d),
                        radius.into(),
                        top,
                    );
                    let bell = exposed_bell && depth == h;
                    let end = if bell {
                        End::Bell
                    } else if nose && d == 0. {
                        End::Nose
                    } else if frame.kind.can_tear() {
                        End::Shell
                    } else {
                        End::Fixed
                    };
                    solid(piece, None, end, None);
                    // Only the sealed core displaces water. Open bells,
                    // fins, guide rails and individual feet stay permeable.
                    // A hollow shell encloses other parts. Do not count
                    // their displaced water again in the outer envelope.
                    if !bell && (v.fairing.is_none() || d >= 0.) {
                        cells.push((part, Cell::new(piece).unwrap()));
                    }
                }
                prev = Some((depth, f64::from(radius)));
            };
            let wing = |x: f32, z: f32, start: f32, end: f32, depth: f32, height: f64| {
                let radial = vec3(pose.direction([x, 0., z]));
                let mid = (start + end) * 0.5;
                Piece::cuboid(
                    at(x * mid, depth, z * mid),
                    radial,
                    axis,
                    Vec3::new(f64::from(end - start) * 0.5, height * 0.5, 0.035),
                )
            };
            match spec.profile {
                _ if v.part.bay() => {
                    // Keep the interior empty. Sweep and support the same
                    // hinged strips as the visible pressure shell.
                    for panel in v.bay_plates() {
                        let (s, c) = panel.angle.sin_cos();
                        let [x, y, z] = panel.center;
                        let [w, h, d] = panel.size.map(|m| m * 0.5);
                        solid(
                            Piece::cuboid(
                                at(x, -y, z),
                                vec3(pose.direction([c, 0., -s])),
                                axis,
                                Vec3::new(w.into(), h.into(), d.into()),
                            ),
                            None,
                            End::Fixed,
                            None,
                        );
                        for dx in [-w, w] {
                            for dy in [-h, h] {
                                for dz in [-d, d] {
                                    add(
                                        [x + c * dx + s * dz, y + dy, z - s * dx + c * dz],
                                        0.,
                                        None,
                                        None,
                                    );
                                }
                            }
                        }
                    }
                }
                _ if v.fairing.is_some() => {
                    let shell = v.fairing.unwrap();
                    for (y, radius) in shell.profile().rev() {
                        ring(-y, radius);
                    }
                    ring(h, r);
                }
                Profile::Nose { .. } => {
                    for &[depth, radius] in spec.contour(&mut [[0.; 2]; 9]) {
                        ring(depth, radius);
                    }
                }
                Profile::Pod => {
                    ring(0., PartCrush::POD_TIP);
                    ring(PartCrush::POD_SHOULDER, r);
                    ring(h, PartCrush::POD_BASE);
                }
                Profile::Jet if spec.model.is_empty() => {
                    ring(0., r);
                    ring(spec.jet_shoulder(), r);
                    ring(h, 0.082 * (spec.width / 0.26));
                }
                Profile::Booster if spec.model.is_empty() => {
                    let shell = spec.booster_shell();
                    ring(0., shell[0][1]);
                    for [depth, radius] in shell[2..=5].iter().copied() {
                        ring(depth, radius);
                    }
                    ring(h, shell[8][1]);
                }
                Profile::Engine { .. } if prop.is_some() => {
                    let prop = prop.unwrap();
                    for &[depth, radius] in prop.casing {
                        ring(depth, radius);
                    }
                    // Separate from the watertight rings. Even with a stopped
                    // shaft, reserve the entire blade envelope for contact.
                    let radius = prop.diameter_m * 0.5;
                    for d in [prop.depth - prop.half, prop.depth + prop.half] {
                        add([0., -d, 0.], radius as f32, None, None);
                    }
                    solid(
                        Piece::tapered(
                            at(0., prop.depth, 0.),
                            axis,
                            2. * f64::from(prop.half),
                            radius,
                            radius,
                        ),
                        None,
                        End::Fixed,
                        None,
                    );
                }
                Profile::Engine { cluster } if v.exposed && spec.model.is_empty() => {
                    ring(0., r);
                    let shoulder = spec.nozzles().shoulder;
                    ring(shoulder, r);
                    let exit = v.bell_radius();
                    if !cluster {
                        ring(h, exit);
                    } else {
                        let top = v.engine.map_or(f64::from(exit) * 0.54, |design| {
                            design.chamber_radius(v.part)
                        });
                        for [x, z] in v.bell_centers() {
                            add([x, -h, z], exit, None, None);
                            solid(
                                Piece::tapered(
                                    at(x, (shoulder + h) * 0.5, z),
                                    axis,
                                    f64::from(h - shoulder),
                                    exit.into(),
                                    top,
                                ),
                                None,
                                End::Bell,
                                None,
                            );
                        }
                        if spec.fins && v.column == 0 {
                            for fin in Fin::CONTROL {
                                let (x, z) = fin.direction();
                                let tip = fin.tip(PartCrush::default());
                                let scale = Spec::FIN_HEIGHT_SCALE as f32;
                                solid(
                                    wing(
                                        x,
                                        z,
                                        r,
                                        tip,
                                        h - 0.95 * scale,
                                        0.80 * Spec::FIN_HEIGHT_SCALE,
                                    ),
                                    None,
                                    End::Fixed,
                                    Some(fin),
                                );
                                for d in [h - 1.35 * scale, h - 0.55 * scale] {
                                    add([x * tip, -d, z * tip], 0., None, Some(fin));
                                }
                            }
                        }
                    }
                }
                Profile::Module { .. } if v.part == Part::Turret => {
                    // The bore runs from the spherical bearing to +Y.
                    // A box would sweep its rear corners through the host
                    // tank as soon as the barrel pitched away from the wall.
                    ring(0., 0.13);
                    ring(0.5 * h - r, 0.13);
                    for i in -3..=4 {
                        let (s, c) = (i as f32 * TAU / 16.).sin_cos();
                        ring(0.5 * h + s * r, (c * r).max(0.));
                    }
                }
                Profile::Module { .. } if v.part.natural() => {
                    // A common convex slice profile for the ground sweep,
                    // free-body contacts and displaced water.
                    for i in 0..=10 {
                        let y = 0.2 * i as f32 - 1.;
                        ring(h * (0.1 * i as f32), r * (1. - y * y).max(0.).sqrt());
                    }
                }
                Profile::Module { .. } if v.wing.is_some() => {
                    let w = v.wing.unwrap();
                    let span = w.span() as f32;
                    let sweep = w.sweep_offset() as f32;
                    let tip = w.tip() as f32;
                    let edges = |t: f32| {
                        let mid = 0.5 * h + sweep * t;
                        let half = 0.5 * (h + (tip - h) * t);
                        (mid - half, mid + half)
                    };
                    // Ground support uses the actual trapezoid corners. For
                    // intercraft sweeps, cover the neutral planform with
                    // adjacent boxes instead of filling its empty corners.
                    for t in [0., 1.] {
                        let (a, b) = edges(t);
                        for x in [-r, r] {
                            add([x, -a, (t - 0.5) * span], 0., None, None);
                            if b != a {
                                add([x, -b, (t - 0.5) * span], 0., None, None);
                            }
                        }
                    }
                    let strips = if tip == h && sweep == 0. { 1 } else { 6 };
                    let width = span / strips as f32;
                    for i in 0..strips {
                        let (a, b) = edges(i as f32 / strips as f32);
                        let (c, d) = edges((i + 1) as f32 / strips as f32);
                        let (fore, aft) = (a.min(c), b.max(d));
                        let z = (i as f32 + 0.5) * width - 0.5 * span;
                        solid(
                            Piece::cuboid(
                                at(0., (fore + aft) * 0.5, z),
                                frame.right,
                                axis,
                                Vec3::new(
                                    r.into(),
                                    ((aft - fore) * 0.5).into(),
                                    (width * 0.5).into(),
                                ),
                            ),
                            None,
                            End::Fixed,
                            None,
                        );
                    }
                }
                Profile::Module { .. } if spec.runway_wheel => {
                    let half = spec.mount_depth * 0.5;
                    let wheels = spec.wheels();
                    let tyre = v.part.retractable_wheel().then_some(Link::Tyre);
                    let radius = wheels.radius;
                    let hub = half - radius;
                    let mid = h * 0.5;
                    for x in wheels.centers(spec.width) {
                        solid(
                            Piece::tapered(
                                at(x, mid, hub),
                                frame.right,
                                wheels.tread.into(),
                                radius.into(),
                                radius.into(),
                            ),
                            tyre,
                            End::Fixed,
                            None,
                        );
                        // Both shoulders follow the tyre. Keep the gap
                        // between the outer walls of a twin assembly clear.
                        for side in [-0.5, 0.5] {
                            for i in 0..16 {
                                let (s, c) = (i as f32 * TAU / 16.).sin_cos();
                                add(
                                    [x + side * wheels.tread, -mid + radius * s, hub + radius * c],
                                    0.,
                                    tyre,
                                    None,
                                );
                            }
                        }
                    }
                    if tyre.is_some() {
                        super::gear::wheel::metalwork(v.part.spec(), |p, size| {
                            let local = |p: Vec3| [p.x as f32, p.y as f32 - mid, p.z as f32];
                            solid(
                                Piece::cuboid(vec3(pose.point(local(p))), frame.right, axis, size),
                                Some(Link::Wheel),
                                End::Fixed,
                                None,
                            );
                            for x in [-size.x, size.x] {
                                for y in [-size.y, size.y] {
                                    for z in [-size.z, size.z] {
                                        add(
                                            local(p + Vec3::new(x, y, z)),
                                            0.,
                                            Some(Link::Wheel),
                                            None,
                                        );
                                    }
                                }
                            }
                        });
                    } else {
                        let strut = f64::from(wheels.strut_half(spec.width));
                        solid(
                            Piece::cuboid(
                                at(0., mid, (hub - half) * 0.5),
                                frame.right,
                                axis,
                                Vec3::new(strut, strut, f64::from(half + hub) * 0.5),
                            ),
                            None,
                            End::Fixed,
                            None,
                        );
                        for side in [-r, r] {
                            add([side, -mid, -half], 0., None, None);
                        }
                    }
                }
                Profile::Rail
                | Profile::Module { radial: true }
                | Profile::Booster
                | Profile::Jet => {
                    let depth = spec.mount_depth;
                    solid(
                        Piece::cuboid(
                            frame.center,
                            frame.right,
                            axis,
                            Vec3::new(r.into(), (h * 0.5).into(), (depth * 0.5).into()),
                        ),
                        None,
                        End::Fixed,
                        None,
                    );
                    for x in [-r, r] {
                        for y in [0., -h] {
                            for z in [-0.5, 0.5] {
                                add([x, y, z * depth], 0., None, None);
                            }
                        }
                    }
                }
                Profile::Legs => {
                    let dims = Linkage::for_part(v.part);
                    let deployed = dims.place(Gear::Deployed.pose());
                    let foot = dims.foot_depth();
                    ring(0., r);
                    ring(h, r);
                    for j in 0..4 {
                        let leg = Leg(j);
                        let (x, z) = (FRAC_PI_4 + j as f32 * FRAC_PI_2).sin_cos();
                        // The local sites are baked at full extension.
                        // Move them as one level foot, even on a tilted ring.
                        for a in [-dims.sole_width as f32, dims.sole_width as f32] {
                            for b in [
                                deployed.radius - dims.sole_radius,
                                deployed.radius + dims.sole_radius,
                            ] {
                                let b = b as f32;
                                for y in [-foot, -foot + 2. * SOLE_HEIGHT] {
                                    let y = y as f32;
                                    add(
                                        [x * b + z * a, y, z * b - x * a],
                                        0.,
                                        Some(Link::Sole(leg)),
                                        None,
                                    );
                                }
                            }
                        }
                        let radius = deployed.radius as f32;
                        add(
                            [radius * x, 0.045 - deployed.depth as f32, radius * z],
                            0.,
                            Some(Link::Sole(leg)),
                            None,
                        );
                        solid(
                            leg.sole(frame, Gear::Deployed.pose()),
                            Some(Link::Sole(leg)),
                            End::Fixed,
                            None,
                        );
                        solid(
                            leg.strut(frame, Gear::Deployed.pose()),
                            Some(Link::Strut(leg)),
                            End::Fixed,
                            None,
                        );
                    }
                }
                _ if v.skew() != [0.; 2] => {
                    // Ground features follow the exact shifted stations.
                    // Bound the cost of contact and displaced water with
                    // a short stack of laterally translated frusta.
                    let [dx, dz] = v.skew();
                    let count = 2. * (dx.hypot(dz) / 0.12).ceil().clamp(1., 32.);
                    let mut stations = (0..=count as usize)
                        .map(|k| h * (k as f32 / count))
                        .collect::<Vec<_>>();
                    if v.part.adapter() {
                        stations.extend([Spec::ADAPTER_COLLAR, h - Spec::ADAPTER_COLLAR]);
                        stations.sort_by(f32::total_cmp);
                        stations.dedup_by(|a, b| (*a - *b).abs() < 1e-5);
                    }
                    for depth in stations {
                        let radius = if v.part.adapter() {
                            spec.adapter_radius(depth)
                        } else {
                            (spec.top_width + (spec.bottom_width - spec.top_width) * (depth / h))
                                * 0.5
                        };
                        ring(depth, radius);
                    }
                }
                Profile::Adapter { .. } => {
                    for [depth, radius] in spec.adapter_shell() {
                        ring(depth, radius);
                    }
                }
                Profile::Tank { .. } => {
                    ring(0., spec.top_width * 0.5);
                    ring(h, spec.bottom_width * 0.5);
                }
                Profile::Engine { .. } | Profile::Separator | Profile::Module { radial: false } => {
                    ring(0., r);
                    ring(h, r);
                }
            }
            // The telescoping rod follows the output plate's transform.
            // Its inner end stays inside the fixed housing through full travel.
            if let Some(rail) = instances.get(part + 1)
                && rail.part == Part::Ram
                && rail.column == v.column
            {
                let shaft = rail.transform();
                solid(
                    Piece::tapered(
                        vec3(shaft.point([0., -0.55, 0.])),
                        vec3(shaft.direction([0., 1., 0.])),
                        1.1,
                        0.18,
                        0.18,
                    ),
                    None,
                    End::Ram,
                    None,
                );
            }
        }
        let midpoint = (low + high) * 0.5;
        // A tall stack has a very large sweep sphere beside the launch tower.
        // Bake a second bound about the same point in the vehicle axes.
        // Crushing a bell or losing a foot can only shrink this enclosure.
        let mut half = Vec3::ZERO;
        for solid in &solids {
            let (c, h) = if solid.leg() {
                let r = Linkage::for_part(frames[solid.slot].kind).swing_radius;
                (frames[solid.slot].center, Vec3::new(r, r, r))
            } else {
                (solid.piece.bounds().0, solid.piece.half_extents())
            };
            let d = c - midpoint;
            half.x = half.x.max(d.x.abs() + h.x);
            half.y = half.y.max(d.y.abs() + h.y);
            half.z = half.z.max(d.z.abs() + h.z);
        }
        // Include the full sweep about every hinge, even when a moving
        // foot sticks out farther than at either end stop. A sphere at
        // each ring avoids inflating the entire hull's bounding box.
        let mut extent = (high - low).len() * 0.5 + 0.4;
        for frame in &frames {
            if frame.kind.deployable_gear() {
                extent = extent.max(
                    (frame.center - midpoint).len() + Linkage::for_part(frame.kind).swing_radius,
                );
            }
        }
        // A single rigid part has no joints that can bend. Its convex
        // pieces give a much tighter rotation-safe sphere than the
        // corners of the ground site's bounding box. Bell crush only
        // removes volume. Keep the full envelope for moving linkages
        // and for assemblies that may deflect during the search.
        let coast_extent =
            if frames.len() == 1 && !frames[0].kind.deployable_gear() && !solids.is_empty() {
                solids
                    .iter()
                    .map(|solid| {
                        let (offset, r) = solid.piece.bounds();
                        (offset - midpoint).len() + r
                    })
                    .fold(0., f64::max)
                    + crate::encounter::SUPPORT_BAND
            } else {
                extent
            };
        Self {
            damage: vec![0; frames.len()],
            shape: std::sync::Arc::new(Shape {
                folds: Vec::new(),
                shifts: Vec::new(),
                frames,
                features,
                solids,
                coast_extent,
                half,
                gear_stop: std::sync::OnceLock::new(),
                cells,
            }),
            midpoint,
            extent,
            points: Vec::with_capacity(capacity),
            stamp: None,
            last_push: f64::NEG_INFINITY,
            onset: f64::NEG_INFINITY,
            fold_center: None,
            fuel_shift: Vec3::ZERO,
            excursion: [0.; 2],
            last_probe: None,
            poses: Vec::new(),
            growth: 0.,
            dirty_sites: false,
            transient_pose: false,
        }
    }

    pub fn linked(instances: &[Instance], structure: &Structure, row: usize) -> Self {
        let mut hull = Self::new(instances);
        for (slot, parent, id) in structure.attachments(row) {
            hull.set_link(slot, parent, id);
        }
        hull
    }

    pub fn set_link(&mut self, slot: usize, parent: usize, id: usize) {
        let shape = std::sync::Arc::get_mut(&mut self.shape).unwrap();
        if shape.frames[slot].column != shape.frames[parent].column
            && shape.frames[slot].host.is_none()
        {
            shape.frames[slot].host = Some(parent);
        }
        shape.frames[slot].id = id;
    }

    pub fn id(&self, slot: usize) -> usize {
        self.shape.frames[slot].id
    }

    /// A recessed strut and its tyre share one physical bay. Only the
    /// actual host of this copy may contain the folded assembly.
    pub fn wheel_bay(&self, solid: &Solid) -> Option<WheelBay> {
        let (Link::Wheel | Link::Tyre) = solid.gear? else {
            return None;
        };
        let frame = self.shape.frames[solid.slot];
        let out = frame.right.cross(frame.axis).normalized();
        let mouth = frame.center - out * (0.5 * f64::from(frame.kind.spec().mount_depth));
        Some(WheelBay {
            inset: WheelLink::new(frame.kind.spec()).inset,
            host: frame.host,
            mouth,
            out,
        })
    }

    pub(super) fn linkage(&self, slot: usize) -> Linkage {
        Linkage::for_part(self.shape.frames[slot].kind)
    }

    /// One actuator phase per vehicle. A common speed limit must protect
    /// the fastest shoe even on a vessel carrying several sizes of ring.
    pub(super) fn link_scale(&self) -> f64 {
        self.shape
            .frames
            .iter()
            .filter(|f| f.kind.deployable_gear())
            .map(|f| Linkage::for_part(f.kind).scale)
            .fold(1., f64::max)
    }

    /// Only the rest geometry enters this limit. A cloned forecast
    /// shares the same shape and a crushed support gets a new sweep.
    pub fn gear_stop(&self) -> f64 {
        *self
            .shape
            .gear_stop
            .get_or_init(|| super::gear::clear_phase(self))
    }

    pub fn shaft(&self, solid: &Solid) -> bool {
        solid.end == End::Ram
    }

    pub fn solids(&self) -> &[Solid] {
        &self.shape.solids
    }

    pub fn cells(&self) -> &[(usize, Cell)] {
        &self.shape.cells
    }

    pub fn member_piece(&self, solid: &Solid, gear: Gear) -> Piece {
        if let Some(link) = solid.gear
            && gear != Gear::Deployed
        {
            let frame = self.shape.frames[solid.slot];
            let pose = gear.pose();
            return match link {
                Link::Sole(leg) => leg.sole(frame, pose),
                Link::Strut(leg) => leg.strut(frame, pose),
                Link::Wheel | Link::Tyre => solid.piece.deformed(frame.wheel_motion(pose)),
            };
        }
        solid.piece
    }

    /// Rest-frame center of the bearing plane, normal and outward
    /// direction of one leg. Both the broad phase and the exact bake must use
    /// this frame even if a clone currently has elastic deflections.
    pub fn gear_frame(&self, solid: &Solid) -> Option<(Vec3, Vec3, Vec3)> {
        let (Link::Strut(leg) | Link::Sole(leg)) = solid.gear? else {
            return None;
        };
        let f = self.shape.frames[solid.slot];
        let half = f64::from(f.hardware().height) * 0.5;
        Some((
            f.center + f.axis * (half - HINGE_DEPTH),
            f.axis,
            leg.radial(f).normalized(),
        ))
    }

    pub fn hinge_axis(&self, solid: &Solid) -> Vec3 {
        if let Some(Link::Strut(leg)) = solid.gear {
            let f = self.shape.frames[solid.slot];
            self.pose(solid.slot).direction(f.axis.cross(leg.radial(f)))
        } else {
            Vec3::ZERO
        }
    }

    pub fn drive(&self, feature: usize, at: Vec3, gear: Gear) -> Vec3 {
        if !gear.moving() {
            return Vec3::ZERO;
        }
        let Some(s) = self.shape.solids.get(feature) else {
            return Vec3::ZERO;
        };
        let Some(link) = s.gear else {
            return Vec3::ZERO;
        };
        let frame = self.shape.frames[s.slot];
        let bend = self.pose(s.slot);
        let leg_pose = gear.pose();
        match link {
            Link::Sole(_) | Link::Tyre => bend.direction(link.speed(frame, leg_pose, Vec3::ZERO)),
            Link::Wheel => {
                bend.direction(frame.right)
                    .cross(at - bend.point(frame.wheel_pivot()))
                    * leg_pose.wheel_rate
            }
            Link::Strut(leg) => {
                self.hinge_axis(s).cross(at - bend.point(leg.hinge(frame))) * leg_pose.rate
            }
        }
    }

    pub fn poses(&self) -> &[PartPose] {
        &self.poses
    }

    pub fn pose(&self, slot: usize) -> PartPose {
        self.poses.get(slot).copied().unwrap_or(PartPose::IDENTITY)
    }

    pub fn member(&self, slot: usize) -> (Part, Vec3) {
        let frame = self.shape.frames[slot];
        // The intercraft excursion bound measures angular reach from here.
        // A tractor rotates about its elastic node, aft of the mid-plane.
        let pivot = if matches!(frame.fit, Fit::AxialMass { .. }) && frame.kind.tractor() {
            frame.flex_center()
        } else {
            frame.center
        };
        (frame.kind, self.pose(slot).point(pivot))
    }

    pub(super) fn wheel_scale(&self, slot: usize) -> f64 {
        let frame = self.shape.frames[slot];
        match frame.fit {
            Fit::Tank(shape) => frame.kind.equipment_scale(Some(shape)),
            _ => 1.,
        }
    }

    pub fn load_center(&self, slot: usize) -> Vec3 {
        let frame = self.shape.frames[slot];
        self.pose(slot)
            .point(frame.center + frame.load_offset(self.shape.fold(slot)))
    }

    /// Preserve the line of action of an impulse still travelling
    /// through the frame when its member divides or folds further.
    pub fn shift_pulse(&self, slot: usize, next: PartCrush, pulse: &mut super::Impact) {
        let old = self.shape.fold(slot);
        if next.section != ShellSection::Whole && old != next && pulse.force != Vec3::ZERO {
            let p = self.shape.frames[slot];
            let arm = self
                .pose(slot)
                .direction(p.load_offset(old) - p.load_offset(next));
            pulse.torque = pulse.torque + arm.cross(pulse.force);
        }
    }

    pub fn shift_pending(&self, crush: &Crush, pending: &mut [super::Impact]) {
        if !self.shape.folds.is_empty() {
            for (slot, pulse) in pending.iter_mut().enumerate() {
                if self.shape.fold(slot).section != ShellSection::Whole {
                    self.shift_pulse(slot, self.current_fold(slot, crush), pulse);
                }
            }
        }
    }

    /// A vent or explosion originates at the surviving shell midpoint.
    pub fn release_site(&self, slot: usize) -> (Part, Vec3) {
        let frame = self.shape.frames[slot];
        let fold = self.shape.fold(slot);
        let pose = self.pose(slot);
        (
            frame.kind,
            pose.point(frame.center) + pose.direction(fold.center_offset(frame)),
        )
    }

    /// Inventory scale used for a leak or a slow burn. A transverse tear
    /// divides the original liquid pools equally before either side vents.
    pub fn release_capacity(&self, slot: usize) -> f64 {
        let full = self.shape.frames[slot].hardware().fuel;
        if self.shape.fold(slot).section == ShellSection::Whole {
            full
        } else {
            0.5 * full
        }
    }

    /// Width at the surviving section's midpoint. A stretched or reverse
    /// taper and a dent must move the spray outlet with the mesh.
    pub fn release_radius(&self, slot: usize) -> f32 {
        let frame = self.shape.frames[slot];
        if frame.kind.natural() {
            // The central ring follows the receding equator.
            return self.shape.features[self.shape.features.len() / 2].radius as f32;
        }
        let s = frame.hardware();
        let fold = self.shape.fold(slot);
        let cut = s.split_station(fold.radial()) as f32;
        let t = match fold.section {
            ShellSection::Whole => 0.5,
            ShellSection::Fore => 0.5 * cut,
            ShellSection::Aft => 0.5 * (1. + cut),
        };
        let r = if frame.kind.adapter() {
            s.adapter_radius(t * s.height)
        } else {
            0.5 * (s.top_width + (s.bottom_width - s.top_width) * t)
        };
        (r - fold.radial()).max(0.01)
    }

    /// A connector is addressed by permanent hull id, while a collision
    /// refers to its current physical slot. The mating face is the +Y cap.
    pub fn port(&self, slot: usize) -> Option<(usize, Vec3, Vec3, i32)> {
        let f = self.shape.frames.get(slot)?;
        if !f.kind.docking_port() || self.damage[slot] >= 100 {
            return None;
        }
        let pose = self.pose(slot);
        let axis = pose.direction(f.axis);
        Some((
            f.id,
            pose.point(f.center) + axis * (0.5 * f64::from(f.hardware().height)),
            axis,
            // Both stock carrier adapters terminate at the common NDS
            // sealing diameter. Union hardware uses its installed size.
            if f.kind == Part::UnionPort {
                match f.fit {
                    Fit::Tank(t) => t.top_um,
                    _ => 1_600_000,
                }
            } else {
                1_600_000
            },
        ))
    }

    pub fn member_axis(&self, slot: usize) -> Vec3 {
        self.pose(slot).direction(self.shape.frames[slot].axis)
    }

    pub fn member_right(&self, slot: usize) -> Vec3 {
        self.pose(slot).direction(self.shape.frames[slot].right)
    }

    /// Pose by permanent pad ordinal. Keep baked rings and convex pieces
    /// immutable across reader snapshots. Unloaded coasts need no poses.
    #[cfg(test)]
    pub fn deform(&mut self, values: &[Deflection]) -> bool {
        self.articulate(values, &[])
    }

    pub fn articulate(&mut self, values: &[Deflection], rig: &[PartPose]) -> bool {
        self.set_poses(values, rig).is_some()
    }

    /// A newly freed singleton takes the pre-tear pose straight from
    /// its parent. There is no surviving structural frame to refit.
    pub fn inherit_torn_pose(&mut self, parent: Deflection, rig: &[PartPose]) -> bool {
        debug_assert_eq!(self.shape.frames.len(), 1);
        self.install_poses(&[parent], rig, true).is_some()
    }

    /// Advance an already paired hull and airframe. A new stage or fragment
    /// still installs its whole geometry with update_sites.
    pub fn update_geometry(
        &mut self,
        values: &[Deflection],
        rig: &[PartPose],
        air: &mut crate::airframe::Airframe,
        row: usize,
    ) -> bool {
        let Some(changed) = self.set_poses(values, rig) else {
            return false;
        };
        if !changed.is_empty() {
            self.update_range(air, row, changed);
        }
        true
    }

    // Compare in physical slot order while overwriting the previous poses.
    // Keep the entire span between the first and last changes. Widely
    // separated changes fall back to the same dense walk as a full rebuild.
    fn set_poses(
        &mut self,
        values: &[Deflection],
        rig: &[PartPose],
    ) -> Option<std::ops::Range<usize>> {
        self.install_poses(values, rig, false)
    }

    fn install_poses(
        &mut self,
        values: &[Deflection],
        rig: &[PartPose],
        parent_pose: bool,
    ) -> Option<std::ops::Range<usize>> {
        let frames = &self.shape.frames;
        let bent = |p: &Frame| values[p.id] != Deflection::default();
        let active = if rig.is_empty() {
            frames.iter().position(bent)
        } else {
            None
        };
        let transient = !rig.is_empty() || active.is_some();
        let dirty = std::mem::take(&mut self.dirty_sites);
        let old = std::mem::replace(&mut self.transient_pose, transient);
        if !dirty && !old && !transient {
            return None;
        }
        let n = self.shape.frames.len();
        self.growth = 0.;
        if self.shape.shifts.is_empty() && !transient {
            self.poses.clear();
            return Some(0..n);
        }
        // In a loaded airframe both ends usually move on every step.
        // Guessing dense is always safe. Skip comparisons and the search
        // for joint and crush offsets when the entire span is flexing.
        if active == Some(0)
            && self.shape.folds.is_empty()
            && self.shape.shifts.is_empty()
            && bent(&frames[n - 1])
        {
            self.poses.clear();
            self.poses.extend(frames.iter().map(|p| {
                let d = values[p.id];
                self.growth = self
                    .growth
                    .max(d.translation.len() + d.rotation.len() * p.reach);
                PartPose::new(p.flex_center(), d)
            }));
            return Some(0..n);
        }
        // Folds change radii and mass distribution independently of pose.
        let reuse = !dirty && self.shape.folds.is_empty() && self.poses.len() == n;
        self.poses.resize(n, PartPose::IDENTITY);
        let mut first = n;
        let mut end = 0;
        for (i, (p, previous)) in frames.iter().zip(&mut self.poses).enumerate() {
            let mut d = values[p.id];
            if !parent_pose
                && let Some(&fold) = self.shape.folds.get(i)
                && fold.section != ShellSection::Whole
            {
                let mut delta = p.load_offset(fold) - p.load_offset(PartCrush::default());
                if let Some(rest) = rig.get(p.id) {
                    delta = rest.direction(delta);
                }
                d.translation = d.translation - d.rotation.cross(delta);
            }
            if let Some(offset) = self.shape.shifts.get(i) {
                d.translation = d.translation + *offset;
            }
            let next = if let Some(rest) = rig.get(p.id) {
                let at = rest.point(p.flex_center());
                // Translation of the member centre and rotation of the
                // furthest tip are distinct contributions to the bound.
                self.growth = self.growth.max(
                    (at - p.center).len()
                        + rest.reach_change(p.reach)
                        + d.translation.len()
                        + d.rotation.len() * p.reach,
                );
                rest.then(PartPose::new(at, d))
            } else {
                PartPose::new(p.flex_center(), d)
            };
            self.growth = self
                .growth
                .max(d.translation.len() + d.rotation.len() * p.reach);
            if !reuse || !previous.same_bits(next) {
                first = first.min(i);
                end = i + 1;
                *previous = next;
            }
        }
        Some(first.min(end)..end)
    }

    pub fn update_sites(&self, air: &mut crate::airframe::Airframe, row: usize) {
        self.update_range(air, row, 0..self.shape.frames.len());
    }

    fn update_range(
        &self,
        air: &mut crate::airframe::Airframe,
        row: usize,
        changed: std::ops::Range<usize>,
    ) {
        for i in changed.clone() {
            let f = &self.shape.frames[i];
            let motion = self.pose(i);
            let axis = motion.direction(f.axis);
            let mut center = motion.point(f.center);
            if !self.shape.folds.is_empty() {
                let mut fold = self.shape.fold(i);
                // A folded nozzle leaves the motor mass in its casing.
                if !f.tank() && !f.nose {
                    fold.axial = 0.;
                }
                if fold.inset != [0.; 2]
                    || fold.axial > 0.
                    || fold.section != ShellSection::Whole
                    || fold.fins != [0; 4] && f.kind.spec().fins
                {
                    air.reshape(row, i, f.hardware(), fold);
                    center = center + motion.direction(fold.center_offset(*f));
                }
            }
            air.reposition_fitted(row, i, center, axis, motion.direction(f.right), || {
                Some((f.hardware(), self.shape.fold(i)))
            });
        }
        air.refresh_changed_exposure(row, changed);
    }

    #[cfg(test)]
    pub fn apply_damage(&mut self, loss: &[f64]) -> bool {
        self.apply_wear(loss, &Crush::default())
    }

    /// Only committed plastic work can shorten an envelope. A second
    /// application at the same physical IDs makes no further changes.
    pub fn apply_wear(&mut self, loss: &[f64], crush: &Crush) -> bool {
        let mut changed = false;
        let mut failed = false;
        let mut folded = false;
        for (slot, frame) in self.shape.frames.iter().enumerate() {
            let old = self.damage[slot];
            let current = percent(loss[frame.id]);
            changed |= current != old;
            failed |= current == 100 && old < 100;
            folded |= frame.fold(crush) != self.shape.fold(slot)
                || crush.shift(frame.id)
                    != self.shape.shifts.get(slot).copied().unwrap_or_default();
        }
        if failed || folded {
            let shape = std::sync::Arc::make_mut(&mut self.shape);
            shape.gear_stop.take();
            for slot in 0..shape.frames.len() {
                let frame = shape.frames[slot];
                if matches!(frame.kind.spec().profile, Profile::Adapter { .. }) {
                    let section = frame.fold(crush).section;
                    if section != shape.fold(slot).section {
                        shape.cut_adapter(slot, section);
                    }
                }
            }
            let delta = |slot: usize, frame: Frame| {
                let old = shape.folds.get(slot).copied().unwrap_or_default();
                let new = frame.fold(crush);
                let depth = f64::from(new.axial) - f64::from(old.axial);
                let side = (old.inset != new.inset).then(|| {
                    (
                        new.offset(frame) - old.offset(frame),
                        f64::from(new.radial()) - f64::from(old.radial()),
                        f64::from(frame.hardware().width * 0.5 - new.radial()),
                    )
                });
                // Rebuilds start from the full shell. An existing section
                // may dent again but never shortens axially a second time.
                let (tip, base) = if old.section == new.section || !frame.tank() {
                    (0., depth)
                } else {
                    debug_assert_eq!(old.section, ShellSection::Whole);
                    let trim = new.cut_depth(frame);
                    if new.section == ShellSection::Fore {
                        (0., depth + trim)
                    } else {
                        (trim, depth)
                    }
                };
                let growth = if frame.nose && depth > 0. {
                    let stroke = frame.kind.crush_depth();
                    let nose =
                        f64::from(new.nose_depth(stroke)) - f64::from(old.nose_depth(stroke));
                    nose * f64::from(PartCrush::CAP_SLOPE)
                } else {
                    0.
                };
                let split = if old.section != new.section && frame.tank() {
                    let s = frame.hardware();
                    let t = s.split_station(new.radial());
                    0.5 * f64::from(s.bottom_width - s.top_width)
                        * if tip > 0. { t } else { 1. - t }
                } else {
                    0.
                };
                (tip, base, side, growth, split)
            };
            let retract = |slot: usize, fin: Fin| {
                let old = shape.folds.get(slot).copied().unwrap_or_default();
                let frame = shape.frames[slot];
                let new = frame.fold(crush);
                f64::from(fin.tip(old)) - f64::from(fin.tip(new))
            };
            let mut next_cell = 0;
            shape.solids.retain_mut(|solid| {
                if solid.end == End::Ram {
                    return true;
                }
                let frame = shape.frames[solid.slot];
                if let Some(fin) = solid.fin {
                    solid.piece.fold_fin(retract(solid.slot, fin));
                } else if folded && (solid.end != End::Fixed || frame.wall()) {
                    let (tip, amount, side, growth, split) = delta(solid.slot, frame);
                    if tip > 0. {
                        solid.piece.crush_cap(tip, split);
                    }
                    let shorten = amount > 0. && solid.end != End::Fixed;
                    if shorten {
                        match solid.end {
                            End::Nose => solid.piece.crush_cap(amount, growth),
                            End::Shell | End::Bell => solid
                                .piece
                                .crush_base(amount, if tip == 0. { split } else { 0. }),
                            End::Fixed | End::Ram => unreachable!(),
                        }
                    }
                    if let Some((shift, shrink, radius)) = side {
                        if solid.end == End::Bell
                            && let Profile::Engine { cluster } = frame.kind.spec().profile
                        {
                            // Bell exits and thrust lines stay fixed. Only the
                            // single bell shares a wide rim with its mount.
                            if !cluster {
                                solid.piece.trim_throat(shrink * 2.);
                            }
                        } else if frame.tank() && !frame.hardware().tapered() {
                            solid.piece.narrow(shift, radius);
                        } else {
                            solid.piece.inset_section(shift, shrink);
                        }
                    }
                    if solid.end != End::Bell && (shorten || tip > 0. || side.is_some()) {
                        // Sealed sections and cells are baked in the same
                        // order. Update every taper, skipping open bells.
                        while shape.cells[next_cell].0 < solid.slot {
                            next_cell += 1;
                        }
                        let cell = &mut shape.cells[next_cell];
                        debug_assert_eq!(cell.0, solid.slot);
                        cell.1 = Cell::new(solid.piece).unwrap();
                        next_cell += 1;
                    }
                }
                if self.damage[solid.slot] < 100 && loss[frame.id] >= 1. {
                    if solid.gear.is_some() {
                        return false;
                    }
                    if let Some(scale) = frame.kind.spec().failed_rail_scale() {
                        solid.piece.fold_rail(f64::from(scale));
                    }
                }
                true
            });
            shape.features.retain_mut(|site| {
                let frame = shape.frames[site.part];
                if let Some(fin) = site.fin {
                    site.at = site.at - fin.axis(frame) * retract(site.part, fin);
                } else if folded && (site.moving_end || frame.wall() || frame.kind.can_tear()) {
                    let (tip, depth, side, growth, split) = delta(site.part, frame);
                    if tip > 0. && !site.moving_end {
                        site.at = site.at - frame.axis * tip;
                        site.radius += split;
                    }
                    if site.moving_end {
                        site.at = site.at + frame.end_axis() * depth;
                        site.radius += growth - if tip == 0. { split } else { 0. };
                    }
                    let outlet = site.moving_end
                        && frame.exposed
                        && matches!(frame.kind.spec().profile, Profile::Engine { .. });
                    if let Some((shift, shrink, radius)) = side
                        && !outlet
                    {
                        site.at = site.at + shift;
                        if frame.tank() && !frame.hardware().tapered() {
                            site.radius = radius;
                        } else if site.radius > 0. {
                            site.radius -= shrink;
                        } else {
                            let [h, r] = frame.hardware().booster_shell()[2];
                            site.at = site.at - frame.axis * (shrink * f64::from(h) / f64::from(r));
                        }
                    }
                }
                if self.damage[site.part] < 100 && loss[frame.id] >= 1. {
                    if site.gear.is_some() {
                        return false;
                    }
                    if let Some(scale) = frame.kind.spec().failed_rail_scale() {
                        let front = frame.right.cross(frame.axis);
                        let z = (site.at - frame.center).dot(front);
                        site.at = site.at + front * (z * (f64::from(scale) - 1.));
                    }
                }
                true
            });
            if folded {
                shape.shorten(crush);
                self.dirty_sites = true;
            }
        }
        if changed || folded {
            self.invalidate_contact();
            for (frame, value) in self.shape.frames.iter().zip(&mut self.damage) {
                *value = percent(loss[frame.id]);
            }
        }
        changed || folded
    }

    pub fn destroyed(&self, failed: &crate::craft::Slots) -> bool {
        let mut pod_lost = false;
        let mut surviving = false;
        for (frame, &damage) in self.shape.frames.iter().zip(&self.damage) {
            let working = damage < 100 && !failed.contains(frame.id);
            if frame.kind.command() {
                if working {
                    return false;
                }
                pod_lost = true;
            }
            surviving |= working;
        }
        pod_lost || !surviving
    }

    pub fn worst_hit(&self) -> Option<(Part, u8)> {
        self.shape
            .frames
            .iter()
            .zip(&self.damage)
            .filter(|&(_, &loss)| loss > 0)
            .max_by_key(|&(_, &loss)| loss)
            .map(|(frame, &loss)| (frame.kind, loss))
    }

    /// Read-only assembly inspection on a flat plane. Terrain sites are
    /// baked deployed, including each sole corner and tyre shoulder. Return
    /// the lowest other feature so e.g. a bell cannot masquerade as a foot.
    pub(super) fn deployed_sites(
        &self,
        up: Vec3,
        mut support: impl FnMut(usize, u8, Vec3),
    ) -> Option<(usize, f64)> {
        let mut other = None;
        for site in &self.shape.features {
            let frame = self.shape.frames[site.part];
            let spec = frame.kind.spec();
            let out = frame.right.cross(frame.axis);
            let offset = site.at - frame.center;
            let unit = match site.gear {
                Some(Link::Sole(leg)) if frame.axis.dot(up) > 0. => {
                    // Only the underside of the shoe, never its pin or top.
                    let pin = leg.pin(frame, Gear::Deployed.pose());
                    ((site.at - pin).dot(frame.axis) < -SOLE_DROP).then_some(leg.0)
                }
                // As in the rolling contact law, reject inverted wheels
                // and folding forks. Fixed strut points lie on the mount.
                Some(Link::Tyre) | None
                    if spec.runway_wheel
                        && out.dot(up) < -0.55
                        && offset.dot(out) > -0.5 * f64::from(spec.mount_depth) + 1e-6 =>
                {
                    Some(u8::from(spec.wheels().twin && offset.dot(frame.right) > 0.))
                }
                _ => None,
            };
            if let Some(unit) = unit {
                support(site.part, unit, site.at);
            } else {
                // A circular rim reaches below its centre when tilted.
                let height = up.dot(site.at) - site.radius * up.cross(frame.axis).len();
                if other.is_none_or(|(_, low)| height < low) {
                    other = Some((site.part, height));
                }
            }
        }
        other
    }

    /// Conservative extent about a moving mass center, for both gear poses.
    pub fn radius(&self, center: Vec3) -> f64 {
        self.extent + self.growth + (self.midpoint - center).len()
    }

    /// Seat a passive undercarriage on the strip before releasing it.
    /// With slope tan(pitch), the tread height divided by cos(pitch)
    /// is z + slope*y. Forward and aft minima move in opposite directions.
    /// Do not balance on one axle or tip a sideways design onto its tail.
    pub(super) fn runway_pitch(&self, center: Vec3) -> f64 {
        let mut ends = [Vec::new(), Vec::new()];
        for f in &self.shape.features {
            let frame = self.shape.frames[f.part];
            if frame.kind.spec().undercarriage.is_none() || frame.right.cross(frame.axis).z > -0.55
            {
                continue;
            }
            let p = f.at - center;
            let end = usize::from(frame.center.y > center.y);
            if (p.y > 0.) == (end == 1) {
                ends[end].push(p);
            }
        }
        if ends.iter().any(Vec::is_empty) {
            return 0.;
        }
        let gap = |slope: f64| {
            let lowest = |ps: &[Vec3]| {
                ps.iter()
                    .map(|p| p.z + slope * p.y)
                    .fold(f64::INFINITY, f64::min)
            };
            lowest(&ends[1]) - lowest(&ends[0])
        };
        // A steeper stance than 1 in 4 is outside the runway setup.
        let (mut lo, mut hi) = (-0.25, 0.25);
        if gap(lo) > 0. || gap(hi) < 0. || gap(0.) == 0. {
            return 0.;
        }
        for _ in 0..32 {
            let mid = (lo + hi) * 0.5;
            if gap(mid) < 0. {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        ((lo + hi) * 0.5).atan()
    }

    /// Offset from the current mass center and half extents in the query
    /// axes. Flex can move a point in any direction, so expand by its
    /// displacement bound after projecting the rest box.
    pub fn enclosure(&self, basis: Basis, center: Vec3) -> (Vec3, Vec3) {
        let size = self.shape.half;
        let abs = |v: Vec3| Vec3::new(v.x.abs(), v.y.abs(), v.z.abs());
        let half = abs(basis.right) * size.x
            + abs(basis.nose) * size.y
            + abs(basis.right.cross(basis.nose)) * size.z;
        let r = self.growth + 1e-9;
        (
            basis.world(self.midpoint - center),
            half + Vec3::new(r, r, r),
        )
    }

    pub fn coast_radius(&self, center: Vec3) -> f64 {
        self.shape.coast_extent + self.growth + (self.midpoint - center).len()
    }

    /// The floor has changed. Never reuse the old points or impulses.
    /// A body pushing at this very epoch can still be in continuous
    /// contact if the *new* gap is within the support skin.
    pub fn invalidate_surface(&mut self, time: f64) {
        let pushed = self.last_push == time;
        self.invalidate_contact();
        if pushed {
            self.last_push = time;
        }
    }

    pub fn invalidate_contact(&mut self) {
        self.stamp = None;
        self.last_push = f64::NEG_INFINITY;
        // A crushed fitting invalidates its support. The impact that
        // crushed it still bounds the sweep through this time.
        self.last_probe = None;
        self.points.clear();
    }

    // A single trial can include multiple landings. Keep the first
    // discontinuity for the common clock even if another foot lands
    // later or the impact changes a contact shape.
    pub(super) fn begin_motion(&mut self) {
        self.onset = f64::NEG_INFINITY;
        self.fold_center = None;
        self.fuel_shift = Vec3::ZERO;
        self.excursion = [0.; 2];
    }

    pub(super) fn response_interval<'a>(
        &'a mut self,
        dt: f64,
        coupled: Option<&'a crate::craft::structure::PressureFactor>,
        coast: impl FnOnce() -> bool,
    ) -> crate::craft::structure::ResponseInterval<'a> {
        let collect =
            dt > crate::craft::structure::RESPONSE_STEP && self.damage.len() > 1 && coast();
        crate::craft::structure::ResponseInterval {
            dt,
            coupled,
            excursion: collect.then_some(&mut self.excursion),
            rebound: false,
        }
    }

    pub(super) fn onset(&self) -> f64 {
        self.onset
    }

    /// A projection or support impulse can change the endpoint
    /// independently of smooth acceleration along the approach.
    pub(super) fn pushed_since(&self, start: f64) -> bool {
        self.last_push > start || self.onset > start
    }

    /// A hint for sweep order only. The new poses and support plane
    /// still have to pass the full contact checks.
    pub(super) fn first_wall(&self, time: f64) -> Option<usize> {
        if self.last_push != time {
            return None;
        }
        self.points.iter().find_map(|p| {
            p.building
                .filter(|_| p.push > 0. || !p.separating)
                .map(|c| usize::from(c.block))
        })
    }

    pub(super) fn building_support(&self, time: f64, pair: BuildingPair) -> Option<(Vec3, bool)> {
        let loaded = self.last_push == time;
        // A flexible member can pull away during the advance to a predicted
        // hit. Only two consecutive probes may keep that unloaded witness.
        if !loaded && self.rechecking(time) != Some(Recheck::Repeated) {
            return None;
        }
        self.points
            .iter()
            .find(|p| p.building == Some(pair) && (!loaded || p.push > 0. || !p.separating))
            .map(|p| (p.normal, loaded))
    }

    pub fn recent_rigid_support(&self, time: f64) -> bool {
        self.shape.frames.len() == 1
            && (0. ..=2. * crate::craft::structure::RESPONSE_STEP)
                .contains(&(time - self.last_push))
    }

    pub fn rolling_rim(
        &self,
        (a, from, x): (GroundPatch, Vec3, Basis),
        (b, to, y): (GroundPatch, Vec3, Basis),
        center: Vec3,
        gear: GearView<'_>,
        band: f64,
        sag: f64,
    ) -> bool {
        let start = x.local(from - a.offset) - center;
        let end = y.local(to - b.offset) - center;
        let r = a.body.radius();
        let mut found = false;
        for f in &self.shape.features {
            let gear = gear.at(f.part);
            if f.gear.is_some() && gear == Gear::Missing {
                continue;
            }
            let (f, frame) = self.shape.posed(f, &self.poses, gear.pose());
            let first = start + f.nearest(start, &frame);
            let last = end + f.nearest(end, &frame);
            // A lower bound on the clearance of the entire feature
            // even when the nearest material point changes.
            if first.dot(first).min(last.dot(last)) > (r + sag + band).powi(2) {
                continue;
            }
            if found
                || f.radius <= 0.
                || first.dot(frame.axis).abs().max(last.dot(frame.axis).abs()) > 0.7 * r
                || (first.len() - r).abs().max((last.len() - r).abs()) > band
            {
                return false;
            }
            found = true;
        }
        found
    }

    pub fn gentle_return(
        &self,
        (a, from, x): (GroundPatch, Vec3, Basis),
        (b, to, y): (GroundPatch, Vec3, Basis),
        center: Vec3,
        gear: GearView<'_>,
        room: f64,
    ) -> bool {
        let start = x.local(from - a.offset) - center;
        let end = y.local(to - b.offset) - center;
        // The same material point must be close in both poses. Measuring
        // the nearest point independently can switch ends of a spinning
        // cylinder and hide the speed of the incoming end.
        let mut slow = true;
        self.shape
            .visit(b.body, end, Vec3::ZERO, gear, &self.poses, |p, _, _, _| {
                slow &= (start + p).len() - (end + p).len() <= room;
            });
        slow
    }

    // The effects of the early return in solve() above 1 cm, for
    // a hull without gear, buildings or a reacting contact.
    pub(super) fn clear_airborne(&mut self, attitude: &mut Attitude) {
        attitude.parts.fill(Loads::default());
        self.stamp = None;
        self.points.clear();
    }

    /// Use the manifold margin only to maintain a real, consecutive
    /// contact. Neither a close flyby nor a new shape can claim it.
    pub fn carrying_load(&self, time: f64, gap: f64) -> bool {
        gap <= SKIN && (time - self.last_push).abs() <= 1e-9
    }

    /// Body-frame arms of tyres loaded by the terrain in this solve.
    /// A runner also has a rolling direction, and a fork shares the
    /// wheel's part type. Only a tread satisfies both tests.
    pub(super) fn loaded_treads(&self, time: f64) -> impl Iterator<Item = Vec3> {
        self.points.iter().filter_map(move |p| {
            (self.last_push == time
                && p.push > 0.
                && p.building.is_none()
                && p.roll != Vec3::ZERO
                && self.shape.frames[p.part].kind.spec().runway_wheel)
                .then_some(p.arm)
        })
    }

    /// A predicted touch can withdraw as the structure advances to
    /// the same epoch. This hint can only shorten the next integration.
    /// It never admits an impulse or reuses a previous support.
    pub fn probed(&mut self, from: f64, time: f64) {
        let kind = if self.last_probe.is_some_and(|(at, _)| at == from) && self.last_push != from {
            Recheck::Repeated
        } else {
            Recheck::First
        };
        self.last_probe = Some((time, kind));
    }

    pub fn rechecking(&self, time: f64) -> Option<Recheck> {
        let (at, kind) = self.last_probe?;
        (time == at && !self.poses.is_empty()).then_some(kind)
    }

    // Folding moves the mass centre within the assembly. A neighbouring
    // fitting can then lie below the pad even when the struck wall is
    // separating. Remove that overlap at the fold, without another impulse.
    pub(super) fn support_fold<'a>(
        &mut self,
        patch: GroundPatch,
        arc: &super::Arc,
        basis: Basis,
        center: Vec3,
        gear: impl Into<GearView<'a>>,
        folding: bool,
    ) -> Vec3 {
        let gear = gear.into();
        let Some(approach) = self.fold_center else {
            return Vec3::ZERO;
        };
        let pos = arc.local.r;
        let gap = self.clearance(patch, pos, basis, center, gear);
        let walls = self.buildings(arc.body, pos, arc.time, basis, center, gear);
        let shift = if folding && gap > 0. && walls.is_empty() {
            (pos - patch.offset).normalized() * -gap
        } else {
            patch.project(pos, basis, gap, &walls) - pos
        };
        // The sweep ends on the undented hull. Exclude this change of
        // reference from the approach chord. The folded pose gets its
        // own simultaneous-contact check at the same epoch.
        self.fold_center = Some(approach + basis.local(shift));
        shift
    }

    /// A stand can transfer its load directly to the deck only when the
    /// current footprint surrounds the mass centre. Use the same rim samples
    /// and contact band as the moving surface solve, without applying a kick.
    pub(super) fn balanced_on_deck(
        &self,
        pos: Vec3,
        basis: Basis,
        center: Vec3,
        gear: GearView<'_>,
    ) -> bool {
        let deck = GroundPatch::level(Body::Earth);
        if self.clearance(deck, pos, basis, center, gear).abs() > RESPONSE_GAP {
            return false;
        }
        let origin = basis.local(pos) - center;
        let mut arms = Vec::new();
        self.shape.visit(
            Body::Earth,
            origin,
            center,
            gear,
            &self.poses,
            |arm, _, _, _| arms.push(arm),
        );
        supported(arms.iter().copied(), basis.local(pos.normalized()))
    }

    pub fn clearance<'a>(
        &self,
        patch: GroundPatch,
        pos: Vec3,
        basis: Basis,
        center: Vec3,
        gear: impl Into<GearView<'a>>,
    ) -> f64 {
        let gear = gear.into();
        let origin = basis.local(pos - patch.offset) - center;
        let mut nearest = f64::INFINITY;
        let common = gear.summary().pose();
        let mut ring = (usize::MAX, Vec3::ZERO);
        // For a local point p, dropping |p|² from |origin + p|² gives a
        // lower bound. Allow for roundoff and the same flex displacement
        // as the hull enclosure before projecting any individual feature.
        let r2 = origin.dot(origin);
        let twice_radius = 2. * r2.sqrt();
        let lower = r2 * (1. - 64. * f64::EPSILON) - twice_radius * (self.growth + 1e-9);
        let twice_origin = origin * 2.;
        // Try the aft end first on an upright stack. Only the minimum
        // distance is used here, never the order of contact witnesses.
        for feature in self.shape.features.iter().rev() {
            let i = feature.part;
            let mut at = feature.at;
            if let Some(leg) = feature.gear {
                if gear.summary() == Gear::Missing {
                    continue;
                }
                let pose = if gear.mixed() {
                    gear.at(i).pose()
                } else {
                    common
                };
                at = leg.point(self.shape.frames[i], pose, at);
            }
            let pose = self.poses.get(i);
            if let Some(m) = pose {
                // The nearest point on any tilted rim is at most one
                // radius closer to the planet than its displaced centre.
                if lower + twice_origin.dot(at) - twice_radius * feature.radius.abs() > nearest {
                    continue;
                }
                at = m.point(at);
            }
            // A point needs no orientation. Only rotate the common axis once
            // per part, and its transverse reference on an axial approach.
            if feature.radius != 0. {
                let frame = &self.shape.frames[i];
                if ring.0 != i {
                    ring = (i, pose.map_or(frame.axis, |m| m.direction(frame.axis)));
                }
                at = feature.rim(origin, at, ring.1, || {
                    pose.map_or(frame.right, |m| m.direction(frame.right))
                });
            }
            let p = origin + at;
            nearest = nearest.min(p.dot(p));
        }
        nearest.sqrt() - patch.body.radius()
    }

    // Advance until the first foot meets the terrain. A pre-existing
    // impact can still require projection of the whole vehicle. Never
    // let the actuator add to that projection and bypass the torque cap.
    fn stroke(
        &self,
        patch: GroundPatch,
        pos: Vec3,
        basis: Basis,
        center: Vec3,
        initial: GearView<'_>,
        dt: f64,
    ) -> (f64, f64) {
        let clearance = |gear| self.clearance(patch, pos, basis, center, gear);
        let end = initial.after(dt);
        let gap = clearance(end);
        if gap >= 0. || !initial.summary().moving() {
            return (dt, gap);
        }
        let floor = clearance(initial).min(0.);
        // Close the final latch within the same tolerance as a
        // planted sole. Otherwise arbitrarily small remaining travel
        // can be cancelled at every step by the free fall of the body.
        if gap >= floor || (end.summary() == Gear::Deployed && gap + SKIN >= floor) {
            return (dt, gap);
        }
        // Ignore the bell and all other fixed supports in the root
        // search. Their gap can be identically equal to the floor.
        let origin = basis.local(pos - patch.offset) - center;
        let feet = |gear: GearView<'_>| {
            let common = gear.summary().pose();
            let mut nearest = f64::INFINITY;
            for site in &self.shape.features {
                if site.gear.is_none() || initial.mixed() && !initial.at(site.part).moving() {
                    continue;
                }
                let pose = if gear.mixed() {
                    gear.at(site.part).pose()
                } else {
                    common
                };
                let (p, frame) = self.shape.posed(site, &self.poses, pose);
                let r = origin + p.nearest(origin, &frame);
                nearest = nearest.min(r.dot(r));
            }
            nearest.sqrt() - patch.body.radius() - floor
        };
        let (mut lo, mut hi) = (0., dt);
        let (mut a, mut b) = (feet(initial), gap - floor);
        if a <= 1e-9 {
            return (0., floor);
        }
        for _ in 0..20 {
            let t = lo + (hi - lo) * (a / (a - b)).clamp(0.01, 0.99);
            let at = initial.after(t);
            let d = feet(at);
            if d.abs() < 1e-8 {
                return (t, floor + d.min(0.));
            }
            if d < 0. {
                hi = t;
                b = d;
            } else {
                lo = t;
                a = d;
            }
        }
        let last = initial.after(lo);
        (lo, clearance(last))
    }

    /// Reuse the actual terrain footprint for additional reactions
    /// caused by contact between bodies at the same epoch.
    pub fn footprint<'a>(
        &self,
        arc: super::Arc,
        terrain: &crate::terrain::Terrain,
        basis: Basis,
        center: Vec3,
        gear: impl Into<GearView<'a>>,
        mut accept: impl FnMut(usize, Vec3, Vec3, Vec3),
    ) {
        let gear = gear.into();
        let Some(patch) = arc.contact_patch(self.radius(center), terrain) else {
            return;
        };
        let origin = basis.local(arc.local.r - patch.offset) - center;
        self.shape.visit(
            patch.body,
            origin,
            center,
            gear,
            &self.poses,
            |arm, n, feature, drive| {
                accept(
                    feature.part,
                    basis.world(arm),
                    basis.world(n),
                    basis.world(drive),
                )
            },
        );
        for p in self.buildings(arc.body, arc.local.r, arc.time, basis, center, gear) {
            accept(
                p.slot,
                basis.world(p.arm),
                basis.world(p.normal),
                basis.world(p.drive),
            );
        }
    }

    #[cfg(test)]
    pub fn solve(
        &mut self,
        patch: GroundPatch,
        local: &mut State,
        attitude: &mut Attitude,
        props: Properties,
        surface: Surface<'_>,
    ) -> Contact {
        self.solve_from(patch, local, attitude, props, None, surface)
    }

    /// Both State fields are primary-relative. Work in rotating ground
    /// velocity, resolved in the vehicle axes. Projection removes geometric
    /// overlap without injecting kinetic energy into the velocity solve.
    pub(super) fn solve_from(
        &mut self,
        patch: GroundPatch,
        local: &mut State,
        attitude: &mut Attitude,
        props: Properties,
        start: Option<&RimStart>,
        Surface {
            terrain,
            end_gap,
            wheel_brake,
            rover,
            time,
            dt,
            loss,
            crush,
            gear: actuator,
            groups,
            applied,
            field,
            pulses,
        }: Surface<'_>,
    ) -> Contact {
        attitude.parts.fill(Loads::default());
        let previous = self.stamp.take();
        let basis = attitude.basis;
        let body = patch.body;
        let view = groups.view(*actuator);
        let (advance, gap) = if let Some(gap) = end_gap {
            debug_assert!(!actuator.requested());
            debug_assert_eq!(
                gap,
                self.clearance(patch, local.r, basis, props.center, view)
            );
            (0., gap)
        } else {
            self.stroke(patch, local.r, basis, props.center, view, dt)
        };
        groups.advance(actuator, advance);
        let stroke = *actuator;
        // Re-evaluate a stalled command at every accepted interval so
        // the motor can resume as soon as the load comes off.
        let gear = stroke.with_speed(1.);
        let link_scale = if gear.moving() { self.link_scale() } else { 1. };
        let buildings = self.buildings(body, local.r, time, basis, props.center, groups.view(gear));
        // Keep the original gap for ordinary support, seating and gear.
        // A curved crater wall may have crossed a real rim well before
        // that centre-based tangent reaches the vehicle.
        let wall = if let Some(start) = start
            && gap > SKIN
            && gap < rim::SEARCH_GAP
            && previous.is_none()
            && buildings.is_empty()
            && gear == Gear::Missing
            && applied == Vec3::ZERO
        {
            start.strike(
                self,
                patch,
                local,
                attitude,
                props,
                rim::Step {
                    time,
                    dt,
                    field,
                    terrain,
                },
            )
        } else {
            None
        };
        if wall.is_none()
            && buildings.is_empty()
            && gap > RESPONSE_GAP
            && !self.carrying_load(time - dt, gap)
        {
            // A short loss of contact on an elastic frame must not
            // accelerate the feet away from a descending vehicle.
            groups.map(actuator, |stroke| {
                let gear = stroke.with_speed(1.);
                if gap >= 0.01 {
                    gear
                } else if gear.extending() {
                    stroke
                } else {
                    gear.loaded(body.mu() / local.r.dot(local.r), link_scale)
                }
            });
            self.points.clear();
            return Contact::default();
        }
        let up = local.r.normalized();
        let position = wall.map_or_else(
            || patch.project(local.r, basis, gap, &buildings),
            |hit| local.r + hit.delta,
        );
        let mut motion = Motion {
            mode: field.mode(),
            vel: basis.local(local.v - body.surface_velocity(position)),
            spin: attitude.omega(props.inertia) - basis.local(body.rotation().spin()),
            inv_mass: props.mass.recip(),
            inv_i: props.inertia.inverse,
        };
        // A shallow, sustained landing can cross several points during the
        // free step. Projecting the deepest point first can lift the opposite
        // edge out of the patch and rock the hull forever between the two.
        let continuous = buildings.is_empty()
            && gap < 0.
            && previous.is_some_and(|p| {
                p.body == body && p.gear == gear && (time - p.time - dt).abs() < 1e-7
            });
        let footprint = if continuous && !gear.requested() && gap >= -0.5 * dt {
            local.r
        } else {
            position
        };
        let origin = basis.local(footprint - patch.offset) - props.center;
        let loaded = if gear.extending()
            && gear.moving()
            && basis.nose.dot(up) > 0.995
            && (stroke.stalled() || (motion.vel.len() < 0.2 && motion.spin.len() < 0.02))
        {
            // A standing ring must overcome vehicle weight and scrub all
            // four feet sideways. Elastic pulses can unload one foot for
            // a single sample. Use the steady load for breakaway only.
            let radius = local.r.len();
            let spin = body.surface_velocity(local.r);
            let g = (body.mu() / radius - spin.dot(spin)) / radius;
            let weight = props.mass * g - (applied + attitude.aero_force).dot(up);
            let pose = gear.pose();
            weight * link_scale * (pose.descent + FOOT_GRIP * pose.radial_speed.abs())
                > super::gear::TORQUE * pose.rate
        } else {
            false
        };
        // Under load the return stroke lowers the bell gently. Once
        // the last foot clears, the actuator regains free travel.
        groups.map(actuator, |stroke| {
            if loaded && stroke.stalled() {
                stroke
            } else {
                stroke
                    .with_speed(1.)
                    .loaded(body.mu() / local.r.dot(local.r), link_scale)
            }
        });
        let gear = *actuator;
        let view = groups.view(gear);
        let stamp = Stamp {
            time,
            dt,
            body,
            gear,
            mass: props.mass,
            position,
            basis,
        };
        let mut reuse = previous.is_some_and(|last| stamp.follows(&last));
        let ratio = previous.filter(|_| reuse).map_or(0., |last| dt / last.dt);
        let mut count = 0;
        let mut slow = true;
        let mut driven = false;
        let mut add = |arm: Vec3,
                       normal: Vec3,
                       slot: usize,
                       link: Option<Link>,
                       drive,
                       building,
                       fin,
                       radius| {
            let foot = link.is_some();
            let axis = motion.mode.axis(field.at(slot, arm + props.center));
            let mut next = motion.point(arm, normal, slot, foot, axis, drive);
            next.building = building;
            next.rim_radius = radius;
            let frame = self.shape.frames[slot];
            // Sample only hull strikes above the landing allowance.
            // Gear, buildings and sustained support keep their own laws.
            if next.rebound > 0.
                && building.is_none()
                && !foot
                && !frame.kind.spec().runway_wheel
                && !frame.kind.natural()
            {
                let site = position + basis.world(arm);
                let firmness = terrain.firmness(body, site, basis.world(normal), time);
                next.soil_share = 1. - firmness;
                next.rebound *= firmness;
            }
            if self.damage[slot] == 100 {
                next.rebound = 0.;
            }
            // A collapsed or inverted aircraft can strike the metalwork.
            // Only the tread may roll or take a wheel brake setting.
            if (frame.kind.spec().runway_wheel && !matches!(link, Some(Link::Wheel)))
                || frame.kind == Part::LandingSkid
            {
                let pose = self.poses.get(slot).copied().unwrap_or(PartPose::IDENTITY);
                let outward = pose.direction(frame.right.cross(frame.axis));
                if outward.dot(normal) < -0.55 {
                    let forward = pose.direction(frame.axis);
                    next.roll = (forward - normal * forward.dot(normal)).normalized();
                    let spec = frame.kind.spec();
                    // A fixed runner slides along its rails but resists
                    // lateral drift, including with the throttle closed.
                    next.grip = if frame.kind == Part::LandingSkid {
                        0.22
                    } else if wheel_brake || spec.hub_nm > 0. {
                        spec.wheels().braking
                    } else if spec.undercarriage.is_none() && building.is_some() {
                        0.022
                    } else {
                        spec.wheels().rolling
                    };
                    next.cushion = LAND_VERTICAL;
                }
            }
            if let Some(fin) = fin {
                self.shape
                    .yield_fin(&self.poses, &mut next, fin, &motion, crush);
            }
            if foot && view.at(slot).moving() {
                driven = true;
                // The return shoes slide outward. A locked foot
                // would lever the vehicle over on its opposite leg.
                if !view.at(slot).extending() {
                    next.grip = 0.15;
                }
            }
            let incoming = motion.at(arm, axis) + drive;
            slow &= incoming.dot(incoming) < 0.25;
            if let Some(old) = self.points.get_mut(count) {
                if reuse {
                    let delta = arm - old.arm;
                    reuse = old.building == next.building
                        && old.part == next.part
                        && old.grip == next.grip
                        && normal.dot(old.normal) > 0.99999
                        && delta.dot(delta) < 0.00015_f64.powi(2);
                    if reuse {
                        next.push = old.push * ratio;
                        let t = old.friction - normal * old.friction.dot(normal);
                        next.friction =
                            friction(t * ratio, Vec3::ZERO, normal, 0., next.grip * next.push);
                    }
                }
                *old = next;
            } else {
                self.points.push(next);
                reuse = false;
            }
            count += 1;
        };
        if let Some(hit) = wall {
            add(
                hit.arm,
                hit.normal,
                hit.slot,
                None,
                Vec3::ZERO,
                None,
                None,
                hit.radius,
            );
        } else {
            self.shape.visit(
                patch.body,
                origin,
                props.center,
                view,
                &self.poses,
                |arm, n, feature, drive| {
                    add(
                        arm,
                        n,
                        feature.part,
                        feature.gear,
                        drive,
                        None,
                        feature.fin,
                        feature.radius,
                    )
                },
            );
        }
        for p in &buildings {
            add(
                p.arm,
                p.normal,
                p.slot,
                self.shape.solids[p.pair.solid].gear,
                p.drive,
                Some(p.pair),
                self.shape.solids[p.pair.solid].fin,
                0.,
            );
        }
        reuse &= slow && count == self.points.len() && count > 0;
        if !driven && gear.moving() {
            groups.map(actuator, |g| g.with_speed(1.));
        }
        self.points.truncate(count);
        if let Some(drive) = rover {
            steer_treads(&mut self.points, drive);
        }
        // Revalidate the entire footprint before applying the first guess.
        // Cold starts spread support over the rim to avoid a spin bias.
        let before = motion;
        if !slow {
            self.yield_casings(&before, props.center, crush);
        }
        let seeded = !slow && self.yield_ends(&before, props.center, crush, dt);
        let brake = loaded && self.points.iter().any(|p| p.drive != Vec3::ZERO);
        let mut drive_scale = 1.;
        if brake {
            drive_scale = 0.;
            groups.map(actuator, |g| g.with_speed(0.));
            motion = before.support(&mut self.points, props.mass, false, 0.);
        } else {
            motion = before.support(&mut self.points, props.mass, reuse || seeded, 1.);
        }
        if !brake && gear.moving() {
            let full = resistance(&self.points);
            let rate = gear.pose().rate.abs();
            let budget = super::gear::TORQUE * rate * dt;
            if full > budget {
                let (limited, speed) =
                    limit_motor(before, &mut self.points, props.mass, full, budget);
                // The drive must overcome static friction to unlock.
                // Reject tiny strokes caused by vibration of the mount.
                let threshold = if stroke.stalled() { 1. } else { 0.6 };
                if speed > 0. && rate * speed < threshold * dt {
                    drive_scale = 0.;
                    motion = before.support(&mut self.points, props.mass, false, 0.);
                    groups.map(actuator, |g| g.with_speed(0.));
                } else {
                    drive_scale = speed;
                    motion = limited;
                    groups.map(actuator, |g| g.reduced(speed));
                }
            }
        }
        let mut result = Contact {
            seated: buildings.is_empty()
                && gap <= SKIN
                && self
                    .points
                    .first()
                    .is_some_and(|p| crush.paid(self.id(p.part)) > 0.),
            remaining: motion.mode.factor(),
            drive_idle: !actuator.requested() || (loaded && actuator.stalled()),
            #[cfg(test)]
            reused: reuse,
            ..Contact::default()
        };
        let mut total = Loads::default();
        let mut budget = super::impulse::Loss::default();
        if self.points.len() > 1 {
            for point in &self.points {
                let impulse = point.normal * point.push + point.friction;
                let mid = (before.at(point.arm, point.axis)
                    + motion.work_end(point.arm, point.axis))
                    * 0.5;
                budget.add(-impulse.dot(mid));
            }
        }
        let scale = budget.scale();
        let mut strongest = 0.;
        let mut loaded = crate::craft::Slots::new();
        let mut bent = false;
        let mut sample = None;
        let mut soil = super::ground_damage::Work::default();
        for point in &self.points {
            let impulse = point.normal * point.push + point.friction;
            if point.push == 0. && point.separating {
                continue;
            }
            result.touching = true;
            if let Some(hub) = point.motor {
                let traction =
                    point.friction.dot(point.roll) + Undercarriage::ROVER_RESISTANCE * point.push;
                result.wheel_work += traction.clamp(0., hub.impulse) * hub.speed;
            }
            let frame = &self.shape.frames[point.part];
            let incoming = before.at(point.arm, point.axis);
            let nonrolling = incoming - point.roll * incoming.dot(point.roll);
            result.speed = result.speed.max(nonrolling.len());
            if point.push > strongest {
                let closing = (-incoming.dot(point.normal)).max(0.);
                let velocity = motion.at(point.arm, point.axis) + point.drive * drive_scale;
                if let Some(slip) = feedback_slip(
                    velocity - point.roll * velocity.dot(point.roll),
                    point.normal,
                    point.friction,
                    closing,
                ) {
                    strongest = point.push;
                    sample = Some((point, frame.kind, slip, closing));
                }
            }
            // The rigid motion receives the entire impulse. Soil and
            // folding fins can absorb normal work before it reaches the
            // casing and its structural pulse. Shear stays on the root.
            let mut transmitted = impulse;
            let mid = (incoming + motion.work_end(point.arm, point.axis)) * 0.5;
            let mut energy = (-impulse.dot(mid)).max(0.) * scale;
            // A building can transmit a large impulse without the hull
            // reaching the soil. Count only work lost to the floor.
            if point.building.is_none() && !frame.kind.natural() && energy > 0. && point.push > 0. {
                let closing = -incoming.dot(point.normal);
                let normal = (-point.push * mid.dot(point.normal) * scale).clamp(0., energy);
                let velocity = motion.at(point.arm, point.axis) + point.drive * drive_scale;
                let slip = velocity - point.normal * velocity.dot(point.normal);
                if closing >= 80. && normal > 0. {
                    soil.strike(normal, point.push, point.arm, frame.hardware(), closing);
                } else if props.mass >= 500.
                    && !frame.kind.spec().runway_wheel
                    && slip.dot(slip) > 1.
                    && slip.dot(point.friction) < 0.
                {
                    let shear = (-point.friction.dot(mid) * scale).clamp(0., energy);
                    // The interval before a first strike included free
                    // flight. Only sweep the full step during sustained drag.
                    let width = f64::from(frame.hardware().width);
                    let mut travel = slip * dt;
                    if (time - dt - self.last_push).abs() > 1e-9
                        && travel.dot(travel) > width.powi(2) * 0.25
                    {
                        travel = travel.normalized() * (0.5 * width);
                    }
                    soil.scrape(shear, point.arm, width, travel);
                }
                energy -= point.soil_share * normal;
            }
            let damage = &mut loss[frame.id];
            let spec = frame.kind.spec();
            let external = spec.runway_wheel
                || frame.kind == Part::LandingSkid
                || spec.airbreathing
                || spec.wing_area > 0.;
            if point.push > 0. && (*damage < 1. || frame.exposed || frame.wall() || external) {
                let (mut work, mut normal) = point.damaging_work(&before, &motion);
                if let Yield::Fin(fin) = point.yielding
                    && normal > 0.
                    && scale > 0.
                {
                    let compression = normal * scale;
                    let (used, changed) = crush.bend_fin(*frame, fin, compression);
                    if used > 0. {
                        bent |= changed;
                        energy = (energy - used).max(0.);
                        // Fully absorbed compression leaves no rounding
                        // residue to register as damage to a fresh motor.
                        let spent = if used == compression {
                            normal
                        } else {
                            used / scale
                        };
                        work = (work - spent).max(0.);
                        normal = (normal - spent).max(0.);
                        transmitted = impulse
                            - point.normal * (spent / -mid.dot(point.normal)).min(point.push);
                    }
                }
                if work > 0. && scale > 0. {
                    let work = match point.yielding {
                        Yield::Casing(discount) => work - normal * discount,
                        _ => self.rated_work(
                            point.part,
                            props.center + point.arm,
                            point.normal,
                            (work, normal),
                            Some(crush),
                        ),
                    };
                    // Rigid wheels, runners, lifting surfaces and air engines
                    // have no shell stroke. Subtract the pre-strike rating
                    // once per member across its whole contact patch. Shear
                    // can wear hardware but cannot punch through the mount.
                    if external && !frame.yields_on_ground() && !pulses.is_empty() {
                        let compression = (normal * scale).min(energy);
                        if let Some((_, excess)) =
                            result.overloads.iter_mut().find(|(i, _)| *i == point.part)
                        {
                            *excess += compression;
                        } else {
                            result.overloads.push((
                                point.part,
                                compression - (1. - *damage) * frame.hardware().impact,
                            ));
                        }
                    }
                    *damage = (*damage + work * scale / frame.hardware().impact).min(1.);
                    result.damaged |= percent(*damage) != self.damage[point.part];
                    if normal > 0.
                        && frame.yields_on_ground()
                        && !matches!(point.yielding, Yield::Fin(_))
                    {
                        loaded.insert(point.part);
                    }
                }
            }
            if let Some(pulse) = pulses.get_mut(point.part) {
                pulse.joules += energy;
            }
            let part = &mut attitude.parts[point.part];
            let offset = props.center + point.arm - self.load_center(point.part);
            part.force = part.force + transmitted;
            part.torque = part.torque + offset.cross(transmitted);
            total.force = total.force + impulse;
            total.torque = total.torque + point.arm.cross(impulse);
        }
        let crushed = !loaded.is_empty()
            && self.crush_ground(
                loaded,
                props.center,
                (&before, &motion),
                scale,
                dt,
                crush,
                pulses,
                &mut attitude.parts,
            );
        if !result.seated && buildings.is_empty() && gap <= SKIN && (crushed || crush.forming()) {
            // While a dent is closing, keep a load-bearing patch seated.
            // A separating rim or a true rebound must remain free to lift.
            result.seated = self.points.iter().any(|p| {
                p.push > 0.
                    && !p.separating
                    && crush.wall_forming(self.id(p.part))
                    && motion.at(p.arm, p.axis).dot(p.normal) <= 0.01
            });
        }
        if crushed || bent {
            result.damaged = true;
            if self.onset == f64::NEG_INFINITY {
                self.onset = time;
            }
            self.fold_center = Some(props.center);
        }
        result.terrain = soil.mark(body, time, props.mass, position, basis);
        if let Some((point, part, slip, closing)) = sample {
            let ground = position + basis.world(point.arm);
            let primary = body.center(time);
            result.feedback = Some(super::feedback::Contact {
                time,
                pos: primary.r + ground,
                vel: primary.v + body.surface_velocity(ground),
                normal: basis.world(point.normal),
                slip: basis.world(slip),
                closing,
                impulse: point.push,
                part,
                other: None,
                cockpit: true,
            });
        }
        // A separating graze must retain the original conic. Publish the
        // projection only when the impulse also invalidates the coast.
        if result.touching {
            result.supported = supported(self.points.iter().map(|p| p.arm), basis.local(up));
            if slow && !result.supported {
                self.resist_rolling(motion, &mut attitude.parts, &mut total);
            }
            if self.onset == f64::NEG_INFINITY && (time - dt - self.last_push).abs() > 1e-9 {
                self.onset = time;
            }
            self.last_push = time;
            let predicted = local.r;
            local.r = position;
            if slow && dt >= 1e-6 && !result.damaged {
                self.stamp = Some(stamp);
                // Sustained support acts throughout this step. The free
                // trajectory already drifted under half the new gravity
                // and fluid impulse. Cancel the matching half of the
                // support impulse in position and pose. Otherwise even a
                // perfectly balanced rim creeps downhill each tick.
                if continuous {
                    let drift = basis.world(total.force) * (motion.inv_mass * 0.5 * dt);
                    let tilt = basis.world(motion.inv_i.apply(total.torque)) * (0.5 * dt);
                    let next = basis.turn(tilt);
                    let at = predicted + drift;
                    let clearance =
                        self.clearance(patch, at, next, props.center, groups.view(*actuator));
                    local.r = at - (at - patch.offset).normalized() * (clearance - 1e-9).min(0.);
                    attitude.basis = next;
                }
            }
        }
        local.v = local.v + basis.world(total.force) * motion.inv_mass;
        attitude.momentum = attitude.momentum + basis.world(total.torque);
        result
    }

    // A rolling rim has almost no slip for sliding friction to oppose.
    // Only the axle component tangent to the terrain contributes to rolling.
    fn resist_rolling(&self, mut motion: Motion, parts: &mut [Loads], total: &mut Loads) {
        for p in &self.points {
            if p.rim_radius == 0. || p.push == 0. {
                continue;
            }
            let axis = self.pose(p.part).direction(self.shape.frames[p.part].axis);
            let roll = axis - p.normal * axis.dot(p.normal);
            let response = motion.inv_i.apply(roll);
            let inverse = roll.dot(response);
            if inverse > 0. {
                // Share the loss by normal load. Each rim sees the remaining
                // ground-relative spin so the last one cannot reverse it.
                let limit = HULL_RESISTANCE * p.push * p.rim_radius;
                let drag = (-motion.spin.dot(roll) / inverse).clamp(-limit, limit);
                motion.spin = motion.spin + response * drag;
                parts[p.part].torque = parts[p.part].torque + roll * drag;
                total.torque = total.torque + roll * drag;
            }
        }
    }
}

// Indices in the immutable site and this hull. Topology changes
// invalidate the contact manifold before either can be reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct BuildingPair {
    block: u16,
    solid: usize,
}

impl BuildingPair {
    pub(super) fn new(block: usize, solid: usize) -> Self {
        Self {
            block: u16::try_from(block).expect("building index"),
            solid,
        }
    }
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
struct Point {
    yielding: Yield,
    building: Option<BuildingPair>,
    drive: Vec3,
    axis: Vec3,
    part: usize,
    arm: Vec3,
    normal: Vec3,
    normal_mass: f64,
    tangent_mass: f64,
    // Tangent rolling direction for a tread point, zero for other hulls.
    roll: Vec3,
    // Rebuilt per interval. Warm starts retain only support impulses.
    #[serde(skip)]
    motor: Option<super::rover::Hub>,
    #[serde(skip)]
    soil_share: f64,
    // Nonzero only for a circular hull profile against terrain.
    rim_radius: f64,
    grip: f64,
    push: f64,
    friction: Vec3,
    cushion: f64,
    rebound: f64,
    separating: bool,
}

/// Front and rear axles steer about a common turn centre. Sample the
/// axle only once even when both edges of a wide tread touch the ground.
/// This also prevents multiple witnesses multiplying the motor's torque.
fn steer_treads(points: &mut [Point], drive: &super::rover::Drive) {
    let mut axles = vec![(0u32, Vec3::ZERO); drive.hubs.len()];
    for p in points.iter() {
        if p.roll != Vec3::ZERO && drive.hubs[p.part].impulse > 0. {
            let (n, arm) = &mut axles[p.part];
            *n += 1;
            *arm = *arm + p.arm;
        }
    }
    let mut radius: f64 = 0.01;
    for (n, arm) in &mut axles {
        if *n != 0 {
            *arm = *arm * (1. / f64::from(*n));
        }
    }
    for p in points.iter() {
        let (n, arm) = axles[p.part];
        if n != 0 {
            radius = radius.max(p.normal.cross(arm).len());
        }
    }
    let [turn, travel] = drive.input.map(f64::from);
    let span = travel.abs() + turn.abs();
    for p in points {
        let (n, arm) = axles[p.part];
        if n == 0 || p.roll == Vec3::ZERO {
            continue;
        }
        let path = p.roll * travel - p.normal.cross(arm) * (turn / radius);
        if path.len() > 1e-9 {
            p.roll = path.normalized();
            let mut hub = drive.hubs[p.part];
            hub.speed *= path.len() / span;
            hub.impulse /= f64::from(n);
            p.motor = Some(hub);
        }
    }
}

impl Point {
    /// Work removed by the solved impulse equals minus its dot product
    /// with midpoint velocity. Summing over a rim therefore shares one
    /// energy loss between its points, independent of iteration count.
    fn damaging_work(&self, before: &Motion, after: &Motion) -> (f64, f64) {
        let incoming = before.at(self.arm, self.axis);
        let normal = incoming.dot(self.normal);
        let slip = incoming - self.normal * normal - self.roll * incoming.dot(self.roll);
        let slip2 = slip.dot(slip);
        if -normal <= self.cushion && slip2 <= LAND_HORIZONTAL.powi(2) {
            return (0., 0.);
        }
        let mid = (incoming + after.work_end(self.arm, self.axis)) * 0.5;
        let compression = -self.push * mid.dot(self.normal);
        let scrape = -self.friction.dot(mid - self.roll * mid.dot(self.roll));
        // Only energy above the soft-landing and slip allowances counts.
        // Coupled contact can return work along one of the two axes.
        let mut work = 0.;
        if -normal > self.cushion {
            work += compression.max(0.)
                * if self.rebound < 0. {
                    1.
                } else {
                    1. - (self.cushion / normal).powi(2)
                };
        }
        let axial = work;
        if slip2 > LAND_HORIZONTAL.powi(2) {
            work += scrape.max(0.) * (1. - LAND_HORIZONTAL.powi(2) / slip2);
        }
        let work = work.min((compression + scrape).max(0.));
        let axial = axial.min(work);
        let absorbed = self.soil_share * axial;
        (work - absorbed, axial - absorbed)
    }
}

// A support polygon contains the gravity line strictly inside it iff
// no closed half-plane through the mass center contains all its vertices.
fn supported(arms: impl ExactSizeIterator<Item = Vec3> + Clone, up: Vec3) -> bool {
    if arms.len() < 3 {
        return false;
    }
    let mut nonzero = false;
    for arm in arms.clone() {
        let side = up.cross(arm);
        if side.dot(side) < 1e-14 {
            continue;
        }
        nonzero = true;
        if !arms.clone().any(|other| side.dot(other) < -1e-8) {
            return false;
        }
    }
    nonzero
}

// All feet on a ring share one actuator. The input velocities are
// for the requested rate, so -Σ J·v_drive / |ω| is the resisting angular
// impulse for that ring, including sliding friction. Sites are grouped
// by physical part. Multiple linked rings obey the first one to stall.
fn resistance(points: &[Point]) -> f64 {
    let mut peak = 0_f64;
    let mut load = 0.;
    let mut last = None;
    for p in points {
        if p.drive == Vec3::ZERO {
            continue;
        }
        if last != Some(p.part) {
            peak = peak.max(load);
            load = 0.;
            last = Some(p.part);
        }
        load -= p.drive.dot(p.normal * p.push + p.friction);
    }
    peak.max(load)
}

// Re-solve from the same incident motion. Only the accepted impulses
// can change the hull, damage parts or feed a structural pulse.
fn limit_motor(
    before: Motion,
    points: &mut [Point],
    mass: f64,
    full: f64,
    budget: f64,
) -> (Motion, f64) {
    let sample = |points: &mut [Point], speed| {
        let motion = before.support(points, mass, false, speed);
        (motion, resistance(points) - budget)
    };
    super::gear::limit(full, budget, None, |speed| sample(points, speed))
}

impl Motion {
    fn support(mut self, points: &mut [Point], mass: f64, reuse: bool, speed: f64) -> Self {
        if points.is_empty() {
            return self;
        }
        let before = self;
        let share = if points.len() == 1 {
            0.
        } else {
            mass / points.len() as f64
        };
        for p in points.iter_mut() {
            if !reuse {
                let vn = (before.at(p.arm, p.axis) + p.drive * speed).dot(p.normal);
                if p.drive != Vec3::ZERO {
                    p.rebound = ((-vn - p.cushion) * 0.1).clamp(0., 1.5);
                    p.separating = vn > 1e-7;
                }
                p.push = (p.rebound - vn).max(0.) * share;
                p.friction = Vec3::ZERO;
            }
            self.apply(p.arm, p.axis, p.normal * p.push + p.friction);
        }
        // The vibration field is fixed for the whole solve. Its
        // amplitude can saturate, but an absent mode cannot appear.
        if self.mode.active() {
            self.iterate_support::<false>(points, speed);
        } else {
            self.iterate_support::<true>(points, speed);
        }
        self
    }

    fn iterate_support<const RIGID: bool>(&mut self, points: &mut [Point], speed: f64) {
        for _ in 0..24 {
            let mut quiet = true;
            for p in points.iter_mut() {
                quiet &= self.project::<RIGID>(p, p.drive * speed);
            }
            if quiet {
                break;
            }
        }
    }

    fn point(
        &self,
        arm: Vec3,
        normal: Vec3,
        part: usize,
        foot: bool,
        axis: Vec3,
        drive: Vec3,
    ) -> Point {
        let vn = (self.at(arm, axis) + drive).dot(normal);
        let (n, t) = self.compliance(arm, normal, axis);
        let normal_mass = n.recip();
        let tangent_mass = t.recip();
        let normal_limit = if foot { LAND_VERTICAL } else { HULL_CUSHION };
        Point {
            building: None,
            yielding: Yield::Rigid,
            drive,
            axis,
            part,
            arm,
            normal,
            normal_mass,
            tangent_mass,
            roll: Vec3::ZERO,
            motor: None,
            soil_share: 0.,
            rim_radius: 0.,
            grip: if foot { FOOT_GRIP } else { 0.45 },
            push: 0.,
            friction: Vec3::ZERO,
            cushion: normal_limit,
            // No rebound from static support. Hard strikes return a small
            // fraction of excess closing speed along the local normal.
            rebound: ((-vn - normal_limit) * 0.1).clamp(0., 1.5),
            separating: vn > 1e-7,
        }
    }
    fn project<const RIGID: bool>(&mut self, p: &mut Point, drive: Vec3) -> bool {
        let velocity = |m: &Self| {
            if RIGID {
                m.vel + m.spin.cross(p.arm) + drive
            } else {
                m.at(p.arm, p.axis) + drive
            }
        };
        let apply = |m: &mut Self, impulse| {
            if RIGID {
                m.apply_rigid(p.arm, impulse);
            } else {
                m.apply(p.arm, p.axis, impulse);
            }
        };
        let error = p.rebound - velocity(self).dot(p.normal);
        // A free point moving apart has no normal correction or
        // friction budget. A warm impulse must still be taken back.
        if error <= 0. && p.push == 0. && p.friction == Vec3::ZERO {
            return true;
        }
        let step = if RIGID {
            error * p.normal_mass
        } else {
            normal_step(error, p.normal_mass, [(self.mode, p.axis.dot(p.normal))])
        };
        let push = (p.push + step).max(0.);
        let dp = push - p.push;
        apply(self, p.normal * dp);
        p.push = push;

        let next = if p.roll == Vec3::ZERO {
            friction(
                p.friction,
                velocity(self),
                p.normal,
                p.tangent_mass,
                p.grip * push,
            )
        } else {
            // Solve the two directions against the same normal reaction.
            // Rolling resistance is small; lateral tread grip remains full.
            let side = p.normal.cross(p.roll);
            let free = p.friction - velocity(self) * p.tangent_mass;
            let limit = p.grip * push;
            let along = if let Some(hub) = p.motor {
                // Rolling resistance opposes positive travel. The motor
                // can brake without charging the bus, but cannot tow an
                // arbitrarily heavy load at its requested speed.
                let effort =
                    (hub.impulse - Undercarriage::ROVER_RESISTANCE * push).clamp(0., limit);
                (free.dot(p.roll) + hub.speed * p.tangent_mass).clamp(-limit, effort)
            } else {
                free.dot(p.roll).clamp(-limit, limit)
            };
            let across = ((0.75 * push).powi(2) - along * along).max(0.).sqrt();
            p.roll * along + side * free.dot(side).clamp(-across, across)
        };
        let ds = next - p.friction;
        apply(self, ds);
        p.friction = next;
        super::impulse::settled(dp, ds, p.normal_mass, p.tangent_mass)
    }
}

#[cfg(test)]
#[path = "heavy_wheels.rs"]
mod heavy_wheels;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{airframe::Airframe, craft::Craft};

    #[test]
    fn wheel_support_requires_a_current_loaded_terrain_tread() {
        let craft = Craft::decode(include_str!("../examples/trail-rover.craft")).unwrap();
        let mut f = crate::flight::Flight::runway(&craft).unwrap();
        f.drive_wheels([0, 1]);
        f.step(0.25);
        assert!(f.wheel_supported());
        let hull = &mut f.ground.hulls[0];
        let p = *hull.points.iter().find(|p| p.push > 0.).unwrap();
        hull.points = vec![p];
        assert!(hull.loaded_treads(f.time).next().is_some());
        assert!(hull.loaded_treads(f.time + 1e-6).next().is_none());
        let body = hull
            .shape
            .frames
            .iter()
            .position(|r| !r.kind.spec().runway_wheel)
            .unwrap();
        for other in [
            Point { push: 0., ..p },
            Point {
                roll: Vec3::ZERO,
                ..p
            },
            Point { part: body, ..p },
            Point {
                building: Some(BuildingPair::new(0, 0)),
                ..p
            },
        ] {
            hull.points[0] = other;
            assert!(hull.loaded_treads(f.time).next().is_none());
        }
        // A pose correction can separate a tread even at the same epoch.
        hull.points[0] = p;
        f.pos = f.pos + f.up() * 0.01;
        assert!(!f.wheel_supported());
    }

    #[test]
    fn detached_condor_restores_rolling_tyres_and_nonrolling_fork() {
        use crate::{
            pilot::Command,
            recording::{Recording, Session, Start},
        };

        let mut craft =
            Craft::decode("KSP21 0 0 AaBa~0305a[1.905:35:145]Ba[3.5:3.5:6:M:100:0]").unwrap();
        craft.attach(Part::CondorGear, 3, 180, 0, 1).unwrap();
        let mut live = Session::recorded(craft, Start::Orbit(Body::Earth)).unwrap();
        live.command(Command::Stage);
        live.tick();
        live.command(Command::Suspend(true));
        let bytes = live.snapshot().unwrap();
        let mut restored = Session::from_snapshot(&bytes).unwrap();
        for s in [&mut live, &mut restored] {
            let [released] = s.run().sim.debris() else {
                panic!("expected one released stack")
            };
            let hull = released.collider().hull;
            let tyres = hull
                .solids()
                .iter()
                .filter(|solid| matches!(solid.gear, Some(Link::Tyre)));
            assert_eq!(tyres.count(), 2);
            assert!(
                hull.solids()
                    .iter()
                    .any(|solid| matches!(solid.gear, Some(Link::Wheel)))
            );
            assert!(s.snapshot().unwrap() == bytes);
            s.command(Command::Suspend(false));
            for _ in 0..12 {
                s.tick();
            }
            s.command(Command::Suspend(true));
        }
        let expected = live.snapshot().unwrap();
        assert!(restored.snapshot().unwrap() == expected);
        let replay = Recording::decode(&live.recording().unwrap().encode().unwrap())
            .unwrap()
            .resume()
            .unwrap();
        assert!(replay.snapshot().unwrap() == expected);
    }

    fn lander() -> (Hull, Attitude, Properties, [f64; 3]) {
        let mut craft = Craft::empty();
        for part in [Part::Tank, Part::Gear, Part::Engine] {
            craft.insert(part, craft.stack_len()).unwrap();
        }
        let report = craft.check();
        let props = Airframe::new(&report).properties(&report.stages().unwrap());
        let mut attitude = Attitude::new(craft.count());
        attitude.match_surface_spin(Body::Earth, props.inertia);
        (
            Hull::new(&report.groups[0].instances),
            attitude,
            props,
            [0.; 3],
        )
    }

    #[test]
    fn stack_separator_contact_uses_installed_radius_mass_and_impact_budget() {
        let report = Craft::decode("KSP21 0 0 ~0305a[2.5:125:150]")
            .unwrap()
            .check();
        let hull = Hull::new(report.instances());
        let fitted = hull.shape.frames[0].hardware();
        assert_eq!(fitted.width, 2.5);
        assert_eq!(fitted.dry, report.mass);
        assert!((fitted.impact - 90_000. * 2. * 1.325).abs() < 1e-8);
        assert!(!hull.shape.features.is_empty());
        assert!(hull.shape.features.iter().all(|f| f.radius == 1.25));
    }

    #[test]
    fn skid_contact_follows_the_configured_reach_and_sole() {
        let mut craft = Craft::empty();
        craft.insert(Part::DoveLfFuselage, 0).unwrap();
        let i = craft.attach(Part::LandingSkid, 0, 180, 0, 1).unwrap();
        let mut config = craft.config(i).unwrap();
        let mut shape = config.tank_shape(Part::LandingSkid).unwrap();
        shape.height_um = 3_000_000;
        shape.top_um = 600_000;
        shape.bottom_um = 900_000;
        config.tank = Some(shape);
        craft.set_config(i, config).unwrap();
        let report = craft.check();
        let hull = Hull::new(report.instances());
        let skid = report.instances()[1];
        let mount = vec3(skid.point([0., -1.5, -0.45]));
        let out = vec3(skid.direction([0., 0., 1.]));
        let along = vec3(skid.direction([0., 1., 0.]));
        let cross = vec3(skid.direction([1., 0., 0.]));
        let mut count = 0;
        for p in hull.shape.features.iter().filter(|p| p.part == 1) {
            let arm = p.at - mount;
            if (arm.dot(out) - 0.9).abs() < 1e-6 {
                assert!((arm.dot(along).abs() - 1.5).abs() < 1e-6);
                assert!((arm.dot(cross).abs() - 0.3).abs() < 1e-6);
                count += 1;
            }
        }
        assert_eq!(count, 4);
    }

    #[test]
    fn aircraft_gear_supports_the_axle_and_contacts_on_each_tread() {
        for (part, count, radius, reach) in [
            (Part::CaravanGear, 1, 0.295, 1.15),
            (Part::Dash8Gear, 2, 0.39, 2.35),
            (Part::KestrelGear, 1, 0.50, 1.67),
            (Part::MammothGear, 2, 0.72, 3.10),
            (Part::TrailWheel, 1, 0.46, 1.31),
            (Part::QuarryWheel, 1, 0.78, 2.02),
        ] {
            let mut craft = Craft::empty();
            craft.insert(Part::DoveLfFuselage, 0).unwrap();
            craft.attach(part, 0, 180, 0, 1).unwrap();
            let report = craft.check();
            let hull = Hull::new(report.instances());
            let leg = report.instances()[1];
            let mount = vec3(leg.point([0., -0.5 * leg.height(), -part.spec().mount_depth * 0.5]));
            let out = vec3(leg.direction([0., 0., 1.]));
            let tires: Vec<_> = hull.shape.solids.iter().filter(|s| s.slot == 1).collect();
            assert_eq!(tires.len(), count + 1);
            for tire in &tires[..count] {
                let (hub, _) = tire.piece.bounds();
                assert!(((hub - mount).dot(out) + radius - reach).abs() < 1e-6);
                assert!((tire.piece.half_extents().y - radius).abs() < 1e-6);
            }
            let bottom: Vec<_> = hull
                .shape
                .features
                .iter()
                .filter(|p| p.part == 1 && ((p.at - mount).dot(out) - reach).abs() < 1e-6)
                .collect();
            assert_eq!(bottom.len(), 2 * count);
            assert!(bottom.iter().all(|p| p.at.x.abs() > 0.1));
            assert_eq!(hull.runway_pitch(Vec3::ZERO), 0.);
        }
    }

    #[test]
    fn swift_gear_moves_contact_features_and_solids_through_reversal() {
        use super::super::Flight;
        let craft = Craft::decode(include_str!("../examples/sonic-jet.craft")).unwrap();
        let mut f = Flight::runway(&craft).unwrap();
        let (hull, _) = f.geometry(f.airframe.properties(&f.stages));
        assert_eq!(f.gear(), Gear::Deployed);
        let stroke = Gear::Deployed.reverse().after(1.2);
        assert!((stroke.fraction() - 0.5).abs() < 1e-12);
        let outward = stroke.reverse().fit(hull, &f.structure.rig);
        let mut wheels = 0;
        for (slot, frame) in hull.shape.frames.iter().enumerate() {
            if frame.kind != Part::SwiftGear {
                continue;
            }
            wheels += 1;
            let axis = frame.right.cross(frame.axis);
            for (i, solid) in hull
                .shape
                .solids
                .iter()
                .enumerate()
                .filter(|(_, s)| s.slot == slot)
            {
                let at = |gear| hull.member_piece(solid, gear).bounds().0;
                let hinge = frame.center - axis * 0.685;
                let expected = hinge
                    + (at(Gear::Deployed) - hinge).rotated(frame.right, 51.5_f64.to_radians());
                assert!((at(stroke) - expected).len() < 1e-6);
                assert!((at(stroke) - at(outward)).len() < 1e-12);
                let drive = hull.drive(i, at(stroke), stroke);
                let step = (at(stroke.after(1e-5)) - at(outward.after(1e-5))) * 5e4;
                assert!((step - drive).len() < 2e-6);
                if matches!(solid.gear, Some(Link::Tyre)) {
                    assert!(drive.dot(axis) < 0. && drive.dot(frame.axis) < 0.);
                }
                assert!((drive + hull.drive(i, at(outward), outward)).len() < 1e-12);
            }
            let mut reach = f64::NEG_INFINITY;
            for site in hull.shape.features.iter().filter(|s| s.part == slot) {
                let (up, _) = hull.shape.posed(site, &[], Gear::Stowed.pose());
                reach = reach.max(
                    (up.at - frame.center).dot(axis)
                        + 0.5 * f64::from(frame.kind.spec().mount_depth),
                );
            }
            assert!(
                reach < 0.,
                "the folded strut must fit inside the skin, {reach}"
            );
            // A rolling tyre stays round at the ground. The deployment
            // angle cannot quantize its lowest point to a shoulder sample.
            for i in 0..=24 {
                let gear = Gear::preview(0.1 * f64::from(i));
                let (sin, cos) = gear.wheel_angle().sin_cos();
                let expected = frame.center - axis * 0.685 + axis * (0.995 * cos + 0.265)
                    - frame.axis * (0.995 * sin);
                let bottom = hull
                    .shape
                    .features
                    .iter()
                    .filter(|s| s.part == slot && matches!(s.gear, Some(Link::Tyre)))
                    .map(|s| hull.shape.posed(s, &[], gear.pose()).0.at)
                    .max_by(|a, b| a.dot(axis).total_cmp(&b.dot(axis)))
                    .unwrap();
                assert!((bottom - expected).cross(frame.right).len() < 2e-6);
            }
        }
        assert_eq!(wheels, 3);
        f.pos = f.pos + f.up() * 5000.;
        f.vel = Body::Earth.surface_velocity(f.pos) + f.direction() * 160.;
        f.toggle_gear();
        f.step(1.2);
        assert!(f.gear().moving() && (f.gear().fraction() - 0.5).abs() < 1e-8);
        f.toggle_gear();
        f.step(1.3);
        assert_eq!(f.gear(), Gear::Deployed);
    }

    #[test]
    fn independent_swift_gear_leaves_only_deployed_wheels_in_contact() {
        let craft = Craft::decode(include_str!("../examples/sonic-jet.craft")).unwrap();
        let mut f = super::super::Flight::runway(&craft).unwrap();
        let wheels: Vec<_> = f
            .display_group()
            .instances
            .iter()
            .enumerate()
            .filter_map(|(i, v)| (v.part == Part::SwiftGear).then_some(i))
            .collect();
        let [nose, left, right] = wheels[..] else {
            panic!("expected tricycle gear")
        };
        f.command_gear(Some(nose));
        let (hull, center) = f.geometry(f.airframe.properties(&f.stages));
        let mut arc = f.arc();
        arc.local.r = arc.local.r - f.up() * 0.0021;
        for dt in [0., 1.2, 2.4] {
            let view = f.gears().after(dt);
            let mut contacts = Vec::new();
            hull.footprint(
                arc,
                &f.terrain,
                f.attitude.basis,
                center,
                view,
                |slot, _, _, _| {
                    contacts.push(slot);
                },
            );
            assert_eq!(contacts.contains(&nose), dt == 0.);
            assert!(contacts.contains(&left) && contacts.contains(&right));
            assert_eq!(view.at(left), Gear::Deployed);
            assert_eq!(view.at(right), Gear::Deployed);
            assert!(
                hull.clearance(
                    GroundPatch::level(Body::Earth),
                    arc.local.r,
                    f.attitude.basis,
                    center,
                    view
                )
                .abs()
                    < 0.0002
            );
        }
        // A trial cannot commit any travel.
        assert_eq!(f.part_gear(nose).fraction(), 1.);
        f.step(0.1);
        assert!(f.part_gear(nose).fraction() < 1.);
        assert_eq!(f.part_gear(left), Gear::Deployed);
        assert_eq!(f.part_gear(right), Gear::Deployed);
    }

    #[test]
    fn runway_seats_fore_and_aft_wheels_on_the_same_tangent() {
        for example in [
            include_str!("../examples/caravan-pusher.craft"),
            include_str!("../examples/ducted-jet.craft"),
            include_str!("../examples/sonic-jet.craft"),
        ] {
            let craft = Craft::decode(example).unwrap();
            let f = super::super::Flight::runway(&craft).unwrap();
            let (hull, center) = f.geometry(f.airframe.properties(&f.stages));
            let origin = f.attitude.basis.local(f.pos) - center;
            let mut wheels = 0;
            for (i, frame) in hull.shape.frames.iter().enumerate() {
                if frame.kind.spec().undercarriage.is_none() {
                    continue;
                }
                let bottom = hull
                    .shape
                    .features
                    .iter()
                    .filter(|p| p.part == i)
                    .map(|p| (origin + p.at).len() - Body::Earth.radius())
                    .fold(f64::INFINITY, f64::min);
                assert!((bottom - 0.002).abs() < 0.00001, "{bottom}");
                wheels += 1;
            }
            assert_eq!(wheels, 3);
        }
    }

    #[test]
    fn turboprop_swept_blades_can_strike_clear_of_the_case() {
        let mut craft = Craft::empty();
        craft.insert(Part::CaravanTurboprop, 0).unwrap();
        let report = craft.check();
        let parts = report.instances();
        let hull = Hull::new(parts);
        let radius = parts[0].part.spec().propeller_diameter_m() * 0.5;
        assert!(hull.shape.features.iter().filter(|p| p.radius > 1.).count() == 2);
        assert_eq!(hull.shape.cells.len(), Spec::PROP_CASING.len() - 1);
        let basis = Basis {
            nose: Vec3::X,
            right: Vec3::Z,
        };
        let center = vec3(parts[0].center());
        let gap = |height| {
            hull.clearance(
                GroundPatch::level(Body::Earth),
                Vec3::Y * (Body::Earth.radius() + height),
                basis,
                center,
                Gear::Missing,
            )
        };
        assert!((gap(radius + 0.25) - 0.25).abs() < 1e-6);
        assert!((gap(1.) + 0.2954).abs() < 1e-6);
        assert!(parts[0].hardware().top_width < 1.);
    }

    #[test]
    fn propeller_tip_clearance_and_sweeps_survive_loss_of_power() {
        use crate::encounter::{Path, Sweep, sweep};
        // Independent stations from the nose, including the aft-facing control.
        for (part, depth, half, radius, volume) in [
            (Part::WrenProp, 0.24, 0.055, 0.95, 0.90235549),
            (Part::WrenProp180, 0.24, 0.055, 1., 0.90235549),
            (Part::CaravanTurboprop, 1.72, 0.075, 1.2954, 0.84329775),
        ] {
            let mut craft = Craft::empty();
            craft.insert(part, 0).unwrap();
            let report = craft.check();
            let parts = report.instances();
            let mut hull = Hull::new(parts);
            let tip = vec3(parts[0].point([0.; 3]));
            for failed in [false, true] {
                if failed {
                    assert!(hull.apply_damage(&[1.]));
                }
                let water: f64 = hull.cells().iter().map(|(_, c)| c.volume()).sum();
                assert!((water - volume).abs() < 1e-6, "{part:?}: {water}");
                // Minimum height of a cylinder on a tangent plane. Reversing
                // pitch swaps its supporting edge. Roll cannot change the gap.
                for pitch in [-0.16_f64, 0., 0.16] {
                    let (s, c) = pitch.sin_cos();
                    let contact = s * depth + s.abs() * half + c * radius;
                    for roll in [0., 0.83_f64, 2.4] {
                        let (u, v) = roll.sin_cos();
                        let basis = Basis {
                            nose: Vec3::new(c, s, 0.),
                            right: Vec3::new(-u * s, u * c, v),
                        };
                        for gap in [-0.005, 0.005] {
                            let height = Body::Earth.radius() + contact + gap;
                            let actual = hull.clearance(
                                GroundPatch::level(Body::Earth),
                                Vec3::Y * height,
                                basis,
                                tip,
                                Gear::Missing,
                            );
                            assert!((actual - gap).abs() < 1e-6, "{part:?}: {actual}");
                        }
                    }
                }
                // Approach either face 5 mm inside the swept radius, well
                // outside the cowling. A second pass clears the tips by 1 cm.
                for sign in [-1., 1.] {
                    for (offset, hits) in [(-0.005, true), (0.02, false)] {
                        let probe = Path {
                            piece: Piece::sphere(Vec3::ZERO, 0.01),
                            center: tip + Vec3::new(radius + offset, sign * 0.5 - depth, 0.),
                            velocity: Vec3::Y * (-2. * sign),
                            spin: Vec3::ZERO,
                        };
                        let mut count = 0;
                        for solid in &hull.shape.solids {
                            let path = Path {
                                piece: solid.piece,
                                center: Vec3::ZERO,
                                velocity: Vec3::ZERO,
                                spin: Vec3::ZERO,
                            };
                            match sweep(path, probe, 0.5) {
                                Sweep::Clear => {}
                                Sweep::Hit(h) => {
                                    assert!((h.time - (0.49 - half) / 2.).abs() < 1e-6);
                                    count += 1;
                                }
                                Sweep::Unresolved(t) => panic!("{part:?} stopped at {t}"),
                            }
                        }
                        assert_eq!(count, usize::from(hits), "{part:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn propeller_clearance_when_the_runway_seats_three_wheels() {
        // Trainer nose, cabin, fuel spine and wheel stations. Keep the rig
        // independent of the example's wing planform and control tuning.
        for (code, radius) in [("0322", 0.95), ("0324", 1.)] {
            let craft = Craft::decode(&format!(
                "KSP19 0 1 ~{code}a~0323a~0301a[1.3:0.34:3.5:F:70:0] \
                 1,180,-87,1,0,0,~02D8a 1,157,96,m2,0,0,~02D8a;2,-1,0,0,0,0,0,0,false,false,8,100,100,0,M,100"
            )).unwrap();
            let f = super::super::Flight::runway(&craft).unwrap();
            let (hull, center) = f.geometry(f.airframe.properties(&f.stages));
            let origin = f.attitude.basis.local(f.pos) - center;
            let height = |p: &Feature| {
                (origin + p.nearest(origin, &hull.shape.frames[p.part])).len()
                    - Body::Earth.radius()
            };
            let min_gap = |slot| {
                hull.shape
                    .features
                    .iter()
                    .filter(|p| p.part == slot)
                    .map(height)
                    .fold(f64::INFINITY, f64::min)
            };
            let mut wheels = 0;
            for (i, frame) in hull.shape.frames.iter().enumerate() {
                if frame.kind.spec().undercarriage.is_some() {
                    assert!((min_gap(i) - 0.002).abs() < 1e-5);
                    wheels += 1;
                }
            }
            assert_eq!(wheels, 3);
            let sin = f.up().dot(f.direction());
            let tip = f.center_altitude() + f.model_tip_offset().dot(f.up());
            let bottom = tip - 0.24 * sin - 0.055 * sin.abs() - radius * (1. - sin * sin).sqrt();
            let disk = min_gap(0);
            assert!(
                disk > 0.1 && (disk - bottom).abs() < 1e-5,
                "{disk} vs {bottom}"
            );
            println!("rotor radius {radius} m, clearance {disk:.6} m");
        }
    }

    #[test]
    fn propeller_tractor_contact_and_air_loads_share_the_flex_pivot() {
        use crate::airframe::{Flow, Readings};
        for part in [Part::WrenProp, Part::WrenProp180] {
            let mut c = Craft::empty();
            c.insert(part, 0).unwrap();
            let report = c.check();
            let mut hull = Hull::new(report.instances());
            let mut air = Airframe::fragment(report.instances());
            let center = air.moments(0, [0.].into_iter()).center;
            assert_eq!(hull.shape.frames[0].hardware().bottom_width, 1.3);
            let flex = Deflection {
                translation: Vec3::new(0.12, -0.03, 0.02),
                rotation: Vec3::new(0.12, 0.06, -0.09),
            };
            assert!(hull.update_geometry(&[flex], &[], &mut air, 0));
            let p = air.moments(0, [0.].into_iter());
            assert!((p.center - center - flex.translation).len() < 1e-12);
            assert!((hull.load_center(0) - p.center).len() < 1e-12);
            assert!((air.load_center(0, 0) - p.center).len() < 1e-12);
            let mut loads = [Loads::default()];
            let total = air.loads(
                p,
                Gear::Missing,
                Flow {
                    density: 1.225,
                    inverse_sound: 1. / 340.,
                    velocity: Vec3::new(18., 25., 4.),
                    omega: Vec3::ZERO,
                    fins: Default::default(),
                },
                Some(Readings {
                    entry: None,
                    sites: &mut loads,
                    watts: &mut [0.],
                    stalled: &mut 0,
                }),
            );
            assert!(total.torque.len() > 1.);
            assert!((loads[0].torque - total.torque).len() < 1e-10);

            // Measure the lever used by the angular excursion bound, then
            // turn the tilted rotor farther without translating its node.
            let (hub, radius) = hull.solids().last().unwrap().piece.bounds();
            let witness = Vec3::new(part.spec().propeller_diameter_m() * 0.5, -0.185, 0.);
            let old = hull.pose(0);
            let pivot = hull.member(0).1;
            assert!((pivot - p.center).len() < 1e-12);
            let reach = (old.point(hub) - pivot).len() + radius;
            let turn = 0.025;
            let next = Deflection {
                rotation: flex.rotation + Vec3::Z * turn,
                ..flex
            };
            assert!(hull.deform(&[next]));
            assert!((hull.member(0).1 - pivot).len() < 1e-12);
            let tip = hull.pose(0).point(witness);
            assert!((tip - old.point(witness)).len() <= turn * reach);
            assert!((tip - PartPose::new(center, next).point(witness)).len() < 1e-12);
        }
    }

    #[test]
    fn installed_nozzle_packs_share_the_render_and_contact_envelope() {
        for (part, count, dia) in [
            (Part::J2, 1, 1.94),
            (Part::J2Engine, 1, 1.94),
            (Part::TwinRL10, 2, 1.0076),
            (Part::FiveF1, 5, 3.3),
            (Part::FiveJ2, 5, 1.94),
            (Part::NineMerlin, 9, 0.94),
            (Part::NineRutherford, 9, 0.218),
        ] {
            let mut craft = Craft::empty();
            craft.insert(part, 0).unwrap();
            let report = craft.check();
            let motor = report.instances()[0];
            let centers: Vec<_> = motor.bell_centers().collect();
            assert_eq!(centers.len(), count);
            assert_eq!(centers.contains(&[0., 0.]), count != 2);
            assert_eq!(motor.bell_radius(), dia / 2.);
            let hull = Hull::new(report.instances());
            let rims = hull.shape.features.iter().filter(|f| f.moving_end);
            assert_eq!(rims.clone().count(), count);
            for (i, f) in rims.enumerate() {
                let [x, z] = centers[i];
                assert_eq!([f.at.x as f32, f.at.z as f32], centers[i]);
                assert_eq!(f.radius as f32, dia / 2.);
                assert!(x.hypot(z) + dia / 2. <= motor.width() * 0.5);
                for &[a, b] in &centers[..i] {
                    assert!((x - a).hypot(z - b) >= dia);
                }
            }
        }
    }

    #[test]
    fn nose_stations_carry_mass_and_contact_and_only_accept_real_sockets() {
        for (part, socket) in [
            (Part::FriendshipCommand, Some(0.57)),
            (Part::ColumbiaCommand, Some(1.15)),
            (Part::ElectronNose, None),
            (Part::NeedleNose, None),
            (Part::AtlasNose, None),
            (Part::Spike, None),
        ] {
            let mut craft = Craft::empty();
            craft.insert(part, 0).unwrap();
            let report = craft.check();
            let slots = report.instances();
            let spec = slots[0].hardware();
            let mut rings = [[0.; 2]; 9];
            let shell = spec.contour(&mut rings);
            let hull = Hull::new(slots);
            assert_eq!(hull.solids().len() + 1, shell.len());
            assert_eq!(hull.shape.features.len(), shell.len());
            for (rim, &[depth, radius]) in hull.shape.features.iter().zip(shell) {
                assert!((rim.radius - f64::from(radius)).abs() < 1e-6);
                assert!((rim.at.y + f64::from(depth)).abs() < 1e-6);
            }
            let props = Airframe::fragment(slots).moments(0, std::iter::once(0.));
            assert!(-props.center.y > 0.5 * f64::from(part.spec().height));
            assert!(props.inertia.body.axially_symmetric());
            assert!(props.inertia.body.trace() > 0.);
            if let Some(diameter) = socket {
                assert_eq!(slots[0].hardware().top_width, diameter);
                craft.insert(Part::Tank, 0).unwrap();
                let parts = craft.check();
                let parts = parts.instances();
                assert_eq!(parts[0].touching_diameter(parts[1], false), Some(diameter));
            } else {
                assert!(craft.insert(Part::Tank, 0).is_err());
                craft.insert(Part::Tank, 1).unwrap();
                assert_eq!(Craft::decode(&craft.encode()), Ok(craft));
            }
        }
    }

    #[test]
    fn custom_engine_contact_rims_follow_the_nozzles() {
        for (part, count) in [
            (Part::Engine, 1),
            (Part::Main, 3),
            (Part::FiveF1, 5),
            (Part::TwinRL10, 2),
            (Part::NineMerlin, 9),
        ] {
            let mut design = crate::craft::EngineDesign::for_part(part).unwrap();
            design.length = 35;
            let mut craft = Craft::empty();
            craft.insert(part, 0).unwrap();
            let mut config = craft.config(0).unwrap();
            config.engine = Some(design);
            craft.set_config(0, config).unwrap();
            let hull = Hull::new(craft.check().instances());
            let fitted = hull.shape.frames[0].hardware();
            assert_eq!(fitted.height, design.height(part));
            assert_eq!(fitted.dry, design.dry_mass(part));
            assert!(fitted.crush_depth < fitted.height - fitted.nozzles().shoulder);
            let rims = hull.shape.features.iter().filter(|f| f.moving_end);
            let bells = hull.solids().iter().filter(|s| s.end == End::Bell);
            assert_eq!(rims.clone().count(), count);
            assert_eq!(bells.clone().count(), count);
            for (rim, bell) in rims.zip(bells) {
                assert!((rim.at.y + f64::from(fitted.height)).abs() < 1e-6);
                assert!((rim.radius - design.exit_radius(part)).abs() < 1e-6);
                let offset = if count >= 5 && rim.at.x == 0. && rim.at.z == 0. {
                    0.
                } else {
                    design.cluster_offset(part)
                };
                assert!((rim.at.x.hypot(rim.at.z) - offset).abs() < 1e-6);
                let corner = bell.piece.support(Vec3::new(0.001, -1., 0.).normalized());
                assert!((corner - rim.at - Vec3::X * rim.radius).len() < 1e-6);
            }
        }
    }

    #[test]
    fn repeated_blows_spend_one_fin_budget_across_a_cut() {
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        craft.insert(Part::Main, 1).unwrap();
        let hull = Hull::new(&craft.check().groups[0].instances);
        let end = hull.shape.frames[1];
        let fin = Fin::Control3;
        let capacity = end.fin_work();
        let mut single = Crush::default();
        let mut many = Crush::default();
        single.bend_fin(end, fin, capacity / 4.);
        for _ in 0..512 {
            many.bend_fin(end, fin, capacity / 2048.);
        }
        let fold = end.fold(&many);
        assert_eq!(fold, end.fold(&single));
        assert!(matches!(fold.fins, [0, 0, 0, 60..=68]));

        let mut piece = many.fragment(
            &hull,
            &crate::craft::Slots::one(1),
            &crate::craft::Slots::new(),
        );
        let cut = Frame { id: 0, ..end };
        let (work, changed) = piece.bend_fin(cut, fin, capacity);
        assert!(changed && (work / capacity - 0.75).abs() < 1e-12);
        assert_eq!(cut.fold(&piece).fins, [0, 0, 0, 255]);
        assert_eq!(piece.bend_fin(cut, fin, capacity), (0., false));
    }

    #[test]
    fn tank_shape_cut_retains_equal_volume_and_a_common_rim() {
        for spec in ["1:3", "3:1"] {
            let craft = Craft::decode(&format!("KSP15 0 Ba[{spec}:5:M]")).unwrap();
            let mut volume = 0.;
            let mut rim: Option<(Vec3, f64)> = None;
            for fore in [true, false] {
                let mut hull = Hull::new(craft.check().instances());
                let mut crush = Crush::default();
                crush.divide(0, fore);
                let full = hull.release_capacity(0);
                hull.apply_wear(&[1.], &crush);
                assert_eq!(hull.release_capacity(0), full * 0.5);
                let f = &hull.shape.features;
                let cap = f[usize::from(fore)];
                let span = (f[0].at - f[1].at).len();
                let (a, b) = (f[0].radius, f[1].radius);
                assert!((f64::from(hull.release_radius(0)) - 0.5 * (a + b)).abs() < 1e-6);
                let v = span * (a * a + a * b + b * b);
                assert!((v - 5. * (0.25 + 0.75 + 2.25) * 0.5).abs() < 1e-5);
                volume += v;
                if let Some((at, r)) = rim {
                    assert!((cap.at - at).len() < 1e-6);
                    assert!((cap.radius - r).abs() < 1e-6);
                }
                rim = Some((cap.at, cap.radius));
            }
            assert!((volume - 16.25).abs() < 1e-6);
        }
    }

    #[test]
    fn bare_booster_has_no_fin_contacts_and_accepts_a_separate_surface() {
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        let motor = craft.attach(Part::Booster, 0, 90, 0, 1).unwrap();
        let hull = Hull::new(craft.check().instances());
        assert!(hull.shape.solids.iter().all(|s| s.fin.is_none()));
        assert!(hull.shape.features.iter().all(|f| f.fin.is_none()));

        let panel = craft.attach(Part::Elevon, motor, 0, 150, 1).unwrap();
        let mounted = Hull::new(craft.check().instances());
        assert!(mounted.shape.solids.iter().any(|s| s.slot == panel));
        assert_eq!(craft.removed(panel).unwrap().count(), 2);
    }

    #[test]
    fn t05_side_collapse_reaches_the_cabin_and_mount_but_leaves_the_bell_centred() {
        let design = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut f = crate::flight::Flight::try_new(&design).unwrap();
        let outlet = |h: &Hull| {
            let axis = h.shape.frames[2].axis;
            let bell = h
                .solids()
                .iter()
                .find(|s| s.slot == 2 && s.end == End::Bell)
                .unwrap();
            let at = bell.piece.support(axis * -1.);
            let lip = h
                .shape
                .features
                .iter()
                .find(|p| p.part == 2 && p.moving_end)
                .unwrap();
            assert!((at - lip.at).len() < 1e-6);
            at
        };
        let before = outlet(f.collider(0).hull);
        f.drop_test(std::f64::consts::FRAC_PI_2, 34.);
        let width = Part::Tank.spec().width;
        let mut prior = [0.; 3];
        for tick in 1..=6 {
            let t = f64::from(tick) / 60.;
            f.step_to(t);
            if f.time < t {
                f.step_to(t);
            }
            let crush = f.part_crush();
            // The tank can kick the wreck clear as it bursts. It
            // should remain together and settle back on the pad.
            assert!(f.debris().is_empty() && f.altitude().abs() < 0.1);
            assert!(f.vertical_speed() < 0.5);
            let depths = [0, 1, 2].map(|i| 2. * crush[i].radial() / width);
            for (now, last) in depths.into_iter().zip(prior) {
                assert!(now >= last && now - last < 0.12);
                if tick <= 3 {
                    assert!(now > last);
                }
            }
            prior = depths;
            let h = f.collider(0).hull;
            assert!((outlet(h) - before).len() < 1e-6);
            let (mount, axis) = f.airframe.nozzle(0, 2);
            assert!((h.pose(2).point(before) - mount).cross(axis).len() < 1e-6);
        }
        f.step_to(1.);
        assert!(f.altitude().abs() < 0.01 && f.vertical_speed().abs() < 0.01);
        let [pod, tank, mount] = prior;
        assert!(pod > 0.17 && tank > 0.17 && (0.09..0.12).contains(&mount));
    }

    #[test]
    fn skewed_spine_cuts_retain_the_common_rim_and_displaced_volume() {
        let mut c = Craft::empty();
        c.insert(Part::Spine, 0).unwrap();
        let mut cfg = c.config(0).unwrap();
        let mut shape = cfg.tank_shape(Part::Spine).unwrap();
        shape.skew_cm = [95, -70];
        shape.bottom_um = 2_000_000;
        cfg.tank = Some(shape);
        c.set_config(0, cfg).unwrap();
        let report = c.check();
        let part = report.instances()[0];
        let volume = |h: &Hull| h.cells().iter().map(|(_, c)| c.volume()).sum::<f64>();
        let whole = Hull::new(report.instances());
        let mut total = 0.;
        for section in [ShellSection::Fore, ShellSection::Aft] {
            let mut h = Hull::new(report.instances());
            std::sync::Arc::make_mut(&mut h.shape).cut_adapter(0, section);
            let (first, last) = if section == ShellSection::Fore {
                (0., 0.5)
            } else {
                (0.5, 1.)
            };
            for (i, t) in [(0, first), (h.shape.features.len() - 1, last)] {
                let rim = part.point([0., -part.height() * t, 0.]);
                assert!((h.shape.features[i].at - vec3(rim)).len() < 1e-6);
            }
            assert_eq!(h.solids().len() + 1, h.shape.features.len());
            total += volume(&h);
        }
        assert!((total - volume(&whole)).abs() < 1e-8);
    }

    #[test]
    fn t05_torn_adapter_retains_both_collars_and_one_volume() {
        let design = Craft::decode("KSP7 0 AaBaCaDaEaIaFaHa").unwrap();
        let mut f = crate::flight::Flight::try_new(&design).unwrap();
        let volume = |h: &Hull| {
            h.cells()
                .iter()
                .filter(|(slot, _)| h.member(*slot).0 == Part::Adapter)
                .map(|(_, cell)| cell.volume())
                .sum::<f64>()
        };
        let before = volume(f.collider(0).hull);
        let mass = f.mass();
        f.broadside_test();
        for _ in 0..24 {
            f.step(1. / 60.);
        }
        let [aft] = f.debris() else {
            panic!("expected a single transverse tear")
        };
        // The lower tank leaks after the hit. Account for its discharge.
        let vented = Part::Core.spec().fuel - aft.propellants(1).unwrap().iter().sum::<f64>();
        assert!((f.mass() + aft.mass() + vented - mass).abs() < 1e-8);
        let spec = Part::Adapter.spec();
        let Profile::Adapter { top_width } = spec.profile else {
            unreachable!()
        };
        let cut = 0.25 * (f64::from(spec.width) + f64::from(top_width));
        let mut after = 0.;
        let mid = spec.height * 0.5;
        let collar = Spec::ADAPTER_COLLAR;
        for (body, section, depths) in [
            (0, ShellSection::Fore, [0., collar, mid]),
            (
                1,
                ShellSection::Aft,
                [mid, spec.height - collar, spec.height],
            ),
        ] {
            let h = f.collider(body).hull;
            let solids: Vec<_> = h
                .solids()
                .iter()
                .filter(|s| h.member(s.slot).0 == Part::Adapter)
                .collect();
            assert_eq!(solids.len(), 2);
            let slot = solids[0].slot;
            assert_eq!(h.folds()[slot].section, section);
            let frame = h.shape.frames[slot];
            let rings: Vec<_> = h.shape.features.iter().filter(|v| v.part == slot).collect();
            assert_eq!(rings.len(), 3);
            for (rim, depth) in rings.iter().zip(depths) {
                let expected = if depth == mid {
                    cut
                } else {
                    f64::from(spec.adapter_radius(depth))
                };
                assert!((rim.radius - expected).abs() < 1e-8);
                assert!((rim.at - frame.center - frame.axis * f64::from(mid - depth)).len() < 1e-6);
            }
            // The shoulder belongs to both the collar and the tapered solid.
            for (solid, pair) in solids.iter().zip(rings.windows(2)) {
                for (rim, sign) in pair.iter().zip([1., -1.]) {
                    let dir = (frame.axis * sign + frame.right * 0.5).normalized();
                    let edge = solid.piece.support(dir);
                    assert!((edge - (rim.at + frame.right * rim.radius)).len() < 1e-6);
                }
            }
            after += volume(h);
        }
        assert!((after - before).abs() < 1e-8);
    }

    #[test]
    fn failed_rail_keeps_its_depth_through_a_rotated_cut() {
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        craft.insert(Part::Main, 1).unwrap();
        let rail = craft.attach(Part::Radial, 0, 37, 46, 1).unwrap();
        craft.mount(Part::Booster, rail).unwrap();
        let mut f = crate::flight::Flight::try_new(&craft).unwrap();
        f.launch();
        f.ground.release();
        let hull = f.ground.hulls.last_mut().unwrap();
        let check = |h: &Hull, depth: f64| {
            let slot = h
                .shape
                .frames
                .iter()
                .position(|x| x.kind == Part::Radial)
                .unwrap();
            let frame = &h.shape.frames[slot];
            let front = frame.right.cross(frame.axis);
            let solid = h.solids().iter().find(|s| s.slot == slot).unwrap();
            for n in [front, front * -1.] {
                let reach = |v: Vec3| (v - frame.center).dot(n);
                let extent = reach(solid.piece.support(n));
                let ground = h
                    .shape
                    .features
                    .iter()
                    .filter(|p| p.part == slot)
                    .map(|p| reach(p.at))
                    .fold(f64::NEG_INFINITY, f64::max);
                assert!((extent - depth * 0.5).abs() < 1e-6);
                assert!((ground - extent).abs() < 1e-6);
            }
            h.id(slot)
        };
        let original = hull.clone();
        let id = check(hull, 0.34);
        f.ground.loss[id] = 0.99;
        assert!(hull.apply_damage(&f.ground.loss));
        check(hull, 0.34);
        f.ground.loss[id] = 1.;
        assert!(hull.apply_damage(&f.ground.loss));
        assert!(!hull.apply_damage(&f.ground.loss));
        check(hull, 0.22);
        check(&original, 0.34);
        let mass = f.mass();
        assert!(f.stage());
        let [d] = f.debris() else { panic!("one cut") };
        check(d.collider().hull, 0.22);
        assert!((f.mass() + d.mass() - mass).abs() < 1e-9);
    }

    #[test]
    fn landing_gear_uses_the_same_pads_for_sweeps_ground_support_and_motor_work() {
        use crate::flight::gear::{Clearance, SECONDS, Travel};
        for (part, radius, outer, engine) in [
            (Part::Gear, 1.475, 0.115, Part::Engine),
            (Part::SurveyorLandingGear, 1.98, 0.15, Part::Engine),
            (Part::EagleLandingGear, 4.2563, 0.4572, Part::LMDPS),
        ] {
            let wide = part == Part::EagleLandingGear;
            let tank = if wide {
                Part::from_code(693).unwrap()
            } else {
                Part::Tank
            };
            let mut craft = Craft::empty();
            for item in [tank, part, engine] {
                craft.insert(item, craft.stack_len()).unwrap();
            }
            let report = craft.check();
            let group = &report.groups[0];
            let hull = Hull::new(&group.instances);
            let dims = hull.linkage(1);
            let frame = hull.shape.frames[1];
            let stroke = Clearance::check(&craft, &report, 0).unwrap();
            assert!(
                matches!(stroke.travel, Travel::Clear),
                "{part:?} {stroke:?}"
            );
            assert!((dims.place(Gear::Deployed.pose()).radius - radius).abs() < 1e-10);
            assert!((dims.sole_radius - outer).abs() < 1e-10);
            assert!(dims.foot_depth() > f64::from(engine.spec().height + part.spec().height));
            for step in 0..=48 {
                let t = SECONDS * f64::from(step) / 48.;
                let gear = Gear::preview(t);
                let mut soles = 0;
                let mut bottom = f64::INFINITY;
                for (i, s) in hull.solids().iter().enumerate().filter(|(_, s)| s.leg()) {
                    let solid = hull.member_piece(s, gear);
                    let (center, half) = solid.bounds();
                    assert!((center - frame.center).len() + half <= dims.swing_radius + 1e-6);
                    let Some(Link::Sole(leg)) = s.gear else {
                        continue;
                    };
                    soles += 1;
                    let at = leg.pin(frame, gear.pose());
                    assert!((center - at + frame.axis * SOLE_DROP).len() < 1e-9);
                    bottom = bottom.min(solid.support(Vec3::Y * -1.).y);
                    if step > 0 && step < 48 {
                        let point = |t| leg.pin(frame, Gear::preview(t).pose());
                        let speed = (point(t + 1e-5) - point(t - 1e-5)) * 5e4;
                        assert!((speed - hull.drive(i, center, gear)).len() < 1e-7);
                    }
                }
                assert_eq!(soles, 4);
                let ground = hull
                    .shape
                    .features
                    .iter()
                    .filter(|s| s.gear.is_some())
                    .map(|p| hull.shape.posed(p, &[], gear.pose()).0.at.y)
                    .fold(f64::INFINITY, f64::min);
                assert!(
                    (bottom - ground).abs() < 2e-6,
                    "{part:?}: {bottom} {ground}"
                );
            }
        }
    }

    #[test]
    fn hull_box_contains_flexed_solids_through_the_gear_stroke() {
        let (mut hull, attitude, props, _) = lander();
        let bend = Deflection {
            translation: Vec3::new(0.01, -0.05, 0.2),
            rotation: Vec3::new(-0.1, 0.02, 0.08),
        };
        for deflections in [[Deflection::default(); 3], [bend, bend * -1., bend]] {
            hull.deform(&deflections);
            for step in 0..=32 {
                let u = f64::from(step) / 32.;
                let gear = Gear::Stowed
                    .reverse()
                    .after(super::super::gear::SECONDS * u);
                let basis = attitude.basis.turn(Vec3::new(1., 2., -3.) * u);
                let (offset, half) = hull.enclosure(basis, props.center);
                for s in hull.solids() {
                    let piece = hull
                        .member_piece(s, gear)
                        .deformed(hull.pose(s.slot))
                        .placed(props.center, |v| basis.world(v));
                    for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                        for n in [axis, axis * -1.] {
                            assert!((piece.support(n) - offset).dot(n) <= half.dot(axis));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn t07_exposure_span_tracks_rig_recovery_and_unchanged_folds() {
        let (mut hull, ..) = lander();
        let rest = [Deflection::default(); 3];
        let mut rig = [PartPose::IDENTITY; 3];
        assert_eq!(hull.set_poses(&rest, &[]), None);
        assert_eq!(hull.set_poses(&rest, &rig), Some(0..3));
        assert_eq!(hull.set_poses(&rest, &rig), Some(0..0));
        rig[1] = rig[1].translated(Vec3::Y * 0.04);
        assert_eq!(hull.set_poses(&rest, &rig), Some(1..2));
        rig[0] = rig[0].translated(Vec3::Z * 0.001);
        rig[2] = rig[2].translated(Vec3::Z * -0.001);
        assert_eq!(hull.set_poses(&rest, &rig), Some(0..3));
        let mut restored: Hull = bincode::deserialize(&bincode::serialize(&hull).unwrap()).unwrap();
        assert_eq!(restored.set_poses(&rest, &rig), Some(0..0));
        restored.dirty_sites = true;
        assert_eq!(restored.set_poses(&rest, &rig), Some(0..3));
        std::sync::Arc::make_mut(&mut restored.shape).folds = vec![PartCrush::default(); 3];
        assert_eq!(restored.set_poses(&rest, &rig), Some(0..3));
        assert_eq!(restored.set_poses(&rest, &[]), Some(0..3));
        assert_eq!(restored.set_poses(&rest, &[]), None);
    }

    #[test]
    fn t05_removing_rig_restores_clearance_without_elastic_motion() {
        for shifted in [false, true] {
            let (mut hull, ..) = lander();
            let rest = [Deflection::default(); 3];
            if shifted {
                // Keep the permanent displacement of a shortened stack.
                std::sync::Arc::make_mut(&mut hull.shape).shifts = vec![Vec3::Y * 0.01; 3];
                hull.dirty_sites = true;
                assert!(hull.articulate(&rest, &[]));
            }
            let original = (hull.poses.clone(), hull.growth, hull.member(2));
            let mut rig = [PartPose::IDENTITY; 3];
            rig[2] = PartPose::IDENTITY.translated(Vec3::Y * -0.25);
            assert!(hull.articulate(&rest, &rig));
            assert_ne!(hull.member(2), original.2);
            assert!(hull.growth >= 0.25);
            assert!(hull.articulate(&rest, &[]));
            assert_eq!((hull.poses.clone(), hull.growth, hull.member(2)), original);
            assert!(!hull.articulate(&rest, &[]));
        }
    }

    #[test]
    fn t05_flexed_clearance_matches_full_scan() {
        fn scan(hull: &Hull, origin: Vec3, gear: Gear) -> f64 {
            let mut nearest = f64::INFINITY;
            for f in &hull.shape.features {
                if f.gear.is_some() && gear == Gear::Missing {
                    continue;
                }
                let (site, frame) = hull.shape.posed(f, &hull.poses, gear.pose());
                let p = origin + site.nearest(origin, &frame);
                nearest = nearest.min(p.dot(p));
            }
            nearest.sqrt()
        }

        let (lander, attitude, ..) = lander();
        let report = Craft::default().check();
        let launcher = Hull::new(&report.groups[0].instances);
        let bend = Deflection {
            translation: Vec3::new(0.012, -0.04, 0.021),
            rotation: Vec3::new(-0.019, 0.01, 0.02),
        };
        for mut hull in [lander, launcher] {
            let center = hull.midpoint + Vec3::new(0.05, 0.01, -0.02);
            let mut poses = vec![Deflection::default(); hull.shape.frames.len()];
            for scale in [0., 1e-5, 1.] {
                for (i, pose) in poses.iter_mut().enumerate() {
                    *pose = bend * if i % 2 == 0 { scale } else { -scale };
                }
                hull.deform(&poses);
                for body in [Body::Earth, Body::Moon] {
                    let patch = GroundPatch {
                        body,
                        offset: Vec3::new(14., -9., 0.01),
                    };
                    for step in 0..=64 {
                        let t = f64::from(step) / 64.;
                        let basis = attitude.basis.turn(Vec3::new(1., 2., -5.) * t);
                        let pos = patch.offset + Vec3::Y * (body.radius() + 5.);
                        let origin = basis.local(pos - patch.offset) - center;
                        let moving = Gear::Stowed
                            .reverse()
                            .after(super::super::gear::SECONDS * t);
                        for gear in [Gear::Missing, moving, Gear::Deployed] {
                            assert_eq!(
                                hull.clearance(patch, pos, basis, center, gear),
                                scan(&hull, origin, gear) - body.radius()
                            );
                        }
                    }
                }
            }
        }
    }

    fn planted(planet: Body, props: Properties) -> Vec3 {
        // The inner corners touch first. Placing the feet on the plane
        // at the centerline would leave every corner several µm aloft.
        let y = (planet.radius().powi(2)
            - (DEPLOYED_RADIUS - SOLE_RADIUS).powi(2)
            - SOLE_WIDTH.powi(2))
        .sqrt();
        Vec3::Y * (y + f64::from(Part::Tank.spec().height + FOOT_DEPTH as f32) + props.center.y)
    }

    #[test]
    fn soil_absorbs_part_of_a_hull_strike_without_losing_the_support_impulse() {
        let body = Body::Earth;
        let patch = GroundPatch::level(body);
        let mut craft = Craft::empty();
        // A rigid adapter has no folding stroke to absorb the impact.
        craft.insert(Part::Adapter, 0).unwrap();
        let report = craft.check();
        let props = Airframe::new(&report).properties(&report.stages().unwrap());
        let strike = |time| {
            let mut hull = Hull::new(report.instances());
            let mut attitude = Attitude::new(1);
            attitude.match_surface_spin(body, props.inertia);
            let floor = Vec3::Y * body.radius();
            let gap = hull.clearance(patch, floor, attitude.basis, props.center, Gear::Missing);
            let r = floor - Vec3::Y * (gap + 1e-6);
            let v = body.surface_velocity(r) - Vec3::Y * 6.;
            let mut state = State { r, v };
            let mut loss = [0.];
            let mut pulses = [super::super::Impact::default()];
            let hit = hull.solve(
                patch,
                &mut state,
                &mut attitude,
                props,
                Surface {
                    terrain: &crate::terrain::Terrain::default(),
                    wheel_brake: false,
                    rover: None,
                    end_gap: None,
                    time,
                    dt: 0.,
                    loss: &mut loss,
                    crush: &mut Crush::default(),
                    pulses: &mut pulses,
                    gear: &mut Gear::Missing,
                    groups: &mut GearGroups::default(),
                    applied: Vec3::ZERO,
                    field: Field::default(),
                },
            );
            assert!(hit.touching);
            assert!((attitude.parts[0].force - (state.v - v) * props.mass).len() < 1e-7);
            (state.v.y, loss[0], pulses[0].joules)
        };
        // Let the concrete rotate 40 metres away from the same inertial site.
        let deck = strike(0.);
        let soil = strike(40. / (body.radius() * body.angular_speed()));
        assert!((deck.0 - 0.4).abs() < 1e-5 && (0. ..deck.0).contains(&soil.0));
        assert!(soil.1 > 0. && soil.1 < deck.1);
        assert!(soil.2 > 0. && soil.2 < deck.2);
    }

    #[test]
    fn planted_feet_follow_a_rotating_support_and_release_without_a_kick() {
        let (mut hull, mut attitude, props, mut loss) = lander();
        let planet = Body::Earth;
        let patch = GroundPatch::level(planet);
        let step = 1. / 60.;
        let angle = -step * planet.angular_speed();
        let initial = planted(planet, props);
        let mut center = initial;
        let mut cached = 0;
        let mut drift = 0.;
        for i in 0..=302 {
            let dt = if i == 300 { step * 0.5 } else { step };
            let time = if i <= 299 {
                (i + 1) as f64 * step
            } else {
                (i as f64 + 0.5) * step
            };
            let angle = angle * dt / step;
            center = center.rotated(Vec3::Z, angle);
            attitude.basis = attitude.basis.turn(Vec3::Z * angle);
            let support = planet.surface_velocity(center);
            let velocity = if i == 302 {
                Vec3::Y * 0.35
            } else {
                Vec3::new(1.96, -9.81, 0.) * dt
            };
            let mut state = State {
                r: center,
                v: support + attitude.basis.world(velocity),
            };
            let old = state.v;
            let hit = hull.solve(
                patch,
                &mut state,
                &mut attitude,
                props,
                Surface {
                    terrain: &crate::terrain::Terrain::default(),
                    wheel_brake: false,
                    rover: None,
                    end_gap: None,
                    time,
                    dt,
                    loss: &mut loss,
                    crush: &mut Crush::default(),
                    pulses: &mut [],
                    gear: &mut Gear::Deployed,
                    groups: &mut GearGroups::default(),
                    applied: Vec3::ZERO,
                    field: Field::default(),
                },
            );
            assert!(hit.feedback.is_none(), "planted or lifting at step {i}");
            if i == 302 {
                assert!(hit.reused);
                assert!(!hit.touching);
                assert!((state.v - old).len() < 1e-9);
            } else {
                assert!(hit.touching && hit.supported && !hit.damaged);
                assert_eq!(hit.reused, i > 0 && i < 300, "step {i}");
                cached += usize::from(hit.reused);
                drift += (state.v - support).len() * dt;
            }
        }
        eprintln!("planted feet {cached} warm starts, integrated residual {drift:.3e} m");
        assert!(drift < 0.0002);
    }

    #[test]
    fn feet_absorb_impulse_and_grip_in_the_surface_frame() {
        let (mut hull, mut attitude, props, mut loss) = lander();
        let planet = Body::Earth;
        let patch = GroundPatch::level(planet);
        let r = planted(planet, props);
        let mut state = State {
            r,
            v: planet.surface_velocity(r) + Vec3::new(0.3, -1.5, 0.),
        };
        let before = state.v;
        let hit = hull.solve(
            patch,
            &mut state,
            &mut attitude,
            props,
            Surface {
                terrain: &crate::terrain::Terrain::default(),
                wheel_brake: false,
                rover: None,
                end_gap: None,
                time: 0.,
                dt: 0.,
                loss: &mut loss,
                crush: &mut Crush::default(),
                pulses: &mut [],
                gear: &mut Gear::Deployed,
                groups: &mut GearGroups::default(),
                applied: Vec3::ZERO,
                field: Field::default(),
            },
        );
        assert!(hit.touching && hit.supported && !hit.damaged);
        let sample = hit.feedback.unwrap();
        assert!((sample.closing - 1.5).abs() < 0.0001);
        assert_eq!(sample.slip, Vec3::ZERO);
        assert!((state.v - planet.surface_velocity(r)).len() < 0.001);
        assert_eq!(attitude.parts[0].force, Vec3::ZERO);
        assert_eq!(attitude.parts[2].force, Vec3::ZERO);
        assert!((attitude.parts[1].force - (state.v - before) * props.mass).len() < 1e-8);
        // A launch immediately after contact must not receive a second kick.
        state.v = state.v + Vec3::Y;
        state.r = state.r - Vec3::Y * 0.0001;
        let position = state.r;
        let before = state.v;
        assert!(
            !hull
                .solve(
                    patch,
                    &mut state,
                    &mut attitude,
                    props,
                    Surface {
                        terrain: &crate::terrain::Terrain::default(),
                        wheel_brake: false,
                        rover: None,
                        end_gap: None,
                        time: 0.,
                        dt: 0.,
                        loss: &mut loss,
                        crush: &mut Crush::default(),
                        pulses: &mut [],
                        gear: &mut Gear::Deployed,
                        groups: &mut GearGroups::default(),
                        applied: Vec3::ZERO,
                        field: Field::default()
                    },
                )
                .touching
        );
        assert_eq!(state.v, before);
        assert_eq!(state.r, position);
    }

    #[test]
    fn sliding_foot_reports_lunar_surface_motion_and_local_slip_separately() {
        let (mut hull, mut attitude, props, mut loss) = lander();
        let planet = Body::Moon;
        let time = 120.;
        let primary = planet.center(time);
        attitude.basis = attitude.basis.turn(Vec3::Z * 1.3);
        attitude.match_surface_spin(planet, props.inertia);
        let basis = attitude.basis;
        let r = basis.world(planted(planet, props));
        let mut state = State {
            r,
            v: planet.surface_velocity(r) + basis.world(Vec3::new(20., -0.15, 0.)),
        };
        let hit = hull.solve(
            GroundPatch::level(planet),
            &mut state,
            &mut attitude,
            props,
            Surface {
                terrain: &crate::terrain::Terrain::default(),
                wheel_brake: false,
                rover: None,
                end_gap: None,
                time,
                dt: 0.01,
                loss: &mut loss,
                crush: &mut Crush::default(),
                pulses: &mut [],
                gear: &mut Gear::Deployed,
                groups: &mut GearGroups::default(),
                applied: Vec3::ZERO,
                field: Field::default(),
            },
        );
        let sample = hit.feedback.unwrap();
        let local = sample.pos - primary.r;
        assert_eq!(sample.part, Part::Gear);
        assert!(sample.other.is_none() && sample.impulse > 0.);
        assert!((local.len() - planet.radius()).abs() < SKIN);
        assert!((sample.vel - primary.v - planet.surface_velocity(local)).len() < 1e-8);
        assert!(sample.normal.dot(basis.nose) > 0.999);
        assert!(sample.slip.dot(sample.normal).abs() < 1e-8);
        let spin = basis.world(attitude.omega(props.inertia));
        let velocity = state.v + spin.cross(local - state.r) - planet.surface_velocity(local);
        let slide = velocity - sample.normal * velocity.dot(sample.normal);
        assert!(slide.dot(basis.right) > 0.);
        assert!((slide - sample.slip).len() < 1e-7);
    }

    #[test]
    fn tilt_selects_the_low_foot_and_spin_can_strike_without_descent() {
        let (mut hull, mut attitude, props, mut loss) = lander();
        let planet = Body::Earth;
        let patch = GroundPatch::level(planet);
        attitude.basis = attitude.basis.turn(Vec3::Z * 0.21);
        let basis = attitude.basis;
        let initial = Vec3::Y * planet.radius();
        let gap = |gear| hull.clearance(patch, initial, basis, props.center, gear);
        assert!(gap(Gear::Deployed) < gap(Gear::Stowed) - 0.45);
        let r = initial - Vec3::Y * (gap(Gear::Deployed) + 0.001);
        let mut state = State {
            r,
            v: planet.surface_velocity(r) - Vec3::Y,
        };
        let hit = hull.solve(
            patch,
            &mut state,
            &mut attitude,
            props,
            Surface {
                terrain: &crate::terrain::Terrain::default(),
                wheel_brake: false,
                rover: None,
                end_gap: None,
                time: 0.,
                dt: 0.,
                loss: &mut loss,
                crush: &mut Crush::default(),
                pulses: &mut [],
                gear: &mut Gear::Deployed,
                groups: &mut GearGroups::default(),
                applied: Vec3::ZERO,
                field: Field::default(),
            },
        );
        assert!(hit.touching && !hit.supported && !hit.damaged);
        assert!(attitude.momentum.z < 0.);
        assert!(
            hull.clearance(patch, state.r, basis, props.center, Gear::Deployed)
                .abs()
                < 1e-7
        );
        attitude.momentum = Vec3::Z * (6. * props.inertia.body.diag.z);
        state.v = planet.surface_velocity(state.r);
        let hit = hull.solve(
            patch,
            &mut state,
            &mut attitude,
            props,
            Surface {
                terrain: &crate::terrain::Terrain::default(),
                wheel_brake: false,
                rover: None,
                end_gap: None,
                time: 0.,
                dt: 0.,
                loss: &mut loss,
                crush: &mut Crush::default(),
                pulses: &mut [],
                gear: &mut Gear::Deployed,
                groups: &mut GearGroups::default(),
                applied: Vec3::ZERO,
                field: Field::default(),
            },
        );
        assert!(hit.damaged && hit.speed > LAND_VERTICAL);
        assert!(loss[1] > 0. && loss[0] == 0. && loss[2] == 0.);
    }
}
