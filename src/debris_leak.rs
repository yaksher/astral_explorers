use super::*;

impl Debris {
    pub(in crate::flight) fn incoming_leak(&mut self, slot: usize) -> &mut f64 {
        self.feed.incoming_leak(slot)
    }

    pub(in crate::flight) fn ruptures(
        &self,
    ) -> impl Iterator<Item = (usize, crate::craft::routing::Rupture)> + '_ {
        self.feed.ruptures()
    }

    pub(in crate::flight) fn open_releases(&self) -> usize {
        self.ruptures().filter(|(_, e)| e.open()).count()
    }

    pub(in crate::flight) fn discharge(&mut self, slot: usize, now: f64) -> f64 {
        self.feed.discharge(slot, now)
    }

    pub(in crate::flight) fn debit(&mut self, slot: usize, fraction: f64) -> [f64; 3] {
        let vent = self.feed.drain(slot, fraction);
        if let Some(frame) = &mut self.frame {
            frame.stress.pulse_loss += frame.pending[slot].vent(vent.retained);
        }
        vent.removed
    }

    pub(in crate::flight) fn after_drain(&mut self) {
        if self.parked() && self.attitude.buoyant_rest(self.props.mass) {
            self.wake();
        }
        if let Some(frame) = &mut self.frame {
            frame.structure.rebase(&[inventory(&self.feed)]);
        }
        let after = self.airframe.moments(0, self.feed.masses());
        let mut state = State {
            r: self.pos,
            v: self.vel,
        };
        self.attitude.recenter(&mut state, self.props, after);
        self.props = after;
        self.refresh_engines();
        let moved = self.pos != state.r || self.vel != state.v;
        self.pos = state.r;
        self.vel = state.v;
        if self.parked() {
            self.park_on_hardware();
        } else if moved {
            self.motion = Motion::Free(None);
        }
    }
}
