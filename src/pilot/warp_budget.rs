//! Live writers supply physics work time only. Playback consumes the
//! resulting rate changes without consulting a clock.
use super::{Run, WarpMode};
use std::time::Duration;

const WINDOW: usize = 12;

#[derive(Clone, Default)]
pub(crate) struct WarpBudget {
    index: usize,
    samples: [Duration; WINDOW],
    filled: usize,
}

impl WarpBudget {
    pub fn observe(&mut self, run: &Run, elapsed: Duration) -> Option<usize> {
        let rates = WarpMode::Physics.rates();
        let Some(index) = run
            .warp
            .manual_physics()
            .filter(|&i| run.running() && run.warp_rate() == rates[i])
        else {
            self.filled = 0;
            return None;
        };
        if index != self.index {
            self.index = index;
            self.filled = 0;
        }
        self.samples.rotate_left(1);
        self.samples[WINDOW - 1] = elapsed;
        self.filled = (self.filled + 1).min(WINDOW);
        if self.filled < WINDOW {
            return None;
        }

        // Cap the two worst samples at the third slowest. A couple of
        // expensive impacts or scheduling stalls cannot force a reduction.
        let mut costs = self.samples;
        costs.sort_unstable();
        let cap = costs[WINDOW - 3];
        let mean = costs.iter().map(|&t| t.min(cap)).sum::<Duration>() / WINDOW as u32;
        let tick = Duration::from_secs_f64(1. / 60.);
        if mean <= tick {
            return None;
        }
        // Estimate cost proportional to simulated time, then remeasure
        // at the new level in case fixed costs or the scene have changed.
        let capacity = rates[index] * tick.div_duration_f64(mean);
        self.filled = 0;
        Some(rates.partition_point(|&r| r <= capacity).saturating_sub(1))
    }
}
