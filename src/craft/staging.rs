//! Rows are activation events. Part ownership is a separate question:
//! an ignition can change thrust without shedding any hardware or fuel.
use super::routing::Routing;
use super::*;

impl Report {
    /// Initial fuel, oxygen and local propellant mass of one copy on its installed circuit.
    pub fn loaded_amounts(&self, index: usize) -> Option<[f64; 3]> {
        let slot = self.instances().iter().position(|v| v.index == index)?;
        Some(self.routing.pad_amounts(slot))
    }

    /// Re-evaluate the intact design at a fixed ambient pressure, in atm.
    /// Leave the source report and its propellant inventory untouched.
    pub fn at_pressure(&self, pressure_atm: f64) -> Self {
        let mut report = self.clone();
        let atm = pressure_atm.max(0.);
        if atm == report.routing.pressure_atm {
            return report;
        }
        report.routing.pressure_atm = atm;
        if report.routing.turbines {
            report.routing.inlet_air = Some(super::routing::InletAir::still(atm));
        }
        let groups = std::sync::Arc::make_mut(&mut report.groups);
        let dvs = report.routing.forecast(groups.len(), atm);
        report.dv = dvs.iter().sum();
        for (row, group) in groups.iter_mut().chain(report.pad.iter_mut()).enumerate() {
            let stage = &mut group.stage;
            report.routing.update(row, stage);
            group.dv = dvs.get(row).copied().unwrap_or_default();
            group.twr =
                stage.available_thrust() * stage.axis.y / ((stage.dry + stage.fuel) * EARTH_G);
        }
        report
    }
}

impl Craft {
    // Each linked group contributes one logical action, with a rail
    // immediately before the stack it releases.
    fn stage_entries(&self) -> impl Iterator<Item = (Part, Option<u8>)> {
        let entry = |p: &Piece| (p.part, p.stage);
        self.stack
            .iter()
            .map(entry)
            .chain(self.rings.iter().flat_map(move |ring| {
                ring.rail
                    .map(|part| (part, ring.rail_stage))
                    .into_iter()
                    .chain(ring.stack.iter().map(entry))
            }))
    }

    /// Row zero fires last. Infer rows from attachment points for an untouched
    /// design and for new hardware in a previously edited sequence.
    pub fn stage_rows(&self) -> Vec<Vec<usize>> {
        // First propagate the central host down each branch. Parents
        // precede their children, so even deeply nested rails cost one
        // lookup each. Reuse the same slots for the inferred rows below.
        let mut inferred = Vec::with_capacity(self.logical_len());
        inferred.extend(0..self.stack.len());
        let mut drops = vec![false; self.stack.len()];
        for ring in &self.rings {
            let host = inferred[ring.host];
            drops[host] |= ring.drops();
            inferred.resize(inferred.len() + ring.len(), host);
        }
        // Reserve the final activation for recovery on a fresh design.
        let (mut recovery, mut charge, mut pulse) = (false, false, false);
        for (part, _) in self.stage_entries() {
            let spec = part.spec();
            recovery |= spec.chute_area > 0.;
            charge |= spec.burst_energy > 0.;
            pulse |= spec.beam_energy > 0.;
        }
        let mut next = usize::from(recovery) + usize::from(charge) + usize::from(pulse);
        let mut start = 0;
        for end in 1..=self.stack.len() {
            if end < self.stack.len() && !self.stack[end].part.separator() {
                continue;
            }
            let section = start..end;
            let ignition = next + usize::from(drops[section.clone()].contains(&true));
            inferred[section].fill(ignition);
            if self.stack[start].part.separator() {
                // Open the previous section and ignite it on the same keypress.
                inferred[start] = next.saturating_sub(1);
            }
            next = ignition + 1;
            start = end;
        }
        // Every host precedes its children. Pass its ignition row along
        // the branch, even through several outboard tanks or boosters.
        let mut first = self.stack.len();
        for ring in &self.rings {
            let ignition = inferred[ring.host];
            inferred[first..first + ring.len()].fill(ignition);
            if ring.rail.is_some() {
                inferred[first] = ignition.saturating_sub(1);
            }
            first += ring.len();
        }
        // Put jettison on its own keypress immediately after ignition.
        // Never let an inferred action release the shell on the pad.
        let shell = self
            .stack
            .iter()
            .position(|p| p.config.fairing.is_some_and(|f| f.staged));
        if !self.custom_staging() && shell.is_some() && next < MAX_STAGES {
            for stage in &mut inferred {
                if *stage == next - 1 {
                    *stage += 1;
                }
            }
            next += 1;
        }
        let count = if self.custom_staging() {
            usize::from(self.stage_count)
        } else {
            next
        };
        let mut rows = vec![Vec::new(); count];
        for (index, (part, stage)) in self.stage_entries().enumerate() {
            if part == Part::Fairing && Some(index) != shell {
                continue;
            }
            if part.stageable() {
                let spec = part.spec();
                let default = if part == Part::Fairing {
                    count.saturating_sub(2)
                } else if spec.chute_area > 0. {
                    0
                } else if spec.burst_energy > 0. {
                    usize::from(recovery)
                } else if spec.beam_energy > 0. {
                    usize::from(recovery) + usize::from(charge)
                } else {
                    inferred[index]
                };
                let row = stage.map_or(default, usize::from);
                rows[row.min(count - 1)].push(index);
            }
        }
        rows
    }

    pub fn check(&self) -> Report {
        let mut report = Report::default();
        if self.is_empty() {
            return report;
        }
        let rows = self.stage_rows();
        let mut event = vec![0; self.logical_len()];
        for (row, actions) in rows.iter().enumerate() {
            for &index in actions {
                event[index] = row;
            }
        }
        // A layer is the last row on which an attached part is present.
        // Layer 0 survives the entire sequence. An upstream cut wins over
        // any later actions on an already discarded branch.
        let mut layer = vec![0; event.len()];
        for i in 1..self.stack.len() {
            layer[i] = layer[i - 1];
            if self.stack[i].part.separator() {
                layer[i] = layer[i].max(event[i] + 1);
            }
        }
        let mut first = self.stack.len();
        for ring in &self.rings {
            let release = if ring.rail.is_some() {
                event[first] + 1
            } else {
                0
            };
            let cut = layer[ring.host].max(release);
            layer[first..first + ring.len()].fill(cut);
            first += ring.len();
        }

        let geometry = self.layout();
        report.tank_welds = self.tank_welds(&geometry);
        report.routing = Routing::new(self, &geometry, &layer, &event, &report.tank_welds);
        let n = rows.len();
        let groups = std::sync::Arc::get_mut(&mut report.groups).unwrap();
        groups.reserve(n);
        // If the first activation includes a cut, the pad still needs the
        // complete vehicle. Never add a synthetic keypress to the sequence.
        let base = self.stack.iter().position(|p| p.config.fairing.is_some());
        let deploy = base
            .filter(|&i| self.stack[i].config.fairing.unwrap().staged)
            .map(|i| (i, event[i]));
        let pad = (layer.contains(&n) || deploy.is_some_and(|(_, r)| r + 1 == n)).then(Vec::new);
        for (row, actions) in rows.into_iter().chain(pad).enumerate() {
            let mut parts = Vec::new();
            let mut count = 0;
            let mut stack_cut = false;
            for (i, &at) in layer.iter().enumerate() {
                if at == row {
                    parts.push(i);
                    stack_cut |= i < self.stack.len();
                }
            }
            let tail = layer[..self.stack.len()].partition_point(|&at| at <= row) - 1;
            let mut instances = Vec::with_capacity(geometry.len());
            for (slot, mut v) in geometry
                .iter()
                .copied()
                .enumerate()
                .filter(|(_, v)| layer[v.index] <= row)
            {
                if layer[v.index] == row {
                    count += 1;
                    report.mass += v.dry() + report.routing.pad_amounts(slot).iter().sum::<f64>();
                    let (top, bottom) = v.depth_bounds();
                    report.size.axial = report.size.axial.max(bottom);
                    report.size.overhang = report.size.overhang.max(-top);
                }
                if let Some((base, at)) = deploy
                    && v.index == base
                    && row <= at
                {
                    v.fairing = None;
                }
                if v.column == 0 {
                    v.exposed = v.part.exposed_at(v.index, tail + 1);
                }
                instances.push(v);
            }
            let mut stage =
                Stage::new(!stack_cut && count > 0, !self.custom_staging() && stack_cut);
            report.routing.update(row, &mut stage);
            stage.capacity = stage.fuel;
            for (v, &output) in instances.iter_mut().zip(&stage.outputs) {
                v.firing = output > 0.;
            }
            let mut size = report.size;
            if let Some(v) = base.and_then(|i| instances.get(i))
                && let Some(f) = v.fairing
            {
                size.overhang = size.overhang.max(v.point([0., f.height(), 0.])[1]);
            }
            let group = Group {
                actions,
                size,
                parts,
                count,
                instances,
                dv: 0.,
                twr: stage.available_thrust() * stage.axis.y
                    / (if deploy.is_some() {
                        stage.dry + stage.fuel
                    } else {
                        report.mass
                    } * EARTH_G),
                stage,
            };
            if row == n {
                report.pad = Some(group);
            } else {
                groups.push(group);
            }
        }

        report.size = report.pad.as_ref().or_else(|| groups.last()).unwrap().size;
        for (group, dv) in groups.iter_mut().zip(report.routing.forecast(n, 0.)) {
            group.dv = dv;
            report.dv += dv;
        }
        report
    }
}

#[cfg(test)]
mod tests {
    use super::routing::rated_flow;
    use super::*;
    use crate::flight::Flight;

    fn wet(parts: &[Part]) -> f64 {
        parts.iter().map(|p| p.spec().dry + p.spec().fuel).sum()
    }

    #[test]
    fn kestrel_fins_are_editable_and_follow_their_hosts_at_booster_cutoff() {
        let mut craft = Craft::default();
        assert_eq!(craft.stage_rows(), [vec![3, 4], vec![8], vec![7, 9]]);
        let stack = wet(&[Capsule, Tank, Gear, Engine, Split, Adapter, Core, Main]);
        let sides = 2. * wet(&[SpringRail, Booster, Fin]) + 4. * SteeringFin.spec().dry;
        let report = craft.check();
        assert_eq!(report.mass, stack + sides);
        assert_eq!(craft.config(9).unwrap().limit, 80);
        assert_eq!(
            report.groups[2].stage.thrust,
            Main.spec().thrust + 2. * 0.8 * Booster.spec().thrust
        );
        for (index, preset) in [(10, SteeringFin), (11, Fin)] {
            assert_eq!(craft.part(index), Some(Part::Wing));
            assert_eq!(craft.config(index).unwrap().wing.unwrap().preset, preset);
        }
        let bare = craft.removed(11).unwrap().removed(10).unwrap();
        assert_eq!(bare.count(), craft.count() - 6);
        assert_eq!(bare.stage_rows(), craft.stage_rows());

        // Shorten the solid burn so the pilot reaches the first cut in two seconds.
        let mut solid = craft.config(9).unwrap();
        solid.fuel = 1;
        craft.set_config(9, solid).unwrap();
        let mut flight = Flight::try_new(&craft).unwrap();
        flight.set_autopilot(true);
        flight.launch();
        flight.step(2.);
        assert_eq!(flight.stages().len(), 2);
        assert!(flight.under_thrust());
        assert_eq!(flight.collision_count, 0);
        assert_eq!(flight.leak_rate(0, 6), 0.);
        assert_eq!(flight.debris().len(), 2);
        for side in flight.debris() {
            let parts = side.instances();
            assert_eq!(parts.len(), 3);
            assert!(parts[0].part.rail() && parts[0].part.spec().ejection_energy > 0.);
            assert_eq!([parts[1].part, parts[2].part], [Booster, Part::Wing]);
            assert_eq!(parts[2].wing.unwrap().preset, Fin);
            assert_eq!(side.propellants(1), Some([0.; 3]));
        }
        let core = &flight.display_group().instances;
        assert_eq!(core.iter().filter(|v| v.movable_panel()).count(), 4);
        assert!(core.iter().all(|v| v.wing.is_none_or(|w| w.preset != Fin)));
    }

    #[test]
    fn nested_rails_infer_ignition_and_drop_in_their_host_section() {
        let mut craft = Craft::empty();
        for p in [Tank, Engine, Split, Core, Main] {
            craft.insert(p, craft.stack_len()).unwrap();
        }
        let side = craft.attach(Tank, 3, 0, 0, 2).unwrap();
        let rail = craft.attach(Radial, side, 0, 0, 2).unwrap();
        let motor = craft.mount(Booster, rail).unwrap();
        assert_eq!(craft.stage_rows(), [vec![1, 2], vec![rail], vec![4, motor]]);
        let report = craft.check();
        assert_eq!(report.groups[0].instances.len(), 2);
        assert_eq!(report.groups[1].instances.len(), 7);
        assert_eq!(report.groups[2].instances.len(), 11);
        let mut flight = Flight::try_new(&craft).unwrap();
        flight.launch();
        assert!(flight.stage());
        assert_eq!(
            flight.stages()[1].thrust,
            Main.spec().thrust_at_pressure(flight.pressure_atm())
        );
        assert!(flight.stage());
        assert_eq!(
            flight.stages()[0].thrust,
            Engine.spec().thrust_at_pressure(flight.pressure_atm())
        );
    }

    #[test]
    fn nested_release_and_special_rows_survive_pauses_and_new_hardware() {
        // The two linked boosters hang off the lower core through two
        // tanks. The recovery, pulse and charge are attached out of order.
        let craft = Craft::decode(
            "KSP7 0 BaDaEaFaHa 3,0,0,2,0,0,Ba 5,0,0,2,0,0,Ba 6,0,0,2,1,0,Ga \
             0,90,0,2,0,0,Ua 3,90,0,2,0,0,Za 3,90,100,2,0,0,Xa",
        )
        .unwrap();
        let mut original = vec![vec![9], vec![11], vec![10], vec![1, 2], vec![7], vec![4, 8]];
        assert_eq!(craft.stage_rows(), original);
        let mut edited = craft.insert_stage(4).unwrap().assign_stage(10, 3).unwrap();
        let extra = edited.attach(Part::SideChute, 0, 0, 0, 2).unwrap();
        original[0].push(extra);
        assert_eq!(
            edited.stage_rows(),
            [
                vec![9, extra],
                vec![11],
                vec![],
                vec![1, 2, 10],
                vec![],
                vec![7],
                vec![4, 8]
            ]
        );
        assert_eq!(edited.auto_staging().stage_rows(), original);
    }

    #[test]
    fn separate_radial_pairs_keep_their_own_hardware_and_fuel() {
        let mut craft = Craft::empty();
        craft.insert(Core, 0).unwrap();
        craft.insert(Main, 1).unwrap();
        let first = craft.attach(Radial, 0, 0, 0, 2).unwrap();
        let a = craft.mount(Booster, first).unwrap();
        let second = craft.attach(Radial, 0, 90, 0, 2).unwrap();
        let b = craft.mount(Booster, second).unwrap();
        assert_eq!(craft.stage_rows(), [vec![first, second], vec![1, a, b]]);
        let craft = craft
            .insert_stage(1)
            .unwrap()
            .assign_stage(first, 1)
            .unwrap();
        assert_eq!(
            craft.stage_rows(),
            [vec![second], vec![first], vec![1, a, b]]
        );
        let report = craft.check();
        let mid = &report.groups[1];
        assert!(mid.instances.iter().all(|v| ![first, a].contains(&v.index)));
        assert_eq!(
            mid.instances
                .iter()
                .filter(|v| v.index == b && v.firing)
                .count(),
            2
        );
        let mut f = Flight::try_new(&craft).unwrap();
        let dry = Core.spec().dry + Main.spec().dry;
        let side = Radial.spec().dry + Booster.spec().dry;
        assert_eq!(f.mass(), wet(&[Core, Main]) + 4. * wet(&[Radial, Booster]));
        f.launch();
        let thrust = |f: &Flight, n: f64| {
            Main.spec().thrust_at_pressure(f.pressure_atm())
                + n * Booster.spec().thrust_at_pressure(f.pressure_atm())
        };
        assert!((f.stages()[2].thrust - thrust(&f, 4.)).abs() < 1e-7);
        let core = |t: f64| Core.spec().fuel - t * rated_flow(Main);
        let motor = |t: f64| Booster.spec().fuel - t * rated_flow(Booster);
        f.step(12.);
        for slot in [3, 5, 7, 9] {
            assert!((f.propellants(slot).unwrap()[2] - motor(12.)).abs() < 1e-8);
        }
        assert!((f.mass() - (dry + 4. * side + core(12.) + 4. * motor(12.))).abs() < 1e-7);
        assert!(f.stage());
        assert_eq!(f.throttle, 1.);
        assert!((f.mass() - (dry + 2. * side + core(12.) + 2. * motor(12.))).abs() < 1e-7);
        assert!((f.stages()[1].thrust - thrust(&f, 2.)).abs() < 1e-7);
        // A released rail can graze the core. Account for its leak
        // separately from both the burn and the staged inventory.
        let mut vented = 0.;
        for tick in 1..=18 * 60 {
            let start = f.time;
            let rate = f.leak_rate(0, 0);
            f.step_to(12. + f64::from(tick) / 60.);
            vented += rate * (f.time - start);
        }
        assert_eq!(f.time, 30.);
        for slot in [3, 5] {
            assert!((f.propellants(slot).unwrap()[2] - motor(30.)).abs() < 1e-8);
        }
        assert!(f.stage());
        assert_eq!(f.throttle, 1.);
        assert!((f.mass() - (dry + core(30.) - vented)).abs() < 1e-7);
        assert!((f.stages()[0].fuel - (core(30.) - vented)).abs() < 1e-7);
        assert_eq!(f.stages()[0].thrust, thrust(&f, 0.));
    }

    #[test]
    fn ignition_and_empty_events_never_refill_or_double_count_the_same_tanks() {
        let demo = Craft::direct_boosters();
        let craft = demo
            .insert_stage(2)
            .unwrap()
            .assign_stage(7, 2)
            .unwrap()
            .insert_stage(2)
            .unwrap();
        let report = craft.check();
        assert_eq!(craft.stage_rows(), [vec![3, 4], vec![8], vec![], vec![7]]);
        assert_eq!(report.groups[2].dv, 0.);
        let core_fuel = Core.spec().fuel;
        let charge = 2. * Booster.spec().fuel;
        assert!((report.groups[3].stage.fuel - core_fuel).abs() < 1e-9);
        assert!((report.groups[1].stage.fuel - core_fuel - charge).abs() < 1e-9);
        // The core has higher vacuum Isp. Burning it first leaves
        // the less efficient solids to accelerate the lighter stack.
        let dry = report.mass - core_fuel - charge;
        let delayed = Main.spec().isp * G0 * (report.mass / (dry + charge)).ln()
            + Booster.spec().isp * G0 * ((dry + charge) / dry).ln()
            + report.groups[0].dv;
        assert!((report.dv - delayed).abs() < 1e-9);
        assert!(demo.check().dv > delayed);
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        f.step(1.);
        let before = (f.mass(), f.propellants(6), f.propellants(8), f.delta_v());
        assert!(f.fuel_fraction() < 1.);
        let atm = f.pressure_atm();
        let core = Main.spec().thrust_at_pressure(atm);
        // Empty rows do not change the forecast. Lighting the solids
        // early does at sea level, where their Isp differs from the core.
        let all = core + 2. * Booster.spec().thrust_at_pressure(atm);
        let solid_flow = 2. * rated_flow(Booster);
        let mixed_flow = rated_flow(Main) + solid_flow;
        let burnout = before.0 - charge * mixed_flow / solid_flow;
        let simultaneous = all / mixed_flow * (before.0 / burnout).ln()
            + Main.spec().isp_at_pressure(atm) * G0 * (burnout / dry).ln()
            + report.at_pressure(atm).groups[0].dv;
        assert!(simultaneous > before.3);
        for (thrust, dv) in [(core, before.3), (all, simultaneous)] {
            assert!(f.stage());
            assert!((f.stages().last().unwrap().thrust - thrust).abs() < 1e-7);
            assert_eq!(f.throttle, 1.);
            assert_eq!(
                (before.0, before.1, before.2),
                (f.mass(), f.propellants(6), f.propellants(8))
            );
            assert!((f.delta_v() - dv).abs() < 1e-8);
        }
        assert!(f.stage());
        assert_eq!(f.mass(), wet(&[Capsule, Tank, Gear, Engine]));
        assert_eq!(f.throttle, 1.);
        assert_eq!(
            f.stages()[0].thrust,
            Engine.spec().thrust_at_pressure(f.pressure_atm())
        );
    }

    #[test]
    fn unpowered_first_rows_wait_on_the_pad_and_keep_launch_throttle() {
        let craft = Craft::default()
            .insert_stage(3)
            .unwrap()
            .insert_stage(3)
            .unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        let pad_mass = f.mass();
        f.set_autopilot(true);
        f.launch();
        for count in [5, 4] {
            f.step(1.);
            assert!(f.grounded() && !f.autopilot);
            assert_eq!(f.mass(), pad_mass);
            assert_eq!(f.stages().len(), count);
            assert!(f.stage());
        }
        f.step(1.);
        assert!(!f.grounded());
        assert!(f.mass() < pad_mass);
    }

    #[test]
    fn first_row_cut_happens_on_launch_and_discarded_engines_cannot_fire() {
        // Use a sea-level motor on the upper stage so it can lift off alone.
        let craft = Craft::decode("KSP7 0 AaBaCaHaEaIaFaHa 6,90,115,2,d,0,Ga")
            .unwrap()
            .assign_stage(4, 2)
            .unwrap();
        let upper = wet(&[Capsule, Tank, Gear, Main]);
        let report = craft.check();
        assert_eq!(report.instances().len(), craft.count());
        assert_eq!(report.groups[2].instances.len(), 4);
        assert_eq!(report.groups[2].stage.thrust, 0.);
        let mut f = Flight::try_new(&craft).unwrap();
        assert_eq!(f.mass(), report.mass);
        f.launch();
        f.step(1.);
        assert!(f.grounded());
        assert_eq!(f.mass(), upper);
        // The radial release row is inert after the early stack cut.
        assert!(f.stage());
        assert!(!f.under_thrust());
        assert_eq!(f.mass(), upper);
        assert!(f.stage());
        f.step(1.);
        assert!(f.mass() < upper);
        assert!(!f.grounded());
    }
}
