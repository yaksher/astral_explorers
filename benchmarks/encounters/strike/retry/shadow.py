"""Instrument a disposable export, never the release source."""
from pathlib import Path
import subprocess
import sys

base = "745014cfc0dc218d7e23eb528278aedfe56a8138"
root = Path(sys.argv[1])
root.mkdir()
inputs = ("Cargo.toml Cargo.lock build.rs src examples native content tests benchmarks/air "
          "benchmarks/orbit benchmarks/mission benchmarks/frame/contract.metal "
          "benchmarks/spaceplane benchmarks/rover")
with subprocess.Popen(["git", "archive", base, *inputs.split()], stdout=subprocess.PIPE) as git:
    subprocess.run(["tar", "-xf", "-", "-C", root], stdin=git.stdout, check=True)
    assert git.wait() == 0


def edit(name, old, new):
    path = root / name
    text = path.read_text()
    assert text.count(old) == 1, old
    path.write_text(text.replace(old, new))


def after(name, old, new):
    edit(name, old, old + "\n" + new)


after("examples/saturn_crash.rs", "for tick in 0..ticks {", 'eprintln!("T,{tick}");')
after("src/airframe.rs", "impl Hinges {", "pub(crate) fn travel(self) -> f64 { self.travel }")
after("src/rotation.rs", "impl Attitude {\n    /// Immersion", """
    pub(super) fn trial_bytes(&self) -> Vec<u8> {
        bincode::serialize(&(self,self.targets_committed,&self.gimbal_targets,
            &self.gimbal_sample,&self.incident)).unwrap()
    }
    /// Immersion""")
after("src/intercraft.rs", "let check = self.stats.refinements > 0;", """
    eprintln!("A,{start},{}",world.supports.is_empty());""")
after("src/intercraft.rs", "let mut probe = self.advance_trial(world, &mut trial, step, warp, check);",
      'eprintln!("F,{}",u8::from(probe.is_err()));')
d = "src/debris.rs"
after(d, "pub(super) use parallel::workers;", """
thread_local! { pub(super) static SLOT: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) }; }
type Record = (Vec<u8>,Vec<u8>);
static PREP: std::sync::Mutex<Vec<Option<Record>>> = std::sync::Mutex::new(Vec::new());
static WORLD: std::sync::Mutex<Option<(f64,Terrain)>> = std::sync::Mutex::new(None);
""")
after(d, "debug_assert_eq!(self.debris.len(), start.debris.len());\n        if !start.companions.is_empty() {", """
    let terrain = self.terrain.clone();
    let mut previous = WORLD.lock().unwrap();
    let new = previous.as_ref().is_none_or(|(s,t)| *s!=start.time || !t.same_snapshot(&terrain));
    if new {
        *previous = Some((start.time,terrain));
        PREP.lock().unwrap().clear();
    }
    drop(previous);
    eprintln!("G,{},{},{},{}",start.time,self.time,self.debris.len(),u8::from(new));""")
edit(d, "piece.step_piece(self.time, &self.terrain, None, paired.then_some(self.time));", """
    SLOT.set(Some(i));
    piece.step_piece(self.time, &self.terrain, None, paired.then_some(self.time));
    SLOT.set(None);
    eprintln!("V,{i},{},{},{:?}",piece.time,u8::from(paired),std::thread::current().id());""")
after(d, "if let Some(i) = stop {\n                let piece = &self.debris[i];", """
    eprintln!("W,{i}");""")
after(d, "let burning = self.open_releases();\n        while arc.time < target {", """
    let input = SLOT.get().filter(|_| arc.time==self.time).map(|_| {
        let mut input = bincode::serialize(&*self).unwrap();
        input.extend(self.attitude.trial_bytes());
        input
    });""")
after(d, "let trial = predict(until);", """
    if let (Some(i),Some(input)) = (SLOT.get(),input) {
        let mut output = self.attitude.trial_bytes();
        output.extend(bincode::serialize(&(torque,max_air_step,axis,
            burn.air.fins.command,burn.air.fins.travel(),ablation)).unwrap());
        let mut rec = PREP.lock().unwrap();
        if rec.len()<=i {rec.resize_with(i+1,Default::default);}
        let same = rec[i].as_ref().map_or(0,|(old,p)| if old!=&input {1} else if p!=&output {2} else {3});
        eprintln!("P,{i},{same},{},{},{},{},{},{}",input.len(),output.len(),
            trial.end,self.instances.len(),u8::from(self.frame.is_some()),u8::from(self.natural()));
        rec[i] = Some((input,output));
    }""")
after(d, "let applied = burn.direction * burn.force;\n            let burned = self.thermal.commit(trial);", """
    if let Some(i)=SLOT.get() {eprintln!("S,{i},{start},{},{:?}",arc.time,boundary);}""")
after("src/ground.rs", "let a = self.gap(start, 0.);\n        let b = self.measure(end.into(), dt, endpoint);", """
    if let Some(i)=super::debris::SLOT.get() {eprintln!("B,{i},{},{},{},{}",start.time,end.time,a,b);}""")
