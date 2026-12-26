//! One power-weighted rocket voice. A continuous recording supplies the
//! turbulent exhaust. Chamber pressure, crackle and transients run live.
use super::{Channel, Clip, Level, Noise, Ring, follow};

const EXHAUST: Clip = Clip(include_bytes!("../../content/audio/exhaust.s16le"));

#[derive(Default)]
pub(super) struct Rocket {
    level: Level,
    filter: f32,
    cursor: f64,
    pressure: f32,
    chamber: Ring,
    deep: f32,
    bass: f32,
    rush: f32,
    flutter: f32,
    crackle: f32,
}

impl Rocket {
    pub(super) fn render(
        &mut self,
        control: Option<u64>,
        noise: &mut Noise,
        output: &mut [[f32; 2]],
    ) -> bool {
        let mut target = Level::read(control.unwrap_or_default());
        // Freeze the combustion state on pause so resuming a steady burn
        // doesn't trigger another ignition. A live cutoff bleeds it down.
        let load = control.map_or(self.pressure, Channel::intensity);
        let off = target.left + target.right == 0.;
        if off && self.level.left + self.level.right < 1e-5 {
            self.level = Level::default();
            self.pressure = load;
            return false;
        }
        if off {
            target.cabin = self.level.cabin;
        }
        let cutoff = off && control.is_some();
        let slew = if cutoff { 0.00021 } else { 0.002 };
        for frame in output {
            // The initial pressure surge leads the sustained burn. The pitch
            // and high-frequency crackle fall away as the chamber empties.
            let pressure = follow(&mut self.pressure, load, 0.00036);
            let ignition = (load - pressure).max(0.);
            let gas = noise.next();
            let bass = follow(&mut self.bass, gas, 0.016) - follow(&mut self.deep, gas, 0.0028);
            let rush = follow(&mut self.rush, gas, 0.18);
            let flutter = follow(&mut self.flutter, noise.next(), 0.00085).clamp(-0.04, 0.04);
            let chamber = self.chamber.strike(gas, 1.9912 - 0.0026 * pressure);
            if noise.next() > 0.998 - 0.008 * pressure {
                self.crackle = 1.;
            }
            self.crackle *= 0.977;
            let crackle = self.crackle * pressure * (0.20 * gas + 0.55 * rush);

            let plume = EXHAUST.sample(self.cursor as f32);
            let speed = 0.68 + 0.37 * pressure + 0.6 * flutter;
            self.cursor += f64::from(Clip::STEP * speed);
            if self.cursor >= EXHAUST.len() as f64 {
                self.cursor -= EXHAUST.len() as f64;
            }
            let roar = (1.5 + 0.9 * pressure) * bass
                + 0.00042 * chamber
                + 0.24 * rush
                + (0.26 + 0.33 * pressure) * plume;
            let surge = ignition * (6. * bass + 0.72 * rush);
            let sample = roar * (1. + 9. * flutter) + crackle + surge;
            self.level.slew(target, slew);
            self.level.mix(frame, &mut self.filter, sample);
        }
        true
    }
}
