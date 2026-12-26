//! One well-mixed heat store per physical instance. A cut changes the
//! exchange network, never the temperature of a surviving part.
use crate::{
    craft::{Instance, Report, Slots, structure::Structure},
    flight::Stage,
};
use std::f64::consts::PI;

// Gameplay coefficients. The common equilibrium includes background
// illumination in vacuum. Convection vanishes with atmospheric density.
const EQUILIBRIUM: f64 = 288.;
const EMISSIVITY_SIGMA: f64 = 0.8 * 5.670_374_419e-8;
const PROPELLANT_HEAT: f64 = 1_500.; // J/(kg K)

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
struct Store {
    id: usize,
    dry_capacity: f64, // J/K
    area: f64,
    limit: f64,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Network {
    stores: Vec<Store>,
    // One undirected connection per surviving physical attachment, W/K.
    links: Vec<(usize, usize, f64)>,
}

/// Heat follows physical members through both planned and accidental cuts.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PartHeat {
    pub kelvin: f64,
    pub damage: f64,
}
impl Default for PartHeat {
    fn default() -> Self {
        Self {
            kelvin: EQUILIBRIUM,
            damage: 0.,
        }
    }
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct Thermal {
    stacks: std::sync::Arc<Vec<Network>>,
    cells: Vec<PartHeat>,
    failed: Slots,
    quiet: bool,
    // Absorbed watts by permanent member ID for this visibility interval.
    // Empty on ordinary flight steps. Trials copy the source, never the dose.
    light: Vec<(usize, f64)>,
}
reuse_clone!(Thermal {
    stacks,
    cells,
    failed,
    quiet,
    light
});

/// Resolve the active network once per aerodynamic evaluation. The
/// immutable store maps each physical site to its surviving heat cell.
pub(crate) struct Skin<'a> {
    stores: &'a [Store],
    cells: &'a [PartHeat],
}
impl Skin<'_> {
    #[inline]
    pub fn kelvin(&self, slot: usize) -> f64 {
        self.cells[self.stores[slot].id].kelvin
    }
}

/// Integral of exp(-x t) over t in [0,1]. A series covers ordinary
/// frame intervals (truncation < 1e-16) without calling libm per seam.
#[inline]
fn relaxation(x: f64) -> f64 {
    if x < 0.002 {
        1. - x * (0.5 - x * (1. / 6. - x * (1. / 24. - x / 120.)))
    } else {
        -(-x).exp_m1() / x
    }
}

/// Constant external power, convection and net fourth-power radiation.
/// With h in seconds divided by capacity, q = h F(T) and s = -F',
/// the exact third-order term includes -h s' q² / 6. Sampling the
/// slope at T + q/3 supplies that term in q * relaxation(h s). A pure
/// linear sink stays exact. The two conduction sweeps remain second order.
#[inline]
fn exchange(mut t: f64, source: f64, area: f64, convection: f64, mut h: f64) -> f64 {
    loop {
        let radiation = EMISSIVITY_SIGMA * (t + EQUILIBRIUM) * (t * t + EQUILIBRIUM * EQUILIBRIUM);
        let net = source - area * (radiation + convection) * (t - EQUILIBRIUM);
        let q = net * h;
        // Split only this store on very hot coasts or concentrated
        // pulses. A 4% relative change bounds curvature and keeps
        // the slope sample positive even on a long cooling step.
        let limit = t * 0.04;
        let partial = q.abs() > limit;
        let (dt, change) = if partial {
            (limit / net.abs(), limit.copysign(q))
        } else {
            (h, q)
        };
        let at = t + change * (1. / 3.);
        let slope = area * (convection + 4. * EMISSIVITY_SIGMA * at * at * at);
        let next = t + change * relaxation(slope * dt);
        // Stiff exchange can reach floating-point equilibrium while the
        // nominal 4% step still calls for subdivision. Finish before the
        // loop repeats the same temperature or alternates between neighbors.
        if !partial || (next - t).abs() <= f64::EPSILON * t.abs() {
            return next;
        }
        t = next;
        h -= dt;
    }
}

/// Each link transfers equal and opposite joules. Integrate the pair's
/// temperature difference analytically, even for a high-conductance weld.
/// The opposite sweep after the external loads cancels the ordering bias
/// to second order. A lone pair is exact for any positive capacities.
fn conduct(
    kelvin: &mut [f64],
    inverse: &[f64],
    links: impl Iterator<Item = (usize, usize, f64)>,
    dt: f64,
) {
    for (i, j, k) in links {
        let scale = k * dt;
        let q = (kelvin[j] - kelvin[i]) * scale * relaxation(scale * (inverse[i] + inverse[j]));
        kelvin[i] += q * inverse[i];
        kelvin[j] -= q * inverse[j];
    }
}

impl PartHeat {
    /// Integrate the square of the positive excess above the onset
    /// temperature along the step's linear temperature history. A step
    /// crossing the onset only accrues damage on its hot side.
    fn soak(&mut self, next: f64, limit: f64, h: f64) {
        if next >= limit {
            self.damage = 1.;
        } else if self.damage < 1. && next.max(self.kelvin) > 0.8 * limit {
            let start = 5. * self.kelvin / limit - 4.;
            let end = 5. * next / limit - 4.;
            let a = start.max(0.);
            let b = end.max(0.);
            let fraction = if start.min(end) < 0. {
                (a + b) / (end - start).abs()
            } else {
                1.
            };
            self.damage = (self.damage + h * fraction * (a * a + a * b + b * b) / 24.).min(1.);
        }
        self.kelvin = next;
    }
}

impl Network {
    fn bake(
        parts: &[Instance],
        structure: Option<&Structure>,
        row: usize,
        whole: impl Fn(usize) -> bool,
    ) -> Self {
        // The central root always has ordinal zero. After a cut into
        // debris the new structure numbers its members in compact order.
        let mut ids = vec![0; parts.len()];
        let mut links = Vec::with_capacity(parts.len() - 1);
        if let Some(frame) = structure {
            for (a, b, id) in frame.attachments(row) {
                ids[a] = id;
                let conductance = if parts[a].column == parts[b].column {
                    90. * f64::from(parts[a].width().min(parts[b].width()))
                } else {
                    50.
                };
                links.push((a, b, conductance));
            }
        } else {
            debug_assert_eq!(parts.len(), 1);
        }
        let mut stores = Vec::with_capacity(parts.len());
        for (i, v) in parts.iter().enumerate() {
            let spec = v.hardware();
            let width = f64::from(v.width());
            let top = i == 0 || parts[i - 1].column != v.column;
            let ends = u8::from(top) + u8::from(v.exposed);
            let share = if whole(ids[i]) { 1. } else { 0.5 };
            let area = v.wing.map_or_else(
                || {
                    if spec.tapered() {
                        let a = f64::from(spec.top_width) * 0.5;
                        let b = f64::from(spec.bottom_width) * 0.5;
                        PI * (share * (a + b) * (a - b).hypot(f64::from(spec.height))
                            + f64::from(u8::from(top)) * a * a
                            + f64::from(u8::from(v.exposed)) * b * b)
                    } else {
                        PI * width
                            * (share * f64::from(spec.height) + f64::from(ends) * width * 0.25)
                    }
                },
                |w| 2. * w.area(),
            );
            stores.push(Store {
                id: ids[i],
                dry_capacity: share * v.dry() * 850.,
                area,
                limit: spec.heat_limit,
            });
        }
        Self { stores, links }
    }
}

impl Thermal {
    pub fn skin(&self, row: usize) -> Skin<'_> {
        Skin {
            stores: &self.stacks[row].stores,
            cells: &self.cells,
        }
    }

    fn networks(
        report: &Report,
        structure: &Structure,
        whole: impl Fn(usize) -> bool,
    ) -> std::sync::Arc<Vec<Network>> {
        std::sync::Arc::new(
            report
                .groups
                .iter()
                .enumerate()
                .map(|(r, g)| Network::bake(&g.instances, Some(structure), r, &whole))
                .collect(),
        )
    }

    pub fn new(report: &Report, structure: &Structure) -> Self {
        Self {
            stacks: Self::networks(report, structure, |_| true),
            cells: vec![PartHeat::default(); report.instances().len()],
            failed: Slots::new(),
            quiet: true,
            light: Vec::new(),
        }
    }

    pub fn rebuild(
        &mut self,
        report: &Report,
        structure: &Structure,
        whole: impl Fn(usize) -> bool,
    ) {
        self.stacks = Self::networks(report, structure, whole);
    }

    pub fn remove_stage(&mut self, row: usize) {
        std::sync::Arc::make_mut(&mut self.stacks).remove(row);
    }

    /// Copy just the selected physical stores. Rebuild links from the
    /// surviving component, so a broken seam cannot conduct across space.
    pub fn fragment(
        &self,
        parts: &[Instance],
        structure: Option<&Structure>,
        mask: &Slots,
        ordinal: impl Fn(usize) -> usize,
        whole: impl Fn(usize) -> bool,
    ) -> Self {
        let mut cells = Vec::with_capacity(parts.len());
        let mut light = Vec::new();
        let mut failed = Slots::new();
        for slot in mask.iter() {
            let id = ordinal(slot);
            let cell = self.cells[id];
            for &(member, watts) in &self.light {
                if member == id {
                    light.push((cells.len(), watts));
                }
            }
            if cell.damage == 1. {
                failed.insert(cells.len());
            }
            cells.push(cell);
        }
        debug_assert_eq!(cells.len(), parts.len());
        let quiet = cells.iter().all(|p| (p.kelvin - EQUILIBRIUM).abs() < 0.001);
        Self {
            stacks: std::sync::Arc::new(vec![Network::bake(parts, structure, 0, whole)]),
            cells,
            failed,
            quiet,
            light,
        }
    }
    pub fn part(&self, row: Option<usize>, slot: usize) -> Option<PartHeat> {
        // Before launch the pad order defines persistent member IDs.
        let id = match row {
            None => slot,
            Some(r) => self.stacks[r].stores.get(slot)?.id,
        };
        self.cells.get(id).copied()
    }
    /// A discrete dose at the accepted event time. Apply a hard
    /// temperature limit immediately, with no fictitious soak duration.
    pub fn deposit(&mut self, row: usize, slot: usize, fuel: f64, joules: f64) -> Slots {
        debug_assert!(joules.is_finite() && joules >= 0.);
        let p = self.stacks[row].stores[slot];
        let cell = &mut self.cells[p.id];
        let t = cell.kelvin + joules / (p.dry_capacity + fuel * PROPELLANT_HEAT);
        cell.soak(t, p.limit, 0.);
        self.quiet &= t - EQUILIBRIUM < 0.001;
        if cell.damage >= 1. && self.failed.insert(p.id) {
            Slots::one(p.id)
        } else {
            Slots::new()
        }
    }

    pub fn failed(&self) -> &Slots {
        &self.failed
    }

    #[cfg(test)]
    pub fn seed(&mut self, id: usize, cell: PartHeat) {
        self.cells[id] = cell;
        self.quiet = false;
    }

    pub fn illuminate(&mut self, id: usize, watts: f64) {
        self.light.push((id, watts));
    }

    pub fn clear_light(&mut self) {
        self.light.clear();
    }

    pub fn active(&self) -> bool {
        !self.quiet || !self.light.is_empty()
    }

    pub fn hottest(&self, stages: &[Stage]) -> f64 {
        self.stacks[stages.len() - 1]
            .stores
            .iter()
            .map(|p| self.cells[p.id].kelvin)
            .fold(0., f64::max)
    }

    pub fn damage(&self, stages: &[Stage]) -> f64 {
        self.stacks[stages.len() - 1]
            .stores
            .iter()
            .map(|p| self.cells[p.id].damage)
            .fold(0., f64::max)
    }
}

/// Absorbed power in current physical order. An empty input covers
/// coasting and parked cooling. The thermal solver owns no air model.
#[derive(Clone, Copy)]
pub(crate) struct Exposure<'a> {
    pub density: f64,
    pub watts: &'a [f64],
}

/// Trial temperatures remain private until the earlier of control,
/// surface, propellant, strain and thermal events has been accepted.
#[must_use]
pub(crate) struct Trial {
    pub end: f64,
    start: f64,
    row: usize,
    next: crate::scratch::Scratch<f64>,
}

impl Thermal {
    /// A splitting stone can spend only the heat retained above equilibrium.
    /// Removal never repairs thermal damage or recovers vaporized material.
    pub(crate) fn rock_expansion(&mut self, requested: f64) -> f64 {
        let store = self.stacks[0].stores[0];
        let cell = &mut self.cells[store.id];
        let cooling = (requested / store.dry_capacity).min((cell.kelvin - EQUILIBRIUM).max(0.));
        cell.kelvin -= cooling;
        self.quiet = (cell.kelvin - EQUILIBRIUM).abs() < 0.001;
        cooling * store.dry_capacity
    }

    /// Lost rock carries away its share of stored heat. Keep the surviving
    /// material at its current temperature and shrink its radiating area.
    pub(crate) fn recede_rock(&mut self, ratio: f64) {
        let store = &mut std::sync::Arc::make_mut(&mut self.stacks)[0].stores[0];
        store.dry_capacity *= ratio.powi(3);
        store.area *= ratio * ratio;
    }

    /// One bounded physical interval, with sources and fill held fixed.
    /// An inactive vacuum coast skips both the network and event searches.
    pub fn predict(
        &self,
        row: usize,
        fuel: impl Iterator<Item = f64>,
        exposure: Exposure<'_>,
        window: std::ops::Range<f64>,
    ) -> Trial {
        let start = window.start;
        let mut trial = Trial {
            start,
            end: window.end,
            row,
            next: crate::scratch::Scratch::new(self.stacks[row].stores.len(), 0.),
        };
        if !self.active() && exposure.watts.is_empty() || window.end <= start {
            trial.start = trial.end;
            return trial;
        }
        let stack = &self.stacks[row];
        let n = stack.stores.len();
        debug_assert!(exposure.watts.is_empty() || exposure.watts.len() >= n);
        let mut inverse = crate::scratch::Scratch::new(n, 0.);
        for (i, (p, mass)) in stack.stores.iter().zip(fuel).enumerate() {
            inverse[i] = (p.dry_capacity + mass * PROPELLANT_HEAT).recip();
        }
        let convection = 18. * (exposure.density / 1.225).sqrt();
        let evaluate = |end: f64, kelvin: &mut [f64]| {
            let h = end - start;
            for (t, p) in kelvin.iter_mut().zip(&stack.stores) {
                *t = self.cells[p.id].kelvin;
            }
            conduct(kelvin, &inverse, stack.links.iter().copied(), 0.5 * h);
            for (i, p) in stack.stores.iter().enumerate() {
                let t = kelvin[i];
                let mut source = exposure.watts.get(i).copied().unwrap_or(0.);
                for &(id, watts) in &self.light {
                    if id == p.id {
                        source += watts;
                    }
                }
                kelvin[i] = exchange(t, source, p.area, convection, inverse[i] * h);
            }
            conduct(kelvin, &inverse, stack.links.iter().rev().copied(), 0.5 * h);
            stack.stores.iter().zip(&kelvin[..n]).any(|(p, &t)| {
                let mut old = self.cells[p.id];
                if old.damage >= 1. || t.max(old.kelvin) <= 0.8 * p.limit {
                    return false;
                }
                old.soak(t, p.limit, h);
                old.damage >= 1.
            })
        };
        if evaluate(trial.end, &mut trial.next) {
            // Refine on absolute mission epochs. Keep the reached side
            // of the bracket so a threshold at the start of a plateau
            // is latched before the source goes away.
            let mut low = start;
            while trial.end - low > 1e-10 {
                let mid = low + 0.5 * (trial.end - low);
                if mid == low || mid == trial.end {
                    break;
                }
                if evaluate(mid, &mut trial.next) {
                    trial.end = mid;
                } else {
                    low = mid;
                }
            }
            evaluate(trial.end, &mut trial.next);
        }
        trial
    }

    pub fn commit(&mut self, trial: Trial) -> Slots {
        let h = trial.end - trial.start;
        if h <= 0. {
            return Slots::new();
        }
        let mut newly_failed = Slots::new();
        let mut peak = EQUILIBRIUM;
        for (p, &next) in self.stacks[trial.row].stores.iter().zip(trial.next.iter()) {
            let cell = &mut self.cells[p.id];
            cell.soak(next, p.limit, h);
            if cell.damage >= 1. && self.failed.insert(p.id) {
                newly_failed.insert(p.id);
            }
            peak = peak.max(next);
        }
        self.quiet = peak - EQUILIBRIUM < 0.001;
        newly_failed
    }

    /// Fixed pose and fuel, including supported bodies during high warp.
    pub fn evolve(
        &mut self,
        row: usize,
        fuel: impl Iterator<Item = f64> + Clone,
        density: f64,
        watts: &[f64],
        dt: f64,
    ) -> Slots {
        let mut at: f64 = 0.;
        let mut failures = Slots::new();
        while at < dt && (self.active() || !watts.is_empty()) {
            let trial = self.predict(
                row,
                fuel.clone(),
                Exposure { density, watts },
                at..dt.min(at + 2.),
            );
            at = trial.end;
            failures |= &self.commit(trial);
        }
        failures
    }

    pub fn advance(&mut self, stages: &[Stage], density: f64, watts: &[f64], dt: f64) -> Slots {
        let row = stages.len() - 1;
        self.evolve(row, stages[row].loads.iter().copied(), density, watts, dt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::{Craft, Part};

    #[test]
    fn t07_stiff_debris_heat_exchange_reaches_equilibrium() {
        // Inputs from a 5 kg fragment spinning in Earth's atmosphere.
        let source = 1.146_492_238_859_811_7e47;
        let area = 0.962;
        let convection = 17.892_716_338_676_642;
        let h = 0.000_016_968_262_070_093_942 / 4_250.;
        let kelvin = exchange(1_565_153_828_628.533_2, source, area, convection, h);
        let loss = area
            * (EMISSIVITY_SIGMA * (kelvin.powi(4) - EQUILIBRIUM.powi(4))
                + convection * (kelvin - EQUILIBRIUM));
        assert!((loss / source - 1.).abs() < 8. * f64::EPSILON, "{kelvin} K");
    }

    #[test]
    fn t07_radiation_during_equal_energy_pulses_and_hot_coasts() {
        // P4b. A 1 m² store without seams or air. For constant absorbed
        // power P, fold P into the fourth power of the equilibrium A.
        // F'(T) = 1/(T^4 - A^4). Invert the exact time integral on the
        // initial side of A. This oracle never uses the stepper's flow.
        const C: f64 = 10_000.;
        fn exact(t: f64, power: f64, dt: f64) -> f64 {
            let a = (EQUILIBRIUM.powi(4) + power / EMISSIVITY_SIGMA)
                .sqrt()
                .sqrt();
            let f =
                |t: f64| (((t - a) / (t + a)).abs().ln() - 2. * (t / a).atan()) / (4. * a.powi(3));
            let target = f(t) - dt * EMISSIVITY_SIGMA / C;
            let (mut before, mut after) = (t, a);
            for _ in 0..52 {
                let mid = 0.5 * (before + after);
                if f(mid) > target {
                    before = mid;
                } else {
                    after = mid;
                }
            }
            (before + after) * 0.5
        }
        for (name, initial, segments) in [
            (
                "shallow",
                300.,
                &[(10., 25_000.), (30., 0.), (10., 25_000.)][..],
            ),
            ("steep", 300., &[(5., 100_000.)][..]),
            ("coast", 2000., &[(120., 0.)][..]),
        ] {
            let mut previous = f64::INFINITY;
            for step in [2_f64, 1., 0.5, 0.25] {
                let mut heat = Thermal {
                    stacks: std::sync::Arc::new(vec![Network {
                        stores: vec![Store {
                            id: 0,
                            dry_capacity: C,
                            area: 1.,
                            limit: 4000.,
                        }],
                        links: Vec::new(),
                    }]),
                    cells: vec![PartHeat {
                        kelvin: initial,
                        damage: 0.,
                    }],
                    failed: Slots::new(),
                    quiet: false,
                    light: Vec::new(),
                };
                let (mut reference, mut input, mut worst) = (initial, 0., 0_f64);
                for &(span, power) in segments {
                    let start = reference;
                    let mut time = 0.;
                    while time < span {
                        let dt = step.min(span - time);
                        heat.evolve(0, [0.].into_iter(), 0., &[power], dt);
                        time += dt;
                        input += power * dt;
                        reference = exact(start, power, time);
                        worst = worst.max((heat.cells[0].kelvin - reference).abs());
                    }
                }
                let radiation = input - C * (reference - initial);
                let residual = (C * (heat.cells[0].kelvin - initial) + radiation - input).abs();
                eprintln!(
                    "{name} {step}s end {:.8} K, oracle {reference:.8} K, max {worst:.8} K, radiated {radiation:.4} J, residual {residual:.6} J",
                    heat.cells[0].kelvin
                );
                assert!(radiation > 0. && (input == 0. || input == 500_000.));
                assert!(worst < 0.05 && worst < previous);
                assert!(residual <= 1e-5 * (input + radiation));
                previous = worst;
            }
        }
    }

    #[test]
    fn shadow_boundary_latches_the_first_reach_before_the_plateau() {
        let mut craft = Craft::empty();
        for slot in 0..3 {
            craft.insert(Part::Tank, slot).unwrap();
        }
        let report = craft.check();
        let mut heat = Thermal::new(&report, &Structure::new(&craft, &report));
        let net = &mut std::sync::Arc::make_mut(&mut heat.stacks)[0];
        net.links.clear();
        for (p, limit) in net.stores.iter_mut().zip([302., 304., 306.]) {
            p.dry_capacity = 2.;
            p.area = 0.;
            p.limit = limit;
            heat.cells[p.id].kelvin = 300.;
        }
        heat.quiet = false;
        let mut now = 0.;
        let mut reached = Vec::new();
        for (end, power) in [(0.4, 20.), (0.6, 0.), (1., 20.)] {
            while now < end {
                let proposal = heat.predict(
                    0,
                    [0.; 3].into_iter(),
                    Exposure {
                        density: 0.,
                        watts: &[power; 3],
                    },
                    now..end,
                );
                assert!(proposal.end > now);
                now = proposal.end;
                let fired = heat.commit(proposal);
                if fired != 0 {
                    reached.push((fired, now));
                }
            }
        }
        assert_eq!(reached.len(), 3);
        for ((mask, time), (id, epoch)) in reached.into_iter().zip([(1, 0.2), (2, 0.4), (4, 0.8)]) {
            assert_eq!(mask, id);
            assert!((time - epoch).abs() < 1e-9);
        }
        for cell in heat.cells {
            assert!((2. * (cell.kelvin - 300.) - 16.).abs() < 1e-10);
        }
    }

    #[test]
    fn equal_stores_conserve_energy_until_the_link_is_cut() {
        let mut craft = Craft::empty();
        craft.insert(Part::Tank, 0).unwrap();
        craft.insert(Part::Split, 1).unwrap();
        let report = craft.check();
        let mut stages = report.stages().unwrap();
        let mut heat = Thermal::new(&report, &Structure::new(&craft, &report));
        for p in std::sync::Arc::make_mut(&mut heat.stacks)
            .iter_mut()
            .flat_map(|s| &mut s.stores)
        {
            p.dry_capacity = 200_000.;
            p.area = 0.;
        }
        for stage in &mut stages {
            stage.loads.fill(0.);
        }
        let conductance = 90. * f64::from(Part::Split.spec().width);
        assert_eq!(heat.stacks[1].links[0].2, conductance);
        heat.cells[0].kelvin = 400.;
        heat.cells[1].kelvin = 300.;
        heat.quiet = false;
        heat.advance(&stages, 0., &[], 10.);
        let (a, b) = (heat.cells[0].kelvin, heat.cells[1].kelvin);
        let expected = 100. * (-2_f64 * conductance * 10. / 200_000.).exp();
        assert!((a + b - 700.).abs() < 1e-10);
        assert!((a - b - expected).abs() < 1e-10);
        stages.pop();
        heat.advance(&stages, 0., &[], 10.);
        assert_eq!(heat.hottest(&stages), a);
        assert_eq!(heat.cells[1].kelvin, b);
        // At extreme stiffness the pair must approach the weighted
        // mean in a single sweep without crossing it or creating heat.
        let mut temperatures = [400., 300.];
        conduct(
            &mut temperatures,
            &[0.5, 0.125],
            std::iter::once((0, 1, 1e6)),
            1.,
        );
        for t in temperatures {
            assert!((t - 320.).abs() < 1e-10);
        }
    }

    #[test]
    fn heat_capacity_tracks_each_copy_even_in_the_same_ring() {
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        craft.attach(Part::Tank, 0, 0, 0, 2).unwrap();
        let report = craft.check();
        let mut stages = report.stages().unwrap();
        let mut heat = Thermal::new(&report, &Structure::new(&craft, &report));
        // Isolate the two fills from each other and from cooling.
        std::sync::Arc::make_mut(&mut heat.stacks)[0].links.clear();
        for p in &mut std::sync::Arc::make_mut(&mut heat.stacks)[0].stores {
            p.area = 0.;
        }
        stages[0].loads[1] = 0.;
        stages[0].loads[2] = 500.;
        heat.advance(&stages, 0., &[0., 80_000., 80_000.], 1.);
        let dry = Part::Tank.spec().dry * 850.;
        for (i, capacity) in [(1, dry), (2, dry + 750_000.)] {
            let joules = (heat.cells[i].kelvin - EQUILIBRIUM) * capacity;
            assert!((joules - 80_000.).abs() < 1e-6);
        }
    }

    #[test]
    fn drag_heats_one_copy_and_cooling_does_not_repair_it() {
        let craft = Craft::default();
        let report = craft.check();
        let stages = report.stages().unwrap();
        let mut heat = Thermal::new(&report, &Structure::new(&craft, &report));
        let mut power = vec![0.; report.instances().len()];
        power[8] = 8.8e9;
        heat.advance(&stages, 1., &power, 1.);
        let hot = heat.hottest(&stages);
        assert_eq!(heat.damage(&stages), 1.);
        assert!(heat.cells[9].kelvin < hot);
        heat.advance(&stages, 0., &[], 1.);
        assert!(heat.hottest(&stages) < hot && heat.cells[6].kelvin > EQUILIBRIUM);
        assert_eq!(heat.damage(&stages), 1.);
        assert_eq!(heat.damage(&stages[..1]), 0.);
    }
}
