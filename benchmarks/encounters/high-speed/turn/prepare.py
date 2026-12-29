"""Create a private source mirror, with optional counters or a candidate patch."""
from pathlib import Path
import argparse
import shutil
import subprocess

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]


def replace(file, changes):
    code = file.read_text()
    for a, b in changes:
        if code.count(a) != 1:
            raise ValueError((file, a, code.count(a)))
        code = code.replace(a, b)
    file.write_text(code)


def counters(src):
    shutil.copyfile(HERE / "stamp.rs", src / "stamp.rs")
    field = "#[serde(skip)]\n    pub(in crate::flight) turn: Vec<stamp::Stamp>,\n"
    replace(src / "flight.rs", [
        ("pub struct Flight {\n", "pub struct Flight {\n    " + field),
        ("vehicle_fields!(\n    time,", "vehicle_fields!(\n    turn,\n    time,"),
        ("let mut flight = Self {\n", "let mut flight = Self {\n            turn: Vec::new(),\n"),
        ("let until = sweep.limit(start, until, !active, approach);", """
        stamp::start(start.time, until);
        let until = sweep.limit(start, until, !active, approach);
        stamp::edit(|s| s.limit = until);"""),
        ("*self = end;\n        Ok(radial.map", """stamp::edit(|s| {s.end = end.time; s.ground = ground == Some(Boundary::Ground) && radial.is_none();});
        *self = end;
        Ok(radial.map"""),
        ("self.contact_step(elapsed, applied, high_energy);", """
            let one = self.display_group().instances.len() == 1; stamp::record(&mut self.turn, self.time, one);
            self.contact_step(elapsed, applied, high_energy);"""),
    ])
    with (src / "flight.rs").open("a") as f:
        f.write('\n#[path = "stamp.rs"] mod stamp;\n')
    replace(src / "debris.rs", [
        ("pub struct Debris {\n", "pub struct Debris {\n    " + field),
        ("reuse_clone!(Debris {\n", "reuse_clone!(Debris {\n    turn,\n"),
        ("let mut piece = Self {\n", "let mut piece = Self {\n            turn: Vec::new(),\n"),
        ("let settled = self.contact(&mut arc, dt, terrain, applied, measured);", """
            stamp::record(&mut self.turn, arc.time, self.instances.len() == 1);
            let settled = self.contact(&mut arc, dt, terrain, applied, measured);"""),
    ])
    replace(src / "ground.rs", [
        ("contact.min(0.01 / rate)", """stamp::edit(|s| {
                s.omega = rate;
                s.turn = 0.01 / rate < contact.min(20. / speed) && start.time + 0.01 / rate < end;
            });
            contact.min(0.01 / rate)"""),
        ("let b = self.measure(end.into(), dt, endpoint);", """let b = self.measure(end.into(), dt, endpoint);
        stamp::edit(|s| {s.near = true; s.a = a; s.b = b;});"""),
        ("if check == contact::Recheck::Repeated {", """stamp::edit(|s| s.retry = if check == contact::Recheck::Repeated {2} else {1});
            if check == contact::Recheck::Repeated {"""),
        ("let gap = self.measure(arc, time - start.time, &mut None);", """stamp::edit(|s| s.search += 1);
            let gap = self.measure(arc, time - start.time, &mut None);"""),
    ])


def audit(dest):
    # Count attempts separately. A rejected prediction is still work.
    ground = dest / "src/ground.rs"
    with ground.open("a") as f:
        f.write("""
use std::sync::atomic::{AtomicU64, Ordering};
static FREE_STARTS: AtomicU64 = AtomicU64::new(0);
impl Flight {
    pub fn audit_starts(tick: usize) {
        eprintln!("bound,{tick},{}", FREE_STARTS.swap(0, Ordering::Relaxed));
    }
}
""")
    replace(ground, [
        ("debug_assert!(self.gap(start, 0.) >= lower);", """
                assert!(self.gap(start, 0.) >= lower);
                FREE_STARTS.fetch_add(1, Ordering::Relaxed);"""),
    ])
    replace(dest / "examples/saturn_crash.rs", [
        ("let work = flight.encounters;", "Flight::audit_starts(tick); let work = flight.encounters;"),
        ("if trace { println!(\"{tick},{:016x}\", digest(flight)); }",
         "if trace { Flight::audit_starts(tick); println!(\"{tick},{:016x}\", digest(flight)); }"),
    ])


def mirror(dest, probe):
    dest.mkdir(parents=True)
    for entry in ("Cargo.lock", "Cargo.toml", "build.rs"):
        shutil.copyfile(ROOT / entry, dest / entry)
    for entry in ("content", "native", "tests", "benchmarks"):
        (dest / entry).symlink_to(ROOT / entry, target_is_directory=True)
    src = dest / "src"
    shutil.copytree(ROOT / "src", src)
    shutil.copytree(ROOT / "examples", dest / "examples")
    if probe:
        counters(src)
    fixture = (src / "ground/fast_ground.rs").read_text()
    with (src / "ground.rs").open("a") as f:
        f.write("\n" + fixture[fixture.index("fn fixture("):fixture.index("// Cover the complete")])
        f.write("""
impl Flight {
    pub fn turn_case(name: &str) -> crate::pilot::Run {
        crate::pilot::Run::new(fixture(name).0)
    }
}
""")
    file = dest / "examples/saturn_crash.rs"
    replace(file, [
        ("let mut flight = Flight::try_new(&craft)?;", """let mut flight = Flight::try_new(&craft)?;
    if mode == "ground" {
        let mut run = Flight::turn_case(&format!("ground-{value}"));
        if trace { println!("tick,state"); } else { println!("tick,time_s,step_ms,trials,refinements,casts,coupled_steps,batches,debris,edits,hits,parts_lost,altitude_m,surface_m_s,status"); }
        for tick in 0..ticks {
            let before = run.sim.time;
            let start = Instant::now();
            run.tick();
            let ms = start.elapsed().as_secs_f64() * 1000.;
            let flight = &mut run.sim;
            assert!(flight.time > before && !flight.encounters.limited && flight.debris().iter().all(|d| d.time == flight.time));
            DUMP
            if trace { println!("{tick},{:016x}", digest(flight)); }
            else {
                let w = flight.encounters;
                println!("{tick},{:.12},{ms:.6},{},{},{},{},{},{},{},{},{},{:.6},{:.6},{:?}", flight.time, w.trials, w.refinements, w.casts, w.coupled_steps, w.batches, flight.debris().len(), flight.terrain().revision(), flight.collision_count, flight.parts_lost, flight.altitude(), flight.surface_velocity().len(), flight.status);
            }
        }
        return Ok(());
    }""".replace("DUMP", "flight.turn_dump(tick);" if probe else "")),
    ])
    if probe:
        replace(file, [("let work = flight.encounters;", "flight.turn_dump(tick); let work = flight.encounters;")])
        file.write_text(file.read_text().replace("let start = Instant::now();", "").replace(
            "let ms = start.elapsed().as_secs_f64() * 1000.;", "let ms = 0.0;"))


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("dest", type=Path)
    parser.add_argument("--probe", action="store_true")
    parser.add_argument("--patch", type=Path)
    parser.add_argument("--audit", action="store_true")
    args = parser.parse_args()
    if (args.probe and args.patch) or (args.audit and not args.patch):
        parser.error("choose --probe, --patch [--audit], or neither")
    mirror(args.dest, args.probe)
    if args.patch:
        subprocess.run(["git", "apply", str(args.patch.resolve())], cwd=args.dest, check=True)
        if "struct FreeStart" not in (args.dest / "src/ground.rs").read_text():
            raise RuntimeError("candidate patch absent in private source")
    if args.audit:
        audit(args.dest)
