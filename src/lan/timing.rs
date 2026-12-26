//! Network timing uses the 60 Hz control clock even during warp and node stops.
//! Only the host adjusts the interval between pilot input and commitment.
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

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
    last_echo: Option<Instant>,
    issued: u64,
    echoed: u64,
    samples: [u8; SAMPLES],
    next: usize,
    count: usize,
    median: u8,
    p95: u8,
    input_peaks: VecDeque<(Instant, u8)>,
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
        // A guest echoes only the newest clock from each poll. Two normal
        // RTTs can straddle a short stall that held up the control stream.
        if let Some(previous) = self.last_echo.replace(now)
            && self.count == SAMPLES
        {
            let gap = control_ticks(now.saturating_duration_since(previous));
            if (4..=2 * MAX_EXTRAPOLATION).contains(&gap) {
                // Estimate the age of a control sent at the first missing
                // echo. We skipped gap - 1 polls and read the order one
                // boundary before advancing the input clock.
                let needed = (self.median.div_ceil(2) + gap - 2).min(MAX_DELAY);
                self.reserve(u64::from(needed), now);
            }
        }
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
        self.reserve(present.saturating_sub(target), now);
    }

    fn reserve(&mut self, needed: u64, now: Instant) {
        if needed <= u64::from(MIN_DELAY) || needed > u64::from(MAX_DELAY) {
            return;
        }
        let needed = needed as u8;
        // An equal or higher sample lasts longer than the older one.
        // Keep smaller, newer peaks for when the current maximum expires.
        // Strictly descending ages bound the queue to MAX_DELAY - MIN_DELAY.
        while self
            .input_peaks
            .back()
            .is_some_and(|&(_, age)| age <= needed)
        {
            self.input_peaks.pop_back();
        }
        self.input_peaks.push_back((now, needed));
    }

    /// Budget half the tail RTT plus two ticks for polling and jitter.
    /// A recent input can raise the floor without moving guest timestamps.
    pub(super) fn delay(&mut self, now: Instant) -> u8 {
        while self
            .input_peaks
            .front()
            .is_some_and(|&(when, _)| now.saturating_duration_since(when) >= INPUT_WINDOW)
        {
            self.input_peaks.pop_front();
        }
        if self.count == 0 {
            // During the first round trip, growing on alternate polls
            // banks one tick for each tick of estimated one-way transit.
            return MAX_DELAY;
        }
        let nominal = (self.p95.div_ceil(2) + 2).clamp(MIN_DELAY, MAX_DELAY);
        if let Some(&(_, peak)) = self.input_peaks.front() {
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
    fn t10_echo_gaps_protect_idle_pilots_without_biasing_their_clock() {
        for (ms, median, nominal) in [(67, 4, 4), (167, 10, 7), (367, 22, 13), (1017, 61, 33)] {
            let mut rtt = Rtt::default();
            let start = Instant::now();
            let sample = |rtt: &mut Rtt, frame| {
                let sent = start + Duration::from_secs_f64(frame as f64 / 60.);
                let now = sent + Duration::from_millis(ms);
                let probe = rtt.probe(sent);
                rtt.echo(probe, now);
                (probe, now)
            };
            // An early gap during connection setup is not a pattern yet.
            sample(&mut rtt, 0);
            for frame in 7..SAMPLES + 6 {
                let (_, now) = sample(&mut rtt, frame);
                assert_eq!((rtt.ticks(), rtt.delay(now)), (median, nominal));
            }
            // The newest of seven bunched clocks looks perfectly normal.
            let (probe, now) = sample(&mut rtt, SAMPLES + 12);
            assert_eq!((rtt.ticks(), rtt.delay(now)), (median, nominal + 3));
            rtt.echo(probe, now + Duration::from_millis(120));
            assert_eq!(rtt.delay(now + INPUT_WINDOW), nominal);
            let (_, later) = sample(&mut rtt, SAMPLES + 150);
            assert_eq!(rtt.delay(later), nominal, "outage trained the delay");
        }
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
    fn t10_a_smaller_later_burst_keeps_its_own_deadline() {
        let mut rtt = Rtt::default();
        let start = Instant::now();
        let probe = rtt.probe(start);
        let start = start + Duration::from_millis(100);
        rtt.echo(probe, start);
        let mut delay = Delay::default();
        for _ in 0..12 {
            delay.steps(rtt.delay(start));
        }
        assert_eq!(delay.ticks(), 5);
        let mut tick = 200;
        let mut missed = Vec::new();
        let mut changes = Vec::new();
        for frame in 0..480 {
            // The second burst arrives while the larger first peak is
            // still live. The third needs exactly the second's reserve.
            let age = match frame {
                0 => 8,
                102 | 204 => 7,
                306 => 6,
                _ => 3,
            };
            let now = start + Duration::from_secs_f64(frame as f64 / 60.);
            let present = tick + u64::from(delay.ticks());
            let target = present - age;
            if target < tick {
                missed.push(frame);
            }
            rtt.input(present, target, now);
            let requested = rtt.delay(now);
            if changes.last().is_none_or(|&(_, last)| last != requested) {
                changes.push((frame, requested));
            }
            tick += delay.steps(requested) as u64;
        }
        assert_eq!(missed, [0]);
        assert_eq!(changes, [(0, 8), (120, 7), (324, 6), (426, 5)]);
        assert_eq!(delay.ticks(), 5);
    }

    #[test]
    fn t10_batched_controls_keep_at_most_one_peak_per_possible_delay() {
        let mut rtt = Rtt::default();
        let start = Instant::now();
        let probe = rtt.probe(start);
        let now = start + Duration::from_millis(100);
        rtt.echo(probe, now);
        for age in (0..=MAX_DELAY + 1).rev() {
            for _ in 0..64 {
                rtt.input(100, 100 - u64::from(age), now);
            }
        }
        assert_eq!(rtt.input_peaks.len(), usize::from(MAX_DELAY - MIN_DELAY));
        assert_eq!(rtt.delay(now), 5 + INPUT_MARGIN);
        assert_eq!(rtt.delay(now + INPUT_WINDOW), 5);
        assert!(rtt.input_peaks.is_empty());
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
