//! Free-body section loads for welded assemblies. One leaf sweep solves
//! the statically determinate part. Redundant links close by compatibility.
#[path = "articulation.rs"]
mod articulation;
#[path = "bracket.rs"]
mod bracket;
#[path = "closure.rs"]
mod closure;
pub use bracket::MountState;
pub(crate) use bracket::{Bracket, BracketHistory};
#[path = "factor.rs"]
mod factor;
#[path = "frame.rs"]
mod frame;
#[path = "rigid_strut.rs"]
mod rigid_strut;
#[path = "strain_limit.rs"]
mod strain_limit;
pub use strain_limit::{Actuator, IgnitionLimit, Loss};
#[path = "transient.rs"]
mod transient;
pub(crate) use transient::PressureFactor;
pub(crate) use transient::bridge::{Mobility, Pad, Port};
#[path = "wall.rs"]
mod wall;
use super::{Craft, Instance, Part, Report, Slots};
use crate::scratch::Scratch;
use crate::{
    airframe::Loads,
    flight::{PartCrush, ShellSection, Stage, Vec3},
    inertia::Tensor,
};
use frame::{Compliance, Limits, Section, Set};
pub use frame::{Deflection, PartPose};
use wall::Walls;
pub use wall::{WallBand, WallLoad};
/// E-folding time of a localized contact impulse in the gameplay shell.
pub(crate) const PULSE_TIME: f64 = 0.025;
pub(crate) const RESPONSE_STEP: f64 = 1. / 960.;
/// At this size a fresh branch factor pays off even for a single step.
pub(crate) const LARGE_FRAME: usize = 32;
/// Three implicit intervals per physics tick for nearly axial compression
/// or a swept, unloaded rebound on large frames.
pub(crate) const LARGE_FRAME_STEP: f64 = 1. / 360.;

/// Fraction of an impact delivered over a nonnegative interval, 1 − exp(−x).
/// System expm1 can differ by an ulp across CPUs, even at contact substeps.
/// Use the same arithmetic for pressure, the carried tail and bracket loads.
#[inline]
pub(crate) fn pulse_fraction(dt: f64) -> f64 {
    let mut x = dt / PULSE_TIME;
    if x >= 38. {
        return 1.;
    }
    // Both ordinary material steps already fit. Halve longer intervals,
    // then apply the same loss to the part left after each half.
    let mut halves = 0;
    while x > 0.125 {
        x *= 0.5;
        halves += 1;
    }
    // The first omitted term is at most (1/8)^12 / 12! < 3.1e-20.
    let p = 1. / 3_628_800. - x * (1. / 39_916_800.);
    let p = 1. / 40_320. - x * (1. / 362_880. - x * p);
    let p = 1. / 720. - x * (1. / 5040. - x * p);
    let p = 1. / 24. - x * (1. / 120. - x * p);
    let p = 0.5 - x * (1. / 6. - x * p);
    let mut fraction = x - x * (x * p);
    for _ in 0..halves {
        fraction += (1. - fraction) * fraction;
    }
    fraction
}

/// A free-flight sweep can need the interior of a multi-step pulse.
/// The two bounds accumulate displacement in metres and turn in radians.
pub(crate) struct ResponseInterval<'a> {
    pub dt: f64,
    /// Present for a load from a shared finite-duration contact solve.
    pub coupled: Option<&'a PressureFactor>,
    pub excursion: Option<&'a mut [f64; 2]>,
    pub rebound: bool,
}

#[cfg(test)]
impl From<f64> for ResponseInterval<'_> {
    fn from(dt: f64) -> Self {
        Self {
            dt,
            coupled: None,
            excursion: None,
            rebound: false,
        }
    }
}

/// Remainder of one or more contact impulses at a single material
/// member, about its own center. Keep the energy with the source on
/// a cut. The bulk impulses were already resolved at contact time.
#[derive(Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize)]
pub(crate) struct Impact {
    pub force: Vec3,
    pub torque: Vec3,
    pub joules: f64,
}

/// Instantaneous elastic load across one intact connection in body
/// axes. Force and couple act on slots[0] at the common socket, and
/// their negatives act on slots[1]. Slots refer to the current body.
#[derive(Debug, Clone, Copy)]
pub struct AttachmentLoad {
    pub slots: [usize; 2],
    pub weld: bool,
    /// Design-space anchors in slot order. The common socket of a rigid
    /// strut is its midpoint, where the force and couple are reported.
    pub strut: Option<[Vec3; 2]>,
    /// Design-space position in meters, relative to the stack tip.
    pub socket: Vec3,
    pub normal: Vec3,
    pub force: Vec3,
    pub torque: Vec3,
    pub fitting_ratio: f64,
    pub wall_ratio: f64,
    pub actuator: Actuator,
    pub damage: f64,
}

impl AttachmentLoad {
    pub fn utilization(&self) -> f64 {
        self.fitting_ratio.max(self.wall_ratio)
    }
}

#[derive(Default)]
pub struct IgnitionLoads {
    pub joints: Vec<AttachmentLoad>,
    pub walls: Vec<WallLoad>,
    pub first: Option<IgnitionLimit>,
    cycles: closure::Cycles,
}

/// One socket on an alternate structural path, in design coordinates.
#[derive(Clone, Copy)]
pub struct PathLink {
    pub slots: [usize; 2],
    pub socket: Vec3,
    pub strut: Option<[Vec3; 2]>,
}

impl From<&AttachmentLoad> for PathLink {
    fn from(load: &AttachmentLoad) -> Self {
        Self {
            slots: load.slots,
            socket: load.socket,
            strut: load.strut,
        }
    }
}

impl IgnitionLoads {
    pub fn alternate_path(&self, index: usize) -> Option<impl Iterator<Item = PathLink> + '_> {
        Some(
            self.cycles
                .bypass(index)?
                .map(|i| PathLink::from(&self.joints[i])),
        )
    }
}

impl Craft {
    /// Static first-ignition readout for the builder. Use the actual
    /// after-release row, at wet mass and full command. Free acceleration
    /// includes any thrust offset. No pad support, air or stabilization.
    pub fn ignition_loads(&self) -> IgnitionLoads {
        let report = self.check();
        let Some(group) = report.groups.last() else {
            return IgnitionLoads::default();
        };
        let mut frame = Structure::for_group(self, &report, group);
        let mut loads = vec![Loads::default(); group.instances.len()];
        for (i, v) in group.instances.iter().enumerate() {
            let output = group.stage.engine_output(i, 1.);
            if output > 0. {
                loads[i].force = vector(v.direction([0., 1., 0.])) * output;
            }
        }
        frame.update(
            std::slice::from_ref(&group.stage),
            Vec3::ZERO,
            &mut loads,
            0.,
        );
        let joints: Vec<_> = frame.reactions(0).collect();
        let stack = &frame.stacks[0];
        let first = stack
            .joints
            .iter()
            .zip(&joints)
            .enumerate()
            .filter_map(|(i, (j, load))| j.ignition_limit(i, load))
            .min_by(|a, b| a.seconds.total_cmp(&b.seconds))
            .filter(|limit| {
                limit.seconds <= report.routing.pulse(report.groups.len() - 1, 1.).duration
            });
        IgnitionLoads {
            joints,
            first,
            walls: frame.wall_loads(0).collect(),
            cycles: stack.closure.cycles.clone(),
        }
    }
}

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Stress {
    /// Largest combined section load, relative to first yield.
    pub utilization: f64,
    /// Largest relative displacement of a member center, in metres.
    pub flex: f64,
    /// Recoverable strain energy in the loaded component, in joules.
    pub elastic_energy: f64,
    /// Sum of compression forces between unbonded tank panels, in N.
    pub wall_force: f64,
    /// Kinetic energy relative to bulk motion, in joules.
    pub vibration_energy: f64,
    /// Vibration spent on contacts since the last frame response. This
    /// is included in the contact work, not an additional damage source.
    pub contact_transfer: f64,
    /// Signed work delivered to internal motion by contact pulses.
    pub pulse_work: f64,
    /// Pulse energy dissipated without exciting the frame, including
    /// energy returned by the frame during unloading.
    pub pulse_loss: f64,
    /// Energy removed by viscous strain rates in this interval, in joules.
    pub damping_loss: f64,
    /// Largest permanent socket displacement, including rim travel.
    pub permanent: f64,
    /// Cumulative work irreversibly spent on the retained connections.
    pub plastic_energy: f64,
    /// Newly seized actuators addressed by persistent pad ordinal.
    pub(crate) seized: Slots,
    /// Worst irreversible damage on a retained attachment, 1 at failure.
    pub damage: f64,
    /// Outboard part at the most loaded attachment. Failure takes priority.
    pub part: Option<Part>,
    /// Highest proper acceleration at a capsule center, in g.
    pub(crate) cabin_g: f64,
}

fn vector([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x.into(), y.into(), z.into())
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
struct Member {
    id: usize,
    center: Vec3,
    dry: f64,
    own: Tensor,
    inv_force: f64,
    inv_moment: f64,
    pod: bool,
}

impl Member {
    fn bake(id: usize, v: Instance) -> Self {
        let spec = v.hardware();
        let pose = v.transform();
        let radius = f64::from(v.width()) * 0.5;
        let axis = vector(pose.direction([0., 1., 0.])).normalized();
        let tractor = spec.tractor_frame(axis);
        // The wall station lies between the end fittings. Bake its
        // section independently of any smaller neighbour or radial lug.
        let bore = if let Some((offset, _)) = tractor {
            // The blade envelope carries no bending load through the case.
            let depth = 0.5 * spec.height - offset as f32;
            f64::from(super::catalog::Wall::on_profile(depth, &spec.wall_profile).radius)
        } else if spec.nose_curve.is_some() {
            f64::from(spec.contour(&mut [[0.; 2]; 9])[4][1])
        } else if spec.tapered() {
            0.25 * f64::from(spec.top_width + spec.bottom_width)
        } else {
            radius
        };
        let inv_force = (yield_forces(bore, spec.imported).1 * v.frame_scale()).recip();
        let skewed = (v.skew() != [0.; 2]).then(|| {
            let [dx, dz] = v.skew();
            Tensor::skewed_frustum(
                axis,
                vector(pose.direction([dx, 0., dz])),
                0.5 * f64::from(spec.top_width),
                0.5 * f64::from(spec.bottom_width),
                v.height().into(),
            )
        });
        let taper = v
            .fairing
            .map(|shell| {
                let [offset, r, h] = shell.mass_shape();
                (offset, Tensor::cylinder(axis, r, h))
            })
            .or(tractor)
            .or_else(|| {
                spec.tapered().then(|| {
                    if matches!(spec.profile, crate::craft::Profile::Nose { .. }) {
                        return Tensor::revolved(axis, spec.contour(&mut [[0.; 2]; 9]));
                    }
                    Tensor::frustum(
                        axis,
                        0.5 * f64::from(spec.top_width),
                        0.5 * f64::from(spec.bottom_width),
                        v.height().into(),
                    )
                })
            });
        Self {
            id,
            center: vector(pose.center())
                + skewed.map_or_else(|| axis * taper.map_or(0., |t| t.0), |t| t.0),
            dry: v.dry(),
            inv_force,
            inv_moment: inv_force / bore,
            // The suit also carries a pilot, but grants no vehicle authority.
            pod: spec.crew > 0 || v.part == Part::suit(),
            own: if v.part.natural() {
                Tensor::spheroid(axis, radius, 0.5 * f64::from(v.height()))
            } else if let Some((_, tensor)) = skewed {
                tensor
            } else if let Some((_, tensor)) = taper {
                tensor
            } else if let Some(wing) = v.wing {
                let span = vector(pose.direction([1., 0., 0.]))
                    .cross(axis)
                    .normalized();
                crate::inertia::PanelMass::new(wing).tensor(axis, span)
            } else {
                Tensor::cylinder(axis, radius, v.height().into())
            },
        }
    }
}

#[derive(Debug, Default, Clone, Copy, serde::Serialize, serde::Deserialize)]
struct Moments {
    mass: f64,
    first: Vec3,
    tensor: Tensor,
}

impl Moments {
    fn add(&mut self, member: &Member, mass: f64) {
        let r = member.center;
        self.mass += mass;
        self.first = self.first + r * mass;
        self.tensor.accumulate(member.own, mass);
        self.tensor.accumulate(Tensor::shift(r), mass);
    }
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
struct Joint {
    // Primary seam IDs match pad ordinals. Welds and struts have their own
    // IDs above the member range. Endpoints are compact physical slots.
    id: usize,
    // A new spanning tree can reverse this edge. Material memory stays
    // in the original direction, including through a second reversal.
    reversed: bool,
    // Full-bore stack connections carry load like the adjacent shell.
    continuous: bool,
    stack_separator: bool,
    reseated: bool,
    child: usize,
    parent: usize,
    part: Part,
    // Activation of this exact separator, even if an upstream separator
    // would normally drop the whole branch on an earlier keypress.
    release: Option<usize>,
    socket: Vec3,
    normal: Vec3,
    // Zero for coincident fittings and welds.
    strut_length: f64,
    inv_force: f64,
    inv_moment: f64,
    flexibility: Compliance,
    shell: Compliance,
    limits: Limits,
    wall_scale: f64,
    mount_crush: f64,
}

impl Joint {
    fn installed_slots(&self) -> [usize; 2] {
        if self.reversed {
            [self.child, self.parent]
        } else {
            [self.parent, self.child]
        }
    }

    // Preserve the sign of axial force relative to the installed normal
    // if a fracture causes the spanning tree to traverse this edge backwards.
    fn installed_load(&self, mut load: Loads) -> Loads {
        if self.reversed {
            load.force = load.force * -1.;
            load.torque = load.torque * -1.;
        }
        load
    }

    // A pressed collar can concertina into the shell. Give normal
    // travel twice the room of a shear displacement. Tension still
    // has an independent opening limit at the uncrushed coupling.
    fn fold_travel(&self, mut d: Deflection) -> Deflection {
        if self.continuous {
            d.translation = d.translation - self.normal * (0.5 * self.normal.dot(d.translation));
        } else if self.strut_length > 0. {
            d = self.strut_travel(d);
        }
        d
    }

    fn ruptured(&self, travel: Deflection) -> bool {
        let limit = self.limits.fracture;
        if self.mount_crush == 0. {
            return self.limits.reached(self.fold_travel(travel), limit);
        }
        // A folding sleeve can slide, buckle or bend. Its bolts still
        // pull out at the original extension. The normal always points
        // from the original parent to the installed part.
        let opening = self.normal.dot(travel.translation);
        let opening = if self.reversed { -opening } else { opening };
        opening >= limit
            || self
                .limits
                .reached(self.fold_travel(travel), limit + self.mount_crush)
    }

    fn opened(&self, travel: Deflection, state: &Set) -> bool {
        self.ruptured(if self.reseated {
            travel - self.rest(state)
        } else {
            travel
        })
    }

    fn rest(&self, history: &Set) -> Deflection {
        let rest = history.rest();
        if self.reversed { rest * -1. } else { rest }
    }
    // Evaluate the cut and both adjacent walls together. Force is
    // common to all three stations. The local moment and bore change.
    fn sections_squared(&self, load: Loads, members: &[Member]) -> [f64; 3] {
        if self.strut_length > 0. {
            return self.strut_sections_squared(load);
        }
        let a = &members[self.parent];
        let b = &members[self.child];
        let ma = load.torque + (self.socket - a.center).cross(load.force);
        let mb = load.torque + (self.socket - b.center).cross(load.force);
        let force2 = load.force.dot(load.force);
        if self.continuous {
            // Mean squared bending stress around a thin tube is
            // proportional to 2 M²/r². Count transverse and torsional
            // shear at triple weight, including across a full collar.
            let shear = self.normal.cross(load.force);
            let direct = force2 + 2. * shear.dot(shear);
            let section = |moment: Vec3, inv_force: f64, inv_moment: f64| {
                let twist = self.normal.dot(moment);
                let bending = 2. * moment.dot(moment) + twist * twist;
                direct * inv_force.powi(2) + bending * inv_moment.powi(2)
            };
            [
                section(load.torque, self.inv_force, self.inv_moment),
                section(ma, a.inv_force, a.inv_moment),
                section(mb, b.inv_force, b.inv_moment),
            ]
        } else {
            // A small fitting loads local patches around its footprint.
            // The ring carries five times the axial compression at the
            // same utilization. The installed load is negative in compression.
            let mut rated_load = load;
            if self.stack_separator {
                let axial = self.normal.dot(load.force);
                rated_load.force = load.force - self.normal * (0.8 * axial.min(0.));
            }
            let force2 = rated_load.force.dot(rated_load.force);
            let patch =
                |m: Vec3| (force2 + 2. * (m.dot(m) / self.limits.lever.powi(2))) * self.wall_scale;
            [
                fitting_ratio_squared(self.normal, self.inv_force, self.inv_moment, rated_load),
                patch(ma),
                patch(mb),
            ]
        }
    }

    fn ratios_squared(&self, load: Loads, members: &[Member]) -> [f64; 2] {
        let [seam, a, b] = self.sections_squared(load, members);
        [seam, a.max(b)]
    }
}

fn fitting_ratio_squared(normal: Vec3, inv_force: f64, inv_moment: f64, load: Loads) -> f64 {
    let f = load.force * inv_force;
    let m = load.torque * inv_moment;
    let shear = normal.cross(f);
    let bending = normal.cross(m);
    f.dot(f) + 2. * shear.dot(shear) + 3. * m.dot(m) + bending.dot(bending)
}

/// Axial yield in newtons for a small fitting and the full shell.
/// A 3.75 m imported collar carries a 4 MN motor before inertial relief.
fn yield_forces(radius: f64, imported: bool) -> (f64, f64) {
    // Wide heavy-lift shells gain both wall thickness and internal
    // reinforcement. A small fitting on a wide host still uses its own bore.
    let strength = if imported {
        4.
    } else {
        (radius / 1.25).max(1.).powi(2)
    };
    (600_000. * strength * radius, 1.45e6 * strength * radius)
}

fn mount_strength(child: &Instance, parent: &Instance, axial: bool, radius: f64) -> f64 {
    if !axial {
        // Reinforce only the wheel's own bearing and local mounting patch.
        // Loads still pass through the stock structure of the host vehicle.
        if child.part.spec().runway_wheel {
            return f64::from(child.part.spec().mount_strength);
        }
        // Editable panels share a part handle. The preset supplies the root fitting.
        return child
            .wing
            .map_or(1., |w| f64::from(w.preset.spec().mount_strength));
    }
    // Both faces of a separator carry the reinforced ring. A narrow
    // neighbour misses it, and two mating rings use the weaker rating.
    [child, parent]
        .into_iter()
        .filter(|p| p.part.separator())
        .map(|p| {
            let ring = p.hardware();
            if radius < 0.5 * f64::from(ring.width) {
                1.
            } else {
                f64::from(ring.mount_strength)
            }
        })
        .reduce(f64::min)
        .unwrap_or(1.)
}

/// Bake a leaves-first walk. Side stacks can extend in both directions
/// from the mounted part. Every symmetry copy has its own host-side cut.
fn joints(craft: &Craft, report: &Report) -> Vec<Joint> {
    let parts = report.instances();
    let mut activation = vec![None; parts.len()];
    for (row, group) in report.groups.iter().enumerate() {
        for &index in &group.actions {
            activation[index] = Some(row);
        }
    }
    let extras = craft.welds.len() + craft.struts().len();
    let mut order = Vec::with_capacity(parts.len().saturating_sub(1) + extras);
    let mut attach = |child: usize, parent: usize, end: (Vec3, Vec3, f64), axial: bool| {
        let (normal, socket, radius) = end;
        let part = parts[child].part;
        // The weaker end of a mixed connection sets its rating.
        let imported = part.spec().imported && parts[parent].part.spec().imported;
        let (fitting, wall) = yield_forces(radius, imported);
        // Separators and deploying gear still load their mechanisms.
        // A radial anchor, including one on a side stack, has a smaller
        // bearing area. The links within the side stack are full bore.
        let full = |p: Part| !p.separator() && !p.gear() && !p.robotic();
        let continuous = axial && full(part) && full(parts[parent].part);
        let strength = mount_strength(&parts[child], &parts[parent], axial, radius);
        let inv_force = if continuous {
            // A thick shell cannot reinforce a thinner neighbour across a seam.
            wall * parts[child].frame_scale().min(parts[parent].frame_scale())
        } else {
            fitting * strength
        }
        .recip();
        let mount_crush = f64::from(part.spec().mount_crush);
        let mount_crush = if continuous {
            mount_crush.max(0.06 * radius)
        } else {
            mount_crush
        };
        let normal = normal.normalized();
        let half = |v: Instance| {
            let spec = v.part.spec();
            let mut arm = socket - vector(v.center());
            let mut radius = f64::from(v.width()) * 0.5;
            if v.part.tractor() {
                // Evaluate the half-beam from the elastic node to the actual
                // fitting. A weld can sit outside the axial span of the case.
                let axis = vector(v.direction([0., 1., 0.])).normalized();
                let (offset, _) = spec.tractor_frame(axis).unwrap();
                arm = arm - axis * offset;
                let depth = 0.5 * spec.height - (offset + 0.5 * arm.dot(axis)) as f32;
                let depth = depth.clamp(0., spec.height - f32::EPSILON);
                radius =
                    f64::from(super::catalog::Wall::on_profile(depth, &spec.wall_profile).radius);
            } else if (spec.liquid_only || v.part.cone()) && v.hardware().tapered() {
                // Use the local bore midway along each beam half. The narrow
                // end of a waisted fuselage bends more than its broad end.
                let axis = vector(v.transform().direction([0., 1., 0.]));
                let t = (0.5 - 0.5 * arm.dot(axis) / f64::from(v.height())).clamp(0., 1.);
                let hull = v.hardware();
                let scale = if v.part == Part::TailSpike {
                    -0.01
                } else {
                    0.01
                };
                let f = t * (1. + scale * f64::from(hull.nose_curve.unwrap_or(0)) * (1. - t));
                radius = 0.5
                    * (f64::from(hull.top_width)
                        + f * f64::from(hull.bottom_width - hull.top_width));
            }
            Compliance::beam(
                arm,
                Section::shell(radius, spec.flex / v.frame_scale() as f32),
            )
        };
        // The opposite wrench on the child is subtracted at the same
        // socket. Its compliance therefore adds to the parent half.
        let shell = half(parts[parent]) + half(parts[child]);
        let flexibility = shell + Compliance::socket(normal, radius);
        let scale = radius.max(1.);
        let limits = Limits {
            lever: radius,
            jam: 0.004 * scale,
            fracture: 0.020 * scale,
        };
        order.push(Joint {
            id: child,
            reversed: false,
            continuous,
            stack_separator: axial
                && (part == Part::StackSeparator || parts[parent].part == Part::StackSeparator),
            reseated: false,
            child,
            parent,
            part,
            release: if part.rail() || part.separator() {
                activation[parts[child].index]
            } else {
                None
            },
            socket,
            normal,
            strut_length: 0.,
            flexibility,
            shell,
            limits,
            wall_scale: (wall * strength).powi(-2),
            mount_crush,
            inv_force,
            inv_moment: inv_force / radius,
        });
    };
    // A section is evaluated at its supporting socket, preserving the
    // extra bending arm when a child has been moved off center.
    let axial = |child: usize, parent: usize| {
        let p = parts[parent];
        let spec = p.hardware();
        let (y, outward) = if child > parent {
            (-spec.height, -1.)
        } else {
            (0., 1.)
        };
        // The same adapter can be installed on either side of the
        // anchor of a radial column. Match the bores at the actual cut.
        let (upper, lower) = if child > parent {
            (parent, child)
        } else {
            (child, parent)
        };
        let bottom = parts[upper].hardware().bottom_width;
        let top = parts[lower].hardware().top_width;
        let radius = f64::from(bottom.min(top)) * 0.5;
        let pose = p.transform();
        (
            vector(pose.direction([0., outward, 0.])),
            vector(pose.point([0., y, 0.])),
            radius,
        )
    };
    // Hosts precede their children in the layout. Walk rings in reverse
    // so a side column receives all outboard loads before its own sweep.
    let mut base = parts.len();
    for ring in craft.rings.iter().rev() {
        base -= usize::from(ring.copies) * ring.len();
        for copy in 0..ring.copies {
            let first = base + usize::from(copy) * ring.len();
            let parent = craft.host_slot(ring, copy);
            let start = first + usize::from(ring.rail.is_some());
            let end = first + ring.len();
            let anchor = start + ring.anchor;
            for child in (start..anchor).chain((anchor + 1..end).rev()) {
                let parent = if child < anchor { child + 1 } else { child - 1 };
                attach(child, parent, axial(child, parent), true);
            }
            // The wall fitting has a smaller effective footprint than the
            // full bore of an axial coupling.
            const FITTING: f64 = 0.8;
            let fitting = if start < end && parts[anchor].part.jet() {
                0.23
            } else {
                FITTING
            };
            if let Some(part) = ring.rail
                && start < end
            {
                let rail = parts[first].transform();
                let p = [0., -0.5 * part.spec().height, part.spec().mount_depth * 0.5];
                attach(
                    anchor,
                    first,
                    (
                        vector(rail.direction([0., 0., 1.])),
                        vector(rail.point(p)),
                        fitting,
                    ),
                    false,
                );
            }
            let (socket, normal) =
                if let Some((point, axes)) = craft.skin_frame(ring, copy, parts[parent]) {
                    // Both are already in assembly space. An edited child can
                    // move away from this anchor, adding a real bending arm.
                    (point, axes[2])
                } else {
                    let host = parts[parent].transform();
                    let surface = parts[parent].hardware().wall_at(ring.offset);
                    let mut angle = f32::from(ring.degrees).to_radians();
                    // The second mirrored mount reflects in its own host's YZ plane.
                    // Only a radial array steps around the centre stack by copy.
                    if ring.mirror && copy == 1 {
                        angle = -angle;
                    } else if ring.host < craft.stack.len() {
                        angle += std::f32::consts::TAU * f32::from(copy) / f32::from(ring.copies);
                    }
                    let (s, c) = angle.sin_cos();
                    (
                        host.point(surface.point(s, c)),
                        host.normal(surface.axes(s, c)[2]),
                    )
                };
            let wall = if ring.rail.is_some() { first } else { anchor };
            attach(
                wall,
                parent,
                (
                    vector(normal),
                    vector(socket),
                    if ring.rail.is_some() {
                        FITTING
                    } else {
                        fitting
                    },
                ),
                false,
            );
        }
    }
    for child in (1..craft.stack.len()).rev() {
        attach(child, child - 1, axial(child, child - 1), true);
    }
    debug_assert_eq!(base, craft.stack.len());
    if !craft.welds.is_empty() {
        for seam in craft.compiled_welds(parts) {
            let [a, b] = seam.slots;
            attach(b, a, (seam.normal, seam.socket, seam.radius), false);
        }
        for (i, weld) in order.iter_mut().skip(parts.len() - 1).enumerate() {
            weld.id = parts.len() + i;
            weld.mount_crush = 0.;
        }
    }
    if !craft.struts().is_empty() {
        rigid_strut::attach(&mut order, craft.struts(), parts);
    }
    debug_assert_eq!(order.len() + 1, parts.len() + extras);
    order
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Stack {
    members: Vec<Member>,
    joints: Vec<Joint>,
    closure: closure::Closure,
    springs: Vec<transient::Spring>,
    walls: Walls,
    dry: Moments,
}

struct Relief {
    mass: f64,
    center: Vec3,
    inverse: Tensor,
    acceleration: Vec3,
    alpha: Vec3,
    cabin_g: f64,
}

impl Stack {
    fn bake(members: Vec<Member>, joints: Vec<Joint>) -> Self {
        let mut dry = Moments::default();
        for p in &members {
            dry.add(p, p.dry);
        }
        let (tree, extra) = joints.split_at(members.len() - 1);
        Self {
            closure: closure::Closure::new(tree, extra),
            springs: transient::springs(&members, &joints),
            walls: Walls::default(),
            members,
            joints,
            dry,
        }
    }

    fn links(&self) -> (&[Joint], &[Joint]) {
        self.joints.split_at(self.members.len() - 1)
    }

    /// Select and orient a spanning tree only when the graph changes.
    /// The placement tree remains untouched in the assembly editor.
    fn reconnect(&mut self) {
        let mut owned = Slots::one(0);
        let mut next = 0;
        let count = self.members.len() - 1;
        while next < count {
            let start = next;
            for i in start..self.joints.len() {
                let j = &mut self.joints[i];
                let a = owned.contains(j.child);
                let b = owned.contains(j.parent);
                if a == b {
                    continue;
                }
                if a {
                    std::mem::swap(&mut j.child, &mut j.parent);
                    j.reversed = !j.reversed;
                }
                owned.insert(j.child);
                self.joints.swap(next, i);
                next += 1;
            }
            assert!(next > start, "disconnected structure after partition");
        }
        self.joints[..count].reverse();
        self.refit();
    }

    fn refit(&mut self) {
        let (tree, extra) = self.links();
        self.closure = closure::Closure::new(tree, extra);
        self.springs = transient::springs(&self.members, &self.joints);
        self.refit_walls();
    }

    fn refit_walls(&mut self) {
        let mut walls = std::mem::take(&mut self.walls);
        walls.rebuild(self);
        self.walls = walls;
    }

    /// Leaves first, gathering residuals at each center then shifting
    /// them to the supporting socket. The root must be in equilibrium.
    fn gather(&self, loads: &mut [Loads]) {
        let (tree, _) = self.links();
        for j in tree {
            let p = self.members[j.child].center;
            let load = loads[j.child];
            let support = &mut loads[j.parent];
            support.force = support.force + load.force;
            support.torque = support.torque
                + load.torque
                + (p - self.members[j.parent].center).cross(load.force);
            loads[j.child].torque = load.torque + (p - j.socket).cross(load.force);
        }
    }

    fn reactions(&self, loads: &mut [Loads], history: &[Set], q: &mut [f64]) {
        self.gather(loads);
        let (tree, extra) = self.links();
        if !extra.is_empty() {
            self.closure.enforce(tree, extra, loads, history, q);
        }
    }

    fn wrench(&self, i: usize, loads: &[Loads], q: &[f64]) -> Loads {
        let n = self.members.len() - 1;
        if i < n {
            loads[self.joints[i].child]
        } else {
            closure::packed(&q[6 * (i - n)..])
        }
    }

    // Subtract the free rigid acceleration from each applied wrench.
    // Keeping products of inertia here is important for an offset load:
    // the residuals must sum to zero in both force and moment.
    fn balance(&self, propellant: &[f64], omega: Vec3, loads: &mut [Loads]) -> Relief {
        let mut moments = self.dry;
        for (p, &kg) in self.members.iter().zip(propellant) {
            if kg > 0. {
                moments.add(p, kg);
            }
        }
        let mass = moments.mass;
        let center = moments.first * mass.recip();
        let mut force = Vec3::ZERO;
        let mut torque = Vec3::ZERO;
        for (p, load) in self.members.iter().zip(loads.iter()) {
            force = force + load.force;
            torque = torque + load.torque + (p.center - center).cross(load.force);
        }
        let acceleration = force * mass.recip();
        // Euler's equation in the current vehicle frame.
        let mut tensor = moments.tensor;
        tensor.accumulate(Tensor::shift(center), -mass);
        let inverse = tensor.inverse();
        let alpha = inverse.apply(torque - omega.cross(tensor.apply(omega)));
        let mut cabin_a2 = 0_f64;
        for ((p, load), &kg) in self.members.iter().zip(loads).zip(propellant) {
            let r = p.center - center;
            let m = p.dry + kg;
            let a = acceleration + alpha.cross(r) + omega.cross(omega.cross(r));
            if p.pod {
                cabin_a2 = cabin_a2.max(a.dot(a));
            }
            load.force = load.force - a * m;
            load.torque = load.torque - (p.own.apply(alpha) + omega.cross(p.own.apply(omega))) * m;
        }
        Relief {
            mass,
            center,
            inverse,
            acceleration,
            alpha,
            cabin_g: cabin_a2.sqrt() / crate::flight::G0,
        }
    }

    /// The force sweep provided the exact wrench at each seam. Walk
    /// root-first to accumulate displacements at the opposite ends.
    fn flex(
        &self,
        relief: Relief,
        fuel: &[f64],
        reactions: (&[Loads], &[f64]),
        (pose, reference): (&mut [Deflection], Deflection),
        (history, damage): (&mut [Set], &mut [f64]),
        stress: &mut Stress,
    ) {
        let mut translation = Vec3::ZERO;
        let mut rotation = Vec3::ZERO;
        pose[self.members[0].id] = Deflection::default();
        for (i, j) in self.joints.iter().enumerate().rev() {
            let load = self.wrench(i, reactions.0, reactions.1);
            let elastic = j.flexibility.displacement(load);
            let state = &mut history[j.id];
            state.elastic = 0.5 * elastic.work(load);
            stress.elastic_energy += state.elastic;
            let relative = elastic + j.rest(state);
            // Static loads prescribe forces. Recover total travel after
            // plastic flow and redistribution around redundant links.
            // A pre-bent member can reach its stop below yield.
            if j.opened(relative, state) {
                damage[j.id] = 1.;
                if stress.damage < 1. {
                    stress.damage = 1.;
                    stress.part = Some(j.part);
                }
            }
            if state.dissipated > 0. {
                stress.plastic_energy += state.dissipated;
                stress.permanent = stress.permanent.max(j.limits.travel(state.rest()));
            }
            if i >= self.members.len() - 1 {
                continue;
            }
            let parent = &self.members[j.parent];
            let child = &self.members[j.child];
            let moved = pose[parent.id].shifted(child.center - parent.center)
                + relative.shifted(child.center - j.socket);
            pose[child.id] = moved;
            let m = child.dry + fuel[j.child];
            let arm = child.center - relief.center;
            translation = translation + moved.translation * m;
            rotation =
                rotation + (arm.cross(moved.translation) + child.own.apply(moved.rotation)) * m;
        }
        // Remove all six rigid modes in the instantaneous mass metric.
        // Slot zero was only an integration origin. Its trial twist is
        // zero so it contributes nothing to the sums above.
        let bulk = Deflection {
            translation: translation * relief.mass.recip(),
            rotation: relief.inverse.apply(rotation),
        };
        let mut peak = 0_f64;
        for p in &self.members {
            let value = pose[p.id] - bulk.shifted(p.center - relief.center);
            pose[p.id] = value + reference.shifted(p.center);
            peak = peak.max(value.translation.dot(value.translation));
        }
        stress.flex = peak.sqrt();
        self.wall_energy(pose, stress);
    }
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct Structure {
    stacks: std::sync::Arc<Vec<Stack>>,
    #[serde(skip)]
    response_factor: PressureFactor,
    #[serde(skip)]
    pulse_factor: PressureFactor,
    damage: Vec<f64>,
    scratch: Vec<f64>,
    pose: Vec<Deflection>,
    // Finite, stress-free transforms by pad ordinal. Allocate only on motion.
    pub(crate) rig: Vec<PartPose>,
    // Constant, stress-free twist at the design origin. A released
    // subassembly may already have a bulk tilt relative to the parent.
    reference: Deflection,
    rates: Vec<Deflection>,
    quiet: f64,
    history: Vec<Set>,
    jammed: Slots,
}

reuse_clone!(Structure {
    stacks,
    response_factor,
    pulse_factor,
    damage,
    scratch,
    pose,
    rig,
    reference,
    rates,
    quiet,
    history,
    jammed,
});

impl Structure {
    /// A cut changes the material centre, even for an isolated member
    /// with no bearing neighbours. Socket positions stay in design axes.
    fn fit_torn_mass(
        &mut self,
        row: usize,
        active_row: usize,
        parts: &[Instance],
        folds: &[PartCrush],
    ) -> bool {
        // Every stage bakes its own mass and socket arms. The motion is
        // shared by member ID, so translate it only on the active row.
        let active = row == active_row;
        let mut moved = false;
        for (i, &fold) in folds.iter().enumerate() {
            if fold.section == ShellSection::Whole {
                continue;
            }
            let p = self.stacks[row].members[i];
            let v = parts[i];
            let axis = vector(v.direction([0., 1., 0.])).normalized();
            let right = vector(v.direction([1., 0., 0.])).normalized();
            let (at, mut own) = fold.torn_mass(v.hardware(), right, axis);
            let mut center = vector(v.center()) + at;
            if let Some(rest) = self.rig.get(p.id) {
                center = rest.point(center);
                own = rest.turn_tensor(own);
            }
            if center == p.center && own == p.own {
                continue;
            }
            let member = &mut std::sync::Arc::make_mut(&mut self.stacks)[row].members[i];
            member.center = center;
            member.own = own;
            moved = true;
            if active {
                let delta = center - p.center;
                let old = self.pose[p.id];
                let new = old.shifted(delta);
                self.pose[p.id] = new;
                if let Some(rate) = self.rates.get_mut(p.id) {
                    *rate = rate.shifted(delta + (new.translation - old.translation));
                }
            }
        }
        moved
    }

    // Change the reference point of the attached frame from the closed
    // assembly back to the ring without translating an existing flex pose.
    pub(crate) fn shift_shell_origin(&mut self, id: usize, base: Instance) {
        let mut delta = vector(base.direction([0., 1., 0.])).normalized()
            * -base.fairing.unwrap().mass_shape()[0];
        if let Some(rest) = self.rig.get(id) {
            delta = rest.direction(delta);
        }
        let old = self.pose[id];
        let new = old.shifted(delta);
        self.pose[id] = new;
        if let Some(rate) = self.rates.get_mut(id) {
            *rate = rate.shifted(delta + (new.translation - old.translation));
        }
    }

    // An early override changes the baked geometry on all remaining rows.
    pub(crate) fn release_shell(&mut self, id: usize, ring: Instance) {
        let mut bare = Member::bake(id, ring);
        if let Some(rest) = self.rig.get(id) {
            bare.center = rest.point(bare.center);
            bare.own = rest.turn_tensor(bare.own);
        }
        for stack in std::sync::Arc::make_mut(&mut self.stacks) {
            if let Some(m) = stack.members.iter_mut().find(|m| m.id == id) {
                m.center = bare.center;
                m.own = bare.own;
            }
        }
    }

    pub(crate) fn set_dry_mass(&mut self, id: usize, kg: f64) {
        for stack in std::sync::Arc::make_mut(&mut self.stacks) {
            if let Some(member) = stack.members.iter_mut().find(|m| m.id == id) {
                member.dry = kg;
                stack.dry = Moments::default();
                for member in &stack.members {
                    stack.dry.add(member, member.dry);
                }
            }
        }
    }

    pub(crate) fn poses(&self) -> &[Deflection] {
        &self.pose
    }

    /// Recover wrenches lazily from compatible strains. This also works
    /// for a transient or a freshly cut branch. No extra load array needs
    /// to be solved, stored or copied to snapshots for display.
    pub fn reactions(&self, row: usize) -> impl ExactSizeIterator<Item = AttachmentLoad> + '_ {
        let stack = &self.stacks[row];
        stack.joints.iter().zip(&stack.springs).map(|(j, spring)| {
            // Use the original orientation even after the tree reroots.
            let slots = j.installed_slots();
            let [a, b] = slots.map(|i| {
                let m = &stack.members[i];
                self.pose[m.id].shifted(j.socket - m.center)
            });
            let rest = self.history[j.id].rest();
            let load = spring.k.load(b - a - rest);
            let actuator = if !j.actuator() {
                Actuator::Passive
            } else if self.jammed.contains(j.id) {
                Actuator::Jammed
            } else {
                Actuator::Margin((j.limits.jam - j.limits.travel(rest)).max(0.))
            };
            let [fitting_ratio, wall_ratio] = j.ratios_squared(load, &stack.members).map(f64::sqrt);
            AttachmentLoad {
                slots,
                weld: j.id >= self.pose.len() && j.strut_length == 0.,
                strut: j.strut_points(),
                socket: j.socket,
                normal: j.normal,
                force: load.force,
                torque: load.torque,
                fitting_ratio,
                wall_ratio,
                actuator,
                damage: self.damage[j.id],
            }
        })
    }

    pub fn deflection(&self, row: usize, slot: usize) -> Option<Deflection> {
        let id = self.stacks[row].members.get(slot)?.id;
        Some(self.pose[id])
    }

    pub fn alternate_path(
        &self,
        row: usize,
        index: usize,
    ) -> Option<impl Iterator<Item = PathLink> + '_> {
        let stack = &self.stacks[row];
        Some(stack.closure.cycles.bypass(index)?.map(|i| {
            let j = &stack.joints[i];
            PathLink {
                slots: j.installed_slots(),
                socket: j.socket,
                strut: j.strut_points(),
            }
        }))
    }

    /// Internal velocity at a material point, in vehicle coordinates.
    /// The rate twist is based at the displaced center of this member.
    pub fn rate_at(&self, row: usize, slot: usize, point: Vec3) -> Vec3 {
        let p = &self.stacks[row].members[slot];
        self.rates[p.id].at(point - p.center - self.pose[p.id].translation)
    }

    pub(crate) fn angular_rate(&self, row: usize, slot: usize) -> Vec3 {
        self.rates[self.stacks[row].members[slot].id].rotation
    }

    /// Contact can extract energy from existing vibration. Scaling the
    /// entire internal field preserves its zero bulk momentum constraint.
    pub fn attenuate(&mut self, row: usize, stress: &mut Stress, factor: f64) {
        debug_assert!((0.0..=1.).contains(&factor));
        if factor < 1. {
            for p in &self.stacks[row].members {
                self.rates[p.id] = self.rates[p.id] * factor;
            }
            let before = stress.vibration_energy;
            stress.vibration_energy *= factor * factor;
            stress.contact_transfer += before - stress.vibration_energy;
        }
    }

    /// Parking ends the transient. The sleeping body's current supported
    /// shape remains, while residual vibration and contact tails settle.
    pub fn settle(&mut self, stress: &mut Stress, pending: &mut [Impact]) {
        self.rates.clear();
        self.pulse_factor = PressureFactor::default();
        self.quiet = 0.;
        stress.damping_loss += stress.vibration_energy;
        stress.vibration_energy = 0.;
        for p in pending {
            stress.pulse_loss += p.joules;
            *p = Impact::default();
        }
    }

    pub fn jammed(&self, row: usize, slot: usize) -> bool {
        !self.jammed.is_empty()
            && self.stacks[row]
                .members
                .get(slot)
                .is_some_and(|m| self.jammed.contains(m.id))
    }

    /// Instantaneous cuts leave surviving material points in place.
    /// Elastic relaxation belongs to the next accepted interval.
    pub fn retained(&mut self, stages: &[Stage]) -> Stress {
        self.rebase(stages);
        let stack = &self.stacks[stages.len() - 1];
        let mut s = Stress {
            damage: self.damage(stages),
            ..Stress::default()
        };
        for (i, p) in stack.members.iter().enumerate() {
            let delta = self.pose[p.id].translation - self.reference.at(p.center);
            s.flex = s.flex.max(delta.len());
            if self.vibrating() {
                let m = transient::Mass::new(p, stages.last().unwrap().loads[i]);
                s.vibration_energy += m.energy(self.rates[p.id]);
            }
        }
        for j in &stack.joints {
            let h = &self.history[j.id];
            s.permanent = s.permanent.max(j.limits.travel(h.rest()));
            s.plastic_energy += h.dissipated;
            s.elastic_energy += h.elastic;
        }
        stack.wall_energy(&self.pose, &mut s);
        s
    }

    pub fn unloaded(&mut self, stages: &[Stage]) -> Stress {
        let mut stress = Stress {
            damage: self.damage(stages),
            ..Stress::default()
        };
        let row = stages.len() - 1;
        let stack = &self.stacks[row];
        if stack
            .joints
            .iter()
            .any(|j| self.history[j.id].dissipated > 0.)
        {
            let mut loads = Scratch::new(stack.members.len(), Loads::default());
            let fuel = &stages[row].loads;
            let relief = stack.balance(fuel, Vec3::ZERO, &mut loads);
            let (q, wall) = self.scratch.split_at_mut(6 * stack.links().1.len());
            stack.reactions(&mut loads, &self.history, q);
            if !stack.walls.rows.is_empty() {
                stack.press(&mut loads, &self.history, q, wall);
            }
            stack.flex(
                relief,
                fuel,
                (&loads, q),
                (&mut self.pose, self.reference),
                (&mut self.history, &mut self.damage),
                &mut stress,
            );
        } else {
            for p in &stack.members {
                self.pose[p.id] = self.reference.shifted(p.center);
            }
            for h in &mut self.history {
                h.elastic = 0.;
            }
        }
        stress
    }

    pub fn new(craft: &Craft, report: &Report) -> Self {
        // Custom ignition can release hardware before the first flight row.
        Self::from_groups(craft, report, report.groups.iter().chain(report.pad.iter()))
    }

    /// Bake only the inspected layout. Its local slots and surviving
    /// attachment IDs agree with the corresponding row in flight.
    pub(crate) fn for_group(craft: &Craft, report: &Report, group: &super::Group) -> Self {
        Self::from_groups(craft, report, std::iter::once(group))
    }

    fn from_groups<'a>(
        craft: &Craft,
        report: &Report,
        groups: impl Iterator<Item = &'a super::Group>,
    ) -> Self {
        let pad = report.instances();
        let order = joints(craft, report);
        let stacks = groups
            .map(|group| {
                let mut slots = vec![None; pad.len()];
                let mut members = Vec::with_capacity(group.instances.len());
                for (id, p) in pad.iter().enumerate() {
                    // A cut filters the original layout without reordering it.
                    if let Some(v) = group.instances.get(members.len())
                        && (p.index, p.column) == (v.index, v.column)
                    {
                        slots[id] = Some(members.len());
                        members.push(Member::bake(id, *v));
                    }
                }
                assert_eq!(members.len(), group.instances.len());
                let joints = order
                    .iter()
                    .filter_map(|&j| {
                        Some(Joint {
                            child: slots[j.child]?,
                            // A strut can run in either direction across a cut.
                            parent: slots[j.parent]?,
                            ..j
                        })
                    })
                    .collect();
                Stack::bake(members, joints).with_walls(Walls::from_parts(&group.instances))
            })
            .collect();
        Self::from_stacks(stacks, pad.len(), order.len() + 1)
    }

    fn workspace(stacks: &[Stack], links: usize, members: usize) -> usize {
        links
            + 6 * (links - members)
            + 2 * stacks.iter().map(|s| s.walls.rows.len()).max().unwrap_or(0)
    }

    fn from_stacks(stacks: Vec<Stack>, members: usize, links: usize) -> Self {
        assert!(links >= members);
        let space = Self::workspace(&stacks, links, members);
        Self {
            stacks: std::sync::Arc::new(stacks),
            response_factor: PressureFactor::default(),
            pulse_factor: PressureFactor::default(),
            damage: vec![0.; links],
            scratch: vec![0.; space],
            pose: vec![Deflection::default(); members],
            rig: Vec::new(),
            reference: Deflection::default(),
            rates: Vec::new(),
            quiet: 0.,
            history: vec![Set::default(); links],
            jammed: Slots::new(),
        }
    }

    /// Rebuild one connected component in physical slot order. Only a
    /// cut pays for remapping the fit and weld IDs and factoring the new
    /// loops. A released body has no editor rows or future stage actions.
    pub fn component(&self, row: usize, mask: &Slots) -> Self {
        let old = &self.stacks[row];
        let n = mask.len();
        let mut slots = vec![usize::MAX; old.members.len()];
        let mut members = Vec::with_capacity(n);
        let mut dry = Moments::default();
        for (i, m) in old.members.iter().enumerate() {
            if mask.contains(i) {
                slots[i] = members.len();
                dry.add(m, m.dry);
                members.push(Member { id: slots[i], ..*m });
            }
        }
        assert_eq!(members.len(), n);
        let mut joints = Vec::with_capacity(n - 1);
        let mut ids = Vec::with_capacity(n - 1);
        let mut links = n;
        for j in &old.joints {
            let (parent, child) = (slots[j.parent], slots[j.child]);
            if parent == usize::MAX || child == usize::MAX || self.damage[j.id] >= 1. {
                continue;
            }
            let id = if j.id < self.pose.len() {
                // Rerooting can reverse a seam. Its physical owner is
                // still the original child, even if it is now slot zero.
                if j.reversed { parent } else { child }
            } else {
                links += 1;
                links - 1
            };
            ids.push((id, j.id));
            joints.push(Joint {
                id,
                parent,
                child,
                release: None,
                ..*j
            });
        }
        let mut stack = Stack {
            members,
            joints,
            dry,
            closure: Default::default(),
            springs: Vec::new(),
            walls: old.walls.remap(&slots),
        };
        stack.reconnect();
        let mut new = Self::from_stacks(vec![stack], n, links);
        if !self.rig.is_empty() {
            new.rig = mask.iter().map(|i| self.rig[old.members[i].id]).collect();
        }
        for (dest, source) in ids {
            new.damage[dest] = self.damage[source];
            new.history[dest] = self.history[source];
        }
        if self.vibrating() {
            new.rates.resize(n, Deflection::default());
        }
        for (&dest, p) in slots.iter().zip(&old.members) {
            if dest != usize::MAX {
                new.pose[dest] = self.pose[p.id];
                if self.vibrating() {
                    new.rates[dest] = self.rates[p.id];
                }
                if self.jammed.contains(p.id) {
                    new.jammed.insert(dest);
                }
            }
        }
        new
    }

    pub fn damage(&self, stages: &[Stage]) -> f64 {
        self.stacks[stages.len() - 1]
            .joints
            .iter()
            .map(|j| self.damage[j.id])
            .fold(0., f64::max)
    }

    /// Consume part-local loads in body axes, with couples about each
    /// member center. On return each child holds its supporting tree
    /// reaction, including alternate load paths. Nothing is applied to
    /// the bulk motion here. The caller owns and reuses the scratch slice.
    pub fn update(
        &mut self,
        stages: &[Stage],
        omega: Vec3,
        loads: &mut [Loads],
        dt: f64,
    ) -> Stress {
        let row = stages.len() - 1;
        self.update_row((row, &stages[row].loads), omega, loads, dt)
    }

    pub(crate) fn update_row(
        &mut self,
        (row, fuel): (usize, &[f64]),
        omega: Vec3,
        loads: &mut [Loads],
        dt: f64,
    ) -> Stress {
        let stack = &self.stacks[row];
        let loads = &mut loads[..stack.members.len()];
        let relief = stack.balance(fuel, omega, loads);
        let mut stress = Stress {
            cabin_g: relief.cabin_g,
            ..Stress::default()
        };
        // A failed section unloads its neighbors. Accrue damage only
        // through the first failure in this interval, including ties.
        let (increments, remaining) = self.scratch.split_at_mut(self.damage.len());
        let (tree, extra) = stack.links();
        let (q, wall) = remaining.split_at_mut(6 * extra.len());
        stack.reactions(loads, &self.history, q);
        let pressing = !stack.walls.rows.is_empty() && stack.press(loads, &self.history, q, wall);
        let mut state = Material {
            history: &mut self.history,
            damage: &mut self.damage,
            jammed: &mut self.jammed,
            increments,
        };
        let peak = state.advance(stack, &mut stress, dt, |i, _| {
            (stack.wrench(i, loads, q), None)
        });
        if peak > 1. && dt > 0. {
            // Plastic flow changed compatibility under this very load.
            if pressing {
                stack.adjust(loads, &self.history, q, wall, -1.);
            } else if !extra.is_empty() {
                stack.closure.apply(tree, loads, q, 1.);
                stack.closure.enforce(tree, extra, loads, &self.history, q);
            }
            if !stack.walls.rows.is_empty() {
                stack.press(loads, &self.history, q, wall);
            }
        }
        stack.flex(
            relief,
            fuel,
            (loads, q),
            (&mut self.pose, self.reference),
            (&mut self.history, &mut self.damage),
            &mut stress,
        );
        stress
    }
}

/// Shared elastic limit, plastic set and failure rules. Dynamic and
/// static solves differ only in how they recover the socket wrenches.
struct Material<'a> {
    history: &'a mut [Set],
    damage: &'a mut [f64],
    jammed: &'a mut Slots,
    increments: &'a mut [f64],
}

impl Material<'_> {
    fn advance(
        &mut self,
        stack: &Stack,
        stress: &mut Stress,
        dt: f64,
        sample: impl Fn(usize, &[Set]) -> (Loads, Option<Deflection>),
    ) -> f64 {
        let previous = stress.utilization * stress.utilization;
        let mut peak = 0.;
        let mut fraction = 1_f64;
        for (i, j) in stack.joints.iter().enumerate() {
            let (load, travel) = sample(i, self.history);
            self.increments[j.id] = 0.;
            let [fitting, wall] = j.ratios_squared(j.installed_load(load), &stack.members);
            let mut ratio2 = fitting.max(wall);
            // Under an impact the pose is prescribed. A collapsible
            // fitting folds at its peak load. A continuous shell can
            // carry more force and starts folding at twice wall yield.
            // Apply the ordinary overload law to the remaining stress.
            let flow: f64 = if j.continuous { 2. } else { 3. };
            if ratio2 > flow * flow
                && j.mount_crush > 0.
                && let Some(d) = travel
                && !j.opened(d, &self.history[j.id])
            {
                let history = &mut self.history[j.id];
                let elastic = d - j.rest(history);
                let keep = flow / ratio2.sqrt();
                let fold = elastic * (1. - keep);
                history.seam = history.seam + if j.reversed { fold * -1. } else { fold };
                // The same linear stiffness maps the new elastic
                // displacement to keep * load. Integrating their mean
                // over this fold spends exactly the strain energy lost.
                history.dissipated += 0.5 * (1. + keep) * fold.work(load);
                ratio2 = flow * flow;
            }
            if ratio2 > peak {
                peak = ratio2;
                if peak > previous {
                    stress.part = Some(j.part);
                }
            }

            if ratio2 > 1. {
                // Finite-duration overstress; twice the yield load uses
                // the joint's full damage allowance in 350 ms.
                let delta = (ratio2.sqrt() - 1.).powi(2) * dt / strain_limit::OVERLOAD_SECONDS;
                self.increments[j.id] = delta;
                let margin = 1. - self.damage[j.id];
                if delta > margin {
                    fraction = fraction.min(margin / delta);
                }
            }
            // A transient prescribes actual pose. Moving the rest
            // length changes the elastic share, never that pose.
            if travel.is_some_and(|d| j.opened(d, &self.history[j.id])) {
                self.damage[j.id] = 1.;
            }
        }
        for (i, j) in stack.joints.iter().enumerate() {
            let damage = &mut self.damage[j.id];
            let delta = self.increments[j.id] * fraction;
            *damage += delta;
            if delta > 0. {
                let (load, travel) = sample(i, self.history);
                let load = j.installed_load(load);
                let wall = j.shell.displacement(load);
                let elastic = j.flexibility.displacement(load);
                let ratios = j.ratios_squared(load, &stack.members).map(f64::sqrt);
                let history = &mut self.history[j.id];
                history.advance(
                    load,
                    elastic - wall,
                    wall,
                    ratios,
                    dt * fraction,
                    travel.map(|_| &stack.springs[i].k),
                );
                let rest = history.rest();
                if j.actuator()
                    && !self.jammed.contains(j.id)
                    && j.limits.reached(rest, j.limits.jam)
                {
                    self.jammed.insert(j.id);
                    stress.seized.insert(j.id);
                }
            }
            if *damage >= 1. - 1e-12 {
                *damage = 1.;
            }
            if *damage > stress.damage {
                stress.damage = *damage;
                if *damage >= 1. {
                    stress.part = Some(j.part);
                }
            }
        }
        stress.utilization = stress.utilization.max(peak.sqrt());
        peak
    }
}

/// Momentum within a vibrating assembly, in body axes about the parent
/// mass center at the cut. The rigid spin field is handled separately.
#[derive(Default, Debug, Clone, Copy)]
pub(crate) struct Momentum {
    pub linear: Vec3,
    pub angular: Vec3,
}

/// A shared member has a different centroid and specific inertia in
/// each component. These are already in the deformed vehicle frame.
pub(crate) struct TornSection {
    pub slot: usize,
    pub dry: f64,
    pub center: Vec3,
    pub own: Tensor,
}

impl Structure {
    pub fn carried(
        &self,
        row: usize,
        fuel: &[f64],
        center: Vec3,
        mask: &Slots,
        torn: Option<TornSection>,
    ) -> Momentum {
        let mut part = Momentum::default();
        if self.rates.is_empty() {
            return part;
        }
        // Velocities refer to the pre-cut member mass centres. Carry the
        // angular velocity across the cut, evaluating the same velocity
        // field at the departing section's own centre.
        for slot in mask.iter() {
            let m = &self.stacks[row].members[slot];
            let v = self.rates[m.id];
            let (dry, at, velocity, spin) =
                if let Some(t) = torn.as_ref().filter(|t| t.slot == slot) {
                    (
                        t.dry,
                        t.center,
                        self.rate_at(row, slot, t.center),
                        t.own.apply(v.rotation),
                    )
                } else {
                    let pose = PartPose::new(m.center, self.pose[m.id]);
                    let spin = pose.direction(m.own.apply(pose.inverse_direction(v.rotation)));
                    (m.dry, pose.point(m.center), v.translation, spin)
                };
            let kg = dry + fuel[slot];
            let dp = velocity * kg;
            part.linear = part.linear + dp;
            part.angular = part.angular + (at - center).cross(dp) + spin * kg;
        }
        part
    }
}

pub(crate) struct Tear {
    pub slot: usize,
    pub id: usize,
    pub fore: bool,
    pub share: f64,
}

impl Impact {
    // The escaping contents carry their share of the translational
    // pulse at the tank centre. The local couple loads the shell. It
    // can still bend, but only within the remaining work allowance.
    pub fn vent(&mut self, retained: f64) -> f64 {
        debug_assert!((0. ..=1.).contains(&retained));
        let before = self.joules;
        self.force = self.force * retained;
        self.joules *= retained;
        before - self.joules
    }

    pub fn halve(&mut self) {
        self.force = self.force * 0.5;
        self.torque = self.torque * 0.5;
        self.joules *= 0.5;
    }
}

/// One mask per released rigid component in pre-cut physical slot order.
/// Keep the union in permanent pad IDs for pruning future stage layouts.
pub(crate) struct Release {
    masks: Vec<Slots>,
    lost: Slots,
    /// A member divided between the retained and outgoing components.
    pub shared: Slots,
    /// Current energy stored on the edges that opened. A cut removes
    /// this energy once, without applying a second separation impulse.
    pub energy: f64,
}

impl Release {
    pub fn components(&self) -> &[Slots] {
        &self.masks
    }

    fn partition(stack: &Stack, history: &[Set], opens: impl Fn(&Joint) -> bool) -> Self {
        let mut release = Self {
            masks: Vec::new(),
            lost: Slots::new(),
            shared: Slots::new(),
            energy: 0.,
        };
        // Connectivity is undirected. Remove *all* opening seams first,
        // so two breaks on one still-supported member cannot give it two
        // owners. Walk in ascending physical slot order for stable IDs.
        let n = stack.members.len();
        let mut parents: Vec<_> = (0..n).collect();
        for j in &stack.joints {
            if opens(j) {
                release.energy += history[j.id].elastic;
            } else {
                let a = super::graph::root(&mut parents, j.parent);
                let b = super::graph::root(&mut parents, j.child);
                parents[a.max(b)] = a.min(b);
            }
        }
        // Each root is the lowest slot in its component, hence the first
        // slot we visit. Slot zero and all its neighbours stay with the pilot.
        let mut index = Scratch::new(n, 0);
        for (slot, member) in stack.members.iter().enumerate() {
            let root = super::graph::root(&mut parents, slot);
            if root == 0 {
                continue;
            }
            if root == slot {
                index[root] = release.masks.len();
                release.masks.push(Slots::new());
            }
            release.masks[index[root]].insert(slot);
            release.lost.insert(member.id);
        }
        release
    }
}

impl Structure {
    pub(crate) fn duplicate_last_stage(&mut self) {
        let stacks = std::sync::Arc::make_mut(&mut self.stacks);
        stacks.push(stacks.last().unwrap().clone());
    }

    pub fn remove_stage(&mut self, row: usize) {
        let stacks = std::sync::Arc::make_mut(&mut self.stacks);
        stacks.remove(row);
        for stack in stacks {
            for joint in &mut stack.joints {
                joint.release = joint
                    .release
                    .filter(|&at| at != row)
                    .map(|at| at - usize::from(at > row));
            }
        }
    }

    /// Before a stage pop row is the currently active row. The optional
    /// pad layout is used only if ignition immediately releases hardware.
    pub fn stage_release(&self, row: usize) -> Release {
        assert!(row > 0);
        let from = &self.stacks[row];
        let mut cuts = Release::partition(from, &self.history, |j| j.release == Some(row - 1));
        cuts.energy += from.unseat(&self.pose, cuts.components());
        debug_assert_eq!(
            cuts.lost.len(),
            from.members.len() - self.stacks[row - 1].members.len()
        );
        cuts
    }

    /// Resolve the original fitting in the pre-cut physical layout.
    /// A passive cut upstream of the launcher must never fire it.
    pub fn ejector_host(&self, row: usize, slot: usize) -> Option<usize> {
        let stack = &self.stacks[row];
        let id = stack.members[slot].id;
        let joint = stack.joints.iter().find(|j| j.id == id)?;
        (joint.release == Some(row - 1) && self.damage[id] < 1. && !self.jammed(row, slot))
            .then_some(if joint.reversed {
                joint.child
            } else {
                joint.parent
            })
    }

    /// Open the selected fitting and any breakaway braces spanning it.
    /// Other separators on the same stage stay latched, even when they
    /// leave with the selected branch. Return the original recoil socket.
    pub fn manual_release(&self, row: usize, slot: usize) -> Option<(Release, usize)> {
        let stack = &self.stacks[row];
        let id = stack.members.get(slot)?.id;
        let joint = stack.joints.iter().find(|j| j.id == id)?;
        joint.release?;
        if self.damage[id] >= 1. || self.jammed(row, slot) {
            return None;
        }
        let [host, _] = joint.installed_slots();
        let brace = |j: &Joint| j.strut_length > 0. && j.release.is_some();
        let mut cuts = Release::partition(stack, &self.history, |j| j.id == id || brace(j));
        let branch = cuts.components().iter().find(|m| m.contains(slot))?;
        if branch.contains(host) {
            return None;
        }
        if stack.joints.iter().any(brace) {
            // Reconnect braces on each side. Only crossing links give up
            // their stored energy. A previous fracture can leave a member
            // hanging solely from a brace on the selected branch.
            cuts = Release::partition(stack, &self.history, |j| {
                j.id == id || brace(j) && branch.contains(j.parent) != branch.contains(j.child)
            });
            for future in &self.stacks[..row] {
                let lost = |i: usize| cuts.lost.contains(future.members[i].id);
                let projected =
                    Release::partition(future, &self.history, |j| lost(j.parent) != lost(j.child));
                if projected.lost.iter().any(|i| !cuts.lost.contains(i)) {
                    return None;
                }
            }
        }
        cuts.energy += stack.unseat(&self.pose, cuts.components());
        Some((cuts, host))
    }

    /// A failed rigid member can drive its fittings through the remaining
    /// fracture stroke before the slower elastic pulse has time to peak.
    /// Spend only its local excess normal work. No extra impulse is applied.
    pub(crate) fn absorb_mount_work(
        &mut self,
        row: usize,
        stress: &mut Stress,
        overloads: &[(usize, f64)],
        pending: &mut [Impact],
    ) -> Vec<(usize, f64)> {
        if !overloads.iter().any(|&(_, work)| work > 0.) {
            return Vec::new();
        }
        let stack = &self.stacks[row];
        // Estimate work to rupture as yield force times available stroke.
        // Give a continuous shell its full concertina allowance even on
        // oblique hits. Fittings, welds and braces resist in parallel.
        let capacity = |j: &Joint, damage: f64| {
            let compression = if j.continuous { 2. } else { 1. };
            (1. - damage) * compression * (j.limits.fracture + j.mount_crush) / j.inv_force
        };
        let mut mounts = Scratch::new(stack.members.len(), (0., 0., 0.));
        for j in &stack.joints {
            let joules = capacity(j, self.damage[j.id]);
            mounts[j.parent].0 += joules;
            mounts[j.child].0 += joules;
        }
        for &(slot, work) in overloads {
            let (total, share, _) = &mut mounts[slot];
            if work > 0. && *total > 0. {
                *share = (work.min(pending[slot].joules) / *total).min(1.);
            }
        }
        // Both ends may hit at once. Charge a shared joint only once,
        // pro rata, independent of contact order or tree orientation.
        for j in &stack.joints {
            let offered = mounts[j.child].1 + mounts[j.parent].1;
            if offered <= 0. {
                continue;
            }
            let damage = &mut self.damage[j.id];
            let unit = capacity(j, *damage) / offered.max(1.);
            for slot in [j.parent, j.child] {
                let paid = (mounts[slot].1 * unit).min(pending[slot].joules);
                pending[slot].joules -= paid;
                mounts[slot].2 += paid;
                stress.pulse_loss += paid;
            }
            *damage += (1. - *damage) * offered.min(1.);
            if *damage > stress.damage {
                stress.damage = *damage;
                if *damage >= 1. {
                    stress.part = Some(j.part);
                }
            }
        }
        if stress.damage < 1. {
            return Vec::new();
        }
        overloads
            .iter()
            .filter_map(|&(slot, work)| {
                let (_, share, paid) = mounts[slot];
                let isolated = || {
                    stack
                        .joints
                        .iter()
                        .all(|j| (j.child != slot && j.parent != slot) || self.damage[j.id] >= 1.)
                };
                (share > 0. && isolated()).then_some((slot, (work - paid).max(0.)))
            })
            .collect()
    }

    /// The contact impulse has already accelerated the intact assembly.
    /// Only the newly applied impulse on a torn-off member is split here.
    /// The pending tail and the rigid state are independent of this step.
    pub(crate) fn split_mount_impulse(
        &self,
        row: usize,
        fuel: &[f64],
        detached: &[(usize, f64)],
        load_center: impl Fn(usize) -> Vec3,
        loads: &mut [Loads],
        pending: &mut [Impact],
    ) {
        let stack = &self.stacks[row];
        let mut source = Scratch::new(stack.members.len(), Loads::default());
        let mut spare = 0.;
        for &(slot, excess) in detached {
            source[slot] = loads[slot];
            // Bring the applied free couple to the same material frame
            // used by the section sweep, even for a displaced mounting.
            let arm = load_center(slot) - stack.members[slot].center;
            source[slot].torque = source[slot].torque + arm.cross(source[slot].force);
            let transfer = excess.min(pending[slot].joules);
            pending[slot].joules -= transfer;
            spare += transfer;
        }
        // Balance a delta in momentum, so there is no centripetal term.
        // At each broken section send just the residual wrench across
        // the cut, about its common socket. Connected parts retain their
        // own applied loads and the local reaction at the failed seat.
        let relief = stack.balance(fuel, Vec3::ZERO, &mut source);
        stack.gather(&mut source);
        for j in stack.links().0 {
            if self.damage[j.id] < 1. {
                continue;
            }
            let reaction = source[j.child];
            for (slot, sign) in [(j.parent, 1.), (j.child, -1.)] {
                let arm = j.socket - load_center(slot);
                let at_center = reaction.torque + arm.cross(reaction.force);
                loads[slot].force = loads[slot].force + reaction.force * sign;
                loads[slot].torque = loads[slot].torque + at_center * sign;
            }
        }
        // Only compression left after paying for the hardware and
        // fracture is available to drive a response across the cut.
        for (i, p) in stack.members.iter().enumerate() {
            pending[i].joules += spare * ((p.dry + fuel[i]) / relief.mass);
        }
    }

    pub fn failed_release(&mut self, row: usize) -> Release {
        self.release_unsupported_struts(row);
        let from = &self.stacks[row];
        let mut cuts = Release::partition(from, &self.history, |j| self.damage[j.id] >= 1.);
        cuts.energy += from.unseat(&self.pose, cuts.components());
        cuts
    }

    /// An axial seam and the adjacent wall are competing failure
    /// sections of the same beam. If a wall fails first, give both
    /// components a share of that member and keep its end fitting.
    pub fn split_wall(
        &mut self,
        row: usize,
        cuts: &mut Release,
        parts: &[Instance],
        current_fold: impl FnOnce(usize) -> PartCrush,
    ) -> Option<Tear> {
        if cuts.masks.len() != 1 {
            return None;
        }
        let stack = &self.stacks[row];
        let (j, load) = {
            let mut failures = stack
                .joints
                .iter()
                .zip(self.reactions(row))
                .filter(|(_, load)| load.damage >= 1.);
            let (&j, load) = failures.next()?;
            if !j.continuous
                || load.weld
                || load.wall_ratio <= load.fitting_ratio
                || failures.next().is_some()
            {
                return None;
            }
            (j, load)
        };
        let [_, a, b] = j.sections_squared(
            Loads {
                force: load.force,
                torque: load.torque,
            },
            &stack.members,
        );
        let slot = if a >= b { j.parent } else { j.child };
        let member = stack.members[slot];
        let shell = parts[slot];
        if !shell.part.can_tear() {
            return None;
        }
        let fold = current_fold(slot);
        if fold.section != ShellSection::Whole {
            return None;
        }
        // The section-load reference is the mass centre. The two
        // fragments meet at the half-volume plane, which need not
        // pass through it. Keep the nose fixed as the base folds in.
        let spec = shell.hardware();
        let rig = self
            .rig
            .get(member.id)
            .copied()
            .unwrap_or(PartPose::IDENTITY);
        let axis = rig
            .direction(vector(shell.direction([0., 1., 0.])))
            .normalized();
        let center = rig.point(vector(shell.center()));
        let height = f64::from(spec.height);
        let length = height - f64::from(fold.axial);
        let plane = 0.5 * height - length * spec.split_station(fold.radial());
        let station = |point: Vec3| (point - center).dot(axis);
        let socket = station(j.socket);
        let toward = socket.signum();
        // Anchors are baked from f32 poses. A fitting on the cut
        // within those rounding errors has no unique owner.
        let tolerance = 8. * f64::from(f32::EPSILON) * (1. + height + center.len());
        // A second attachment on this side would have to cross the
        // partition too. Never duplicate its feed or bypass a weld.
        if socket.abs() < 0.25 * height
            || (socket - plane) * toward <= tolerance
            || stack.joints.iter().any(|k| {
                k.id != j.id
                    && (k.child == slot || k.parent == slot)
                    && (station(k.anchor(slot)) - plane) * toward >= -tolerance
            })
        {
            return None;
        }
        let fore = cuts.masks[0].contains(slot) == (toward > 0.);
        if shell.part.tank() && !stack.walls.rows.is_empty() {
            let halves = [fore, !fore].map(|upper| {
                let section = if upper {
                    ShellSection::Fore
                } else {
                    ShellSection::Aft
                };
                let mut panel = super::weld::Panel::torn_tank(shell, PartCrush { section, ..fold });
                panel.reframe(rig);
                panel
            });
            let delta = stack.tear_bearing_delta(&self.pose, &cuts.masks[0], slot, halves);
            cuts.energy = (cuts.energy + delta).max(0.);
        }
        cuts.masks[0].insert(slot);
        cuts.shared.insert(slot);
        cuts.lost.remove(member.id);

        // The material across the original socket is still continuous.
        // Seat it at this pose and spend its old spring energy in the
        // tear, so the same deformation cannot break it on the next tick.
        let at = |i: usize| {
            let m = stack.members[i];
            self.pose[m.id].shifted(j.socket - m.center)
        };
        let [parent, child] = load.slots;
        let pose = at(child) - at(parent);
        let h = &mut self.history[j.id];
        h.seam = pose;
        h.wall = Deflection::default();
        h.elastic = 0.;
        self.damage[j.id] = 0.;
        for stack in std::sync::Arc::make_mut(&mut self.stacks) {
            if let Some(seam) = stack.joints.iter_mut().find(|k| k.id == j.id) {
                seam.reseated = true;
            }
        }
        let section = if fore {
            ShellSection::Fore
        } else {
            ShellSection::Aft
        };
        let share = section.dry_share(spec);
        self.set_dry_mass(member.id, share * member.dry);
        Some(Tear {
            slot,
            id: member.id,
            fore,
            share,
        })
    }

    /// A failed mount may still be held by extra seams. Split fuel
    /// circuits before projecting the connected components into bodies.
    /// Only the original fittings can carry propellant.
    pub fn feed_paths(&self, row: usize) -> Option<impl Iterator<Item = (usize, usize)> + '_> {
        let stack = &self.stacks[row];
        stack
            .joints
            .iter()
            .any(|j| j.id >= self.pose.len())
            .then(|| {
                stack
                    .joints
                    .iter()
                    .filter(|j| j.id < self.pose.len() && self.damage[j.id] < 1.)
                    .map(|j| (stack.members[j.parent].id, stack.members[j.child].id))
            })
    }

    pub fn cut_feeds(&self, report: &mut Report, row: usize) {
        if let Some(paths) = self.feed_paths(row) {
            report.routing.restrict(paths);
        }
    }

    /// Compact each reachable stage after the outgoing bodies have been
    /// reconstructed. The root has no attachment and always survives.
    pub fn detach_failed(&mut self, report: &mut Report, row: usize, cuts: &Release) -> usize {
        let lost = &cuts.lost;
        report.routing.detach(lost);
        report.pad = None;
        let groups = std::sync::Arc::make_mut(&mut report.groups);
        groups.truncate(row + 1);
        let stacks = std::sync::Arc::make_mut(&mut self.stacks);
        stacks.truncate(row + 1);
        let mut previous = 0;
        for (stack, group) in stacks.iter_mut().zip(groups) {
            let mut next = vec![None; stack.members.len()];
            let mut slot = 0;
            let mut kept = 0;
            group.instances.retain(|_| {
                let keep = !lost.contains(stack.members[slot].id);
                if keep {
                    next[slot] = Some(kept);
                    kept += 1;
                }
                slot += 1;
                keep
            });
            group.count = kept - previous;
            previous = kept;
            group.size = Default::default();
            Instance::refit_exposure(&mut group.instances);
            for v in group.instances.iter_mut().rev() {
                let (top, bottom) = v.depth_bounds();
                group.size.axial = group.size.axial.max(bottom);
                group.size.overhang = group.size.overhang.max(-top);
            }
            stack.joints.retain_mut(|j| {
                let (Some(parent), Some(child)) = (next[j.parent], next[j.child]) else {
                    return false;
                };
                j.child = child;
                j.parent = parent;
                self.damage[j.id] < 1.
            });
            stack.members.retain(|m| !lost.contains(m.id));
            stack.walls = Walls::from_parts(&group.instances);
            stack.walls.reframe(&stack.members, &self.rig);
            stack.reconnect();
            stack.dry = Moments::default();
            for member in &stack.members {
                stack.dry.add(member, member.dry);
            }
        }
        self.scratch.resize(
            Self::workspace(stacks, self.damage.len(), self.pose.len()),
            0.,
        );
        lost.len()
    }

    /// Stage-local child, stage-local parent and persistent *member*
    /// ID. A secondary seam never creates another physical part.
    pub fn attachments(&self, row: usize) -> impl Iterator<Item = (usize, usize, usize)> + '_ {
        let stack = &self.stacks[row];
        stack
            .joints
            .iter()
            .map(|j| (j.child, j.parent, stack.members[j.child].id))
    }

    /// Anchors in the undeformed assembly. Keep each end of a strut on
    /// its own member, including when the spanning tree reverses an edge.
    pub(crate) fn thermal_paths(
        &self,
        row: usize,
    ) -> impl Iterator<Item = ([usize; 2], [Vec3; 2], usize)> + '_ {
        let stack = &self.stacks[row];
        stack.joints.iter().map(|j| {
            let slots = [j.child, j.parent];
            (slots, slots.map(|i| j.anchor(i)), stack.members[j.child].id)
        })
    }
}

#[cfg(test)]
#[path = "ladder.rs"]
mod ladder;

#[cfg(test)]
#[path = "skin_loads.rs"]
mod skin_loads;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::RAIL_DEPTH;
    use crate::craft::{Placement, Source};

    #[test]
    fn excess_impact_work_is_local_paid_once_and_shared_with_braces() {
        let craft = Craft::decode(include_str!("../examples/wren-trainer.craft")).unwrap();
        let report = craft.check();
        let mut frame = Structure::new(&craft, &report);
        let mut pending = vec![Impact::default(); report.instances().len()];
        let mut stress = Stress::default();

        // Overrunning the tyre is insufficient until the contact actually
        // pays for the fitting. Even then, leave its opposite number alone.
        let slot = 10;
        let cost = 480_000. * 0.02;
        frame.absorb_mount_work(0, &mut stress, &[(slot, cost)], &mut pending);
        assert_eq!(frame.damage[slot], 0.);
        pending[slot].joules = cost * 0.5;
        frame.absorb_mount_work(0, &mut stress, &[(slot, cost)], &mut pending);
        assert!((frame.damage[slot] - 0.5).abs() < 1e-12);
        assert_eq!(pending[slot].joules, 0.);
        assert_eq!(frame.damage[11], 0.);
        assert_eq!(stress.pulse_loss, cost * 0.5);
        pending[slot].joules = cost * 2.;
        frame.absorb_mount_work(0, &mut stress, &[(slot, cost)], &mut pending);
        assert_eq!(frame.damage[slot], 1.);
        assert_eq!(frame.damage[11], 0.);
        assert!((pending[slot].joules - 1.5 * cost).abs() < 1e-7);
        assert!((stress.pulse_loss - cost).abs() < 1e-7);
        assert_eq!(frame.failed_release(0).components(), &[Slots::one(slot)]);

        // The braced wing's direct fitting and strut both resist failure.
        let slot = 4;
        let incident: Vec<_> = frame.stacks[0]
            .joints
            .iter()
            .filter(|j| j.child == slot || j.parent == slot)
            .copied()
            .collect();
        assert_eq!(incident.len(), 2);
        assert!(incident.iter().any(|j| j.strut_length > 0.));
        let budget = incident
            .iter()
            .map(|j| j.limits.fracture / j.inv_force)
            .sum::<f64>();
        pending[slot].joules = budget;
        frame.absorb_mount_work(0, &mut stress, &[(slot, 0.25 * budget)], &mut pending);
        for j in &incident {
            assert!((frame.damage[j.id] - 0.25).abs() < 1e-12);
        }
        assert!((pending[slot].joules - 0.75 * budget).abs() < 1e-7);
    }

    #[test]
    fn a_failed_mount_is_not_charged_twice_on_simultaneous_impacts() {
        let mut c = Craft::empty();
        c.insert(Part::WrenCabin, 0).unwrap();
        c.insert(Part::WrenProp, 0).unwrap();
        for slots in [[0, 1], [1, 0]] {
            let mut frame = Structure::new(&c, &c.check());
            let joint = frame.stacks[0].joints[0];
            assert!(joint.continuous);
            let cost = 2. * (joint.limits.fracture + joint.mount_crush) / joint.inv_force;
            let mut stress = Stress::default();
            let mut pending = [Impact {
                joules: cost,
                ..Default::default()
            }; 2];
            frame.absorb_mount_work(
                0,
                &mut stress,
                &slots.map(|slot| (slot, cost)),
                &mut pending,
            );
            assert_eq!(stress.damage, 1.);
            assert_eq!(stress.pulse_loss, cost);
            assert_eq!(pending[0].joules, cost * 0.5);
            assert_eq!(pending[1].joules, cost * 0.5);
        }
    }

    #[test]
    fn torn_wheels_share_the_new_impulse_once_about_a_common_origin() {
        let c = Craft::decode(include_str!("../examples/wren-trainer.craft")).unwrap();
        let report = c.check();
        let stages = report.stages().unwrap();
        let fuel = &stages[0].loads;
        let frame = Structure::new(&c, &report);
        let stack = &frame.stacks[0];
        let origin = Vec3::new(1.9, -2.7, 3.5);
        let at = |slot: usize| {
            stack.members[slot].center + Vec3::new(0.003, 0.005 * slot as f64, -0.018)
        };
        let total = |loads: &[Loads]| {
            let mut sum = Loads::default();
            for (slot, load) in loads.iter().enumerate() {
                sum.force = sum.force + load.force;
                sum.torque = sum.torque + load.torque + (at(slot) - origin).cross(load.force);
            }
            sum
        };
        // A single loss, simultaneous opposite-side losses, and the same
        // pair visited in reverse order. The nose stays connected.
        for slots in [&[10][..], &[10, 11], &[11, 10]] {
            let mut frame = frame.clone();
            let mut stress = Stress::default();
            let mut pending = vec![
                Impact {
                    force: Vec3::new(-17., 32., -14.),
                    torque: Vec3::new(2., -4., -5.),
                    joules: 71.,
                };
                fuel.len()
            ];
            let mut loads = vec![Loads::default(); fuel.len()];
            loads[9].force = Vec3::new(200., 450., -720.);
            let mut overloads = Vec::new();
            for &slot in slots {
                let sign = if slot == 10 { 1. } else { -1. };
                loads[slot].force = Vec3::new(110. * sign, -3200., -8900.);
                loads[slot].torque = Vec3::new(142., -400., 19. * sign);
                pending[slot].joules += 28000.;
                overloads.push((slot, 28000.));
            }
            let prior = pending.clone();
            let before = total(&loads);
            let detached = frame.absorb_mount_work(0, &mut stress, &overloads, &mut pending);
            assert_eq!(detached.len(), slots.len());
            frame.split_mount_impulse(0, fuel, &detached, at, &mut loads, &mut pending);
            let after = total(&loads);
            assert!((before.force - after.force).len() < 1e-8);
            assert!((before.torque - after.torque).len() < 1e-8);
            assert_eq!(loads[9].force, Vec3::new(200., 450., -720.));
            assert!(loads[1].force.len() > 6000.);
            for (p, old) in pending.iter().zip(&prior) {
                assert_eq!(p.force, old.force);
                assert_eq!(p.torque, old.torque);
                assert!(p.joules >= 71.);
            }
            let work = pending.iter().map(|p| p.joules).sum::<f64>() + stress.pulse_loss;
            assert!((work - prior.iter().map(|p| p.joules).sum::<f64>()).abs() < 1e-7);
            let again = frame.absorb_mount_work(0, &mut stress, &overloads, &mut pending);
            assert!(again.is_empty());
            assert!((stress.pulse_loss - slots.len() as f64 * 9600.).abs() < 1e-8);
        }
    }

    #[test]
    fn propeller_tractor_relief_matches_displaced_and_tilted_flight_mass() {
        use crate::airframe::Airframe;
        for part in [Part::WrenProp, Part::WrenProp180] {
            let mut c = Craft::empty();
            c.insert(Part::WrenCabin, 0).unwrap();
            c.insert(part, 0).unwrap();
            c.set_pose(
                0,
                crate::craft::Pose {
                    offset: [35, 48, -12],
                    rotation: [9, 17, -12],
                },
            )
            .unwrap();
            let report = c.check();
            let frame = Structure::new(&c, &report);
            let stack = &frame.stacks[0];
            let air = Airframe::new(&report);
            let props = air.properties(&report.stages().unwrap());
            let (center, own) = air.member_mass_frame(0, 0);
            let node = stack.members[0];
            assert!((node.center - center).len() < 1e-12);
            assert!((stack.joints[0].limits.lever - 0.65).abs() < 1e-6);
            // Radius on the 0.47–0.76 m band at the measured mass station.
            let station = if part == Part::WrenProp {
                0.74208253
            } else {
                0.73235515
            };
            let bore = 0.495 + (station - 0.47) * 0.085 / 0.29;
            assert!((node.inv_force / node.inv_moment - bore).abs() < 1e-6);
            // Uniform acceleration at both mass centres cannot bend the seam
            // or spin the assembly, even with an asymmetric engine mount.
            let gravity = Vec3::new(1., -9., 2.);
            let mut loads = stack
                .members
                .iter()
                .map(|m| Loads {
                    force: gravity * m.dry,
                    torque: Vec3::ZERO,
                })
                .collect::<Vec<_>>();
            let relief = stack.balance(&[0.; 2], Vec3::ZERO, &mut loads);
            assert!((relief.center - props.center).len() < 1e-12);
            assert!(relief.alpha.len() < 1e-12);
            assert!(loads.iter().all(|l| l.force.len() + l.torque.len() < 1e-10));
            for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
                assert!((node.own.apply(axis) - own.apply(axis)).len() < 1e-12);
                assert!(
                    (relief.inverse.apply(props.inertia.body.apply(axis)) - axis).len() < 1e-12
                );
            }
        }
        let mut c = Craft::empty();
        c.insert(Part::CaravanTurboprop, 0).unwrap();
        let v = c.check().instances()[0];
        let motor = Member::bake(0, v);
        assert_eq!(motor.center, vector(v.center()));
        assert_eq!(
            motor.own,
            Tensor::cylinder(Vec3::Y, f64::from(v.width()) * 0.5, f64::from(v.height()))
        );
    }

    #[test]
    fn t04_torn_member_preserves_socket_motion_across_all_stage_rows() {
        let craft = Craft::decode("KSP7 0 AaBaEaBaDa").unwrap();
        let report = craft.check();
        let mut frame = Structure::new(&craft, &report);
        let last = frame.stacks.len() - 1;
        assert!(last > 0);
        let id = frame.stacks[last].members[1].id;
        let rotation = PartPose::new(
            Vec3::ZERO,
            Deflection {
                translation: Vec3::new(1., -3., 0.5),
                rotation: Vec3::Z * 2.,
            },
        );
        frame.reposition_branch(&Slots::all(frame.pose.len()), rotation);
        frame.pose[id] = Deflection {
            translation: Vec3::X * 0.04,
            rotation: Vec3::Z * 0.03,
        };
        frame.rates.resize(frame.pose.len(), Deflection::default());
        frame.rates[id] = Deflection {
            translation: Vec3::Y * 2.,
            rotation: Vec3::Z * 3.,
        };
        let origin = frame.stacks[last].members[1].center;
        let socket = frame.stacks[last]
            .joints
            .iter()
            .find(|j| j.child == 1)
            .unwrap()
            .socket;
        let travel = frame.pose[id].at(socket - origin);
        let velocity = frame.rate_at(last, 1, socket);
        for _ in 0..2 {
            for (row, group) in report.groups.iter().enumerate() {
                let mut folds = vec![PartCrush::default(); group.instances.len()];
                let slot = frame.stacks[row]
                    .members
                    .iter()
                    .position(|p| p.id == id)
                    .unwrap();
                folds[slot].section = ShellSection::Fore;
                frame.fit_torn_sections(row, last, &group.instances, &folds);
                let member = frame.stacks[row].members[slot];
                let shift = rotation
                    .direction(Vec3::Y * (f64::from(group.instances[slot].height()) * 0.25));
                assert!((member.center - origin - shift).len() < 1e-8);
            }
            let at = frame.stacks[last].members[1].center;
            assert!((frame.pose[id].at(socket - at) - travel).len() < 1e-12);
            assert!((frame.rate_at(last, 1, socket) - velocity).len() < 1e-12);
        }
        // Stage separation pops a live inventory but keeps the baked
        // row. A later dent must use the new active row for the twist.
        let row = last - 1;
        let parts = &report.groups[row].instances;
        let mut folds = vec![PartCrush::default(); parts.len()];
        folds[1] = PartCrush {
            section: ShellSection::Fore,
            axial: 0.08,
            inset: [0.002, -0.003],
            ..PartCrush::default()
        };
        let previous = frame.stacks[row].members[1].center;
        frame.fit_torn_sections(row, row, parts, &folds);
        let at = frame.stacks[row].members[1].center;
        assert!((at - previous).len() > 0.01);
        assert!((frame.pose[id].at(socket - at) - travel).len() < 1e-12);
        assert!((frame.rate_at(row, 1, socket) - velocity).len() < 1e-12);
    }

    #[test]
    fn t04_torn_member_uses_the_same_mass_frame_as_flight() {
        use crate::airframe::Airframe;
        let mut max_center = 0_f64;
        let mut max_own = 0_f64;
        for code in [
            "KSP7 0 Ba",
            "KSP15 0 Ba[1.25:0.2:1.7:M]",
            "KSP15 0 Ba[0.2:1.25:1.7:M]",
            "KSP15 0 Ia[1.25:0.2:1.7:M]",
        ] {
            let craft = Craft::decode(code).unwrap();
            let report = craft.check();
            let parts = report.instances();
            let v = parts[0];
            let spec = v.hardware();
            let axis = vector(v.direction([0., 1., 0.])).normalized();
            let right = vector(v.direction([1., 0., 0.])).normalized();
            for section in [ShellSection::Fore, ShellSection::Aft] {
                let mut frame = Structure::new(&craft, &report);
                frame.set_dry_mass(0, spec.dry * section.dry_share(spec));
                let mut air = Airframe::new(&report);
                // First divide an undented shell, then shorten and dent
                // it. Repeating the same wear must leave the fit unchanged.
                for crush in [false, true, true] {
                    let fold = PartCrush {
                        section,
                        axial: if crush { 0.08 } else { 0. },
                        inset: if crush { [0.002, -0.003] } else { [0.; 2] },
                        ..PartCrush::default()
                    };
                    frame.fit_torn_sections(0, 0, parts, &[fold]);
                    let at = vector(v.center())
                        + fold.side_offset(right, axis)
                        + axis * fold.axial_offset(spec);
                    air.reshape(0, 0, spec, fold);
                    air.reposition_fitted(0, 0, at, axis, right, || Some((spec, fold)));
                    let (center, own) = air.member_mass_frame(0, 0);
                    let stack = &frame.stacks[0];
                    let p = stack.members[0];
                    let relief = stack.balance(&[50.], Vec3::ZERO, &mut []);
                    max_center = max_center
                        .max((p.center - center).len())
                        .max((relief.center - center).len());
                    for v in [Vec3::X, Vec3::Y, Vec3::Z] {
                        max_own = max_own.max((p.own.apply(v) - own.apply(v)).len());
                    }
                }
            }
        }
        println!("largest centre error {max_center:e} m, unit inertia error {max_own:e} m²");
        assert!(max_center < 1e-10 && max_own < 1e-10);
    }

    #[test]
    fn t04_contact_pulses_match_at_replay_boundaries() {
        // Both of these intervals actually occurred during four-ship
        // replay. Native expm1 differed by one bit on Arm and Intel.
        for (dt, expected) in [
            (0.000520833333334636, 0x3f95_1cd6_6396_f045),
            (0.0003093876531039541, 0x3f89_3058_a5ed_b4f9),
        ] {
            assert_eq!(pulse_fraction(dt).to_bits(), expected);
        }

        for dt in [0., 1e-15, RESPONSE_STEP, LARGE_FRAME_STEP, 1. / 60., 1.]
            .into_iter()
            .chain((1..=4096).map(|i| i as f64 / 4096.))
        {
            let q = pulse_fraction(dt);
            let reference = -(-dt / PULSE_TIME).exp_m1();
            assert!((0.0..=1.0).contains(&q));
            assert!((q - reference).abs() <= 5. * f64::EPSILON * q, "{dt}: {q}");
            // Splitting a strike must spend the same impulse in total.
            let early = pulse_fraction(dt * 0.25);
            let late = pulse_fraction(dt * 0.75);
            let split = early + (1. - early) * late;
            assert!((split - q).abs() <= 6. * f64::EPSILON * q);
        }
    }

    #[test]
    fn t04_tapered_tear_uses_the_half_volume_plane_for_side_fittings() {
        // From the narrow end a 1.70 m frustum with these diameters
        // has its centroid at 1.199291 m and half its volume at
        // 1.284679 m. The jet socket is at 1.28 or 1.30 m.
        let whole = PartCrush::default();
        let dent = PartCrush {
            inset: [0.025, 0.],
            ..whole
        };
        let short = PartCrush {
            axial: 0.02,
            ..whole
        };
        let torn = PartCrush {
            section: ShellSection::Fore,
            ..whole
        };
        for reverse in [false, true] {
            for rotated in [false, true] {
                // Compress the surviving shell until the cut runs
                // through the jet socket, within the baked pose precision.
                let on_cut = PartCrush {
                    axial: if reverse { 0.062_711_01 } else { 0.006_192_066 },
                    ..whole
                };
                for (cm, fold, allowed) in [
                    (43, whole, true),
                    (45, whole, false),
                    (45, dent, true),
                    (43, short, reverse),
                    (if reverse { 45 } else { 43 }, on_cut, false),
                    (43, torn, false),
                ] {
                    let (code, failed) = if reverse {
                        (
                            format!("KSP15 0 BaBa[1.25:0.2:1.7:M] 1,90,-{cm},1,0,0,Ja"),
                            1,
                        )
                    } else {
                        (
                            format!("KSP15 0 AaBa[0.2:1.25:1.7:M]Da 1,90,{cm},1,0,0,Ja"),
                            2,
                        )
                    };
                    let craft = Craft::decode(&code).unwrap();
                    let report = craft.check();
                    let mut frame = Structure::new(&craft, &report);
                    let parts = &report.groups[0].instances;
                    if rotated {
                        let step = PartPose::new(
                            Vec3::ZERO,
                            Deflection {
                                translation: Vec3::new(-1., 3., 2.),
                                rotation: Vec3::Z * 2.,
                            },
                        );
                        frame.reposition_branch(&Slots::all(parts.len()), step);
                    }
                    // Give only the wide collar a transverse load. The
                    // smaller section of the tapered wall must lose first.
                    let joint = frame.stacks[0]
                        .joints
                        .iter()
                        .find(|j| j.child == failed)
                        .unwrap();
                    let load = Loads {
                        force: Vec3::Z * 1e7,
                        ..Default::default()
                    };
                    frame.history[joint.id].seam = joint.flexibility.displacement(load) * -1.;
                    frame.damage[joint.id] = 1.;
                    let [_, a, b] = joint.sections_squared(load, &frame.stacks[0].members);
                    let reaction = frame.reactions(0).find(|r| r.damage >= 1.).unwrap();
                    assert_eq!(if a >= b { joint.parent } else { joint.child }, 1);
                    assert!(reaction.wall_ratio > reaction.fitting_ratio);
                    let mut cut = frame.failed_release(0);
                    let before = cut.masks[0].clone();
                    let tear = frame.split_wall(0, &mut cut, parts, |slot| {
                        assert_eq!(slot, 1);
                        fold
                    });
                    assert_eq!(tear.is_some(), allowed, "{code} {rotated} {fold:?}");
                    if let Some(tear) = tear {
                        assert_eq!(tear.slot, 1);
                        assert!(tear.fore);
                        assert!(cut.shared.contains(1) && !cut.lost.contains(1));
                        assert_eq!(cut.masks[0].contains(parts.len() - 1), reverse);
                        assert_eq!(frame.damage[failed], 0.);
                    } else {
                        assert!(cut.shared.is_empty());
                        assert_eq!(cut.masks[0], before);
                        assert_eq!(frame.damage[failed], 1.);
                    }
                }
            }
        }
    }

    #[test]
    fn full_bore_mounts_carry_rated_thrust_but_a_narrow_neck_can_yield() {
        // Diameter (m) and vacuum thrust (N). Use the whole motor force
        // as a conservative bound for a straight, freely accelerating stack.
        for (diameter, thrust) in [(1.25, 1e6), (2.5, 1.5e6), (3.75, 4e6)] {
            let (fitting, wall) = yield_forces(diameter * 0.5, true);
            assert!(thrust < fitting && fitting < wall);
        }
        assert!(yield_forces(0.625 * 0.5, true).0 < 1.5e6);
        assert_eq!(yield_forces(1.25, false).0, 750_000.);
    }

    #[test]
    fn saturn_fins_and_interstages_survive_manual_pitch_until_staged() {
        use crate::flight::Flight;

        let mut ascent = Flight::try_new(&Craft::lunar()).unwrap();
        ascent.set_autopilot(true);
        ascent.launch();
        ascent.step_to(65.);

        // A one-second pitch input followed by rate damping near max Q.
        // The tank-side patch used to fail just after releasing the key.
        let mut turn = ascent.clone();
        turn.set_throttle(1.);
        turn.set_sas(true);
        turn.steer(1., 0., 0.);
        turn.step_to(66.);
        turn.steer(0., 0., 0.);
        turn.step_to(67.);
        let air = turn.air_data().unwrap();
        assert!(air.pressure > 30_000. && air.incidence.to_degrees() > 7.);
        turn.step_to(75.);
        assert_eq!(turn.last_break, None);
        assert_eq!(turn.parts_lost, 0);
        assert_eq!(turn.stress.damage, 0.);
        assert!(turn.impact_damage().iter().all(|&d| d == 0) && !turn.leaking());

        // Repeat late in the guided first burn, when full gimbal puts
        // the most bending load through the S-II ring and transition.
        ascent.step_to(150.);
        ascent.set_throttle(1.);
        ascent.set_sas(true);
        ascent.steer(1., 0., 0.);
        ascent.step_to(150.5);
        assert!(ascent.under_thrust() && ascent.stress.utilization < 1.);
        ascent.steer(0., 0., 0.);
        ascent.step_to(151.);
        eprintln!(
            "{:.2}° at {:.1} kPa at T+67 s, {:.1}% of yield at T+151 s.",
            air.incidence.to_degrees(),
            air.pressure / 1000.,
            ascent.stress.utilization * 100.
        );
        assert_eq!(ascent.last_break, None);
        assert_eq!(ascent.stress.damage, 0.);
        assert_eq!(ascent.stages().len(), 4);
        assert!(ascent.stage());
        let booster = ascent.debris()[0].instances();
        assert_eq!(booster.iter().filter(|v| v.wing.is_some()).count(), 4);
        assert!(ascent.stage());
        assert_eq!(ascent.stages().len(), 2);
    }

    #[test]
    fn saturn_tumble_near_400_m_s_damages_the_stack_even_after_cutoff() {
        use crate::flight::{Flight, Fracture};

        let mut powered = Flight::try_new(&Craft::lunar()).unwrap();
        powered.set_autopilot(true);
        powered.launch();
        powered.step_to(65.);
        powered.set_throttle(1.);
        powered.set_sas(true);
        powered.steer(1., 0., 0.);
        powered.step_to(68.);
        assert_eq!(powered.parts_lost, 0);
        let mut coast = powered.clone();

        // Pitch alone shares the load between the two diagonal fin pairs.
        // Require damage on the first broadside pass, before a second turn
        // can overload the interstage.
        powered.step_to(69.);
        let air = powered.air_data().unwrap();
        assert!((380.0..420.).contains(&air.speed) && air.pressure > 28_000.);
        assert!(air.incidence.to_degrees() > 60.);
        let parts = &powered.display_group().instances;
        let damage = powered
            .attachment_loads()
            .filter(|j| parts[j.slots[1]].wing.is_some())
            .map(|j| j.damage)
            .fold(0_f64, f64::max);
        eprintln!(
            "{:.1} m/s, {:.1} kPa, {:.1}° incidence, {:.1}% fin damage",
            air.speed,
            air.pressure / 1000.,
            air.incidence.to_degrees(),
            damage * 100.
        );
        assert!(damage > 0.25);
        powered.step_to(70.);
        assert!(
            powered
                .debris()
                .iter()
                .any(|d| d.instances().iter().any(|v| v.wing.is_some()))
        );
        assert_eq!(powered.stages().len(), 4);

        // Cutting thrust and releasing pitch cannot unload a tumbling
        // stack quickly enough to save the S-II ring and transition.
        coast.steer(0., 0., 0.);
        coast.set_throttle(0.);
        coast.step_to(75.);
        eprintln!(
            "Powered lost {}, coasting lost {} ({:?})",
            powered.parts_lost, coast.parts_lost, coast.last_break
        );
        assert_eq!(coast.last_break, Some(Fracture::Detached(Part::SIITaper)));
    }

    #[test]
    fn stack_separator_reinforces_both_mated_faces_and_stiffens_the_ring() {
        let ratings = |width, pct| {
            let craft = Craft::decode(&format!("KSP21 0 0 Fa~0305a[{width}:20:{pct}]Fa")).unwrap();
            let report = craft.check();
            let couple = Loads {
                torque: Vec3::Z * 10_000.,
                ..Default::default()
            };
            joints(&craft, &report)
                .into_iter()
                .map(|joint| {
                    let (fitting, wall) = yield_forces(joint.limits.lever, false);
                    (
                        joint.inv_force.recip() / fitting,
                        joint.wall_scale.sqrt().recip() / wall,
                        joint.shell.displacement(couple).rotation.z,
                    )
                })
                .collect::<Vec<_>>()
        };
        let stock = ratings(2.5, 100);
        assert_eq!(stock.len(), 2);
        for (i, (fitting, wall, tilt)) in ratings(2.5, 175).into_iter().enumerate() {
            assert!((fitting - 1.75).abs() < 1e-12 && (wall - 1.75).abs() < 1e-12);
            assert!(tilt < stock[i].2);
        }
        // Both sockets are too small for the enlarged ring's reinforcement.
        for (fitting, wall, _) in ratings(3., 175) {
            assert!((fitting - 1.).abs() < 1e-12 && (wall - 1.).abs() < 1e-12);
        }
    }

    #[test]
    fn stack_separator_carries_five_times_the_axial_compression() {
        for percent in [50, 100, 200] {
            let craft = Craft::decode(&format!("KSP21 0 0 Fa~0305a[2.5:20:{percent}]Fa")).unwrap();
            let report = craft.check();
            let frame = Structure::new(&craft, &report);
            let stack = frame.stacks.last().unwrap();
            assert_eq!(stack.joints.len(), 2);
            for mut joint in stack.joints.iter().copied() {
                let (fitting, wall) = yield_forces(joint.limits.lever, false);
                let strength = f64::from(percent) / 100.;
                let ratio = |j: &Joint, force| {
                    let load = Loads {
                        force,
                        torque: Vec3::ZERO,
                    };
                    j.ratios_squared(j.installed_load(load), &stack.members)
                        .map(f64::sqrt)
                };
                let reference = [1., fitting / wall];
                for (actual, expected) in ratio(&joint, joint.normal * (fitting * strength))
                    .into_iter()
                    .zip(reference)
                {
                    assert!((actual - expected).abs() < 1e-12);
                }
                let compression = joint.normal * (-5. * fitting * strength);
                for (actual, expected) in ratio(&joint, compression).into_iter().zip(reference) {
                    assert!((actual - expected).abs() < 1e-12);
                }
                let shear = Vec3::X * fitting * strength;
                assert!((ratio(&joint, shear)[0] - 3_f64.sqrt()).abs() < 1e-12);
                let installed = ratio(&joint, compression);
                joint.reversed = true;
                assert_eq!(ratio(&joint, compression * -1.), installed);
            }
        }
    }

    #[test]
    fn saturn_ring_reinforcement_requires_a_full_width_socket() {
        let mut craft = Craft::empty();
        for part in [Part::SIVB, Part::SIICollar, Part::Core] {
            craft.insert(part, craft.stack_len()).unwrap();
        }
        let order = joints(&craft, &craft.check());
        let rating = |child| {
            let j = order.iter().find(|j| j.child == child).unwrap();
            let (fitting, wall) = yield_forces(j.limits.lever, false);
            (
                j.inv_force.recip() / fitting,
                j.wall_scale.sqrt().recip() / wall,
            )
        };
        let (fitting, wall) = rating(1);
        assert!(fitting > 1. && wall > 1.);
        let (fitting, wall) = rating(2);
        assert!((fitting - 1.).abs() < 1e-12 && (wall - 1.).abs() < 1e-12);
    }

    #[test]
    #[ignore = "requires ASTRAL_KSP_PARTS with the KSP 1.12 base catalogue"]
    fn installed_mainsail_survives_ascent_but_overloads_an_undersized_tank() {
        use crate::flight::Flight;

        // Mk1, FL-T800, Terrier, TD-12, C7, X200-32, Mainsail.
        let mut craft = Craft::decode("KSP7 0 ~AD22a~2271a~4172a~506Ca~6CABa~7FBCa~AD07a").unwrap();
        let preview = craft.ignition_loads();
        let mount = preview.joints.iter().find(|j| j.slots == [5, 6]).unwrap();
        assert!((mount.fitting_ratio - 0.413).abs() < 0.001);
        assert!(preview.first.is_none());
        let mut flight = Flight::try_new(&craft).unwrap();
        flight.set_autopilot(true);
        flight.launch();
        let mut peak = 0_f64;
        for _ in 0..180 * 60 {
            flight.step(1. / 60.);
            peak = peak.max(flight.stress.utilization);
            assert_eq!(flight.last_break, None);
            assert_eq!(flight.stress.damage, 0.);
            if flight.stages().len() == 1 {
                break;
            }
        }
        assert!(peak > 0. && peak < 1.);
        assert_eq!(flight.stages().len(), 1);
        assert!(flight.altitude() > 10_000.);
        eprintln!(
            "First stage at {:.2} s, peak {:.1}% of yield",
            flight.time,
            100. * peak
        );

        // Place a 0.625 m Oscar-B between the tank and the same motor.
        craft.insert(Part::from_code(0xFB50).unwrap(), 6).unwrap();
        assert_eq!(craft.ignition_loads().first.unwrap().loss, Loss::Jam);
        let mut flight = Flight::try_new(&craft).unwrap();
        flight.launch();
        for _ in 0..30 {
            flight.step(1. / 60.);
        }
        assert!(flight.jammed(7));
        assert!(!flight.under_thrust());
    }

    #[test]
    fn t03_bending_follows_the_local_bore_across_an_adapter() {
        let mut craft = Craft::empty();
        for part in [Part::Core, Part::Adapter, Part::Core] {
            craft.insert(part, craft.stack_len()).unwrap();
        }
        let frame = Structure::new(&craft, &craft.check());
        let stack = &frame.stacks[0];
        let seam = |i| stack.joints.iter().find(|j| j.child == i).unwrap();
        let narrow = seam(1);
        let wide = seam(2);
        let moment = Loads {
            torque: Vec3::X * 1e6,
            ..Default::default()
        };
        // With a pure couple both sides carry the same moment.
        // The centre of the taper must fall between the two seams.
        let [top, first, middle] = narrow.sections_squared(moment, &stack.members);
        let [bottom, taper, last] = wide.sections_squared(moment, &stack.members);
        assert!(top > middle && middle > bottom);
        assert_eq!(middle, taper);
        assert_eq!(first, bottom);
        assert_eq!(last, bottom);
        let ratio = f64::from(Part::Core.spec().width) / f64::from(Part::Tank.spec().width);
        assert!((top / bottom - ratio.powi(4)).abs() < 1e-10);
    }

    #[test]
    fn t03_sleeve_shortens_under_pressure_and_tears_in_tension() {
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        craft.insert(Part::Main, 1).unwrap();
        let report = craft.check();
        let stages = report.stages().unwrap();
        let mut frame = Structure::new(&craft, &report);
        let stack = &frame.stacks[0];
        let mut joint = stack.joints[0];
        let compression = Deflection {
            translation: Vec3::Y * 0.05,
            ..Default::default()
        };
        let axial = Loads {
            force: Vec3::Y * 1e6,
            ..Default::default()
        };
        let [seam, wall] = joint.ratios_squared(axial, &stack.members);
        assert_eq!(seam, wall);
        let shear = Deflection {
            translation: Vec3::X * 0.18,
            ..Default::default()
        };
        assert!(joint.ruptured(shear));
        for sign in [1., -1.] {
            assert!(!joint.ruptured(compression * (3.6 * sign)));
            assert!(joint.ruptured(compression * -sign));
            joint.reversed = true;
        }
        // Release five centimetres of stored compression without any
        // further external work. The fold must account for the energy.
        let start = 0.5 * compression.work(stack.springs[0].k.load(compression));
        frame.pose[1] = compression;
        let (s, _) = frame.respond(
            &stages,
            Vec3::ZERO,
            &[Loads::default(); 2],
            &mut [Impact::default(); 2],
            RESPONSE_STEP.into(),
            |_, _| {},
        );
        let end = s.elastic_energy + s.vibration_energy + s.damping_loss + s.plastic_energy;
        assert!(
            s.damage < 1. && s.plastic_energy > 0. && (end - start).abs() < 1e-6,
            "{s:?} {start} {end}"
        );
    }

    #[test]
    fn t03_frame_gauge_trades_mass_for_wall_stiffness_and_strength() {
        let solve = |gauges: [u8; 2]| {
            let mut craft = Craft::empty();
            for (i, frame_pct) in gauges.into_iter().enumerate() {
                let part = Part::DoveLfFuselage;
                craft.insert(part, i).unwrap();
                let mut config = craft.config(i).unwrap();
                let mut t = config.tank_shape(part).unwrap();
                t.frame_pct = frame_pct;
                t.height_um = 4_000_000;
                config.tank = Some(t);
                craft.set_config(i, config).unwrap();
            }
            let report = craft.check();
            let frame = Structure::new(&craft, &report);
            let stack = &frame.stacks[0];
            let j = stack.joints[0];
            let couple = Loads {
                torque: Vec3::Z * 100_000.,
                ..Default::default()
            };
            let tilt = j.shell.displacement(couple).rotation.z;
            let load = j.sections_squared(couple, &stack.members);
            (
                report.mass,
                report.instances()[0].hardware().fuel,
                tilt,
                load,
            )
        };
        let thin = solve([50, 50]);
        let stock = solve([100, 100]);
        let thick = solve([200, 200]);
        assert!(thin.0 < stock.0 && stock.0 < thick.0);
        assert_eq!(thin.1, thick.1);
        assert!((thin.2 / stock.2 - 2.).abs() < 1e-12);
        assert!((thick.2 / stock.2 - 0.5).abs() < 1e-12);
        for i in 0..3 {
            assert!((thin.3[i] / thick.3[i] - 16.).abs() < 1e-10);
        }
        let mixed = solve([200, 50]);
        assert_eq!(mixed.3[0], thin.3[0]);
        assert!((mixed.2 - 0.5 * (thin.2 + thick.2)).abs() < 1e-12);
    }

    #[test]
    fn t03_authored_flex_scales_each_half_of_a_loaded_stack() {
        let mut craft = Craft::empty();
        craft.insert(Part::TestTank, 0).unwrap();
        craft.insert(Part::Tank, 1).unwrap();
        let report = craft.check();
        let mut frame = Structure::new(&craft, &report);
        let torque = 100_000.;
        let mut loads = [Loads::default(); 2];
        loads[0].torque = Vec3::Z * -torque;
        loads[1].torque = Vec3::Z * torque;
        let stress = frame.update(&report.stages().unwrap(), Vec3::ZERO, &mut loads, 0.);
        // Pure moment. Add L/EI for each half and the unchanged socket
        // rotation. The test tank has 1.5 times the usual compliance.
        let tank = Part::Tank.spec();
        let r = f64::from(tank.width) / 2.;
        // Use the assembled f32 center measured from the two-metre seam.
        let span = -f64::from(report.instances()[1].center()[1]) - 2.;
        let angle = torque
            * (1.5 / 825e6
                + span * f64::from(tank.flex) / (825e6 * r.powi(3))
                + 2. / (1.8e9 * r.min(1.).powi(3)));
        let turn =
            frame.deflection(0, 1).unwrap().rotation - frame.deflection(0, 0).unwrap().rotation;
        assert!((turn.z - angle).abs() < 1e-12);
        assert!((stress.elastic_energy - 0.5 * torque * angle).abs() < 1e-8);
    }

    #[test]
    fn free_fall_local_force_and_spin_on_a_draining_pair() {
        let mut craft = Craft::empty();
        craft.insert(Part::Tank, 0).unwrap();
        craft.insert(Part::Tank, 1).unwrap();
        let report = craft.check();
        let mut stages = report.stages().unwrap();
        let mut frame = Structure::new(&craft, &report);
        // T03 two-mass reference, a 1 kg pod atop a 1 kg + 2 kg tank.
        let stacks = std::sync::Arc::make_mut(&mut frame.stacks);
        let stack = stacks.pop().unwrap();
        let mut parts = stack.members;
        parts[0].dry = 1.;
        parts[0].pod = true;
        parts[1].dry = 1.;
        let spacing = parts[0].center.y - parts[1].center.y;
        stacks.push(Stack::bake(parts, stack.joints));
        for (upper, lower, reaction) in [
            (0., 2., 12.),
            (0., 1., 32. / 3.),
            (0., 0., 8.),
            (2., 0., 4.),
        ] {
            stages[0].loads[0] = upper;
            stages[0].loads[1] = lower;
            let mut loads = [Loads::default(); 2];
            loads[0].force = Vec3::X * (4. * (1. + upper));
            loads[1].force = Vec3::X * (4. * (1. + lower));
            frame.update(&stages, Vec3::ZERO, &mut loads, 0.1);
            assert!(loads[1].force.len() < 1e-9 && loads[1].torque.len() < 1e-9);
            loads.fill(Loads::default());
            loads[0].force = Vec3::Y * 16.;
            frame.update(&stages, Vec3::ZERO, &mut loads, 0.1);
            assert!((loads[1].force.y + reaction).abs() < 1e-9);
            let reported = frame.reactions(0).next().unwrap();
            assert!((reported.force.y + reaction).abs() < 1e-9);
            assert!(reported.torque.len() < 1e-9);
            loads.fill(Loads::default());
            let spin = frame.update(&stages, Vec3::Z * 2., &mut loads, 0.1);
            let radius = spacing * (1. + lower) / (2. + upper + lower);
            assert!((spin.cabin_g * crate::flight::G0 - 4. * radius).abs() < 1e-9);
            let tension = 4. * spacing * (1. + upper) * (1. + lower) / (2. + upper + lower);
            assert!((loads[1].force.y + tension).abs() < 1e-9);
        }
    }

    #[test]
    fn off_axis_loads_leave_no_fictitious_root_support() {
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        let index = craft.attach(Part::Tank, 0, 45, 0, 1).unwrap();
        let (craft, _) = craft
            .placed(
                Source::New(Part::Tank),
                Placement::Node { index, top: true },
                false,
            )
            .unwrap();
        let report = craft.check();
        let mut frame = Structure::new(&craft, &report);
        let mut loads = [Loads::default(); 3];
        // The attached tank is below the tip tank in the side column.
        loads[1].force = Vec3::X * 15.;
        loads[2].force = Vec3::X * -15.;
        let length = f64::from(Part::Tank.spec().height);
        loads[2].torque = Vec3::Z * (15. * length);
        let stages = report.stages().unwrap();
        frame.update(&stages, Vec3::ZERO, &mut loads, 0.1);
        assert!((loads[1].torque.z + 15. * length * 0.5).abs() < 1e-4);
        assert!(loads[2].torque.len() < 1e-4 && loads[2].force.len() < 1e-4);
        loads.fill(Loads::default());
        loads[1].force = Vec3::new(102., 2000., 13.);
        let stress = frame.update(&stages, Vec3::new(0.2, 0.3, 0.4), &mut loads, 0.1);
        assert!(loads[0].torque.len() < 1e-8 && loads[0].force.len() < 1e-8);
        assert!(stress.flex > 0. && stress.elastic_energy > 0.);
        let (mut translation, mut rotation) = (Vec3::ZERO, Vec3::ZERO);
        for (i, m) in frame.stacks[0].members.iter().enumerate() {
            let kg = m.dry + stages[0].loads[i];
            let twist = frame.deflection(0, i).unwrap();
            translation = translation + twist.translation * kg;
            rotation =
                rotation + (m.center.cross(twist.translation) + m.own.apply(twist.rotation)) * kg;
        }
        assert!(translation.len() < 1e-12 && rotation.len() < 1e-12);
        loads.fill(Loads::default());
        let unloaded = frame.update(&stages, Vec3::ZERO, &mut loads, 5.);
        assert_eq!((unloaded.elastic_energy, unloaded.flex), (0., 0.));
    }

    #[test]
    fn a_weld_carries_load_after_the_wall_fitting_and_feed_line_break() {
        let mut craft = Craft::decode("KSP7 0 BaBaDa 0,90,0,1,0,0,BaBa|1,4").unwrap();
        for i in 0..2 {
            let mut config = craft.config(i).unwrap();
            config.fuel = 0;
            config.oxidizer = 0;
            craft.set_config(i, config).unwrap();
        }
        let mut report = craft.check();
        let mut frame = Structure::new(&craft, &report);
        let mut stages = report.stages().unwrap();
        assert!(stages[0].outputs[2] > 0.);
        // A single square. Every side has a three-link bypass,
        // whereas the motor below is a structural dead end.
        let mut redundant = 0;
        for (i, load) in frame.reactions(0).enumerate() {
            if load.slots.contains(&2) {
                assert!(frame.alternate_path(0, i).is_none());
                continue;
            }
            let path = frame.alternate_path(0, i).unwrap();
            let mut odd = Slots::new();
            let mut links = 0;
            for edge in path {
                assert!(!edge.slots.iter().all(|slot| load.slots.contains(slot)));
                for slot in edge.slots {
                    odd.toggle(slot);
                }
                links += 1;
            }
            assert_eq!(links, 3);
            assert_eq!(odd, load.slots.into_iter().collect::<Slots>());
            redundant += 1;
        }
        assert_eq!(redundant, 4);
        let mut loads = [Loads::default(); 5];
        loads[4].force = Vec3::Y * 10_000.;
        let mut reload = loads;
        frame.update(&stages, Vec3::ZERO, &mut loads, 0.1);
        assert!(frame.history[5].elastic > 0.);
        frame.damage[3] = 1.;
        let cuts = frame.failed_release(0);
        assert!(cuts.components().is_empty());
        frame.cut_feeds(&mut report, 0);
        assert_eq!(frame.detach_failed(&mut report, 0, &cuts), 0);
        assert!((0..frame.reactions(0).len()).all(|i| frame.alternate_path(0, i).is_none()));
        report.routing.update(0, &mut stages[0]);
        assert_eq!(stages[0].outputs[2], 0.);
        assert!(stages[0].loads[3] > 0. && stages[0].loads[4] > 0.);
        let stress = frame.update(&stages, Vec3::ZERO, &mut reload, 0.1);
        assert!(stress.damage == 0. && frame.history[5].elastic > 0.);
        frame.damage[5] = 1.;
        let cuts = frame.failed_release(0);
        assert_eq!(cuts.components(), &[0b11000]);
        assert_eq!(frame.detach_failed(&mut report, 0, &cuts), 2);
        assert_eq!(report.instances().len(), 3);
    }

    #[test]
    fn wall_joints_match_the_installed_seats_after_mirroring_and_rotation() {
        fn check(c: &Craft, part: Part, copies: usize, gap: f64) {
            let report = c.check();
            let parts = report.instances();
            let mut seen = 0;
            for joint in joints(c, &report) {
                let child = parts[joint.child];
                if child.part != part || joint.strut_length > 0. {
                    continue;
                }
                seen += 1;
                // Derive both quantities from the installed copy. Rails
                // sit flush. The barrel leaves 1 cm behind fixed gear.
                let normal = vector(child.direction([0., 0., 1.]));
                let seat = vector(child.wall_seat()) - normal * gap;
                assert!((joint.socket - seat).len() < 2e-5, "{joint:?}, {seat:?}");
                assert!((joint.normal - normal).len() < 2e-5);
            }
            assert_eq!(seen, copies);
        }

        let stock = Craft::decode(include_str!("../examples/wren-trainer.craft")).unwrap();
        check(&stock, Part::CaravanGear, 3, 0.01);
        for degrees in [37, 157, 203, 323] {
            let mut center = Craft::empty();
            center.insert(Part::Core, 0).unwrap();
            center.rotate(0, false).unwrap();
            center.tilt(0, [9, -12, 17]).unwrap();
            let (mut pair, rail) = center
                .placed(
                    Source::New(Part::Radial),
                    Placement::Mirror {
                        host: 0,
                        degrees,
                        offset: 13,
                    },
                    false,
                )
                .unwrap();
            check(&pair, Part::Radial, 2, 0.);
            let original = pair.clone();
            let left = degrees % 180 > 90;
            pair.rotate(rail, left).unwrap();
            check(&pair, Part::Radial, 2, 0.);
            pair.rotate(rail, !left).unwrap();
            assert_eq!(pair, original);
            check(&pair.split_ring(rail).unwrap().0, Part::Radial, 2, 0.);
            for copies in [2, 3, 4] {
                let mut radial = center.clone();
                radial.attach(Part::Radial, 0, degrees, 13, copies).unwrap();
                check(&radial, Part::Radial, copies as usize, 0.);
            }
        }

        let mut c = Craft::empty();
        c.insert(Part::Core, 0).unwrap();
        let (mut c, tank) = c
            .placed(
                Source::New(Part::Tank),
                Placement::Mirror {
                    host: 0,
                    degrees: 65,
                    offset: 0,
                },
                false,
            )
            .unwrap();
        c.attach(Part::Radial, tank, 30, 0, 2).unwrap();
        c.tilt(tank, [7, 16, -9]).unwrap();
        check(&c, Part::Radial, 2, 0.);
    }

    #[test]
    fn wall_joints_and_mounted_hardware_follow_a_sloped_rail() {
        let mut craft = Craft::empty();
        craft.insert(Part::Capsule, 0).unwrap();
        let rail = craft.attach(Part::Radial, 0, 90, 0, 2).unwrap();
        craft.mount(Part::SideChute, rail).unwrap();
        let report = craft.check();
        let parts = report.instances();
        let order = joints(&craft, &report);
        for slot in [1, 3] {
            let joint = order.iter().find(|j| j.child == slot).unwrap();
            let rail = parts[slot];
            let chute = parts[slot + 1];
            assert!(
                (joint.socket - vector(rail.point([0., -0.8, -RAIL_DEPTH * 0.5]))).len() < 1e-5
            );
            let face = vector(rail.point([0., -0.8, RAIL_DEPTH * 0.5]));
            assert!((face - vector(chute.point([0., -0.36, -0.175]))).len() < 1e-5);
            assert!((joint.normal - vector(chute.direction([0., 0., 1.]))).len() < 1e-5);
            assert!(joint.normal.y > 0.33);
        }
    }

    #[test]
    fn nested_radial_cuts_carry_the_correct_physical_children() {
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        let inner = craft.attach(Part::Radial, 0, 90, 0, 2).unwrap();
        let tank = craft.mount(Part::Tank, inner).unwrap();
        let outer = craft.attach(Part::Radial, tank, 30, 10, 2).unwrap();
        craft.mount(Part::Booster, outer).unwrap();
        let craft = craft
            .insert_stage(1)
            .unwrap()
            .assign_stage(inner, 1)
            .unwrap();
        let report = craft.check();
        let frame = Structure::new(&craft, &report);
        let joints = &frame.stacks[2].joints;
        for (rail, host) in [(5, 2), (7, 4)] {
            let order = |slot| joints.iter().position(|j| j.child == slot).unwrap();
            assert!(order(rail) < order(host));
            let j = joints[order(rail)];
            assert_eq!(j.parent, host);
            let v = report.instances()[rail];
            let wall = v.point([0., -v.part.spec().height * 0.5, -RAIL_DEPTH * 0.5]);
            assert!((j.socket - vector(wall)).len() < 1e-5);
        }
        // The outboard rail has a later release event. Each inner rail
        // separates with the tank, outer rail and motor on its own side.
        assert_eq!(
            frame.stage_release(2).components(),
            [0b1100110, 0b110011000]
        );
    }

    #[test]
    fn large_frame_partitions_preserve_high_slots_and_independent_actuators() {
        let craft = Craft::decode(&format!("KSP7 0 {}", "Ba".repeat(258))).unwrap();
        let mut report = craft.check();
        let mut frame = Structure::new(&craft, &report);
        let mut loads = vec![Loads::default(); 258];
        loads[257].force = Vec3::Y;
        let stress = frame.update(&report.stages().unwrap(), Vec3::ZERO, &mut loads, 0.);
        assert!(stress.utilization > 0. && stress.damage == 0.);
        frame.jammed.insert(257);
        frame.damage[65] = 1.;
        let cuts = frame.failed_release(0);
        assert_eq!(cuts.components(), &[(65..258).collect::<Slots>()]);
        let tail = frame.component(0, &cuts.components()[0]);
        assert!(tail.jammed(0, 192));
        assert!(!tail.jammed(0, 0));
        assert_eq!(frame.detach_failed(&mut report, 0, &cuts), 193);
        assert_eq!(report.instances().len(), 65);
        assert!(!frame.jammed(0, 1));
        assert!(report.instances()[64].exposed);

        // A simultaneous loss of all seams needs one distinct component
        // per released member, even with more than 255 releases.
        let mut whole = Structure::new(&craft, &craft.check());
        whole.damage.fill(1.);
        let cuts = whole.failed_release(0);
        assert_eq!(cuts.components().len(), 257);
        for (i, slots) in cuts.components().iter().enumerate() {
            assert_eq!(slots, &Slots::one(i + 1));
        }
    }

    #[test]
    fn bypass_can_cross_more_than_one_word_of_tree_edges() {
        let stack = "Ba".repeat(68);
        let craft = Craft::decode(&format!("KSP7 0 {stack} 0,90,0,1,0,0,{stack}|67,135")).unwrap();
        let report = craft.check();
        let mut frame = Structure::new(&craft, &report);
        // The last weld closes a loop around both columns of 68 tanks.
        assert_eq!(frame.alternate_path(0, 135).unwrap().count(), 135);
        assert_eq!(frame.alternate_path(0, 128).unwrap().count(), 135);
        frame.damage[68] = 1.;
        assert!(frame.failed_release(0).components().is_empty());
        frame.damage[136] = 1.;
        assert_eq!(
            frame.failed_release(0).components(),
            &[(68..136).collect::<Slots>()]
        );
    }

    #[test]
    fn nested_cuts_split_physical_copies_before_and_after_compaction() {
        // Both rails and the stack separator fire together. Move this
        // same event to first ignition to exercise the optional pad tree.
        let craft = Craft::default().assign_stage(4, 1).unwrap();
        let pad = craft.remove_stage(2).unwrap();
        let launch = Structure::new(&pad, &pad.check()).stage_release(2);
        let masks = launch.components();
        // The four steering fins belong to the core. Each fixed fin leaves
        // with its own booster, even if the rail also breaks at the motor.
        let core = 0xf0 | (0xf << 12);
        let first = 0x300 | (1 << 16);
        let second = 0xc00 | (1 << 17);
        assert_eq!(masks, [core, first, second]);

        let mut report = craft.check();
        let mut frame = Structure::new(&craft, &report);
        // The first rail and its booster both break before separation.
        frame.damage[8] = 1.;
        frame.damage[9] = 1.;
        let cuts = frame.failed_release(2);
        assert_eq!(cuts.components(), [1 << 8, (1 << 9) | (1 << 16)]);
        assert_eq!(frame.detach_failed(&mut report, 2, &cuts), 3);
        // The second pair now occupies slots 8 and 9, keeping IDs 10 and 11.
        let stage = frame.stage_release(2);
        assert_eq!(stage.components(), [0xf0 | (0xf << 10), 0x300 | (1 << 14)]);
        assert_eq!(stage.lost, core | second);
    }

    #[test]
    fn contact_pulses_cannot_spend_more_than_their_resolved_energy() {
        let craft = Craft::decode("KSP7 0 BaDaEaFaHa").unwrap();
        let report = craft.check();
        let stages = report.stages().unwrap();
        for budget in [0., 0.01, 500.] {
            let mut frame = Structure::new(&craft, &report);
            let mut pulse = [Impact::default(); 5];
            pulse[4].force = Vec3::X * 1500.;
            pulse[4].joules = budget;
            let (s, elapsed) = frame.respond(
                &stages,
                Vec3::ZERO,
                &[Loads::default(); 5],
                &mut pulse,
                (0.003).into(),
                |_, _| {},
            );
            assert_eq!(elapsed, 0.003);
            let spent = s.vibration_energy + s.elastic_energy + s.damping_loss;
            let balance = spent + pulse[4].joules + s.pulse_loss;
            eprintln!(
                "pulse {budget:.3} J gave {spent:.8} J to frame, {:.8} J left, {:.8} J dissipated",
                pulse[4].joules, s.pulse_loss
            );
            assert!((spent - s.pulse_work).abs() < 1e-7 && (balance - budget).abs() < 1e-7);
            if budget < 1. {
                assert_eq!(pulse[4].joules, 0.);
            } else {
                assert!(spent > 0.01 && pulse[4].joules > 0.);
            }
        }
    }

    #[test]
    fn a_tilted_stage_keeps_its_attitude_while_unloaded() {
        let craft = Craft::decode("KSP7 0 BaDaEaFaHa").unwrap();
        let report = craft.check();
        let mut stages = report.stages().unwrap();
        let mut frame = Structure::new(&craft, &report);
        stages.pop();
        let tilt = Deflection {
            translation: Vec3::Z * 0.012,
            rotation: Vec3::X * 0.004,
        };
        for p in &frame.stacks[0].members {
            frame.pose[p.id] = tilt.shifted(p.center);
        }
        frame.rates.clone_from(&frame.pose);
        let before = frame.pose.clone();
        let stress = frame.retained(&stages);
        assert!(stress.vibration_energy < 1e-23 && stress.flex < 1e-14);
        let mut loads = [Loads::default(); 2];
        let (response, _) = frame.respond(
            &stages,
            Vec3::ZERO,
            &loads,
            &mut [Impact::default(); 2],
            (0.015).into(),
            |_, _| {},
        );
        assert!(response.elastic_energy + response.vibration_energy < 1e-20);
        let unchanged = |frame: &Structure| {
            for (a, b) in frame.pose.iter().zip(&before) {
                assert!((a.translation - b.translation).len() < 1e-13);
                assert!((a.rotation - b.rotation).len() < 1e-13);
            }
        };
        unchanged(&frame);
        frame.update(&stages, Vec3::ZERO, &mut loads, 0.02);
        unchanged(&frame);
        frame.unloaded(&stages);
        unchanged(&frame);
    }

    #[test]
    fn damage_stays_on_each_physical_joint_across_release() {
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        craft.insert(Part::Main, 1).unwrap();
        let rail = craft.attach(Part::Radial, 0, 0, 0, 2).unwrap();
        craft.mount(Part::Booster, rail).unwrap();
        let report = craft.check();
        let mut stages = report.stages().unwrap();
        let mut frame = Structure::new(&craft, &report);
        // Equal and opposite loads isolate one booster on its rail.
        let mut loads = [Loads::default(); 6];
        loads[3].force = Vec3::Z * 960_000.;
        loads[2].force = Vec3::Z * -960_000.;
        let hot = frame.update(&stages, Vec3::ZERO, &mut loads, 0.035);
        assert_eq!(hot.part, Some(Part::Booster));
        assert!((hot.damage - 0.1).abs() < 1e-6 && frame.damage[5] == 0.);
        loads.fill(Loads::default());
        let coast = frame.update(&stages, Vec3::ZERO, &mut loads, 12.);
        assert_eq!(
            (coast.utilization, coast.damage, coast.part),
            (0., hot.damage, None)
        );
        loads[1].force = Vec3::Y * 3_625_000.;
        loads[0].force = Vec3::Y * -3_625_000.;
        let mut reload = loads;
        frame.update(&stages, Vec3::ZERO, &mut loads, 0.0175);
        stages.pop();
        assert!((frame.damage(&stages) - 0.05).abs() < 1e-6);
        let failed = frame.update(&stages, Vec3::ZERO, &mut reload, 0.34);
        assert_eq!((failed.damage, failed.part), (1., Some(Part::Main)));
    }
}
