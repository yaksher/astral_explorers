"""Apply only to the private corrected-dry build archive."""
from pathlib import Path
import os
import re
import shutil

HERE = Path(__file__).resolve().parent


def require_private_source():
    root = HERE.parents[2] / "dist" / "23-opening-alloc"
    arm = Path(os.environ["ARM"]).resolve()
    if arm.parent != root or Path.cwd() != arm / "source" or (arm / "pin").exists():
        raise SystemExit("Use build.sh with a fresh private archive.")


def edit(file, *replacements):
    path = Path("src") / (file + ".rs")
    data = path.read_text()
    for old, new, *n in replacements:
        assert data.count(old) == (n or [1])[0], (file, old, data.count(old))
        data = data.replace(old, new)
    path.write_text(data)


def before(needle, expr):
    return needle, expr + "\n" + needle


def tag(file, phase, *names):
    path = Path("src") / (file + ".rs")
    data = path.read_text()
    for name in names:
        pattern = r"\bfn " + name + r"\b[^{}]*\{"
        if file == "contact" and name == "solve_from":
            pattern = r"\bfn solve_from\b[^{}]*Surface \{[^{}]*\}[^{}]*\{"
        found = list(re.finditer(pattern, data))
        if file == "intercraft" and name in ("transmit", "separate"):
            found = [m for m in found if "&mut self, world: &mut Flight" in m.group()]
        assert len(found) == 1, (file, name, len(found))
        i = found[0].end()
        site = f'"{file}.{name}"'
        guard = f'phase("{phase}",{site})' if phase else f'site({site})'
        data = data[:i] + f"\nlet _site = crate::opening::{guard};" + data[i:]
    path.write_text(data)


def instrument_copies():
    # Keep the original field action between hooks in both variants.
    edit("lib", before("macro_rules! reuse_clone {", """
macro_rules! opening_field {
    (Debris, crush, $dst:ident, $src:ident, $action:expr) => {{
        let _grant = $dst.crush.audit_destination(&$src.crush);
        $action;
        $dst.crush.audit_size(&$src.crush);
    }};
    ($name:ident, $field:ident, $dst:ident, $src:ident, $action:expr) => { $action };
}
"""))
    edit("crumple", before("impl Crush {", """
impl Crush {
    pub(in crate::flight) fn audit_destination(&self, src: &Self) -> crate::opening::Guard {
        // Every observed forming set fits in the inline word. Thus the
        // travel Vec is the only possible heap request in this clone.
        assert!(src.forming.iter().all(|id| id < 64));
        let stride = std::mem::size_of::<Fold>();
        crate::opening::destination(self.travel.capacity() * stride, src.travel.len() * stride)
    }
    pub(in crate::flight) fn audit_size(&self, src: &Self) {
        assert_eq!(self.travel.len(), src.travel.len());
        assert_eq!(self.travel.capacity(), src.travel.len());
        assert!(self.travel.is_empty() || self.travel.as_ptr() != src.travel.as_ptr());
    }
}
"""))


def install():
    shutil.copyfile(HERE / "probe.rs", "src/opening.rs")
    instrument_copies()
    action = ("reuse_clone!(@copy self source $field $($copy)?)"
              if "@copy " in Path("src/lib.rs").read_text()
              else "self.$field.clone_from(&source.$field)")
    edit("lib", ("mod airframe;", "pub mod opening;\nmod airframe;"),
         ("$field: self.$field.clone()", '''$field: {
             let _s = crate::opening::site(concat!("clone.",stringify!($name),".",stringify!($field)));
             self.$field.clone() }'''),
         ("$(" + action + ";)+", '''$({
             let _s = crate::opening::site(concat!("clone.",stringify!($name),".",stringify!($field)));
             opening_field!($name, $field, self, source, ''' + action + '''); })+'''))
    edit("flight", ("$field: self.$field.clone()", '''$field: {
            let _s = crate::opening::site(concat!("clone.Flight.", stringify!($field)));
            self.$field.clone() }'''),
         ("$(self.$field.clone_from(&from.$field);)+", '''$({
             let _s = crate::opening::site(concat!("clone.Flight.",stringify!($field)));
             self.$field.clone_from(&from.$field); })+'''),
         before("        self.encounters = EncounterStats::default();\n        self.contacts.starts.clear();",
                'let _lane = crate::opening::lane(crate::opening::parent(), "interval");'))
    edit("scratch", ("pub(crate) fn new(", "#[track_caller]\n    pub(crate) fn new("),
         before("            Self::Heap(vec![initial; len])", """
            let caller = std::panic::Location::caller();
            let _s = crate::opening::line(caller.file(),caller.line());"""))
    edit("debris_parallel",
         before("    rayon_core::scope(|scope| {", '''    let parent = crate::opening::parent();
    let work = || { let _lane = crate::opening::lane(parent,"claim"); work() };
    let _pool = crate::opening::site("parallel.scope");'''),
         before("    pieces[extra.clone()].clone_from_slice(&original[extra]);",
                'let _reset = crate::opening::phase("reset","parallel.restore");'))
    edit("intercraft",
         before("                self.stats.trials += 1;", "let candidate = crate::opening::trial(1);"),
         before("                    Self::accept_motion(world, &mut trial, true, 0);","candidate.finish(1);"),
         before("                            if t >= dt {\n                                let first = trial.companions.len();",
                "candidate.finish(usize::from(t >= dt));"),
         before("            let mut trial = self.motion_snapshot(world, &step, warp, 0);",
                "let forwarded = crate::opening::trial(2);"),
         before("            Self::accept_motion(world, &mut trial, sweep, 0);","forwarded.finish(1);"),
         before("        let mut next = self.snapshot(world);","let apart = crate::opening::trial(3);"),
         before("            world.commit_piece_cuts();\n            return true;", "apart.finish(1);"),
         before("        self.trial = Some(next);\n        complete", "apart.finish(usize::from(complete));"),
         before("        let mut rebound = None;\n        let mut common = match step", "let mut segment = crate::opening::trial(4);"),
         ("                trial.clone_from(world);\n                trial.companions[i] = changed;", """
                segment.finish(2);
                segment = crate::opening::trial(4);
                {let _reset = crate::opening::phase("reset","reset.zero"); trial.clone_from(world);}
                trial.companions[i] = changed;"""),
         ("            trial.clone_from(world);\n            let mut end = earlier;", """
            segment.finish(0);
            segment = crate::opening::trial(4);
            {let _reset = crate::opening::phase("reset","reset.earlier"); trial.clone_from(world);}
            let mut end = earlier;"""),
         before("        Ok(())\n    }\n\n    fn forward(", "segment.finish(1);"))
    edit("compression",
         before("                let mut trial = self.snapshot(world);\n                let clear", "let _probe = crate::opening::trial(5);"),
         before("            let mut trial = self.snapshot(world);\n            if !pulse.advance", "let pulse_step = crate::opening::trial(6);"),
         before("            std::mem::swap(world, trial.as_mut());", "pulse_step.finish(1);"))
    edit("terrain/edits",
         before("            let journal = Arc::make_mut(self.0.as_mut().unwrap());",
                'let _s = crate::opening::phase("terrain","terrain.extend");'),
         before("        Arc::make_mut(self.0.get_or_insert_with(Arc::default)).push(cut);",
                'let _s = crate::opening::phase("terrain","terrain.push");'))
    tag("intercraft","snapshot","snapshot","motion_snapshot")
    tag("intercraft","advance","advance_trial","advance_pilot","accept_motion")
    tag("intercraft","floor","refine_ground")
    tag("intercraft","sweep","candidates","broad_phase","reset_proxies","build_proxy",
        "first_sweep","touching","simultaneous")
    tag("intercraft","response","resolve","transmit","separate","supports","complete_island")
    tag("intercraft/rest","response","settle")
    tag("intercept","sweep","advance_clear")
    tag("compression","response","compress","start_compression")
    tag("manifold","response","seed","store")
    tag("debris","floor","probe_floor")
    tag("debris","advance","advance_debris","advance_companions")
    tag("debris",None,"step_piece","advance","finish_pieces","assemble","fracture","commit_piece_cuts")
    tag("debris","response","contact","receive_blows")
    tag("flight","advance","advance_forces")
    tag("structure",None,"update_row","advance","failed_release","detach_failed")
    tag("thermal",None,"predict","commit")
    tag("ground","floor","advance_path","terrain_advance","measure")
    tag("ground","response","receive_blows","break_attachments","contact_step")
    tag("ground_damage","earth","resolve_earthworks","apply")
    tag("contact","response","solve_from","balanced_on_deck","apply_wear")
    tag("flight","floor","advance_probed")
    tag("flight","other","advance_interval")
    example = Path("examples/saturn_crash.rs").read_text().split("    let initial = flight.time;")[0]
    example = example.replace("    time::Instant,\n", "").replace("let trace =", "let _trace =")
    assert "Instant" not in example
    Path("examples/opening_alloc.rs").write_text(example + (HERE / "driver.rs").read_text())


if __name__ == "__main__":
    require_private_source()
    install()
