"""Instrument a disposable export. Count all attempts, even if the motion is rejected."""
from pathlib import Path
import sys

root = Path(sys.argv[1])
if (root / ".git").exists() or not (root / "examples/fast_work.rs").exists():
    raise SystemExit("prepare a private fixture export first")


def insert(path, marker, code, after=False):
    f = root / path
    src = f.read_text()
    if src.count(marker) != 1:
        raise ValueError((path, marker, src.count(marker)))
    f.write_text(src.replace(marker, (marker + "\n" + code) if after else (code + "\n" + marker)))


fields = []


def hit(name):
    if name not in fields:
        fields.append(name)
    return f"crate::spin_profile::hit({fields.index(name)});"


insert("src/flight.rs", "let rebound = matches!(step, VehicleStep::Rebound(_));",
       "let _scope = crate::spin_profile::select(1);")
insert("src/debris.rs", "let Motion::Free(coast) = self.motion else {",
       "let _scope = crate::spin_profile::select(2);")
g = "src/ground.rs"
insert(g, "let mut reach = contact_range(start.body, self.radius, self.terrain);", hit("limit"))
insert(g, "contact.min(0.01 / rate)", hit("close"))
insert(g, "let a = self.gap(start, 0.);", hit("sweep"))
insert(g, "let (envelope, stencil) = self.envelope(start, end, a.min(b.abs()) < contact::SKIN);",
       f"""
        {hit('search')}
        if a.min(b) > 0.01 {{ {hit('cm')} }}
        if a.min(b) > 1. {{ {hit('m')} }}
        if a.min(b) > 10. {{ {hit('ten')} }}
        if a.min(b) > 0.01 && dt * (2. * envelope.rate + 0.5 * dt * envelope.curvature) < a.min(b) {{
            {hit('direct')}
            if self.torque == Some(Vec3::ZERO) && self.hull.damage.len()==1
                && self.attitude.water.is_none() && !self.gear.summary().requested()
                && !start.in_air() && start.body == Body::Moon {{ {hit('dry_one')} }}
        }}
       """, True)
insert(g, "let gap = self.measure(arc, time - start.time, &mut None);", hit("interior"))
insert(g, "let (patch, bed) = match arc.patch(range, solid, self.terrain) {", hit("measure"))
insert(g, "let surface = terrain.levels(self.body, self.r.normalized(), self.time);", hit("locate"))
insert(g, "Ok((GroundPatch::at(self, h, terrain), true))", hit("tilted"))
insert("src/contact.rs", "let previous = self.stamp.take();", hit("solve"))
empty = "if buildings.is_empty() && gap > RESPONSE_GAP && !self.carrying_load(time - dt, gap) {"
if (root / "src/contact/rim.rs").exists():
    empty = "&& !self.carrying_load(time - dt, gap)\n        {"
    insert("src/contact/rim.rs", "        Some(Hit {",
           'eprintln!("wall,{:x},{:x},{:x?}", time.to_bits(), dt.to_bits(), [arm.x,arm.y,arm.z,delta.x,delta.y,delta.z].map(f64::to_bits));')
insert("src/contact.rs", empty,
       "if gap >= 0.01 { " + hit("empty") + " }", True)
insert("src/terrain/edits/patch.rs", "return offset;", hit("patch_hit"))
insert("src/terrain/edits/patch.rs", "let ground = r - up * clearance;\n            let offset", hit("patch_miss"))
insert("src/terrain.rs", "self.fixed_levels(body, body.rotation().carry(up, -time))", hit("levels"))
insert("src/terrain.rs", "return entry.surface;", hit("base_hit"))
insert("src/terrain.rs", "lune::<true>(unit * body.radius(), unit, 0.)", hit("lune"))
insert("src/terrain/edits.rs", "let (depth, scar) = self.relief(body, unit, spacing);",
       "if self.0.is_some() { " + hit("relief") + " }")
insert("examples/fast_work.rs", "let before = world.sim.time;", "astral_explorers::spin_profile::reset();")
insert("examples/fast_work.rs", "let ns = if trace", 'astral_explorers::spin_profile::dump(&case, tick);')
insert("examples/saturn_crash.rs", "let before = flight.time;\n        let start = Instant::now();",
       "astral_explorers::spin_profile::reset();")
insert("examples/saturn_crash.rs", "let ms = start.elapsed()", 'astral_explorers::spin_profile::dump(&value, tick);')
if sys.argv[2:] == ["shadow"]:
    import shadow
    shadow.audit(root, insert, hit)

with (root / "src/lib.rs").open("a") as f:
    f.write("""
pub mod spin_profile {
    use std::{cell::Cell, sync::atomic::{AtomicUsize, Ordering::Relaxed}};
    const N: usize = %d;
    thread_local! { static ROLE: Cell<usize> = const { Cell::new(0) }; }
    static TOTAL: [[AtomicUsize; N]; 3] = [const { [const { AtomicUsize::new(0) }; N] }; 3];
    pub struct Role(usize);
    pub fn select(i: usize) -> Role { Role(ROLE.replace(i)) }
    impl Drop for Role { fn drop(&mut self) { ROLE.set(self.0); } }
    pub fn hit(i: usize) { TOTAL[ROLE.get()][i].fetch_add(1, Relaxed); }
    pub fn reset() { for x in TOTAL.iter().flatten() { x.store(0, Relaxed); } }
    pub fn dump(case: &str, tick: usize) {
        for (i,name) in ["outside","pilot","debris"].iter().enumerate() {
            eprint!("spin,{case},{tick},{name}");
            for x in &TOTAL[i] { eprint!(",{}",x.load(Relaxed)); }
            eprintln!();
        }
    }
}
""" % len(fields))
print("type,case,tick,role," + ",".join(fields))
