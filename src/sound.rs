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
use aviation::{Drive, Tone};

const RATE: usize = 48_000;

/// Accumulate power so opposing sources can share one voice without cancelling.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Channel {
    power: f32,
    right: f32,
    cabin: f32,
}

impl Channel {
    pub fn add(&mut self, gain: f32, pan: f32, cockpit: bool) {
        if gain > 0. && pan.is_finite() {
            let power = gain.min(1.).powi(2);
            self.power += power;
            self.right += power * (0.5 + 0.5 * pan.clamp(-1., 1.));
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
        quantize(self.gain()) << 48
            | quantize(((self.power - self.right) / scale).sqrt()) << 32
            | quantize((self.right / scale).sqrt()) << 16
            | quantize(self.cabin / self.power)
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Mix {
    pub engine: Channel,
    pub rotor: Tone,
    pub turbine: Tone,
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
}

#[derive(Default)]
struct Controls {
    steady: [AtomicU64; 7],
    aviation: [AtomicU64; 2],
    hits: [AtomicU64; 5],
    updated: AtomicBool,
    stop: AtomicBool,
}

impl Controls {
    fn update(&self, m: Mix) {
        // Channels need no shared epoch. Slew each independently, retaining
        // each pending hit until the callback consumes it exactly once.
        let levels = [m.engine, m.jet, m.air, m.scrape, m.drag, m.leak, m.spray];
        for (slot, level) in self.steady.iter().zip(levels) {
            slot.store(level.word(), Ordering::Relaxed);
        }
        for (slot, tone) in self.aviation.iter().zip([m.rotor, m.turbine]) {
            slot.store(tone.word(), Ordering::Relaxed);
        }
        for (slot, hit) in
            self.hits
                .iter()
                .zip([m.impact, m.fracture, m.explosion, m.clang, m.rumble])
        {
            if hit.power > 0. {
                slot.fetch_max(hit.word(), Ordering::Relaxed);
            }
        }
        self.updated.store(true, Ordering::Release);
    }

    fn stop(&self) {
        for slot in self.steady.iter().chain(&self.aviation).chain(&self.hits) {
            slot.store(0, Ordering::Relaxed);
        }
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
            cabin: unit(word),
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
    level: [Level; 7],
    filter: [f32; 7],
    rumble: f32,
    roar: f32,
    flutter: f32,
    chamber: Ring,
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
    sputter: f32,
}

impl Bed {
    fn sample(&mut self, rng: &mut Noise, target: [Level; 7], frame: &mut [f32; 2]) {
        // Broad exhaust roar over slowly varying pressure fluctuations.
        let gas = rng.next();
        let rumble = follow(&mut self.rumble, gas, 0.014);
        let roar = follow(&mut self.roar, gas, 0.085);
        let flutter = follow(&mut self.flutter, rng.next(), 0.003);
        // Combustion excites a low chamber mode around 320 Hz.
        let chamber = self.chamber.strike(gas, 1.9902);
        let engine =
            (2.2 * rumble + 0.48 * roar + 0.04 * gas + 0.00066 * chamber) * (1. + 4. * flutter);
        let valve = rng.next();
        let jet = 0.34 * (follow(&mut self.hiss, valve, 0.48) - 0.18 * valve);
        let gust = follow(&mut self.gust, rng.next(), 0.00045);
        let flow = rng.next();
        let whistle = self
            .whistle
            .strike(flow, 1.97 + 0.25 * gust.clamp(-0.04, 0.04));
        let air = (follow(&mut self.wind, flow, 0.095) + 0.0015 * whistle) * (0.78 + 20. * gust);

        // A common rough texture, with a resonating edge only on hard contact.
        let grain = follow(&mut self.grain, rng.next(), 0.008);
        let rough = rng.next() * (0.42 + 14. * grain.abs());
        let scrape = 0.12 * rough
            + 0.007
                * self
                    .scrape
                    .strike(rough, 1.932 + 0.09 * grain.clamp(-0.18, 0.18));
        let drag = 0.72 * follow(&mut self.grit, rough, 0.145);
        // A small puncture rasps and whistles. A large outflow adds
        // low-frequency turbulence, irregular chuffs and fluid spatter.
        let pressure = follow(&mut self.pressure, rng.next(), 0.001).clamp(-0.045, 0.045);
        let vent = rng.next();
        let turbulence = follow(&mut self.turbulent, vent, 0.08);
        let lip = self.leak_lip.strike(vent, 1.78 + 0.25 * pressure);
        let leak = (0.38 * (vent - turbulence) + 0.007 * lip) * (0.8 + 7. * pressure);
        let sputter = if rng.next() > 0.997 {
            1.
        } else {
            self.sputter * 0.992
        };
        self.sputter = sputter;
        let spray = 1.28 * turbulence * (0.7 + 0.56 * sputter - 6. * pressure)
            + 0.4 * follow(&mut self.spatter, rng.next(), 0.36) * sputter;
        for (i, x) in [engine, jet, air, scrape, drag, leak, spray]
            .into_iter()
            .enumerate()
        {
            self.level[i].slew(target[i], 0.002);
            self.level[i].mix(frame, &mut self.filter[i], x);
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Burst {
    level: Level,
    filter: f32,
    age: usize,
    phase: f32,
    pitch: f32,
    body: f32,
    crack: f32,
    low: f32,
    ring: Ring,
    panel: Ring,
    seam: Ring,
    wash: [f32; 3],
    stopping: bool,
}

impl Burst {
    fn sample(&mut self, kind: usize, rng: &mut Noise, frame: &mut [f32; 2]) {
        let white = rng.next();
        self.age += 1;
        let attack = (self.age as f32 / 45.).min(1.);
        self.crack *= 0.998;
        let x = match kind {
            0 => {
                // Blunt blow, followed by a brief falling hull resonance.
                self.body *= 0.99975;
                self.phase += self.pitch * (0.0105 + 0.027 * self.crack);
                let thud = self.phase.sin() * (0.74 + 0.14 * (self.phase * 1.72).cos());
                let grit = follow(&mut self.low, white, 0.064);
                thud + 1.9 * grit + 0.48 * self.crack * white
            }
            1 => {
                // Short metallic shards catch and ring as the panel tears.
                self.body *= 0.99978;
                let shards = if white > 0.993 { 1. } else { 0. };
                let ring = self.ring.strike(shards, 1.895 + 0.05 * (self.pitch - 1.));
                0.19 * ring + (0.32 + 0.62 * self.crack) * white
            }
            3 => {
                // A second transient excites several inharmonic modes of
                // the skin. The two smaller peaks are secondary rattles.
                self.body *= 0.99979;
                let hit = match self.age {
                    1 => 1.,
                    892 => 0.32,
                    2211 => 0.19,
                    _ => 0.,
                };
                let tap = hit + 0.12 * white * self.crack;
                let k = self.pitch * self.pitch;
                let bell = self.ring.strike(tap, 1.992 - 0.0056 * k);
                let panel = self.panel.strike(tap, 1.992 - 0.033 * k);
                let seam = self.seam.strike(tap, 1.992 - 0.154 * k);
                0.057 * bell + 0.087 * panel + 0.12 * seam + 0.25 * self.crack * white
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
            _ => {
                // Detonation front, descending sub-bass and rolling noise tail.
                self.body *= 0.9999;
                self.phase += self.pitch * (0.005 + 0.022 * self.crack);
                let boom = self.phase.sin() * self.body;
                0.48 * boom
                    + 4.5 * follow(&mut self.low, white, 0.021)
                    + (0.17 + 0.76 * self.crack) * white
            }
        };
        if self.stopping {
            self.body *= 0.995;
        }
        self.level
            .mix(frame, &mut self.filter, attack * x * self.body);
        if self.body < 0.0005 {
            self.body = 0.;
        }
    }
}

struct Mixer {
    controls: Arc<Controls>,
    noise: Noise,
    bed: Bed,
    drives: [Drive; 2],
    /// Three overlapping voices per transient type.
    bursts: [[Burst; 3]; 5],
    stale: usize,
}

impl Mixer {
    fn new(controls: Arc<Controls>) -> Self {
        Self {
            controls,
            noise: Noise(0x36a5_41fd),
            bed: Bed::default(),
            drives: Default::default(),
            bursts: Default::default(),
            stale: 0,
        }
    }

    fn fill(&mut self, output: &mut [[f32; 2]]) {
        let ctl = &self.controls;
        let muted = ctl.stop.swap(false, Ordering::Acquire);
        if muted {
            for voice in self.bursts.iter_mut().flatten() {
                voice.stopping = true;
            }
        }
        if ctl.updated.swap(false, Ordering::Acquire) {
            self.stale = 0;
        }
        // Let a held engine fade if rendering is suspended or minimized.
        let mut target = [Level::default(); 7];
        let live = self.stale < RATE / 4;
        if live {
            self.stale += output.len();
            target = std::array::from_fn(|i| Level::read(ctl.steady[i].load(Ordering::Relaxed)));
        }
        for (slot, voices) in ctl.hits.iter().zip(&mut self.bursts) {
            let hit = slot.swap(0, Ordering::Relaxed);
            if hit != 0 {
                let quietest = voices
                    .iter_mut()
                    .min_by(|a, b| a.body.total_cmp(&b.body))
                    .unwrap();
                *quietest = Burst {
                    level: Level::read(hit),
                    pitch: 1. + self.noise.next() * 0.14,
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
        let mut active = running;
        for (i, drive) in self.drives.iter_mut().enumerate() {
            let word = if live {
                ctl.aviation[i].load(Ordering::Relaxed)
            } else {
                0
            };
            active |= drive.render(i == 0, word, muted || !live, &mut self.noise, output);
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
        for i in 0..7 {
            let mut mix = Mix::default();
            [
                &mut mix.engine,
                &mut mix.jet,
                &mut mix.air,
                &mut mix.scrape,
                &mut mix.drag,
                &mut mix.leak,
                &mut mix.spray,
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

    #[test]
    fn aviation_voice_has_four_blade_passes_and_an_independent_spool() {
        let mut mix = Mix::default();
        mix.rotor.add(0.8, -1., false, 30.);
        mix.turbine.add(0.82, 1., false, 720.);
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
        let component = |hz: f32, channel: usize| {
            let (mut x, mut y) = (0., 0.);
            for (i, v) in audio.iter().enumerate() {
                let (s, c) = (std::f32::consts::TAU * hz * i as f32 / RATE as f32).sin_cos();
                x += s * v[channel];
                y += c * v[channel];
            }
            x.hypot(y) * 2. / audio.len() as f32
        };
        assert!(component(120., 0) > 0.1);
        assert!(component(120., 0) > 8. * component(120., 1));
        assert!(component(720., 1) > 0.038);
        assert!(component(720., 1) > 8. * component(720., 0));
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
