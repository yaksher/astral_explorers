// Only used by the isolated apron experiment. Include every potential lip
// in the projected footprint. Carving and flooding cannot raise this bound.
impl Terrain {
    pub(crate) fn apron_ceiling(&self, r: Vec3, time: f64, size: f64) -> Option<f64> {
        let body = Body::Earth;
        let fixed = body.rotation().carry(r.normalized(), -time);
        let radius = body.radius();
        let inner = r.len() - size;
        if inner <= 0. {
            return None;
        }
        // Radial projection has norm at most R / inner throughout the ball.
        let reach = size * radius / inner + 1e-6;
        if (fixed - Vec3::Y).len() * radius + reach >= APRON {
            return None;
        }
        let mut rise = 0.;
        let mut lip: f64 = 0.;
        for cut in self.cuts().iter().filter(|c| c.body == body) {
            match cut.profile {
                Profile::Impact if (fixed * radius - cut.center).len() <= cut.extent() + reach => {
                    rise += 0.28 * cut.depth;
                }
                Profile::Trough(_) => lip = lip.max(0.1 * cut.depth),
                _ => {}
            }
        }
        Some(rise + lip)
    }
}
