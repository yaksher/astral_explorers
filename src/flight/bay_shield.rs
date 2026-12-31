//! Sample the same entry at the same instant with either door command.
//! Let the writer integrate its own loads and eight-zone heat stores.
use super::*;
use crate::{
    craft::{Placement, Pose, Socket, Source},
    pilot::{Command, Run},
    recording::Session,
};

fn vector([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x.into(), y.into(), z.into())
}

fn payload(bay: Part, base: Part) -> Craft {
    let mut craft = Craft::empty();
    for part in [
        Part::Capsule,
        bay,
        base,
        Part::Split,
        Part::Tank,
        Part::Engine,
    ] {
        craft.insert(part, craft.stack_len()).unwrap();
    }
    // Seat the battery on the cradle and the solar tile on the battery.
    for (host, part) in [(1, Part::BrickCell), (6, Part::TileSolar)] {
        let parent = craft.check().instances()[host];
        let z = if parent.part.bay() {
            let floor = parent.bay_plates().find(|p| p.floor).unwrap();
            floor.center[2] + 0.5 * floor.size[2]
        } else {
            0.5 * parent.wall_depth()
        };
        let point = parent.point([0., -0.5 * parent.height(), z]);
        let socket = Socket::pick(parent, vector(point), Vec3::Z, false).unwrap();
        let seat = Placement::Skin {
            host,
            socket,
            copies: 1,
            mirror: false,
        };
        craft = craft.placed(Source::New(part), seat, false).unwrap().0;
    }
    let saved = Craft::decode(&craft.encode()).unwrap();
    assert_eq!(saved, craft);
    saved
}

fn entry(craft: &Craft, crossflow: f64) -> Session {
    let mut f = Flight::try_new(craft).unwrap();
    f.launch();
    f.ground.release();
    f.set_throttle(0.);
    f.set_sas(false);
    f.pos = Vec3::Y * (EARTH_RADIUS + 47_000.);
    f.vel = Body::Earth.surface_velocity(f.pos) + Vec3::new(0., -1800., crossflow);
    Session::unrecorded(Run::new(f))
}

fn doors(s: &mut Session, open: bool) {
    let f = &s.run().sim;
    let action = PartAction::Deploy(open);
    let mut offered = false;
    f.part_controls(1, |a| offered |= a == action);
    assert!(offered);
    let id = f.part_id(1).unwrap() as u32;
    s.command(Command::Part { id, action });
    assert_eq!(s.run().sim.display_group().instances[1].deployed, open);
}

fn checkpoint(s: &mut Session) -> Vec<u8> {
    s.command(Command::Suspend(true));
    let bytes = s.snapshot().unwrap();
    s.command(Command::Suspend(false));
    bytes
}

fn drag(f: &Flight) -> Vec<f64> {
    f.aerodynamic_loads().map(|l| l.drag.len()).collect()
}

fn check_tick(s: &mut Session, open: bool) {
    let f = &s.run().sim;
    let row = f.stages.len() - 1;
    let parts = &f.display_group().instances;
    assert_eq!(parts[1].deployed, open);
    let first = parts.len() - 2;
    let drag = drag(f);
    assert!(drag[1] > 0.);
    for (slot, id) in [(first, 6), (first + 1, 7)] {
        assert_eq!(f.part_id(slot), Some(id));
        assert_eq!(f.airframe.sheltered(row, slot), !open);
        if open {
            assert!(drag[slot] > 0.);
        } else {
            assert_eq!(drag[slot], 0.);
        }
    }
    assert!(f.sunlit());
    assert_eq!(f.panel_generation(first + 1) > 0., open);
    let start = f.time;
    s.tick();
    let f = &s.run().sim;
    assert!((f.time - start - CONTROL_DT).abs() < 1e-12);
    for slot in first..first + 2 {
        let watts = f.attitude.absorbed[slot];
        if open {
            assert!(watts > 0.);
        } else {
            assert_eq!(watts, 0.);
            assert_eq!(f.attitude.incident[slot], [0.; 8]);
        }
    }
    if start == 0. {
        eprintln!(
            "{} open {open}, battery/tile drag N {:?}, absorbed W {:?}",
            f.display_group().instances[1].part.spec().label,
            &drag[first..],
            &f.attitude.absorbed[first..first + 2]
        );
    }
}

#[test]
fn matched_entry_and_restored_staging_keep_the_payload_sheltered_only_when_closed() {
    for bay in [Part::ServiceBay, Part::CargoBay] {
        let mut closed = entry(&payload(bay, Part::HeatShield), 400.);
        // Branch again at each sample. The extra drag must not change
        // the altitude, speed, spin or thermal history of the next comparison.
        for sample in 0..3 {
            if sample > 0 {
                for _ in 0..14 {
                    closed.tick();
                }
            }
            let mut open = closed.clone();
            doors(&mut open, true);
            let a = &open.run().sim;
            let b = &closed.run().sim;
            assert_eq!(
                (a.time, a.pos, a.vel, a.mass()),
                (b.time, b.pos, b.vel, b.mass())
            );
            check_tick(&mut closed, false);
            check_tick(&mut open, true);
            for slot in [6, 7] {
                let heat = |s: &Session| s.run().sim.part_heat(slot).unwrap().mean_kelvin();
                assert!(heat(&open) > heat(&closed));
            }
        }
        for open in [false, true] {
            let mut live = closed.clone();
            if open {
                doors(&mut live, true);
            }
            check_tick(&mut live, open);
            let mut restored = Session::from_snapshot(&checkpoint(&mut live)).unwrap();
            restored.command(Command::Suspend(false));
            for s in [&mut live, &mut restored] {
                check_tick(s, open);
                s.command(Command::Stage);
                assert_eq!(s.run().sim.debris().len(), 1);
                check_tick(s, open);
                doors(s, !open);
                check_tick(s, !open);
            }
            assert!(checkpoint(&mut live) == checkpoint(&mut restored));
        }
    }
}

#[test]
fn protruding_child_remains_exposed_above_a_sheltered_mount() {
    let mut craft = payload(Part::ServiceBay, Part::HeatShield);
    craft
        .set_pose(
            7,
            Pose {
                offset: [0, 40, 0],
                ..Pose::default()
            },
        )
        .unwrap();
    let mut s = entry(&craft, 400.);
    let f = &s.run().sim;
    let drag = drag(f);
    assert_eq!(drag[6], 0.);
    assert!(drag[7] > 0. && f.panel_generation(7) > 0.);
    s.tick();
    assert_eq!(s.run().sim.attitude.absorbed[6], 0.);
    assert!(s.run().sim.attitude.absorbed[7] > 0.);
}

#[test]
fn bay_door_commands_move_the_collision_plates_to_the_drawn_end_stops() {
    for part in [Part::ServiceBay, Part::CargoBay] {
        let mut craft = Craft::empty();
        craft.insert(Part::Capsule, 0).unwrap();
        craft.insert(part, 1).unwrap();
        craft.tilt(1, [27, -19, 33]).unwrap();
        let mut s = entry(&craft, 400.);
        for open in [false, true, false] {
            if s.run().sim.display_group().instances[1].deployed != open {
                doors(&mut s, open);
            }
            let f = &s.run().sim;
            let bay = f.display_group().instances[1];
            let mut solids = f
                .ground
                .hulls
                .last()
                .unwrap()
                .solids()
                .iter()
                .filter(|s| s.slot == 1);
            for p in bay.bay_plates() {
                let piece = solids.next().unwrap().piece;
                let center = vector(bay.point(p.center));
                assert!((piece.bounds().0 - center).len() < 1e-6);
                let up = vector(bay.direction([0., 1., 0.]));
                for axis in [up, up * -1.] {
                    let reach = (piece.support(axis) - center).dot(axis);
                    assert!((reach - 0.5 * f64::from(bay.height())).abs() < 1e-6);
                }
            }
            assert!(solids.next().is_none());
        }
    }
}

#[test]
fn matching_ceramic_shield_covers_the_service_bay_on_axial_entry() {
    use crate::craft::TankShape;
    let mut craft = Craft::empty();
    for part in [Part::Capsule, Part::ServiceBay, Part::HeatShield] {
        craft.insert(part, craft.stack_len()).unwrap();
    }
    for diameter in [1_250_000, 750_000] {
        let mut cfg = craft.config(2).unwrap();
        cfg.tank = Some(TankShape {
            top_um: diameter,
            bottom_um: diameter,
            ..TankShape::for_part(Part::HeatShield).unwrap()
        });
        craft.set_config(2, cfg).unwrap();
        let mut s = entry(&craft, 0.);
        let drag = drag(&s.run().sim);
        s.tick();
        let watts = &s.run().sim.attitude.absorbed;
        assert!(drag[2] > 0. && watts[2] > 0.);
        if diameter == 1_250_000 {
            assert_eq!((drag[1], watts[1]), (0., 0.));
        } else {
            assert!(drag[1] > 0. && watts[1] > 0.);
        }
    }
}

#[test]
fn jettison_releases_the_outer_shell_but_keeps_the_inner_bay_closed() {
    let mut craft = payload(Part::ServiceBay, Part::Fairing);
    for (staged, release) in [
        (true, Command::Stage),
        (true, Command::Jettison),
        (false, Command::Jettison),
    ] {
        let mut cfg = craft.config(2).unwrap();
        cfg.fairing.as_mut().unwrap().staged = staged;
        craft.set_config(2, cfg).unwrap();
        let mut s = entry(&craft, 400.);
        assert!(s.run().sim.has_fairing());
        assert_eq!(
            s.run().sim.aerodynamic_loads().nth(1).unwrap().drag,
            Vec3::ZERO
        );
        s.command(release);
        assert!(!s.run().sim.has_fairing());
        check_tick(&mut s, false);
        let mut restored = Session::from_snapshot(&checkpoint(&mut s)).unwrap();
        restored.command(Command::Suspend(false));
        for run in [&mut s, &mut restored] {
            check_tick(run, false);
            run.command(Command::Stage);
            assert_eq!(run.run().sim.debris().len(), 1);
            check_tick(run, false);
            doors(run, true);
            check_tick(run, true);
        }
        assert!(checkpoint(&mut s) == checkpoint(&mut restored));
    }
}
