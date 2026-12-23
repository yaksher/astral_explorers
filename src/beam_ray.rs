//! Nearest point along a finite beam inside a solid. For a moving
//! exposure we also query the solid with all its supporting planes
//! moved outwards or inwards by the same distance.
use super::{Form, Piece, Vec3};

struct Span {
    lo: f64,
    hi: f64,
}

impl Span {
    // Intersect with value + rate * t >= 0.
    fn plane(&mut self, value: f64, rate: f64) -> Option<()> {
        if rate > 0. {
            self.lo = self.lo.max(-value / rate);
        } else if rate < 0. {
            self.hi = self.hi.min(-value / rate);
        } else if value < 0. {
            return None;
        }
        (self.lo <= self.hi).then_some(())
    }

    fn slab(&mut self, p: f64, v: f64, extent: f64) -> Option<()> {
        self.plane(extent + p, v)?;
        self.plane(extent - p, -v)
    }

    // The axial caps and radius >= 0 have already clipped the ray.
    // Shift the quadratic to the first possible hit to limit cancellation
    // on thin pieces. The first root with a negative derivative is entry.
    fn disk(self, p: Vec3, v: Vec3, r: f64, dr: f64) -> Option<f64> {
        let p = p + v * self.lo;
        let r = r + dr * self.lo;
        let c = p.dot(p) - r * r;
        if c <= 0. {
            return Some(self.lo);
        }
        let a = v.dot(v) - dr * dr;
        let b = p.dot(v) - r * dr;
        if a >= 0. && b >= 0. {
            return None;
        }
        let disc = b * b - a * c;
        if disc < 0. {
            return None;
        }
        let root = disc.sqrt();
        let t = if b < 0. {
            c / (root - b)
        } else {
            (-b - root) / a
        };
        let hit = self.lo + t;
        (t >= 0. && hit <= self.hi).then_some(hit)
    }
}

impl Piece {
    pub(crate) fn ray_entry(
        self,
        origin: Vec3,
        dir: Vec3,
        length: f64,
        margin: f64,
    ) -> Option<f64> {
        let p = origin - self.offset;
        let mut span = Span { lo: 0., hi: length };
        match self.form {
            Form::Sphere(r) => {
                if r + margin < 0. {
                    return None;
                }
                span.disk(p, dir, r + margin, 0.)
            }
            Form::Box { axes, half } => {
                for (n, h) in axes.into_iter().zip([half.x, half.y, half.z]) {
                    span.slab(p.dot(n), dir.dot(n), h + margin)?;
                }
                Some(span.lo)
            }
            Form::Taper {
                axis,
                half,
                base,
                top,
            } => {
                let y = p.dot(axis);
                let dy = dir.dot(axis);
                span.slab(y, dy, half + margin)?;
                // The normal to a sloped side has radial component
                // 1/sqrt(1+slope²). Move the side, not just the end radii.
                let slope = (top - base) / (2. * half);
                let r = 0.5 * (base + top) + slope * y + margin * (1. + slope * slope).sqrt();
                let dr = slope * dy;
                span.plane(r, dr)?;
                span.disk(p - axis * y, dir - axis * dy, r, dr)
            }
        }
    }
}
