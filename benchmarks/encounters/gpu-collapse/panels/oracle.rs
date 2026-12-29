//! Independent binary64 reference. Enumerate the offset surfaces of the
//! face, three infinite lines and three points, then check finite membership.
use super::{Body, Input, V};

// Isolate roots on [0,1] by the derivative's monotone intervals, retaining
// critical points as possible even roots. Final acceptance uses SI distances.
fn roots(p: &[f64]) -> Vec<f64> {
    if p.len() < 2 {
        return Vec::new();
    }
    let derivative: Vec<_> = (1..p.len()).map(|i| p[i] * i as f64).collect();
    let eval = |x: f64| p.iter().rev().fold(0., |y, &c| y * x + c);
    let tolerance = 1e-13 * p.iter().map(|x| x.abs()).sum::<f64>();
    let mut extrema = roots(&derivative);
    extrema.insert(0, 0.);
    extrema.push(1.);
    let mut out = Vec::new();
    for interval in extrema.windows(2) {
        let (mut l, mut h) = (interval[0], interval[1]);
        let f = eval(l);
        if f.abs() <= tolerance {
            out.push(l);
        }
        if f * eval(h) < 0. {
            for _ in 0..54 {
                let m = (l + h) * 0.5;
                if f * eval(m) > 0. { l = m } else { h = m }
            }
            out.push(h);
        }
    }
    if eval(1.).abs() <= tolerance {
        out.push(1.);
    }
    out
}

// Polynomial coefficients in ascending order.
fn product<T: Copy, U: Default + Clone + std::ops::Add<Output = U>>(
    a: &[T],
    b: &[T],
    mul: impl Fn(T, T) -> U,
) -> Vec<U> {
    let mut p = vec![U::default(); a.len() + b.len() - 1];
    for (i, &x) in a.iter().enumerate() {
        for (j, &y) in b.iter().enumerate() {
            p[i + j] = p[i + j].clone() + mul(x, y);
        }
    }
    p
}

fn squared(x: &[V]) -> Vec<f64> {
    product(x, x, V::dot)
}

pub fn projection(q: Input, t: f64) -> ([f64; 3], V) {
    let [p, a, b, c] = q.bodies.map(|n| n.x + n.v * t);
    let (ab, ac) = (b - a, c - a);
    let (u, v, w) = (ab.dot(ab), ab.dot(ac), ac.dot(ac));
    let (r, s) = ((p - a).dot(ab), (p - a).dot(ac));
    let det = u * w - v * v;
    let y = (w * r - v * s) / det;
    let z = (u * s - v * r) / det;
    let mut best = ([1., 0., 0.], p - a);
    if det > 0. && y >= 0. && z >= 0. && y + z <= 1. {
        best = ([1. - y - z, y, z], p - a - ab * y - ac * z);
    }
    let vertices = [a, b, c];
    for i in 0..3 {
        let j = (i + 1) % 3;
        let d = vertices[j] - vertices[i];
        if d.len() == 0. {
            continue;
        }
        let l = ((p - vertices[i]).dot(d) / d.dot(d)).clamp(0., 1.);
        let gap = p - vertices[i] - d * l;
        if gap.len() < best.1.len() {
            let mut b = [0.; 3];
            b[i] = 1. - l;
            b[j] = l;
            best = (b, gap);
        }
    }
    best
}

pub fn contact(q: Input) -> Option<f64> {
    let end = q.end();
    if end == 0. {
        return None;
    }
    let [p, a, b, c] = q.bodies;
    let radius = p.radius + q.skin;
    if projection(q, 0.).1.len() <= radius {
        return Some(0.);
    }
    let d = [a, b, c].map(|a| [a.x - p.x, (a.v - p.v) * end]);
    let mut times = Vec::new();
    let mut add = |mut lhs: Vec<f64>, rhs: Vec<f64>| {
        for (l, r) in lhs.iter_mut().zip(rhs) {
            *l -= radius * radius * r;
        }
        times.extend(roots(&lhs));
    };
    let side = |i: usize, j: usize| [d[j][0] - d[i][0], d[j][1] - d[i][1]];
    for i in 0..3 {
        add(squared(&d[i]), vec![1.]);
        let e = side(i, (i + 1) % 3);
        add(squared(&product(&d[i], &e, V::cross)), squared(&e));
    }
    let normal = product(&side(0, 1), &side(0, 2), V::cross);
    let plane = product(&normal, &d[0], V::dot);
    add(product(&plane, &plane, |a, b| a * b), squared(&normal));
    times.sort_by(f64::total_cmp);
    times
        .into_iter()
        .map(|x| x * end)
        .find(|&t| t < end && (projection(q, t).1.len() - radius).abs() < 1e-8)
}

// Continuous sphere/sphere control for *every* candidate node, no sampling.
pub fn beads(p: Body, nodes: &[Body], skip: usize, end: f64) -> (f64, f64) {
    let mut gap = f64::INFINITY;
    let mut first = f64::INFINITY;
    for (i, b) in nodes.iter().enumerate() {
        if i == skip {
            continue;
        }
        let r = p.radius + b.radius;
        let d = p.x - b.x;
        let v = p.v - b.v;
        let v2 = v.dot(v);
        let t = if v2 == 0. { 0. } else { -v.dot(d) / v2 };
        gap = gap.min((d + v * t.clamp(0., end)).len() - r);
        let min = (d + v * t).len();
        if d.len() <= r {
            first = 0.
        } else if t > 0. && min <= r {
            let entry = t - ((r * r - min * min) / v2).sqrt();
            if entry <= end {
                first = first.min(entry);
            }
        }
    }
    (gap, first)
}
