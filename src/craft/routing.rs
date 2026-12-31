//! The pad ordinal identifies one physical part for the entire flight.
//! A cut filters those ordinals without ever copying fuel between tanks.
use super::{config::MIX, *};
use crate::{flight::Vec3, scratch::Scratch};
use std::sync::Arc;

mod air;
mod response;
use response::{Rotor, Window};

/// Velocity through the inlet in craft axes. Mach uses total relative
/// speed, and a propeller samples the component normal to its own disk.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct InletAir {
    pub mach: f64,
    pub velocity: Vec3,
    pub density: f64,
}

impl InletAir {
    pub(super) fn still(atm: f64) -> Self {
        Self {
            mach: 0.,
            velocity: Vec3::ZERO,
            density: 1.225 * atm,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PropellerOutput {
    /// Power delivered by the shaft before propeller losses.
    pub shaft_kw: f64,
    pub thrust: f64,
    pub fuel_kg_s: f64,
    /// Useful axial power as a fraction of shaft power.
    pub efficiency: f64,
}

const EMPTY: f64 = 1e-8;
type Tanks = Vec<[f64; 3]>;

pub(crate) fn combustible([liquid, oxidizer, solid]: [f64; 3], mix: [f64; 2]) -> f64 {
    solid + (liquid / mix[0]).min(oxidizer / mix[1])
}

// Keep release state with the physical inventory. A collapsed vessel
// can expel a remaining charge. A spent one cannot explode again.
// Only a motor needs an ignition row, only a fuse needs a deadline.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
enum Device {
    Open,
    Motor(usize),
    Fairing(usize),
    Charged,
    Countdown(f64),
    Discharging,
    Closed,
    Gradual,
    Sudden,
    Magazine { rounds: u8, ready: f64 },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Rupture {
    Gradual([f64; 3], [f64; 2]),
    Sudden([f64; 3], [f64; 2]),
    Countdown(f64),
    Discharge,
}

impl Rupture {
    // Breaking an armed casing is a new release even though it was
    // already registered with the scheduler before the impact.
    pub(crate) fn open(&self) -> bool {
        !matches!(self, Self::Countdown(_))
    }
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
struct Site {
    dry: f64,
    network: usize,
    // Explicit priority first. Within a priority, drain earlier drops first.
    rank: (i8, usize),
    cut: usize,
    device: Device,
    solid: bool,
    rotor: Option<Box<Rotor>>,
    charge_kg: f64,
    role: EngineRole,
    thrust: f64,
    rated: f64,
    curve: Option<Arc<EngineCurve>>,
    // Fixed at assembly. A cut changes consumers, never tank compartments.
    tank_mix: [f64; 2],
    #[serde(with = "super::catalog::saved_spec")]
    spec: &'static Spec,
    axis: Vec3,
    loss: u8,
    loaded: bool,
    // Follows this inventory through any cuts during an accepted drift.
    incoming_leak: f64,
}

/// One commanded valve fraction per physical slot. Main-only engines
/// never read the reaction command. A shared valve takes exactly one
/// setting from the allocator, which includes the throttle request.
#[derive(Clone, Copy)]
pub(crate) struct Valves<'a> {
    pub main: f64,
    pub reaction: &'a [f64],
    reaction_air: f64,
}

impl Valves<'_> {
    fn idle(self) -> bool {
        self.main == 0. && self.reaction.is_empty()
    }

    pub(crate) fn direct(main: f64) -> Self {
        Self {
            main,
            reaction: &[],
            reaction_air: 1.,
        }
    }

    fn meter(self, site: &Site) -> f64 {
        if site.role.reaction() {
            self.reaction_air
        } else {
            1.
        }
    }

    fn get(self, slot: usize, site: &Site) -> f64 {
        if site.solid {
            1.
        } else if site.role.reaction()
            && let Some(&fraction) = self.reaction.get(slot)
        {
            fraction
        } else if site.role.main() {
            self.main
        } else {
            0.
        }
    }
}

/// The mixer caps the column at its share of the ducts. Calibrate the
/// valve separately: a partial demand may fit entirely through the inlet.
#[derive(Debug, Clone, Copy)]
pub(crate) struct ReactionValve {
    installed: f64,
    // Axial speed divided by the full-power far wake speed.
    disk: Option<f64>,
}

impl ReactionValve {
    pub(crate) fn fraction(self, newtons: f64) -> f64 {
        let x = (newtons / self.installed).clamp(0., 1.);
        let Some(a) = self.disk else {
            return x;
        };
        // The disk consumes P = T (V + sqrt(V² + 2T/(rho A))) / 2.
        // Normalize by the same expression at installed thrust. The
        // positive root avoids cancellation at high axial speed and
        // reduces to x sqrt(x) at rest.
        x * (a + (a * a + x * (1. - a * a)).sqrt()) / (1. + a)
    }
}

impl Site {
    fn dry_at(&self, row: usize) -> f64 {
        if let Device::Fairing(at) = self.device
            && row <= at
        {
            return Part::Fairing.spec().dry;
        }
        self.dry
    }
    fn open(&self) -> bool {
        matches!(
            self.device,
            Device::Open | Device::Motor(_) | Device::Fairing(_)
        )
    }
    fn isolate(&mut self, sudden: bool) {
        self.device = match self.device {
            Device::Open | Device::Motor(_) if !self.loaded => Device::Closed,
            Device::Open | Device::Motor(_) if sudden => Device::Sudden,
            Device::Open | Device::Motor(_) => Device::Gradual,
            Device::Charged | Device::Countdown(_) => Device::Discharging,
            Device::Magazine { .. } => Device::Closed,
            state => state,
        };
    }

    // A collapsed tank can expel what is left after an earlier leak
    // or slow burn. The normal rupture pass checks the actual mixture
    // and drains the same inventory, including on a detached stage.
    fn crush(&mut self) {
        if self.device == Device::Gradual {
            self.device = Device::Sudden;
        } else {
            self.isolate(true);
        }
    }

    fn discharge(&mut self, now: f64) -> f64 {
        assert!(
            self.device == Device::Discharging
                || matches!(self.device,Device::Countdown(t) if now>=t)
        );
        self.device = Device::Closed;
        self.spec.burst_energy
    }

    // Each half retains exactly half the fuel until the ordinary
    // rupture pass consumes or vents it. Never feed another engine.
    fn divide(&mut self, tank: &mut [f64; 3], dry_share: f64) {
        self.dry *= dry_share;
        for kg in tank {
            *kg *= 0.5;
        }
        self.damage(100);
    }

    fn damage(&mut self, loss: u8) {
        if loss == 100 {
            self.isolate(self.loss < 35);
        }
        self.loss = loss;
    }

    fn rupture(&self, slot: usize, tank: [f64; 3]) -> Option<(usize, Rupture)> {
        let event = match self.device {
            Device::Gradual if tank != [0.; 3] => Rupture::Gradual(tank, self.tank_mix),
            Device::Sudden if tank != [0.; 3] => Rupture::Sudden(tank, self.tank_mix),
            Device::Countdown(at) => Rupture::Countdown(at),
            Device::Discharging => Rupture::Discharge,
            _ => return None,
        };
        Some((slot, event))
    }

    /// Internal propellant cannot reach another motor, even over crossfeed.
    fn local_pack(&self) -> bool {
        self.solid || self.spec.ion_kw > 0.
    }

    fn nozzle(&self) -> Nozzle {
        Nozzle {
            solid: self.solid,
            exit_atm: self.curve.as_ref().map(|curve| curve.exit_atm),
        }
    }

    // A custom design replaces the nameplate pressure curve and mixture.
    fn valve_mix(&self) -> [f64; 2] {
        self.curve.as_ref().map_or_else(
            || self.spec.liquid_mixture().unwrap_or(MIX),
            |curve| curve.mixture,
        )
    }

    fn available(&self, tank: &[f64; 3], circuit: &Circuit) -> f64 {
        if self.local_pack() {
            tank[2]
        } else if self.spec.fuel_only_motor() {
            circuit.pools[0].total
        } else {
            circuit.usable(self.valve_mix())
        }
    }

    // Preserve the disk's direct force reading as well as the equivalent
    // fuel and Isp factors. Instrumentation should not round-trip it
    // through three unit conversions to recover the same reading.
    fn performance(&self, atm: f64, air: Option<InletAir>, demand: f64) -> (f64, f64, Option<f64>) {
        if self.spec.shaft_power_kw() == 0. {
            let (flow, efficiency) = self.spec.installed_performance(atm, air, self.axis);
            return (flow, efficiency, None);
        }
        let out = self.spec.propeller(atm, air, self.axis, demand);
        let power = out.shaft_kw / self.spec.shaft_power_kw();
        if power > 0. {
            (
                power / demand,
                out.thrust / (self.rated * power),
                Some(out.thrust),
            )
        } else {
            (0., 0., Some(0.))
        }
    }

    fn rating(&self, atm: f64, air: Option<InletAir>) -> Rating {
        if let Some(curve) = &self.curve {
            curve.at_pressure(atm)
        } else if self.spec.airbreathing {
            let (flow, efficiency, _) = self.performance(atm, air, 1.);
            Rating {
                thrust: self.rated * flow * efficiency,
                isp: self.spec.isp * efficiency,
            }
        } else {
            let mut rating = self.spec.rating(atm);
            if self.spec.thrust > 0. {
                rating.thrust *= self.rated / self.spec.thrust;
            }
            rating
        }
    }

    // Return the vacuum and ambient Isp. The stored force already includes
    // the limiter and may also include a released stage's valve setting.
    fn impulse(&self, atm: f64) -> (f64, f64) {
        match &self.curve {
            Some(curve) => (curve.at_pressure(0.).isp, curve.at_pressure(atm).isp),
            None => (self.spec.isp, self.spec.isp_at_pressure(atm)),
        }
    }

    fn limit(&self, row: usize) -> f64 {
        if !matches!(self.device, Device::Motor(at) if at>=row) {
            0.
        } else {
            self.thrust * (1. - 0.01 * f64::from(self.loss))
        }
    }
}

/// Read-only inventory and engine configuration for one physical part.
#[derive(Clone, Copy, Debug)]
pub struct PartSupply {
    /// Current mass in kg, including all three propellants.
    pub mass: f64,
    /// Liquid fuel, oxidizer and local propellant (solid or xenon), in kg.
    pub amounts: [f64; 3],
    /// Full-tank mass fractions for a mixed liquid tank.
    pub tank_mix: [f64; 2],
    pub solid: bool,
    pub priority: i8,
    pub role: EngineRole,
    /// Configured fraction of design thrust, before damage.
    pub limiter: f64,
    /// Ignition stage reached and valve usable.
    pub enabled: bool,
    /// Local charge or a usable mixture on this motor's feed network.
    pub supplied: bool,
    /// Fraction of inlet demand met on the connected airframe. In flight
    /// this uses current commands, with full demand for an idle preview.
    pub intake: f64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct EngineControls {
    pub active: bool,
    pub switchable: bool,
    pub thrust_limit: Option<u8>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct Routing {
    sites: Vec<Site>,
    pub(crate) pressure_atm: f64,
    pub(crate) inlet_air: Option<InletAir>,
    pub(crate) turbines: bool,
    tanks: Tanks,
}

reuse_clone!(Routing {
    sites,
    pressure_atm,
    inlet_air,
    turbines,
    tanks
});

impl Default for Routing {
    fn default() -> Self {
        Self {
            sites: Vec::new(),
            pressure_atm: 0.,
            inlet_air: Some(InletAir::still(1.)),
            turbines: false,
            tanks: Vec::new(),
        }
    }
}

/// The highest-priority nonempty tanks share a drain rate in proportion
/// to their remaining contents. LF and oxidizer have independent sources.
#[derive(Clone, Copy, Default)]
struct Pool {
    rank: Option<(i8, usize)>,
    amount: f64,
    total: f64,
}
impl Pool {
    fn add(&mut self, rank: (i8, usize), kg: f64) {
        if kg <= EMPTY {
            return;
        }
        self.total += kg;
        if self.rank < Some(rank) {
            self.rank = Some(rank);
            self.amount = 0.;
        }
        if self.rank == Some(rank) {
            self.amount += kg;
        }
    }
}
/// Sum component mass flow at the individual valves. The same circuit can
/// feed engines with different mixture ratios and throttle settings.
#[derive(Clone, Copy, Default)]
struct LiquidFlow([f64; 2]);

impl LiquidFlow {
    fn add(&mut self, site: &Site, rate: f64) {
        for (total, fraction) in self.0.iter_mut().zip(site.valve_mix()) {
            *total += rate * fraction;
        }
    }

    fn component(self, k: usize) -> f64 {
        self.0[k]
    }

    fn mixture(self) -> [f64; 2] {
        let [fuel, oxidizer] = self.0;
        if fuel == 0. {
            return MIX;
        }
        let share = fuel / (fuel + oxidizer);
        [share, 1. - share]
    }
}

#[derive(Clone, Copy, Default)]
struct Circuit {
    pools: [Pool; 2],
    single_flow: f64,
    rocket_flow: LiquidFlow,
    single: bool,
    rocket: bool,
}

impl Circuit {
    fn usable(&self, mix: [f64; 2]) -> f64 {
        combustible([self.pools[0].total, self.pools[1].total, 0.], mix)
    }

    // Count each pool once. A fuel-only motor can use fuel left over
    // after the current rocket mixture runs out of oxygen.
    fn usable_mass(&self) -> f64 {
        let mix = self.rocket_flow.mixture();
        let rocket = if self.rocket { self.usable(mix) } else { 0. };
        if self.single {
            self.pools[0].total + rocket * mix[1]
        } else {
            rocket
        }
    }
}

/// A burn is valid only until the first source changes. Never debit trial
/// steps taken by the trajectory or impact solver.
pub(crate) struct Pulse {
    rates: Scratch<[f64; 3]>,
    // Only live powered airbreathers need history. Pad IDs remain stable
    // even when the physical output slots are compacted by a cut.
    pub(crate) drives: Vec<(usize, f64)>,
    pub(crate) reaction_flow: f64,
    // Only a changing powered motor depends on the proposed interval.
    pub(crate) ramping: bool,
    pub outputs: Scratch<f64>,
    pub thrust: f64,
    pub flow: f64,
    pub axis: Vec3,
    pub duration: f64,
    usable: f64,
}
impl Pulse {
    #[inline(always)]
    fn idle(inventory: usize, count: usize) -> Self {
        Self {
            rates: Scratch::new(inventory, [0.; 3]),
            drives: Vec::new(),
            reaction_flow: 0.,
            ramping: false,
            outputs: Scratch::new(count, 0.),
            thrust: 0.,
            flow: 0.,
            axis: Vec3::ZERO,
            duration: f64::INFINITY,
            usable: 0.,
        }
    }

    fn debit(&self, tanks: &mut Tanks, dt: f64) {
        for (tank, rates) in tanks.iter_mut().zip(self.rates.iter()) {
            draw(tank, rates, dt);
        }
    }
}

fn draw(tank: &mut [f64; 3], rates: &[f64; 3], dt: f64) {
    for (level, &rate) in tank.iter_mut().zip(rates) {
        if rate > 0. {
            *level -= rate * dt;
            if *level <= EMPTY {
                *level = 0.;
            }
        }
    }
}

/// Unlike engine draw, a breach can lose either liquid without its
/// counterpart. Return actual mass lost, including final traces.
/// Material leaving a shell takes its share of the local impulse
/// that has yet to reach the frame. Use the actual draw, including
/// cutoffs, and the dry mass of this particular section.
pub(crate) struct Vent {
    pub removed: [f64; 3],
    pub retained: f64,
}

fn drain(tank: &mut [f64; 3], fraction: f64, dry: f64) -> Vent {
    let before = *tank;
    draw(tank, &before, fraction.clamp(0., 1.));
    Vent {
        removed: std::array::from_fn(|i| before[i] - tank[i]),
        retained: (dry + tank.iter().sum::<f64>()) / (dry + before.iter().sum::<f64>()),
    }
}

/// Keep only the physical slots in this body, with draw rates valid
/// until an impact changes a nozzle or a source runs dry.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Line {
    site: Site,
    tank: [f64; 3],
    rates: [f64; 3],
    output: f64,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct ReleasedFeed {
    lines: Vec<Line>,
    pub pressure_atm: f64,
    pub inlet_air: Option<InletAir>,
    pub thrust: f64,
    pub flow: f64,
    pub duration: f64,
}

reuse_clone!(ReleasedFeed {
    lines,
    pressure_atm,
    inlet_air,
    thrust,
    flow,
    duration,
});

// Recompute connected sets at topology changes only. Preexisting
// circuit IDs keep closed valves closed across a newly selected tree.
fn restrict_circuits<T>(
    sites: &mut [T],
    network: impl Fn(&mut T) -> &mut usize,
    paths: impl Iterator<Item = (usize, usize)>,
) {
    let mut groups = Vec::new();
    for (a, b) in paths {
        if *network(&mut sites[a]) != *network(&mut sites[b]) {
            continue;
        }
        if groups.is_empty() {
            groups.extend(0..sites.len());
        }
        // Keep the parent's representative, even when it has a higher
        // slot. Circuit order determines the reduction order of fuel mass.
        let x = graph::root(&mut groups, a);
        let y = graph::root(&mut groups, b);
        groups[y] = x;
    }
    // Install final IDs only after all original valve checks. With no
    // surviving connections each site is its own circuit, without scratch.
    for (i, site) in sites.iter_mut().enumerate() {
        *network(site) = if groups.is_empty() {
            i
        } else {
            graph::root(&mut groups, i)
        };
    }
}

impl ReleasedFeed {
    pub(crate) fn set_rock_mass(&mut self, kg: f64) {
        debug_assert_eq!(self.lines.len(), 1);
        self.lines[0].site.dry = kg;
    }

    pub(crate) fn dry_mass(&self, slot: usize) -> f64 {
        self.lines[slot].site.dry
    }

    pub fn incoming_leak(&mut self, slot: usize) -> &mut f64 {
        &mut self.lines[slot].site.incoming_leak
    }

    pub fn divide(&mut self, slot: usize, dry_share: f64) {
        let line = &mut self.lines[slot];
        line.site.divide(&mut line.tank, dry_share);
    }

    pub(crate) fn set_section_mass(&mut self, slot: usize, dry: f64) {
        self.lines[slot].site.dry = dry;
    }

    pub fn subset(&self, slots: &Slots) -> Self {
        let mut lines = Vec::with_capacity(slots.len());
        for slot in slots.iter() {
            lines.push(self.lines[slot].clone());
        }
        Self {
            lines,
            pressure_atm: self.pressure_atm,
            inlet_air: self.inlet_air,
            thrust: 0.,
            flow: 0.,
            duration: f64::INFINITY,
        }
    }

    pub fn restrict(&mut self, paths: impl Iterator<Item = (usize, usize)>) {
        restrict_circuits(&mut self.lines, |line| &mut line.site.network, paths);
    }

    pub fn seize(&mut self, ids: &Slots) {
        for id in ids.iter() {
            let site = &mut self.lines[id].site;
            if !site.solid {
                site.thrust = 0.;
            }
        }
    }

    pub fn isolate(&mut self, ids: &Slots) {
        for id in ids.iter() {
            self.lines[id].site.isolate(false);
        }
    }

    pub fn crush(&mut self, ids: Slots) {
        for id in ids.iter() {
            self.lines[id].site.crush();
        }
    }

    pub fn can_rupture(&self) -> bool {
        self.lines.iter().any(|p| {
            p.tank != [0.; 3] || matches!(p.site.device, Device::Charged | Device::Countdown(_))
        })
    }

    pub fn ruptures(&self) -> impl Iterator<Item = (usize, Rupture)> + '_ {
        self.lines
            .iter()
            .enumerate()
            .filter_map(|(i, line)| line.site.rupture(i, line.tank))
    }

    pub fn discharge(&mut self, slot: usize, now: f64) -> f64 {
        self.lines[slot].site.discharge(now)
    }

    pub fn drain(&mut self, slot: usize, fraction: f64) -> Vent {
        let line = &mut self.lines[slot];
        drain(&mut line.tank, fraction, line.site.dry)
    }

    pub fn needs_air(&self) -> bool {
        self.lines
            .iter()
            .any(|line| line.site.spec.airbreathing && line.site.thrust > 0.)
    }

    #[cfg(test)]
    fn plan(&mut self, damage: &[u8]) -> Scratch<f64> {
        self.schedule(damage, None).outputs
    }

    pub fn plan_during(&mut self, damage: &[u8], now: f64, dt: f64) -> Pulse {
        self.schedule(damage, Some(Window { now, dt }))
    }

    fn schedule(&mut self, damage: &[u8], window: Option<Window>) -> Pulse {
        debug_assert_eq!(damage.len(), self.lines.len());
        for (line, &loss) in self.lines.iter_mut().zip(damage) {
            line.site.damage(loss);
        }
        let connected = self
            .lines
            .iter()
            .enumerate()
            .map(|(i, p)| (i, &p.site, &p.tank));
        let burn = Routing::schedule(
            0,
            Valves::direct(1.),
            self.pressure_atm,
            self.inlet_air,
            1.,
            window,
            connected,
        );
        self.thrust = burn.thrust;
        self.flow = burn.flow;
        self.duration = burn.duration;
        for (i, line) in self.lines.iter_mut().enumerate() {
            line.output = burn.outputs[i];
            line.rates = burn.rates[i];
        }
        burn
    }

    pub fn masses(&self) -> impl Iterator<Item = f64> + Clone + '_ {
        self.lines.iter().map(|p| p.tank.iter().sum())
    }

    /// Structural solves need random access in the fragment's physical slot order.
    pub(crate) fn mass_slice(&self) -> Scratch<f64> {
        let mut fuel = Scratch::new(self.lines.len(), 0.);
        for (kg, mass) in fuel.iter_mut().zip(self.masses()) {
            *kg = mass;
        }
        fuel
    }

    pub fn amounts(&self, slot: usize) -> Option<[f64; 3]> {
        self.lines.get(slot).map(|p| p.tank)
    }
    pub fn nozzle(&self, slot: usize) -> Nozzle {
        self.lines[slot].site.nozzle()
    }
    pub fn rating(&self, slot: usize) -> Rating {
        self.lines[slot]
            .site
            .rating(self.pressure_atm, self.inlet_air)
    }
    pub fn rotor_angle(&self, slot: usize, t: f64) -> Option<f64> {
        self.lines.get(slot)?.site.rotor_angle(t)
    }
    #[cfg(test)]
    pub(crate) fn response(&self, slot: usize, t: f64) -> Option<f64> {
        self.lines.get(slot)?.site.response(t)
    }
    pub fn rotor_hz(&self, slot: usize, t: f64) -> Option<f64> {
        self.lines.get(slot)?.site.rotor_hz(t)
    }
    pub fn output(&self, slot: usize) -> f64 {
        self.lines.get(slot).map_or(0., |p| p.output)
    }

    /// Use the exact final interval even when adding it to the mission
    /// clock loses a fraction of a tick. Return true at a source change.
    pub fn consume(&mut self, start: f64, end: f64, drives: &[(usize, f64)]) -> bool {
        let change = end >= start + self.duration;
        let dt = if change { self.duration } else { end - start };
        for &(slot, target) in drives {
            self.lines[slot].site.drive_rotor(start, dt, target);
        }
        for line in &mut self.lines {
            draw(&mut line.tank, &line.rates, dt);
        }
        self.duration -= dt;
        change
    }
}

/// Rocket equation mass term, ln(mass / (mass - used)). Short pulses
/// dominate active flight. Evaluate their series directly so they neither
/// lose precision in subtraction nor depend on the system log1p rounding.
#[inline]
pub(crate) fn log_mass_ratio(mass: f64, used: f64) -> f64 {
    if used > mass / 256. {
        return (used / (mass - used)).ln_1p();
    }
    let x = used / mass;
    // At 1/256 the remainder is at most x^8 / (8 * (1 - x)) < 7e-21.
    let p = 0.2 + x * (1. / 6. + x * (1. / 7.));
    let p = 0.5 + x * (1. / 3. + x * (0.25 + x * p));
    x + x * (x * p)
}

// One constant-flow interval, ending at the first source change or cutoff.
// The effective exhaust velocity includes nozzle direction and mixed Isp.
struct Interval {
    mass: f64,
    exhaust: f64,
    flow: f64,
    duration: f64,
}
impl Interval {
    fn delta_v(&self) -> f64 {
        let used = self.duration * self.flow;
        self.exhaust * log_mass_ratio(self.mass, used)
    }
}

impl Routing {
    /// Each physical mount owns its own ammunition and cycling clock.
    pub(crate) fn magazine(&self, id: usize) -> Option<(u8, f64)> {
        if let Device::Magazine { rounds, ready } = self.sites[id].device {
            Some((rounds, ready))
        } else {
            None
        }
    }

    pub(crate) fn cycle(&mut self, id: usize, now: f64) -> Option<f64> {
        let (rounds, ready) = self.magazine(id)?;
        if rounds == 0 || now < ready {
            return None;
        }
        self.sites[id].device = Device::Magazine {
            rounds: rounds - 1,
            ready: now + 0.4,
        };
        Some(self.sites[id].dry - Part::Spike.spec().dry)
    }

    pub(crate) fn divide(&mut self, id: usize, dry_share: f64) {
        self.sites[id].divide(&mut self.tanks[id], dry_share);
    }

    pub(crate) fn redirect(&mut self, ids: &Slots, pose: super::structure::PartPose) {
        for id in ids.iter() {
            self.sites[id].axis = pose.direction(self.sites[id].axis);
        }
    }

    pub(crate) fn dry_mass_at(&self, id: usize, row: usize) -> f64 {
        self.sites[id].dry_at(row)
    }

    pub(crate) fn release_shell(&mut self, id: usize) {
        self.sites[id].device = Device::Open;
    }

    pub(crate) fn set_dry_mass(&mut self, id: usize, kg: f64) {
        self.sites[id].dry = kg;
    }

    pub(super) fn new(
        c: &Craft,
        geometry: &[Instance],
        cut: &[usize],
        event: &[usize],
        welds: &[super::TankWeld],
    ) -> Self {
        let mut routes = Self {
            tanks: Vec::with_capacity(geometry.len()),
            sites: Vec::with_capacity(geometry.len()),
            ..Self::default()
        };
        let install = |routes: &mut Self, config: &Config, network: usize, copy_offset: usize| {
            let id = routes.sites.len();
            let v = &geometry[id];
            let index = v.index;
            let s = v.part.spec();
            let [x, y, z] = v.direction([0., 1., 0.]);
            let ignition = if s.thrust == 0. {
                None
            } else if v.exposed {
                Some(event[index])
            } else if v.column == 0 && !v.part.tractor() {
                // Only an aft motor can be uncovered by dropping the next
                // stack section. A covered tractor may itself be last.
                cut[index + 1]
                    .checked_sub(1)
                    .map(|exposed| exposed.min(event[index]))
            } else {
                None
            };
            let amounts = config.amounts(v.part);
            routes.tanks.push(amounts);
            // Linked copies share only the immutable nozzle calculation.
            // The axis, damage, valve and tank always belong to this slot.
            let curve = v.engine.map(|d| {
                if copy_offset == 0 {
                    Arc::new(d.curve(v.part))
                } else {
                    let first = id - copy_offset;
                    debug_assert_eq!(geometry[first].index, index);
                    Arc::clone(routes.sites[first].curve.as_ref().unwrap())
                }
            });
            let rated = curve
                .as_ref()
                .map_or_else(|| v.hardware().thrust, |c| c.at_pressure(0.).thrust);
            routes.turbines |= s.airbreathing;
            routes.sites.push(Site {
                dry: v.dry(),
                network,
                rank: (config.priority, cut[index]),
                cut: cut[index],
                device: if v.fairing.is_some_and(|f| f.staged) {
                    Device::Fairing(event[index])
                } else if v.part.cannon() {
                    Device::Magazine {
                        rounds: 6,
                        ready: 0.,
                    }
                } else if s.burst_energy > 0. {
                    Device::Charged
                } else {
                    ignition.map_or(Device::Open, Device::Motor)
                },
                solid: config.solid,
                rotor: s.airbreathing.then(Box::default),
                charge_kg: amounts[2],
                role: config.role,
                thrust: rated * f64::from(config.limit) * 0.01,
                rated,
                curve,
                tank_mix: s.liquid_mixture().unwrap_or(MIX),
                spec: s,
                axis: Vec3::new(x.into(), y.into(), z.into()),
                loss: 0,
                incoming_leak: 0.,
                loaded: amounts.iter().any(|a| *a > 0.),
            });
        };
        // Follow the physical layout, including the optional rail before
        // each side stack. Closed decouplers start private feed networks.
        let mut network = 0;
        for (i, p) in c.stack.iter().enumerate() {
            if p.part.separator() && !p.config.crossfeed {
                network = i;
            }
            install(&mut routes, &p.config, network, 0);
        }
        for ring in &c.rings {
            for copy in 0..ring.copies {
                let supply = if ring.rail.is_some() && !ring.rail_config.crossfeed {
                    routes.sites.len()
                } else {
                    routes.sites[c.host_slot(ring, copy)].network
                };
                let offset = usize::from(copy) * ring.len();
                if ring.rail.is_some() {
                    install(&mut routes, &ring.rail_config, supply, offset);
                }
                for p in &ring.stack {
                    install(&mut routes, &p.config, supply, offset);
                }
            }
        }
        debug_assert_eq!(routes.sites.len(), geometry.len());
        if routes
            .sites
            .iter()
            .any(|p| p.curve.is_some() || p.spec.oxidizer_ratio.is_some())
        {
            routes.load_mixtures(c, geometry);
        }
        // Debit the new shell after sizing mixture compartments. Forecast
        // and flight now start from the very same adjusted inventories.
        for weld in welds {
            let amounts = &mut routes.tanks[weld.slot];
            for kg in amounts.iter_mut() {
                *kg *= weld.usable;
            }
            routes.sites[weld.slot].loaded = amounts.iter().any(|&kg| kg > 0.);
        }
        routes
    }

    /// Choose compartments once, at launch, using full limited main-engine
    /// mass flow. A circuit with only reaction valves uses those instead.
    fn load_mixtures(&mut self, craft: &Craft, geometry: &[Instance]) {
        let mut demand = vec![[LiquidFlow::default(); 2]; self.sites.len()];
        for site in &self.sites {
            if site.local_pack() || site.spec.fuel_only_motor() || site.limit(0) == 0. {
                continue;
            }
            let flow = site.thrust / (site.impulse(0.).0 * G0);
            demand[site.network][usize::from(!site.role.main())].add(site, flow);
        }
        for (id, (site, v)) in self.sites.iter_mut().zip(geometry).enumerate() {
            if site.local_pack() || site.spec.fuel == 0. {
                continue;
            }
            let [main, jets] = demand[site.network];
            let required = if main.component(0) > 0. { main } else { jets };
            if required.component(0) == 0. {
                continue;
            }
            let mix = required.mixture();
            if site.tank_mix != mix {
                site.tank_mix = mix;
                let config = craft.config(v.index).unwrap();
                self.tanks[id] = config.amounts_for(v.part, site.tank_mix);
                site.loaded = self.tanks[id].iter().any(|&a| a > 0.);
            }
        }
    }

    pub(super) fn pad_amounts(&self, id: usize) -> [f64; 3] {
        self.tanks[id]
    }

    /// Leave inventories indexed by their original pad IDs. A severed
    /// branch can never become available again, even on a later ignition.
    pub(crate) fn detach(&mut self, lost: &Slots) {
        for (id, site) in self.sites.iter_mut().enumerate() {
            if lost.contains(id) {
                site.cut = usize::MAX;
            }
        }
    }

    /// Keep only intact feed paths after a structural break. The caller
    /// supplies the surviving original attachments in physical pad IDs.
    /// A reinforcing seam never creates a pipe or opens a closed valve.
    pub(crate) fn restrict(&mut self, paths: impl Iterator<Item = (usize, usize)>) {
        restrict_circuits(&mut self.sites, |site| &mut site.network, paths);
    }

    /// A buckled liquid-engine feed jams shut. A lit solid has no
    /// corresponding valve and keeps its remaining charge and thrust.
    pub(crate) fn seize(&mut self, ids: &Slots) {
        for id in ids.iter() {
            let site = &mut self.sites[id];
            if !site.solid {
                site.thrust = 0.;
                if matches!(site.device, Device::Motor(_)) {
                    site.device = Device::Open;
                }
            }
        }
    }

    /// Disable a burned motor or close a tank's outlet immediately. Any
    /// remaining charge belongs solely to its rupture until drained.
    pub(crate) fn isolate(&mut self, ids: &Slots) {
        for id in ids.iter() {
            self.sites[id].isolate(false);
        }
    }

    pub(crate) fn crush(&mut self, ids: Slots) {
        for id in ids.iter() {
            self.sites[id].crush();
        }
    }

    pub(crate) fn ruptures(&self, row: usize) -> impl Iterator<Item = (usize, Rupture)> + '_ {
        self.connected(row)
            .enumerate()
            .filter_map(|(slot, (id, site))| site.rupture(slot, self.tanks[id]))
    }

    pub(crate) fn charged(&self, id: usize) -> bool {
        self.sites[id].device == Device::Charged
    }
    pub(crate) fn arm(&mut self, id: usize, at: f64) {
        if self.charged(id) {
            self.sites[id].device = Device::Countdown(at);
        }
    }
    pub(crate) fn discharge(&mut self, id: usize, now: f64) -> f64 {
        self.sites[id].discharge(now)
    }

    /// A lost vehicle leaves no inventory, hot motor or pending charge.
    pub(crate) fn destroy(&mut self) {
        self.tanks.fill([0.; 3]);
        for site in &mut self.sites {
            site.device = Device::Closed;
            site.loaded = false;
            site.loss = 100;
            site.incoming_leak = 0.;
        }
    }

    /// Use the hull's persistent pad ordinal even after a stack cut.
    pub(crate) fn incoming_leak(&mut self, id: usize) -> &mut f64 {
        &mut self.sites[id].incoming_leak
    }

    pub(crate) fn drain(&mut self, id: usize, fraction: f64) -> Vent {
        drain(&mut self.tanks[id], fraction, self.sites[id].dry)
    }

    pub(crate) fn apply_damage(&mut self, row: usize, damage: &[u8]) {
        for (site, &loss) in self.sites.iter_mut().filter(|p| p.cut <= row).zip(damage) {
            site.damage(loss);
        }
    }
    fn connected(&self, row: usize) -> impl Iterator<Item = (usize, &Site)> + Clone {
        self.sites
            .iter()
            .enumerate()
            .filter(move |(_, p)| p.cut <= row)
    }

    /// A zero liquid limiter closes the valve without disarming the engine.
    /// Ignition still has to be possible when the pilot raises it again.
    pub(crate) fn engine_controls(&self, id: usize, row: usize) -> Option<EngineControls> {
        let site = self.sites.get(id)?;
        if site.rated <= 0. || !site.open() || site.cut > row {
            return None;
        }
        let active = matches!(site.device, Device::Motor(at) if at >= row);
        let switchable = if active {
            !site.solid
        } else {
            (site.thrust > 0. || !site.local_pack()) && self.part_supply(id, row).supplied
        };
        Some(EngineControls {
            active,
            switchable,
            thrust_limit: (!site.local_pack())
                .then(|| (100. * site.thrust / site.rated).round() as u8),
        })
    }

    /// Move this copy's ignition to the current row. A later shutdown
    /// leaves the tank connected and consumes the pending ignition.
    pub(crate) fn set_engine_active(&mut self, id: usize, row: usize, active: bool) {
        self.sites[id].device = if active {
            Device::Motor(row)
        } else {
            Device::Open
        };
    }

    pub(crate) fn set_thrust_limit(&mut self, id: usize, percent: u8) {
        let site = &mut self.sites[id];
        site.thrust = site.rated * f64::from(percent) * 0.01;
    }

    pub(crate) fn set_engine_role(&mut self, id: usize, role: EngineRole) -> bool {
        let site = &mut self.sites[id];
        if site.role == role {
            return false;
        }
        site.role = role;
        true
    }

    pub(crate) fn set_flow_priority(&mut self, id: usize, priority: i8) -> bool {
        let site = &mut self.sites[id];
        if !(-10..=10).contains(&priority)
            || site.rank.0 == priority
            || !site.open()
            || site.local_pack()
            || site.spec.fuel <= 0.
        {
            return false;
        }
        site.rank.0 = priority;
        true
    }

    /// Only newly armed motors count. A continuing core can produce thrust
    /// on both sides of an otherwise dead ignition, even at full throttle.
    pub(crate) fn can_ignite(&self, row: usize) -> bool {
        let supplies = self.supply(row);
        self.connected(row).any(|(id, site)| {
            site.device == Device::Motor(row)
                && (site.limit(row) > 0. || !site.local_pack())
                && site.available(&self.tanks[id], &supplies[site.network]) > EMPTY
        })
    }

    pub(crate) fn remove_stage(&mut self, row: usize) {
        for site in &mut self.sites {
            if site.cut > row && site.cut != usize::MAX {
                site.cut -= 1;
            }
            if let Device::Fairing(at) = &mut site.device
                && *at > row
            {
                *at -= 1;
            }
            if let Device::Motor(at) = site.device {
                site.device = if at == row {
                    Device::Open
                } else {
                    Device::Motor(at - usize::from(at > row))
                };
            }
        }
    }

    /// Capture the engine commands before the next row ignites or the
    /// pilot throttle changes. Each result has its own supplies even
    /// where a severed crossfeed used to connect them.
    pub(crate) fn release(&self, row: usize, slots: &Slots, valves: Valves<'_>) -> ReleasedFeed {
        let mut lines = Vec::with_capacity(slots.len());
        for (slot, (id, site)) in self.connected(row).enumerate() {
            if !slots.contains(slot) {
                continue;
            }
            let mut site = site.clone();
            if matches!(site.device, Device::Fairing(_)) {
                site.dry = site.dry_at(row);
                site.device = Device::Open;
            }
            if matches!(site.device,Device::Motor(at) if at<row) {
                site.device = Device::Open;
            }
            if site.spec.ion_kw > 0. {
                // Unpiloted wreckage carries no live electric bus.
                site.thrust = 0.;
            } else if !site.solid {
                // The external supply can have closed since the last
                // allocation. Do not latch a now inactive valve at a cut.
                site.thrust *= if site.spec.airbreathing && valves.meter(&site) == 0. {
                    0.
                } else {
                    valves.get(slot, &site)
                };
                site.role = EngineRole::Main;
            }
            lines.push(Line {
                site,
                tank: self.tanks[id],
                rates: [0.; 3],
                output: 0.,
            });
        }
        debug_assert_eq!(lines.len(), slots.len());
        ReleasedFeed {
            lines,
            pressure_atm: self.pressure_atm,
            inlet_air: self.inlet_air,
            thrust: 0.,
            flow: 0.,
            duration: f64::INFINITY,
        }
    }

    fn calculate(
        &self,
        row: usize,
        tanks: &Tanks,
        valves: Valves<'_>,
        atm: f64,
        ion_scale: f64,
        window: Option<Window>,
    ) -> Pulse {
        // An intact coasting craft needs no network lookup or compaction.
        // Walk from the outboard end so dropped hardware and boosters
        // usually send us straight to the general schedule.
        if valves.idle() && self.sites.iter().rev().all(|p| p.cut <= row && !p.solid) {
            return Pulse::idle(self.sites.len(), self.sites.len());
        }
        let connected = self.connected(row).map(|(id, site)| (id, site, &tanks[id]));
        Self::schedule(
            row,
            valves,
            atm,
            self.inlet_air,
            ion_scale,
            window,
            connected,
        )
    }

    fn supply(&self, row: usize) -> Scratch<Circuit> {
        let connected = self.connected(row);
        let networks = connected
            .clone()
            .map(|(_, p)| p.network + 1)
            .max()
            .unwrap_or(0);
        let mut circuits = Scratch::new(networks, Circuit::default());
        Self::collect_supply(
            &mut circuits,
            connected.map(|(i, p)| (i, p, &self.tanks[i])),
        );
        circuits
    }

    fn collect_supply<'a>(
        circuits: &mut [Circuit],
        connected: impl Iterator<Item = (usize, &'a Site, &'a [f64; 3])>,
    ) {
        for (_, p, tank) in connected {
            if !p.open() {
                continue;
            }
            let circuit = &mut circuits[p.network];
            if p.loaded {
                for (k, pool) in circuit.pools.iter_mut().enumerate() {
                    pool.add(p.rank, tank[k]);
                }
            }
        }
    }

    // Ducts are shared across this airframe even when the liquid circuits
    // are isolated. Do not reserve air for a valve that cannot draw fuel.
    fn allocation<'a>(
        row: usize,
        valves: Option<Valves<'_>>,
        atm: f64,
        air: Option<InletAir>,
        window: Option<Window>,
        circuits: &[Circuit],
        connected: impl Iterator<Item = (usize, &'a Site, &'a [f64; 3])>,
    ) -> air::Allocation {
        let sites = connected.enumerate().map(|(slot, (_, p, tank))| {
            let request = if p.spec.air_draw_kg_s > 0.
                && p.available(tank, &circuits[p.network]) > EMPTY
                && p.spec.installed_performance(atm, air, p.axis).0 > 0.
            {
                let valve = valves.map_or(1., |v| v.get(slot, p));
                p.air_demand(p.limit(row) * valve / p.rated, window)
                    * valves.map_or(1., |v| v.meter(p))
            } else {
                0.
            };
            (p, request)
        });
        let controlled = valves.filter(|v| !v.reaction.is_empty()).map(|_| row);
        air::Allocation::new(atm, air, controlled, sites)
    }

    fn full_air(&self, row: usize, circuits: &[Circuit]) -> air::Allocation {
        Self::allocation(
            row,
            None,
            self.pressure_atm,
            self.inlet_air,
            None,
            circuits,
            self.connected(row).map(|(i, s)| (i, s, &self.tanks[i])),
        )
    }

    /// A mixer budgets equilibrium flow. After a downward command the
    /// retained drive can still demand more. Reserve the non-air ports
    /// first and cap each controlled motor's peak over this interval.
    /// This limit is independent of the ducts, which are allocated next.
    pub(crate) fn controlled<'a>(
        &self,
        row: usize,
        now: f64,
        main: f64,
        reaction: &'a [f64],
        supply: Option<f64>,
    ) -> Valves<'a> {
        let mut valves = Valves {
            main,
            reaction,
            reaction_air: 1.,
        };
        // With RCS armed, Shared motors can still be on direct throttle
        // between a supply change and the first allocation.
        let Some(mut left) = supply.filter(|_| self.turbines && !valves.idle()) else {
            return valves;
        };
        let circuits = self.supply(row);
        let mut demand = 0.;
        for (slot, (id, site)) in self.connected(row).enumerate() {
            if !site.role.reaction() {
                continue;
            }
            let command = site.limit(row) * valves.get(slot, site);
            if command <= 0. || site.available(&self.tanks[id], &circuits[site.network]) <= EMPTY {
                continue;
            }
            let spec = site.spec;
            let (flow, _) =
                spec.installed_performance(self.pressure_atm, self.inlet_air, site.axis);
            if spec.airbreathing {
                let peak = site.air_demand(command / site.rated, Some(Window { now, dt: 0. }));
                demand += peak * site.rated * flow / (spec.isp * G0);
            } else {
                let (rated, isp) = site.impulse(self.pressure_atm);
                if isp > 0. {
                    left -= command * flow / (rated * G0);
                }
            }
        }
        // A cut can put an off-envelope Shared engine back into working
        // air before the next mix. Latch a closed valve even when it
        // drew nothing at the instant the budget ran out.
        if left <= 0. {
            valves.reaction_air = 0.;
        } else if demand > 0. {
            valves.reaction_air = (left / demand).min(1.);
        }
        valves
    }

    pub(crate) fn reaction_limit(&self, row: usize) -> f64 {
        self.connected(row)
            .filter(|(_, s)| s.role.reaction())
            .map(|(_, s)| s.limit(row))
            .sum()
    }

    /// Enumerate armed reaction jets once, in current physical order.
    /// Pass the slot, requested main thrust, force ceiling, fuel cost per
    /// newton-second and inverse valve map. The ceiling uses a full set
    /// of competing inlets. A disk's full-power cost is conservative at
    /// partial power, and the live pulse reports its actual cost.
    pub(crate) fn reaction_sites(
        &self,
        row: usize,
        throttle: f64,
        mut visit: impl FnMut(usize, f64, f64, f64, ReactionValve),
    ) {
        let supplies = self.supply(row);
        let air = self.turbines.then(|| self.full_air(row, &supplies));
        for (slot, (id, site)) in self.connected(row).enumerate() {
            if !site.role.reaction() {
                continue;
            }
            let max = site.limit(row);
            let (flow, efficiency, _) =
                site.performance(self.pressure_atm, self.inlet_air, max / site.rated);
            let delivery = flow * air.as_ref().map_or(1., |a| a.fraction(site));
            if max > 0.
                && site.available(&self.tanks[id], &supplies[site.network]) > EMPTY
                && delivery > 0.
            {
                let (vacuum, isp) = site.impulse(self.pressure_atm);
                let isp = isp * efficiency;
                if isp == 0. {
                    continue;
                }
                let limit = max * delivery * (isp / vacuum);
                let installed = max * flow * (isp / vacuum);
                let disk = site.spec.prop_installation().map(|prop| {
                    let air = self.inlet_air.expect("powered disk");
                    let v = air.velocity.dot(site.axis).max(0.);
                    let area = std::f64::consts::PI * (prop.diameter_m * 0.5).powi(2);
                    v / (v * v + 2. * installed / (air.density * area)).sqrt()
                });
                let main = if !site.role.main() {
                    0.
                } else if disk.is_some() {
                    site.spec
                        .propeller(
                            self.pressure_atm,
                            self.inlet_air,
                            site.axis,
                            max * throttle / site.rated,
                        )
                        .thrust
                } else {
                    (installed * throttle).min(limit)
                };
                visit(
                    slot,
                    main,
                    limit,
                    (isp * G0).recip(),
                    ReactionValve { installed, disk },
                );
            }
        }
    }

    pub(crate) fn commanded(&self, row: usize, valves: Valves<'_>) -> Pulse {
        self.powered(row, valves, 1.)
    }

    pub(crate) fn powered(&self, row: usize, valves: Valves<'_>, ion_scale: f64) -> Pulse {
        self.calculate(row, &self.tanks, valves, self.pressure_atm, ion_scale, None)
    }

    pub(crate) fn live(
        &self,
        row: usize,
        valves: Valves<'_>,
        ion_scale: f64,
        now: f64,
        dt: f64,
    ) -> Pulse {
        self.calculate(
            row,
            &self.tanks,
            valves,
            self.pressure_atm,
            ion_scale,
            Some(Window { now, dt }),
        )
    }

    fn schedule<'a>(
        row: usize,
        valves: Valves<'_>,
        atm: f64,
        inlet_air: Option<InletAir>,
        ion_scale: f64,
        window: Option<Window>,
        connected: impl Iterator<Item = (usize, &'a Site, &'a [f64; 3])> + Clone,
    ) -> Pulse {
        let sample = |w| Self::sample(row, valves, atm, inlet_air, ion_scale, w, connected.clone());
        let mut burn = sample(window);
        // A rising (or falling) fuel rate changes its own cutoff. Solve
        // for the first interval whose mean rate empties a pool. This is
        // rare, and does not affect equilibrium forecasts or rocket burns.
        if let Some(w) = window
            && !burn.drives.is_empty()
            && burn.duration < w.dt
        {
            let (mut lo, mut hi) = (0., w.dt);
            for _ in 0..56 {
                let dt = (lo + hi) * 0.5;
                let probe = sample(Some(Window { dt, ..w }));
                if probe.duration > dt {
                    lo = dt;
                } else {
                    hi = dt;
                    burn = probe;
                }
            }
        }
        burn
    }

    fn sample<'a>(
        row: usize,
        valves: Valves<'_>,
        atm: f64,
        inlet_air: Option<InletAir>,
        ion_scale: f64,
        window: Option<Window>,
        connected: impl Iterator<Item = (usize, &'a Site, &'a [f64; 3])> + Clone,
    ) -> Pulse {
        // Size all three buffers together. Both pad inventory and network
        // IDs can be sparse after separation. Both connected sites and
        // released lines arrive in inventory order. Outputs are compact.
        let mut inventory = 0;
        let mut count = 0;
        let mut networks = 0;
        let mut commanded = !valves.idle();
        let mut ducts = false;
        for (id, p, _) in connected.clone() {
            debug_assert!(id >= inventory);
            inventory = id + 1;
            networks = networks.max(p.network + 1);
            commanded |= p.solid;
            ducts |= p.spec.air_draw_kg_s > 0.;
            count += 1;
        }
        let mut burn = Pulse::idle(inventory, count);
        // Only solids bypass the throttle and reaction commands.
        if !commanded {
            return burn;
        }
        // On a single shared feed, initialise only the circuit we use.
        let mut shared;
        let mut separate;
        let circuits = if networks == 1 {
            shared = Circuit::default();
            std::slice::from_mut(&mut shared)
        } else {
            separate = Scratch::new(networks, Circuit::default());
            &mut separate[..]
        };
        Self::collect_supply(circuits, connected.clone());
        let air = ducts.then(|| {
            Self::allocation(
                row,
                Some(valves),
                atm,
                inlet_air,
                window,
                circuits,
                connected.clone(),
            )
        });
        // Ambient pressure is fixed for one schedule. Reuse the last
        // catalogue sample across identical motors, including after a
        // restore. A designed nozzle has its own pressure curve.
        let mut last_spec: Option<(&Spec, f64)> = None;
        for (i, (id, p, tank)) in connected.clone().enumerate() {
            let limit = p.limit(row);
            if limit <= 0. {
                continue;
            }
            let circuit = &mut circuits[p.network];
            let available = p.available(tank, circuit);
            if available <= EMPTY {
                continue;
            }
            let (power, boundary) = if p.solid {
                p.spec.solid_power(available, p.charge_kg)
            } else if p.spec.ion_kw > 0. {
                (ion_scale, 0.)
            } else {
                (1., 0.)
            };
            let command = limit * valves.get(i, p) * power;
            if command <= 0. {
                continue;
            }
            // The stage capacity is measured in the bay's vacuum report.
            // A grounded fan still has a tankful of reachable liquid fuel.
            if p.spec.fuel_only_motor() {
                circuit.single = true;
            } else if p.local_pack() {
                burn.usable += available;
            }
            // Catalogue validation reserves turbines and inlet demand for
            // airbreathers. A vacuum-only motor still cuts out in air.
            let (vacuum, efficiency, disk) = if p.spec.airbreathing {
                let fraction = valves.meter(p) * air.as_ref().map_or(1., |a| a.capacity(p));
                let (drive, target) = p.drive(command / p.rated, fraction, window);
                let (flow, efficiency, disk) = p.performance(atm, inlet_air, drive);
                if window.is_some_and(|w| w.dt > 0.) && flow > 0. && efficiency > 0. && target > 0.
                {
                    burn.ramping |= (drive - target).abs() > 1e-10;
                    burn.drives.push((id, target));
                }
                (p.rated * drive * flow, efficiency, disk)
            } else {
                (command * p.spec.intake_fraction(atm), 1., None)
            };
            if vacuum <= 0. {
                continue;
            }
            let (rated, isp) = if p.curve.is_some() {
                p.impulse(atm)
            } else {
                let isp = match last_spec {
                    Some((spec, value)) if std::ptr::eq(p.spec, spec) => value,
                    _ => {
                        let value = p.spec.isp_at_pressure(atm);
                        last_spec = Some((p.spec, value));
                        value
                    }
                };
                (p.spec.isp, isp)
            };
            let isp = isp * efficiency;
            if isp == 0. {
                continue;
            }
            let rate = vacuum / (rated * G0);
            let force = vacuum * (isp / rated);
            if p.local_pack() {
                burn.rates[id][2] = rate;
                burn.duration = burn.duration.min((available - boundary) / rate);
            } else {
                if p.spec.fuel_only_motor() {
                    circuit.single_flow += rate;
                } else {
                    circuit.rocket = true;
                    circuit.rocket_flow.add(p, rate);
                }
            }
            burn.outputs[i] = if window.is_some_and(|w| w.dt == 0.) {
                disk.unwrap_or(force)
            } else {
                force
            };
            burn.thrust += force;
            burn.axis = burn.axis + p.axis * force;
            burn.flow += rate;
            if p.role.reaction() {
                burn.reaction_flow += rate;
            }
        }
        if burn.thrust > 0. {
            burn.axis = burn.axis * burn.thrust.recip();
        }
        for circuit in circuits.iter() {
            burn.usable += circuit.usable_mass();
        }
        if burn.flow == 0. {
            return burn;
        }
        for (id, p, tank) in connected {
            if !p.loaded || !p.open() {
                continue;
            }
            let circuit = &circuits[p.network];
            for (k, pool) in circuit.pools.iter().enumerate() {
                let rate = circuit.rocket_flow.component(k)
                    + if k == 0 { circuit.single_flow } else { 0. };
                if rate > 0. && pool.rank == Some(p.rank) && tank[k] > EMPTY {
                    burn.rates[id][k] = rate * (tank[k] / pool.amount);
                    burn.duration = burn.duration.min(pool.amount / rate);
                }
            }
        }
        burn
    }
    pub(crate) fn rotate(&mut self, pulse: &Pulse, start: f64, dt: f64) {
        for &(id, target) in &pulse.drives {
            self.sites[id].drive_rotor(start, dt, target);
        }
    }
    pub(crate) fn response(&self, id: usize, now: f64) -> Option<f64> {
        self.sites.get(id)?.response(now)
    }
    pub fn rotor_angle(&self, id: usize, t: f64) -> Option<f64> {
        self.sites.get(id)?.rotor_angle(t)
    }
    pub fn rotor_hz(&self, id: usize, t: f64) -> Option<f64> {
        self.sites.get(id)?.rotor_hz(t)
    }
    pub(crate) fn propeller_output(
        &self,
        id: usize,
        slot: usize,
        row: usize,
        valves: Valves<'_>,
        now: Option<f64>,
    ) -> Option<PropellerOutput> {
        let site = &self.sites[id];
        if site.spec.shaft_power_kw() == 0. {
            return None;
        }
        let request = site.limit(row) * valves.get(slot, site) / site.rated;
        if request <= 0. || !self.part_supply(id, row).supplied {
            return Some(PropellerOutput::default());
        }
        let (drive, _) = site.drive(
            request,
            valves.meter(site),
            now.map(|now| Window { now, dt: 0. }),
        );
        Some(
            site.spec
                .propeller(self.pressure_atm, self.inlet_air, site.axis, drive),
        )
    }

    pub(crate) fn nozzle(&self, id: usize) -> Nozzle {
        self.sites[id].nozzle()
    }

    pub(crate) fn rating(&self, id: usize) -> Rating {
        self.sites[id].rating(self.pressure_atm, self.inlet_air)
    }

    pub(crate) fn part_supply(&self, id: usize, row: usize) -> PartSupply {
        self.supply_reading(id, row, None)
    }

    pub(crate) fn supply_reading(
        &self,
        id: usize,
        row: usize,
        live: Option<(Valves<'_>, f64)>,
    ) -> PartSupply {
        let p = &self.sites[id];
        let amounts = self.tanks[id];
        let motor = p.spec.thrust > 0.;
        let mut intake = 1.;
        let supplied = motor
            && if p.local_pack() {
                amounts[2] > EMPTY
            } else {
                let circuits = self.supply(row);
                if p.spec.airbreathing {
                    let (flow, _) =
                        p.spec
                            .installed_performance(self.pressure_atm, self.inlet_air, p.axis);
                    intake = if flow == 0. {
                        0.
                    } else if p.spec.air_draw_kg_s == 0. {
                        1.
                    } else if let Some((valves, now)) = live
                        && !valves.idle()
                    {
                        Self::allocation(
                            row,
                            Some(valves),
                            self.pressure_atm,
                            self.inlet_air,
                            Some(Window { now, dt: 0. }),
                            &circuits,
                            self.connected(row).map(|(i, s)| (i, s, &self.tanks[i])),
                        )
                        .fraction(p)
                    } else {
                        self.full_air(row, &circuits).fraction(p)
                    };
                }
                p.available(&amounts, &circuits[p.network]) > EMPTY
            };
        PartSupply {
            mass: p.dry_at(row) + amounts.iter().sum::<f64>(),
            amounts,
            tank_mix: p.tank_mix,
            solid: p.solid,
            priority: p.rank.0,
            role: p.role,
            intake,
            limiter: if p.rated > 0. { p.thrust / p.rated } else { 0. },
            enabled: p.limit(row) > 0.,
            supplied,
        }
    }

    pub(crate) fn amounts(&self, row: usize, slot: usize) -> Option<[f64; 3]> {
        self.connected(row).nth(slot).map(|(id, _)| self.tanks[id])
    }
    pub(crate) fn pulse(&self, row: usize, throttle: f64) -> Pulse {
        self.commanded(row, Valves::direct(throttle))
    }
    pub(crate) fn consume(&mut self, burn: &Pulse, elapsed: f64) {
        burn.debit(&mut self.tanks, elapsed);
    }

    pub(crate) fn update(&self, row: usize, stage: &mut Stage) {
        let burn = self.pulse(row, 1.);
        let mut mass = 0.;
        stage.resize(burn.outputs.len());
        stage.solid_mask.clear();
        stage.reaction_mask.clear();
        stage.solid_thrust = 0.;
        stage.solid_vertical = 0.;
        stage.ion_kw = 0.;
        stage.ion_thrust = 0.;
        for (i, (id, p)) in self.connected(row).enumerate() {
            let loaded = self.tanks[id].iter().sum::<f64>();
            stage.loads[i] = loaded;
            if p.role.reaction() {
                stage.reaction_mask.insert(i);
            }
            if p.solid {
                stage.solid_mask.insert(i);
                stage.solid_thrust += burn.outputs[i];
                stage.solid_vertical += burn.outputs[i] * p.axis.y;
            } else if p.spec.ion_kw > 0. {
                stage.ion_kw += p.spec.ion_kw * burn.outputs[i] / p.rated;
                stage.ion_thrust += burn.outputs[i];
            }
            mass += p.dry_at(row) + loaded;
        }
        stage.outputs.copy_from_slice(&burn.outputs);
        stage.fuel = burn.usable;
        stage.dry = mass - stage.fuel;
        stage.thrust = burn.thrust;
        stage.axis = burn.axis;
        stage.isp = if burn.flow > 0. {
            burn.thrust / (burn.flow * G0)
        } else {
            0.
        };
    }

    /// Drop a spent branch while the other engines continue. If a
    /// branch never fires, its inaccessible propellant stays as ballast.
    fn spent_drop(&self, row: usize, tanks: &Tanks) -> bool {
        if row == 0 {
            return false;
        }
        let mut had_tank = false;
        for (i, p) in self.sites.iter().enumerate() {
            if p.cut == row && p.loaded {
                had_tank = true;
                if p.open() && tanks[i].iter().any(|a| *a > EMPTY) {
                    return false;
                }
            }
        }
        had_tank
    }
    pub(crate) fn spent(&self, row: usize) -> bool {
        self.spent_drop(row, &self.tanks)
    }

    fn next_interval(&self, row: usize, tanks: &mut Tanks, atm: f64) -> Option<Interval> {
        let burn = self.calculate(row, tanks, Valves::direct(1.), atm, 1., None);
        if burn.flow <= 0. {
            return None;
        }
        let mass = self
            .connected(row)
            .map(|(id, p)| p.dry_at(row) + tanks[id].iter().sum::<f64>())
            .sum();
        burn.debit(tanks, burn.duration);
        Some(Interval {
            mass,
            exhaust: burn.axis.len() * (burn.thrust / burn.flow),
            flow: burn.flow,
            duration: burn.duration,
        })
    }

    /// Fly an ideal full-power sequence on a scratch inventory. Actual
    /// staging is manual and can interrupt any of these intervals early.
    pub(crate) fn forecast(&self, count: usize, atm: f64) -> Vec<f64> {
        let mut tanks = self.tanks.clone();
        let mut result = vec![0.; count];
        for row in (0..count).rev() {
            while !self.spent_drop(row, &tanks)
                && let Some(interval) = self.next_interval(row, &mut tanks, atm)
            {
                result[row] += interval.delta_v();
            }
        }
        result
    }

    /// A maneuver assumes no stage action during the commanded burn.
    pub(crate) fn burn_time(&self, row: usize, mut dv: f64, atm: f64) -> Option<f64> {
        if !dv.is_finite() || dv < 0. {
            return None;
        }
        let mut tanks = self.tanks.clone();
        let mut elapsed = 0.;
        while dv > 0. {
            let interval = self.next_interval(row, &mut tanks, atm)?;
            let available = interval.delta_v();
            if dv <= available {
                let used = -interval.mass * (-dv / interval.exhaust).exp_m1();
                return Some(elapsed + used / interval.flow);
            }
            elapsed += interval.duration;
            dv -= available;
        }
        Some(elapsed)
    }
}

/// Independent mass-flow reference for the rocket equation at any pressure.
#[cfg(test)]
pub(super) fn rated_flow(part: Part) -> f64 {
    let motor = part.spec();
    motor.thrust / (motor.isp * G0)
}

#[cfg(test)]
mod performance;
#[cfg(test)]
mod response_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flight::Flight;

    fn close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() < 1e-7, "{actual} != {expected}");
    }
    fn stack(parts: &[Part]) -> Craft {
        let mut c = Craft::empty();
        for &part in parts {
            c.insert(part, c.stack_len()).unwrap();
        }
        c
    }
    fn launch(c: &Craft) -> Flight {
        let mut f = Flight::try_new(c).unwrap();
        close(f.delta_v(), c.check().at_pressure(1.).dv);
        f.launch();
        f
    }
    fn vacuum(c: &Craft) -> Flight {
        let mut f = Flight::try_new(c).unwrap();
        f.orbit_test();
        f.set_throttle(1.);
        close(f.delta_v(), c.check().dv);
        f
    }

    #[test]
    fn circuit_ids_match_ordered_relabelling_through_cuts_and_cycles() {
        fn check(networks: &[usize], paths: &[(usize, usize)]) {
            // Independent eager relabelling, including the exact group
            // chosen by the first endpoint of each surviving fitting.
            let mut expected: Vec<_> = (0..networks.len()).collect();
            for &(a, b) in paths {
                if networks[a] == networks[b] {
                    let (to, from) = (expected[a], expected[b]);
                    for id in &mut expected {
                        if *id == from {
                            *id = to;
                        }
                    }
                }
            }
            let mut actual = networks.to_vec();
            restrict_circuits(&mut actual, |id| id, paths.iter().copied());
            assert_eq!(actual, expected);
        }
        check(&[], &[]);
        // All ordered three-edge sequences on four members, including
        // reverse edges, loops and repeated fittings across closed valves.
        for n in 0..4096 {
            let paths = [0, 4, 8].map(|shift| ((n >> shift) & 3, (n >> (shift + 2)) & 3));
            check(&[0; 4], &paths);
            check(&[3, 7, 3, 7], &paths);
        }
        let mut chain: Vec<_> = (1..512).map(|i| (i, i - 1)).collect();
        check(&[0; 512], &chain);
        chain.reverse();
        check(&[0; 512], &chain);
    }

    #[test]
    fn severed_fittings_stay_closed_on_retained_and_released_motors() {
        let craft = Craft::decode("KSP7 0 Fa 0,90,0,2,0,0,BaDa").unwrap();
        let mut feed = craft.check().routing;
        let mut fragment = feed.release(0, &Slots::all(5), Valves::direct(1.));
        let fittings = [(0, 1), (1, 2), (0, 3), (3, 4)];
        for (broken, armed) in [
            (None, [true, true]),
            (Some(2), [false, true]),
            (None, [false, true]),
            (Some(4), [false, false]),
        ] {
            let remaining = fittings
                .into_iter()
                .filter(|&(_, child)| Some(child) != broken);
            feed.restrict(remaining.clone());
            fragment.restrict(remaining);
            let burn = feed.pulse(0, 1.);
            let outputs = fragment.plan(&[0; 5]);
            assert_eq!(&*burn.outputs, &*outputs);
            assert_eq!(burn.duration, fragment.duration);
            assert_eq!([outputs[2] > 0., outputs[4] > 0.], armed);
            for (slot, line) in fragment.lines.iter().enumerate() {
                assert_eq!(line.rates, burn.rates[slot]);
                assert_eq!(line.site.network, feed.sites[slot].network);
            }
        }
    }

    #[test]
    fn shared_propellant_and_reaction_draw_have_one_cutoff_per_component() {
        let mut craft = stack(&[Capsule, Tank, Tank, Engine]);
        craft.attach(Part::GR1, 1, 0, 0, 1).unwrap();
        let valves = Valves {
            main: 0.8,
            reaction: &[0., 0., 0., 0.8, 0.375],
            reaction_air: 1.,
        };
        let main = rated_flow(Engine) * valves.main;
        let jet = rated_flow(Part::GR1) * valves.reaction[4];
        let mix = Engine.spec().liquid_mixture().unwrap_or(MIX);
        let rates = [main * mix[0] + jet, main * mix[1]];

        // The two tanks supply opposite proportions of the two chemicals.
        // In the second trial only the reaction motor can keep running.
        for (amounts, first) in [([4., 80.], 0), ([80., 4.], 1)] {
            let mut feed = craft.check().routing;
            let [fuel, oxygen] = amounts;
            feed.tanks[1] = [0.25 * fuel, 0.75 * oxygen, 0.];
            feed.tanks[2] = [0.75 * fuel, 0.25 * oxygen, 0.];
            let burn = feed.commanded(0, valves);
            close(burn.duration, amounts[first] / rates[first]);
            close(burn.flow, main + jet);
            let mut fragment = feed.release(0, &Slots::all(5), valves);
            fragment.plan(&[0; 5]);
            assert_eq!(burn.duration, fragment.duration);
            for id in [1, 2] {
                assert_eq!(burn.rates[id], fragment.lines[id].rates);
                for k in 0..2 {
                    close(burn.rates[id][k], rates[k] * feed.tanks[id][k] / amounts[k]);
                }
            }
            feed.consume(&burn, burn.duration);
            for id in [1, 2] {
                assert_eq!(feed.tanks[id][first], 0.);
                assert!(feed.tanks[id][1 - first] > 0.);
            }
            let next = feed.commanded(0, valves);
            close(next.flow, if first == 1 { jet } else { 0. });
        }
    }

    #[test]
    fn linked_and_restored_rockets_keep_their_own_pressure_and_mixture() {
        // Four pairs with the same mount. Stock, two distinct nozzles,
        // then stock again. Every copy has a private tank and its own valve.
        let mut craft = Craft::decode(concat!(
            "KSP7 0 Fa 0,0,0,2,1,0,BaDa 0,45,0,2,1,0,BaDa",
            " 0,90,0,2,1,0,BaDa 0,135,0,2,1,0,BaDa"
        ))
        .unwrap();
        for (id, propellant) in [
            (3, None),
            (6, Some(Propellant::Hydrogen)),
            (9, Some(Propellant::Methane)),
            (12, None),
        ] {
            set(&mut craft, id, |config| {
                config.role = EngineRole::Shared;
                config.engine = propellant.map(|propellant| EngineDesign {
                    propellant,
                    ..EngineDesign::for_part(Engine).unwrap()
                });
            });
        }
        let report = craft.check();
        let row = report.groups.len() + usize::from(report.pad.is_some()) - 1;
        let mut feed = report.routing;
        let mut commands = [0.; 25];
        for index in 1..=8 {
            let id = index * 3;
            commands[id] = index as f64 / 8.;
            feed.sites[id].damage(3 * index as u8);
        }
        let valves = Valves {
            main: 0.,
            reaction: &commands,
            reaction_air: 1.,
        };
        // A snapshot reproduces the numbers without retaining shared Arcs.
        let mut restored: Routing =
            bincode::deserialize(&bincode::serialize(&feed).unwrap()).unwrap();
        let left = restored.sites[9].curve.as_ref().unwrap();
        let right = restored.sites[12].curve.as_ref().unwrap();
        assert!(!Arc::ptr_eq(left, right));
        for atm in [0., 0.5, 1., 5., 300., 0.12] {
            feed.pressure_atm = atm;
            restored.pressure_atm = atm;
            let burn = feed.commanded(row, valves);
            let cold = restored.commanded(row, valves);
            assert_eq!(&*burn.rates, &*cold.rates);
            assert_eq!(&*burn.outputs, &*cold.outputs);
            assert_eq!(burn.duration, cold.duration);
            assert_eq!(burn.axis, cold.axis);
            for id in (3..=24).step_by(3) {
                let site = &feed.sites[id];
                let vacuum = site.limit(row) * commands[id];
                let (rated, isp) = site.impulse(atm);
                assert_eq!(burn.outputs[id], vacuum * (isp / rated));
                let flow = if isp == 0. { 0. } else { vacuum / (rated * G0) };
                let [fuel, oxygen] = site.valve_mix().map(|v| v * flow);
                assert_eq!(burn.rates[id - 1], [fuel, oxygen, 0.]);
            }
        }
    }

    #[test]
    fn negative_priorities_select_each_component_and_fall_back_after_cutoff() {
        let mut craft = stack(&[Capsule, Tank, Tank, Tank, Engine]);
        set(&mut craft, 1, |config| config.priority = -10);
        for slot in [2, 3] {
            set(&mut craft, slot, |config| config.priority = -9);
        }
        let mut feed = craft.check().routing;
        let reserve = feed.tanks[1];
        feed.tanks[2][0] = EMPTY;
        feed.tanks[3][1] = EMPTY.next_down();
        let first = feed.pulse(0, 1.);
        assert_eq!(first.rates[1], [0.; 3]);
        assert_eq!(first.rates[2][0], 0.);
        assert_eq!(first.rates[3][1], 0.);
        assert!(first.rates[2][1] > 0. && first.rates[3][0] > 0.);
        feed.consume(&first, first.duration);
        assert_eq!(feed.tanks[1], reserve);
        let fallback = feed.pulse(0, 1.);
        assert_eq!(fallback.rates[1][0], first.rates[3][0]);
        assert_eq!(fallback.rates[1][1], first.rates[2][1]);
        assert_eq!(fallback.rates[2..4], [[0.; 3]; 2]);
        feed.consume(&fallback, fallback.duration);
        assert_eq!(feed.pulse(0, 1.).flow, 0.);
    }

    #[test]
    fn ignition_readout_and_draw_agree_at_each_tank_cutoff() {
        // Two individually exhausted stores must not be pooled into a
        // fresh ignition, even if their sum exceeds the cutoff.
        for propellant in [
            Propellant::Kerosene,
            Propellant::Methane,
            Propellant::Hydrogen,
        ] {
            let mut craft = stack(&[Capsule, Tank, Tank, Engine]);
            set(&mut craft, 3, |config| {
                config.engine = Some(EngineDesign {
                    propellant,
                    ..EngineDesign::for_part(Engine).unwrap()
                });
            });
            let full = craft.check().routing;
            for k in 0..2 {
                for kg in [0., EMPTY.next_down(), EMPTY, EMPTY.next_up()] {
                    let mut feed = full.clone();
                    feed.tanks[1][k] = EMPTY;
                    feed.tanks[2][k] = kg;
                    let supplied = kg > EMPTY;
                    assert_eq!(feed.can_ignite(0), supplied);
                    assert_eq!(feed.part_supply(3, 0).supplied, supplied);
                    let burn = feed.pulse(0, 1.);
                    assert_eq!(burn.thrust > 0., supplied);
                    assert_eq!(burn.rates[1][k], 0.);
                    assert_eq!(burn.rates[2][k] > 0., supplied);
                    if supplied {
                        assert!(burn.duration > 0. && burn.duration.is_finite());
                        feed.consume(&burn, burn.duration);
                        assert_eq!(feed.tanks[2][k], 0.);
                        assert!(!feed.can_ignite(0));
                        assert_eq!(feed.pulse(0, 1.).flow, 0.);
                    }
                }
            }
        }
    }

    #[test]
    fn local_charges_and_fuel_only_jets_use_the_same_empty_threshold() {
        let mut jets = stack(&[Capsule, Part::Fuselage]);
        jets.attach(Part::GR1, 1, 0, 0, 1).unwrap();
        for (craft, source, component) in [
            (jets, 1, 0),
            (stack(&[Capsule, Tank, Part::NSTAR]), 2, 2),
            (stack(&[Capsule, Tank, Part::P120C]), 2, 2),
        ] {
            let mut feed = craft.check().routing;
            for kg in [0., EMPTY.next_down(), EMPTY, EMPTY.next_up()] {
                feed.tanks[source][component] = kg;
                let supplied = kg > EMPTY;
                assert_eq!(feed.part_supply(2, 0).supplied, supplied);
                let command = Valves {
                    main: 1.,
                    reaction: &[0., 0., 1.],
                    reaction_air: 1.,
                };
                let burn = feed.commanded(0, command);
                assert_eq!(burn.thrust > 0., supplied);
                assert_eq!(burn.rates[source][component] > 0., supplied);
                if source == 1 {
                    let mut armed = false;
                    feed.reaction_sites(0, 0., |_, _, _, _, _| armed = true);
                    assert_eq!(armed, supplied);
                }
            }
        }
    }

    #[test]
    fn nstar_has_an_exact_local_cutoff_and_separation_disconnects_power() {
        use crate::craft::stock::*;
        let mut c = stack(&[FriendshipCommand, Tank, NSTAR]);
        let mut config = c.config(2).unwrap();
        config.fuel = 40;
        config.limit = 80;
        c.set_config(2, config).unwrap();
        assert!(
            c.set_config(
                2,
                Config {
                    role: EngineRole::Shared,
                    ..config
                }
            )
            .is_err()
        );
        assert!(
            c.set_config(
                2,
                Config {
                    oxidizer: 80,
                    ..config
                }
            )
            .is_err()
        );
        assert!(EngineDesign::for_part(NSTAR).is_none());
        let mut routing = c.check().routing;
        let hold = routing.tanks[1];
        let cmd = Valves::direct(0.5);
        let burn = routing.powered(0, cmd, 0.25);
        close(burn.thrust, 0.0092);
        close(burn.duration, 32.6 * (G0 * 3100.) / 0.0092);
        routing.consume(&burn, 0.5 * burn.duration);
        close(routing.tanks[2][2], 16.3);
        let mut released = routing.release(0, &Slots::one(2), cmd);
        released.plan(&[0]);
        assert_eq!((released.thrust, released.flow), (0., 0.));
        assert_eq!(released.amounts(0), Some(routing.tanks[2]));
        let rest = routing.commanded(0, cmd);
        close(rest.duration, burn.duration * 0.125);
        routing.consume(&rest, rest.duration);
        assert_eq!(routing.tanks[1], hold);
        assert_eq!(routing.tanks[2], [0.; 3]);
        assert_eq!(routing.commanded(0, cmd).thrust, 0.);
    }

    #[test]
    fn monopropellant_thrusters_share_fuel_without_oxidizer_in_vacuum() {
        for motor in [Part::GR1, Part::MR80, Part::R4D, Part::SurveyorJet] {
            let mut c = stack(&[Capsule, Part::Fuselage]);
            c.attach(motor, 1, 0, 0, 1).unwrap();
            let r = c.check();
            let mut feed = r.routing;
            let mut sites = Vec::new();
            feed.reaction_sites(0, 0., |slot, _, force, _, _| sites.push((slot, force)));
            let cmd = Valves {
                main: 0.,
                reaction: &[0., 0., 0.6],
                reaction_air: 1.,
            };
            let burn = feed.commanded(0, cmd);
            if motor.spec().monopropellant {
                assert_eq!(sites, vec![(2, motor.spec().thrust)]);
                close(burn.thrust, 0.6 * motor.spec().thrust);
                close(burn.flow, burn.thrust / (motor.spec().isp * G0));
                let before = feed.tanks[1][0];
                feed.consume(&burn, 3.);
                close(before - feed.tanks[1][0], 3. * burn.flow);
                assert_eq!(feed.tanks[1][1], 0.);
            } else {
                assert!(sites.is_empty());
                close(burn.thrust, 0.);
            }
        }
    }

    #[test]
    fn inline_solid_waits_for_the_shroud_and_then_spends_only_its_own_charge() {
        for part in [Part::PSOM, Part::P120C] {
            let mut c = stack(&[Capsule, Tank, part, Split, Core]);
            let mut shape = TankShape::for_part(part).unwrap();
            shape.height_um /= 2;
            shape.top_um = 1_250_000;
            shape.bottom_um = 1_250_000;
            let mut cfg = c.config(2).unwrap();
            cfg.tank = Some(shape);
            c.set_config(2, cfg).unwrap();
            let charge = c.check().loaded_amounts(2).unwrap();
            assert!(charge[2] > 0.);
            assert_eq!(Craft::decode(&c.encode()), Ok(c.clone()));
            let mut f = vacuum(&c);
            let liquids = f.propellants(1).unwrap();
            f.step_to(0.3);
            assert_eq!(f.engine_output(2), 0.);
            assert_eq!(f.propellants(2), Some(charge));
            assert!(f.stage());
            f.set_throttle(0.);
            f.step_to(0.7);
            assert!(f.engine_output(2) > 0.);
            assert!(f.propellants(2).unwrap()[2] < charge[2]);
            assert_eq!(f.propellants(1), Some(liquids));
        }
    }

    #[test]
    fn solid_trace_integrates_across_early_release_and_matches_forecast() {
        for (part, duration, peak) in [(Part::PSOM, 50., 718000.), (Part::P120C, 135., 4650000.)] {
            for length in [1, 2] {
                let mut c = stack(&[Capsule, Core]);
                c.attach(part, 1, 90, 0, 1).unwrap();
                if length > 1 {
                    let mut t = TankShape::for_part(part).unwrap();
                    t.height_um *= length;
                    c.set_config(
                        2,
                        Config {
                            tank: Some(t),
                            ..Config::for_part(part)
                        },
                    )
                    .unwrap();
                }
                let report = c.check().at_pressure(1.);
                let kg = part.spec().fuel * f64::from(length);
                let expected = part.spec().isp_at_pressure(1.) * G0;
                let close_rel =
                    |x: f64, y: f64| assert!((x - y).abs() <= 1e-8 * y.abs().max(1.), "{x} != {y}");
                close_rel(
                    report.dv,
                    expected * (report.mass / (report.mass - kg)).ln(),
                );
                let mut routing = report.routing;
                close_rel(routing.rating(2).thrust, peak);
                let mut time = 0.;
                let mut impulse = 0.;
                let mut maximum = 0_f64;
                for _ in 0..24 {
                    let burn = routing.pulse(0, 0.);
                    let dt = burn.duration;
                    assert!(dt > 0. && dt.is_finite());
                    time += dt;
                    impulse += burn.thrust * dt;
                    maximum = maximum.max(burn.thrust);
                    routing.consume(&burn, dt);
                }
                // Transfer half-way through a band. A detached motor retains
                // the same absolute charge thresholds, even at zero throttle.
                let burn = routing.pulse(0, 0.);
                let dt = 0.5 * burn.duration;
                time += dt;
                impulse += burn.thrust * dt;
                routing.consume(&burn, dt);
                let mut released = routing.release(0, &Slots::one(2), Valves::direct(0.));
                for _ in 0..256 {
                    released.plan(&[0]);
                    if released.thrust == 0. {
                        break;
                    }
                    let dt = released.duration;
                    assert!(dt > 0. && dt.is_finite());
                    close_rel(released.thrust, routing.pulse(0, 0.).thrust);
                    let step = dt.min(0.4 * duration);
                    impulse += released.thrust * step;
                    released.consume(time, time + step, &[]);
                    let live = routing.pulse(0, 0.);
                    routing.consume(&live, step);
                    time += step;
                }
                close_rel(time, duration * f64::from(length));
                close_rel(impulse, kg * expected);
                assert!(maximum > 0.96 * peak && maximum <= peak);
                assert_eq!(released.amounts(0), Some([0.; 3]));
            }
        }
    }

    #[test]
    fn turbine_inlets_share_loss_and_follow_separated_hardware() {
        let mut c = stack(&[Capsule, Part::Fuselage, Part::JT8D]);
        let sea = c.check().at_pressure(1.);
        assert_eq!(sea.routing.pulse(0, 1.).flow, 0.);
        c.attach(Part::RootInlet, 1, 0, 0, 2).unwrap();
        let mut routing = c.check().at_pressure(1.).routing;
        let full = Part::JT8D.spec().thrust;
        let ratio = 76. / 148.3;
        close(routing.pulse(0, 1.).thrust, full * ratio);
        close(routing.part_supply(2, 0).intake, ratio);
        close(routing.part_supply(2, 0).limiter, 1.);
        close(routing.pulse(0, 0.4).thrust, 0.4 * full);
        routing.apply_damage(0, &[0, 0, 0, 50, 100]);
        close(routing.pulse(0, 1.).thrust, full * 0.25 * ratio);
        let mut branch = routing.release(0, &Slots::all(5), Valves::direct(1.));
        branch.plan(&[0, 0, 0, 50, 100]);
        close(branch.thrust, full * 0.25 * ratio);
        let mut cut = branch.subset(&Slots::all(3));
        cut.plan(&[0; 3]);
        assert_eq!((cut.flow, cut.thrust), (0., 0.));
        branch.inlet_air = None;
        branch.plan(&[0, 0, 0, 50, 100]);
        assert_eq!((branch.flow, branch.thrust), (0., 0.));
        routing.inlet_air = None;
        assert_eq!(routing.pulse(0, 1.).flow, 0.);
        assert_eq!(routing.part_supply(2, 0).intake, 0.);
    }

    #[test]
    fn wren_tractors_draw_aft_fuel_until_cutoff_and_fail_closed_without_air() {
        for (engine, kw, flow, static_n, moving_n) in [
            (Part::WrenProp, 140., 0.011, 3899.74, 2238.28),
            (Part::WrenProp180, 180., 0.014, 4771.44, 2827.85),
        ] {
            let c = stack(&[engine, Part::WrenCabin, Part::Fuselage]);
            let mut r = c.check().at_pressure(1.).routing;
            assert!(r.can_ignite(0));
            let full = r.pulse(0, 1.);
            assert!((full.thrust - static_n).abs() < 0.01);
            close(full.axis.y, 1.);
            close(full.flow, flow);
            close(full.rates[2][0], flow);
            assert_eq!(full.rates[2][1..], [0.; 2]);
            let half = r.pulse(0, 0.5);
            close(half.thrust, full.thrust * 0.25_f64.cbrt());
            close(half.flow, full.flow * 0.5);
            r.inlet_air = Some(InletAir {
                velocity: Vec3::Y * 40.,
                mach: 40. / 340.,
                density: 1.225,
            });
            let at_speed = r.pulse(0, 1.);
            assert!((at_speed.thrust - moving_n).abs() < 0.01);
            let p = r
                .propeller_output(0, 0, 0, Valves::direct(1.), None)
                .unwrap();
            close(p.shaft_kw, kw);
            close(p.thrust, at_speed.thrust);
            close(p.fuel_kg_s, at_speed.flow);
            close(p.efficiency, 40. * p.thrust / (kw * 1000.));
            assert!((0. ..1.).contains(&p.efficiency));

            r.inlet_air = Some(InletAir::still(0.4));
            r.pressure_atm = 0.4;
            close(r.pulse(0, 1.).thrust, full.thrust * 0.4);
            for (pressure, air) in [(0., Some(InletAir::still(0.))), (1., None)] {
                r.pressure_atm = pressure;
                r.inlet_air = air;
                let idle = r.pulse(0, 1.);
                assert_eq!((idle.thrust, idle.flow), (0., 0.));
            }
            r.inlet_air = Some(InletAir::still(1.));
            r.set_thrust_limit(0, 50);
            r.apply_damage(0, &[50, 0, 0]);
            let derated = r.pulse(0, 1.);
            close(derated.thrust, full.thrust * 0.0625_f64.cbrt());
            close(derated.flow, 0.25 * full.flow);
            close(derated.duration, r.pad_amounts(2)[0] / derated.flow);
            r.consume(&derated, derated.duration);
            assert_eq!(r.pad_amounts(2), [0.; 3]);
            assert!(!r.can_ignite(0));
            let starved = r.pulse(0, 1.);
            assert_eq!((starved.flow, starved.thrust), (0., 0.));
            assert_eq!(
                r.propeller_output(0, 0, 0, Valves::direct(1.), None),
                Some(PropellerOutput::default())
            );
        }
    }

    #[test]
    fn wren_flight_starts_on_half_throttle_and_coasts_after_cutoff() {
        for motor in [Part::WrenProp, Part::WrenProp180] {
            let c = stack(&[motor, Part::WrenCabin, Part::Fuselage]);
            let mut f = Flight::try_new(&c).unwrap();
            let start = f.propellants(2).unwrap();
            assert_eq!(f.propeller_output(0), Some(PropellerOutput::default()));
            f.set_throttle(0.5);
            f.launch();
            let (rise, fall) = motor.spec().air_response().unwrap();
            assert_eq!(f.propeller_output(0), Some(PropellerOutput::default()));
            assert_eq!(f.engine_response(0), Some(0.));
            assert_eq!(f.engine_output(0), 0.);
            f.step(0.2);
            let out = f.propeller_output(0).unwrap();
            let progress = 1. - (-0.2 / rise).exp();
            // The pad fixes reference pressure, but these naturally
            // aspirated motors take in air at the craft's actual height.
            let charge = (f.air_data().unwrap().density / 1.225).min(1.);
            close(f.engine_response(0).unwrap(), 0.5 * progress);
            close(
                out.shaft_kw,
                0.5 * progress * motor.spec().shaft_power_kw() * charge,
            );
            close(out.thrust, f.engine_output(0));
            let after = f.propellants(2).unwrap();
            close(
                start[0] - after[0],
                0.5 * rated_flow(motor) * (0.2 - rise * progress) * charge,
            );
            assert_eq!(after[1..], start[1..]);
            let spinning = f.propeller_hz(0).unwrap();
            close(spinning, 40. * 0.5_f64.cbrt() * progress);
            f.set_throttle(0.);
            assert_eq!(f.engine_output(0), 0.);
            assert_eq!(f.propeller_hz(0), Some(spinning));
            f.step(0.7);
            close(f.propeller_hz(0).unwrap(), spinning * (-0.7 / fall).exp());
            assert_eq!(f.propellants(2).unwrap(), after);
            assert_eq!(f.engine_output(0), 0.);
        }
    }

    #[test]
    fn wren_cannot_start_on_oxidizer_alone() {
        let mut c = stack(&[Part::WrenProp, Part::WrenCabin, Tank]);
        let mut tank = c.config(2).unwrap();
        tank.fuel = 0;
        c.set_config(2, tank).unwrap();
        let mut f = Flight::try_new(&c).unwrap();
        let inventory = f.propellants(2).unwrap();
        assert!(inventory[0] == 0. && inventory[1] > 0.);
        f.launch();
        f.step(0.2);
        assert_eq!(f.propellants(2), Some(inventory));
        assert!(!f.part_supply(0).unwrap().supplied);
        assert_eq!(f.propeller_output(0), Some(PropellerOutput::default()));
        assert_eq!(f.propeller_hz(0), Some(0.));
    }

    #[test]
    fn wren_and_caravan_keep_separate_governors_through_a_save_and_a_cut() {
        let mut feed = stack(&[
            Part::WrenProp,
            Part::WrenCabin,
            Part::Fuselage,
            Part::CaravanTurboprop,
        ])
        .check()
        .at_pressure(1.)
        .routing;
        let burn = feed.live(0, Valves::direct(0.5), 1., 0., 1.);
        feed.rotate(&burn, 0., 1.);
        feed.consume(&burn, 1.);
        let mut restored: Routing =
            bincode::deserialize(&bincode::serialize(&feed).unwrap()).unwrap();
        let mut nose = restored.release(0, &Slots::all(1), Valves::direct(0.5));
        nose.plan(&[0]);
        assert_eq!((nose.thrust, nose.flow), (0., 0.));
        let mut fragment = restored.release(0, &Slots::all(4), Valves::direct(0.5));
        let pulse = fragment.plan_during(&[0; 4], 1., 1.);
        fragment.consume(1., 2., &pulse.drives);
        restored.set_engine_active(0, 0, false);
        let rear_only = restored.live(0, Valves::direct(0.5), 1., 1., 1.);
        assert_eq!(rear_only.outputs[0], 0.);
        assert!(rear_only.outputs[3] > 0.);
        restored.rotate(&rear_only, 1., 1.);
        for (id, rated) in [(0, 40.), (3, 1900. / 60.)] {
            let (rise, fall) = feed.sites[id].spec.air_response().unwrap();
            let hz = rated * 0.5_f64.cbrt();
            let onset = hz * (1. - (-1. / rise).exp());
            close(feed.rotor_hz(id, 1.).unwrap(), onset);
            let driven = hz * (1. - (-2. / rise).exp());
            close(fragment.rotor_hz(id, 2.).unwrap(), driven);
            let coast = onset * (-1. / fall).exp();
            close(
                restored.rotor_hz(id, 2.).unwrap(),
                if id == 0 { coast } else { driven },
            );
        }
        assert_eq!(nose.rotor_angle(0, 2.), restored.rotor_angle(0, 2.));
        assert_ne!(restored.rotor_angle(0, 1.), restored.rotor_angle(0, 2.));
        close(restored.rotor_hz(0, 30.).unwrap(), 0.);
    }

    #[test]
    fn wren_covered_tractor_cannot_ignite_on_an_aft_cut_or_overrun_the_tail() {
        // Emulate a covered motor at the routing boundary, including the
        // otherwise invalid case of a tractor on the last physical slot.
        let c = stack(&[Part::WrenProp]);
        let mut geometry = c.layout();
        geometry[0].exposed = false;
        for cuts in [&[0][..], &[0, 1][..]] {
            let feed = Routing::new(&c, &geometry, cuts, &[0], &[]);
            assert_eq!(feed.sites[0].device, Device::Open);
        }
    }

    #[test]
    fn turboprop_rotation_survives_substeps_and_separation() {
        let mut r = stack(&[Capsule, Part::Fuselage, Part::CaravanTurboprop])
            .check()
            .at_pressure(1.)
            .routing;
        let mut split = r.clone();
        let valves = Valves::direct(0.25);
        let p = r.live(0, valves, 1., 0., 0.9);
        r.rotate(&p, 0., 0.9);
        r.consume(&p, 0.9);
        for i in 0..90 {
            let now = f64::from(i) * 0.01;
            let p = split.live(0, valves, 1., now, 0.01);
            split.rotate(&p, now, 0.01);
            split.consume(&p, 0.01);
        }
        close(
            r.rotor_angle(2, 0.9).unwrap(),
            split.rotor_angle(2, 0.9).unwrap(),
        );
        close(r.rotor_hz(2, 0.9).unwrap(), split.rotor_hz(2, 0.9).unwrap());
        close(r.tanks[1][0], split.tanks[1][0]);
        let mut released = r.release(0, &Slots::all(3), valves);
        let detached = released.plan_during(&[0; 3], 0.9, 0.3);
        assert!(released.rotor_angle(1, 0.9).is_none());
        released.consume(0.9, 1.2, &detached.drives);
        let p = r.live(0, valves, 1., 0.9, 0.3);
        r.rotate(&p, 0.9, 0.3);
        close(
            released.rotor_angle(2, 1.2).unwrap(),
            r.rotor_angle(2, 1.2).unwrap(),
        );
        let coast = r.rotor_angle(2, 1.4);
        assert_ne!(coast, r.rotor_angle(2, 1.2));
    }

    #[test]
    fn turboprop_tracks_disk_power_through_airspeed_throttle_and_detachment() {
        let engine = Part::CaravanTurboprop;
        let mut c = stack(&[Capsule, Part::Fuselage, engine]);
        let mut r = c.check().at_pressure(1.).routing;
        let static_burn = r.pulse(0, 1.);
        let flow = engine.spec().thrust / (G0 * engine.spec().isp);
        close(static_burn.flow, flow);
        assert!((static_burn.thrust - 13304.75).abs() < 0.01);
        let half = r.pulse(0, 0.5);
        close(half.flow, flow * 0.5);
        close(half.thrust, static_burn.thrust * 0.25_f64.cbrt());
        let input = |speed: f64| {
            Some(InletAir {
                mach: speed / 340.,
                velocity: Vec3::Y * speed,
                density: 1.225,
            })
        };
        let mut last = static_burn.thrust;
        for speed in 1..=220 {
            r.inlet_air = input(speed as f64);
            let load = r.pulse(0, 1.);
            assert!(load.thrust <= last);
            last = load.thrust;
            let p = r
                .propeller_output(2, 2, 0, Valves::direct(1.), None)
                .unwrap();
            assert!(p.shaft_kw <= 647. && (0. ..1.).contains(&p.efficiency));
            close(p.thrust, load.thrust);
            close(p.fuel_kg_s, load.flow);
            close(r.rating(2).thrust, p.thrust);
            assert!(p.thrust * speed as f64 <= p.shaft_kw * 1000.);
        }
        assert_eq!(last, 0.);
        r.inlet_air = input(85.);
        let cruise = r.pulse(0, 1.);
        close(cruise.flow, flow);
        assert!((cruise.thrust - 6100.).abs() < 10.);
        close(cruise.thrust / (cruise.flow * G0), r.rating(2).isp);
        let tanks = r.tanks[1];
        r.consume(&cruise, 15.);
        close(tanks[0] - r.tanks[1][0], 15. * flow);
        assert_eq!(r.tanks[1][1..], tanks[1..]);
        let mut released = r.release(0, &Slots::all(3), Valves::direct(0.5));
        released.plan(&[0; 3]);
        close(released.thrust, r.pulse(0, 0.5).thrust);
        close(released.flow, half.flow);
        released.inlet_air = input(0.);
        released.plan(&[0; 3]);
        close(released.thrust, half.thrust);
        released.inlet_air = None;
        released.plan(&[0; 3]);
        assert_eq!((released.thrust, released.flow), (0., 0.));
        r.inlet_air.as_mut().unwrap().velocity = Vec3::X * 85.;
        close(r.pulse(0, 1.).thrust, static_burn.thrust);
        r.inlet_air = Some(InletAir::still(0.4));
        r.pressure_atm = 0.4;
        close(r.pulse(0, 1.).thrust, static_burn.thrust * 0.4);
        let mut cfg = c.config(2).unwrap();
        cfg.limit = 50;
        c.set_config(2, cfg).unwrap();
        let limited = c.check().at_pressure(1.).routing;
        close(limited.pulse(0, 1.).thrust, half.thrust);
    }

    #[test]
    fn turbine_static_and_cruise_flow_use_mach_and_air_pressure() {
        for (motor, inlet, flow, mach, thrust_ratio, fuel_ratio) in [
            (Part::Ghost, Some(Part::RootInlet), 0.625, 0.75, 0.90, 1.07),
            (Part::JT8D, Some(Part::SDuct), 1.15, 0.80, 0.72, 1.04),
            (Part::HF120, None, 0.09, 0.7, 0.53, 0.99),
            (Part::PW1524G, None, 0.7879, 0.78, 0.48, 0.994),
        ] {
            let mut c = stack(&[Capsule, Part::Fuselage, motor]);
            if let Some(duct) = inlet {
                c.attach(duct, 1, 0, 0, 1).unwrap();
            }
            let vacuum = c.check().routing.pulse(0, 1.);
            close(vacuum.usable, Part::Fuselage.spec().fuel);
            close(vacuum.flow, 0.);
            let mut r = c.check().at_pressure(1.).routing;
            let full = motor.spec().thrust;
            let sea = r.pulse(0, 1.);
            close(sea.thrust, full);
            close(sea.flow, flow);
            r.pressure_atm = 0.4;
            r.inlet_air = Some(InletAir {
                mach,
                ..InletAir::still(0.4)
            });
            let burn = r.pulse(0, 1.);
            close(burn.thrust, full * 0.4 * thrust_ratio);
            close(burn.flow, flow * 0.4 * fuel_ratio);
            let rating = r.rating(2);
            close(burn.thrust, rating.thrust);
            close(burn.flow, rating.thrust / (rating.isp * G0));
            let contents = r.tanks[1];
            r.consume(&burn, 20.);
            close(contents[0] - r.tanks[1][0], burn.flow * 20.);
            assert_eq!(r.tanks[1][1..], contents[1..]);
            r.inlet_air.as_mut().unwrap().mach = 2.;
            close(r.pulse(0, 1.).flow, 0.);
        }
    }

    #[test]
    fn atmospheric_motor_spends_only_shared_liquid_fuel_and_stops_in_vacuum() {
        use crate::craft::stock::{Fuselage, Turbofan};
        for tank in [Tank, Fuselage] {
            let mut craft = stack(&[Capsule, tank, Turbofan]);
            if tank == Tank {
                craft
                    .set_config(
                        1,
                        Config {
                            oxidizer: 0,
                            ..Config::default()
                        },
                    )
                    .unwrap();
            }
            let r = craft.check().at_pressure(1.);
            let mut routing = r.routing;
            let before = routing.tanks[1];
            let burn = routing.pulse(0, 1.);
            close(burn.thrust, Turbofan.spec().thrust);
            routing.consume(&burn, 0.25);
            close(before[0] - routing.tanks[1][0], burn.flow * 0.25);
            assert_eq!(before[1..], routing.tanks[1][1..]);
            routing.pressure_atm = 0.;
            let cold = routing.pulse(0, 1.);
            assert_eq!((cold.thrust, cold.flow), (0., 0.));
        }
        let rockets = stack(&[Capsule, Fuselage, Engine]).check().at_pressure(1.);
        assert_eq!(rockets.routing.pulse(0, 1.).thrust, 0.);
    }

    #[test]
    fn turbofan_and_rocket_share_a_liquid_pool_but_only_rocket_draws_oxidizer() {
        // Seat the booster on the adapter's wide collar so it clears the turbofan.
        let mut craft = Craft::decode("KSP7 0 AaBaIaja 2,90,50,1,0,0,Ga").unwrap();
        craft
            .set_config(
                1,
                Config {
                    oxidizer: 0,
                    ..Config::default()
                },
            )
            .unwrap();
        // Two active recipes, with all LF in the T-22 and all oxidizer in the booster.
        let booster = 4;
        craft
            .set_config(
                booster,
                Config {
                    fuel: 0,
                    solid: false,
                    ..Config::default()
                },
            )
            .unwrap();
        let report = craft.check().at_pressure(1.);
        let mut routing = report.routing;
        let p = routing.pulse(0, 1.);
        let jr = Part::Turbofan.spec().thrust / (Part::Turbofan.spec().isp * G0);
        let rr = Booster.spec().thrust / (Booster.spec().isp * G0);
        close(p.flow, jr + rr);
        close(p.rates[1][0], jr + rr * MIX[0]);
        close(p.rates[booster][1], rr * MIX[1]);
        close(p.usable, routing.tanks[1][0] / MIX[0]);
        routing.consume(&p, p.duration);
        assert_eq!(routing.tanks[1], [0.; 3]);
        assert!(routing.tanks[booster][1] > 0.);
        let dry = routing.pulse(0, 1.);
        assert_eq!((dry.thrust, dry.flow), (0., 0.));
    }

    #[test]
    fn displayed_parts_keep_independent_stores_across_the_first_cut() {
        let craft = Craft::default().assign_stage(4, 2).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        let parts = &f.display_group().instances;
        let boosters: Vec<_> = parts
            .iter()
            .enumerate()
            .filter(|(_, v)| v.part.booster())
            .collect();
        assert_eq!(boosters.len(), 2);
        assert_eq!(boosters[0].1.index, boosters[1].1.index);
        let ids = boosters
            .iter()
            .map(|(i, _)| f.part_id(*i).unwrap())
            .collect::<Vec<_>>();
        assert_ne!(ids[0], ids[1]);
        for (i, _) in boosters {
            let tank = f.part_supply(i).unwrap();
            assert!(tank.solid && tank.supplied);
            assert_eq!(tank.amounts, [0., 0., Booster.spec().fuel]);
        }
        assert!(f.part_supply(parts.len()).is_none());
        let mass = |f: &Flight| {
            (0..f.display_group().instances.len())
                .map(|i| f.part_supply(i).unwrap().mass)
                .sum::<f64>()
        };
        close(mass(&f), f.mass());
        f.launch();
        for i in 0..f.display_group().instances.len() {
            assert!(!ids.contains(&f.part_id(i).unwrap()));
            assert_eq!(f.propellants(i), Some(f.part_supply(i).unwrap().amounts));
        }
        close(mass(&f), f.mass());
    }

    #[test]
    fn surveyed_stages_load_both_components_and_use_them_to_cutoff() {
        let moon = Craft::lunar().check();
        for (tank, ratio) in [
            (Part::SIC, 2.27),
            (Part::SII, 5.5),
            (Part::SIVB, 5.5),
            (Part::LunarDescentPlatformTank, 1.6),
        ] {
            let index = moon
                .instances()
                .iter()
                .find(|v| v.part == tank)
                .unwrap()
                .index;
            let [fuel, ox, _] = moon.loaded_amounts(index).unwrap();
            close(ox / fuel, ratio);
            close(ox + fuel, tank.spec().fuel);
        }
        for (motor, ratio) in [
            (Part::RutherfordVac, 2.5),
            (Part::Merlin, 2.35),
            (Part::F1, 2.27),
            (Part::J2Engine, 5.5),
            (Part::RS25, 6.),
            (Part::RL10, 5.),
            (Part::LMAPS, 1.6),
        ] {
            let mut c = stack(&[Capsule, Part::SIVB, motor]);
            set(&mut c, 1, |p| p.oxidizer = 36);
            let mut feed = c.check().routing;
            let [fuel, ox, _] = feed.tanks[1];
            close(ox / fuel, ratio * 0.36);
            let first = feed.pulse(0, 0.65);
            let [lf_rate, ox_rate, _] = first.rates[1];
            close(ox_rate / lf_rate, ratio);
            close(lf_rate + ox_rate, rated_flow(motor) * 0.65);
            close(first.duration * first.flow, Part::SIVB.spec().fuel * 0.36);
            feed.consume(&first, first.duration);
            close(feed.tanks[1][0], 0.64 * fuel);
            assert_eq!(feed.tanks[1][1], 0.);
            assert_eq!(feed.pulse(0, 1.).flow, 0.);
        }
    }

    #[test]
    fn surveyed_rcs_yields_tank_sizing_to_a_main_and_keeps_its_own_draw() {
        let tank = Part::SIVB;
        let mut c = stack(&[Capsule, tank, Part::Merlin]);
        c.attach(Part::R4D, 1, 45, 0, 1).unwrap();
        let [f, o, _] = Config::for_part(tank).amounts(tank);
        close(o / f, 5.5);
        let jet = Valves {
            main: 0.,
            reaction: &[0., 0., 0., 0.7],
            reaction_air: 1.,
        };
        for (limit, expected) in [(100, 2.35), (0, 1.6)] {
            set(&mut c, 2, |p| p.limit = limit);
            let feed = c.check().routing;
            let [fuel, ox, _] = feed.tanks[1];
            close(ox / fuel, expected);
            let burn = feed.commanded(0, jet);
            close(burn.flow, 0.7 * rated_flow(Part::R4D));
            close(burn.rates[1][1] / burn.rates[1][0], 1.6);
            close(burn.usable, fuel * 2.6);
        }
    }

    #[test]
    fn surveyed_core_and_redesigned_engine_share_the_same_two_resources() {
        let mut c =
            Craft::decode("KSP15 0 Fa 0,90,0,1,0,0,Ba~01AEa 0,270,0,1,0,0,Ba~01AEa").unwrap();
        let d = EngineDesign {
            propellant: Propellant::Methane,
            ..EngineDesign::for_part(Part::Merlin).unwrap()
        };
        set(&mut c, 4, |p| {
            p.engine = Some(d);
            p.limit = 50;
        });
        let feed = c.check().routing;
        let stock = rated_flow(Part::Merlin);
        let custom = d.curve(Part::Merlin).flow * 0.5;
        let fuel = stock / 3.35 + custom / 4.4;
        let ox = stock + custom - fuel;
        for slot in [0, 1, 3] {
            close(feed.tanks[slot][1] / feed.tanks[slot][0], ox / fuel);
        }
        let draw = feed.pulse(0, 1.);
        close(draw.rates.iter().map(|r| r[0]).sum(), fuel);
        close(draw.rates.iter().map(|r| r[1]).sum(), ox);
    }

    #[test]
    fn custom_engine_load_draw_mass_and_partial_cutoff() {
        for (propellant, ratio) in [
            (Propellant::Kerosene, 2.27),
            (Propellant::Methane, 3.4),
            (Propellant::Hydrogen, 5.5),
        ] {
            let mut c = stack(&[Capsule, Tank, Engine]);
            let d = EngineDesign {
                propellant,
                ..EngineDesign::for_part(Engine).unwrap()
            };
            set(&mut c, 2, |p| p.engine = Some(d));
            let report = c.check();
            let tank = Tank.spec().fuel;
            let full = report.loaded_amounts(1).unwrap();
            close(full[0], tank / (1. + ratio));
            close(full[1], tank - full[0]);
            let dry = Capsule.spec().dry + Tank.spec().dry + d.dry_mass(Engine);
            close(report.mass, dry + tank);
            close(report.groups[0].stage.dry, dry);
            let mut f = vacuum(&c);
            close(f.part_supply(2).unwrap().mass, d.dry_mass(Engine));
            close(f.mass(), report.mass);
            f.step(0.1);
            let left = f.propellants(1).unwrap();
            close((full[1] - left[1]) / (full[0] - left[0]), ratio);
            close(f.mass(), report.mass - 0.1 * d.curve(Engine).flow);

            for oxygen_first in [true, false] {
                set(&mut c, 1, |p| {
                    p.fuel = if oxygen_first { 100 } else { 25 };
                    p.oxidizer = if oxygen_first { 25 } else { 100 };
                });
                let report = c.check();
                let excess = usize::from(!oxygen_first);
                let unused = 0.75 * full[excess];
                close(report.mass, dry + unused + 0.25 * tank);
                close(report.groups[0].stage.fuel, 0.25 * tank);
                let graph = graph::Graph::from_craft(&c).unwrap().snapshot();
                close(graph.members().iter().map(|m| m.mass).sum(), report.mass);
                let mut routing = report.routing;
                let burn = routing.pulse(0, 1.);
                close(burn.flow * burn.duration, 0.25 * tank);
                routing.consume(&burn, burn.duration);
                close(routing.tanks[1][excess], unused);
                assert_eq!(routing.tanks[1][1 - excess], 0.);
                assert_eq!(routing.pulse(0, 1.).thrust, 0.);
            }
        }
    }

    #[test]
    fn custom_engine_and_monopropellant_jet_share_only_fuel() {
        let mut c = stack(&[Capsule, Tank, Engine]);
        let d = EngineDesign {
            propellant: Propellant::Methane,
            ..EngineDesign::for_part(Engine).unwrap()
        };
        set(&mut c, 2, |s| s.engine = Some(d));
        c.attach(Part::GR1, 1, 0, 0, 1).unwrap();
        let routing = c.check().routing;
        let [fuel, oxygen, _] = routing.tanks[1];
        close(oxygen / fuel, 3.4);
        let rocket = routing.pulse(0, 1.);
        let both = routing.commanded(
            0,
            Valves {
                main: 1.,
                reaction: &[0., 0., 0., 1.],
                reaction_air: 1.,
            },
        );
        close(both.rates[1][0] - rocket.rates[1][0], rated_flow(Part::GR1));
        close(both.rates[1][1], rocket.rates[1][1]);
        assert!(both.duration < rocket.duration);
    }

    #[test]
    fn custom_engine_isolated_feeds_retain_their_split_for_reaction_and_rupture() {
        let mut craft = Craft::default();
        let design = EngineDesign {
            propellant: Propellant::Hydrogen,
            ..EngineDesign::for_part(Engine).unwrap()
        };
        set(&mut craft, 3, |p| {
            p.engine = Some(design);
            p.role = EngineRole::Reaction;
        });
        let report = craft.check();
        let [fuel, oxygen, _] = report.loaded_amounts(1).unwrap();
        close(oxygen / fuel, 5.5);
        let stock = report.loaded_amounts(6).unwrap();
        close(stock[0], Core.spec().fuel * MIX[0]);
        let mut feed = report.routing;
        let burn = feed.commanded(
            0,
            Valves {
                main: 0.,
                reaction: &[0., 0., 0., 0.5],
                reaction_air: 1.,
            },
        );
        assert!(burn.flow > 0.);
        close(burn.rates[1][1] / burn.rates[1][0], 5.5);
        feed.consume(&burn, 1.);
        feed.crush(Slots::one(1));
        let Some((1, Rupture::Sudden(amounts, mix))) = feed.ruptures(0).next() else {
            panic!("tank lost its rupture inventory");
        };
        close(combustible(amounts, mix), Tank.spec().fuel - burn.flow);
    }

    #[test]
    fn custom_engine_copies_share_a_curve_but_burn_and_fail_independently() {
        let mut craft = Craft::decode("KSP7 0 Fa 0,0,0,4,1,0,BaDa").unwrap();
        let design = EngineDesign {
            propellant: Propellant::Methane,
            ..EngineDesign::for_part(Engine).unwrap()
        };
        set(&mut craft, 3, |p| {
            p.engine = Some(design);
            p.limit = 70;
        });
        let curve = design.curve(Engine);
        let mut feed = craft.check().at_pressure(0.5).routing;
        for motor in [3, 6, 9, 12] {
            assert!(Arc::ptr_eq(
                feed.sites[3].curve.as_ref().unwrap(),
                feed.sites[motor].curve.as_ref().unwrap()
            ));
            assert_eq!(feed.sites[motor].network, motor - 2);
            let [fuel, oxygen, _] = feed.tanks[motor - 1];
            close(oxygen / fuel, 3.4);
        }
        let spare = feed.tanks[2];
        feed.sites[3].damage(100);
        let burn = feed.pulse(1, 1.);
        assert_eq!(burn.outputs[3], 0.);
        for motor in [6, 9, 12] {
            close(burn.outputs[motor], 0.7 * curve.at_pressure(0.5).thrust);
            close(burn.rates[motor - 1].iter().sum(), 0.7 * curve.flow);
        }
        feed.consume(&burn, 1.);
        assert_eq!(feed.tanks[2], spare);
        assert_eq!(feed.pulse(0, 1.).flow, 0.);
    }

    #[test]
    fn custom_engine_mixed_network_follows_individual_valves_after_loading() {
        // Two unequal motors on one circuit. Both side stacks use the
        // central tank, and one can be closed by the reaction allocator.
        let mut c = Craft::decode("KSP7 0 Fa 0,90,0,1,0,0,BaDa 0,270,0,1,0,0,BaDa").unwrap();
        let mut nominal = [0.; 2];
        let mut flows = [[0.; 2]; 2];
        for (index, propellant, limit) in [
            (2, Propellant::Kerosene, 100),
            (4, Propellant::Hydrogen, 65),
        ] {
            let d = EngineDesign {
                propellant,
                ..EngineDesign::for_part(Engine).unwrap()
            };
            set(&mut c, index, |s| {
                s.engine = Some(d);
                s.role = EngineRole::Shared;
                s.limit = limit;
            });
            let rate = d.curve(Engine).flow * f64::from(limit) / 100.;
            let component = propellant.mixture().map(|v| v * rate);
            flows[index / 2 - 1] = component;
            for k in 0..2 {
                nominal[k] += component[k];
            }
        }
        let report = c.check();
        let mut routing = report.routing;
        for id in [0, 1, 3] {
            let [fuel, oxygen, _] = routing.tanks[id];
            close(oxygen / fuel, nominal[1] / nominal[0]);
        }
        let draw = routing.commanded(
            0,
            Valves {
                main: 1.,
                reaction: &[0., 0., 0.25, 0., 1.],
                reaction_air: 1.,
            },
        );
        for k in 0..2 {
            close(
                draw.rates.iter().map(|rates| rates[k]).sum(),
                0.25 * flows[0][k] + flows[1][k],
            );
        }
        let full = routing.pulse(0, 1.);
        close(full.usable, Core.spec().fuel + 2. * Tank.spec().fuel);
        routing.consume(&full, full.duration);
        assert_eq!(routing.pulse(0, 1.).flow, 0.);
    }

    #[test]
    fn custom_engine_dedicated_tanks_and_released_mixture() {
        let mut c = stack(&[Capsule, Tank, Tank, Engine]);
        let d = EngineDesign {
            propellant: Propellant::Hydrogen,
            ..EngineDesign::for_part(Engine).unwrap()
        };
        set(&mut c, 3, |s| s.engine = Some(d));
        for (slot, contents) in [(1, Contents::Fuel), (2, Contents::Oxidizer)] {
            set(&mut c, slot, |s| {
                s.tank = Some(TankShape {
                    contents,
                    ..TankShape::for_part(Tank).unwrap()
                })
            });
        }
        let r = c.check().routing;
        let kg = Tank.spec().fuel;
        close(r.tanks[1][0], kg);
        close(r.tanks[2][1], kg);
        assert_eq!(r.tanks[1][1], 0.);
        assert_eq!(r.tanks[2][0], 0.);
        let mut detached = r.release(0, &Slots::from(0b1110), Valves::direct(0.6));
        detached.plan(&[0; 3]);
        close(detached.duration * detached.flow, kg * (1. + 1. / 5.5));
        assert!(detached.consume(0., detached.duration, &[]));
        close(detached.amounts(0).unwrap()[0], kg * (1. - 1. / 5.5));
        assert_eq!(detached.amounts(1).unwrap()[1], 0.);
        detached.plan(&[0; 3]);
        assert_eq!(detached.thrust, 0.);
    }

    #[test]
    fn custom_engine_reports_valves_cutoff_and_released_feed_agree() {
        let mut c = stack(&[Capsule, Tank, Engine]);
        let design = EngineDesign {
            propellant: Propellant::Methane,
            ..EngineDesign::for_part(Engine).unwrap()
        };
        let curve = design.curve(Engine);
        set(&mut c, 2, |s| {
            s.engine = Some(design);
            s.role = EngineRole::Shared;
            s.limit = 70;
        });
        let report = c.check();
        let mut flight = vacuum(&c);
        close(flight.part_supply(2).unwrap().limiter, 0.7);
        flight.set_throttle(0.5);
        let mass = flight.mass();
        flight.step(0.1);
        close(mass - flight.mass(), 0.035 * curve.flow);
        close(flight.engine_output(2), 0.35 * curve.at_pressure(0.).thrust);
        for atm in [0., 0.5, 1., 5.] {
            let r = report.at_pressure(atm);
            let rating = curve.at_pressure(atm);
            let force = rating.thrust * 0.7;
            close(r.groups[0].stage.thrust, force);
            close(r.groups[0].stage.isp, rating.isp);
            close(
                r.dv,
                rating.isp * G0 * (r.mass / (r.mass - Tank.spec().fuel)).ln(),
            );
            let mut jets = 0;
            r.routing
                .reaction_sites(0, 0.5, |slot, main, thrust, cost, valve| {
                    assert_eq!(slot, 2);
                    close(main, 0.5 * force);
                    close(valve.fraction(main), 0.5);
                    close(thrust, force);
                    close(cost * thrust, 0.7 * curve.flow);
                    jets += 1;
                });
            assert_eq!(jets, 1);
            let mut feed = r
                .routing
                .release(0, &Slots::from(0b110), Valves::direct(0.5));
            feed.plan(&[0, 0]);
            close(feed.thrust, 0.5 * force);
            close(feed.flow, 0.35 * curve.flow);
            close(feed.duration, Tank.spec().fuel / feed.flow);
            assert!(feed.consume(0., feed.duration, &[]));
            feed.plan(&[0, 0]);
            assert_eq!(feed.thrust, 0.);
        }
        let blocked = report.at_pressure(300.);
        assert_eq!(blocked.routing.pulse(0, 1.).flow, 0.);
    }

    #[test]
    fn short_engine_pulses_use_the_same_log_mass_ratio_on_replay() {
        // A four-pilot burn whose cumulative delta-v used to disagree
        // between Arm and Intel. Reference rounded from the exact ratio.
        let term = log_mass_ratio(38508.28387661209, 6.818972815579686);
        assert_eq!(term.to_bits(), 0x3f27_3647_c80c_1d86);
        for fraction in [0., 1e-17, 1e-12, 0.1, 0.95]
            .into_iter()
            .chain((1..=4097).map(|i| i as f64 / 1_048_576.))
        {
            let mass = 52_031.;
            let used = mass * fraction;
            let reference = (used / (mass - used)).ln_1p();
            let actual = log_mass_ratio(mass, used);
            assert!((actual - reference).abs() <= 4. * f64::EPSILON * reference);
        }
    }

    #[test]
    fn static_pressure_changes_thrust_and_delta_v_but_not_propellant_flow() {
        // The vacuum engine can lift a lightly fuelled test stack at sea level.
        let mut c = stack(&[Tank, Engine]);
        set(&mut c, 0, |s| {
            s.fuel = 20;
            s.oxidizer = 20;
        });
        let fuel = 0.2 * Tank.spec().fuel;
        let engine = Engine.spec();
        let report = c.check();
        let mass_ratio = report.mass / (report.mass - fuel);
        for (atm, isp) in [(0., 345.), (0.5, 215.), (1., 85.)] {
            let r = report.at_pressure(atm);
            let thrust = engine.thrust * isp / engine.isp;
            close(r.dv, isp * G0 * mass_ratio.ln());
            close(r.groups[0].dv, r.dv);
            close(r.groups[0].stage.thrust, thrust);
            close(r.twr(), thrust / (report.mass * EARTH_G));
        }
        let mut pad = launch(&c);
        let mut space = vacuum(&c);
        close(pad.stages()[0].thrust, engine.thrust * 85. / engine.isp);
        close(space.stages()[0].thrust, engine.thrust);
        let dt = 0.25;
        let used = dt * rated_flow(Engine);
        let dv = 85. * G0 * (report.mass / (report.mass - used)).ln();
        close(pad.burn_time(dv).unwrap(), dt);
        pad.step(dt);
        space.step(dt);
        close(pad.mass(), report.mass - used);
        close(space.mass(), pad.mass());
        assert!(pad.pressure_atm() < 1. && pad.pressure_atm() > 0.);
        let isp = 345. - 260. * pad.pressure_atm();
        close(pad.stages()[0].thrust, engine.thrust * isp / engine.isp);
        close(
            pad.delta_v(),
            isp * G0 * (pad.mass() / (report.mass - fuel)).ln(),
        );
    }

    fn set(c: &mut Craft, i: usize, edit: impl FnOnce(&mut Config)) {
        let mut config = c.config(i).unwrap();
        edit(&mut config);
        c.set_config(i, config).unwrap();
    }
    #[test]
    fn released_mass_slice_preserves_slot_order_across_scratch_spill() {
        let routing = stack(&[Capsule, Tank, Engine]).check().routing;
        let mut piece = routing.release(0, &Slots::one(1), Valves::direct(1.));
        for n in [2, 32, 33] {
            piece.lines.resize(n, piece.lines[0].clone());
            for (i, line) in piece.lines.iter_mut().enumerate() {
                line.tank = [i as f64, 0.5, 0.25];
            }
            let kg = piece.mass_slice();
            assert_eq!(kg.len(), n);
            assert_eq!(matches!(kg, Scratch::Local(..)), n <= 32);
            for (i, &mass) in kg.iter().enumerate() {
                assert_eq!(mass, i as f64 + 0.75);
            }
            piece.drain(n - 1, 1.);
            assert_eq!(piece.mass_slice()[n - 1], 0.);
        }
    }

    #[test]
    fn rupture_closes_the_feed_and_follows_the_inventory_through_subsets() {
        let mut r = stack(&[Capsule, Tank, Tank, Tank, Engine]).check().routing;
        let fuel = r.amounts(0, 1).unwrap();
        r.apply_damage(0, &[0, 34, 35, 0, 0]);
        assert!(r.ruptures(0).next().is_none() && r.pulse(0, 1.).flow > 0.);
        r.isolate(&Slots::one(3));
        r.apply_damage(0, &[0, 100, 100, 100, 0]);
        r.isolate(&Slots::one(1));
        assert_eq!(r.pulse(0, 1.).flow, 0.);
        assert_eq!(
            r.ruptures(0).collect::<Vec<_>>(),
            [
                (1, Rupture::Sudden(fuel, MIX)),
                (2, Rupture::Gradual(fuel, MIX)),
                (3, Rupture::Gradual(fuel, MIX))
            ]
        );
        let released = r.release(0, &Slots::from(0b11110), Valves::direct(1.));
        let mut piece = released.subset(&Slots::from(0b1101));
        piece.plan(&[100, 100, 0]);
        assert_eq!(piece.thrust, 0.);
        let vent = piece.drain(1, 1.);
        assert_eq!(vent.removed, fuel);
        assert_eq!(piece.drain(1, 1.).removed, [0.; 3]);
        assert_eq!(
            piece.ruptures().collect::<Vec<_>>(),
            [(0, Rupture::Sudden(fuel, MIX))]
        );
    }
    #[test]
    fn t06_role_preserves_propellant_and_throttle_identity() {
        let mut c = stack(&[Capsule, Tank, Engine]);
        let main = c.check();
        let fuel = main.groups[0].stage.fuel;
        let mut config = c.config(1).unwrap();
        config.role = EngineRole::Reaction;
        assert!(c.set_config(1, config).is_err());
        for role in [EngineRole::Reaction, EngineRole::Shared, EngineRole::Main] {
            set(&mut c, 2, |p| p.role = role);
            let saved = Craft::decode(&c.encode()).unwrap();
            assert_eq!(saved, c);
            let report = saved.check();
            let thrust = if role.main() {
                Engine.spec().thrust
            } else {
                0.
            };
            close(report.mass, main.mass);
            close(report.groups[0].stage.engine_output(2, 0.6), thrust * 0.6);
            close(report.routing.amounts(0, 1).unwrap().iter().sum(), fuel);
            close(report.dv, if role.main() { main.dv } else { 0. });
        }
    }

    #[test]
    fn stage_loss_at_shared_tank_cutoff_includes_reaction_only_ignitions() {
        let mut c = Craft::direct_boosters()
            .insert_stage(2)
            .unwrap()
            .assign_stage(7, 2)
            .unwrap();
        set(&mut c, 6, |s| {
            s.fuel = 2;
            s.oxidizer = 2;
        });
        set(&mut c, 8, |s| {
            s.solid = false;
            s.fuel = 0;
            s.oxidizer = 0;
            s.role = EngineRole::Reaction;
        });
        let mut f = launch(&c);
        f.step(1.);
        assert_eq!(f.stages().len(), 3);
        let mut early = f.clone();
        assert!(early.stage());
        assert_eq!(early.stages().len(), 2);
        assert!(early.debris().is_empty());
        f.step(1.);
        assert_eq!(f.stages().len(), 2);
        assert!(f.stage());
        assert_eq!(f.debris().len(), 1);
    }

    #[test]
    fn maneuver_timing_matches_flight_through_solid_burnout() {
        let mut c = Craft::direct_boosters();
        set(&mut c, 8, |s| s.fuel = 1);
        let mut f = vacuum(&c);
        let initial = f.delta_v();
        let dt = 2.;
        let before = f.mass();
        // Different exhaust velocities require one interval for the three
        // motors together and a second for the surviving core.
        let core = rated_flow(Main);
        let combined = core + 2. * rated_flow(Booster);
        let burnout = 0.01 * Booster.spec().fuel / rated_flow(Booster);
        assert!(burnout < dt);
        let mid = before - combined * burnout;
        let after = mid - core * (dt - burnout);
        let exhaust = (Main.spec().thrust + 2. * Booster.spec().thrust) / combined;
        let dv = exhaust * (before / mid).ln() + Main.spec().isp * G0 * (mid / after).ln();
        close(f.burn_time(dv).unwrap(), dt);
        assert!(f.burn_time(initial).is_none());
        close(f.mass(), before);
        f.step(dt);
        close(f.mass(), after);
        close(initial - f.delta_v(), dv);
        close(f.stages()[1].thrust, Main.spec().thrust);
    }

    #[test]
    fn idle_schedule_keeps_sparse_tanks_and_compact_reaction_slots_after_a_cut() {
        let mut craft = Craft::decode("KSP7 0 FaHa 0,90,0,2,1,0,BaDa 0,0,0,2,0,0,BaDa").unwrap();
        set(&mut craft, 6, |p| p.role = EngineRole::Reaction);
        let mut feed = craft.check().routing;
        // Removing the two railed columns leaves pad IDs 0,1,8,9,10,11.
        let idle = feed.pulse(0, 0.);
        assert_eq!(&*idle.outputs, &[0.; 6]);
        assert_eq!(&*idle.rates, &[[0.; 3]; 12]);
        assert_eq!((idle.thrust, idle.flow, idle.usable), (0., 0., 0.));
        assert_eq!(idle.axis, Vec3::ZERO);
        assert_eq!(idle.duration, f64::INFINITY);
        let before = feed.tanks.clone();
        feed.consume(&idle, 10.);
        assert_eq!(feed.tanks, before);

        let steering = feed.commanded(
            0,
            Valves {
                main: 0.,
                reaction: &[0., 0., 0., 0.5],
                reaction_air: 1.,
            },
        );
        close(steering.outputs[3], 0.5 * Engine.spec().thrust);
        close(steering.thrust, steering.outputs[3]);
        close(steering.flow, 0.5 * rated_flow(Engine));
        feed.consume(&steering, 1.);
        assert_eq!(feed.tanks[2..8], before[2..8]);
        assert!(feed.tanks[8][0] < before[8][0]);
    }

    #[test]
    fn solid_boosters_ignore_throttle_crossfeed_and_other_motors() {
        let mut c = Craft::default();
        let normal = c.check().dv;
        set(&mut c, 8, |s| s.crossfeed = true);
        close(c.check().dv, normal);
        set(&mut c, 9, |s| {
            s.limit = 50;
            s.fuel = 2
        });
        let mut f = launch(&c);
        let core = f.propellants(6);
        f.set_throttle(0.);
        f.step(1.);
        let left = 0.02 * Booster.spec().fuel - 0.5 * rated_flow(Booster);
        assert!(left > 0.);
        for slot in [9, 11] {
            close(f.propellants(slot).unwrap()[2], left);
            close(
                f.stages()[2].engine_output(slot, 0.),
                0.5 * Booster.spec().thrust_at_pressure(f.pressure_atm()),
            );
        }
        f.step(2.);
        assert_eq!(f.propellants(6), core);
        assert_eq!(f.propellants(9), Some([0.; 3]));
        close(
            f.stages()[2].thrust,
            Main.spec().thrust_at_pressure(f.pressure_atm()),
        );
        f.set_throttle(1.);
        f.step(0.1);
        assert_ne!(f.propellants(6), core);
        assert_eq!(f.stages()[2].engine_output(9, 1.), 0.);
    }
    #[test]
    fn powered_release_keeps_separate_cutoffs_and_coasts_after_burnout() {
        let mut c = Craft::direct_boosters();
        set(&mut c, 6, |s| {
            s.fuel = 1;
            s.oxidizer = 1;
        });
        set(&mut c, 7, |s| s.limit = 80);
        set(&mut c, 8, |s| s.fuel = 3);
        let mut f = launch(&c);
        f.pos = Vec3::Y * (crate::flight::EARTH_RADIUS + 180_000.);
        f.vel = Vec3::X * 2260.;
        f.set_throttle(0.5);
        f.step(0.25);
        let start_mass = f.mass();
        assert!(f.stage());
        close(f.throttle, 0.);
        // Isolate the propulsion check. A still-burning stage directly
        // underneath its parent can now strike and push it.
        f.pos.z += 30.;
        let lower = &f.debris()[0];
        close(lower.mass() + f.mass(), start_mass);
        let thrust = 0.8 * 0.5 * Main.spec().thrust;
        let charge = 0.03 * Booster.spec().fuel;
        let core_fuel = 0.01 * Core.spec().fuel;
        let core_flow = 0.8 * 0.5 * rated_flow(Main);
        let flow = core_flow + 2. * rated_flow(Booster);
        let wet = core_fuel + 2. * charge;
        close(lower.engine_output(3), thrust);
        let initial_v = lower.vel;
        let dry = lower.mass() - (wet - flow * 0.25);
        f.set_throttle(1.);
        f.step_to(1.);
        let lower = &f.debris()[0];
        close(lower.engine_output(4), Booster.spec().thrust);
        close(lower.engine_output(5), Booster.spec().thrust);
        close(
            lower.propellants(4).unwrap()[2],
            charge - rated_flow(Booster),
        );
        close(lower.mass(), dry + wet - flow);
        assert!(lower.vel.y > initial_v.y + 50.);
        f.set_throttle(0.);
        f.step_to(1.5);
        let lower = &f.debris()[0];
        close(lower.engine_output(3), thrust);
        close(lower.engine_output(4), 0.);
        close(lower.engine_output(5), 0.);
        close(lower.mass(), dry + core_fuel - core_flow * 1.5);
        f.step_to(40.);
        let lower = &f.debris()[0];
        close(lower.engine_output(3), 0.);
        close(lower.mass(), dry);
        assert!(lower.instances().iter().all(|v| !v.firing));
    }

    #[test]
    fn supported_lower_stage_burns_down_to_liftoff_mass() {
        let mut c = stack(&[Tank, Engine, Split, Core, Main]);
        set(&mut c, 0, |s| {
            s.fuel = 20;
            s.oxidizer = 20;
        });
        let mut f = launch(&c);
        // Aim for weight equal to thrust after twelve seconds of burning
        // on the pad. The lighter upper stage can depart sooner.
        let lower_wet = Split.spec().dry + Core.spec().dry + Core.spec().fuel + Main.spec().dry;
        let throttle =
            lower_wet / (Main.spec().thrust_at_pressure(1.) / EARTH_G + 12. * rated_flow(Main));
        f.set_throttle(throttle);
        assert!(f.stage());
        let wet = f.debris()[0].mass();
        f.step(5.);
        let lower = &f.debris()[0];
        assert!(lower.pos.len() - crate::flight::EARTH_RADIUS < 6.);
        assert!(!lower.parked());
        close(lower.mass(), wet - throttle * rated_flow(Main) * 5.);
        // The upper load would keep the lower stage pinned. Fly the
        // upper stage off, then let the booster reach liftoff mass.
        let height = f64::from(Split.spec().height + Core.spec().height + Main.spec().height);
        assert!((f.altitude() - height).abs() < 0.002);
        f.set_throttle(1.);
        f.step(25.);
        let lower = &f.debris()[0];
        assert!(f.altitude() > 100.);
        assert!(lower.pos.len() - crate::flight::EARTH_RADIUS > 12.);
        close(
            lower.engine_output(2),
            throttle * Main.spec().thrust_at_pressure(lower.pressure_atm()),
        );
    }

    #[test]
    fn lighting_on_the_release_row_strands_the_booster_charge() {
        let c = Craft::default();
        let mut late = c.assign_stage(9, 1).unwrap();
        let stranded = late.check().dv;
        assert!(stranded + 1000. < c.check().dv);
        let mut f = launch(&late);
        f.step(1.);
        assert_eq!(f.propellants(9), Some([0., 0., Booster.spec().fuel]));
        let retained = f.propellants(6);
        assert!(f.stage());
        assert_eq!(f.propellants(6), retained);
        assert!(
            f.display_group()
                .instances
                .iter()
                .all(|v| !v.part.booster())
        );
        for d in f.debris() {
            assert_eq!(d.propellants(1), Some([0., 0., Booster.spec().fuel]));
            assert_eq!(d.engine_output(1), 0.);
        }
        set(&mut late, 9, |s| s.solid = false);
        close(late.check().dv, stranded);
        set(&mut late, 8, |s| s.crossfeed = true);
        assert!(late.check().dv > stranded + 1000.);
        let mut f = launch(&late);
        let core = f.propellants(6);
        f.step(1.);
        assert_eq!(f.propellants(6), core);
        let used = rated_flow(Main);
        for slot in [9, 11] {
            close(
                f.stages()[2].propellant_mass(slot),
                Booster.spec().fuel - used / 2.,
            );
        }
    }
    #[test]
    fn stack_crossfeed_supplies_only_the_missing_chemical_and_preserves_the_rest() {
        let mut c = stack(&[Tank, Engine, Split, Tank, Engine]);
        set(&mut c, 3, |s| s.oxidizer = 0);
        let closed = c.check();
        assert_eq!(closed.groups[1].dv, 0.);
        let mut f = launch(&c);
        let wet = f.mass();
        f.step(1.);
        close(wet, f.mass());
        set(&mut c, 2, |s| s.crossfeed = true);
        let open = c.check();
        assert!(open.groups[1].dv > 0.);
        assert_eq!(open.groups[0].dv, 0.);
        let tank = Tank.spec().fuel;
        close(open.dv, Engine.spec().isp * G0 * (wet / (wet - tank)).ln());
        let mut f = launch(&c);
        f.step(1.);
        let drawn = rated_flow(Engine);
        close(f.mass(), wet - drawn);
        close(f.propellants(0).unwrap()[0], 0.45 * tank);
        close(f.propellants(0).unwrap()[1], 0.55 * (tank - drawn));
        close(f.propellants(3).unwrap()[0], 0.45 * (tank - drawn));
        assert!(f.stage());
        close(f.stages()[0].fuel, tank - drawn);
        // The lower stage has plenty of liquid fuel but lost its
        // only oxidizer source at separation.
        close(f.debris()[0].engine_output(2), 0.);
        close(
            f.debris()[0].propellants(1).unwrap()[0],
            0.45 * (tank - drawn),
        );
        close(
            f.delta_v(),
            Engine.spec().isp_at_pressure(f.pressure_atm())
                * G0
                * (f.mass() / (f.mass() - tank + drawn)).ln(),
        );
    }
    #[test]
    fn only_enabled_radial_feeds_participate_and_higher_priority_drains_first() {
        let mut c = stack(&[Core, Main]);
        let a = c.attach(Radial, 0, 0, 0, 2).unwrap();
        let first = c.mount(Tank, a).unwrap();
        let b = c.attach(Radial, 0, 90, 0, 2).unwrap();
        c.mount(Tank, b).unwrap();
        set(&mut c, a, |s| s.crossfeed = true);
        set(&mut c, first, |s| s.priority = -1);
        set(&mut c, 0, |s| {
            s.fuel = 2;
            s.oxidizer = 2
        });
        let mut f = vacuum(&c);
        let wet = f.mass();
        let before = f.delta_v();
        f.step(1.);
        close(f.stages()[1].propellant_mass(3), Tank.spec().fuel);
        f.step(2.);
        let used = 3. * rated_flow(Main);
        close(f.mass(), wet - used);
        close(f.stages()[1].propellant_mass(0), 0.);
        for slot in [3, 5] {
            close(
                f.stages()[1].propellant_mass(slot),
                Tank.spec().fuel - (used - 0.02 * Core.spec().fuel) / 2.,
            );
        }
        for slot in [7, 9] {
            close(f.stages()[1].propellant_mass(slot), Tank.spec().fuel);
        }
        close(
            before - f.delta_v(),
            Main.spec().isp * G0 * (wet / f.mass()).ln(),
        );
        assert!(f.stage());
        close(f.delta_v(), 0.);
    }

    #[test]
    fn nested_crossfeed_supplies_each_motor_from_its_own_side_tank() {
        let mut c = stack(&[Core, Main]);
        let inner = c.attach(Radial, 0, 90, 0, 2).unwrap();
        let tank = c.mount(Tank, inner).unwrap();
        let outer = c.attach(Radial, tank, 0, 0, 2).unwrap();
        let motor = c.mount(Booster, outer).unwrap();
        set(&mut c, motor, |s| {
            s.solid = false;
            s.limit = 20;
            s.fuel = 0;
            s.oxidizer = 0;
        });
        let closed = c.check();
        close(closed.groups[1].stage.thrust, Main.spec().thrust);
        set(&mut c, outer, |s| s.crossfeed = true);
        let open = c.check();
        assert!(open.dv > closed.dv);
        let network = |slot: usize| open.routing.sites[slot].network;
        assert_ne!(network(3), network(5));
        assert_eq!(network(3), network(7));
        assert_eq!(network(5), network(9));
        let mut f = launch(&c);
        f.step(1.);
        assert_eq!(f.topology_revision(), 1);
        let motor = Booster.spec();
        for slot in [3, 5] {
            close(
                f.stages()[1].propellant_mass(slot),
                Tank.spec().fuel - 0.2 * motor.thrust / (motor.isp * G0),
            );
        }
    }
}
