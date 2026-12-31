//! Simulation and craft rules. No renderer or UI dependencies.

// Derived Clone replaces a whole struct in clone_from. For the two sides
// of a flight handoff, forward to each field instead so Vec and Box retain
// their storage. The constructor makes missing fields a compile error.
macro_rules! reuse_clone {
    ($name:ident { $($field:ident $(=> $copy:ident)?),+ $(,)? }) => {
        impl Clone for $name {
            fn clone(&self) -> Self {
                Self { $($field: self.$field.clone()),+ }
            }
            fn clone_from(&mut self, source: &Self) {
                $(reuse_clone!(@copy self source $field $($copy)?);)+
            }
        }
    };
    (@copy $dst:ident $src:ident $field:ident) => {
        $dst.$field.clone_from(&$src.$field)
    };
    (@copy $dst:ident $src:ident $field:ident $copy:ident) => {
        $dst.$field.$copy(&$src.$field)
    };
}

mod airframe;
pub mod checkpoint;
pub mod control;
pub mod craft;
pub mod encounter;
pub mod epoch;
pub mod facilities;
pub mod flight;
mod inertia;
pub mod pilot;
pub mod recording;
pub mod render;
mod scratch;
#[cfg(test)]
#[path = "../examples/common/series.rs"]
mod series;
pub mod terrain;
mod thermal;
#[cfg(test)]
#[path = "../examples/common/thread_clock.rs"]
mod thread_clock;
pub mod touch_joystick;
