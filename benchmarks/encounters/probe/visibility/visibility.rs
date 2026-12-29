// Appended only to the private ledger module. One benchmark process, one fleet.
use std::sync::atomic::Ordering::{Acquire, Release};
static STAMP: OnceLock<bool> = OnceLock::new();
static NOTICE: AtomicU64 = AtomicU64::new(0);

fn open_batch(generation: u64) {
    assert!((1..=u32::MAX as u64).contains(&generation));
    NOTICE.store(generation << 32, Release);
}

// Called under the original queue lock AFTER the stock stop update.
// One word binds the generation, report ordinal and current highest slot + 1.
pub fn publish(i: usize, first: bool, best: usize) {
    let previous = NOTICE.load(Relaxed);
    let serial = ((previous >> 16) & 65535) + 1;
    assert!(serial <= 65535 && best < 65535 && first == (serial == 1));
    let token = (previous & 0xffff_ffff_0000_0000) | (serial << 16) | (best as u64 + 1);
    let stamp = clock();
    NOTICE.store(token, Release);
    record(b'H', &[i as u64, stamp, first as u64, token]);
}

#[derive(Clone, Copy, Default)]
struct Watch {
    generation: u64,
    slot: u64,
    entries: u64,
    zero: u64,
    at: u64,
    token: u64,
    seen: u64,
}

pub fn entry() {
    let Some(mut d) = DETAIL.get() else { return };
    let Some(w) = d.watch.as_mut() else { return };
    w.entries += 1;
    if w.entries > 1 && w.at == 0 {
        let word = NOTICE.load(Acquire);
        assert_eq!(word >> 32, w.generation);
        if (word & 65535) > w.slot + 1 {
            w.seen = clock();
            w.token = word;
            w.at = w.entries;
        }
    }
    DETAIL.set(Some(d));
}

pub fn zero_replan() {
    if let Some(mut d) = DETAIL.get() {
        if let Some(w) = d.watch.as_mut() {
            w.zero += 1;
            DETAIL.set(Some(d));
        }
    }
}

pub fn cleaned() {
    record(b'K', &[clock()]);
}
