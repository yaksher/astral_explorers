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
