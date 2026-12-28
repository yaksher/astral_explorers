//! Workshop hardware shares the vehicle palette, physical axes, and pick mesh.
use super::*;

impl Builder<'_> {
    pub(super) fn lattice(&mut self, top: f32, base: f32, h: f32) {
        let beam = (top.min(base) * 0.064).min(0.07).min(h * 0.09);
        let collar = (beam * 2.4).min(h * 0.18);
        for (d, r) in [(0., top), (h - collar, base)] {
            self.lathe(&[
                (d, r - 2. * beam, IRON),
                (d, r - 0.2 * beam, STEEL),
                (d + collar * 0.12, r, HULL),
                (d + collar * 0.68, r, PANEL),
                (d + collar * 0.82, r, IRON),
                (d + collar, r - 0.3 * beam, STEEL),
                (d + collar, r - 2. * beam, INK),
                (d, r - 2. * beam, IRON),
            ]);
        }
        let bays = (h / (top + base)).round().clamp(1., 12.) as usize;
        let joint = |i: usize, j: usize| {
            let t = j as f32 / bays as f32;
            at(
                i as f32 * TAU / 8.,
                collar * 0.8 + (h - 1.6 * collar) * t,
                top + (base - top) * t - beam,
            )
        };
        for i in 0..8 {
            self.tube(
                joint(i, 0),
                joint(i, bays),
                beam,
                if i % 4 == 0 { GOLD } else { HULL },
            );
            for j in 0..bays {
                let k = (i + j) % 2;
                self.tube(joint(i, j + k), joint(i + 1, j + 1 - k), beam * 0.51, STEEL);
                if j > 0 {
                    self.tube(joint(i, j), joint(i + 1, j), beam * 0.8, IRON);
                }
            }
        }
    }

    pub(super) fn girder(&mut self, w: f32, h: f32, d: f32) {
        let gauge = w.min(h).min(d) * 0.11;
        let span = w - 2. * gauge;
        let bays = (h / w).round().clamp(1., 18.) as usize;
        let length = (h - 2. * gauge) / bays as f32;
        for x in [-0.5 * span, 0.5 * span] {
            self.box_at([x, -h * 0.5, 0.], [2. * gauge, h, d], HULL);
            self.box_at(
                [x, -h * 0.5, d * 0.5],
                [gauge, h * 0.92, gauge * 0.12],
                STEEL,
            );
        }
        for j in 0..=bays {
            let y = -gauge - j as f32 * length;
            let end = j == 0 || j == bays;
            self.box_at(
                [0., y, 0.],
                [w - gauge * 3., 2. * gauge, d * 0.95],
                if end { GOLD } else { IRON },
            );
            if !end {
                self.box_at([0., y, 0.], [w * 0.34, gauge * 0.8, d], STEEL);
            }
            if j < bays {
                let x = if j % 2 == 0 { span * 0.5 } else { -span * 0.5 };
                for z in [-0.32 * d, 0.32 * d] {
                    self.tube([x, y, z], [-x, y - length, z], 0.73 * gauge, STEEL);
                }
            }
        }
    }

    pub(super) fn deck(&mut self, w: f32, h: f32, d: f32) {
        let rail = w.min(h).min(1.) * 0.042;
        self.box_at([0., -h * 0.5, 0.], [w, h, d * 0.91], IRON);
        let cols = (w / 1.2).round().clamp(1., 8.);
        let rows = (h / 1.2).round().clamp(1., 12.);
        for i in 0..cols as usize {
            for j in 0..rows as usize {
                let (x, y) = (
                    (i as f32 + 0.5) * w / cols - 0.5 * w,
                    -(j as f32 + 0.5) * h / rows,
                );
                self.box_at(
                    [x, y, 0.],
                    [w / cols - 0.23 * rail, h / rows - 0.23 * rail, d * 0.98],
                    PANEL,
                );
            }
        }
        for s in [-1., 1.] {
            let x = s * (w - rail) * 0.5;
            self.box_at([x, -h * 0.5, 0.], [rail, h, d], STEEL);
            for y in [-rail, -h + rail] {
                self.box_at([x, y, 0.], [rail * 0.7, rail * 0.65, d * 1.03], INK);
                self.box_at(
                    [x - s * 1.8 * rail, y, 0.],
                    [rail * 1.8, rail * 0.3, d],
                    GOLD,
                );
            }
        }
    }
}

impl Builder<'_> {
    pub(super) fn power_unit(&mut self, part: Part, w: f32, h: f32, d: f32) {
        let gyro = part.spec().torque > 0.;
        let r = 0.5 * w;
        let lamps = if gyro { GOLD } else { 0x5fe9c2ff };
        if part.radial_module() {
            self.box_at([0., -0.5 * h, -d * 0.11], [w, h, d * 0.78], IRON);
            self.box_at(
                [0., -0.5 * h, d * 0.27],
                [0.92 * w, h * 0.94, d * 0.3],
                PANEL,
            );
            if gyro {
                for ring in [0.32, 0.72] {
                    for i in 0..24 {
                        let tick = |n: usize| {
                            let (s, c) = (TAU * n as f32 / 24.).sin_cos();
                            [r * s * ring, -h * 0.5 + r * c * ring, d * 0.42]
                        };
                        self.tube(
                            tick(i),
                            tick(i + 1),
                            r * 0.05,
                            if i % 6 == 0 { lamps } else { INK },
                        );
                    }
                }
            } else {
                for i in 0..5 {
                    self.box_at(
                        [0., -(i as f32 + 1.25) * h / 6.5, d * 0.46],
                        [0.72 * w, 0.094 * h, d * 0.08],
                        if i == 4 { lamps } else { INK },
                    );
                }
            }
            return;
        }
        self.lathe(&[
            (0., 0., IRON),
            (0., r * 0.93, STEEL),
            (0.06 * h, r, HULL),
            (0.16 * h, r, STEEL),
            (0.2 * h, r * 0.94, INK),
            (0.8 * h, r * 0.94, IRON),
            (0.84 * h, r, STEEL),
            (0.94 * h, r, HULL),
            (h, r * 0.93, IRON),
            (h, 0., 0),
        ]);
        let count = if part.spec().width > 2. { 24 } else { 12 };
        for i in 0..count {
            let a = i as f32 * TAU / count as f32;
            let size = 4.8 * r / count as f32;
            if gyro {
                for side in [-1., 1.] {
                    self.block(
                        a,
                        h * (0.5 + side * 0.18),
                        0.95 * r,
                        [size, h * 0.19, r * 0.052],
                        if i % 3 == 0 { lamps } else { STEEL },
                    );
                }
            } else {
                self.block(
                    a,
                    h * 0.5,
                    r * 0.95,
                    [size, h * 0.51, r * 0.08],
                    if i % 3 == 0 { HULL } else { PANEL },
                );
                self.block(
                    a,
                    h * 0.44,
                    r * 0.99,
                    [size * 0.5, h * 0.07, r * 0.018],
                    if i % 3 == 0 { lamps } else { INK },
                );
            }
        }
    }

    pub(super) fn solar_leaves(&mut self, part: Part, h: f32, d: f32, extended: bool) {
        let w = part.spec().width;
        let n = part.leaves();
        let visible = if extended { n } else { 1 };
        let base = 0.5 * d;
        self.box_at(
            [0., -h * 0.5, -d * 0.19],
            [w * 0.84, h * 0.94, d * 0.62],
            IRON,
        );
        if !extended && n > 1 {
            for i in 0..n - 1 {
                let z = d * (0.11 + 0.21 * i as f32 / (n - 1) as f32);
                self.box_at(
                    [0., -0.5 * h, z],
                    [w * 0.99, h * 0.97, 0.16 * d / n as f32],
                    if i % 2 == 0 { STEEL } else { INK },
                );
            }
        }
        for i in 0..visible {
            let x = (i as f32 - 0.5 * (visible as f32 - 1.)) * w;
            self.box_at([x, -h * 0.5, 0.365 * d], [0.986 * w, h, d * 0.124], STEEL);
            self.box_at(
                [x, -h * 0.5, 0.435 * d],
                [0.949 * w, h * 0.975, d * 0.03],
                INK,
            );
            let rows = (h / w * 4.).round().clamp(4., 16.) as usize;
            for j in 0..4 {
                for k in 0..rows {
                    let dx = (j as f32 - 1.5) * w * 0.232;
                    let y = h * (0.021 + (k as f32 + 0.5) * 0.958 / rows as f32);
                    let blue =
                        [0x193c72ff, 0x24539aff, 0x244780ff, 0x193672ff][(k * 7 + j * 9 + i) % 4];
                    self.box_at(
                        [x + dx, -y, d * 0.465],
                        [w * 0.223, h * 0.91 / rows as f32, d * 0.03],
                        blue,
                    );
                }
            }
            for side in [-1., 1.] {
                self.box_at(
                    [x + side * w * 0.232, -0.5 * h, base * 0.97],
                    [w * 0.006, h * 0.96, d * 0.02],
                    0xb99b68ff,
                );
                if i > 0 {
                    self.box_at(
                        [x - w * 0.5, -h * (0.5 + side * 0.36), 0.33 * d],
                        [0.061 * w, h * 0.092, d * 0.34],
                        GOLD,
                    );
                }
            }
        }
    }

    pub(super) fn observation(&mut self, r: f32, h: f32) {
        self.lathe(&[
            (0., 0., INK),
            (0., 0.51 * r, STEEL),
            (0.075 * h, 0.61 * r, HULL),
            (0.24 * h, 0.91 * r, PANEL),
            (0.35 * h, 0.98 * r, STEEL),
            (0.78 * h, 0.98 * r, HULL),
            (0.81 * h, r, INK),
            (0.86 * h, r, GOLD),
            (0.90 * h, 0.98 * r, IRON),
            (h, r, STEEL),
            (h, 0., 0),
        ]);
        for i in 0..10 {
            let a = i as f32 * TAU / 10.;
            let pt = |s: f32, y: f32, radius: f32| at(a + s * 0.244, h * y, r * radius);
            self.face(
                [
                    pt(-1., 0.15, 0.80),
                    pt(-1., 0.34, 1.03),
                    pt(1., 0.34, 1.03),
                    pt(1., 0.15, 0.80),
                ],
                0x21415eff,
            );
            self.face(
                [
                    pt(-1., 0.34, 1.03),
                    pt(-1., 0.64, 1.03),
                    pt(1., 0.64, 1.03),
                    pt(1., 0.34, 1.03),
                ],
                if i % 3 == 0 { 0x375a70ff } else { 0x102b40ff },
            );
            self.block(
                a,
                0.72 * h,
                r * 0.977,
                [r * 0.28, h * 0.025, r * 0.025],
                INK,
            );
        }
    }
}
