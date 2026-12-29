//! Heat follows eight equal-capacity volumes fixed in each part. A cut
//! rebuilds the exchange network. Remap temperatures only when an
//! individual shell is itself split between the two bodies.
use crate::{
    craft::{Instance, Report, Slots, structure::Structure},
    flight::{PartCrush, ShellSection, Stage},
};
use std::f64::consts::PI;

mod exchange;
mod grid;
use grid::{Link, diffuse};

pub(crate) type Zones = [f64; 8];
pub(crate) const EQUILIBRIUM: f64 = exchange::EQUILIBRIUM;
use exchange::{exchange, relaxation};

/// Distribute each signed share of the dissipated work over the four
/// volumes behind that face. The sum stays one, including in oblique flow.
pub(crate) fn windward(work: crate::flight::Vec3) -> Zones {
    let [x, y, z] = [work.x, work.y, work.z];
    let total = x.abs() + y.abs() + z.abs();
    if total == 0. {
        return [0.125; 8];
    }
    let scale = 0.25 / total;
    let face = |a: f64| [(-a).max(0.) * scale, a.max(0.) * scale];
    let [u, v, w] = [face(x), face(y), face(z)];
    std::array::from_fn(|i| u[i & 1] + v[(i >> 1) & 1] + w[i >> 2])
}

const PROPELLANT_HEAT: f64 = 1_500.; // J/(kg K)

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
struct Store {
    id: usize,
    dry_capacity: f64, // J/K
    area: f64,
    limit: f64,
    conductance: [f64; 3], // W/K along each material axis
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Network {
    stores: Vec<Store>,
    // One undirected connection per surviving physical attachment, W/K.
    links: Vec<Link>,
}

/// Temperatures fixed in the original part axes, even on a released stage.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PartHeat {
    /// Hottest zone. Damage, warnings and the flight computer use this value.
    pub kelvin: f64,
    pub damage: f64,
    zones: Zones,
}

impl Default for PartHeat {
    fn default() -> Self {
        Self::uniform(EQUILIBRIUM, 0.)
    }
}

impl PartHeat {
    pub fn uniform(kelvin: f64, damage: f64) -> Self {
        Self {
            kelvin,
            damage,
            zones: [kelvin; 8],
        }
    }

    /// In each index the low three bits select the positive halves
    /// of local X (1), Y (2, forward) and Z (4, outboard on a wing).
    pub fn zones(&self) -> &[f64; 8] {
        &self.zones
    }

    /// Use the mean for stored energy because each zone has 1/8 of
    /// the current heat capacity, including the remaining propellant.
    pub fn mean_kelvin(&self) -> f64 {
        self.zones.iter().sum::<f64>() * 0.125
    }

    pub fn coldest_kelvin(&self) -> f64 {
        self.zones.iter().copied().fold(f64::INFINITY, f64::min)
    }
}

fn peak(zones: &Zones) -> f64 {
    zones.iter().copied().fold(0., f64::max)
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct Thermal {
    stacks: std::sync::Arc<Vec<Network>>,
    cells: Vec<PartHeat>,
    failed: Slots,
    quiet: bool,
    // Absorbed watts by permanent member ID for this visibility interval.
    // Empty on ordinary flight steps. Trials copy the source, never the dose.
    light: Vec<(usize, Zones)>,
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
    pub fn zones(&self, slot: usize) -> &Zones {
        &self.cells[self.stores[slot].id].zones
    }
}

impl PartHeat {
    /// Integrate the square of the positive excess above the onset
    /// temperature along the step's linear temperature history. A step
    /// crossing the onset only accrues damage on its hot side.
    fn soak(&mut self, zones: Zones, limit: f64, h: f64) {
        let next = peak(&zones);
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
        self.zones = zones;
    }
}

impl Network {
    fn bake(
        parts: &[Instance],
        structure: Option<&Structure>,
        row: usize,
        section: impl Fn(usize) -> ShellSection,
    ) -> Self {
        // The central root always has ordinal zero. After a cut into
        // debris the new structure numbers its members in compact order.
        let mut ids = vec![0; parts.len()];
        let mut links = Vec::with_capacity(parts.len() - 1);
        if let Some(frame) = structure {
            for (slots, anchors, id) in frame.thermal_paths(row) {
                ids[slots[0]] = id;
                let link = Link::new(parts, slots, anchors);
                if link.conductance > 0. {
                    links.push(link);
                }
            }
        } else {
            debug_assert_eq!(parts.len(), 1);
        }
        let mut stores = Vec::with_capacity(parts.len());
        for (i, v) in parts.iter().enumerate() {
            let spec = v.hardware();
            let top = i == 0 || parts[i - 1].column != v.column;
            let bottom = Instance::last_in_column(parts, i);
            let cut = section(ids[i]);
            let mut size = grid::dimensions(*v);
            let area = if let Some(w) = v.wing {
                2. * w.area()
            } else if cut != ShellSection::Whole || spec.tapered() {
                // Use the rest shape on each side of the tear. The
                // thermal grid does not follow individual local dents.
                let shell = PartCrush {
                    section: cut,
                    ..PartCrush::default()
                };
                let [a, b] = shell.tank_radii(spec);
                let length = f64::from(spec.height) - shell.removed_length(spec);
                if cut != ShellSection::Whole {
                    let diameter = 2. * a.max(b);
                    size = [diameter, length, diameter];
                }
                PI * ((a + b) * (a - b).hypot(length)
                    + if top || cut == ShellSection::Aft {
                        a * a
                    } else {
                        0.
                    }
                    + if bottom || cut == ShellSection::Fore {
                        b * b
                    } else {
                        0.
                    })
            } else {
                let ends = u8::from(top) + u8::from(bottom);
                let width = size[0];
                PI * width * (f64::from(spec.height) + f64::from(ends) * width * 0.25)
            };
            stores.push(Store {
                id: ids[i],
                dry_capacity: cut.dry_share(spec) * v.dry() * 850.,
                area: v.fairing.map_or(area, |f| area + f.skin_area()),
                limit: spec.heat_limit,
                conductance: grid::conductances(*v, size),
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
        section: impl Fn(usize) -> ShellSection,
    ) -> std::sync::Arc<Vec<Network>> {
        std::sync::Arc::new(
            report
                .groups
                .iter()
                .enumerate()
                .map(|(r, g)| Network::bake(&g.instances, Some(structure), r, &section))
                .collect(),
        )
    }

    pub fn new(report: &Report, structure: &Structure) -> Self {
        Self {
            stacks: Self::networks(report, structure, |_| ShellSection::Whole),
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
        section: impl Fn(usize) -> ShellSection,
    ) {
        self.stacks = Self::networks(report, structure, section);
    }

    pub(crate) fn release_shell(&mut self, id: usize, shell: crate::craft::Fairing) {
        let bare = crate::craft::Part::Fairing.spec().dry * 850.;
        for network in std::sync::Arc::make_mut(&mut self.stacks) {
            if let Some(store) = network.stores.iter_mut().find(|s| s.id == id)
                && store.dry_capacity > bare
            {
                store.dry_capacity = bare;
                store.area = (store.area - shell.skin_area()).max(0.);
            }
        }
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
        section: impl Fn(usize) -> ShellSection,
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
            stacks: std::sync::Arc::new(vec![Network::bake(parts, structure, 0, section)]),
            cells,
            failed,
            quiet,
            light,
        }
    }

    /// Split each transverse quadrant into two equal-capacity cells.
    /// A section containing more than half the mass spans the old
    /// temperature boundary. Only the cell at the cut mixes material.
    pub fn retain_section(
        &mut self,
        id: usize,
        section: ShellSection,
        spec: crate::craft::Hardware,
    ) {
        debug_assert_ne!(section, ShellSection::Whole);
        let cell = &mut self.cells[id];
        let half = usize::from(section == ShellSection::Fore) << 1;
        let share = section.dry_share(spec);
        let overlap = (2. * share - 1.).max(0.) / share;
        cell.zones = std::array::from_fn(|i| {
            let at = (i & !2) | half;
            let own = cell.zones[at];
            if i == at || overlap == 0. {
                own
            } else {
                own + (cell.zones[at ^ 2] - own) * overlap
            }
        });
        cell.kelvin = peak(&cell.zones);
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
    pub fn deposit(&mut self, row: usize, slot: usize, fuel: f64, joules: Zones) -> Slots {
        debug_assert!(joules.iter().all(|q| q.is_finite() && *q >= 0.));
        let p = self.stacks[row].stores[slot];
        let cell = &mut self.cells[p.id];
        let inverse = 8. / (p.dry_capacity + fuel * PROPELLANT_HEAT);
        let next = std::array::from_fn(|i| cell.zones[i] + inverse * joules[i]);
        cell.soak(next, p.limit, 0.);
        self.quiet &= cell.kelvin - EQUILIBRIUM < 0.001;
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

    pub fn illuminate(&mut self, id: usize, watts: Zones) {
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

/// Absorbed watts in current physical order. An empty input covers
/// coasting and parked cooling. The thermal solver owns no air model.
#[derive(Clone, Copy)]
pub(crate) enum Exposure<'a> {
    Uniform { density: f64, watts: &'a [f64] },
    Local { density: f64, watts: &'a [Zones] },
}

impl<'a> Exposure<'a> {
    pub fn air(density: f64, watts: &'a [Zones]) -> Self {
        if density > 0. {
            Self::Local { density, watts }
        } else {
            Self::Uniform {
                density: 0.,
                watts: &[],
            }
        }
    }

    fn density(self) -> f64 {
        match self {
            Self::Uniform { density, .. } | Self::Local { density, .. } => density,
        }
    }

    fn len(self) -> usize {
        match self {
            Self::Uniform { watts, .. } => watts.len(),
            Self::Local { watts, .. } => watts.len(),
        }
    }

    #[inline]
    fn source(self, slot: usize) -> Zones {
        match self {
            Self::Uniform { watts, .. } => [watts.get(slot).copied().unwrap_or(0.) * 0.125; 8],
            Self::Local { watts, .. } => watts[slot],
        }
    }
}

/// Trial temperatures remain private until the earlier of control,
/// surface, propellant, strain and thermal events has been accepted.
#[must_use]
pub(crate) struct Trial {
    pub end: f64,
    start: f64,
    row: usize,
    next: Option<crate::scratch::Scratch<Zones>>,
}

impl Thermal {
    /// A splitting stone can spend only the heat retained above equilibrium.
    /// Removal never repairs thermal damage or recovers vaporized material.
    pub(crate) fn rock_expansion(&mut self, requested: f64) -> f64 {
        let store = self.stacks[0].stores[0];
        let cell = &mut self.cells[store.id];
        // Remove a common fraction of each zone's surplus. A hot
        // leading face cannot pay for cooling the lee below equilibrium.
        let available = (cell.mean_kelvin() - EQUILIBRIUM).max(0.) * store.dry_capacity;
        if available == 0. {
            return 0.;
        }
        let spent = requested.min(available);
        let keep = 1. - spent / available;
        cell.zones = cell.zones.map(|t| EQUILIBRIUM + (t - EQUILIBRIUM) * keep);
        cell.kelvin = peak(&cell.zones);
        self.quiet = cell.kelvin - EQUILIBRIUM < 0.001;
        spent
    }

    /// Lost rock carries away its share of stored heat. Keep the surviving
    /// material at its current temperature and shrink its radiating area.
    pub(crate) fn recede_rock(&mut self, ratio: f64) {
        let store = &mut std::sync::Arc::make_mut(&mut self.stacks)[0].stores[0];
        store.dry_capacity *= ratio.powi(3);
        store.area *= ratio * ratio;
        for k in &mut store.conductance {
            *k *= ratio;
        }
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
            next: None,
        };
        if !self.active() && exposure.len() == 0 || window.end <= start {
            return trial;
        }
        let stack = &self.stacks[row];
        let n = stack.stores.len();
        debug_assert!(exposure.len() == 0 || exposure.len() >= n);
        let mut inverse = crate::scratch::Scratch::new(n, 0.);
        for (i, (p, mass)) in stack.stores.iter().zip(fuel).enumerate() {
            inverse[i] = 8. / (p.dry_capacity + mass * PROPELLANT_HEAT);
        }
        let convection = 18. * (exposure.density() / 1.225).sqrt();
        let mut next = crate::scratch::Scratch::new(n, [0.; 8]);
        let mut evaluate = |end: f64| {
            let h = end - start;
            for (t, p) in next.iter_mut().zip(&stack.stores) {
                *t = self.cells[p.id].zones;
            }
            // Symmetric splitting keeps the pair sweeps second order.
            // Trial rollbacks always start from the committed grid.
            for link in &stack.links {
                link.conduct(&mut next, &inverse, 0.5 * h);
            }
            for (i, p) in stack.stores.iter().enumerate() {
                let t = &mut next[i];
                let mut source = exposure.source(i);
                for &(id, watts) in &self.light {
                    if id == p.id {
                        for (s, power) in source.iter_mut().zip(watts) {
                            *s += power;
                        }
                    }
                }
                let dt = inverse[i] * h;
                let mix = grid::fractions(p.conductance, 0.5 * dt);
                diffuse(t, mix);
                for (zone, power) in t.iter_mut().zip(source) {
                    *zone = exchange(*zone, power, p.area * 0.125, convection, dt);
                }
                diffuse(t, mix);
            }
            for link in stack.links.iter().rev() {
                link.conduct(&mut next, &inverse, 0.5 * h);
            }
            stack.stores.iter().zip(&next[..n]).any(|(p, &t)| {
                let mut old = self.cells[p.id];
                if old.damage >= 1. || peak(&t).max(old.kelvin) <= 0.8 * p.limit {
                    return false;
                }
                old.soak(t, p.limit, h);
                old.damage >= 1.
            })
        };
        if evaluate(trial.end) {
            // Refine on absolute mission epochs. Keep the reached side
            // of the bracket so a threshold at the start of a plateau
            // is latched before the source goes away.
            let mut low = start;
            while trial.end - low > 1e-10 {
                let mid = low + 0.5 * (trial.end - low);
                if mid == low || mid == trial.end {
                    break;
                }
                if evaluate(mid) {
                    trial.end = mid;
                } else {
                    low = mid;
                }
            }
            evaluate(trial.end);
        }
        trial.next = Some(next);
        trial
    }

    pub fn commit(&mut self, trial: Trial) -> Slots {
        let h = trial.end - trial.start;
        let Some(temperatures) = trial.next else {
            return Slots::new();
        };
        let mut newly_failed = Slots::new();
        let mut peak = EQUILIBRIUM;
        for (p, &next) in self.stacks[trial.row]
            .stores
            .iter()
            .zip(temperatures.iter())
        {
            let cell = &mut self.cells[p.id];
            cell.soak(next, p.limit, h);
            if cell.damage >= 1. && self.failed.insert(p.id) {
                newly_failed.insert(p.id);
            }
            peak = peak.max(cell.kelvin);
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
                Exposure::Uniform { density, watts },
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
    use super::exchange::EMISSIVITY_SIGMA;
    use super::*;
    use crate::craft::{Craft, Part};

    // F'(T) = 1/(T^4 - A^4). Invert the exact time integral on the
    // initial side of equilibrium A, independently of the stepper.
    fn exact_radiation(t: f64, flux: f64, dt: f64, capacity_per_area: f64) -> f64 {
        let a = (EQUILIBRIUM.powi(4) + flux / EMISSIVITY_SIGMA)
            .sqrt()
            .sqrt();
        let f = |t: f64| (((t - a) / (t + a)).abs().ln() - 2. * (t / a).atan()) / (4. * a.powi(3));
        let target = f(t) - dt * EMISSIVITY_SIGMA / capacity_per_area;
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

    #[test]
    fn wren_preserves_legacy_reverse_column_exposure_for_thermal_ends() {
        for craft in [Craft::default(), Craft::direct_boosters(), Craft::lunar()] {
            let report = craft.check();
            for group in report.groups.iter().chain(report.pad.iter()) {
                for skip in [None, Some(0), Some(1), Some(2)] {
                    let mut kept: Vec<_> = group
                        .instances
                        .iter()
                        .enumerate()
                        .filter(|(i, _)| Some(i % 3) != skip)
                        .map(|(_, v)| *v)
                        .collect();
                    Instance::refit_exposure(&mut kept);
                    let mut seen = Slots::new();
                    for (slot, v) in kept.iter().enumerate().rev() {
                        let old = seen.insert(v.column);
                        if skip.is_none() {
                            assert_eq!(group.instances[slot].exposed, old);
                        }
                        assert_eq!(v.exposed, old);
                        assert_eq!(Instance::last_in_column(&kept, slot), old);
                    }
                }
            }
        }
    }

    #[test]
    fn torn_taper_cooling_geometry() {
        for (code, adapter) in [
            ("KSP15 0 Ia[1.25:0.2:1.7:M]", true),
            ("KSP15 0 Ia[0.2:1.25:1.7:M]", true),
            ("KSP15 0 Ba[1.25:0.2:1.7:M]", false),
            ("KSP15 0 Ba[0.2:1.25:1.7:M]", false),
        ] {
            let craft = Craft::decode(code).unwrap();
            let report = craft.check();
            let parts = report.instances();
            assert_eq!(parts.len(), 1);
            assert!(parts[0].exposed);
            let spec = parts[0].hardware();
            let (a, b, h) = (
                f64::from(spec.top_width) * 0.5,
                f64::from(spec.bottom_width) * 0.5,
                f64::from(spec.height),
            );
            // Equal axial length for the adapter, equal volume for a tank.
            let m = if adapter {
                (a + b) * 0.5
            } else {
                (0.5 * (a.powi(3) + b.powi(3))).cbrt()
            };
            let station = (m - a) / (b - a);
            let k = spec.conductivity();
            let close = |actual: f64, expected: f64| {
                assert!(
                    (actual - expected).abs() < 1e-9 * expected.abs().max(1.),
                    "{code}: {actual} != {expected}"
                );
            };
            let mut total_area = 0.;
            let frame = Structure::new(&craft, &report);
            for (section, r, s, length, cap) in [
                (ShellSection::Fore, a, m, h * station, a),
                (ShellSection::Aft, m, b, h * (1. - station), b),
            ] {
                let mut heat = Thermal::new(&report, &frame);
                heat.rebuild(&report, &frame, |_| section);
                let store = heat.stacks[0].stores[0];
                let lateral = PI * (r + s) * length.hypot(r - s);
                let area = lateral + PI * (cap * cap + m * m);
                close(store.area, area);
                total_area += store.area;
                let diameter = 2. * r.max(s);
                close(
                    store.conductance[1],
                    k * diameter * diameter / (2. * length),
                );
                close(
                    store.conductance[2],
                    k * diameter * length / (2. * diameter),
                );
                // Empty the tank and heat the section uniformly so that
                // only vacuum radiation can change its temperature.
                heat.deposit(
                    0,
                    0,
                    0.,
                    [(500. - EQUILIBRIUM) * store.dry_capacity / 8.; 8],
                );
                for _ in 0..60 {
                    heat.evolve(0, [0.].into_iter(), 0., &[], 1.);
                }
                let reference = exact_radiation(500., 0., 60., store.dry_capacity / area);
                let error = (heat.cells[0].mean_kelvin() - reference).abs();
                println!(
                    "{code} {section:?} area {area:.6} m², axial {:.6} W/K, cooling error {error:e} K",
                    store.conductance[1]
                );
                assert!(error < 1e-5);
            }
            let whole = Network::bake(parts, None, 0, |_| ShellSection::Whole).stores[0];
            // Lateral surfaces partition exactly, and the cut adds two disks.
            close(total_area - whole.area, 2. * PI * m * m);
        }
    }

    #[test]
    fn torn_cylinder_exposes_the_cut_but_keeps_the_outer_socket_covered() {
        // Keep the old neighbours in the layout to isolate the cut
        // itself from the column-end flags recomputed after detachment.
        let craft = Craft::decode("KSP7 0 BaBaBa").unwrap();
        let report = craft.check();
        let frame = Structure::new(&craft, &report);
        let parts = report.instances();
        let spec = parts[1].hardware();
        let r = 0.5 * f64::from(spec.width);
        let lateral = PI * r * f64::from(spec.height);
        for cut in [ShellSection::Fore, ShellSection::Aft] {
            let stack = Network::bake(parts, Some(&frame), 0, |_| cut);
            assert!((stack.stores[1].area - lateral - PI * r * r).abs() < 1e-10);
        }
    }

    #[test]
    fn torn_fragment_uses_new_slots_for_geometry_and_old_ids_for_heat() {
        let craft = Craft::decode("KSP7 0 BaBaDa 0,90,0,1,0,0,BaBa").unwrap();
        let report = craft.check();
        let frame = Structure::new(&craft, &report);
        let parts = report.instances();
        let mut parent = Thermal::new(&report, &frame);
        for (id, cell) in parent.cells.iter_mut().enumerate() {
            *cell = PartHeat::uniform(310. + id as f64, 0.);
        }
        // Keep the root and the two tanks in the parallel column.
        let mut mask = Slots::all(parts.len());
        mask.remove(1);
        mask.remove(2);
        let component = frame.component(0, &mask);
        let mut kept: Vec<_> = mask.iter().map(|i| parts[i]).collect();
        kept[0].exposed = true;
        let sections = [ShellSection::Whole, ShellSection::Aft, ShellSection::Fore];
        let heat = parent.fragment(&kept, Some(&component), &mask, |i| i, |id| sections[id]);
        let spec = kept[0].hardware();
        let r = 0.5 * f64::from(spec.width);
        let half = PI * r * (f64::from(spec.height) + r);
        for (i, original) in [0, 3, 4].into_iter().enumerate() {
            let store = heat.stacks[0].stores[i];
            assert_eq!(store.id, i);
            assert_eq!(heat.cells[i], parent.cells[original]);
            let expected = if i == 0 { 2. * half } else { half };
            assert!((store.area - expected).abs() < 1e-10);
        }
    }

    #[test]
    fn torn_tapered_adapter_conserves_quadrant_enthalpy() {
        for code in ["KSP15 0 BaIa[1.25:0.2:1.7:M]", "KSP15 0 Ia[0.2:1.25:1.7:M]"] {
            let craft = Craft::decode(code).unwrap();
            let report = craft.check();
            let id = report.instances().len() - 1;
            let spec = report.instances()[id].hardware();
            let old = [310., 370., 490., 550., 330., 390., 510., 570.];
            let frame = Structure::new(&craft, &report);
            let mut fore = Thermal::new(&report, &frame);
            let mut aft = Thermal::new(&report, &frame);
            for heat in [&mut fore, &mut aft] {
                heat.cells[id] = PartHeat {
                    zones: old,
                    kelvin: peak(&old),
                    damage: 0.3,
                };
            }
            let f = ShellSection::Fore.dry_share(spec);
            let a = ShellSection::Aft.dry_share(spec);
            assert!((f + a - 1.).abs() < 1e-12 && (f - 0.5).abs() > 0.01);
            fore.retain_section(id, ShellSection::Fore, spec);
            aft.retain_section(id, ShellSection::Aft, spec);
            for (heat, section, share) in [
                (&mut fore, ShellSection::Fore, f),
                (&mut aft, ShellSection::Aft, a),
            ] {
                heat.rebuild(&report, &frame, |i| {
                    if i == id {
                        section
                    } else {
                        ShellSection::Whole
                    }
                });
                let capacity = heat.stacks[0].stores[id].dry_capacity;
                assert!((capacity / (spec.dry * 850.) - share).abs() < 1e-12);
            }
            let (fore, aft) = (fore.cells[id], aft.cells[id]);
            assert_eq!((fore.damage, aft.damage), (0.3, 0.3));
            for q in [0, 1, 4, 5] {
                let before = (old[q] + old[q | 2]) * 0.5;
                let after = f * (fore.zones[q] + fore.zones[q | 2]) * 0.5
                    + a * (aft.zones[q] + aft.zones[q | 2]) * 0.5;
                assert!((before - after).abs() < 1e-10);
            }
            assert!(
                fore.zones
                    .iter()
                    .chain(&aft.zones)
                    .all(|t| (310.0..=570.0).contains(t))
            );

            let mut equal = spec;
            equal.top_width = equal.bottom_width;
            for section in [ShellSection::Fore, ShellSection::Aft] {
                let mut heat = Thermal::new(&report, &frame);
                heat.cells[id] = PartHeat {
                    zones: old,
                    kelvin: peak(&old),
                    damage: 0.3,
                };
                heat.retain_section(id, section, equal);
                let bit = if section == ShellSection::Fore { 2 } else { 0 };
                assert_eq!(
                    heat.cells[id].zones,
                    std::array::from_fn(|i| old[(i & !2) | bit])
                );
            }
        }
    }

    #[test]
    fn t07_material_diffusion_matches_an_insulated_block() {
        // Heat a single corner of a real tank, remove its external
        // exchange, then compare each cell with the separable solution.
        let craft = Craft::decode("KSP7 0 Ba").unwrap();
        let report = craft.check();
        let mut heat = Thermal::new(&report, &Structure::new(&craft, &report));
        let p = &mut std::sync::Arc::make_mut(&mut heat.stacks)[0].stores[0];
        p.area = 0.;
        let capacity = p.dry_capacity / 8.;
        let tank = report.instances()[0];
        let width = f64::from(tank.width());
        let height = f64::from(tank.height());
        let k = tank.hardware().conductivity();
        let g = [
            k * height / 2.,
            k * width * width / (2. * height),
            k * height / 2.,
        ];
        for (actual, expected) in p.conductance.into_iter().zip(g) {
            assert!((actual - expected).abs() < 1e-9);
        }
        let mut input = [0.; 8];
        input[0] = 200. * capacity;
        heat.deposit(0, 0, 0., input);
        for time in [0.01, 10., 100., 10_000.] {
            let mut test = heat.clone();
            let trial = test.predict(0, [0.].into_iter(), Exposure::air(0., &[]), 0. ..time);
            assert_eq!(test.commit(trial), 0);
            let cell = test.cells[0];
            for (i, actual) in cell.zones.into_iter().enumerate() {
                let mut expected = 200.;
                for (axis, conductance) in g.into_iter().enumerate() {
                    let decay = (-2. * conductance * time / capacity).exp();
                    let sign = if i & (1 << axis) == 0 { 1. } else { -1. };
                    expected *= 0.5 * (1. + sign * decay);
                }
                assert!((actual - EQUILIBRIUM - expected).abs() < 1e-10);
            }
            assert!((cell.mean_kelvin() - EQUILIBRIUM - 25.).abs() < 1e-10);
        }
    }

    #[test]
    fn t07_local_limit_stops_trials_before_the_bulk_reaches_onset() {
        let craft = Craft::decode("KSP7 0 Ba").unwrap();
        let report = craft.check();
        let mut heat = Thermal::new(&report, &Structure::new(&craft, &report));
        let p = &mut std::sync::Arc::make_mut(&mut heat.stacks)[0].stores[0];
        p.dry_capacity = 8.;
        p.area = 0.;
        p.limit = 400.;
        p.conductance = [0.; 3];
        let mut power = [[0.; 8]];
        power[0][5] = 224.;
        let trial =
            |h: &Thermal, end| h.predict(0, [0.].into_iter(), Exposure::air(1., &power), 12. ..end);
        let rejected = trial(&heat, 12.1);
        assert_eq!(rejected.end, 12.1);
        let accepted = trial(&heat, 13.);
        assert!((accepted.end - 12.5).abs() < 1e-9);
        assert_eq!(heat.cells[0], PartHeat::default());
        assert_eq!(heat.commit(accepted), 1);
        let cell = heat.cells[0];
        assert_eq!(cell.damage, 1.);
        assert!((cell.kelvin - 400.).abs() < 1e-6);
        assert!((cell.mean_kelvin() - 302.).abs() < 1e-6);
        assert_eq!(cell.zones[5], cell.kelvin);
        assert_eq!(cell.coldest_kelvin(), EQUILIBRIUM);
    }

    #[test]
    fn t07_hot_spots_radiate_faster_than_equal_bulk_heat() {
        let craft = Craft::decode("KSP7 0 Ba").unwrap();
        let report = craft.check();
        let mut even = Thermal::new(&report, &Structure::new(&craft, &report));
        let mut patch = even.clone();
        let joules = 200. * even.stacks[0].stores[0].dry_capacity;
        even.deposit(0, 0, 0., [joules / 8.; 8]);
        patch.deposit(
            0,
            0,
            0.,
            windward(crate::flight::Vec3::Y).map(|w| w * joules),
        );
        assert_eq!(even.cells[0].mean_kelvin(), patch.cells[0].mean_kelvin());
        for h in [&mut even, &mut patch] {
            h.evolve(0, [0.].into_iter(), 0., &[], 10.);
        }
        assert!(patch.cells[0].mean_kelvin() < even.cells[0].mean_kelvin());
        assert!(patch.cells[0].kelvin > even.cells[0].kelvin);
        assert!(patch.cells[0].coldest_kelvin() > EQUILIBRIUM);
    }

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
        const C: f64 = 10_000.;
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
                            conductance: [0.; 3],
                        }],
                        links: Vec::new(),
                    }]),
                    cells: vec![PartHeat::uniform(initial, 0.)],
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
                        reference = exact_radiation(start, power, time, C);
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
            heat.cells[p.id] = PartHeat::uniform(300., 0.);
        }
        heat.quiet = false;
        let mut now = 0.;
        let mut reached = Vec::new();
        for (end, power) in [(0.4, 20.), (0.6, 0.), (1., 20.)] {
            while now < end {
                let proposal = heat.predict(
                    0,
                    [0.; 3].into_iter(),
                    Exposure::Uniform {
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
        // Isolate two facing halves, each with 100 kJ/K, from the
        // other halves. The fitting uses both materials in series.
        for net in std::sync::Arc::make_mut(&mut heat.stacks) {
            for p in &mut net.stores {
                p.conductance = [0.; 3];
            }
        }
        let link = heat.stacks[1].links[0];
        let conductance = 2. * 150. * 35. / (150. + 35.) * f64::from(Part::Split.spec().width);
        assert_eq!(link.conductance, conductance);
        heat.cells[0] = PartHeat::uniform(400., 0.);
        heat.cells[1] = PartHeat::uniform(300., 0.);
        heat.quiet = false;
        heat.advance(&stages, 0., &[], 10.);
        let [a, b] = heat.cells[..] else {
            unreachable!()
        };
        let expected = 100. * (-2_f64 * conductance * 10. / 100_000.).exp();
        assert!((a.mean_kelvin() + b.mean_kelvin() - 700.).abs() < 1e-10);
        assert!((a.coldest_kelvin() - b.kelvin - expected).abs() < 1e-10);
        for i in 0..8 {
            assert_eq!(a.zones[i] == 400., i & 2 != 0);
            assert_eq!(b.zones[i] == 300., i & 2 == 0);
        }
        stages.pop();
        heat.advance(&stages, 0., &[], 10.);
        assert_eq!(heat.cells, [a, b]);
        // At extreme stiffness the pairs must approach their weighted
        // mean without crossing it or creating heat.
        let mut temperatures = [[400.; 8], [300.; 8]];
        Link {
            conductance: 1e6,
            ..link
        }
        .conduct(&mut temperatures, &[0.5, 0.125], 1.);
        for [i, j] in link.pairs {
            let [a, b] = link.slots;
            for t in [temperatures[a][i as usize], temperatures[b][j as usize]] {
                assert!((t - 320.).abs() < 1e-10);
            }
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
    fn ceramic_shield_survives_and_insulates_a_hot_base() {
        let mut c = Craft::empty();
        c.insert(Part::CupolaCab, 0).unwrap();
        c.insert(Part::HeatShield, 1).unwrap();
        let r = c.check();
        let stages = r.stages().unwrap();
        let mut heat = Thermal::new(&r, &Structure::new(&c, &r));
        heat.advance(&stages, 0., &[0., 180e6], 1.);
        assert!(heat.cells[1].kelvin > 1800.);
        assert!(heat.cells[0].kelvin < EQUILIBRIUM + 1.);
        assert!(!heat.failed().contains(1));
        heat.advance(&stages, 0., &[0., 900e6], 1.);
        assert!(heat.failed().contains(1));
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

#[cfg(test)]
mod performance;
