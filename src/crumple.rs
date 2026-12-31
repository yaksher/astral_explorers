//! Irreversible folding of shells, fins and exposed ends. The rigid impulse has
//! already changed bulk motion. Only the high-frequency load passed to
//! the frame can be attenuated by plastic work here.
use super::super::Impact;
use super::{Attitude, Frame, Hull, Shape, Vec3};
use crate::airframe::{Airframe, Properties};
use crate::craft::{Profile, Slots, Spec};

/// The remaining material after an inline shell tears across its middle.
/// Both short sections keep their original collar and share the cut plane.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ShellSection {
    #[default]
    Whole,
    Fore,
    Aft,
}

impl ShellSection {
    /// Tanks split at equal volume. Two dry adapter collars constrain
    /// the cut to mid-length, so integrate the same linear taper as
    /// the rigid mass model on each side of that plane.
    pub(crate) fn dry_share(self, spec: crate::craft::Hardware) -> f64 {
        if self == Self::Whole {
            return 1.;
        }
        if !matches!(spec.profile, Profile::Adapter { .. }) || !spec.tapered() {
            return 0.5;
        }
        let a = f64::from(spec.top_width);
        let b = f64::from(spec.bottom_width);
        let mid = 0.5 * (a + b);
        let fore = 0.5 * (a * a + a * mid + mid * mid) / (a * a + a * b + b * b);
        if self == Self::Fore { fore } else { 1. - fore }
    }

    pub(super) fn half(self, height: f64) -> f64 {
        if self == Self::Whole {
            0.
        } else {
            0.5 * height
        }
    }
    fn other(self) -> Self {
        match self {
            Self::Fore => Self::Aft,
            Self::Aft => Self::Fore,
            Self::Whole => unreachable!("only a divided shell has another half"),
        }
    }
}

/// Permanent shell travel in metres, in physical instance order.
/// A lateral collapse moves the centre of the shell rings toward the
/// interior in the local X/Z plane. The far wall stays put.
#[derive(Clone, Copy, Default, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PartCrush {
    pub axial: f32,
    /// Portion of axial travel taken up at a pod's floor, in 1/128 strokes.
    pub pod_floor: u8,
    pub section: ShellSection,
    pub inset: [f32; 2],
    /// Lost span on each thrust-frame fin from 0 (straight) to 255 (fully folded).
    pub fins: [u8; 4],
}

#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
pub(in crate::flight) enum Fin {
    Control0,
    Control1,
    Control2,
    Control3,
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub(super) enum Yield {
    Rigid,
    Fin(Fin),
    Casing(f64),
}

impl Fin {
    pub(super) const CONTROL: [Self; 4] = [
        Self::Control0,
        Self::Control1,
        Self::Control2,
        Self::Control3,
    ];

    fn index(self) -> usize {
        self as usize
    }

    pub(super) fn tip(self, fold: PartCrush) -> f32 {
        (Spec::FIN_ROOT + PartCrush::control_span(fold.fins[self.index()])) as f32
    }

    pub(super) fn axis(self, frame: Frame) -> Vec3 {
        let (x, z) = self.direction();
        frame.right * f64::from(x) + frame.right.cross(frame.axis) * f64::from(z)
    }
    pub(super) fn direction(self) -> (f32, f32) {
        use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};
        (FRAC_PI_4 + self.index() as f32 * FRAC_PI_2).sin_cos()
    }
}

impl PartCrush {
    pub(crate) const POD_BASE: f32 = Spec::POD_SHELL[18][1];
    /// Radius at the nose and depth to the shoulder of the native pod.
    pub const POD_TIP: f32 = Spec::POD_SHELL[2][1];
    pub(crate) const POD_SHOULDER: f32 = Spec::POD_SHELL[14][0];
    pub const CAP_SLOPE: f32 = (Spec::POD_SHELL[14][1] - Self::POD_TIP) / Self::POD_SHOULDER;
    /// Depth and radius in metres at the narrowest ring behind the booster tip.
    pub const NOSE: (f32, f32) = (Spec::BOOSTER_SHELL[2][0], Spec::BOOSTER_SHELL[2][1]);
    /// Outer radius of the default booster rim in metres.
    pub const BOOSTER_BELL: f32 = Spec::BOOSTER_SHELL[8][1];
    /// Integral fins pivot 5 cm outside the 2.5 m engine housing.
    pub const CONTROL_ROOT: f32 = Spec::FIN_ROOT as f32;

    /// Leave five centimetres of folded sheet around the hinge bearing.
    pub const fn control_span(lost: u8) -> f64 {
        0.8 - Self::CONTROL_STROKE * (lost as f64 / 255.)
    }

    const CONTROL_STROKE: f64 = 0.75;

    pub fn radial(self) -> f32 {
        let [x, z] = self.inset;
        (x * x + z * z).sqrt()
    }

    /// A floor hit moves the entire cap towards the shoulder without
    /// widening its rim. Only the crushed nose increases the tip radius.
    pub fn nose_depth(self, stroke: f32) -> f32 {
        if self.pod_floor == 0 {
            return self.axial;
        }
        // Subtract in whole steps so the nose does not change by an
        // ulp when only the other end is moving.
        let total = (self.axial * 128. / stroke).round();
        (total - f32::from(self.pod_floor)) * (stroke / 128.)
    }

    pub fn shortening(self, height: f32) -> f32 {
        self.axial + self.section.half(f64::from(height) - f64::from(self.axial)) as f32
    }

    pub fn removed_length(self, s: crate::craft::Hardware) -> f64 {
        let remaining = f64::from(s.height) - f64::from(self.axial);
        match self.section {
            ShellSection::Whole => 0.,
            ShellSection::Fore => remaining * (1. - s.split_station(self.radial())),
            ShellSection::Aft => remaining * s.split_station(self.radial()),
        }
    }

    /// Mass and wall bearing must meet at the same unrounded cut.
    pub(crate) fn tank_radii(self, spec: crate::craft::Hardware) -> [f64; 2] {
        let inset = self.radial();
        let a = f64::from(0.5 * spec.top_width - inset);
        let b = f64::from(0.5 * spec.bottom_width - inset);
        if self.section == ShellSection::Whole {
            return [a, b];
        }
        let cut = a + (b - a) * spec.split_station(inset);
        if self.section == ShellSection::Fore {
            [a, cut]
        } else {
            [cut, b]
        }
    }

    pub(crate) fn axial_offset(self, spec: crate::craft::Hardware) -> f64 {
        let cut = match self.section {
            ShellSection::Whole => 0.,
            ShellSection::Fore => self.removed_length(spec),
            ShellSection::Aft => -self.removed_length(spec),
        };
        0.5 * (f64::from(self.axial) + cut)
    }

    /// Centre relative to the intact geometric midpoint, and specific
    /// inertia about that centre, in the undeformed assembly axes.
    pub(crate) fn torn_mass(
        self,
        spec: crate::craft::Hardware,
        right: Vec3,
        axis: Vec3,
    ) -> (Vec3, crate::inertia::Tensor) {
        use crate::inertia::Tensor;
        debug_assert!(self.section != ShellSection::Whole);
        let [a, b] = self.tank_radii(spec);
        let length = f64::from(spec.height) - f64::from(self.axial) - self.removed_length(spec);
        let (shift, own) = if a == b {
            (0., Tensor::cylinder(axis, a, length))
        } else {
            Tensor::frustum(axis, a, b, length)
        };
        let at = self.side_offset(right, axis) + axis * (self.axial_offset(spec) + shift);
        (at, own)
    }

    pub(super) fn cut_depth(self, frame: Frame) -> f64 {
        self.removed_length(frame.hardware())
    }
    pub(super) fn center_offset(self, frame: Frame) -> Vec3 {
        // The thrust frame's outer web can cave in around a fixed block.
        // Leave the engine mass and nozzle on the original thrust line.
        let spec = frame.hardware();
        if matches!(spec.profile, Profile::Engine { .. }) {
            return Vec3::ZERO;
        }
        let side = self.offset(frame);
        if self.section != ShellSection::Whole
            || matches!(spec.profile, Profile::Tank { .. })
            || frame.nose
        {
            side + frame.end_axis() * self.axial_offset(spec)
        } else {
            side
        }
    }

    pub(super) fn offset(self, frame: Frame) -> Vec3 {
        self.side_offset(frame.right, frame.axis)
    }

    pub(crate) fn side_offset(self, right: Vec3, axis: Vec3) -> Vec3 {
        let [x, z] = self.inset;
        right * f64::from(x) + right.cross(axis) * f64::from(z)
    }
}

// A contact pays for permanent motion once. Its impulse acts now, but
// the steel still has to travel. A front moves along one column, from
// the struck end inwards. A side crush has its own independent stroke.
#[derive(Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize)]
struct Stroke {
    paid: f64,
    spent: f64,
    delay: f64,
    rate: f64,
}

impl Stroke {
    fn pending(self) -> bool {
        self.spent < self.paid
    }

    fn load(
        &mut self,
        work: f64,
        capacity: f64,
        length: f64,
        limit: f64,
        front: &mut Front,
    ) -> f64 {
        let left = (limit - self.paid).max(0.) * capacity;
        let used = work.min(left);
        if used > 0. {
            let first = self.paid == 0.;
            if !self.pending() {
                self.delay = front.delay;
            }
            self.paid = if used == left {
                limit
            } else {
                (self.paid + used / capacity).min(limit)
            };
            if front.speed == 0. && self.rate == 0. {
                self.spent = self.paid;
            } else {
                self.rate = self.rate.max(front.speed / length);
                // The impulsive solve has no elapsed time. Start just
                // the first loaded rim during that short pressure pulse.
                if first && front.strike && self.delay == 0. {
                    self.spent = self.paid.min((front.dt * self.rate).min(0.1));
                    if !self.pending() {
                        self.rate = 0.;
                    }
                }
            }
        }
        if self.pending() {
            front.delay = front
                .delay
                .max(self.delay + (self.paid - self.spent) / self.rate);
        }
        used
    }

    fn advance(&mut self, dt: f64) -> bool {
        if !self.pending() {
            return false;
        }
        let elapsed = dt - self.delay;
        self.delay = (-elapsed).max(0.);
        if elapsed <= 0. {
            return false;
        }
        let prior = (self.spent * 128.).floor();
        self.spent = self.paid.min(self.spent + elapsed * self.rate);
        if !self.pending() {
            self.rate = 0.;
        }
        prior != (self.spent * 128.).floor()
    }
}

// Gameplay limits in m/s and m/s². Faster blows deposit more work in
// the first impulse, without moving the crush front faster than this.
const FOLD_SPEED: f64 = 26.;
const DENSIFICATION: f64 = 135.;

#[derive(Default)]
struct Front {
    speed: f64,
    delay: f64,
    dt: f64,
    inv_mass: f64,
    strike: bool,
}
impl Front {
    fn ground(speed: f64, dt: f64, inv_mass: f64) -> Self {
        Self {
            speed: speed.clamp(super::HULL_CUSHION, FOLD_SPEED),
            delay: 0.,
            dt,
            inv_mass,
            strike: false,
        }
    }
    fn strike(load: &EndLoad, mass: f64) -> Self {
        Self {
            strike: true,
            ..Self::ground(
                load.speed(),
                crate::craft::structure::RESPONSE_STEP,
                mass.recip(),
            )
        }
    }
    fn wall(load: &EndLoad, frame: Frame) -> Self {
        let speed = load
            .speed()
            .max(super::HULL_CUSHION)
            .min(wall_rate(f64::from(frame.wall_travel())));
        Self {
            speed,
            ..Self::default()
        }
    }
}

#[derive(Clone, Copy, Default, Debug, serde::Serialize, serde::Deserialize)]
struct Wall {
    // Keep the first inward normal. Later compression can deepen the
    // same dent but must never grow a wall through a neighbouring part.
    inward: [f32; 2],
    stroke: Stroke,
}

impl Wall {
    fn inset(self, frame: Frame) -> [f32; 2] {
        if self.stroke.spent == 0. {
            return [0.; 2];
        }
        // The radius loses half the travel. The centre moves by the other half.
        let stroke = frame.wall_travel();
        // A light booster squeezed against the pad creases in roughly
        // centimetre bands. Keep the finer resolution of tank and pod rims.
        let steps = if matches!(frame.hardware().profile, Profile::Booster) {
            32.
        } else {
            128.
        };
        let amount = stroke * (self.stroke.spent * steps).floor() as f32 / (2. * steps as f32);
        self.inward.map(|x| amount * x)
    }
}

#[derive(Clone, Copy, Default, Debug, serde::Serialize, serde::Deserialize)]
struct Fold {
    section: ShellSection,
    fins: [f64; 4],
    wall: Wall,
    axial: Stroke,
    // Both ends share the continuous axial work budget. Only split
    // the resulting geometric steps, at most 1.5 * 128 for a pod.
    floor_paid: u8,
    floor_spent: u8,
    shift: Vec3,
}

impl Fold {
    fn advance_floor(&mut self, prior: f64) {
        if self.floor_spent < self.floor_paid {
            // Fill the loaded floor first if both ends are still
            // yielding. A second strike cannot move existing creases.
            let added = (self.axial.spent * 128.) as u8 - (prior * 128.) as u8;
            self.floor_spent = (self.floor_spent + added).min(self.floor_paid);
        }
    }
}

#[derive(Clone, Default, Debug, serde::Serialize, serde::Deserialize)]
pub(in crate::flight) struct Crush {
    // Fraction of travel spent, keyed by the original physical ID.
    // Undamaged ships and loose fittings have no extra allocation.
    travel: Vec<Fold>,
    forming: Slots,
}

// Render, sweep and fly the same profile. A crease is 13–15 mm across,
// encoded in five units of span. Only the profile is quantized. Rounding
// up each hit separately made a light scrape consume the whole fin.
fn fin_depth(fraction: f64) -> u8 {
    5 * (fraction * 51.).round() as u8
}

impl Crush {
    // A repeated fragment snapshot can keep the same allocation while
    // matching a fresh clone's capacity. Copy all damage on every reset.
    pub(in crate::flight) fn copy_fragment(&mut self, source: &Self) {
        let Self { travel, forming } = source;
        if !travel.is_empty() && self.travel.capacity() == travel.len() {
            self.travel.clone_from(travel);
            self.forming = forming.clone();
        } else {
            self.clone_from(source);
        }
    }

    // Both corners and subsequent hits draw from one finite reservoir.
    // Absorb small hits even when the contact hull stays unchanged.
    pub(super) fn bend_fin(&mut self, frame: Frame, fin: Fin, compression: f64) -> (f64, bool) {
        if compression <= 0. {
            return (0., false);
        }
        let work = frame.fin_work();
        let depth = &mut self.entry(frame.id).fins[fin.index()];
        let before = fin_depth(*depth);
        let rest = (1. - *depth) * work;
        let used = compression.min(rest);
        *depth = if used == rest {
            1.
        } else {
            (*depth + used / work).min(1.)
        };
        (used, before != fin_depth(*depth))
    }

    pub(in crate::flight) fn section(&self, id: usize) -> ShellSection {
        self.travel
            .get(id)
            .map_or(ShellSection::Whole, |f| f.section)
    }

    fn whole(&self, id: usize) -> bool {
        self.section(id) == ShellSection::Whole
    }

    pub(in crate::flight) fn divide(&mut self, id: usize, fore: bool) {
        debug_assert!(self.whole(id));
        let fold = self.entry(id);
        fold.axial.paid = fold.axial.spent;
        fold.wall.stroke.paid = fold.wall.stroke.spent;
        self.forming.remove(id);
        self.entry(id).section = if fore {
            ShellSection::Fore
        } else {
            ShellSection::Aft
        };
    }

    fn used(&self, id: usize) -> f64 {
        self.travel.get(id).map_or(0., |v| v.axial.spent)
    }

    pub(super) fn paid(&self, id: usize) -> f64 {
        self.travel.get(id).map_or(0., |v| v.axial.paid)
    }

    pub(super) fn shift(&self, id: usize) -> Vec3 {
        self.travel.get(id).map_or(Vec3::ZERO, |v| v.shift)
    }

    pub(super) fn wall_forming(&self, id: usize) -> bool {
        self.travel.get(id).is_some_and(|v| v.wall.stroke.pending())
    }

    fn wall(&self, id: usize) -> Wall {
        self.travel.get(id).map_or(Wall::default(), |v| v.wall)
    }

    fn entry(&mut self, id: usize) -> &mut Fold {
        if self.travel.len() <= id {
            self.travel.resize(id + 1, Fold::default());
        }
        &mut self.travel[id]
    }

    // Permanently move the lower collar and its descendants. Store offsets
    // by physical ID so a cut through the column cannot undo an earlier
    // displacement. Radial fittings follow their attachment along the skin.
    // Return the physical IDs of newly exhausted tanks. Only an
    // accepted deformation can rupture them and release their contents.
    fn displace(&mut self, shape: &Shape) -> Slots {
        let mut ruptured = Slots::new();
        let mut offset = Vec3::ZERO;
        for (i, frame) in shape.frames.iter().enumerate() {
            if i == 0 || shape.frames[i - 1].column != frame.column {
                offset = Vec3::ZERO;
                if let Some((anchor, parent)) = shape.frames[i..]
                    .iter()
                    .take_while(|a| a.column == frame.column)
                    .find_map(|a| a.host.map(|j| (a, j)))
                    && parent < i
                {
                    let host = shape.frames[parent];
                    let along = (0.5
                        - (anchor.center - host.center).dot(host.axis)
                            / f64::from(host.hardware().height))
                    .clamp(0., 1.);
                    let prior = shape.shifts.get(parent).copied().unwrap_or_default();
                    offset = self.shift(host.id) - prior;
                    if host.tank() {
                        let delta = f64::from(host.depth(self)) - shape.depth(parent);
                        offset = offset + host.axis * (along * delta);
                    }
                }
            }
            if offset != Vec3::ZERO {
                let member = self.entry(frame.id);
                member.shift = member.shift + offset;
            }
            if frame.tank() {
                let delta = f64::from(frame.depth(self)) - shape.depth(i);
                offset = offset + frame.axis * delta;
                if delta > 0.
                    && self.used(frame.id) >= 1.
                    && shape.depth(i) < f64::from(frame.hardware().crush_depth)
                {
                    ruptured.insert(frame.id);
                }
            }
        }
        ruptured
    }

    #[cfg(test)]
    pub(in crate::flight) fn axial_work(&self, hull: &Hull) -> f64 {
        hull.shape
            .frames
            .iter()
            // The impulse has already paid for travel still in progress.
            .map(|p| p.work(self.paid(p.id)))
            .sum()
    }

    pub(in crate::flight) fn fragment(&self, hull: &Hull, mask: &Slots, shared: &Slots) -> Self {
        if self.travel.is_empty() {
            return Self::default();
        }
        let mut forming = Slots::new();
        let mut travel = Vec::with_capacity(mask.len());
        for slot in mask.iter() {
            let mut fold = self.travel.get(hull.id(slot)).copied().unwrap_or_default();
            if shared.contains(slot) {
                fold.section = fold.section.other();
            }
            if self.forming.contains(hull.id(slot)) {
                forming.insert(travel.len());
            }
            travel.push(fold);
        }
        Self { travel, forming }
    }

    pub(in crate::flight) fn forming(&self) -> bool {
        !self.forming.is_empty()
    }

    pub(in crate::flight) fn retain(&mut self, hull: &Hull) {
        if self.forming() {
            self.forming &= &hull.shape.frames.iter().map(|f| f.id).collect::<Slots>();
        }
    }

    fn mark(&mut self, id: usize) {
        if self.travel[id].axial.pending() || self.travel[id].wall.stroke.pending() {
            self.forming.insert(id);
        } else {
            self.forming.remove(id);
        }
    }

    fn take(&mut self, frame: Frame, available: f64, front: &mut Front, floor: bool) -> f64 {
        let id = frame.id;
        if !self.whole(id) {
            return 0.;
        }
        let length = f64::from(frame.hardware().crush_depth);
        let capacity = frame.capacity();
        let fold = self.entry(id);
        let stroke = &mut fold.axial;
        let before = *stroke;
        let mut spent = stroke.load(available, capacity, length, 1., front);
        if available > spent && front.speed > 0. && (frame.tank() || frame.nose) {
            spent += stroke.load(
                available - spent,
                capacity * frame.residual_force(),
                length,
                frame.limit(),
                front,
            );
        }
        if floor {
            debug_assert!(frame.nose);
            fold.floor_paid += (stroke.paid * 128.) as u8 - (before.paid * 128.) as u8;
            fold.advance_floor(before.spent);
        }
        self.mark(id);
        spent
    }
}

impl Hull {
    // A changed shape returns the physical IDs of vessels which
    // crossed their pressure limit in this interval.
    pub(in crate::flight) fn advance_folds(
        &mut self,
        state: &mut Crush,
        loss: &mut [f64],
        dt: f64,
        time: f64,
        center: Vec3,
    ) -> Option<Slots> {
        if !state.forming() || dt <= 0. {
            return None;
        }
        let mut changed = false;
        for id in state.forming.clone().iter() {
            let fold = &mut state.travel[id];
            let prior = fold.axial.spent;
            if fold.axial.advance(dt) {
                fold.advance_floor(prior);
                changed = true;
            }
            changed |= fold.wall.stroke.advance(dt);
            state.mark(id);
        }
        if changed {
            if self.onset == f64::NEG_INFINITY {
                self.onset = time;
            }
            self.fold_center = Some(center);
            let tanks = state.displace(&self.shape);
            Self::rupture_folds(&tanks, loss);
            return Some(tanks);
        }
        None
    }
}

// Work in units of the part's impact rating. A broadside strike
// can press in a long strip of the casing. The short nozzle can
// absorb less before the mount takes over.
const BOOSTER_END: f64 = 1.5;
const SIDE_COS: f64 = 0.45;
// Shorter transverse travel than an end crush, in metres per second.
const WALL_SPEED: f64 = 7.;

fn wall_rate(travel: f64) -> f64 {
    // Leave time for the crease to propagate on smaller hardware too.
    (travel / (4. * super::super::CONTROL_DT)).min(WALL_SPEED)
}

struct Casing {
    // Smallest radius that can load the side, nominal travel in
    // metres, and available work in units of the impact rating.
    lip: f32,
    travel: f32,
    rating: f64,
}

impl Frame {
    // One sheet yields over most of its span before the stiff stub
    // bears against the motor. Share one budget across its two corners.
    pub(super) fn fin_work(self) -> f64 {
        self.hardware().impact * 0.5
    }
    pub(super) fn tank(self) -> bool {
        matches!(self.hardware().profile, Profile::Tank { .. })
    }

    // A side strike can dent the reinforced shoulder independently
    // of the travel used by an axial blow.
    fn casing(self) -> Option<Casing> {
        let spec = self.hardware();
        if !spec.model.is_empty() {
            return None;
        }
        match spec.profile {
            Profile::Pod => Some(Casing {
                // A direct blow can reach the tapered cabin above the
                // shoulder. Leave a core at the nose even at full travel.
                lip: PartCrush::POD_TIP,
                travel: 0.20 * spec.width,
                rating: 2.00,
            }),
            Profile::Engine { cluster } if !spec.airbreathing && spec.crush_depth > 0. => {
                Some(Casing {
                    // Only the cylindrical thrust frame carries a side load.
                    // Its short stiff web takes about 2.5 times the force of
                    // a tank of the same diameter before it buckles.
                    lip: 0.5 * spec.width,
                    travel: 0.11 * spec.width,
                    rating: if cluster { 2. } else { 4. },
                })
            }
            Profile::Booster if spec.crush_depth > 0. => Some(Casing {
                lip: spec.booster_shell()[8][1],
                // Keep the smallest nonzero nose ring inside the taper.
                travel: (0.25 * spec.width).min(spec.crush_depth).min(0.4),
                rating: 5.,
            }),
            _ => None,
        }
    }

    // A pod collapses into the stack from above. A tank or bell
    // shortens from below. In both cases the opposite ring stays fixed.
    pub(super) fn end_axis(self) -> Vec3 {
        if self.nose {
            self.axis * -1.
        } else {
            self.axis
        }
    }
    fn loaded_end(self) -> bool {
        self.nose || (self.exposed && self.shell())
    }

    pub(super) fn wall(self) -> bool {
        self.tank() || self.casing().is_some()
    }

    fn wall_travel(self) -> f32 {
        let spec = self.hardware();
        self.casing().map_or_else(
            || (0.5 * spec.crush_depth).min(0.2 * spec.top_width.min(spec.bottom_width)),
            |s| s.travel,
        )
    }

    pub(super) fn yields_on_ground(self) -> bool {
        self.shell() || self.casing().is_some()
    }

    fn shell(self) -> bool {
        let spec = self.hardware();
        spec.crush_depth > 0.
            && spec.model.is_empty()
            && (self.wall() || (self.exposed && spec.thrust > 0.))
    }

    // The first stroke folds a pressurized wall between two rigid
    // collars. Once it ruptures the unpressurized skin offers less
    // resistance. Keep at least a quarter of the tank for the packed
    // material and the two collars. Units are nominal crush strokes.
    fn limit(self) -> f64 {
        let spec = self.hardware();
        if self.nose {
            // The window frame gives way after the first stroke. Leave
            // the reinforced shoulder and a packed band above the floor.
            (0.75 * f64::from(PartCrush::POD_SHOULDER) / f64::from(spec.crush_depth)).min(1.5)
        } else if self.tank() && spec.crush_depth > 0. {
            (0.75 * f64::from(spec.height) / f64::from(spec.crush_depth)).min(2.5)
        } else {
            1.
        }
    }

    // Fraction of the plateau force carried by the buckled frames
    // of a cabin or the unpressurised skin of a ruptured tank.
    fn residual_force(self) -> f64 {
        if self.nose { 0.5 } else { 1. / 3. }
    }

    fn work(self, depth: f64) -> f64 {
        self.capacity() * (depth.min(1.) + (depth - 1.).max(0.) * self.residual_force())
    }

    fn capacity(self) -> f64 {
        // The bell spends its normal impact rating over its travel.
        // A tank has a longer crush path and two stiff collars.
        let spec = self.hardware();
        spec.impact
            * match spec.profile {
                Profile::Tank { .. } => 3.,
                Profile::Pod => 2.,
                Profile::Booster => BOOSTER_END,
                _ => 1.,
            }
    }

    pub(super) fn fold(self, state: &Crush) -> PartCrush {
        PartCrush {
            fins: state
                .travel
                .get(self.id)
                .map_or([0; 4], |v| v.fins.map(fin_depth)),
            section: state
                .travel
                .get(self.id)
                .map_or(ShellSection::Whole, |f| f.section),
            axial: self.depth(state),
            pod_floor: state.travel.get(self.id).map_or(0, |f| f.floor_spent),
            inset: state.wall(self.id).inset(self),
        }
    }

    pub(super) fn depth(self, state: &Crush) -> f32 {
        // A single wear event can hit many points on one rim. Keep full
        // precision for work, quantise only the shared visible envelope.
        // Losing function never moves a bell. An intact or disabled
        // nozzle must still take compressive work to fold.
        let travel = state.used(self.id);
        if travel <= 0. || !self.shell() {
            return 0.;
        }
        self.hardware().crush_depth * ((travel * 128.).floor() as f32 / 128.)
    }
}

// Cold path only. Keep all the arms and reactions in their original
// world frame until every impulse at this instant has been delivered.
// A new mass distribution must never change the next point on a rim.
pub(in crate::flight) struct Blow {
    pub row: usize,
    // The row's share of normal work during collection, converted to
    // the actual change in rotational energy when the fold commits.
    pub spin_cost: f64,
    pub body: usize,
    pub slot: usize,
    pub fin: Option<Fin>,
    pub arm: Vec3,
    pub normal: Vec3,
    pub push: f64,
    // Total damaging work and its normal component, split equally
    // between the two parts independently of the energy partition.
    pub wear: (f64, f64),
    pub normal_work: f64,
    pub joules: f64,
}

#[derive(Default)]
pub(in crate::flight) struct FoldTrial {
    proposed: Crush,
    terminal: Crush,
    absorbed: Vec<(usize, Impact)>,
}

pub(in crate::flight) struct HitTarget<'a> {
    pub attitude: &'a Attitude,
    pub air: &'a Airframe,
    pub props: Properties,
    pub loss: &'a mut [f64],
    pub state: &'a mut Crush,
    pub pulses: &'a mut [Impact],
}

struct EndLoad {
    floor: bool,
    origin: Vec3,
    axis: Vec3,
    lip: f64,
    min_cos: f64,
    amount: f64,
    pulse: Impact,
}

impl EndLoad {
    fn new(hull: &Hull, slot: usize, normal: Vec3) -> Self {
        let frame = hull.shape.frames[slot];
        let pose = hull.pose(slot);
        // Either end can load the same cabin. The broad floor stays
        // fixed relative to the uncrushed base. On a base-first strike
        // the upper structure continues down towards it.
        let axis = pose.direction(frame.end_axis());
        let floor = frame.nose && frame.exposed && normal.dot(axis) < 0.;
        let recessed = if floor { 0. } else { hull.shape.depth(slot) };
        Self {
            origin: pose.point(frame.center),
            floor,
            axis: if floor { axis * -1. } else { axis },
            min_cos: if frame.nose { SIDE_COS } else { 0.75 },
            lip: recessed - 0.5 * f64::from(frame.hardware().height),
            amount: 0.,
            pulse: Impact::default(),
        }
    }

    fn transverse(hull: &Hull, slot: usize, normal: Vec3, wall: Wall) -> (Self, Wall) {
        let frame = hull.shape.frames[slot];
        let pose = hull.pose(slot);
        let direction = if wall.stroke.paid > 0. {
            wall
        } else {
            let x = normal.dot(pose.direction(frame.right));
            let z = normal.dot(pose.direction(frame.right.cross(frame.axis)));
            let scale = (x * x + z * z).sqrt().recip();
            Wall {
                inward: [(x * scale) as f32, (z * scale) as f32],
                stroke: Stroke::default(),
            }
        };
        let [x, z] = direction.inward;
        let axis = (frame.right * f64::from(x) + frame.right.cross(frame.axis) * f64::from(z))
            .normalized();
        (
            Self {
                origin: pose.point(frame.center),
                axis: pose.direction(axis),
                floor: false,
                // The shoulder and rim can load the same wall even
                // when their diameters differ.
                min_cos: if frame.nose { SIDE_COS } else { 0.75 },
                lip: f64::from(
                    2. * hull.shape.fold(slot).radial()
                        - frame
                            .casing()
                            .map_or(0.5 * frame.hardware().width, |s| s.lip),
                ),
                amount: 0.,
                pulse: Impact::default(),
            },
            direction,
        )
    }

    fn facing(&self, offset: Vec3, normal: Vec3) -> f64 {
        let facing = normal.dot(self.axis);
        if facing < self.min_cos || offset.dot(self.axis) > self.lip + 0.02 {
            0.
        } else {
            facing
        }
    }

    fn add(
        &mut self,
        center: Vec3,
        site: Vec3,
        normal: Vec3,
        push: f64,
        axial: f64,
        work: f64,
    ) -> f64 {
        let offset = site - self.origin;
        let facing = self.facing(offset, normal);
        if facing == 0. {
            return 0.;
        }
        let amount = axial.min(work) * facing.min(1.).powi(2);
        self.amount += amount;
        self.pulse.joules += work;
        let force = self.axis * (facing * push);
        self.pulse.force = self.pulse.force + force;
        // The lip uses the original fitting, but relief is subtracted
        // from a strike measured about the surviving member.
        self.pulse.torque = self.pulse.torque + (site - center).cross(force);
        amount
    }

    // Twice the work divided by the impulse estimates the speed
    // lost at the contact, including the spin of an off-center rim.
    fn speed(&self) -> f64 {
        2. * self.amount / self.pulse.force.dot(self.axis).max(1e-9)
    }

    // The pulse already includes the full contact impulse. Remove only
    // the axial part dissipated in the column. Opposite moments at the
    // lip cancel before a finite reservoir can run out.
    fn absorbed(
        self,
        hull: &Hull,
        slot: usize,
        scale: f64,
        state: &mut Crush,
        mut front: Front,
    ) -> Option<Impact> {
        let mut work = self.amount * scale;
        if work <= 0. {
            return None;
        }
        let mut column = hull
            .column(slot)
            .filter(|p| state.whole(p.id) && state.used(p.id) < p.limit());
        let first = *column.next()?;
        if front.speed > 0. {
            // The backing structure feels the first blow. Bound the impulse
            // carried through the yielding wall by the crush force E/L over
            // this contact interval. At equal velocity the struck skin can
            // supply at most its share of the stack's kinetic energy.
            let pressure = first.capacity() / f64::from(first.hardware().crush_depth)
                * if state.used(first.id) >= 1. {
                    first.residual_force()
                } else {
                    1.
                };
            let momentum = pressure * front.dt;
            let spec = first.hardware();
            let skin = spec.dry * f64::from(spec.crush_depth / spec.height);
            let share = (skin * front.inv_mass).min(0.25);
            let sent = (momentum * momentum / self.pulse.force.dot(self.pulse.force)).min(share);
            work *= 1. - sent;
        }
        let mut left = work;
        let mut folding = false;
        for site in hull.column(slot) {
            left -= state.take(*site, left, &mut front, self.floor && site.nose);
            folding |= state.used(site.id) < state.paid(site.id);
            if left <= 0. {
                break;
            }
        }
        // During collapse, excess axial work at a backed shell goes
        // into compaction and heat. An unsupported bell can bottom out
        // on its mount. Once the stroke ends the whole load passes on.
        if left > 0.
            && folding
            && !front.strike
            && front.speed > 0.
            && hull.column(slot).any(|p| p.tank() && state.whole(p.id))
        {
            left = 0.;
        }
        self.relieved(work - left, self.pulse.joules * scale)
    }

    fn dent(
        self,
        frame: Frame,
        mut wall: Wall,
        scale: f64,
        state: &mut Crush,
        mut front: Front,
    ) -> Option<Impact> {
        let casing = frame.casing();
        let capacity = frame.hardware().impact * casing.as_ref().map_or(1., |s| s.rating);
        let length = f64::from(frame.wall_travel());
        let first = wall.stroke.paid == 0.;
        let spent = wall
            .stroke
            .load(self.amount * scale, capacity, length, 1., &mut front);
        // Only the normal component is buffered by a yielding
        // casing. Its tangential load has already reached the
        // mount. Debit the actual work once across all points.
        let budget = if casing.is_some() {
            self.amount
        } else {
            self.pulse.joules
        };
        let used = self.relieved(spent, scale * budget)?;
        if first && wall.stroke.pending() {
            // The first crease can close under the impact impulse itself.
            // A deeper indentation has to propagate across the section.
            let lip = if frame.tank() {
                0.30 * length
            } else {
                (0.15 * length).min(0.04)
            };
            wall.stroke.spent = wall.stroke.paid.min(lip / length);
            if !wall.stroke.pending() {
                wall.stroke.rate = 0.;
            }
        }
        state.entry(frame.id).wall = wall;
        state.mark(frame.id);
        Some(used)
    }

    fn relieved(&self, spent: f64, budget: f64) -> Option<Impact> {
        if spent <= 0. {
            return None;
        }
        let damp = 1. - (1. - spent / budget).max(0.).sqrt();
        Some(Impact {
            force: self.pulse.force * damp,
            torque: self.pulse.torque * damp,
            joules: spent,
        })
    }
}

#[test]
fn fragment_snapshot_restores_independent_folds_and_spilled_slots() {
    let mut dst = Crush::default();
    for n in [1, 70, 2, 0] {
        let mut src = Crush {
            travel: vec![Fold::default(); n],
            forming: Slots::all(n),
        };
        for (i, fold) in src.travel.iter_mut().enumerate() {
            fold.floor_paid = i as u8;
        }
        let bytes = bincode::serialize(&src).unwrap();
        dst.copy_fragment(&src);
        assert_eq!(dst.travel.capacity(), n);
        assert_eq!(bincode::serialize(&dst).unwrap(), bytes);
        if n > 0 {
            let storage = dst.travel.as_ptr();
            dst.travel[n - 1].floor_paid = 7;
            dst.forming.remove(n - 1);
            assert_eq!(bincode::serialize(&src).unwrap(), bytes);
            dst.travel.pop();
            dst.copy_fragment(&src);
            assert_eq!(dst.travel.as_ptr(), storage);
            src.travel[0].floor_paid = 1;
            src.forming.clear();
            assert_eq!(bincode::serialize(&dst).unwrap(), bytes);
        }
    }
}

#[test]
fn t04_wall_relief_uses_the_same_angular_impulse_as_the_strike() {
    let report = crate::craft::Craft::decode("KSP15 0 Ba[1.25:0.2:1.7:M]")
        .unwrap()
        .check();
    for section in [ShellSection::Whole, ShellSection::Fore, ShellSection::Aft] {
        let mut hull = Hull::new(report.instances());
        if section != ShellSection::Whole {
            let mut crush = Crush::default();
            crush.divide(0, section == ShellSection::Fore);
            assert!(hull.apply_wear(&[0.], &crush));
        }
        let center = hull.load_center(0);
        for height in [0., 0.1, -0.1] {
            let (mut load, _) = EndLoad::transverse(&hull, 0, Vec3::X, Wall::default());
            let site = center - Vec3::X * 0.625 + Vec3::Y * height;
            assert_eq!(load.add(center, site, Vec3::X, 100., 100., 100.), 100.);
            // Spending 3/4 of the energy removes half the impulse.
            let used = load.relieved(75., 100.).unwrap();
            let residual = used.torque - (site - center).cross(used.force);
            assert_eq!(used.force, Vec3::X * 50.);
            assert!(residual.len() < 1e-10, "{section:?} {height} {residual:?}");
        }
    }
}

impl Hull {
    /// A break may be decided before the collision shape is refitted.
    /// Read the same quantised shell dimensions the refit will use.
    pub(in crate::flight) fn current_fold(&self, slot: usize, state: &Crush) -> PartCrush {
        self.shape.frames[slot].fold(state)
    }

    pub(in crate::flight) fn folds(&self) -> &[PartCrush] {
        &self.shape.folds
    }

    pub(in crate::flight) fn fold_center_since(&self, from: f64) -> Option<Vec3> {
        if self.onset > from {
            self.fold_center
        } else {
            None
        }
    }

    // Preserve elastic motion over the approach. Only the permanent
    // displacement made at the endpoint belongs to the next interval.
    pub(in crate::flight) fn before_fold(&self, old: &Self, slot: usize) -> super::PartPose {
        let shift = |hull: &Hull| hull.shape.shifts.get(slot).copied().unwrap_or_default();
        self.pose(slot).translated(shift(old) - shift(self))
    }

    // A grounded tank ruptures as its wall reaches the failure stroke.
    // The triggering axial work must not also destroy it on the first
    // impulse. Shear and impacts on blocked ends still arrive at once.
    pub(super) fn rated_work(
        &self,
        slot: usize,
        site: Vec3,
        normal: Vec3,
        (work, compression): (f64, f64),
        ground: Option<&Crush>,
    ) -> f64 {
        let frame = self.shape.frames[slot];
        let yielding =
            frame.tank() && frame.loaded_end() && ground.is_some_and(|s| s.whole(frame.id));
        let motor = frame.exposed && matches!(frame.hardware().profile, Profile::Booster);
        if compression > 0. && (yielding || motor) && frame.shell() {
            let end = EndLoad::new(self, slot, normal);
            let axial = compression * end.facing(site - end.origin, normal).min(1.).powi(2);
            if yielding {
                // A tangent plane on round terrain tilts adjacent rim
                // normals slightly. Do not turn that roundoff into a 1% leak.
                let shear = work - axial;
                if shear <= 1e-9 * work { 0. } else { shear }
            } else {
                work - axial * (1. - 1. / BOOSTER_END)
            }
        } else {
            work
        }
    }

    // A rigid rim must not kick a flush tank clear of the load, or
    // vice versa. Give the coplanar footprint one normal velocity.
    // Two independent casings can yield at their own rates. A rigid
    // neighbour takes the load immediately. If all the supports can
    // fold, the centre can follow at half the wall's closing speed.
    fn brace_walls(&mut self, motion: &super::Motion, state: &Crush) -> Option<Vec3> {
        let first = self.points.first()?.part;
        if self.points.iter().all(|p| p.part == first) {
            return None;
        }
        let n = self.points.iter().find_map(|p| {
            let f = self.shape.frames[p.part];
            (f.wall()
                && matches!(p.yielding, Yield::Rigid)
                && p.drive == Vec3::ZERO
                && -motion.at(p.arm, p.axis).dot(p.normal) > super::HULL_CUSHION
                && p.normal.dot(self.pose(p.part).direction(f.axis)).abs() < SIDE_COS)
                .then_some(p.normal)
        })?;
        let supports = |p: &super::Point| {
            p.normal.dot(n) > 0.995 && matches!(p.yielding, Yield::Rigid) && p.drive == Vec3::ZERO
        };
        let mut closing = 0.5 * WALL_SPEED;
        let mut braced = false;
        for p in &self.points {
            if !supports(p) {
                closing = 0.;
                continue;
            }
            let f = self.shape.frames[p.part];
            braced |= f.casing().is_none();
            if !f.wall()
                || state.wall(f.id).stroke.paid >= 1.
                || p.normal.dot(self.pose(p.part).direction(f.axis)).abs() >= SIDE_COS
            {
                closing = 0.;
            }
            // Never drive a separating or lightly loaded support inward.
            let speed = -motion.at(p.arm, p.axis).dot(p.normal);
            closing = closing.min((speed - WALL_SPEED).max(0.));
        }
        for p in &mut self.points {
            if supports(p) {
                p.rebound = if braced { -closing } else { 0. };
            }
        }
        braced.then_some(n)
    }

    // A casing starts folding only under a direct blow to
    // its side. An existing crease can continue down to rolling speed,
    // but only on its original face and while stroke remains.
    pub(super) fn yield_casings(&mut self, motion: &super::Motion, center: Vec3, state: &Crush) {
        let braced = self.brace_walls(motion, state);
        for i in 0..self.points.len() {
            let point = &self.points[i];
            let frame = self.shape.frames[point.part];
            let Some(casing) = frame.casing() else {
                continue;
            };
            if !matches!(point.yielding, Yield::Rigid) {
                continue;
            }
            let wall = state.wall(frame.id);
            let speed = -motion.at(point.arm, point.axis).dot(point.normal);
            let threshold = if wall.stroke.paid > 0. {
                0.1
            } else {
                super::HULL_CUSHION
            };
            if speed <= threshold
                || wall.stroke.paid >= 1.
                || point
                    .normal
                    .dot(self.pose(point.part).direction(frame.axis))
                    .abs()
                    >= SIDE_COS
            {
                continue;
            }
            let (side, _) = EndLoad::transverse(self, point.part, point.normal, wall);
            let facing = side.facing(center + point.arm - side.origin, point.normal);
            if facing == 0. {
                continue;
            }
            let stroke = (speed * super::super::CONTROL_DT * 0.5).max(0.04);
            let travel = f64::from(casing.travel);
            let remaining = 1. - wall.stroke.paid;
            let point = &mut self.points[i];
            // If a strike would pass through the remaining wall within
            // one material step, the backing must take the residual
            // impulse now. Otherwise the receding surface will be swept
            // again after it folds.
            point.rebound = if let Some(n) = braced
                && point.normal.dot(n) > 0.995
            {
                point.rebound
            } else if speed * crate::craft::structure::RESPONSE_STEP >= travel * remaining {
                0.
            } else {
                let fraction = (stroke / travel).min(remaining);
                let available = frame.hardware().impact * casing.rating * fraction;
                -(speed * speed - 2. * available / point.normal_mass)
                    .max(0.)
                    .sqrt()
                    .min(if matches!(frame.hardware().profile, Profile::Booster) {
                        f64::INFINITY
                    } else {
                        wall_rate(travel)
                    })
            };
            // Count the full compression while the skin moves. Only
            // direct loading earns the larger wear allowance.
            point.yielding = Yield::Casing(facing.min(1.).powi(2) * (1. - 1. / casing.rating));
            point.cushion = 0.;
            point.grip = 0.1;
        }
    }

    // Parallel columns can collapse together. Set a target normal speed
    // from the sum of the work over a common stroke. Return true when
    // the solver should use our initial impulses instead of its own.
    pub(super) fn yield_ends(
        &mut self,
        motion: &super::Motion,
        center: Vec3,
        state: &Crush,
        dt: f64,
    ) -> bool {
        let Some(first) = self.points.first() else {
            return false;
        };
        let first_slot = first.part;
        let frame = self.shape.frames[first_slot];
        let axis = EndLoad::new(self, first_slot, first.normal).axis;
        let speed = if frame.nose {
            -motion.at(first.arm, first.axis).dot(first.normal)
        } else {
            -motion.vel.dot(axis)
        };
        // The narrow cap can crush even when the rocket is tilted.
        let parallel = if frame.nose { 0.85 } else { 0.975 };
        if speed <= super::HULL_CUSHION {
            return false;
        }
        if frame.loaded_end() {
            // No spring-back from a crushed end, including the final
            // stroke where too little travel remains for another step.
            for p in &mut self.points {
                if p.part == first_slot
                    && p.normal.dot(axis) >= if frame.nose { SIDE_COS } else { parallel }
                {
                    p.rebound = p.rebound.min(0.);
                }
            }
        }
        if self.points[0].normal.dot(axis) < parallel {
            return false;
        }
        // Initiate one crease on first loading. Thereafter the plateau
        // force is integrated over actual time in contact.
        let stroke = if state.paid(frame.id) == 0. {
            (speed.min(FOLD_SPEED) * dt.min(0.5 * super::super::CONTROL_DT)).max(0.04)
        } else {
            speed.min(FOLD_SPEED) * dt
        };
        // A release can force another solve at exactly the same time.
        // A zero interval supplies no additional stroke and must not turn
        // the yielding stack back into a rigid stop.
        if stroke <= 1e-9
            && state.paid(frame.id) > 0.
            && self
                .column(first_slot)
                .any(|f| state.whole(f.id) && state.used(f.id) < f.limit())
        {
            for p in &mut self.points {
                if p.part == first_slot && p.normal.dot(axis) >= parallel && p.drive == Vec3::ZERO {
                    p.rebound = motion.at(p.arm, p.axis).dot(p.normal).min(0.);
                }
            }
            return false;
        }
        let mut total = 0.;
        let mut shares = crate::scratch::Scratch::new(self.shape.frames.len(), 0.);
        let mut multiple = false;
        let mut shortest = f64::INFINITY;
        let mut bottomed = false;
        let mut full = 0.;
        let mut fresh = 0.;
        // A rim split across several surfaces can appear in more than
        // one group. Fall back to rigid support instead of counting it twice.
        for group in self.points.chunk_by(|a, b| a.part == b.part) {
            let slot = group[0].part;
            let frame = self.shape.frames[slot];
            if !frame.loaded_end() || shares[slot] != 0. {
                return false;
            }
            let end = EndLoad::new(self, slot, group[0].normal);
            if end.axis.dot(axis) < 0.995
                || group.iter().any(|p| {
                    p.drive != Vec3::ZERO
                        || p.normal.dot(end.axis) < parallel
                        || (center + p.arm - end.origin).dot(end.axis) > end.lip + 0.02
                        || (speed + motion.at(p.arm, p.axis).dot(p.normal)).abs() > 0.25 * speed
                })
            {
                return false;
            }
            let mut stroke = stroke;
            let mut work = 0.;
            let mut distance = 0.;
            for f in self.column(slot) {
                let length = f64::from(f.hardware().crush_depth);
                if !state.whole(f.id) {
                    continue;
                }
                let used = state.used(f.id);
                let limit = f.limit();
                distance += length * (limit - used);
                // Distribute load by all the material in this stroke,
                // but only debit energy for length the first blow did
                // not already cover.
                let paid = f.work(state.paid(f.id));
                full += f.work(limit) - paid;
                let step = (stroke / length).min(limit - used);
                let end = f.work(used + step);
                work += end - f.work(used);
                fresh += (end - paid).max(0.);
                stroke -= step * length;
            }
            shortest = shortest.min(distance);
            bottomed |= stroke > 1e-9;
            if work <= 0. {
                return false;
            }
            multiple |= slot != first_slot;
            shares[slot] = work / group.len() as f64;
            total += work;
        }
        let remaining = speed * speed - 2. * fresh * motion.inv_mass;
        let target = if !bottomed && remaining > super::HULL_CUSHION.powi(2) {
            let end_speed = if speed * speed > 2. * full * motion.inv_mass
                && (state.paid(frame.id) >= 1. || speed > FOLD_SPEED)
            {
                (2. * DENSIFICATION * shortest).sqrt()
            } else {
                FOLD_SPEED
            };
            -remaining.sqrt().min(FOLD_SPEED).min(end_speed)
        } else {
            0.
        };
        // On a building the next sweep only allows 2 mm of inward
        // travel. Transfer enough momentum now to stay inside that
        // allowance for a material step. The shell keeps folding.
        let target = if self.points.iter().any(|p| p.building.is_some()) {
            target.max(-super::super::ground::WALL_SPEED_LIMIT)
        } else {
            target
        };
        // A neutral first guess divides the impulse by work, then by
        // witnesses on each rim. The coupled solve can shift that load
        // for a tilted or unbalanced assembly.
        let impulse = (speed + target) / (motion.inv_mass * total);
        for p in &mut self.points {
            p.rebound = target;
            if multiple {
                p.push = shares[p.part] * impulse;
                p.friction = Vec3::ZERO;
            }
        }
        multiple
    }

    fn column(&self, slot: usize) -> impl Iterator<Item = &Frame> {
        let end = self.shape.frames[slot];
        // Walk inward, stopping at a change of column or direction.
        // The far end cannot fold through the rest of the stack.
        let frames = &self.shape.frames;
        let count = if end.nose {
            frames.len() - slot
        } else {
            slot + 1
        };
        (0..count)
            .map(move |i| &frames[if end.nose { slot + i } else { slot - i }])
            .take_while(move |site| site.column == end.column && site.axis.dot(end.axis) >= 0.98)
            .filter(move |site| site.shell() && (site.tank() || site.id == end.id))
    }

    // Group coplanar supports before drawing down a finite reservoir.
    // Spending it in witness order on a level bell can put the entire
    // residual impulse on the last foot and tear off an otherwise sound joint.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn crush_ground(
        &self,
        loaded: Slots,
        center: Vec3,
        (before, after): (&super::Motion, &super::Motion),
        scale: f64,
        dt: f64,
        state: &mut Crush,
        pulses: &mut [super::super::Impact],
        loads: &mut [super::Loads],
    ) -> bool {
        let mut changed = false;
        for slot in loaded.iter() {
            let frame = self.shape.frames[slot];
            let mut hits = self
                .points
                .iter()
                .filter(|p| p.part == slot && p.push > 0. && !matches!(p.yielding, Yield::Fin(_)));
            let Some(first) = hits.next() else { continue };
            let mut load = EndLoad::new(self, slot, first.normal);
            let member = self.load_center(slot);
            let mut side = None;
            for p in std::iter::once(first).chain(hits) {
                let (_, normal) = p.damaging_work(before, after);
                let mid = (before.at(p.arm, p.axis) + after.work_end(p.arm, p.axis)) * 0.5;
                let work = (-(p.normal * p.push + p.friction).dot(mid)).max(0.);
                // A glancing hit on a cabin rim can press both the cap and
                // the side wall. These axes are perpendicular. Squared
                // projections in add() share a single work budget even
                // when both contact surfaces take the same impulse.
                let cosine = p.normal.dot(load.axis).abs();
                let flank = if frame.nose {
                    cosine * cosine < 1. - SIDE_COS * SIDE_COS
                } else {
                    cosine < SIDE_COS
                };
                if frame.wall() && normal > 0. && flank {
                    let (wall, _) = side.get_or_insert_with(|| {
                        EndLoad::transverse(self, slot, p.normal, state.wall(frame.id))
                    });
                    wall.add(member, center + p.arm, p.normal, p.push, normal, work);
                }
                if frame.loaded_end() {
                    load.add(member, center + p.arm, p.normal, p.push, normal, work);
                }
            }
            // The interval ending at the very first impact includes
            // approach in free flight. Only the initial stress pulse can
            // be spent on folding at that epoch.
            let fresh = state.paid(frame.id) == 0.;
            let contact = if fresh {
                dt.clamp(
                    crate::craft::structure::RESPONSE_STEP,
                    0.5 * super::super::CONTROL_DT,
                )
            } else {
                dt
            };
            let mut front = Front::ground(-before.vel.dot(load.axis), contact, before.inv_mass);
            front.delay = (dt - contact).max(0.);
            let end = load.absorbed(self, slot, scale, state, front);
            let dent = side.and_then(|(load, wall)| {
                let mut front = Front::default();
                if !matches!(frame.hardware().profile, Profile::Booster) {
                    front = Front::wall(&load, frame);
                    if wall.stroke.paid == 0. {
                        front.delay = (dt - 0.5 * super::super::CONTROL_DT).max(0.);
                    }
                }
                load.dent(frame, wall, scale, state, front)
            });
            for used in end.into_iter().chain(dent) {
                changed = true;
                loads[slot].force = loads[slot].force - used.force;
                loads[slot].torque = loads[slot].torque - used.torque;
                if let Some(pulse) = pulses.get_mut(slot) {
                    pulse.joules = (pulse.joules - used.joules).max(0.);
                }
            }
        }
        changed
    }

    fn rupture_folds(tanks: &Slots, loss: &mut [f64]) {
        for tank in tanks.iter() {
            loss[tank] = 1.;
        }
    }

    // Fins carry no separate inertia. Commit their strokes before the
    // shell trial so rejecting a change in spin cannot undo a fin fold.
    fn fold_struck_fin(&self, hit: &mut Blow, fin: Fin, target: &mut HitTarget<'_>) -> bool {
        let frame = self.shape.frames[hit.slot];
        let pose = self.pose(hit.slot);
        let basis = target.attitude.basis;
        // Baked axes are f32. Normalize and remove their roundoff on a
        // square hit so a few stray microjoules cannot damage the engine.
        let radial = pose.direction(fin.axis(frame)).normalized();
        let inward = -radial.dot(basis.local(hit.normal));
        let inward = if inward > 1. - 1e-12 { 1. } else { inward };
        if inward < 0.25 {
            return false;
        }
        // Only the inward projection can shrink the span. A broadside
        // swipe still bends the root and a spent stub transmits the hit.
        let normal = hit.normal_work.min(hit.joules);
        let available = normal * inward * inward;
        let (spent, changed) = target.state.bend_fin(frame, fin, available);
        if spent <= 0. {
            return false;
        }
        // Wear is rated equally on the two parts, while the solver
        // partitions energy by compliance. Relieve the same fraction
        // of this side's normal wear, leaving shear untouched.
        let shield = hit.wear.1 * (spent / normal);
        hit.wear.0 = (hit.wear.0 - shield).max(0.);
        hit.wear.1 = (hit.wear.1 - shield).max(0.);
        if let Some(tail) = target.pulses.get_mut(hit.slot) {
            let offset = target.props.center + basis.local(hit.arm) - pose.point(frame.center);
            let damp = 1. - (1. - spent / available).max(0.).sqrt();
            let force = radial * (-inward * hit.push * damp);
            tail.force = tail.force - force;
            tail.torque = tail.torque - offset.cross(force);
            tail.joules = (tail.joules - spent).max(0.);
        }
        changed
    }

    // Keep component wear separate from the finite work assigned by
    // the coupled solver. Wear can rate both sides of a failed fitting.
    // Only each body's share of normal work can pay for its own folds.
    pub(in crate::flight) fn receive(
        &self,
        rows: &mut [Blow],
        trial: &mut FoldTrial,
        mut target: HitTarget<'_>,
        fuel: impl Iterator<Item = f64> + Clone,
    ) -> Option<Slots> {
        let mut changed = false;
        for hit in rows.iter_mut() {
            if let Some(fin) = hit.fin
                && hit.normal_work > 0.
            {
                changed |= self.fold_struck_fin(hit, fin, &mut target);
            }
        }
        let HitTarget {
            attitude,
            air,
            props,
            loss,
            state,
            pulses,
        } = target;
        let basis = attitude.basis;
        trial.absorbed.clear();
        let mut budget = 0.;
        for patch in rows.chunk_by_mut(|a, b| a.slot == b.slot) {
            let slot = patch[0].slot;
            let frame = self.shape.frames[slot];
            let damage = &mut loss[frame.id];
            if *damage < 1. {
                let work: f64 = patch
                    .iter()
                    .map(|p| {
                        self.rated_work(
                            slot,
                            props.center + basis.local(p.arm),
                            basis.local(p.normal),
                            p.wear,
                            None,
                        )
                    })
                    .sum();
                if work > 0. {
                    *damage = (*damage + work / frame.hardware().impact).min(1.);
                    changed = true;
                }
            }
            if !(frame.loaded_end() || frame.wall()) {
                continue;
            }
            let mut end = EndLoad::new(self, slot, basis.local(patch[0].normal));
            let member = self.load_center(slot);
            let mut side = None;
            let axis = end.axis;
            let broadside = |p: &Blow| {
                frame.wall()
                    && p.normal_work > 0.
                    && p.fin.is_none()
                    && basis.local(p.normal).dot(axis).abs() < SIDE_COS
            };
            for p in &mut *patch {
                if p.fin.is_some() {
                    continue;
                }
                let normal = basis.local(p.normal);
                let load = if broadside(p) {
                    &mut side
                        .get_or_insert_with(|| {
                            EndLoad::transverse(self, slot, normal, state.wall(frame.id))
                        })
                        .0
                } else if frame.loaded_end() {
                    &mut end
                } else {
                    continue;
                };
                p.spin_cost = load.add(
                    member,
                    props.center + basis.local(p.arm),
                    normal,
                    p.push,
                    p.normal_work,
                    p.joules,
                );
            }
            let work = [
                end.amount,
                side.as_ref().map_or(0., |(load, _)| load.amount),
            ];
            if work == [0.; 2] {
                continue;
            }
            if trial.absorbed.is_empty() {
                trial.proposed.travel.clone_from(&state.travel);
                trial.proposed.forming.clone_from(&state.forming);
            }
            let front = Front::strike(&end, props.mass);
            let column = end.absorbed(self, slot, 1., &mut trial.proposed, front);
            let wall = side.and_then(|(load, wall)| {
                let front = Front::wall(&load, frame);
                load.dent(frame, wall, 1., &mut trial.proposed, front)
            });
            // A simultaneous end strike and side strike have separate
            // travel limits. Only charge a witness for its own fold.
            let mut fraction = [0.; 2];
            for (i, used) in [column, wall].into_iter().enumerate() {
                if let Some(used) = used {
                    budget += used.joules;
                    trial.absorbed.push((slot, used));
                    fraction[i] = used.joules / work[i];
                }
            }
            for p in patch {
                p.spin_cost *= fraction[usize::from(broadside(p))];
            }
        }
        if budget <= 0. {
            return changed.then(Slots::new);
        }
        // Check before committing travel or debiting the pulse.
        // The first crease alone can be affordable even when
        // the spin at the end of the paid stroke would be impossible.
        let momentum = basis.local(attitude.momentum);
        let spin_delta = |folds: &Crush| {
            if momentum == Vec3::ZERO {
                return 0.;
            }
            let inertia = air.folded_inertia(props, fuel.clone(), |i| {
                let frame = self.shape.frames[i];
                let axis = self.pose(i).direction(frame.axis);
                let fold = frame.fold(folds);
                let depth = if fold.section != ShellSection::Whole || frame.tank() || frame.nose {
                    f64::from(fold.axial) + fold.cut_depth(frame)
                } else {
                    0.
                };
                let prior = self.shape.shifts.get(i).copied().unwrap_or_default();
                let shift = folds.shift(frame.id) - prior;
                let center = self.pose(i).point(frame.center)
                    + shift
                    + self.pose(i).direction(fold.center_offset(frame));
                let spec = frame.hardware();
                (center, axis, spec, fold, f64::from(spec.height) - depth)
            });
            0.5 * momentum
                .dot(inertia.inverse.apply(momentum) - props.inertia.inverse.apply(momentum))
        };
        let at_end = if momentum != Vec3::ZERO && trial.proposed.forming() {
            let end = &mut trial.terminal;
            end.travel.clone_from(&trial.proposed.travel);
            for id in trial.proposed.forming.iter() {
                let part = &mut end.travel[id];
                part.axial.spent = part.axial.paid;
                part.floor_spent = part.floor_paid;
                part.wall.stroke.spent = part.wall.stroke.paid;
            }
            end.displace(&self.shape);
            spin_delta(end)
        } else {
            0.
        };
        let ruptured = trial.proposed.displace(&self.shape);
        // The event records the actual energy change at this instant.
        // Subsequent shortening draws on the work already committed.
        let spin = spin_delta(&trial.proposed);
        if at_end > budget || spin > budget {
            for p in rows {
                p.spin_cost = 0.;
            }
            return changed.then(Slots::new);
        }
        for p in rows {
            p.spin_cost *= spin / budget;
        }
        std::mem::swap(state, &mut trial.proposed);
        Self::rupture_folds(&ruptured, loss);
        for &(slot, used) in &trial.absorbed {
            if let Some(tail) = pulses.get_mut(slot) {
                tail.joules = (tail.joules - used.joules).max(0.);
                tail.force = tail.force - used.force;
                tail.torque = tail.torque - used.torque;
            }
        }
        Some(ruptured)
    }
}

impl Shape {
    // Only the outer edge can fold in towards the motor. A strike
    // on the flank of a fin still loads the mount in shear.
    pub(super) fn yield_fin(
        &self,
        poses: &[super::PartPose],
        point: &mut super::Point,
        fin: Fin,
        motion: &super::Motion,
        crush: &Crush,
    ) {
        let slot = point.part;
        let frame = self.frames[slot];
        let speed = -motion.at(point.arm, point.axis).dot(point.normal);
        let remaining = 1.
            - crush
                .travel
                .get(frame.id)
                .map_or(0., |v| v.fins[fin.index()]);
        if remaining <= 0. || speed <= super::HULL_CUSHION {
            return;
        }
        let radial = fin.axis(frame);
        let radial = poses.get(slot).map_or(radial, |p| p.direction(radial));
        if point.normal.dot(radial) > -0.25 {
            return;
        }
        point.yielding = Yield::Fin(fin);
        // Use the same stroke cadence as a collapsing bell. For an
        // isolated point the remaining energy sets the normal speed.
        // A patch shares the resulting work after the coupled solve.
        let stroke = (speed * super::super::CONTROL_DT * 0.5).max(0.04);
        let travel = PartCrush::CONTROL_STROKE;
        // Once the tip moves inside the projected rim, the housing takes
        // the remaining load. Keep that hit inelastic and let the fin
        // spend only its share of the work.
        let axis = poses
            .get(slot)
            .map_or(frame.axis, |p| p.direction(frame.axis));
        let tip = f64::from(fin.tip(self.fold(slot))) - stroke;
        let rim = f64::from(frame.hardware().width) * 0.5 * point.normal.cross(axis).len();
        if travel * remaining <= stroke || -tip * point.normal.dot(radial) <= rim {
            point.rebound = 0.;
            return;
        }
        let available = frame.fin_work() * remaining.min(stroke / travel);
        point.rebound = -(speed * speed - 2. * available / point.normal_mass)
            .max(0.)
            .sqrt();
    }

    pub(super) fn fold(&self, slot: usize) -> PartCrush {
        self.folds.get(slot).copied().unwrap_or_default()
    }

    pub(super) fn depth(&self, slot: usize) -> f64 {
        f64::from(self.fold(slot).axial)
    }

    pub(super) fn shorten(&mut self, state: &Crush) {
        self.folds.clear();
        self.shifts.clear();
        self.folds.extend(self.frames.iter().map(|f| f.fold(state)));
        if self.frames.iter().any(|f| state.shift(f.id) != Vec3::ZERO) {
            self.shifts
                .extend(self.frames.iter().map(|f| state.shift(f.id)));
        }
    }
}
