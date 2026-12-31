//! Isolate the member response at a fixed initial spin, without another bulk kick.
//! Every arm starts on the same pre-projection stage, fuel and structure state.
use super::*;
use crate::{airframe::Loads, craft::structure::pulse_fraction};

pub(super) struct Step {
    pub end: f64,
    pub h: f64,
    pub normal: f64,
    pub loads: [Wrench; 2],
}

fn centroid(weights: &[f64], times: &[f64]) -> f64 {
    weights.iter().zip(times).map(|(a, b)| a * b).sum::<f64>() / weights.iter().sum::<f64>()
}

fn unit(mut weights: Vec<f64>) -> Vec<f64> {
    let sum = weights.iter().sum::<f64>();
    for w in &mut weights {
        *w /= sum
    }
    weights
}

pub(super) fn compare(seed: &Seed, live: &Flight, ordinary: &Trace, pressure: &Trace, hz: usize) {
    assert!(hz >= 3840 && hz % 8 == 0);
    let start = seed.world.time;
    let mut end = start;
    let mut rows = vec![];
    let mut centers = vec![];
    let mut step = vec![];
    let mut ramp = vec![];
    let mut exponential = vec![];
    let mut left = 1.;
    // Use the measured time partition. Pad release to five decay constants.
    for k in 1..=hz / 8 {
        let next = start + k as f64 / hz as f64;
        let h = next - end;
        let d = pulse_fraction(h);
        let row = pressure.history.get(k - 1);
        if let Some(r) = row {
            assert_eq!(r.h, h);
            assert_eq!(r.end, next);
        }
        rows.push(row);
        centers.push(end - start + h * 0.5);
        step.push(h);
        ramp.push(row.map_or(0., |r| r.normal * h));
        exponential.push(left * d);
        left *= 1. - d;
        end = next;
    }
    assert_eq!(rows.iter().flatten().count(), pressure.accepted);
    let ramp = unit(ramp);
    let matched = unit(exponential.clone());
    let time = centroid(&ramp, &centers);
    let mut lo = -500.;
    let mut hi = 500.;
    let fit = |b: f64| {
        unit(
            matched
                .iter()
                .zip(&centers)
                .map(|(&q, &t)| q * (b * t).exp())
                .collect(),
        )
    };
    for _ in 0..64 {
        let m = (lo + hi) * 0.5;
        if centroid(&fit(m), &centers) < time {
            lo = m
        } else {
            hi = m
        }
    }
    let shifted = fit(lo);
    assert!((centroid(&shifted, &centers) - time).abs() < 1e-12);
    for i in 0..2 {
        let ship = seed.world.ship(i).unwrap();
        let omega = ship.angular_velocity();
        let pending = &live.ship(i).unwrap().ground.pending;
        assert!(
            pending[1..]
                .iter()
                .all(|p| p.force == Vec3::ZERO && p.torque == Vec3::ZERO && p.joules == 0.)
        );
        let contact = pending[0];
        assert!(contact.joules > 0. && (contact.joules - ordinary.side[i].budget).abs() < 1e-8);
        for (name, weights) in [
            ("accepted", &ramp),
            ("native", &exponential),
            ("free", &exponential),
            ("shape", &ramp),
            ("exp", &matched),
            ("centroid", &shifted),
        ] {
            let mut model = ship.structure.clone();
            let mut credit = contact.joules;
            let mut loads = vec![Loads::default(); pending.len()];
            let mut tail = vec![Impact::default(); pending.len()];
            let mut count = 0;
            let mut commanded = Vec3::ZERO;
            let mut commanded_m = Vec3::ZERO;
            let mut applied = Vec3::ZERO;
            let mut moment = Vec3::ZERO;
            let mut peak = 0_f64;
            let mut force = 0_f64;
            let mut work = 0.;
            let mut damping = 0.;
            let mut used = 0.;
            let mut first = 0.;
            let mut final_state = Stress::default();
            for (k, &h) in step.iter().enumerate() {
                let (j, m) = if name == "accepted" {
                    rows[k].map_or((Vec3::ZERO, Vec3::ZERO), |r| {
                        let (_, _, _, f, t) = r.loads[i];
                        (f * h, t * h)
                    })
                } else {
                    (contact.force * weights[k], contact.torque * weights[k])
                };
                commanded = commanded + j;
                commanded_m = commanded_m + m;
                force = force.max(j.len() / h);
                if name == "accepted" {
                    // Unclipped contact load as supplied to the pressure arm.
                    loads[0] = Loads {
                        force: j * h.recip(),
                        torque: m * h.recip(),
                    };
                    applied = applied + j;
                    moment = moment + m;
                } else {
                    // The per-step input is prescribed, so invert the single
                    // exponential fraction to deliver exactly that integral.
                    let d = pulse_fraction(h).recip();
                    tail[0] = Impact {
                        force: j * d,
                        torque: m * d,
                        joules: credit,
                    };
                }
                let (s, dt) =
                    model.respond(&ship.stages, omega, &loads, &mut tail, h.into(), |_, _| {});
                assert!(dt == h && s.seized.is_empty() && s.damage < 1.);
                if s.permanent > 0. && first == 0. {
                    first = centers[k] + 0.5 * h;
                }
                if name == "native" {
                    credit = tail[0].joules;
                } else if name != "accepted" {
                    // Shared, non-replenishing allowance. Remove decay to
                    // separate rate of credit expiry from load shape.
                    credit = (credit - s.pulse_work.max(0.)).max(0.);
                }
                used += s.pulse_work.max(0.);
                work += s.pulse_work;
                damping += s.damping_loss;
                peak = peak.max(s.utilization);
                count += s.spin_clip;
                applied = applied + s.spin_j;
                moment = moment + s.spin_m;
                final_state = s;
            }
            let q = final_state;
            let energy = q.elastic_energy + q.vibration_energy + damping + q.plastic_energy;
            println!(
                "match,{i},{name},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                centroid(weights, &centers),
                contact.joules,
                credit,
                used,
                work,
                energy,
                count,
                peak,
                q.permanent,
                q.plastic_energy,
                q.damage,
                first,
                commanded.len(),
                commanded_m.len(),
                applied.len(),
                moment.len(),
                (applied - contact.force).len(),
                (moment - contact.torque).len(),
                force,
                time
            );
        }
    }
}
