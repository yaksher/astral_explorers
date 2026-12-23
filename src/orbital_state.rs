//! Inertial samples at split epochs. Sampling a conic does not check for
//! intervening forces, impacts or changes of primary.
use super::{Body, Flight, State, Vec3, phase};
use crate::epoch::Epoch;

/// Position in metres and velocity in m/s in nonrotating, primary-relative axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OrbitalState {
    pub primary: Body,
    pub epoch: Epoch,
    pub position: Vec3,
    pub velocity: Vec3,
}

impl State {
    fn finite(self) -> bool {
        let finite = |p: Vec3| p.x.is_finite() && p.y.is_finite() && p.z.is_finite();
        finite(self.r) && finite(self.v)
    }

    fn sample(self, primary: Body, epoch: Epoch) -> Option<OrbitalState> {
        self.finite().then_some(OrbitalState {
            primary,
            epoch,
            position: self.r,
            velocity: self.v,
        })
    }

    pub(super) fn relative_to(self, origin: Self) -> Self {
        Self {
            r: self.r - origin.r,
            v: self.v - origin.v,
        }
    }

    pub(super) fn translated_by(self, origin: Self) -> Self {
        Self {
            r: self.r + origin.r,
            v: self.v + origin.v,
        }
    }
}

impl OrbitalState {
    fn state(self) -> State {
        State {
            r: self.position,
            v: self.velocity,
        }
    }

    /// Evaluate this two-body orbit from its initial conditions. Query the
    /// original epoch each time to avoid accumulating error from samples.
    pub fn coast_at(self, target: Epoch) -> Option<Self> {
        let span = phase::Pair::from_nanos(target.nanos_since(self.epoch));
        self.state()
            .propagated(self.primary.mu(), span)?
            .sample(self.primary, target)
    }

    /// Change origin and bulk velocity at this instant, keeping inertial axes.
    pub fn in_frame(self, primary: Body) -> Option<Self> {
        let shift = self.primary.relative_at(primary, self.epoch)?;
        let state = self.state().translated_by(shift);
        state.sample(primary, self.epoch)
    }
}

impl Flight {
    /// Sample the current unforced conic at a mission epoch, without
    /// advancing the flight or enforcing patch boundaries. Preserve the
    /// original cutoff even if it falls between two integer nanoseconds.
    pub fn coast_at_epoch(&self, target: Epoch) -> Option<OrbitalState> {
        let coast = self.coast?;
        let span = phase::Pair::from_nanos(target.nanos_since(Epoch::ZERO)).since(coast.epoch);
        coast
            .initial
            .propagated(coast.mu, span)?
            .sample(self.body, target)
    }
}

/// A site relative to a nearby translating origin, with common axes and
/// a common epoch. Keep this wider source for refinement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LocalState {
    pub offset: Vec3,
    pub velocity: Vec3,
}

/// Derived coordinates in metres and m/s for a local batch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PackedState {
    pub offset: [f32; 3],
    pub velocity: [f32; 3],
}

impl OrbitalState {
    /// Transform a site from this frame to a working frame. Supply its
    /// local displacement and velocity in inertial axes, including any
    /// rotation of the site about the parent. Cancel common motion before
    /// introducing the small terms.
    pub fn relative_site(
        self,
        working_origin: Self,
        offset: Vec3,
        velocity: Vec3,
    ) -> Option<LocalState> {
        if self.epoch != working_origin.epoch {
            return None;
        }
        let parent = self.in_frame(working_origin.primary)?;
        let delta = parent.state().relative_to(working_origin.state());
        let site = delta.translated_by(State {
            r: offset,
            v: velocity,
        });
        site.finite().then_some(LocalState {
            offset: site.r,
            velocity: site.v,
        })
    }
}

impl LocalState {
    /// Limit Euclidean rounding errors independently (m and m/s). A
    /// failed conversion requires a nearer origin or a wider calculation.
    pub fn packed(self, position_error: f64, velocity_error: f64) -> Option<PackedState> {
        fn narrow(p: Vec3, limit: f64) -> Option<[f32; 3]> {
            if !limit.is_finite() || limit < 0. {
                return None;
            }
            let packed = [p.x as f32, p.y as f32, p.z as f32];
            let [x, y, z] = packed.map(f64::from);
            let error = p - Vec3::new(x, y, z);
            (error.x.hypot(error.y).hypot(error.z) <= limit).then_some(packed)
        }
        Some(PackedState {
            offset: narrow(self.offset, position_error)?,
            velocity: narrow(self.velocity, velocity_error)?,
        })
    }
}
