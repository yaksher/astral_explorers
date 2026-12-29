// Diagnostic only. Same pre-cut shot as the existing t04 central-load
// control. The parent actually enters split_wall before sampling the seam.
#[test]
fn inspect_real_tear() {
    use std::hash::Hasher;
    let mut f = Flight::try_new(&Craft::decode("KSP7 0 BaBa").unwrap()).unwrap();
    f.orbit_test();
    f.set_sas(false);
    f.attitude.momentum = Vec3::Z * 1000.;
    let impulse = Vec3::Z * 75000.;
    f.strike(Strike {
        slot: 1, arm: Vec3::ZERO, impulse,
        joules: 0.5 * impulse.dot(impulse) / f.mass(), work: 0.,
    });
    let mut end = CONTROL_DT;
    f.advance_loaded(VehicleStep::Sweep(&mut end), None);
    assert!(end < CONTROL_DT && f.stress.damage >= 1.);
    let (mass, v, spin, origin) = (f.mass(), f.vel, f.angular_momentum(), f.pos);
    let pulse = f.pending_work();
    f.break_attachments();
    assert_eq!(f.part_crush()[1].section, ShellSection::Fore);
    let other = f.piece(1);
    let p = (f.vel-v) * f.mass();
    let q = (other.vel-v) * other.mass();
    let l = (f.pos-origin).cross(p) + f.angular_momentum()
        + (other.pos-origin).cross(q) + other.angular_momentum();
    let dm = f.mass() + other.mass() - mass;
    let dw = f.pending_work() + other.pending_work() - pulse;
    eprintln!("TEAR,{end},{dm},{},{},{pulse},{dw}",(p+q).len(),(l-spin).len());
    let mut fingerprint = std::collections::hash_map::DefaultHasher::new();
    for k in 0..=2 {
        if k != 0 {
            f.step(CONTROL_DT);
        }
        fingerprint.write(&bincode::serialize(&f).unwrap());
        let mut gap = f64::INFINITY;
        for a in 0..f.body_count() {
            for b in a+1..f.body_count() {
                let (x,y) = (f.collider(a), f.collider(b));
                for i in 0..x.hull.solids().len() {
                    for j in 0..y.hull.solids().len() {
                        let (_,d) = encounter::support(x.test_piece(i),y.test_piece(j),f64::INFINITY).unwrap();
                        gap = gap.min(d);
                    }
                }
            }
        }
        eprintln!("TEAR_STATE,{k},{},{},{gap},{:016x}", f.time, f.body_count(), fingerprint.finish());
    }
}
