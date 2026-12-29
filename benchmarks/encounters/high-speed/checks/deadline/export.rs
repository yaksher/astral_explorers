// Include inside a test-only module in the private copy of intercraft.rs.
use super::*;
use std::io::Write;

pub(super) fn observe(start: &Flight, end: &Flight, sweep: &str) {
    let Ok(raw) = std::env::var("CHECK_UNTIL") else {
        return;
    };
    let t: f64 = raw.parse().unwrap();
    if !(start.time < t && t <= end.time && start.body_count() == end.body_count()) {
        return;
    }
    // Never mutate or reuse the solver's active workspace. Reconstruct
    // every body, including those rejected by coarse candidate generation.
    let mut w = Workspace::default();
    w.reset_proxies(start);
    let dt = end.time - start.time;
    let output = std::path::PathBuf::from(std::env::var_os("FAST_OUT").unwrap());
    let mut file =
        std::io::BufWriter::new(std::fs::File::create_new(output.join("motion.csv")).unwrap());
    writeln!(file,"source,start,end,until,owner,to,index,slot,x,y,z,hx,hy,hz,vx,vy,vz,sx,sy,sz,rx,ry,rz,rotation_speed,sag,drift,turn,excursion,shift_bound,turn_bound,bulk_spin,bend,radius,dx,dy,dz,burn,jump,evx,evy,evz,epad,projected,folded,unloads,air,swinging,vibrating,coast,asymmetric,band,step,mode,ak,bk,ck,mass_before,mass_after,offset_before,offset_after").unwrap();
    let xyz = |v: Vec3| format!("{},{},{}", v.x, v.y, v.z);
    for id in 0..start.body_count() {
        w.build_proxy(id, start, end, dt);
        let body = start.collider(id);
        let to = start.trial_id(end, id);
        let next = end.collider(to);
        let bound = &w.sweeps[id];
        let [shift, turn_bound] = next.hull.excursion;
        let asymmetric = matches!(bound.free, Some(swing::FreeTurn::Asymmetric { .. }));
        let (mode, coeffs) = match &bound.free {
            Some(swing::FreeTurn::Symmetric(_)) => ("symmetric", [0.; 3]),
            Some(swing::FreeTurn::Asymmetric { extra, .. }) => ("asymmetric", extra.map(Vec3::len)),
            None => ("quadratic", [0.; 3]),
        };
        for proxy in &w.solids[bound.solids.clone()] {
            let (velocity, pad) = proxy.envelope(&body, bound, dt);
            let (drift, turn) = body.flex_curve(next.field, proxy.slot);
            let center = proxy.path.center + proxy.center;
            let start_fields = format!(
                "{sweep},{},{},{t},{id},{to},{},{},{},{},{},{},{}",
                start.time,
                end.time,
                proxy.feature.index(),
                proxy.slot,
                xyz(center),
                xyz(proxy.half),
                xyz(proxy.path.velocity),
                xyz(proxy.path.spin),
                xyz(proxy.center)
            );
            let rotation = format!(
                "{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                proxy.rotation_speed,
                proxy.sag,
                drift.len(),
                turn.len(),
                bound.excursion,
                shift,
                turn_bound,
                body.spin.len(),
                bound.bend.len(),
                body.hull.radius(body.props.center),
                xyz(bound.drift),
                bound.burn.len(),
                bound.flex_jump,
                xyz(velocity),
                pad
            );
            writeln!(file,"{start_fields},{rotation},{},{},{},{},{},{},{},{asymmetric},{},{},{mode},{},{},{},{},{},{},{}",
                bound.projected,bound.folded,bound.unloads,bound.air_dv.is_some(),proxy.swinging,
                proxy.vibrating,next.coast.is_some(),encounter::SUPPORT_BAND,
                crate::craft::structure::RESPONSE_STEP,coeffs[0],coeffs[1],coeffs[2],
                body.props.mass,next.props.mass,body.props.center.len(),next.props.center.len()).unwrap();
        }
    }
    file.flush().unwrap();
}
