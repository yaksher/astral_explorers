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
