// Read-only dense rings on every requested pose, without v1's height gates.
// Add inside a private flight::ground::fast_ground copy for test access.
#[test]
fn bed_rays() {
    use std::io::{BufRead, BufReader, BufWriter};
    let p = PathBuf::from(std::env::var_os("BED_RAYS").unwrap());
    let mut out = BufWriter::new(fs::File::create_new(p.join("rays.csv")).unwrap());
    let rows = |name: &str| BufReader::new(fs::File::open(p.join(name)).unwrap()).lines().skip(1);
    let frame = rows("frame.csv").next().unwrap().unwrap();
    let frame = frame.split(',').collect::<Vec<_>>();
    let body = match frame[1] {
        "Moon" => Body::Moon,
        "Earth" => Body::Earth,
        _ => panic!(),
    };
    let vec3 = |r: &[&str], i: usize| {
        Vec3::new(r[i].parse().unwrap(), r[i+1].parse().unwrap(), r[i+2].parse().unwrap())
    };
    let origin = vec3(&frame, 2);
    let n = fs::read_dir(p.join("beds")).unwrap().count();
    let beds: Vec<_> = (0..n).map(|i|
        Terrain::decode(&fs::read(p.join(format!("beds/{i}.bin"))).unwrap()).unwrap()
    ).collect();
    let natural = Terrain::default();
    let mut interesting = std::collections::BTreeSet::<i32>::new();
    for line in rows("events.csv") {
        let line = line.unwrap();
        let e = line.split(',').collect::<Vec<_>>();
        let id = e[1].parse::<i32>().unwrap();
        if matches!(e[4], "arrival" | "edit" | "pair-in" | "pair-out") {
            interesting.extend((id-20)..=(id+2));
        }
    }
    let all = std::env::var_os("BED_ALL").is_some();
    writeln!(out,"step,owner,index,stage,part,time_s,selected,full,substrate,patch,legacy,support_selected,support_full,selected_min,full_min,substrate_min,prior_min,post_at_prior,prior_at_post,idx,rx,ry,rz,fx,fy,fz,natural").unwrap();
    let mut previous = 0;
    let mut before = 0;
    let mut prev_step = -1;
    for (line, frame) in rows("path.csv").zip(rows("frames.csv")) {
        let (line, frame) = (line.unwrap(), frame.unwrap());
        let r = line.split(',').collect::<Vec<_>>();
        let s = frame.split(',').collect::<Vec<_>>();
        for (i,j) in [(1,0),(5,1),(27,2),(4,3),(3,4)] { assert_eq!(r[i],s[j]); }
        if r[41] == "free" || r[4] == "target" { continue; }
        let id = r[1].parse::<i32>().unwrap();
        let parse = |i: usize| r[i].parse::<f64>().unwrap();
        let index = |i: usize| s[i].parse::<usize>().unwrap();
        let (sel, full, sub) = (index(5), index(6), index(7));
        if prev_step != id {
            before = previous;
            previous = full;
            prev_step = id;
        }
        if !all && !interesting.contains(&id) { continue; }
        let t = parse(3);
        let ray = |point: Vec3, terrain: &Terrain|
            point.len() - body.radius() - terrain.levels(body,point.normalized(),t).floor;
        let height = |point: Vec3, bed: usize| ray(point, &beds[bed]);
        let center = vec3(&r,8) + origin;
        let axis = vec3(&r,29);
        let u = axis.cross(if axis.z.abs() < 0.9 { Vec3::Z } else { Vec3::X }).normalized();
        let v = axis.cross(u);
        let (length,base,top)=(parse(32),parse(33),parse(34));
        let support = vec3(&r,17) + origin;
        let mut sites = Vec::with_capacity(418);
        for (sign, radius) in [(-1.,base), (1.,top)] {
            let c = center + axis*(0.5*sign*length);
            sites.push(c);
            for i in 0..128 {
                let (sa,ca)=(std::f64::consts::TAU*f64::from(i)/128.).sin_cos();
                let radial = u*ca + v*sa;
                sites.push(c + radial*radius);
                if i%4==0 {
                    sites.push(c+radial*(0.5*radius));
                    if sign<0. {
                        for x in [0.25,0.5,0.75] {
                            sites.push(c+axis*(x*length)+radial*(radius+x*(top-radius)));
                        }
                    }
                }
            }
        }
        assert_eq!(sites.len(),418);
        let minimum = |bed:usize| sites.iter().enumerate()
            .map(|(i,&q)| (height(q,bed),i))
            .min_by(|a,b| a.0.total_cmp(&b.0)).unwrap();
        let f=minimum(full);
        let b=if full==sub {f} else {minimum(sub)};
        let m=if sel==full {f} else {assert_eq!(sel,sub); b};
        let prior=if before==full {f} else {minimum(before)};
        let q=sites[f.1];
        let fixed=body.rotation().carry(q.normalized(),-t)*body.radius();
        let delta=q-origin;
        writeln!(out,"{},{},{},{},{},{t},{sel},{full},{sub},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{},{}",
                 id,r[5],r[27],r[4],r[6],r[20],r[38],height(support,sel),height(support,full),
                 m.0,f.0,b.0,prior.0,height(sites[prior.1],full),height(q,before),f.1,delta.x,delta.y,
                 delta.z,fixed.x,fixed.y,fixed.z,ray(q,&natural)).unwrap();
    }
    out.flush().unwrap();
}
