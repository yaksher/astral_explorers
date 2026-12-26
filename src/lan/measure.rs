//! Shared timers for the multiplayer release experiments.
use super::{Instant, STEPS};
use crate::thread_clock::thread_ns;

#[derive(Default)]
pub(super) struct Work {
    ns: Vec<u64>,
    cpu: Vec<u64>,
    pub(super) steps: u64,
}

impl Work {
    pub(super) fn measure<T>(&mut self, poll: impl FnOnce() -> T) -> T {
        let steps = STEPS.get();
        let cpu = thread_ns();
        let started = Instant::now();
        let result = poll();
        let elapsed = started.elapsed().as_nanos() as u64;
        let cpu = thread_ns() - cpu;
        self.ns.push(elapsed);
        self.cpu.push(cpu);
        self.steps += STEPS.get() - steps;
        result
    }

    pub(super) fn summary(&mut self) -> String {
        self.ns.sort_unstable();
        let n = self.ns.len();
        let percentile = |p: usize| self.ns[(n * p).div_ceil(100) - 1];
        format!(
            "{},{},{},{},{},{}",
            n,
            self.steps,
            self.cpu.iter().sum::<u64>() / n as u64,
            percentile(50),
            percentile(95),
            percentile(99)
        )
    }

    pub(super) fn comparison(&mut self) -> String {
        self.cpu.sort_unstable();
        let cpu95 = self.cpu[(self.cpu.len() * 95).div_ceil(100) - 1];
        let cpu99 = self.cpu[(self.cpu.len() * 99).div_ceil(100) - 1];
        format!("{},{cpu95},{cpu99}", self.summary())
    }
}
