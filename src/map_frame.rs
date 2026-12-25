//! Display coordinates only. Forecast samples keep their original inertial state.
use super::{Body, Sample, Vec3};
use std::f64::consts::TAU;

#[derive(Clone, Copy, PartialEq)]
struct Rotation {
    axis: Vec3,
    rate: f64,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Origin {
    pub body: Body,
    pub time: f64,
    rotation: Option<Rotation>,
}

impl Origin {
    pub fn new(body: Body, time: f64) -> Self {
        Self {
            body,
            time,
            rotation: None,
        }
    }

    pub fn rotating(mut self) -> Self {
        if self.body.parent().is_some() {
            // Two radii a quarter orbit apart give the signed orbit normal,
            // including inclination. Surface spin is independent of this motion.
            let period = self.body.period();
            let axis = self
                .body
                .orbit_offset(0.)
                .cross(self.body.orbit_offset(period * 0.25))
                .normalized();
            self.rotation = Some(Rotation {
                axis,
                rate: TAU / period,
            });
        }
        self
    }

    /// Hold the common ancestor at its current map position. An Earth arc
    /// seen from Moon stays centered on Earth. A Moon arc seen from Earth
    /// retains the moon's predicted motion in Earth's frame.
    pub fn anchor(self, primary: Body) -> Body {
        if self.rotation.is_some() || primary == self.body {
            return self.body;
        }
        let mut anchor = self.body;
        while let Some(parent) = anchor.parent() {
            if std::iter::successors(Some(primary), |b| b.parent()).any(|b| b == anchor) {
                break;
            }
            anchor = parent;
        }
        anchor
    }

    /// Only fixed conics repeat their plotted coordinates after one revolution.
    pub fn stationary(self, primary: Body) -> bool {
        self.rotation.is_none() && self.anchor(primary) == primary
    }

    pub fn time_dependent(self, primary: Body) -> bool {
        self.rotation.is_some() || self.anchor(primary) != self.body
    }

    /// Express directions at the sample epoch in the axes of the current view.
    pub fn direction(self, v: Vec3, time: f64) -> Vec3 {
        match self.rotation {
            Some(r) => v.rotated(r.axis, (self.time - time) * r.rate),
            None => v,
        }
    }

    pub fn position(self, s: Sample) -> Vec3 {
        let anchor = self.anchor(s.body);
        let offset = s.pos - anchor.position(s.time);
        self.direction(offset, s.time) + anchor.relative_position(self.body, self.time)
    }

    pub fn velocity(self, s: Sample) -> Vec3 {
        let mut v = s.vel - self.anchor(s.body).velocity(s.time);
        // The derivative of a rotating position also includes the changing axes.
        if let Some(r) = self.rotation {
            v = v - r.axis.cross(s.pos - self.body.position(s.time)) * r.rate;
        }
        self.direction(v, s.time)
    }

    pub fn center_at(self, body: Body, time: f64) -> Vec3 {
        let anchor = self.anchor(body);
        self.direction(body.relative_position(anchor, time), time)
            + anchor.relative_position(self.body, self.time)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inclined_orbit_sets_the_axes_and_rate_independently_of_surface_spin() {
        let child = Body::Enceladus;
        let now = 14_800.;
        let time = now + child.period() * 0.25;
        let fixed = Origin::new(child, now);
        let rotating = fixed.rotating();
        // Co-rotate with an inclined moon while its planet moves around the Sun.
        let planet = child.parent().unwrap();
        let sample = Sample {
            body: planet,
            time,
            pos: planet.position(time) + child.orbit_offset(time) * 0.75,
            vel: planet.velocity(time) + (child.velocity(time) - planet.velocity(time)) * 0.75,
        };
        let parent = planet.relative_position(child, now);
        // Samples are published in Earth coordinates, so allow one ULP at Saturn.
        let tolerance = planet.orbit_radius() * f64::EPSILON;
        assert!(
            (fixed.position(sample) - parent - child.orbit_offset(time) * 0.75).len() < tolerance
        );
        assert!((rotating.position(sample) - parent * 0.25).len() < tolerance);
        assert!((rotating.center_at(planet, time) - parent).len() < 1e-6);
        assert!(rotating.velocity(sample).len() < 1e-8);
        assert!(fixed.stationary(Body::Sun));
        assert!(!rotating.stationary(Body::Earth));
        assert!(Origin::new(Body::Sun, now).rotating().stationary(Body::Sun));
    }
}
