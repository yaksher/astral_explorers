//! Process samples for benchmarks/parts/paired.py. Keep all formatting
//! and fingerprinting off the timed path.
pub(super) fn summarize(
    case: &str,
    metric: &str,
    parts: usize,
    fingerprint: u64,
    batch: usize,
    ns: &mut [u64],
) -> [u64; 3] {
    if std::env::var_os("ASTRAL_EXPLORERS_SAMPLE_SERIES").is_some() {
        let samples = ns.iter().map(u64::to_string).collect::<Vec<_>>().join(" ");
        eprintln!("timing,{case},{metric},{parts},{fingerprint:016x},{batch},{samples}");
    }
    ns.sort_unstable();
    [50, 95, 99].map(|p| ns[(ns.len() * p).div_ceil(100) - 1])
}
