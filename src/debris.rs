//! Motion after a real cut. A connected branch stays one independent body.
//! Integrate independently between encounters, with the same accepted
//! boundaries as the piloted craft whenever a contact may interrupt flight.
use super::{contact::Hull, ground::Parked, *};
#[path = "cannon.rs"]
mod cannon;
#[path = "ejection.rs"]
mod ejection;
#[path = "debris_leak.rs"]
mod leak;
#[path = "meteors.rs"]
mod meteors;
#[path = "debris_parallel.rs"]
mod parallel;
#[cfg(test)]
#[path = "debris_air.rs"]
mod release_air;
use crate::{
    airframe::{Loads, Properties},
    craft::{
        Instance,
        routing::ReleasedFeed,
        structure::{Mobility, Port, Release, TornSection},
    },
};
pub(super) use parallel::workers;

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
enum Motion {
    Free(Option<Coast>),
    Rest(Parked),
}

/// A singleton has no internal degrees of freedom. Only a released
/// assembly needs to carry live material history and residual impulses.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct Frame {
    structure: Structure,
    stress: Stress,
    pending: Vec<Impact>,
    transmitting: bool,
}

reuse_clone!(Frame {
    structure,
    stress,
    pending,
    transmitting
});

fn inventory(feed: &ReleasedFeed) -> Stage {
    let mut stage = Stage::new(false, false);
    stage.loads.extend(feed.masses());
    stage
}

impl Frame {
    fn transient(&self) -> bool {
        self.transmitting || self.structure.vibrating()
    }

    fn advance(
        &mut self,
        feed: &ReleasedFeed,
        omega: Vec3,
        loads: &mut [Loads],
        interval: crate::craft::structure::ResponseInterval<'_>,
    ) -> f64 {
        let dt = interval.dt;
        let fuel = feed.mass_slice();
        let row = (0, &fuel[..]);
        if !self.transient() {
            self.stress = self.structure.update_row(row, omega, loads, dt);
            return dt;
        }
        let (stress, elapsed) =
            self.structure
                .respond_row(row, omega, loads, &mut self.pending, interval, |_, _| {});
        self.stress = stress;
        if self.transmitting {
            ground::transmit(&mut self.pending, &mut self.transmitting, loads, elapsed);
        }
        elapsed
    }
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct Debris {
    pub pos: Vec3,
    pub vel: Vec3,
    pub time: f64,
    born_at: f64,
    pub body: Body,
    motion: Motion,
    // A trial can mark a split or strike. Only the accepted world publishes it.
    rock: Option<meteors::Rock>,
    attitude: Attitude,
    instances: Vec<Instance>,
    props: Properties,
    airframe: Airframe,
    feed: ReleasedFeed,
    recovery: recovery::Recovery,
    hull: Hull,
    gear: Gear,
    gear_groups: gear::GearGroups,
    frame: Option<Box<Frame>>,
    loss: Vec<f64>,
    crush: contact::Crush,
    pub(super) thermal: crate::thermal::Thermal,
    pub(super) feedback: feedback::History,
    #[serde(skip)]
    pub(super) earthworks: Vec<ground_damage::Mark>,
    quiet: f64,
}

reuse_clone!(Debris {
    pos,
    vel,
    time,
    born_at,
    body,
    motion,
    rock,
    attitude,
    instances,
    props,
    airframe,
    recovery,
    feed,
    hull,
    gear,
    gear_groups,
    frame,
    loss,
    crush => copy_fragment,
    thermal,
    feedback,
    earthworks,
    quiet,
});

// Both the piloted vehicle and a previously released branch can lose
// fittings. They must cut in the same frame with the same physical IDs.
struct Parent<'a> {
    instances: &'a [Instance],
    hull: &'a Hull,
    structure: &'a Structure,
    row: usize,
    pending: &'a [Impact],
    transmitting: bool,
    loss: &'a [f64],
    crush: &'a contact::Crush,
    thermal: &'a crate::thermal::Thermal,
    recovery: &'a recovery::Recovery,
    attitude: &'a Attitude,
    props: Properties,
    gear: Gear,
    gear_groups: &'a gear::GearGroups,
    time: f64,
    body: Body,
    grounded: bool,
    pos: Vec3,
    vel: Vec3,
}

impl Debris {
    // Mask bits refer to the physical slots *before* the cut. A logical
    // part index alone would merge copies on different radial columns.
    fn split(f: &Flight, mut before: Properties, mask: &Slots, shared: &Slots) -> Self {
        let row = f.physical_row();
        let (parent, center) = f.geometry(before);
        let (instances, source) = if f.status == Status::Pad {
            // Before ignition all physical parts are present, including
            // any cuts in the first row. No motor has fired yet.
            (f.layout.instances(), f.stages.len())
        } else {
            (f.group(row).instances.as_slice(), row)
        };
        let feed = f.layout.routing.release(source, mask, f.valves());
        before.center = center;
        let parent = Parent {
            instances,
            hull: parent,
            structure: &f.structure,
            row,
            pending: &f.ground.pending,
            transmitting: f.ground.transmitting,
            loss: &f.ground.loss,
            crush: &f.ground.crush,
            thermal: &f.thermal,
            recovery: &f.recovery,
            attitude: &f.attitude,
            props: before,
            gear: f.gear(),
            gear_groups: &f.gear_groups,
            time: f.time,
            body: f.body,
            grounded: f.grounded(),
            pos: f.pos,
            vel: f.vel,
        };
        Self::assemble(&parent, mask, feed, shared)
    }

    /// Build one intact, unfired assembly in a free inertial pose.
    pub(super) fn unfired(f: &Flight, basis: rotation::Basis) -> Self {
        debug_assert_eq!(f.status, Status::Pad);
        let mask = Slots::all(f.layout.instances().len());
        let mut piece = Self::split(f, f.airframe.properties(&f.stages), &mask, &Slots::new());
        piece.attitude.basis = basis;
        piece.attitude.momentum = Vec3::ZERO;
        debug_assert_eq!(piece.feed.thrust, 0.);
        piece
    }

    fn assemble(p: &Parent<'_>, mask: &Slots, mut feed: ReleasedFeed, shared: &Slots) -> Self {
        let count = mask.len();
        let mut instances = Vec::with_capacity(count);
        let mut loss = Vec::with_capacity(count);
        let mut pending = Vec::with_capacity(if count > 1 { count } else { 0 });
        for i in mask.iter() {
            if count > 1 {
                pending.push(p.pending[i]);
            }
            loss.push(p.loss[p.hull.id(i)]);
            instances.push(p.instances[i]);
        }
        Instance::refit_exposure(&mut instances);
        let crush = p.crush.fragment(p.hull, mask, shared);
        let torn = shared
            .first()
            .and_then(|slot| mask.iter().position(|i| i == slot));
        // The parent inventory already describes the retained side.
        // Only a newly cut member needs the complementary dry mass.
        if let Some(i) = torn {
            let spec = instances[i].hardware();
            feed.set_section_mass(i, crush.section(i).dry_share(spec) * spec.dry);
        }
        let mut airframe = Airframe::fragment(&instances);
        // Fragment geometry comes from the immutable design. Keep the
        // actual mass of discharged magazines and unoccupied cabins.
        for slot in 0..count {
            airframe.set_dry_mass(0, slot, feed.dry_mass(slot));
        }
        let mut hull = Hull::new(&instances);
        let structure = (count > 1).then(|| p.structure.component(p.row, mask));
        if let Some(structure) = &structure {
            for (slot, parent, id) in structure.attachments(0) {
                hull.set_link(slot, parent, id);
            }
        }
        hull.apply_wear(&loss, &crush);
        // This also covers a newly torn survivor when a previously
        // released assembly breaks. It has no complementary mask.
        if !hull.folds().is_empty() {
            for (i, (old, pulse)) in mask.iter().zip(&mut pending).enumerate() {
                p.hull.shift_pulse(old, hull.folds()[i], pulse);
            }
        }
        let frame = structure.map(|mut structure| {
            if let Some(i) = torn {
                structure.set_dry_mass(i, feed.dry_mass(i));
            }
            structure.fit_torn_sections(0, 0, &instances, hull.folds());
            let stress = structure.retained(&[inventory(&feed)]);
            Box::new(Frame {
                structure,
                stress,
                pending,
                transmitting: p.transmitting,
            })
        });
        let changed = if let Some(f) = &frame {
            hull.articulate(f.structure.poses(), &f.structure.rig)
        } else {
            let slot = mask.first().unwrap();
            let id = p.hull.id(slot);
            let rig = p
                .structure
                .rig
                .get(id)
                .map_or(&[][..], std::slice::from_ref);
            let pose = p.structure.poses()[id];
            if hull
                .folds()
                .first()
                .is_some_and(|fold| fold.section != ShellSection::Whole)
                && p.hull
                    .folds()
                    .get(slot)
                    .is_none_or(|fold| fold.section == ShellSection::Whole)
            {
                hull.inherit_torn_pose(pose, rig)
            } else {
                hull.articulate(&[pose], rig)
            }
        };
        if changed {
            hull.update_sites(&mut airframe, 0);
        }
        let props = airframe.moments(0, feed.masses());
        let mut gear = p.gear;
        let mut gear_groups = p.gear_groups.retained(gear, &instances);
        if airframe.damage_gear(0, &hull.damage) {
            let rig = frame
                .as_ref()
                .map_or(&[][..], |f| f.structure.rig.as_slice());
            gear_groups.fit(&mut gear, &hull, rig);
        } else {
            gear = Gear::Missing;
            gear_groups = Default::default();
        }

        // The old model origin stays fixed. Match the velocity field at
        // every material point, including the tangential speed of a rail.
        let mut attitude = Attitude::new(count);
        attitude.basis = p.attitude.basis;
        let offset = props.center - p.props.center;
        let pos = p.pos + attitude.basis.world(offset);
        let vel = if p.grounded {
            attitude.match_surface_spin(p.body, props.inertia);
            let primary = p.body.center(p.time);
            primary.v + p.body.surface_velocity(pos - primary.r)
        } else {
            attitude.momentum = p.attitude.momentum;
            attitude.retain_rate(p.props.inertia, props.inertia);
            let spin = p.attitude.omega(p.props.inertia);
            p.vel + attitude.basis.world(spin.cross(offset))
        };
        let mut thermal = p.thermal.fragment(
            &instances,
            frame.as_ref().map(|f| &f.structure),
            mask,
            |i| p.hull.id(i),
            |id| crush.section(id),
        );
        // Only a newly torn wall changes its local coordinates. A
        // later cut of an already halved member must copy all eight cells.
        if let Some(id) = torn {
            thermal.retain_section(id, crush.section(id), instances[id].hardware());
        }
        let mut piece = Self {
            thermal,
            recovery: p.recovery.fragment(p.hull, mask),
            feedback: Default::default(),
            earthworks: Vec::new(),
            pos,
            vel,
            time: p.time,
            born_at: p.time,
            body: p.body,
            motion: Motion::Free(None),
            rock: (instances.len() == 1 && instances[0].part.natural())
                .then_some(meteors::Rock::Intact),
            attitude,
            instances,
            props,
            airframe,
            feed,
            hull,
            gear,
            gear_groups,
            frame,
            loss,
            crush,
            quiet: 0.,
        };
        piece.refresh_engines();
        piece
    }

    fn torn_section(&self, mask: &Slots, shared: &Slots) -> Option<TornSection> {
        let slot = shared.first()?;
        let i = mask.iter().position(|old| old == slot)?;
        let (center, own) = self.airframe.member_mass_frame(0, i);
        Some(TornSection {
            slot,
            dry: self.feed.dry_mass(i),
            center,
            own,
        })
    }

    fn receive(&mut self, center: Vec3, extra: Momentum) {
        let offset = self.props.center - center;
        let basis = self.attitude.basis;
        self.vel = self.vel + basis.world(extra.linear) * self.props.mass.recip();
        self.attitude.momentum =
            self.attitude.momentum + basis.world(extra.angular - offset.cross(extra.linear));
        if extra.linear != Vec3::ZERO {
            self.refresh_moved_air();
        }
    }

    pub(super) fn can_split(&self) -> bool {
        // A certified clear coast excludes ground impact, but a hot
        // singleton can still rupture before the end of the interval.
        !self.parked()
            && (self.frame.is_some()
                || self.crush.forming()
                || self.thermal.active()
                    && (self.instances[0].part.spec().fuel > 0.
                        || self.instances[0].part.spec().burst_energy > 0.))
    }

    pub(super) fn feed_change(&self) -> f64 {
        self.time + self.feed.duration
    }

    pub(super) fn static_elastic(&self) -> bool {
        self.frame
            .as_ref()
            .is_some_and(|f| !f.transient() && f.stress.utilization <= 1.)
    }

    /// No transient or stored elastic response can move these pieces
    /// on an unpowered, non-rotating arc above the atmosphere.
    pub(super) fn quiet_frame(&self) -> bool {
        self.frame
            .as_ref()
            .is_none_or(|f| !f.transient() && f.stress.elastic_energy == 0. && f.stress.flex == 0.)
    }

    fn failed(&self) -> bool {
        self.frame.as_ref().is_some_and(|f| f.stress.damage >= 1.)
    }

    // Keep the first member's stable body ID. Append the other connected
    // components only after *all* bodies have reached the same epoch.
    fn fracture(&mut self, others: &mut Vec<Debris>) -> f64 {
        let frame = self.frame.as_mut().unwrap();
        let mut cuts = frame.structure.failed_release(0);
        self.feedback.fractures(
            self.time,
            State {
                r: self.pos,
                v: self.vel,
            },
            self.props,
            &self.attitude,
            false,
            frame.structure.reactions(0),
        );
        if let Some(t) = frame
            .structure
            .split_wall(0, &mut cuts, &self.instances, |slot| {
                self.hull.current_fold(slot, &self.crush)
            })
        {
            self.crush.divide(t.id, t.fore);
            self.loss[t.id] = 1.;
            self.feed.divide(t.slot, t.share);
            frame.pending[t.slot].halve();
        }
        if let Some(paths) = frame.structure.feed_paths(0) {
            self.feed.restrict(paths);
        }
        let p = Parent {
            instances: &self.instances,
            hull: &self.hull,
            structure: &frame.structure,
            row: 0,
            pending: &frame.pending,
            transmitting: frame.transmitting,
            loss: &self.loss,
            crush: &self.crush,
            thermal: &self.thermal,
            recovery: &self.recovery,
            attitude: &self.attitude,
            props: self.props,
            gear: self.gear,
            gear_groups: &self.gear_groups,
            time: self.time,
            body: self.body,
            grounded: false,
            pos: self.pos,
            vel: self.vel,
        };
        let mut keep = Slots::all(self.instances.len());
        let mut retained = Momentum::default();
        let fuel = self.feed.mass_slice();
        others.reserve(cuts.components().len());
        for mask in cuts.components() {
            keep -= mask;
            let mut piece = Self::assemble(&p, mask, self.feed.subset(mask), &cuts.shared);
            let torn = piece.torn_section(mask, &cuts.shared);
            let extra = frame
                .structure
                .carried(0, &fuel, p.props.center, mask, torn);
            piece.receive(p.props.center, extra);
            retained.linear = retained.linear - extra.linear;
            retained.angular = retained.angular - extra.angular;
            others.push(piece);
        }
        keep |= &cuts.shared;
        let mut survivor = Self::assemble(&p, &keep, self.feed.subset(&keep), &Slots::new());
        if let Some(slot) = cuts.shared.first() {
            let id = keep.iter().position(|i| i == slot).unwrap();
            survivor.thermal.retain_section(
                id,
                survivor.crush.section(id),
                survivor.instances[id].hardware(),
            );
        }
        survivor.born_at = self.born_at;
        survivor.feedback = std::mem::take(&mut self.feedback);
        survivor.earthworks = std::mem::take(&mut self.earthworks);
        survivor.receive(p.props.center, retained);
        *self = survivor;
        cuts.energy
    }

    /// World epoch when this assembly separated. A later fracture gives
    /// new pieces their own epoch while the retained part keeps its age.
    pub fn born_at(&self) -> f64 {
        self.born_at
    }

    pub fn immersion(&self) -> Option<Immersion> {
        self.attitude.immersion()
    }
    /// Immutable rest geometry plus live engine flags. Apply part_poses
    /// before the whole fragment's transform, exactly as for the pilot.
    pub fn instances(&self) -> &[Instance] {
        &self.instances
    }
    pub fn part_poses(&self) -> &[PartPose] {
        self.hull.poses()
    }
    pub fn part_crush(&self) -> &[PartCrush] {
        self.hull.folds()
    }
    pub fn impact_damage(&self) -> &[u8] {
        &self.hull.damage
    }
    pub fn part_heat(&self, slot: usize) -> Option<PartHeat> {
        self.thermal.part(Some(0), slot)
    }
    pub fn entry_heating(&self) -> Option<EntryHeating> {
        if self.parked() || self.destroyed() {
            return None;
        }
        let state = State {
            r: self.pos - self.body.position(self.time),
            v: self.vel - self.body.velocity(self.time),
        };
        let air = self
            .attitude
            .air(&self.airframe, self.props, self.gear_groups.view(self.gear));
        let (mut heating, absorbed) =
            air.entry_heating(self.body, state, &self.thermal, self.instances.len())?;
        heating.ablation_rate = self.ablation_power(absorbed) / meteors::ABLATION_J_PER_KG;
        Some(heating)
    }
    pub(super) fn pulse_work(&mut self, source: &mut [Loads]) -> Option<f64> {
        let Some(frame) = self.frame.as_deref_mut() else {
            return Some(0.);
        };
        frame
            .structure
            .pulse_work(0, &self.feed.mass_slice(), source)
    }

    #[cfg(test)]
    pub(super) fn axial_work(&self) -> f64 {
        self.crush.axial_work(&self.hull)
    }
    pub fn pending_work(&self) -> f64 {
        self.frame
            .as_ref()
            .map_or(0., |f| f.pending.iter().map(|p| p.joules).sum())
    }
    pub fn stress(&self) -> Option<Stress> {
        self.frame.as_ref().map(|f| f.stress.clone())
    }
    pub fn attachment_loads(&self) -> impl Iterator<Item = AttachmentLoad> + '_ {
        self.frame.iter().flat_map(|f| f.structure.reactions(0))
    }
    pub fn struts(&self) -> impl Iterator<Item = ([usize; 2], [Vec3; 2])> + Clone + '_ {
        self.frame.iter().flat_map(|f| f.structure.struts(0))
    }
    pub fn gear(&self) -> Gear {
        self.gear
    }

    pub fn gears(&self) -> gear::GearView<'_> {
        self.gear_groups.view(self.gear)
    }

    pub fn part_gear(&self, slot: usize) -> Gear {
        if self
            .instances
            .get(slot)
            .is_some_and(|v| v.part.deployable_gear())
        {
            self.gears().at(slot)
        } else {
            Gear::Missing
        }
    }

    pub(super) fn limit_gear(&mut self, speed: f64) {
        self.gear_groups.map(&mut self.gear, |s| s.reduced(speed));
    }
    pub fn center_of_mass(&self) -> Vec3 {
        self.props.center
    }
    pub(super) fn high_energy(&self, arc: Arc) -> bool {
        arc.high_energy(self.props.mass, &self.attitude, self.props.inertia)
    }
    pub fn mass(&self) -> f64 {
        self.props.mass
    }
    pub fn propellants(&self, slot: usize) -> Option<[f64; 3]> {
        self.feed.amounts(slot)
    }
    pub fn nozzle(&self, slot: usize) -> crate::craft::Nozzle {
        self.feed.nozzle(slot)
    }
    pub fn engine_rating(&self, slot: usize) -> crate::craft::Rating {
        self.feed.rating(slot)
    }
    /// Live thrust in newtons, with the command at separation already applied.
    pub fn engine_output(&self, slot: usize) -> f64 {
        self.feed.output(slot)
    }
    pub fn propeller_angle(&self, slot: usize) -> Option<f64> {
        self.feed.rotor_angle(slot, self.time)
    }
    pub fn propeller_hz(&self, slot: usize) -> Option<f64> {
        self.feed.rotor_hz(slot, self.time)
    }
    pub fn pressure_atm(&self) -> f64 {
        self.feed.pressure_atm
    }
    // A kick can cross a duct limit with no wear and no elapsed time. The
    // zero-length plan updates both the live reading and the next burn's
    // inlet, without consuming fuel or advancing the combustor.
    fn refresh_moved_air(&mut self) {
        if self.feed.needs_air() {
            self.refresh_engines();
        }
    }
    fn refresh_engines(&mut self) {
        self.refresh_engines_at(&Arc::new(self.body, self.time, self.pos, self.vel, None));
    }
    fn refresh_engines_at(&mut self, arc: &Arc) {
        self.feed.pressure_atm = atmosphere::pressure_atm(arc.body, arc.local.r);
        if self.feed.needs_air() {
            self.feed.inlet_air =
                atmosphere::inlet_air(arc.body, arc.local.r, arc.local.v, self.attitude.basis);
        }
        self.plan_engines(arc.time, 0.);
    }
    fn plan_engines(&mut self, now: f64, dt: f64) -> (Vec<(usize, f64)>, bool) {
        let burn = self.feed.plan_during(&self.hull.damage, now, dt);
        self.airframe.set_outputs(0, &burn.outputs);
        for (v, &force) in self.instances.iter_mut().zip(&burn.outputs) {
            v.firing = force > 0.;
        }
        (burn.drives, burn.ramping)
    }
    pub fn radius(&self) -> f64 {
        self.hull.radius(self.props.center)
    }
    pub fn basis(&self) -> [Vec3; 3] {
        let b = self.attitude.basis;
        [b.right, b.nose, b.right.cross(b.nose)]
    }
    pub fn angular_velocity(&self) -> Vec3 {
        self.attitude.omega(self.props.inertia)
    }
    /// Spin about this fragment's center, in inertial axes (kg m²/s).
    pub fn angular_momentum(&self) -> Vec3 {
        self.attitude.momentum
    }
    pub(super) fn pressure_loss(&self) -> bool {
        !self.body.is_solid() && self.parked() && self.hull.damage.iter().all(|&v| v == 100)
    }

    pub fn parked(&self) -> bool {
        matches!(self.motion, Motion::Rest(_))
    }

    pub fn sample(&self) -> Sample {
        Sample {
            pos: self.pos,
            vel: self.vel,
            time: self.time,
            body: self.body,
        }
    }

    fn coast(&self) -> Option<Coast> {
        match self.motion {
            Motion::Free(c) => c,
            Motion::Rest(_) => None,
        }
    }

    pub fn coast_epoch(&self) -> Option<f64> {
        self.coast().map(|c| c.epoch)
    }

    /// Project a passive target using its own epoch, hull and drag.
    /// As for the pilot, assume cutoff now and no intervening collisions.
    pub fn forecast_into(&self, out: &mut Forecast, terrain: &Terrain) {
        let sweep = Sweep::new(
            &self.hull,
            terrain,
            self.props.center,
            &self.attitude,
            self.gear_groups.view(self.gear),
            self.props.inertia,
            None,
        );
        let idle = Burn {
            fluid: FluidForce::Sample,
            air: self
                .attitude
                .air(&self.airframe, self.props, self.gear_groups.view(self.gear)),
            force: 0.,
            direction: Vec3::ZERO,
            mass: self.props.mass,
            flow: 0.,
        };
        Arc::new(self.body, self.time, self.pos, self.vel, self.coast()).forecast(
            out,
            sweep,
            idle,
            terrain,
            !self.parked() && self.immersion().is_none(),
            Default::default(),
        );
    }

    pub(super) fn can_park(&self) -> bool {
        !self.crush.forming() && self.frame.as_ref().is_none_or(|f| f.stress.damage < 1.)
    }
    pub(super) fn park_on_hardware(&mut self) {
        let arc = Arc::new(self.body, self.time, self.pos, self.vel, None);
        self.settle(arc);
        self.follow_support(self.time);
    }

    fn settle(&mut self, arc: Arc) {
        if let Some(f) = &mut self.frame {
            f.structure.settle(&mut f.stress, &mut f.pending);
            f.transmitting = false;
        }
        self.motion = Motion::Rest(Parked::new(arc, self.attitude.basis));
    }

    pub(super) fn invalidate_support(&mut self) {
        self.wake();
        self.hull.invalidate_surface(self.time);
        self.attitude.water = None;
        self.quiet = 0.;
    }

    pub(super) fn wake(&mut self) {
        if self.parked() {
            self.motion = Motion::Free(None);
            self.quiet = 0.;
        }
    }

    pub(super) fn attenuate(&mut self, factor: f64) {
        if let Some(f) = &mut self.frame {
            f.structure.attenuate(0, &mut f.stress, factor);
        }
    }

    pub(super) fn ground_onset(&self) -> f64 {
        self.hull.onset()
    }

    fn contact_field(&self) -> impulse::Field<'_> {
        self.frame
            .as_deref()
            .filter(|_| !self.parked())
            .map(|f| impulse::Field::new(&f.structure, 0, &f.stress))
            .unwrap_or_default()
    }

    pub(super) fn thrust_force(&self) -> Vec3 {
        self.attitude.basis.world(self.airframe.thrust_axis(0)) * self.feed.thrust
    }

    pub(super) fn collider(&self) -> intercraft::View<'_> {
        intercraft::View {
            coast: self.coast(),
            stationary: if let Motion::Rest(p) = self.motion {
                Some(p)
            } else {
                None
            },
            hull: &self.hull,
            field: self.contact_field(),
            basis: self.attitude.basis,
            props: self.props,
            spin: self.attitude.basis.world(self.angular_velocity()),
            pos: self.pos,
            vel: self.vel,
            body: self.body,
            gear: self.gear,
            gears: self.gears(),
            rest: self.parked(),
            thrust: self.feed.thrust,
        }
    }

    fn record_failures(&mut self, time: f64, state: State, burned: &Slots) {
        feedback::Assembly {
            hull: &self.hull,
            props: self.props,
            attitude: &self.attitude,
            loss: &self.loss,
            failed: self.thermal.failed(),
            time,
            state,
            cockpit: false,
        }
        .failures(&mut self.feedback, burned);
    }

    fn apply_wear(&mut self, time: f64, state: State) {
        self.record_failures(time, state, &Slots::new());
        if let Some(f) = &mut self.frame
            && f.transmitting
        {
            self.hull.shift_pending(&self.crush, &mut f.pending);
        }
        self.hull.apply_wear(&self.loss, &self.crush);
        if !self.hull.folds().is_empty() {
            if let Some(f) = &mut self.frame {
                f.structure
                    .fit_torn_sections(0, 0, &self.instances, self.hull.folds());
                self.hull.articulate(f.structure.poses(), &f.structure.rig);
            }
            self.hull.update_sites(&mut self.airframe, 0);
            self.props = self.airframe.moments(0, self.feed.masses());
        }
        self.refresh_engines();
        if self.airframe.damage_gear(0, &self.hull.damage) {
            let rig = self
                .frame
                .as_ref()
                .map_or(&[][..], |f| f.structure.rig.as_slice());
            self.gear_groups.fit(&mut self.gear, &self.hull, rig);
        } else {
            self.gear = Gear::Missing;
            self.gear_groups = Default::default();
        }
    }

    pub(super) fn dock_pose(
        &mut self,
        pos: Vec3,
        vel: Vec3,
        basis: rotation::Basis,
        momentum: Vec3,
    ) {
        self.displace(Vec3::ZERO);
        self.pos = pos;
        self.vel = vel;
        self.attitude.basis = basis;
        self.attitude.momentum = momentum;
        self.refresh_moved_air();
    }

    pub(super) fn add_turn(&mut self, delta: Vec3) {
        self.attitude.momentum = self.attitude.momentum + delta;
    }

    pub(super) fn displace(&mut self, shift: Vec3) {
        self.motion = Motion::Free(None);
        self.quiet = 0.;
        self.pos = self.pos + shift;
        if shift != Vec3::ZERO {
            self.refresh_moved_air();
        }
    }

    pub(super) fn strike(&mut self, hit: intercraft::Strike) {
        self.apply_strike(hit, None);
    }

    pub(super) fn apply_strike(&mut self, hit: intercraft::Strike, source: Option<usize>) {
        self.displace(Vec3::ZERO);
        if source.is_none() {
            self.vel = self.vel + hit.impulse * self.props.mass.recip();
            self.attitude.momentum = self.attitude.momentum + hit.arm.cross(hit.impulse);
        }
        if hit.impulse != Vec3::ZERO
            && let Some(f) = &mut self.frame
        {
            hit.transmit(
                &self.hull,
                self.attitude.basis,
                self.props.center,
                &mut f.pending,
                source,
            );
            f.transmitting = true;
        }
        if hit.work > 0. && self.loss[hit.slot] < 1. {
            let limit = self.instances[hit.slot].part.spec().impact;
            self.loss[hit.slot] = (self.loss[hit.slot] + hit.work / limit).min(1.);
            self.apply_wear(
                self.time,
                State {
                    r: self.pos,
                    v: self.vel,
                },
            );
        } else if source.is_none() && hit.impulse != Vec3::ZERO {
            self.refresh_moved_air();
        }
    }

    pub(super) fn receive_blows(
        &mut self,
        rows: &mut [contact::Blow],
        trial: &mut contact::FoldTrial,
    ) -> bool {
        let pending = self
            .frame
            .as_mut()
            .map_or(&mut [][..], |f| f.pending.as_mut_slice());
        let Some(ruptured) = self.hull.receive(
            rows,
            trial,
            contact::HitTarget {
                attitude: &self.attitude,
                air: &self.airframe,
                props: self.props,
                loss: &mut self.loss,
                state: &mut self.crush,
                pulses: pending,
            },
            self.feed.masses(),
        ) else {
            return false;
        };
        self.feed.crush(ruptured);
        self.apply_wear(
            self.time,
            State {
                r: self.pos,
                v: self.vel,
            },
        );
        true
    }

    pub(super) fn absorb_heat(&mut self, slot: usize, joules: crate::thermal::Zones) {
        let fuel = self.feed.amounts(slot).unwrap().iter().sum();
        let burned = self.thermal.deposit(0, slot, fuel, joules);
        if burned != 0 {
            self.record_failures(
                self.time,
                State {
                    r: self.pos,
                    v: self.vel,
                },
                &burned,
            );
            self.feed.isolate(&burned);
            self.refresh_engines();
        }
    }

    fn direct_coaster(&self) -> bool {
        self.frame.is_none()
            && self.feed.thrust == 0.
            && self.attitude.momentum == Vec3::ZERO
            && !self.gear.requested()
            && !self.thermal.active()
            && !self.parked()
    }

    /// Only an existing quiet arc may sit out a private contact solve.
    /// Its normal patched-conic epoch must survive the skipped substeps.
    pub(super) fn coasts_through(&self, dt: f64) -> bool {
        self.direct_coaster()
            && self.coast().is_some()
            && Arc::new(self.body, self.time, self.pos, self.vel, self.coast())
                .horizon(self.hull.coast_radius(self.props.center), 0.)
                >= dt
    }

    pub(super) fn finish_coast(&mut self, end: f64, origin: State, terrain: &Terrain) -> bool {
        if self.coast_to(self.coast().expect("reserved coast"), end, origin) {
            true
        } else {
            self.step_to(end, terrain);
            assert_eq!(self.time, end);
            false
        }
    }

    /// The intercept search proved the entire interval is a vacuum
    /// coast on this primary. A quiet rigid part has no other state
    /// requiring substeps. Always sample its original epoch.
    pub(super) fn coast_to(&mut self, path: Coast, target: f64, origin: State) -> bool {
        if !self.direct_coaster() {
            return false;
        }
        let Some(local) = path.at(target) else {
            return false;
        };
        let state = local.translated_by(origin);
        self.time = target;
        self.pos = state.r;
        self.vel = state.v;
        self.motion = Motion::Free(Some(path));
        self.quiet = 0.;
        // A first coast after burnout or air exit can still have the
        // preceding tick's readings. Mirror an unloaded torque sample.
        let att = &mut self.attitude;
        att.density = 0.;
        att.water = None;
        att.aero_force = Vec3::ZERO;
        att.drag = 0.;
        att.stalled = 0;
        att.parts.fill(Loads::default());
        true
    }

    pub(super) fn step_to(&mut self, target: f64, terrain: &Terrain) {
        self.step_loaded(target, terrain, None);
    }

    fn rigid_port(&self, mut port: Port) -> Port {
        debug_assert_eq!(self.instances.len(), 1);
        port.arm = port.arm + (self.hull.load_center(port.slot) - self.props.center);
        port
    }

    pub(super) fn surface_inverse_mass(&self, port: Port) -> Option<f64> {
        let Some(frame) = &self.frame else {
            return Some(self.rigid_port(port).rigid_inverse_mass(&self.props));
        };
        let fuel = self.feed.amounts(port.slot)?.into_iter().sum();
        Some(frame.structure.surface_inverse_mass(0, fuel, port))
    }

    pub(super) fn surface_response<const N: usize>(
        &self,
        ports: [Port; N],
        h: f64,
        factor: &mut crate::craft::structure::PressureFactor,
    ) -> Option<Mobility<N>> {
        let Some(frame) = &self.frame else {
            return Some(Mobility::rigid(
                &self.props,
                ports.map(|p| self.rigid_port(p)),
                h,
            ));
        };
        if frame.transmitting {
            return None;
        }
        frame
            .structure
            .surface_response(0, &self.feed.mass_slice(), ports, h, Vec3::ZERO, factor)
    }

    pub(super) fn step_loaded(
        &mut self,
        target: f64,
        terrain: &Terrain,
        contact: Option<&intercraft::ContactLoad>,
    ) {
        self.step_piece(target, terrain, contact, None);
    }

    fn step_piece(
        &mut self,
        target: f64,
        terrain: &Terrain,
        contact: Option<&intercraft::ContactLoad>,
        floor_limit: Option<f64>,
    ) {
        if target <= self.time {
            return;
        }
        let Motion::Free(coast) = self.motion else {
            self.follow_support(target);
            return;
        };
        self.hull.begin_motion();
        let mut arc = Arc::new(self.body, self.time, self.pos, self.vel, coast);
        let burning = self.open_releases();
        // No command can open a new valve on an unpiloted piece.
        let mut needs_air = self.feed.needs_air();
        let mut resample = None;
        while arc.time < target {
            let start = arc.time;
            let retry = resample.take();
            let span = retry.unwrap_or(target);
            let motor_dt = (span - start).min(CONTROL_DT);
            // A released throttle stays latched, but the shaft and fuel
            // follow this body’s own clock, damage and inlet conditions.
            let (drives, ramping) = if self.feed.inlet_air.is_some() && needs_air {
                self.plan_engines(start, motor_dt)
            } else {
                (Vec::new(), false)
            };
            let terrain = terrain.for_contact(self.high_energy(arc));
            let rim =
                self.hull
                    .rim_start(&arc, self.props, self.attitude.basis, self.gear, terrain);
            self.recovery.sync(&self.hull, &mut self.airframe, 0);
            let mut air =
                self.attitude
                    .air(&self.airframe, self.props, self.gear_groups.view(self.gear));
            let force = self.feed.thrust;
            let (mut torque, max_air_step, axis) = self.attitude.torque(
                &mut air,
                (&arc, &self.hull, terrain),
                &self.thermal,
                Default::default(),
                force,
            );
            let mut burn = Burn {
                air,
                fluid: self.attitude.fluid_force(),
                direction: self.attitude.basis.world(axis),
                force,
                mass: self.props.mass,
                flow: self.feed.flow,
            };
            if let Some(load) = contact {
                torque = torque + load.apply(&mut self.attitude, &mut burn);
            }
            // Vaporization and retained heat draw on the same drag power.
            let ablation = if self.attitude.density > 0. {
                self.ablation_power(self.attitude.absorbed[0])
            } else {
                0.
            };
            if ablation > 0. {
                self.attitude
                    .retain_heat(0, 1. - ablation / self.attitude.absorbed[0]);
            }
            let sweep = Sweep::new(
                &self.hull,
                terrain,
                self.props.center,
                &self.attitude,
                self.gear_groups.view(self.gear),
                self.props.inertia,
                Some(torque),
            )
            .with_field(self.contact_field());
            let old = arc;
            let transient =
                contact.is_some() || self.frame.as_deref().is_some_and(Frame::transient);
            let cap = if transient
                || self.crush.forming()
                || self.gear.requested()
                || force > 0.
                || old.in_air()
            {
                CONTROL_DT
            } else if target - start > 2.
                && !self.thermal.active()
                && self
                    .frame
                    .as_ref()
                    .is_none_or(|f| f.stress.utilization < 1.)
            {
                sweep.coast_step(old, None)
            } else {
                2.
            };
            // Resolve rapid burn-up with the smaller area and new drag
            // before more than 5% of the current mass can leave.
            let cap = if ablation > 0. {
                cap.min(0.05 * self.mass() * meteors::ABLATION_J_PER_KG / ablation)
                    .max(start.next_up() - start)
            } else {
                cap
            };
            let until = span.min(
                start
                    + self
                        .attitude
                        .limit_water(self.feed.duration.min(cap))
                        .min(max_air_step),
            );
            // Powered motion has no warped coast. The cast's existing
            // near-ground bound depends only on the initial pose, speed,
            // gear and the presence of torque. A shorter sample can
            // tighten other limits but cannot extend this deadline.
            let until = if retry.is_none() && ramping {
                sweep
                    .for_motion(old, self.props.mass)
                    .limit(old, until, false, false)
            } else {
                until
            };
            let exposure =
                crate::thermal::Exposure::air(self.attitude.density, &self.attitude.incident);
            let predict = |end| {
                self.thermal
                    .predict(0, self.feed.masses(), exposure, old.time..end)
            };
            let trial = predict(until);
            if retry.is_none()
                && ramping
                && trial.end > start
                && trial.end < start + motor_dt.min(self.feed.duration)
            {
                resample = Some(trial.end);
                continue;
            }
            let mut endpoint = None;
            let mut boundary = arc
                .advance_probed(trial.end, burn, CONTROL_DT, &sweep, None, &mut endpoint)
                .expect("valid detached trajectory");
            let mut dt = arc.time - start;
            // Compute loads at the same mass and pose used by the bulk
            // step. A fracture may shorten it before any charge is spent.
            let mut changed = false;
            let mut seized = Slots::new();
            if dt > 0.
                && let Some(frame) = &mut self.frame
                && (transient
                    || force > 0.
                    || old.in_air()
                    || self.attitude.momentum != Vec3::ZERO
                    || frame.stress.elastic_energy > 0.)
            {
                if contact.is_some() {
                    frame.transmitting = true;
                }
                let accepted = frame.advance(
                    &self.feed,
                    self.attitude.omega(self.props.inertia),
                    &mut self.attitude.parts,
                    self.hull
                        .response_interval(dt, contact.map(|load| &load.factor), || {
                            transient && force == 0. && !old.in_air()
                        }),
                );
                changed = true;
                seized = std::mem::take(&mut frame.stress.seized);
                if accepted < dt {
                    arc = old;
                    let sweep = Sweep::new(
                        &self.hull,
                        terrain,
                        self.props.center,
                        &self.attitude,
                        self.gear_groups.view(self.gear),
                        self.props.inertia,
                        Some(torque),
                    );
                    boundary = arc
                        .advance_probed(
                            start + accepted,
                            burn,
                            CONTROL_DT,
                            &sweep,
                            None,
                            &mut endpoint,
                        )
                        .expect("valid shortened fragment trajectory");
                    dt = arc.time - start;
                }
            }
            let trial = if trial.end == arc.time {
                trial
            } else {
                predict(arc.time)
            };
            let applied = burn.direction * burn.force;
            let burned = self.thermal.commit(trial);
            self.recovery
                .advance(&self.hull, self.thermal.failed(), old, terrain, dt);
            if let Some(measured) = endpoint {
                debug_assert_eq!(
                    measured.basis,
                    self.attitude.pose_at(torque, self.props.inertia, dt)
                );
                self.attitude.apply_pose(measured.basis, torque, dt);
            } else {
                self.attitude.integrate(torque, self.props.inertia, dt);
            }
            // Burning can recenter the body, and an elastic update or
            // a jam can move its contact sites. Use the measured gap
            // only on the identical, fixed geometry of a passive piece.
            let measured = if changed || force > 0. || self.gear.requested() {
                None
            } else {
                endpoint.and_then(|p| p.bed)
            };
            if self.gear.requested()
                && self.instances.iter().enumerate().any(|(i, instance)| {
                    instance.part.deployable_gear()
                        && (self
                            .frame
                            .as_ref()
                            .is_some_and(|f| f.structure.jammed(0, i))
                            || self.part_heat(i).is_some_and(|h| h.damage == 1.))
                })
            {
                self.gear.jam();
            }
            let mut replan = false;
            if force > 0. {
                replan = self.feed.consume(start, arc.time, &drives) || !drives.is_empty();
                let after = self.airframe.moments(0, self.feed.masses());
                let shift = self.attitude.recenter(&mut arc.local, self.props, after);
                self.hull.fuel_shift = self.hull.fuel_shift + shift;
                self.props = after;
            }
            if burned != 0 {
                self.record_failures(arc.time, arc.world(), &burned);
                self.feed.isolate(&burned);
                replan = true;
            }
            if changed
                && self.hull.update_geometry(
                    self.frame.as_ref().unwrap().structure.poses(),
                    &self.frame.as_ref().unwrap().structure.rig,
                    &mut self.airframe,
                    0,
                )
            {
                self.props = self.airframe.moments(0, self.feed.masses());
                if force > 0. && !replan && seized == 0 {
                    let mut outputs = crate::scratch::Scratch::new(self.instances.len(), 0.);
                    for (i, v) in outputs[..self.instances.len()].iter_mut().enumerate() {
                        *v = self.feed.output(i);
                    }
                    self.airframe.set_outputs(0, &outputs);
                }
            }
            if seized != 0 {
                self.feed.seize(&seized);
                needs_air = self.feed.needs_air();
            }
            // A detached solid or open valve travels through its own air
            // column. Re-evaluate after the accepted step, never a trial.
            let air = if needs_air {
                atmosphere::inlet_air(arc.body, arc.local.r, arc.local.v, self.attitude.basis)
            } else {
                self.feed.inlet_air
            };
            let atm = if force > 0. || replan || seized != 0 || needs_air {
                atmosphere::pressure_atm(arc.body, arc.local.r)
            } else {
                self.feed.pressure_atm
            };
            if replan || seized != 0 || self.feed.pressure_atm != atm || self.feed.inlet_air != air
            {
                self.feed.inlet_air = air;
                self.feed.pressure_atm = atm;
                self.plan_engines(arc.time, 0.);
                if dt == 0. {
                    continue;
                }
            }
            debug_assert!(dt > 0.);
            if ablation > 0. {
                self.ablate(ablation * dt);
                if self.destroyed() {
                    self.body = arc.body;
                    self.settle(arc);
                    self.follow_support(arc.time);
                    return;
                }
            }
            if boundary == Some(Boundary::Pressure) {
                self.body = arc.body;
                self.hull.damage.fill(100);
                self.settle(arc);
                self.follow_support(arc.time);
                return;
            }
            if boundary == Some(Boundary::Ground) {
                self.hull.probed(start, arc.time);
            }
            // A retried common endpoint can round a few nanometres
            // above the surface. Match the ordinary solver's response band
            // so it cannot take a bounce impulse before the kinetic release.
            if (boundary == Some(Boundary::Ground)
                || measured.is_some_and(|(_, gap)| gap <= contact::RESPONSE_GAP))
                && self.natural()
                && self.strike_terrain(arc, terrain)
            {
                return;
            }
            // Recheck clearance for a slow rigid contact after recession.
            let measured = measured.filter(|_| ablation == 0.);
            let before_contact = arc.local;
            let settled = self.contact(&mut arc, dt, terrain, applied, measured, rim.as_ref());
            // Ground impulses are already in the accepted arc, while the
            // fragment's world pose still belongs to the start of the step.
            if needs_air && arc.local != before_contact {
                self.refresh_engines_at(&arc);
            }
            // Only an unpublished sweep can stop here. Keep the
            // original chord through the first discontinuity.
            // At the actual target the ordinary settling rule still applies.
            if let Some(limit) = floor_limit
                && arc.time < target
                && (arc.time >= limit || self.hull.onset() == arc.time)
            {
                break;
            }
            if ground_damage::interrupts(&self.earthworks, target - self.time > CONTROL_DT + 1e-9)
                || self.failed()
                || (arc.time < target && self.open_releases() > burning)
            {
                break;
            }
            if settled {
                self.body = arc.body;
                self.settle(arc);
                self.follow_support(target);
                return;
            }
            if self.breakup_due(arc, terrain) {
                break;
            }
        }
        let world = arc.world();
        self.body = arc.body;
        self.time = arc.time;
        self.pos = world.r;
        self.vel = world.v;
        self.motion = Motion::Free(arc.coast);
    }

    fn check_rest(&mut self, arc: Arc, dt: f64, hit: Option<&contact::Contact>) -> bool {
        let idle = !self.crush.forming()
            && self.feed.thrust == 0.
            && (hit.is_some() || !self.gear.requested());
        self.attitude
            .settled(arc, self.props, dt, &mut self.quiet, hit, idle)
    }

    /// Apply the same contact geometry and impulses as the active ship.
    /// Even a fully crushed part retains its mass and remaining profile.
    fn contact(
        &mut self,
        arc: &mut Arc,
        dt: f64,
        terrain: &Terrain,
        applied: Vec3,
        measured: Option<(contact::GroundPatch, f64)>,
        rim: Option<&contact::RimStart>,
    ) -> bool {
        let surface = if let Some((patch, gap)) = measured {
            debug_assert_eq!(Some(patch), arc.contact_patch(self.radius(), terrain));
            Some((patch, Some(gap)))
        } else if arc.body == Body::Moon
            && self.hull.clear_turn_contact(
                *arc,
                terrain,
                self.props.center,
                &mut self.attitude,
                self.gear_groups.view(self.gear),
            )
        {
            None
        } else {
            arc.contact_patch(self.radius(), terrain)
                .map(|patch| (patch, None))
        };
        let contact = if let Some((patch, end_gap)) = surface {
            let (field, pulses) = if let Some(f) = &mut self.frame {
                (
                    impulse::Field::new(&f.structure, 0, &f.stress),
                    f.pending.as_mut_slice(),
                )
            } else {
                (impulse::Field::default(), &mut [][..])
            };
            let hit = self.hull.solve_from(
                patch,
                &mut arc.local,
                &mut self.attitude,
                self.props,
                rim,
                contact::Surface {
                    terrain,
                    wheel_brake: false,
                    rover: None,
                    end_gap,
                    time: arc.time,
                    dt,
                    loss: &mut self.loss,
                    crush: &mut self.crush,
                    gear: &mut self.gear,
                    groups: &mut self.gear_groups,
                    applied,
                    field,
                    pulses,
                },
            );
            hit.touching.then_some((patch, hit))
        } else {
            self.gear_groups
                .map(&mut self.gear, |s| s.after(dt).with_speed(1.));
            None
        };
        let change = self.hull.advance_folds(
            &mut self.crush,
            &mut self.loss,
            dt,
            arc.time,
            self.props.center,
        );
        let folded = change.is_some();
        if let Some(ruptured) = change {
            self.feed.crush(ruptured);
        }
        let Some((patch, hit)) = contact else {
            if folded {
                self.apply_wear(arc.time, arc.world());
                self.quiet = 0.;
                return false;
            }
            return self.check_rest(*arc, dt, None);
        };
        arc.coast = None;
        self.earthworks.extend(hit.terrain);
        if let Some(mut sample) = hit.feedback {
            sample.cockpit = false;
            self.feedback.contact(sample);
        }
        if let Some(f) = &mut self.frame {
            f.structure.attenuate(0, &mut f.stress, hit.remaining);
            let detached =
                f.structure
                    .absorb_mount_work(0, &mut f.stress, &hit.overloads, &mut f.pending);
            if !detached.is_empty() {
                f.structure.split_mount_impulse(
                    0,
                    &self.feed.mass_slice(),
                    &detached,
                    |slot| self.hull.load_center(slot),
                    &mut self.attitude.parts,
                    &mut f.pending,
                );
            }
            f.transmitting = true;
            for (tail, impulse) in f.pending.iter_mut().zip(&self.attitude.parts) {
                tail.force = tail.force + impulse.force;
                tail.torque = tail.torque + impulse.torque;
            }
        }
        if hit.damaged || folded {
            self.apply_wear(arc.time, arc.world());
            arc.local.r = arc.local.r
                + self.hull.support_fold(
                    patch,
                    arc,
                    self.attitude.basis,
                    self.props.center,
                    self.gear_groups.view(self.gear),
                    hit.seated,
                );
            self.quiet = 0.;
            return false;
        }
        self.check_rest(*arc, dt, Some(&hit))
    }

    fn follow_support(&mut self, target: f64) {
        let Motion::Rest(parked) = self.motion else {
            unreachable!()
        };
        let (world, basis) = parked.at(self.body, target);
        if self.thermal.active() {
            let density = air_density(
                self.body,
                (self.pos - self.body.position(self.time)).len() - self.body.radius(),
            );
            let burned =
                self.thermal
                    .evolve(0, self.feed.masses(), density, &[], target - self.time);
            if burned != 0 {
                self.record_failures(target, world, &burned);
                self.feed.isolate(&burned);
                self.refresh_engines();
            }
        }
        self.time = target;
        self.pos = world.r;
        self.vel = world.v;
        self.attitude.basis = basis;
        self.attitude
            .match_surface_spin(self.body, self.props.inertia);
    }
}

impl Flight {
    /// Build the renderer's existing rendezvous view. Only this disposable
    /// copy has other pilots projected as passive hulls for map forecasts.
    /// The writer retains each full vehicle and all of its control state.
    pub(crate) fn present_ship(&self, pilot: usize, target: Option<usize>, into: &mut Flight) {
        into.copy_vehicle(self.ship(pilot).unwrap());
        into.companions.clear();
        into.debris.clone_from(&self.debris);
        into.last_collision = self.last_collision;
        into.collision_count = self.collision_count;
        for (i, ship) in self.ships().enumerate() {
            if i == pilot {
                continue;
            }
            if target == Some(i) {
                into.target = Some(TargetSlot::Debris(into.debris.len()));
            }
            into.debris.push(ship.passive_image());
        }
    }

    /// Ship geometry and entry effects share this order. The astronaut
    /// has separate geometry and never appears as a ship.
    pub fn render_companions(&self) -> impl Iterator<Item = &Self> {
        let suit = self.suit().unwrap_or(self);
        self.ships()
            .skip(1)
            .filter(move |ship| !ship.pressure_loss() && !std::ptr::eq(*ship, suit))
    }

    /// Other ships use the same rendering path as detached assemblies.
    pub fn companion_hulls(&self) -> impl Iterator<Item = Debris> + '_ {
        self.render_companions().map(Self::passive_image)
    }

    /// Read-only rendering proxy, also used by the surface camera.
    pub fn passive_image(&self) -> Debris {
        let count = self.display_group().instances.len();
        let mut piece = Debris::split(
            self,
            self.airframe.properties(&self.stages),
            &Slots::all(count),
            &Slots::new(),
        );
        piece.pos = self.pos;
        piece.vel = self.vel;
        piece.motion = if self.status == Status::Pad {
            Motion::Rest(Parked::new(self.arc(), self.attitude.basis))
        } else {
            self.ground
                .stationary()
                .map_or(Motion::Free(self.coast), Motion::Rest)
        };
        piece
    }

    pub fn debris(&self) -> &[Debris] {
        &self.debris
    }

    // Ok(Some(t)) retries the private fleet at an earlier absolute time.
    // Err(dt) rejects the sweep and requests a shorter candidate window.
    // Only Ok(None) has advanced the entire roster to the trial endpoint.
    pub(super) fn probe_floor(
        &mut self,
        start: &Flight,
        participants: &Slots,
    ) -> Result<Option<f64>, f64> {
        debug_assert!(!self.has_docks());
        debug_assert_eq!(self.debris.len(), start.debris.len());
        if !start.companions.is_empty() {
            // Two breaking ships can shed several loaded assemblies at
            // once. Test the newest ones first and abandon the prediction
            // on the first interruption. A retry from the common start
            // still checks every earlier arrival before publication.
            // A quiet suffix may be missing from this private snapshot.
            let first = 1 + start.companions.len();
            let probe = |i: usize, piece: &mut Debris| {
                let paired = participants.contains(first + i);
                piece.step_piece(self.time, &self.terrain, None, paired.then_some(self.time));
            };
            let stop = if parallel::active() {
                parallel::advance(
                    &mut self.debris,
                    &start.debris,
                    parallel::Order::Newest,
                    self.time,
                    probe,
                )
            } else {
                self.debris
                    .iter_mut()
                    .enumerate()
                    .rev()
                    .find_map(|(i, piece)| {
                        probe(i, piece);
                        (piece.time < self.time).then_some(i)
                    })
            };
            if let Some(i) = stop {
                let piece = &self.debris[i];
                if participants.contains(first + i) && piece.ground_onset() > start.time {
                    return Err(piece.time - start.time);
                }
                return Ok(Some(piece.time));
            }
            self.finish_pieces();
            return Ok(None);
        }
        // With one pilot keep the original roster order for parts
        // that can interrupt through fracture or fuel release.
        let paired = |i: usize| participants.contains(1 + i);
        // Classify against the original state in both passes. A tank
        // emptied during the first pass must not join the second one.
        let probe = |i: usize| {
            let d = &start.debris[i];
            paired(i)
                && d.frame.is_none()
                && !d.natural()
                && d.body.is_solid()
                && !d.feed.can_rupture()
        };
        let mut earliest = self.time;
        let mut limit = self.time;
        for (i, piece) in self.debris.iter_mut().enumerate() {
            if !probe(i) {
                piece.step_to(earliest, &self.terrain);
                earliest = earliest.min(piece.time);
                let onset = piece.ground_onset();
                if onset > start.time && onset < limit && paired(i) {
                    limit = onset;
                }
            }
        }
        if earliest < self.time {
            return Ok(Some(earliest));
        }
        // Newly detached pieces are appended last and may still be
        // folding. Probe them first. Changing the integration target
        // would change the chord and could move its first ground root.
        for (i, piece) in self.debris.iter_mut().enumerate().rev() {
            if probe(i) {
                piece.step_piece(self.time, &self.terrain, None, Some(limit));
                // A continuing slide can excavate terrain without a new
                // contact onset. Never accept a sweep past that stop.
                limit = limit.min(piece.time);
                if piece.ground_onset() > start.time {
                    limit = limit.min(piece.ground_onset());
                }
            }
        }
        if limit < self.time {
            return Err(limit - start.time);
        }
        debug_assert!(self.debris.iter().all(|d| d.time == self.time));
        self.finish_pieces();
        Ok(None)
    }

    // No survivor may run past another body's first break. Return the
    // earlier endpoint for a retry on the unpublished world.
    pub(super) fn advance_pieces(&mut self, warp: Option<usize>) -> Option<f64> {
        let until = self.advance_companions(warp, None, None);
        self.advance_debris(until, None)
    }

    pub(super) fn advance_companions(
        &mut self,
        warp: Option<usize>,
        mut sweep: Option<(&Slots, &mut f64)>,
        rebound: Option<[usize; 2]>,
    ) -> f64 {
        let mut earliest = self.time;
        for (i, ship) in self.companions.iter_mut().enumerate() {
            if rebound.is_some_and(|pair| pair.contains(&(i + 1))) {
                let mut stop = earliest;
                ship.advance_loaded(VehicleStep::Rebound(&mut stop), warp);
            } else {
                let casting = sweep.is_some();
                let boundary = sweep.as_mut().and_then(|(participants, until)| {
                    participants.contains(i + 1).then_some(&mut **until)
                });
                ship.advance_companion(earliest, warp, casting, boundary);
            }
            earliest = earliest.min(ship.time);
        }
        earliest
    }

    pub(super) fn advance_debris(
        &mut self,
        mut earliest: f64,
        start: Option<&Flight>,
    ) -> Option<f64> {
        let mut rest = &mut self.debris[..];
        if let Some(start) = start
            && rest.len() == start.debris.len()
            && parallel::active()
        {
            // A break changes the integration target for every later
            // piece. Replay that suffix at the shortened time in order.
            let stop = parallel::advance(
                rest,
                &start.debris,
                parallel::Order::Oldest,
                earliest,
                |_, piece| piece.step_to(earliest, &self.terrain),
            );
            if let Some(i) = stop {
                earliest = rest[i].time;
                rest = &mut rest[i + 1..];
            } else {
                rest = &mut [];
            }
        }
        for piece in rest {
            piece.step_to(earliest, &self.terrain);
            earliest = earliest.min(piece.time);
        }
        if earliest < self.time {
            return Some(earliest);
        }
        self.finish_pieces();
        None
    }

    pub(super) fn finish_pieces(&mut self) {
        self.sync_docks();
        // Pieces first exist at this accepted endpoint. Never fly a newly
        // shed component over an interval it spent on the parent ship.
        self.gather_releases();
    }

    // Until the last instant these parts belonged to their original
    // bodies. Keep the pre-cut topology for sweeping and any coincident
    // hit. Factor the new graphs only on the winning trial.
    pub(super) fn commit_piece_cuts(&mut self) {
        // A sweep stops a pilot at failure with the load still on
        // the original slots. Apply any simultaneous impulses before
        // rebuilding that graph and sharing its released components.
        if self.stress.damage >= 1. {
            self.break_attachments();
        }
        for ship in &mut self.companions {
            if ship.stress.damage >= 1. {
                ship.break_attachments();
                self.manifold.clear();
                self.debris.append(&mut ship.debris);
            }
        }
        let mut more = Vec::new();
        for piece in &mut self.debris {
            if piece.failed() {
                self.manifold.clear();
                self.cut_energy += piece.fracture(&mut more);
            }
        }
        self.debris.append(&mut more);
    }

    pub(super) fn release_debris(&mut self, cuts: &Release, before: Properties) -> Momentum {
        self.manifold.clear();
        self.cut_energy += cuts.energy;
        self.debris.reserve(cuts.components().len());
        let mut retained = Momentum::default();
        for mask in cuts.components() {
            let mut piece = Debris::split(self, before, mask, &cuts.shared);
            if self.structure.vibrating() && !self.grounded() {
                let row = self.stages.len() - 1;
                let torn = piece.torn_section(mask, &cuts.shared);
                let extra =
                    self.structure
                        .carried(row, &self.stages[row].loads, before.center, mask, torn);
                piece.receive(before.center, extra);
                // Accumulate at the *same* origin. Shift the retained
                // share only once its new mass center has been computed.
                retained.linear = retained.linear - extra.linear;
                retained.angular = retained.angular - extra.angular;
            }
            self.debris.push(piece);
        }
        retained
    }
}

#[cfg(test)]
pub(super) fn release_whole(f: &Flight) -> Debris {
    let mask = Slots::all(f.layout.instances().len());
    Debris::split(f, f.airframe.properties(&f.stages), &mask, &Slots::new())
}

#[test]
fn wren_mirrored_engines_remain_identifiable_after_rail_and_stage_cuts() {
    use crate::craft::{Placement, Source, graph::Graph};
    let mut c = Craft::empty();
    c.insert(Part::WrenCabin, 0).unwrap();
    c.insert(Part::WrenProp, 0).unwrap();
    c.insert(Part::SparFuselage, 2).unwrap();
    let (mut c, rail) = c
        .placed(
            Source::New(Part::Radial),
            Placement::Mirror {
                host: 1,
                degrees: 90,
                offset: 0,
            },
            false,
        )
        .unwrap();
    let tank = c.mount(Part::Fuselage, rail).unwrap();
    let (c, _) = c
        .placed(
            Source::New(Part::WrenProp180),
            Placement::Node {
                index: tank,
                top: true,
            },
            false,
        )
        .unwrap();
    let graph = Graph::from_craft(&c).unwrap().snapshot();
    assert_eq!(graph.links().len(), 8);
    assert!(
        graph
            .components()
            .iter()
            .all(|id| *id == graph.components()[0])
    );
    let mut f = Flight::try_new(&c).unwrap();
    let mut offered = Vec::new();
    f.part_controls(0, |action| offered.push(action));
    assert!(offered.contains(&PartAction::Engine(true)));
    f.launch();
    assert!([0, 4, 7].into_iter().all(|i| f.engine_output(i) == 0.));
    f.step(CONTROL_DT);
    for i in [0, 4, 7] {
        assert!(f.display_group().instances[i].exposed);
        assert!(f.engine_output(i) > 0.);
    }
    assert!(f.command_part(4, PartAction::Engine(false)));
    assert_eq!(f.engine_output(4), 0.);
    assert!(f.engine_output(7) > 0.);
    assert!(f.command_part(4, PartAction::Engine(true)));
    let before = f.mass();
    assert!(f.command_part(3, PartAction::Decouple));
    assert_eq!(f.part_id(4), Some(7));
    assert!(f.display_group().instances[4].exposed);
    assert!(f.engine_output(4) > 0.);
    assert!(f.stage());
    assert_eq!(f.debris().len(), 2);
    for body in f.debris() {
        let [rail, motor, tank] = body.instances() else {
            panic!()
        };
        assert!(rail.part.rail() && rail.column != motor.column);
        assert_eq!(motor.column, tank.column);
        assert!(motor.part.tractor() && motor.exposed && tank.exposed);
        assert!(body.engine_output(1) > 0.);
        assert!(body.propellants(2).unwrap()[0] > 0.);
    }
    let released = f.debris().iter().map(Debris::mass).sum::<f64>();
    assert!((f.mass() + released - before).abs() < 1e-7);
    assert_eq!(f.pilot_slot(), Some(1));
    assert!(f.has_control() && f.display_group().instances[0].exposed);
}

#[test]
fn wren_cabin_fracture_leaves_no_command_or_fuel_on_an_isolated_motor() {
    let mut c = Craft::empty();
    c.insert(Part::WrenCabin, 0).unwrap();
    c.insert(Part::WrenProp, 0).unwrap();
    c.insert(Part::SparFuselage, 2).unwrap();
    let mut f = Flight::try_new(&c).unwrap();
    f.launch();
    assert_eq!(f.engine_output(0), 0.);
    f.step(CONTROL_DT);
    assert!(f.engine_output(0) > 0. && f.has_control());
    let mut loads = [crate::airframe::Loads::default(); 3];
    loads[0].force = Vec3::Y * 5_000_000.;
    loads[1].force = loads[0].force * -1.;
    f.stress = f.structure.update(&f.stages, Vec3::ZERO, &mut loads, 1.);
    assert_eq!(f.stress.damage, 1.);
    let before = f.mass();
    f.break_attachments();
    assert_eq!(f.display_group().instances.len(), 1);
    assert!(f.display_group().instances[0].exposed);
    assert!(f.pilot_slot().is_none() && f.hatch().is_none() && !f.has_control());
    assert_eq!(f.engine_output(0), 0.);
    assert_eq!(f.debris().len(), 1);
    assert_eq!(f.debris()[0].instances()[0].part, Part::WrenCabin);
    assert!((before - f.mass() - f.debris()[0].mass()).abs() < 1e-7);
}

#[test]
fn t04_central_load_on_a_torn_member_adds_no_couple() {
    for code in [
        "KSP7 0 BaBa",
        "KSP15 0 BaBa[1.25:0.2:1.7:M]",
        "KSP15 0 BaIa[1.25:0.2:1.7:M]",
    ] {
        let mut f = Flight::try_new(&Craft::decode(code).unwrap()).unwrap();
        f.orbit_test();
        f.set_sas(false);
        f.attitude.momentum = Vec3::Z * 1_000.;
        let impulse = Vec3::Z * 75_000.;
        f.strike(intercraft::Strike {
            slot: 1,
            arm: Vec3::ZERO,
            impulse,
            joules: 0.5 * impulse.dot(impulse) / f.mass(),
            work: 0.,
        });
        let mut end = CONTROL_DT;
        f.advance_loaded(VehicleStep::Sweep(&mut end), None);
        assert!(end < CONTROL_DT && f.stress.damage >= 1.);
        let prior = f.ground.pending[1];
        let (parent, _) = f.airframe.member_mass_frame(0, 1);
        assert!(prior.force.len() > 1.);
        f.break_attachments();
        assert_eq!(f.part_crush()[1].section, ShellSection::Fore);
        let props = f.airframe.properties(&f.stages);
        let (point, _) = f.airframe.member_mass_frame(0, 1);
        // The unspent pulse keeps the same line of action. Compare
        // moments about the design origin before and after the tear.
        let now = f.ground.pending[1];
        assert_eq!(now.force, prior.force * 0.5);
        let old_moment = (prior.torque + parent.cross(prior.force)) * 0.5;
        assert!((now.torque + point.cross(now.force) - old_moment).len() < 1e-8);
        let basis = f.attitude.basis;
        for offset in [0., 0.25, -0.25] {
            let mut tail = [Impact::default(); 2];
            intercraft::Strike {
                slot: 1,
                arm: basis.world(point + Vec3::Y * offset - props.center),
                impulse: basis.world(Vec3::X * 100.),
                joules: 1.,
                work: 0.,
            }
            .transmit(f.collider(0).hull, basis, props.center, &mut tail, None);
            let error = (tail[1].torque + Vec3::Z * (100. * offset)).len();
            println!("{code} lever {offset} m, angular impulse error {error:e} N m s");
            assert!(error < 1e-9);
        }
    }
}

#[test]
fn t04_torn_section_inherits_the_local_velocity_field() {
    let mut max_v = 0_f64;
    let mut max_w = 0_f64;
    for code in [
        "KSP15 0 BaBa[1.25:0.2:1.7:M]",
        "KSP7 0 BaBa",
        "KSP15 0 BaIa[1.25:0.2:1.7:M]",
    ] {
        let mut live = Flight::try_new(&Craft::decode(code).unwrap()).unwrap();
        live.orbit_test();
        live.set_sas(false);
        live.attitude.momentum = Vec3::Z * 1_000.;
        let mut loose = release_whole(&live);
        let impulse = Vec3::Z * 75_000.;
        let joules = 0.5 * impulse.dot(impulse) / live.mass();
        let strike = || intercraft::Strike {
            slot: 1,
            arm: Vec3::ZERO,
            impulse,
            joules,
            work: 0.,
        };
        // A free half has no further internal motion. Its velocity and
        // spin must match the pre-cut field, even though equal and
        // opposite errors in the two pieces conserve total momentum.
        let mut check = |frame: &Structure,
                         attitude: &Attitude,
                         props: Properties,
                         vel: Vec3,
                         retained: (Vec3, Vec3, Properties),
                         piece: &Debris| {
            assert_eq!(piece.instances.len(), 1);
            assert_eq!(piece.part_crush()[0].section, ShellSection::Aft);
            let spin = attitude.omega(props.inertia);
            let point = piece.props.center;
            let v = frame.rate_at(0, 1, point);
            let omega = frame.angular_rate(0, 1);
            assert!(omega.len() > 1.);
            let expected = vel + attitude.basis.world(spin.cross(point - props.center) + v);
            let dv = (piece.vel - expected).len();
            let dw = (piece.angular_velocity() - spin - omega).len();
            println!("{code} velocity error {dv:e} m/s, spin error {dw:e} rad/s");
            max_v = max_v.max(dv);
            max_w = max_w.max(dw);

            // Check the combined first moment and both momenta in
            // relative coordinates, before adding the orbital offset.
            let (kept_vel, momentum, kept) = retained;
            let a = kept.center - props.center;
            let b = piece.props.center - props.center;
            let first = a * kept.mass + b * piece.mass();
            let pa = (kept_vel - vel) * kept.mass;
            let pb = (piece.vel - vel) * piece.mass();
            let h = momentum
                + piece.angular_momentum()
                + piece.attitude.basis.world(a).cross(pa)
                + piece.attitude.basis.world(b).cross(pb);
            println!(
                "{code} first moment {:e} kg m, momentum {:e} N s, spin {:e} N m s, mass {} kg",
                first.len(),
                (pa + pb).len(),
                (h - attitude.momentum).len(),
                piece.mass()
            );
            assert!((kept.mass + piece.mass() - props.mass).abs() < 1e-9);
            assert!(
                first.len() < 1e-8
                    && (pa + pb).len() < 1e-7
                    && (h - attitude.momentum).len() < 1e-7
            );
        };
        live.strike(strike());
        let mut end = CONTROL_DT;
        live.advance_loaded(VehicleStep::Sweep(&mut end), None);
        assert!(end < CONTROL_DT && live.stress.damage >= 1.);
        let parent = live.clone();
        live.break_attachments();
        check(
            &parent.structure,
            &parent.attitude,
            parent.airframe.properties(&parent.stages),
            parent.vel,
            (
                live.vel,
                live.angular_momentum(),
                live.airframe.properties(&live.stages),
            ),
            &live.debris[0],
        );
        loose.strike(strike());
        loose.step_to(CONTROL_DT, &live.terrain);
        assert!(loose.failed());
        let prior = loose.clone();
        let mut more = Vec::new();
        loose.fracture(&mut more);
        check(
            &prior.frame.as_ref().unwrap().structure,
            &prior.attitude,
            prior.props,
            prior.vel,
            (loose.vel, loose.angular_momentum(), loose.props),
            &more[0],
        );
    }
    assert!(max_v < 1e-9 && max_w < 1e-9);
}

#[test]
fn t04_tapered_tear_on_a_spinning_ship_and_released_stack() {
    for (code, slot) in [
        ("KSP15 0 Ba[0.2:1.25:1.7:M]Ba 0,90,43,1,0,0,Ja", 0),
        ("KSP15 0 BaBa[1.25:0.2:1.7:M] 1,90,-43,1,0,0,Ja", 1),
    ] {
        let craft = Craft::decode(code).unwrap();
        let mut live = Flight::try_new(&craft).unwrap();
        live.orbit_test();
        live.set_sas(false);
        live.attitude.momentum = Vec3::Z * 1_000.;
        let jet = live.layout.instances()[2].part;
        let fuel = live.propellants(slot).unwrap();
        assert!(fuel.iter().sum::<f64>() > 0.);
        let mass = live.mass();
        let impulse = Vec3::Z * 75_000.;
        let strike = || intercraft::Strike {
            slot,
            arm: Vec3::ZERO,
            impulse,
            joules: 0.5 * impulse.dot(impulse) / mass,
            work: 0.,
        };
        let check =
            |[origin, vel, spin]: [Vec3; 3], [pos, v, h]: [Vec3; 3], kg: f64, free: &Debris| {
                assert_eq!(free.part_crush()[0].section, ShellSection::Aft);
                assert_eq!(free.propellants(0).unwrap(), fuel.map(|v| v * 0.5));
                assert_eq!(free.instances().iter().any(|v| v.part == jet), slot == 1);
                let a = (v - vel) * kg;
                let b = (free.vel - vel) * free.mass();
                let angular = h
                    + free.angular_momentum()
                    + (pos - origin).cross(a)
                    + (free.pos - origin).cross(b);
                let dm = (kg + free.mass() - mass).abs();
                let dp = (a + b).len();
                let dh = (angular - spin).len();
                let tolerance = 1e-6 + origin.len() * f64::EPSILON * (a.len() + b.len());
                println!("{code} residuals {dm:e} kg, {dp:e} N s, {dh:e} N m s");
                assert!(dm < 1e-8 && dp < 1e-6 && dh < tolerance);
            };

        let mut loose = release_whole(&live);
        live.strike(strike());
        let mut restored: Flight =
            bincode::deserialize(&bincode::serialize(&live).unwrap()).unwrap();
        let advance = |ship: &mut Flight| {
            let mut end = CONTROL_DT;
            ship.advance_loaded(VehicleStep::Sweep(&mut end), None);
            assert!(end > 0. && end < CONTROL_DT && ship.stress.damage >= 1.);
            end
        };
        let end = advance(&mut live);
        assert_eq!(advance(&mut restored), end);
        // The lever to the tank centroid is shorter than the one to
        // the geometric midpoint. Both taper directions fail on step 7.
        assert!((end - 7. / 960.).abs() < 1e-12);
        let prior = [live.pos, live.vel, live.angular_momentum()];
        live.break_attachments();
        restored.break_attachments();
        assert!(bincode::serialize(&live).unwrap() == bincode::serialize(&restored).unwrap());
        assert_eq!(live.debris.len(), 1);
        assert_eq!(live.part_crush()[slot].section, ShellSection::Fore);
        assert_eq!(live.propellants(slot).unwrap(), fuel.map(|v| v * 0.5));
        assert_eq!(
            live.layout.instances().iter().any(|v| v.part == jet),
            slot == 0
        );
        check(
            prior,
            [live.pos, live.vel, live.angular_momentum()],
            live.mass(),
            &live.debris[0],
        );

        loose.strike(strike());
        loose.step_to(CONTROL_DT, &live.terrain);
        assert_eq!(loose.time, end);
        assert!(loose.failed());
        let prior = [loose.pos, loose.vel, loose.angular_momentum()];
        let mut more = Vec::new();
        loose.fracture(&mut more);
        assert_eq!(more.len(), 1);
        assert_eq!(loose.part_crush()[slot].section, ShellSection::Fore);
        assert_eq!(loose.propellants(slot).unwrap(), fuel.map(|v| v * 0.5));
        assert_eq!(loose.instances().iter().any(|v| v.part == jet), slot == 0);
        check(
            prior,
            [loose.pos, loose.vel, loose.angular_momentum()],
            loose.mass(),
            &more[0],
        );
    }
}

#[test]
fn t02_cutoff_inside_an_encounter() {
    let orbit = |code| {
        let mut f = Flight::try_new(&Craft::decode(code).unwrap()).unwrap();
        f.orbit_test();
        f.set_sas(false);
        f
    };
    let mut rocket = orbit("KSP7 0 BaDa");
    rocket.set_throttle(1.);
    let full = rocket.layout.routing.pulse(0, 1.);
    rocket.consume(&full, full.duration - CONTROL_DT * 0.5);
    let pulse = rocket.layout.routing.pulse(0, 1.);
    let cutoff = pulse.duration;
    let scale = pulse.thrust / rocket.mass() * cutoff.powi(2);
    assert!((cutoff - 0.5 * CONTROL_DT).abs() < 1e-12);
    let target = orbit("KSP7 0 Ba");
    let span = rocket.collider(0).reach(Vec3::X) + target.collider(0).reach(Vec3::X * -1.);
    for released in [false, true] {
        let (pilot, other, sign) = if released {
            (&target, &rocket, -1.)
        } else {
            (&rocket, &target, 1.)
        };
        let mut launch = pilot.clone();
        launch.debris.push(release_whole(other));
        // Strike under power, during recoil, then on the coast.
        for fraction in [0.125, 0.5, 0.75] {
            launch.debris[0].pos = launch.pos + Vec3::X * (sign * (span + fraction * scale));
            let mut fine = launch.clone();
            for i in 1..=16 {
                fine.step_to(CONTROL_DT * f64::from(i) / 16.);
            }
            let mut split = launch.clone();
            split.step_to(cutoff);
            split.step_to(CONTROL_DT);
            let mut one = launch.clone();
            one.step_to(CONTROL_DT);
            assert_eq!(one.time, CONTROL_DT);
            assert_eq!(one.debris[0].time, one.time);
            assert!(!one.encounters.limited && one.collision_count == 1);
            let hit = one.last_collision.unwrap();
            assert_eq!(hit.time, split.last_collision.unwrap().time);
            assert!((hit.time - fine.last_collision.unwrap().time).abs() < 1e-6);
            match fraction {
                0.125 => assert!(hit.time < cutoff),
                0.5 => assert!((cutoff..=cutoff + 1e-6).contains(&hit.time)),
                _ => assert!(hit.time > cutoff + 1e-6),
            }
        }
    }
}

#[test]
fn t07_released_fin_spins_up_without_creating_energy() {
    use crate::craft::Part;
    let mut craft = Craft::empty();
    craft.insert(Part::Core, 0).unwrap();
    craft.attach(Part::Fin, 0, 0, 0, 1).unwrap();
    let f = Flight::try_new(&craft).unwrap();
    let mut mask = Slots::new();
    let index = f
        .layout
        .instances()
        .iter()
        .position(|p| p.wing.is_some())
        .unwrap();
    mask.insert(index);
    let mut part = Debris::split(&f, f.airframe.properties(&f.stages), &mask, &Slots::new());
    let planet = part.body;
    let at = planet.center(part.time);
    let high = Vec3::Y * (planet.radius() + 65.748_695);
    part.pos = at.r + high;
    part.motion = Motion::Free(None);
    let basis = part.attitude.basis;
    let wind = at.v + planet.surface_velocity(high);

    // About the half-span mounting station, a linear taper has
    // the same second spanwise moment as a rectangular strip.
    let wing = part.instances[0].wing.unwrap();
    let roll = part.mass() * (wing.span().powi(2) + wing.width().powi(2)) / 12.;
    assert!((part.props.inertia.body.diag.y - roll).abs() < 1e-9);
    // At the recorded air density a 500 rad/s chordwise spin used
    // to reverse and more than double in the first 60 Hz interval.
    let free_spin = |steps| {
        let mut p = part.clone();
        p.vel = wind;
        p.attitude.momentum = basis.world(Vec3::Y * (500. * roll));
        for i in 1..=steps {
            p.step_to(
                part.time + CONTROL_DT * f64::from(i) / f64::from(steps),
                &f.terrain,
            );
        }
        p.angular_velocity().y
    };
    let coarse = free_spin(1);
    assert!((0.0..500.).contains(&coarse));
    assert!((coarse - free_spin(32)).abs() < 0.5);

    for (along, across) in [(200., 20.), (3000., 200.)] {
        let mut p = part.clone();
        let airspeed = Vec3::new(across, along, 0.);
        p.vel = wind + basis.world(airspeed);
        let initial = p.mass() * airspeed.dot(airspeed);
        for tick in 1..=12 {
            let target = part.time + f64::from(tick) * CONTROL_DT;
            p.step_to(target, &f.terrain);
            assert_eq!(p.time, target);
            let frame = planet.center(p.time);
            let v = p.vel - frame.v - planet.surface_velocity(p.pos - frame.r);
            let spin = p
                .angular_velocity()
                .dot(p.attitude.basis.local(p.attitude.momentum));
            assert!(spin > 0. && p.mass() * v.dot(v) + spin < initial);
        }
    }
}

#[test]
fn t04_bearing_tracks_the_surviving_tank_after_a_tear() {
    for (code, pulse) in [
        ("KSP7 0 BaBaDa 0,90,0,1,0,0,BaBa", 75_000.),
        (
            "KSP15 0 BaBa[1.05:1.25:1.7:M]Da 0,90,0,1,0,0,BaBa[1.25:1.05:1.7:M];4,-1,0,0,-10,0,0,0",
            50_000.,
        ),
    ] {
        let mut live = Flight::try_new(&Craft::decode(code).unwrap()).unwrap();
        live.orbit_test();
        live.set_sas(false);
        let mut loose = release_whole(&live);
        let old = live.wall_loads().next().unwrap();
        assert_eq!(old.slots, [1, 4]);
        let spec = live.display_group().instances[1].hardware();
        // The surviving upper half ends at the half-volume cut.
        let shift = 0.5 * f64::from(spec.height) * (1. - spec.split_station(0.));
        let joules = 0.5 * pulse * pulse / live.mass();
        let strike = || intercraft::Strike {
            slot: 1,
            arm: Vec3::ZERO,
            impulse: Vec3::Z * pulse,
            joules,
            work: 0.,
        };
        live.strike(strike());
        let mut end = CONTROL_DT;
        live.advance_loaded(VehicleStep::Sweep(&mut end), None);
        assert!(end < CONTROL_DT && live.stress.damage >= 1.);
        live.break_attachments();
        loose.strike(strike());
        loose.step_to(CONTROL_DT, &live.terrain);
        assert!(loose.failed());
        assert_eq!(loose.time, end);
        let mut more = Vec::new();
        loose.fracture(&mut more);
        assert_eq!(more.len(), 1);
        assert_eq!(live.debris.len(), 1);
        for piece in [&more[0], &live.debris[0]] {
            assert_eq!(piece.part_crush()[0].section, ShellSection::Aft);
            assert_eq!(
                piece.frame.as_ref().unwrap().structure.wall_loads(0).len(),
                0
            );
        }
        let frame = &loose.frame.as_ref().unwrap().structure;
        for (structure, fold) in [
            (&live.structure, live.part_crush()[1]),
            (frame, loose.part_crush()[1]),
        ] {
            assert_eq!(fold.section, ShellSection::Fore);
            let mut walls = structure.wall_loads(0);
            assert_eq!(walls.len(), 1);
            let wall = walls.next().unwrap();
            assert_eq!(wall.slots, [1, 3]);
            // Projecting the tilted wall across the 1 cm gap shifts
            // the endpoints by less than 0.6 mm in the tapered case.
            let delta = wall.socket.y - old.socket.y;
            println!("{code} bearing shift {delta:.9} m, expected {shift:.9} m");
            assert!((delta - shift).abs() < if spec.tapered() { 0.0006 } else { 1e-6 });
        }
    }
}
