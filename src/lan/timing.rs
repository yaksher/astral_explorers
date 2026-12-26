//! Network timing uses the 60 Hz control clock even during warp and node stops.
//! Only the host adjusts the interval between pilot input and commitment.
use std::time::{Duration, Instant};

pub(super) const MIN_DELAY: u8 = 3;
pub(super) const MAX_DELAY: u8 = 36;
const SAMPLES: usize = 32;
const MAX_EXTRAPOLATION: u8 = 6;

fn control_ticks(elapsed: Duration) -> u8 {
    let ticks = (elapsed.as_nanos() * 60 + 500_000_000) / 1_000_000_000;
    ticks.min(u128::from(2 * MAX_DELAY)) as u8
}

/// A probe carries the host's elapsed time in microseconds plus one. Echoes
/// need no guest clock or per-packet storage. Zero means no probe yet.
#[derive(Default)]
pub(super) struct Rtt {
    origin: Option<Instant>,
    issued: u64,
    echoed: u64,
    samples: [u8; SAMPLES],
    next: usize,
    count: usize,
    median: u8,
    p95: u8,
}

impl Rtt {
    pub(super) fn probe(&mut self, now: Instant) -> u64 {
        let origin = *self.origin.get_or_insert(now);
        self.issued = now.saturating_duration_since(origin).as_micros() as u64 + 1;
        self.issued
    }

    pub(super) fn echo(&mut self, token: u64, now: Instant) {
        if token <= self.echoed || token > self.issued {
            return;
        }
        let sent = Duration::from_micros(token - 1);
        let elapsed = now.saturating_duration_since(self.origin.unwrap());
        let Some(round_trip) = elapsed.checked_sub(sent) else {
            return;
        };
        self.echoed = token;
        self.samples[self.next] = control_ticks(round_trip);
        self.next = (self.next + 1) % SAMPLES;
        self.count = (self.count + 1).min(SAMPLES);
        let mut sorted = self.samples;
        sorted[..self.count].sort_unstable();
        self.median = sorted[(self.count - 1) / 2];
        self.p95 = sorted[(self.count * 95).div_ceil(100) - 1];
    }

    /// Report typical transit for the guest's clock estimate. A single
    /// delayed echo should not advance every subsequent input timestamp.
    pub(super) fn ticks(&self) -> u8 {
        // Reserve zero for "no echo yet", including on a very fast LAN.
        self.median.max(u8::from(self.count != 0))
    }

    /// Budget half the tail RTT plus two ticks for polling and jitter.
    pub(super) fn delay(&self) -> u8 {
        if self.count == 0 {
            // During the first round trip, growing on alternate polls
            // banks one tick for each tick of estimated one-way transit.
            return MAX_DELAY;
        }
        (self.p95.div_ceil(2) + 2).clamp(MIN_DELAY, MAX_DELAY)
    }
}

pub(super) struct Delay {
    ticks: u8,
    held: bool,
    calm: u8,
}

impl Default for Delay {
    fn default() -> Self {
        Self {
            ticks: MIN_DELAY,
            held: false,
            calm: 0,
        }
    }
}

impl Delay {
    pub(super) fn ticks(&self) -> u8 {
        self.ticks
    }

    /// The committed tick plus delay advances once per poll. Grow the
    /// buffer on alternate polls, then require 12 steady polls per tick
    /// recovered. Every catch-up step still runs the ordinary solver.
    pub(super) fn steps(&mut self, requested: u8) -> usize {
        let target = requested.clamp(MIN_DELAY, MAX_DELAY);
        if target > self.ticks && !self.held {
            self.ticks += 1;
            self.held = true;
            self.calm = 0;
            return 0;
        }
        self.held = false;
        if target >= self.ticks {
            self.calm = 0;
            return 1;
        }
        self.calm += 1;
        if self.calm < 12 {
            return 1;
        }
        self.calm = 0;
        self.ticks -= 1;
        2
    }
}

/// Estimate the host's input boundary at the guest. A newer estimate can
/// hold this clock steady while the host catches up, never run it backward.
#[derive(Default)]
pub(super) struct Sync {
    received: Option<Instant>,
    host_tick: u64,
    transit: u8,
    floor: u64,
}

impl Sync {
    pub(super) fn welcome(&mut self, elapsed: Duration) {
        // The hello was sent after both sockets connected. The first
        // orders can arrive before an echoed probe reaches the host.
        self.transit = control_ticks(elapsed).div_ceil(2);
    }

    pub(super) fn observe(&mut self, tick: u64, delay: u8, rtt: u8, now: Instant) {
        let host_tick = tick.saturating_add(u64::from(delay.min(MAX_DELAY)));
        if host_tick <= self.host_tick && self.received.is_some() {
            return;
        }
        self.floor = self.present(now);
        self.host_tick = host_tick;
        if rtt != 0 {
            self.transit = rtt.div_ceil(2).min(MAX_DELAY);
        }
        self.received = Some(now);
    }

    pub(super) fn present(&self, now: Instant) -> u64 {
        let Some(received) = self.received else {
            return 0;
        };
        let elapsed = control_ticks(now.saturating_duration_since(received));
        let ahead = self.transit + elapsed.min(MAX_EXTRAPOLATION);
        self.host_tick
            .saturating_add(u64::from(ahead))
            .max(self.floor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t10_echo_tail_absorbs_jitter_without_moving_the_median() {
        let mut rtt = Rtt::default();
        let start = Instant::now();
        let mut sample = |n, ms| {
            let sent = start + Duration::from_secs(n);
            let probe = rtt.probe(sent);
            let now = sent + Duration::from_millis(ms);
            rtt.echo(probe, now);
            rtt.echo(probe, now + Duration::from_millis(500));
            rtt.echo(probe + 1, now);
            (rtt.ticks(), rtt.delay())
        };
        for n in 0..32 {
            assert_eq!(sample(n, 100), (6, 5));
        }
        assert_eq!(sample(32, 300), (6, 5));
        assert_eq!(sample(33, 300), (6, 11));
        for n in 34..66 {
            sample(n, 1);
        }
        assert_eq!(sample(66, 1), (1, MIN_DELAY));
        assert_eq!(sample(67, 1000), (1, MIN_DELAY));
        assert_eq!(sample(68, 1000), (1, 32));
    }

    #[test]
    fn t10_delay_keeps_a_steady_input_clock_across_slow_peer_departure() {
        let mut delay = Delay::default();
        let mut committed = 0;
        let mut present = u64::from(MIN_DELAY);
        for requested in [u8::MAX, 0] {
            let mut previous = 1;
            for _ in 0..420 {
                let steps = delay.steps(requested);
                assert!(steps <= 2 && (steps == 1 || previous == 1));
                previous = steps;
                committed += steps as u64;
                present += 1;
                assert_eq!(committed + u64::from(delay.ticks()), present);
            }
            assert_eq!(delay.ticks(), requested.clamp(MIN_DELAY, MAX_DELAY));
        }
    }

    #[test]
    fn t10_guest_clock_stays_bounded_and_monotone_through_delay_changes() {
        let mut sync = Sync::default();
        let now = Instant::now();
        sync.observe(100, 8, 12, now);
        assert_eq!(sync.present(now), 114);
        let later = now + Duration::from_millis(50);
        assert_eq!(sync.present(later), 117);
        sync.observe(102, 7, 4, later);
        assert_eq!(sync.present(later), 117);
        sync.observe(99, 7, 60, later);
        assert_eq!(sync.present(later), 117);
        sync.observe(110, 7, 4, later);
        assert_eq!(sync.present(later), 119);
        assert_eq!(sync.present(later + Duration::from_secs(5)), 125);
    }
}
