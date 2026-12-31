//! Add only to a private test archive as a child of flight::intercraft.
//! Check continuing collision starts on the shared target clock.
use super::*;
use std::io::Write;

fn minimum_gap(a: &View<'_>, b: &View<'_>) -> f64 {
    // Query every current solid, including articulated and crushed parts.
    // Missing legs have no contact piece. Infinity means outside the band.
    let mut gap = f64::INFINITY;
    for (i, x) in a.hull.solids().iter().enumerate() {
        let Some((pa, _)) = a.contact_piece(a.contact_feature(i, x.slot)) else {
            continue;
        };
        for (j, y) in b.hull.solids().iter().enumerate() {
            let Some((pb, _)) = b.contact_piece(b.contact_feature(j, y.slot)) else {
                continue;
            };
            if let Some((_, d)) = encounter::support(pa, pb, SLOP) {
                gap = gap.min(d);
            }
        }
    }
    gap
}

#[test]
#[ignore = "needs an empty evidence folder"]
fn parked_follow() {
    let out = std::path::PathBuf::from(std::env::var_os("CRATER_DIR").unwrap());
    let mut log = std::fs::File::create_new(out.join("accepted.csv")).unwrap();
    let mut events = std::fs::File::create_new(out.join("events.csv")).unwrap();
    let mut gaps = std::fs::File::create_new(out.join("gaps.csv")).unwrap();
    writeln!(log, "tick,call,start,end,trials,refinements,casts,batches,candidates,starts,edits,debris,parked,hits").unwrap();
    writeln!(
        events,
        "tick,call,time,a,b,closing,impulse,joules,gap,rest_a,rest_b"
    )
    .unwrap();
    writeln!(gaps, "tick,call,a,b,gap,rest_a,rest_b").unwrap();
    let craft = Craft::lunar();
    let mut f = Flight::try_new(&craft).unwrap();
    f.set_autopilot(false);
    f.launch();
    f.set_throttle(0.);
    f.set_sas(false);
    f.step(CONTROL_DT);
    assert_eq!(f.status, Status::Landed);
    let up = f.pos.normalized();
    let height = f64::from(craft.check().size.height());
    let id = f.add_ship(&craft, Site::Apron).unwrap();
    f.focus_ship(id).unwrap();
    f.nose_test();
    let nose = f.center_altitude() - f.altitude();
    f.pos = up * (Body::Earth.radius() + height + nose + 1.);
    f.vel = f.body.surface_velocity(f.pos) - up * 500.;

    let mut target = f.time;
    let mut pairs = std::collections::BTreeSet::new();
    for tick in 0..7200 {
        target += CONTROL_DT;
        let mut call = 0;
        while f.time < target {
            let start = f.time;
            f.step_to(target);
            let e = f.encounters;
            assert!(start < f.time && f.time <= target && !e.limited);
            let parked = f.debris().iter().filter(|d| d.parked()).count();
            writeln!(
                log,
                "{tick},{call},{start},{},{},{},{},{},{},{},{},{},{parked},{}",
                f.time,
                e.trials,
                e.refinements,
                e.casts,
                e.batches,
                e.candidates,
                f.collision_starts().len(),
                f.terrain().revision(),
                f.debris().len(),
                f.collision_count
            )
            .unwrap();
            if tick >= 600 {
                for c in f.collision_starts() {
                    let [i, j] = c.bodies;
                    assert!(i < f.body_count() && j < f.body_count());
                    let (a, b) = (f.collider(i), f.collider(j));
                    writeln!(
                        events,
                        "{tick},{call},{},{i},{j},{},{},{},{},{},{}",
                        c.time,
                        c.closing_speed,
                        c.impulse.len(),
                        c.dissipated,
                        minimum_gap(&a, &b),
                        a.rest,
                        b.rest
                    )
                    .unwrap();
                    pairs.insert((i, j));
                }
                for &(i, j) in &pairs {
                    let (a, b) = (f.collider(i), f.collider(j));
                    writeln!(
                        gaps,
                        "{tick},{call},{i},{j},{},{},{}",
                        minimum_gap(&a, &b),
                        a.rest,
                        b.rest
                    )
                    .unwrap();
                }
            }
            call += 1;
            assert!(call < 32);
        }
    }
    std::fs::write(out.join("last.ter"), f.terrain().encode()).unwrap();
}
