//! Offline example for the Kite transport gear check. Run from the engine root.
use astral_explorers::{
    craft::{Craft, Part},
    flight::{
        Cue, Event, Flight, Gear, Hold, PanelClearance, Status, Vec3,
        gear::{Clearance, Travel},
    },
    pilot::{Command, Sticks},
    recording::{Recording, Session, Start},
};
use std::{
    env, fs,
    io::{BufWriter, Write},
    path::Path,
};

const FORK: u32 = 1750;
const LEGS: [usize; 3] = [11, 12, 13];

fn command(key: &str) -> Command {
    match key {
        "stability" => Command::Hold(Hold::Stability),
        "gear" => Command::Gear,
        "Z" => Command::Throttle(1.),
        "X" => Command::Throttle(0.),
        "22%" => Command::Throttle(0.22),
        "S" | "W" | "E" | "Q" | "-" => Command::Sticks(Sticks {
            pitch: i8::from(key == "S") - i8::from(key == "W"),
            roll: i8::from(key == "E") - i8::from(key == "Q"),
            ..Sticks::default()
        }),
        _ => panic!("unknown edge {key}"),
    }
}

fn vec([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x.into(), y.into(), z.into())
}

// Structural force transmitted across the fitting. This excludes the load carried
// by the leg's own mass and is not the ground reaction.
fn mounts(f: &Flight) -> [f64; 3] {
    LEGS.map(|id| {
        f.attachment_loads()
            .find(|a| a.slots.contains(&id))
            .unwrap()
            .force
            .len()
            / 1000.
    })
}

fn inspect(craft: &Craft) {
    let mut edit = craft.clone();
    let mut tank = craft.config(3).unwrap();
    assert_eq!(tank.fuel, 9);
    tank.fuel = 8;
    edit.set_config(3, tank).unwrap();
    let edited = Craft::decode(&edit.encode()).unwrap();
    assert!(edited.check().mass < craft.check().mass);
    edit.set_config(3, craft.config(3).unwrap()).unwrap();
    assert_eq!(&edit, craft);
    assert_eq!(Craft::decode(&craft.encode()).unwrap(), *craft);
    let report = craft.check();
    report.stages().unwrap();
    let parts = report.instances();
    assert_eq!(parts.len(), 16);
    assert_eq!(craft.struts().len(), 2);
    assert_eq!(parts[12].index, parts[13].index);
    assert!((parts[12].center()[0] + parts[13].center()[0]).abs() < 1e-5);
    let gear = Clearance::check(craft, &report, 0).unwrap();
    assert_eq!(gear.wheels, 3);
    assert!(matches!(gear.travel, Travel::Clear));
    for id in [6, 7, 8] {
        assert_eq!(
            PanelClearance::check(parts, id).unwrap().limits,
            [None, None]
        );
    }
    let mut idle = Session::recorded(craft.clone(), Start::Runway).unwrap();
    let f = &idle.run().sim;
    let cg = f.center_and_spin().0;
    let local_up = Vec3::new(
        f.right().dot(f.up()),
        f.direction().dot(f.up()),
        f.right().cross(f.direction()).dot(f.up()),
    );
    let height = |p: Vec3| f.center_altitude() + (p - cg).dot(local_up);
    let mut clearance = f64::INFINITY;
    for p in parts.iter().filter(|p| !p.part.retractable_wheel()) {
        // The neutral panel's bounding box includes the sweep offset. Boxes for
        // axial members enclose the wider of both faces.
        let chord = p.wing.map_or(p.height() as f64, |w| {
            w.root().max(w.tip()) + 2. * w.sweep_offset().abs()
        });
        let extents = [p.width() as f64, chord, p.wall_depth() as f64];
        let mut gap = height(vec(p.center()));
        for (axis, width) in extents.into_iter().enumerate() {
            let mut unit = [0.; 3];
            unit[axis] = 1.;
            gap -= 0.5 * width * vec(p.direction(unit)).dot(local_up).abs();
        }
        clearance = clearance.min(gap);
    }
    assert!(clearance > 1. && f.altitude() > 0.);
    println!(
        "wet_kg {:.3} fuel_kg {:.3} cg_m {:.4?} clearance_m {:.5} airframe_box_min_m {:.4}",
        f.mass(),
        f.propellants(3).unwrap()[0],
        cg,
        f.altitude(),
        clearance
    );
    // Lowest nominal shoulder of each deployed assembly on the runway tangent.
    let contact = LEGS.map(|id| {
        let p = parts[id];
        assert_eq!(p.part, Part::CondorGear);
        let spec = p.part.spec();
        let tyre = spec.wheels();
        let arm = 0.5 * spec.mount_depth - tyre.radius;
        let mut low = vec(p.center());
        for x in tyre.centers(spec.width) {
            for sign in [-0.5, 0.5] {
                for i in 0..16 {
                    let (s, c) = (i as f32 * std::f32::consts::TAU / 16.).sin_cos();
                    let q = vec(p.center())
                        + vec(p.direction([
                            x + sign * tyre.tread,
                            tyre.radius * s,
                            arm + tyre.radius * c,
                        ]));
                    if height(q) < height(low) {
                        low = q;
                    }
                }
            }
        }
        assert!(height(low).abs() < 0.01);
        let long = (low - cg).dot(Vec3::X.cross(local_up)) * -1.;
        println!(
            "slot {id} shoulder_gap_m {:.6} forward_m {long:.4} lateral_m {:.4}",
            height(low),
            low.x - cg.x
        );
        long
    });
    let nose = -contact[1] / (contact[0] - contact[1]);
    assert!((0.05..0.2).contains(&nose) && (contact[1] - contact[2]).abs() < 1e-4);
    println!(
        "level_support_nose_fraction {nose:.5} each_main {:.5}",
        (1. - nose) / 2.
    );
    for _ in 0..60 {
        idle.tick();
    }
    let f = &idle.run().sim;
    assert_eq!(f.status, Status::Landed);
    assert_eq!(f.stress.damage, 0.);
    assert!(mounts(f).iter().all(|v| *v > 0.));
    println!(
        "idle_60_mount_kN {:.4?} yield {:.6}",
        mounts(f),
        f.stress.utilization
    );
}

fn collect(f: &Flight, events: &mut Vec<Event>) {
    let last = events.last().map_or(0, |e| e.id);
    events.extend(f.events().iter().filter(|e| e.id > last));
}

fn main() {
    let out = env::args_os().nth(1).unwrap();
    let out = Path::new(&out);
    fs::create_dir(out).unwrap();
    let craft = Craft::decode(&fs::read_to_string("examples/kite.craft").unwrap()).unwrap();
    inspect(&craft);
    let mut common = None;
    let cases = fs::read_to_string("examples/kite-cases.txt").unwrap();
    let mut samples = BufWriter::new(fs::File::create(out.join("ticks.csv")).unwrap());
    let mut contacts = BufWriter::new(fs::File::create(out.join("contacts.csv")).unwrap());
    writeln!(samples,"case,tick,s,x_m,z_m,h_m,horizontal_m_s,vertical_m_s,air_m_s,pitch_deg,bank_deg,track_deg,kg,cg_aft_m,gear,g,utilization,joint_damage,impact_pct,crew_strain,nose_kN,right_kN,left_kN,status").unwrap();
    writeln!(
        contacts,
        "case,tick,s,kind,code,x_m,z_m,paved,forward_m,right_m,closing_m_s,impulse_Ns"
    )
    .unwrap();
    for line in cases
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        let mut fields = line.split_ascii_whitespace();
        let name = fields.next().unwrap();
        assert!(matches!(name, "gentle" | "hard" | "early"));
        assert_eq!(fields.next(), Some("kite"));
        let limit = fields.next().unwrap().parse::<u32>().unwrap();
        let mut edges = fields
            .map(|e| {
                let (t, k) = e.split_once(':').unwrap();
                (t.parse::<u32>().unwrap(), k)
            })
            .peekable();
        let mut s = Session::recorded(craft.clone(), Start::Runway).unwrap();
        let mut restored = None;
        let mut events = vec![];
        let mut first = std::collections::BTreeMap::new();
        for tick in 0..=limit {
            let f = &s.run().sim;
            assert_eq!(f.pilot_slot(), Some(1));
            assert!(!f.blacked_out() && !f.gear_jammed());
            assert_eq!(f.parts_lost, 0);
            assert_eq!(f.heat_damage(), 0.);
            assert!(f.last_break.is_none());
            assert_eq!(f.status == Status::Landed, tick == limit);
            let fixed = |v: Vec3, t| v.rotated(Vec3::Z, f.body.angular_speed() * t);
            let pos = fixed(f.pos, f.time);
            let v = f.surface_velocity();
            let pitch = f.direction().dot(f.up()).asin().to_degrees();
            let bank = f
                .right()
                .dot(f.up())
                .atan2(f.right().cross(f.direction()).dot(f.up()))
                .to_degrees();
            let track = v
                .dot(f.up().cross(f.east()))
                .atan2(v.dot(f.east()))
                .to_degrees();
            let [n, r, l] = mounts(f);
            let impact = f.impact_damage().iter().max().unwrap();
            for a in f.attachment_loads().filter(|a| a.damage > 0.) {
                first.entry(format!("joint {:?}", a.slots)).or_insert(tick);
            }
            for (id, &pct) in f
                .impact_damage()
                .iter()
                .enumerate()
                .filter(|(_, pct)| **pct > 0)
            {
                first.entry(format!("impact slot {id}")).or_insert(tick);
                assert!(pct <= 100);
            }
            assert!(LEGS.iter().all(|id| f.part_gear(*id) == f.gear()));
            if tick == 794 {
                assert_eq!(f.gear(), Gear::Stowed);
            }
            if tick >= 1344 {
                assert_eq!(f.gear(), Gear::Deployed);
            }
            writeln!(samples,
"{name},{tick},{:.7},{:.5},{:.5},{:.6},{:.5},{:.5},{:.5},{pitch:.5},{bank:.5},{track:.5},{:.4},{:.5},{:.8},{:.5},{:.8},{:.10e},{impact},{:.10e},{n:.5},{r:.5},{l:.5},{:?}",
                f.time, pos.x, pos.z, f.altitude(), f.horizontal_speed(), f.vertical_speed(),
                f.air_data().unwrap().speed, f.mass(), -f.center_and_spin().0.y, f.gear().fraction(),
                f.load_g, f.stress.utilization, f.stress.damage, f.crew_strain(), f.status
            ).unwrap();
            let before = events.len();
            collect(f, &mut events);
            for e in &events[before..] {
                let (kind, part, closing, impulse) = match e.cue {
                    Cue::Impact {
                        part,
                        other: None,
                        closing,
                        impulse,
                        ..
                    } => ("impact", part, closing, impulse),
                    Cue::Slide {
                        part, other: None, ..
                    } => ("slide", part, 0., 0.),
                    Cue::Failure { .. } | Cue::Fracture => panic!("failure at {tick}"),
                    _ => continue,
                };
                let p = fixed(e.pos, e.time);
                // Transport the mark with Earth from event time to tick end.
                // These axes help distinguish the nose leg from the two mains.
                let d = e
                    .pos
                    .rotated(Vec3::Z, f.body.angular_speed() * (e.time - f.time))
                    - f.pos;
                writeln!(contacts,
"{name},{tick},{:.7},{kind},{},{:.4},{:.4},{},{:.4},{:.4},{closing:.6},{impulse:.4}",
                    e.time, part.spec().code, p.x, p.z, f.terrain().paved(e.pos.normalized(), e.time),
                    d.dot(f.direction()), d.dot(f.right())
                ).unwrap();
            }
            if tick == limit {
                assert!(f.surface_velocity().len() < 1e-6);
                break;
            }
            if tick == FORK {
                let mut paused = s.clone();
                paused.command(Command::Suspend(true));
                let raw = paused.snapshot().unwrap();
                assert!(common.get_or_insert_with(|| raw.clone()) == &raw);
                let mut resume = Session::from_snapshot(&raw).unwrap();
                assert!(resume.snapshot().unwrap() == raw);
                resume.command(Command::Suspend(false));
                restored = Some(resume);
            }
            while let Some((_, key)) = edges.next_if(|(at, _)| *at == tick) {
                s.command(command(key));
                if let Some(r) = &mut restored {
                    r.command(command(key));
                }
            }
            assert!(s.run().running());
            s.tick();
            if let Some(r) = &mut restored {
                r.tick();
            }
        }
        assert!(edges.next().is_none());
        s.command(Command::Suspend(true));
        let final_state = s.snapshot().unwrap();
        for (damage, tick) in first {
            println!("{name} {damage} first_tick {tick}");
        }
        let mut resume = restored.unwrap();
        resume.command(Command::Suspend(true));
        assert!(resume.snapshot().unwrap() == final_state);
        let raw = s.recording().unwrap().encode().unwrap();
        fs::write(out.join(format!("{name}.kmr")), &raw).unwrap();
        let tape = Recording::decode(&raw).unwrap();
        assert_eq!(tape.ticks(), limit);
        let mut replay = tape.playback().unwrap();
        let mut history = vec![];
        while replay.advance().unwrap() {
            collect(&replay.run().sim, &mut history);
        }
        assert_eq!(history, events);
        assert!(replay.branch().snapshot().unwrap() == final_state);
        println!(
            "{name} {limit} ticks, {} events, replay and restore match",
            events.len()
        );
    }
    samples.flush().unwrap();
    contacts.flush().unwrap();
}
