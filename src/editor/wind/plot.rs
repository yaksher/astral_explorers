use super::*;

fn graph(r: Rect) -> Rect {
    rect(r.x + 62., r.y + 232., r.w - 83., 123.)
}
fn cell(r: Rect, i: usize) -> Rect {
    rect(r.x + 12., r.y + 42. + i as f32 * 31., r.w - 24., 29.)
}

const PAGES: [(Page, &str); 3] = [
    (Page::Loads, "Loads"),
    (Page::Mach, "Mach"),
    (Page::Frame, "Frame"),
];

fn tab(r: Rect, i: usize) -> Rect {
    let step = (r.w - 18.) / PAGES.len() as f32;
    rect(r.x + 11. + step * i as f32, r.y + 8., step - 4., 27.)
}

impl Preview {
    pub(super) fn plot_input(&mut self, g: &Canvas, r: Rect) {
        for (i, (page, _)) in PAGES.into_iter().enumerate() {
            if g.clicked(tab(r, i)) {
                self.page = page;
                self.drag = None;
            }
        }
        if self.page == Page::Mach {
            self.speed.input(g, r, &mut self.drag, &mut self.wind);
            return;
        }
        if self.page == Page::Frame {
            return;
        }
        for (i, m) in Metric::ALL.into_iter().enumerate() {
            if g.clicked(cell(r, i)) {
                self.metric = m;
            }
        }
        let area = graph(r);
        if g.clicked(area) {
            self.drag = Some(Dial::Plot);
        }
        if self.drag == Some(Dial::Plot) {
            let t = f64::from(((g.mx - area.x) / area.w).clamp(0., 1.));
            self.wind.incidence = ((t * 2. - 1.) * LIMIT * 2.).round().to_radians() * 0.5;
        }
    }

    pub(super) fn results(&mut self, g: &mut Canvas, r: Rect, slot: usize) {
        panel(g, r);
        for (i, (page, title)) in PAGES.into_iter().enumerate() {
            key(g, tab(r, i), title, self.page == page);
        }
        if self.page == Page::Mach {
            self.speed.draw(g, r, self.wind, &self.current);
            return;
        }
        if self.page == Page::Frame {
            self.frame_plot(g, r);
        } else {
            self.air_plot(g, r);
        }
        let block = rect(r.x + 11., r.y + 410., r.w - 22., r.h - 421.);
        well(g, block);
        let y = block.y + 14.;
        let x = block.x + 12.;
        let end = block.right() - 12.;
        g.txt(
            x,
            y,
            12.,
            STEEL,
            BOLD,
            if self.pinned.is_some() {
                "PINNED PART"
            } else {
                "PART INSPECTOR"
            },
        );
        if key(g, rect(end - 91., y - 6., 25., 26.), "<", false) {
            self.pinned = Some((slot + self.instances.len() - 1) % self.instances.len());
        }
        if key(g, rect(end - 61., y - 6., 31., 26.), "x", false) {
            self.pinned = None;
        }
        if key(g, rect(end - 25., y - 6., 25., 26.), ">", false) {
            self.pinned = Some((slot + 1) % self.instances.len());
        }
        let instance = self.instances[slot];
        g.txt(
            x,
            y + 30.,
            16.,
            WHITE,
            BOLD,
            &instance
                .wing
                .map_or(instance.part, |w| w.preset)
                .spec()
                .label,
        );
        g.right(
            end,
            y + 31.,
            14.,
            CYAN,
            MONO,
            format_args!("#{:02}", slot + 1),
        );
        if self.page == Page::Frame {
            self.part_flex(g, block, slot);
            return;
        }
        let site = self
            .tunnel
            .sites()
            .nth(slot)
            .expect("sampled physical part");
        let [along, up, pitch] = self.wind.axes();
        for (i, (title, val, unit, color)) in [
            ("Lift", site.force.dot(up), "N", LIFT),
            ("Drag", -site.force.dot(along), "N", CYAN),
            ("Local couple", site.couple.dot(pitch), "Nm", GOLD),
            ("Heat input", site.watts, "W", HEAT),
        ]
        .into_iter()
        .enumerate()
        {
            let line = y + 63. + i as f32 * 22.;
            g.txt(x, line, 13., STEEL, NORMAL, title);
            quantity(g, end, line, val, unit, color);
        }
        if instance.wing.is_some() {
            let line = y + 151.;
            let aileron = instance
                .wing
                .is_some_and(|w| w.control == craft::WingControl::Aileron);
            g.txt(
                x,
                line,
                13.,
                STEEL,
                NORMAL,
                if aileron {
                    "Aileron angle"
                } else {
                    "Hinge angle"
                },
            );
            if let Some(control) = self.tunnel.control_surfaces().find(|c| c.slot == slot) {
                g.right(
                    end,
                    line,
                    15.,
                    MINT,
                    MONO,
                    format_args!("{:+.1} deg", control.angle.to_degrees()),
                );
            } else {
                g.right(end, line, 15., STEEL, MONO, "Fixed");
            }
        }
        g.fill(rect(x, y + 173., end - x, 1.), 0x47565fff);
        g.center(
            block.cx(),
            y + 184.,
            12.,
            STEEL,
            NORMAL,
            "Heat input at 288 K skin temperature",
        );
    }

    fn air_plot(&self, g: &mut Canvas, r: Rect) {
        let end = r.right() - PAD;
        let v = &self.current;
        let (label, tint) = if !v.has_fins && !v.has_panels {
            ("NO FINS", DIM)
        } else if v.stalled != 0 {
            ("STALL", RED)
        } else if v.has_panels {
            ("PANELS", MINT)
        } else {
            ("FINS", MINT)
        };
        if v.has_fins {
            for i in 0..4 {
                let c = if v.stalled & (1 << i) != 0 { RED } else { MINT };
                lamp(g, end - 102. + 13. * i as f32, r.y + 392., c);
            }
        }
        g.right(end, r.y + 385., 12., tint, BOLD, label);
        for (i, m) in Metric::ALL.into_iter().enumerate() {
            let b = cell(r, i);
            let selected = self.metric == m;
            if selected || g.over(b) {
                g.rounded(b, 3., if selected { 0x0d1c25ff } else { 0x485259ff });
            }
            if selected {
                g.rounded(rect(b.x, b.y + 2., 3., b.h - 4.), 1., m.color());
            }
            g.txt(
                b.x + 11.,
                b.cy() - 8.,
                14.,
                if selected { WHITE } else { STEEL },
                NORMAL,
                m.label(),
            );
            quantity(
                g,
                b.right() - 9.,
                b.cy() - 9.,
                m.read(v),
                m.unit(),
                m.color(),
            );
        }
        self.plot(g, r);
    }

    fn plot(&self, g: &mut Canvas, panel: Rect) {
        let m = self.metric;
        let r = graph(panel);
        let data = |p: &Sample| p.values[m as usize];
        let value = m.read(&self.current);
        let mut hi = value.max(0.);
        let mut lo = value.min(0.);
        for p in &self.curve {
            hi = hi.max(data(p));
            lo = lo.min(data(p));
        }
        let range = (hi - lo).max(1e-9);
        let y = |v: f64| r.bottom() - 6. - (r.h - 12.) * ((v - lo) / range) as f32;
        let x = |angle: f64| r.x + r.w * (0.5 + 0.5 * (angle / LIMIT) as f32);
        let peak = hi.max(-lo);
        let (scale, prefix) = units(peak);
        let precision = if peak * scale >= 100. {
            0
        } else if peak * scale > 1. {
            1
        } else {
            2
        };
        g.txt(panel.x + PAD, r.y - 25., 12., STEEL, BOLD, "ANGLE  (deg)");
        g.right(
            r.right(),
            r.y - 25.,
            12.,
            m.color(),
            BOLD,
            format_args!("{}  ({}{})", m.label(), prefix, m.unit()),
        );
        for value in [hi, 0., lo] {
            if value == 0. && (hi == 0. || lo == 0.) {
                continue;
            }
            if value == 0. && (y(lo) - y(0.) < 15. || y(0.) - y(hi) < 15.) {
                continue;
            }
            g.right(
                r.x - 10.,
                y(value) - 7.,
                11.,
                STEEL,
                MONO,
                format_args!("{:.precision$}", value * scale),
            );
        }
        if lo == 0. || hi == 0. {
            g.right(r.x - 10., y(0.) - 7., 11., STEEL, MONO, "0");
        }
        well(g, r.inset(-5.));
        let d = r.w / (SAMPLES - 1) as f32;
        for (i, p) in self.curve.iter().enumerate() {
            if p.stalled {
                let a = (r.x + (i as f32 - 0.5) * d).max(r.x);
                let b = (r.x + (i as f32 + 0.5) * d).min(r.right());
                g.fill(rect(a, r.y, b - a, r.h), alpha(RED, 34));
            }
        }
        for i in 0..=6 {
            g.fill(rect(r.x + r.w * i as f32 / 6., r.y, 1., r.h), 0x313f48ff);
        }
        for i in 0..=4 {
            g.fill(rect(r.x, r.y + r.h * i as f32 / 4., r.w, 1.), 0x313f48ff);
        }
        g.fill(rect(r.x, y(0.), r.w, 1.), 0x647780ff);
        for (i, p) in self.curve.windows(2).enumerate() {
            let u = r.x + i as f32 * d;
            g.line((u, y(data(&p[0]))), (u + d, y(data(&p[1]))), 2., m.color());
        }
        let cursor = x(self.wind.incidence.to_degrees());
        g.fill(rect(cursor - 0.5, r.y, 1., r.h), WHITE);
        g.circle(cursor, y(value), 5., BLACK);
        g.circle(cursor, y(value), 3.5, WHITE);
        for (i, t) in ANGLES.iter().enumerate() {
            g.center(
                r.x + 8. + (r.w - 16.) * 0.5 * i as f32,
                r.bottom() + 10.,
                12.,
                STEEL,
                MONO,
                *t,
            );
        }
        if self.curve.iter().any(|p| p.stalled) {
            g.fill(
                rect(panel.x + PAD, r.bottom() + 33., 11., 9.),
                alpha(RED, 138),
            );
            g.txt(
                panel.x + PAD + 18.,
                r.bottom() + 30.,
                12.,
                STEEL,
                NORMAL,
                "Stall range",
            );
        }
    }
}
