//! KFS v15 checks the replayed boundary against the original writer.
//! A mismatch rejects the whole restore. No value here is injected into
//! the simulation. Hidden state (including solver history) comes from KMR.
use crate::view_bytes::Output;
use astral_explorers::{
    flight::{Gear, PartCrush, PartHeat, PartPose, Sample, Stress, Vec3},
    pilot::{Computer, Run, Warp},
};

fn dynamics(
    out: &mut Output,
    s: Sample,
    coast: Option<f64>,
    right: Vec3,
    nose: Vec3,
    momentum: Vec3,
) {
    out.number(s.time);
    out.body(s.body);
    out.optional(coast, Output::number);
    for v in [s.pos, s.vel, right, nose, momentum] {
        out.vector(v);
    }
}

fn frame(
    out: &mut Output,
    gear: Gear,
    mass: f64,
    work: f64,
    stress: Option<&Stress>,
    poses: &[PartPose],
    (damage, folds): (&[u8], &[PartCrush]),
) {
    out.number(mass);
    out.number(work);
    out.byte(match gear {
        Gear::Missing => 0,
        Gear::Stowed => 1,
        Gear::Deployed => 2,
        Gear::Travel(_) => 3,
    });
    out.number(gear.fraction());
    out.0.extend(
        [
            gear.moving(),
            gear.stalled(),
            gear.blocked(),
            gear.extending(),
        ]
        .map(u8::from),
    );
    out.optional(stress, |o, s| {
        for v in [
            s.utilization,
            s.flex,
            s.elastic_energy,
            s.wall_force,
            s.vibration_energy,
            s.contact_transfer,
            s.pulse_work,
            s.pulse_loss,
            s.damping_loss,
            s.permanent,
            s.plastic_energy,
            s.damage,
        ] {
            o.number(v)
        }
        o.optional(s.part, |o, p| o.0.extend(p.spec().code.to_le_bytes()));
    });
    out.count(poses.len());
    for &pose in poses {
        out.vector(pose.point(Vec3::ZERO));
        out.vector(pose.direction(Vec3::X));
        out.vector(pose.direction(Vec3::Y));
    }
    out.count(damage.len());
    out.0.extend(damage);
    out.count(folds.len());
    for fold in folds {
        out.number(f64::from(fold.axial));
        for x in fold.inset {
            out.number(f64::from(x));
        }
        out.0.extend(fold.fins);
        out.0.push(fold.section as u8);
        out.0.push(fold.pod_floor);
    }
}

fn part(out: &mut Output, code: u16, heat: Option<PartHeat>, loads: Option<[f64; 3]>, power: f64) {
    out.0.extend(code.to_le_bytes());
    out.optional(heat, |o, h| {
        o.number(h.kelvin);
        o.number(h.damage);
    });
    out.optional(loads, |o, l| {
        for q in l {
            o.number(q)
        }
    });
    out.number(power);
}

pub(super) fn observed(run: &Run) -> Vec<u8> {
    let mut out = Output::default();
    let f = &run.sim;
    dynamics(
        &mut out,
        f.sample(),
        f.coast_epoch(),
        f.right(),
        f.direction(),
        f.angular_momentum(),
    );
    out.0.extend(f.topology_revision().to_le_bytes());
    out.0.extend(f.collision_count.to_le_bytes());
    out.count(f.stages().len());
    // Tags below follow the fieldless variants in the v1 model.
    out.0.extend([
        f.status as u8,
        f.reference as u8,
        f.hold() as u8,
        f.rcs_priority() as u8,
    ]);
    out.0.extend(
        [
            run.paused,
            run.suspended,
            f.autopilot,
            f.sas(),
            f.rcs(),
            f.grounded(),
            f.blacked_out(),
        ]
        .map(u8::from),
    );
    for v in [
        f.throttle,
        f.peak_g,
        f.load_g,
        f.crew_strain(),
        f.touchdown_speed,
        f.cut_energy,
    ] {
        out.number(v);
    }
    out.vector(f.translation());
    out.optional(f.last_collision, |o, c| {
        o.number(c.time);
        for i in c.bodies {
            o.count(i)
        }
        for p in c.parts {
            o.0.extend(p.spec().code.to_le_bytes())
        }
        o.vector(c.position);
        o.number(c.closing_speed);
        o.vector(c.impulse);
        o.number(c.dissipated);
    });
    match run.warp() {
        Warp::Manual(None) => out.byte(0),
        Warp::Manual(Some((mode, i))) => {
            out.byte(1);
            out.byte(mode as u8);
            out.count(i)
        }
        Warp::ToNode(t) => {
            out.byte(2);
            out.number(t)
        }
        Warp::AtNode => out.byte(3),
    }
    out.optional(run.warp_stop(), |out, reason| out.byte(reason as u8));
    match run.computer() {
        Computer::Idle => out.byte(0),
        Computer::Finished => out.byte(1),
        Computer::Failed(e) => {
            out.byte(2);
            out.0.extend(e.line.to_le_bytes());
            out.byte(e.fault as u8)
        }
        Computer::Active(p) => {
            out.byte(3);
            out.number(p.boundary());
            out.byte(p.sleeping() as u8);
            for n in [p.work.units, p.work.queries, p.work.visits, p.work.writes] {
                out.0.extend(n.to_le_bytes())
            }
        }
    }
    frame(
        &mut out,
        f.gear(),
        f.mass(),
        f.pending_work(),
        Some(&f.stress),
        f.part_poses(),
        (f.impact_damage(), f.part_crush()),
    );
    let active = &f.display_group().instances;
    out.count(active.len());
    for (i, p) in active.iter().enumerate() {
        out.number(f.part_charge(i));
        out.optional(f.parachute(i), |o, p| {
            o.byte(u8::from(p.armed));
            o.number(p.opening);
            o.byte(u8::from(p.spent));
        });
        part(
            &mut out,
            p.part.spec().code,
            f.part_heat(i),
            f.propellants(i),
            f.engine_output(i),
        );
    }
    // Companions are independently powered hulls, with their own stores
    // and reference frames. The extra EVA body is checked below.
    let peers = if f.eva().is_some() {
        0
    } else {
        f.ships().skip(1).count()
    };
    out.count(peers);
    for ship in f.ships().skip(1).take(peers) {
        dynamics(
            &mut out,
            ship.sample(),
            ship.coast_epoch(),
            ship.right(),
            ship.direction(),
            ship.angular_momentum(),
        );
        out.byte(ship.status as u8);
        out.0.extend(ship.topology_revision().to_le_bytes());
        frame(
            &mut out,
            ship.gear(),
            ship.mass(),
            ship.pending_work(),
            Some(&ship.stress),
            ship.part_poses(),
            (ship.impact_damage(), ship.part_crush()),
        );
        let parts = &ship.display_group().instances;
        out.count(parts.len());
        for (i, p) in parts.iter().enumerate() {
            out.number(ship.part_charge(i));
            part(
                &mut out,
                p.part.spec().code,
                ship.part_heat(i),
                ship.propellants(i),
                ship.engine_output(i),
            );
        }
    }
    out.count(f.debris().len());
    for d in f.debris() {
        let [right, nose, _] = d.basis();
        dynamics(
            &mut out,
            d.sample(),
            d.coast_epoch(),
            right,
            nose,
            d.angular_momentum(),
        );
        out.number(d.born_at());
        out.byte(d.parked() as u8);
        out.byte(u8::from(
            f.target().is_some_and(|other| std::ptr::eq(d, other)),
        ));
        frame(
            &mut out,
            d.gear(),
            d.mass(),
            d.pending_work(),
            d.stress().as_ref(),
            d.part_poses(),
            (d.impact_damage(), d.part_crush()),
        );
        out.count(d.instances().len());
        for (i, p) in d.instances().iter().enumerate() {
            part(
                &mut out,
                p.part.spec().code,
                d.part_heat(i),
                d.propellants(i),
                d.engine_output(i),
            );
        }
    }
    // A pilot outside the craft adds a suit and its controller to the boundary.
    if let Some(eva) = f.eva() {
        out.0.extend(b"EVA");
        out.byte(eva.motion as u8);
        for v in [eva.feet, eva.velocity, eva.facing, eva.thrust] {
            out.vector(v);
        }
        out.number(eva.stride);
        out.byte(u8::from(eva.moving));
        let suit = f.suit().unwrap();
        out.number(suit.mass());
        dynamics(
            &mut out,
            suit.sample(),
            suit.coast_epoch(),
            suit.right(),
            suit.direction(),
            suit.angular_momentum(),
        );
    }
    out.0.extend(f.terrain().encode());
    out.0
}
