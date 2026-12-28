//! Launch stands are ground equipment. Each manual fitting follows one
//! physical part through edits but adds no flight mass or separation joint.
use super::{Craft, Instance, Strut};
use crate::flight::Vec3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(super) struct Fitting {
    pub slot: usize,
    pub anchor: [i32; 3],
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LaunchStands {
    pub(super) automatic: bool,
    pub(super) manual: Vec<Fitting>,
}

#[cfg(test)]
fn vec([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x.into(), y.into(), z.into())
}

impl Fitting {
    fn point(self, v: Instance) -> Vec3 {
        v.anchor_point(self.anchor)
    }
}

impl LaunchStands {
    pub const CLEARANCE: f64 = 0.3048;

    pub(super) const fn new() -> Self {
        Self {
            automatic: false,
            manual: Vec::new(),
        }
    }

    pub fn enabled(&self) -> bool {
        self.automatic || !self.manual.is_empty()
    }

    pub fn automatic(&self) -> bool {
        self.automatic
    }

    pub(super) fn refit(&mut self, parts: &[Instance]) {
        self.manual.retain(|&f| {
            parts
                .get(f.slot)
                .is_some_and(|&v| Strut::anchor(v, f.point(v)).is_ok())
        });
    }

    pub fn manual_points<'a>(&'a self, parts: &'a [Instance]) -> impl Iterator<Item = Vec3> + 'a {
        self.manual
            .iter()
            .filter_map(|&f| parts.get(f.slot).map(|&v| f.point(v)))
    }

    pub(super) fn add(&mut self, slot: usize, anchor: [i32; 3]) -> Result<(), &'static str> {
        let fitting = Fitting { slot, anchor };
        if self.manual.contains(&fitting) {
            return Err("Stand already installed");
        }
        if self.manual.len() >= 64 {
            return Err("Maximum of 64 launch stands");
        }
        self.manual.push(fitting);
        Ok(())
    }
}

impl Craft {
    pub fn stands(&self) -> &LaunchStands {
        &self.stands
    }

    pub fn toggle_auto_stands(&mut self) {
        self.stands.automatic = !self.stands.automatic;
    }

    pub fn add_stand(&mut self, slot: usize, hit: Vec3) -> Result<(), &'static str> {
        let &v = self.layout().get(slot).ok_or("Select a part")?;
        let anchor = Strut::anchor(v, hit)?;
        self.stands.add(slot, anchor)
    }

    pub fn remove_stand(&mut self, index: usize) {
        if index < self.stands.manual.len() {
            self.stands.manual.remove(index);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::craft::Part;

    #[test]
    fn skewed_wall_stand_follows_the_foot_through_edit_and_reload() {
        let mut c = Craft::empty();
        let p = Part::Spine;
        c.insert(p, 0).unwrap();
        let mut cfg = c.config(0).unwrap();
        let mut shape = cfg.tank_shape(p).unwrap();
        let local = [0., -2.4, 0.625];
        for skew in [[80, 20], [-40, -60]] {
            shape.skew_cm = skew;
            cfg.tank = Some(shape);
            c.set_config(0, cfg).unwrap();
            let point = vec(c.layout()[0].point(local));
            if !c.stands().enabled() {
                c.add_stand(0, point).unwrap();
            }
            let restored = Craft::decode(&c.encode()).unwrap();
            assert_eq!(restored, c);
            let support = restored
                .stands()
                .manual_points(&restored.layout())
                .next()
                .unwrap();
            assert!((support - point).len() < 0.001);
        }
    }

    #[test]
    fn launch_stand_tracks_its_part_and_round_trips_without_changing_mass() {
        let mut c = Craft::decode("KSP7 0 BaBaBa").unwrap();
        let initial = c.check().mass;
        let tank = c.layout()[1];
        let point = vec(tank.center()) + Vec3::X * f64::from(tank.width() * 0.5);
        c.add_stand(1, point).unwrap();
        assert!(c.add_stand(1, point).is_err());
        c.toggle_auto_stands();
        assert_eq!(c.check().mass, initial);
        assert!(c.encode().starts_with("KSP25 "));
        assert_eq!(c, Craft::decode(&c.encode()).unwrap());
        c.insert(Part::Tank, 0).unwrap();
        assert_eq!(c.stands.manual[0].slot, 2);
        let c = c.removed(2).unwrap();
        assert!(c.stands.manual.is_empty() && c.stands.automatic());
        assert_eq!(c, Craft::decode(&c.encode()).unwrap());
        assert!(Craft::decode("KSP25 0 0 Ba#0 99,0,0,0").is_err());
    }
}
