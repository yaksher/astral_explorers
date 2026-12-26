//! Rocket hardware in bearing coordinates. The thrust frame stays with
//! the stage. Each pump set and lined bell turns with its own socket.
use super::*;
use crate::draw::mix;

const ALLOY: u32 = 0xbeb9aaff;
const TITANIUM: u32 = 0x837e7aff;
const CARBON: u32 = 0x302f34ff;
const BRASS: u32 = 0xdfa35aff;
const BRONZE: u32 = 0x995135ff;
const CERAMIC: u32 = 0xe1d9caff;
const BLUED: u32 = 0x39495bff;

// Interpolate fittings on the actual mesh, including the pleats of a
// damaged nozzle. Station zero is the throat and station 16 is the lip.
const STEPS: usize = 16;
struct Wall {
    crushed: bool,
    neck: f32,
    length: f32,
    radii: [f32; STEPS + 1],
}

impl Wall {
    fn new(h: f32, neck: f32, crush: f32, profile: impl Fn(f32) -> f32) -> Self {
        let dent = (crush / (h + crush)).min(0.22);
        Self {
            crushed: crush > 0.,
            neck,
            length: h - neck,
            radii: std::array::from_fn(|i| {
                let r = profile(i as f32 / STEPS as f32);
                if i % 2 == 0 { r } else { r * (1. - dent) }
            }),
        }
    }

    fn depth(&self, t: f32) -> f32 {
        self.neck + t * self.length
    }

    fn radius(&self, t: f32) -> f32 {
        let u = t * STEPS as f32;
        let i = (u as usize).min(STEPS - 1);
        let [a, b] = [self.radii[i], self.radii[i + 1]];
        a + (b - a) * (u - i as f32)
    }

    fn surface(&self, angle: f32, t: f32, lift: f32) -> V {
        at(angle, self.depth(t), self.radius(t) + lift)
    }

    fn hoop(&self, b: &mut Builder, t: f32, half: f32, rise: f32, paint: u32) {
        let edge = |u, offset, color| (self.depth(u), self.radius(u) + offset, color);
        b.lathe(&[
            edge(t - half, 0., mix(paint, PANEL, 0.35)),
            edge(t - half * 0.62, rise, paint),
            edge(t + half * 0.62, rise, mix(paint, BLACK, 0.55)),
            edge(t + half, 0., 0),
        ]);
    }

    // Narrow axial seams on a sheet extension or tube jacket.
    fn seams(&self, b: &mut Builder, start: usize, count: usize, color: u32) {
        for i in 0..count {
            let a = i as f32 * TAU / count as f32;
            let edge = |j: usize| {
                (
                    self.depth(j as f32 / STEPS as f32),
                    self.radii[j] * if j == STEPS { 1. } else { 1.007 },
                    a,
                    0.019,
                    color,
                )
            };
            for j in start..STEPS {
                b.strip(edge(j), edge(j + 1), 1);
            }
        }
    }

    // Share the rings within each material so specular highlights follow the
    // contour. Keep a hard edge either side of a crush crease.
    fn skin(&self, b: &mut Builder, first: usize, last: usize, inset: f32, base: u32) {
        let inside = first > last;
        let count = first.abs_diff(last);
        let sides = b.sides;
        let sign = if inside { -1. } else { 1. };
        let ring = |i: usize| (self.depth(i as f32 / STEPS as f32), self.radii[i] - inset);
        let color = |i: usize| {
            let t = i as f32 / STEPS as f32;
            if inside {
                mix(BLACK, TITANIUM, 0.48 * t.powi(3))
            } else {
                mix(base, BRONZE, 0.22 * (1. - t).powi(3))
            }
        };
        for row in 0..=count {
            let i = if inside { first - row } else { first + row };
            let (d, r) = ring(i);
            if self.crushed {
                if row < count {
                    let j = if inside { i - 1 } else { i + 1 };
                    let (e, s) = ring(j);
                    b.strip((d, r, 0., TAU, color(i)), (e, s, 0., TAU, color(j)), sides);
                }
                continue;
            }
            let (d0, r0) = ring(i.saturating_sub(1));
            let (d1, r1) = ring((i + 1).min(STEPS));
            let [_, ny, nr] = unit([0., sign * (r1 - r0), sign * (d1 - d0)]);
            let start = b.out.vertices.len() as u32;
            let paint = color(i);
            for k in 0..=sides {
                let (s, c) = (k as f32 * TAU / sides as f32).sin_cos();
                b.vertex([s * r, -d, c * r], [s * nr, ny, c * nr], paint);
                if row > 0 && k > 0 {
                    let j = start + k;
                    let p = j - sides - 1;
                    b.out
                        .indices
                        .extend_from_slice(&[p - 1, j - 1, j, p - 1, j, p]);
                }
            }
        }
    }

    fn shell(&self, b: &mut Builder, jacket: u32, skirt: u32, joint: usize, lip: u32) {
        let (h, rim) = (self.depth(1.), self.radii[STEPS]);
        let thickness = (0.032 * rim).min(0.12 * self.radii[0]);
        self.skin(b, 0, joint, 0., jacket);
        self.skin(b, joint, STEPS, 0., skirt);
        self.skin(b, STEPS, 0, thickness, BLACK);
        b.lathe(&[(h, rim, lip), (h, rim - thickness, 0)]);
        b.lathe(&[
            (self.neck, self.radii[0] - thickness, BLACK),
            (0.74 * self.neck, self.radii[0], BLACK),
            (0.74 * self.neck, 0., 0),
        ]);
    }
}

impl Builder<'_> {
    // Sweep an unbroken duct through elbows. Project the preceding radial
    // vector into each new normal plane to keep the seams aligned.
    fn duct(&mut self, path: &[V], radius: f32, paint: u32) {
        let mut u = [1., 0., 0.];
        for (i, &p) in path.iter().enumerate() {
            let axis = unit(sub(
                path[(i + 1).min(path.len() - 1)],
                path[i.saturating_sub(1)],
            ));
            let mut v = cross(u, axis);
            if v.iter().map(|x| x * x).sum::<f32>() < 0.001 {
                v = cross(
                    if axis[0].abs() < 0.9 {
                        [1., 0., 0.]
                    } else {
                        [0., 1., 0.]
                    },
                    axis,
                );
            }
            v = unit(v);
            u = cross(axis, v);
            let row = self.out.vertices.len() as u32;
            for k in 0..=10 {
                let (s, c) = (k as f32 * TAU / 10.).sin_cos();
                let normal = add(scale(u, c), scale(v, s));
                self.vertex(add(p, scale(normal, radius)), normal, paint);
                if i > 0 && k > 0 {
                    let j = row + k - 1;
                    self.out
                        .indices
                        .extend_from_slice(&[j - 11, j, j + 1, j - 11, j + 1, j - 10]);
                }
            }
        }
    }

    // Flanged turbopump, valve or motor with turned end caps.
    fn pump(&mut self, p: V, r: f32, h: f32, body: u32, band: u32) {
        // Supply line back to the injector and the casing clamps.
        let a = p[0].atan2(p[2]);
        let reach = p[0].hypot(p[2]);
        let depth = -p[1] + 0.36 * h;
        let size = (0.32 * r).min(0.17 * h);
        self.duct(
            &[
                at(a, depth, reach),
                at(a + 0.34, depth, 0.88 * reach),
                at(a + 0.48, depth * 0.64, 0.58 * reach),
                at(a + 0.48, depth * 0.64, 0.),
            ],
            size,
            ALLOY,
        );
        let saved = (self.origin, self.sides);
        self.origin = add(self.origin, p);
        self.sides = 12;
        self.lathe(&[
            (0., 0., STEEL),
            (0., 0.56 * r, body),
            (0.12 * h, 0.88 * r, IRON),
            (0.16 * h, r, band),
            (0.27 * h, r, IRON),
            (0.3 * h, 0.84 * r, body),
            (0.73 * h, 0.84 * r, band),
            (0.76 * h, r, band),
            (0.84 * h, r, IRON),
            (0.87 * h, 0.8 * r, body),
            (0.97 * h, 0.51 * r, body),
            (h, 0., 0),
        ]);
        for j in 0..5 {
            let angle = j as f32 * TAU / 5.;
            self.tube(
                at(angle, 0.21 * h, 0.91 * r),
                at(angle, 0.8 * h, 0.91 * r),
                0.052 * r,
                STEEL,
            );
        }
        self.block(a, 0.45 * h, 0.83 * r, [0.64 * r, 0.27 * h, 0.33 * r], IRON);
        self.block(a, 0.44 * h, r, [0.48 * r, 0.14 * h, 0.05 * r], band);
        (self.origin, self.sides) = saved;
    }

    // Small spacecraft engines have exposed catalyst beds, valves and
    // support brackets above a separate nozzle bearing.
    pub(super) fn thruster_mount(&mut self, part: Part, r: f32, h: f32) {
        let (core, count, body, trim) = match part {
            Part::GR1 => (0.32, 2, TITANIUM, BRASS),
            Part::MR80 => (0.7, 4, ALLOY, BRASS),
            Part::SurveyorJet => (0.42, 3, STEEL, BRONZE),
            _ => (0.38, 2, CARBON, ALLOY),
        };
        let c = core * r;
        self.lathe(&[
            (0., 0., IRON),
            (0., r, trim),
            (0.09 * h, r, IRON),
            (0.14 * h, c, body),
            (0.24 * h, c, trim),
            (0.3 * h, 0.9 * c, body),
            (0.77 * h, 0.9 * c, trim),
            (0.83 * h, c, IRON),
            (h, 0.74 * c, STEEL),
            (h, 0., 0),
        ]);
        for i in 0..count {
            let a = i as f32 * TAU / count as f32 + 0.62;
            if part == Part::SurveyorJet {
                for side in [-1., 1.] {
                    self.tube(
                        at(a + side * 0.34, 0.08 * h, 0.92 * r),
                        at(a, 0.82 * h, 0.93 * c),
                        0.056 * r,
                        ALLOY,
                    );
                }
            } else {
                let k = if part == Part::MR80 { 0.79 } else { 0.58 };
                self.pump(at(a, 0.09 * h, k * r), 0.17 * r, 0.55 * h, body, trim);
                self.duct(
                    &[
                        at(a, 0.53 * h, k * r),
                        at(a, 0.69 * h, k * r),
                        at(a, 0.82 * h, 0.93 * c),
                    ],
                    0.06 * r,
                    trim,
                );
            }
        }
        if part == Part::GR1 {
            self.block(
                PI,
                0.38 * h,
                0.53 * r,
                [0.57 * r, 0.56 * h, 0.48 * r],
                BLUED,
            );
            self.block(PI, 0.37 * h, 0.8 * r, [0.39 * r, 0.38 * h, 0.08 * r], ALLOY);
        }
    }

    pub(super) fn small_bell(&mut self, part: Part, h: f32, r: f32, crush: f32) {
        let (neck, throat, turn, jacket, skirt, joint) = match part {
            Part::MR80 => (0.39, 0.38, 0.51, BRONZE, BRASS, 2),
            Part::GR1 => (0.42, 0.16, 0.64, TITANIUM, BLUED, 7),
            Part::R4D => (0.25, 0.13, 0.42, TITANIUM, CARBON, 8),
            Part::SurveyorJet => (0.16, 0.22, 0.24, BRONZE, ALLOY, 4),
            Part::PSOM => (0.27, 0.35, 0.21, CARBON, IRON, 10),
            Part::P120C => (0.15, 0.27, 0.72, CARBON, TITANIUM, 12),
            _ => (0.31, 0.43, 0.68, IRON, BLUED, 8),
        };
        let w = Wall::new(h, neck * h, crush, |t| {
            r * (throat + (1. - throat) * t * (1. + turn * (1. - t)))
        });
        let wide = part.booster() || part == Part::MR80;
        let c = if wide { 0.71 * r } else { 0.39 * r };
        self.lathe(&[
            (0., 0., INK),
            (0., 1.08 * c, STEEL),
            (0.22 * w.neck, c, jacket),
            (0.64 * w.neck, c, ALLOY),
            (0.73 * w.neck, c, jacket),
            (w.neck, w.radii[0], 0),
        ]);
        w.shell(self, jacket, skirt, joint, ALLOY);
        w.hoop(self, joint as f32 / STEPS as f32, 0.024, 0.026 * r, ALLOY);
        if wide {
            let count = if part == Part::P120C { 4 } else { 6 };
            for i in 0..count {
                let a = i as f32 * TAU / count as f32;
                self.tube(
                    at(a, 0., 0.94 * r),
                    w.surface(a, 0.21, 0.),
                    0.062 * r,
                    STEEL,
                );
            }
        }
        match part {
            Part::R4D => w.hoop(self, 0.96, 0.018, 0.012 * r, STEEL),
            Part::P120C => w.seams(self, 4, 24, IRON),
            Part::MR80 => w.seams(self, 2, 16, 0xedb570ff),
            _ => {}
        }
    }

    pub(super) fn thrust_frame(&mut self, part: Part, r: f32, h: f32) {
        let n = part.spec().nozzles();
        let (deck, trim, bays, hub) = match part {
            Part::F1 | Part::FiveF1 => (TITANIUM, BRONZE, 16, 0.55),
            Part::J2 => (HULL, BLUED, 12, 0.42),
            Part::FiveJ2 | Part::J2Engine => (STEEL, BLUED, 8, 0.42),
            Part::Rutherford | Part::RutherfordVac | Part::NineRutherford => {
                (CARBON, COPPER, 8, 0.6)
            }
            Part::Merlin | Part::NineMerlin | Part::MerlinVac => (INK, STEEL, 8, 0.49),
            Part::RS25 => (IRON, ALLOY, 12, 0.54),
            Part::RL10 | Part::TwinRL10 => (CERAMIC, BRASS, 6, 0.46),
            Part::LMDE => (BRASS, INK, 6, 0.68),
            Part::LMDPS => (BRASS, INK, 3, 0.37),
            Part::LMAPS => (ALLOY, BRASS, 4, 0.43),
            Part::AJ10 => (PANEL, TITANIUM, 6, 0.34),
            _ => (IRON, GOLD, 8, 0.65),
        };
        let base = if n.count > 1 { 0.96 } else { hub };
        let solid = n.count > 1
            || matches!(
                part,
                Part::Merlin | Part::Rutherford | Part::F1 | Part::RS25 | Part::LMDE
            );
        let shoulder = if solid { 0.78 } else { 0.32 };
        let skin = if solid { 0.89 } else { base };
        self.lathe(&[
            (0., 0., IRON),
            (0., r, deck),
            (0.16 * h, r, trim),
            (0.21 * h, r, INK),
            (0.25 * h, 0.96 * r, IRON),
            (0.30 * h, skin * r, deck),
            (shoulder * h, skin * r, trim),
            (0.86 * h, base * r, IRON),
            (h, 0.93 * base * r, INK),
            (h, 0., 0),
        ]);
        for i in 0..bays {
            let a = i as f32 * TAU / bays as f32;
            if solid {
                let width = if n.count > 1 { 0.13 * r } else { 0.20 * r };
                self.block(a, 0.48 * h, 0.91 * r, [width, 0.53 * h, 0.12 * r], IRON);
                self.block(
                    a,
                    0.5 * h,
                    0.967 * r,
                    [0.7 * width, 0.34 * h, 0.016 * r],
                    trim,
                );
                continue;
            }
            let foot = at(a, 0.85 * h, 0.96 * base * r);
            // Equipment around the wide S-IVB mount stays on the stage
            // while the smaller central powerhead swings on the bearing.
            if part == Part::J2 && i % 3 == 0 {
                self.block(a, 0.47 * h, 0.7 * r, [0.18 * r, 0.48 * h, 0.24 * r], BLUED);
                self.block(a, 0.48 * h, 0.82 * r, [0.13 * r, 0.3 * h, 0.02 * r], ALLOY);
            }
            for side in [-1., 1.] {
                let top = at(a + side * PI / bays as f32, 0.19 * h, 0.93 * r);
                self.tube(
                    top,
                    foot,
                    (0.033 * r).min(0.09 * h),
                    if side > 0. { STEEL } else { TITANIUM },
                );
            }
            self.block(
                a,
                0.12 * h,
                0.975 * r,
                [0.08 * r, 0.18 * h, 0.045 * r],
                trim,
            );
        }
    }

    pub(super) fn liquid_engine(&mut self, motor: Instance, h: f32, crush: f32) {
        let part = motor.part;
        let exit = motor.bell_radius();
        let span = h + crush;
        let neck = EngineDesign::chamber_length(part) as f32 * (h / span);
        let (ratio, turn) = match part {
            Part::F1 | Part::FiveF1 => (0.25, 0.56),
            Part::J2 | Part::FiveJ2 | Part::J2Engine => (0.19, 0.72),
            Part::Rutherford | Part::NineRutherford => (0.21, 0.55),
            Part::RutherfordVac => (0.09, 0.66),
            Part::Merlin | Part::NineMerlin => (0.25, 0.63),
            Part::MerlinVac => (0.08, 0.53),
            Part::RS25 => (0.11, 0.74),
            Part::RL10 | Part::TwinRL10 => (0.13, 0.69),
            Part::LMDE | Part::LMDPS => (0.145, 0.51),
            Part::LMAPS => (0.15, 0.64),
            Part::AJ10 => (0.145, 0.42),
            _ => (0.24, 0.68),
        };
        let w = Wall::new(h, neck, crush, |t| match motor.engine {
            Some(d) => d.radius_at(part, t.into()) as f32,
            None => exit * (ratio + (1. - ratio) * t * (1. + turn * (1. - t))),
        });
        let throat = w.radii[0];
        let chamber = motor
            .engine
            .map_or(1.8 * throat, |d| d.chamber_radius(part) as f32);
        let n = part.spec().nozzles();
        // Widening a skirt must not enlarge the motor above it.
        let p = n.clearance(part.spec().width).min(0.62 * n.diameter);
        let (body, band) = match part {
            Part::Merlin | Part::NineMerlin | Part::MerlinVac => (CARBON, ALLOY),
            Part::Rutherford | Part::NineRutherford | Part::RutherfordVac => (COPPER, STEEL),
            Part::LMDE | Part::LMDPS | Part::LMAPS | Part::AJ10 => (CERAMIC, BRASS),
            Part::RS25 => (BLUED, STEEL),
            _ => (TITANIUM, ALLOY),
        };
        self.lathe(&[
            (0., 0., INK),
            (0., 1.13 * chamber, IRON),
            (0.11 * neck, 1.18 * chamber, band),
            (0.17 * neck, 1.18 * chamber, IRON),
            (0.2 * neck, chamber, body),
            (0.62 * neck, chamber, band),
            (0.7 * neck, chamber, body),
            (neck, throat, 0),
        ]);
        // Valve blocks and control lines fill the space around the
        // injector. Their span depends on the throat, not the skirt.
        let seat = (0.42 * p).max(1.05 * chamber);
        for i in 0..6 {
            let a = TAU * i as f32 / 6. + 0.12;
            let arm = (0.037 * p).min(0.07 * neck);
            self.tube(
                at(a, 0.14 * neck, 0.8 * chamber),
                at(a, 0.14 * neck, seat),
                arm * 1.6,
                STEEL,
            );
            self.block(
                a,
                0.18 * neck,
                seat,
                [0.15 * p, 0.26 * neck, 0.13 * p],
                if i % 2 == 0 { body } else { IRON },
            );
            self.duct(
                &[
                    at(a, 0.23 * neck, seat),
                    at(a + 0.12, 0.41 * neck, seat + arm),
                    at(a + 0.18, 0.58 * neck, seat),
                    at(a + 0.26, 0.72 * neck, 0.87 * chamber),
                ],
                arm,
                band,
            );
        }
        let r = exit;
        let line = (0.043 * p).min(0.1 * neck);
        match part {
            Part::F1 | Part::FiveF1 => {
                w.shell(self, 0x696469ff, 0x887565ff, 9, ALLOY);
                // Wrapped turbine exhaust manifold feeding the lower skirt.
                w.hoop(self, 0.555, 0.053, 0.095 * r, TITANIUM);
                w.hoop(self, 0.559, 0.013, 0.101 * r, ALLOY);
                for i in 1..=5 {
                    w.hoop(self, 0.085 * i as f32, 0.009, 0.018 * r, ALLOY);
                }
                w.seams(self, 9, 32, 0xb3a590ff);
                w.hoop(self, 0.962, 0.016, 0.009 * r, CARBON);
                self.pump(
                    at(0.92, 0.03 * neck, 0.61 * p),
                    0.255 * p,
                    1.25 * neck,
                    IRON,
                    ALLOY,
                );
                self.duct(
                    &[
                        at(0.92, 0.84 * neck, 0.61 * p),
                        at(0.84, 1.16 * neck, 0.68 * p),
                        w.surface(0.67, 0.26, 0.165 * p),
                        w.surface(0.48, 0.44, 0.135 * p),
                        w.surface(0.21, 0.55, 0.042 * r),
                        w.surface(-0.07, 0.55, -0.035 * r),
                    ],
                    0.105 * p,
                    TITANIUM,
                );
                for a in [-0.74, 2.28, 3.96] {
                    self.pump(
                        at(a, 0.01 * neck, 0.61 * p),
                        0.15 * p,
                        0.76 * neck,
                        ALLOY,
                        IRON,
                    );
                    self.duct(
                        &[
                            at(a, 0.67 * neck, 0.61 * p),
                            at(a, 0.94 * neck, 0.61 * p),
                            w.surface(a, 0.18, 0.055 * r),
                            w.surface(a, 0.24, 0.),
                        ],
                        1.5 * line,
                        STEEL,
                    );
                }
            }
            Part::J2 | Part::FiveJ2 | Part::J2Engine => {
                w.shell(self, 0x6e7b86ff, 0x969c9dff, 11, STEEL);
                for i in 1..=9 {
                    w.hoop(self, 0.1 * i as f32 - 0.02, 0.008, 0.017 * r, ALLOY);
                }
                w.seams(self, 1, 20, 0xb3b9bcff);
                for (a, color) in [(-0.89, STEEL), (1.35, BRONZE)] {
                    self.pump(
                        at(a, 0.05 * neck, 0.57 * p),
                        0.21 * p,
                        1.19 * neck,
                        color,
                        ALLOY,
                    );
                    self.duct(
                        &[
                            at(a, 0.82 * neck, 0.57 * p),
                            at(a + 0.18, 1.12 * neck, 0.66 * p),
                            w.surface(a + 0.35, 0.3, 0.09 * r),
                            w.surface(a + 0.37, 0.58, 0.065 * r),
                            w.surface(a + 0.38, 0.77, 0.),
                        ],
                        line,
                        CERAMIC,
                    );
                }
                self.pump(
                    at(0.15, 0.1 * neck, 0.57 * p),
                    0.18 * p,
                    0.66 * neck,
                    BRASS,
                    IRON,
                );
            }
            Part::Merlin | Part::NineMerlin | Part::MerlinVac => {
                let vac = part == Part::MerlinVac;
                w.shell(
                    self,
                    CARBON,
                    if vac { 0xa69b90ff } else { BLUED },
                    if vac { 6 } else { 13 },
                    ALLOY,
                );
                for t in [0.08, 0.17, 0.26, 0.36] {
                    w.hoop(self, t, 0.011, 0.02 * r, TITANIUM);
                }
                if vac {
                    w.seams(self, 6, 24, ALLOY);
                    w.hoop(self, 0.385, 0.025, 0.04 * r, STEEL);
                    w.hoop(self, 0.7, 0.007, 0.01 * r, TITANIUM);
                } else {
                    w.hoop(self, 0.85, 0.023, 0.016 * r, ALLOY);
                }
                let k = if vac { 0.51 * p } else { p };
                self.pump(
                    at(0.68, 0.03 * neck, 0.6 * k),
                    0.21 * k,
                    0.81 * neck,
                    STEEL,
                    IRON,
                );
                self.pump(
                    at(-1.5, 0.04 * neck, 0.55 * k),
                    0.14 * k,
                    0.48 * neck,
                    BRONZE,
                    ALLOY,
                );
                // Generator exhaust pipe, routed into the vacuum extension.
                let a = 0.74;
                let end = if vac {
                    w.surface(a, 0.38, 0.015 * k)
                } else {
                    at(a, w.depth(0.64), 0.90 * k)
                };
                self.duct(
                    &[
                        at(0.68, 0.65 * neck, 0.60 * k),
                        at(0.7, 0.82 * neck, 0.78 * k),
                        at(a, neck, 0.9 * k),
                        at(a, w.depth(0.28), 0.9 * k),
                        end,
                    ],
                    0.083 * k,
                    TITANIUM,
                );
                if !vac {
                    self.tube(at(a, w.depth(0.58), 0.90 * k), end, 0.095 * k, ALLOY);
                }
                for a in [-0.5, -2.35, 2.45] {
                    self.duct(
                        &[
                            at(a, 0.06 * neck, 0.42 * k),
                            at(a, 0.27 * neck, 0.68 * k),
                            at(a, 0.73 * neck, 0.68 * k),
                            w.surface(a - 0.28, 0.15, 0.),
                        ],
                        0.047 * k,
                        ALLOY,
                    );
                }
            }
            Part::Rutherford | Part::NineRutherford | Part::RutherfordVac => {
                let vac = part == Part::RutherfordVac;
                w.shell(
                    self,
                    0x52565bff,
                    if vac { CARBON } else { TITANIUM },
                    7,
                    BRASS,
                );
                let k = if vac { 0.55 * p } else { p };
                for a in [0.84, -0.84] {
                    self.pump(
                        at(a, 0.025 * neck, 0.59 * k),
                        0.182 * k,
                        0.76 * neck,
                        INK,
                        COPPER,
                    );
                    self.duct(
                        &[
                            at(a, 0.72 * neck, 0.59 * k),
                            at(a, 0.86 * neck, 0.59 * k),
                            at(a, 0.95 * neck, 0.43 * k),
                            w.surface(a, 0.1, 0.),
                        ],
                        0.05 * k,
                        BRASS,
                    );
                    self.block(
                        a,
                        0.36 * neck,
                        0.75 * k,
                        [0.16 * k, 0.31 * neck, 0.085 * k],
                        STEEL,
                    );
                }
                w.hoop(self, 0.12, 0.022, 0.035 * r, COPPER);
                w.hoop(self, 0.44, 0.015, 0.024 * r, ALLOY);
                if vac {
                    w.seams(self, 7, 12, IRON);
                }
            }
            Part::RS25 => {
                w.shell(self, 0x37383fff, 0x484c55ff, 9, STEEL);
                for i in 0..12 {
                    w.hoop(self, 0.078 + i as f32 * 0.077, 0.009, 0.014 * r, TITANIUM);
                }
                for i in 0..4 {
                    let a = 0.6 + i as f32 * FRAC_PI_2;
                    let k = if i % 2 == 0 { 1. } else { 0.74 };
                    self.pump(
                        at(a, 0.02 * neck, 0.56 * p),
                        0.231 * p * k,
                        neck * k,
                        STEEL,
                        IRON,
                    );
                    self.duct(
                        &[
                            at(a - 0.8, 0.11 * neck, 0.37 * p),
                            at(a - 0.65, 0.33 * neck, 0.7 * p),
                            at(a - 0.39, 0.52 * neck, 0.79 * p),
                            at(a, 0.59 * neck, 0.56 * p),
                        ],
                        1.62 * line,
                        ALLOY,
                    );
                }
                for i in 0..3 {
                    let a = i as f32 * TAU / 3. - 0.42;
                    self.duct(
                        &[
                            at(a, 0.32 * neck, 0.52 * p),
                            at(a, 0.69 * neck, 0.68 * p),
                            w.surface(a, 0.26, 0.09 * r),
                            w.surface(a, 0.56, 0.06 * r),
                            w.surface(a, 0.81, 0.022 * r),
                            w.surface(a, 0.922, -0.014 * r),
                        ],
                        0.025 * r,
                        if i == 0 { 0xb6412fff } else { ALLOY },
                    );
                }
                w.hoop(self, 0.923, 0.022, 0.012 * r, ALLOY);
            }
            Part::RL10 | Part::TwinRL10 => {
                w.shell(self, ALLOY, 0x9ca9b2ff, 8, CERAMIC);
                w.seams(self, 0, 24, 0xc4c8c6ff);
                for t in [0.16, 0.38, 0.66, 0.925] {
                    w.hoop(self, t, 0.012, 0.014 * r, IRON);
                }
                self.pump(
                    at(-0.7, 0.05 * neck, 0.51 * p),
                    0.216 * p,
                    1.12 * neck,
                    BRASS,
                    TITANIUM,
                );
                for i in 0..4 {
                    let a = i as f32 * FRAC_PI_2 + 0.18;
                    self.tube(
                        at(a, 0., 0.38 * p),
                        w.surface(a + 0.4, 0.37, 0.),
                        0.028 * p,
                        IRON,
                    );
                    self.duct(
                        &[
                            at(a, 0.22 * neck, 0.42 * p),
                            at(a, 0.76 * neck, 0.47 * p),
                            w.surface(a, 0.31, 0.067 * r),
                            w.surface(a, 0.67, 0.028 * r),
                            w.surface(a, 0.92, 0.),
                        ],
                        0.022 * r,
                        BRASS,
                    );
                }
            }
            Part::LMDE | Part::LMDPS | Part::LMAPS | Part::AJ10 => {
                let ascent = part == Part::LMAPS;
                let service = part == Part::AJ10;
                let jacket = if service {
                    BRONZE
                } else if ascent {
                    STEEL
                } else {
                    0x80614aff
                };
                let skirt = if service {
                    0x775446ff
                } else if ascent {
                    CARBON
                } else {
                    0x443835ff
                };
                w.shell(self, jacket, skirt, if ascent { 6 } else { 8 }, ALLOY);
                w.hoop(
                    self,
                    if ascent { 0.375 } else { 0.49 },
                    0.018,
                    0.013 * r,
                    ALLOY,
                );
                w.hoop(
                    self,
                    0.96,
                    0.012,
                    0.009 * r,
                    if service { BRASS } else { STEEL },
                );
                if service {
                    w.seams(self, 8, 16, 0x997b65ff);
                    for t in [0.61, 0.73, 0.85] {
                        w.hoop(self, t, 0.006, 0.009 * r, TITANIUM);
                    }
                }
                let legs = if ascent { 4 } else { 3 };
                for i in 0..legs {
                    let a = i as f32 * TAU / legs as f32 + 0.26;
                    self.block(
                        a,
                        0.33 * neck,
                        0.33 * p,
                        [0.17 * p, 0.51 * neck, 0.21 * p],
                        if ascent { IRON } else { BRASS },
                    );
                    self.pump(
                        at(a, 0.06 * neck, 0.44 * p),
                        0.081 * p,
                        0.53 * neck,
                        ALLOY,
                        BRONZE,
                    );
                    for side in [-1., 1.] {
                        self.tube(
                            at(a + side * 0.27, 0., 0.30 * p),
                            w.surface(a, if service { 0.31 } else { 0.12 }, 0.),
                            line * 0.7,
                            STEEL,
                        );
                    }
                }
            }
            _ => {
                w.shell(self, IRON, BLUED, 11, STEEL);
                for t in [0.19, 0.73, 0.95] {
                    w.hoop(self, t, 0.014, 0.015 * r, STEEL);
                }
                for i in 0..6 {
                    let a = i as f32 * TAU / 6.;
                    self.tube(
                        at(a, 0., 0.46 * p),
                        w.surface(a + 0.34, 0.16, 0.),
                        line,
                        COPPER,
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::craft::{Craft, parts};

    #[test]
    fn custom_engine_family_meshes_fit_their_sockets_and_keep_their_throats() {
        let template = Craft::default().check().instances()[0];
        let mut mesh = Mesh::default();
        for &part in parts().iter().filter(|&&p| EngineDesign::supports(p)) {
            let design = EngineDesign::for_part(part).unwrap();
            let s = part.spec();
            let n = s.nozzles();
            let fixed = n.shoulder + EngineDesign::chamber_length(part) as f32;
            for engine in [
                None,
                Some(EngineDesign {
                    length: 35,
                    contour: 100,
                    throat: 32,
                    exit: 100,
                    ..design
                }),
                Some(EngineDesign {
                    length: 35,
                    contour: 0,
                    throat: 32,
                    exit: 40,
                    ..design
                }),
                Some(EngineDesign {
                    length: 85,
                    contour: 100,
                    throat: 5,
                    exit: 100,
                    ..design
                }),
            ] {
                let motor = Instance {
                    part,
                    engine,
                    exposed: true,
                    ..template
                };
                for axial in [0., motor.hardware().crush_depth] {
                    let fold = PartCrush {
                        axial,
                        ..Default::default()
                    };
                    build(&mut mesh, &[motor], false, &[0], &[fold], None);
                    let rim = motor.height() - axial;
                    for v in &mesh.vertices {
                        let [x, y, z] = v.pos;
                        assert!(v.normal.into_iter().all(f32::is_finite));
                        assert!(
                            (-1e-5..=rim + 1e-5).contains(&-y),
                            "{} {engine:?} {:?} {rim}",
                            s.label,
                            v.pos
                        );
                        assert!(
                            x.hypot(z) <= s.width * 0.5 + 1e-5,
                            "{} {engine:?} {:?} width {}",
                            s.label,
                            v.pos,
                            s.width
                        );
                    }
                    for (index, [x, z]) in n.centers().enumerate() {
                        let tag = GIMBAL | (index as u32 + 1);
                        let clearance = n.clearance(s.width);
                        for v in mesh.vertices.iter().filter(|v| v.part == tag) {
                            assert!(
                                (v.pos[0] - x).hypot(v.pos[2] - z) <= clearance + 1e-5,
                                "{} {engine:?} {:?} clearance {clearance}",
                                s.label,
                                v.pos
                            );
                        }
                        let ring = |d: f32, radius: f32| {
                            mesh.vertices
                                .iter()
                                .filter(|v| {
                                    let [a, b, c] = v.pos;
                                    (b + d).abs() < 1e-5
                                        && ((a - x).hypot(c - z) - radius).abs() < 1e-5
                                })
                                .count()
                                >= 24
                        };
                        assert!(ring(rim, motor.bell_radius()), "{}", s.label);
                        if let Some(design) = engine
                            && axial == 0.
                        {
                            assert!(
                                ring(fixed, design.radius_at(part, 0.) as f32),
                                "{}",
                                s.label
                            );
                        }
                    }
                }
            }
        }
    }
}
