//! Runway impact matrix for the stock hangar examples.
use super::*;

fn approach(design: &str, pitch: f64, bank: f64, sink: f64, forward: f64) -> Flight {
    let craft =
        Craft::decode(&std::fs::read_to_string(format!("examples/{design}.craft")).unwrap())
            .unwrap();
    let mut f = Flight::runway(&craft).unwrap();
    let up = f.up();
    let east = up.cross(f.right()).normalized();
    let basis = f.attitude.basis.turn(f.right() * pitch.to_radians());
    f.attitude.basis = basis.turn(basis.nose * bank.to_radians());
    let props = f.airframe.properties(&f.stages);
    f.attitude.match_surface_spin(f.body, props.inertia);
    let (hull, center) = f.geometry(props);
    let gap = hull.clearance(
        GroundPatch::level(f.body),
        f.pos,
        f.attitude.basis,
        center,
        f.gear,
    );
    f.pos = f.pos + up * (0.002 - gap);
    assert!((f.altitude() - 0.002).abs() < 1e-5, "{}", f.altitude());
    f.vel = f.body.surface_velocity(f.pos) - up * sink + east * forward;
    f
}

#[test]
#[ignore = "runway impact survey"]
fn air_strength_matrix() {
    println!(
        "air,craft,pitch_deg,bank_deg,sink_m_s,forward_m_s,mass_kg,normal_J,first_pending_J,first_pulse_J,first_loss_J,peak_util,peak_force_N,peak_damage,peak_set_m,peak_plastic_J,lost,bodies,crew_strain,control,status,up_m_s,final_time,damage"
    );
    for design in [
        "wren-trainer",
        "caravan-pusher",
        "aileron-jet",
        "sonic-jet",
        "survey-plane",
    ] {
        for (pitch, bank, forward) in [
            (0., 0., 0.),
            (0., 0., 35.),
            (-30., 0., 35.),
            (-90., 0., 0.),
            (8., 0., 35.),
            (0., 30., 35.),
            (0., 90., 0.),
            (0., 180., 0.),
        ] {
            if design != "wren-trainer" && (bank != 0. || pitch != 0. || forward == 0.) {
                continue;
            }
            for sink in [1., 3., 5., 10., 15., 20., 25., 30., 35., 40., 60.] {
                let mut f = approach(design, pitch, bank, sink, forward);
                let mass = f.mass();
                let mut peaks = [0.0_f64; 5];
                let mut first = [0.; 3];
                let mut strain = 0.0_f64;
                for tick in 1..=30 {
                    let end = f64::from(tick) / 60.;
                    for _ in 0..16 {
                        let before = f.time;
                        f.step_to(end);
                        assert!(
                            !f.encounters.limited && f.time > before,
                            "{design} {sink} {pitch} {bank} {forward} {}",
                            f.time
                        );
                        if f.time >= end {
                            break;
                        }
                    }
                    assert!(f.time >= end);
                    if tick == 1 {
                        first = [f.pending_work(), f.stress.pulse_work, f.stress.pulse_loss];
                    }
                    let force = f
                        .attachment_loads()
                        .map(|r| r.force.len())
                        .fold(0., f64::max);
                    for (peak, value) in peaks.iter_mut().zip([
                        f.stress.utilization,
                        force,
                        f.stress.damage,
                        f.stress.permanent,
                        f.stress.plastic_energy,
                    ]) {
                        *peak = peak.max(value);
                    }
                    strain = strain.max(f.crew_strain());
                }
                let damage = f
                    .ground
                    .loss
                    .iter()
                    .enumerate()
                    .filter(|(_, x)| **x > 0.)
                    .map(|(i, x)| format!("{i}={:.2}", 100. * x))
                    .collect::<Vec<_>>()
                    .join(" ");
                let [pending, pulse, loss] = first;
                let [util, force, dam, set, plastic] = peaks;
                println!(
                    "air,{design},{pitch},{bank},{sink},{forward},{mass:.2},{:.1},{pending:.1},{pulse:.1},{loss:.1},{util:.4},{force:.0},{dam:.6},{set:.6},{plastic:.2},{},{},{strain:.4},{},{:?},{:.3},{:.6},{damage}",
                    0.5 * mass * sink * sink,
                    f.parts_lost,
                    1 + f.debris().len(),
                    f.has_control(),
                    f.status,
                    f.surface_velocity().dot(f.up()),
                    f.time
                );
            }
        }
    }
}
use crate::{
    craft::Part,
    pilot::{Command, Sticks},
    recording::{Recording, Session, Start},
};
thread_local! {
    static OBS: std::cell::RefCell<Vec<(f64,Part,f64,f64)>>=const {std::cell::RefCell::new(Vec::new())};
}
pub(in crate::flight) fn observe(time: f64, part: Part, closing: f64, speed: f64) {
    OBS.with_borrow_mut(|o| o.push((time, part, closing, speed)));
}
#[test]
#[ignore = "exact first-impact velocity and replay on flown examples"]
fn air_strength_flown() {
    let mut base = Session::recorded(
        Craft::decode(include_str!("../../../examples/wren-trainer.craft")).unwrap(),
        Start::Runway,
    )
    .unwrap();
    base.command(Command::Throttle(1.));
    let mut count = 0;
    let output = std::env::var("AIR_OUTPUT").ok();
    let mut observed = 0;
    println!(
        "flight,start_tick,pitch_ticks,cut,contact_time,part,closing,tangential,total,pitch,up,across,max_h,pre_util,post_util,parts_lost,crew,control,status,prop_kW,damage"
    );
    for start in [0, 960, 1140, 1200, 1320] {
        while count < start {
            base.tick();
            count += 1;
        }
        for (duration, cut) in [(300, true), (300, false), (120, true)] {
            if matches!(start, 0 | 1140) && (!cut || duration != 300) {
                continue;
            }
            let mut s = base.clone();
            let mut peak = s.run().sim.altitude();
            let mut contact = None;
            let mut pre = 0.0_f64;
            let mut post = 0.0_f64;
            let mut stopped = false;
            let mut end = 3000;
            if start > 0 {
                s.command(Command::Sticks(Sticks {
                    pitch: -1,
                    ..Default::default()
                }));
                if cut {
                    s.command(Command::Throttle(0.));
                }
            }
            for i in 0..=3000 {
                if i == end || !s.run().running() {
                    break;
                }
                if start > 0 && i == duration {
                    s.command(Command::Sticks(Sticks::default()));
                }
                if start == 0 && !stopped && s.run().sim.air_data().unwrap().speed >= 36.95 {
                    s.command(Command::Throttle(0.));
                    stopped = true;
                }
                let f = &s.run().sim;
                let before = f.time;
                let (pitch, up, across) =
                    (90. - f.tilt(), f.vertical_speed(), f.horizontal_speed());
                peak = peak.max(f.altitude());
                OBS.with_borrow_mut(|o| o.clear());
                s.tick();
                let f = &s.run().sim;
                if peak > 0.1
                    && contact.is_none()
                    && let Some((time, part, closing)) = f
                        .events()
                        .iter()
                        .filter(|e| e.cockpit && e.time >= before)
                        .find_map(|e| match e.cue {
                            Cue::Impact {
                                part,
                                other: None,
                                closing,
                                ..
                            } => Some((e.time, part, closing)),
                            _ => None,
                        })
                {
                    let total = OBS.with_borrow(|o| {
                        o.iter()
                            .find(|&&(t, p, c, _)| t == time && p == part && c == closing)
                            .unwrap()
                            .3
                    });
                    let tan = (total * total - closing * closing).max(0.).sqrt();
                    contact = Some((time, part, closing, tan, total, pitch, up, across, peak));
                    end = i + 61;
                }
                if contact.is_some() {
                    post = post.max(f.stress.utilization);
                } else {
                    pre = pre.max(f.stress.utilization);
                }
            }
            if let Some((time, part, closing, tan, total, pitch, up, across, h)) = contact {
                observed += 1;
                let f = &s.run().sim;
                let damage = f
                    .ground
                    .loss
                    .iter()
                    .enumerate()
                    .filter(|(_, x)| **x > 0.)
                    .map(|(i, x)| format!("{i}={:.2}", 100. * x))
                    .collect::<Vec<_>>()
                    .join(" ");
                println!(
                    "flight,{start},{duration},{cut},{time:.6},{part:?},{closing:.3},{tan:.3},{total:.3},{pitch:.2},{up:.3},{across:.3},{h:.3},{pre:.3},{post:.3},{},{:.4},{},{:?},{:.2},{damage}",
                    f.parts_lost,
                    f.crew_strain(),
                    f.has_control(),
                    f.status,
                    f.propeller_output(0).map_or(0., |p| p.shaft_kw)
                );
                s.command(Command::Suspend(true));
                let tape = s.recording().unwrap().encode().unwrap();
                let replay = Recording::decode(&tape).unwrap().resume().unwrap();
                assert!(s.snapshot().unwrap() == replay.snapshot().unwrap());
                if let Some(ref dir) = output {
                    std::fs::write(format!("{dir}/{start}-{duration}-{cut}.kmr"), tape).unwrap();
                }
            }
        }
    }
    assert_eq!(observed, 11);
}

#[test]
#[ignore = "impact and recovery of the retained crew"]
fn pulse_trace() {
    for (sink, forward) in [
        (1., 35.),
        (15., 35.),
        (30., 0.),
        (35., 0.),
        (35., 35.),
        (40., 0.),
    ] {
        let mut f = approach("wren-trainer", 0., 0., sink, forward);
        let initial = f.clone();
        for tick in 1..=600 {
            let end = tick as f64 / 60.;
            for _ in 0..16 {
                let t = f.time;
                f.step_to(end);
                assert!(f.time > t && !f.encounters.limited);
                if f.time >= end {
                    break;
                }
            }
            assert!(f.time >= end);
            if tick <= 8 || matches!(tick, 30 | 60 | 120 | 240 | 360 | 480 | 600) {
                println!(
                    "history,{sink},{forward},{tick},{},{:?},{},{},{},{},{},{},{},{},{},{},{}",
                    f.time,
                    f.status,
                    f.parts_lost,
                    f.has_control(),
                    f.crew_strain(),
                    f.blacked_out(),
                    f.stress.cabin_g,
                    f.load_g,
                    f.pending_work(),
                    f.debris().iter().map(|p| p.pending_work()).sum::<f64>(),
                    f.vertical_speed(),
                    f.altitude(),
                    f.mass()
                );
            }
        }
        assert_eq!(initial.time, 0.);
    }
}
