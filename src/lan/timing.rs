//! Network timing uses the 60 Hz control clock even during warp and node stops.
//! Only the host adjusts the interval between pilot input and commitment.
use std::time::{Duration, Instant};

pub(super) const MIN_DELAY: u8 = 3;
pub(super) const MAX_DELAY: u8 = 36;
const SAMPLES: usize = 32;
const MAX_EXTRAPOLATION: u8 = 6;
// A brief burst may block inputs even when no clock was available to
// echo. Keep at most another 50 ms of slack for a repeat of that burst.
const INPUT_MARGIN: u8 = 3;
const INPUT_WINDOW: Duration = Duration::from_secs(2);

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
    peak_input: Option<(Instant, u8)>,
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

    /// The difference between our input clock at receipt and the target
    /// is the minimum buffer that would have kept this tick open. Only
    /// future deadlines change. Ancient orders cannot train the buffer.
    pub(super) fn input(&mut self, present: u64, target: u64, now: Instant) {
        let needed = present.saturating_sub(target);
        if needed > u64::from(MAX_DELAY) {
            return;
        }
        let needed = needed as u8;
        if self.peak_input.is_none_or(|(when, peak)| {
            needed >= peak || now.saturating_duration_since(when) >= INPUT_WINDOW
        }) {
            self.peak_input = Some((now, needed));
        }
    }

    /// Budget half the tail RTT plus two ticks for polling and jitter.
    /// A recent input can raise the floor without moving guest timestamps.
    pub(super) fn delay(&self, now: Instant) -> u8 {
        if self.count == 0 {
            // During the first round trip, growing on alternate polls
            // banks one tick for each tick of estimated one-way transit.
            return MAX_DELAY;
        }
        let nominal = (self.p95.div_ceil(2) + 2).clamp(MIN_DELAY, MAX_DELAY);
        if let Some((when, peak)) = self.peak_input
            && now.saturating_duration_since(when) < INPUT_WINDOW
        {
            return peak.clamp(nominal, nominal + INPUT_MARGIN);
        }
        nominal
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
            (rtt.ticks(), rtt.delay(now))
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
    fn t10_actual_input_age_can_cover_an_unobserved_burst_then_expires() {
        let mut rtt = Rtt::default();
        let start = Instant::now();
        let probe = rtt.probe(start);
        let now = start + Duration::from_millis(100);
        rtt.echo(probe, now);
        assert_eq!((rtt.ticks(), rtt.delay(now)), (6, 5));
        rtt.input(100, 101, now);
        rtt.input(100, 95, now);
        assert_eq!(rtt.delay(now), 5);
        // A control arrived two ticks after its deadline. Steady probes
        // and on-time controls must not erase the peak or move the guest.
        rtt.input(100, 93, now);
        rtt.input(100, 96, now);
        let burst = now + Duration::from_millis(1700);
        assert_eq!((rtt.ticks(), rtt.delay(burst)), (6, 7));
        rtt.input(202, 195, burst);
        assert_eq!(rtt.delay(now + INPUT_WINDOW), 7);
        assert_eq!(rtt.delay(burst + INPUT_WINDOW), 5);

        let later = burst + INPUT_WINDOW;
        rtt.input(322, 1, later);
        assert_eq!(rtt.delay(later), 5, "a stale order raised the delay");
        rtt.input(322, 300, later);
        assert_eq!(rtt.delay(later), 5 + INPUT_MARGIN);
        assert_eq!(rtt.delay(later + INPUT_WINDOW), 5);
    }

    #[test]
    fn t10_steady_inputs_and_repeated_uplink_bursts_meet_learned_deadlines() {
        for (ms, nominal, peak) in [(67, 4, 6), (167, 7, 10), (367, 13, 16), (1017, 33, 36)] {
            let mut rtt = Rtt::default();
            let start = Instant::now();
            let probe = rtt.probe(start);
            let now = start + Duration::from_millis(ms);
            rtt.echo(probe, now);
            let mut delay = Delay::default();
            for _ in 0..120 {
                delay.steps(rtt.delay(now));
            }
            assert_eq!(delay.ticks(), nominal);
            let mut tick = 200;
            for frame in 0..=505 {
                let now = now + Duration::from_secs_f64(frame as f64 / 60.);
                let present = tick + u64::from(delay.ticks());
                let burst = frame >= 202 && frame % 101 == 0;
                let age = if burst { peak } else { nominal - 1 };
                let target = present - u64::from(age);
                rtt.input(present, target, now);
                assert_eq!(target < tick, frame == 202, "RTT {ms} ms at {frame}");
                tick += delay.steps(rtt.delay(now)) as u64;
                assert!((nominal..=peak).contains(&delay.ticks()));
                if frame < 202 {
                    assert_eq!(delay.ticks(), nominal);
                }
            }
        }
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
