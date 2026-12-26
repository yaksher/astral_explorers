//! One power-weighted rocket voice. The recording carries the texture of
//! the plume, with continuous turbulence underneath across loop boundaries.
use super::{Channel, Clip, Level, Noise, follow};

const EXHAUST: Clip = Clip(include_bytes!("../../content/audio/exhaust.s16le"));

#[derive(Default)]
pub(super) struct Rocket {
    level: Level,
    filter: f32,
    cursor: f64,
    pressure: f32,
    plume: f32,
    rush: f32,
    wash: f32,
    bass: f32,
    deep: f32,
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
        let off = target.left + target.right == 0.;
        if off && self.level.left + self.level.right < 1e-5 {
            self.level = Level::default();
            if control.is_some() {
                self.pressure = 0.;
                self.plume = 0.;
            }
            return false;
        }
        if off {
            target.cabin = self.level.cabin;
        }
        let load = control.map(Channel::intensity);
        let slew = match load {
            None => 0.002, // Pause or stalled renderer.
            Some(_) if off => 0.00021,
            Some(_) => 0.00075,
        };
        for frame in output {
            // Chamber pressure rises ahead of the expanding plume. Their
            // difference gives a short surge without passing throttle steps
            // or frame-rate jitter directly through to the waveform.
            if let Some(load) = load {
                follow(&mut self.pressure, load, 0.001);
                follow(&mut self.plume, self.pressure, 0.00018);
            }
            let ignition = (self.pressure - self.plume).max(0.);

            let exhaust = EXHAUST.sample(self.cursor);
            let speed = 0.80 + 0.20 * self.plume;
            self.cursor += f64::from(Clip::STEP * speed);
            if self.cursor >= EXHAUST.len() as f64 {
                self.cursor -= EXHAUST.len() as f64;
            }

            // Separate the rolling bass from the faster exhaust rush.
            let rush = follow(&mut self.rush, noise.next(), 0.18);
            let wash = follow(&mut self.wash, rush, 0.055);
            let bass = follow(&mut self.bass, wash, 0.011);
            let deep = follow(&mut self.deep, bass, 0.003);
            let rumble = (1.15 + 1.05 * self.plume + 9. * ignition) * (bass - deep);
            let roar = (0.28 + 0.42 * self.pressure + 2.6 * ignition) * (wash - bass);
            let sample = (0.40 + 0.40 * self.plume) * exhaust
                + rumble
                + roar
                + (0.03 + 0.05 * self.pressure) * rush;
            self.level.slew(target, slew);
            self.level.mix(frame, &mut self.filter, sample);
        }
        true
    }
}
