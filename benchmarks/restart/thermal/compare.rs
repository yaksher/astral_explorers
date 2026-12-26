//! Offline macOS thermal reload experiment. Never linked by the game.
mod abi;
mod build;
mod checks;
mod frame;
mod image;
mod model;
mod resident;

use build::{absorption, compile, probe};
use frame::{FOLLOW, Frame, N};
use image::{Image, rss};
use resident::{Resident, Scene};
use std::{
    env, fs,
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    sync::Arc,
    time::Instant,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn seed() -> Frame {
    Frame {
        generation: 0,
        tick: 0,
        kelvin: std::array::from_fn(|i| 400. + i as f64 * 1.5),
        crossings: [0; N / 64],
    }
}

fn probe_image(file: &Path, generation: u64) -> Result<()> {
    let image = Image::open(file, generation)?;
    let expected = seed().direct(generation, absorption(generation));
    if image.step(&seed())?.bytes() != expected.bytes() {
        return Err("wrong probe result".into());
    }
    Ok(())
}

struct Edit<'a> {
    dir: &'a Path,
    start: Arc<Frame>,
    generation: u64,
    // Compute the direct answers outside both timed paths.
    answers: Vec<Vec<u8>>,
}

impl<'a> Edit<'a> {
    fn new(dir: &'a Path, start: &Arc<Frame>) -> Self {
        let generation = start.generation + 1;
        let mut f = (**start).clone();
        let answers = (0..=FOLLOW)
            .map(|_| {
                f = f.direct(generation, absorption(generation));
                f.bytes()
            })
            .collect();
        Self {
            dir,
            start: start.clone(),
            generation,
            answers,
        }
    }

    fn restart(&self) -> Result<(u128, u128)> {
        let t = Instant::now();
        let worker = compile(self.dir, self.generation, false, "valid")?;
        let built = t.elapsed().as_nanos();
        let mut child = Command::new(worker)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let result = (|| {
            child.stdin.take().unwrap().write_all(&self.start.bytes())?;
            let mut stream = child.stdout.take().unwrap();
            let mut first = 0;
            for (i, expected) in self.answers.iter().enumerate() {
                if Frame::read(&mut stream)?.bytes() != *expected {
                    return Err(format!("restart divergence at frame {i}").into());
                }
                if i == 0 {
                    first = t.elapsed().as_nanos();
                }
            }
            if stream.read(&mut [0])? != 0 {
                return Err("trailing frames".into());
            }
            Ok((built, first))
        })();
        if result.is_err() {
            let _ = child.kill();
        }
        if !child.wait()?.success() {
            return Err("restart failed".into());
        }
        result
    }

    fn prepare(&self, file: &Path) -> Result<Scene> {
        let image = Image::open(file, self.generation)?;
        Ok(Scene::prepare(&self.start, image, &self.answers[0])?)
    }

    fn swap(&self, host: &mut Resident) -> Result<(u128, u128, u128)> {
        let t = Instant::now();
        let file = compile(self.dir, self.generation, true, "valid")?;
        let built = t.elapsed().as_nanos();
        probe(&file, self.generation)?;
        let shadow = self.prepare(&file)?;
        let pause = Instant::now();
        host.publish(shadow)?;
        let paused = pause.elapsed().as_nanos();
        let _lease = host.gate.enter(self.generation)?;
        let mut frame = (*host.scene.frame).clone();
        if frame.bytes() != self.answers[0] {
            return Err("publication divergence".into());
        }
        let first = t.elapsed().as_nanos();
        for (i, expected) in self.answers.iter().enumerate().skip(1) {
            frame = host.scene.image.step(&frame)?;
            if frame.bytes() != *expected {
                return Err(format!("live divergence at frame {i}").into());
            }
        }
        Ok((built, first, paused))
    }
}

fn measure(dir: &Path, host: &mut Resident, pairs: usize, mut state: u64) -> Result<()> {
    let mut order: Vec<_> = (0..pairs).map(|i| i % 2 == 0).collect();
    for i in (1..pairs).rev() {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        order.swap(i, (state >> 32) as usize % (i + 1));
    }
    let initial = rss();
    println!(
        "edit,restart_first,restart_build_ns,restart_ns,swap_build_ns,swap_ns,pause_ns,initial_bytes,resident_bytes,frames,crossings"
    );
    for restart_first in order {
        let edit = Edit::new(dir, &host.scene.frame);
        let ((rb, rt), (sb, st, pause)) = if restart_first {
            (edit.restart()?, edit.swap(host)?)
        } else {
            let swap = edit.swap(host)?;
            (edit.restart()?, swap)
        };
        let crossings: u32 = host
            .scene
            .frame
            .crossings
            .iter()
            .map(|word| word.count_ones())
            .sum();
        println!(
            "{},{},{rb},{rt},{sb},{st},{pause},{initial},{},{},{crossings}",
            edit.generation,
            u8::from(restart_first),
            rss(),
            edit.answers.len()
        );
    }
    Ok(())
}

fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let mode = args
        .next()
        .ok_or("expected --check, --measure or --probe")?;
    let path = args
        .next()
        .ok_or("expected new run directory or probe image")?;
    let path = Path::new(&path);
    if mode == "--probe" {
        let result = probe_image(path, args.next().ok_or("expected generation")?.parse()?);
        image::check_retirement()?;
        return result;
    }
    let (count, order, base) = match mode.as_str() {
        "--check" => (0, 0, 0),
        "--measure" => {
            let count = args.next().unwrap_or_else(|| "100".into()).parse()?;
            if !(2..=1000).contains(&count) || count % 2 != 0 {
                return Err("need an even edit count from 2 to 1000".into());
            }
            let order = args.next().unwrap_or_else(|| "321".into()).parse()?;
            // The coefficient sequence is periodic. A unique multiple
            // gives each binary a new generation with the same physics.
            let base: u64 = args.next().unwrap_or_else(|| "0".into()).parse()?;
            if !base.is_multiple_of(1250) || base > u64::MAX - count as u64 {
                return Err("expected a starting generation divisible by 1250".into());
            }
            (count, order, base)
        }
        _ => return Err("expected --check or --measure".into()),
    };
    fs::create_dir(path)?;
    let dir = path.canonicalize()?;
    let initial = compile(&dir, base, true, "valid")?;
    probe(&initial, base)?;
    let start = Frame {
        generation: base,
        ..seed()
    };
    let mut host = Resident::new(start, Image::open(&initial, base)?);
    let result = if mode == "--check" {
        checks::exercise(&dir, &mut host)
    } else {
        measure(&dir, &mut host, count, order)
    };
    drop(host);
    image::check_retirement()?;
    result
}
