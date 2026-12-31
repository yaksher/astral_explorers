//! A design consists of a central stack and rings attached to hull walls.
//! One logical part can have several physical instances. Stage geometry is
//! baked once so the bay, flight, mass properties and drag agree after a cut.
mod airfoil;
pub use airfoil::Airfoil;
pub(crate) use airfoil::ChordPoint;
mod assembly;
mod bay;
pub use bay::BayPlate;
mod catalog;
mod clearance;
mod config;
mod engine;
pub use config::{Config, EngineRole};
pub use engine::{EngineCurve, EngineDesign, Propellant, Rating};
mod fairing;
pub use fairing::Fairing;
mod floating;
mod fusion;
pub use fusion::TankWeld;
pub mod graph;
mod hatch;
pub use hatch::{HatchMount, HatchPanel};
mod link_symmetry;
pub(crate) mod routing;
mod save;
mod separator;
pub use separator::SeparationRing;
mod sequence;
mod socket;
pub use socket::Socket;
#[path = "slots.rs"]
mod slots;
pub use slots::Slots;
mod staging;
mod stands;
pub use stands::LaunchStands;
#[path = "structure.rs"]
pub(crate) mod structure;
mod strut;
mod tank;
mod transform;
pub use tank::{Contents, Hardware, TankShape};
mod weld;
mod wing;
use floating::Floating;
pub use strut::Strut;
pub use transform::{Mount, Pose};
pub use weld::WeldSite;
pub use wing::{Wing, WingControl};

/// Outlet properties already resolved by the feed system at assembly.
#[derive(Clone, Copy, Debug)]
pub struct Nozzle {
    pub solid: bool,
    /// Isentropic exit pressure for a designed bell, in atmospheres.
    pub exit_atm: Option<f64>,
}

pub const MAX_STAGES: usize = 32;
use crate::flight::{EARTH_G, G0, Stage};
pub use assembly::{Placement, PlacementError, Source};
use std::f32::consts::TAU;

pub(crate) use catalog::catalogue_stamp;
pub use catalog::{
    AirClass, AirEnvelope, Part, PartCategory, Profile, PropInstallation, Spec, Undercarriage,
    load_parts, parts, stock, stock_content_dir,
};
#[cfg(test)]
use stock::Radial;
use stock::{
    Adapter, Booster, Capsule, Core, Engine, Fin, Gear, Main, Split, SpringRail, SteeringFin, Tank,
};

pub const SYMMETRY: [u8; 6] = [1, 2, 3, 4, 6, 8];
pub const RAIL_DEPTH: f32 = 0.34;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Piece {
    // Populated only on the private clone during an edit of a welded craft.
    previous_slots: weld::CopySlots,
    part: Part,
    turn: u8,
    pose: Pose,
    stage: Option<u8>,
    config: Config,
}
impl Piece {
    fn new(part: Part) -> Self {
        let config = Config::for_part(part);
        Self {
            part: if config.wing.is_some() {
                Part::Wing
            } else {
                part
            },
            previous_slots: weld::CopySlots::default(),
            turn: 0,
            pose: Pose::default(),
            stage: None,
            config,
        }
    }
    fn angle(self) -> f32 {
        f32::from(self.turn) * (TAU / 24.)
    }
}

// Height and azimuth are stored relative to the parent, in cm from its
// midpoint and degrees from +Z. Changing the stack never changes that socket.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Ring {
    // A logical index on the center stack or an earlier ring. Side mounts
    // have one copy on each host, with the same local angle on every copy.
    host: usize,
    socket: Option<Socket>,
    degrees: u16,
    offset: i16,
    copies: u8,
    mirror: bool, // second socket is reflected across the host-local YZ plane
    rail: Option<Part>,
    rail_pose: Pose,
    rail_stage: Option<u8>,
    rail_config: Config,
    // Which piece is attached by its side. Empty rails expose an outward node.
    anchor: usize,
    stack: Vec<Piece>,
}
impl Ring {
    fn len(&self) -> usize {
        self.stack.len() + usize::from(self.rail.is_some())
    }
    fn step(&self) -> f64 {
        std::f64::consts::TAU / f64::from(self.copies)
    }
    fn drops(&self) -> bool {
        self.rail
            .is_some_and(|rail| !self.stack.is_empty() || rail.spec().ejection_energy > 0.)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Craft {
    // First assembled central part. Joints above it point down, those below up.
    root: usize,
    stack: Vec<Piece>,
    rings: Vec<Ring>,
    stage_count: u8,
    floating: Vec<Floating>,
    welds: Vec<[usize; 2]>,
    struts: Vec<Strut>,
    stands: LaunchStands,
}
impl Default for Craft {
    fn default() -> Self {
        let mut craft = Self {
            stack: [Capsule, Tank, Gear, Engine, Split, Adapter, Core, Main]
                .map(Piece::new)
                .to_vec(),
            ..Self::empty()
        };
        // Keep the bells level. Only the outboard fins leave with the solids.
        let rail = craft
            .attach(SpringRail, 6, 90, Core.spec().wall_offset_cm, 2)
            .unwrap();
        let booster = craft.mount(Booster, rail).unwrap();
        // Limit the solids to keep the rails intact during Kestrel's pitch-over.
        craft
            .set_config(
                booster,
                Config {
                    limit: 80,
                    ..Config::for_part(Booster)
                },
            )
            .unwrap();
        craft.attach(SteeringFin, 6, 45, 165, 4).unwrap();
        craft.attach(Fin, booster, 0, 120, 2).unwrap();
        craft
    }
}

#[cfg(test)]
impl Craft {
    /// Two-stage fixture for tests that require unseparated side motors.
    pub(crate) fn direct_boosters() -> Self {
        Self::decode("KSP7 0 AaBaCaDaEaIaFaHa 6,90,115,2,0,0,Ga").unwrap()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Instance {
    pub index: usize,
    pub part: Part,
    pub wing: Option<Wing>,
    pub tank: Option<TankShape>,
    pub engine: Option<EngineDesign>,
    pub fairing: Option<Fairing>,
    pub separator: Option<SeparationRing>,
    pub gimbal_limit: u8,
    pub x: f32,
    pub z: f32,
    pub depth: f32,
    pub angle: f32,
    pub column: usize,
    /// Integral booster fairing is replaced by a flat socket under a stack.
    pub capped: bool,
    /// Outer sleeve fitted between matching support and release rings.
    /// It belongs to the discarded interstage once the engine is exposed.
    /// For a payload fairing this is the permanent ring diameter, retained
    /// after the petals are released.
    pub shroud_width: f32,
    /// Open working end of the column (forward for tractor propellers,
    /// aft otherwise). A loaded rail uses this flag for its free seat.
    pub exposed: bool,
    pub firing: bool,
    pub pose: Pose,
    pub mount: Option<Mount>,
    pub deployed: bool,
    pub floating: bool,
}
impl Instance {
    pub fn solar_output(self) -> f64 {
        if self.part.leaves() > 1 && !self.deployed {
            0.
        } else {
            self.part.spec().solar
        }
    }
    pub fn gimbal_degrees(self) -> f64 {
        self.part.spec().limited_gimbal_degrees(self.gimbal_limit)
    }
    pub fn bottom(self) -> f32 {
        self.depth + self.height()
    }
}

#[derive(Default, Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub struct StackSize {
    pub axial: f32,
    pub overhang: f32,
}
impl StackSize {
    pub fn height(self) -> f32 {
        self.axial + self.overhang
    }
}
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Group {
    pub actions: Vec<usize>,
    pub size: StackSize,
    /// Logical part indices released by this cut.
    pub parts: Vec<usize>,
    pub count: usize,
    /// Whole vehicle just before this cut, including all higher stages.
    pub instances: Vec<Instance>,
    pub stage: Stage,
    pub dv: f64,
    pub twr: f64,
}

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Report {
    /// Editor geometry only. Flight snapshots already retain adjusted inventories.
    #[serde(skip)]
    pub tank_welds: Vec<TankWeld>,
    pub(crate) routing: routing::Routing,
    pub pad: Option<Group>,
    /// Baked layouts are shared across frames until an unscheduled cut.
    pub groups: std::sync::Arc<Vec<Group>>,
    pub mass: f64,
    pub dv: f64,
    pub size: StackSize,
}

reuse_clone!(Report {
    tank_welds,
    routing,
    pad,
    groups,
    mass,
    dv,
    size,
});
impl Report {
    pub fn stages(&self) -> Result<Vec<Stage>, &'static str> {
        if self.groups.is_empty() {
            return Err("The bay is empty");
        }
        self.fairing_clearance()?;
        clearance::rotor::check(self.instances())?;
        Ok(self.groups.iter().map(|g| g.stage.clone()).collect())
    }
    pub fn twr(&self) -> f64 {
        self.groups.last().map_or(0., |g| g.twr)
    }
    pub fn instances(&self) -> &[Instance] {
        self.pad
            .as_ref()
            .or_else(|| self.groups.last())
            .map_or(&[], |g| &g.instances)
    }
}

impl Craft {
    /// A direct-descent lunar lander on three expendable Saturn stages.
    pub fn lunar() -> Self {
        Self::decode(include_str!("../examples/saturn-v.craft")).expect("Saturn V")
    }

    /// A crewed, wheel-free trainer with sixteen independently aimed R-4Ds.
    pub fn rcs_trainer() -> Self {
        Self::decode(include_str!("../examples/rendezvous.craft")).expect("R-4D trainer")
    }

    /// The practice target uses the same stack without the radial jets.
    pub fn rcs_target() -> Self {
        Self {
            stack: Self::rcs_trainer().stack,
            ..Self::empty()
        }
    }

    pub fn docking_trainer() -> Self {
        Self::docking_capsule(Part::DockingRing)
    }

    pub fn station_visitor() -> Self {
        Self::docking_capsule(Part::DragonDockingPort)
    }

    pub fn solar_station() -> Self {
        Self::decode(include_str!("../examples/solar-station.craft")).expect("orbital laboratory")
    }

    /// Match the Mercury recovery socket to the selected docking ring.
    fn docking_capsule(fitting: Part) -> Self {
        let mut craft = Self::rcs_trainer();
        let port = fitting.spec().width;
        let shoulder = craft.check().instances()[0].hardware().top_width;
        craft.insert(Part::LunarTaper, 0).expect("port support");
        let mut collar = craft.config(0).unwrap();
        collar.tank = Some(TankShape {
            top_um: TankShape::micrometres(port),
            bottom_um: TankShape::micrometres(shoulder),
            height_um: 500_000,
            ..TankShape::for_part(Part::LunarTaper).expect("adjustable adapter")
        });
        craft.set_config(0, collar).expect("fit port support");
        craft.insert(fitting, 0).expect("docking ring");
        craft
    }

    pub(crate) fn suit() -> Self {
        Self {
            stack: vec![Piece::new(Part::suit())],
            ..Self::empty()
        }
    }

    pub fn root(&self) -> usize {
        self.root
    }

    pub const fn empty() -> Self {
        Self {
            root: 0,
            stack: Vec::new(),
            rings: Vec::new(),
            stage_count: 0,
            floating: Vec::new(),
            welds: Vec::new(),
            struts: Vec::new(),
            stands: LaunchStands::new(),
        }
    }
    pub fn is_empty(&self) -> bool {
        self.stack.is_empty()
    }
    pub fn stack_len(&self) -> usize {
        self.stack.len()
    }
    pub fn count(&self) -> usize {
        self.stack.len()
            + self
                .rings
                .iter()
                .map(|r| r.len() * usize::from(r.copies))
                .sum::<usize>()
    }

    // Translate the logical parent ID into the corresponding physical copy
    // in the full pad layout. Staging, welding, fuel and joints share it.
    fn host_slot(&self, ring: &Ring, copy: u8) -> usize {
        if ring.host < self.stack.len() {
            return ring.host;
        }
        let mut logical = self.stack.len();
        let mut slot = logical;
        for parent in &self.rings {
            if ring.host < logical + parent.len() {
                return slot + usize::from(copy) * parent.len() + (ring.host - logical);
            }
            logical += parent.len();
            slot += usize::from(parent.copies) * parent.len();
        }
        unreachable!("validated radial parent")
    }

    // A picked socket is stored in parent coordinates. Resolve it before
    // the rail or payload applies its own offset and rotation. A nested
    // host already carries the azimuth of its physical copy.
    fn skin_frame(
        &self,
        ring: &Ring,
        copy: u8,
        host: Instance,
    ) -> Option<([f32; 3], [[f32; 3]; 3])> {
        let socket = ring.socket?;
        let reflected = ring.mirror && copy == 1;
        let turn = f32::from(ring.degrees).to_radians();
        let phase = if ring.host < self.stack.len() && !ring.mirror {
            (ring.step() * f64::from(copy)) as f32
        } else {
            0.
        };
        Some(socket.frame(
            host,
            phase + if reflected { -turn } else { turn },
            reflected,
        ))
    }

    fn layout(&self) -> Vec<Instance> {
        let mut out = Vec::with_capacity(self.count());
        let mut depth = 0.;
        for (index, p) in self.stack.iter().enumerate() {
            out.push(Instance {
                index,
                part: p.part,
                wing: p.config.wing,
                tank: p.config.tank,
                engine: p.config.engine,
                fairing: p.config.fairing,
                separator: p.config.separator,
                deployed: p.config.deployed,
                gimbal_limit: p.config.gimbal_limit,
                x: 0.,
                z: 0.,
                depth,
                angle: p.angle(),
                column: 0,
                capped: index > 0 && p.part.booster(),
                shroud_width: p.config.fairing.map_or(0., Fairing::ring_width),
                exposed: p.part.exposed_at(index, self.stack.len()),
                firing: false,
                pose: p.pose,
                mount: None,
                floating: false,
            });
            depth += p.config.hardware(p.part).height;
        }
        if !out.is_empty() {
            transform::mount_column(&mut out, self.root);
        }
        Instance::fit_shrouds(&mut out);
        let mut column = 0;
        let mut first = self.stack.len();
        for ring in &self.rings {
            let origin = out[self.host_slot(ring, 0)];
            let spec = origin.hardware();
            let wall = spec.wall_at(ring.offset);
            let center = origin.depth + wall.depth;
            let skin = wall.radius;
            let start = if let Some(p) = self.stack.get(ring.host) {
                (15. * f64::from(p.turn) + f64::from(ring.degrees)).to_radians()
            } else {
                f64::from(origin.angle) + f64::from(ring.degrees).to_radians()
            };
            let step = ring.step();
            for copy in 0..ring.copies {
                let host = out[self.host_slot(ring, copy)];
                let reflected = ring.mirror && copy == 1;
                let sign = if reflected { -1. } else { 1. };
                let azimuth = if ring.mirror {
                    // Nested hosts already carry their own reflected turn. A
                    // center host keeps its original attachment frame on both sides.
                    f64::from(host.angle) + sign * f64::from(ring.degrees).to_radians()
                } else {
                    start + step * f64::from(copy)
                };
                let angle = azimuth as f32;
                // Opposite attachment radii are exact negatives before
                // placement edits. Rounding two independent angles to
                // f32 first adds a small net moment to a balanced ring.
                let half = ring.copies / 2;
                let opposite = ring.copies.is_multiple_of(2) && copy >= half;
                let phase = if opposite { copy - half } else { copy };
                let (s, c) = (start + step * f64::from(phase)).sin_cos();
                let (s, c) = if ring.mirror {
                    let (s, c) = azimuth.sin_cos();
                    (s as f32, c as f32)
                } else if opposite {
                    (-s as f32, -c as f32)
                } else {
                    (s as f32, c as f32)
                };
                let seat = self.skin_frame(ring, copy, host);
                let mut parent = host;
                if let Some(part) = ring.rail {
                    column += 1;
                    let radius = skin + part.spec().mount_depth * 0.5;
                    let mut rail = Instance {
                        index: first,
                        part,
                        wing: None,
                        tank: None,
                        engine: None,
                        fairing: None,
                        separator: None,
                        gimbal_limit: 100,
                        x: host.x + s * radius,
                        z: host.z + c * radius,
                        depth: center - part.spec().height * 0.5,
                        angle,
                        column,
                        capped: false,
                        shroud_width: 0.,
                        exposed: true,
                        firing: false,
                        pose: ring.rail_pose.for_copy(reflected),
                        mount: None,
                        deployed: false,
                        floating: false,
                    };
                    if let Some((point, frame)) = seat {
                        rail.follow_socket(point, frame);
                    } else {
                        rail.follow_wall(host, wall, angle);
                    }
                    rail.pivot_at_wall();
                    out.push(rail);
                    parent = rail;
                }
                if ring.stack.is_empty() {
                    continue;
                }
                column += 1;
                let root = ring.stack[ring.anchor];
                let clearance = wall.clearance(spec.width);
                let gap = ring.rail.map_or(clearance, |part| part.spec().mount_depth);
                let span = root.config.wing.map_or_else(
                    || {
                        root.config.tank.map_or_else(
                            || root.part.wall_depth(),
                            |t| {
                                if root.part.box_member() {
                                    t.bottom()
                                } else {
                                    t.width()
                                }
                            },
                        )
                    },
                    |w| w.span() as f32,
                );
                let height = root.config.wing.map_or_else(
                    || root.config.hardware(root.part).height,
                    |w| w.root() as f32,
                );
                let radius = skin + gap + span * 0.5;
                let mut top = center
                    - height * 0.5
                    - ring.stack[..ring.anchor]
                        .iter()
                        .map(|p| p.config.hardware(p.part).height)
                        .sum::<f32>();
                let start = out.len();
                for (i, p) in ring.stack.iter().enumerate() {
                    out.push(Instance {
                        index: first + usize::from(ring.rail.is_some()) + i,
                        part: p.part,
                        // Local +X reverses under a mirror. Keep the upper
                        // face toward the host's +Z on a horizontal pair.
                        wing: p.config.wing.map(|mut wing| {
                            if ring.mirror && (reflected != (ring.degrees < 180)) {
                                wing.airfoil = wing.airfoil.map(Airfoil::flipped);
                            }
                            wing
                        }),
                        tank: p.config.tank.map(|mut t| {
                            if reflected {
                                t.skew_cm[0] = -t.skew_cm[0];
                            }
                            t
                        }),
                        engine: p.config.engine,
                        fairing: p.config.fairing,
                        separator: p.config.separator,
                        deployed: p.config.deployed,
                        gimbal_limit: p.config.gimbal_limit,
                        x: host.x + s * radius,
                        z: host.z + c * radius,
                        depth: top,
                        angle: angle + sign as f32 * p.angle(),
                        column,
                        capped: i > 0 && p.part.booster(),
                        shroud_width: p.config.fairing.map_or(0., Fairing::ring_width),
                        exposed: p.part.exposed_at(i, ring.stack.len()),
                        firing: false,
                        pose: p.pose.for_copy(reflected),
                        mount: None,
                        floating: false,
                    });
                    top += p.config.hardware(p.part).height;
                }
                let anchor = &mut out[start + ring.anchor];
                if let Some((mut point, frame)) = seat {
                    if ring.rail.is_some() {
                        point =
                            parent.point([0., -parent.height() * 0.5, parent.wall_depth() * 0.5]);
                        let axes = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]
                            .map(|axis| parent.direction(axis));
                        anchor.follow_socket(point, axes);
                    } else {
                        anchor.follow_socket(point, frame);
                    }
                } else if ring.rail.is_some() {
                    anchor.follow(parent);
                } else {
                    anchor.follow_wall(host, wall, angle);
                }
                // Use the same opposite vectors for the surface normals as
                // for the sockets. Recomputing sin/cos of the rounded angle
                // introduces an asymmetric lift and moment near stall.
                if anchor.wing.is_some() && anchor.mount.is_none() {
                    anchor.mount = Some(Mount::radial((s, c)));
                }
                anchor.pivot_at_wall();
                transform::mount_column(&mut out[start..], ring.anchor);
                Instance::fit_shrouds(&mut out[start..]);
            }
            first += ring.len();
        }
        out
    }
}
