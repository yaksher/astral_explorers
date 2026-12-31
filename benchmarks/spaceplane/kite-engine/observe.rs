// Append to the unchanged heavy-flight/trial.rs preamble in the private archive.
// Keep its command semantics, preflight, mounts and event collection. A historical
// tick limit is a comparison boundary, not an assertion about the new landing.
fn pilot(key: &str) -> Command {
    if let Some(value) = key.strip_suffix('%') {
        let percent = value.parse::<u8>().unwrap();
        assert!(percent <= 100);
        Command::Throttle(f64::from(percent) / 100.)
    } else if let Some(input) = key.strip_suffix('f') {
        let Command::Sticks(axes) = command(input) else {
            panic!("expected stick input");
        };
        Command::Sticks(axes.fine_steering())
    } else {
        command(key)
    }
}

fn main() {
    let out = env::args_os().nth(1).unwrap();
    let out = Path::new(&out);
    fs::create_dir(out).unwrap();
    let craft = Craft::decode(&fs::read_to_string("examples/kite.craft").unwrap()).unwrap();
    inspect(&craft);
    let mut common = None;
    let mut early = None;
    let plan = env::args_os()
        .nth(2)
        .unwrap_or_else(|| "examples/kite-cases.txt".into());
    let scout = env::args_os().nth(3).is_some_and(|arg| arg == "--scout");
    let cases = fs::read_to_string(plan).unwrap();
    let mut samples = BufWriter::new(fs::File::create(out.join("ticks.csv")).unwrap());
    let mut contacts = BufWriter::new(fs::File::create(out.join("contacts.csv")).unwrap());
    writeln!(samples, "case,tick,s,x_m,z_m,h_m,horizontal_m_s,vertical_m_s,air_m_s,pitch_deg,bank_deg,track_deg,kg,gear,g,utilization,joint_damage,impact_pct,crew_strain,nose_kN,right_kN,left_kN,pilot,blackout,jam,lost,heat,status,throttle,response").unwrap();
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
        assert!(name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'));
        assert_eq!(fields.next(), Some("kite"));
        let limit = fields.next().unwrap().parse::<u32>().unwrap();
        let mut edges = fields
            .map(|e| {
                let (t, k) = e.split_once(':').unwrap();
                let t = t.parse::<u32>().unwrap();
                assert!(t < limit);
                (t, k)
            })
            .peekable();
        let mut s = Session::recorded(craft.clone(), Start::Runway).unwrap();
        let mut restored = Vec::new();
        let mut events = vec![];
        let mut first = std::collections::BTreeMap::new();
        let mut ladder = false;
        let mut stop = None;
        for tick in 0..=limit + 3600 {
            let f = &s.run().sim;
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
            let ids: Vec<_> = (0..f.display_group().instances.len())
                .map(|slot| f.part_id(slot))
                .collect();
            let [n, r, l] = if f.parts_lost == 0 {
                mounts(f)
            } else {
                [f64::NAN; 3]
            };
            let response = ids
                .iter()
                .position(|id| *id == Some(5))
                .and_then(|i| f.engine_response(i))
                .unwrap_or(f64::NAN);
            let impact = f.impact_damage().iter().copied().max().unwrap_or(0);
            for a in f.attachment_loads().filter(|a| a.damage > 0.) {
                let pair = a.slots.map(|slot| ids[slot]);
                first.entry(format!("joint {pair:?}")).or_insert(tick);
            }
            for (slot, _) in f
                .impact_damage()
                .iter()
                .enumerate()
                .filter(|(_, pct)| **pct > 0)
            {
                first
                    .entry(format!("impact {:?}", ids[slot]))
                    .or_insert(tick);
            }
            if f.parts_lost > 0 {
                for id in 0..16 {
                    if !ids.contains(&Some(id)) {
                        first.entry(format!("missing {id}")).or_insert(tick);
                    }
                }
            }
            if f.status == Status::Landed {
                stop.get_or_insert(tick);
            }
            if f.gear() == Gear::Stowed {
                first.entry("stowed".into()).or_insert(tick);
            }
            if f.gear() == Gear::Deployed && first.contains_key("stowed") {
                first.entry("redeployed".into()).or_insert(tick);
            }
            writeln!(samples,
                "{name},{tick},{:.7},{:.5},{:.5},{:.6},{:.5},{:.5},{:.5},{pitch:.5},{bank:.5},{track:.5},{:.4},{:.8},{:.5},{:.8},{:.10e},{impact},{:.10e},{n:.5},{r:.5},{l:.5},{:?},{},{},{},{:.10e},{:?},{:.4},{response:.8}",
                f.time, pos.x, pos.z, f.altitude(), f.horizontal_speed(), f.vertical_speed(),
                f.air_data().unwrap().speed, f.mass(), f.gear().fraction(), f.load_g, f.stress.utilization,
                f.stress.damage, f.crew_strain(), f.pilot_slot(), f.blacked_out(), f.gear_jammed(),
                f.parts_lost, f.heat_damage(), f.status, f.throttle
            ).unwrap();
            let before = events.len();
            collect(f, &mut events);
            for e in &events[before..] {
                let (kind, code, closing, impulse) = match e.cue {
                    Cue::Impact {
                        part,
                        other: None,
                        closing,
                        impulse,
                        ..
                    } => ("impact", part.spec().code, closing, impulse),
                    Cue::Slide {
                        part, other: None, ..
                    } => ("slide", part.spec().code, 0., 0.),
                    Cue::Failure { part } => ("failure", part.spec().code, 0., 0.),
                    Cue::Fracture => ("fracture", 0, 0., 0.),
                    _ => continue,
                };
                let p = fixed(e.pos, e.time);
                let d = e
                    .pos
                    .rotated(Vec3::Z, f.body.angular_speed() * (e.time - f.time))
                    - f.pos;
                writeln!(contacts,
                    "{name},{tick},{:.7},{kind},{code},{:.4},{:.4},{},{:.4},{:.4},{closing:.6},{impulse:.4}",
                    e.time,p.x,p.z,f.terrain().paved(e.pos.normalized(),e.time),d.dot(f.direction()),d.dot(f.right())
                ).unwrap();
            }
            // The independent ladder stops at its original tick limit, crash or first
            // lost part. Preserve that exact tape even if the active ship can continue.
            if !scout
                && !ladder
                && (tick == limit || f.parts_lost > 0 || f.status == Status::Crashed)
            {
                let mut cutoff = s.clone();
                cutoff.command(Command::Suspend(true));
                fs::write(
                    out.join(format!("{name}-ladder.kmr")),
                    cutoff.recording().unwrap().encode().unwrap(),
                )
                .unwrap();
                ladder = true;
                println!("{name} ladder boundary {tick}");
            }
            if (scout && (tick >= limit || f.parts_lost > 0 || stop.is_some()))
                || f.status == Status::Crashed
                || !s.run().running()
                || (tick >= limit && f.status == Status::Landed)
            {
                break;
            }
            if !scout && (tick == 1200 || tick == FORK) {
                let mut paused = s.clone();
                paused.command(Command::Suspend(true));
                let raw = paused.snapshot().unwrap();
                let shared = if tick == FORK {
                    &mut common
                } else {
                    &mut early
                };
                assert!(shared.get_or_insert_with(|| raw.clone()) == &raw);
                let mut resume = Session::from_snapshot(&raw).unwrap();
                assert!(resume.snapshot().unwrap() == raw);
                resume.command(Command::Suspend(false));
                restored.push((tick, resume));
            }
            if tick == limit + 3600 {
                break;
            }
            while let Some((_, key)) = edges.next_if(|(at, _)| *at == tick) {
                s.command(pilot(key));
                for (_, r) in &mut restored {
                    r.command(pilot(key));
                }
            }
            s.tick();
            for (_, r) in &mut restored {
                r.tick();
            }
        }
        if scout {
            continue;
        }
        let end = s.recording().unwrap().ticks();
        println!(
            "{name} first Landed {stop:?}, final tick {end}, status {:?}, unapplied {:?}",
            s.run().sim.status,
            edges.collect::<Vec<_>>()
        );
        for (what, tick) in first {
            println!("{name} {what} first_tick {tick}");
        }
        s.command(Command::Suspend(true));
        let final_state = s.snapshot().unwrap();
        for (at, mut resume) in restored {
            resume.command(Command::Suspend(true));
            assert!(resume.snapshot().unwrap() == final_state);
            println!("{name} restored from {at}");
        }
        let raw = s.recording().unwrap().encode().unwrap();
        fs::write(out.join(format!("{name}.kmr")), &raw).unwrap();
        let tape = Recording::decode(&raw).unwrap();
        let mut replay = tape.playback().unwrap();
        let mut history = vec![];
        while replay.advance().unwrap() {
            collect(&replay.run().sim, &mut history);
        }
        assert_eq!(history, events);
        assert!(replay.branch().snapshot().unwrap() == final_state);
        println!("{name} {} events and replay match", events.len());
    }
    samples.flush().unwrap();
    contacts.flush().unwrap();
}
