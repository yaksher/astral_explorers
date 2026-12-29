"""Recompute every proposed omission against stock on a disposable export."""


def audit(root, insert, hit):
    spin = "src/ground/spin.rs"
    g = "src/ground.rs"
    wall = (root / "src/contact/rim.rs").exists()
    insert(spin, "        center: Vec3,", "        props: Properties, dt: f64," +
           (" rim: Option<&contact::RimStart>," if wall else ""))
    for path, props in [(g, "props"), ("src/debris.rs", "self.props")]:
        insert(path, "                " + props + ".center,\n                &mut self.attitude,\n                self.gear_groups.view(self.gear),\n            )",
               "                " + props + ", dt," + (" rim," if wall else ""))
    insert(spin, "let dt = end.time - start.time;", "if !capture::enabled() { return None; }")
    insert(spin, "if arc.body != Body::Moon", "if !capture::enabled() { return false; }")
    insert(spin, "return Some(lower);", hit("reuse"))
    insert(spin, "ANCHOR.set(Some(fixed));", hit("fresh"))
    insert(spin, "            return rigid(basis).then_some(basis);", """
            if rigid(basis) {
                let first = self.gap(start, 0.);
                let last = self.gap(end, dt);
                assert!(first >= a && last >= b && a.min(b) > 0.01);
                assert!(!self.hull.carrying_load(start.time, first));
                let original = self.envelope(start, end, first.min(last.abs()) < contact::SKIN).0;
                assert_eq!(original.rate, envelope.rate);
                assert_eq!(original.curvature, envelope.curvature);
                let result = original.search((start.time, first), (end.time, last),
                    |_,_,_| -> Result<f64, ()> { panic!("unexpected interior probe") }).unwrap();
                assert_eq!(result, Reach::Clear);
                """ + hit("safe") + """
            }""")
    insert(spin, "self.clear_airborne(attitude);", """
            let patch = arc.contact_patch(self.radius(center), terrain).expect("missing patch");
            let gap = self.clearance(patch, arc.local.r, attitude.basis, center, gear);
            assert!(gap > 0.01 && !self.carrying_load(arc.time, gap));
            assert!(!buildings::nearby(arc.body, arc.local.r, arc.time, self.radius(center)));
            let mut original = self.clone();
            let mut pose = attitude.clone();
            let mut local = arc.local;
            let mut actuator = Gear::Missing;
            let mut groups = gear::GearGroups::default();
            let mut loss = [];
            let mut crush = contact::Crush::default();
            let mut pulses = [];
            assert_eq!(props.center, center);
            let result = original.solve(patch, &mut local, &mut pose, props, contact::Surface {
                terrain, wheel_brake: false, rover: None, end_gap: None, time: arc.time,
                dt, loss: &mut loss, crush: &mut crush, pulses: &mut pulses,
                gear: &mut actuator, groups: &mut groups, applied: Vec3::ZERO,
                field: impulse::Field::default()
            });
            assert!(!result.touching && actuator == Gear::Missing && groups.is_empty());
            assert_eq!(local.r,arc.local.r);
            assert_eq!(local.v,arc.local.v);
            """ + hit("empty_ok"))
    if wall:
        p = root / spin
        s = p.read_text().replace("original.solve(patch, &mut local, &mut pose, props,",
                                  "original.solve_from(patch, &mut local, &mut pose, props, rim,")
        p.write_text(s)
    insert(spin, "self.clear_airborne(attitude);", """
            assert!(bincode::serialize(&original).unwrap() == bincode::serialize(&*self).unwrap());
            assert!(bincode::serialize(&pose).unwrap() == bincode::serialize(&*attitude).unwrap());""", True)
    insert(g, "let rover = self.rover_drive(dt);", "spin::capture::stamp(arc, dt, &self.attitude, 1);")
    insert("src/debris.rs", "let surface = if let Some((patch, gap)) = measured {",
           "ground::spin::capture::stamp(*arc, dt, &self.attitude, 2);")
    p = root / g
    p.write_text(p.read_text().replace("mod spin;", "pub(super) mod spin;"))
    with (root / spin).open("a") as f:
        f.write("""
    pub(in crate::flight) mod capture {
        use super::*;
        pub fn enabled() -> bool {
            static APPLY: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| std::env::var_os("SPIN_APPLY").is_some());
            *APPLY
        }
        pub(in crate::flight) fn stamp(arc: Arc, dt: f64, a: &Attitude, role: u8) {
            if arc.body != Body::Moon { return; }
            let mut data = [0u64; 17];
            data[0] = arc.time.to_bits();
            data[1] = dt.to_bits();
            for (i,v) in [arc.local.r,arc.local.v,a.basis.nose,a.basis.right,a.momentum].iter().enumerate() {
                data[2+i*3..5+i*3].copy_from_slice(&[v.x,v.y,v.z].map(f64::to_bits));
            }
            eprintln!("pose,{role},{data:x?}");
        }
    }
    """)
