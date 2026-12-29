"""Augment the existing private ground observer. Do not modify the live solver."""
def adapt(base, edit):
    src = base / "src"
    edit(src / "debris.rs",
         ("let terrain = terrain.for_contact(self.high_energy(arc));", """
            let full = terrain;
            let frozen = self.high_energy(arc);
            let terrain = terrain.for_contact(frozen);"""),
         ("let incoming = ground::fast_ground::loose(self, arc, terrain, dt);", """
            let mut incoming = ground::fast_ground::loose(self, arc, terrain, dt);
            incoming.full = full.clone();
            incoming.frozen = Some(frozen);"""))
    edit(src / "ground/capture.rs",
         ("    spin: Vec3,", """    spin: Vec3,
    momentum: Vec3,
    mass: f64,
    high: bool,"""),
         ("    terrain: Terrain,", """    terrain: Terrain,
    pub(in crate::flight) full: Terrain,
    pub(in crate::flight) frozen: Option<bool>,"""),
         ("        spin: view.spin,", """        spin: view.spin,
        momentum: view.basis.world(view.props.inertia.body.apply(view.basis.local(view.spin))),
        mass: view.props.mass,
        high: {
            let v = arc.local.v - arc.body.surface_velocity(arc.local.r);
            let w = view.basis.local(view.spin - arc.body.rotation().spin());
            view.props.mass * v.dot(v) + w.dot(view.props.inertia.body.apply(w)) >= 500000.
        },"""),
         ("        terrain: terrain.clone(),", """        terrain: terrain.clone(),
        full: terrain.clone(),
        frozen: None,"""),
         ("    sample(\n        terrain,\n        f.time - dt,", """    let mut result = sample(
        terrain,
        f.time - dt,"""),
         ("    )\n}\n\npub(in crate::flight) fn after_pilot", """    );
    result.full = f.terrain.clone();
    result.frozen = Some(high);
    result
}

pub(in crate::flight) fn after_pilot"""),
         ("    f.probe.push(Shared::new(before));", """    let frozen = before.frozen;
    f.probe.push(Shared::new(before));"""),
         ('let mut after = pilot(f, 0., false);', '''let mut after = pilot(f, 0., false);
        after.frozen = frozen;'''),
         ("    d.probe.push(Shared::new(before));", """    let full = before.full.clone();
    let frozen = before.frozen;
    d.probe.push(Shared::new(before));"""),
         ("let mut after = loose(d, arc, terrain, 0.);", """let mut after = loose(d, arc, terrain, 0.);
        after.full = full;
        after.frozen = frozen;"""),
         ("    pairs: Output,", """    pairs: Output,
    frames: Output,
    dir: std::path::PathBuf,
    beds: Vec<Terrain>,"""),
         ("        let mut result = Self {", """        let frames = create("frames.csv",
            "step,owner,index,stage,time_s,selected,full,substrate,v1,high,frozen,x,y,z,vx,vy,vz,wx,wy,wz,lx,ly,lz,mass,drift_x,drift_y,drift_z,turn_x,turn_y,turn_z");
        let dir = dir.join("beds");
        fs::create_dir(&dir).unwrap();
        let mut result = Self {
            frames,
            dir,
            beds: vec![],"""),
         ("        let name = &self.name;", """        let mut archive = |bed: &Terrain| {
            if let Some(id) = self.beds.iter().position(|b| b.same_snapshot(bed)) {
                return id;
            }
            let id = self.beds.len();
            self.beds.push(bed.clone());
            let data = bed.encode();
            assert_eq!(Terrain::decode(&data).unwrap().encode(), data);
            fs::write(self.dir.join(format!("{id}.bin")), data).unwrap();
            id
        };
        let full = archive(&row.full);
        let substrate = archive(row.full.for_contact(true));
        let v1 = archive(&row.terrain);
        let name = &self.name;"""),
         ("                let form = Frustum::from(s.piece);", """                let high = row.frozen.unwrap_or(p.high);
                let selected = if high { substrate } else { full };
                let frozen = row.frozen.is_some();
                writeln!(self.frames,"{step},{id},{},{stage},{time},{selected},{full},{substrate},{v1},{high},{frozen},{},{},{},{},{},{},{}",
                    s.index,triple(arc.local.r),triple(arc.local.v),triple(p.spin),
                    triple(p.momentum),p.mass,triple(s.drift),triple(s.turn)).unwrap();
                let form = Frustum::from(s.piece);"""),
         ("        self.path.flush().unwrap();", """        self.frames.flush().unwrap();
        self.path.flush().unwrap();"""))


def instrument(base, edit, ground):
    # The stock observer expects the original calls. Translate just the new
    # final parameter in the private copy while adding the old probes.
    files = [
        (base/'src/flight.rs','self.contact_step(elapsed, applied, high_energy'),
        (base/'src/debris.rs','let settled = self.contact(&mut arc, dt, terrain, applied, measured'),
    ]
    cleaner = (base/'src/contact/rim.rs').is_file()
    changed = cleaner or 'fn rim_start(' in (base/'src/contact.rs').read_text()
    if changed:
        for p,call in files:
            edit(p,(call+', rim.as_ref());',call+');'))
    ground.instrument(base)
    if changed:
        for p,call in files:
            edit(p,(call+');',call+', rim.as_ref());'))
        proof = base/('src/contact/rim.rs' if cleaner else 'src/contact.rs')
        anchor = 'Some(Hit {' if cleaner else 'Some((arm, basis.local(normal), slot, radius, delta))'
        report = '''
                if std::env::var_os("BED_DISABLE").is_some() {
                    return None;
                }
                let chord = surface_gap(p - v * dt);
                let closing = -v.dot(normal);
                let fmt = |p:Vec3| format!("{},{},{}",p.x,p.y,p.z);
                eprintln!("RIM,{},{time},{slot},{prior},{chord},{low},{gap},{closing},{},{},{},{},{},{}",
                    start.time,fmt(then),fmt(p),fmt(delta),fmt(basis.world(arm)),fmt(normal),fmt(v));
                '''
        if cleaner:
            report = report.replace("start.time", "self.time")
            edit(proof,("    pub dt: f64,", "    pub dt: f64,\n    pub gap: f64,"),
                ("            dt,\n            field,", "            dt,\n            gap,\n            field,"))
            edit(base/'src/contact.rs',("rim::Step {", "rim::Step {gap,"))
        edit(proof, (anchor,report+anchor))
        edit(base/'src/contact.rs',('self.fold_center = Some(approach + basis.local(shift));','''
        eprintln!("FOLD,{},{folding},{gap},{},{},{}",arc.time,shift.x,shift.y,shift.z);
        self.fold_center = Some(approach + basis.local(shift));'''))
    adapt(base,edit)
