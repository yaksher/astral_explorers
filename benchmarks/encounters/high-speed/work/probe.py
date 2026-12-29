"""Instrument an isolated source export, never a timed binary."""
import sys
from pathlib import Path

root = Path(sys.argv[1])
if (root / ".git").exists():
    raise SystemExit("Use an archive, not the live checkout")
target = root / "src/intercraft.rs"
s = target.read_text()


def sub(old, new):
    global s
    if s.count(old) != 1:
        raise ValueError((old, s.count(old)))
    s = s.replace(old, new)


def before(old, extra):
    sub(old, extra + "\n" + old)


def after(old, extra):
    sub(old, old + "\n" + extra)


# Work and reasons belong to one trial only. Reset at the candidate screen.
after("pub(super) struct Workspace {", """
    reason: &'static str,
    built: usize,
    visits: usize,
    narrow: usize,
    considered: usize,
    advanced: usize,
    pilot_ns: u128,
    companion_ns: u128,
    pieces_ns: u128,
""")
before("            if local {\n                self.candidates(world, until - start);", """
            self.reason = "floor";
            self.built = 0;
            self.visits = 0;
            self.narrow = 0;
            self.considered = 0;
            self.advanced = 0;
            self.pilot_ns = 0;
            self.companion_ns = 0;
            self.pieces_ns = 0;
            let phase_start = std::time::Instant::now();
""")
before("            allow_apart = false;", """
            let broad_ns = phase_start.elapsed().as_nanos();
            let candidate_count = self.pairs.len();
""")
after("    fn build_proxy(&mut self, id: usize, start: &Flight, end: &Flight, dt: f64) {", "self.built += 1;")
after("            let av = start.collider(a);", "self.considered += 1;")
after("                for y in right {\n                    let v = y.path.velocity - x.path.velocity;", "self.visits += 1;")
before("                    let initial = |h: Touch| dv + bv.surface(y, h.arm_b) - av.surface(x, h.arm_a);", "self.narrow += 1;")
before("        let mut common = match step {", "let watch = std::time::Instant::now();")
after("        let sweep = common.is_some();\n        loop {", "self.pilot_ns += watch.elapsed().as_nanos(); self.advanced += 1; let watch = std::time::Instant::now();")
before("            let earlier = if probe_floor", """
            self.companion_ns += watch.elapsed().as_nanos();
            let watch = std::time::Instant::now();
""")
sub("                trial.probe_floor(world, &self.participants)?", """
                let r = trial.probe_floor(world, &self.participants);
                if r.is_err() { self.pieces_ns += watch.elapsed().as_nanos(); }
                r?
""")
before("            let Some(earlier) = earlier else { break };", "self.pieces_ns += watch.elapsed().as_nanos();")
before("                let mut trial = self.motion_snapshot(world, &step, warp, previous);", "let watch = std::time::Instant::now();")
after("                let mut trial = self.motion_snapshot(world, &step, warp, previous);", "let snapshot_ns = watch.elapsed().as_nanos(); let watch = std::time::Instant::now();")
after("                let mut probe = self.advance_trial(world, &mut trial, step, warp, check);", "let advance_ns = watch.elapsed().as_nanos();")
before("                    probe = Err(STEP);", 'self.reason = "rebound";')
before("            return Err(ground - start.time);", 'self.reason = "onset";')
for reason in ["unload", "drag", "jump"]:
    s = s.replace("return Err(span);", 'self.reason = "' + reason + '"; return Err( span );', 1)
before("                            return Err(STEP);", 'self.reason = "elastic";')
before("            Err(unresolved.max(dt * 0.5).min(dt * 0.9).min(support_limit))", 'self.reason = "unresolved";')
before("            Err(support_limit)", 'self.reason = "support";')
sub("                    match probe.and_then(|()| {", """
                    let watch = std::time::Instant::now();
                    let casts = self.stats.casts;
                    let result = probe.and_then(|()| {""")
sub("""                    }) {
                        Err(shorter) => {""", """
                    });
                    let sweep_ns = watch.elapsed().as_nanos();
                    let (reason, span) = match result {
                        Err(t) => (self.reason, t),
                        Ok(t) if t >= dt => ("full", t),
                        Ok(t) if t > 0. => ("prefix", t),
                        Ok(t) => ("zero", t),
                    };
                    eprintln!("trial,{start},{dt},{reason},{span},{count},{candidate_count},{},{},{},{},{},{},{broad_ns},{snapshot_ns},{advance_ns},{sweep_ns},{},{},{}",
                        self.considered,self.built,self.visits,self.stats.casts-casts,self.narrow,self.advanced,
                        self.pilot_ns,self.companion_ns,self.pieces_ns);
                    match result {
                        Err(shorter) => {""")
target.write_text(s)
example = root / "examples/saturn_crash.rs"
s = example.read_text()
after("    for tick in 0..ticks {", 'eprintln!("tick,{tick}");')
example.write_text(s)
