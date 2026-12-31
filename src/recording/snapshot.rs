//! Suspended simulation state shared by world and manual saves. The KMS
//! envelope supplies the checksum and generation. No input log is needed.
use super::{
    Craft, Error, IMPORTED_MODEL, MAX_DESIGN, Reader, Result, Run, STOCK_MODEL, Session, Vessel,
    WarpBudget, bytes, uses_imported_parts,
};
use crate::{craft::catalogue_stamp, flight::astronaut::Motion, pilot::Warp};
use bincode::Options;

// Increment when the layout changes independently of the physics model.
const TAG: &[u8; 4] = b"KSS\x35";
pub const MAX_SNAPSHOT_BYTES: usize = 256 * 1024 * 1024;

impl Session {
    fn imported(&self) -> bool {
        self.run.sim.uses_imported_parts()
            || self
                .practice_craft
                .as_ref()
                .is_some_and(uses_imported_parts)
    }

    /// Serialize at a suspended writer boundary. A practice retry needs
    /// the launch design even if the pilot has since shed stages.
    pub fn snapshot(&self) -> Result<Vec<u8>> {
        if !self.run.suspended {
            return Err(Error::Stopped);
        }
        let local = self.imported();
        let model = if local { IMPORTED_MODEL } else { STOCK_MODEL };
        let mut out = TAG.to_vec();
        out.extend(model.to_le_bytes());
        out.extend(catalogue_stamp(local).to_le_bytes());
        let design = self
            .practice_craft
            .as_ref()
            .map_or_else(String::new, Craft::encode);
        if design.len() > MAX_DESIGN {
            return Err(Error::Limit);
        }
        bytes(&mut out, design.as_bytes());
        bincode::DefaultOptions::new()
            .with_limit((MAX_SNAPSHOT_BYTES - out.len()) as u64)
            .serialize_into(&mut out, &(&self.run, &self.vessels))
            .map_err(|_| Error::Format)?;
        Ok(out)
    }

    /// Restore the current tick without executing a command or physics step.
    pub fn from_snapshot(data: &[u8]) -> Result<Self> {
        if data.len() > MAX_SNAPSHOT_BYTES {
            return Err(Error::Limit);
        }
        let mut input = Reader(data.strip_prefix(TAG).ok_or(Error::Format)?);
        let local = match input.count()? {
            STOCK_MODEL => false,
            IMPORTED_MODEL => true,
            _ => return Err(Error::Model),
        };
        if input.count()? != catalogue_stamp(local) {
            return Err(Error::Model);
        }
        let practice_craft = match input.text(MAX_DESIGN)? {
            "" => None,
            design => Some(Craft::decode(design).map_err(|_| Error::Design)?),
        };
        let (run, vessels): (Run, Vec<Vessel>) = bincode::DefaultOptions::new()
            .with_limit(input.0.len() as u64)
            .deserialize(input.0)
            .map_err(|_| Error::Format)?;
        // A free EVA suit occupies a companion slot but has no roster row.
        // After the last deletion an inactive hull still owns the terrain.
        let free_suit = run
            .sim
            .eva()
            .is_some_and(|eva| eva.motion == Motion::Jetpack);
        if !run.suspended
            || vessels.len().max(1) + usize::from(free_suit) != run.sim.ships().count()
            || matches!(run.warp(), Warp::Manual(Some((mode, i))) if i >= mode.rates().len())
            || matches!(run.warp(), Warp::ToNode(t) if !t.is_finite())
            || vessels.iter().any(|v| {
                super::world::name(&v.name).is_err() || !(0.0..=run.sim.time).contains(&v.launched)
            })
        {
            return Err(Error::Format);
        }
        let saved = Self {
            run,
            vessels,
            practice_craft,
            warp_budget: WarpBudget::default(),
            log: Err(Error::Unrecorded),
        };
        if saved.imported() != local {
            return Err(Error::Model);
        }
        Ok(saved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        control::program::Program, craft::Craft, flight::Body, pilot::Command, recording::Start,
    };

    #[test]
    fn stack_separator_restores_and_replays_the_same_charged_cut() {
        let design = Craft::decode("KSP21 0 0 AaBa~0305a[1.905:35:145]Ba").unwrap();
        let mut live = Session::recorded(design, Start::Orbit(Body::Earth)).unwrap();
        live.command(Command::Suspend(true));
        let mut restored = Session::from_snapshot(&live.snapshot().unwrap()).unwrap();
        for s in [&mut live, &mut restored] {
            s.command(Command::Suspend(false));
            s.command(Command::Stage);
            s.tick();
            let debris = s.run.sim.debris();
            assert_eq!(debris.len(), 1);
            let ring = debris[0].instances()[0].hardware();
            assert_eq!(
                (ring.width, ring.ejection_energy, ring.mount_strength),
                (1.905, 3500., 1.45)
            );
            s.command(Command::Suspend(true));
        }
        let expected = live.snapshot().unwrap();
        assert!(restored.snapshot().unwrap() == expected);
        let replay =
            crate::recording::Recording::decode(&live.recording().unwrap().encode().unwrap())
                .unwrap()
                .resume()
                .unwrap();
        assert!(replay.snapshot().unwrap() == expected);
    }

    #[test]
    fn tapered_tank_walls_resume_and_replay_with_or_without_welds() {
        use crate::recording::Recording;
        let craft = Craft::decode(include_str!("../../examples/tapered-weld.craft")).unwrap();
        for pairs in [vec![], vec![[1, 4]], vec![[1, 4], [1, 6]]] {
            let walls = 2 - pairs.len();
            let mut session =
                Session::recorded(craft.with_welds(pairs).unwrap(), Start::Orbit(Body::Earth))
                    .unwrap();
            session.command(Command::Throttle(0.5));
            session.tick();
            session.command(Command::Suspend(true));
            let bytes = session.snapshot().unwrap();
            let mut restored = Session::from_snapshot(&bytes).unwrap();
            for s in [&mut session, &mut restored] {
                assert_eq!(s.run.sim.wall_loads().len(), walls);
                assert_eq!(
                    s.run.sim.attachment_loads().filter(|l| l.weld).count(),
                    2 - walls
                );
                s.command(Command::Suspend(false));
                for _ in 0..6 {
                    s.tick();
                }
                s.command(Command::Suspend(true));
            }
            let expected = session.snapshot().unwrap();
            assert!(restored.snapshot().unwrap() == expected);
            let replay = Recording::decode(&session.recording().unwrap().encode().unwrap())
                .unwrap()
                .resume()
                .unwrap();
            assert!(replay.snapshot().unwrap() == expected);
        }
    }

    #[test]
    fn automatic_speed_remembers_the_last_crossing_through_coast_and_restore() {
        use crate::flight::{Hold, Reference, Vec3};
        let pod = Craft::decode("KSP7 0 Aa").unwrap();
        let mut session = Session::new(pod, Start::Orbit(Body::Moon)).unwrap();
        let f = &mut session.run.sim;
        f.set_sas(false);
        // A 16–18 km lunar orbit crosses both thresholds. Both quarter-orbit
        // samples lie in the band, on opposite sides of apoapsis.
        let peri = f.body.radius() + 16_000.;
        let axis = f.body.radius() + 17_000.;
        f.pos = f.body.position(f.time) + Vec3::Y * peri;
        f.vel = f.body.velocity(f.time) + Vec3::X * (f.body.mu() * (2. / peri - 1. / axis)).sqrt();
        let period = f.orbit().period.unwrap();
        f.step_to(period * 0.25);
        assert!((16_950. ..17_050.).contains(&f.center_altitude()));
        assert_eq!(f.reference_velocity(), f.surface_velocity());
        // Auto still tracks the upper crossing while the pilot holds Surface.
        f.reference = Reference::Surface;
        f.step_to(period * 0.75);
        assert!((16_950. ..17_050.).contains(&f.center_altitude()));
        assert_eq!(f.reference_velocity(), f.surface_velocity());
        f.reference = Reference::Auto;
        let orbital = f.vel - f.body.velocity(f.time);
        assert_eq!(f.reference_velocity(), orbital);

        session.command(Command::Suspend(true));
        let mut saved = Session::from_snapshot(&session.snapshot().unwrap()).unwrap();
        let f = &mut saved.run.sim;
        assert_eq!(f.hold_direction(Hold::Prograde), Some(orbital.normalized()));
        f.step_to(period * 1.25);
        assert_eq!(f.reference_velocity(), f.surface_velocity());
    }

    #[test]
    fn steering_resumes_mid_throw_without_moving_on_command_edges() {
        use crate::{pilot::Sticks, recording::Recording};
        let mut live = Session::recorded(Craft::default(), Start::Orbit(Body::Earth)).unwrap();
        if live.run.sim.sas() {
            live.command(Command::Sas);
        }
        live.command(Command::Throttle(1.));
        live.command(Command::Sticks(Sticks {
            pitch: 1,
            ..Default::default()
        }));
        live.tick();
        assert!(!live.run.sim.gimbal_axes().is_empty());
        assert!(live.run.sim.control_surfaces().any(|c| c.angle.abs() > 0.));
        live.command(Command::Suspend(true));
        let mut restored = Session::from_snapshot(&live.snapshot().unwrap()).unwrap();
        for s in [&mut live, &mut restored] {
            s.command(Command::Suspend(false));
            s.command(Command::Sticks(Sticks {
                pitch: -1,
                ..Default::default()
            }));
            for _ in 0..3 {
                s.tick();
            }
            s.command(Command::Suspend(true));
        }
        let expected = live.snapshot().unwrap();
        assert!(restored.snapshot().unwrap() == expected);
        let replay = Recording::decode(&live.recording().unwrap().encode().unwrap())
            .unwrap()
            .resume()
            .unwrap();
        assert!(replay.snapshot().unwrap() == expected);
    }

    #[test]
    fn aileron_reversal_resumes_and_replays_mid_throw() {
        use crate::{pilot::Sticks, recording::Recording};
        let craft = Craft::decode(include_str!("../../examples/aileron-jet.craft")).unwrap();
        let mut live = Session::recorded(craft, Start::Runway).unwrap();
        if live.run.sim.sas() {
            live.command(Command::Sas);
        }
        let roll = |roll| {
            Command::Sticks(Sticks {
                roll,
                ..Default::default()
            })
        };
        let angles = |session: &Session| {
            session
                .run
                .sim
                .control_surfaces()
                .filter(|c| c.aileron)
                .map(|c| c.angle.to_degrees())
                .collect::<Vec<_>>()
        };
        live.command(roll(1));
        live.tick();
        let start = angles(&live);
        assert_eq!(start.len(), 2);
        assert!(
            start.iter().all(|angle| (angle.abs() - 6.).abs() < 1e-9),
            "{start:?}"
        );
        live.command(Command::Suspend(true));
        let mut restored = Session::from_snapshot(&live.snapshot().unwrap()).unwrap();
        for s in [&mut live, &mut restored] {
            s.command(Command::Suspend(false));
            s.command(roll(-1));
            assert_eq!(angles(s), start);
            for _ in 0..3 {
                s.tick();
            }
            assert!(angles(s).iter().zip(&start).all(|(a, b)| a * b < 0.));
            s.command(Command::Suspend(true));
        }
        let expected = live.snapshot().unwrap();
        assert!(restored.snapshot().unwrap() == expected);
        let replay = Recording::decode(&live.recording().unwrap().encode().unwrap())
            .unwrap()
            .resume()
            .unwrap();
        assert!(replay.snapshot().unwrap() == expected);
    }

    #[test]
    fn turboprop_roll_replays_airspeed_fuel_and_partial_shaft_power() {
        use crate::recording::Recording;
        let c=Craft::decode("KSP15 0 ~025Da~02D1a[1.9:1.9:5:F]~02FEa 1,180,-180,1,0,0,~02D8a 1,160,120,m2,0,0,~02D8a;1,-1,0,0,0,0,0,0,false,false,8,100,100,0,M,100").unwrap();
        let mut live = Session::recorded(c, Start::Runway).unwrap();
        live.command(Command::Throttle(0.5));
        let start = live.run.sim.propeller_output(2).unwrap();
        assert_eq!(start.thrust, 0.);
        for _ in 0..120 {
            live.tick();
        }
        live.command(Command::Suspend(true));
        let mut resumed = Session::from_snapshot(&live.snapshot().unwrap()).unwrap();
        for s in [&mut live, &mut resumed] {
            s.command(Command::Suspend(false));
            for _ in 0..120 {
                s.tick();
            }
            let f = &s.run.sim;
            let p = f.propeller_output(2).unwrap();
            assert!(
                p.efficiency > 0. && p.thrust < 8500. && p.thrust > 1000.,
                "{p:?}"
            );
            assert_eq!(p.thrust, f.engine_output(2));
            assert!((0.01..std::f64::consts::TAU).contains(&f.propeller_angle(2).unwrap()));
            s.command(Command::Suspend(true));
        }
        let replay = Recording::decode(&live.recording().unwrap().encode().unwrap())
            .unwrap()
            .resume()
            .unwrap();
        let expected = live.snapshot().unwrap();
        assert!(resumed.snapshot().unwrap() == expected);
        assert!(replay.snapshot().unwrap() == expected);
    }

    #[test]
    fn spool_jet_replay_survives_a_coasting_snapshot_and_relight() {
        use crate::recording::Recording;
        let c = Craft::decode(include_str!("../../examples/ducted-jet.craft")).unwrap();
        let mut live = Session::recorded(c, Start::Runway).unwrap();
        let slot = live
            .run
            .sim
            .display_group()
            .instances
            .iter()
            .position(|v| v.part.spec().airbreathing)
            .unwrap();
        live.command(Command::Throttle(1.));
        assert_eq!(live.run.sim.engine_output(slot), 0.);
        for _ in 0..20 {
            live.tick();
        }
        let hot = live.run.sim.engine_response(slot).unwrap();
        assert!(hot > 0. && hot < 1.);
        live.command(Command::Throttle(0.));
        let mass = live.run.sim.mass();
        assert_eq!(live.run.sim.engine_output(slot), 0.);
        for _ in 0..9 {
            live.tick();
        }
        let coast = live.run.sim.engine_response(slot).unwrap();
        assert!(coast > 0. && coast < hot);
        assert_eq!(live.run.sim.mass(), mass);
        live.command(Command::Suspend(true));
        let mut resumed = Session::from_snapshot(&live.snapshot().unwrap()).unwrap();
        for s in [&mut live, &mut resumed] {
            s.command(Command::Suspend(false));
            s.command(Command::Throttle(0.7));
            assert_eq!(s.run.sim.engine_response(slot), Some(coast));
            for _ in 0..30 {
                s.tick();
            }
            assert!(s.run.sim.engine_output(slot) > 0.);
            assert!(s.run.sim.mass() < mass);
            s.command(Command::Suspend(true));
        }
        let replay = Recording::decode(&live.recording().unwrap().encode().unwrap())
            .unwrap()
            .resume()
            .unwrap();
        let expected = live.snapshot().unwrap();
        assert!(resumed.snapshot().unwrap() == expected);
        assert!(replay.snapshot().unwrap() == expected);
    }

    #[test]
    fn dock_sight_predicts_a_miss_and_recovers_with_four_manual_pulses() {
        use crate::{flight::Approach, pilot::Sticks, recording::Recording};
        let start = Start::Rendezvous(Craft::solar_station(), Approach::Station);
        let mut live = Session::recorded(Craft::station_visitor(), start).unwrap();
        let mut steer = |axis, ticks| {
            live.command(Command::Sticks(Sticks {
                translation: [axis, 0, 0],
                ..Sticks::default()
            }));
            for _ in 0..ticks {
                live.tick();
            }
            live.run.sim.port_alignment().unwrap()
        };
        steer(0, 10);
        steer(1, 9);
        let drifting = steer(0, 75);
        assert!((-0.06..-0.05).contains(&drifting.offset[0]));
        let miss = drifting.intercept().unwrap().1[0];
        assert!(
            (-0.80..-0.75).contains(&miss),
            "predicted lateral miss {miss} m"
        );
        steer(-1, 9);
        let steady = steer(0, 200);
        assert!(steady.drift < 0.001 && steady.intercept().unwrap().1[0].abs() < 0.06);
        steer(-1, 9);
        steer(0, 75);
        let centered = steer(1, 9);
        assert!(centered.offset_magnitude() < 0.001);
        steer(0, 864);
        assert!(live.run.sim.docked());
        live.command(Command::Suspend(true));
        let tape = live.recording().unwrap().encode().unwrap();
        let replay = Recording::decode(&tape).unwrap().resume().unwrap();
        assert!(replay.snapshot().unwrap() == live.snapshot().unwrap());
    }

    #[test]
    fn station_pair_keeps_independent_buses_through_docking_save_and_replay() {
        use crate::flight::{Approach, DockState, Hold};
        use crate::recording::Recording;
        let craft = Craft::station_visitor();
        let start = Start::Rendezvous(Craft::solar_station(), Approach::Station);
        let mut live = Session::recorded(craft.clone(), start).unwrap();
        let pilot = &live.run.sim;
        let t = pilot.live_target().unwrap();
        assert_eq!(live.vessels().len(), 2);
        assert_eq!(pilot.target_sample(), Some(t.sample()));
        assert!(pilot.target().is_none() && pilot.debris().is_empty());
        assert!(!pilot.can_edit_fleet());
        assert!(pilot.hold_direction(Hold::Target).is_some());
        let p = t.electricity();
        assert!(p.control && p.sunlight && p.generation > p.demand);
        assert_eq!(p.capacity, 43200.);
        assert_ne!(pilot.electricity().capacity, p.capacity);
        let ports = pilot.port_alignment().unwrap();
        assert!(
            (ports.gap - 1.5).abs() < 1e-6
                && (ports.closing - 0.075).abs() < 1e-8
                && ports.offset_magnitude() < 1e-6
        );
        for _ in 0..1140 {
            live.tick();
        }
        assert!(!live.run.sim.docked());
        for _ in 0..120 {
            live.tick();
        }
        assert!(live.run.sim.docked());
        assert!(live.run.sim.live_target().unwrap().dock_passenger());
        live.command(Command::Throttle(0.5));
        for _ in 0..15 {
            live.tick();
        }
        live.command(Command::Suspend(true));
        let mut restored = Session::from_snapshot(&live.snapshot().unwrap()).unwrap();
        for s in [&mut live, &mut restored] {
            let pilot = &s.run.sim;
            let station = pilot.live_target().unwrap();
            let load = pilot.dock_telemetry().unwrap().load_ratio;
            assert!((0.35..0.38).contains(&load), "joint load {load}");
            assert_eq!(load, station.dock_telemetry().unwrap().load_ratio);
            assert_eq!(station.electricity().capacity, p.capacity);
            s.command(Command::Suspend(false));
            s.command(Command::Throttle(0.));
            s.command(Command::Dock(DockState::Release));
            for _ in 0..120 {
                s.tick();
            }
            assert!(!s.run.sim.docked() && !s.run.sim.live_target().unwrap().docked());
            s.command(Command::Dock(DockState::Armed));
            let f = &s.run.sim;
            let ports = f.port_alignment().unwrap();
            assert!((ports.gap - 0.4).abs() < 0.01 && (ports.closing + 0.2).abs() < 0.001);
            assert!(f.live_target().unwrap().dock_telemetry().unwrap().armed);
            s.command(Command::Suspend(true));
        }
        let replay = Recording::decode(&live.recording().unwrap().encode().unwrap())
            .unwrap()
            .resume()
            .unwrap();
        let expected = live.snapshot().unwrap();
        assert!(restored.snapshot().unwrap() == expected);
        assert!(replay.snapshot().unwrap() == expected);

        let mut retry = live.preview(Start::Pad.run(&craft).unwrap());
        assert_eq!(retry.vessels().len(), 1);
        retry.command(Command::Suspend(true));
        assert!(Session::from_snapshot(&retry.snapshot().unwrap()).is_ok());
    }

    #[test]
    fn docking_resume_and_command_recording_agree_through_undock() {
        dock_and_resume(Craft::docking_trainer());
    }

    #[test]
    fn robotic_arm_keeps_nested_goals_brakes_and_drain_through_resume() {
        let c = Craft::decode(include_str!("../../examples/inspection-arm.craft")).unwrap();
        let mut live = Session::recorded(c, Start::Orbit(Body::Earth)).unwrap();
        for (id, p) in [(1, 100), (2, 100), (3, 48)] {
            live.command(Command::Joint { id, goal: Some(p) });
        }
        for _ in 0..36 {
            live.tick();
        }
        assert_eq!(live.run.sim.joints().count(), 3);
        for d in live.run.sim.joints() {
            assert!(d.position > 0. && d.position < d.target, "{d:?}");
        }
        live.command(Command::Suspend(true));
        let mut resumed = Session::from_snapshot(&live.snapshot().unwrap()).unwrap();
        for s in [&mut live, &mut resumed] {
            s.command(Command::Suspend(false));
            s.command(Command::Joint { id: 3, goal: None });
            let turn = s.run.sim.joints().last().unwrap().position;
            for _ in 0..220 {
                s.tick();
            }
            let positions = s.run.sim.joints().map(|d| d.position).collect::<Vec<_>>();
            assert_eq!(positions, vec![1., 1., turn]);
            assert_eq!(s.run.sim.parts_lost, 0);
            s.command(Command::Suspend(true));
        }
        let replay = live.recording().unwrap().clone().resume().unwrap();
        let expected = live.snapshot().unwrap();
        assert!(resumed.snapshot().unwrap() == expected);
        assert!(replay.snapshot().unwrap() == expected);
    }

    #[test]
    fn folding_arrays_follow_commands_sunlight_and_resume() {
        use crate::{craft::Part, flight::PartAction};
        for panel in [Part::FolioSolar, Part::FanSolar] {
            let mut craft = Craft::empty();
            craft.insert(Part::Tandem, 0).unwrap();
            craft.insert(Part::Core, 1).unwrap();
            let id = craft.attach(panel, 1, 90, 0, 2).unwrap();
            let mut cfg = craft.config(id).unwrap();
            cfg.deployed = true;
            craft.set_config(id, cfg).unwrap();
            assert!(craft.encode().starts_with("KSP23"));
            assert_eq!(Craft::decode(&craft.encode()).unwrap(), craft);
            let mut live = Session::recorded(craft, Start::Orbit(Body::Earth)).unwrap();
            let command = |open| Command::Part {
                id: id as u32,
                action: PartAction::Deploy(open),
            };
            let check = |s: &Session, open| {
                let f = &s.run.sim;
                let e = f.electricity();
                let parts = &f.display_group().instances;
                assert_eq!(e.seats, 2);
                assert_eq!(parts[id].deployed, open);
                assert_eq!(parts[id + 1].deployed, open);
                assert_eq!(parts[id].width() > panel.spec().width, open);
                let rated = if open { 2. * panel.spec().solar } else { 0. };
                assert!((e.generation - f.solar_flux() * rated).abs() < 1e-9);
            };
            check(&live, true);
            live.command(command(false));
            live.tick();
            check(&live, false);
            live.command(Command::Suspend(true));
            let mut mid = Session::from_snapshot(&live.snapshot().unwrap()).unwrap();
            check(&mid, false);
            mid.command(Command::Suspend(false));
            mid.command(command(true));
            mid.tick();
            check(&mid, true);
        }
    }

    #[test]
    fn ram_and_gear_remember_the_direction_of_a_stop_through_resume() {
        use crate::flight::Gear;
        let craft = Craft::decode(include_str!("../../examples/reach-gear.craft")).unwrap();
        let mut live = Session::recorded(craft, Start::Orbit(Body::Earth)).unwrap();
        let ram = |goal| Command::Joint {
            id: 2,
            goal: Some(goal),
        };
        let advance = |s: &mut Session, ticks| {
            for _ in 0..ticks {
                s.tick();
            }
            s.run.sim.gear()
        };

        live.command(Command::Gear);
        let out = advance(&mut live, 155);
        assert!(out.blocked() && out.extending(), "{out:?}");
        assert!((out.fraction() - 0.76937122).abs() < 1e-6);
        live.command(ram(100));
        assert_eq!(advance(&mut live, 270), Gear::Deployed);
        assert_eq!(live.run.sim.joints().next().unwrap().position, 1.);
        live.command(ram(0));
        advance(&mut live, 250);
        assert_eq!(live.run.sim.joints().next().unwrap().position, 0.);

        live.command(Command::Gear);
        let retract = advance(&mut live, 8);
        assert!(retract.moving() && !retract.extending());
        live.command(Command::Suspend(true));
        let mut mid = Session::from_snapshot(&live.snapshot().unwrap()).unwrap();
        for s in [&mut live, &mut mid] {
            s.command(Command::Suspend(false));
            let stop = advance(s, 150);
            assert!(stop.blocked() && !stop.extending(), "{stop:?}");
            assert!((stop.fraction() - 0.96160841).abs() < 1e-6);
            s.command(Command::Suspend(true));
        }
        assert!(mid.snapshot().unwrap() == live.snapshot().unwrap());
        let mut held = Session::from_snapshot(&live.snapshot().unwrap()).unwrap();
        for s in [&mut live, &mut held] {
            s.command(Command::Suspend(false));
            s.command(Command::Gear);
            assert_eq!(advance(s, 30), Gear::Deployed);
            s.command(Command::Gear);
            assert!(advance(s, 30).blocked());
            s.command(ram(100));
            assert_eq!(advance(s, 330), Gear::Stowed);
            assert_eq!(s.run.sim.parts_lost, 0);
            s.command(Command::Suspend(true));
        }
        let replay = live.recording().unwrap().clone().resume().unwrap();
        let expected = live.snapshot().unwrap();
        assert!(held.snapshot().unwrap() == expected);
        assert!(replay.snapshot().unwrap() == expected);
    }

    #[test]
    fn turret_axes_resume_and_replay_to_the_same_goals() {
        let mut c = Craft::decode("KSP7 0 AaBa").unwrap();
        c.attach(crate::craft::Part::Turret, 1, 90, 0, 1).unwrap();
        let mut live = Session::recorded(c, Start::Orbit(Body::Earth)).unwrap();
        let mut axes = live.run.sim.joints().collect::<Vec<_>>();
        axes.sort_by(|a, b| a.position.total_cmp(&b.position));
        assert_eq!(axes.len(), 2);
        assert_eq!(axes[0].position, 0.);
        assert_eq!(axes[1].position, 0.5);
        assert_ne!(axes[0].id, axes[1].id);
        for (axis, goal) in axes.iter().zip([40, 65]) {
            live.command(Command::Joint {
                id: axis.id as u32,
                goal: Some(goal),
            });
        }
        for _ in 0..15 {
            live.tick();
        }
        for axis in live.run.sim.joints() {
            assert!(axis.position < axis.target, "{axis:?}");
        }
        live.command(Command::Suspend(true));
        let mut resumed = Session::from_snapshot(&live.snapshot().unwrap()).unwrap();
        for session in [&mut live, &mut resumed] {
            session.command(Command::Suspend(false));
            for _ in 0..165 {
                session.tick();
            }
            for (axis, goal) in axes.iter().zip([0.4, 0.65]) {
                let reading = session.run.sim.joints().find(|d| d.id == axis.id).unwrap();
                assert_eq!(reading.position, goal);
            }
            session.command(Command::Suspend(true));
        }
        let tape = live.recording().unwrap().encode().unwrap();
        let replay = crate::recording::Recording::decode(&tape)
            .unwrap()
            .resume()
            .unwrap();
        let expected = live.snapshot().unwrap();
        assert!(resumed.snapshot().unwrap() == expected);
        assert!(replay.snapshot().unwrap() == expected);
    }

    #[test]
    fn paused_impact_restores_the_expanding_flash_before_the_crater() {
        let craft = Craft::decode("KSP7 0 AaBa").unwrap();
        let mut live = Session::recorded(craft, Start::Meteors).unwrap();
        for _ in 0..840 {
            live.tick();
            if live.run.sim.terrain().revision() > 0 {
                break;
            }
        }
        live.command(Command::Suspend(true));
        let mut resumed = Session::from_snapshot(&live.snapshot().unwrap()).unwrap();
        let old = crate::terrain::Terrain::default();
        for session in [&mut live, &mut resumed] {
            let f = &session.run.sim;
            assert_eq!(f.terrain().revision(), 2);
            assert_eq!(f.display_terrain(&old).revision(), 0);
            session.command(Command::Suspend(false));
            for _ in 0..6 {
                session.tick();
            }
            assert_eq!(session.run.sim.display_terrain(&old).revision(), 2);
        }
    }

    #[test]
    fn natural_bodies_replay_through_rotation_impact_and_excavation() {
        // Restore before, between and after the atmospheric breakups.
        for (start, checkpoint, stones) in [
            (Start::Meteors, 420, 3),
            (Start::Meteors, 480, 4),
            (Start::Meteors, 540, 6),
            (Start::Asteroids, 540, 4),
        ] {
            let craft = Craft::decode("KSP7 0 AaBa").unwrap();
            let mut live = Session::recorded(craft.clone(), start.clone()).unwrap();
            assert_eq!(live.practice_craft(), Some(&craft));
            for _ in 0..checkpoint {
                live.tick();
            }
            assert_eq!(
                live.run.sim.debris().iter().filter(|d| d.natural()).count(),
                stones
            );
            live.command(Command::Suspend(true));
            let bytes = live.snapshot().unwrap();
            let mut resumed = Session::from_snapshot(&bytes).unwrap();
            if start == Start::Meteors {
                let temperatures = |s: &Session| {
                    s.run
                        .sim
                        .debris()
                        .iter()
                        .filter(|d| d.natural())
                        .map(|d| d.part_heat(0).unwrap())
                        .collect::<Vec<_>>()
                };
                let original = temperatures(&live);
                assert!(original.iter().any(|p| p.kelvin > p.coldest_kelvin() + 1.));
                assert_eq!(original, temperatures(&resumed));
            }
            for s in [&mut live, &mut resumed] {
                s.command(Command::Suspend(false));
                for _ in checkpoint..840 {
                    s.tick();
                }
                s.command(Command::Suspend(true));
                if start == Start::Meteors {
                    assert_eq!(s.run.sim.terrain().revision(), 6);
                    assert_eq!(s.run.sim.debris().len(), 0);
                } else {
                    assert!(s.run.sim.target().unwrap().natural());
                }
            }
            let tape = live.recording().unwrap().encode().unwrap();
            let decoded = crate::recording::Recording::decode(&tape).unwrap();
            assert_eq!(decoded.start(), &start);
            let replay = decoded.resume().unwrap();
            assert!(live.snapshot().unwrap() == replay.snapshot().unwrap());
            assert!(live.snapshot().unwrap() == resumed.snapshot().unwrap());
        }
    }

    #[test]
    fn cannon_snapshot_keeps_the_shots_and_cycling_deadline() {
        let mut c = Craft::decode("KSP7 0 AaBa").unwrap();
        c.attach(crate::craft::Part::Cannon, 1, 90, 0, 2).unwrap();
        let mut live = Session::recorded(c, Start::Orbit(Body::Earth)).unwrap();
        live.command(Command::Fire);
        live.tick();
        assert_eq!(live.run.sim.ammunition(), Some((10, false)));
        live.command(Command::Suspend(true));
        let mut resumed = Session::from_snapshot(&live.snapshot().unwrap()).unwrap();
        for s in [&mut live, &mut resumed] {
            s.command(Command::Suspend(false));
            s.command(Command::Fire);
            assert_eq!(s.run.sim.debris().len(), 2);
            for _ in 0..25 {
                s.tick();
            }
            s.command(Command::Fire);
            assert_eq!(s.run.sim.ammunition(), Some((8, false)));
            assert_eq!(s.run.sim.debris().len(), 4);
            s.command(Command::Suspend(true));
        }
        let replay = live.recording().unwrap().clone().resume().unwrap();
        let expected = live.snapshot().unwrap();
        assert!(resumed.snapshot().unwrap() == expected);
        assert!(replay.snapshot().unwrap() == expected);
    }

    #[test]
    fn nstar_replay_crosses_the_battery_limit_on_the_same_tick() {
        let craft = Craft::decode(include_str!("../../examples/ion-probe.craft")).unwrap();
        let mut live = Session::recorded(craft, Start::Orbit(Body::Earth)).unwrap();
        live.command(Command::Throttle(1.));
        for _ in 0..4100 {
            live.tick();
        }
        assert_eq!(live.run.sim.engine_output(1), 0.092);
        live.command(Command::Suspend(true));
        let mut resumed = Session::from_snapshot(&live.snapshot().unwrap()).unwrap();
        for session in [&mut live, &mut resumed] {
            session.command(Command::Suspend(false));
            for _ in 0..150 {
                session.tick();
            }
            let f = &session.run.sim;
            assert!((0.00084..0.00086).contains(&f.engine_output(1)));
            assert_eq!(f.electricity().charge, 0.);
            session.command(Command::Throttle(0.));
            for _ in 0..150 {
                session.tick();
            }
            session.command(Command::Throttle(1.));
            session.tick();
            assert!(session.run.sim.engine_output(1) > 0.02);
            session.command(Command::Suspend(true));
        }
        let replay = live.recording().unwrap().clone().resume().unwrap();
        let bytes = live.snapshot().unwrap();
        assert!(resumed.snapshot().unwrap() == bytes);
        assert!(replay.snapshot().unwrap() == bytes);
    }

    #[test]
    fn solid_trace_resumes_mid_burn_at_the_same_pulse() {
        use crate::craft::{Part, TankShape};
        let mut c = Craft::decode("KSP7 0 AaFa").unwrap();
        let id = c.attach(Part::PSOM, 1, 90, 0, 2).unwrap();
        let mut cfg = c.config(id).unwrap();
        cfg.tank = Some(TankShape {
            height_um: 3_600_000,
            top_um: 400_000,
            bottom_um: 400_000,
            ..TankShape::for_part(Part::PSOM).unwrap()
        });
        c.set_config(id, cfg).unwrap();
        let mut original = Session::recorded(c, Start::Orbit(Body::Earth)).unwrap();
        original.command(Command::Throttle(0.));
        for _ in 0..240 {
            original.tick();
        }
        let before = original.run.sim.engine_output(2);
        assert!(before > 0.);
        original.command(Command::Suspend(true));
        let mut resumed = Session::from_snapshot(&original.snapshot().unwrap()).unwrap();
        for session in [&mut original, &mut resumed] {
            session.command(Command::Suspend(false));
            for _ in 0..360 {
                session.tick();
            }
            let after = session.run.sim.engine_output(2);
            assert!(after > 0. && after < before);
            for _ in 0..320 {
                session.tick();
            }
            assert_eq!(session.run.sim.engine_output(2), 0.);
            assert_eq!(session.run.sim.propellants(2).unwrap(), [0.; 3]);
            session.command(Command::Suspend(true));
        }
        let replay = original.recording().unwrap().clone().resume().unwrap();
        let expected = original.snapshot().unwrap();
        assert!(resumed.snapshot().unwrap() == expected);
        assert!(replay.snapshot().unwrap() == expected);
    }

    #[test]
    fn tank_shape_survives_docked_burn_release_and_replay() {
        let mut c = Craft::docking_trainer();
        let slot = (0..c.logical_len())
            .find(|&i| c.part(i).unwrap().tank())
            .unwrap();
        let mut cfg = c.config(slot).unwrap();
        let mut t = cfg.tank_shape(c.part(slot).unwrap()).unwrap();
        t.height_um += 400_000;
        t.frame_pct = 145;
        cfg.tank = Some(t);
        c.set_config(slot, cfg).unwrap();
        dock_and_resume(c);
    }

    #[test]
    fn custom_engine_survives_docked_burn_release_and_replay() {
        use crate::craft::{EngineDesign, Propellant};
        let mut craft = Craft::docking_trainer();
        let motor = (0..craft.logical_len())
            .find(|&i| EngineDesign::supports(craft.part(i).unwrap()))
            .unwrap();
        let mut config = craft.config(motor).unwrap();
        config.engine = EngineDesign::for_part(craft.part(motor).unwrap());
        config.engine.as_mut().unwrap().propellant = Propellant::Methane;
        craft.set_config(motor, config).unwrap();
        dock_and_resume(craft);
    }

    fn dock_and_resume(craft: Craft) {
        use crate::flight::{Approach, DockState};
        use crate::recording::Recording;
        let mut live =
            Session::recorded(craft.clone(), Start::Rendezvous(craft, Approach::Dock)).unwrap();
        for _ in 0..1800 {
            live.tick();
        }
        assert!(live.run.sim.docked());
        live.command(Command::Suspend(true));
        let mut restored = Session::from_snapshot(&live.snapshot().unwrap()).unwrap();
        for s in [&mut live, &mut restored] {
            s.command(Command::Suspend(false));
            s.command(Command::Throttle(0.25));
            for _ in 0..85 {
                s.tick();
            }
            assert!(s.run.sim.docked());
            s.command(Command::Throttle(0.));
            s.command(Command::Dock(DockState::Release));
            for _ in 0..70 {
                s.tick();
            }
            assert!(!s.run.sim.docked());
            s.command(Command::Suspend(true));
        }
        let bytes = live.recording().unwrap().encode().unwrap();
        let replay = Recording::decode(&bytes).unwrap().resume().unwrap();
        let expected = live.snapshot().unwrap();
        assert!(restored.snapshot().unwrap() == expected);
        assert!(replay.snapshot().unwrap() == expected);
    }

    #[test]
    fn custom_engine_resumes_with_the_same_thrust_and_inventory_as_replay() {
        use crate::craft::{EngineDesign, Part};
        let mut craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut config = craft.config(2).unwrap();
        config.engine = EngineDesign::for_part(Part::Engine);
        craft.set_config(2, config).unwrap();
        let mut run = Session::recorded(craft, Start::Orbit(Body::Earth)).unwrap();
        run.command(Command::Suspend(true));
        let mut saved = Session::from_snapshot(&run.snapshot().unwrap()).unwrap();
        let mut replay = run.recording().unwrap().clone().resume().unwrap();
        for session in [&mut saved, &mut replay] {
            assert_eq!(
                session.run.sim.display_group().instances[2].engine,
                config.engine
            );
            session.command(Command::Suspend(false));
            session.command(Command::Throttle(0.6));
            for _ in 0..30 {
                session.tick();
            }
            assert!(session.run.sim.engine_output(2) > 0.);
            session.command(Command::Suspend(true));
        }
        assert!(saved.snapshot().unwrap() == replay.snapshot().unwrap());
    }

    #[test]
    fn launch_stands_resume_held_and_release_on_the_same_tick() {
        for start in [Start::Pad, Start::Runway] {
            let mut craft = if start == Start::Runway {
                Craft::decode(include_str!("../../examples/survey-plane.craft")).unwrap()
            } else {
                Craft::decode("KSP25 0 0 AaBaCaDa#0 1,625,0,0").unwrap()
            };
            craft.toggle_auto_stands();
            let mut live = Session::recorded(craft, start).unwrap();
            live.command(Command::Suspend(true));
            let mut restored = Session::from_snapshot(&live.snapshot().unwrap()).unwrap();
            assert_eq!(
                live.run.sim.launch_stands(),
                restored.run.sim.launch_stands()
            );
            for session in [&mut live, &mut restored] {
                assert!(session.run.sim.launch_stands().is_some());
                assert!((session.run.sim.altitude() - 0.3048).abs() < 0.002);
                session.command(Command::Suspend(false));
                session.command(Command::Stage);
                session.tick();
                assert!(session.run.sim.launch_stands().is_none());
                session.command(Command::Suspend(true));
            }
            let expected = live.snapshot().unwrap();
            assert!(restored.snapshot().unwrap() == expected);
            let replay = live.recording().unwrap().clone().resume().unwrap();
            assert!(replay.snapshot().unwrap() == expected);
        }
    }

    #[test]
    fn custom_airfoil_survives_runway_snapshot_and_recorded_replay() {
        use crate::craft::Airfoil;
        use crate::recording::Recording;
        let mut craft = Craft::decode(include_str!("../../examples/survey-plane.craft")).unwrap();
        let wing = (0..craft.logical_len())
            .find(|&i| {
                craft
                    .config(i)
                    .and_then(|c| c.wing)
                    .is_some_and(|w| !w.movable())
            })
            .unwrap();
        let mut config = craft.config(wing).unwrap();
        config.wing.as_mut().unwrap().airfoil = Some(Airfoil::CAMBERED);
        craft.set_config(wing, config).unwrap();
        assert_eq!(
            Craft::decode(&craft.encode()).unwrap().config(wing),
            Some(config)
        );
        let mut live = Session::recorded(craft, Start::Runway).unwrap();
        live.command(Command::Throttle(0.6));
        for _ in 0..30 {
            live.tick();
        }
        live.command(Command::Suspend(true));
        let mut restored = Session::from_snapshot(&live.snapshot().unwrap()).unwrap();
        assert!(
            restored
                .run
                .sim
                .display_group()
                .instances
                .iter()
                .any(|instance| instance
                    .wing
                    .is_some_and(|w| w.airfoil == Some(Airfoil::CAMBERED)))
        );
        for session in [&mut live, &mut restored] {
            session.command(Command::Suspend(false));
            session.command(Command::Throttle(1.));
            for _ in 0..60 {
                session.tick();
            }
            session.command(Command::Suspend(true));
        }
        let bytes = live.recording().unwrap().encode().unwrap();
        let replay = Recording::decode(&bytes).unwrap().resume().unwrap();
        let expected = live.snapshot().unwrap();
        assert!(restored.snapshot().unwrap() == expected);
        assert!(replay.snapshot().unwrap() == expected);
    }

    #[test]
    fn resume_program_and_suit_controllers_at_the_saved_tick() {
        let craft = Craft::decode(include_str!("../../examples/vernier.craft")).unwrap();
        let mut pilot = Session::recorded(craft, Start::Orbit(Body::Earth)).unwrap();
        pilot.command(Command::Program {
            revision: pilot.run.sim.topology_revision(),
            code: Program::compile(include_str!("../../examples/vernier.pilot"))
                .unwrap()
                .into(),
        });
        pilot.tick();
        assert!(pilot.run.computer().active());
        let boarding = Session::recorded(Craft::default(), Start::Boarding).unwrap();
        assert!(boarding.run.sim.suit().is_some());
        for mut original in [pilot, boarding] {
            original.command(Command::Suspend(true));
            let tape = original.recording().unwrap();
            let mut restored = Session::from_snapshot(&original.snapshot().unwrap()).unwrap();
            assert_eq!(restored.recording(), Err(Error::Unrecorded));
            let mut replayed = tape.clone().resume().unwrap();
            for s in [&mut restored, &mut replayed] {
                s.command(Command::Suspend(false));
                for _ in 0..60 {
                    s.tick();
                }
                s.command(Command::Suspend(true));
            }
            assert!(restored.snapshot().unwrap() == replayed.snapshot().unwrap());
        }
    }

    #[test]
    fn boarding_with_other_vessels_and_free_eva_preserve_the_roster() {
        use crate::{flight::Vec3, recording::Edit, terrain::Terrain};
        let orbiter = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut s = Session::new(orbiter, Start::Orbit(Body::Earth)).unwrap();
        s.command(Command::Eva);
        assert!(s.run.sim.can_board());
        s.command(Command::Suspend(true));
        let mut s = Session::from_snapshot(&s.snapshot().unwrap()).unwrap();
        assert_eq!(s.run.sim.eva().unwrap().motion, Motion::Jetpack);
        assert_eq!(s.vessels.len(), 1);
        s.command(Command::Suspend(false));
        s.command(Command::Board);
        s.command(Command::Suspend(true));
        s.edit(Edit::Launch {
            name: "Boarding".into(),
            craft: Box::default(),
            orbit: None,
            boarding: true,
        })
        .unwrap();
        let mut terrain = Terrain::default();
        terrain.excavate(Body::Moon, Vec3::X, 16., 2.).unwrap();
        s.command(Command::Terrain(terrain));
        let restored = Session::from_snapshot(&s.snapshot().unwrap()).unwrap();
        assert_eq!(restored.vessels.len(), 2);
        assert_eq!(restored.run.sim.eva().unwrap().motion, Motion::AccessArm);
        let f = &restored.run.sim;
        assert!(f.suit().unwrap().terrain().same_snapshot(f.terrain()));
    }

    #[test]
    fn mixed_terrain_survives_recording_and_snapshot() {
        use crate::{flight::Vec3, recording::Recording, terrain::Terrain};
        let craft = Craft::decode("KSP7 0 AaBa").unwrap();
        let mut live = Session::recorded(craft, Start::Orbit(Body::Earth)).unwrap();
        live.command(Command::Suspend(true));
        let mut ground = Terrain::default();
        let p = Vec3::Y * Body::Moon.radius();
        ground.crater(Body::Moon, p, 4.).unwrap();
        ground
            .trough(Body::Moon, p, p + Vec3::X * 20., 0.8, 0.1)
            .unwrap();
        let bytes = ground.encode();
        live.command(Command::Terrain(ground));
        let tape = live.recording().unwrap().encode().unwrap();
        let replay = Recording::decode(&tape).unwrap().resume().unwrap();
        let restored = Session::from_snapshot(&live.snapshot().unwrap()).unwrap();
        for session in [&live, &replay, &restored] {
            assert_eq!(session.run.sim.terrain().encode(), bytes);
        }
    }

    #[test]
    fn terrain_cut_beneath_landed_craft_survives_snapshot() {
        use crate::{flight::Status, terrain::Terrain};

        let craft = Craft::decode(include_str!("../../examples/survey-rover.craft")).unwrap();
        let mut live = Session::recorded(craft, Start::Runway).unwrap();
        for _ in 0..60 {
            live.tick();
        }
        assert_eq!(live.run.sim.status, Status::Landed);
        let height = live.run.sim.center_altitude();
        let body = live.run.sim.body;
        let fixed = body.rotation().carry(live.run.sim.up(), -live.run.sim.time);
        live.command(Command::Suspend(true));

        // The same cut on the opposite hemisphere must leave the
        // runway and its stationary support intact.
        for (direction, local) in [(fixed * -1., false), (fixed, true)] {
            let mut original = live.clone();
            let mut terrain = Terrain::default();
            terrain.excavate(body, direction, 16., 0.5).unwrap();
            original.command(Command::Terrain(terrain));
            let after = if local {
                Status::Flying
            } else {
                Status::Landed
            };
            assert_eq!(original.run.sim.status, after);
            let saved = original.snapshot().unwrap();
            let mut restored = Session::from_snapshot(&saved).unwrap();
            assert_eq!(restored.run.sim.status, after);
            assert!(saved == restored.snapshot().unwrap());
            for s in [&mut original, &mut restored] {
                s.command(Command::Suspend(false));
            }
            for _ in 0..600 {
                assert_eq!(original.tick(), restored.tick());
                let a = &original.run.sim;
                let b = &restored.run.sim;
                assert_eq!(
                    (a.time, a.pos, a.vel, a.status),
                    (b.time, b.pos, b.vel, b.status)
                );
                if !local {
                    assert_eq!(a.status, Status::Landed);
                }
            }
            let f = &original.run.sim;
            assert!((f.time - live.run.sim.time - 10.).abs() < 1e-8);
            assert_eq!(f.status, Status::Landed);
            let drop = height - f.center_altitude();
            if local {
                assert!(drop > 0.1 && drop <= 0.5, "{drop}");
            } else {
                assert!(drop.abs() < 1e-6, "{drop}");
            }
            assert!(f.altitude() < 0.01);
            original.command(Command::Suspend(true));
            restored.command(Command::Suspend(true));
            assert!(original.snapshot().unwrap() == restored.snapshot().unwrap());
        }
    }

    #[test]
    fn snapshot_requires_a_suspended_writer_and_matching_schema_model_and_catalogue() {
        let mut s = Session::new(Craft::default(), Start::Pad).unwrap();
        assert_eq!(s.snapshot(), Err(Error::Stopped));
        s.command(Command::Suspend(true));
        let bytes = s.snapshot().unwrap();
        let load = |data: &[u8]| Session::from_snapshot(data).map(drop);
        assert_eq!(load(&bytes), Ok(()));
        for (offset, error) in [(3, Error::Format), (4, Error::Model), (8, Error::Model)] {
            let mut bad = bytes.clone();
            bad[offset] ^= 0x80;
            assert_eq!(load(&bad), Err(error));
        }
        assert!(load(&bytes[..bytes.len() - 1]).is_err());
        let mut trailing = bytes;
        trailing.push(0);
        assert!(load(&trailing).is_err());
    }
}
