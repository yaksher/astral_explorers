//! Fixed-input frame profiles. A serial control tick and a real display
//! snapshot are charged to every measured drawable. Collect timings in memory
//! and write the trace only after the last Metal submission.
use super::{Game, Mission, Screen, View, platform, thread_clock::thread_ns};
use astral_explorers::{
    flight::{Body, Status},
    recording::Playback,
};
use std::{
    fs::File,
    io::{self, BufWriter, Write},
    path::Path,
    time::Instant,
};

// Keep negative frame numbers for the host's unmeasured warmup.
const WARMUP: usize = 30;
struct Step {
    tick: u32,
    seconds: f64,
    body: Body,
    status: Status,
    stages: usize,
    thrust: bool,
    parts: usize,
    debris: usize,
    revision: u64,
    contacts: u64,
    starts: usize,
    step_ns: u64,
    cpu_ns: u64,
}

// Before frame zero run up to thirty actual ticks. For an early
// contact, fill the remaining warmup with the initial view.
fn warmup(start: u32) -> (u32, usize) {
    (
        start.saturating_sub(WARMUP as u32),
        WARMUP.saturating_sub(start as usize),
    )
}

fn publish(
    m: &mut Mission,
    player: &mut Playback<'_>,
    advance: bool,
) -> Result<Step, &'static str> {
    let begin = Instant::now();
    let cpu = thread_ns();
    if advance && !player.advance().map_err(|_| "Invalid control sequence")? {
        return Err("End of recording during frame profile");
    }
    m.publish_replay(player.run());
    let cpu_ns = thread_ns() - cpu;
    let step_ns = begin.elapsed().as_nanos() as u64;
    let f = &player.run().sim;
    Ok(Step {
        tick: player.tick(),
        seconds: f.time,
        body: f.body,
        status: f.status,
        stages: f.stages().len(),
        thrust: f.under_thrust(),
        parts: f.display_group().instances.len(),
        debris: f.debris().len(),
        revision: f.topology_revision(),
        contacts: f.collision_count,
        starts: f.collision_starts().len(),
        step_ns,
        cpu_ns,
    })
}

fn trace(writer: impl Write, steps: &[Step]) -> io::Result<()> {
    let mut out = BufWriter::new(writer);
    writeln!(
        out,
        "frame,tick,seconds,body,status,stages,thrust,parts,debris,revision,contacts,starts,step_ns,step_cpu_ns"
    )?;
    for (index, s) in steps.iter().enumerate() {
        writeln!(
            out,
            "{},{},{:.17},{:?},{:?},{},{},{},{},{},{},{},{},{}",
            index as i32 - WARMUP as i32,
            s.tick,
            s.seconds,
            s.body,
            s.status,
            s.stages,
            s.thrust,
            s.parts,
            s.debris,
            s.revision,
            s.contacts,
            s.starts,
            s.step_ns,
            s.cpu_ns
        )?;
    }
    out.flush()
}

pub(super) fn capture(
    mut game: Game,
    png: &str,
    mut args: impl Iterator<Item = String>,
) -> Result<(), &'static str> {
    let file = args.next().ok_or("Missing recording file")?;
    let start = args
        .next()
        .and_then(|s| s.parse::<u32>().ok())
        .ok_or("Expected starting tick")?;
    let sidecar = args.next().ok_or("Missing timeline CSV path")?;
    let view = match (args.next().as_deref(), args.next()) {
        (None, None) => View::Pilot,
        (Some("--map"), None) => View::Map,
        _ => return Err("Expected timeline FILE TICK TRACE.csv [--map]"),
    };
    if std::env::var("ASTRAL_EXPLORERS_PRESENT").as_deref() == Ok("uncapped") {
        return Err("A fixed timeline needs offscreen or paced presentation");
    }
    platform::protect_capture_input(Path::new(&file), png)?;
    platform::protect_capture_input(Path::new(&sidecar), png)?;
    if Path::new(&sidecar).exists() {
        return Err("Choose a new timeline file");
    }
    let count = std::env::var("ASTRAL_EXPLORERS_PROFILE")
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .filter(|n| (1..=36_000).contains(n))
        .ok_or("Set ASTRAL_EXPLORERS_PROFILE to 1..36000 measured frames")?
        + WARMUP;
    let tape = Mission::read_recording(Path::new(&file))?;
    if tape.ticks().saturating_sub(start) < (count - WARMUP) as u32 {
        return Err("Recording must cover all measured frames");
    }
    let (first, held) = warmup(start);
    let (mut m, mut player) = Mission::replay_at(&tape, first)?;
    m.view = view;
    game.screen = Screen::Flight(Box::new(m));
    let mut steps = Vec::with_capacity(count);
    let mut failure = None;
    if !platform::screenshot(png, 1440, 900, |input, frame| {
        if failure.is_none() {
            match publish(game.mission(), &mut player, steps.len() >= held) {
                Ok(step) => steps.push(step),
                Err(error) => failure = Some(error),
            }
        }
        game.render(input, frame);
    }) {
        return Err("Failed to profile flight");
    }
    if let Some(error) = failure {
        return Err(error);
    }
    if steps.len() != count {
        return Err("Incomplete flight profile");
    }
    let out = File::create_new(sidecar).map_err(|_| "Could not create a new timeline file")?;
    trace(out, &steps).map_err(|_| "Failed to write timeline")
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::recording::Recording;

    #[test]
    fn t09_timeline_charges_one_recorded_step_per_frame_even_across_contact() {
        let tape = Recording::decode(include_bytes!("../benchmarks/mission/impact.kmr")).unwrap();
        let mut reference = tape.playback().unwrap();
        let (first, held) = warmup(0);
        assert_eq!(held, WARMUP);
        assert_eq!(warmup(17), (0, 13));
        assert_eq!(warmup(31), (1, 0));
        let (m, mut replay) = Mission::replay_at(&tape, first).unwrap();
        let mut game = Game {
            screen: Screen::Flight(Box::new(m)),
            ..Default::default()
        };
        let mut frame = platform::Frame::default();
        let mut rows = Vec::new();
        for _ in 0..held {
            let s = publish(game.mission(), &mut replay, false).unwrap();
            assert_eq!(s.tick, 0);
            rows.push(s);
        }
        while reference.advance().unwrap() {
            let s = publish(game.mission(), &mut replay, true).unwrap();
            let mut input = platform::test_input();
            input.dt = if s.tick.is_multiple_of(2) { 0.1 } else { 0. };
            game.render(&input, &mut frame);
            let f = &reference.run().sim;
            let visible = &game.mission().run.sim;
            assert_eq!(visible.sample(), f.sample());
            assert_eq!(visible.direction(), f.direction());
            assert_eq!(s.tick, reference.tick());
            assert_eq!(s.starts, f.collision_starts().len());
            assert_eq!(s.contacts, f.collision_count);
            assert_eq!(s.thrust, f.under_thrust());
            assert_eq!(visible.last_collision, f.last_collision);
            rows.push(s);
        }
        assert!(rows.iter().any(|s| s.starts > 0));
        assert!(publish(game.mission(), &mut replay, true).is_err());
        let mut csv = Vec::new();
        trace(&mut csv, &rows).unwrap();
        let text = String::from_utf8(csv).unwrap();
        assert_eq!(text.lines().count(), 1 + rows.len());
        assert!(text.lines().nth(1).unwrap().starts_with("-30,0,"));
        assert!(text.lines().nth(31).unwrap().starts_with("0,1,"));
    }
}
