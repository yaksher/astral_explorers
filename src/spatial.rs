//! One perspective camera for the editor, flight scene, mesh and picking.
//! Coordinates in this module are metres relative to a nearby surface point
//! in the bay, or the craft's base in flight. Only local transforms reach Metal.
use crate::{
    draw::{Canvas, Rect, handle::Perspective},
    vehicle::{self, Brace, Mesh, Vertex},
};
use astral_explorers::{
    craft::{Craft, Group, Instance, Part, Profile, Report, Spec, StackSize},
    flight::{self, Body, Debris, Flight, Gear, PartCrush, Status, Vec3},
};
use std::f32::consts::TAU;
#[path = "canopy.rs"]
mod canopy;
#[path = "crew_scene.rs"]
mod crew_scene;
#[path = "effects.rs"]
mod effects;
#[path = "fairing_scene.rs"]
mod fairing_scene;
#[path = "heat_view.rs"]
mod heat_view;
#[path = "rotor_fx.rs"]
mod rotor_fx;
pub(crate) use effects::Effects;
#[path = "editor_pick.rs"]
mod editor_pick;
#[path = "flight_camera.rs"]
mod flight_camera;
#[path = "flight_pick.rs"]
mod flight_pick;
pub(crate) use flight_camera::{FlightCamera, Follow, SuitAxes};
#[path = "observer.rs"]
mod observer;
pub(crate) use observer::free_scene;
#[path = "spaceport.rs"]
mod spaceport;
pub(crate) use spaceport::SpaceportCamera;
#[path = "stand_mesh.rs"]
mod stand_mesh;
#[path = "strut_clearance.rs"]
mod strut_clearance;
pub(crate) use strut_clearance::StrutHit;
#[path = "track_view.rs"]
mod track_view;
pub(crate) use track_view::TrackCamera;
#[path = "visibility.rs"]
mod visibility;

pub use astral_explorers::render::Draw as DebrisDraw;

#[derive(Default)]
struct DebrisMesh {
    instances: Vec<Instance>,
    separate_legs: bool,
    struts: Vec<Brace>,
    damage: Vec<u8>,
    folds: Vec<PartCrush>,
    first: u32,
    count: u32,
    draw: Option<usize>,
}

impl DebrisMesh {
    fn matches(&self, d: &Debris) -> bool {
        // A valve closing at burnout changes only the exhaust packets.
        self.instances.len() == d.instances().len()
            && self.instances.iter().zip(d.instances()).all(|(a, b)| {
                a.same_assembly_geometry(Instance {
                    firing: a.firing,
                    ..*b
                })
            })
            && self.damage == d.impact_damage()
            && self.folds == d.part_crush()
            && self.struts.iter().copied().eq(d.struts())
    }
}

#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum SiteView {
    #[default]
    None,
    Overview {
        runway: bool,
    },
    Flyby {
        runway: bool,
    },
}

#[derive(Clone, Copy, Default, PartialEq)]
struct Configuration {
    assembly: bool,
    deployed: bool,
    deck: bool,
    site: SiteView,
    cockpit: Option<usize>,
    eva: bool,
}

impl Configuration {
    fn bay(deployed: bool) -> Self {
        Self {
            assembly: true,
            deployed,
            deck: true,
            site: SiteView::None,
            ..Self::default()
        }
    }
}

#[derive(Default)]
pub struct Model {
    track: Option<vehicle::rover::Parts>,
    pub mesh: Mesh,
    pub active_count: usize,
    buildings: std::ops::Range<u32>,
    canopy: std::ops::Range<u32>,
    petals: fairing_scene::Panels,
    rig: Option<vehicle::yaktoron::Rig>,
    pub(crate) pilot_skin: vehicle::yaktoron::Skin,
    friendship_window: bool,
    debris: Vec<DebrisMesh>,
    peers: Vec<Debris>,
    pub draws: Vec<DebrisDraw>,
    entry_wakes: Vec<astral_explorers::render::Effect>,
    rotors: rotor_fx::Exposures,
    // Pose blocks for the pilot followed by visible fragments. Keep
    // offsets rather than raw pointers as this buffer can grow on release.
    pub flex: Vec<[f32; 8]>,
    pub active_flex: usize,
    pub revision: u64,
    instances: Vec<Instance>,
    separate_legs: bool,
    struts: Vec<Brace>,
    pub strut_shafts: Vec<vehicle::Shaft>,
    strut_hits: std::cell::OnceCell<Vec<Option<StrutHit>>>,
    launch_stands: Option<stand_mesh::Plan>,
    planned_stands: Option<stand_mesh::Plan>,
    stand_bounds: std::cell::OnceCell<Option<stand_mesh::Bounds>>,
    damage: Vec<u8>,
    folds: Vec<PartCrush>,
    pick_count: usize,
    pilot_drive_heads: std::ops::Range<usize>,
    // Procedural hardware triangles remain authoritative when stock art is drawn.
    pick_indices: Vec<u32>,
    detached_indices: Vec<u32>,
    configuration: Configuration,
    last_pick: Option<(Vec3, Vec3, Option<usize>)>,
    editor_pick: std::cell::RefCell<editor_pick::Index>,
    assembly_mesh: vehicle::AssemblyCache,
}

struct PosedHull<'a> {
    vertices: &'a [Vertex],
    indices: &'a [u32],
    flex: &'a [[f32; 8]],
    fins: [f32; 4],
}

fn vector([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x.into(), y.into(), z.into())
}

impl PosedHull<'_> {
    // Apply the hinge motion and member pose in the order of vehicleVertex.
    fn point(&self, index: u32) -> Vec3 {
        let i = index as usize;
        let v = &self.vertices[i];
        let mut p = vector(v.pos);
        if v.part & (1 << 27) != 0 {
            let station = ((v.part >> 25) & 3) as usize;
            let hinge = &self.vertices[station];
            let pivot = vector(hinge.pos);
            p = pivot + (p - pivot).rotated(vector(hinge.normal), self.fins[station].into());
        }
        if v.part & (1 << 22) != 0
            && self
                .flex
                .get(1 + v.slot as usize)
                .is_some_and(|pose| pose[7] as u32 & 1 != 0)
        {
            let hinge = i - ((v.part >> 8) & 255) as usize;
            let radial = vector(self.vertices[hinge].normal);
            let up = vector(self.vertices[hinge + 1].normal);
            let [sin, cos, radius, depth, ..] = self.flex[0].map(f64::from);
            if v.part & (1 << 23) != 0 {
                // The sole translates without rotating with its strut.
                p = p + radial * radius + up * depth;
            } else {
                let pivot = vector(self.vertices[hinge].pos);
                let axis = up.cross(radial).normalized();
                let delta = p - pivot;
                p = pivot
                    + delta * cos
                    + axis.cross(delta) * sin
                    + axis * (axis.dot(delta) * (1. - cos));
            }
        }
        self.vertex_point(v, p)
    }

    fn vertex_point(&self, v: &Vertex, p: Vec3) -> Vec3 {
        if matches!(v.part, 0x40000000 | 0x40000001) {
            return p;
        }
        let bell = (v.part & (vehicle::GIMBAL - 1)) as usize;
        let slot = if v.part & vehicle::GIMBAL != 0 && bell + 1 < self.flex.len() {
            bell
        } else {
            v.slot as usize
        };
        self.member_point(slot, p)
    }

    fn member_point(&self, slot: usize, p: Vec3) -> Vec3 {
        self.flex
            .get(1 + slot)
            .map_or(p, |&pose| posed_point(pose, p))
    }
}

fn posed_point([x, y, z, w, dx, dy, dz, _]: [f32; 8], p: Vec3) -> Vec3 {
    let u = vector([x, y, z]);
    let offset = vector([dx, dy, dz]);
    p + u.cross(u.cross(p) + p * f64::from(w)) * 2. + offset
}

/// One mounted hinge transform for the mesh, picking and editor traces.
pub(crate) fn wheel_pose(
    base: flight::PartPose,
    instance: &Instance,
    gear: Gear,
) -> flight::PartPose {
    if !instance.part.retractable_wheel() || gear == Gear::Deployed {
        return base;
    }
    let t = instance.transform();
    flight::gear::WheelLink::new(instance.part.spec()).pose(
        base,
        vector(t.center()),
        vector(t.direction([1., 0., 0.])).normalized(),
        vector(t.direction([0., 1., 0.])).normalized(),
        gear.wheel_angle(),
    )
}

/// A pose block starts with the single-ring leg stroke, the windward
/// ablation vector in hull space and the member count.
/// Poses store a quaternion, translation and effects tag. Tag bit zero
/// enables moving gear. The fraction holds uniform incandescence and
/// a .5 burn flag. Append sparse heat fields after all auxiliary poses.
fn append_poses(
    buffer: &mut Vec<[f32; 8]>,
    poses: &[flight::PartPose],
    instances: &[Instance],
    (gears, separate_legs): (flight::gear::GearView<'_>, bool),
    ablation: [f32; 3],
    read: impl Fn(usize) -> Option<flight::PartHeat>,
    mut shaft: impl FnMut(usize, usize) -> Option<f64>,
) -> (u32, u32) {
    let first = buffer.len();
    let count = instances.len();
    let ring = if separate_legs {
        Gear::Missing
    } else if gears.mixed() {
        instances
            .iter()
            .position(|v| v.part.gear())
            .map_or(Gear::Missing, |i| gears.at(i))
    } else {
        gears.summary()
    };
    let shifted = matches!(ring, Gear::Travel(_) | Gear::Deployed);
    let wheel = |i: usize| {
        if instances[i].part.retractable_wheel() {
            gears.at(i)
        } else {
            Gear::Missing
        }
    };
    debug_assert!(poses.is_empty() || poses.len() == count);
    let encoded = |slot: usize| {
        let cell = read(slot).expect("visible member has no heat store");
        // Keep cold hulls pose-free. A binary scale leaves the scorch and
        // motion flags independent even at the hottest displayed temperature.
        let glow = (cell.kelvin as f32 - 800.).clamp(0., 11800.) / 32768.;
        let gear = f32::from(shifted && instances[slot].part.gear());
        gear + glow + if cell.damage >= 1. { 0.5 } else { 0. }
    };
    if !separate_legs
        && poses.is_empty()
        && ablation == [0.; 3]
        && (0..count).all(|i| {
            encoded(i) == 0.
                && (!instances[i].part.retractable_wheel() || wheel(i) == Gear::Deployed)
                && !vehicle::has_rotor(&instances[i])
        })
    {
        return (first as u32, 0);
    }
    let mut header = [0.; 8];
    if shifted {
        use flight::gear::{FOLDED_DEPTH, FOLDED_RADIUS};
        let leg = ring.pose();
        header[..4].copy_from_slice(&[
            leg.sin as f32,
            leg.cos as f32,
            (leg.radius - FOLDED_RADIUS) as f32,
            (FOLDED_DEPTH - leg.depth) as f32,
        ]);
    }
    header[4..7].copy_from_slice(&ablation);
    buffer.push(header);
    buffer.extend((0..count).map(|i| {
        let base = poses.get(i).copied().unwrap_or(flight::PartPose::IDENTITY);
        let mut floats = wheel_pose(base, &instances[i], wheel(i)).packed();
        floats[7] = encoded(i);
        floats
    }));
    if separate_legs {
        for (i, v) in instances.iter().enumerate().filter(|(_, v)| v.part.gear()) {
            let mount = poses.get(i).copied().unwrap_or(flight::PartPose::IDENTITY);
            let effects = buffer[first + 1 + i][7];
            append_legs(buffer, mount, v, gears.at(i), effects);
        }
    }
    // Rotors precede ailerons and bells in each hull's independent pose
    // block. Inherit heat even when a blade is displaced by frame flex.
    for (i, v) in instances
        .iter()
        .enumerate()
        .filter(|(_, v)| vehicle::has_rotor(v))
    {
        let mount = poses.get(i).copied().unwrap_or(flight::PartPose::IDENTITY);
        let t = v.transform();
        let vector = |[x, y, z]: [f32; 3]| Vec3::new(x.into(), y.into(), z.into());
        let prop = Spec::prop_installation(v.part.spec()).unwrap();
        let pivot = vector(t.point([0., -prop.depth, 0.]));
        let axis = vector(t.direction([0., 1., 0.])).normalized();
        let mut pose = mount
            .rotated_about(
                mount.point(pivot),
                mount.direction(axis),
                shaft(i, buffer.len()).unwrap_or(0.),
            )
            .packed();
        pose[7] = buffer[first + 1 + i][7];
        buffer.push(pose);
    }
    buffer[first][7] = (buffer.len() - first - 1) as f32;
    (first as u32, (buffer.len() - first) as u32)
}

/// Use the standard secondary-pose path for independent four-leg rings.
/// Both the shader and picking then see the same bearings under flex.
fn append_legs(
    buffer: &mut Vec<[f32; 8]>,
    mount: flight::PartPose,
    v: &Instance,
    gear: Gear,
    effects: f32,
) {
    use flight::gear::{HINGE_DEPTH, Linkage};
    let ring = Linkage::for_part(v.part);
    let pose = ring.place(gear.pose());
    let folded = ring.place(Gear::Stowed.pose());
    let angle = pose.sin.atan2(pose.cos);
    let t = v.transform();
    let up = mount
        .direction(vector(t.direction([0., 1., 0.])))
        .normalized();
    let center = mount.point(vector(t.point([0., -HINGE_DEPTH as f32, 0.])));
    for j in 0..4 {
        let (s, c) = (TAU * (j as f32 + 0.5) * 0.25).sin_cos();
        let radial = mount
            .direction(vector(t.direction([s, 0., c])))
            .normalized();
        let pivot = center + radial * ring.hinge;
        let shift = radial * (pose.radius - folded.radius) + up * (folded.depth - pose.depth);
        for fitting in [
            mount.rotated_about(pivot, up.cross(radial).normalized(), angle),
            mount.translated(shift),
        ] {
            let mut pose = fitting.packed();
            pose[7] = effects;
            buffer.push(pose);
        }
    }
}

fn assembly_art_eligible(instance: Instance) -> bool {
    let part = instance.part;
    match part.spec().profile {
        Profile::Module { radial: false } => !part.docking_port(),
        Profile::Module { radial: true } => part.spec().solar > 0. || part.spec().hub_nm > 0.,
        Profile::Tank { .. }
        | Profile::Separator
        | Profile::Nose { .. }
        | Profile::Adapter { .. } => true,
        _ => false,
    }
}

// Resolve eligibility per physical slot. A folding tank keeps its own
// exterior, and cannot change which artwork its neighbours use.
#[derive(Clone, Copy)]
struct HullArt<'a> {
    instances: &'a [Instance],
    damage: &'a [u8],
    folds: &'a [PartCrush],
    enabled: bool,
}

impl<'a> HullArt<'a> {
    fn new(
        instances: &'a [Instance],
        damage: &'a [u8],
        folds: &'a [PartCrush],
        site: SiteView,
    ) -> Self {
        Self {
            instances,
            damage,
            folds,
            enabled: !matches!(site, SiteView::Overview { .. }),
        }
    }

    fn detached(d: &'a Debris, site: SiteView) -> Self {
        Self::new(d.instances(), d.impact_damage(), d.part_crush(), site)
    }

    fn path(self, slot: usize, instance: Instance) -> Option<&'static std::path::Path> {
        let fold = self.folds.get(slot).copied().unwrap_or_default();
        let supported = if fold == PartCrush::default() {
            self.damage.get(slot).copied().unwrap_or(0) == 0
        } else {
            // A torn half has a cut rim and an open interior of its own.
            matches!(instance.part.spec().profile, Profile::Tank { .. })
                && fold.section == flight::ShellSection::Whole
        };
        if self.enabled && supported && assembly_art_eligible(instance) {
            crate::visual_art::assembly_model(instance.part)
        } else {
            None
        }
    }

    fn paths(self) -> impl Iterator<Item = &'static std::path::Path> + 'a {
        self.instances
            .iter()
            .enumerate()
            .filter_map(move |(i, &instance)| self.path(i, instance))
    }

    // The links are already bound to the physical triangles. Substitute
    // only the draw spans, charging all hulls to one vertex/index budget.
    fn append(self, mesh: &mut Mesh, original: &[u32], added: &mut [usize; 2]) {
        let first = mesh.indices.len();
        let mut start = 0;
        let mut pending = None;
        let mut mounts = Vec::new();
        while start < original.len() {
            let slot = mesh.vertices[original[start] as usize].slot;
            let mut end = start + 3;
            while end < original.len() && mesh.vertices[original[end] as usize].slot == slot {
                end += 3;
            }
            let i = slot as usize;
            let candidate = self.instances.get(i).and_then(|&instance| {
                let mut skin =
                    mesh.imports
                        .exterior(self.path(i, instance)?, slot, instance, added)?;
                if !self.folds.is_empty() {
                    skin.fit_damage(self.instances, self.folds, self.damage);
                }
                for (j, upper) in [(i.wrapping_sub(1), true), (i + 1, false)] {
                    if let Some(&mate) = self.instances.get(j)
                        && self.damage.get(j).copied().unwrap_or(0) == 0
                        && self.folds.get(j).copied().unwrap_or_default() == PartCrush::default()
                    {
                        skin.join_procedural(mate, upper);
                    }
                }
                if instance.part.spec().hub_nm > 0. {
                    mounts.push((slot, instance));
                }
                Some(skin)
            });
            if let Some(previous) = std::mem::replace(&mut pending, candidate) {
                previous.append(
                    pending.as_mut(),
                    &mut mesh.vertices,
                    &mut mesh.indices,
                    added,
                );
            }
            if pending.is_none() {
                mesh.indices.extend_from_slice(&original[start..end]);
            }
            start = end;
        }
        if let Some(last) = pending {
            last.append(None, &mut mesh.vertices, &mut mesh.indices, added);
        }
        vehicle::append_jet_mounts(mesh, first..mesh.indices.len(), self.instances);
        for (slot, instance) in mounts {
            vehicle::append_rover_mount(mesh, slot, instance);
        }
    }
}

// These private drawings supply mesh and pose data only. Physics and
// network snapshots still build complete passive images. A single rigid
// part has no struts or relative motion, so a translation alone can
// keep its local vertices, mass center, articulation and thermal stores.
fn translate_peer(image: &mut Debris, ship: &Flight) -> bool {
    let ([old], [part]) = (image.instances(), ship.display_group().instances.as_slice()) else {
        return false;
    };
    // Signed zeros survive in some camera-relative KFR poses.
    let bits = |v: Vec3| [v.x, v.y, v.z].map(f64::to_bits);
    let [right, nose, _] = image.basis();
    if ship.status != Status::Flying
        || part.part.gear()
        || image.gear() != ship.gear()
        || part.part.natural()
        || vehicle::has_rotor(part)
        || !old.same_assembly_geometry(*part)
        || !image.part_poses().is_empty()
        || !ship.part_poses().is_empty()
        || !image.part_crush().is_empty()
        || !ship.part_crush().is_empty()
        || image.impact_damage() != ship.impact_damage()
        || image.part_heat(0) != ship.part_heat(0)
        || image.mass() != ship.mass()
        || bits(image.center_of_mass()) != bits(ship.center_and_spin().0)
        || bits(right) != bits(ship.right())
        || bits(nose) != bits(ship.direction())
    {
        return false;
    }
    image.pos = ship.pos;
    image.vel = ship.vel;
    image.time = ship.time;
    image.body = ship.body;
    true
}

impl Model {
    /// Preview folding wheels after the bay has baked its landing-leg
    /// configuration. The wind tunnel has no frame flex or thermal effects.
    pub fn preview_wheels(&mut self, instances: &[Instance], gear: Gear) {
        if gear == Gear::Deployed {
            return;
        }
        for (i, instance) in instances.iter().enumerate() {
            if instance.part.retractable_wheel() {
                self.ensure_poses();
                let pose = wheel_pose(flight::PartPose::IDENTITY, instance, gear).packed();
                self.flex[i + 1][..7].copy_from_slice(&pose[..7]);
            }
        }
    }

    fn update<'a>(
        &mut self,
        instances: &[Instance],
        struts: impl IntoIterator<Item = Brace, IntoIter: Clone>,
        configuration: Configuration,
        (damage, folds): (&[u8], &[PartCrush]),
        debris: impl IntoIterator<Item = &'a Debris, IntoIter: Clone>,
    ) {
        let struts = struts.into_iter();
        let debris = debris.into_iter();
        let count = debris.clone().count();
        self.draws.clear();
        self.entry_wakes.clear();
        self.rotors.clear();
        self.flex.clear();
        self.active_flex = 0;
        let mut cached = self.configuration;
        if self.friendship_window
            || cached
                .cockpit
                .is_none_or(|slot| self.instances[slot].part == Part::Capsule)
        {
            // Glazing is drawn from its retained span in both EVA states.
            cached.eva = configuration.eva;
        }
        let stands = self.planned_stands.take();
        if self.track.take().is_none()
            && self.revision != 0
            && self.launch_stands == stands
            && cached == configuration
            && if configuration.assembly {
                self.instances.len() == instances.len()
                    && self
                        .instances
                        .iter()
                        .zip(instances)
                        .all(|(a, b)| a.same_assembly_geometry(*b))
            } else {
                self.instances == instances
            }
            && self.damage == damage
            && self.folds == folds
            && self.struts.iter().copied().eq(struts.clone())
            && self.debris.len() == count
            && self
                .debris
                .iter()
                .zip(debris.clone())
                .all(|(cached, d)| cached.matches(d))
        {
            return;
        }
        self.instances.clear();
        self.instances.extend_from_slice(instances);
        self.separate_legs = !configuration.assembly && vehicle::leg_pose_count(instances) != 0;
        self.struts.clear();
        self.struts.extend(struts);
        self.damage.clear();
        self.damage.extend_from_slice(damage);
        self.folds.clear();
        self.folds.extend_from_slice(folds);
        let Configuration {
            assembly,
            deployed,
            deck,
            site,
            cockpit,
            eva,
        } = configuration;
        self.configuration = configuration;
        self.last_pick = None;
        self.canopy = 0..0;
        self.petals.clear();
        self.rig = None;
        self.friendship_window = false;
        self.revision += 1;
        let primary = HullArt::new(instances, damage, folds, site);
        let mut added = [0; 2];
        self.mesh.imports.prepare_with_visuals(
            instances
                .iter()
                .chain(debris.clone().flat_map(|d| d.instances()))
                .map(|i| i.part.spec().model.as_ref()),
            primary.paths().chain(
                debris
                    .clone()
                    .flat_map(|d| HullArt::detached(d, site).paths()),
            ),
        );
        let has_visuals = self.mesh.imports.has_assembly_visuals();
        if assembly && damage.is_empty() && folds.is_empty() && cockpit.is_none() && !has_visuals {
            self.assembly_mesh
                .build(&mut self.mesh, instances, deployed);
        } else {
            self.assembly_mesh = vehicle::AssemblyCache::default();
            if assembly {
                vehicle::build(&mut self.mesh, instances, deployed, damage, folds, cockpit);
            } else {
                vehicle::build_flight(&mut self.mesh, instances, damage, folds, cockpit);
            }
        }
        // Pick only the hardware underneath links and the deck.
        self.pick_count = self.mesh.indices.len();
        self.strut_shafts.clear();
        self.strut_hits.take();
        for &brace in &self.struts {
            self.strut_shafts.push(vehicle::append_strut(
                &mut self.mesh,
                0..self.pick_count,
                brace,
            ));
        }
        self.pick_indices.clear();
        if has_visuals && primary.paths().next().is_some() {
            std::mem::swap(&mut self.mesh.indices, &mut self.pick_indices);
            primary.append(
                &mut self.mesh,
                &self.pick_indices[..self.pick_count],
                &mut added,
            );
            // Only the visible cabin needs an opening. Retain the
            // original pressure shell for picking and strut attachments.
            if let Some(slot) = cockpit {
                self.friendship_window =
                    vehicle::yaktoron::open_friendship(&mut self.mesh, instances[slot], slot);
            }
            self.mesh
                .indices
                .extend_from_slice(&self.pick_indices[self.pick_count..]);
            self.pick_indices.truncate(self.pick_count);
        } else {
            vehicle::append_jet_mounts(&mut self.mesh, 0..self.pick_count, instances);
        }
        let glazed =
            cockpit.filter(|&slot| self.friendship_window || instances[slot].part == Part::Capsule);
        vehicle::append_hatches(
            &mut self.mesh,
            instances,
            damage,
            folds,
            cockpit.filter(|_| eva),
            glazed,
        );
        let start = self.mesh.indices.len();
        if !assembly {
            vehicle::append_drive_heads(&mut self.mesh, instances);
        }
        self.pilot_drive_heads = start..self.mesh.indices.len();
        self.stand_bounds.take();
        self.launch_stands = stands;
        if let Some(plan) = &self.launch_stands {
            plan.append(&mut self.mesh, instances);
        }
        if deck {
            platform(&mut self.mesh);
        }
        // A surface camera uses the port as its primary model. In flight
        // the same geometry has an independent, planet-fixed pose.
        if let SiteView::Overview { runway } = site {
            vehicle::spaceport::append(&mut self.mesh, runway);
            self.pick_count = self.mesh.indices.len();
        }
        // Keep all released hulls resident, including those outside the
        // frustum. Only their poses and visible draw list change with motion.
        self.active_count = self.mesh.indices.len();
        let first = self.active_count as u32;
        if let SiteView::Flyby { runway } = site {
            vehicle::spaceport::append(&mut self.mesh, runway);
        }
        self.buildings = first..self.mesh.indices.len() as u32;
        self.debris.resize_with(count, DebrisMesh::default);
        let mut previous: Option<(&DebrisMesh, [usize; 2])> = None;
        for (cached, d) in self.debris.iter_mut().zip(debris) {
            cached.instances.clear();
            cached.instances.extend_from_slice(d.instances());
            cached.separate_legs = vehicle::leg_pose_count(d.instances()) != 0;
            cached.struts.clear();
            cached.struts.extend(d.struts());
            cached.damage.clear();
            cached.damage.extend_from_slice(d.impact_damage());
            cached.folds.clear();
            cached.folds.extend_from_slice(d.part_crush());
            // Reuse only consecutive spans. Charge the same skin budget
            // as the previous hull. Rejected skins still cannot fit, and
            // a partial fit needs a new span with the usual fallbacks.
            if let Some((last, cost)) = previous
                && last.matches(d)
                && self.mesh.imports.reserve_exterior(&mut added, cost)
            {
                cached.first = last.first;
                cached.count = last.count;
                continue;
            }
            let before = added;
            cached.first = self.mesh.indices.len() as u32;
            let end = vehicle::append_debris(
                &mut self.mesh,
                d.instances(),
                d.impact_damage(),
                d.part_crush(),
                &cached.struts,
            );
            let art = HullArt::detached(d, site);
            if has_visuals && art.paths().next().is_some() {
                let first = cached.first as usize;
                let hull_len = end - first;
                self.detached_indices.clear();
                self.detached_indices
                    .extend(self.mesh.indices.drain(first..));
                let (members, fittings) = self.detached_indices.split_at(hull_len);
                art.append(&mut self.mesh, members, &mut added);
                self.mesh.indices.extend_from_slice(fittings);
            } else {
                vehicle::append_jet_mounts(
                    &mut self.mesh,
                    cached.first as usize..end,
                    d.instances(),
                );
            }
            vehicle::append_hatches(
                &mut self.mesh,
                d.instances(),
                d.impact_damage(),
                d.part_crush(),
                None,
                None,
            );
            cached.count = self.mesh.indices.len() as u32 - cached.first;
            previous = Some((cached, [added[0] - before[0], added[1] - before[1]]));
        }
    }
    fn hardware_triangles(&self) -> &[u32] {
        if self.pick_indices.is_empty() {
            &self.mesh.indices[..self.pick_count]
        } else {
            &self.pick_indices
        }
    }

    /// Two independent slot-ordered spans. Drive heads follow their output
    /// member and are drawn separately from the pilot's pick geometry.
    /// Exclude cosmetic skins, scenery, stands, crew and other ships.
    pub(crate) fn pilot_hardware(
        &self,
        f: &Flight,
    ) -> Option<([&[u32]; 2], impl Fn(u32) -> Vec3 + '_)> {
        if self.configuration.assembly
            || self.instances != f.display_group().instances
            || self.folds != f.part_crush()
            || self.damage != f.impact_damage()
        {
            return None;
        }
        let hull = self.posed_hull(None, f.fin_angles())?;
        let heads = hull.indices.get(self.pilot_drive_heads.clone())?;
        Some(([self.hardware_triangles(), heads], move |id| hull.point(id)))
    }

    #[cfg(test)]
    fn flight(&mut self, instances: &[Instance], near_site: bool, f: &Flight) {
        self.flight_scene(instances, near_site, f, f.terrain())
    }

    fn flight_scene(
        &mut self,
        instances: &[Instance],
        near_site: bool,
        f: &Flight,
        terrain: &astral_explorers::terrain::Terrain,
    ) {
        let mut peers = std::mem::take(&mut self.peers);
        let mut count = 0;
        for ship in f.render_companions() {
            if let Some(image) = peers.get_mut(count) {
                if !translate_peer(image, ship) {
                    *image = ship.passive_image();
                }
            } else {
                peers.push(ship.passive_image());
            }
            count += 1;
        }
        peers.truncate(count);
        if f.pressure_loss() {
            self.update(
                &[],
                [],
                Configuration::default(),
                (&[], &[]),
                f.debris().iter().chain(&peers),
            );
            self.peers = peers;
            return;
        }
        if let Some((stands, up, deck)) = f.launch_stands() {
            self.plan_stands(stands, instances, up, Some(deck));
        }
        self.update(
            instances,
            f.struts(),
            Configuration {
                assembly: false,
                deployed: false,
                deck: near_site && terrain.has_launch_deck(),
                site: if near_site {
                    SiteView::Flyby {
                        runway: terrain.has_runway(),
                    }
                } else {
                    SiteView::None
                },
                cockpit: f.pilot_slot(),
                eva: f.eva().is_some(),
            },
            (f.impact_damage(), f.part_crush()),
            f.debris().iter().chain(&peers),
        );
        self.peers = peers;
        let poses = f.part_poses();
        debug_assert!(poses.is_empty() || poses.len() == instances.len());
        let (_, count) = append_poses(
            &mut self.flex,
            poses,
            instances,
            (f.gears(), self.separate_legs),
            [0.; 3],
            |i| f.part_heat(i),
            |i, pose| {
                if self.damage.get(i) != Some(&100) {
                    self.rotors
                        .offer(pose, None, instances[i], f.propeller_hz(i));
                }
                f.propeller_angle(i)
            },
        );
        self.active_flex = count as usize;
        self.deflect(poses, f.control_surfaces());
        self.vector_nozzles(poses, f.gimbal_axes());
        heat_view::append(&mut self.flex, 0, instances, f.part_crush(), |i| {
            f.part_heat(i)
        });
        self.active_flex = self.flex.len();
    }

    fn ensure_poses(&mut self) {
        if self.active_flex == 0 {
            // A cold, rigid vehicle or a wind preview has no pose table.
            self.active_flex = self.instances.len() + 1;
            self.flex
                .resize(self.active_flex, flight::PartPose::IDENTITY.packed());
            self.flex[0] = [0.; 8];
            self.flex[0][7] = self.instances.len() as f32;
        }
    }

    fn vector_nozzles(&mut self, mounts: &[flight::PartPose], axes: &[(usize, Vec3)]) {
        if axes.is_empty() {
            return;
        }
        self.ensure_poses();
        let mut axes = axes.iter().peekable();
        for bell in &self.mesh.gimbals {
            while axes.peek().is_some_and(|a| a.0 < bell.slot) {
                axes.next();
            }
            let mut pose = self.flex[1 + bell.slot];
            if let Some(&&(_, thrust)) = axes.peek().filter(|a| a.0 == bell.slot) {
                let mount = mounts
                    .get(bell.slot)
                    .copied()
                    .unwrap_or(flight::PartPose::IDENTITY);
                let aimed = bell.aimed(mount, thrust);
                pose[..7].copy_from_slice(&aimed.packed()[..7]);
            }
            self.flex.push(pose);
        }
        self.active_flex = self.flex.len();
        self.flex[0][7] = (self.active_flex - 1) as f32;
    }

    /// A whole-panel hinge overrides the member pose. Ailerons instead
    /// append one fitting pose per physical wing, in mesh slot order.
    pub fn deflect(
        &mut self,
        mounts: &[flight::PartPose],
        controls: impl Iterator<Item = flight::ControlSurface>,
    ) {
        for control in controls.filter(|c| c.aileron || c.angle != 0.) {
            self.ensure_poses();
            let base = mounts
                .get(control.slot)
                .copied()
                .unwrap_or(flight::PartPose::IDENTITY);
            let mut pose = control.pose(base).packed();
            pose[7] = self.flex[1 + control.slot][7];
            if control.aileron {
                self.flex.push(pose);
                self.active_flex = self.flex.len();
                self.flex[0][7] = (self.active_flex - 1) as f32;
            } else {
                self.flex[1 + control.slot] = pose;
            }
        }
    }

    fn posed_hull(&self, peer: Option<usize>, fins: [f32; 4]) -> Option<PosedHull<'_>> {
        let draw = if let Some(peer) = peer {
            // The cached peers follow the actual debris in the mesh.
            let start = self.debris.len().checked_sub(self.peers.len())?;
            let cached = self.debris.get(start..)?.get(peer)?;
            Some(self.draws.get(cached.draw?)?)
        } else {
            None
        };
        self.drawn_hull(draw, fins)
    }

    fn drawn_hull(&self, draw: Option<&DebrisDraw>, fins: [f32; 4]) -> Option<PosedHull<'_>> {
        let (indices, flex) = if let Some(draw) = draw {
            let first = draw.first as usize;
            let flex_start = draw.flex_start as usize;
            (
                self.mesh.indices.get(first..first + draw.count as usize)?,
                self.flex
                    .get(flex_start..flex_start + draw.flex_count as usize)?,
            )
        } else {
            (
                self.mesh.indices.get(..self.active_count)?,
                self.flex.get(..self.active_flex)?,
            )
        };
        // Only the header and motion records are valid for picking,
        // windward outlines and hinges. A temperature field can never
        // supply a missing auxiliary pose.
        let flex = match flex.first() {
            Some(header) => flex.get(..=header[7] as usize)?,
            None => flex,
        };
        Some(PosedHull {
            vertices: &self.mesh.vertices,
            indices,
            flex,
            fins,
        })
    }

    fn draw_hulls(
        &mut self,
        pieces: &[Debris],
        body: Body,
        origin: Vec3,
        local: impl Fn(Vec3) -> Vec3 + Copy,
        cam: &Camera,
        size: (f32, f32),
    ) -> f64 {
        // Fit the light's view around the same local origin as the camera.
        // A distant speck mustn't consume the resolution of a close-up.
        let range = 2. * cam.eye.len();
        let mut reach = 0_f64;
        let hulls = pieces.iter().chain(&self.peers);
        for (i, (cached, d)) in self.debris.iter_mut().zip(hulls).enumerate() {
            let center = local(d.pos - origin);
            let delta = center - cam.eye;
            // Only rocks ablate. Their wake can remain visible when the
            // source leaves the frustum. Hardware uses its drawn silhouette.
            let ablation = if i < pieces.len() && d.body == body && d.natural() {
                effects::entry_fx::debris(&mut self.entry_wakes, d, i, delta, local, cam, size)
            } else {
                [0.; 3]
            };
            let radius = d.radius();
            if !cam.visible(delta, radius, size.0, size.1) {
                cached.draw = None;
                continue;
            }
            let distance = center.len();
            if distance < range + radius {
                reach = reach.max(distance + radius);
            }
            let scale = d.rock_scale();
            let [x, y, z] = d.basis().map(|axis| local(axis) * scale);
            let c = d.center_of_mass();
            let mut pose = [0.; 12];
            put(&mut pose, 0, delta - x * c.x - y * c.y - z * c.z);
            put(&mut pose, 3, x);
            put(&mut pose, 6, y);
            put(&mut pose, 9, z);
            let (flex_start, _) = append_poses(
                &mut self.flex,
                d.part_poses(),
                d.instances(),
                (d.gears(), cached.separate_legs),
                ablation,
                |i| d.part_heat(i),
                |i, pose| {
                    if cached.damage.get(i) != Some(&100) {
                        self.rotors.offer(
                            pose,
                            Some(self.draws.len()),
                            d.instances()[i],
                            d.propeller_hz(i),
                        );
                    }
                    d.propeller_angle(i)
                },
            );
            heat_view::append(
                &mut self.flex,
                flex_start as usize,
                d.instances(),
                d.part_crush(),
                |i| d.part_heat(i),
            );
            let flex_count = self.flex.len() as u32 - flex_start;
            // Equal spans still have independent poses and visibility.
            cached.draw = Some(self.draws.len());
            self.draws.push(DebrisDraw {
                first: cached.first,
                count: cached.count,
                flex_start,
                flex_count,
                pose,
            });
        }
        reach
    }

    /// Retain a neutral mesh for the lifetime of one pickup. The ghost
    /// and parked groups must never steal the next surface hit.
    pub(crate) fn placement_mesh(parts: &[Instance]) -> Box<Self> {
        let mut model = Box::<Self>::default();
        model.update(
            parts,
            [],
            Configuration {
                assembly: true,
                ..Configuration::default()
            },
            (&[], &[]),
            &[],
        );
        model.editor_pick.get_mut().prepare(
            model.revision,
            &model.mesh.vertices,
            if model.pick_indices.is_empty() {
                &model.mesh.indices[..model.pick_count]
            } else {
                &model.pick_indices
            },
        );
        model
    }

    pub(crate) fn placement_face(&self, (o, d): (Vec3, Vec3)) -> Option<(usize, Vec3, Vec3)> {
        let (i, t, n) =
            self.editor_pick
                .borrow()
                .face(&self.mesh.vertices, self.hardware_triangles(), o, d)?;
        let v = &self.mesh.vertices[i];
        (v.part & vehicle::MOVING_FITTINGS == 0).then_some((v.slot as usize, o + d * t, n))
    }

    fn hit(&mut self, o: Vec3, d: Vec3) -> Option<usize> {
        if self.active_flex == 0
            && let Some((last, ray, hit)) = self.last_pick
            && last == o
            && ray == d
        {
            return hit;
        }
        // The VAB edits all copies of a logical part together.
        let hit = self.surface_hit(o, d).map(|(v, _)| v.logical as usize);
        self.last_pick = (self.active_flex == 0).then_some((o, d, hit));
        hit
    }

    fn surface_hit(&self, o: Vec3, d: Vec3) -> Option<(&Vertex, f64)> {
        if self.active_flex == 0 {
            let vertices = &self.mesh.vertices;
            let indices = self.hardware_triangles();
            let mut index = self.editor_pick.borrow_mut();
            index.prepare(self.revision, vertices, indices);
            return index
                .hit(vertices, indices, o, d)
                .map(|(i, t)| (&vertices[i], t));
        }
        let hull = self.posed_hull(None, [0.; 4])?;
        self.nearest_tag(o, d, |i| {
            let v = &hull.vertices[i as usize];
            hull.vertex_point(v, vector(v.pos))
        })
    }

    fn nearest_tag(&self, o: Vec3, d: Vec3, point: impl Fn(u32) -> Vec3) -> Option<(&Vertex, f64)> {
        let mut best = f64::INFINITY;
        let mut hit = None;
        // Two-sided Möller–Trumbore. Keep the nearest positive intersection.
        for tri in self.hardware_triangles().chunks_exact(3) {
            let a = point(tri[0]);
            let b = point(tri[1]) - a;
            let c = point(tri[2]) - a;
            let h = d.cross(c);
            let det = b.dot(h);
            if det.abs() < 1e-10 {
                continue;
            }
            let to = o - a;
            let u = to.dot(h) / det;
            if !(0. ..=1.).contains(&u) {
                continue;
            }
            let q = to.cross(b);
            let w = d.dot(q) / det;
            if w < 0. || u + w > 1. {
                continue;
            }
            let distance = c.dot(q) / det;
            if distance > 0.1 && distance < best {
                best = distance;
                hit = Some((&self.mesh.vertices[tri[0] as usize], distance));
            }
        }
        hit
    }
}

// Segmented launch turntable with an open flame trench.
fn platform(mesh: &mut Mesh) {
    for j in 0..96 {
        let mut band = |r: f32, h: f32, r2: f32, h2: f32, color: u32| {
            let n = mesh.vertices.len() as u32;
            let k = (h2 - h).hypot(r2 - r).recip();
            for i in [j, j + 1] {
                let (s, c) = (i as f32 * TAU / 96.).sin_cos();
                let normal = [(h - h2) * s * k, (r2 - r) * k, (h - h2) * c * k];
                for (radius, y) in [(r, h), (r2, h2)] {
                    mesh.vertices.push(Vertex {
                        pos: [s * radius, y, c * radius],
                        normal,
                        color,
                        part: 1 << 30,
                        logical: 2,
                        slot: 0,
                    });
                }
            }
            mesh.indices
                .extend_from_slice(&[n, n + 2, n + 1, n + 1, n + 2, n + 3]);
        };
        band(0., -0.97, 1.53, -0.97, 0x101622ff);
        band(1.53, -0.97, 1.53, 0., 0x293341ff);
        band(1.53, 0., 1.72, 0., 0x8192a5ff);
        band(
            1.72,
            0.,
            4.2,
            0.,
            if j % 8 == 0 { 0x273341ff } else { 0x434e5dff },
        );
        band(4.2, 0., 4.29, 0., 0xe8b344ff);
        band(4.29, 0., 5., 0., 0x344352ff);
        band(
            5.,
            0.,
            5.25,
            -0.2,
            if j % 4 < 2 { 0xfeac27ff } else { 0x1f2833ff },
        );
        band(
            5.25,
            -0.2,
            5.25,
            -0.72,
            if j % 8 == 0 { 0x7c94a7ff } else { 0x242e3aff },
        );
        band(5.25, -0.72, 5.48, -1., 0x5a687bff);
    }
}
#[derive(Clone, Copy)]
pub struct Orbit {
    pub horizontal: bool,
    pub yaw: f64,
    pub elevation: f64,
    pub zoom: f32,
    lift: f64,
    // Screen-space offset in logical points, independent of model scale.
    pan: (f32, f32),
    drag: Option<(f32, f32, bool)>,
}
impl Default for Orbit {
    fn default() -> Self {
        Self {
            horizontal: false,
            yaw: 0.39,
            elevation: 0.16,
            zoom: 1.,
            lift: 0.,
            pan: (0., 0.),
            drag: None,
        }
    }
}
impl Orbit {
    /// Look north along −Z with east (+X) on the right, as on the pad.
    pub fn bay() -> Self {
        Self {
            yaw: 0.,
            ..Self::default()
        }
    }
    pub fn assembly(horizontal: bool) -> Self {
        if horizontal {
            Self {
                horizontal,
                yaw: -1.36,
                elevation: 0.23,
                ..Self::default()
            }
        } else {
            Self::bay()
        }
    }
    /// Construction uses pinch distance and centroid motion. The Space
    /// Center converts its vertical swipe to a zoom ratio instead.
    pub(crate) fn touch_camera(&mut self, delta: crate::touch_gesture::Delta, zoom: (f32, f32)) {
        if delta == crate::touch_gesture::Delta::default() {
            return;
        }
        self.drag = None;
        self.yaw -= f64::from(delta.orbit_x) * 0.008;
        self.elevation = (self.elevation + f64::from(delta.orbit_y) * 0.007).clamp(-1.48, 1.48);
        self.pan.0 += delta.pan_x;
        self.pan.1 += delta.pan_y;
        let log_zoom = delta.pinch - 0.006 * delta.zoom_y;
        self.zoom = (self.zoom * log_zoom.clamp(-10., 10.).exp()).clamp(zoom.0, zoom.1);
    }

    pub fn update_bay(&mut self, g: &Canvas, area: Rect, allow_left_drag: bool) {
        if g.over(area) && g.i.keys[crate::platform::SHIFT] != 0 {
            self.lift =
                (self.lift + f64::from(g.i.scroll) * 0.026 / f64::from(self.zoom)).clamp(-0.5, 0.5);
            self.navigate(g, area, allow_left_drag, (self.zoom, self.zoom), 0.);
        } else {
            self.navigate(g, area, allow_left_drag, (0.4, 3.), 0.048);
        }
        // Allow inspection of either end of a magnified vehicle. Limit the
        // stored shift too, so reversing at the edge works immediately.
        if area.w > 0. && area.h > 0. {
            let extent = area.h * self.zoom;
            let x = area.w.max(extent) * 0.5;
            let y = area.h.max(extent) * 0.5;
            self.pan.0 = self.pan.0.clamp(-x, x);
            self.pan.1 = self.pan.1.clamp(-y, y);
        }
    }
    fn navigate(
        &mut self,
        g: &Canvas,
        area: Rect,
        allow_left_drag: bool,
        zoom: (f32, f32),
        rate: f32,
    ) {
        let i = g.i;
        if g.over(area) {
            self.zoom = (self.zoom * (i.scroll * rate).exp()).clamp(zoom.0, zoom.1);
            if i.right_pressed || i.pressed && allow_left_drag {
                self.drag = Some((g.mx, g.my, i.right_pressed));
            }
        }
        if let Some((x, y, right)) = self.drag {
            if if right {
                i.right_down
            } else {
                i.down && allow_left_drag
            } {
                self.yaw -= f64::from(g.mx - x) * 0.008;
                self.elevation = (self.elevation + f64::from(g.my - y) * 0.007).clamp(-1.48, 1.48);
                self.drag = Some((g.mx, g.my, right));
            } else {
                self.drag = None;
            }
        }
    }
}
pub struct Camera {
    eye: Vec3,
    forward: Vec3,
    right: Vec3,
    up: Vec3,
    center: (f32, f32),
    focal: f64,
    tip: Vec3,
}
impl Perspective for Camera {
    fn view_scale(&self, depth: f64) -> f64 {
        self.focal / depth.max(0.1)
    }
    fn screen(&self, p: Vec3) -> (f32, f32) {
        let k = self.view_scale(p.z);
        (
            self.center.0 + (k * p.x) as f32,
            self.center.1 - (k * p.y) as f32,
        )
    }
}
impl Camera {
    fn new(orbit: &Orbit, rect: Rect, target: Vec3, tip: Vec3, span: f64, ground: f64) -> Self {
        let focal = 1.38 * f64::from(rect.h);
        let distance = span * 1.38 / f64::from(orbit.zoom);
        let min_el = ((ground + 0.55 - target.y) / distance)
            .clamp(-1., 1.)
            .asin();
        let (s, c) = orbit.elevation.max(min_el).sin_cos();
        let (a, b) = orbit.yaw.sin_cos();
        let forward = Vec3::new(-a * c, -s, -b * c);
        let right = Vec3::new(b, 0., -a);
        let up = right.cross(forward);
        let eye = target - forward * distance;
        Self {
            eye,
            forward,
            right,
            up,
            center: (rect.cx(), rect.cy()),
            focal,
            tip,
        }
    }
    /// Exact input bits for editor-only retained projected UI geometry.
    pub(crate) fn projection_bits(&self) -> [u64; 18] {
        let [eye, forward, right, up, tip] =
            [self.eye, self.forward, self.right, self.up, self.tip]
                .map(|v| [v.x.to_bits(), v.y.to_bits(), v.z.to_bits()]);
        [
            eye[0],
            eye[1],
            eye[2],
            forward[0],
            forward[1],
            forward[2],
            right[0],
            right[1],
            right[2],
            up[0],
            up[1],
            up[2],
            tip[0],
            tip[1],
            tip[2],
            u64::from(self.center.0.to_bits()),
            u64::from(self.center.1.to_bits()),
            self.focal.to_bits(),
        ]
    }
    pub fn socket(&self, depth: f32) -> (f32, f32) {
        self.project(0., depth, 0.)
    }
    pub fn view_vector(&self, v: Vec3) -> Vec3 {
        Vec3::new(v.dot(self.right), v.dot(self.up), v.dot(self.forward))
    }
    pub fn view_point(&self, p: Vec3) -> Vec3 {
        self.view_vector(self.tip + p - self.eye)
    }
    /// Flight instruments get the model-space camera returned by
    /// pilot(). Convert an inertial offset from the pilot's mass centre
    /// into the same tip-relative axes used by the rendered mesh.
    pub fn flight_point(&self, f: &Flight, offset: Vec3) -> Vec3 {
        let p = offset - f.model_tip_offset();
        let x = f.right();
        let y = f.direction();
        self.view_point(Vec3::new(p.dot(x), p.dot(y), p.dot(x.cross(y))))
    }
    /// Local positions use the builder's positive nose-to-tail depth.
    pub fn project(&self, x: f32, depth: f32, z: f32) -> (f32, f32) {
        self.screen(self.view_point(Vec3::new(x.into(), -f64::from(depth), z.into())))
    }
    /// Model-local, Y-up ray. Its parameter is depth along the view axis.
    pub fn ray(&self, mx: f32, my: f32) -> (Vec3, Vec3) {
        let x = f64::from(mx - self.center.0) / self.focal;
        let y = f64::from(self.center.1 - my) / self.focal;
        let d = self.forward + self.right * x + self.up * y;
        (self.eye - self.tip, d)
    }
    /// Intersect a pointer ray with a view-parallel plane through the bay.
    /// The resulting position is in metres relative to the deck, Y-up.
    pub fn bay_point(&self, mx: f32, my: f32, focus: Vec3) -> Vec3 {
        let (_, ray) = self.ray(mx, my);
        let plane = Vec3::Y + focus;
        let distance = (plane - self.eye).dot(self.forward);
        self.eye + ray * distance - Vec3::Y
    }
    pub fn pick(&self, g: &mut Canvas) -> Option<usize> {
        let (o, d) = self.ray(g.mx, g.my);
        g.f.model.hit(o, d)
    }
    /// Hit a specific physical copy in tip-relative design coordinates.
    /// Parked groups occupy the first mesh slots but cannot carry struts.
    pub fn strut_hit(&self, g: &Canvas) -> Option<(usize, Vec3)> {
        let (origin, ray) = self.ray(g.mx, g.my);
        let model = &g.f.model;
        let (v, distance) = model.surface_hit(origin, ray)?;
        if v.part & vehicle::MOVING_FITTINGS != 0 {
            return None;
        }
        let slot = v.slot as usize;
        let parked = model.instances.iter().take_while(|v| v.floating).count();
        Some((slot.checked_sub(parked)?, origin + ray * distance))
    }
    fn visible(&self, delta: Vec3, radius: f64, width: f32, height: f32) -> bool {
        visibility::Frustum {
            forward: self.forward,
            right: self.right,
            up: self.up,
            center: self.center,
            focal: self.focal,
            viewport: [width, height],
        }
        .visible(delta, radius)
    }
    fn submit(&self, s: &mut crate::platform::Scene, right: Vec3, nose: Vec3, deck: Vec3) {
        put(s, 20, self.eye);
        put(s, 23, self.forward);
        put(s, 26, self.right);
        put(s, 29, self.up);
        s[32..35].copy_from_slice(&[self.center.0, self.center.1, self.focal as f32]);
        put(s, 56, self.tip - self.eye);
        put(s, 59, right);
        put(s, 62, nose);
        put(s, 65, right.cross(nose));
        s[11] = -1.;
        s[69] = -1.;
        s[70] = -1.;
        put(s, 71, deck - self.eye);
    }
}
fn put(s: &mut [f32], i: usize, v: Vec3) {
    s[i..i + 3].copy_from_slice(&[v.x as f32, v.y as f32, v.z as f32]);
}

// Slot 42 sizes the orthographic shadow map in metres, including a margin
// for external fittings and the edge filter. Only the GPU's posed triangles
// determine coverage. Zero skips the entire pass on both backends.
fn shadow_radius(s: &mut crate::platform::Scene, reach: f64) {
    s[42] = if s[40] > 0. && s[13] < 124. && reach > 0. {
        (1.1 * reach + 0.1) as f32
    } else {
        0.
    };
}
pub(crate) fn pilot_portrait(g: &mut Canvas, bounds: Rect, f: &Flight) {
    crew_scene::portrait(g, bounds, f);
}

pub fn highlight(g: &mut Canvas, selected: Option<usize>, hovered: Option<usize>) {
    g.f.scene[69] = selected.map_or(-1., |n| n as f32);
    g.f.scene[70] = hovered.map_or(-1., |n| n as f32);
}
/// The stage rack identifies a logical part, even when all copies are
/// behind the hull. Slot 74 is shared with the flight-only navball.
pub fn stage_hover(g: &mut Canvas, index: usize) {
    let scene = &mut g.f.scene;
    if scene[69] == index as f32 {
        scene[69] = -1.;
    }
    scene[74] = (index + 1) as f32;
}
pub fn preview(g: &mut Canvas, index: usize) {
    g.f.scene[11] = index as f32;
}

/// The origin of the assembly and the camera's framing are independent.
/// Both positions are in metres above the turntable, with Y pointing up.
#[derive(Clone, Copy, Debug)]
pub struct BayView {
    pub tip: Vec3,
    pub focus: Vec3,
    pub height: f32,
}

/// A stage preview filters the pad layout and a bay can prepend parked
/// parts. Match each actual copy before a preview replaces logical IDs.
pub fn design_struts<'a>(
    craft: &'a Craft,
    report: &'a Report,
    visible: &'a [Instance],
) -> impl Iterator<Item = Brace> + Clone + 'a {
    let pad = report.instances();
    craft
        .struts()
        .iter()
        .filter_map(move |strut| {
            let [a, b] = strut.slots;
            let slot = |i: usize| {
                if std::ptr::eq(visible, pad) {
                    return Some(i);
                }
                let p = pad[i];
                visible
                    .iter()
                    .position(|v| (v.index, v.column) == (p.index, p.column))
            };
            Some(([slot(a)?, slot(b)?], strut.points(pad)))
        })
        .chain(
            craft
                .floating_struts(visible)
                .map(|s| (s.slots, s.points(visible))),
        )
}

impl BayView {
    fn on_deck(size: StackSize) -> Self {
        Self {
            tip: Vec3::Y * f64::from(size.axial),
            focus: Vec3::Y * f64::from(size.height()) * 0.5,
            height: size.height(),
        }
    }

    // The SPH rotates only the presentation. Craft-local +Y is the nose,
    // +X is starboard and +Z is dorsal, including all stored offsets.
    fn hangar_axis(p: Vec3) -> Vec3 {
        Vec3::new(p.x, p.z, -p.y)
    }
    fn hangar_origin(self) -> Vec3 {
        Vec3::new(0., 4.5, self.focus.y + 1.)
    }
    fn scene_camera(self, mut bay: Rect, orbit: &Orbit) -> Camera {
        // Offset the projection shared by the renderer and the picking rays.
        // Moving the craft itself would also move its sockets on the deck.
        bay.x += orbit.pan.0;
        bay.y += orbit.pan.1;
        let h = f64::from(self.height);
        // Preserve a working margin around short stacks without pushing
        // tiny probes out to the old ten-metre viewing distance.
        let span = (h + (0.15 * h).min(1.)).max(0.7);
        if orbit.horizontal {
            let origin = self.hangar_origin();
            let point = |p| Self::hangar_axis(p) + origin;
            return Camera::new(
                orbit,
                bay,
                point(self.focus + Vec3::Y) + Vec3::Y * (f64::from(self.height) * orbit.lift),
                point(self.tip + Vec3::Y),
                span / 0.79,
                0.,
            );
        }
        Camera::new(
            orbit,
            bay,
            self.focus + Vec3::Y * (1. + h * orbit.lift),
            self.tip + Vec3::Y,
            span / 0.72,
            0.,
        )
    }

    fn model_camera(self, mut cam: Camera, horizontal: bool) -> Camera {
        if horizontal {
            let axis = |p: Vec3| Vec3::new(p.x, -p.z, p.y);
            let origin = self.hangar_origin();
            cam.eye = axis(cam.eye - origin);
            cam.tip = axis(cam.tip - origin);
            cam.right = axis(cam.right);
            cam.forward = axis(cam.forward);
            cam.up = axis(cam.up);
        }
        cam
    }

    pub fn camera(self, bay: Rect, orbit: &Orbit) -> Camera {
        self.model_camera(self.scene_camera(bay, orbit), orbit.horizontal)
    }

    pub fn draw(
        self,
        g: &mut Canvas,
        bay: Rect,
        orbit: &Orbit,
        instances: &[Instance],
        struts: impl Iterator<Item = Brace> + Clone,
        gear_down: bool,
    ) -> Camera {
        let cam = self.scene_camera(bay, orbit);
        let mut config = Configuration::bay(gear_down);
        config.deck = !orbit.horizontal;
        g.f.model.update(instances, struts, config, (&[], &[]), &[]);
        let s = &mut g.f.scene;
        s[42] = self.tip.y as f32;
        put(s, 39, Vec3::new(-0.43, 0.72, 0.62).normalized());
        if orbit.horizontal {
            // Negative extent is reserved for the aircraft hall backdrop.
            s[42] = -self.height.max(1.);
            cam.submit(s, Vec3::X, Vec3::Z * -1., Vec3::ZERO);
        } else {
            cam.submit(s, Vec3::X, Vec3::Y, Vec3::Y);
        }
        self.model_camera(cam, orbit.horizontal)
    }
}

/// Inspect the same articulated mesh as flight. The editor animates
/// one extra pose record and reuses the vertex and index buffers.
pub fn bay_gear(
    g: &mut Canvas,
    bay: Rect,
    orbit: &Orbit,
    instances: &[Instance],
    struts: impl Iterator<Item = Brace> + Clone,
    size: StackSize,
    gear: Gear,
) -> Camera {
    let camera = bay_pose(g, bay, orbit, instances, struts, size, false);
    let model = &mut g.f.model;
    let (_, count) = append_poses(
        &mut model.flex,
        &[],
        instances,
        (gear.into(), false),
        [0.; 3],
        |_| Some(flight::PartHeat::default()),
        |_, _| None,
    );
    model.active_flex = count as usize;
    camera
}

pub fn bay_pose(
    g: &mut Canvas,
    bay: Rect,
    orbit: &Orbit,
    instances: &[Instance],
    struts: impl Iterator<Item = Brace> + Clone,
    size: StackSize,
    gear_down: bool,
) -> Camera {
    BayView::on_deck(size).draw(g, bay, orbit, instances, struts, gear_down)
}

/// Only the body near the eye can resolve metre-scale grain. Reduce its
/// rotating coordinates before rounding to f32. The shader recovers the
/// whole 512 m blocks separately for fields that span several kilometres.
fn ground_origin(relative: Vec3, body: Body, time: f64) -> Vec3 {
    let p = relative.rotated(Vec3::Z, body.angular_speed() * time);
    let wrap = |v: f64| (v + 256.).rem_euclid(512.) - 256.;
    Vec3::new(wrap(p.x), wrap(p.y), wrap(p.z))
}

/// The graphics origin follows the vehicle and leaves the conic epoch untouched.
/// The returned camera projects model-space instruments in the same pose as the mesh.
pub fn pilot(
    g: &mut Canvas,
    area: Rect,
    camera: &mut FlightCamera,
    group: &Group,
    f: &Flight,
) -> Camera {
    pilot_scene(g, area, camera, group, f).0
}

#[derive(Clone, Copy)]
pub(crate) enum PilotTerrain {
    Flight,
    RevealCraters,
    RestoreFlashTerrain,
}

impl PilotTerrain {
    pub(crate) fn hides_flashes(self) -> bool {
        matches!(self, Self::RevealCraters)
    }
}

/// Return the instrument projection and the actual local observer. The
/// latter stays in metres about the current mass centre even after a cut.
pub fn pilot_scene(
    g: &mut Canvas,
    area: Rect,
    camera: &mut FlightCamera,
    group: &Group,
    f: &Flight,
) -> (Camera, Camera) {
    pilot_scene_with_terrain(g, area, camera, group, f, PilotTerrain::Flight)
}

pub(crate) fn pilot_scene_with_terrain(
    g: &mut Canvas,
    area: Rect,
    camera: &mut FlightCamera,
    group: &Group,
    f: &Flight,
    terrain_view: PilotTerrain,
) -> (Camera, Camera) {
    let cam = camera.view(area, group.size, f, f64::from(g.i.dt.clamp(0., 0.1)));
    draw_pilot(g, cam, group, f, terrain_view, Some((camera, area)))
}

fn draw_pilot(
    g: &mut Canvas,
    mut cam: Camera,
    group: &Group,
    f: &Flight,
    terrain_view: PilotTerrain,
    mut follow: Option<(&mut FlightCamera, Rect)>,
) -> (Camera, Camera) {
    let up = f.up();
    let east = f.east();
    let south = east.cross(up);
    let local = |v: Vec3| Vec3::new(v.dot(east), v.dot(up), v.dot(south));
    let nose = local(f.direction());
    let right = local(f.right());
    let altitude = f.center_altitude();
    let (sv, cv) = (Body::Earth.angular_speed() * f.time).sin_cos();
    let (sl, cl) = (f.body.angular_speed() * f.time).sin_cos();
    // The same remote position suppresses both the deck mesh and
    // the terrain shader's cutout for the recessed exhaust trench.
    let site = local(Vec3::new(sv, cv, 0.) * flight::EARTH_RADIUS - f.pos);
    let previous = g.f.terrain.snapshot();
    let terrain = if terrain_view.hides_flashes() {
        f.terrain().clone()
    } else {
        f.display_terrain(previous)
    };
    // A paused terrain change must finish on this frame in both
    // directions. Camera motion over the same snapshot can still stream.
    let resolve_cut =
        !matches!(terrain_view, PilotTerrain::Flight) && !terrain.same_snapshot(previous);
    let pad = if f.body == Body::Earth && terrain.has_launch_deck() {
        site
    } else {
        Vec3::Y * flight::EARTH_RADIUS
    };
    let near = f.body == Body::Earth && (site - cam.eye).len() < spaceport::RANGE;
    g.f.model.flight_scene(&group.instances, near, f, &terrain);
    let canopy = if f.pressure_loss() {
        0.
    } else {
        let camera = follow.as_mut().map(|(camera, _)| &mut **camera);
        canopy::draw(&mut g.f.model, &mut cam, camera, group, f)
    };
    if let Some((camera, area)) = follow {
        camera.aim(g, &mut cam, group.size, area);
    }
    let s = &mut g.f.scene;
    s[8] = altitude as f32;
    s[13] = f.altitude() as f32;
    let inertial = |v: Vec3| east * v.x + up * v.y + south * v.z;
    let view = crate::landscape::View {
        axes: [cam.right, cam.up, cam.forward].map(inertial),
        // The pilot view is offset to leave room for the instruments.
        size: [
            2. * f64::from(cam.center.0.max(g.w - cam.center.0)),
            2. * f64::from(cam.center.1.max(g.h - cam.center.1)),
        ],
        focal: cam.focal,
        map: false,
        angle: g.f.terrain_quality.radians(),
        time: f.time,
    };
    // Subtract each body's origin before adding the local camera offset.
    let offset = inertial(cam.eye);
    let eyes = Body::ALL.map(|body| (f.pos - body.position(f.time)) + offset);
    // A single-frame capture must resolve all requested detail immediately.
    if g.i.dt > 0. && !resolve_cut {
        g.f.terrain.stream_flight();
    }
    let sky = g.f.terrain.draw_system(&terrain, eyes, &view);
    put(s, 84, ground_origin(eyes[f.body as usize], f.body, f.time));
    s[9] = f.body.radius() as f32;
    // Above the limb the eye can be many radii from the craft's vertical.
    let radial = cam.eye + Vec3::Y * (f.body.radius() + altitude);
    let model = &mut g.f.model;
    let mut reach = model.draw_hulls(f.debris(), f.body, f.pos, local, &cam, (g.w, g.h));
    if !f.pressure_loss() && s[13] < 124. {
        reach = reach.max(f.model_frame().1.len()).max(canopy);
    }
    if near && cam.visible(site - cam.eye, 285., g.w, g.h) {
        let mut pose = [0.; 12];
        put(&mut pose, 0, site - cam.eye);
        put(&mut pose, 3, local(Vec3::new(cv, -sv, 0.)));
        put(&mut pose, 6, local(Vec3::new(sv, cv, 0.)));
        put(&mut pose, 9, local(Vec3::Z));
        model.draws.push(DebrisDraw {
            first: model.buildings.start,
            count: model.buildings.len() as u32,
            flex_start: 0,
            flex_count: 0,
            pose,
        });
    }
    if !f.pressure_loss() {
        fairing_scene::draw(&mut g.f.model, &cam, f, local);
    }
    crew_scene::draw(&mut g.f.model, &cam, f);
    s[12] = (radial.len() - f.body.radius()).max(0.1) as f32;
    s[10] = f32::from(crate::landscape::terrain_key(f.body));
    s[14..18].copy_from_slice(&f.fin_angles());
    put(s, 43, east);
    // The shader reconstructs the center as vertical times radius.
    // Pack against the radius it actually receives, so rounding the
    // altitude and rounding the vertical cannot add two radial errors.
    let radius = f64::from(s[8]) + f64::from(s[9]);
    let vertical = if radius > 0. {
        up * ((f.body.radius() + altitude) / radius)
    } else {
        up
    };
    put(s, 46, vertical);
    put(s, 49, south);
    s[52..56].copy_from_slice(&[sv as f32, cv as f32, sl as f32, cl as f32]);
    cam.submit(s, right, nose, pad);
    sky.submit_flight(s, local);
    shadow_radius(s, reach);
    s[69] = (f.body.mu() / (f.body.radius() + altitude).max(1.).powi(2)) as f32;
    if f.body.has_ocean() && altitude < 2500. {
        s[87] = f.time.rem_euclid(256.) as f32;
        s[88..92].fill(0.);
        if let Some((offset, radius)) = f.waterline() {
            let point = local(offset);
            s[88..92].copy_from_slice(&[
                point.x as f32,
                point.z as f32,
                radius as f32,
                (f.surface_velocity().len() * 0.17).min(1.) as f32,
            ]);
        }
    }
    // Rotate the camera into the craft's frame after submitting the world view.
    // This preserves the exact off-center pivot, including during staging.
    let body = |v: Vec3| Vec3::new(v.dot(right), v.dot(nose), v.dot(right.cross(nose)));
    let model = Camera {
        eye: body(cam.eye - cam.tip),
        tip: Vec3::ZERO,
        right: body(cam.right),
        up: body(cam.up),
        forward: body(cam.forward),
        ..cam
    };
    (model, cam)
}

#[cfg(test)]
#[path = "hull_workload.rs"]
mod hull_workload;

// The VIEW example includes visibility.rs too. Run the frustum checks here once.
#[cfg(test)]
mod visibility_tests {
    use super::{Vec3, visibility::Frustum};

    fn camera() -> Frustum {
        Frustum {
            forward: Vec3::Z,
            right: Vec3::X,
            up: Vec3::Y,
            center: (30., 40.),
            focal: 100.,
            viewport: [100., 90.],
        }
    }

    #[test]
    fn near_and_pixel_limits() {
        let f = camera();
        assert!(f.visible(Vec3::ZERO, 0.125));
        assert!(!f.visible(Vec3::new(0., 0., -0.03), 0.125));
        // Diameter at depth 16 is exactly one eighth of a pixel.
        assert!(f.visible(Vec3::new(0., 0., 16.), 0.01));
        assert!(!f.visible(Vec3::new(0., 0., 16.01), 0.01));
    }

    #[test]
    fn asymmetric_viewport_edges() {
        let f = camera();
        // At depth 9 and radius 1, the far-face scale is 0.1.
        for (edge, outside) in [
            ((-4., 0.), (-4.01, 0.)),
            ((8., 0.), (8.01, 0.)),
            ((0., -6.), (0., -6.01)),
            ((0., 5.), (0., 5.01)),
        ] {
            assert!(f.visible(Vec3::new(edge.0, edge.1, 9.), 1.));
            assert!(!f.visible(Vec3::new(outside.0, outside.1, 9.), 1.));
        }
    }

    #[test]
    fn rotated_camera_uses_camera_axes() {
        let f = Frustum {
            forward: Vec3::X,
            right: Vec3::Y,
            up: Vec3::Z,
            ..camera()
        };
        assert!(f.visible(Vec3::new(9., -4., 0.), 1.));
        assert!(!f.visible(Vec3::new(9., -4.01, 0.), 1.));
        assert!(!f.visible(Vec3::new(-9., 0., 0.), 1.));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_travel_follows_the_mounted_and_flexed_dorsal_axis() {
        use astral_explorers::craft::{Craft, Part};
        let mut wheel = Craft::default().check().instances()[0];
        wheel.part = Part::SwiftGear;
        let base = flight::PartPose::IDENTITY.rotated_about(Vec3::ZERO, Vec3::Y, 0.4);
        let hinge = vector(wheel.point([0., -0.5 * wheel.height(), -0.685]));
        let hub = vector(wheel.point([0., -0.5 * wheel.height(), 0.310]));
        for t in [0., 0.6, 1.2, 1.8, 2.4] {
            let gear = Gear::preview(t);
            let pose = wheel_pose(base, &wheel, gear);
            let axis = vector(wheel.direction([1., 0., 0.])).normalized();
            let expected = base.point(hinge + (hub - hinge).rotated(axis, gear.wheel_angle()));
            assert!((pose.point(hinge) - base.point(hinge)).len() < 1e-6);
            assert!((pose.point(hub) - expected).len() < 1e-6);
        }
        assert_eq!(
            wheel_pose(base, &wheel, Gear::Deployed).packed(),
            base.packed()
        );
        wheel.part = Part::Wing;
        assert_eq!(
            wheel_pose(base, &wheel, Gear::Stowed).packed(),
            base.packed()
        );
    }
    use crate::draw::rect;
    use astral_explorers::craft::{Craft, Part, TankShape};

    #[test]
    fn daylight_shadow_map_contains_the_whole_hull_and_skips_high_flight() {
        use crate::platform::{Frame, test_input};
        let plane = Craft::decode(include_str!("../examples/survey-plane.craft")).unwrap();
        let mut frame = Frame::default();
        let input = test_input();
        for mut f in [
            Flight::runway(&plane).unwrap(),
            Flight::try_new(&Craft::default()).unwrap(),
        ] {
            let mut previous = None;
            for zoom in [0.5, 2.] {
                let mut g = Canvas::new(&mut frame, &input);
                let area = rect(0., 0., g.w, g.h);
                let mut camera = FlightCamera::default();
                camera.set_view("free", zoom).unwrap();
                pilot(&mut g, area, &mut camera, f.display_group(), &f);
                let radius = f64::from(g.f.scene[42]);
                assert!(radius > 0.);
                if let Some(last) = previous.replace(radius) {
                    assert_eq!(last, radius);
                }
                let hull = g.f.model.posed_hull(None, f.fin_angles()).unwrap();
                let axis = |i| vector(g.f.scene[i..i + 3].try_into().unwrap());
                let tip = axis(20) + axis(56);
                for &id in hull.indices {
                    if hull.vertices[id as usize].part & 0x4000_0000 == 0 {
                        let p = hull.point(id);
                        let point = tip + axis(59) * p.x + axis(62) * p.y + axis(65) * p.z;
                        assert!(point.len() < radius);
                    }
                }
            }
            shadow_radius(&mut frame.scene, 0.);
            assert_eq!(frame.scene[42], 0.);
            frame.scene[40] = -1.;
            shadow_radius(&mut frame.scene, 20.);
            assert_eq!(frame.scene[42], 0.);
            f.pos = f.up() * (flight::EARTH_RADIUS + 1000.);
            let mut g = Canvas::new(&mut frame, &input);
            let area = rect(0., 0., g.w, g.h);
            pilot(
                &mut g,
                area,
                &mut FlightCamera::default(),
                f.display_group(),
                &f,
            );
            assert_eq!(g.f.scene[42], 0.);
        }
    }

    #[test]
    fn assembly_revision_observes_signed_zero_in_attachment_geometry() {
        let mut model = Model::default();
        let mut parts = Craft::default().check().instances().to_vec();
        let mut update = |z| {
            parts[0].z = z;
            model.update(&parts, [], Configuration::bay(false), (&[], &[]), []);
            model.revision
        };
        let first = update(0.);
        assert_eq!(update(0.), first);
        assert_eq!(update(-0.), first + 1);
        assert_eq!(update(-0.), first + 1);
    }

    #[test]
    fn ground_grain_tracks_a_fixed_site_across_camera_wraps_on_all_bodies() {
        for body in Body::ALL {
            let site = Vec3::new(256.012, body.radius(), -256.034);
            for time in [0., 2400., 2400. + 1. / 60., 22000.] {
                for x in [-0.09, 0.09] {
                    let offset = Vec3::new(x, 0.55, -x);
                    let eye = (site + offset).rotated(Vec3::Z, -body.angular_speed() * time);
                    let origin = ground_origin(eye, body, time);
                    for (base, delta, exact) in [
                        (origin.x, offset.x, site.x),
                        (origin.y, offset.y, site.y),
                        (origin.z, offset.z, site.z),
                    ] {
                        let gpu = base as f32 - delta as f32;
                        let err = (f64::from(gpu) - exact + 256.).rem_euclid(512.) - 256.;
                        assert!(err.abs() < 0.00004, "{body:?} at {time} drifted by {err}");
                    }
                }
            }
        }
    }

    #[test]
    fn projected_side_nodes_round_trip_to_model_space() {
        let orbit = Orbit {
            yaw: 1.37,
            elevation: 0.82,
            zoom: 1.45,
            lift: 0.12,
            ..Orbit::default()
        };
        let camera = BayView::on_deck(Craft::default().check().size)
            .camera(rect(0., 64., 1440., 790.), &orbit);
        let (mx, my) = camera.project(2.17, 11.5, -1.2);
        let (origin, direction) = camera.ray(mx, my);
        let target = Vec3::new(2.17, -11.5, -1.2);
        let hit = origin + direction * (target - origin).dot(camera.forward);
        assert!((hit - target).len() < 1e-5);
    }

    #[test]
    fn touch_pan_and_pinch_keep_both_bays_in_step_with_picking() {
        use crate::platform::{Frame, test_input};
        use crate::touch_gesture::Delta;

        let report = Craft::default().check();
        let view = BayView::on_deck(report.size);
        let mut frame = Frame::default();
        let input = test_input();
        let mut g = Canvas::new(&mut frame, &input);
        let bay = rect(0., 64., g.w, g.h - 104.);
        for horizontal in [false, true] {
            let mut orbit = Orbit::assembly(horizontal);
            let before = view.camera(bay, &orbit);
            orbit.touch_camera(
                Delta {
                    pan_x: 62.,
                    pan_y: -31.,
                    pinch: 1.5_f32.ln(),
                    ..Delta::default()
                },
                (0.4, 3.),
            );
            orbit.update_bay(&g, bay, true);
            let camera = view.draw(
                &mut g,
                bay,
                &orbit,
                report.instances(),
                std::iter::empty(),
                false,
            );
            assert!((orbit.zoom - 1.5).abs() < 1e-6);
            assert_eq!(camera.forward, before.forward);
            assert_eq!(g.f.scene[32], bay.cx() + 62.);
            assert_eq!(g.f.scene[33], bay.cy() - 31.);
            let mut centered = Orbit::assembly(horizontal);
            centered.zoom = orbit.zoom;
            let center = view.camera(bay, &centered);
            assert_ne!(center.projection_bits(), camera.projection_bits());
            for depth in [0., report.size.axial * 0.5, report.size.axial] {
                let (x, y) = center.socket(depth);
                let (mx, my) = camera.socket(depth);
                assert!((mx - x - 62.).abs() < 0.001);
                assert!((my - y + 31.).abs() < 0.001);
                let (origin, direction) = camera.ray(mx, my);
                let target = Vec3::Y * -f64::from(depth);
                let hit = origin + direction * (target - origin).dot(camera.forward);
                assert!((hit - target).len() < 1e-4);
            }
        }
    }

    #[test]
    fn bay_touch_pan_and_zoom_reverse_immediately_at_limits() {
        use crate::platform::{Frame, test_input};
        use crate::touch_gesture::Delta;

        let mut frame = Frame::default();
        let input = test_input();
        let g = Canvas::new(&mut frame, &input);
        let work = rect(300., 64., 720., 700.);
        let mut orbit = Orbit::assembly(false);
        let mut move_pair = |pan: f32, pinch: f32| {
            orbit.touch_camera(
                Delta {
                    pan_x: pan,
                    pan_y: -pan,
                    pinch,
                    ..Delta::default()
                },
                (0.4, 3.),
            );
            orbit.update_bay(&g, work, true);
            (orbit.pan, orbit.zoom)
        };
        assert_eq!(move_pair(4000., 9.), ((1050., -1050.), 3.));
        assert_eq!(move_pair(-1., 0.), ((1049., -1049.), 3.));
        assert_eq!(move_pair(0., -9.), ((360., -350.), 0.4));
        let (pan, zoom) = move_pair(-2., 0.1);
        assert_eq!(pan, (358., -348.));
        assert!(zoom > 0.4);
    }

    #[test]
    fn neutral_stock_art_keeps_procedural_picking_and_damage_fallback() {
        use astral_explorers::craft::Part;

        let template = Craft::default().check().instances()[0];
        let instance = Instance {
            part: Part::SIC,
            ..template
        };
        assert!(assembly_art_eligible(instance));
        assert!(!assembly_art_eligible(template));
        let mut resized = TankShape::for_part(instance.part).unwrap();
        resized.height_um += 10_000;
        assert!(assembly_art_eligible(Instance {
            tank: Some(resized),
            ..instance
        }));

        let mut procedural = Mesh::default();
        vehicle::build(&mut procedural, &[instance], false, &[0], &[], None);
        let mut model = Model::default();
        model.update(&[instance], [], Configuration::default(), (&[0], &[]), []);
        assert_eq!(model.hardware_triangles(), procedural.indices);
        assert_ne!(model.mesh.indices, procedural.indices);
        assert!(
            model
                .mesh
                .indices
                .iter()
                .all(|&i| i as usize >= procedural.vertices.len())
        );
        let ray = (Vec3::new(30., -12., 0.), Vec3::new(-1., 0., 0.));
        let expected = model.surface_hit(ray.0, ray.1).map(|(v, t)| (v.logical, t));
        assert!(expected.is_some());
        let array_revision = model.mesh.imports.revision;
        model.update(&[instance], [], Configuration::default(), (&[0], &[]), []);
        assert_eq!(model.mesh.imports.revision, array_revision);

        model.update(&[instance], [], Configuration::default(), (&[1], &[]), []);
        assert!(model.pick_indices.is_empty());
        assert_eq!(model.hardware_triangles(), procedural.indices);
        assert_eq!(model.mesh.indices, procedural.indices);
        assert_eq!(
            model.surface_hit(ray.0, ray.1).map(|(v, t)| (v.logical, t)),
            expected
        );
    }

    // Read the exterior that was actually submitted. Ignore the retained
    // procedural triangles used for picking on art-backed parts.
    fn skin_diameters(
        model: &mut Model,
        parts: &[Instance],
        assembly: bool,
        damage: &[u8],
    ) -> Vec<[f32; 2]> {
        let mut plain = Mesh::default();
        vehicle::build(&mut plain, parts, false, damage, &[], None);
        let cfg = Configuration {
            assembly,
            ..Configuration::default()
        };
        model.update(parts, [], cfg, (damage, &[]), []);
        assert_eq!(model.hardware_triangles(), plain.indices);
        let mut rims = vec![[0_f32; 2]; parts.len()];
        for &i in &model.mesh.indices {
            if (i as usize) < plain.vertices.len() {
                continue;
            }
            let v = model.mesh.vertices[i as usize];
            let slot = v.slot as usize;
            let [x, y, z] = v.pos;
            let part = parts[slot];
            let depth = -y - part.depth;
            let end = usize::from(depth > part.height() / 2.);
            if (depth - end as f32 * part.height()).abs() < 1e-5 {
                rims[slot][end] = rims[slot][end].max(x.hypot(z) * 2.);
            }
        }
        rims
    }

    #[test]
    fn bevels_follow_only_matching_ends_in_the_bay_and_in_flight() {
        let craft =
            Craft::decode("KSP15 0 ~0191a[2.5:3.7:2:M]~0195a[3.7:2.4:2:M]~0191a[2.4:4:2:M]")
                .unwrap();
        let installed = craft.check().instances().to_vec();
        let mut model = Model::default();
        for assembly in [true, false] {
            let mut render = |parts: &[Instance], damage: &[u8]| {
                let diameters = skin_diameters(&mut model, parts, assembly, damage);
                diameters
                    .into_iter()
                    .zip(parts)
                    .map(|([top, base], part)| {
                        let shape = part.hardware();
                        [top / shape.top_width, base / shape.bottom_width]
                            .map(|r| (100. * r).round() as u32)
                    })
                    .collect::<Vec<_>>()
            };
            let joined = [[92, 100], [100, 100], [100, 92]];
            assert_eq!(render(&installed, &[]), joined);
            let mut mismatch = installed.clone();
            mismatch[0].tank.as_mut().unwrap().bottom_um -= 1_000;
            assert_eq!(render(&mismatch, &[]), joined);
            mismatch[0].tank.as_mut().unwrap().bottom_um -= 9_000;
            assert_eq!(render(&mismatch, &[]), [[92, 92], [95, 100], [100, 92]]);
            let mut gap = installed.clone();
            gap[2].depth += 0.01;
            assert_eq!(render(&gap, &[]), [[92, 100], [100, 95], [92, 92]]);
            assert_eq!(render(&installed[1..2], &[])[0], [95, 95]);
            assert_eq!(render(&installed, &[0, 1, 0]), [[92, 92], [0, 0], [92, 92]]);
            assert_eq!(render(&installed, &[]), joined);
        }
    }

    #[test]
    fn flush_fit_closes_offset_tapered_rims_at_the_same_station() {
        let craft = Craft::decode("KSP15 0 ~0191a[3:1.905:2:M]~0191a[1.906:4:2:M]").unwrap();
        let mut parts = craft.check().instances().to_vec();
        let mut model = Model::default();
        for assembly in [true, false] {
            for gap in [-0.001, 0.001] {
                parts[1].x = 0.0005;
                parts[1].depth = 2. + gap;
                let mut plain = Mesh::default();
                vehicle::build(&mut plain, &parts, false, &[], &[], None);
                let cfg = Configuration {
                    assembly,
                    ..Default::default()
                };
                model.update(&parts, [], cfg, (&[], &[]), []);
                assert_eq!(model.hardware_triangles(), plain.indices);
                let skin = &model.mesh.vertices[plain.vertices.len()..];
                for slot in [0, 1] {
                    let mut rim = Vec::new();
                    for v in skin.iter().filter(|v| v.slot == slot) {
                        let [x, y, z] = v.pos;
                        if (y + 2.).abs() < 0.00001 && x.hypot(z) > 0.90 {
                            rim.push(x.hypot(z));
                        }
                        if slot == 0 {
                            assert!(y >= -2.00001);
                        } else {
                            assert!(y <= -1.99999);
                        }
                    }
                    assert!(rim.len() >= 48);
                    assert!(rim.iter().all(|r| (r - 1.905 / 2.).abs() < 0.00001));
                }
            }
        }
    }

    #[test]
    fn flush_fit_procedural_faces_close_both_tank_skins() {
        for design in [
            "KSP15 0 ~0191a[3:1.905:2:M]~0302a~0191a[1.899:2:2:M]",
            "KSP21 0 0 ~0191a[3:1.251:2:M:100:0]~0305a[1.25:20:100]~0191a[1.249:2:2:M:100:0]",
            "KSP15 0 ~0191a[3:1.251:2:M]~031Da~0191a[1.249:2:2:M]",
            "KSP15 0 ~0191a[3:1.905:2:M]~0301a~0191a[1.899:2:2:M]",
        ] {
            let report = Craft::decode(design).unwrap().check();
            let parts = report.instances();
            for assembly in [true, false] {
                let rims = skin_diameters(&mut Model::default(), parts, assembly, &[]);
                for d in [rims[0][1], rims[2][0]] {
                    assert!((d - parts[1].width()).abs() < 1e-5, "{design}: {rims:?}");
                }
            }
        }
    }

    #[test]
    fn flush_fit_uses_offset_fuselage_ends_without_moving_the_cones_or_repainting() {
        // The two wide cone sockets lie 80 cm apart in X and 45 cm in Z.
        // Move just the fitted barrel slightly along Y. Applying this correction
        // before its skew would slide the seam sideways on both ends.
        let report = Craft::decode(concat!(
            "KSP24 0 0 ~031Aa[0.12:1.9:1:M:100:45:0:0]",
            "~02D2a[1.901:1.6:6:F:100:0:80:-45]",
            "~031Ca[1.599:0.05:1:M:100:60:0:0]"
        ))
        .unwrap()
        .check();
        let mut parts = report.instances().to_vec();
        let top = parts[0].point([0., -parts[0].height(), 0.]);
        let base = parts[2].point([0.; 3]);
        assert!((base[0] - top[0] - 0.8).abs() < 1e-5);
        assert!((base[2] - top[2] + 0.45).abs() < 1e-5);
        parts[1].depth += 0.001;
        // Reference the same fully joined barrel with exactly matching caps.
        // Its two inner rows are beyond the correction's 12 cm reach.
        let mut exact = parts.clone();
        exact[0].tank.as_mut().unwrap().bottom_um = 1_901_000;
        exact[2].tank.as_mut().unwrap().top_um = 1_600_000;
        exact[0].depth += 0.001;
        exact[2].depth += 0.001;
        let mut model = Model::default();
        for assembly in [true, false] {
            let cfg = Configuration {
                assembly,
                ..Default::default()
            };
            model.update(&exact, [], cfg, (&[], &[]), []);
            let control = model.mesh.vertices.clone();
            let mut physical = Mesh::default();
            vehicle::build(&mut physical, &parts, false, &[], &[], None);
            model.update(&parts, [], cfg, (&[], &[]), []);
            assert_eq!(model.hardware_triangles(), physical.indices);
            let first = physical.vertices.len();
            assert_eq!(model.mesh.vertices[..first], physical.vertices);
            assert_eq!(model.mesh.vertices.len(), control.len());
            let mut seen = [0; 2];
            let mut unchanged = 0;
            for (v, original) in model.mesh.vertices[first..].iter().zip(&control[first..]) {
                assert_eq!(
                    (v.color, v.part, v.slot, v.logical),
                    (
                        original.color,
                        original.part,
                        original.slot,
                        original.logical
                    )
                );
                assert_ne!(v.part & (1 << 24), 0);
                assert!((v.normal.iter().map(|n| n * n).sum::<f32>() - 1.).abs() < 1e-5);
                let [x, y, z] = v.pos;
                if y < top[1] - 0.12 && y > base[1] + 0.12 {
                    assert_eq!(v, original);
                    unchanged += 1;
                }
                for (i, (center, diameter)) in [(top, 1.9), (base, 1.599)].into_iter().enumerate() {
                    let radius = (x - center[0]).hypot(z - center[2]);
                    if (y - center[1]).abs() < 1e-5 && radius > 0.45 * diameter {
                        assert!((radius * 2. - diameter).abs() < 1e-5);
                        seen[i] += 1;
                    }
                }
            }
            assert!(
                seen.into_iter().all(|n| n >= 48) && unchanged > 0,
                "{seen:?}"
            );
            model.update(&exact, [], cfg, (&[], &[]), []);
            assert_eq!(model.mesh.vertices, control);
        }
    }

    #[test]
    fn saturn_ring_bevels_close_against_tanks_and_the_covered_j2_cluster() {
        let stack = Craft::lunar().check();
        let tanks = Craft::decode("KSP7 0 ~0193a~0197a~0191a").unwrap().check();
        let mut model = Model::default();
        let width = Part::SIC.spec().width;
        let flush = |d: f32| (d - width).abs() < 1e-5;
        for assembly in [true, false] {
            for parts in [stack.instances(), tanks.instances()] {
                let ring = parts
                    .iter()
                    .position(|p| p.part == Part::SICCollar)
                    .unwrap();
                let rims = skin_diameters(&mut model, parts, assembly, &[]);
                assert!(rims[ring].into_iter().all(flush), "{rims:?}");
                assert!(flush(rims[ring + 1][0]));
                if parts[ring - 1].part == Part::SII {
                    assert!(flush(rims[ring - 1][1]));
                } else {
                    assert!(flush(rims[ring + 1][1]));
                }
            }

            // Removing the S-II releases just the upper lip. Once the
            // S-IC also detaches the collar has its two rolled edges back.
            let pair = &tanks.instances()[1..];
            let rims = skin_diameters(&mut model, pair, assembly, &[]);
            assert!(rims[0][0] < width * 0.95 && flush(rims[0][1]));
            let free = skin_diameters(&mut model, &pair[..1], assembly, &[]);
            assert_eq!(free[0][0], rims[0][0]);
            assert!(
                free[0]
                    .into_iter()
                    .all(|d| d > width * 0.8 && d < width * 0.9)
            );
        }
    }

    #[test]
    fn adapter_bevels_follow_both_tank_ends_across_the_editor_range() {
        for code in [409, 410, 695] {
            for (top, base, height) in [
                (1.905_f32, 3.7, 6_f32),
                (15., 0.2, 0.25),
                (0.2, 15., 65.),
                (2., 2., 1.),
            ] {
                let design = format!(
                    "KSP15 0 ~02AAa[3:{top}:1:M]~{code:04X}a[{top}:{base}:{height}:M]~0193a[{base}:3:1:M]"
                );
                let craft = Craft::decode(&design).unwrap();
                let report = craft.check();
                let parts = report.instances();
                let shape = parts[1].hardware();
                let mut model = Model::default();
                model.update(parts, [], Configuration::default(), (&[], &[]), []);
                let mut plain = Mesh::default();
                vehicle::build(&mut plain, parts, false, &[], &[], None);
                assert_eq!(model.hardware_triangles(), plain.indices);
                let mut faces = [false; 4];
                for &i in &model.mesh.indices {
                    assert!(
                        i as usize >= plain.vertices.len(),
                        "missing skin on {design}"
                    );
                    let v = model.mesh.vertices[i as usize];
                    let [x, y, z] = v.pos;
                    let slot = v.slot as usize;
                    let depth = -y - parts[slot].depth;
                    let r = x.hypot(z);
                    let n = v.normal;
                    assert!((n.iter().map(|c| c * c).sum::<f32>() - 1.).abs() < 2e-5);
                    if r < 1e-6 {
                        assert!(n[1].abs() > 0.999);
                        continue;
                    }
                    if slot == 1 {
                        let expected = shape.adapter_radius(depth);
                        // At minimum length the wall spans 7.4 m in 1 cm.
                        let tol = if height == 0.25 { 0.0002 } else { 0.00001 };
                        assert!(
                            (r - expected).abs() < tol,
                            "{design}, {depth}, {r}, {expected}"
                        );
                        if depth > 0.121 && depth < height - 0.121 {
                            assert!(n[1] * (base - top) >= -1e-6);
                        }
                        for (seen, [d, radius]) in faces.iter_mut().zip(shape.adapter_shell()) {
                            *seen |= (depth - d).abs() < 1e-5 && (radius - r).abs() < 1e-5;
                        }
                    } else if slot == 0 && (depth - 1.).abs() < 1e-5 {
                        assert!((r * 2. - shape.top_width).abs() < 1e-5);
                    } else if slot == 2 && depth.abs() < 1e-5 {
                        assert!((r * 2. - shape.bottom_width).abs() < 1e-5);
                    }
                }
                assert_eq!(faces, [true; 4], "{design}");
            }
        }
    }

    #[test]
    fn capsule_bevels_close_on_packs_stages_and_motor_mounts() {
        for design in [
            "KSP15 0 ~02F3a~02F0a~02AAa[1.905:3.7:2:M]~01AFa",
            "KSP15 0 ~02F4a~02F1a~0193a[3.912:1.2:3:M]~01ACa",
            "KSP15 0 ~028Ba~02A8a[1.2:1.2:2:M]~01ACa",
            "KSP15 0 ~028Aa~02AAa[4.191:1:2:M]~01A5a",
        ] {
            let report = Craft::decode(design).unwrap().check();
            let parts = report.instances();
            let mut model = Model::default();
            let rims = skin_diameters(&mut model, parts, false, &[]);
            for (i, pair) in parts.windows(2).enumerate() {
                let expected = pair[0].hardware().bottom_width;
                assert!(
                    (rims[i][1] - expected).abs() < 1e-5,
                    "{design} {i} {rims:?}"
                );
                if i + 2 < parts.len() {
                    assert!(
                        (rims[i + 1][0] - expected).abs() < 1e-5,
                        "{design} {i} {rims:?}"
                    );
                }
            }
            // A separated capsule keeps the rounded bottom of its heat shield.
            if parts[0].part.chute() {
                model.update(&parts[1..2], [], Configuration::default(), (&[], &[]), []);
                let radius = model
                    .mesh
                    .indices
                    .iter()
                    .filter_map(|&i| {
                        let [x, y, z] = model.mesh.vertices[i as usize].pos;
                        ((y + parts[1].depth + parts[1].height()).abs() < 1e-5)
                            .then_some(x.hypot(z))
                    })
                    .fold(0_f32, f32::max);
                assert!(radius > 0. && radius < parts[1].width() * 0.47);
            }
        }
    }

    #[test]
    fn driven_treads_touch_the_same_plane_as_the_physical_hubs() {
        for design in [
            include_str!("../examples/survey-rover.craft"),
            "KSP8 0 ~026Ca~02EFa~026Ca 1,150,31,m2,0,0,~02DBa 1,150,-31,m2,0,0,~02DBa",
        ] {
            let report = Craft::decode(design).unwrap().check();
            let instances = report.instances();
            let mut shell = Mesh::default();
            vehicle::build(&mut shell, instances, false, &[], &[], None);
            let mut model = Model::default();
            model.update(instances, [], Configuration::default(), (&[], &[]), []);
            assert_eq!(model.hardware_triangles(), shell.indices);
            for (i, &v) in instances.iter().enumerate() {
                let spec = v.part.spec();
                if spec.hub_nm == 0. {
                    continue;
                }
                let t = v.transform();
                let out = t.direction([0., 0., 1.]);
                for (m, first) in [(&shell, 0), (&model.mesh, shell.vertices.len())] {
                    let mut tip = f32::NEG_INFINITY;
                    for &index in &m.indices {
                        let q = &m.vertices[index as usize];
                        if q.slot != i as u32 {
                            continue;
                        }
                        assert!(index as usize >= first);
                        let z = (0..3)
                            .map(|k| out[k] * (q.pos[k] - t.center()[k]))
                            .sum::<f32>();
                        tip = tip.max(z);
                    }
                    assert!((tip - spec.mount_depth * 0.5).abs() < 1e-5, "{tip} {i}");
                }
            }
        }
    }

    #[test]
    fn fixed_arrays_fit_their_transformed_box_on_both_faces() {
        let report = Craft::decode("KSP7 0 ~026Ca~026Fa 1,23,0,1,0,0,~026Ea 1,203,0,1,0,0,~026Da")
            .unwrap()
            .check();
        let instances = report.instances();
        assert_eq!(instances.len(), 4);
        let mut model = Model::default();
        let mut shell = Mesh::default();
        vehicle::build(&mut shell, instances, false, &[0; 4], &[], None);
        model.update(instances, [], Configuration::default(), (&[0; 4], &[]), []);
        assert_eq!(model.hardware_triangles(), shell.indices);
        for (slot, &v) in instances.iter().enumerate().skip(2) {
            let frame = v.transform();
            let axes = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]].map(|a| frame.direction(a));
            for (mesh, first) in [(&shell, 0), (&model.mesh, shell.vertices.len())] {
                let mut lo = [f32::INFINITY; 3];
                let mut hi = [f32::NEG_INFINITY; 3];
                for &i in &mesh.indices {
                    let vertex = mesh.vertices[i as usize];
                    if vertex.slot as usize != slot {
                        continue;
                    }
                    assert!(i as usize >= first);
                    let n2 = vertex.normal.into_iter().map(|x| x * x).sum::<f32>();
                    assert!((n2 - 1.).abs() < 1e-4);
                    for k in 0..3 {
                        let d = (0..3)
                            .map(|j| (vertex.pos[j] - frame.center()[j]) * axes[k][j])
                            .sum::<f32>();
                        lo[k] = lo[k].min(d);
                        hi[k] = hi[k].max(d);
                    }
                }
                for (k, size) in [v.width(), v.height(), v.hardware().mount_depth]
                    .into_iter()
                    .enumerate()
                {
                    assert!((lo[k] + 0.5 * size).abs() < 1e-5, "{slot} {lo:?}");
                    assert!((hi[k] - 0.5 * size).abs() < 1e-5, "{slot} {hi:?}");
                }
            }
        }
    }

    #[test]
    fn crumpling_tank_keeps_its_uvs_neighbour_and_pick_hull() {
        use std::collections::BTreeSet;
        let report = Craft::decode("KSP7 0 ~0191a~0191a").unwrap().check();
        let slots = report.instances();
        let mut model = Model::default();
        let draw = |model: &Model, slot| {
            model
                .mesh
                .indices
                .iter()
                .filter_map(|&i| {
                    let v = model.mesh.vertices[i as usize];
                    (v.slot == slot).then_some(v)
                })
                .collect::<Vec<_>>()
        };
        let uvs = |drawn: &[Vertex]| drawn.iter().map(|v| v.color).collect::<BTreeSet<_>>();
        model.update(slots, [], Configuration::default(), (&[0, 0], &[]), []);
        let original = draw(&model, 0);
        let neighbour = draw(&model, 1);
        let layer = original[0].part;
        assert_ne!(layer & (1 << 24), 0);
        let revision = model.mesh.imports.revision;
        for (axial, inset, wear) in [
            (3., [0.; 2], 0),
            (0., [0.4, -0.2], 100),
            (2., [0., 0.5], 34),
        ] {
            let folds = [
                PartCrush {
                    axial,
                    inset,
                    ..Default::default()
                },
                PartCrush::default(),
            ];
            let damage = [wear, 0];
            let mut physical = Mesh::default();
            vehicle::build(&mut physical, slots, false, &damage, &folds, None);
            model.update(slots, [], Configuration::default(), (&damage, &folds), []);
            assert_eq!(model.mesh.imports.revision, revision);
            assert_eq!(model.hardware_triangles(), physical.indices);
            let folded = draw(&model, 0);
            assert!(folded.len() > original.len());
            assert!(uvs(&original).is_subset(&uvs(&folded)));
            assert_eq!(uvs(&draw(&model, 1)), uvs(&neighbour));
            assert!(folded.iter().all(|v| {
                let length = v.normal.into_iter().map(|x| x * x).sum::<f32>();
                v.logical == slots[0].index as u32
                    && v.part & !(3 << 25) == layer
                    && v.pos.into_iter().all(f32::is_finite)
                    && (length - 1.).abs() < 1e-4
            }));
            let h = slots[0].height() - axial;
            let r = slots[0].width() * 0.5 - folds[0].radial();
            assert!(
                folded.iter().any(|v| {
                    let [x, y, z] = v.pos;
                    let d = -y - slots[0].depth;
                    (0.05 * h..0.95 * h).contains(&d)
                        && (x - inset[0]).hypot(z - inset[1]) < r - 0.15
                }),
                "missing creases at {axial} and {inset:?}"
            );
        }

        // Neither separated half may acquire an intact draw over its open rim.
        for section in [flight::ShellSection::Fore, flight::ShellSection::Aft] {
            let folds = [
                PartCrush {
                    section,
                    ..Default::default()
                },
                PartCrush::default(),
            ];
            model.update(slots, [], Configuration::default(), (&[100, 0], &folds), []);
            assert!(draw(&model, 0).iter().all(|v| v.part & (1 << 24) == 0));
            assert_eq!(uvs(&draw(&model, 1)), uvs(&neighbour));
        }
    }

    #[test]
    fn fitted_tank_skin_keeps_the_socket_radii_and_pick_hull() {
        let template = Instance {
            part: Part::from_code(694).unwrap(), // Service tank with a fitted skin.
            ..Craft::lunar().check().instances()[1]
        };
        let mut model = Model::default();
        for (top, bottom) in [(391, 128), (128, 391), (205, 205)] {
            let mut shape = TankShape::for_part(template.part).unwrap();
            shape.top_um = top * 10_000;
            shape.bottom_um = bottom * 10_000;
            shape.height_um = 3_600_000;
            let instance = Instance {
                depth: 0.,
                tank: Some(shape),
                ..template
            };
            for fold in [
                PartCrush::default(),
                PartCrush {
                    axial: 0.8,
                    inset: [0.06, -0.08],
                    ..Default::default()
                },
            ] {
                let mut procedural = Mesh::default();
                vehicle::build(&mut procedural, &[instance], false, &[0], &[fold], None);
                model.update(
                    &[instance],
                    [],
                    Configuration::default(),
                    (&[0], &[fold]),
                    [],
                );
                assert_eq!(model.hardware_triangles(), procedural.indices);
                let mut reach = [0_f32; 2];
                for &i in &model.mesh.indices {
                    assert!(i as usize >= procedural.vertices.len());
                    let v = model.mesh.vertices[i as usize];
                    let [x, y, z] = v.pos;
                    let fraction = -y / (shape.height() - fold.axial);
                    let radius = 0.5 * (shape.top() + fraction * (shape.bottom() - shape.top()));
                    let fit =
                        (x - fold.inset[0]).hypot(z - fold.inset[1]) / (radius - fold.radial());
                    assert_ne!(v.part & (1 << 24), 0);
                    assert!((-0.00001..=1.00001).contains(&fraction));
                    assert!(fit <= 1.00001);
                    let end = usize::from(fraction > 0.5);
                    reach[end] = reach[end].max(fit);
                    let length = v.normal.into_iter().map(|x| x * x).sum::<f32>();
                    assert!((length - 1.).abs() < 1e-4);
                }
                assert!(reach.into_iter().all(|x| x > 0.95));
            }
        }
    }

    #[test]
    fn command_hatches_open_over_the_exterior_and_keep_physical_triangles() {
        let mut model = Model::default();
        for part in astral_explorers::craft::parts()
            .iter()
            .copied()
            .chain([Part::Capsule])
            .filter(|p| p.crewed_command())
        {
            let mut craft = Craft::empty();
            craft.insert(part, 0).unwrap();
            let instance = craft.check().instances()[0];
            let name = &part.spec().name;
            let bay = Configuration {
                assembly: true,
                ..Configuration::default()
            };
            model.update(&[instance], [], bay, (&[0], &[]), []);
            // The closed door is the last piece of the bay mesh. Its final
            // fixture projects just outside the shared hatch mount.
            let last = model.mesh.vertices[*model.mesh.indices.last().unwrap() as usize];
            let hatch = instance.boarding_hatch().unwrap();
            let threshold = instance.point(hatch.threshold);
            let along = |axis| {
                instance
                    .direction(axis)
                    .into_iter()
                    .zip(last.pos)
                    .zip(threshold)
                    .map(|((u, p), sill)| u * (p - sill))
                    .sum::<f32>()
            };
            let reach = along(hatch.out) - hatch.panel.depth(along(hatch.up));
            // The flush Wren pull sits closer than a raised pressure hatch.
            let fitting = if part == Part::WrenCabin {
                0.025..0.065
            } else {
                0.10..0.18
            };
            assert!(fitting.contains(&reach), "{name} {reach}");
            let bay_hull = model.hardware_triangles().to_vec();
            let configuration = |eva| Configuration {
                cockpit: Some(0),
                eva,
                ..Configuration::default()
            };
            model.update(&[instance], [], configuration(false), (&[0], &[]), []);
            let hardware = model.hardware_triangles().to_vec();
            let closed = model.mesh.indices.len();
            let revision = model.revision;
            assert!(
                model
                    .mesh
                    .indices
                    .iter()
                    .all(|i| model.mesh.vertices[*i as usize].slot == 0)
            );
            model.update(&[instance], [], configuration(true), (&[0], &[]), []);
            assert_eq!(model.hardware_triangles(), hardware, "{name}");
            if part != Part::Capsule && !model.friendship_window {
                assert_eq!(hardware, bay_hull, "{name}");
                assert!(model.mesh.indices.len() > closed, "{name}");
            } else {
                assert_eq!(model.revision, revision, "{name}");
            }
        }
    }

    #[test]
    fn strut_picks_the_surface_of_one_copy_in_either_hangar() {
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        craft.attach(Part::Booster, 0, 90, 0, 2).unwrap();
        let report = craft.check();
        let mut parts = vec![Instance {
            index: 1 << 23,
            floating: true,
            x: 8.,
            ..report.instances()[0]
        }];
        parts.extend_from_slice(report.instances());
        let input = crate::platform::test_input();
        let mut frame = crate::platform::Frame::default();
        let mut g = Canvas::new(&mut frame, &input);
        let bay = rect(0., 64., input.width, input.height - 104.);
        for horizontal in [false, true] {
            let orbit = Orbit {
                horizontal,
                elevation: if horizontal { 1.48 } else { 0. },
                ..Orbit::bay()
            };
            let draw = |g: &mut Canvas, c: &Craft| {
                let struts = design_struts(c, &report, &parts);
                BayView::on_deck(report.size).draw(g, bay, &orbit, &parts, struts, false)
            };
            let camera = draw(&mut g, &craft);
            let hit = |g: &mut Canvas, v: Instance| {
                let [x, y, z] = v.center();
                (g.mx, g.my) = camera.project(x, -y, z);
                camera.strut_hit(g)
            };
            assert!(hit(&mut g, parts[0]).is_none());
            let points = [0, 2].map(|slot| {
                let (picked, point) = hit(&mut g, parts[slot + 1]).unwrap();
                assert_eq!(picked, slot);
                assert!(point.z > 0.5);
                point
            });
            let bare = g.f.model.active_count;
            let braced = craft.with_strut([0, 2], points).unwrap();
            draw(&mut g, &braced);
            let model = &g.f.model;
            assert!(model.active_count > bare);
            assert_eq!(model.struts[0].0, [1, 3]);
            let revision = model.revision;
            draw(&mut g, &braced);
            assert_eq!(g.f.model.revision, revision);
            assert_eq!(hit(&mut g, parts[3]), Some((2, points[1])));
            draw(&mut g, &craft);
            assert_eq!(g.f.model.active_count, bare);
        }
    }

    #[test]
    fn strut_mesh_follows_a_released_stage_in_its_own_slot_order() {
        let craft = Craft::decode("KSP7 0 AaBaCaDaEaIaFaHa 6,90,115,2,0,0,Ga").unwrap();
        let report = craft.check();
        let points = [6, 8].map(|i| {
            let p = report.instances()[i];
            let [x, y, z] = p.point([0., -1., p.part.spec().width * 0.5]);
            Vec3::new(x.into(), y.into(), z.into())
        });
        let craft = craft.with_strut([6, 8], points).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        let mut model = Model::default();
        f.launch();
        model.flight(&f.display_group().instances, false, &f);
        assert_eq!(model.struts[0].0, [6, 8]);
        let normals = |model: &Model| {
            model
                .mesh
                .vertices
                .iter()
                .filter(|v| v.logical == 1 << 30)
                .map(|v| v.normal)
                .collect::<Vec<_>>()
        };
        let attached = normals(&model);
        assert!(f.stage());
        model.flight(&f.display_group().instances, false, &f);
        assert!(model.struts.is_empty());
        let lower = &model.debris[0];
        assert_eq!(lower.struts[0].0, [2, 4]);
        // A slot can now refer to a different part on the active vehicle.
        // Rebuilding the detached strut must leave its fittings unchanged.
        let released = normals(&model);
        assert_eq!(attached.len(), released.len());
        for (a, b) in attached.iter().zip(released) {
            assert!(a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-4));
        }
        let triangles =
            &model.mesh.indices[lower.first as usize..(lower.first + lower.count) as usize];
        assert!(triangles.chunks_exact(3).any(|tri| {
            let mut slots = 0;
            for &id in tri {
                let vertex = &model.mesh.vertices[id as usize];
                if vertex.logical != 1 << 30 {
                    return false;
                }
                slots |= 1_u64 << vertex.slot;
            }
            slots == (1 << 2) | (1 << 4)
        }));
    }

    #[test]
    fn jet_mounts_bridge_body_and_jet_poses_and_leave_the_pick_hull_intact() {
        for (craft, expected) in [
            (
                Craft::decode(include_str!("../examples/marco-probe.craft")).unwrap(),
                4,
            ),
            (Craft::rcs_trainer(), 16),
        ] {
            let report = craft.check();
            let slots = report.instances();
            let mut model = Model::default();
            let mut pick = Mesh::default();
            vehicle::build(&mut pick, slots, false, &[], &[], None);
            for wear in [0, 1] {
                let damage = vec![wear; slots.len()];
                model.update(slots, [], Configuration::default(), (&damage, &[]), []);
                assert_eq!(model.hardware_triangles(), pick.indices);
                let mut linked = vec![false; slots.len()];
                for face in model.mesh.indices.as_chunks::<3>().0 {
                    let v = face.map(|i| model.mesh.vertices[i as usize]);
                    let [a, b, c] = v.map(|v| v.slot as usize);
                    let host = a.min(b).min(c);
                    let jet = a.max(b).max(c);
                    if host == jet {
                        continue;
                    }
                    assert!(slots[host].jet_seat(slots[jet]).is_some());
                    assert!(v.iter().all(|p| p.logical as usize == slots[jet].index));
                    linked[jet] = true;
                }
                assert_eq!(linked.into_iter().filter(|&s| s).count(), expected);
            }
        }
    }

    #[test]
    fn dock_partners_keep_the_same_fitted_draw_mesh_with_independent_damage() {
        let craft = Craft::docking_trainer();
        let mut f = Flight::try_new(&craft).unwrap();
        f.rendezvous_test(&craft, flight::Approach::Dock).unwrap();
        let crew = 2;
        let tank = 3;
        let slots = &f.display_group().instances;
        let mut model = Model::default();
        let view = |model: &Model, indices: &[u32], slot: usize| {
            indices
                .iter()
                .filter_map(|&i| {
                    let v = &model.mesh.vertices[i as usize];
                    // A mounting tube shares the host's pose at one end
                    // but belongs to the jet. Compare the host skin only.
                    (v.slot as usize == slot && v.logical as usize == slots[slot].index)
                        .then_some((v.pos, v.normal, v.color, v.part))
                })
                .collect::<Vec<_>>()
        };
        let compare = |model: &Model, damaged: bool| {
            let target = &model.debris[0];
            let remote =
                &model.mesh.indices[target.first as usize..(target.first + target.count) as usize];
            for i in [crew, tank] {
                let physical = view(model, model.hardware_triangles(), i);
                let local = view(model, &model.mesh.indices[..model.active_count], i);
                let peer = view(model, remote, i);
                assert!(!physical.is_empty() && !peer.is_empty());
                if i == crew && model.friendship_window {
                    // The opening can remove whole triangles from the peer's
                    // closed skin, but must leave every other face intact.
                    assert!(!local.is_empty() && local.len() < peer.len());
                    let mut faces = peer.chunks_exact(3);
                    assert!(local.chunks_exact(3).all(|face| faces.any(|p| p == face)));
                } else if damaged && i == tank {
                    assert!(local == physical && peer != local);
                } else {
                    assert!(
                        local != physical && local == peer,
                        "slot {i}, {} vs {} vertices",
                        local.len(),
                        peer.len()
                    );
                }
            }
        };
        model.flight(slots, false, &f);
        // Only the active pilot needs a window cut into the Friendship
        // artwork. The pressure shell for picking must remain unchanged.
        assert!(model.friendship_window);
        let picked = view(&model, model.hardware_triangles(), crew);
        compare(&model, false);
        let rev = model.revision;
        model.flight(slots, false, &f);
        assert_eq!(rev, model.revision);

        // Compare the fitted skins with both window plates in place.
        model.update(slots, [], Configuration::default(), (&[], &[]), f.debris());
        assert!(!model.friendship_window);
        assert!(picked == view(&model, model.hardware_triangles(), crew));
        compare(&model, false);
        let mut damage = vec![0; slots.len()];
        damage[tank] = 2;
        model.update(
            slots,
            [],
            Configuration::default(),
            (&damage, &[]),
            f.debris(),
        );
        compare(&model, true);
    }

    #[test]
    fn retained_ships_render_separately_from_real_debris() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        let craft = Craft::decode(include_str!("../examples/vernier.craft")).unwrap();
        f.add_ship(&craft, flight::Site::Apron).unwrap();
        let mut model = Model::default();
        model.flight(&f.display_group().instances, true, &f);
        assert_eq!(model.peers.len(), 1);
        assert_eq!(model.peers[0].sample(), f.ships().nth(1).unwrap().sample());
        assert_eq!(model.debris.len(), 1);
        assert!(f.debris().is_empty());
        f.focus_ship(1).unwrap();
        f.remove_ship(1).unwrap();
        model.flight(&f.display_group().instances, true, &f);
        assert!(model.debris.is_empty() && model.peers.is_empty());
    }

    #[test]
    fn hot_rigid_capsule_reuses_the_cold_mesh() {
        let mut f = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
        f.launch();
        f.set_throttle(0.);
        f.pos = Vec3::Y * (flight::EARTH_RADIUS + 65_000.);
        f.vel = f.body.surface_velocity(f.pos) + Vec3::new(3600., -1250., 0.);
        let mut model = Model::default();
        model.flight(&f.group(0).instances, false, &f);
        assert_eq!(model.active_flex, 0);
        let revision = model.revision;
        // Sample before local burnout removes the cockpit. The mesh
        // should remain unchanged by temperature alone.
        f.step(25.);
        assert!(!f.overheated(0));
        model.flight(&f.group(0).instances, false, &f);
        assert_eq!(model.active_flex, 5);
        assert!(f.part_poses().is_empty());
        assert_eq!(model.revision, revision);
        assert_eq!(model.flex[0][7], 1.);
        let heat = f.part_heat(0).unwrap();
        assert_eq!(model.flex[1][7], 2.);
        assert_eq!(model.flex[4], heat.zones().map(|k| k as f32));
        assert!(heat.kelvin > 1300. && heat.coldest_kelvin() < 800.);
        let part = f.group(0).instances[0];
        let (center, _, glow) = heat_view::glow(part, &model.flex, model.flex[1][7]).unwrap();
        assert!(glow > 100. && glow < heat.kelvin as f32 - 800.);
        assert!((center - vector(part.center())).len() > 0.05);
        assert_eq!(
            &model.flex[1][..7],
            &flight::PartPose::IDENTITY.packed()[..7]
        );
        let hull = model.posed_hull(None, [0.; 4]).unwrap();
        let stale_bell = Vertex {
            part: vehicle::GIMBAL | 1,
            slot: 0,
            ..model.mesh.vertices[0]
        };
        assert_eq!(hull.vertex_point(&stale_bell, Vec3::X), Vec3::X);
        assert_eq!(hull.member_point(1, Vec3::Z), Vec3::Z);
    }

    #[test]
    fn astronaut_walk_animates_four_hands_and_boarding_closes_the_pane() {
        use astral_explorers::{
            pilot::{Command, Sticks},
            recording::Start,
        };

        let input = crate::platform::test_input();
        let mut frame = crate::platform::Frame::default();
        let mut camera = FlightCamera::default();
        let mut run = Start::Boarding.run(&Craft::default()).unwrap();
        let mut draw = |f: &Flight, frame: &mut crate::platform::Frame| {
            let mut g = Canvas::new(frame, &input);
            pilot(
                &mut g,
                rect(0., 77., 1340., 520.),
                &mut camera,
                f.display_group(),
                f,
            );
            let model = &frame.model;
            let rig = model.rig.as_ref().unwrap();
            let count = |start| model.draws.iter().filter(|d| d.first == start).count();
            assert_eq!(count(rig.suit.body.start), 1);
            for stem in &rig.suit.antenna {
                assert_eq!(count(stem.start), 1);
            }
            assert_eq!(count(rig.bridge.start), usize::from(f.eva().is_some()));
            assert_eq!(count(rig.pane.start), usize::from(f.eva().is_none()));
            assert!(
                model
                    .draws
                    .iter()
                    .all(|d| d.pose.iter().all(|x| x.is_finite())
                        && (d.first + d.count) as usize <= model.mesh.indices.len())
            );
            let body = model
                .draws
                .iter()
                .find(|d| d.first == rig.suit.body.start)
                .unwrap();
            let start = body.flex_start as usize;
            let bones = &model.flex[start + 1..start + body.flex_count as usize];
            // Two girdles, head, feelers, six three-bone limbs and 24 digits.
            assert_eq!(bones.len(), 5 + 6 * 3 + 24);
            [10, 13, 19, 22].map(|hand| bones[hand])
        };
        let rest = draw(&run.sim, &mut frame);
        let revision = frame.model.revision;
        run.command(Command::Sticks(Sticks {
            pitch: -1,
            ..Default::default()
        }));
        for _ in 0..12 {
            run.tick();
        }
        assert_ne!(rest, draw(&run.sim, &mut frame));
        assert_eq!(frame.model.revision, revision);
        for _ in 0..180 {
            run.tick();
        }
        run.command(Command::Board);
        assert!(run.sim.eva().is_none());
        draw(&run.sim, &mut frame);
        assert_eq!(frame.model.revision, revision);
        let model = &frame.model;
        assert_eq!(
            model.draws.last().unwrap().first,
            model.rig.as_ref().unwrap().pane.start
        );
        assert!(
            model.mesh.vertices.iter().all(|v| v
                .pos
                .iter()
                .chain(&v.normal)
                .all(|x| x.is_finite()))
        );
    }

    #[test]
    fn released_stage_moves_without_rebuilding_the_hulls() {
        // Drop the burning liquid and solid motors as one assembly.
        let craft = Craft::decode("KSP7 0 AaBaCaDaEaIaFaHa 6,90,115,2,0,0,Ga").unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        f.set_throttle(0.4);
        f.pos = Vec3::Y * (astral_explorers::flight::EARTH_RADIUS + 100_000.);
        f.vel = Vec3::X * 2260.;
        f.step(1. / 60.);
        assert!(!f.part_poses().is_empty());
        let input = crate::platform::test_input();
        let mut frame = crate::platform::Frame::default();
        let mut camera = FlightCamera::default();
        let mut draw = |f: &Flight, frame: &mut crate::platform::Frame| {
            let mut g = Canvas::new(frame, &input);
            let active = f.group(f.stages().len() - 1);
            pilot(&mut g, rect(0., 77., 1340., 520.), &mut camera, active, f);
        };
        draw(&f, &mut frame);
        assert!(f.stage());
        f.set_throttle(1.);
        draw(&f, &mut frame);
        // At the instant of release both meshes still share one origin.
        let Some(piece) = frame.model.draws.first() else {
            panic!("missing stage")
        };
        assert_eq!(piece.first as usize, frame.model.active_count);
        let first = piece.flex_start as usize;
        assert_eq!(first, frame.model.active_flex);
        assert_eq!(piece.flex_count, 7);
        assert_eq!(frame.model.flex[first][7], 6.);
        assert_eq!(
            frame.model.flex[first + 1 + 3],
            f.debris()[0].part_poses()[3].packed()
        );
        assert_eq!(
            (piece.first + piece.count) as usize,
            frame.model.rig.as_ref().unwrap().suit.body.start as usize
        );
        assert_eq!(piece.pose, frame.scene[56..68]);
        let plumes = streams(&f);
        assert!(
            plumes
                .iter()
                .any(|p| (p.normal[0].powi(2) - 0.4).abs() < 1e-5)
        );
        assert!(plumes.iter().any(|p| (p.normal[0] - 1.).abs() < 1e-5));
        let revision = frame.model.revision;
        f.set_throttle(0.);
        f.step(0.5);
        draw(&f, &mut frame);
        assert!(!f.under_thrust());
        assert!(!streams(&f).is_empty());
        assert_ne!(frame.model.draws[0].pose[..3], frame.scene[56..59]);
        assert_eq!(frame.model.revision, revision);
    }

    #[test]
    fn moving_gear_keeps_its_mesh_and_finishes_after_separation() {
        let mut craft = Craft::empty();
        for part in [
            Part::Capsule,
            Part::Tank,
            Part::Engine,
            Part::Split,
            Part::Gear,
        ] {
            craft.insert(part, craft.stack_len()).unwrap();
        }
        let mut f = Flight::try_new(&craft).unwrap();
        let mut model = Model::default();
        let row = f.stages().len() - 1;
        model.flight(&f.group(row).instances, true, &f);
        let revision = model.revision;
        f.toggle_gear();
        f.step(1.2);
        assert_eq!(f.time, 0.);
        assert_eq!(f.gear().fraction(), 0.5);
        model.flight(&f.group(row).instances, true, &f);
        assert_eq!(revision, model.revision);
        assert_eq!(model.active_flex, 6);
        assert_eq!(model.flex[0][7] as u32, 5);
        assert_eq!(model.flex[5][7] as u32, 1);
        let extension = f.gear().pose().radius - flight::gear::FOLDED_RADIUS;
        assert!(extension > 0.);
        assert_eq!(model.flex[0][2], extension as f32);
        f.orbit_test();
        let half = f.gear();
        assert!(f.stage());
        assert_eq!(f.gear(), Gear::Missing);
        assert_eq!(f.debris()[0].gear(), half);
        f.step(1.4);
        assert_eq!(f.debris()[0].gear(), Gear::Deployed);
    }

    fn streams(f: &Flight) -> Vec<astral_explorers::render::Effect> {
        effects::exhaust_fx::capture(f)
            .into_iter()
            .filter(|e| e.kind == astral_explorers::render::Effect::EXHAUST)
            .collect()
    }

    #[test]
    fn nstar_beam_tracks_delivered_power_without_rebuilding_the_hull() {
        let craft = Craft::decode(include_str!("../examples/ion-probe.craft")).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test();
        let mut model = Model::default();
        let mut beam = |f: &Flight| {
            model.flight(&f.group(0).instances, false, f);
            let jets = streams(f);
            let length = jets.first().map_or(0., |p| p.normal[0]);
            (model.revision, !jets.is_empty(), length)
        };
        f.set_throttle(1.);
        let (r, lit, length) = beam(&f);
        assert!(lit && length == 1.);
        f.step(75.);
        let (same, lit, faint) = beam(&f);
        assert_eq!(r, same);
        assert!(lit && (0.09..=0.105).contains(&faint));
        f.set_throttle(0.);
        assert_eq!(beam(&f), (r, false, 0.));
    }

    #[test]
    fn jet_valves_update_in_place_with_the_throttle_closed() {
        use astral_explorers::craft::EngineRole;
        let mut craft = Craft::empty();
        for (i, p) in [Part::Capsule, Part::Tank, Part::Engine]
            .into_iter()
            .enumerate()
        {
            craft.insert(p, i).unwrap();
        }
        let mut c = craft.config(2).unwrap();
        c.role = EngineRole::Reaction;
        craft.set_config(2, c).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        f.set_throttle(0.);
        f.pos = Vec3::Y * (flight::EARTH_RADIUS + 100_000.);
        f.set_rcs(true);
        let mut model = Model::default();
        model.flight(&f.group(0).instances, false, &f);
        assert!(streams(&f).is_empty());
        let revision = model.revision;
        let mut lengths = [0.; 3];
        for (out, axis) in lengths.iter_mut().zip([0.25, 1., 0.]) {
            f.translate(Vec3::Y * axis);
            f.step(1. / 60.);
            model.flight(&f.group(0).instances, false, &f);
            assert_eq!(model.revision, revision);
            *out = streams(&f)
                .first()
                .map_or(0., |p| vector(p.direction).len());
        }
        assert!(lengths[0] > 0. && (lengths[1] - 2. * lengths[0]).abs() < 0.001);
        assert_eq!(lengths[2], 0.);
    }

    #[test]
    fn throttle_and_solid_burnout_change_only_the_effects() {
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        craft.insert(Part::Main, 1).unwrap();
        let side = craft.attach(Part::Booster, 0, 0, 0, 1).unwrap();
        let mut config = craft.config(side).unwrap();
        config.fuel = 1;
        craft.set_config(side, config).unwrap();
        let mut main = craft.config(1).unwrap();
        main.limit = 40;
        craft.set_config(1, main).unwrap();
        let report = craft.check();
        let mut f = Flight::try_new(&craft).unwrap();
        let mut model = Model::default();
        model.flight(report.instances(), true, &f);
        assert!(streams(&f).is_empty());
        f.orbit_test();
        f.set_throttle(1.);
        model.flight(report.instances(), true, &f);
        let jets = streams(&f);
        assert_eq!(jets.len(), 4);
        assert!((jets[0].normal[0].powi(2) - 0.4).abs() < 1e-5);
        let revision = model.revision;
        f.set_throttle(0.);
        assert_eq!(streams(&f).len(), 1);
        f.step(2.);
        model.flight(report.instances(), true, &f);
        assert!(streams(&f).is_empty());
        assert_eq!(model.revision, revision);
        f.set_throttle(0.5);
        assert_eq!(streams(&f).len(), 3);
    }

    #[test]
    fn kestrel_manual_fins_hold_between_ticks_and_return_with_the_physics() {
        use astral_explorers::{
            pilot::{Command, Sticks},
            recording::Start,
        };
        let mut run = Start::Pad.run(&Craft::default()).unwrap();
        run.command(Command::Sas);
        run.command(Command::Stage);
        assert!(!run.sim.sas());
        let mut model = Model::default();
        for _ in 0..300 {
            run.tick();
        }
        for pitch in [1, -1] {
            run.command(Command::Sticks(Sticks {
                pitch,
                ..Sticks::default()
            }));
            for _ in 0..6 {
                run.tick();
            }
            let f = &run.sim;
            model.flight(&f.display_group().instances, true, f);
            assert_eq!(f.control_surfaces().count(), 4);
            assert!(f.control_surfaces().all(|c| c.angle.abs() > 0.1));

            // The writer can publish the release between physics steps.
            let angles: Vec<_> = f.control_surfaces().map(|c| c.angle).collect();
            run.command(Command::Sticks(Sticks::default()));
            for tick in 0..60 {
                let f = &run.sim;
                assert!(!f.sas());
                model.flight(&f.display_group().instances, true, f);
                for (c, &start) in f.control_surfaces().zip(&angles) {
                    let expected = (start.abs() - (6. * f64::from(tick)).to_radians()).max(0.);
                    assert!((c.angle - expected.copysign(start)).abs() < 1e-10);
                    let mount = c.pose(f.part_poses()[c.slot]).packed();
                    assert_eq!(&model.flex[1 + c.slot][..7], &mount[..7]);
                }
                run.tick();
            }
        }
    }

    #[test]
    fn turboprop_blades_replay_the_governor_pose_without_a_jet_flame_or_remesh() {
        let c=Craft::decode("KSP15 0 ~025Da~02D1a[1.9:1.9:5:F]~02FEa 1,180,-180,1,0,0,~02D8a 1,160,120,m2,0,0,~02D8a;1,-1,0,0,0,0,0,0,false,false,8,100,100,0,M,100").unwrap();
        check_governor_pose(c, 2, 1.29);
    }

    #[test]
    fn wren_blades_replay_the_governor_pose_without_a_jet_flame_or_remesh() {
        for (code, reach) in [("0322", 0.949), ("0324", 0.999)] {
            let craft = Craft::decode(&format!(
                "KSP19 0 1 ~{code}a~0323a~0301a[1.3:0.34:3.5:F:70:0] 1,180,-87,1,0,0,~02D8a 1,157,96,m2,0,0,~02D8a;2,-1,0,0,0,0,0,0,false,false,8,100,100,0,M,100"
            )).unwrap();
            check_governor_pose(craft, 0, reach);
        }
    }

    fn check_governor_pose(c: Craft, slot: usize, reach: f32) {
        use astral_explorers::{
            pilot::Command,
            recording::{Recording, Session, Start},
        };
        let mut session = Session::recorded(c, Start::Runway).unwrap();
        session.command(Command::Throttle(0.5));
        let mut model = Model::default();
        let view = |model: &mut Model, f: &Flight| {
            model.flight(&f.display_group().instances, false, f);
            let tag = vehicle::GIMBAL | model.instances.len() as u32;
            let v = model
                .mesh
                .vertices
                .iter()
                .find(|v| v.part & !vehicle::BLADE == tag && v.pos[0].hypot(v.pos[2]) > reach)
                .unwrap();
            assert_eq!((v.slot, v.logical), (slot as u32, slot as u32));
            assert!(streams(f).is_empty());
            let mount = f
                .part_poses()
                .get(slot)
                .copied()
                .unwrap_or(flight::PartPose::IDENTITY);
            let angle = f.propeller_angle(slot).unwrap();
            let raw = Vec3::new(v.pos[0].into(), v.pos[1].into(), v.pos[2].into());
            let (s, c) = angle.sin_cos();
            let target = mount.point(Vec3::new(
                c * raw.x + s * raw.z,
                raw.y,
                c * raw.z - s * raw.x,
            ));
            let hull = model.posed_hull(None, [0.; 4]).unwrap();
            let here = hull.vertex_point(v, raw);
            assert!((target - here).len() < 2e-6);
            let fixed = model
                .mesh
                .vertices
                .iter()
                .find(|v| v.slot == slot as u32 && v.part == 0)
                .unwrap();
            assert!((hull.vertex_point(fixed, raw) - mount.point(raw)).len() < 2e-6);
            here
        };
        session.tick();
        let start = view(&mut model, &session.run().sim);
        let revision = model.revision;
        // Avoid comparing two nearly coincident azimuths at 40 Hz.
        for _ in 0..81 {
            session.tick();
        }
        let running = view(&mut model, &session.run().sim);
        let powered = session.run().sim.propeller_hz(slot).unwrap();
        // Installed half-power target and the elapsed startup transient.
        let spec = model.instances[slot].part.spec();
        let rated = spec.prop_installation().unwrap().rpm / 60.;
        let (rise, _) = spec.air_response().unwrap();
        let expected = rated * 0.5_f64.cbrt() * -(-session.run().sim.time / rise).exp_m1();
        assert!(
            (powered - expected).abs() < 1e-7,
            "{powered} / {expected} Hz"
        );
        assert!(session.run().sim.propeller_output(slot).unwrap().shaft_kw > 0.);
        assert!((start - running).len() > 0.1);
        session.command(Command::Throttle(0.));
        for _ in 0..8 {
            session.tick();
        }
        let coasting = view(&mut model, &session.run().sim);
        assert!(session.run().sim.propeller_hz(slot).unwrap() < powered);
        assert!((running - coasting).len() > 0.1);
        assert_eq!(revision, model.revision);
        session.command(Command::Suspend(true));
        let replay = Recording::decode(&session.recording().unwrap().encode().unwrap())
            .unwrap()
            .resume()
            .unwrap();
        assert_eq!(view(&mut Model::default(), &replay.run().sim), coasting);
    }

    #[test]
    fn flight_aileron_pose_sits_between_rotors_and_bells_and_moves_the_pick_hull() {
        use flight::wind::{Tunnel, Wind};
        let report = Craft::decode(include_str!("../examples/aileron-jet.craft"))
            .unwrap()
            .check();
        let mut tunnel = Tunnel::new(&report).unwrap();
        tunnel
            .sample(
                0,
                Wind {
                    roll_control: 1.,
                    ..Wind::default()
                },
            )
            .unwrap();
        let mut control = tunnel.control_surfaces().find(|c| c.aileron).unwrap();
        let base = Craft::default().check().instances()[0];
        let parts = [
            Instance {
                part: Part::CaravanTurboprop,
                exposed: true,
                ..base
            },
            report.instances()[control.slot],
            Instance {
                part: Part::Main,
                exposed: true,
                ..base
            },
        ];
        control.slot = 1;
        let mut model = Model::default();
        model.update(&parts, [], Configuration::default(), (&[0; 3], &[]), []);
        let mounts = [flight::PartPose::IDENTITY; 3];
        let (_, n) = append_poses(
            &mut model.flex,
            &mounts,
            &parts,
            (Gear::Missing.into(), false),
            [0.; 3],
            |_| Some(flight::PartHeat::default()),
            |_, _| Some(0.2),
        );
        model.active_flex = n as usize;
        model.deflect(&mounts, std::iter::once(control));
        model.vector_nozzles(&mounts, &[(2, Vec3::Y)]);
        let hull = model.posed_hull(None, [0.; 4]).unwrap();
        for slot in 0..3 {
            let v = model
                .mesh
                .vertices
                .iter()
                .find(|v| v.slot == slot && v.part == vehicle::GIMBAL | (3 + slot))
                .unwrap();
            if slot == 1 {
                let raw = vector(v.pos);
                let moved = hull.vertex_point(v, raw);
                assert!((moved - raw).len() > 0.001);
                assert!((moved - control.pose(mounts[1]).point(raw)).len() < 2e-6);
                assert_eq!(model.flex[2], mounts[1].packed());
            }
        }
    }

    #[test]
    fn turboprop_pose_slots_precede_bells_and_are_local_to_each_hull() {
        let base = Craft::default().check().instances()[0];
        let parts = [Part::WrenProp180, Part::Main, Part::CaravanTurboprop].map(|part| Instance {
            part,
            exposed: true,
            ..base
        });
        let mut model = Model::default();
        model.update(&parts, [], Configuration::default(), (&[0; 3], &[]), []);
        let mounts = [flight::PartPose::IDENTITY; 3];
        let append = |buffer: &mut Vec<_>| {
            append_poses(
                buffer,
                &mounts,
                &parts,
                (Gear::Missing.into(), false),
                [0.; 3],
                |_| Some(flight::PartHeat::default()),
                |i, _| Some(0.2 + i as f64),
            )
        };
        assert_eq!(append(&mut model.flex), (0, 6));
        assert_eq!(model.flex[0][7], 5.);
        assert_ne!(model.flex[4], model.flex[5]);
        model.active_flex = 6;
        model.vector_nozzles(&mounts, &[(1, Vec3::Y)]);
        let count = model.active_flex;
        assert_eq!(count, 6 + model.mesh.gimbals.len());
        let check = |vs: &[Vertex], slot: u32, pose: u32| {
            assert!(
                vs.iter()
                    .any(|v| v.slot == slot && v.part == vehicle::GIMBAL | pose)
            );
        };
        check(&model.mesh.vertices, 0, 3);
        check(&model.mesh.vertices, 2, 4);
        check(&model.mesh.vertices, 1, 5);
        let start = model.mesh.vertices.len();
        vehicle::append_debris(&mut model.mesh, &parts, &[0; 3], &[], &[]);
        let detached = &model.mesh.vertices[start..];
        check(detached, 0, 3);
        check(detached, 2, 4);
        assert!(
            !detached
                .iter()
                .any(|v| v.slot == 1 && v.part & vehicle::GIMBAL != 0)
        );
        assert_eq!(append(&mut model.flex), (count as u32, 6));
        assert_eq!(&model.flex[1..6], &model.flex[count + 1..]);
    }

    #[test]
    fn atlas_bells_and_plumes_follow_the_firing_axis_without_remeshing() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test();
        f.set_sas(false);
        f.set_throttle(1.);
        let mut model = Model::default();
        let draw = |m: &mut Model, f: &Flight| m.flight(&f.display_group().instances, false, f);
        draw(&mut model, &f);
        let revision = model.revision;
        for pitch in [1., -1.] {
            f.steer(pitch, 0., 0.);
            f.step(5. / 60.);
            draw(&mut model, &f);
            assert_eq!(revision, model.revision);
            let &[(slot, thrust)] = f.gimbal_axes() else {
                panic!("only the Atlas vectors on the first stage")
            };
            assert_eq!(model.instances[slot].part, Part::Main);
            assert!(thrust.z * pitch < -0.08);
            let hull = model.posed_hull(None, [0.; 4]).unwrap();
            let mut seen = 0;
            for (i, bell) in model.mesh.gimbals.iter().enumerate() {
                if bell.slot != slot {
                    continue;
                }
                seen += 1;
                let tag = vehicle::GIMBAL | (model.instances.len() + i) as u32;
                let pivot = hull.member_point(slot, bell.pivot);
                let v = model.mesh.vertices.iter().find(|v| v.part == tag).unwrap();
                assert_eq!(v.slot as usize, slot);
                let base = hull.vertex_point(v, bell.pivot);
                let direction = hull.vertex_point(v, bell.pivot + bell.axis) - base;
                assert!((base - pivot).len() < 2e-6);
                assert!((direction - thrust).len() < 2e-6);
            }
            assert_eq!(seen, 3);
            assert!(streams(&f).len() >= seen);
        }
        f.set_throttle(0.);
        f.step(1. / 60.);
        draw(&mut model, &f);
        assert!(!f.gimbal_axes().is_empty());
        f.step(2. / 60.);
        draw(&mut model, &f);
        assert!(f.gimbal_axes().is_empty());
        assert_eq!(model.revision, revision);
        assert!(model.active_flex <= model.instances.len() + 1);
    }

    #[test]
    fn flex_uses_the_live_pose_buffer_without_remeshing_the_rocket() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        let mut model = Model::default();
        f.launch();
        f.step(1.);
        let parts = |f: &Flight| f.stages().len() - 1;
        model.flight(&f.group(parts(&f)).instances, false, &f);
        let old = model.revision;
        let before = model.flex.clone();
        let members = &f.display_group().instances;
        let [left, right] = members
            .iter()
            .enumerate()
            .filter_map(|(i, v)| v.part.booster().then_some(i))
            .collect::<Vec<_>>()[..]
        else {
            panic!("expected twin boosters")
        };
        let booster = members[left].index as u32;
        assert_eq!(before[0][7] as usize, members.len());
        assert_ne!(before[1 + left], before[1 + right]);
        f.step(2.);
        model.flight(&f.group(parts(&f)).instances, false, &f);
        assert_eq!(model.revision, old);
        assert_ne!(model.flex, before);
        let both = model
            .mesh
            .vertices
            .iter()
            .filter(|v| v.logical == booster)
            .map(|v| v.slot as usize)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(both, [left, right].into_iter().collect());
    }

    #[test]
    fn large_assembly_picks_full_ids_and_moves_only_the_addressed_copy() {
        let report = Craft::decode("KSP7 0 Ba").unwrap().check();
        let mut parts = vec![report.instances()[0]; 258];
        for (slot, part) in parts.iter_mut().enumerate() {
            part.x = slot as f32 * 4.;
            part.index = slot.min(256);
        }
        let mut model = Model::default();
        model.update(&parts, [], Configuration::bay(false), (&[], &[]), &[]);
        let point = |i: usize| Vec3::new(f64::from(parts[i].x), -1., 8.);
        let ray = Vec3::Z * -1.;
        for slot in [0, 64, 128, 254, 255, 256, 257] {
            assert_eq!(model.hit(point(slot), ray), Some(parts[slot].index));
        }
        let (_, count) = append_poses(
            &mut model.flex,
            &[],
            &parts,
            (Gear::Missing.into(), false),
            [0.; 3],
            |i| {
                Some(flight::PartHeat::uniform(
                    if i == 257 { 1824. } else { 288. },
                    0.,
                ))
            },
            |_, _| None,
        );
        model.active_flex = count as usize;
        assert_eq!(model.flex[0][7], 258.);
        assert_eq!(model.flex[258][7], 1. / 32.);
        model.flex[258][4] = 4.;
        assert_eq!(model.hit(point(257), ray), None);
        assert_eq!(model.hit(point(257) + Vec3::X * 4., ray), Some(256));
        assert_eq!(model.hit(point(1), ray), Some(1));
    }

    #[test]
    fn either_copy_picks_the_ring_and_only_geometry_changes_rebuild_it() {
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        let ring = craft.attach(Part::Booster, 0, 90, 0, 2).unwrap();
        let report = craft.check();
        let mut model = Model::default();
        model.update(
            report.instances(),
            [],
            Configuration::bay(false),
            (&[], &[]),
            &[],
        );
        let revision = model.revision;
        for side in [-1., 1.] {
            let origin = Vec3::new(side * 10., -2.9, 0.);
            assert_eq!(model.hit(origin, Vec3::X * -side), Some(ring));
        }
        model.update(
            report.instances(),
            [],
            Configuration::bay(false),
            (&[], &[]),
            &[],
        );
        assert_eq!(model.revision, revision);
        // Both motors have failed. Only the copy that took an axial
        // blow has a shorter nozzle.
        let mut folds = [PartCrush::default(); 3];
        folds[1].axial = Part::Booster.crush_depth();
        for _ in 0..2 {
            model.update(
                report.instances(),
                [],
                Configuration::bay(false),
                (&[0, 100, 100], &folds),
                &[],
            );
        }
        assert_eq!(model.revision, revision + 1);
        let mut tail = [f32::INFINITY; 2];
        for v in &model.mesh.vertices {
            if v.logical == ring as u32 {
                let i = usize::from(v.pos[0] < 0.);
                tail[i] = tail[i].min(v.pos[1]);
            }
        }
        assert!((tail[0] - tail[1] - Part::Booster.crush_depth()).abs() < 1e-5);
        let bare = craft.removed(ring).unwrap().check();
        model.update(
            bare.instances(),
            [],
            Configuration::bay(false),
            (&[], &[]),
            &[],
        );
        assert_eq!(model.hit(Vec3::new(10., -2.9, 0.), Vec3::X * -1.), Some(0));
        assert_eq!(model.revision, revision + 2);
    }
}
