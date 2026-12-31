//! Baked part geometry with live per-instance mass and thrust.
//! Positions are in body axes (+Y toward the nose), measured from the tip.
use crate::{
    craft::{Hardware, Instance, Part, PropInstallation, Report, Slots, Spec},
    flight::{
        Gear, PartCrush, PartPose, Stage, Vec3,
        gear::{GearView, WheelLink},
    },
    inertia::{Inertia, Tensor},
    thermal::windward,
};
use std::f64::consts::{FRAC_1_SQRT_2, PI};

pub(crate) const MAX_THROW: f64 = PI / 12.;
#[path = "fairing_air.rs"]
mod fairing_air;
use fairing_air::Shell;
#[path = "body_wave.rs"]
mod body_wave;
pub use body_wave::AreaRule;
use body_wave::ProfileDrag;
#[path = "exposure.rs"]
mod exposure;
use exposure::{BASE_DRAG, Face, Seam, Shoulder, Side};
#[path = "gimbal.rs"]
mod gimbal;
#[path = "panels.rs"]
mod panels;
pub(crate) use gimbal::Gimbals;
#[path = "strips.rs"]
mod strips;
use panels::Panel;
pub use panels::Polar as WingPolar;
#[path = "air_sweep.rs"]
mod sweep;
pub use sweep::LiftSweep;

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct Airframe {
    stacks: Vec<Stack>,
    // Derived by the EVA controller each tick. Ordinary recovery hardware
    // has no steering lines and keeps the existing drag law.
    #[serde(skip)]
    pub(crate) canopy_trim: Option<CanopyTrim>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct CanopyTrim {
    pub drag: f64,
    pub lift_axis: Vec3,
}

impl CanopyTrim {
    /// The lift component is orthogonal to the airflow, so steering cannot
    /// add energy. The pressure and inflated area scale both components.
    pub fn force(self, v: Vec3, half_rho_speed_area: f64) -> Vec3 {
        (self.lift_axis.cross(v) - v * self.drag) * half_rho_speed_area
    }
}

reuse_clone!(Airframe {
    stacks,
    canopy_trim
});

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub struct Properties {
    pub mass: f64,
    /// Body-axis inertia about the instantaneous center of mass, kg m².
    pub inertia: Inertia,
    pub center: Vec3,
    stack: usize,
}

#[derive(Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Loads {
    pub force: Vec3,
    pub torque: Vec3,
}
impl Loads {
    fn apply(&mut self, arm: Vec3, force: Vec3) {
        self.force = self.force + force;
        self.torque = self.torque + arm.cross(force);
    }
}

/// Convert positive local aerodynamic work into absorbed power. In
/// calibration fixtures we can instead collect total drag dissipation.
pub struct Entry<'a> {
    skin: Option<crate::thermal::Skin<'a>>,
    // Only a live integration trial collects the dose in material coordinates.
    resolved: Option<&'a mut [crate::thermal::Zones]>,
    temperature: f64,
    rarefaction: f64,
}
impl<'a> Entry<'a> {
    pub fn new(
        stores: &'a crate::thermal::Thermal,
        props: Properties,
        density: f64,
        temperature: f64,
    ) -> Self {
        debug_assert!(density > 0.);
        Self {
            skin: Some(stores.skin(props.stack)),
            resolved: None,
            temperature,
            rarefaction: density.sqrt().recip(),
        }
    }
    pub fn resolve(mut self, watts: &'a mut [crate::thermal::Zones]) -> Self {
        self.resolved = Some(watts);
        self
    }

    pub fn cold(density: f64, temperature: f64) -> Self {
        Self {
            skin: None,
            resolved: None,
            temperature,
            rarefaction: density.sqrt().recip(),
        }
    }
}

pub struct Readings<'a> {
    pub entry: Option<Entry<'a>>,
    pub sites: &'a mut [Loads],
    pub watts: &'a mut [f64],
    pub stalled: &'a mut u8,
}

/// Kinetic contribution to the game's recovery temperature in kelvin.
pub(crate) fn recovery_rise(speed_sq: f64) -> f64 {
    speed_sq * 0.000445
}

impl Readings<'_> {
    #[inline(always)]
    fn absorb(
        &mut self,
        slot: usize,
        speed_sq: f64,
        loss: f64,
        coefficient: f64,
        distribution: impl FnOnce() -> crate::thermal::Zones,
    ) {
        let Some(entry) = &mut self.entry else {
            self.watts[slot] += loss;
            return;
        };
        if loss <= 0. {
            return;
        }
        let rise = recovery_rise(speed_sq);
        let recovery = entry.temperature + rise;
        let fraction = (coefficient * entry.rarefaction).min(0.40);
        // No drag heat enters a zone hotter than the recovering gas.
        // The thermal solver accounts for background cooling separately.
        let absorbed = |kelvin: f64| {
            let head = (recovery - kelvin).max(0.);
            loss * fraction * (head / (rise + 50.)).min(1.)
        };
        let Some(skin) = &entry.skin else {
            self.watts[slot] += absorbed(crate::thermal::PartHeat::default().kelvin);
            return;
        };
        let t = skin.zones(slot);
        if recovery <= crate::thermal::EQUILIBRIUM {
            return;
        }
        let weights = distribution();
        let power: crate::thermal::Zones = std::array::from_fn(|i| weights[i] * absorbed(t[i]));
        self.watts[slot] += power.iter().sum::<f64>();
        if let Some(out) = &mut entry.resolved {
            for (zone, watts) in out[slot].iter_mut().zip(power) {
                *zone += watts;
            }
        }
    }
}

#[derive(Clone, Copy)]
pub struct Flow {
    pub density: f64,
    pub inverse_sound: f64,
    pub velocity: Vec3,
    pub omega: Vec3,
    pub fins: Hinges,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Steering {
    axis: Option<Vec3>,
    angles: [f64; 4],
}

/// Per-copy overrides of the installed nozzle cone and the normal hinge throw.
#[derive(Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct SteeringLimits {
    pub gimbal: Option<u8>,
    pub authority: Option<u8>,
}

/// Travel about each physical hinge after mixing pitch, yaw and roll.
/// Zero travel samples the committed pose, including during forecasts.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Hinges {
    pub command: Vec3,
    travel: f64,
}

impl Hinges {
    pub fn after(command: Vec3, dt: f64) -> Self {
        Self {
            command,
            travel: 360_f64.to_radians() * dt,
        }
    }

    fn approach(self, current: f64, target: f64) -> f64 {
        let change = target - current;
        if self.travel == 0. {
            return current;
        }
        if change.abs() <= self.travel + 1e-13 {
            target
        } else {
            current + self.travel.copysign(change)
        }
    }
}

// Static experiments (wind tunnel and reference polars) specify the
// settled command directly, without advancing a vehicle clock.
impl From<Vec3> for Hinges {
    fn from(command: Vec3) -> Self {
        Self {
            command,
            travel: 2. * MAX_THROW,
        }
    }
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct Stack {
    sites: Vec<Site>,
    shell: Option<Box<Shell>>,
    pressure_bound: f64,
    seams: std::sync::Arc<[Seam]>,
    shoulders: Vec<Shoulder>,
    sides: std::sync::Arc<[Side]>,
    // A search hint only. A cold restore can always visit all candidates.
    #[serde(skip)]
    cone: Option<std::sync::Arc<exposure::WakeCone>>,
    // Motion can invalidate the tight flow-angle rejection before
    // it exceeds the larger distance allowance for a nearby blocker.
    shifted: Slots,
    unbounded: Slots,
    thrust_moment: Vec3,
    thrust_axis: Vec3,
    reaction_mask: Slots,
    gimbals: Vec<(usize, f64)>,
    has_gear: bool,
    fins: Option<Fins>,
    panels: Vec<Panel>,
}

reuse_clone!(Stack {
    sites,
    shell,
    pressure_bound,
    seams,
    shoulders,
    sides,
    cone,
    shifted,
    unbounded,
    thrust_moment,
    thrust_axis,
    reaction_mask,
    gimbals,
    has_gear,
    fins,
    panels,
});

// The projected envelope uses f32. For a fitted tank, rounding the
// shared cut radius to that precision shifts both centroids and
// creates momentum when a spinning vessel tears.
fn mass_radii(
    radius: f64,
    taper: f32,
    part: Part,
    fitted: impl FnOnce() -> Option<(Hardware, PartCrush)>,
) -> [f64; 2] {
    if taper != 0.
        && (part.tank() || part.adapter())
        && let Some((spec, fold)) = fitted()
    {
        return fold.tank_radii(spec);
    }
    [
        radius - f64::from(taper.max(0.)),
        radius + f64::from(taper.min(0.)),
    ]
}

fn end_offset([dx, dz]: [f32; 2], axis: Vec3, right: Vec3) -> Vec3 {
    if dx == 0. && dz == 0. {
        return Vec3::ZERO;
    }
    right * f64::from(dx) + right.cross(axis) * f64::from(dz)
}

impl PropInstallation {
    /// Mass centre and specific inertia about the model origin, including
    /// the parallel-axis terms of both the rotor and the sealed casing.
    fn moments(&self, center: Vec3, axis: Vec3, height: f64, dry: f64) -> (Vec3, Tensor) {
        let share = self.rotor_kg / dry;
        let (offset, casing) = Tensor::revolved(axis, self.casing);
        let hub = center + axis * (0.5 * height - f64::from(self.depth));
        let body = center + axis * offset;
        let disk = Tensor::cylinder(axis, self.diameter_m * 0.5, 2. * f64::from(self.half));
        let mut tensor = Tensor::default();
        tensor.accumulate(casing, 1. - share);
        tensor.accumulate(Tensor::shift(body), 1. - share);
        tensor.accumulate(disk, share);
        tensor.accumulate(Tensor::shift(hub), share);
        (body + (hub - body) * share, tensor)
    }
}

impl Spec {
    /// The tractor's elastic node follows its mass centre. Return the axial
    /// offset from the geometric centre and the intrinsic tensor per kg.
    /// The existing pusher retains its geometric structural node.
    pub(crate) fn tractor_frame(&self, axis: Vec3) -> Option<(f64, Tensor)> {
        let prop = self.prop_installation().filter(|p| p.tractor)?;
        let (at, mut own) = prop.moments(Vec3::ZERO, axis, f64::from(self.height), self.dry);
        own.accumulate(Tensor::shift(at), -1.);
        Some((at.dot(axis), own))
    }
}

fn site_tensor(
    center: Vec3,
    axis: Vec3,
    [a, b]: [f64; 2],
    height: f64,
    part: crate::craft::Part,
    (nose_curve, skew): (Option<u8>, Vec3),
    panel: Option<&Panel>,
) -> (Vec3, Tensor) {
    if let Some(prop) = part.spec().prop_installation() {
        return prop.moments(center, axis, height, part.spec().dry);
    }
    if skew != Vec3::ZERO {
        let (shift, mut tensor) = Tensor::skewed_frustum(axis, skew, a, b, height);
        let mass_center = center + shift;
        tensor.accumulate(Tensor::shift(mass_center), 1.);
        return (mass_center, tensor);
    }
    if a != b {
        let (shift, mut tensor) = if let Some(curve) = nose_curve {
            let rings =
                crate::craft::Hardware::needle_shell(height as f32, a as f32, b as f32, curve);
            Tensor::revolved(axis, &rings)
        } else if matches!(part.spec().profile, crate::craft::Profile::Nose { .. }) {
            Tensor::revolved(axis, &part.spec().wall_profile)
        } else {
            Tensor::frustum(axis, a, b, height)
        };
        let mass_center = center + axis * shift;
        tensor.accumulate(Tensor::shift(mass_center), 1.);
        return (mass_center, tensor);
    }
    let mut tensor = match panel {
        Some(p) => p.inertia(),
        None if part.natural() => Tensor::spheroid(axis, a, height * 0.5),
        None => Tensor::cylinder(axis, a, height),
    };
    tensor.accumulate(Tensor::shift(center), 1.);
    (center, tensor)
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
struct Site {
    covered: bool,
    mass_center: Vec3,
    // Bottom radius minus top radius. The envelope uses the larger end.
    taper: f32,
    part: crate::craft::Part,
    nose_curve: Option<u8>,
    skew: [f32; 2],
    center: Vec3,
    axis: Vec3,
    right: Vec3,
    dry: f64,
    half: f64,
    // Inertia per kg about the tip, including the parallel-axis term.
    tensor: Tensor,
    profile: ProfileDrag,
    // Effective areas (Cd * m²) of the three flow orientations.
    fore: f64,
    aft: f64,
    side: f64,
    transfer: f64,
    radius: f32,
    gear_area: f64,
    canopy: f64,
    thrust_share: f64,
}

impl Site {
    fn end_offset(&self) -> Vec3 {
        end_offset(self.skew, self.axis, self.right)
    }
    /// The pressure solve acts at the geometric site. Transport the
    /// wrench to the elastic node when it follows the mass centre.
    fn shift_load(&self) -> bool {
        self.taper != 0. && self.part.can_tear()
            || self.covered
            || self.center != self.mass_center && self.part.tractor()
    }

    /// Axial pressure on an end cap belongs to that end. The inclined
    /// wall of an adapter, and the skin of a streamlined shell, span both
    /// halves. Retain the split of their projected areas even when a
    /// neighboring fitting completely seals the end disc.
    fn heat_weights(&self, work: Vec3, area: f64, wave: f64) -> crate::thermal::Zones {
        let mut q = windward(work);
        if work.y == 0. || area <= 0. {
            return q;
        }
        let far = if self.profile.fore > 0. {
            f64::from(self.profile.far[usize::from(work.y < 0.)])
                + 0.5 * f64::from(self.profile.rise) * (wave - 1.)
        } else if f64::from(self.taper) * work.y > 0. {
            // The exposed skirt projects onto the annulus between
            // the end radii. Only its inner disc can be shielded.
            let cd = if work.y > 0. {
                self.part.spec().face_cd
            } else {
                BASE_DRAG
            };
            let r = f64::from(self.radius);
            let middle = r - 0.5 * f64::from(self.taper.abs());
            cd * PI * (r * r - middle * middle)
        } else {
            return q;
        };
        let share = (far / area).clamp(0., 1.);
        for i in [0, 1, 4, 5] {
            // Contributions from the side walls are equal on both
            // halves, so this moves only the axial share.
            let delta = (q[i + 2] - q[i]) * share;
            q[i] += delta;
            q[i + 2] -= delta;
        }
        q
    }
}

/// One hinge in the current assembly frame, including structural flex.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ControlSurface {
    pub slot: usize,
    /// Only the trailing-edge fitting moves on an aileron wing.
    pub aileron: bool,
    /// Radians about the outboard hinge axis.
    pub angle: f64,
    pub locked: bool,
    pivot: Vec3,
    span: Vec3,
}

impl ControlSurface {
    pub(crate) fn hinge(self) -> (Vec3, Vec3) {
        (self.pivot, self.span)
    }

    pub(crate) fn on_pad(slot: usize, part: &Instance) -> Self {
        let pose = part.transform();
        let wing = part.wing.expect("control surface has a wing");
        let chord = vector(pose.direction([0., 1., 0.])).normalized();
        let span = vector(pose.direction([0., 0., 1.])).normalized();
        let site = vector(pose.center());
        let aileron = wing.control == crate::craft::WingControl::Aileron;
        let (pivot, span) = if aileron {
            panels::aileron_axis(
                site,
                chord,
                span,
                wing.root(),
                wing.span(),
                wing.sweep_offset(),
                wing.root() - wing.tip(),
            )
        } else {
            (site + chord * (0.25 * wing.root()), span)
        };
        Self {
            slot,
            angle: 0.,
            locked: false,
            aileron,
            pivot,
            span,
        }
    }

    /// Compose the hinge motion with the structural pose for this copy.
    pub fn pose(self, mount: PartPose) -> PartPose {
        mount.rotated_about(self.pivot, self.span, self.angle)
    }
}

/// Condition of the four steering fins in deflection order. A folded
/// stub still carries passive loads. A locked servo cannot steer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FinCondition {
    /// Lost span in the same units as PartCrush::fins.
    pub folded: [u8; 4],
    pub locked: bool,
}

impl FinCondition {
    pub fn can_steer(self) -> bool {
        !self.locked && self.folded != [u8::MAX; 4]
    }
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
struct Fins {
    throw: f64,
    angles: [f64; 4],
    #[serde(skip)]
    targets: Option<[f64; 4]>,
    locked: bool,
    lost: [u8; 4],
    site: usize,
    center: Vec3,
    axis: Vec3,
    radial: [Vec3; 4],
}
impl Fins {
    /// Use the same orthonormal basis and lever arm on a fresh bake
    /// and after flex. The source pose can be single precision.
    fn at(site: usize, center: Vec3, axis: Vec3, right: Vec3, height: f64) -> Self {
        let front = right.cross(axis).normalized();
        let right = axis.cross(front);
        let a = (right + front) * FRAC_1_SQRT_2;
        let b = (right - front) * FRAC_1_SQRT_2;
        Self {
            throw: MAX_THROW,
            locked: false,
            lost: [0; 4],
            angles: [0.; 4],
            targets: None,
            site,
            center: center + axis * (1.05 * crate::craft::Spec::FIN_HEIGHT_SCALE - 0.5 * height),
            axis,
            radial: [a, b, a * -1., b * -1.],
        }
    }

    // A crushed bell can disable thrust while the controls still work.
    // Only a fin folded down to its hinge loses all travel. The remaining
    // stub still carries passive aerodynamic and thermal loads.
    fn deflection(&self, i: usize, hinges: Hinges) -> f64 {
        self.motion(i, hinges).0
    }

    fn motion(&self, i: usize, hinges: Hinges) -> (f64, f64) {
        if self.locked || self.lost[i] == u8::MAX {
            (0., 0.)
        } else {
            let target = self.angle(self.radial[i], hinges.command);
            (hinges.approach(self.angles[i], target), target)
        }
    }

    // Positive hinge rotation about R sends the leading edge toward R × Y.
    // The resulting normal force in forward flight gives a moment along
    // arm.y * R - radius * Y. The tail's arm.y is negative.
    fn angle(&self, radial: Vec3, command: Vec3) -> f64 {
        -self.throw * (radial.dot(command) + command.y).clamp(-1., 1.)
    }
}

fn vector([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(f64::from(x), f64::from(y), f64::from(z))
}

/// Smooth, bounded transonic pressure rise. This is an authored game
/// curve. Hold the high Mach end constant instead of extrapolating.
fn wave_drag(mach: f64) -> f64 {
    fn ease(x: f64) -> f64 {
        x * x * (3. - 2. * x)
    }
    if mach <= 0.65 {
        1.
    } else if mach < 1.05 {
        1. + 0.36 * ease((mach - 0.65) * 2.5)
    } else if mach < 2. {
        1.36 - 0.22 * ease((mach - 1.05) / 0.95)
    } else if mach < 5. {
        1.14 - 0.10 * ease((mach - 2.) / 3.)
    } else {
        1.04
    }
}

impl Airframe {
    /// A lone spheroid recedes about its center at constant density.
    /// There are no seams, control surfaces or neighboring columns.
    pub(crate) fn recede_rock(&mut self, kg: f64) {
        let stack = &mut self.stacks[0];
        debug_assert_eq!(stack.sites.len(), 1);
        let s = &mut stack.sites[0];
        debug_assert!(s.part.natural());
        let spec = s.part.spec();
        let scale = (kg / spec.dry).cbrt();
        let width = f64::from(spec.width) * scale;
        let height = f64::from(spec.height) * scale;
        let radius = 0.5 * width;
        s.dry = kg;
        s.half = height * 0.5;
        s.radius = radius as f32;
        s.tensor = site_tensor(
            s.center,
            s.axis,
            [radius; 2],
            height,
            s.part,
            (None, Vec3::ZERO),
            None,
        )
        .1;
        s.fore = PI * radius * radius * spec.face_cd;
        s.aft = BASE_DRAG * (PI * radius * radius);
        s.side = spec.side_cd * height * width;
        s.transfer = 0.021 / radius.sqrt();
        stack.pressure_bound = s.fore.max(s.aft) + s.side;
    }

    pub(crate) fn set_dry_mass(&mut self, row: usize, slot: usize, kg: f64) {
        self.stacks[row].sites[slot].dry = kg;
    }

    pub fn remove_stage(&mut self, row: usize) {
        self.stacks.remove(row);
    }

    /// A ballistic forecast cannot stage. Retain only the current row
    /// and reuse its site buffers as the source burns or sheds hardware.
    pub fn copy_active(&mut self, source: &Self, props: &mut Properties) {
        std::slice::from_ref(&source.stacks[props.stack]).clone_into(&mut self.stacks);
        props.stack = 0;
    }

    /// Bake the visible columns after each cut. Only two faces on the
    /// same column shield one another, including across a stack decoupler.
    pub fn new(report: &Report) -> Self {
        let mut frame = Self::bake(report.groups.iter().map(|g| g.instances.as_slice()));
        for (row, group) in report.groups.iter().enumerate() {
            frame.set_outputs(row, &group.stage.outputs);
        }
        frame
    }

    /// Include faces that used to be covered by the parent.
    pub fn fragment(parts: &[Instance]) -> Self {
        Self::bake(std::iter::once(parts))
    }

    fn bake<'a>(groups: impl ExactSizeIterator<Item = &'a [Instance]>) -> Self {
        let mut frame = Self {
            stacks: Vec::with_capacity(groups.len()),
            canopy_trim: None,
        };
        for group in groups {
            let mut sites = Vec::<Site>::with_capacity(group.len());
            let rule = AreaRule::bake(group);
            // Column numbers are assigned once for the full vehicle. A cut
            // may leave gaps, but no column can lack a part before launch.
            let mut previous = vec![None; group.iter().map(|p| p.column + 1).max().unwrap_or(0)];
            let mut seams = Vec::with_capacity(group.len().saturating_sub(1));
            let mut fins = None;
            let mut panels = Vec::new();
            let mut gimbals = Vec::new();
            let mut panel_bound = 0.;
            let mut has_gear = false;
            for (i, instance) in group.iter().enumerate() {
                let part = instance.part;
                let spec = instance.hardware();
                // A zero limiter can be raised later. Retain its bearing so
                // reducing a moving nozzle to zero still uses the slew rate.
                if spec.gimbal_degrees > 0. {
                    gimbals.push((i, instance.gimbal_degrees().to_radians().sin()));
                }
                // The propeller disk transmits shaft power. Only the
                // cowling obstructs the airflow and seals its stack face.
                let prop = spec.prop_installation().filter(|_| instance.exposed);
                let diameter = prop.map_or_else(|| instance.width(), |p| p.mount);
                let radius = f64::from(diameter) * 0.5;
                let height = f64::from(instance.height());
                let pose = instance.transform();
                let p = vector(pose.center());
                let axis = vector(pose.direction([0., 1., 0.])).normalized();
                let right = vector(pose.direction([1., 0., 0.])).normalized();
                let panel = instance.wing.map(|wing| {
                    // sqrt(Cl² + Cd²) < 2.5 for this bounded game polar.
                    // At Earth sea level rho/2 < 1; other bodies rescale this bound.
                    panel_bound += panels::MAX_COEFFICIENT * wing.area();
                    Panel::new(i, wing, axis, vector(pose.direction([1., 0., 0.])))
                });
                let taper = 0.5 * (spec.bottom_width - spec.top_width);
                let (mass_center, tensor) = site_tensor(
                    p,
                    axis,
                    mass_radii(radius, taper, part, || Some((spec, PartCrush::default()))),
                    height,
                    part,
                    (spec.nose_curve, end_offset(instance.skew(), axis, right)),
                    panel.as_ref(),
                );
                if let Some(panel) = panel {
                    panels.push(panel);
                }

                let fore = radius - f64::from(taper.max(0.));
                let aft = radius + f64::from(taper.min(0.));
                let face = Face::new(i, aft, spec.face_cd);
                if let Some(above) = previous[instance.column].replace(face) {
                    seams.push(Seam(above, Face::new(i, fore, spec.face_cd)));
                }
                let profile = ProfileDrag::new(instance, &spec, rule.as_ref());
                let wheel = part.retractable_wheel();
                let (front, back) = if wheel {
                    // A recessed wheel has no permanent exposed end discs.
                    (0., 0.)
                } else if profile.fore > 0. {
                    (fore, aft)
                } else {
                    (radius, radius)
                };
                let gear = part.deployable_gear();
                has_gear |= gear;
                sites.push(Site {
                    covered: false,
                    center: p,
                    mass_center,
                    taper,
                    part,
                    nose_curve: spec.nose_curve,
                    skew: instance.skew(),
                    axis,
                    right,
                    dry: instance.dry(),
                    half: 0.5 * height,
                    tensor,
                    profile,
                    fore: PI * front * front * spec.face_cd + f64::from(profile.fore),
                    aft: BASE_DRAG * (PI * back * back) + f64::from(profile.aft),
                    side: spec.side_cd
                        * if instance.part.bay() && instance.deployed {
                            height * diameter as f64 * 2.
                        } else if wheel {
                            0.
                        } else if matches!(spec.profile, crate::craft::Profile::Nose { .. })
                            || prop.is_some()
                        {
                            spec.contour(&mut [[0.; 2]; 9])
                                .windows(2)
                                .map(|s| {
                                    f64::from(s[1][0] - s[0][0]) * f64::from(s[1][1] + s[0][1])
                                })
                                .sum::<f64>()
                        } else {
                            height * (fore + aft)
                        },
                    transfer: 0.021 / radius.sqrt(),
                    radius: diameter * 0.5,
                    gear_area: if wheel {
                        WheelLink::area(&spec, 0.)
                    } else if gear {
                        crate::flight::gear::Linkage::for_part(part).drag_area()
                    } else {
                        0.
                    },
                    canopy: 0.,
                    thrust_share: 0.,
                });
                if spec.fins && instance.column == 0 && instance.exposed {
                    let right = vector(pose.direction([1., 0., 0.]));
                    fins = Some(Fins::at(i, p, axis, right, height));
                }
            }
            // Bound force per squared maximum local speed, before any
            // shielding. Half sea-level density times peak wave drag is
            // below one. The four fins cover 3.2 m² at |Cn| + Cd < 1.4.
            let pressure_bound = sites
                .iter()
                .map(|s| {
                    let mut axial = s.fore.max(s.aft);
                    if s.profile.fore > 0. {
                        // A crushed taper can present a steeper wall. Reserve
                        // a full disc plus skin, even with its sockets sealed.
                        axial = axial.max(
                            PI * f64::from(s.radius).powi(2) * s.part.spec().face_cd.max(0.82)
                                + f64::from(s.profile.fore.max(s.profile.aft)),
                        );
                    }
                    axial + 0.36 * f64::from(s.profile.rise) + s.side + s.gear_area
                })
                .sum::<f64>()
                + if fins.is_some() { 4.5 } else { 0. }
                + panel_bound;
            let mut shoulders = Vec::new();
            for pair in &seams {
                pair.update(&mut sites, &mut shoulders);
            }
            Self::cover_bays(&mut sites, group);
            let shell = Shell::bake(group, &mut sites);
            frame.stacks.push(Stack {
                pressure_bound: pressure_bound + shell.as_ref().map_or(0., |s| s.bound()),
                shell,
                sides: Side::bake(&sites, group),
                cone: None,
                shifted: Slots::new(),
                unbounded: Slots::new(),
                sites,
                seams: seams.into(),
                shoulders,
                thrust_moment: Vec3::ZERO,
                thrust_axis: Vec3::ZERO,
                reaction_mask: Slots::new(),
                gimbals,
                fins,
                panels,
                has_gear,
            });
        }
        frame
    }

    fn cover_bays(sites: &mut [Site], group: &[Instance]) {
        for &bay in group.iter().filter(|v| v.part.bay() && !v.deployed) {
            for (site, &v) in sites.iter_mut().zip(group) {
                if bay.shelters(v) {
                    site.covered = true;
                }
            }
        }
    }

    /// A tank retains its contents unless breached. Use the folded length
    /// for mass distribution and projected area. Baked wake search bounds
    /// use the longer, intact envelope and remain conservative.
    pub(crate) fn reshape(
        &mut self,
        row: usize,
        i: usize,
        spec: crate::craft::Hardware,
        fold: crate::flight::PartCrush,
    ) {
        let stack = &mut self.stacks[row];
        if let Some(fins) = &mut stack.fins
            && fins.site == i
        {
            fins.lost = fold.fins;
        }
        let site = &mut stack.sites[i];
        let mut length = f64::from(spec.height) - f64::from(fold.axial);
        if fold.section != crate::flight::ShellSection::Whole {
            site.dry = fold.section.dry_share(spec) * spec.dry;
            length -= fold.removed_length(spec);
        }
        site.half = 0.5 * length;
        let mut a = 0.5 * spec.top_width - fold.radial();
        let mut b = 0.5 * spec.bottom_width - fold.radial();
        let split = a + (b - a) * spec.split_station(fold.radial()) as f32;
        match fold.section {
            crate::flight::ShellSection::Fore => b = split,
            crate::flight::ShellSection::Aft => a = split,
            _ => {}
        }
        site.taper = b - a;
        site.radius = a.max(b);
        let r = f64::from(site.radius);
        if spec.skin_cd > 0. || spec.liquid_only {
            site.profile.resize(&spec, a, b, length as f32);
            site.fore = PI * f64::from(a).powi(2) * spec.face_cd + f64::from(site.profile.fore);
            site.aft = BASE_DRAG * PI * f64::from(b).powi(2) + f64::from(site.profile.aft);
            site.transfer = 0.021 / r.sqrt();
        } else if fold.inset != [0.; 2] || spec.tapered() {
            site.fore = PI * r * r * spec.face_cd;
            site.aft = BASE_DRAG * PI * r * r;
            site.transfer = 0.021 / r.sqrt();
        }
        // A rigid nose retains its integrated silhouette through a mount failure.
        if !site.part.retractable_wheel()
            && !matches!(spec.profile, crate::craft::Profile::Nose { .. })
        {
            site.side = spec.side_cd * length * (f64::from(a) + f64::from(b));
        }
    }

    #[cfg(test)]
    fn reposition(&mut self, row: usize, i: usize, center: Vec3, axis: Vec3, right: Vec3) {
        self.reposition_fitted(row, i, center, axis, right, || None)
    }

    /// Update the full moving pose before refreshing either side of a
    /// seam. Leave commands and baked adjacency intact.
    pub(crate) fn reposition_fitted(
        &mut self,
        row: usize,
        i: usize,
        center: Vec3,
        axis: Vec3,
        right: Vec3,
        fitted: impl FnOnce() -> Option<(Hardware, PartCrush)>,
    ) {
        let stack = &mut self.stacks[row];
        let site = &mut stack.sites[i];
        let height = 2. * site.half;
        let axis = axis.normalized();
        let panel = stack
            .panels
            .binary_search_by_key(&i, |p| p.site)
            .ok()
            .map(|index| {
                let panel = &mut stack.panels[index];
                panel.reorient(axis, right);
                &*panel
            });
        (site.mass_center, site.tensor) = site_tensor(
            center,
            axis,
            mass_radii(f64::from(site.radius), site.taper, site.part, fitted),
            height,
            site.part,
            (
                site.nose_curve,
                end_offset(site.skew, axis, right.normalized()),
            ),
            panel,
        );
        if let Some(shell) = &stack.shell
            && shell.slot == i
        {
            (site.mass_center, site.tensor) = shell.mass_frame(center, axis);
        }
        site.center = center;
        site.axis = axis;
        site.right = right.normalized();
        if let Some(side) = stack.sides.get(i) {
            let (near, aligned) = side.bounds(site);
            if aligned {
                stack.shifted.remove(i);
            } else {
                stack.shifted.insert(i);
            }
            if near {
                stack.unbounded.remove(i);
            } else {
                stack.unbounded.insert(i);
            }
        }
        if let Some(fins) = &mut stack.fins
            && fins.site == i
        {
            *fins = Fins {
                throw: fins.throw,
                locked: fins.locked,
                lost: fins.lost,
                angles: fins.angles,
                targets: fins.targets,
                ..Fins::at(i, center, axis, right, height)
            };
        }
    }

    /// Reseal the changing panels without resetting live thrust, damaged
    /// hardware, chute drag, or steering deflections on unrelated parts.
    pub(crate) fn refit_mechanisms(&mut self, row: usize, parts: &[Instance]) {
        let new = Self::fragment(parts).stacks.pop().unwrap();
        let stack = &mut self.stacks[row];
        for (old, fresh) in stack.sites.iter_mut().zip(new.sites) {
            if old.part.deployable() {
                *old = Site {
                    dry: old.dry,
                    ..fresh
                };
            } else {
                old.covered = fresh.covered;
            }
        }
        stack.sides = new.sides;
        stack.seams = new.seams;
        stack.pressure_bound = new.pressure_bound;
        stack.cone = None;
        self.refresh_exposure(row);
    }

    pub(crate) fn refresh_changed_exposure(&mut self, row: usize, changed: std::ops::Range<usize>) {
        let stack = &mut self.stacks[row];
        // A changed face affects its neighbour too. Previously exposed
        // shoulders have their own ordered load sites. Rebuild those in
        // full so closing one seam cannot hide or reorder another.
        if !stack.shoulders.is_empty() || changed.len() * 2 >= stack.sites.len() {
            self.refresh_exposure(row);
            return;
        }
        for seam in stack.seams.iter() {
            if seam.touches(&changed) {
                seam.update(&mut stack.sites, &mut stack.shoulders);
            }
        }
    }

    pub(crate) fn refresh_exposure(&mut self, row: usize) {
        let stack = &mut self.stacks[row];
        stack.shoulders.clear();
        for seam in stack.seams.iter() {
            seam.update(&mut stack.sites, &mut stack.shoulders);
        }
    }

    pub(crate) fn sheltered(&self, row: usize, slot: usize) -> bool {
        self.stacks[row].sites[slot].covered
    }

    pub fn properties(&self, stages: &[Stage]) -> Properties {
        let stack = stages.len() - 1;
        self.moments(stack, stages[stack].loads.iter().copied())
    }

    /// Reference point of the site couple, also used by the live instruments.
    pub(crate) fn load_center(&self, row: usize, slot: usize) -> Vec3 {
        let site = &self.stacks[row].sites[slot];
        if site.shift_load() {
            site.mass_center
        } else {
            site.center
        }
    }

    /// Body axes at the cut, before the two assemblies relax. The stored
    /// tensor includes the parallel-axis term about the design origin.
    pub(crate) fn member_mass_frame(&self, row: usize, slot: usize) -> (Vec3, Tensor) {
        let site = &self.stacks[row].sites[slot];
        let mut own = site.tensor;
        own.accumulate(Tensor::shift(site.mass_center), -1.);
        (site.mass_center, own)
    }

    pub fn moments(&self, stack: usize, fuel: impl Iterator<Item = f64>) -> Properties {
        self.moments_at(
            stack,
            fuel,
            |_| true,
            |_, site| (site.mass_center, site.tensor),
        )
    }

    /// Resolve a moving branch or its complement about its own mass centre.
    /// Use the current folded geometry and live tank and magazine loads.
    pub fn branch_properties(
        &self,
        stages: &[Stage],
        include: impl Fn(usize) -> bool,
    ) -> Properties {
        let row = stages.len() - 1;
        self.moments_at(
            row,
            stages[row].loads.iter().copied(),
            include,
            |_, site| (site.mass_center, site.tensor),
        )
    }

    // Evaluate a proposed collapse before committing a single site.
    pub(crate) fn folded_inertia(
        &self,
        props: Properties,
        fuel: impl Iterator<Item = f64>,
        pose: impl Fn(usize) -> (Vec3, Vec3, Hardware, PartCrush, f64),
    ) -> Inertia {
        let mut panels = self.stacks[props.stack].panels.iter().peekable();
        self.moments_at(
            props.stack,
            fuel,
            |_| true,
            |i, site| {
                let (center, axis, spec, fold, height) = pose(i);
                let radius = f64::from(0.5 * spec.width - fold.radial());
                if let Some(shell) = &self.stacks[props.stack].shell
                    && shell.slot == i
                {
                    return shell.mass_frame(center, axis.normalized());
                }
                let panel = panels.next_if(|p| p.site == i);
                site_tensor(
                    center,
                    axis.normalized(),
                    mass_radii(radius, site.taper, site.part, || Some((spec, fold))),
                    height,
                    site.part,
                    (
                        site.nose_curve,
                        end_offset(site.skew, axis.normalized(), site.right),
                    ),
                    panel,
                )
            },
        )
        .inertia
    }

    #[inline]
    fn moments_at(
        &self,
        stack: usize,
        fuel: impl Iterator<Item = f64>,
        include: impl Fn(usize) -> bool,
        mut pose: impl FnMut(usize, &Site) -> (Vec3, Tensor),
    ) -> Properties {
        let mut mass = 0.;
        let mut first = Vec3::ZERO;
        let mut tensor = Tensor::default();
        for (i, (site, load)) in self.stacks[stack].sites.iter().zip(fuel).enumerate() {
            if !include(i) {
                continue;
            }
            let kg = site.dry + load;
            let (center, at) = pose(i, site);
            mass += kg;
            first = first + center * kg;
            tensor.accumulate(at, kg);
        }
        let center = first * mass.recip();
        tensor.accumulate(Tensor::shift(center), -mass);
        let inertia = Inertia::new(tensor);
        Properties {
            mass,
            inertia,
            center,
            stack,
        }
    }

    /// Engine damage is already reflected in the routed outputs.
    pub fn apply_damage(&mut self, row: usize, stage: &mut Stage, damage: &[u8]) {
        self.damage_gear(row, damage);
        self.set_outputs(row, &stage.outputs);
    }

    pub fn damage_gear(&mut self, row: usize, damage: &[u8]) -> bool {
        let stack = &mut self.stacks[row];
        debug_assert_eq!(stack.sites.len(), damage.len());
        stack.has_gear = false;
        for (site, &loss) in stack.sites.iter_mut().zip(damage) {
            if loss >= 100 {
                site.gear_area = 0.;
            }
            stack.has_gear |= site.gear_area > 0.;
        }
        stack.has_gear
    }

    /// Actual nozzle forces, in the same physical order as the stage's loads.
    /// Keep moments per newton so a partial integration step can scale the
    /// bulk and member forces together without changing their distribution.
    pub fn set_outputs(&mut self, row: usize, outputs: &[f64]) {
        self.set_mixed_outputs(row, outputs, &Slots::new());
    }
    pub fn nozzle(&self, row: usize, slot: usize) -> (Vec3, Vec3) {
        let port = &self.stacks[row].sites[slot];
        (port.center, port.axis)
    }
    pub fn set_mixed_outputs(&mut self, row: usize, outputs: &[f64], reaction_mask: &Slots) {
        let stack = &mut self.stacks[row];
        let thrust: f64 = outputs[..stack.sites.len()].iter().sum();
        let scale = if thrust > 0. { thrust.recip() } else { 0. };
        let mut axis = Vec3::ZERO;
        let mut moment = Vec3::ZERO;
        for (site, &output) in stack.sites.iter_mut().zip(outputs) {
            site.thrust_share = output * scale;
            if output > 0. {
                axis = axis + site.axis * output;
                moment = moment + site.center.cross(site.axis) * output;
            }
        }
        stack.thrust_axis = axis * scale;
        stack.thrust_moment = moment * scale;
        stack.reaction_mask.clone_from(reaction_mask);
    }

    /// Neutral thrust direction after mount motion, before steering.
    pub fn thrust_axis(&self, row: usize) -> Vec3 {
        self.stacks[row].thrust_axis
    }

    /// Transport the combined engine moment from the model origin to the
    /// current center of mass.
    pub fn thrust_torque(&self, props: Properties, force: f64) -> Vec3 {
        let stack = &self.stacks[props.stack];
        (stack.thrust_moment - props.center.cross(stack.thrust_axis)) * force
    }

    pub fn has_gear(&self, stages: &[Stage]) -> bool {
        self.stacks[stages.len() - 1].has_gear
    }

    /// A failed servo springs to neutral. The passive stabilizer still
    /// carries pressure and heat, including on a disabled vehicle.
    pub fn lock_fins(&mut self, row: usize, disabled: impl Fn(usize) -> bool) {
        let stack = &mut self.stacks[row];
        for p in &mut stack.panels {
            if p.movable {
                p.locked = disabled(p.site);
                if p.locked {
                    p.target = None;
                }
            }
        }
        if let Some(f) = &mut stack.fins {
            f.locked = disabled(f.site);
            if f.locked {
                f.targets = None;
            }
        }
    }

    /// Re-sample the wind before a light panel can spin through its
    /// own damping impulse. This is an integration step, no rate clamp.
    pub fn panel_step(
        &self,
        p: Properties,
        flow: Flow,
        spin: Vec3,
        loads: Loads,
        limit: f64,
    ) -> f64 {
        if !self.has_panels(p.stack) {
            return limit;
        }
        let Loads { force, torque } = loads;
        let loss = -force.dot(flow.velocity) - torque.dot(flow.omega);
        if loss <= 0. {
            return limit;
        }

        // With the current mass and orientation held fixed, kinetic
        // energy changes by -loss*h + response*h²/2. Stop at the
        // minimum. Include the magnitude of the gyroscopic correction
        // to angular acceleration as the body turns under a world torque.
        let inv = p.inertia.inverse;
        let alpha = inv.apply(torque);
        let gyro = alpha.dot(spin.cross(p.inertia.body.apply(spin)));
        let response = gyro.abs() + force.dot(force) / p.mass + torque.dot(alpha);
        let mut h = limit.min(loss / response);

        // Limit extrapolation to about 20 degrees. A small turn can also
        // project a large transverse torque onto the weak axis of a very
        // slender panel. That extra impulse scales with h², so limit its
        // energy (order h⁴) against the work lost to drag (order h).
        const TURN: f64 = 0.35;
        let w2 = flow.omega.dot(flow.omega);
        let a2 = alpha.dot(alpha);
        if w2 * h * h > TURN * TURN {
            h = TURN / w2.sqrt();
        }
        if a2 * h.powi(4) > TURN * TURN {
            h = (TURN / a2.sqrt()).sqrt();
        }
        let change = spin.cross(torque);
        let drive = change.dot(inv.apply(change));
        if drive * h.powi(3) > loss {
            h = (loss / drive).cbrt();
        }
        h
    }

    /// An uncommanded fin may still be returning to neutral.
    pub(crate) fn parked_surfaces(&self, row: usize) -> bool {
        let stack = &self.stacks[row];
        stack.panels.is_empty() && stack.fins.as_ref().is_none_or(|f| f.angles == [0.; 4])
    }

    pub fn has_panels(&self, row: usize) -> bool {
        !self.stacks[row].panels.is_empty()
    }

    pub fn panel_authority(&self, props: Properties, flow: Flow) -> Vec3 {
        let stack = &self.stacks[props.stack];
        let mut torque = Vec3::ZERO;
        for p in &stack.panels {
            if p.movable && !p.locked && !stack.sites[p.site].covered {
                torque = torque + p.authority(stack.sites[p.site].center - props.center, flow);
            }
        }
        torque
    }

    pub fn panels_stalled(&self, row: usize, stalled: u8) -> bool {
        stalled & panels::PANEL_STALL != 0 && self.has_panels(row)
    }

    /// Changing a limit alters the next demand, never the accepted pose.
    pub(crate) fn set_steering_limits(
        &mut self,
        row: usize,
        limits: impl Fn(usize) -> SteeringLimits,
    ) {
        let stack = &mut self.stacks[row];
        for (slot, sine) in &mut stack.gimbals {
            if let Some(percent) = limits(*slot).gimbal {
                let spec = stack.sites[*slot].part.spec();
                *sine = spec.limited_gimbal_degrees(percent).to_radians().sin();
            }
        }
        let throw = |slot| MAX_THROW * (f64::from(limits(slot).authority.unwrap_or(100)) / 100.);
        for panel in &mut stack.panels {
            if panel.movable {
                panel.throw = throw(panel.site);
            }
        }
        if let Some(fins) = &mut stack.fins {
            fins.throw = throw(fins.site);
        }
    }

    // A cut can rearrange physical slots. Carry over only the surviving
    // hinges and nozzles using the same persistent IDs as contact damage.
    pub fn steering(
        &self,
        row: usize,
        id: impl Fn(usize) -> usize,
        count: usize,
        axes: impl Iterator<Item = (usize, Vec3)>,
    ) -> crate::scratch::Scratch<Steering> {
        let stack = &self.stacks[row];
        let mut saved = crate::scratch::Scratch::new(count, Steering::default());
        for p in &stack.panels {
            if p.movable {
                saved[id(p.site)].angles[0] = p.deflection;
            }
        }
        if let Some(f) = stack.fins {
            saved[id(f.site)].angles = f.angles;
        }
        for (slot, axis) in axes {
            saved[id(slot)].axis = Some(axis);
        }
        saved
    }

    pub fn restore_steering(
        &mut self,
        row: usize,
        id: impl Fn(usize) -> usize,
        saved: &[Steering],
        axes: &mut Vec<(usize, Vec3)>,
    ) {
        let stack = &mut self.stacks[row];
        for p in &mut stack.panels {
            if p.movable {
                p.deflection = saved[id(p.site)].angles[0];
                p.target = None;
            }
        }
        if let Some(f) = &mut stack.fins {
            f.angles = saved[id(f.site)].angles;
            f.targets = None;
        }
        axes.clear();
        for &(slot, _) in &stack.gimbals {
            if let Some(axis) = saved[id(slot)].axis {
                axes.push((slot, axis));
            }
        }
    }

    pub fn advance_surfaces(&mut self, props: Properties, hinges: Hinges) {
        let stack = &mut self.stacks[props.stack];
        for panel in &mut stack.panels {
            if panel.movable {
                panel.advance(stack.sites[panel.site].center - props.center, hinges);
            }
        }
        if let Some(fins) = &mut stack.fins {
            let mut targets = [0.; 4];
            for (i, target) in targets.iter_mut().enumerate() {
                (fins.angles[i], *target) = fins.motion(i, hinges);
            }
            fins.targets = (!fins.locked).then_some(targets);
        }
    }

    pub(crate) fn panel_target(&self, row: usize, slot: usize) -> Option<f64> {
        self.stacks[row]
            .panels
            .iter()
            .find(|p| p.site == slot)?
            .target
    }

    pub(crate) fn fin_travel(&self, row: usize) -> Option<f64> {
        let f = self.stacks[row].fins.as_ref()?;
        f.targets?
            .iter()
            .enumerate()
            .filter(|&(i, _)| f.lost[i] != u8::MAX)
            .map(|(i, target)| (target - f.angles[i]).abs())
            .reduce(f64::max)
    }

    pub fn control_surfaces(
        &self,
        row: usize,
        center: Vec3,
        command: Hinges,
    ) -> impl Iterator<Item = ControlSurface> + '_ {
        let stack = &self.stacks[row];
        stack
            .panels
            .iter()
            .filter(|p| p.movable)
            .map(move |p| p.control(stack.sites[p.site].center, center, command))
    }

    pub fn fin_condition(&self, row: usize) -> Option<FinCondition> {
        self.stacks[row].fins.as_ref().map(|f| FinCondition {
            folded: f.lost,
            locked: f.locked,
        })
    }
    pub fn set_canopy(&mut self, row: usize, slot: usize, area: f64) {
        let stack = &mut self.stacks[row];
        let site = &mut stack.sites[slot];
        stack.pressure_bound += area - site.canopy;
        site.canopy = area;
    }
    pub fn entry_radius(&self, props: Properties) -> f64 {
        self.stacks[props.stack]
            .sites
            .iter()
            .map(|s| f64::from(s.radius))
            .fold(0.01, f64::max)
    }

    pub fn pressure_bound(&self, props: Properties) -> f64 {
        let bound = self.stacks[props.stack].pressure_bound;
        self.canopy_trim.map_or(bound, |trim| {
            bound * trim.drag.hypot(trim.lift_axis.len()).max(1.)
        })
    }

    pub fn can_interpolate_drag(&self, props: Properties) -> bool {
        let stack = &self.stacks[props.stack];
        stack.sites.len() >= crate::craft::structure::LARGE_FRAME
            && !stack.sides.is_empty()
            && stack.panels.is_empty()
            && stack.fins.is_none()
            && !stack.has_gear
    }

    pub fn fin_angles(&self, row: usize, command: Hinges) -> [f32; 4] {
        self.stacks[row].fins.as_ref().map_or([0.; 4], |f| {
            std::array::from_fn(|i| f.deflection(i, command) as f32)
        })
    }

    /// Use each actual force at the engine mount for both the vehicle
    /// and its structural members. No intrinsic engine couple is added.
    pub fn drive(
        &self,
        props: Properties,
        parts: &mut [Loads],
        force: f64,
        axes: &[(usize, Vec3)],
    ) -> Loads {
        let mut loads = Loads::default();
        if force > 0. {
            let stack = &self.stacks[props.stack];
            let mut moving = axes.iter().peekable();
            for (i, (part, site)) in parts.iter_mut().zip(&stack.sites).enumerate() {
                // A coasting engine may still be returning to neutral.
                let steered = moving.next_if(|(slot, _)| *slot == i);
                if site.thrust_share > 0. {
                    let axis = steered.map_or(site.axis, |&(_, axis)| {
                        // The symmetrical ring has no net lever arm about the mount.
                        // Keep the stationary motor's forward thrust at full strength.
                        let movable = site.part.spec().nozzles().movable_fraction();
                        axis * movable + site.axis * (1. - movable)
                    });
                    let thrust = axis * (force * site.thrust_share);
                    part.force = part.force + thrust;
                    loads.apply(site.center - props.center, thrust);
                }
            }
        }
        loads
    }

    /// Air-relative velocity at each part includes the spin of the vehicle.
    /// Resolve axial pressure and transverse flow independently. Each
    /// component must remove energy in the local moving-air frame.
    /// No node or geometry lookups are needed in the integration loop.
    ///
    /// Inlining through the shoulder and fin loops lets force-only
    /// trajectory samples discard moments, heat and member writes.
    #[inline(always)]
    pub fn loads<'a>(
        &self,
        props: Properties,
        gear: impl Into<GearView<'a>>,
        flow: Flow,
        mut parts: Option<Readings<'_>>,
    ) -> Loads {
        if flow.density <= 0. {
            return Loads::default();
        }
        let stack = &self.stacks[props.stack];
        let mut result = self.body_loads(props, gear.into(), flow, parts.as_mut());
        for panel in &stack.panels {
            if stack.sites[panel.site].covered {
                continue;
            }
            panel.resolve(
                flow,
                stack.sites[panel.site].center - props.center,
                &mut result,
                parts.as_mut(),
            );
        }
        if let Some(tail) = &stack.fins
            && !stack.sites[tail.site].covered
        {
            tail.resolve(
                flow,
                props.center,
                stack.sites[tail.site].center - props.center,
                &mut result,
                parts.as_mut(),
            );
        }
        result
    }

    #[inline(always)]
    fn body_loads(
        &self,
        props: Properties,
        gears: GearView<'_>,
        flow: Flow,
        mut parts: Option<&mut Readings<'_>>,
    ) -> Loads {
        let Flow {
            density,
            inverse_sound,
            velocity,
            omega,
            ..
        } = flow;
        let mut result = Loads::default();
        let stack = &self.stacks[props.stack];
        let half_rho = 0.5 * density;
        let common = gears.summary();
        let extension = common.fraction();
        // A frozen sweep or a nonrotating flight state has one local
        // velocity for all body faces, including wake centroids.
        let uniform = omega == Vec3::ZERO;
        let kinematics = |v: Vec3| {
            let speed_sq = v.dot(v);
            let speed = speed_sq.sqrt();
            (v, speed_sq, speed, wave_drag(speed * inverse_sound))
        };
        let shared = uniform.then(|| kinematics(velocity));
        for (i, site) in stack.sites.iter().enumerate() {
            if site.covered {
                if let Some(out) = &mut parts {
                    out.sites[i] = Loads::default();
                    out.watts[i] = 0.;
                }
                continue;
            }
            let (gear, extension) = if site.gear_area > 0. && gears.mixed() {
                let gear = gears.at(i);
                (gear, gear.fraction())
            } else {
                (common, extension)
            };
            // Keep the load referenced to the same member for structure,
            // but sample the velocity and pressure at the folded site.
            let mut arm = site.center - props.center;
            let mut pressure_shift = Vec3::ZERO;
            let mut area = site.gear_area * extension;
            if site.gear_area > 0. && site.part.retractable_wheel() && gear != Gear::Missing {
                let angle = gear.wheel_angle();
                let spec = site.part.spec();
                area = WheelLink::area(spec, angle);
                if area > 0. && angle != 0. {
                    pressure_shift = WheelLink::new(spec)
                        .pose(
                            PartPose::IDENTITY,
                            site.center,
                            site.right,
                            site.axis,
                            angle,
                        )
                        .point(site.center)
                        - site.center;
                    arm = arm + pressure_shift;
                }
            }
            // A recessed wheel can have no exposed area. Check the
            // current end discs too, since deformation can open a seam.
            if site.side == 0.
                && area == 0.
                && site.gear_area > 0.
                && gear != Gear::Missing
                && site.fore == 0.
                && site.aft == 0.
                && site.profile.rise == 0.
                && site.canopy == 0.
            {
                if let Some(out) = &mut parts {
                    // The zero-area pressure still points against the
                    // local velocity. Keep its signed zeros for replays.
                    let v = if uniform {
                        velocity
                    } else {
                        velocity + omega.cross(arm)
                    };
                    out.sites[i] = Loads {
                        force: v * -0.,
                        torque: Vec3::ZERO,
                    };
                    out.watts[i] = 0.;
                }
                continue;
            }
            let (v, speed_sq, speed, wave) =
                shared.unwrap_or_else(|| kinematics(velocity + omega.cross(arm)));
            if speed_sq == 0. {
                continue;
            }
            // Stock axial hardware at its nominal pose has no transverse
            // axis components. A bent or tilted member takes the full projection.
            let aligned = site.axis == Vec3::Y;
            let along = if aligned { v.y } else { v.dot(site.axis) };
            let axial = if along >= 0. { site.fore } else { site.aft };
            let axial = axial + f64::from(site.profile.rise) * (wave - 1.);
            let cross = if aligned {
                Vec3::new(v.x, 0., v.z)
            } else {
                v - site.axis * along
            };
            let cross_speed = cross.len();
            let signed = axial * along * along.abs();
            let mut pressure = if aligned {
                Vec3::Y * signed
            } else {
                site.axis * signed
            };
            if site.gear_area > 0. && gear != Gear::Missing {
                let drag = if site.part.retractable_wheel() {
                    area * speed
                } else {
                    site.gear_area * speed * extension
                };
                pressure = pressure + v * drag;
            }
            let (force, moment, lateral) = if !stack.sides.is_empty()
                && let Some(shade) = exposure::shadow(stack, i, cross, cross_speed, along)
            {
                let area = 1. - shade.fraction;
                let fore = pressure * (-half_rho * wave);
                if area < 1e-10 {
                    (fore, Vec3::ZERO, Vec3::ZERO)
                } else {
                    // The open rectangle has the opposite first moment
                    // to the shielded portion. Sample spin at its center.
                    let offset = shade.centroid * (-shade.fraction / area);
                    let (side, magnitude, factor) = if uniform {
                        (cross, cross_speed, wave)
                    } else {
                        let local = v + omega.cross(offset);
                        let side = local - site.axis * local.dot(site.axis);
                        (side, side.len(), wave_drag(local.len() * inverse_sound))
                    };
                    let load = side * (-half_rho * site.side * area * magnitude * factor);
                    (fore + load, offset.cross(load), side)
                }
            } else {
                (
                    (pressure + cross * (site.side * cross_speed)) * (-half_rho * wave),
                    Vec3::ZERO,
                    cross,
                )
            };
            // The line pulls against the local airflow. Fabric drag is
            // independent of body shielding and does not heat the pack.
            let total = if site.canopy > 0.
                && let Some(trim) = self.canopy_trim
            {
                force + trim.force(v, half_rho * speed * site.canopy)
            } else {
                force + v * (-half_rho * speed * site.canopy)
            };
            result.apply(arm, total);
            result.torque = result.torque + moment;
            if let Some(out) = &mut parts {
                out.sites[i] = Loads {
                    force: total,
                    torque: if site.shift_load() {
                        moment + (site.center - site.mass_center).cross(total)
                    } else if pressure_shift != Vec3::ZERO {
                        moment + pressure_shift.cross(total)
                    } else {
                        moment
                    },
                };
                out.watts[i] = 0.;
                let loss = -force.dot(v) - moment.dot(omega);
                out.absorb(i, speed_sq, loss, site.transfer, || {
                    // Use the actual unshielded pressure work, including
                    // the local side velocity at a displaced wake centroid.
                    let axial_work = (half_rho * wave * pressure.dot(site.axis) * along)
                        .max(0.)
                        .min(loss);
                    let x = lateral.dot(site.right);
                    let z = lateral.dot(site.right.cross(site.axis));
                    let transverse = x * x + z * z;
                    let side = if transverse > 0. {
                        (loss - axial_work) / transverse
                    } else {
                        0.
                    };
                    site.heat_weights(
                        Vec3::new(
                            x * x.abs() * side,
                            axial_work.copysign(along),
                            z * z.abs() * side,
                        ),
                        axial,
                        wave,
                    )
                });
            }
        }
        if let Some(shell) = &stack.shell {
            shell.apply(
                &stack.sites[shell.slot],
                props.center,
                flow,
                &mut result,
                parts.as_deref_mut(),
            );
        }
        for site in &stack.shoulders {
            if stack.sites[site.slot].covered {
                continue;
            }
            site.apply(
                &stack.sites[site.slot],
                props.center,
                flow,
                &mut result,
                parts.as_deref_mut(),
            );
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::{Craft, Part};

    #[test]
    fn t04_tapered_shell_local_drag_reproduces_the_vehicle_moment() {
        use crate::flight::ShellSection::{Aft, Fore, Whole};
        for code in ["KSP15 0 Ba[1.25:0.2:1.7:M]", "KSP15 0 Ia[0.2:1.25:1.7:M]"] {
            let report = Craft::decode(code).unwrap().check();
            let spec = report.instances()[0].hardware();
            for section in [Whole, Fore, Aft] {
                let fold = PartCrush {
                    section,
                    ..PartCrush::default()
                };
                let mut frame = Airframe::new(&report);
                frame.reshape(0, 0, spec, fold);
                frame.reposition_fitted(
                    0,
                    0,
                    Vec3::Y * fold.axial_offset(spec),
                    Vec3::Y,
                    Vec3::X,
                    || Some((spec, fold)),
                );
                frame.refresh_exposure(0);
                let props = frame.moments(0, [0.].into_iter());
                let mut site = [Loads::default()];
                let total = frame.loads(
                    props,
                    Gear::Missing,
                    Flow {
                        velocity: Vec3::new(200., 45., -10.),
                        omega: Vec3::ZERO,
                        density: 1.,
                        inverse_sound: 1. / 340.,
                        fins: Default::default(),
                    },
                    Some(Readings {
                        entry: None,
                        sites: &mut site,
                        watts: &mut [0.],
                        stalled: &mut 0,
                    }),
                );
                // One asymmetric member. Both moments are about the
                // same centre and include the off-centre pressure load.
                assert!(total.torque.len() > 1.);
                assert!((site[0].force - total.force).len() < 1e-9);
                assert!((site[0].torque - total.torque).len() < 1e-9);
            }
        }
    }

    #[test]
    fn t04_adapter_midplane_retains_the_parent_mass_tensor() {
        use crate::flight::ShellSection::{Aft, Fore, Whole};
        for shape in [
            "0.2:15:0.25",
            "15:0.2:0.25",
            "1.25:0.2:1.7",
            "0.2:1.25:65",
            "1:1:1",
        ] {
            let craft = Craft::decode(&format!("KSP15 0 Ia[{shape}:M]")).unwrap();
            let report = craft.check();
            let spec = report.instances()[0].hardware();
            let mut frame = Airframe::new(&report);
            let base = Vec3::new(1., 2., -3.);
            let axis = Vec3::new(1., 2., 2.).normalized();
            let right = Vec3::X.cross(axis).normalized();
            let [whole, fore, aft] = [Whole, Fore, Aft].map(|section| {
                let fold = PartCrush {
                    section,
                    ..Default::default()
                };
                frame.reshape(0, 0, spec, fold);
                frame.reposition_fitted(
                    0,
                    0,
                    base + axis * fold.axial_offset(spec),
                    axis,
                    right,
                    || Some((spec, fold)),
                );
                frame.stacks[0].sites[0]
            });
            assert!((fore.dry + aft.dry - whole.dry).abs() < 1e-12 * whole.dry);
            let first = |s: Site| s.mass_center * s.dry;
            assert!((first(fore) + first(aft) - first(whole)).len() < 1e-11 * whole.dry);
            for direction in [Vec3::X, Vec3::Y, Vec3::Z] {
                let spin = |s: Site| s.tensor.apply(direction) * s.dry;
                let error = (spin(fore) + spin(aft) - spin(whole)).len();
                assert!(
                    error < 1e-11 * spin(whole).len(),
                    "{shape} {direction:?} {error}"
                );
            }
        }
    }

    #[test]
    fn t07_entry_follows_material_axes_and_local_recovery() {
        use crate::{craft::structure::Structure, thermal::Thermal};
        let craft = Craft::decode("KSP7 0 Ba").unwrap();
        let report = craft.check();
        let mut frame = Airframe::new(&report);
        let mut heat = Thermal::new(&report, &Structure::new(&craft, &report));
        let props = frame.properties(&report.stages().unwrap());
        let sample = |frame: &Airframe, heat: &Thermal, velocity: Vec3| {
            let flow = Flow {
                velocity: velocity * 900.,
                omega: Vec3::ZERO,
                density: 0.1,
                inverse_sound: 1. / 300.,
                fins: Default::default(),
            };
            let mut power = [0.];
            let mut zones = [[0.; 8]];
            let forces = frame.loads(
                props,
                Gear::Missing,
                flow,
                Some(Readings {
                    sites: &mut [Loads::default()],
                    watts: &mut power,
                    entry: Some(Entry::new(heat, props, flow.density, 280.).resolve(&mut zones)),
                    stalled: &mut 0,
                }),
            );
            assert!(power[0] <= -0.400_000_001 * forces.force.dot(flow.velocity));
            assert!((zones[0].iter().sum::<f64>() - power[0]).abs() < 1e-7);
            zones[0]
        };
        for (axis, vector) in [Vec3::X, Vec3::Y, Vec3::Z].into_iter().enumerate() {
            for sign in [-1., 1.] {
                let q = sample(&frame, &heat, vector * sign);
                for (i, watts) in q.into_iter().enumerate() {
                    assert_eq!(watts > 0., (i & (1 << axis) != 0) == (sign > 0.), "{q:?}");
                }
            }
        }
        let diagonal = sample(&frame, &heat, Vec3::X + Vec3::Y + Vec3::Z);
        assert_eq!(diagonal[0], 0.);
        assert!(diagonal[1..7].iter().all(|&p| p > 0. && p < diagonal[7]));
        // Roll +X onto +Z. World +Z now warms local +X.
        let center = frame.stacks[0].sites[0].center;
        frame.reposition(0, 0, center, Vec3::Y, Vec3::Z);
        let cold = sample(&frame, &heat, Vec3::Z);
        assert!(cold[1] > 0. && cold[0] == 0.);
        let mut pulse = [0.; 8];
        pulse[1] = 400. * Part::Tank.spec().dry * 850. / 8.;
        heat.deposit(0, 0, 0., pulse);
        let hot = sample(&frame, &heat, Vec3::Z);
        assert_eq!(hot[1], 0.);
        assert_eq!(hot[3..], cold[3..]);
    }

    #[test]
    fn skewed_stack_keeps_faces_sealed_but_moves_the_thrust_line() {
        let mut c = Craft::decode("KSP7 0 AaBa~031DaDa").unwrap();
        let mut cfg = c.config(2).unwrap();
        let mut shape = cfg.tank_shape(Part::Spine).unwrap();
        shape.skew_cm = [70, -30];
        cfg.tank = Some(shape);
        c.set_config(2, cfg).unwrap();
        let report = c.check();
        let a = Airframe::new(&report);
        let p = a.properties(&report.stages().unwrap());
        let spine = &a.stacks[0].sites[2];
        assert_eq!(spine.fore, 0.);
        assert_eq!(spine.aft, 0.);
        assert!(a.stacks[0].shoulders.iter().all(|s| s.slot != 2));
        assert!(a.thrust_torque(p, 1.).len() > 0.01);
    }

    #[test]
    fn offset_and_tilt_change_the_thrust_line_and_expose_misaligned_faces() {
        let mut c = Craft::empty();
        c.insert(Part::Core, 0).unwrap();
        c.insert(Part::Main, 1).unwrap();
        let mut pose = c.pose(1).unwrap();
        pose.offset[0] = 100;
        c.set_pose(1, pose).unwrap();
        let report = c.check();
        let a = Airframe::new(&report);
        let p = a.properties(&report.stages().unwrap());
        assert!((a.thrust_torque(p, 1.).z - 18_000. / 21_000.).abs() < 1e-9);
        assert!(a.stacks[0].shoulders.iter().any(|s| s.slot == 1));
        pose.rotation[2] = 90;
        c.set_pose(1, pose).unwrap();
        let report = c.check();
        assert!((report.groups[0].stage.axis + Vec3::X).len() < 1e-6);
        let a = Airframe::new(&report);
        let p = a.properties(&report.stages().unwrap());
        assert!(a.thrust_torque(p, 1.).z < 0.);
    }

    #[test]
    fn individual_tank_fill_and_motor_output_move_the_thrust_line() {
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        craft.insert(Part::Main, 1).unwrap();
        craft.attach(Part::Booster, 0, 90, 0, 2).unwrap();
        let mut report = craft.check();
        let mut stages = report.stages().unwrap();
        let mut frame = Airframe::new(&report);
        let full = frame.properties(&stages);
        let booster = vector(report.groups[0].instances[2].center());
        // Damage only the second motor of a mirrored pair. At zero throttle
        // the surviving solid booster should be the only one consuming fuel.
        let damage = [0, 0, 0, 100];
        report.routing.apply_damage(0, &damage);
        let pulse = report.routing.pulse(0, 0.);
        assert_eq!(pulse.thrust, Part::Booster.spec().thrust);
        let removed = 1_000.;
        report.routing.consume(&pulse, removed / pulse.flow);
        report.routing.update(0, &mut stages[0]);
        frame.apply_damage(0, &mut stages[0], &damage);
        let p = frame.properties(&stages);
        assert!((p.mass - (full.mass - removed)).abs() < 1e-8);
        let expected = (full.center * full.mass - booster * removed) * p.mass.recip();
        assert!((p.center - expected).len() < 1e-9);
        let radius = f64::from(Part::Booster.spec().width) * 0.5;
        let spin = full.inertia.body.diag.y + full.mass * Tensor::shift(full.center).diag.y
            - removed * (Tensor::shift(booster).diag.y + radius * radius * 0.5)
            - p.mass * Tensor::shift(expected).diag.y;
        assert!((p.inertia.body.diag.y - spin).abs() < 1e-8);

        // Only one booster is delivering thrust. The other copy and the
        // throttled-down central engine receive no steering couple.
        frame.set_outputs(0, &pulse.outputs);
        let thrust = Vec3::Y * pulse.thrust;
        let torque = (booster - p.center).cross(thrust);
        assert!((frame.thrust_torque(p, pulse.thrust) - torque).len() < 1e-8);
        let mut members = [Loads::default(); 4];
        frame.drive(p, &mut members, pulse.thrust, &[]);
        for (i, member) in members.iter().enumerate() {
            assert!((member.force - Vec3::Y * pulse.outputs[i]).len() < 1e-8);
            assert_eq!(member.torque, Vec3::ZERO);
        }
        // A partially throttled main motor adds its own moment about
        // the shifted center of mass, even when pointed straight ahead.
        let throttle = 0.25 * pulse.thrust / Part::Main.spec().thrust;
        let mixed = report.routing.pulse(0, throttle);
        frame.set_outputs(0, &mixed.outputs);
        members.fill(Loads::default());
        let drive = frame.drive(p, &mut members, mixed.thrust, &[]);
        let main = vector(report.groups[0].instances[1].center());
        let combined = torque + (main - p.center).cross(thrust * 0.25);
        assert!((frame.thrust_torque(p, mixed.thrust) - combined).len() < 1e-8);
        assert!((members[1].force.y - 0.25 * pulse.thrust).abs() < 1e-8);
        assert!((members[2].force.y - pulse.thrust).abs() < 1e-8);
        assert!((drive.torque - combined).len() < 1e-8);
        assert!(members.iter().all(|p| p.torque == Vec3::ZERO));
        frame.set_outputs(0, &vec![0.; frame.stacks[0].sites.len()]);
        assert_eq!(frame.thrust_torque(p, 1.), Vec3::ZERO);
    }

    #[test]
    fn radial_mass_thrust_and_drag_follow_fuel_and_release() {
        let mut core = Craft::empty();
        core.insert(Part::Core, 0).unwrap();
        core.insert(Part::Main, 1).unwrap();
        let bare = core.check();
        let frame = Airframe::new(&bare);
        let bare_props = frame.properties(&bare.stages().unwrap());
        let drag = |a: &Airframe, p| {
            -a.loads(
                p,
                Gear::Stowed,
                Flow {
                    inverse_sound: 1. / 340.,
                    density: 2.,
                    velocity: Vec3::Y,
                    omega: Vec3::ZERO,
                    fins: Default::default(),
                },
                None,
            )
            .force
            .y
        };
        let frontal = drag(&frame, bare_props);
        for count in [1, 2] {
            let mut craft = core.clone();
            let rack = craft.attach(Part::Radial, 0, 90, 0, count).unwrap();
            craft.mount(Part::Booster, rack).unwrap();
            let report = craft.check();
            let a = Airframe::new(&report);
            let mut stages = report.stages().unwrap();
            let p = a.properties(&stages);
            let moment = a.thrust_torque(p, 1.);
            let expected = frontal
                + f64::from(count) * PI * (0.82 * 0.29f64.powi(2) + 0.12 * 0.625f64.powi(2));
            assert!((drag(&a, p) - expected).abs() < 1e-6);
            assert!(a.fin_condition(p.stack).is_none() && !a.has_panels(p.stack));
            assert_eq!(a.thrust_torque(p, 0.), Vec3::ZERO);
            // Exhaust only the boosters. Main tank fuel stays aboard.
            let group = report.groups.last().unwrap();
            let stage = stages.last_mut().unwrap();
            for (part, load) in group.instances.iter().zip(&mut stage.loads) {
                if part.part == Part::Booster {
                    *load = 0.;
                }
            }
            let empty = a.properties(&stages);
            if count == 1 {
                assert!(p.center.x > empty.center.x && empty.center.x > 0.);
                assert!(moment.z > 0.);
                assert!(a.thrust_torque(empty, 1.).z > moment.z);
            } else {
                assert!(p.center.x.hypot(p.center.z) < 1e-6);
                assert!(moment.len() < 1e-6);
            }
            stages.pop();
            let released = a.properties(&stages);
            assert_eq!(released.center, bare_props.center);
            assert_eq!(released.inertia, bare_props.inertia);
            assert_eq!(drag(&a, released), frontal);
            assert_eq!(a.thrust_torque(released, 1.), Vec3::ZERO);
        }
    }

    #[test]
    fn covered_faces_and_stage_release() {
        // Compare at unit dynamic pressure. An extra inline tank changes
        // broadside drag but both axial disks are completely shielded.
        let drag = |c: &Craft, direction: Vec3, separate: bool| {
            let report = c.check();
            let a = Airframe::new(&report);
            let mut stages = report.stages().unwrap();
            if separate {
                stages.pop();
            }
            let p = a.properties(&stages);
            -a.loads(
                p,
                Gear::Stowed,
                Flow {
                    inverse_sound: 1. / 340.,
                    density: 2.,
                    velocity: direction,
                    omega: Vec3::ZERO,
                    fins: Default::default(),
                },
                None,
            )
            .force
            .dot(direction)
        };
        let mut c = Craft::direct_boosters();
        let fore = drag(&c, Vec3::Y, false);
        let side = drag(&c, Vec3::X, false);
        assert!((0.90..0.93).contains(&fore));
        c.insert(Part::Tank, 1).unwrap();
        assert_eq!(fore, drag(&c, Vec3::Y, false));
        assert!(drag(&c, Vec3::X, false) > side);
        assert!(drag(&c, Vec3::Y, true) < fore);
        assert!(drag(&c, Vec3::Y * -1., true) > drag(&c, Vec3::Y, true));
        c.insert(Part::Core, 1).unwrap();
        assert!(drag(&c, Vec3::Y, false) > fore);
    }

    #[test]
    fn t07_swift_gear_drag_and_heat_follow_the_selected_pair() {
        let craft = Craft::decode(include_str!("../examples/sonic-jet.craft")).unwrap();
        let mut f = crate::flight::Flight::try_new(&craft).unwrap();
        let wheels: Vec<_> = f
            .display_group()
            .instances
            .iter()
            .enumerate()
            .filter_map(|(i, p)| (p.part == Part::SwiftGear).then_some(i))
            .collect();
        let [nose, left, right] = wheels[..] else {
            panic!("expected tricycle gear")
        };
        f.command_gear(Some(left));
        f.step(2.4);
        assert_eq!(f.part_gear(left), Gear::Deployed);
        assert_eq!(f.part_gear(right), Gear::Deployed);
        assert_eq!(f.part_gear(nose), Gear::Stowed);
        let frame = Airframe::new(&craft.check());
        let props = frame.properties(f.stages());
        let count = frame.stacks[props.stack].sites.len();
        let mut sites = vec![Loads::default(); count];
        let mut watts = vec![0.; count];
        frame.loads(
            props,
            f.gears(),
            Flow {
                velocity: Vec3::Y * 300.,
                omega: Vec3::ZERO,
                density: 1.,
                inverse_sound: 1. / 300.,
                fins: Default::default(),
            },
            Some(Readings {
                entry: None,
                sites: &mut sites,
                watts: &mut watts,
                stalled: &mut 0,
            }),
        );
        assert_eq!(sites[nose].force, Vec3::ZERO);
        assert_eq!(watts[nose], 0.);
        assert!(sites[left].force.y < 0. && watts[left] > 0.);
        assert_eq!(sites[left].force, sites[right].force);
        assert_eq!(watts[left], watts[right]);
    }

    #[test]
    fn t07_swift_gear_only_adds_drag_and_heat_while_exposed() {
        let craft = Craft::decode(include_str!("../examples/sonic-jet.craft")).unwrap();
        let report = craft.check();
        let frame = Airframe::new(&report);
        let props = frame.properties(&report.stages().unwrap());
        let stack = &frame.stacks[props.stack];
        let wheels: Vec<_> = stack
            .sites
            .iter()
            .enumerate()
            .filter(|(_, s)| s.part == Part::SwiftGear)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(wheels.len(), 3);
        for mach in [0.3, 1.05, 2.] {
            let flow = Flow {
                velocity: Vec3::new(0., 0.8, -0.6) * (300. * mach),
                omega: Vec3::ZERO,
                density: 0.5,
                inverse_sound: 1. / 300.,
                fins: Default::default(),
            };
            let sample = |gear: Gear| {
                // Wind reuses buffers from the preceding sample.
                let stale = Loads {
                    force: Vec3::X,
                    torque: Vec3::Z,
                };
                let mut sites = vec![stale; stack.sites.len()];
                let mut watts = vec![f64::NAN; sites.len()];
                let value = frame.loads(
                    props,
                    gear,
                    flow,
                    Some(Readings {
                        sites: &mut sites,
                        watts: &mut watts,
                        entry: None,
                        stalled: &mut 0,
                    }),
                );
                for &i in &wheels {
                    let power = -sites[i].force.dot(flow.velocity);
                    assert_eq!(watts[i], power);
                    if gear == Gear::Deployed || gear.fraction() == 0. {
                        assert_eq!(sites[i].torque, Vec3::ZERO);
                    } else if power > 0. {
                        assert!(sites[i].torque.len() > 0.);
                    }
                    let exposed = 0.995 * gear.wheel_angle().cos() - 0.11 + 0.265 > 0.;
                    assert_eq!(power > 0., exposed);
                    if gear.fraction() == 0. {
                        assert_eq!(sites[i].force, Vec3::ZERO);
                    }
                    if gear == Gear::Stowed {
                        let f = sites[i].force;
                        assert_eq!(
                            [f.x, f.y, f.z].map(f64::to_bits),
                            [-0., -0., 0.].map(f64::to_bits),
                        );
                    }
                }
                -value.force.dot(flow.velocity) / flow.velocity.len()
            };
            let up = sample(Gear::Stowed);
            assert_eq!(sample(Gear::Missing), up);
            assert_eq!(sample(Gear::preview(0.1)), up);
            let half = sample(Gear::preview(1.2));
            let down = sample(Gear::Deployed);
            let area = (down - up) / (0.5 * flow.density * flow.velocity.dot(flow.velocity));
            eprintln!("M{mach:.2} gear drag area {area:.6} m²");
            assert!(area > 0.45 && area < 0.7);
            let hub = 0.995 * 51.5_f64.to_radians().cos() - 0.11;
            let tread = 0.7 * 0.53 * 0.18;
            let expected = (tread + 0.9 * (hub - 0.265) * 0.176) / (tread + 0.9 * 0.62 * 0.176);
            assert!(((half - up) / (down - up) - expected).abs() < 1e-6);
        }
    }

    #[test]
    fn t07_body_pressure_tracks_local_mach_and_opposes_flow() {
        let mut craft = Craft::empty();
        craft.insert(Part::Tank, 0).unwrap();
        craft.insert(Part::Tank, 1).unwrap();
        let report = craft.check();
        let frame = Airframe::new(&report);
        let props = frame.properties(&report.stages().unwrap());
        let mut sites = [Loads::default(); 2];
        let mut watts = [0.; 2];
        let sample = |velocity, omega| Flow {
            velocity,
            omega,
            density: 1.,
            inverse_sound: 1. / 340.,
            fins: Default::default(),
        };
        let mut base = 0.;
        for mach in [0.3, 0.8, 1., 1.05, 1.2, 2., 5., 20.] {
            let speed = 340. * mach;
            let w = frame.loads(
                props,
                Gear::Stowed,
                sample(Vec3::Y * speed, Vec3::ZERO),
                Some(Readings {
                    entry: None,
                    sites: &mut sites,
                    watts: &mut watts,
                    stalled: &mut 0,
                }),
            );
            let area = -2. * w.force.y / (speed * speed);
            if base == 0. {
                base = area;
            }
            eprintln!("axial Mach {mach:.2} CdA {area:.5} m²");
            assert!((area / base - wave_drag(mach)).abs() < 1e-12);
            assert!(w.torque.len() < 1e-8 && watts[1] == 0. && watts[0] > 0.);
        }
        assert!(wave_drag(0.3) < wave_drag(0.8) && wave_drag(0.8) < wave_drag(1.));
        assert!(wave_drag(1.05) > wave_drag(1.));
        assert!(wave_drag(1.05) > wave_drag(1.2) && wave_drag(1.2) > wave_drag(2.));
        assert_eq!(wave_drag(20.), wave_drag(5.));
        // Direction selects the exposed end. A rotating stack can heat
        // both members even when there is no relative velocity at the COM.
        let thermal = crate::thermal::Thermal::new(
            &report,
            &crate::craft::structure::Structure::new(&craft, &report),
        );
        for (velocity, omega, heated) in [
            (Vec3::Y * 2200., Vec3::ZERO, [true, false]),
            (Vec3::Y * (-2200.), Vec3::ZERO, [false, true]),
            (Vec3::ZERO, Vec3::Z * 320., [true, true]),
        ] {
            watts.fill(0.);
            let w = frame.loads(
                props,
                Gear::Stowed,
                sample(velocity, omega),
                Some(Readings {
                    entry: Some(Entry::new(&thermal, props, 1., 288.)),
                    sites: &mut sites,
                    watts: &mut watts,
                    stalled: &mut 0,
                }),
            );
            assert_eq!(watts.map(|p| p > 0.), heated);
            let loss = -w.force.dot(velocity) - w.torque.dot(omega);
            assert!(watts.iter().sum::<f64>() < loss * 0.4);
        }

        let flow = sample(Vec3::new(301., 120., -31.), Vec3::Z * 52.);
        let w = frame.loads(
            props,
            Gear::Stowed,
            sample(flow.velocity, flow.omega),
            Some(Readings {
                entry: None,
                sites: &mut sites,
                watts: &mut watts,
                stalled: &mut 0,
            }),
        );
        let mut force = Vec3::ZERO;
        let mut torque = Vec3::ZERO;
        for (i, site) in frame.stacks[0].sites.iter().enumerate() {
            let arm = site.center - props.center;
            let v = flow.velocity + flow.omega.cross(arm);
            let cross = v - site.axis * v.dot(site.axis);
            let coefficient = -sites[i].force.dot(cross) / (0.5 * site.side * cross.len().powi(3));
            assert!((coefficient - wave_drag(v.len() / 340.)).abs() < 1e-10);
            force = force + sites[i].force;
            torque = torque + sites[i].torque + arm.cross(sites[i].force);
            assert!(watts[i] > 0.);
        }
        assert_eq!((w.force, w.torque), (force, torque));
        let power = force.dot(flow.velocity) + torque.dot(flow.omega);
        assert!((power + watts.iter().sum::<f64>()).abs() < power.abs() * 1e-12);
    }

    #[test]
    fn steering_fins_report_only_travel_left_on_surviving_hinges() {
        use crate::flight::PartCrush;
        let mut c = Craft::empty();
        c.insert(Part::Core, 0).unwrap();
        c.insert(Part::TestFinnedEngine, 1).unwrap();
        let report = c.check();
        let mut frame = Airframe::new(&report);
        let props = frame.properties(&report.stages().unwrap());
        let row = props.stack;
        frame.advance_surfaces(props, Hinges::after((Vec3::X + Vec3::Y) * 0.5, 1. / 60.));
        let fins = frame.stacks[row].fins.unwrap();
        let spec = report.instances()[fins.site].hardware();
        let left = frame.fin_travel(row).unwrap();
        assert!(left > 0.);
        // Two fins still have travel. Losing the last part of those
        // spans leaves two working fins already at their targets.
        let mut fold = PartCrush::default();
        let moving = fins.targets.unwrap().map(|t| t.abs().to_degrees() > 6.);
        assert_eq!(moving.iter().filter(|&&on| on).count(), 2);
        fold.fins = moving.map(|on| if on { 254 } else { 0 });
        frame.reshape(row, fins.site, spec, fold);
        assert_eq!(frame.fin_travel(row), Some(left));
        fold.fins = moving.map(|on| if on { 255 } else { 0 });
        frame.reshape(row, fins.site, spec, fold);
        assert_eq!(frame.fin_travel(row), Some(0.));
        fold.fins = [255; 4];
        frame.reshape(row, fins.site, spec, fold);
        assert!(frame.fin_travel(row).is_none());
    }

    #[test]
    fn steering_fins_follow_dynamic_pressure_and_their_host_stage() {
        let mut c = Craft::default();
        c.rotate(10, false).unwrap();
        let report = c.check();
        let mut stages = report.stages().unwrap();
        let a = Airframe::new(&report);
        let torque = |p, rho, command: Vec3| {
            a.loads(
                p,
                Gear::Stowed,
                Flow {
                    inverse_sound: 1. / 340.,
                    density: rho,
                    velocity: Vec3::Y * 100.,
                    omega: Vec3::ZERO,
                    fins: command.into(),
                },
                None,
            )
            .torque
        };
        let p = a.properties(&stages);
        for command in [Vec3::X, Vec3::Y, Vec3::Z] {
            let moment = torque(p, 1., command).dot(command);
            assert!(moment > 0.);
            assert_eq!(torque(p, 0.5, command).dot(command), 0.5 * moment);
            assert_eq!(torque(p, 0., command), Vec3::ZERO);
        }
        stages.pop();
        let core = a.properties(&stages);
        assert!(torque(core, 1., Vec3::X).x > 0.);
        stages.pop();
        let separated = a.properties(&stages);
        assert!(separated.inertia.body.diag.x < p.inertia.body.diag.x);
        assert_eq!(torque(separated, 1., Vec3::X), Vec3::ZERO);
    }
}

#[cfg(test)]
#[path = "air_performance.rs"]
mod performance;
