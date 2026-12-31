// Attach to the clone, so only the solver's accepted history is exported.
if self.damage.as_slice() == [100] && self.shape.features.len() == 2 && body == Body::Earth && gap < -SKIN {
    let v = |p: Vec3| format!("{} {} {}", p.x,p.y,p.z);
    let energy = |r: Vec3, vel: Vec3, l: Vec3| {
        let carry = body.surface_velocity(r);
        let vel = vel - carry;
        let w = props.inertia.inverse.apply(basis.local(l)) - basis.local(body.rotation().spin());
        let k = 0.5 * (props.mass * vel.dot(vel) + w.dot(props.inertia.body.apply(w)));
        let u = props.mass * ((r.len() - body.radius()) * (body.mu() / body.radius()) / r.len()
            - 0.5 * carry.dot(carry));
        format!("{k} {u}")
    };
    let mass = props.mass;
    let old = energy(unprojected,unprojected_v,old_momentum);
    let next = energy(local.r,local.v,attitude.momentum);
    let change = attitude.momentum - old_momentum;
    let linear = (local.v-unprojected_v)*mass;
    let point = self.points.first();
    let arm = point.map_or(Vec3::ZERO, |p| basis.world(p.arm));
    let n = point.map_or(Vec3::ZERO, |p| basis.world(p.normal));
    let start = start.filter(|_| crate::experiment());
    let prior = start.map_or(Vec3::ZERO,|s|s.previous(self,props.center,basis.local(arm)));
    let full = start.map_or(terrain,|s|s.incoming());
    let shape = self.shape.solids[0].piece.deformed(self.pose(0)).placed(props.center, |w|basis.world(w));
    let state = |p:Vec3,t:f64| {
        let g = |b:&crate::terrain::Terrain| p.len()-body.radius()-b.levels(body,p.normalized(),t).floor;
        format!("{} {}",g(full),g(terrain))
    };
    let before = state(unprojected+arm,time);
    let after = state(local.r+arm,time);
    let pre = if start.is_some() { state(prior,time-dt) } else { String::new() };
    let normal = v(n);
    let applied = (local.r-unprojected).len();
    let decision = if wall.is_some() {"material"} else {"ordinary"};
    self.projections.push(format!("audit,{time},{dt},{gap},{decision},{mass},{applied},{old},{next},{pre},{before},{after},{normal},{},{},{},{},{},{},{},{},{},{},{},{}",
        v(arm),v(prior),v(unprojected),v(local.r),v(linear),v(change),
        (linear-basis.world(total.force)).len(),(change-basis.world(total.torque)).len(),
        (change-arm.cross(linear)).len(),shape.witness(),result.touching,terrain.revision()));
}
