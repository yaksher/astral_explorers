//! Side section at a fixed scale for each fitting, so the handles stay
//! under the pointer as the exit grows or moves away from the throat.
use super::*;

struct Section {
    x: f32,
    top: f32,
    neck: f32,
    bottom: f32,
    scale: f32,
    radius: f32,
}

impl Section {
    fn new(r: Rect, part: Part, design: EngineDesign) -> Self {
        let largest = EngineDesign {
            length: *EngineDesign::LENGTH.end(),
            exit: *EngineDesign::EXIT.end(),
            ..design
        };
        let max_radius = largest.exit_radius(part) as f32;
        let chamber = EngineDesign::chamber_length(part) as f32;
        let height = chamber + largest.length(part) as f32;
        let scale = ((r.w - 42.) / (2. * max_radius)).min((r.h - 90.) / height);
        let top = r.cy() - scale * height * 0.5 - 4.;
        let neck = top + scale * chamber;
        Self {
            x: r.cx(),
            top,
            neck,
            bottom: neck + scale * design.length(part) as f32,
            scale,
            radius: max_radius * scale,
        }
    }

    fn point(&self, d: EngineDesign, f: Field, side: i8) -> (f32, f32) {
        let x = self.x + self.radius * f.value(d) as f32 * side as f32 / 100.;
        (x, if f == Throat { self.neck } else { self.bottom })
    }
}

impl Designer {
    /// The minimum gap only shrinks as the allowed cone grows. Search
    /// the integer percentages the installed gimbal control can represent.
    fn fitting_limit(&self) -> u8 {
        let (mut lo, mut hi) = (0, self.gimbal_limit);
        while hi - lo > 1 {
            let mid = lo + (hi - lo) / 2;
            if self.draft.bell_margin(self.part, mid).unwrap() >= 0. {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        lo
    }

    pub(super) fn sweep_control(&mut self, g: &mut Canvas, r: Rect, original: u8) -> bool {
        let limit = self.gimbal_limit;
        let Some(gap) = self.draft.bell_margin(self.part, limit) else {
            return false;
        };
        let row = r.bottom() + 97.;
        let button = rect(r.right() - 96., row - 5., 96., 24.);
        let overlap = gap < 0.;
        let changed = limit != original;
        g.txt(
            r.x,
            row,
            13.,
            STEEL,
            BOLD,
            format_args!("Bell gap at {limit}%"),
        );
        g.right(
            if overlap || changed {
                button.x - 9.
            } else {
                r.right()
            },
            row,
            13.,
            if overlap { AMBER } else { MINT },
            MONO,
            format_args!("{:.1} mm", gap * 1000.),
        );
        if overlap {
            let fit = self.fitting_limit();
            if key(g, button, format_args!("Limit to {fit}%"), false) {
                self.gimbal_limit = fit;
            }
        } else if changed && key(g, button, "Reset limit", false) {
            self.gimbal_limit = original;
        }
        overlap
    }

    pub(super) fn handles(&mut self, g: &Canvas, r: Rect) {
        let view = Section::new(r, self.part, self.draft);
        if g.i.pressed {
            let side = if g.mx < view.x { -1 } else { 1 };
            for f in [Throat, Exit] {
                let (x, y) = view.point(self.draft, f, side);
                if (g.mx - x).hypot(g.my - y) < 11. {
                    self.drag = Some(Drag::Rim(f, side));
                }
            }
        }
        if let Some(Drag::Rim(f, side)) = self.drag {
            let width = (g.mx - view.x) * side as f32;
            f.set(&mut self.draft, (100. * width / view.radius).round() as i32);
        }
    }

    pub(super) fn section(&self, g: &mut Canvas, r: Rect) {
        let part = self.part;
        let d = self.draft;
        let view = Section::new(r, part, d);
        let Section {
            x,
            top,
            neck,
            bottom,
            scale,
            ..
        } = view;
        g.txt(r.x, r.y - 30., 13., STEEL, BOLD, "BELL SECTION");
        g.right(
            r.right(),
            r.y - 30.,
            13.,
            BLUE,
            MONO,
            format_args!("Area ratio   {:.1} : 1", d.expansion()),
        );
        well(g, r);
        for i in -7..=7 {
            let px = x + 20. * i as f32;
            g.line((px, r.y + 2.), (px, r.bottom() - 2.), 0.8, GRID);
            let py = r.cy() + 20. * i as f32;
            g.line((r.x + 2., py), (r.right() - 2., py), 0.8, GRID);
        }
        // Mark the original exit plane while the bell moves at fixed scale.
        let stock = neck
            + (part.spec().height
                - part.spec().nozzles().shoulder
                - EngineDesign::chamber_length(part) as f32)
                * scale;
        if stock - bottom > 30. || bottom - stock > 8. {
            for i in 0..30 {
                let left = r.x + 6. + i as f32 * 10.;
                g.line((left, stock), (left + 5., stock), 1., STEEL);
            }
        }
        let chamber = d.chamber_radius(part) as f32 * scale;
        let throat = d.radius_at(part, 0.) as f32 * scale;
        let flare = top + (neck - top) * 0.7;
        let stations = [(top, chamber), (flare, chamber), (neck, throat)]
            .into_iter()
            .chain((1..=32).map(|i| {
                let t = i as f32 / 32.;
                (
                    neck + t * (bottom - neck),
                    d.radius_at(part, t.into()) as f32 * scale,
                )
            }));
        let mut prev = (top, chamber);
        for (i, (y, b)) in stations.enumerate().skip(1) {
            let (y0, a) = prev;
            let t = (y - top) / (bottom - top);
            let ink = mix(0x924b21ff, 0x164164ff, t.sqrt());
            g.quad([(x - a, y0), (x + a, y0), (x + b, y), (x - b, y)], [ink; 4]);
            for dir in [-1., 1.] {
                let start = (x + dir * a, y0);
                let end = (x + dir * b, y);
                g.line(start, end, 4., if i <= 2 { AMBER } else { BLUE });
                g.line(start, end, 1.4, WHITE);
            }
            prev = (y, b);
        }
        for i in 0..4 {
            let y = top + (flare - top) * i as f32 / 4.;
            for dir in [-1., 1.] {
                let px = x + dir * chamber;
                g.line((px, y), (px + dir * 5., y), 2., AMBER);
            }
        }
        for i in 0..=((bottom - top) / 10.) as usize {
            let y = top + i as f32 * 10.;
            g.line((x, y), (x, y + 5.), 1., alpha(WHITE, 160));
        }
        for f in [Throat, Exit] {
            let (left, y) = view.point(d, f, -1);
            let (right, _) = view.point(d, f, 1);
            g.line((left, y), (right, y), 1., BLUE);
            for px in [left, right] {
                let hot = (g.mx - px).hypot(g.my - y) < 11.
                    || matches!(self.drag,Some(Drag::Rim(held, _)) if held == f);
                g.circle(px, y, 6., BLACK);
                g.circle(px, y, 4.5, if hot { GOLD } else { BLUE });
                g.circle(px, y, 2., BLACK);
            }
        }
        g.center(x, top - 27., 12., AMBER, BOLD, "CHAMBER");
        g.center(
            x,
            bottom + 12.,
            12.,
            BLUE,
            BOLD,
            format_args!("EXIT    /    {:.0} mm overall", d.height(part) * 1000.),
        );
        let y = r.bottom() + 13.;
        g.center(
            x,
            y,
            13.,
            WHITE,
            NORMAL,
            "Drag the blue points to change diameter.",
        );
        for (i, (name, value)) in [
            ("Exit pressure", self.curve.exit_atm),
            ("Mass flow", self.curve.flow),
        ]
        .into_iter()
        .enumerate()
        {
            let row = y + 34. + 25. * i as f32;
            g.txt(r.x, row, 14., STEEL, BOLD, name);
            if i == 0 {
                g.right(
                    r.right(),
                    row,
                    14.,
                    WHITE,
                    MONO,
                    format_args!("{value:.3} atm"),
                );
            } else {
                g.right(
                    r.right(),
                    row,
                    14.,
                    MINT,
                    MONO,
                    format_args!("{value:.2} kg/s"),
                );
            }
        }
    }
}

#[test]
fn custom_engine_shortening_moves_only_the_exit_handles() {
    let r = rect(0., 0., 308., 337.);
    for part in [Part::LMDE, Part::Merlin, Part::FiveF1, Part::TwinRL10] {
        let long = EngineDesign {
            length: 85,
            ..EngineDesign::for_part(part).unwrap()
        };
        let short = EngineDesign { length: 35, ..long };
        let a = Section::new(r, part, long);
        let b = Section::new(r, part, short);
        assert_eq!((a.top, a.scale), (b.top, b.scale));
        assert_eq!(a.point(long, Throat, 1), b.point(short, Throat, 1));
        let travel = (long.length(part) - short.length(part)) as f32 * a.scale;
        assert!((a.bottom - b.bottom - travel).abs() < 0.001);
    }
}

#[test]
fn custom_engine_direct_handles_change_only_the_chosen_dimension() {
    use crate::platform::{Frame, Input, test_input};
    let mut e = Editor::lunar();
    e.capture_engine().unwrap();
    let b = e.engine.as_mut().unwrap();
    let r = rect(0., 0., 308., 337.);
    for (f, side) in [(Exit, 1), (Throat, -1)] {
        let mut expected = b.draft;
        let view = Section::new(r, b.part, expected);
        let (mx, my) = view.point(expected, f, side);
        let press = Input {
            mx,
            my,
            pressed: true,
            down: true,
            ..test_input()
        };
        b.handles(&Canvas::new(&mut Frame::default(), &press), r);
        f.set(&mut expected, f.bounds().0);
        let (mx, my) = view.point(expected, f, side);
        let drag = Input {
            mx,
            my,
            down: true,
            ..test_input()
        };
        b.handles(&Canvas::new(&mut Frame::default(), &drag), r);
        assert_eq!(b.draft, expected);
    }
}
