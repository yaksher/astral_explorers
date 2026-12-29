//! The game publishes the power-weighted compressor frequency and a shaft
//! frequency per blade count. Phase and filtering run at device rate,
//! independent of how often the host draws or the camera changes.
use super::{Channel, Level, Noise, RATE, follow};
use std::f32::consts::TAU;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub(crate) struct Tone {
    channel: Channel,
    weighted: f32,
}

impl Tone {
    pub(crate) fn add(&mut self, gain: f32, pan: f32, cockpit: bool, hz: f32, load: f32) {
        if !hz.is_finite() || hz <= 0. {
            return;
        }
        let before = self.channel.power;
        self.channel.add_with_intensity(gain, pan, cockpit, load);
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

    #[cfg(test)]
    pub(crate) fn gain(self) -> f32 {
        self.channel.gain()
    }
}

#[derive(Default)]
pub(super) struct Drive {
    level: Level,
    hz: f32,
    phase: f32,
    core_hz: f32,
    core_phase: f32,
    load: f32,
    gust: f32,
    bass: f32,
    exhaust: f32,
    filter: f32,
    stopped: bool,
}

impl Drive {
    pub(super) fn render(
        &mut self,
        blades: Option<u8>,
        control: u64,
        muted: bool,
        noise: &mut Noise,
        output: &mut [[f32; 2]],
    ) -> bool {
        let mut level = Level::read(control);
        if self.level.left + self.level.right + level.left + level.right < 1e-5 {
            *self = Self::default();
            return false;
        }
        self.stopped = (self.stopped || muted) && control == 0;
        let pitch = (control >> 48) as f32 / 16.;
        let demand = Channel::intensity(control);
        let rundown = !self.stopped && blades.is_none() && control == 0;
        if rundown {
            level.cabin = self.level.cabin;
        }
        let slew = if rundown { 0.000115 } else { 0.002 };
        for frame in output {
            // Prop speed already includes acceleration and rundown. Jets
            // use a separate slow spool response to the thrust estimate.
            let response = if blades.is_some() {
                0.004
            } else if rundown {
                0.000013
            } else {
                0.00018
            };
            let hz = follow(&mut self.hz, pitch, response);
            let load = follow(&mut self.load, demand, 0.00052);
            self.phase += hz / RATE as f32;
            self.phase -= self.phase.floor();
            let random = noise.next();
            let bass = follow(&mut self.bass, random, 0.035);
            let wash = follow(&mut self.exhaust, random, 0.34);
            let gust = follow(&mut self.gust, noise.next(), 0.00054).clamp(-0.035, 0.035);
            let value = if let Some(blades) = blades {
                // Loading sharpens each blade pass and adds a burst
                // of turbulent air. The shaft can still turn on the coast.
                let angle = TAU * self.phase;
                let (s, c) = (f32::from(blades) * angle).sin_cos();
                let ripple = angle.sin();
                let third = s * (4. * c * c - 1.);
                let beat = 0.18 * s
                    + 0.036 * ripple
                    + (0.065 + 0.105 * load) * s * c
                    + 0.052 * load * third;
                let blade_wash = 0.10 + 0.12 * load * (1. + c).powi(2);
                (beat + 0.46 * bass) * (1. + 0.12 * ripple) + blade_wash * wash * (1. + 8. * gust)
            } else {
                // The higher core whine spools independently. The exhaust
                // rush subsides before the compressor spins down.
                let spool = if rundown { 0.000018 } else { 0.00012 };
                let core = follow(&mut self.core_hz, pitch * 1.57, spool);
                self.core_phase += core * (1. + 0.12 * gust) / RATE as f32;
                self.core_phase -= self.core_phase.floor();
                let (s, c) = (TAU * self.phase).sin_cos();
                let turbine =
                    s * (0.067 + 0.047 * c + 0.13 * bass) + 0.024 * (TAU * self.core_phase).sin();
                let roar = (0.60 + 0.43 * load) * bass + (0.17 + 0.20 * load) * wash;
                turbine + roar * (1. + 11. * gust) + 0.04 * (random - wash)
            };
            self.level.slew(level, slew);
            self.level.mix(frame, &mut self.filter, value);
        }
        true
    }
}
