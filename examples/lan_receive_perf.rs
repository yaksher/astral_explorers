//! Optional real socket host/guest polling benchmark on ordinary parked designs.
//! cargo run --release --example lan_receive_perf
#[path = "common/thread_clock.rs"]
mod thread_clock;
use astral_explorers::{
    craft::Craft,
    flight::Site,
    pilot::multiplayer::lan::{Guest, Host, Ticket},
};
use std::{io, time::Instant};
fn stats(mut elapsed: Vec<u64>) -> (u64, u64) {
    elapsed.sort_unstable();
    (
        elapsed[elapsed.len() / 2],
        elapsed[(elapsed.len() * 95).div_ceil(100) - 1],
    )
}
fn run(n: usize) -> io::Result<()> {
    let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
    let mut host = Host::bind("127.0.0.1:0".parse().unwrap(), &craft, Site::Apron)?;
    let mut guests = (0..n)
        .map(|_| Guest::connect(host.address()?, Ticket::new()?, &craft, Site::Apron))
        .collect::<io::Result<Vec<_>>>()?;
    let now = Instant::now();
    let mut host_times = Vec::new();
    let mut guest_times = Vec::new();
    for i in 0..1200 {
        let t = thread_clock::thread_ns();
        host.poll(now)?;
        let h = thread_clock::thread_ns() - t;
        let t = thread_clock::thread_ns();
        for guest in &mut guests {
            guest.poll(now)?;
        }
        let g = thread_clock::thread_ns() - t;
        if i >= 200 {
            host_times.push(h);
            guest_times.push(g);
        }
        for guest in &guests {
            let (s, _) = guest.current().expect("verified guest");
            assert_eq!(s.tick(), host.session().tick());
        }
    }
    let h = stats(host_times);
    let g = stats(guest_times);
    println!(
        "{n},{},{},{},{},{}",
        h.0,
        h.1,
        g.0,
        g.1,
        host.session().tick()
    );
    Ok(())
}
fn main() -> io::Result<()> {
    println!("guests,host_median_ns,host_p95_ns,guests_median_ns,guests_p95_ns,tick");
    for n in [1, 3] {
        run(n)?;
    }
    Ok(())
}
