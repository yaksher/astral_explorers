//! Take off on the real airframes and exercise their picked mounts under load.
use astral_explorers::{
    craft::{Craft, Part, Placement, Socket, Source},
    flight::{Gear, Hold, Status, Vec3},
    pilot::{Command, Sticks},
    recording::{Recording, Session, Start},
};

fn vector(p: [f32; 3]) -> Vec3 {
    let [x, y, z] = p.map(f64::from);
    Vec3::new(x, y, z)
}

fn weighted_spear() -> Craft {
    let c = Craft::decode(include_str!("../examples/sonic-jet.craft")).unwrap();
    // A pair of 100 kg blocks on the 1.9 m barrel, 1 m ahead of its centre.
    let host = c.check().instances()[3];
    let point = vector(host.point([0.57, -1.25, 0.76]));
    let normal = vector(host.direction([0.6, 0., 0.8]));
    let socket = Socket::pick(host, point, normal, false).unwrap();
    let (c, id) = c
        .placed(
            Source::New(Part::TrimBlock),
            Placement::Skin {
                host: 3,
                socket,
                copies: 2,
                mirror: true,
            },
            false,
        )
        .unwrap();
    assert_eq!(c.config(id).unwrap().dry(Part::TrimBlock), 100.);
    c
}

#[test]
fn skin_loads_in_flight() {
    let wren = Craft::decode(include_str!(
        "../benchmarks/spaceplane/panels/wren-panels.craft"
    ))
    .unwrap();
    let out = std::env::var_os("ASTRAL_TEST_SKIN_EXPORT").map(std::path::PathBuf::from);
    let mut max_error = [0_f64; 2];
    for (name, c, start) in [("wren", wren, 1200), ("spear", weighted_spear(), 600)] {
        assert_eq!(Craft::decode(&c.encode()).unwrap(), c);
        if let Some(dir) = &out {
            std::fs::write(dir.join(format!("{name}.craft")), c.encode()).unwrap();
        }
        let first = c.check().instances().len() - 2;
        let mut s = Session::recorded(c, Start::Runway).unwrap();
        if name == "spear" {
            s.command(Command::Hold(Hold::Stability));
        }
        s.command(Command::Throttle(1.));
        for t in 0..start {
            if name == "spear" {
                // Same cold departure as the stock gear cycle. The two
                // trim blocks stay on for rotation and both load cases.
                match t {
                    250 => s.command(Command::Sticks(Sticks {
                        pitch: 1,
                        ..Sticks::default()
                    })),
                    315 => s.command(Command::Sticks(Sticks::default())),
                    399 => {
                        assert!(s.run().sim.altitude() > 20.);
                        s.command(Command::Gear);
                    }
                    _ => {}
                }
            }
            s.tick();
            if name == "spear" {
                let f = &s.run().sim;
                assert_eq!(f.status, Status::Flying);
                assert!(f.impact_damage().iter().all(|&d| d == 0));
                assert_eq!(f.stress.damage, 0.);
            }
        }
        let f = &s.run().sim;
        if name == "spear" {
            assert_eq!(f.gear(), Gear::Stowed);
        }
        println!(
            "{name} at {start}, {:.2} m clear, {:.2} m/s",
            f.altitude(),
            f.air_data().unwrap().speed
        );
        assert!(f.altitude() > 1. && f.parts_lost == 0);
        for (label, sticks) in [
            ("neutral", Sticks::default()),
            (
                "mixed",
                Sticks {
                    pitch: 1,
                    yaw: 1,
                    roll: 1,
                    ..Sticks::default()
                },
            ),
        ] {
            let mut run = s.clone();
            run.command(Command::Sticks(sticks));
            let mut peaks = [[0_f64; 3]; 2];
            for t in 0..120 {
                run.tick();
                let f = &run.run().sim;
                assert_eq!(f.status, Status::Flying);
                if f.parts_lost > 0 {
                    // Sustained full pitch, yaw and roll can break the Spear's
                    // port wing. Stop before compacted slots change meaning.
                    assert_eq!((name, label), ("spear", "mixed"));
                    assert!(t >= 12 && f.parts_lost == 1);
                    assert!(
                        (0..f.display_group().instances.len()).all(|i| f.part_id(i) != Some(7))
                    );
                    println!("wing lost on tick {}", start + t + 1);
                    break;
                }
                for (side, peak) in peaks.iter_mut().enumerate() {
                    let child = first + side;
                    let host = if name == "spear" { 3 } else { 4 + side };
                    let j = f
                        .attachment_loads()
                        .find(|l| l.slots == [host, child])
                        .unwrap();
                    let p = f.display_group().instances[child];
                    assert_eq!(j.damage, 0.);
                    let distance = (j.socket - vector(p.wall_seat())).len();
                    let normal = (j.normal - vector(p.direction([0., 0., 1.]))).len();
                    max_error[0] = max_error[0].max(distance);
                    max_error[1] = max_error[1].max(normal);
                    if t == 0 && label == "neutral" {
                        println!(
                            "{name} {:?} seat {distance:.9} m, normal difference {normal:.9}",
                            j.slots
                        );
                    }
                    for (best, value) in
                        peak.iter_mut()
                            .zip([j.force.len(), j.torque.len(), j.utilization()])
                    {
                        *best = best.max(value);
                    }
                }
            }
            assert_eq!(
                run.run().sim.parts_lost > 0,
                name == "spear" && label == "mixed"
            );
            println!("{name} {label} peak N, N m, ratio {peaks:.7?}");
            assert!(peaks.iter().all(|p| p[0] > 1. && p[1] > 0.));
            run.command(Command::Suspend(true));
            let saved = run.snapshot().unwrap();
            let mut restored = Session::from_snapshot(&saved).unwrap();
            for branch in [&mut run, &mut restored] {
                branch.command(Command::Suspend(false));
                for _ in 0..6 {
                    branch.tick();
                }
                branch.command(Command::Suspend(true));
            }
            let expected = run.snapshot().unwrap();
            assert!(restored.snapshot().unwrap() == expected);
            let raw = run.recording().unwrap().encode().unwrap();
            let replay = Recording::decode(&raw).unwrap().resume().unwrap();
            assert!(replay.snapshot().unwrap() == expected);
            if let Some(dir) = &out {
                std::fs::write(dir.join(format!("{name}-{label}.kss")), saved).unwrap();
                std::fs::write(dir.join(format!("{name}-{label}.kmr")), raw).unwrap();
            }
        }
    }
    assert!(max_error.iter().all(|e| *e < 2e-5), "{max_error:?}");
}
