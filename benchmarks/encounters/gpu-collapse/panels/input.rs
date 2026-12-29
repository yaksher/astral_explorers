use super::{Body, Query, V};
use std::{collections::HashMap, fs};

#[derive(Clone, Copy)]
pub struct Input {
    pub bodies: [Body; 4],
    pub bonds: [usize; 3],
    pub duration: f64,
    pub cuts: [f64; 3],
    pub skin: f64,
    pub enabled: bool,
    pub budget: u32,
}

impl Input {
    pub fn end(self) -> f64 {
        if !self.enabled {
            return 0.;
        }
        self.cuts.into_iter().fold(self.duration, f64::min)
    }

    pub fn cut(&mut self, bond: usize, t: f64) {
        for i in 0..3 {
            if self.bonds[i] == bond {
                self.cuts[i] = self.cuts[i].min(t);
            }
        }
    }

    pub fn pack(self) -> Query {
        let origin = self.bodies[0].x;
        Query {
            x: self.bodies.map(|n| (n.x - origin).pack(n.radius)),
            v: self.bodies.map(|n| n.v.pack(n.mass)),
            window: [self.duration, self.cuts[0], self.cuts[1], self.cuts[2]].map(|x| x as f32),
            enabled: u32::from(self.enabled),
            budget: self.budget,
            skin: self.skin as f32,
            query_only: 0,
        }
    }
}

fn records(text: &str) -> impl Iterator<Item = Vec<&str>> {
    text.lines()
        .map(|s| {
            s.split('#')
                .next()
                .unwrap()
                .split_whitespace()
                .collect::<Vec<_>>()
        })
        .filter(|r| !r.is_empty())
}

fn number(s: &str) -> f64 {
    let x = s.parse::<f64>().unwrap();
    assert!(x.is_finite() && x.abs() <= 1e6);
    x
}

fn id(s: &str) -> usize {
    s.parse().unwrap()
}

fn pair(a: usize, b: usize) -> (usize, usize) {
    assert_ne!(a, b);
    (a.min(b), a.max(b))
}

// A single affine predictor interval. Stiffness and strain belong to the bond
// solver. This query reads topology and externally supplied tear times only.
pub fn scene(scene: &str) -> (Vec<Body>, HashMap<(usize, usize), usize>) {
    let source = fs::read_to_string(scene).unwrap();
    let mut rows = records(&source);
    let header = rows.next().unwrap();
    assert!(matches!(&header[..], ["scene","1","0",g] if number(g) == 0.));
    let mut nodes = Vec::new();
    let mut bonds = HashMap::new();
    for row in rows {
        match &row[..] {
            ["node", i, _craft, _part, x, y, z, vx, vy, vz, mass, radius] => {
                assert_eq!(id(i), nodes.len());
                let body = Body {
                    x: V(number(x), number(y), number(z)),
                    v: V(number(vx), number(vy), number(vz)),
                    mass: number(mass),
                    radius: number(radius),
                };
                assert!(body.mass >= 1e-6 && body.radius > 0.);
                nodes.push(body);
            }
            ["bond", i, a, b, _, _, _, _, _] => {
                assert_eq!(id(i), bonds.len());
                assert!(id(a) < nodes.len() && id(b) < nodes.len());
                assert!(bonds.insert(pair(id(a), id(b)), id(i)).is_none());
            }
            _ => panic!("unexpected scene record {row:?}"),
        }
    }
    (nodes, bonds)
}

pub fn read(path: &str, panel: &str) -> (Vec<Input>, f64, f64) {
    let (nodes, bonds) = scene(path);
    let mut projectile = None;
    let mut faces = Vec::new();
    let mut duration = 0.010;
    let mut enabled = true;
    let mut cuts = vec![1.; bonds.len()];
    for row in records(&fs::read_to_string(panel).unwrap()) {
        match &row[..] {
            ["projectile", p] => assert!(projectile.replace(id(p)).is_none()),
            ["face", a, b, c] => faces.push([id(a), id(b), id(c)]),
            ["duration", t] => duration = number(t),
            ["cut", i, t] => {
                let time = number(t);
                assert!((0. ..=1.).contains(&time));
                cuts[id(i)] = f64::min(cuts[id(i)], time);
            }
            ["disabled"] => enabled = false,
            _ => panic!("unexpected panel record {row:?}"),
        }
    }
    assert!((1e-7..=1.).contains(&duration));
    let p = projectile.unwrap();
    assert!(!faces.is_empty());
    let (gap, bead_time) = super::oracle::beads(nodes[p], &nodes, p, duration);
    let queries = faces
        .into_iter()
        .map(|[a, b, c]| {
            for i in [a, b, c] {
                assert!(
                    !bonds.contains_key(&pair(p, i)),
                    "projectile bonded to panel"
                );
            }
            let edges = [pair(a, b), pair(b, c), pair(c, a)].map(|key| bonds[&key]);
            Input {
                bodies: [p, a, b, c].map(|i| nodes[i]),
                bonds: edges,
                duration,
                cuts: edges.map(|i| cuts[i]),
                enabled,
                skin: 0.,
                budget: 256,
            }
        })
        .collect();
    (queries, gap, bead_time)
}
