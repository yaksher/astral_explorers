//! The mounting ring survives deployment. Cache one release pose so drawing
//! and replay can recover the short-lived shell pieces without a fleet of
//! new vessels or additional per-tick integration work.
use super::*;
use crate::craft::{Fairing, Instance};

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct FairingRelease {
    pub shell: Fairing,
    pub time: f64,
    body: Body,
    origin: Vec3,
    velocity: Vec3,
    gravity: Vec3,
    wind: Vec3,
    braking: f64,
    spin: Vec3,
    basis: rotation::Basis,
}

impl FairingRelease {
    pub fn pieces(&self) -> u8 {
        self.shell.pieces()
    }
    /// Resolve in the frame of the original planet. The first seconds of
    /// drift use constant local gravity and quadratic drag at release density.
    /// The opposed radial spring impulses sum to zero for each band.
    pub fn pose(&self, piece: u8, time: f64) -> (Vec3, [Vec3; 3]) {
        let f = self.shell;
        let t = (time - self.time).max(0.);
        let azimuth = TAU * (f64::from(piece % f.sides) + 0.5) / f64::from(f.sides);
        let (s, c) = azimuth.sin_cos();
        let outward = self.basis.world(Vec3::new(s, 0., c));
        let nose = piece >= f.sides;
        let height = if f.clamshell {
            f.height() * 0.42
        } else if nose {
            f.barrel() + 0.375 * f.nose()
        } else {
            f.barrel() * 0.5
        };
        let pivot = self.basis.nose * f64::from(height);
        let impulse = 0.8 + f64::from(f.ejection) * 0.084;
        let speed = impulse * if nose { 1.35 } else { 1. };
        let tumble = self.basis.nose.cross(outward) * (speed / (2. + f64::from(height)));
        let basis = self.basis.turn((self.spin + tumble) * t);
        let drift = if self.braking > 0. {
            (self.braking * t).ln_1p() / self.braking - t
        } else {
            0.
        };
        let offset = self.origin
            + pivot
            + (self.velocity + self.spin.cross(pivot) + outward * speed) * t
            + self.gravity * (0.5 * t * t)
            + self.wind * drift
            - basis.nose * f64::from(height);
        (
            self.body.position(time) + offset,
            [basis.right, basis.nose, basis.right.cross(basis.nose)],
        )
    }
}

impl Flight {
    pub fn has_fairing(&self) -> bool {
        self.airframe.has_shell(self.stages.len() - 1)
    }

    pub fn fairing_release(&self) -> Option<&FairingRelease> {
        self.fairing_release
            .as_deref()
            .filter(|e| self.time - e.time < 12.)
    }

    pub(super) fn stages_fairing(&self, row: usize) -> bool {
        self.group(row + 1).instances.iter().any(|v| {
            v.fairing.is_some_and(|f| f.staged) && self.group(row).actions.contains(&v.index)
        })
    }

    pub(super) fn blocks_payload_cut(&self, row: usize) -> bool {
        self.has_fairing() && !self.airframe.has_shell(row) && !self.stages_fairing(row)
    }

    pub(super) fn activate_fairing(&mut self, row: usize) {
        let Some((slot, &base)) =
            self.display_group()
                .instances
                .iter()
                .enumerate()
                .find(|(_, v)| {
                    v.fairing.is_some_and(|f| f.staged)
                        && self.group(row).actions.contains(&v.index)
                })
        else {
            return;
        };
        self.record_release(slot, base);
        let id = self.hardware_id(slot);
        if self.status != Status::Pad {
            self.structure.shift_shell_origin(id, base);
        }
        self.layout.routing.release_shell(id);
        self.layout.routing.set_dry_mass(id, base.part.spec().dry);
        // If the same row cuts off the carrier, the detached stage must
        // inherit the bare ring, not a second copy of the released shell.
        if !self
            .group(row)
            .instances
            .iter()
            .any(|v| v.index == base.index)
        {
            let source = if self.status == Status::Pad {
                self.layout.pad.as_mut().unwrap()
            } else {
                &mut std::sync::Arc::make_mut(&mut self.layout.groups)[row + 1]
            };
            source.instances[slot].fairing = None;
        }
    }

    fn record_release(&mut self, slot: usize, base: Instance) {
        let shell = base.fairing.unwrap();
        let to_vec = |[x, y, z]: [f32; 3]| Vec3::new(x.into(), y.into(), z.into());
        let (center, spin) = self.center_and_spin();
        let pose = self
            .geometry(self.airframe.properties(&self.stages))
            .0
            .pose(slot);
        let hull = self.attitude.basis;
        let arm = hull.world(pose.point(to_vec(base.point([0.; 3]))) - center);
        let direction = |v| {
            hull.world(pose.direction(to_vec(base.direction(v))))
                .normalized()
        };
        let planet = self.body.center(self.time);
        let origin = (self.pos - planet.r) + arm;
        let spin = hull.world(spin);
        let velocity = self.vel - planet.v + spin.cross(arm);
        let wind = velocity - self.body.surface_velocity(origin);
        let radius = origin.len();
        let rho = air_density(self.body, radius - self.body.radius());
        self.fairing_release = Some(Box::new(FairingRelease {
            shell,
            time: self.time,
            body: self.body,
            origin,
            velocity,
            spin,
            basis: rotation::Basis {
                right: direction([1., 0., 0.]),
                nose: direction([0., 1., 0.]),
            },
            gravity: origin * (-self.body.mu() / radius.powi(3)),
            wind,
            braking: 0.5 * rho * wind.len() * 0.25 * shell.skin_area() / shell.shell_mass(),
        }));
    }

    /// Manual override is independent of activation order.
    pub fn jettison_fairing(&mut self) -> bool {
        if self.status != Status::Flying || self.docked() || !self.has_control() {
            return false;
        }
        let Some(slot) = self
            .display_group()
            .instances
            .iter()
            .position(|p| p.fairing.is_some())
        else {
            return false;
        };
        self.shed_shell(slot);
        true
    }

    // A destroyed shell and a commanded release leave the same hardware.
    // Open all remaining rows before pruning a spent jettison-only row.
    pub(super) fn shed_shell(&mut self, slot: usize) {
        let base = self.display_group().instances[slot];
        let old = self.ground.hulls[self.physical_row()].load_center(slot);
        let id = self.hardware_id(slot);
        let shell = base.fairing.unwrap();
        let before = self.airframe.properties(&self.stages);
        self.record_release(slot, base);
        let ring = Instance {
            fairing: None,
            ..base
        };
        let groups = std::sync::Arc::make_mut(&mut self.layout.groups);
        for (row, g) in groups.iter_mut().take(self.stages.len()).enumerate() {
            g.actions.retain(|&i| i != base.index);
            if let Some(v) = g.instances.iter_mut().find(|v| v.index == base.index)
                && v.fairing.take().is_some()
            {
                self.airframe.uncover(row, &g.instances);
                // Scheduled rows already have the open hull.
                let mut hull = contact::Hull::linked(&g.instances, &self.structure, row);
                hull.apply_wear(&self.ground.loss, &self.ground.crush);
                self.ground.hulls[row] = hull;
                g.size.overhang = g
                    .instances
                    .iter()
                    .map(|v| -v.depth_bounds().0)
                    .fold(0., f32::max);
                g.stage.dry -= shell.shell_mass();
            }
        }
        self.layout.routing.release_shell(id);
        self.structure.shift_shell_origin(id, base);
        self.structure.release_shell(id, ring);
        self.thermal.release_shell(id, shell);
        self.update_dry_mass(id, ring.dry());
        self.prune_stages();
        self.update_geometry();
        self.stress = self.structure.retained(&self.stages);
        if self.ground.transmitting {
            // Bulk motion already includes the strike. Move the internal
            // couple to the ring centre and leave it only the ring's mass
            // share of the impulse and energy still travelling in the skin.
            let new = self.ground.hulls[self.physical_row()].load_center(slot);
            let pulse = &mut self.ground.pending[slot];
            let share = ring.dry() / base.dry();
            pulse.torque = (pulse.torque + (old - new).cross(pulse.force)) * share;
            self.stress.pulse_loss += pulse.vent(share);
        }
        let after = self.airframe.properties(&self.stages);
        let shift = after.center - before.center;
        self.pos = self.pos + self.attitude.basis.world(shift);
        self.vel = self.vel
            + self
                .attitude
                .basis
                .world(self.attitude.omega(before.inertia).cross(shift));
        self.attitude.retain_rate(before.inertia, after.inertia);
        self.topology += 1;
        self.refresh_pressure();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flight::wind::{Tunnel, Wind};

    fn craft() -> Craft {
        Craft::decode(include_str!("../examples/payload-fairing.craft")).unwrap()
    }

    #[test]
    fn a_destroyed_fairing_sheds_its_panels_and_only_loads_the_ring_once() {
        let mut f = Flight::try_new(&craft()).unwrap();
        f.orbit_test();
        let slot = 4;
        let base = f.display_group().instances[slot];
        let shell = base.fairing.unwrap();
        let mass = f.mass();
        let old = f.ground.hulls[f.physical_row()].load_center(slot);
        let pulse = Impact {
            force: Vec3::Z * 100.,
            torque: Vec3::X * 10.,
            joules: 1_000.,
        };
        f.ground.transmitting = true;
        f.ground.pending[slot] = pulse;
        let hit = |work| contact::Blow {
            body: 0,
            slot,
            row: 0,
            spin_cost: 0.,
            fin: None,
            arm: Vec3::ZERO,
            normal: Vec3::Y,
            push: 100.,
            wear: (work, work),
            normal_work: work,
            joules: work,
        };
        let mut trial = contact::FoldTrial::default();
        let work = base.hardware().impact;
        f.receive_blows(&mut [hit(work / 2.)], &mut trial);
        assert!(f.has_fairing());
        assert!(f.fairing_release().is_none());
        // A mechanical failure also opens a shell without pilot input.
        f.status = Status::Crashed;
        assert!(!f.jettison_fairing());
        f.receive_blows(&mut [hit(work)], &mut trial);
        assert_eq!(f.impact_damage()[slot], 100);
        assert_eq!(f.fairing_release().unwrap().pieces(), shell.pieces());
        assert!(!f.has_fairing());
        let ring = f.display_group().instances[slot];
        assert_eq!(ring.part, Part::Fairing);
        assert!(ring.fairing.is_none());
        assert!((mass - f.mass() - shell.shell_mass()).abs() < 1e-8);
        let share = ring.dry() / base.dry();
        let kept = f.ground.pending[slot];
        let new = f.ground.hulls[f.physical_row()].load_center(slot);
        assert_eq!(kept.force, pulse.force * share);
        let original = old.cross(pulse.force) + pulse.torque;
        let remaining = new.cross(kept.force) + kept.torque;
        assert!((remaining - original * share).len() < 1e-10);
        assert!((kept.joules + f.stress.pulse_loss - pulse.joules).abs() < 1e-10);
        let after = f.mass();
        f.receive_blows(&mut [hit(work)], &mut trial);
        assert_eq!(f.mass(), after);
    }

    #[test]
    fn saturn_spacer_clears_the_curved_shoulder() {
        let craft = Craft::lunar();
        let report = craft.check();
        let base = report
            .instances()
            .iter()
            .position(|p| p.part == Part::Fairing)
            .unwrap();
        let shell = report.instances()[base].fairing.unwrap();
        let shoulder = shell.collar();
        assert!(shoulder > 3. && shoulder < shell.barrel());
        assert_eq!(shell.slope_at(0.), 0.);
        assert_eq!(shell.slope_at(shoulder), 0.);
        assert_eq!(shell.slope_at(shell.barrel()), 0.);
        let mut previous = (0., shell.radius_at(0.));
        for (y, r) in shell.profile().skip(1).take_while(|&(y, _)| y <= shoulder) {
            let slope = (r - previous.1) / (y - previous.0);
            assert!((0.0..0.5).contains(&slope));
            previous = (y, r);
        }
        assert_eq!(previous, (shoulder, shell.radius()));
        assert!(report.fairing_clearance().is_ok());
        let short = craft.removed(report.instances()[base - 1].index).unwrap();
        assert!(short.check().fairing_clearance().is_err());
    }

    #[test]
    fn saturn_fairing_shields_eagle_until_the_s_ic_cut() {
        let craft = Craft::lunar();
        let report = craft.check();
        let parts = report.instances();
        let base = parts.iter().position(|p| p.part == Part::Fairing).unwrap();
        let shell = parts[base].fairing.unwrap();
        assert_eq!(parts[base - 2].part, Part::LunarCollar);
        assert_eq!(parts[base - 1].part, Part::LunarTaper);
        let diameter = parts[base - 1].width();
        assert_eq!(2. * shell.radius_at(0.), diameter);
        assert_eq!(parts[base].hardware().top_width, diameter);
        assert_eq!(parts[base + 1].hardware().top_width, diameter);
        let mut wind = Tunnel::new(&report).unwrap();
        let flow = Wind {
            mach: 2.,
            incidence: 5_f64.to_radians(),
            ..Wind::default()
        };
        wind.sample(3, flow).unwrap();
        for site in wind.sites().take(base) {
            assert_eq!((site.force, site.watts), (Vec3::ZERO, 0.));
        }
        assert!(wind.sites().nth(base).unwrap().force.len() > 0.);
        wind.sample(2, flow).unwrap();
        assert!(wind.sites().next().unwrap().force.len() > 0.);

        let mut flight = Flight::try_new(&craft).unwrap();
        flight.orbit_test();
        assert!(flight.has_fairing());
        let mass = flight.part_supply(base).unwrap().mass;
        assert!(flight.stage());
        assert_eq!(flight.stages().len(), 3);
        assert!(
            flight.debris()[0]
                .instances()
                .iter()
                .any(|p| p.part == Part::SIC)
        );
        assert_eq!(flight.fairing_release().unwrap().pieces(), 4);
        assert!(!flight.has_fairing());
        let ring = flight.display_group().instances[base];
        assert_eq!(ring.width(), diameter);
        assert_eq!(flight.part_supply(base).unwrap().mass, ring.dry());
        assert!((mass - ring.dry() - shell.shell_mass()).abs() < 1e-8);
        assert!(flight.stage() && flight.stage());
        assert_eq!(
            flight.display_group().instances.last().unwrap().part,
            Part::LMDPS
        );
        assert!(
            flight.debris().iter().flat_map(|d| d.instances()).any(|p| {
                p.part == Part::Fairing && p.fairing.is_none() && p.width() == diameter
            })
        );
    }

    #[test]
    fn fairing_clearance_includes_folded_footpads_above_the_gear_ring() {
        let mut craft = Craft::empty();
        for part in [Part::EagleLandingGear, Part::Core, Part::Fairing] {
            craft.insert(part, craft.stack_len()).unwrap();
        }
        let mut config = craft.config(2).unwrap();
        // A 6 m barrel covers both the 4.27 m ring and its bearings, but
        // the folded shoes project farther out. They also need headroom.
        for (diameter, barrel, fits) in [(600, 900, false), (640, 600, false), (640, 900, true)] {
            let f = config.fairing.as_mut().unwrap();
            f.diameter_cm = diameter;
            f.barrel_cm = barrel;
            craft.set_config(2, config).unwrap();
            assert_eq!(craft.check().fairing_clearance().is_ok(), fits);
        }
    }

    #[test]
    fn fairing_activation_keeps_the_ring_and_live_upper_stage() {
        let c = craft();
        let r = c.check();
        let f = c.config(4).unwrap().fairing.unwrap();
        assert_eq!(c.stage_rows(), [vec![2, 3], vec![4], vec![6]]);
        assert!(r.groups[2].instances[4].fairing.is_some());
        assert!(r.groups[1].instances[4].fairing.is_none());
        let mut flight = Flight::try_new(&c).unwrap();
        assert!(!flight.jettison_fairing());
        flight.orbit_test();
        assert_eq!(flight.mass(), r.mass);
        let before = flight.mass();
        let fuel = flight.propellants(5);
        let pos = flight.pos - flight.direction() * flight.center_and_spin().0.y;
        assert!(flight.stage());
        assert!(!flight.has_fairing());
        assert_eq!(flight.fairing_release().unwrap().pieces(), 2);
        assert!((before - flight.mass() - f.shell_mass()).abs() < 1e-8);
        assert_eq!(
            flight.mass(),
            flight.airframe.properties(&flight.stages).mass
        );
        assert_eq!(flight.propellants(5), fuel);
        assert_eq!(flight.display_group().instances[4].part, Part::Fairing);
        assert!(
            (flight.pos - flight.direction() * flight.center_and_spin().0.y - pos).len() < 1e-6
        );
        assert!(!flight.jettison_fairing());
        assert!(flight.stage());
        assert_eq!(flight.display_group().instances.len(), 3);
    }

    #[test]
    fn fairing_override_consumes_only_the_spent_row_and_respects_manual_mode() {
        for staged in [true, false] {
            let mut c = craft();
            let mut config = c.config(4).unwrap();
            let f = config.fairing.as_mut().unwrap();
            f.staged = staged;
            f.sides = 5;
            f.clamshell = false;
            c.set_config(4, config).unwrap();
            assert_eq!(c.stage_rows().len(), 2 + usize::from(staged));
            let mut flight = Flight::try_new(&c).unwrap();
            flight.orbit_test();
            let mass = flight.mass();
            let solids = |f: &Flight| f.ground.hulls.last().unwrap().solids().len();
            let closed = solids(&flight);
            let ring_center = |f: &Flight| f.ground.hulls.last().unwrap().load_center(4);
            let center = ring_center(&flight);
            if !staged {
                assert!(!flight.stage(), "a closed shell holds the payload");
                assert_eq!(flight.mass(), mass);
            }
            assert!(flight.jettison_fairing());
            assert!(!flight.jettison_fairing());
            assert_eq!(flight.stages.len(), 2);
            assert_eq!(
                closed - solids(&flight),
                config.fairing.unwrap().profile().count() - 1
            );
            assert!((center - ring_center(&flight)).len() > 1.);
            assert_eq!(ring_center(&flight), flight.airframe.load_center(1, 4));
            assert_eq!(flight.fairing_release().unwrap().pieces(), 10);
            assert!((mass - flight.mass() - config.fairing.unwrap().shell_mass()).abs() < 1e-8);
            assert_eq!(
                flight.mass(),
                flight.airframe.properties(&flight.stages).mass
            );
            flight.step(0.4);
            assert!(flight.stage());
            assert_eq!(flight.display_group().instances.len(), 3);
        }
    }

    #[test]
    fn fairing_custom_rows_follow_mode_changes_and_combined_activations() {
        let mut c = craft().assign_stage(4, 2).unwrap();
        let mut f = Flight::try_new(&c).unwrap();
        assert!(f.display_group().instances[4].fairing.is_some());
        f.orbit_test();
        assert!(!f.has_fairing() && f.fairing_release().is_some());
        assert_eq!(f.mass(), f.airframe.properties(&f.stages).mass);

        let mut config = c.config(4).unwrap();
        config.fairing.as_mut().unwrap().staged = false;
        c.set_config(4, config).unwrap();
        c = c.remove_stage(1).unwrap();
        assert_eq!(c.stage_rows(), [vec![2, 3], vec![6]]);
        config.fairing.as_mut().unwrap().staged = true;
        c.set_config(4, config).unwrap();
        assert_eq!(c.stage_rows(), [vec![2, 3], vec![4, 6]]);
        let mut f = Flight::try_new(&c.assign_stage(4, 0).unwrap()).unwrap();
        f.orbit_test();
        assert!(f.stage());
        assert!(f.fairing_release().is_some());
        assert!(
            f.debris()
                .iter()
                .flat_map(|d| d.instances())
                .any(|v| v.part == Part::Fairing && v.fairing.is_none())
        );
        assert_eq!(f.display_group().instances.len(), 3);
    }

    #[test]
    fn t07_fairing_blocks_direct_heat_and_loads_until_opened() {
        let r = craft().check();
        let mut wind = Tunnel::new(&r).unwrap();
        for mach in [0.3, 0.8, 1., 1.2, 2., 5.] {
            for a in (-20..=20).step_by(2) {
                let w = Wind {
                    mach,
                    incidence: f64::from(a).to_radians(),
                    ..Wind::default()
                };
                let open = wind.sample(1, w).unwrap();
                let pod = wind.sites().next().unwrap();
                assert!(pod.force.len() > 0.);
                if mach >= 2. {
                    assert!(pod.watts > 0.);
                }
                let closed = wind.sample(2, w).unwrap();
                assert!(open.drag > 0. && closed.drag > 0.);
                for p in wind.sites().take(4) {
                    assert_eq!((p.force, p.couple, p.watts), (Vec3::ZERO, Vec3::ZERO, 0.));
                }
                let ring = wind.sites().nth(4).unwrap();
                assert!(ring.force.len() > 0.);
                if mach >= 2. {
                    assert!(ring.watts > 0.);
                }
            }
        }
    }

    #[test]
    fn fairing_clearance_rejects_clipping_without_blocking_editor_repair() {
        let mut c = craft();
        let mut config = c.config(4).unwrap();
        config.fairing.as_mut().unwrap().barrel_cm = 25;
        c.set_config(4, config).unwrap();
        assert!(c.check().fairing_clearance().is_err());
        assert!(Flight::try_new(&c).is_err());
        config.fairing.as_mut().unwrap().barrel_cm = 800;
        c.set_config(4, config).unwrap();
        assert!(Flight::try_new(&c).is_ok());
    }
}
