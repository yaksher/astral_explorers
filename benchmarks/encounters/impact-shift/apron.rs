// Private experiment inserted into contact/rim.rs. Retain the *incoming*
// edits in bed, even when the high-energy solve reads the substrate.
impl Hull {
    pub(in crate::flight) fn apron_start(
        &self,
        arc: super::super::Arc,
        center: Vec3,
        basis: Basis,
        gear: Gear,
        full: &Terrain,
        high: bool,
    ) -> Option<RimStart> {
        if arc.body != Body::Earth || !high || gear != Gear::Missing
            || full.revision() == 0 || self.damage.as_slice() != [100]
            || self.shape.solids.len() != 1 || self.shape.features.len() != 2
            || !self.shape.frames[0].tank()
            || self.shape.features.iter().any(|f| f.gear.is_some() || f.fin.is_some() || f.radius <= 0.)
            || self.shape.features[0].radius != self.shape.features[1].radius
        {
            return None;
        }
        Some(RimStart {
            slot: 0,
            pose: self.pose(0),
            shape: self.shape.clone(),
            basis,
            center,
            position: arc.local.r,
            time: arc.time,
            bed: full.clone(),
        })
    }
}

pub(super) enum Apron {
    Ordinary,
    Clear,
    Crossing(Hit),
}

impl RimStart {
    #[inline(never)]
    pub(super) fn apron(
        &self, hull: &Hull, local: &State, attitude: &Attitude,
        props: Properties, Step { time, dt, field, terrain }: Step<'_>,
    ) -> Apron {
        let body = Body::Earth;
        if !(dt > 0. && (time - self.time - dt).abs() <= 1e-12)
            || !terrain.same_snapshot(self.bed.for_contact(true))
            || !std::sync::Arc::ptr_eq(&self.shape, &hull.shape)
        {
            return Apron::Ordinary;
        }
        let basis = attitude.basis;
        let up = local.r.normalized();
        let solid = self.shape.solids[0].piece.deformed(hull.pose(0))
            .placed(props.center, |d| basis.world(d));
        let (offset, radius) = solid.bounds();
        let Some(ceiling) = self.bed.apron_ceiling(local.r, time, offset.len()+radius) else {
            return Apron::Ordinary;
        };
        // A supporting plane is a lower bound throughout the convex hull,
        // including the barrel, not just the two end circles.
        let lower = local.r.len() - body.radius() + solid.support(up * -1.).dot(up);
        if lower > ceiling + SKIN {
            return Apron::Clear;
        }
        if hull.stamp.is_some() || lower < -MAX_TRAVEL {
            return Apron::Ordinary;
        }
        let gap = |bed:&Terrain,p:Vec3,t:f64| p.len() - body.radius()
            - bed.levels(body,p.normalized(),t).floor;
        let mut best = None;
        let mut low = -RESPONSE_GAP;
        for feature in &self.shape.features {
            let (site, frame) = self.shape.posed(feature, &hull.poses, Gear::Missing.pose());
            let arm = site.nearest(basis.local(local.r) - props.center, &frame);
            let hub = site.at - props.center;
            let radial = arm - site.at;
            if (local.r + basis.world(arm - props.center)).len() > body.radius() + ceiling + SKIN {
                continue;
            }
            let mut angle = 0.;
            let mut step = std::f64::consts::TAU/32.;
            let mut probe = |a:f64| {
                let arm = hub + radial.rotated(frame.axis, a);
                let p = local.r + basis.world(arm);
                let d = gap(terrain,p,time);
                if d < low {
                    low = d;
                    best = Some((arm,p,site.radius));
                    true
                } else { false }
            };
            let mut found = false;
            for i in 0..32 {
                let a = i as f64 * step;
                if probe(a) {angle = a; found = true;}
            }
            if found {
                for _ in 0..14 {
                    step *= 0.5;
                    for a in [angle - step, angle + step] {
                        if probe(a) {angle = a;}
                    }
                }
            }
        }
        let Some((arm,p,radius)) = best else {return Apron::Ordinary;};
        let now = hull.pose(0);
        let material = now.inverse_direction(arm + props.center - now.point(Vec3::ZERO));
        let then = self.position + self.basis.world(self.pose.point(material) - self.center);
        let prior = gap(terrain,then,self.time);
        if !(prior > SKIN && low >= -MAX_TRAVEL && (p-then).len() <= MAX_TRAVEL
            && gap(&self.bed,then,self.time)>SKIN && gap(&self.bed,p,time) < -RESPONSE_GAP) {
            return Apron::Ordinary;
        }
        let up = p.normalized();
        let east = up.clockwise().normalized();
        let north = up.cross(east);
        let slope = |u| (gap(terrain,p+u*0.01,time)-gap(terrain,p-u*0.01,time))*50.;
        let normal = (up + east * slope(east) + north * slope(north)).normalized();
        let spin = attitude.omega(props.inertia) - basis.local(body.rotation().spin());
        let v = local.v - body.surface_velocity(local.r)
            + basis.world(spin.cross(arm) + field.at(0,arm + props.center));
        if v.dot(normal) >= -MIN_SPEED {return Apron::Ordinary;}
        Apron::Crossing(Hit {arm,normal:basis.local(normal),slot:0,radius,delta:up*(1e-9-low)})
    }
}
