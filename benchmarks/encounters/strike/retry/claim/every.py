"""Put the newest interruption at every slot, plus one completely clear batch."""
from pathlib import Path
import sys

root = Path(sys.argv[1])
assert not (root / ".git").exists()
p = root / "src/intercraft.rs"
src = p.read_text()
marker = "    #[test]\n    fn interrupted_fragment_batches_match_serial_order_in_both_directions()"
assert src.count(marker)==1
p.write_text(src.replace(marker, """
    #[test]
    fn every_interruption_restores_unvisited_slots() {
        let mut world = dry_tank_above_apron(160.);
        world.companions.push(world.clone_vehicle().into());
        let tank = world.debris[0].clone();
        world.debris.resize(16, tank);
        let pool = debris::workers(&world.debris).unwrap();
        for stop in 0..=16 {
            let mut start = world.clone();
            for (i, d) in start.debris.iter_mut().enumerate() {
                if stop==16 || i>stop || (i<stop && i%2==0) {
                    d.pos.y += 10.;
                }
            }
            for paired in [false,true] {
                let ids = if paired { Slots::all(start.body_count()) } else { Slots::new() };
                let mut cold = start.clone();
                cold.time = CONTROL_DT;
                let serial = cold.probe_floor(&start,&ids);
                if stop==16 {
                    assert_eq!(serial,Ok(None));
                } else if paired {
                    assert_eq!(serial,Err(cold.debris[stop].time));
                } else {
                    assert_eq!(serial,Ok(Some(cold.debris[stop].time)));
                }
                for _ in 0..3 {
                    let mut trial = start.clone();
                    trial.time = CONTROL_DT;
                    trial.debris.reverse();
                    for d in &mut trial.debris { d.pos = Vec3::ZERO; d.time = f64::NAN; }
                    let outcome = pool.install(|| trial.probe_floor_from(&start,&ids,true));
                    assert_eq!(outcome,serial);
                    assert!(bincode::serialize(&trial).unwrap()==bincode::serialize(&cold).unwrap());
                    for (a,b) in trial.debris.iter().zip(&cold.debris) {
                        assert_eq!(format!("{:?}",a.earthworks),format!("{:?}",b.earthworks));
                    }
                }
            }
        }
    }

""" + marker))
