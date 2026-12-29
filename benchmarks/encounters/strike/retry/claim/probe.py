"""Poison scratch slots and compare every activated trial to a fresh whole-world copy."""
from pathlib import Path
import sys

root = Path(sys.argv[1])
assert not (root / ".git").exists() and not (root / "target").exists()
p = root / "src/intercraft.rs"
s = p.read_text()
old = """                let mut probe =
                    self.advance_candidate(world, &mut trial, step, warp, check, scratch);"""
assert s.count(old)==1
s = s.replace(old, """                let mut scratch = scratch;
                let reference = scratch.as_mut().map(|prior| {
                    prior.reverse();
                    for d in prior {
                        d.pos = Vec3::ZERO;
                        d.time = f64::NAN;
                    }
                    let mut full = Box::new(world.clone());
                    let mut end = match &step {
                        VehicleStep::Free(t) => *t,
                        VehicleStep::Sweep(t) | VehicleStep::Rebound(t) => **t,
                        _ => unreachable!()
                    };
                    let plan = match &step {
                        VehicleStep::Free(t) => VehicleStep::Free(*t),
                        VehicleStep::Sweep(_) => VehicleStep::Sweep(&mut end),
                        VehicleStep::Rebound(_) => VehicleStep::Rebound(&mut end),
                        _ => unreachable!()
                    };
                    let saved = self.stats;
                    let result = self.advance_trial(world, &mut full, plan, warp, check);
                    let changes = self.stats.refinements;
                    self.stats = saved;
                    (full, end, changes, result)
                });
""" + old + """
                if let Some((expected, end, refinements, result)) = reference {
                    assert_eq!(until.to_bits(), end.to_bits());
                    assert_eq!(self.stats.refinements, refinements);
                    assert_eq!(probe.map_err(f64::to_bits), result.map_err(f64::to_bits));
                    assert!(bincode::serialize(&*trial).unwrap()==bincode::serialize(&*expected).unwrap());
                    for (a,b) in trial.debris.iter().zip(&expected.debris) {
                        assert_eq!(format!("{:?}",a.earthworks),format!("{:?}",b.earthworks));
                    }
                    eprintln!("R,{},{},{},{},{},{},{}", world.time, trial.time, count, trial.debris.len(),
                        u8::from(result.is_err()), u8::from(self.participants.contains(0)),rebound);
                } else {
                    eprintln!("F,{:?},{},{},{},{},{},{},{}",world.status, check, previous, linked, count,
                        world.companions.len(), world.target.is_some(), world.autopilot);
                }""")
p.write_text(s)
p = root / "src/debris_parallel.rs"
s = p.read_text()
key = "    let i = stop?;"
assert s.count(key)==1
p.write_text(s.replace(key, """    if matches!(order, Order::CopyNewest) {
        eprintln!("J,{},{},{},{}", original.len(),pending.len(),stop.unwrap_or(original.len()),target);
    }
""" + key))
p = root / "examples/saturn_crash.rs"
p.write_text(p.read_text().replace("for tick in 0..ticks {",'for tick in 0..ticks { eprintln!("T,{tick}");'))
