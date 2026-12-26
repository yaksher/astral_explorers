use super::*;

impl Preview {
    pub(super) fn header(&mut self, g: &mut Canvas, report: &Report) -> bool {
        rails(g);
        for (j, len) in [24., 32., 19.].into_iter().enumerate() {
            let y = 21. + 10. * j as f32;
            g.line((21., y), (21. + len, y), 2.5, CYAN);
            g.arc((21. + len, y - 4.), 4., -1.57, 1.57, 2.5, CYAN);
        }
        g.txt(72., 10., 18., WHITE, BOLD, "WIND TUNNEL");
        g.txt(73., 34., 12., STEEL, MONO, "EARTH    /    STEADY FLOW");
        let x = g.w * 0.5;
        let prev = rect(x - 114., 13., 37., 37.);
        let next = rect(x + 77., 13., 37., 37.);
        let last = report.groups.len() - 1;
        if (key(g, prev, "-", false) || g.hit(b'[')) && self.row > 0 {
            self.row -= 1;
        }
        if (key(g, next, "+", false) || g.hit(b']')) && self.row < last {
            self.row += 1;
        }
        well(g, rect(x - 71., 12., 142., 39.));
        g.center(
            x,
            21.,
            16.,
            AMBER,
            MONO,
            format_args!("STAGE {:02}", self.row),
        );
        let n = report.groups[self.row].instances.len();
        g.txt(
            next.right() + 16.,
            23.,
            13.,
            STEEL,
            MONO,
            format_args!("{n} PARTS"),
        );
        let y = g.h - FOOT + 14.;
        g.txt(
            20.,
            y,
            12.,
            STEEL,
            MONO,
            "RMB   Orbit     Scroll   Zoom     Shift + scroll   Pan     C   Center",
        );
        g.right(
            g.w - 20.,
            y,
            12.,
            STEEL,
            MONO,
            if self.page == Page::Frame {
                "Click part   Pin     < >   Inspect next part     [ ]   Stage"
            } else if self.page == Page::Mach {
                "Drag plot   Set Mach     Hover section   Inspect     [ ]   Stage"
            } else if self.comparison.is_some() {
                "Drag L/D   Set Mach     Drag loads   Set angle     [ ]   Stage"
            } else {
                "Drag plot   Set angle     [ ]   Stage     Click part   Pin"
            },
        );
        key(
            g,
            rect(g.w - 190., 11., 174., 41.),
            "Esc    Back to assembly",
            false,
        )
    }

    pub(super) fn controls(&mut self, g: &mut Canvas, r: Rect, group: &Group) {
        panel(g, r);
        let x = r.x + PAD;
        let w = r.w - 2. * PAD;
        g.txt(x, r.y + 16., 15., WHITE, BOLD, "TEST CONDITIONS");
        if key(
            g,
            rect(r.right() - 78., r.y + 11., 62., 28.),
            "Reset",
            false,
        ) {
            self.wind = Wind::default();
            if self.orbit.horizontal {
                self.wind.roll = std::f64::consts::FRAC_PI_2;
            }
        }
        for (i, (name, mach, altitude, alpha)) in [
            ("Ascent", 0.35, 2_000., 4_f64),
            ("Sonic", 1., 10_000., 8.),
            ("Entry", 6., 32_000., 20.),
        ]
        .into_iter()
        .enumerate()
        {
            let cell = (w + 5.) / 3.;
            let active = self.wind.mach == mach
                && self.wind.altitude == altitude
                && (self.wind.incidence - alpha.to_radians()).abs() < 1e-9;
            if key(
                g,
                rect(x + i as f32 * cell, r.y + 52., cell - 5., 32.),
                name,
                active,
            ) {
                self.wind.mach = mach;
                self.wind.altitude = altitude;
                self.wind.incidence = alpha.to_radians();
            }
        }
        let pitch = group.instances.iter().any(|v| {
            v.wing
                .is_some_and(|w| w.control == craft::WingControl::Movable)
                || (v.exposed && v.column == 0 && v.part.spec().fins)
        });
        let roll = pitch || group.instances.iter().any(|v| v.movable_panel());
        let gear = group.instances.iter().any(|v| v.part.deployable_gear());
        if !gear {
            self.wind.gear_down = false;
        }
        if !pitch {
            self.wind.control = 0.;
        }
        if !roll {
            self.wind.roll_control = 0.;
        }
        for (i, (dial, label, min, max, step, unit, decimals)) in [
            (Dial::Mach, "Mach", 0., 10., 0.05, "", 2),
            (Dial::Altitude, "Altitude", 0., 69., 0.25, " km", 2),
            (
                Dial::Incidence,
                "Angle of attack",
                -LIMIT,
                LIMIT,
                0.5,
                " deg",
                1,
            ),
            (Dial::Roll, "Roll angle", -180., 180., 5., " deg", 0),
            (Dial::Control, "Pitch command", -100., 100., 1., "%", 0),
            (Dial::RollControl, "Roll command", -100., 100., 1., "%", 0),
            (Dial::Fuel, "Fuel load", 0., 100., 1., "%", 0),
        ]
        .into_iter()
        .enumerate()
        {
            let y = r.y + 100. + i as f32 * 52.;
            let enabled = match dial {
                Dial::Control => pitch,
                Dial::RollControl => roll,
                _ => true,
            };
            let area = rect(x, y - 4., w, 51.);
            let rail = rect(x + 6., y + 28., w - 12., 6.);
            let hot = enabled && g.over(area);
            if enabled && g.clicked(area) {
                self.drag = Some(dial);
            }
            let active = self.drag == Some(dial);
            let mut v = dial.get(self.wind);
            if active || (hot && self.drag.is_none() && g.i.scroll != 0.) {
                let next = if active {
                    let p = ((g.mx - rail.x) / rail.w).clamp(0., 1.);
                    min + f64::from(p) * (max - min)
                } else {
                    v + step * f64::from(g.i.scroll.signum())
                };
                v = ((next / step).round() * step).clamp(min, max);
                dial.set(&mut self.wind, v);
            }
            let tint = if active || hot {
                AMBER
            } else if enabled {
                CYAN
            } else {
                DIM
            };
            g.txt(x, y, 14., if enabled { WHITE } else { DIM }, NORMAL, label);
            if enabled {
                g.right(
                    x + w,
                    y - 1.,
                    15.,
                    tint,
                    MONO,
                    format_args!("{v:.decimals$}{unit}"),
                );
            } else {
                g.right(x + w, y, 13., DIM, MONO, "No controls");
            }
            let tx = |value: f64| rail.x + rail.w * ((value - min) / (max - min)) as f32;
            let a = tx(0.);
            let b = tx(v);
            g.rounded(rail, 2., BLACK);
            g.fill(
                rect(a.min(b), rail.y + 1., (a - b).abs(), 4.),
                alpha(tint, 185),
            );
            for j in 0..=10 {
                let t = rail.x + rail.w * j as f32 * 0.1;
                let h = if j % 5 == 0 { 6. } else { 3. };
                g.fill(rect(t - 0.5, rail.y - h - 1., 1., h), DIM);
            }
            if enabled {
                bevel(g, rect(b - 6., rail.y - 6., 12., 18.), 3., BLACK, BLACK);
                bevel(
                    g,
                    rect(b - 5., rail.y - 5., 10., 16.),
                    2.,
                    if hot || active { AMBER } else { WHITE },
                    STEEL,
                );
                g.fill(rect(b - 1., rail.y - 2., 2., 10.), 0x35454fff);
            }
        }
        let y = r.y + 468.;
        g.txt(
            x,
            y + 7.,
            14.,
            if gear { WHITE } else { DIM },
            NORMAL,
            "Landing gear",
        );
        if gear {
            let label = if self.wind.gear_down {
                "G   Down"
            } else {
                "G   Up"
            };
            if key(
                g,
                rect(x + w - 111., y, 111., 32.),
                label,
                self.wind.gear_down,
            ) || g.hit(b'G')
            {
                self.wind.gear_down = !self.wind.gear_down;
            }
        } else {
            let fixed = group.instances.iter().any(|v| v.part.spec().runway_wheel);
            g.right(
                x + w,
                y + 8.,
                13.,
                if fixed { WHITE } else { DIM },
                MONO,
                if fixed { "Fixed wheels" } else { "Not fitted" },
            );
        }
    }
    pub(super) fn summary(&self, g: &mut Canvas, r: Rect) {
        let b = rect(r.x + 11., r.bottom() - 127., r.w - 22., 116.);
        well(g, b);
        let x = b.x + 10.;
        let end = b.right() - 10.;
        let v = &self.current;
        for (i, title) in ["Velocity", "Dynamic pressure", "Reynolds / m", "Wet mass"]
            .into_iter()
            .enumerate()
        {
            let y = b.y + 10. + i as f32 * 26.;
            g.txt(x, y, 13., STEEL, NORMAL, title);
            match i {
                0 => g.right(end, y, 14., MINT, MONO, format_args!("{:.1} m/s", v.speed)),
                1 => quantity(g, end, y, v.pressure, "Pa", MINT),
                2 => g.right(
                    end,
                    y,
                    14.,
                    MINT,
                    MONO,
                    format_args!("{:.2e}", v.reynolds_per_m),
                ),
                _ => g.right(
                    end,
                    y,
                    14.,
                    MINT,
                    MONO,
                    format_args!("{:.2} t", v.mass * 0.001),
                ),
            }
        }
    }
}

impl Dial {
    fn get(self, w: Wind) -> f64 {
        match self {
            Self::Mach | Self::Comparison => w.mach,
            Self::Altitude => w.altitude * 0.001,
            Self::Incidence | Self::Plot => w.incidence.to_degrees(),
            Self::Roll => w.roll.to_degrees(),
            Self::Control => w.control * 100.,
            Self::RollControl => w.roll_control * 100.,
            Self::Fuel => w.fuel * 100.,
        }
    }
    fn set(self, w: &mut Wind, v: f64) {
        match self {
            Self::Mach | Self::Comparison => w.mach = v,
            Self::Altitude => w.altitude = v * 1000.,
            Self::Incidence | Self::Plot => w.incidence = v.to_radians(),
            Self::Roll => w.roll = v.to_radians(),
            Self::Control => w.control = v * 0.01,
            Self::RollControl => w.roll_control = v * 0.01,
            Self::Fuel => w.fuel = v * 0.01,
        }
    }
}
