// Appended to the private 21-impact-depth observer. All sweep attribution
// is local to the current cast, before any simultaneous events are resolved.
thread_local! {
    static ROUTE: std::cell::Cell<(&'static str,f64,f64,f64)> =
        const { std::cell::Cell::new(("cast", 0., 0., 0.)) };
}

pub(super) fn route(tag: &'static str, alignment:f64, opening:f64, start_depth:f64) {
    ROUTE.set((tag,alignment,opening,start_depth));
}

pub(super) fn note(line:String) {
    let mut lock = RECORD.lock().unwrap();
    let Some(s) = lock.as_mut() else { return };
    writeln!(s.audit, "{},{},{}", s.tick, s.seq, line).unwrap();
}

pub(super) fn cast(start:f64, dt:f64, hit:Touch, supported:bool, projected:[bool;2],
                   prior:bool, path:bool, earliest:f64, limit:f64, finish:f64) {
    let (route, dot, opening, depth) = ROUTE.get();
    note(format!("cast,{start},{dt},{},{},{supported},{},{},{prior},{path},{earliest},{limit},{route},{dot},{opening},{depth},{finish},{}",
        hit.time, hit.penetration, projected[0], projected[1], vector(hit.normal)));
}

pub(super) fn constraints(world:&Flight, phase:&str, dt:f64, rows:&[Constraint], mutual:usize,
                          motion:&[Motion], iterations:usize, sustained:bool) {
    if !(0.87..1.06).contains(&world.time) { return }
    for (i,c) in rows.iter().enumerate() {
        let [a,b] = c.ids;
        if !(a==27 || a==29 || b==27 || b==29) { continue }
        let n=c.hit.normal;
        note(format!("{phase},{},{dt},{sustained},{iterations},{a},{b},{},{},{},{},{},{},{},{},{},{},{},{},{}",
          world.time, i<mutual, c.hit.penetration,c.closing(), -c.relative(motion).dot(n),
          c.rebound, c.push, c.loss, vector(n), vector(c.impulse()),vector(c.hit.arm_a),
          vector(c.hit.arm_b),vector(motion[a].vel),vector(motion[b].vel)));
    }
}

pub(in crate::flight) fn state(mass:f64, p:Vec3,v:Vec3,spin:Vec3,basis:Basis,
                                inertia:Tensor,center:Vec3) -> String {
    let w = basis.local(spin - Body::Earth.rotation().spin());
    let rot = 0.5*w.dot(inertia.apply(w));
    let u = v-Body::Earth.surface_velocity(p);
    format!("{mass},{},{},{},{},{},{},{},{},{},{},{}",vector(p), vector(v), vector(spin),
        vector(basis.right),vector(basis.nose),vector(center),vector(inertia.apply(Vec3::X)),
        vector(inertia.apply(Vec3::Y)),vector(inertia.apply(Vec3::Z)), mass*0.5*u.dot(u),rot)
}
