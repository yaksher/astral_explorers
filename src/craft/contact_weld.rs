//! Additional load paths at a physical contact, including the primary
//! fitting. The craft stores only the two slot IDs. Rebuild the socket
//! from the same transformed solids used to qualify the placement.
use super::{Craft, Instance, Pair, Panels, WeldSite, vec};
use crate::craft::{Part, Slots, WingControl, clearance::Solid};
use crate::flight::Vec3;

fn rigid(v: Instance) -> bool {
    let p = v.part;
    !(p.separator()
        || p.rail()
        || p.robotic()
        || p.deployable_gear()
        || p.chute()
        || p.leaves() > 1
        || p == Part::Fairing
        || v.wing.is_some_and(|w| w.control == WingControl::Movable))
}

fn moving(v: Instance, point: Vec3) -> bool {
    v.wing.is_some_and(|w| {
        let d = point - vec(v.center());
        w.moving_skin(
            d.dot(vec(v.direction([0., 1., 0.]))),
            d.dot(vec(v.direction([0., 0., 1.]))),
        )
    })
}

struct Body {
    solid: Solid,
    bounds: [[f64; 2]; 3],
}

pub(super) struct Contacts<'a> {
    parts: &'a [Instance],
    bodies: Vec<Option<Body>>,
    sections: Vec<usize>,
    walls: Panels,
}

impl<'a> Contacts<'a> {
    pub(super) fn new(c: &Craft, parts: &'a [Instance]) -> Self {
        let bodies = parts
            .iter()
            .map(|&v| {
                rigid(v).then(|| {
                    let solid = Solid::fixed(v);
                    Body {
                        bounds: solid.bounds(),
                        solid,
                    }
                })
            })
            .collect();
        Self {
            parts,
            bodies,
            sections: c.sections(parts.len()),
            walls: Panels::new(c, parts),
        }
    }

    pub(super) fn site(&self, pair: Pair) -> Option<WeldSite> {
        let [a, b] = pair;
        if a >= b || b >= self.bodies.len() {
            return None;
        }
        let blocked = self.sections[a] != self.sections[b];
        // Keep the extended straight seam and its measured bearing area
        // when two parallel tank walls coincide.
        if let Some(mut wall) = self.walls.seam(pair) {
            wall.blocked |= blocked;
            return Some(wall);
        }
        let left = self.bodies[a].as_ref()?;
        let right = self.bodies[b].as_ref()?;
        if left
            .bounds
            .iter()
            .zip(right.bounds)
            .any(|(x, y)| x[1] + Solid::BEAD < y[0] || y[1] + Solid::BEAD < x[0])
        {
            return None;
        }
        let (socket, normal) = left.solid.contact(&right.solid)?;
        let (u, v) = (self.parts[a], self.parts[b]);
        if moving(u, socket) || moving(v, socket) {
            return None;
        }
        // The smaller material section sets a finite bearing and therefore
        // the yield force and bending stiffness in the structural solver.
        let bearing = |p: Instance| {
            let short = p.height().min(p.width()).min(p.wall_depth());
            0.4 * f64::from((short * p.width()).sqrt().min(p.width()))
        };
        Some(WeldSite {
            slots: pair,
            socket,
            normal,
            radius: bearing(u).min(bearing(v)).clamp(0.04, 0.8),
            installed: false,
            blocked,
        })
    }

    fn scan(&self, accepts: impl Fn(Pair) -> bool) -> Vec<WeldSite> {
        let mut spans: Vec<_> = self
            .bodies
            .iter()
            .enumerate()
            .filter_map(|(i, b)| {
                let [low, high] = b.as_ref()?.bounds[1];
                Some((low, high, i))
            })
            .collect();
        spans.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let mut sites = Vec::new();
        for (k, &(_, end, a)) in spans.iter().enumerate() {
            for &(start, _, b) in &spans[k + 1..] {
                if start > end + Solid::BEAD {
                    break;
                }
                let pair = [a.min(b), a.max(b)];
                if accepts(pair)
                    && let Some(site) = self.site(pair)
                {
                    sites.push(site);
                }
            }
        }
        sites.sort_unstable_by_key(|s| s.slots);
        sites
    }
}

impl Craft {
    /// Find all structural contacts, including unselected seams on a craft
    /// loaded from disk. Scanning alone never changes a saved selection.
    pub fn contact_sites(&self) -> Vec<WeldSite> {
        let parts = self.layout();
        let mut sites = Contacts::new(self, &parts).scan(|_| true);
        for site in &mut sites {
            site.installed = self.welds.binary_search(&site.slots).is_ok();
        }
        sites
    }

    fn add_contacts(&mut self, parts: &[Instance], include: impl Fn(Pair) -> bool) -> usize {
        let seams = Contacts::new(self, parts)
            .scan(|pair| self.welds.binary_search(&pair).is_err() && include(pair));
        let before = self.welds.len();
        self.welds
            .extend(seams.into_iter().filter(|s| !s.blocked).map(|s| s.slots));
        self.welds.sort_unstable();
        self.welds.len() - before
    }

    /// Reinstalling a whole group must not restore deliberately removed
    /// seams, even those between copies of the same logical piece.
    pub fn weld_placement(&mut self, held: &Slots) -> usize {
        self.weld_contacts(held, false)
    }

    /// When creating additional copies their mutual contacts are new, too.
    pub fn weld_expanded_placement(&mut self, held: &Slots) -> usize {
        self.weld_contacts(held, true)
    }

    fn weld_contacts(&mut self, held: &Slots, expanded: bool) -> usize {
        let parts = self.layout();
        self.add_contacts(&parts, |[a, b]| {
            let (x, y) = (parts[a].index, parts[b].index);
            held.contains(x) != held.contains(y) || expanded && x == y && held.contains(x)
        })
    }

    /// A pose or shape edit may move every child. Only a new contact should
    /// stick. A seam removed with V stays off until its faces part.
    pub fn weld_new_contacts(&mut self, before: &Craft) {
        let old = before.layout();
        let parts = self.layout();
        if old.len() != parts.len() {
            return;
        }
        let previous = Contacts::new(before, &old);
        self.add_contacts(&parts, |pair| {
            pair.iter().any(|&i| old[i] != parts[i]) && previous.site(pair).is_none()
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::{Placement, Pose, Socket, Source};
    use crate::flight::Flight;

    #[test]
    fn sticky_stack_links_carry_real_loads_and_can_be_removed() {
        let mut c = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mass = c.check().mass;
        assert_eq!(c.weld_placement(&Slots::one(1)), 2);
        assert_eq!(c.welds(), [[0, 1], [1, 2]]);
        assert_eq!(c.weld_placement(&Slots::one(1)), 0);
        let loaded = Craft::decode(&c.encode()).unwrap();
        assert_eq!(loaded, c);
        assert!(loaded.weld_sites().iter().all(|w| w.installed));
        let loads = loaded.ignition_loads();
        let mut welds = loads.joints.iter().filter(|j| j.weld);
        assert_eq!(welds.clone().count(), 2);
        assert!(welds.all(|j| j.fitting_ratio.is_finite() && j.fitting_ratio > 0.));
        let mut f = Flight::try_new(&loaded).unwrap();
        assert_eq!(f.mass(), mass);
        f.launch();
        let removed = loaded.with_welds(Vec::new()).unwrap();
        assert_eq!(removed.contact_sites().len(), 2);
        let mut c = removed.clone();
        c.set_pose(
            1,
            Pose {
                rotation: [0, 10, 0],
                ..Default::default()
            },
        )
        .unwrap();
        c.weld_new_contacts(&removed);
        assert!(c.welds().is_empty());
    }

    #[test]
    fn sticky_join_follows_a_moved_plate_and_respects_the_blade() {
        let mut c = Craft::decode("KSP7 0 Fa").unwrap();
        let wing = c.attach(Part::SkyhawkWing, 0, 90, 0, 1).unwrap();
        assert_eq!(c.weld_placement(&Slots::one(wing)), 1);
        let host = c.check().instances()[wing];
        let point = vec(host.point([0.5 * host.width(), -0.35 * host.height(), 0.]));
        let socket = Socket::pick(host, point, vec(host.direction([1., 0., 0.])), false).unwrap();
        let (mut c, plate) = c
            .placed(
                Source::New(Part::Deck),
                Placement::Skin {
                    host: wing,
                    socket,
                    copies: 1,
                    mirror: false,
                },
                false,
            )
            .unwrap();
        assert!(c.weld_placement(&Slots::one(plate)) >= 1);
        assert!(c.welds().contains(&[wing, plate]));
        c.set_pose(
            plate,
            Pose {
                offset: [350, 0, 0],
                ..Default::default()
            },
        )
        .unwrap();
        assert!(!c.welds().contains(&[wing, plate]));
        let old = c.clone();
        c.set_pose(plate, Pose::default()).unwrap();
        c.weld_new_contacts(&old);
        assert!(c.welds().contains(&[wing, plate]));
    }

    #[test]
    fn resized_tank_only_joins_new_contacts_and_releases_invalid_stands() {
        let c = Craft::decode("KSP7 0 BaBaDa 0,90,0,2,0,0,BaBa").unwrap();
        let mut c = c.with_welds(vec![[1, 4], [1, 6], [0, 1]]).unwrap();
        let tank = c.layout()[1];
        let foot = tank.point([0., -0.5 * tank.height(), 0.5 * tank.width()]);
        c.add_stand(1, vec(foot)).unwrap();
        let original = c.config(1).unwrap();
        let mut cfg = original;
        let mut t = original.tank_shape(tank.part).unwrap();
        t.top_um = 700_000;
        t.bottom_um = t.top_um;
        cfg.tank = Some(t);
        let narrow = c.reconfigured(1, cfg).unwrap();
        assert_eq!(narrow.welds(), [[0, 1]]);
        assert!(!narrow.stands().enabled());
        assert!(c.stands().enabled());
        let full = narrow.reconfigured(1, original).unwrap();
        // The restored lower tank also meets the two upper tanks
        // at their rims. The removed axial engine seam stays off.
        assert_eq!(full.welds(), [[0, 1], [1, 3], [1, 4], [1, 5], [1, 6]]);
        assert_eq!(Craft::decode(&full.encode()).unwrap(), full);
        // Removing a weld stays effective across a frame-only change.
        t = original.tank_shape(tank.part).unwrap();
        t.frame_pct = 140;
        cfg.tank = Some(t);
        let bare = c.with_welds(vec![]).unwrap();
        assert!(bare.reconfigured(1, cfg).unwrap().welds().is_empty());
    }

    #[test]
    fn sticky_contacts_never_bridge_a_decoupler_or_jump_a_gap() {
        let mut c = Craft::decode("KSP7 0 BaEaBa").unwrap();
        c.set_pose(
            2,
            Pose {
                offset: [0, 50, 0],
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(c.weld_placement(&Slots::one(2)), 0);
        assert!(c.with_welds(vec![[0, 2]]).is_err());
        let mut c = Craft::decode("KSP7 0 BaBa").unwrap();
        c.set_pose(
            1,
            Pose {
                offset: [0, -2, 0],
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(c.weld_placement(&Slots::one(1)), 0);
    }
}
