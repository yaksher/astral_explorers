"""Add phase markers to a private stock source export only."""
from pathlib import Path
import sys

root = Path(sys.argv[1])
if (root / ".git").exists():
    raise SystemExit("use a private archive")


def change(file, old, new):
    p = root / file
    s = p.read_text()
    if s.count(old) != 1:
        raise ValueError((file, old, s.count(old)))
    p.write_text(s.replace(old, new))


def inject(file, marker, code):
    change(file, marker, code + "\n" + marker)


def timer(file, marker, expr):
    p = root / file
    s = p.read_text()
    if s.count(marker) != 1:
        raise ValueError(marker)
    i = s.index("{", s.index(marker)) + 1
    p.write_text(s[:i] + f"\nlet _meter=crate::probe::{expr};\n" + s[i:])


(root / "src/probe.rs").write_bytes(Path(__file__).with_name("probe.rs").read_bytes())
with (root / "src/lib.rs").open("a") as f:
    f.write("\npub mod probe;\n")
e = "examples/saturn_crash.rs"
inject(e, "for tick in 0..ticks {", "astral_explorers::probe::flush(0, Instant::now(), false);")
inject(e, "let ms = start.elapsed()", "astral_explorers::probe::flush(tick,start,true);")
p = "src/debris_parallel.rs"
change(p, "let work = || loop {", """
    let lanes=Mutex::new([crate::probe::Lane::default();4]);
    let origin=std::time::Instant::now();
    let work=||{
        let begin=crate::probe::enter(origin);
        loop {""")
change(p, "    };\n    rayon_core::scope", """
        }
        crate::probe::leave(&lanes,origin,begin);
    };
    rayon_core::scope""")
inject(p, "// Restore precisely", "crate::probe::batch(lanes.into_inner().unwrap(),origin);")
f = "src/intercraft.rs"
for i, name in enumerate(("motion_snapshot", "advance_trial", "first_sweep", "resolve", "advance_pilot"), 1):
    timer(f, "    fn " + name + "(", f"timer({i})")
inject(f, "let mut trial = self.motion_snapshot(world, &step, warp, previous);", "crate::probe::begin();")
inject(f, "let Some(earlier) = earlier else { break };", "")
inject(f, "if earlier == world.time {", "crate::probe::finish(5);")
inject(f, "if trial.debris.len() != count && dt > 1e-6 {",
       "if trial.debris.len()!=count && dt>1e-6 { crate::probe::finish(3); }")
inject(f, "if dt <= 0. || trial.debris.len() != count {",
       "let floor_stop=probe.is_err();\nif dt<=0. || trial.debris.len()!=count {crate::probe::finish(1);}")
inject(f, "// A real ground strike can be closer", "crate::probe::finish(if floor_stop {2} else {3});")
inject(f, "if t >= dt {\n                                let first",
       "crate::probe::finish(if t>=dt {1} else {4});")
d = "src/debris.rs"
timer(d, "    pub(super) fn commit_piece_cuts(", "timer(11)")
p = root / d
text = p.read_text()
i, j = text.index("    fn step_piece("), text.index("    fn check_rest(")
s = text[i:j]


def pre(marker, code):
    global s
    if s.count(marker) != 1:
        raise ValueError((marker, s.count(marker)))
    s = s.replace(marker, code + "\n" + marker)


pre("if target <= self.time", """
    let mut watch=crate::probe::Piece::new(if self.parked(){2}else{self.frame.is_some() as usize},
                                          contact.is_some(),self.instances.len());""")
pre("let start = arc.time;", "watch.add(3);watch.mark(6);")
pre("let mut air =", "watch.mark(7);")
pre("// Vaporization", "watch.mark(8);")
pre("let sweep = Sweep::new(\n                &self.hull,", "watch.mark(9);")
pre("let exposure =", "watch.mark(10);")
pre("let mut endpoint = None;", "watch.mark(11);")
pre("let mut changed = false;", "watch.mark(12);")
pre("if contact.is_some() {", "watch.add(4);")
pre("arc = old;", "watch.add(5);watch.mark(11);")
pre("let trial = if trial.end", "watch.mark(10);")
pre("self.recovery\n                .advance", "watch.mark(13);")
pre("if self.gear.requested()\n                && self.instances", "watch.mark(14);")
pre("if ablation > 0. {\n                self.ablate", "watch.mark(8);")
pre("if boundary == Some(Boundary::Pressure)", "watch.mark(15);")
pre("let settled = self.contact(", "watch.mark(16);")
pre("// Only an unpublished", "watch.mark(17);")
p.write_text(text[:i]+s+text[j:])
timer("src/rotation.rs", "    pub fn force(self, body: Body, s: State)", "inner(0)")
timer("src/ground.rs", "    fn terrain_advance(", "inner(2)")
