//! Live stereo flight audio. Game frames submit controls, never samples. The
//! output queue owns all oscillator, filter and envelope state at device time.
use std::{
    ffi::c_void,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc,
    },
    thread,
};

#[path = "aviation_audio.rs"]
mod aviation;
mod rocket;
use aviation::{Drive, Tone};
use rocket::Rocket;

const RATE: usize = 48_000;
const LOSS: usize = 5;
// Separate shaft voices keep a mixed installation's blade passes distinct.
// The compressor occupies the last slot.
const ROTOR_BLADES: [u8; 3] = [2, 3, 4];
const DRIVES: usize = ROTOR_BLADES.len() + 1;
const STEADY: usize = 8;

/// Accumulate power so opposing sources can share one voice without cancelling.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Channel {
    power: f32,
    right: f32,
    cabin: f32,
    intensity: f32,
}

impl Channel {
    pub fn add(&mut self, gain: f32, pan: f32, cockpit: bool) {
        self.add_with_intensity(gain, pan, cockpit, 0.);
    }

    // Source intensity changes timbre independently of listener distance.
    // Weight simultaneous sources by their audible power, just like pan.
    pub fn add_with_intensity(&mut self, gain: f32, pan: f32, cockpit: bool, intensity: f32) {
        if gain > 0. && pan.is_finite() {
            let power = gain.min(1.).powi(2);
            self.power += power;
            self.right += power * (0.5 + 0.5 * pan.clamp(-1., 1.));
            self.intensity += power * intensity.clamp(0., 1.);
            if cockpit {
                self.cabin += power;
            }
        }
    }

    pub fn gain(self) -> f32 {
        self.power.min(1.).sqrt()
    }

    // One atomic word per voice. Amplitude sorts first so a quiet event
    // cannot overwrite a louder one before the next audio buffer.
    fn word(self) -> u64 {
        if self.power == 0. {
            return 0;
        }
        let scale = self.power.max(1.);
        let quantize = |v: f32| (v * 65535.).round() as u16 as u64;
        let fraction = |v: f32| (255. * v / self.power).round() as u8 as u64;
        quantize(self.gain()) << 48
            | quantize(((self.power - self.right) / scale).sqrt()) << 32
            | quantize((self.right / scale).sqrt()) << 16
            | fraction(self.intensity) << 8
            | fraction(self.cabin)
    }

    fn intensity(word: u64) -> f32 {
        (word >> 8) as u8 as f32 / 255.
    }

    #[cfg(test)]
    pub(crate) fn source_intensity(self) -> f32 {
        Self::intensity(self.word())
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Mix {
    pub engine: Channel,
    pub fire: Channel,
    rotors: [Tone; ROTOR_BLADES.len()],
    pub turbine: Tone,
    pub duct: Channel,
    pub jet: Channel,
    pub air: Channel,
    pub scrape: Channel,
    pub drag: Channel,
    pub leak: Channel,
    pub spray: Channel,
    /// Set these only in the first frame that sees the event.
    pub impact: Channel,
    pub fracture: Channel,
    pub explosion: Channel,
    pub clang: Channel,
    pub rumble: Channel,
    pub loss: Channel,
}

impl Mix {
    pub(crate) fn rotor(&mut self, blades: u8) -> &mut Tone {
        let index = ROTOR_BLADES
            .iter()
            .position(|&count| count == blades)
            .expect("stock propeller blade count");
        &mut self.rotors[index]
    }

    /// Replace the flight mix while the EVA loss screen is up. Submit the
    /// cue once and let device time carry the tail through later frames.
    pub fn eva_loss(&mut self, first_frame: bool) {
        *self = Self::default();
        if first_frame {
            self.loss.add(1., 0., false);
        }
    }
}

#[derive(Default)]
struct Controls {
    rocket: AtomicU64,
    steady: [AtomicU64; STEADY],
    aviation: [AtomicU64; DRIVES],
    hits: [AtomicU64; LOSS + 1],
    updated: AtomicBool,
    stop: AtomicBool,
}

impl Controls {
    fn update(&self, m: Mix) {
        // Channels need no shared epoch. Slew each independently, retaining
        // each pending hit until the callback consumes it exactly once.
        self.rocket.store(m.engine.word(), Ordering::Relaxed);
        let levels = [
            m.fire, m.jet, m.air, m.scrape, m.drag, m.leak, m.spray, m.duct,
        ];
        for (slot, level) in self.steady.iter().zip(levels) {
            slot.store(level.word(), Ordering::Relaxed);
        }
        let drives = m.rotors.into_iter().chain([m.turbine]);
        for (slot, tone) in self.aviation.iter().zip(drives) {
            slot.store(tone.word(), Ordering::Relaxed);
        }
        for (slot, hit) in
            self.hits
                .iter()
                .zip([m.impact, m.fracture, m.explosion, m.clang, m.rumble, m.loss])
        {
            if hit.power > 0. {
                slot.fetch_max(hit.word(), Ordering::Relaxed);
            }
        }
        self.updated.store(true, Ordering::Release);
    }

    fn stop(&self) {
        self.rocket.store(0, Ordering::Relaxed);
        for slot in self.steady.iter().chain(&self.aviation).chain(&self.hits) {
            slot.store(0, Ordering::Relaxed);
        }
        self.updated.store(false, Ordering::Relaxed);
        self.stop.store(true, Ordering::Release);
    }
}

fn follow(value: &mut f32, input: f32, rate: f32) -> f32 {
    *value += rate * (input - *value);
    *value
}

#[derive(Default, Clone, Copy)]
struct Level {
    left: f32,
    right: f32,
    cabin: f32,
}

impl Level {
    fn read(word: u64) -> Self {
        let unit = |v: u64| (v as u16) as f32 / 65535.;
        Self {
            left: unit(word >> 32),
            right: unit(word >> 16),
            cabin: word as u8 as f32 / 255.,
        }
    }

    fn slew(&mut self, to: Self, rate: f32) {
        follow(&mut self.left, to.left, rate);
        follow(&mut self.right, to.right, rate);
        follow(&mut self.cabin, to.cabin, rate);
    }

    fn mix(self, frame: &mut [f32; 2], filter: &mut f32, sample: f32) {
        // Structure-borne sound retains the bass and dulls the top end.
        let muffled = follow(filter, sample, 0.18);
        let value = sample + self.cabin * (1.15 * muffled - sample);
        frame[0] += self.left * value;
        frame[1] += self.right * value;
    }
}

struct Noise(u32);
impl Noise {
    fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x as i32) as f32 / 2_147_483_648.
    }
}

/// A damped, struck mode. Different coefficients set the ringing frequencies.
#[derive(Default, Clone, Copy)]
struct Ring(f32, f32);
impl Ring {
    fn strike(&mut self, input: f32, coefficient: f32) -> f32 {
        let x = input + coefficient * self.0 - 0.992 * self.1;
        self.1 = self.0;
        self.0 = x;
        x
    }
}

#[derive(Default)]
struct Bed {
    level: [Level; STEADY],
    filter: [f32; STEADY],
    rumble: f32,
    roar: f32,
    flutter: f32,
    hiss: f32,
    wind: f32,
    gust: f32,
    whistle: Ring,
    scrape: Ring,
    grit: f32,
    grain: f32,
    leak_lip: Ring,
    turbulent: f32,
    spatter: f32,
    pressure: f32,
    drift: f32,
    surge: f32,
    sputter: f32,
}

impl Bed {
    fn sample(&mut self, rng: &mut Noise, target: [Level; STEADY], frame: &mut [f32; 2]) {
        // Flames on leaking tanks have their own uneven rush. They should
        // never start the rocket or change its apparent throttle.
        let gas = rng.next();
        let rumble = follow(&mut self.rumble, gas, 0.014);
        let roar = follow(&mut self.roar, gas, 0.085);
        let flutter = follow(&mut self.flutter, rng.next(), 0.003);
        let fire = (2.2 * rumble + 0.48 * roar + 0.04 * gas) * (1. + 8. * flutter);
        let valve = rng.next();
        let jet = 0.34 * (follow(&mut self.hiss, valve, 0.48) - 0.18 * valve);
        // Let dynamic pressure drive the rush. Slow gusts shift the whistle
        // slightly without chopping up a steady engine burn.
        let gust = follow(&mut self.gust, rng.next(), 0.00008).clamp(-0.012, 0.012);
        let flow = rng.next();
        let whistle = self.whistle.strike(flow, 1.97 + 0.18 * gust);
        let air = (follow(&mut self.wind, flow, 0.095) + 0.0007 * whistle) * (0.86 + 12. * gust);

        // A common rough texture, with a resonating edge only on hard contact.
        let grain = follow(&mut self.grain, rng.next(), 0.008);
        let rough = rng.next() * (0.42 + 14. * grain.abs());
        let scrape = 0.12 * rough
            + 0.007
                * self
                    .scrape
                    .strike(rough, 1.932 + 0.09 * grain.clamp(-0.18, 0.18));
        let drag = 0.72 * follow(&mut self.grit, rough, 0.145);
        // Slow pressure changes bend the whistle at the lip of a puncture.
        // The hiss continues between the wetter bursts of a larger leak.
        let pressure = follow(&mut self.pressure, rng.next(), 0.000045);
        let drift = (200. * follow(&mut self.drift, pressure, 0.0003)).clamp(-1., 1.);
        let vent = rng.next();
        let turbulence = follow(&mut self.turbulent, vent, 0.08);
        let lip = self.leak_lip.strike(vent, 1.78 - 0.018 * drift);
        let leak =
            (0.36 * (vent - turbulence) + (0.005 + 0.002 * drift) * lip) * (0.86 + 0.16 * drift);
        let surge = follow(&mut self.surge, rng.next(), 0.00022);
        let sputter = follow(&mut self.sputter, (100. * surge).clamp(0., 1.), 0.0008);
        let spray = 1.28 * turbulence * (0.70 + 0.30 * sputter - 0.08 * drift)
            + 0.48 * follow(&mut self.spatter, rng.next(), 0.36) * sputter;
        // No compressor or blade-pass tone in a ram combustor. Mix
        // the deep jet core and a faster shear layer at the duct lip.
        let duct = (1.58 * rumble + 0.65 * roar + 0.13 * turbulence) * (1. + 6. * gust);
        for (i, x) in [fire, jet, air, scrape, drag, leak, spray, duct]
            .into_iter()
            .enumerate()
        {
            self.level[i].slew(target[i], 0.002);
            self.level[i].mix(frame, &mut self.filter[i], x);
        }
    }
}

/// Resident mono 24 kHz signed PCM. Interpolate at the device rate so pitch
/// changes need no allocation, file access or decoder in the callback.
#[derive(Clone, Copy)]
struct Clip(&'static [u8]);

impl Clip {
    const STEP: f32 = 24_000. / RATE as f32;

    fn len(self) -> usize {
        self.0.len() / 2
    }

    fn sample(self, position: f64) -> f32 {
        // Split the cursor before narrowing. Near the loop join an f32
        // position can round up to len() and insert one frame of silence.
        let i = position as usize;
        if i >= self.len() {
            return 0.;
        }
        let read = |i| i16::from_le_bytes([self.0[2 * i], self.0[2 * i + 1]]) as f32;
        let a = read(i);
        let b = read(if i + 1 < self.len() { i + 1 } else { 0 });
        (a + (b - a) * (position - i as f64) as f32) / 32768.
    }
}

const STRIKE: Clip = Clip(include_bytes!("../content/audio/strike.s16le"));
const FRAGMENTS: Clip = Clip(include_bytes!("../content/audio/fragments.s16le"));
const BLAST: Clip = Clip(include_bytes!("../content/audio/blast.s16le"));

#[derive(Clone, Copy, Default)]
struct Burst {
    level: Level,
    filter: f32,
    age: usize,
    phase: f32,
    pitch: f32,
    intensity: f32,
    body: f32,
    crack: f32,
    low: f32,
    ring: Ring,
    wash: [f32; 3],
    stopping: bool,
}

impl Burst {
    fn sample(&mut self, kind: usize, rng: &mut Noise, frame: &mut [f32; 2]) {
        let white = rng.next();
        self.age += 1;
        let attack = (self.age as f32 / 45.).min(1.);
        self.crack *= 0.998;
        let force = self.intensity;
        let position = self.age as f32 * Clip::STEP * self.pitch;
        // The synthetic attack dies out before the end of each recording.
        // Retire the voice there instead of running an inaudible filter tail.
        let mut finished = false;
        let mut layer = |clip: Clip, rate: f32| {
            let index = position * rate;
            finished = index >= clip.len() as f32;
            clip.sample(f64::from(index))
        };
        let x = match kind {
            0 => {
                // A light knock springs back quickly. A heavy blow excites a
                // deeper flex of the hull with a rougher, longer crush.
                self.body *= 0.99935 + 0.00049 * force;
                self.phase += self.pitch * (0.018 - 0.011 * force + 0.014 * self.crack);
                let thud = 0.52 * self.phase.sin() + 0.22 * (self.phase * 1.63).sin();
                let grit = follow(&mut self.low, white, 0.08);
                let crush = follow(&mut self.wash[0], white, 0.017);
                thud * self.body + 1.5 * grit + 4. * force * crush + 0.22 * self.crack * white
            }
            1 => {
                // Sharp tear, then loose fragments tumble against the hull.
                self.body *= 0.99988 + 0.000075 * force;
                let shards = if white > 0.993 { 1. } else { 0. };
                let ring = self.ring.strike(shards, 1.895 + 0.05 * (self.pitch - 1.));
                let tear = 0.16 * ring + (0.25 + 0.58 * self.crack) * white;
                let debris = layer(FRAGMENTS, 1.26 - 0.54 * force);
                tear * self.body.powi(5) + 1.45 * debris
            }
            2 => {
                // Keep the cannon report short. Larger releases stretch the
                // pressure wave and bring up the rolling fireball behind it.
                self.body *= 0.99982 + 0.00015 * force;
                self.phase += self.pitch * (0.012 - 0.006 * force + 0.015 * self.crack);
                let punch = 0.46 * self.phase.sin() + 3.8 * follow(&mut self.low, white, 0.03);
                let front = (0.8 * white + punch) * self.crack + punch * self.body.powi(5);
                if force == 0. {
                    // Only the synthetic front is audible. Give the slot back
                    // when its envelope reaches the usual silence threshold.
                    finished = self.body.powi(6) < 0.0005;
                    front
                } else {
                    let wave = layer(BLAST, 1.45 - 0.65 * force);
                    front + 1.45 * force.sqrt() * wave
                }
            }
            3 => {
                // A metal strike rings over the common impact voice.
                self.body *= 0.99988 + 0.00008 * force;
                let rate = 1.25 - 0.56 * force;
                self.phase += 0.086 * self.pitch * rate;
                let ring = self.phase.sin() + 0.62 * (2.41 * self.phase).sin();
                0.19 * ring * self.body.powi(4) + (0.68 + 0.72 * force) * layer(STRIKE, rate)
            }
            4 => {
                // Diffuse low roar arrives after the sharp direct sound.
                // Excite a broad range of low frequencies. The irregular
                // surges decay together without a pitched repeating echo.
                self.body *= 0.999952;
                let bass = follow(&mut self.low, white, 0.017);
                let deep = follow(&mut self.wash[0], white, 0.002);
                let roll = follow(&mut self.wash[1], white, 0.055);
                let surge = follow(&mut self.phase, white, 0.00051).clamp(-0.022, 0.022);
                let rise = 1. - self.body.powi(9);
                let debris = follow(&mut self.wash[2], white, 0.16);
                (5.6 * (bass - deep) + 0.95 * (roll - bass) + 0.31 * debris)
                    * rise
                    * (0.94 + 19. * surge)
            }
            LOSS => {
                // A pressure hit on the flash, then a lower thump when
                // the title lands. Radio static fades through the ringing.
                let t = self.age as f32 / RATE as f32;
                let decay = (1. - t / 1.4).max(0.);
                finished = decay == 0.;
                let slam = if t >= 0.2 { (1.2 - t).max(0.) } else { 0. };
                let hit = slam.powi(5) * ((t - 0.2) * 500.).clamp(0., 1.);
                let hz = 39. + 86. * decay.powi(20) + 107. * self.crack + 81. * slam.powi(29);
                self.phase += std::f32::consts::TAU * hz / RATE as f32;
                let punch = 0.66 * self.phase.sin() + 0.26 * (self.phase * 2.).sin();
                let bass = follow(&mut self.low, white, 0.019);
                let deep = follow(&mut self.wash[0], bass, 0.003);
                let air = follow(&mut self.wash[1], white, 0.33);
                let hiss = air - follow(&mut self.wash[2], air, 0.09);
                let ring = self.ring.strike(hiss, 1.961 - 0.039 * decay);
                let squelch = (1. - decay.powi(8)).powi(4);
                let radio = 0.51 * hiss * squelch + 0.005 * ring;
                0.48 * white * self.crack
                    + (punch + 2.8 * (bass - deep)) * (decay.powi(17) + hit)
                    + 0.84 * hiss * hit.powi(8)
                    + radio * decay.powi(2)
            }
            _ => unreachable!(),
        };
        if self.stopping {
            self.body *= 0.995;
        }
        self.level
            .mix(frame, &mut self.filter, attack * x * self.body);
        if finished || self.body < 0.0005 {
            self.body = 0.;
        }
    }
}

struct Mixer {
    controls: Arc<Controls>,
    noise: Noise,
    bed: Bed,
    rocket: Rocket,
    drives: [Drive; DRIVES],
    /// Three overlapping voices per transient type.
    bursts: [[Burst; 3]; LOSS + 1],
    stale: usize,
}

impl Mixer {
    fn new(controls: Arc<Controls>) -> Self {
        Self {
            controls,
            noise: Noise(0x36a5_41fd),
            bed: Bed::default(),
            rocket: Rocket::default(),
            drives: Default::default(),
            bursts: Default::default(),
            stale: 0,
        }
    }

    fn fill(&mut self, output: &mut [[f32; 2]]) {
        let ctl = &self.controls;
        let stopped = ctl.stop.swap(false, Ordering::Acquire);
        let hits = ctl
            .hits
            .each_ref()
            .map(|slot| slot.swap(0, Ordering::Relaxed));
        // Give the loss cue priority over queued impacts in this buffer
        // and fade any blast still ringing out from the last one.
        let loss = hits[LOSS] != 0;
        let muted = stopped || loss;
        const STALL: usize = RATE / 4;
        if muted {
            // Stay muted across buffers until the next live mix. A zero
            // throttle in a live mix means an actual engine cutoff.
            self.stale = STALL;
            for voice in self.bursts.iter_mut().flatten() {
                voice.stopping = true;
            }
        }
        if ctl.updated.swap(false, Ordering::Acquire) {
            self.stale = 0;
        }
        // Let a held engine fade if rendering is suspended or minimized.
        let mut target = [Level::default(); STEADY];
        let live = self.stale < STALL;
        if live {
            self.stale += output.len();
            target = std::array::from_fn(|i| Level::read(ctl.steady[i].load(Ordering::Relaxed)));
        }
        for (kind, (hit, voices)) in hits.into_iter().zip(&mut self.bursts).enumerate() {
            if hit != 0 && (!loss || kind == LOSS) {
                let quietest = voices
                    .iter_mut()
                    .min_by(|a, b| a.body.total_cmp(&b.body))
                    .unwrap();
                *quietest = Burst {
                    level: Level::read(hit),
                    pitch: 1. + self.noise.next() * 0.14,
                    intensity: Channel::intensity(hit),
                    body: 1.,
                    crack: 1.,
                    ..Burst::default()
                };
            }
        }

        let running = self
            .bed
            .level
            .iter()
            .chain(&target)
            .any(|v| v.left + v.right > 1e-5);
        output.fill([0.; 2]);
        if running {
            for frame in &mut *output {
                self.bed.sample(&mut self.noise, target, frame);
            }
        }
        let engine = live.then(|| ctl.rocket.load(Ordering::Relaxed));
        let mut active = running;
        active |= self.rocket.render(engine, &mut self.noise, output);
        for (i, drive) in self.drives.iter_mut().enumerate() {
            let word = if live {
                ctl.aviation[i].load(Ordering::Relaxed)
            } else {
                0
            };
            let blades = ROTOR_BLADES.get(i).copied();
            active |= drive.render(blades, word, muted || !live, &mut self.noise, output);
        }
        for (kind, voices) in self.bursts.iter_mut().enumerate() {
            for voice in voices.iter_mut().filter(|v| v.body > 0.) {
                active = true;
                for frame in &mut *output {
                    voice.sample(kind, &mut self.noise, frame);
                    if voice.body == 0. {
                        break;
                    }
                }
            }
        }
        if active {
            for x in output.iter_mut().flatten() {
                *x /= (1. + *x * *x).sqrt();
            }
        }
    }
}

unsafe extern "C" {
    fn kl_audio_open(
        state: *mut c_void,
        fill: extern "C" fn(*mut c_void, *mut [f32; 2], usize),
        rate: f64,
    ) -> *mut c_void;
    fn kl_audio_close(queue: *mut c_void);
}

extern "C" fn fill(state: *mut c_void, stereo: *mut [f32; 2], frames: usize) {
    // SAFETY: native/audio.m invokes us on a serial queue with an exclusive,
    // initialized, float-aligned buffer containing exactly frames stereo pairs.
    // The mixer box stays live and exclusive to that queue until disposal.
    unsafe {
        let output = std::slice::from_raw_parts_mut(stereo, frames);
        (*state.cast::<Mixer>()).fill(output);
        // Live launch tests exercise the real device but never play engine noise.
        #[cfg(test)]
        output.fill([0.; 2]);
    }
}

struct Device {
    queue: *mut c_void,
    mixer: *mut Mixer,
}

impl Device {
    fn open(controls: Arc<Controls>) -> Option<Self> {
        let mixer = Box::into_raw(Box::new(Mixer::new(controls)));
        // SAFETY: transfer exclusive access to the serial callback. Only the
        // atomic controls are shared with the presenter.
        let queue = unsafe { kl_audio_open(mixer.cast(), fill, RATE as f64) };
        if queue.is_null() {
            // SAFETY: a failed open disposes any partial queue synchronously.
            unsafe { drop(Box::from_raw(mixer)) };
            return None;
        }
        Some(Self { queue, mixer })
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        // SAFETY: sole owner, always on the device thread outside the audio
        // callback. Synchronous disposal retires callbacks before reclamation.
        unsafe {
            kl_audio_close(self.queue);
            drop(Box::from_raw(self.mixer));
        }
    }
}

struct Output {
    controls: Arc<Controls>,
    // Dropping the game's only sender releases the device, even if the
    // game exits while AudioToolbox is still opening it.
    _lifetime: mpsc::Sender<()>,
}

impl Output {
    fn start<D>(open: impl FnOnce(Arc<Controls>) -> Option<D> + Send + 'static) -> Self {
        let controls = Arc::<Controls>::default();
        let shared = Arc::clone(&controls);
        let (lifetime, shutdown) = mpsc::channel();
        if let Err(error) = thread::Builder::new()
            .name("audio-output".into())
            .spawn(move || {
                if let Some(_device) = open(shared) {
                    let _ = shutdown.recv();
                } else {
                    eprintln!("Audio output unavailable, continuing silently.");
                }
            })
        {
            eprintln!("Could not start audio output ({error}), continuing silently.");
        }
        Self {
            controls,
            _lifetime: lifetime,
        }
    }
}

#[derive(Default)]
pub struct Audio {
    output: Option<Output>,
}

impl Audio {
    pub fn update(&mut self, mix: Mix) {
        // Start once on the first live flight frame, including a silent pad.
        // Publish directly to the mixer even while the device is starting.
        let output = self
            .output
            .get_or_insert_with(|| Output::start(Device::open));
        output.controls.update(mix);
    }

    pub fn stop(&self) {
        if let Some(output) = &self.output {
            output.controls.stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn ignition_and_mute_do_not_wait_for_output_to_open() {
        let timeout = Duration::from_secs(2);
        let (release, wait) = mpsc::channel();
        let (send, receive) = mpsc::channel();
        let output = Output::start(move |controls| {
            // No device or timing threshold needed. The presenter must get
            // through ignition, pause and relaunch before open can finish.
            wait.recv_timeout(timeout).unwrap();
            send.send(Mixer::new(controls)).unwrap();
            Some(send)
        });
        let mut audio = Audio {
            output: Some(output),
        };
        let mut first = Mix::default();
        first.engine.add(1., 0., true);
        first.impact.add(1., 0., true);
        audio.update(first);
        audio.stop();
        let mut next = Mix::default();
        next.jet.add(1., 1., false);
        audio.update(next);
        release.send(()).unwrap();

        let mut mixer = receive.recv_timeout(timeout).unwrap();
        let mut samples = [[0.; 2]; 256];
        mixer.fill(&mut samples);
        assert!(samples.iter().all(|s| s[0] == 0.));
        assert!(samples.iter().any(|s| s[1] != 0.));
        drop(audio);
        assert!(matches!(
            receive.recv_timeout(timeout),
            Err(mpsc::RecvTimeoutError::Disconnected)
        ));
    }

    fn wait_for_callback(audio: &Audio) {
        let controls = &audio.output.as_ref().unwrap().controls;
        let start = Instant::now();
        while controls.updated.load(Ordering::Acquire) {
            assert!(start.elapsed().as_secs() < 2, "no audio callback");
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    #[ignore = "times live flight frames with a real output device, sends silence only"]
    fn macos_launch_frames() {
        let mut game = crate::Game {
            realtime: true,
            ..Default::default()
        };
        let mut input = crate::platform::test_input();
        let mut frame = crate::platform::Frame::default();
        game.render(&input, &mut frame);
        for launch in 1..=2 {
            game.launch();
            for i in 0..60 {
                input.hits[b' ' as usize] = u8::from(i == 15);
                frame.vertices.clear();
                let start = Instant::now();
                game.render(&input, &mut frame);
                let elapsed = start.elapsed();
                let gain = game.mission().effects.mix.unwrap().engine.gain();
                if i == 0 {
                    assert_eq!(gain, 0.);
                    assert!(game.audio.output.is_some());
                    eprintln!("Launch {launch} first pad frame {elapsed:?}");
                }
                if gain > 0. {
                    eprintln!("Launch {launch} first powered frame {elapsed:?}");
                    break;
                }
                thread::sleep(Duration::from_millis(16).saturating_sub(elapsed));
            }
            assert!(game.mission().effects.mix.unwrap().engine.gain() > 0.);
            wait_for_callback(&game.audio);
        }
    }

    #[test]
    #[ignore = "requires an output device, sends silence only"]
    fn macos_output_pulls_stereo_buffers() {
        let mut audio = Audio::default();
        for _ in 0..4 {
            audio.update(Mix::default());
            wait_for_callback(&audio);
        }
    }

    fn listen(mixer: &mut Mixer, buffers: usize) -> f32 {
        let mut out = [[f32::NAN; 2]; 256];
        let mut energy = 0.;
        for _ in 0..buffers {
            mixer.fill(&mut out);
            for &x in out.iter().flatten() {
                assert!(x.abs() <= 1.);
                energy += x * x;
            }
        }
        (energy / (buffers * 512) as f32).sqrt()
    }

    #[test]
    fn continuous_voices_follow_levels_and_expire_on_stall() {
        for i in 0..=STEADY {
            let mut mix = Mix::default();
            [
                &mut mix.engine,
                &mut mix.fire,
                &mut mix.jet,
                &mut mix.air,
                &mut mix.scrape,
                &mut mix.drag,
                &mut mix.leak,
                &mut mix.spray,
                &mut mix.duct,
            ][i]
                .add(1., 0., true);
            let mut mixer = Mixer::new(Arc::default());
            mixer.controls.update(mix);
            let level = listen(&mut mixer, 40);
            assert!((0.02..0.2).contains(&level), "voice {i} RMS {level}");
            listen(&mut mixer, 40);
            assert_eq!(listen(&mut mixer, 1), 0.);
        }
    }

    fn rms_range(mix: Mix, buffers: usize, windows: usize) -> (f32, f32) {
        let mut mixer = Mixer::new(Arc::default());
        mixer.controls.update(mix);
        listen(&mut mixer, buffers);
        let (mut low, mut high) = (1_f32, 0_f32);
        for _ in 0..windows {
            mixer.controls.update(mix);
            let rms = listen(&mut mixer, buffers);
            low = low.min(rms);
            high = high.max(rms);
        }
        (low, high)
    }

    #[test]
    fn steady_leaks_vary_over_longer_intervals_without_cutting_out() {
        for spray in [false, true] {
            let mut mix = Mix::default();
            let channel = if spray { &mut mix.spray } else { &mut mix.leak };
            channel.add(0.8, 0., true);
            // Average over 213 ms so individual noise peaks cannot pass
            // for a change in the hiss or a swell in the spray.
            let (low, high) = rms_range(mix, 40, 36);
            assert!((1.35..2.5).contains(&(high / low)), "RMS {low} to {high}");
        }
    }

    #[test]
    fn steady_airflow_does_not_pulse_over_the_engine() {
        // Isolate the wind so the much louder engine cannot hide gusts.
        let mut mix = Mix::default();
        mix.air.add(0.75, 0., true);
        let (low, high) = rms_range(mix, 10, 100);
        assert!(high < 1.7 * low, "wind RMS {low} to {high}");
    }

    #[test]
    fn clip_interpolates_across_the_join_until_the_last_fractional_frame() {
        let clip = Clip(&[0, 64, 0, 32]);
        let end = clip.len() as f64;
        assert_eq!(clip.sample(end - 0.5), 0.375);
        assert!((clip.sample(end - 1e-8) - clip.sample(0.)).abs() < 1e-6);
        assert_eq!(clip.sample(end), 0.);
    }

    #[test]
    fn steady_rocket_burn_has_no_gaps_or_broadband_crackle() {
        for cabin in [false, true] {
            let mut mix = Mix::default();
            mix.engine.add_with_intensity(0.9, 0., cabin, 1.);
            let mut mixer = Mixer::new(Arc::default());
            let mut samples = [[0.; 2]; RATE / 10];
            // Check 100 ms windows across callback boundaries and the
            // 12-second loop join. Skip the intentional ignition transient.
            for window in 0..140 {
                mixer.controls.update(mix);
                for block in samples.chunks_mut(256) {
                    mixer.fill(block);
                }
                if window < 5 {
                    continue;
                }
                let energy = samples.iter().map(|s| s[0] * s[0]).sum::<f32>();
                let steps = samples
                    .windows(2)
                    .map(|w| (w[1][0] - w[0][0]).powi(2))
                    .sum::<f32>();
                let rms = (energy / samples.len() as f32).sqrt();
                let roughness = (steps / energy).sqrt();
                let limit = if cabin { 0.08 } else { 0.16 };
                assert!((0.08..0.21).contains(&rms), "window {window} RMS {rms}");
                assert!(
                    roughness < limit,
                    "window {window} relative step RMS {roughness}"
                );
            }
        }
    }

    #[test]
    fn rocket_throttle_step_builds_a_surge_without_an_instant_jump() {
        // Same noise and clip position, with only the load control changed.
        let render = |load| {
            let mut mixer = Mixer::new(Arc::default());
            let mut samples = [[0.; 2]; RATE / 10];
            for intensity in [0.25, 0.25, load] {
                let mut mix = Mix::default();
                mix.engine.add_with_intensity(0.9, 0., false, intensity);
                mixer.controls.update(mix);
                mixer.fill(&mut samples);
            }
            samples
        };
        let held = render(0.25);
        let raised = render(1.);
        assert!((held[0][0] - raised[0][0]).abs() < 0.001);
        assert!(
            held.iter()
                .zip(raised)
                .any(|(a, b)| (a[0] - b[0]).abs() > 0.1)
        );
    }

    #[test]
    fn rocket_load_changes_the_roar_and_only_cutoff_has_a_long_tail() {
        let burn = |load| {
            let mut mix = Mix::default();
            mix.engine.add_with_intensity(0.85, 0., true, load);
            mix
        };
        let mut mixer = Mixer::new(Arc::default());
        let mut steady = |load| {
            let mut rms = 0.;
            // Cover at least one full cycle of the exhaust layer at both speeds.
            for i in 0..160 {
                mixer.controls.update(burn(load));
                let level = listen(&mut mixer, 20);
                if i >= 10 {
                    rms += level;
                }
            }
            rms / 150.
        };
        let idle = steady(0.15);
        let full = steady(1.);
        assert!(full > idle * 1.3 && full < 0.2, "{idle} -> {full}");

        mixer.controls.update(Mix::default());
        listen(&mut mixer, 24);
        assert!(listen(&mut mixer, 4) > 0.01);
        mixer.controls.update(burn(1.));
        listen(&mut mixer, 40);
        mixer.controls.stop();
        listen(&mut mixer, 24);
        assert_eq!(listen(&mut mixer, 4), 0.);
    }

    #[test]
    fn wren_blade_passes_stay_separate_at_full_speed_and_on_the_coast() {
        let mut mixer = Mixer::new(Arc::default());
        for (shaft, load) in [(40., 1.), (20., 0.)] {
            let mut mix = Mix::default();
            mix.rotor(2).add(0.8, -1., false, shaft, load);
            mix.rotor(3).add(0.8, 1., false, shaft, load);
            let mut audio = Vec::new();
            let mut block = [[0.; 2]; 480];
            for i in 0..50 {
                mixer.controls.update(mix);
                mixer.fill(&mut block);
                if i >= 20 {
                    audio.extend_from_slice(&block);
                }
            }
            for (channel, passes) in [(0, 2.), (1, 3.)] {
                let hz = shaft * passes;
                let beat = component(&audio, hz, channel);
                assert!(beat > 0.1 && beat > 6. * component(&audio, hz, 1 - channel));
            }
        }
        mixer.controls.update(Mix::default());
        listen(&mut mixer, 32);
        assert_eq!(listen(&mut mixer, 1), 0.);
    }

    fn component(audio: &[[f32; 2]], hz: f32, channel: usize) -> f32 {
        let (mut x, mut y) = (0., 0.);
        for (i, v) in audio.iter().enumerate() {
            let (s, c) = (std::f32::consts::TAU * hz * i as f32 / RATE as f32).sin_cos();
            x += s * v[channel];
            y += c * v[channel];
        }
        x.hypot(y) * 2. / audio.len() as f32
    }

    #[test]
    fn aviation_voice_has_four_blade_passes_and_an_independent_spool() {
        let mut mix = Mix::default();
        mix.rotor(4).add(0.8, -1., false, 30., 1.);
        mix.turbine.add(0.82, 1., false, 720., 1.);
        let mut mixer = Mixer::new(Arc::default());
        let mut frame = [[0.; 2]; 480];
        let mut audio = Vec::new();
        for i in 0..130 {
            mixer.controls.update(mix);
            mixer.fill(&mut frame);
            if i >= 100 {
                audio.extend_from_slice(&frame);
            }
        }
        let component = |hz, channel| component(&audio, hz, channel);
        assert!(component(120., 0) > 0.1);
        assert!(component(120., 0) > 8. * component(120., 1));
        assert!(component(360., 0) > 0.025);
        assert!(component(720., 1) > 0.038);
        assert!(component(720., 1) > 8. * component(720., 0));
        assert!(component(720. * 1.57, 1) > 0.01);
        // An actual shutdown lets the compressor run down. Pause and
        // render stalls must still cut a long tail promptly.
        for _ in 0..16 {
            mixer.controls.update(Mix::default());
            listen(&mut mixer, 1);
        }
        assert!(listen(&mut mixer, 1) > 0.012);
        mixer.controls.stop();
        assert!(listen(&mut mixer, 1) > 0.);
        listen(&mut mixer, 32);
        assert_eq!(listen(&mut mixer, 1), 0.);
        mixer.controls.update(mix);
        assert!(listen(&mut mixer, 40) > 0.04);
        listen(&mut mixer, 48);
        assert_eq!(listen(&mut mixer, 1), 0.);
    }

    #[test]
    fn cockpit_filters_highs_and_stereo_preserves_power() {
        let mut external = Mix::default();
        external.jet.add(0.8, -1., false);
        let mut inside = Mix::default();
        inside.jet.add(0.8, 1., true);
        let mut mixer = Mixer::new(Arc::default());
        let mut cabin = Mixer::new(Arc::default());
        mixer.controls.update(external);
        cabin.controls.update(inside);
        let mut a = [[0.; 2]; 4096];
        let mut b = a;
        mixer.fill(&mut a);
        cabin.fill(&mut b);
        assert!(a.iter().all(|s| s[1] == 0.) && b.iter().all(|s| s[0] == 0.));
        let highs = |samples: &[[f32; 2]], i: usize| {
            samples[2048..]
                .windows(2)
                .map(|p| (p[0][i] - p[1][i]).powi(2))
                .sum::<f32>()
        };
        assert!(highs(&a, 0) > 5. * highs(&b, 1) && highs(&b, 1) > 0.);
        inside.jet.add(0.6, -1., false);
        let both = Level::read(inside.jet.word());
        assert!((both.right - 0.8).abs() < 0.0001 && (both.left - 0.6).abs() < 0.0001);
    }

    #[test]
    fn heavy_burst_adds_a_late_stereo_roll_once_and_still_obeys_mute() {
        let mut mixer = Mixer::new(Arc::default());
        let mut mix = Mix::default();
        mix.rumble.add(1., -1., false);
        mixer.controls.update(mix);
        mixer.controls.update(Mix::default());
        let mut block = [[0.; 2]; 256];
        mixer.fill(&mut block);
        assert!(block.iter().all(|s| s[1] == 0.));
        let onset = block.iter().map(|v| v[0] * v[0]).sum::<f32>().sqrt() / 16.;
        let roll = listen(&mut mixer, 42);
        assert!(roll > onset * 2. && roll > 0.05);
        let tail = listen(&mut mixer, 170);
        assert!((0.015..roll).contains(&tail));
        listen(&mut mixer, 460);
        assert_eq!(listen(&mut mixer, 1), 0.);
        mixer.controls.update(mix);
        assert!(listen(&mut mixer, 40) > 0.05);
        mixer.controls.stop();
        listen(&mut mixer, 12);
        assert_eq!(listen(&mut mixer, 1), 0.);
    }

    #[test]
    fn eva_loss_preempts_flight_sounds_once_and_obeys_mute() {
        let mut mixer = Mixer::new(Arc::default());
        let mut mix = Mix::default();
        mix.rumble.add(1., -1., false);
        mixer.controls.update(mix);
        listen(&mut mixer, 10);
        mix.explosion.add(1., 0., false);
        mixer.controls.update(mix);
        mix.eva_loss(true);
        mixer.controls.update(mix);
        mix.eva_loss(false);
        assert_eq!(mix, Mix::default());
        mixer.controls.update(mix);
        let hit = listen(&mut mixer, 20);
        assert!(hit > 0.12);
        assert!(mixer.bursts[..LOSS].iter().flatten().all(|v| v.body == 0.));
        let gap = listen(&mut mixer, 17);
        let title = listen(&mut mixer, 20);
        assert!(title > 2. * gap);
        let tail = listen(&mut mixer, 125);
        assert!((0.01..hit).contains(&tail));
        listen(&mut mixer, 90);
        assert_eq!(listen(&mut mixer, 1), 0.);

        mix.eva_loss(true);
        mixer.controls.update(mix);
        assert!(listen(&mut mixer, 1) > 0.);
        mixer.controls.stop();
        listen(&mut mixer, 12);
        assert_eq!(listen(&mut mixer, 1), 0.);
    }

    #[test]
    fn impact_weight_and_blast_size_change_decay_at_equal_gain() {
        let tail = |blast: bool, intensity| {
            let mut mixer = Mixer::new(Arc::default());
            let event = |gain, pan, strength| {
                let mut mix = Mix::default();
                let hit = if blast {
                    &mut mix.explosion
                } else {
                    &mut mix.impact
                };
                hit.add_with_intensity(gain, pan, false, strength);
                mix
            };
            mixer.controls.update(event(0.8, -1., intensity));
            // A quieter, newer event must not steal the pending timbre or pan.
            mixer.controls.update(event(0.1, 1., 1. - intensity));
            let mut onset = [[0.; 2]; 512];
            mixer.fill(&mut onset);
            assert!(onset.iter().all(|v| v[1] == 0.));
            assert!(onset.iter().any(|v| v[0].abs() > 0.1));
            listen(&mut mixer, if blast { 70 } else { 20 });
            let late = listen(&mut mixer, 10);
            listen(&mut mixer, 400);
            assert_eq!(listen(&mut mixer, 1), 0.);
            late
        };
        for blast in [false, true] {
            let light = tail(blast, 0.05);
            let heavy = tail(blast, 1.);
            assert!(heavy > 0.01 && heavy > 5. * light, "{light} -> {heavy}");
        }
    }

    #[test]
    fn short_report_releases_its_blast_voice_within_a_fifth_of_a_second() {
        let mut mixer = Mixer::new(Arc::default());
        let mut shot = Mix::default();
        shot.explosion.add(0.42, 0., true);
        mixer.controls.update(shot);
        assert!(listen(&mut mixer, 5) > 0.02);
        listen(&mut mixer, 30);
        assert!(mixer.bursts.iter().flatten().all(|voice| voice.body == 0.));
    }

    #[test]
    fn pending_impacts_survive_newer_frames_once_and_stop_fades_tails() {
        let mut mixer = Mixer::new(Arc::default());
        for i in 0..4 {
            let mut mix = Mix::default();
            [
                &mut mix.impact,
                &mut mix.fracture,
                &mut mix.explosion,
                &mut mix.clang,
            ][i]
                .add(1., 0., true);
            mixer.controls.update(mix);
            mixer.controls.update(Mix::default());
            assert!(listen(&mut mixer, 8) > 0.03);
            listen(&mut mixer, 300);
            assert_eq!(listen(&mut mixer, 1), 0.);
        }
        let mut mix = Mix::default();
        for voice in [
            &mut mix.engine,
            &mut mix.impact,
            &mut mix.fracture,
            &mut mix.explosion,
        ] {
            voice.add(1., 0., false);
        }
        for _ in 0..100 {
            mixer.controls.update(mix);
            listen(&mut mixer, 1);
        }
        mixer.controls.stop();
        listen(&mut mixer, 32);
        assert_eq!(listen(&mut mixer, 1), 0.);
    }
}
