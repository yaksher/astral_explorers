"""Record candidate contact entries and estimate the unnecessary distant-orbit probes."""
from pathlib import Path
import sys

root = Path(sys.argv[1])
if (root / ".git").exists() or not (root / "src/ground/spin.rs").exists():
    raise SystemExit("prepare a private candidate export first")


def replace(file, old, new):
    p = root / "src" / file
    src = p.read_text()
    if src.count(old) != 1:
        raise ValueError((file, old))
    p.write_text(src.replace(old, new))


spin = "ground/spin.rs"
replace(spin, "        gear: GearView<'_>,", "        gear: GearView<'_>, owner:usize,")
replace(spin, "if arc.body != Body::Moon",
        "crate::distance::hit(owner, 0); if arc.body != Body::Moon")
replace("terrain.rs", "pub(crate) fn levels(&self, body: Body, up: Vec3, time: f64) -> Levels {",
        "pub(crate) fn levels(&self, body: Body, up: Vec3, time: f64) -> Levels { crate::distance::read();")
replace(spin, "crate::distance::hit(owner, 0);", """
        let _scope = crate::distance::Scope;
        crate::distance::hit(owner, 0);""")
replace(spin, "|| arc.dry_gap(self.radius(center), terrain).is_none()", """
    || {
        crate::distance::hit(owner, 1);
        if arc.local.r.len() - arc.body.radius() - arc.body.terrain_bounds().1 >
            contact_range(arc.body, self.radius(center), terrain) {
            crate::distance::hit(owner, 2); crate::distance::OWNER.set(Some(owner));
        }
        false
    }
    || arc.dry_gap(self.radius(center), terrain).is_none()""")
replace(spin, "                    Gear::Missing.into(),", "                    Gear::Missing.into(),0,")
for file, owner, props in [("ground.rs", 0, "props"), ("debris.rs", 1, "self.props")]:
    end = "                " + props + ".center,\n                &mut self.attitude,\n                self.gear_groups.view(self.gear),\n            )"
    replace(file, end, end[:-1] + str(owner) + ",)")
with (root / "src/lib.rs").open("a") as f:
    f.write("""
pub mod distance {
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    static VALUES: [[AtomicUsize; 4]; 2] = [const { [const { AtomicUsize::new(0) }; 4] }; 2];
    thread_local! { pub static OWNER: std::cell::Cell<Option<usize>> = const { std::cell::Cell::new(None) }; }
    pub struct Scope;
    impl Drop for Scope { fn drop(&mut self) { OWNER.set(None); } }
    pub fn read() { if let Some(owner) = OWNER.get() { hit(owner, 3); } }
    pub fn hit(i:usize, j:usize) { VALUES[i][j].fetch_add(1,Relaxed); }
    pub fn report(case:&str) {
        for (i, role) in ["pilot", "debris"].iter().enumerate() {
            let [a,b,c,d] = [0,1,2,3].map(|j| VALUES[i][j].swap(0, Relaxed));
            eprintln!("far,{case},{role},{a},{b},{c},{d}");
        }
    }
}
""")
replace("flight.rs", "        assert!(coast);\n        assert_eq!(f.body, Body::Moon);",
        '        assert!(coast); crate::distance::report("guided"); assert_eq!(f.body, Body::Moon);')
with (root / "src/debris.rs").open("a") as f:
    f.write("""
#[test]
fn spin_orbit_probe() {
    let mut f = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
    f.orbit_test_at(Body::Moon);
    f.set_sas(false);
    let mut fragment = Debris::split(&f, f.airframe.properties(&f.stages), &Slots::all(1), &Slots::new());
    for _ in 0..600 {
        f.step(1./60.);
        fragment.step_to(f.time, &f.terrain);
        assert!((f.center_altitude() - 100000.).abs()<0.001);
    }
    assert!((f.time - 10.).abs()<1e-9);
    crate::distance::report("orbit");
}
""")
