//! A normal load resets the struck hull's individual ground timer. Decide
//! rest for the whole contact island after pressure and position corrections.
//! Every member needs a load path down to ground on the same rotating body.
use super::*;

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Link {
    pub(super) member: usize,
    pub(super) group: usize,
}

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
struct Watch {
    link: Link,
    anchor: ground::Parked,
    since: f64,
    last: f64,
    stack: bool,
}

impl Watch {
    fn holds(&self, view: &View<'_>, now: f64) -> bool {
        let (pose, basis) = self.anchor.at(view.body, now);
        now - self.last <= 0.05
            && (view.pos - pose.r).len() < 0.005
            && (view.basis.nose - basis.nose).len() < 0.004
            && (view.basis.right - basis.right).len() < 0.004
    }
}

/// Each sleeping member, including the representative, carries just two
/// indices. The anchored pose already lives on the ship or fragment.
#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
pub(in crate::flight) struct Supports {
    pub(super) sleeping: Vec<Link>,
    watching: Vec<Watch>,
}
reuse_clone!(Supports { sleeping, watching });

impl Supports {
    pub(in crate::flight) fn is_empty(&self) -> bool {
        self.sleeping.is_empty() && self.watching.is_empty()
    }

    pub(super) fn involves(&self, id: usize) -> bool {
        self.sleeping.iter().any(|s| s.member == id)
            || self.watching.iter().any(|w| w.link.member == id)
    }

    pub(super) fn stacking(&self) -> bool {
        self.watching.iter().any(|w| w.stack)
    }
}

impl Flight {
    fn wake_group(&mut self, group: usize) {
        let mut i = 0;
        while i < self.supports.sleeping.len() {
            if self.supports.sleeping[i].group != group {
                i += 1;
                continue;
            }
            let link = self.supports.sleeping.swap_remove(i);
            if let Some(ship) = self.ship_mut(link.member) {
                ship.wake()
            } else {
                self.piece_mut(link.member).wake()
            }
        }
    }

    pub(super) fn remap_supports(&mut self, map: &impl Fn(usize) -> Option<usize>) {
        // Use old indices until the last affected group has been woken.
        while let Some(lost) = self
            .supports
            .sleeping
            .iter()
            .find(|s| map(s.member).is_none())
        {
            self.wake_group(lost.group);
        }
        for link in &mut self.supports.sleeping {
            link.member = map(link.member).unwrap();
            link.group = map(link.group).unwrap();
        }
        self.supports.watching.retain_mut(|w| {
            let (Some(member), Some(group)) = (map(w.link.member), map(w.link.group)) else {
                return false;
            };
            w.link = Link { member, group };
            true
        });
    }

    pub(super) fn wake_dependents(&mut self) {
        self.supports
            .watching
            .retain(|w| self.time - w.last <= 0.05);
        while let Some(s) = self.supports.sleeping.iter().find(|s| {
            !self.ship(s.member).map_or_else(
                || self.piece(s.member).parked(),
                |f| f.ground.stationary().is_some(),
            )
        }) {
            self.wake_group(s.group);
        }
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Node {
    up: Vec3,
    floor: bool,
    bearing: bool,
    wide: bool,
    observed: bool,
    group: usize,
    island: Island,
}

#[derive(Clone, Copy, Default)]
struct Island {
    members: usize,
    grounded: bool,
    unsupported: bool,
    narrow: bool,
    moving: bool,
    pending: bool,
}

impl Island {
    fn can_watch(self) -> bool {
        self.grounded && !self.unsupported
    }
    fn can_park(self) -> bool {
        self.can_watch() && !self.moving && !self.pending
    }
}

impl Flight {
    fn idle_for_support(&self, id: usize) -> bool {
        if let Some(s) = self.ship(id) {
            s.controls_idle() && !s.ground.crush.forming() && s.stress.damage < 1.
        } else {
            self.piece(id).can_park()
        }
    }

    /// Keep a common pose bound through brief rim rocking. Require quiet
    /// velocities at both ends, and restart on drift or a change of group.
    fn rest_observations(&mut self, frames: &[manifold::Frame], nodes: &mut [Node]) {
        let now = self.time;
        let mut i = 0;
        while i < self.supports.watching.len() {
            let watch = &self.supports.watching[i];
            let id = watch.link.member;
            if frames[id].involved {
                let r = nodes[id].group;
                let group = &mut nodes[r].island;
                if !group.can_watch()
                    || watch.link.group != r
                    || !watch.holds(&self.collider(id), now)
                {
                    self.supports.watching.swap_remove(i);
                    continue;
                }
                group.pending |= now - watch.since < ground::rest_interval(!group.narrow);
                self.supports.watching[i].last = now;
                self.supports.watching[i].stack = group.members > 2;
                nodes[id].observed = true;
            }
            i += 1;
        }
        for (id, frame) in frames.iter().enumerate() {
            if !frame.involved || nodes[id].observed {
                continue;
            }
            let r = nodes[id].group;
            let group = &mut nodes[r].island;
            group.pending = true;
            if group.can_watch() && !group.moving {
                let v = self.collider(id);
                let anchor =
                    ground::Parked::new(Arc::new(v.body, now, v.pos, v.vel, None), v.basis);
                self.supports.watching.push(Watch {
                    link: Link {
                        member: id,
                        group: r,
                    },
                    anchor,
                    since: now,
                    last: now,
                    stack: group.members > 2,
                });
            }
        }
        // Decide for every member before changing even one velocity.
        let mut i = 0;
        while i < self.supports.watching.len() {
            let link = self.supports.watching[i].link;
            if frames[link.member].involved && nodes[link.group].island.can_park() {
                self.supports.watching.swap_remove(i);
                self.supports.sleeping.push(link);
                self.park_body(link.member);
            } else {
                i += 1
            }
        }
    }
}

impl Workspace {
    pub(super) fn settle(&mut self, world: &mut Flight, mutual: usize) {
        if !world.supports.sleeping.is_empty() {
            world.wake_dependents();
        }
        if mutual == 0 || self.contacts.len() == mutual {
            return;
        }
        let count = world.body_count();
        // Position correction can reuse the impulse accounting scratch.
        // Rebuild connectivity only here, for islands with ground rows.
        Account::connect(&self.contacts[..mutual], count, &mut self.accounts);
        let nodes = &mut self.rest_nodes;
        nodes.resize(count, Node::default());
        let frames = &self.frames[..count];
        for (i, f) in frames.iter().enumerate() {
            if !f.involved {
                continue;
            }
            let v = world.collider(i);
            let primary = v.body.center(world.time);
            let local = v.pos - primary.r;
            // Connect always elects the lowest index, so the root's
            // accumulator has been initialized before any child uses it.
            let r = Account::root(&mut self.accounts, i);
            nodes[i] = Node {
                group: r,
                up: local.normalized(),
                ..Node::default()
            };
            let group = &mut nodes[r].island;
            group.members += 1;
            if r != i {
                let body = world
                    .ship(r)
                    .map_or_else(|| world.piece(r).body, |ship| ship.body);
                group.unsupported |= v.body != body;
            }
            group.unsupported |=
                v.rest || v.gear.requested() || v.thrust > 0. || !world.idle_for_support(i);
            group.moving |= !ground::quiet(
                v.vel - primary.v - v.body.surface_velocity(local),
                v.spin - v.body.rotation().spin(),
            );
        }
        for pair in self.contacts[mutual..].chunk_by(|x, y| x.ids == y.ids) {
            let b = &mut nodes[pair[0].ids[1]];
            let points = pair.iter().filter(|p| b.up.dot(p.hit.normal) > 0.5).count();
            b.floor = points != 0;
            b.bearing = b.floor;
            b.wide = points >= 3;
        }
        for pair in self.contacts[..mutual].chunk_by(|x, y| x.ids == y.ids) {
            let [a, b] = pair[0].ids;
            // Side contacts connect the island but cannot suspend a hull.
            let up = nodes[a].up;
            let (upper, sign) = if (frames[a].pos - frames[b].pos).dot(up) > 0. {
                (a, -1.)
            } else {
                (b, 1.)
            };
            let footprint = pair
                .iter()
                .filter(|c| c.hit.penetration >= 0. && sign * c.hit.normal.dot(up) > 0.5);
            if footprint.clone().next().is_none() {
                continue;
            }
            let arm = |c: &Constraint| if upper == a { c.hit.arm_a } else { c.hit.arm_b };
            let top = &mut nodes[upper];
            top.bearing = true;
            top.wide |= footprint.clone().count() >= 3
                && footprint.clone().all(|c| {
                    let n = up.cross(arm(c));
                    sign * c.hit.normal.dot(up) > 0.9999
                        && footprint.clone().any(|p| n.dot(arm(p)) < -1e-8)
                });
        }
        for (i, frame) in frames.iter().enumerate() {
            if !frame.involved {
                continue;
            }
            let node = nodes[i];
            let group = &mut nodes[node.group].island;
            group.grounded |= node.floor;
            group.unsupported |= !node.bearing;
            group.narrow |= !node.wide;
        }
        world.rest_observations(frames, nodes);
    }
}
