//! Two sustained aircraft voices. The game publishes the power-weighted
//! rotor and compressor frequencies. Phase and filtering run at device rate,
//! independent of how often the host draws or the camera changes.
use super::{Channel, Level, Noise, RATE, follow};
use std::f32::consts::TAU;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(crate) struct Tone {
    channel: Channel,
    weighted: f32,
}

impl Tone {
    pub(crate) fn add(&mut self, gain: f32, pan: f32, cockpit: bool, hz: f32) {
        if !hz.is_finite() || hz <= 0. {
            return;
        }
        let before = self.channel.power;
        self.channel.add(gain, pan, cockpit);
        self.weighted += (self.channel.power - before) * hz;
    }

    pub(super) fn word(self) -> u64 {
        if self.channel.power <= 0. {
            return 0;
        }
        // A continuous source doesn't need the transient priority bits.
        // Transfer its pitch together with cabin filtering and stereo levels.
        let pitch = (16. * self.weighted / self.channel.power).round() as u16;
        (u64::from(pitch) << 48) | (self.channel.word() & 0x0000_ffff_ffff_ffff)
    }

    #[cfg(test)]
    pub(crate) fn frequency(self) -> f32 {
        (self.word() >> 48) as f32 / 16.
    }
}

#[derive(Default)]
pub(super) struct Drive {
    level: Level,
    hz: f32,
    phase: f32,
    bass: f32,
    exhaust: f32,
    filter: f32,
    stopped: bool,
}

impl Drive {
    pub(super) fn render(
        &mut self,
        rotor: bool,
        control: u64,
        muted: bool,
        noise: &mut Noise,
        output: &mut [[f32; 2]],
    ) -> bool {
        let level = Level::read(control);
        if self.level.left + self.level.right + level.left + level.right < 1e-5 {
            *self = Self::default();
            return false;
        }
        self.stopped = (self.stopped || muted) && control == 0;
        let pitch = (control >> 48) as f32 / 16.;
        let rundown = !self.stopped && !rotor && control == 0;
        let slew = if rundown { 0.00019 } else { 0.002 };
        for frame in output {
            // Prop speed already includes acceleration and rundown. Jets
            // use a separate slow spool response to the thrust estimate.
            let response = if rotor {
                0.004
            } else if rundown {
                0.000077
            } else {
                0.00018
            };
            let hz = follow(&mut self.hz, pitch, response);
            self.phase += hz / RATE as f32;
            self.phase -= self.phase.floor();
            let random = noise.next();
            let bass = follow(&mut self.bass, random, 0.035);
            let wash = follow(&mut self.exhaust, random, 0.34);
            let value = if rotor {
                // A slight once-per-turn imbalance and four blade passes.
                let angle = TAU * self.phase;
                let (s, c) = (4. * angle).sin_cos();
                let ripple = angle.sin();
                let beat = 0.185 * s + 0.115 * s * c + 0.036 * ripple;
                (beat + 0.30 * bass) * (1. + 0.09 * ripple) + 0.13 * wash * (1. + 0.64 * c)
            } else {
                let (s, c) = (TAU * self.phase).sin_cos();
                let turbine = s * (0.079 + 0.057 * c + 0.09 * bass);
                turbine + 0.94 * bass + 0.28 * wash + 0.039 * (random - wash)
            };
            self.level.slew(level, slew);
            self.level.mix(frame, &mut self.filter, value);
        }
        true
    }
}
