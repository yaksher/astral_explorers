// Concatenated after the unchanged saturn_crash.rs fixtures and digest.
#[cfg(slices)]
#[path = "../benchmarks/encounters/slices/session.rs"]
mod session;

#[cfg(slices)]
use astral_explorers::gate::Budget;
use std::time::Duration;

const UNITS: usize = 32;
const WIDTH: Duration = Duration::from_millis(8);

fn main() {
    let args = env::args().skip(1).collect::<Vec<_>>();
    #[cfg(slices)]
    if args == ["session"] {
        return session::run();
    }
    let [mode, case] = args.as_slice() else {
        panic!("proof | fine | clock, then 500 | 250 | fly");
    };
    let timed = mode == "clock";
    assert!(timed || mode == "proof" || mode == "fine");
    let (speed, ticks) = match case.as_str() {
        "500" => (500., 181),
        "250" => (250., 181),
        "fly" => (0., 1200),
        _ => panic!("unknown case"),
    };
    let craft = Craft::lunar();
    let mut writer = Box::new(Flight::try_new(&craft).unwrap());
    if speed == 0. {
        writer.launch();
        writer.set_throttle(1.);
        writer.set_sas(true);
    } else {
        parked(&mut writer, &craft, speed).unwrap();
    }
    let mut visible = writer.clone();
    let mut rows = Vec::with_capacity(ticks * 16);
    if !timed {
        println!(
            "tick,time_s,trials,refinements,casts,coupled_steps,batches,debris,edits,hits,parts_lost,altitude_m,surface_m_s,status,state,events,epoch,units,yields,retries,loaded,same_epoch,bytes"
        );
    }
    for tick in 0..ticks {
        let before = writer.time;
        if speed == 0. && tick == 120 {
            writer.steer(1., 0., 0.);
        }
        #[cfg(slices)]
        let last = (!timed).then(|| digest(&visible));
        let mut start = timed.then(Instant::now);
        #[cfg(slices)]
        let (slice, extra) = {
            let quota = if mode == "fine" { 1 } else { UNITS };
            let mut job = writer.job(Budget::new(quota, timed.then_some(WIDTH), !timed));
            let bytes = job.bytes();
            let mut index = 0;
            loop {
                if let std::task::Poll::Ready((done, _, counts)) = job.service() {
                    writer = done;
                    assert_eq!(index, counts.yields);
                    if !timed {
                        assert_eq!(index, counts.units.saturating_sub(1) / quota);
                    }
                    break (index, (counts, bytes));
                }
                if let Some(now) = start {
                    rows.push((tick, index, now.elapsed().as_nanos(), false, visible.time));
                } else {
                    assert_eq!(last, Some(digest(&visible)));
                }
                index += 1;
                assert!(index < 10000, "stalled private tick {tick}");
                start = timed.then(Instant::now);
            }
        };
        #[cfg(not(slices))]
        let slice = {
            writer.step(DT);
            0usize
        };
        // Same one reusable publication copy in both arms. Like the game,
        // the snapshot excludes pending collision starts. Consume the
        // writer's original batch before starting the next tick.
        visible.clone_from(&writer);
        if let Some(now) = start {
            rows.push((tick, slice, now.elapsed().as_nanos(), true, visible.time));
        }
        assert!(writer.time > before && !writer.encounters.limited);
        assert!(writer.ships().all(|s| s.time == writer.time));
        assert!(writer.debris().iter().all(|d| d.time == writer.time));
        if timed {
            continue;
        }
        let w = writer.encounters;
        let mut events = DefaultHasher::new();
        for s in writer.ships() {
            bincode::serialize(s.collision_starts())
                .unwrap()
                .hash(&mut events);
            bincode::serialize(s.events()).unwrap().hash(&mut events);
        }
        print!(
            "{tick},{:.9},{},{},{},{},{},{},{},{},{},{:.3},{:.3},{:?},{:016x},{:016x},{},",
            writer.time,
            w.trials,
            w.refinements,
            w.casts,
            w.coupled_steps,
            w.batches,
            writer.debris().len(),
            writer.terrain().revision(),
            writer.collision_count,
            writer.parts_lost,
            writer.altitude(),
            writer.surface_velocity().len(),
            writer.status,
            digest(&writer),
            events.finish(),
            writer.time,
        );
        #[cfg(slices)]
        {
            let (counts, bytes) = extra;
            println!(
                "{},{},{},{},{},{bytes}",
                counts.units, counts.yields, counts.retries, counts.loaded, counts.same_epoch
            );
        }
        #[cfg(not(slices))]
        println!("0,0,0,0,0,0");
    }
    if timed {
        println!("tick,slice,elapsed_ns,committed,epoch_s");
        for (tick, slice, ns, committed, epoch) in rows {
            println!("{tick},{slice},{ns},{committed},{epoch}");
        }
    }
}
