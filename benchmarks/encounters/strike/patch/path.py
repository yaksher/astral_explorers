"""Attribute elapsed spans to individual jobs in one private stock export."""
from observe import root, sub

with (root / "src/lib.rs").open("a") as f:
    f.write("""
pub mod spans {
    use std::{sync::Mutex, time::Instant};
    static TIMES: Mutex<[u64; 15]> = Mutex::new([0;15]);
    pub struct Guard(usize, Instant);
    pub fn timer(i: usize) -> Guard { Guard(i, Instant::now()) }
    impl Drop for Guard {
        fn drop(&mut self) {
            let dt = self.1.elapsed().as_nanos() as u64;
            TIMES.lock().unwrap()[self.0] += dt;
        }
    }
    pub fn flush(elapsed: u64) {
        let mut t = TIMES.lock().unwrap();
        t[0] = elapsed;
        eprintln!("spans,{:?}",*t);
        *t=[0;15];
    }
    pub fn batch(rows: [[u64;4];4], elapsed: u64) {
        let last = rows.iter().max_by_key(|r|r[0]).unwrap();
        let mut t = TIMES.lock().unwrap();
        t[5]+=1;
        t[6]+=elapsed;
        t[7]+=last[0];
        t[8]+=last[1];
        t[9]+=last[2];
        t[10]+=last[3];
        for r in rows {
            t[11]+=r[1];
            t[12]+=r[2];
            t[13]+=r[3];
        }
        t[14]+=rows.iter().map(|r|r[2]+r[3]).max().unwrap();
    }
}
""")
sub("src/lib.rs", "pub fn flush() {", """
    pub fn read() -> [u64;2] {
        COUNTS.with(|r|[r[1].load(Relaxed),r[6].load(Relaxed)])
    }
    pub fn flush() {""")
p = "src/debris_parallel.rs"
sub(p, "let work = || loop {", """
    let stats = Mutex::new([[0u64;4];4]);
    let start = std::time::Instant::now();
    let work = || {
        let i = rayon_core::current_thread_index().unwrap();
        let [n,l] = crate::observer::read();
        let begin = start.elapsed().as_nanos() as u64;
        loop {""")
sub(p, "    };\n    rayon_core::scope", """
        }
        let end = start.elapsed().as_nanos() as u64;
        let [new_n,new_l] = crate::observer::read();
        let mut stats = stats.lock().unwrap();
        let row = &mut stats[i];
        row[0]=end;
        row[1]+=end-begin;
        row[2]+=new_n-n;
        row[3]+=new_l-l;
    };
    rayon_core::scope""")
sub(p, "// Restore precisely", """
    crate::spans::batch(stats.into_inner().unwrap(),start.elapsed().as_nanos() as u64);
    // Restore precisely""")
p = root / "src/intercraft.rs"
s = p.read_text()
for j, name in enumerate(("snapshot","advance_trial","first_sweep","resolve"), 1):
    key = "    fn " + name + "("
    if s.count(key) != 1:
        raise ValueError(key)
    i = s.index("{", s.index(key)) + 1
    s = s[:i] + f"\nlet _guard=crate::spans::timer({j});\n" + s[i:]
p.write_text(s)
sub("examples/saturn_crash.rs", "astral_explorers::observer::flush();",
    "astral_explorers::spans::flush(start.elapsed().as_nanos() as u64);\n        astral_explorers::observer::flush();")
