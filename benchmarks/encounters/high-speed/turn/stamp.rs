// Trial-local observer in a disposable source copy only.
use super::*;
use std::cell::Cell;

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Stamp {
    pub start: f64,
    pub end: f64,
    pub request: f64,
    pub limit: f64,
    pub omega: f64,
    pub turn: bool,
    pub near: bool,
    pub retry: u8,
    pub search: u32,
    pub a: f64,
    pub b: f64,
    pub ground: bool,
    pub singleton: bool,
}

thread_local! { static STAMP: Cell<Stamp> = Cell::default(); }

pub(super) fn start(t: f64, request: f64) {
    STAMP.set(Stamp {
        start: t,
        request,
        ..Stamp::default()
    });
}

pub(super) fn edit(f: impl FnOnce(&mut Stamp)) {
    let mut s = STAMP.get();
    f(&mut s);
    STAMP.set(s);
}

pub(super) fn record(log: &mut Vec<Stamp>, t: f64, one: bool) {
    let mut s = STAMP.get();
    assert_eq!(s.end, t);
    s.singleton = one;
    log.push(s);
}

impl Flight {
    pub fn turn_dump(&mut self, tick: usize) {
        let print = |kind, j: usize, log: &mut Vec<Stamp>| {
            for s in log.drain(..) {
                eprintln!(
                    "{tick},{kind},{j},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                    s.start,
                    s.end,
                    s.request,
                    s.limit,
                    s.omega,
                    s.turn as u8,
                    s.near as u8,
                    s.retry,
                    s.search,
                    s.a,
                    s.b,
                    s.ground as u8,
                    s.singleton as u8
                );
            }
        };
        print("pilot", 0, &mut self.turn);
        for (i, f) in self.companions.iter_mut().enumerate() {
            print("pilot", i + 1, &mut f.turn);
        }
        for (i, d) in self.debris.iter_mut().enumerate() {
            print("debris", i, &mut d.turn);
        }
    }
}
