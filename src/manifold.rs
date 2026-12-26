//! Contact history. Recompute geometry and the right hand side every
//! time. The points seed the velocity solve. A handoff identifies one
//! ongoing collision independently of whether the seed is usable.
use super::{Basis, Body, Constraint, Gear, Motion, Vec3, View};

// Store poses alongside the compact velocity rows only during setup.
pub(super) struct Frame {
    pub pos: Vec3,
    basis: Basis,
    body: Body,
    rest: bool,
    pub(super) gear: Gear,
    pub(super) involved: bool,
}

impl Frame {
    pub fn new(view: &View<'_>) -> Self {
        Self {
            pos: view.pos,
            basis: view.basis,
            body: view.body,
            rest: view.rest,
            gear: view.gear,
            involved: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
struct Key {
    body: Body,
    rest: bool,
    gear: Gear,
    inv_mass: f64,
    feature: super::ContactFeature,
    id: usize,
    slot: usize,
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
struct Anchor {
    key: Key,
    // These are hints at body scale. They never determine contact.
    local: [f32; 3],
}
fn packed(v: Vec3) -> [f32; 3] {
    [v.x as f32, v.y as f32, v.z as f32]
}
fn expand([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x.into(), y.into(), z.into())
}

impl Anchor {
    fn at(row: &Constraint, side: usize, frames: &[Frame], motion: &[Motion]) -> Self {
        let id = row.ids[side];
        let frame = &frames[id];
        let arm = if side == 0 {
            row.hit.arm_a
        } else {
            row.hit.arm_b
        };
        Self {
            key: Key {
                id,
                slot: row.slots[side],
                feature: row.features[side],
                body: frame.body,
                gear: frame.gear,
                rest: frame.rest,
                inv_mass: motion[id].inv_mass,
            },
            local: packed(frame.basis.local(arm)),
        }
    }
    fn matches(self, other: Self) -> bool {
        let delta = expand(self.local) - expand(other.local);
        self.key == other.key && delta.dot(delta) < 0.00015_f64.powi(2)
    }
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
struct Point {
    anchors: [Anchor; 2],
    normal: [f32; 3],
    impulse: [f32; 3],
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Handoff {
    pub time: f64,
    pub bodies: [usize; 2],
    pub features: [super::ContactFeature; 2],
}

#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
pub(in crate::flight) struct History {
    points: Vec<Point>,
    time: f64,
    dt: f64,
    pub(super) handoff: Option<Handoff>,
}
reuse_clone!(History {
    points,
    time,
    dt,
    handoff
});

impl History {
    pub fn clear(&mut self) {
        self.handoff = None;
        self.clear_points();
    }

    pub(super) fn clear_points(&mut self) {
        self.points.clear();
    }

    /// Require one-to-one correspondence in deterministic feature order.
    /// Cold start the whole support if an anchor slid or a body changed.
    pub(super) fn seed(
        &self,
        rows: &mut [Constraint],
        frames: &[Frame],
        motion: &mut [Motion],
        time: f64,
        dt: f64,
    ) -> bool {
        if self.points.is_empty()
            || self.points.len() != rows.len()
            || dt <= 0.
            || (time - dt - self.time).abs() > 1e-9
            || (dt - self.dt).abs() > 0.01 * self.dt
        {
            return false;
        }
        for (p, row) in self.points.iter().zip(rows.iter()) {
            if row.before.dot(row.before) > 0.25
                || row.hit.normal.dot(expand(p.normal)) < 0.99999
                || !(0..2).all(|i| p.anchors[i].matches(Anchor::at(row, i, frames, motion)))
            {
                return false;
            }
        }
        for (p, row) in self.points.iter().zip(rows) {
            let impulse = expand(p.impulse) * (dt / self.dt);
            let n = row.hit.normal;
            row.push = n.dot(impulse).max(0.);
            let tangent = impulse - n * n.dot(impulse);
            let cap = row.grip * row.push;
            row.slide = if tangent.dot(tangent) > cap * cap {
                tangent.normalized() * cap
            } else {
                tangent
            };
            row.apply(motion, row.impulse());
        }
        true
    }

    pub(super) fn store(
        &mut self,
        rows: &[Constraint],
        frames: &[Frame],
        motion: &[Motion],
        time: f64,
        dt: f64,
    ) {
        self.clear_points();
        if dt < 1e-6 || rows.iter().any(|r| r.before.dot(r.before) > 0.25) {
            return;
        }
        self.time = time;
        self.dt = dt;
        self.points.extend(rows.iter().map(|r| Point {
            anchors: [0, 1].map(|i| Anchor::at(r, i, frames, motion)),
            normal: packed(r.hit.normal),
            impulse: packed(r.impulse()),
        }));
    }
}
