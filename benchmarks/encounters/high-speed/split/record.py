"""Extend only a throwaway ../pair/probe.py export. No timings from this build."""
from pathlib import Path
import sys
import subprocess

sys.path.insert(0, str(Path(__file__).resolve().parent.parent / "pair"))
from probe import BASE, prepare, replace


def instrument(dest, arm="split"):
    src = prepare(dest) / "src"
    pair = src / "intercraft/fast_pair.rs"
    replace(pair, "    let shift = match shot {", """    let gap = std::env::var("FAST_GAP").map_or(gap, |v| v.parse().unwrap());
    let shift = match shot {""")
    replace(src / "structure.rs", "pub struct Stress {", """pub struct Stress {
    #[serde(skip)]
    pub(crate) segments: Vec<String>,""")
    transient = src / "transient.rs"
    if arm == "stock":
        for name in ["transient.rs", "recording.rs"]:
            (src / name).write_bytes(subprocess.check_output(
                ["git", "show", "79a9288a52c85532029a6a8c36bc2e8e90d97c85:src/" + name], cwd=BASE))
    elif arm == "fine":
        replace(transient, "closing > limit + j.limits.fracture",
                "closing > limit + 0.25 * j.limits.fracture")
        replace(transient, "h > super::RESPONSE_STEP / 128.", "h > super::RESPONSE_STEP / 512.")
    elif arm != "split":
        raise ValueError("Expected stock, split or fine")
    start = "            stress.pulse_work += work;"
    replace(transient, start, """
            let mut record = Vec::new();
            for (j, spring) in stack.joints.iter().zip(&stack.springs) {
                let ends = spring.ends;
                let dx = ends.relative(x);
                let dv = ends.relative(v);
                let da = ends.relative(a);
                let mid = dx + dv * (0.5 * h);
                let last = dx + (dv + da * (0.5 * h)) * h;
                let history = &state.history[j.id];
                let closure = |mut p: Deflection| {
                    if j.reseated { p = p - j.rest(history); }
                    -spring.orientation * p.translation.dot(j.normal)
                };
                let limit = 2. * (j.mount_crush + j.limits.fracture);
                let id = j.id;
                let before = state.damage[id];
                let (child, parent) = (j.child, j.parent);
                let init = closure(dx);
                let ctrl = closure(mid);
                let end = closure(last);
                record.push(format!("{elapsed},{h},{initial},{remaining},{work},{id},{parent},{child},{},{limit},{init},{ctrl},{end},{before},{}",
                    j.continuous,j.opened(dx,history)));
            }
""" + start)
    end = "            stress.damping_loss += step.commit(h, x, v, a);"
    replace(transient, end, end + """
            for ((row, j), spring) in record.iter_mut().zip(&stack.joints).zip(&stack.springs) {
                let d = spring.ends.relative(x);
                let set = &state.history[j.id];
                let force = j.installed_load(spring.k.load(d - j.rest(set)));
                let ratio = j.ratios_squared(force, &stack.members).map(f64::sqrt);
                *row += &format!(",{},{},{},{},{}", j.opened(d, set), ratio[0], ratio[1], force.force.len(), remaining);
            }
""")
    end = "            elapsed += h;\n            if dt - elapsed <= dt * 1e-12 {"
    replace(transient, end, """
            for (row,j) in record.into_iter().zip(&stack.joints) {
                stress.segments.push(format!("{row},{}",state.damage[j.id]));
            }
""" + end)
    observer = src / "intercraft/observe.rs"
    # Sudden discharges only occur on accepted epochs. Record the tank
    # inventory, rigid source velocity and both sides of the mass recenter.
    replace(src / "intercraft.rs", "mod fast_pair;", "pub(super) mod fast_pair;")
    replace(pair, "pub(super) mod observe;", "pub(in crate::flight) mod observe;")
    replace(observer, "fn capture(f: &Flight,", """pub(in crate::flight) fn discharge(f: &Flight, stage: &'static str) {
        capture(f,stage,&[]);
    }
    fn capture(f: &Flight,""")
    combust = src / "combustion.rs"
    call = "crate::flight::intercraft::fast_pair::observe::discharge"
    marker = "        let removed = self.drain_tank(body, slot, 1.);"
    replace(combust, marker, '        eprintln!("DRAIN,{},{},{},{},{},{},{},{},{}", self.time,body,slot,e.vel.x,e.vel.y,e.vel.z,amounts[0],amounts[1],amounts[2]);\n' +
            f'        {call}(self, "sudden");\n' + marker +
            f'\n        {call}(self, "drained");')
    marker = "        self.burst(batch, body, slot, kg, true)\n    }\n}"
    replace(combust, marker, """        let first = self.burst(batch, body, slot, kg, true);
        crate::flight::intercraft::fast_pair::observe::discharge(self, "burst");
        first
    }
}""")
    replace(observer, "struct BodyState {", """struct BodyState {
    segments: Vec<String>,
    balance: String,
    release: String,""")
    replace(observer, "            bodies.push(BodyState {", """
            let (q, pending) = if owner == 0 {
                (f.stress.clone(), f.pending_work())
            } else {
                (f.piece(owner).stress().unwrap_or_default(), f.piece(owner).pending_work())
            };
            bodies.push(BodyState {
                balance: format!("{pending},{},{},{},{},{},{},{},{},{},{}",q.pulse_work,q.pulse_loss,
                    q.vibration_energy,q.elastic_energy,q.plastic_energy,q.damping_loss,q.contact_transfer,
                    q.damage,q.utilization,f.cut_energy),
                segments: q.segments,
                release: {
                    let r = f.encounters.release;
                    format!("{},{},{},{}",r.released,r.kinetic,r.structural,r.heat)
                },""")
    replace(observer, "    let (mut step, mut start)", """    let mut seg = file("material.csv");
    let mut ledger = file("storage.csv");
    writeln!(seg,"sample,time_s,owner,offset_s,h_s,initial_j,before_j,work_j,id,parent,child,collar,limit_m,d0_m,ctrl_m,d1_m,damage0,open0,open1,ratio_fitting,ratio_wall,force_n,after_j,damage1").unwrap();
    writeln!(ledger,"sample,time_s,stage,owner,pending_j,work_j,loss_j,vibrational_j,elastic_j,plastic_j,damping_j,contact_transfer_j,damage,utilization,cuts_j,released_j,blast_k_j,blast_structure_j,heat_j").unwrap();
    let (mut step, mut start)""")
    marker = "        for (owner, b) in frame.bodies.iter().enumerate() {"
    replace(observer, marker, marker + """
            writeln!(ledger,"{sample},{t},{stage},{owner},{},{}",b.balance,b.release).unwrap();
            if stage == "advanced" {
                for r in &b.segments {
                    writeln!(seg,"{sample},{t},{owner},{r}").unwrap();
                }
            }""")
    replace(observer, "    path.flush().unwrap();", """    seg.flush().unwrap();
    ledger.flush().unwrap();
    path.flush().unwrap();""")


if __name__ == "__main__":
    instrument(Path(sys.argv[1]), sys.argv[2])
