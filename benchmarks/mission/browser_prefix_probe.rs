mod after;
mod before;
mod thread_clock;
use std::hint::black_box;
fn bench(mut run: impl FnMut(), reps: usize) -> (u64, u64) {
    for _ in 0..10 {
        run();
    }
    let mut times = Vec::new();
    for _ in 0..21 {
        let t = thread_clock::thread_ns();
        for _ in 0..reps {
            run();
        }
        times.push((thread_clock::thread_ns() - t) / reps as u64);
    }
    times.sort_unstable();
    (times[10], times[19])
}
fn main() {
    for long in [false, true] {
        for n in [32, 256, 4096, 32768] {
            let names: Vec<_> = (0..n)
                .map(|i| {
                    if long {
                        format!("Astral Workshop Orbital Archive slot {i:06}")
                    } else {
                        format!("Design {i:06}")
                    }
                })
                .collect();
            let mut a = before::List::setup(names.clone());
            let mut b = after::List::setup(names.clone());
            let queries = [
                ("early", names[0].clone()),
                ("mid", names[n / 2].clone()),
                ("late", names[n - 1].clone()),
                (
                    "miss",
                    if long {
                        "Astral Workshop Orbital Archive slot z".into()
                    } else {
                        "Z missing".into()
                    },
                ),
            ];
            for (kind, query) in queries {
                let q = query.to_ascii_uppercase();
                a.clear();
                b.clear();
                assert_eq!(a.edit(q.as_bytes()), b.edit(q.as_bytes()));
                let mut runa = || {
                    a.clear();
                    black_box(a.edit(black_box(q.as_bytes())));
                };
                let mut runb = || {
                    b.clear();
                    black_box(b.edit(black_box(q.as_bytes())));
                };
                let reps = if n >= 32768 {
                    20
                } else if n >= 4096 {
                    200
                } else {
                    2000
                };
                println!("fixture {n} {long} {kind}");
                for i in 0..5 {
                    let (x, y) = if i % 2 == 0 {
                        (bench(&mut runa, reps), bench(&mut runb, reps))
                    } else {
                        let y = bench(&mut runb, reps);
                        let x = bench(&mut runa, reps);
                        (x, y)
                    };
                    println!("{i} {} {} {} {}", x.0, x.1, y.0, y.1);
                }
            }
        }
    }
}
