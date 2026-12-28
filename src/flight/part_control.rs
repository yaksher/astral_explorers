//! Resolve the permanent physical ID again on the writer. A separation
//! between inspection and dispatch can change every local slot.
use super::*;
use crate::craft::EngineRole;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartAction {
    Engine(bool),
    Thrust(u8),
    Gimbal(u8),
    Authority(u8),
    Role(EngineRole),
    FlowPriority(i8),
    Gear(bool),
    Deploy(bool),
    Decouple,
    Jettison,
    ArmChute,
    ArmCharge,
    FireBeam,
    FireCannon,
}

impl PartAction {
    pub(crate) fn valid(self) -> bool {
        match self {
            Self::Thrust(v) | Self::Gimbal(v) | Self::Authority(v) => v <= 100,
            Self::FlowPriority(v) => (-10..=10).contains(&v),
            _ => true,
        }
    }
}

impl Flight {
    /// Settings carry their present value. Buttons carry the next action.
    pub fn part_controls(&self, slot: usize, mut add: impl FnMut(PartAction)) {
        use PartAction::*;
        let Some(id) = self.part_id(slot) else { return };
        let v = self.display_group().instances[slot];
        let s = v.part.spec();
        if self.impact_damage().get(slot) == Some(&100) || self.overheated(slot) {
            return;
        }
        if let Some(engine) = self.engine_controls(slot) {
            if engine.switchable {
                add(Engine(!engine.active));
            }
            if let Some(limit) = engine.thrust_limit {
                add(Thrust(limit));
                add(Role(
                    self.layout
                        .routing
                        .part_supply(id, self.physical_row())
                        .role,
                ));
            }
        }
        if let Some(limit) = self.gimbal_limit(slot) {
            add(Gimbal(limit));
        }
        if let Some(limit) = self.authority_limit(slot) {
            add(Authority(limit));
        }
        if s.fuel > 0. && s.ion_kw == 0. {
            let supply = self.layout.routing.part_supply(id, self.physical_row());
            if !supply.solid {
                add(FlowPriority(supply.priority));
            }
        }
        if v.part.deployable() {
            add(Deploy(!v.deployed));
        }
        if v.part.deployable_gear()
            && self.gear != super::Gear::Missing
            && !self.part_gear_jammed(slot)
        {
            add(Gear(!self.part_gear(slot).extending()));
        }
        if self.docked() {
            return;
        }
        if v.fairing.is_some() {
            add(Jettison);
        }
        if self.can_decouple(slot) {
            add(Decouple);
        }
        if self.parachute(slot).is_some_and(|p| !p.armed && !p.spent) {
            add(ArmChute);
        }
        if s.burst_energy > 0. && self.layout.routing.charged(id) {
            add(ArmCharge);
        }
        if s.beam_energy > 0. && !self.spent_beams.contains(id) && !self.jammed(slot) {
            add(FireBeam);
        }
        if v.part.cannon()
            && self.status != Status::Pad
            && self
                .layout
                .routing
                .magazine(id)
                .is_some_and(|(rounds, at)| rounds > 0 && self.time >= at)
        {
            add(FireCannon);
        }
    }

    // Match the editor symmetry group. Update each surviving copy on every
    // reachable stage so a separator never resets the mechanism.
    fn set_deployed(&mut self, index: usize, open: bool) {
        let change = |g: &mut crate::craft::Group| {
            for v in &mut g.instances {
                if v.index == index && v.part.deployable() {
                    v.deployed = open;
                }
            }
        };
        if let Some(pad) = &mut self.layout.pad {
            change(pad);
        }
        for g in std::sync::Arc::make_mut(&mut self.layout.groups) {
            change(g);
        }
        self.ground.refit_mechanisms(
            &self.layout,
            &self.structure,
            &mut self.airframe,
            self.stages.len() - 1,
        );
        self.topology += 1;
        self.manifold.clear();
        self.wake();
    }

    /// Enter live physics with every staging action still pending. Most
    /// designs share the pad geometry with their first row. A launch cut
    /// or fairing release instead has a distinct, already baked pad stack.
    fn start_unstaged(&mut self) {
        let n = self.stages.len();
        let mut group = self.layout.pad.take().unwrap_or_else(|| {
            self.structure.duplicate_last_stage();
            let mut g = self.group(n - 1).clone();
            g.actions.clear();
            g.count = 0;
            g.parts.clear();
            g.stage = Stage::new(false, false);
            g
        });
        self.layout.routing.update(n, &mut group.stage);
        for instance in &mut group.instances {
            instance.firing = false;
        }
        self.ground
            .hulls
            .push(contact::Hull::linked(&group.instances, &self.structure, n));
        self.stages.push(group.stage.clone());
        std::sync::Arc::make_mut(&mut self.layout.groups).push(group);
        self.airframe = Airframe::new(&self.layout);
        self.thermal
            .rebuild(&self.layout, &self.structure, |_| ShellSection::Whole);
        self.stages[n - 1].had_action = self.has_stage_action(n - 1);
        self.status = Status::Flying;
        self.topology += 1;
        self.refresh_steering_limits();
        self.refit_gear();
        if self.ground.on_pad() {
            if self.terrain.has_launch_deck() {
                self.seat_on_pad();
            } else {
                self.ground.release();
            }
        }
    }

    pub(crate) fn command_part(&mut self, id: usize, action: PartAction) -> bool {
        use PartAction::*;
        let Some(slot) =
            (0..self.display_group().instances.len()).find(|&i| self.hardware_id(i) == id)
        else {
            return false;
        };
        if !action.valid() || self.impact_damage().get(slot) == Some(&100) || self.overheated(slot)
        {
            return false;
        }
        match action {
            Gimbal(n) => return self.set_gimbal_limit(slot, n),
            Authority(n) => return self.set_authority_limit(slot, n),
            Thrust(n) => return self.set_thrust_limit(slot, n),
            Role(role) => return self.set_engine_role(slot, role),
            FlowPriority(n) => return self.set_flow_priority(slot, n),
            _ => {}
        }
        let mut available = false;
        self.part_controls(slot, |candidate| available |= action == candidate);
        if !available {
            return false;
        }
        if let Deploy(open) = action {
            let index = self.display_group().instances[slot].index;
            self.set_deployed(index, open);
            return true;
        }
        if let Gear(_) = action {
            self.command_gear(Some(slot));
            return true;
        }
        if self.status == Status::Pad && action != ArmChute {
            self.start_unstaged();
        }
        match action {
            Engine(active) => return self.set_engine_active(slot, active),
            Decouple => return self.decouple(slot),
            Jettison => {
                self.wake();
                return self.jettison_fairing();
            }
            ArmChute => self.arm_pack(id),
            ArmCharge => {
                self.wake();
                self.layout
                    .routing
                    .arm(id, (self.time + 1.).max(self.time.next_up()));
            }
            FireBeam => {
                self.wake();
                self.fire_beam(id);
            }
            FireCannon => return self.fire_selected(Some(slot)),
            _ => unreachable!(),
        }
        self.prune_stages();
        true
    }
}
