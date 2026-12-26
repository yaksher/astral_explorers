//! A horizontal speed sweep at fixed incidence. The graph uses D/q so
//! a change in density or speed cannot hide the shape of the drag rise.
use super::*;
use astral_explorers::flight::wind::AreaRule;

const NEAR: usize = 60;
const POINTS: usize = NEAR + 28;

fn speed(i: usize) -> f64 {
    if i < NEAR {
        (i + 1) as f64 / 20.
    } else {
        3. + (i + 1 - NEAR) as f64 * 0.25
    }
}

fn drag_area(r: &Reading) -> f64 {
    if r.pressure > 0. {
        r.drag / r.pressure
    } else {
        0.
    }
}

fn graph(panel: Rect) -> Rect {
    rect(panel.x + 52., panel.y + 114., panel.w - 75., 114.)
}

fn extent(panel: Rect) -> Rect {
    rect(panel.right() - 92., panel.y + 78., 79., 25.)
}

pub(super) struct Sweep {
    key: Option<(usize, Wind)>,
    area: Option<AreaRule>,
    drag: [f64; POINTS],
    wide: bool,
    #[cfg(test)]
    sweeps: usize,
}

impl Default for Sweep {
    fn default() -> Self {
        Self {
            key: None,
            area: None,
            drag: [0.; POINTS],
            wide: false,
            #[cfg(test)]
            sweeps: 0,
        }
    }
}

impl Sweep {
    fn limit(&self) -> f64 {
        if self.wide { 10. } else { 3. }
    }

    pub fn refresh(&mut self, tunnel: &mut Tunnel, row: usize, wind: Wind) {
        if wind.mach > 3. {
            self.wide = true;
        }
        let key = Some((row, Wind { mach: 0., ..wind }));
        if self.key == key {
            return;
        }
        if self.key.is_none_or(|(old, _)| old != row) {
            self.area = tunnel.area_rule(row);
        }
        for (i, sample) in self.drag.iter_mut().enumerate() {
            let w = Wind {
                mach: speed(i),
                ..wind
            };
            *sample = drag_area(&tunnel.sample(row, w).expect("bounded Mach sweep"));
        }
        self.key = key;
        #[cfg(test)]
        {
            self.sweeps += 1;
        }
    }

    pub fn input(&mut self, g: &Canvas, r: Rect, drag: &mut Option<Dial>, wind: &mut Wind) {
        if g.clicked(extent(r)) {
            self.wide = !self.wide;
            wind.mach = wind.mach.min(self.limit());
        }
        let chart = graph(r);
        if g.clicked(chart.inset(-4.)) {
            *drag = Some(Dial::Plot);
        }
        if *drag == Some(Dial::Plot) {
            let u = ((g.mx - chart.x) / chart.w).clamp(0., 1.);
            wind.mach = (f64::from(u) * self.limit() * 20.).round().max(1.) / 20.;
        }
    }

    pub fn draw(&self, g: &mut Canvas, r: Rect, w: Wind, current: &Reading) {
        let x = r.x + PAD;
        let end = r.right() - PAD;
        let area = drag_area(current);
        let d = graph(r);
        g.txt(x, r.y + 52., 15., WHITE, BOLD, "DRAG AREA");
        if current.pressure > 0. {
            g.right(
                end,
                r.y + 49.,
                18.,
                CYAN,
                MONO,
                format_args!("{area:.3} m^2"),
            );
        } else {
            g.right(end, r.y + 52., 14., STEEL, BOLD, "Still air");
        }
        g.txt(x, r.y + 84., 12., STEEL, NORMAL, "Drag / dynamic pressure");
        key(
            g,
            extent(r),
            if self.wide { "0-3 M" } else { "0-10 M" },
            false,
        );
        let samples = &self.drag[..if self.wide { POINTS } else { NEAR }];
        let peak = samples.iter().copied().fold(area, f64::max).max(0.001);
        let mx = |m: f64| d.x + d.w * (m / self.limit()) as f32;
        let y = |a: f64| d.bottom() - 4. - (d.h - 8.) * (a / peak) as f32;
        well(g, d.inset(-5.));
        g.fill(rect(mx(0.8), d.y, mx(1.2) - mx(0.8), d.h), alpha(GOLD, 31));
        for tick in 0..=2 {
            let v = 0.5 * peak * f64::from(tick);
            let line = y(v);
            g.fill(rect(d.x, line, d.w, 1.), 0x354752ff);
            let precision = if peak < 10. {
                2
            } else if peak < 100. {
                1
            } else {
                0
            };
            g.right(
                d.x - 9.,
                line - 7.,
                11.,
                STEEL,
                MONO,
                format_args!("{v:.precision$}"),
            );
        }
        let ticks: &[f64] = if self.wide {
            &[0., 1., 3., 5., 7., 10.]
        } else {
            &[0., 1., 2., 3.]
        };
        for &tick in ticks {
            let color = if tick == 1. { GOLD } else { STEEL };
            g.fill(rect(mx(tick), d.y, 1., d.h), alpha(color, 75));
            g.center(
                mx(tick),
                d.bottom() + 10.,
                12.,
                color,
                MONO,
                format_args!("{tick:.0}"),
            );
        }
        for (i, edge) in samples.windows(2).enumerate() {
            g.line(
                (mx(speed(i)), y(edge[0])),
                (mx(speed(i + 1)), y(edge[1])),
                2.2,
                CYAN,
            );
        }
        if current.pressure > 0. {
            let u = mx(w.mach);
            g.fill(rect(u, d.y, 1., d.h), WHITE);
            g.circle(u, y(area), 5., BLACK);
            g.circle(u, y(area), 3.5, WHITE);
        }
        g.txt(
            x,
            r.y + 263.,
            13.,
            WHITE,
            BOLD,
            format_args!("Mach {:.2}", w.mach),
        );
        g.right(end, r.y + 263., 12., GOLD, NORMAL, "Transonic   0.8-1.2");
        let stats = rect(x - 4., r.y + 289., end - x + 8., 81.);
        well(g, stats);
        for (i, (name, value, unit, tint)) in [
            ("Drag", current.drag, "N", CYAN),
            ("Lift", current.lift, "N", LIFT),
            ("Pitch moment", current.pitch, "Nm", GOLD),
        ]
        .into_iter()
        .enumerate()
        {
            let line = stats.y + 8. + i as f32 * 23.;
            g.txt(x + 5., line, 13., STEEL, NORMAL, name);
            quantity(g, end - 6., line, value, unit, tint);
        }
        if let Some(model) = &self.area {
            self.section_plot(g, r, model);
        } else {
            g.txt(x, r.y + 393., 14., WHITE, BOLD, "DRAG AREA BY SPEED");
            for (row, i) in [5, 20, 39, 67].into_iter().enumerate() {
                let y = r.y + 428. + row as f32 * 32.;
                g.txt(x, y, 13., STEEL, MONO, format_args!("Mach {:.2}", speed(i)));
                g.right(
                    end,
                    y,
                    14.,
                    CYAN,
                    MONO,
                    format_args!("{:.3} m^2", self.drag[i]),
                );
            }
            g.txt(
                x,
                r.y + 578.,
                12.,
                STEEL,
                NORMAL,
                "Add an LF fuselage or a Needle nose",
            );
            g.txt(
                x,
                r.y + 597.,
                12.,
                STEEL,
                NORMAL,
                "to see the cross-section plot.",
            );
        }
    }

    fn section_plot(&self, g: &mut Canvas, r: Rect, model: &AreaRule) {
        let x = r.x + PAD;
        let end = r.right() - PAD;
        g.txt(x, r.y + 388., 14., WHITE, BOLD, "CROSS SECTION");
        g.right(end, r.y + 389., 13., STEEL, MONO, "m^2");
        let d = rect(x + 6., r.y + 448., end - x - 12., 86.);
        let last = model.hull.len() - 1;
        let peak = model.total.iter().copied().fold(0., f64::max).max(1e-6);
        let px = |i: usize| d.x + d.w * i as f32 / last as f32;
        let py = |area: f64| d.bottom() - 3. - (d.h - 6.) * (area / peak) as f32;
        let i = if g.over(d) {
            (((g.mx - d.x) / d.w * last as f32).round() as usize).min(last)
        } else {
            model
                .total
                .iter()
                .enumerate()
                .max_by(|(_, a), (_, b)| a.total_cmp(b))
                .unwrap()
                .0
        };
        let y = r.y + 415.;
        g.txt(
            x,
            y,
            12.,
            STEEL,
            MONO,
            format_args!("Hull {:.2}", model.hull[i]),
        );
        g.right(
            end,
            y,
            12.,
            LIFT,
            MONO,
            format_args!("With wings {:.2}", model.total[i]),
        );
        well(g, d.inset(-5.));
        for j in 1..=last {
            for (series, tint) in [(&model.hull, STEEL), (&model.total, LIFT)] {
                g.line(
                    (px(j - 1), py(series[j - 1])),
                    (px(j), py(series[j])),
                    2.,
                    tint,
                );
            }
        }
        g.fill(rect(px(i), d.y, 1., d.h), WHITE);
        g.circle(px(i), py(model.total[i]), 3., WHITE);
        g.txt(x, r.y + 547., 12., STEEL, BOLD, "NOSE");
        g.right(end, r.y + 547., 12., STEEL, BOLD, "TAIL");
        let station = (i as f64 + 0.5) * model.step_m;
        g.center(
            r.cx(),
            r.y + 547.,
            12.,
            WHITE,
            MONO,
            format_args!("{station:.2} m"),
        );
        g.fill(rect(x, r.y + 574., end - x, 1.), 0x47565fff);
        g.txt(x, r.y + 586., 12., STEEL, NORMAL, "Area penalty at M 1.05");
        g.right(
            end,
            r.y + 585.,
            14.,
            GOLD,
            MONO,
            format_args!("{:.3} m^2", model.peak_m2),
        );
        g.txt(
            x,
            r.y + 610.,
            12.,
            STEEL,
            NORMAL,
            "Axial flow  /  Included in drag area",
        );
    }
}

#[test]
fn wind_pages_cache_speed_and_use_only_the_displayed_loads_and_stage() {
    use crate::platform::{Frame, Input, test_input};
    let mut e = Editor::plane_bench();
    e.replace(Craft::decode(include_str!("../../../examples/aileron-jet.craft")).unwrap());
    let original = e.craft.encode();
    e.open_wind().unwrap();
    let mut p = e.wind.take().unwrap();
    let w = p.wind;
    let mut f = Frame::default();
    let r = rect(
        test_input().width - PAD - WIDTH,
        TOP + (test_input().height - TOP - FOOT - HEIGHT) * 0.5,
        WIDTH,
        HEIGHT,
    );
    let click = |p: &mut Preview, f: &mut Frame, x, y| {
        let i = Input {
            mx: x,
            my: y,
            pressed: true,
            down: true,
            ..test_input()
        };
        f.texts.clear();
        p.draw(&mut Canvas::new(f, &i), 0., &e.craft, &e.report, false);
        p.drag = None;
    };
    click(&mut p, &mut f, r.cx(), r.y + 22.);
    assert!(p.page == Page::Mach && p.speed.sweeps == 1 && p.frame.is_none());
    assert!(f.texts.iter().any(|t| t.text == "CROSS SECTION"));
    let d = graph(r);
    click(&mut p, &mut f, d.cx(), d.cy());
    assert_eq!(p.wind, Wind { mach: 1.5, ..w });
    assert_eq!(p.speed.sweeps, 1);
    assert_eq!(drag_area(&p.current), p.speed.drag[29]);
    let mut cold = Tunnel::new(&e.report).unwrap();
    let fresh = cold.sample(0, p.wind).unwrap();
    assert_eq!(p.current.pitch, fresh.pitch);
    for (a, b) in p.tunnel.sites().zip(cold.sites()) {
        assert_eq!((a.force, a.couple, a.watts), (b.force, b.couple, b.watts));
    }
    click(&mut p, &mut f, extent(r).cx(), extent(r).cy());
    click(&mut p, &mut f, d.right(), d.cy());
    assert_eq!(p.wind.mach, 10.);
    assert_eq!(p.speed.sweeps, 1);
    assert_eq!(drag_area(&p.current), p.speed.drag[POINTS - 1]);
    click(&mut p, &mut f, r.right() - 50., r.y + 22.);
    assert!(p.page == Page::Frame && p.frame.as_ref().unwrap().stress().flex > 0.);
    assert!(f.texts.iter().any(|t| t.text == "HIGHEST LOAD"));
    p.wind.mach = 0.;
    click(&mut p, &mut f, r.right() - 50., r.y + 22.);
    assert_eq!(p.frame.as_ref().unwrap().stress().flex, 0.);
    click(&mut p, &mut f, r.cx(), r.y + 22.);
    assert!(f.texts.iter().any(|t| t.text == "Still air"));
    assert_eq!(p.speed.sweeps, 1);
    p.wind.incidence = 0.;
    p.sample(&e.report);
    assert_eq!(p.speed.sweeps, 2);
    click(&mut p, &mut f, r.x + 50., r.y + 22.);
    assert!(p.page == Page::Loads);
    assert!(p.curve.iter().all(|p| p.values == [0.; Metric::ALL.len()]));
    assert_eq!(original, e.craft.encode());
}

#[test]
fn wind_mach_chart_tracks_stage_and_handles_craft_without_lf_shells() {
    let mut e = Editor::default();
    e.capture_wind_mach().unwrap();
    let p = e.wind.as_mut().unwrap();
    for row in (0..e.report.groups.len()).rev() {
        p.row = row;
        p.sample(&e.report);
        assert_eq!(p.speed.sweeps, e.report.groups.len() - row);
        assert!(p.speed.area.is_none());
        assert_eq!(drag_area(&p.current), p.speed.drag[20]);
        assert_eq!(p.tunnel.sites().len(), e.report.groups[row].instances.len());
    }
}
