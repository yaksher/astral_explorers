//! Headless, fixed control edges. Only Session owns the flight state.
use astral_explorers::{
    craft::{Craft, Part},
    flight::{Cue, Event, Flight, Gear, Hold, Status, Vec3},
    pilot::{Command, Sticks},
    recording::{Recording, Session, Start},
};
use std::{fmt::Write, fs, path::Path};

fn launch(name: &str) -> Session {
    let fill = name
        .strip_prefix("sonic-")
        .and_then(|s| s.parse::<u8>().ok());
    let stem = if fill.is_some() { "sonic-jet" } else { name };
    let design = fs::read_to_string(format!("examples/{stem}.craft")).unwrap();
    let mut craft = Craft::decode(&design).unwrap();
    if let Some(fuel) = fill {
        let mut tank = craft.config(3).unwrap();
        assert_eq!(tank.fuel, 26);
        tank.fuel = fuel;
        craft.set_config(3, tank).unwrap();
    }
    assert_eq!(Craft::decode(&craft.encode()).unwrap(), craft);
    let start = if name == "saturn-v" {
        Start::Pad
    } else {
        Start::Runway
    };
    Session::recorded(craft, start).unwrap()
}

// One Sticks edge replaces all currently held directions. Signs follow
// Mission::keys. Fine steering scales pitch and yaw, never the roll axis.
fn command(key: &str) -> Command {
    match key {
        "stability" => Command::Hold(Hold::Stability),
        "stage" => Command::Stage,
        "gear" => Command::Gear,
        "Z" => Command::Throttle(1.),
        "X" => Command::Throttle(0.),
        _ if key.ends_with('%') => {
            Command::Throttle(key[..key.len() - 1].parse::<f64>().unwrap() / 100.)
        }
        _ => {
            let axis = |pos, neg| i8::from(key.contains(pos)) - i8::from(key.contains(neg));
            assert!(key == "-" || key.chars().all(|c| "SWDAQEf".contains(c)));
            let sticks = Sticks {
                pitch: axis('S', 'W'),
                yaw: axis('D', 'A'),
                roll: axis('E', 'Q'),
                ..Sticks::default()
            };
            Command::Sticks(if key.contains('f') {
                sticks.fine_steering()
            } else {
                sticks
            })
        }
    }
}

fn bank(f: &Flight) -> f64 {
    let right = f.right();
    right
        .dot(f.up())
        .atan2(right.cross(f.direction()).dot(f.up()))
        .to_degrees()
}

// Track angle from local east, including the changing Earth-fixed frame.
fn track(f: &Flight) -> f64 {
    let v = f.surface_velocity();
    v.dot(f.up().cross(f.east()))
        .atan2(v.dot(f.east()))
        .to_degrees()
}

const CASES: &str = include_str!("../benchmarks/spaceplane/load-ladder/cases.txt");
const COLUMNS: &str = "case,wet_kg,ticks,status,max_agl_m,end_agl_m,max_airspeed_m_s,max_q_kpa,max_g,max_yield,max_yield_tick,max_damage,first_damage_tick,max_impact_pct,max_heat,max_crew,max_bank_deg,banked_ticks,end_track_deg,first_touch_tick,closing_m_s,paved,stop_tick,lost,missing_pad_ids,fractures,failures,cut_j,touch_x_m,end_x_m,exposed_ticks";

#[derive(Default, Clone)]
struct Trace {
    height: f64,
    speed: f64,
    pressure: f64,
    load: f64,
    ratio: f64,
    critical: u32,
    damage: f64,
    onset: u32,
    impact: u8,
    heat: f64,
    crew: f64,
    exposed_ticks: u32,
    bank: f64,
    banked: u32,
    touch: u32,
    touch_x: f64,
    closing: f64,
    paved: bool,
    wheel: bool,
    stop: u32,
    stowed: bool,
    events: Vec<Event>,
}

// The display history spans several ticks. Keep newly published events once,
// including failures that disappear from the history before the final snapshot.
fn collect(events: &mut Vec<Event>, f: &Flight) {
    let last = events.last().map_or(0, |e| e.id);
    events.extend(f.events().iter().filter(|e| e.id > last));
}

impl Trace {
    fn sample(&mut self, tick: u32, f: &Flight) {
        let air = f.air_data().unwrap();
        let stress = &f.stress;
        let h = f.altitude();
        assert!(
            [
                air.speed,
                air.pressure,
                h,
                f.load_g,
                stress.utilization,
                stress.damage
            ]
            .iter()
            .all(|n| n.is_finite())
        );
        self.height = self.height.max(h);
        self.speed = self.speed.max(air.speed);
        self.pressure = self.pressure.max(air.pressure / 1000.);
        self.load = self.load.max(f.load_g);
        if stress.utilization > self.ratio {
            self.ratio = stress.utilization;
            self.critical = tick;
        }
        self.damage = self.damage.max(stress.damage);
        if self.onset == 0 && self.damage > 0. {
            self.onset = tick;
        }
        self.impact = self
            .impact
            .max(f.impact_damage().iter().copied().max().unwrap_or(0));
        self.heat = self.heat.max(f.heat_damage());
        self.crew = self.crew.max(f.crew_strain());
        self.exposed_ticks += u32::from(f.crew_strain() > 0.);
        if h > 1. && f.horizontal_speed() > 10. {
            let angle = bank(f).abs();
            self.bank = self.bank.max(angle);
            self.banked += u32::from((5.0..=35.).contains(&angle));
        }
        self.stowed |= f.gear() == Gear::Stowed;
        let before = self.events.len();
        collect(&mut self.events, f);
        for e in &self.events[before..] {
            if self.height > 0.1
                && self.touch == 0
                && let Cue::Impact {
                    part,
                    other: None,
                    closing,
                    ..
                } = e.cue
            {
                self.touch = tick;
                self.touch_x = e.pos.rotated(Vec3::Z, f.body.angular_speed() * e.time).x;
                self.closing = closing;
                self.wheel = matches!(part, Part::CaravanGear | Part::SwiftGear);
                self.paved = f.terrain().paved(e.pos.normalized(), e.time);
            }
        }
        if self.stop == 0 && f.status == Status::Landed {
            self.stop = tick;
        }
    }
    fn intact(&self, f: &Flight) -> bool {
        self.damage == 0.
            && self.impact == 0
            && self.heat == 0.
            && f.crew_strain() == 0.
            && !f.blacked_out()
            && f.parts_lost == 0
            && f.last_break.is_none()
            && !f.gear_jammed()
            && !self
                .events
                .iter()
                .any(|e| matches!(e.cue, Cue::Fracture | Cue::Failure { .. }))
    }
}

fn verify(s: &mut Session, trace: &Trace, name: &str, out: Option<&Path>) {
    s.command(Command::Suspend(true));
    let raw = s.recording().unwrap().encode().unwrap();
    if let Some(dir) = out {
        fs::write(dir.join(format!("{name}.kmr")), &raw).unwrap();
    }
    let tape = Recording::decode(&raw).unwrap();
    let mut replay = tape.playback().unwrap();
    let mut events = Vec::new();
    while replay.advance().unwrap() {
        collect(&mut events, &replay.run().sim);
    }
    assert_eq!(events, trace.events, "{name} published events");
    assert!(
        replay.branch().snapshot().unwrap() == s.snapshot().unwrap(),
        "{name} suspended state"
    );
}

// Compare each sign with a neutral clone at the same epoch. Do not overwrite
// the climb's existing pitch rate or the aircraft's pre-existing drift.
fn sweep(name: &str, s: &Session, prefix: &Trace, out: Option<&Path>, csv: &mut String) -> bool {
    let mut passed = true;
    let mut neutral = [0.; 3];
    for key in ["-", "Q", "E", "A", "D", "W", "S", "SDE"] {
        let mut branch = s.clone();
        let mut data = prefix.clone();
        let mut peak = 0f64;
        branch.command(command(key));
        for _ in 0..12 {
            assert!(branch.run().running());
            branch.tick();
            let f = &branch.run().sim;
            data.sample(branch.recording().unwrap().ticks(), f);
            peak = peak.max(f.stress.utilization);
        }
        let f = &branch.run().sim;
        let w = f.angular_velocity();
        let rates = [w.y, -w.z, w.x];
        if key == "-" {
            neutral = rates;
        }
        let [r, y, p] = std::array::from_fn(|i| rates[i] - neutral[i]);
        let delta = match key {
            "Q" => -r,
            "E" => r,
            "A" => -y,
            "D" => y,
            "W" => -p,
            "S" => p,
            _ => 1.,
        };
        writeln!(
            csv,
            "{name},{key},{},{:.4},{r:.6},{y:.6},{p:.6},{peak:.6},{:.6},{}",
            s.recording().unwrap().ticks(),
            s.run().sim.air_data().unwrap().speed,
            data.damage,
            f.parts_lost
        )
        .unwrap();
        passed &= delta > 0. && data.intact(f) && data.exposed_ticks == 0 && f.altitude() > 1.;
        verify(&mut branch, &data, &format!("{name}-{key}"), out);
    }
    passed
}

#[test]
#[ignore = "full flight matrix and per-case KMR replays"]
fn load_ladder() {
    let out = std::env::var_os("LADDER_OUT").map(std::path::PathBuf::from);
    if let Some(dir) = &out {
        fs::create_dir(dir).unwrap();
    }
    let override_path = std::env::var_os("LADDER_CASES");
    let alternate = override_path.map(|p| fs::read_to_string(p).unwrap());
    let cases = alternate.as_deref().unwrap_or(CASES);
    let mut results = format!("{COLUMNS}\n");
    let mut axes = String::from(
        "case,key,input_tick,speed_m_s,roll_delta_rad_s,yaw_delta_rad_s,pitch_delta_rad_s,pulse_max_yield,max_damage,lost\n",
    );
    let mut failed = std::collections::BTreeSet::new();
    let mut names = std::collections::BTreeSet::new();
    for line in cases
        .lines()
        .filter(|s| !s.is_empty() && !s.starts_with('#'))
    {
        let mut fields = line.split_ascii_whitespace();
        let name = fields.next().unwrap();
        let craft = fields.next().unwrap();
        for value in [name, craft] {
            assert!(
                value
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
            );
        }
        assert!(names.insert(name), "duplicate {name}");
        let limit = fields.next().unwrap().parse::<u32>().unwrap();
        let mut edges = fields
            .map(|word| {
                let (time, key) = word.split_once(':').unwrap();
                (time.parse::<u32>().unwrap(), key)
            })
            .peekable();
        let mut s = launch(craft);
        let mass = s.run().sim.mass();
        let parts = s.run().sim.display_group().instances.len();
        let mut data = Trace::default();
        for tick in 0..limit {
            while let Some((_, key)) = edges.next_if(|&(at, _)| at == tick) {
                if key == "sweep" {
                    if !sweep(name, &s, &data, out.as_deref(), &mut axes) {
                        failed.insert(name);
                    }
                } else {
                    s.command(command(key));
                }
            }
            assert!(s.run().running(), "{name} stopped at {tick}");
            s.tick();
            let f = &s.run().sim;
            data.sample(tick + 1, f);
            if f.status == Status::Crashed || f.parts_lost > 0 {
                break;
            }
        }
        let f = &s.run().sim;
        let ticks = s.recording().unwrap().ticks();
        assert!(
            ticks < limit || edges.next().is_none(),
            "{name} unapplied command"
        );
        let missing = (0..parts)
            .filter(|id| {
                !(0..f.display_group().instances.len()).any(|slot| f.part_id(slot) == Some(*id))
            })
            .map(|id| id.to_string())
            .collect::<Vec<_>>()
            .join("+");
        let fractures = data
            .events
            .iter()
            .filter(|e| e.cue == Cue::Fracture)
            .count();
        let failures = data
            .events
            .iter()
            .filter(|e| matches!(e.cue, Cue::Failure { .. }))
            .count();
        let row = format!(
            "{name},{mass:.2},{ticks},{:?},{:.3},{:.3},{:.3},{:.3},{:.4},{:.6},{},{:.10e},{},{},{:.6},{:.6},{:.3},{},{:.3},{},{:.4},{},{},{},{missing},{fractures},{failures},{:.3},{:.3},{:.3},{}",
            f.status,
            data.height,
            f.altitude(),
            data.speed,
            data.pressure,
            data.load,
            data.ratio,
            data.critical,
            data.damage,
            data.onset,
            data.impact,
            data.heat,
            data.crew,
            data.bank,
            data.banked,
            track(f),
            data.touch,
            data.closing,
            data.paved,
            data.stop,
            f.parts_lost,
            f.cut_energy,
            data.touch_x,
            f.pos.rotated(Vec3::Z, f.body.angular_speed() * f.time).x,
            data.exposed_ticks,
        );
        println!("{row}");
        writeln!(results, "{row}").unwrap();
        let passed = if name.ends_with("-turn") {
            data.intact(f)
                && data.exposed_ticks == 0
                && f.status == Status::Flying
                && f.altitude() > 10.
                && data.touch == 0
                && data.banked >= 300
                && track(f).abs() > 5.
                && f.fuel_fraction() < 1.
                && (!craft.starts_with("sonic-") || data.stowed && f.gear() == Gear::Deployed)
        } else if name.ends_with("-mild") {
            // Both Spear hops record one tick of cabin strain on stock
            // wheels. It must clear on the next tick and stay clear.
            data.intact(f)
                && data.exposed_ticks <= 1
                && data.wheel
                && data.paved
                && data.closing < 2.5
                && data.touch > 0
                && f.status == Status::Landed
                && f.surface_velocity().len() < 0.05
        } else if matches!(name, "fast-neutral" | "fast-fine" | "fast-roll") {
            data.intact(f)
                && data.exposed_ticks == 0
                && f.status == Status::Flying
                && data.pressure > 70.
                && data.touch == 0
        } else if name == "fast-pull" {
            data.touch == 0 && f.altitude() > 10. && f.parts_lost > 0 && fractures > 0
        } else if name == "saturn" {
            data.intact(f)
                && data.exposed_ticks == 0
                && f.status == Status::Flying
                && f.altitude() > 10_000.
                && data.pressure > 20.
        } else {
            true
        };
        if !passed {
            failed.insert(name);
        }
        verify(&mut s, &data, name, out.as_deref());
    }
    assert!(!names.is_empty());
    if let Some(dir) = out {
        fs::write(dir.join("cases.txt"), cases).unwrap();
        fs::write(dir.join("results.csv"), results).unwrap();
        fs::write(dir.join("axes.csv"), axes).unwrap();
    }
    assert!(failed.is_empty(), "ordinary flight regressions: {failed:?}");
}
