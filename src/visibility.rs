//! Camera-relative culling used by the flight view and the VIEW workload.
use astral_explorers::flight::Vec3;

pub struct Frustum {
    pub forward: Vec3,
    pub right: Vec3,
    pub up: Vec3,
    pub center: (f32, f32),
    pub focal: f64,
    pub viewport: [f32; 2],
}

impl Frustum {
    /// Bound by the far corners of a camera-aligned box. Use the whole
    /// drawable because the flight camera's principal point is off center.
    pub fn visible(&self, delta: Vec3, radius: f64) -> bool {
        let depth = self.forward.dot(delta);
        // Reject behind the near plane or below 1/8 pixel in diameter.
        if depth + radius < 0.1 || depth > radius * self.focal * 16. {
            return false;
        }
        let [width, height] = self.viewport;
        let k = (depth + radius) / self.focal;
        let x = self.right.dot(delta);
        let y = self.up.dot(delta);
        x + radius >= -f64::from(self.center.0) * k
            && x - radius <= f64::from(width - self.center.0) * k
            && y + radius >= -f64::from(height - self.center.1) * k
            && y - radius <= f64::from(self.center.1) * k
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera() -> Frustum {
        Frustum {
            forward: Vec3::Z,
            right: Vec3::X,
            up: Vec3::Y,
            center: (30., 40.),
            focal: 100.,
            viewport: [100., 90.],
        }
    }

    #[test]
    fn near_and_pixel_limits() {
        let f = camera();
        assert!(f.visible(Vec3::ZERO, 0.125));
        assert!(!f.visible(Vec3::new(0., 0., -0.03), 0.125));
        // Diameter at depth 16 is exactly one eighth of a pixel.
        assert!(f.visible(Vec3::new(0., 0., 16.), 0.01));
        assert!(!f.visible(Vec3::new(0., 0., 16.01), 0.01));
    }

    #[test]
    fn asymmetric_viewport_edges() {
        let f = camera();
        // At depth 9 and radius 1, the far-face scale is 0.1.
        for (edge, outside) in [
            ((-4., 0.), (-4.01, 0.)),
            ((8., 0.), (8.01, 0.)),
            ((0., -6.), (0., -6.01)),
            ((0., 5.), (0., 5.01)),
        ] {
            assert!(f.visible(Vec3::new(edge.0, edge.1, 9.), 1.));
            assert!(!f.visible(Vec3::new(outside.0, outside.1, 9.), 1.));
        }
    }

    #[test]
    fn rotated_camera_uses_camera_axes() {
        let f = Frustum {
            forward: Vec3::X,
            right: Vec3::Y,
            up: Vec3::Z,
            ..camera()
        };
        assert!(f.visible(Vec3::new(9., -4., 0.), 1.));
        assert!(!f.visible(Vec3::new(9., -4.01, 0.), 1.));
        assert!(!f.visible(Vec3::new(-9., 0., 0.), 1.));
    }
}
