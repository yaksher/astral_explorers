//! Clip a finite ray to solid terrain in the primary's rotating frame.
//! The emitter translates and rotates just as for a cast against a hull.
use super::{Body, Flight, RANGE, Ray, Vec3, ground};
use crate::terrain::Terrain;

pub(super) struct Landscape<'a> {
    body: Body,
    terrain: &'a Terrain,
    epoch: f64,
    center: Vec3,
    velocity: Vec3,
    speed: f64,
    lateral: f64,
    turn: f64,
}

pub(super) enum Shade {
    Clear,
    Blocked(f64),
    Uncertain,
}

impl<'a> Landscape<'a> {
    pub(super) fn new(ship: &Flight, terrain: &'a Terrain, ray: Ray, dt: f64) -> Option<Self> {
        let body = ship.body;
        if !body.is_solid() {
            return None;
        }
        let primary = body.center(ship.time);
        let center = ship.pos - primary.r;
        let velocity = ship.vel - primary.v;
        let arm = ray.offset.len();
        let travel = velocity.len() * dt;
        let inner = center.len() - (RANGE + arm + travel);
        if inner > body.radius() + body.terrain_bounds().1 {
            return None;
        }
        // Differentiate the ray after carrying it back into planet axes.
        // Keep the rotation of the translating center over the whole trial.
        let spin = body.rotation().spin();
        let turn = (ray.spin - spin).len();
        let drift = velocity - spin.cross(center);
        let other = spin.len() * travel + turn * arm;
        let speed = drift.len() + other;
        // Only transverse motion changes the ground sample. For any
        // point p on the ray, bound |drift × p| / |p| by expanding
        // p about the initial center. A rapid vertical descent can
        // still follow nearly the same column of terrain.
        let across = drift.cross(center).len() + drift.len() * (travel + arm + RANGE);
        let lateral = speed.min(across / inner.max(1.) + other);
        Some(Self {
            body,
            terrain,
            epoch: ship.time,
            center,
            velocity,
            speed,
            lateral,
            turn,
        })
    }

    // The possible receiver begins no earlier than near, and some point
    // within far is guaranteed to be inside it. A point on the ray moves
    // by at most margin in either direction from this midpoint sample.
    pub(super) fn cast(
        &self,
        t: f64,
        half: f64,
        ray: Ray,
        (offset, axis): (Vec3, Vec3),
        near: f64,
        far: f64,
    ) -> Shade {
        let rotation = self.body.rotation();
        let back = -(self.epoch + t);
        let p = rotation.carry(self.center + self.velocity * t + offset, back);
        let n = rotation.carry(axis, back);
        let radius = self.body.radius();
        let along = -p.dot(n);
        let closest = |end: f64| (p + n * along.clamp(0., end)).len();
        let low = closest(far);
        let margin = half * (self.speed + self.turn * far);
        if low > radius + self.body.terrain_bounds().1 + margin {
            return Shade::Clear;
        }
        let r = p.len();
        let scale = radius / (low - margin).max(1.);
        let up = p * r.recip();
        let flat = |distance: f64| {
            self.body == Body::Earth && self.terrain.flat_apron(up, (distance + margin) * scale)
        };
        if self.body == Body::Earth {
            // Use the near root. The factored constant avoids losing the
            // altitude of a parked vehicle on the 600 km sphere.
            let entry = |level: f64| {
                if r <= level {
                    return Some(0.);
                }
                let c = (r - level) * (r + level);
                let disc = along * along - c;
                if along <= 0. || disc < 0. {
                    return None;
                }
                Some(c / (along + disc.sqrt()))
            };
            if let Some(d) = entry(radius - margin)
                && d <= near
                && flat(d)
            {
                return Shade::Blocked(d);
            }
            if flat(far) {
                return if margin == 0. || low > radius + margin {
                    Shade::Clear
                } else {
                    Shade::Uncertain
                };
            }
        }
        let edits = self.terrain.slope(self.body);
        let slope = ground::terrain_slope(self.body) + edits;
        let sideways = half * (self.lateral + self.turn * far);
        let guard = margin + sideways * scale * slope;
        // A constant spacing in metres keeps the approximation independent
        // of display LOD and the order of the other hits. Narrow local cuts
        // need a finer grid. Skip spans where even the maximum slope cannot
        // reach the ray. Radial height is convex along this segment.
        let mut spacing: f64 = 4.;
        let mut checked = 0.;
        let across = scale * p.cross(n).len() / low.max(1.);
        let fall = (slope * across + along / r).max(0.);
        let gap = |pos: Vec3| {
            let len = pos.len();
            let unit = pos * len.recip();
            (
                len - radius - self.terrain.fixed_levels(self.body, unit).floor,
                unit,
            )
        };
        let mut ends = None;
        let mut maybe = false;
        let mut from: f64 = 0.;
        let mut at = 0.;
        loop {
            let (g, unit) = gap(p + n * at);
            if edits > 0. && at >= checked {
                // One grid query covers the next 32 m and a final
                // coarse stride. Edits elsewhere need no extra knots.
                let reach = scale * (36. + sideways);
                spacing = if self.terrain.local_slope(self.body, unit, reach) > 0. {
                    1.
                } else {
                    4.
                };
                checked = at + 32.;
            }
            if g <= guard {
                let mut min = g - guard;
                let mut max = g + guard;
                // Resolve a short motion with the same spatial sampling
                // as the ray. Between the two endpoints and midpoint,
                // approximate the sampled clearance by linear segments.
                // Reuse both endpoint poses along the entire ray.
                if max > 0. && half > 0. && margin <= spacing * 0.5 {
                    let endpoints = ends.get_or_insert_with(|| {
                        [t - half, t + half].map(|s| {
                            let (o, v) = ray.at(s);
                            let back = -(self.epoch + s);
                            (
                                rotation.carry(self.center + self.velocity * s + o, back),
                                rotation.carry(v, back),
                            )
                        })
                    });
                    min = g;
                    max = g;
                    for &(o, v) in endpoints.iter() {
                        let y = gap(o + v * at).0;
                        min = min.min(y);
                        max = max.max(y);
                    }
                }
                if max <= 0. && at <= near {
                    if half == 0. && at > 0. {
                        // Finish the visible endpoint to under a millimetre.
                        from = from.max(at - spacing);
                        for _ in 0..13 {
                            let mid = (from + at) * 0.5;
                            if gap(p + n * mid).0 > 0. {
                                from = mid;
                            } else {
                                at = mid;
                            }
                        }
                    }
                    return Shade::Blocked(at);
                }
                maybe |= min <= 0.;
            }
            if at >= far || g > guard + fall * (far - at) {
                break;
            }
            from = at;
            let safe = if fall > 0. { (g - guard) / fall } else { 0. };
            at = (at + spacing.max(safe)).min(far);
        }
        if maybe {
            Shade::Uncertain
        } else {
            Shade::Clear
        }
    }
}
