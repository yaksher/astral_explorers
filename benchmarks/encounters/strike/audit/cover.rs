//! Interval subdivision on both circular faces and the tapered side.
//! Tests a *sufficient* bound for every point in a displacement ball.
//! Never subtract an unverified motion estimate from a measured overlap.
use super::{Body, Field, Shape, TAU, Vec3, number, vec};
use astral_explorers::terrain::Terrain;
use std::{
    collections::BTreeMap,
    io::{self, BufRead},
};

#[derive(Clone, Copy)]
struct Cell {
    side: bool,
    end: f64,
    u: f64,
    du: f64,
    angle: f64,
    da: f64,
}
impl Cell {
    // u is radial fraction on a cap, axial fraction on the side.
    fn center(self, s: &Shape) -> Vec3 {
        let (y, x) = self.angle.sin_cos();
        if self.side {
            s.point(self.u, 1., y, x)
        } else {
            s.point(self.end, self.u, y, x)
        }
    }
    fn radii(self, s: &Shape) -> (f64, f64) {
        let (r, dr, dz) = if self.side {
            (
                s.b + self.u * (s.t - s.b),
                self.du * (s.t - s.b).abs(),
                self.du * s.l,
            )
        } else {
            let radius = if self.end == 0. { s.b } else { s.t };
            (self.u * radius, self.du * radius, 0.)
        };
        // At most dr in radius, dz in height. The squared chord
        // contribution is 4 r r' sin²(delta_angle / 2).
        (
            dz.hypot(dr),
            2. * (r * (r + dr)).sqrt() * (self.da * 0.5).sin(),
        )
    }
    fn divide(self, along: bool, sign: f64) -> Self {
        if along {
            Self {
                du: self.du * 0.5,
                u: self.u + sign * self.du * 0.5,
                ..self
            }
        } else {
            Self {
                da: self.da * 0.5,
                angle: self.angle + sign * self.da * 0.5,
                ..self
            }
        }
    }
}

fn cover(field: &Field, s: &Shape, motion: f64, threshold: f64) -> (usize, f64, Option<f64>) {
    // One added metre/metre per edit bounds the stock profiles. Confirm
    // again for a different profile before interpreting a reported floor.
    let slope = if field.body == Body::Earth { 10. } else { 50. } + field.bed.revision() as f64;
    let mut stack = Vec::new();
    for face in 0..3 {
        stack.push(Cell {
            side: face == 2,
            end: face as f64,
            u: 0.5,
            du: 0.5,
            angle: 0.,
            da: TAU / 2.,
        });
    }
    let (mut count, mut min, mut floor) = (0, f64::INFINITY, f64::INFINITY);
    while let Some(cell) = stack.pop() {
        count += 1;
        let p = cell.center(s);
        let r = (field.origin + p).len();
        let (along, across) = cell.radii(s);
        let d = motion + along.hypot(across) + 1e-7;
        let gap = field.gap(p);
        min = min.min(gap);
        if count > 3_000_000 || d >= r || gap <= threshold {
            return (count, min, None);
        }
        let low = gap - d - slope * field.body.radius() * (d / r).asin() - 1e-7;
        if low > threshold {
            floor = floor.min(low);
        } else if along.max(across) < 1e-7 {
            return (count, min, None);
        } else {
            for sign in [-1., 1.] {
                stack.push(cell.divide(along > across, sign));
            }
        }
    }
    (count, min, Some(floor))
}

pub(super) fn run(body: Body, origin: Vec3, beds: &BTreeMap<usize, Terrain>) {
    for line in io::stdin().lock().lines() {
        let line = line.unwrap();
        let p: Vec<_> = line.split_whitespace().collect();
        let bed = &beds[&p[0].parse::<usize>().unwrap()];
        let field = Field {
            body,
            origin,
            bed,
            time: number(p[1]),
        };
        let s = Shape::new(
            vec(&p, 2),
            vec(&p, 5),
            number(p[8]),
            number(p[9]),
            number(p[10]),
        );
        let reach = number(p[11]);
        assert!(reach >= 0.);
        let (count, gap, lower) = cover(&field, &s, reach, number(p[12]));
        println!(
            "{} {} {}",
            count,
            gap,
            lower.map_or("unknown".to_owned(), |v| v.to_string())
        );
    }
}
