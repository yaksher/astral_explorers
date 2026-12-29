//! Untimed Metal panel experiment. See README.md for the local predictor contract.
mod band;
mod cases;
mod checks;
mod input;
mod oracle;

use input::Input;
use std::{
    ffi::CString,
    ops::{Add, Mul, Sub},
};

#[derive(Clone, Copy, Debug, Default)]
struct V(f64, f64, f64);

impl Add for V {
    type Output = Self;
    fn add(self, b: Self) -> Self {
        V(self.0 + b.0, self.1 + b.1, self.2 + b.2)
    }
}
impl Sub for V {
    type Output = Self;
    fn sub(self, b: Self) -> Self {
        V(self.0 - b.0, self.1 - b.1, self.2 - b.2)
    }
}
impl Mul<f64> for V {
    type Output = Self;
    fn mul(self, x: f64) -> Self {
        V(self.0 * x, self.1 * x, self.2 * x)
    }
}
impl V {
    fn dot(self, b: Self) -> f64 {
        self.0 * b.0 + self.1 * b.1 + self.2 * b.2
    }
    fn cross(self, b: Self) -> Self {
        V(
            self.1 * b.2 - self.2 * b.1,
            self.2 * b.0 - self.0 * b.2,
            self.0 * b.1 - self.1 * b.0,
        )
    }
    fn len(self) -> f64 {
        self.dot(self).sqrt()
    }
    fn pack(self, w: f64) -> [f32; 4] {
        [self.0, self.1, self.2, w].map(|x| x as f32)
    }
    fn unpack(a: [f32; 4]) -> Self {
        V(a[0].into(), a[1].into(), a[2].into())
    }
}

#[derive(Clone, Copy)]
struct Body {
    x: V,
    v: V,
    mass: f64,
    radius: f64,
}

#[repr(C, align(16))]
struct Query {
    x: [[f32; 4]; 4],
    v: [[f32; 4]; 4],
    window: [f32; 4],
    enabled: u32,
    budget: u32,
    skin: f32,
    query_only: u32,
}
#[derive(Clone, Copy, Default, Debug, PartialEq)]
#[repr(C, align(16))]
struct ResultRow {
    state: [u32; 4],
    event: [f32; 4],
    axis: [f32; 4],
    bary: [f32; 4],
    after: [[f32; 4]; 4],
}

unsafe extern "C" {
    fn metal_panel(
        source: *const std::ffi::c_char,
        queries: *const Query,
        output: *mut ResultRow,
        count: usize,
        input_stride: usize,
        output_stride: usize,
    ) -> bool;
}

const CLEAR: u32 = 1;
const HIT: u32 = 2;
const REFINE: u32 = 3;
const DISABLED: u32 = 4;

struct Case {
    name: String,
    q: Input,
    expected: Option<(u32, u32)>,
}

fn dispatch(queries: &[Query]) -> Vec<ResultRow> {
    let mut rows = vec![ResultRow::default(); queries.len()];
    let source = CString::new(include_str!("panel.metal")).unwrap();
    // The transport checks strides and writes exactly count rows before returning.
    assert!(
        unsafe {
            metal_panel(
                source.as_ptr(),
                queries.as_ptr(),
                rows.as_mut_ptr(),
                rows.len(),
                size_of::<Query>(),
                size_of::<ResultRow>(),
            )
        },
        "Metal execution required"
    );
    rows
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|s| s == "--band") {
        assert!(args.len() <= 2);
        return band::run(args.get(1).map_or("../fixtures/generated", String::as_str));
    }
    let (cases, walls) = cases::suite(&args);
    let queries: Vec<_> = cases.iter().map(|c| c.q.pack()).collect();
    let rows = dispatch(&queries);
    checks::verify(&cases, &rows);
    cases::walls(&walls, &rows);
    if args.len() < 2 {
        let stress = &rows[rows.len() - cases::STRESS..];
        let hits = stress.iter().filter(|r| r.state[0] == HIT).count();
        assert!(stress.iter().all(|r| matches!(r.state[0], CLEAR | HIT)));
        println!(
            "varied sweeps hits={hits} clear={} retained=0",
            stress.len() - hits
        );
    }
}
