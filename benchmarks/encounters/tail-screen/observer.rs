//! Diagnostics for a single clock-free writer. No trial is actually skipped.
use std::{cell::RefCell, sync::{Mutex, atomic::{AtomicBool, Ordering::Relaxed}}};

pub static ENABLED: AtomicBool = AtomicBool::new(false);

#[macro_export]
macro_rules! record {
    ($($args:tt)*) => {
        if $crate::tail::ENABLED.load(std::sync::atomic::Ordering::Relaxed) {
            eprintln!($($args)*);
        }
    };
}

#[derive(Default)]
struct Job {
    slot: Option<usize>,
    // Segments, solve_from calls, touches, wear applications, proposed marks.
    all: [usize; 5],
    end: [usize; 5],
    onset: Option<f64>,
}
thread_local! {
    static CURRENT: RefCell<Job> = RefCell::default();
    static BATCH: RefCell<Option<Vec<String>>> = const { RefCell::new(None) };
}

pub fn slot(i: usize) {
    CURRENT.with_borrow_mut(|j| j.slot = Some(i));
}

pub fn split(terminal: bool, onset: f64, trial: usize, rim: usize) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| crate::record!("SIZE {trial} {rim}"));
    CURRENT.with_borrow_mut(|j| {
        assert!(j.onset.is_none(), "a terminal arm entered a further segment");
        j.onset = terminal.then_some(onset);
    });
    count(0, 1);
}

pub fn count(which: usize, n: usize) {
    CURRENT.with_borrow_mut(|j| {
        j.all[which] += n;
        if j.onset.is_some() {
            j.end[which] += n;
        }
    });
}

pub fn finish(target: f64, actual: f64, onset: f64) {
    let j = CURRENT.take();
    if let Some(before) = j.onset {
        assert_eq!(actual.to_bits(), target.to_bits());
        assert!(onset == before || (before == f64::NEG_INFINITY && onset == target));
    }
    if !ENABLED.load(Relaxed) { return }
    let line = format!("J {} {} {} {} {}",
        j.slot.map_or(-1, |i| i as i32), target.to_bits(), actual.to_bits(),
        j.all.map(|n| n.to_string()).join(" "), j.end.map(|n| n.to_string()).join(" "));
    BATCH.with_borrow_mut(|group| {
        if let Some(lines) = group {
            lines.push(line);
        } else {
            eprintln!("{line}");
        }
    });
}

// Only after the final claim has returned and any stop is posted.
// Record in arrival order, then print after the scope joins.
#[derive(Default)]
pub struct Join(Mutex<Vec<Vec<String>>>);
impl Join {
    pub fn worker(&self, run: impl FnOnce()) {
        assert!(BATCH.replace(Some(Vec::new())).is_none());
        run();
        let result = BATCH.take().unwrap();
        if !result.is_empty() {
            self.0.lock().unwrap().push(result);
        }
    }
    pub fn report(self, newest: bool, n: usize, stop: Option<usize>) {
        let workers = self.0.into_inner().unwrap();
        crate::record!("P {} {n} {} {}", newest as u8, stop.map_or(-1, |i| i as i32), workers.len());
        for worker in workers {
            crate::record!("W {}", worker.len());
            for job in worker {
                eprintln!("{job}");
            }
        }
    }
}
