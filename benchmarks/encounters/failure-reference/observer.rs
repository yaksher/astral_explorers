// Private test module appended to ladder.rs by run.py.
use super::*;
use std::{env, fs, io::Write};

fn rig(reverse: bool) -> Structure {
    let template = ladder();
    let mut members = template.members[..4].to_vec();
    for (i, m) in members.iter_mut().enumerate() {
        m.center = Vec3::new((i % 2) as f64, (i / 2) as f64, 0.);
        m.dry = 1.;
    }
    // A valid leaves-first tree in either order. The last edge closes
    // the loop. Keep installed IDs, material orientation and payload fixed.
    let mut links = [(3, 2, 3), (2, 0, 2), (1, 0, 1), (4, 1, 3)];
    if reverse {
        links.reverse()
    }
    let joints = links
        .into_iter()
        .map(|(id, parent, child)| {
            let a = members[parent].center;
            let b = members[child].center;
            Joint {
                id,
                parent,
                child,
                socket: (a + b) * 0.5,
                normal: (b - a).normalized(),
                part: if id == 2 { Part::Main } else { Part::Tank },
                inv_force: if id == 2 { 0.1 } else { 0. },
                inv_moment: if id == 2 { 0.2 } else { 0. },
                flexibility: Compliance::springs(1000., 100.),
                limits: Limits {
                    lever: 0.5,
                    jam: 0.004,
                    fracture: if id == 1 { 0.020 } else { f64::INFINITY },
                },
                ..template.joints[18]
            }
        })
        .collect();
    let stack = Stack::bake(members, joints);
    assert!(stack.joints.iter().find(|j| j.id == 2).unwrap().actuator());
    assert!(stack.closure.cycles.bypass(0).is_some());
    Structure::from_stacks(vec![stack], 4, 5)
}

struct Shot {
    hit: usize,
    payload: f64,
    stiffness: f64,
    impulse: f64,
    incoming: f64,
}

fn run(shot: &Shot, mode: &str, hz: usize, reverse: bool, out: &mut impl Write) {
    let mut frame = rig(reverse);
    let Shot {
        hit,
        payload,
        stiffness,
        impulse,
        incoming,
    } = *shot;
    let fuel = [0., 0., 0., payload];
    let arm = if hit == 0 { 0.2 } else { -0.2 };
    let port = Port {
        slot: hit,
        axis: Vec3::X,
        arm: Vec3::new(-0.5, arm, 0.),
        couple: Vec3::ZERO,
    };
    let opposite = Port {
        slot: 0,
        axis: Vec3::X * -1.,
        arm: Vec3::ZERO,
        couple: Vec3::ZERO,
    };
    let mut slider = frame.stacks[0].members[0];
    slider.dry = 0.25;
    let masses = [Mass::new(&slider, 0.)];
    let striker = Step {
        masses: &masses,
        springs: &[],
        history: &[],
        patch: &[],
        damping: 0.,
    };
    let total = 4. + payload;
    let c = (2. + payload) / total;
    let inertia = total * (1. / 6. + 2. * c * (1. - c));
    let lever = c - frame.stacks[0].members[hit].center.y - arm;
    let inv = 1. / total + lever * lever / inertia;
    let coupled = mode == "bridge";
    let mut j = if coupled { 0. } else { impulse };
    let mut tail = [Impact::default(); 4];
    let mut gap = 0.;
    let mut budget_loss = 0.;
    if !coupled {
        let q = port.load(j);
        let joules = j * (incoming - 0.5 * j * (4. + inv));
        assert!(joules > 0.);
        tail[hit] = Impact {
            force: q.force,
            torque: q.torque,
            joules,
        };
        if mode == "spent" {
            budget_loss = joules;
            tail[hit].joules = 0.;
        }
    }
    let h = 1. / hz as f64;
    let mut factor = PressureFactor::default();
    let (mut damping, mut work, mut integral) = (0., 0., 0.);
    writeln!(out,"step,load,gap,j,integral,f1x,f1y,m1,f2x,f2y,m2,f3x,f3y,m3,f4x,f4y,m4,travel,set,ratio,overload,jammed,broken,vibration,elastic,plastic,damping,work,loss,remaining,internal_p,internal_l").unwrap();
    for i in 1..=hz / 8 {
        let mut loads = [Loads::default(); 4];
        let mut mean = tail[hit].force.x * pulse_fraction(h) / h;
        let before = j;
        if coupled {
            let left = striker
                .mobility(
                    h.into(),
                    [opposite],
                    &[Deflection::default()],
                    &[Deflection::default()],
                    &[Loads::default()],
                )
                .unwrap();
            let right = frame
                .surface_response(0, &fuel, [port], h, Vec3::ZERO, &mut factor)
                .unwrap();
            let [p] = left
                .couple(
                    right,
                    [Pad {
                        gap,
                        drift: h * (j * (4. + inv) - incoming),
                        stiffness,
                        damping_rate: 0.,
                        rise: 0.,
                    }],
                )
                .unwrap();
            gap = p.end;
            mean = p.force;
            j += h * mean;
            loads[hit] = port.load(mean);
        }
        integral += 0.5 * h * (before + j);
        let (s, used) = frame.respond_row(
            (0, &fuel),
            Vec3::ZERO,
            &loads,
            &mut tail,
            ResponseInterval {
                dt: h,
                coupled: coupled.then_some(&factor),
                excursion: None,
                rebound: false,
            },
            |_, _| {},
        );
        assert_eq!(used, h);
        if !coupled {
            let decay = 1. - pulse_fraction(h);
            tail[hit].force = tail[hit].force * decay;
            tail[hit].torque = tail[hit].torque * decay;
        }
        damping += s.damping_loss;
        budget_loss += s.pulse_loss;
        work += s.pulse_work;
        let mut reactions = [Loads::default(); 5];
        for (r, joint) in frame.reactions(0).zip(&frame.stacks[0].joints) {
            assert_eq!(r.slots, [joint.parent, joint.child]);
            reactions[joint.id] = Loads {
                force: r.force,
                torque: r.torque,
            };
            assert!(r.force.z == 0. && r.torque.x == 0. && r.torque.y == 0.);
        }
        let mut p = Vec3::ZERO;
        let mut l = Vec3::ZERO;
        for (k, m) in frame.stacks[0].members.iter().enumerate() {
            let kg = m.dry + fuel[k];
            let rate = frame.rates.get(k).copied().unwrap_or_default();
            let dp = rate.translation * kg;
            p = p + dp;
            l = l + m.center.cross(dp) + m.own.apply(rate.rotation) * kg;
        }
        let link = frame.stacks[0].joints.iter().find(|j| j.id == 1).unwrap();
        let travel = link
            .limits
            .travel(frame.pose[1].shifted(Vec3::X * (-0.5)) - frame.pose[0].shifted(Vec3::X * 0.5));
        let set = link.limits.travel(frame.history[2].rest());
        let jam = frame.jammed.contains(2);
        let broken = frame.damage[1] == 1.;
        assert_eq!(s.damage == 1., broken);
        write!(out, "{i},{mean},{gap},{j},{integral}").unwrap();
        for r in &reactions[1..] {
            write!(out, ",{},{},{}", r.force.x, r.force.y, r.torque.z).unwrap();
        }
        writeln!(
            out,
            ",{travel},{set},{},{},{},{},{},{},{},{damping},{work},{budget_loss},{},{},{}",
            s.utilization,
            frame.damage[2],
            u8::from(jam),
            u8::from(broken),
            s.vibration_energy,
            s.elastic_energy,
            s.plastic_energy,
            tail[hit].joules,
            p.len(),
            l.len()
        )
        .unwrap();
        if broken {
            break;
        }
    }
}

#[test]
fn failure_reference() {
    let path = std::path::PathBuf::from(env::var_os("FAILURE_RUN").unwrap());
    for line in fs::read_to_string(path.join("shots.csv"))
        .unwrap()
        .lines()
        .skip(1)
    {
        let mut cols = line.split(',');
        let name = cols.next().unwrap();
        let hit = cols.next().unwrap().parse().unwrap();
        let mut value = || cols.next().unwrap().parse::<f64>().unwrap();
        let shot = Shot {
            hit,
            payload: value(),
            stiffness: value(),
            impulse: value(),
            incoming: value(),
        };
        for (mode, hz) in [
            ("bridge", 38400),
            ("bridge", 96000),
            ("pulse", 960),
            ("pulse", 15360),
            ("spent", 960),
        ] {
            for reverse in [false, true] {
                let file = path.join(format!("{name}-{mode}-{hz}-{}.csv", u8::from(reverse)));
                let mut out = std::io::BufWriter::new(fs::File::create(file).unwrap());
                run(&shot, mode, hz, reverse, &mut out);
                out.flush().unwrap();
            }
        }
    }
}
