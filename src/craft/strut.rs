//! A strut closes a structural loop between two physical part copies.
//! Store its feet in each part's own frame so moving a branch changes the
//! rest length without sliding either foot along the hull.
#[cfg(test)]
use super::Part;
use super::{Craft, Instance};
use crate::flight::Vec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Strut {
    /// Full pad slots, in ascending order.
    pub slots: [usize; 2],
    /// Millimetres from each part's centre along its local X, Y and Z.
    pub(super) anchors: [[i32; 3]; 2],
}

fn vector([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x.into(), y.into(), z.into())
}

impl Instance {
    /// A skin fitting stored on the straight shell before the end offset.
    pub fn anchor_point(self, mm: [i32; 3]) -> Vec3 {
        let shape = self.transform();
        let [x, y, z] = mm.map(|v| v as f32 * 0.001);
        if self.skew() != [0.; 2] {
            vector(shape.point([x, y - 0.5 * self.height(), z]))
        } else {
            vector(shape.center()) + vector(shape.direction([x, y, z]))
        }
    }
}

impl Strut {
    // Each extra link adds six rows to the dense loop solve.
    pub(super) const LIMIT: usize = 64;

    /// Axial yield loads in newtons. A slender rod buckles well before
    /// the same material would yield in tension.
    pub const COMPRESSION: f64 = 200_000.;
    pub const TENSION: f64 = 2_000_000.;

    pub fn anchor(instance: Instance, point: Vec3) -> Result<[i32; 3], &'static str> {
        let shape = instance.transform();
        let delta = point - vector(shape.center());
        if !delta.len().is_finite() {
            return Err("Invalid strut anchor");
        }
        let mut anchor = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]
            .map(|axis| (delta.dot(vector(shape.direction(axis))) * 1000.).round() as i32);
        // Record the foot before shear so it stays on the same section
        // when an advanced offset changes.
        if instance.skew() != [0.; 2] {
            let t = (f64::from(anchor[1]) / f64::from(instance.height())).clamp(-500., 500.);
            let [dx, dz] = instance.skew();
            anchor[0] = anchor[0].saturating_add((t * f64::from(dx)).round() as i32);
            anchor[2] = anchor[2].saturating_add((t * f64::from(dz)).round() as i32);
        }
        Self::check_anchor(instance, anchor)?;
        Ok(anchor)
    }

    fn check_anchor(instance: Instance, anchor: [i32; 3]) -> Result<(), &'static str> {
        if instance.part.rail() {
            return Err("Choose a fixed part away from rails");
        }
        if instance.part.bay() && !instance.fixed_bay_mount(anchor) {
            return Err("Choose the fixed bay floor or wall");
        }
        if let Some(w) = instance.wing {
            let [x, y, z] = anchor.map(|v| f64::from(v) / 1000.);
            let t = (z / w.span() + 0.5).clamp(0., 1.);
            let chord = w.root() + t * (w.tip() - w.root());
            if x.abs() > 0.5 * w.width() + 0.01
                || z.abs() > 0.5 * w.span() + 0.02
                || (y + t * w.sweep_offset()).abs() > 0.5 * chord + 0.01
            {
                return Err("Strut foot outside the wing");
            }
            if w.moving_skin(y, z) {
                return Err("Choose the fixed skin, clear of the moving surface");
            }
            return Ok(());
        }
        let part = instance.part;
        // The editor picks the actual triangles. Bound imported/saved
        // feet by the part envelope, allowing for trim and collars.
        let spec = instance.hardware();
        if spec.tapered() {
            let [x, y, z] = anchor.map(|v| f64::from(v) / 1000.);
            let t = (0.5 - y / f64::from(spec.height)).clamp(0., 1.);
            let width = if part.adapter() {
                2. * f64::from(spec.adapter_radius(t as f32 * spec.height))
            } else {
                f64::from(spec.top_width) * (1. - t) + f64::from(spec.bottom_width) * t
            };
            if x.hypot(z) > width / 2. + 0.15 {
                return Err(if part.adapter() {
                    "Strut foot outside the adaptor"
                } else {
                    "Strut foot outside the tank"
                });
            }
        }
        let width = spec.width;
        let depth = if part.wall_box() {
            spec.mount_depth
        } else {
            width
        };
        for (mm, span) in anchor.into_iter().zip([width, spec.height, depth]) {
            if f64::from(mm).abs() > 500. * f64::from(span) + 150. {
                return Err("Strut foot outside the part");
            }
        }
        Ok(())
    }

    /// Design-space anchor positions in metres relative to the stack tip.
    pub fn points(&self, parts: &[Instance]) -> [Vec3; 2] {
        std::array::from_fn(|i| parts[self.slots[i]].anchor_point(self.anchors[i]))
    }

    pub(super) fn order(&mut self) {
        if self.slots[0] > self.slots[1] {
            self.slots.swap(0, 1);
            self.anchors.swap(0, 1);
        }
    }

    pub(super) fn validate(&self, parts: &[Instance]) -> Result<(), &'static str> {
        if self.slots[0] == self.slots[1] {
            return Err("Choose two different parts");
        }
        for (slot, anchor) in self.slots.into_iter().zip(self.anchors) {
            Self::check_anchor(*parts.get(slot).ok_or("Missing strut host")?, anchor)?;
        }
        let [a, b] = self.points(parts);
        if (b - a).len() < 0.1 {
            return Err("Strut needs at least 10 cm between anchors");
        }
        Ok(())
    }
}

impl Craft {
    pub fn struts(&self) -> &[Strut] {
        &self.struts
    }

    /// Attach a rigid brace at two picked design-space points. Each
    /// physical copy is independent of the editor's symmetry setting.
    pub fn with_strut(&self, slots: [usize; 2], points: [Vec3; 2]) -> Result<Self, &'static str> {
        let strut = self.preview_strut(&self.layout(), slots, points)?;
        let mut next = self.clone();
        next.struts
            .insert(self.struts.partition_point(|s| *s < strut), strut);
        Ok(next)
    }

    /// Check a proposed brace against the current pad layout without
    /// rebuilding the craft on every mouse move.
    pub fn preview_strut(
        &self,
        parts: &[Instance],
        slots: [usize; 2],
        points: [Vec3; 2],
    ) -> Result<Strut, &'static str> {
        let mut anchors = [[0; 3]; 2];
        for ((slot, point), anchor) in slots.into_iter().zip(points).zip(&mut anchors) {
            *anchor = Strut::anchor(*parts.get(slot).ok_or("Missing strut host")?, point)?;
        }
        self.check_strut(Strut { slots, anchors }, parts)
    }

    pub(super) fn check_strut(
        &self,
        mut strut: Strut,
        parts: &[Instance],
    ) -> Result<Strut, &'static str> {
        if self.struts.len() >= Strut::LIMIT {
            return Err("Strut limit reached");
        }
        strut.order();
        strut.validate(parts)?;
        if self.struts.contains(&strut) {
            return Err("Strut already installed");
        }
        Ok(strut)
    }

    pub fn without_strut(&self, index: usize) -> Result<Self, &'static str> {
        if index >= self.struts.len() {
            return Err("Missing strut");
        }
        let mut next = self.clone();
        next.struts.remove(index);
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        craft::{Pose, graph::Graph},
        pilot::Command,
        recording::{Recording, Session, Start},
    };

    #[test]
    fn wing_edits_cannot_move_a_strut_foot_off_the_panel() {
        let design = "KSP10 0 BaBaDa 0,90,0,m2,0,0,wa[w:500:240:160:0:false]";
        let mut craft = Craft::decode(design).unwrap();
        let layout = craft.layout();
        // Anchor at mid-span. Sweeping the tip aft by five metres would
        // put this foot ahead of the leading edge.
        let points = [1, 3].map(|i| vector(layout[i].center()));
        craft = craft.with_strut([1, 3], points).unwrap();
        let before = craft.clone();
        use crate::craft::WingControl::{Aileron, Fixed, Movable};
        for (sweep_deg, control) in [(45, Fixed), (0, Movable)] {
            let mut config = craft.config(3).unwrap();
            let w = config.wing.as_mut().unwrap();
            w.control = control;
            w.sweep_deg = sweep_deg;
            assert!(craft.set_config(3, config).is_err());
            assert_eq!(craft, before);
        }
        let mut cfg = craft.config(3).unwrap();
        cfg.wing.as_mut().unwrap().control = Aileron;
        craft.set_config(3, cfg).unwrap();
        assert_eq!(Craft::decode(&craft.encode()).unwrap(), craft);
        let wing = craft.layout()[3];
        for (y, z, valid) in [(0., 1., true), (-0.7, 1., false), (-0.7, -1., true)] {
            let foot = vector(wing.center()) + vector(wing.direction([0., y, z]));
            assert_eq!(Strut::anchor(wing, foot).is_ok(), valid);
            assert_eq!(craft.with_strut([1, 3], [points[0], foot]).is_ok(), valid);
        }
    }

    #[test]
    fn strut_feet_follow_only_their_parts_across_edits_and_saves() {
        let mut c = Craft::decode("KSP8 0 BaBaDa 0,90,0,m2,0,0,BaBa|1,4").unwrap();
        let layout = c.layout();
        let radius = Part::Tank.spec().width * 0.5;
        let a = vector(layout[1].point([0., -1.25, radius]));
        let b = vector(layout[6].point([0., -0.5, radius]));
        c = c.with_strut([6, 1], [b, a]).unwrap();
        assert!(c.encode().starts_with("KSP9 "));
        assert_eq!(Craft::decode(&c.encode()).unwrap(), c);
        assert_eq!(c.struts()[0].slots, [1, 6]);
        assert!(c.with_strut([1, 6], [a, b]).is_err());
        assert_eq!(c.without_strut(0).unwrap().welds(), [[1, 4]]);

        let mut c = c.split_ring(3).unwrap().0;
        c.set_pose(
            6,
            Pose {
                offset: [10, 0, 0],
                rotation: [0, 30, 0],
            },
        )
        .unwrap();
        let layout = c.layout();
        let [p, q] = c.struts()[0].points(&layout);
        assert!((p - a).len() < 1e-5);
        assert!((q - vector(layout[6].point([0., -0.5, radius]))).len() < 1e-5);
        assert!((q - b).len() > 0.1);
        c.insert(Part::Capsule, 0).unwrap();
        assert_eq!(c.struts()[0].slots, [2, 7]);
        assert_eq!(Craft::decode(&c.encode()).unwrap(), c);
        let mut replaced = c.removed(2).unwrap();
        replaced.insert(Part::Tank, 2).unwrap();
        assert!(replaced.struts().is_empty());
        assert!(c.parked(7, [0; 3], 0).unwrap().0.struts().is_empty());
    }

    #[test]
    fn strut_rejects_invalid_or_missing_endpoints() {
        let c = Craft::decode("KSP7 0 BaBa").unwrap();
        assert!(
            c.with_strut([0, 1], [Vec3::X * f64::NAN, Vec3::ZERO])
                .is_err()
        );
        assert!(c.without_strut(0).is_err());
        for record in [
            "KSP9 0 BaBa",
            "KSP9 0 BaBa@",
            "KSP7 0 BaBa@0,1,0,0,0,0,0,0",
            "KSP9 0 BaBa@0,1,0,0,0,0,0",
            "KSP9 0 BaBa@0,1,0,0,0,0,0,0,0",
            "KSP9 0 BaBa@0,255,0,0,0,0,0,0",
            "KSP9 0 BaBa@0,0,0,0,0,0,1000,0",
            "KSP9 0 BaBa@0,1,0,-1700,0,0,1700,0",
            "KSP9 0 BaBa@0,1,-2147483648,0,0,0,0,0",
            "KSP9 0 BaBa@0,1,0,0,0,0,0,0 1,0,0,0,0,0,0,0",
            "KSP9 0 Ba 0,90,0,1,1,0,Ga@0,1,0,0,0,0,0,0",
        ] {
            assert!(Craft::decode(record).is_err(), "{record}");
        }
    }

    #[test]
    fn strut_example_replays_loaded_boosters_and_stages_cleanly() {
        let text = include_str!("../../examples/struts.craft").trim();
        let craft = Craft::decode(text).unwrap();
        assert_eq!(craft.encode(), text);
        let graph = Graph::from_craft(&craft).unwrap().snapshot();
        // Each booster has a pair of braces in parallel.
        assert_eq!(graph.links().len(), craft.count() - 1 + 2);
        let mut session = Session::recorded(craft.clone(), Start::Pad).unwrap();
        session.command(Command::Autopilot);
        session.command(Command::Stage);
        for _ in 0..60 {
            session.tick();
        }
        let resumed = Recording::decode(&session.recording().unwrap().encode().unwrap())
            .unwrap()
            .resume()
            .unwrap();
        assert_eq!(resumed.recording().unwrap().craft(), &craft);
        let loads = |s: &Session| {
            s.run()
                .sim
                .attachment_loads()
                .filter(|j| j.strut.is_some())
                .map(|j| (j.slots, j.force, j.fitting_ratio))
                .collect::<Vec<_>>()
        };
        let live = loads(&session);
        assert_eq!(live.len(), 4);
        assert!(
            live.iter()
                .all(|(_, force, ratio)| force.len() > 1. && *ratio < 1.)
        );
        assert_eq!(loads(&resumed), live);
        session.command(Command::Stage);
        let flight = &session.run().sim;
        assert_eq!(flight.struts().count(), 0);
        assert_eq!(flight.debris().len(), 2);
        assert!(flight.debris().iter().all(|d| d.struts().count() == 0));
    }
}

#[cfg(test)]
mod large_craft {
    use super::*;

    #[test]
    fn struts_above_byte_boundaries_keep_both_anchors_through_edits() {
        let design = format!("KSP9 0 {}@256,258,0,0,0,0,0,0", "Ba".repeat(259));
        let mut craft = Craft::decode(&design).unwrap();
        assert_eq!(craft.encode(), design);
        craft.insert(Part::Capsule, 0).unwrap();
        assert_eq!(craft.struts()[0].slots, [257, 259]);
        assert_eq!(Craft::decode(&craft.encode()).unwrap(), craft);
        assert!(craft.removed(257).unwrap().struts().is_empty());
    }
}
