//! Admission and publication belong to the resident host. Held frames
//! contain values only. Workers and callbacks retain a generation lease.
use crate::{frame::Frame, image::Image};
use std::sync::{Arc, RwLock, RwLockReadGuard};

pub struct Scene {
    pub frame: Arc<Frame>,
    pub image: Image,
}

impl Scene {
    pub fn prepare(current: &Frame, image: Image, reference: &[u8]) -> Result<Self, &'static str> {
        let frame = image.step(current)?;
        if frame.bytes() != reference {
            return Err("wrong shadow result");
        }
        Ok(Self {
            frame: Arc::new(frame),
            image,
        })
    }
}

#[derive(Clone)]
pub struct Gate(Arc<RwLock<u64>>);

impl Gate {
    pub fn enter(&self, requested: u64) -> Result<RwLockReadGuard<'_, u64>, &'static str> {
        let lease = self.0.read().unwrap();
        if *lease != requested {
            return Err("stale request");
        }
        Ok(lease)
    }
}

pub struct Resident {
    pub gate: Gate,
    pub scene: Scene,
}

impl Resident {
    pub fn new(frame: Frame, image: Image) -> Self {
        let gate = Gate(Arc::new(RwLock::new(frame.generation)));
        Self {
            gate,
            scene: Scene {
                frame: Arc::new(frame),
                image,
            },
        }
    }

    pub fn publish(&mut self, fresh: Scene) -> Result<(), &'static str> {
        // Never wait on a live worker or callback. A busy tick is skipped.
        let mut generation = self.gate.0.try_write().map_err(|_| "busy")?;
        if fresh.frame.generation != *generation + 1
            || fresh.frame.tick != self.scene.frame.tick + 1
        {
            return Err("stale shadow");
        }
        *generation = fresh.frame.generation;
        // Assignment retires the old image under the write lock. No caller
        // can see new data paired with an old entry point or vice versa.
        self.scene = fresh;
        crate::image::check_retirement()
    }
}
