"""Instrument only a private archive. Leave the stock simulate loop available as control."""
from pathlib import Path
import shutil
import subprocess
import sys

BASE = "525f8ccf0a14e21313cb15b7510b9045006962ab"
MARKERS = "4e203e946ebcf018e05e5b4c9560f16589be9984:benchmarks/encounters/crash-records/markers.rs"
HERE = Path(__file__).resolve().parent


def change(text, old, new):
    if text.count(old) != 1:
        raise ValueError(f"unexpected match count for {old!r}")
    return text.replace(old, new)


def section(text, first, following):
    i = text.index(first)
    return text[i:text.index(following, i)]


def instrument(worker):
    swap = section(worker, "    fn exchange(", "    fn ready(")
    swap = change(swap, "fn exchange(", "fn observed_exchange(")
    swap = change(swap, "-> Box<T>", "-> (Box<T>, bool)")
    stock = "unsafe { Box::from_raw(previous.map_addr(|a| a & !READY)) }"
    swap = change(swap, stock, f"({stock}, previous.addr() & READY != 0)")

    start = section(worker, "    pub fn try_start(", "    pub fn send(")
    start = change(start, "pub fn try_start(initial: &S::View, world: S)",
                   """pub(super) fn bench_start(initial: &super::Run, world: super::Session,
                   traced: bool, result: mpsc::Sender<drift::ResultLog>)""")
    start = change(start, "move || simulate(&mut *world, receive, &out, back)", """move || {
                let mut log = drift::ResultLog::new();
                if traced {
                    observed(&mut *world, receive, &out, back, &mut log);
                } else {
                    simulate(&mut *world, receive, &out, back);
                }
                log.digest = drift::digest(&world.run().sim);
                result.send(log).unwrap();
            }""")

    body = section(worker, "fn simulate<S:", "#[cfg(test)]")
    body = change(body, "fn simulate<S: Simulation>", "fn observed<S: Simulation<View = super::Run>>")
    body = change(body, "    mut back: Box<S::View>,",
                  "    mut back: Box<S::View>,\n    log: &mut drift::ResultLog,")
    body = change(body, "world.command(command);",
                  "log.commands.push(Instant::now());\n                world.command(command);")
    body = change(body, "let mut completed = None;", """let mut completed = None;
        let mut start = None;
        let mut finish = None;""")
    body = change(body, "let lag = Instant::now().saturating_duration_since(due);", """let begin = Instant::now();
            start = Some(begin);
            let lag = begin.saturating_duration_since(due);""")
    body = change(body, "completed = Some((lag, world.tick()));", """completed = Some((lag, world.tick()));
            finish = Some(Instant::now());""")
    body = change(body, """world.publish(&mut back);
        back = out.exchange(back, true);""", """let publish = Instant::now();
        world.publish(&mut back);
        let steps = back.timing.steps;
        let sim = back.sim.time;
        let hits = back.sim.collision_count;
        let exchange = Instant::now();
        let overwritten;
        (back, overwritten) = out.observed_exchange(back, true);
        let published = Instant::now();
        let old_tick = tick;""")
    body = change(body, """(epoch, tick) = after_tick(epoch, tick, lag, Instant::now(), stop);
        }""", """(epoch, tick) = after_tick(epoch, tick, lag, published, stop);
        }
        log.writes.push(drift::Write {
            steps, sim, hits: hits as u64, due, start, finish, publish, exchange, published,
            stop: completed.is_some_and(|(_, stop)| stop),
            epoch, old_tick, tick, overwritten, commands: log.commands.len(),
        });""")
    return worker + """
use super::drift;
impl<T: Send> Mailbox<T> {
""" + swap + """
}
// Drive both real swap paths without any timing. Check command-only
// generations, unread overwrites and repeated reads in isolation.
pub(super) fn check_route(initial: &super::Run, traced: bool)
    -> impl FnMut(&super::Session, bool) + use<> {
    let out = Mailbox::new(Box::new(initial.clone()));
    let mut back = Some(Box::new(initial.clone()));
    let mut view = Visible::new(initial.clone());
    let mut pending = false;
    move |session, consume| {
        let mut frame = back.take().unwrap();
        Simulation::publish(session, &mut frame);
        back = Some(if traced {
            let (next, overwritten) = out.observed_exchange(frame, true);
            assert_eq!(overwritten, pending);
            next
        } else {
            out.exchange(frame, true)
        });
        pending = !consume;
        if consume {
            assert!(view.refresh(&out));
            assert!(!view.refresh(&out));
            assert_eq!(view.timing.steps, session.run().timing.steps);
            assert_eq!(view.sim.time, session.run().sim.time);
            assert_eq!(view.sim.events(), session.run().sim.events());
            assert_eq!(bincode::serialize(&*view).unwrap(),
                       bincode::serialize(session.run()).unwrap());
        }
    }
}

impl Worker<super::Session> {
""" + start + """
    pub(super) fn bench_finish(mut self) {
        self.mailbox.retired.store(true, Ordering::Relaxed);
        self.send(super::Writer::Control(super::Command::ResumeNode));
        self.join();
    }
}
""" + body


def prepare(out):
    out.mkdir()
    with subprocess.Popen(["git", "archive", BASE, "Cargo.toml", "Cargo.lock", "build.rs",
                           "src", "examples", "tests", "native"], stdout=subprocess.PIPE) as proc:
        subprocess.run(["tar", "-x", "-C", out], stdin=proc.stdout, check=True)
        if proc.wait():
            raise RuntimeError("archive failed")
    subprocess.run(["git", "diff", "--quiet", BASE, "--", "content"], check=True)
    (out / "content").symlink_to(Path("content").resolve(), target_is_directory=True)
    src = out / "src"
    worker = src / "physics_worker.rs"
    worker.write_text(instrument(worker.read_text()))
    main = src / "main.rs"
    main.write_text(change(main.read_text(), "fn main() -> Result<(), &'static str> {",
                           "fn main() { mission::drift::run(); }\n#[allow(dead_code)]\n"
                           "fn unused_main() -> Result<(), &'static str> {"))
    mission = src / "mission.rs"
    code = change(mission.read_text(), "        self.run().running()\n    }",
                  "        self.run().timing.steps < drift::case().1 && self.run().running()\n    }")
    code = change(code, "        let stop = self.tick();", "        let stop = drift::step(self);")
    code = change(code, """if !worker.refresh(&mut self.run) {
                return;
            }""", """let hit = worker.refresh(&mut self.run);
            drift::read(hit);
            if !hit { return; }""")
    mission.write_text(code + '\n#[path = "writer_drift.rs"]\npub(crate) mod drift;\n')
    shutil.copyfile(HERE / "writer.rs", src / "writer_drift.rs")
    example = out / "examples" / "saturn_crash.rs"
    code = change(example.read_text(), "fn digest(", "pub(super) fn digest(")
    code = change(code, "fn parked(", "pub(super) fn parked(")
    (out / "examples" / "common" / "markers.rs").write_bytes(
        subprocess.check_output(["git", "show", MARKERS]))
    example.write_text(code + '\n#[path = "common/markers.rs"]\npub(super) mod markers;\n')


if __name__ == "__main__":
    prepare(Path(sys.argv[1]).resolve())
