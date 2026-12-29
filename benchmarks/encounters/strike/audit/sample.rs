//! Independent placement and angular coverage. Only the terrain lookup and
//! body coordinate convention come from the linked game library.
use astral_explorers::{
    flight::{Body, Vec3},
    terrain::Terrain,
};
use std::{
    collections::BTreeMap,
    env,
    f64::consts::TAU,
    fs,
    io::{self, BufRead, Write},
    path::Path,
};

fn number(s: &str) -> f64 {
    let x: f64 = s.parse().unwrap();
    assert!(x.is_finite());
    x
}
fn vec(cols: &[&str], p: usize) -> Vec3 {
    Vec3::new(number(cols[p]), number(cols[p + 1]), number(cols[p + 2]))
}
struct Shape {
    c: Vec3,
    a: Vec3,
    u: Vec3,
    v: Vec3,
    l: f64,
    b: f64,
    t: f64,
}
impl Shape {
    fn new(c: Vec3, a: Vec3, l: f64, b: f64, t: f64) -> Self {
        assert!((a.len() - 1.).abs() < 1e-8 && l > 0. && t >= 0. && b >= 0.);
        let a = a.normalized();
        let k = [Vec3::X, Vec3::Y, Vec3::Z]
            .into_iter()
            .min_by(|i, j| a.dot(*i).abs().total_cmp(&a.dot(*j).abs()))
            .unwrap();
        let u = a.cross(k).normalized();
        Self {
            c,
            a,
            u,
            v: a.cross(u),
            l,
            b,
            t,
        }
    }
    fn point(&self, f: f64, r: f64, sin: f64, cos: f64) -> Vec3 {
        self.c
            + self.a * ((f - 0.5) * self.l)
            + (self.u * cos + self.v * sin) * (r * (self.b + f * (self.t - self.b)))
    }
}
struct Site {
    kind: &'static str,
    ring: usize,
    i: usize,
    f: f64,
    r: f64,
    sin: f64,
    cos: f64,
}
fn sites() -> Vec<Site> {
    let mut list = Vec::new();
    let mut ring = |kind, n, ring, f, r| {
        for i in 0..n {
            let (sin, cos) = (TAU * (i as f64 + 0.375) / n as f64).sin_cos();
            list.push(Site {
                kind,
                ring,
                i,
                f,
                r,
                sin,
                cos,
            });
        }
    };
    for j in 0..2 {
        ring("center", 1, j, j as f64, 0.);
        ring("rim", 257, j, j as f64, 1.);
        for (i, r) in [0.25, 0.5, 0.875, 0.98].into_iter().enumerate() {
            ring("cap", 33, 4 * j + i, j as f64, r);
        }
    }
    for (i, f) in [0.02, 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875, 0.98]
        .into_iter()
        .enumerate()
    {
        ring("side", 33, i, f, 1.);
    }
    assert_eq!(list.len(), 1077);
    list
}
struct Field<'a> {
    body: Body,
    origin: Vec3,
    bed: &'a Terrain,
    time: f64,
}
impl Field<'_> {
    fn gap(&self, point: Vec3) -> f64 {
        let p = self.origin + point;
        let floor = self
            .bed
            .surface(self.body, p.normalized(), self.time)
            .floor(self.body);
        let gap = p.len() - self.body.radius() - floor;
        assert!(gap.is_finite());
        gap
    }
}
fn load(dir: &Path) -> (Body, Vec3, BTreeMap<usize, Terrain>) {
    let text = fs::read_to_string(dir.join("frame.csv")).unwrap();
    let cols: Vec<_> = text.lines().nth(1).unwrap().split(',').collect();
    let body = match cols[1] {
        "Moon" => Body::Moon,
        "Earth" => Body::Earth,
        _ => panic!("unsupported body"),
    };
    assert_eq!(body.radius(), number(cols[5]));
    let mut beds = BTreeMap::new();
    for f in fs::read_dir(dir.join("beds")).unwrap() {
        let p = f.unwrap().path();
        let i = p
            .file_stem()
            .unwrap()
            .to_str()
            .unwrap()
            .parse::<usize>()
            .unwrap();
        let bytes = fs::read(p).unwrap();
        let terrain = Terrain::decode(&bytes).unwrap();
        assert_eq!(terrain.encode(), bytes);
        assert!(beds.insert(i, terrain).is_none());
    }
    (body, vec(&cols, 2), beds)
}
fn lines(dir: &Path, name: &str) -> impl Iterator<Item = String> {
    io::BufReader::new(fs::File::open(dir.join(name)).unwrap())
        .lines()
        .map(Result::unwrap)
        .skip(1)
}
fn minimum<'a>(shape: &Shape, field: &Field, grid: &'a [Site]) -> (f64, &'a Site, Vec3) {
    let mut best = (f64::INFINITY, &grid[0], Vec3::ZERO);
    for site in grid {
        let q = shape.point(site.f, site.r, site.sin, site.cos);
        let gap = field.gap(q);
        if gap < best.0 {
            best = (gap, site, q);
        }
    }
    best
}
mod cover;
fn main() {
    let args: Vec<_> = env::args().collect();
    let dir = Path::new(&args[1]);
    let (body, origin, beds) = load(dir);
    if args.len() == 3 {
        match args[2].as_str() {
            "query" => {
                let grid = sites();
                for line in io::stdin().lock().lines() {
                    let line = line.unwrap();
                    let p: Vec<_> = line.split_whitespace().collect();
                    let field = Field {
                        body,
                        origin,
                        time: number(p[1]),
                        bed: &beds[&p[0].parse::<usize>().unwrap()],
                    };
                    match p.len() {
                        5 => println!("{}", field.gap(vec(&p, 2))),
                        11 => {
                            let shape = Shape::new(
                                vec(&p, 2),
                                vec(&p, 5),
                                number(p[8]),
                                number(p[9]),
                                number(p[10]),
                            );
                            let (gap, _, _) = minimum(&shape, &field, &grid);
                            println!("{gap}");
                        }
                        _ => panic!("invalid query"),
                    }
                }
            }
            "cover" => cover::run(body, origin, &beds),
            "omega" => println!("{}", body.angular_speed()),
            _ => panic!("unknown operation"),
        }
        return;
    }
    let mut out = io::BufWriter::new(io::stdout().lock());
    let grid = sites();
    let mut frames = lines(dir, "frames.csv");
    writeln!(
        out,
        "step,owner,index,bed,legacy_m,support_m,grid_m,kind,ring,i,x,y,z"
    )
    .unwrap();
    for row in lines(dir, "path.csv") {
        let frame = frames.next().unwrap();
        let p: Vec<_> = row.split(',').collect();
        let f: Vec<_> = frame.split(',').collect();
        assert_eq!([p[1], p[5], p[27], p[4], p[3]], f[..5]);
        if p[41] == "free" || p[4] == "target" {
            continue;
        }
        let shape = Shape::new(
            vec(&p, 8),
            vec(&p, 29),
            number(p[32]),
            number(p[33]),
            number(p[34]),
        );
        let t = number(p[3]);
        // Evaluate one set of rays on all distinct views of this sample.
        let mut ids = [0usize; 4];
        for j in 0..4 {
            ids[j] = f[5 + j].parse().unwrap();
        }
        ids.sort_unstable();
        for (j, id) in ids.into_iter().enumerate() {
            if j > 0 && id == ids[j - 1] {
                continue;
            }
            let field = Field {
                body,
                origin,
                time: t,
                bed: &beds[&id],
            };
            let legacy = field.gap(vec(&p, 42));
            let support = field.gap(vec(&p, 17));
            if id == f[8].parse::<usize>().unwrap() {
                assert_eq!(field.bed.revision(), p[36].parse::<usize>().unwrap());
                assert!(
                    (legacy - number(p[38])).abs() < 1e-7,
                    "{} recorded {:?} got {legacy}",
                    p[1],
                    p[38]
                );
            }
            let (gap, site, q) = minimum(&shape, &field, &grid);
            writeln!(
                out,
                "{},{},{},{id},{legacy},{support},{gap},{},{},{},{},{},{}",
                p[1], p[5], p[27], site.kind, site.ring, site.i, q.x, q.y, q.z
            )
            .unwrap();
        }
    }
    assert!(frames.next().is_none());
    out.flush().unwrap();
}
