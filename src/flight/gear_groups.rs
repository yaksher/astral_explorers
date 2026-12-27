//! Uniform deployment needs just the original stroke. After a local command,
//! keep one stroke per editor group and rebind the slots on every cut.
use super::Gear;
use crate::{
    craft::Instance,
    flight::{Flight, PartPose, Status, contact::Hull},
};

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Group {
    index: usize,
    slots: Vec<usize>,
    stroke: Gear,
}

#[derive(Debug, Default, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct GearGroups(Vec<Group>);

/// Borrowed positions at a single instant of a sweep. Trials never advance
/// the live actuator clocks.
#[derive(Clone, Copy, Debug)]
pub struct GearView<'a> {
    fallback: Gear,
    groups: &'a [Group],
    dt: f64,
}

impl From<Gear> for GearView<'_> {
    fn from(fallback: Gear) -> Self {
        Self {
            fallback,
            groups: &[],
            dt: 0.,
        }
    }
}

impl GearView<'_> {
    pub fn at(self, slot: usize) -> Gear {
        self.groups
            .iter()
            .find(|g| g.slots.contains(&slot))
            .map_or(self.fallback, |g| g.stroke.after(self.dt))
    }
    pub fn mixed(self) -> bool {
        !self.groups.is_empty()
    }
    pub fn summary(self) -> Gear {
        self.fallback
    }
    /// Independently positioned groups by editor index. Empty on a uniform stroke.
    pub fn independent(self) -> impl Iterator<Item = (usize, Gear)> {
        self.groups
            .iter()
            .map(move |g| (g.index, g.stroke.after(self.dt)))
    }
    pub(crate) fn after(self, dt: f64) -> Self {
        Self {
            dt: self.dt + dt,
            fallback: self.fallback.after(dt),
            ..self
        }
    }
}

impl GearGroups {
    pub(crate) fn view(&self, fallback: Gear) -> GearView<'_> {
        GearView {
            fallback,
            groups: &self.0,
            dt: 0.,
        }
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    // The pilots' warp and sleep gates must see a moving stroke even when
    // one of the other groups is latched, obstructed or stalled.
    fn summarize(&mut self, summary: &mut Gear) {
        if let Some(group) = self.0.iter().max_by_key(|g| {
            let s = g.stroke;
            (
                s.moving(),
                s.requested(),
                s.blocked(),
                s.jammed(),
                !s.extending(),
            )
        }) {
            *summary = group.stroke;
            if self.0.iter().all(|g| g.stroke == *summary) {
                self.0.clear();
            }
        }
    }
    pub(crate) fn update(
        &mut self,
        summary: &mut Gear,
        mut apply: impl FnMut(usize, Gear) -> Gear,
    ) {
        if self.0.is_empty() {
            *summary = apply(usize::MAX, *summary);
        } else {
            for g in &mut self.0 {
                g.stroke = apply(g.slots[0], g.stroke);
            }
            self.summarize(summary);
        }
    }
    pub(crate) fn map(&mut self, summary: &mut Gear, mut apply: impl FnMut(Gear) -> Gear) {
        self.update(summary, |_, gear| apply(gear));
    }
    pub(crate) fn advance(&mut self, summary: &mut Gear, dt: f64) {
        self.map(summary, |gear| gear.after(dt));
    }
    fn bind(parts: &[Instance], initial: impl Fn(usize) -> Gear) -> Self {
        let mut groups = Self::default();
        for (slot, v) in parts
            .iter()
            .enumerate()
            .filter(|(_, v)| v.part.deployable_gear())
        {
            if let Some(group) = groups.0.iter_mut().find(|g| g.index == v.index) {
                group.slots.push(slot);
            } else {
                groups.0.push(Group {
                    index: v.index,
                    slots: vec![slot],
                    stroke: initial(v.index),
                });
            }
        }
        groups
    }
    pub(crate) fn retained(&self, summary: Gear, parts: &[Instance]) -> Self {
        if self.is_empty() {
            return Self::default();
        }
        Self::bind(parts, |i| {
            self.0
                .iter()
                .find(|g| g.index == i)
                .map_or(summary, |g| g.stroke)
        })
    }
    pub(in crate::flight) fn fit(&mut self, summary: &mut Gear, hull: &Hull, rig: &[PartPose]) {
        self.summarize(summary);
        if self.is_empty() {
            *summary = summary.fit(hull, rig);
        } else {
            let view = self.view(*summary);
            let stops: Vec<_> = self
                .0
                .iter()
                .map(|g| g.stroke.fit_group(hull, rig, &g.slots, view))
                .collect();
            for (group, stroke) in self.0.iter_mut().zip(stops) {
                group.stroke = stroke;
            }
            self.summarize(summary);
        }
    }
}

impl Flight {
    pub fn gears(&self) -> GearView<'_> {
        self.gear_groups.view(self.gear)
    }

    pub fn part_gear(&self, slot: usize) -> Gear {
        if self
            .display_group()
            .instances
            .get(slot)
            .is_some_and(|v| v.part.deployable_gear())
        {
            self.gears().at(slot)
        } else {
            Gear::Missing
        }
    }

    pub fn part_gear_jammed(&self, slot: usize) -> bool {
        let Some(v) = self.display_group().instances.get(slot) else {
            return false;
        };
        self.part_gear(slot).jammed()
            || self.status != Status::Pad
                && self
                    .display_group()
                    .instances
                    .iter()
                    .enumerate()
                    .any(|(i, other)| {
                        v.index == other.index && (self.jammed(i) || self.overheated(i))
                    })
    }

    pub(crate) fn command_gear(&mut self, selected: Option<usize>) {
        if !self.has_control() || self.gear == Gear::Missing {
            return;
        }
        let mut groups = if self.gear_groups.is_empty() {
            GearGroups::bind(&self.display_group().instances, |_| self.gear)
        } else {
            self.gear_groups.clone()
        };
        let mut changed = false;
        for group in &mut groups.0 {
            if selected.is_none_or(|slot| group.slots.contains(&slot))
                && !self.part_gear_jammed(group.slots[0])
            {
                group.stroke = group.stroke.reverse();
                changed = true;
            }
        }
        if !changed {
            return;
        }
        self.wake_gear();
        let (hull, _) = self.geometry(self.airframe.properties(&self.stages));
        let mut summary = self.gear;
        groups.fit(&mut summary, hull, &self.structure.rig);
        self.gear = summary;
        self.gear_groups = groups;
    }

    pub(crate) fn jam_gear(&mut self) {
        if self.gear_groups.is_empty() {
            self.gear_groups = GearGroups::bind(&self.display_group().instances, |_| self.gear);
        }
        let mut groups = std::mem::take(&mut self.gear_groups);
        for g in &mut groups.0 {
            if self.part_gear_jammed(g.slots[0]) {
                g.stroke.jam();
            }
        }
        groups.summarize(&mut self.gear);
        self.gear_groups = groups;
    }
}
