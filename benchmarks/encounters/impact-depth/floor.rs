// Insert at the end of Hull::solve_from in the private build.
// Carry this record with the hull through clone, retry and acceptance.
if gap < -0.001 || (local.r - unprojected).len() > 0.001 {
    let v = |x: Vec3| format!("{} {} {}", x.x, x.y, x.z);
    let levels = terrain.levels(body, unprojected.normalized(), time);
    let (normal, height) = patch.tangent(unprojected);
    let primary = body.center(time);
    let mut min_floor = f64::INFINITY;
    let mut count = 0;
    // Actual floor beneath a sampling of each circular shell's wall.
    // Do this independently of the local tangent used for the solve.
    if gap < -0.1 && result.touching {
        for solid in self.solids() {
            let shape = super::intercraft::placed(
                solid.piece, self.pose(solid.slot), props.center, basis);
            shape.sample_wall(|arm| {
                let p = unprojected + arm;
                let level = terrain.levels(body, p.normalized(), time);
                min_floor = min_floor.min(p.len() - body.radius() - level.floor);
                count += 1;
            });
        }
    }
    self.projections.push(format!(
        "{time},{dt},{gap},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{count},{min_floor},{}",
        result.touching, result.damaged, continuous, wall.is_some(), buildings.len(),
        v(unprojected + primary.r),v(position + primary.r),v(local.r + primary.r),
        v(unprojected_v + primary.v), v(local.v + primary.v), v(basis.world(total.force)),
        v(normal), height, levels.floor, levels.height, terrain.revision(), props.mass,
        v(props.center),v(basis.right),v(basis.nose), self.points.len(),
        self.points.iter().filter(|p|p.separating).count(),
        self.points.first().map(|p| v(basis.world(p.arm))).unwrap_or_default()
    ));
}
