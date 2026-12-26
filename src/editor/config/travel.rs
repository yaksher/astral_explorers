//! The part window owns the inspection row. Changing the view has no
//! effect on the stage list, undo history or physical control commands.
use super::*;
use astral_explorers::{
    craft::Instance,
    encounter::CrossSection,
    flight::{HingeLimit, JointTravel, PanelClearance, Vec3},
};

pub(super) const PANEL_HEIGHT: f32 = 76.;
pub(super) const DRIVE_HEIGHT: f32 = 124.;

pub(super) fn axial(part: Part) -> bool {
    matches!(part, Part::Slew | Part::Ram | Part::Elbow)
}

#[derive(Clone, Copy)]
pub(super) struct Preview {
    row: usize,
    check: Check,
}

#[derive(Clone, Copy)]
enum Check {
    Wing {
        clearance: Option<PanelClearance>,
        copies: [usize; 2],
    },
    Drive(Option<JointTravel>),
}

fn last(report: &Report) -> usize {
    (report.groups.len() + usize::from(report.pad.is_some())).saturating_sub(1)
}

fn instances(report: &Report, row: usize) -> &[Instance] {
    report
        .groups
        .get(row)
        .or(report.pad.as_ref())
        .map_or(&[], |g| &g.instances)
}

pub(super) fn button(r: Rect, up: bool) -> Rect {
    rect(
        r.right() - if up { 41. } else { 165. },
        r.bottom() - 44. - PANEL_HEIGHT,
        29.,
        27.,
    )
}

impl Preview {
    pub(super) fn new(editor: &Editor, index: usize, row: Option<usize>) -> Option<Self> {
        let part = editor.craft.part(index)?;
        let report = &editor.report;
        let row = row.map_or(last(report), |r| r.min(last(report)));
        if axial(part) {
            let limit = if editor.craft.is_floating(index) {
                None
            } else {
                JointTravel::check(&editor.craft, report, row, index)
            };
            return Some(Self {
                row,
                check: Check::Drive(limit),
            });
        }
        if !editor.craft.config(index)?.wing?.movable() {
            return None;
        }
        let parts = instances(report, row);
        let clearance = PanelClearance::check(parts, index);
        let copies = clearance.unwrap_or_default().limits.map(|limit| {
            limit.map_or(0, |l| {
                1 + parts[..l.slots[0]]
                    .iter()
                    .filter(|p| p.index == index)
                    .count()
            })
        });
        Some(Self {
            row,
            check: Check::Wing { clearance, copies },
        })
    }

    pub(super) fn row(self) -> usize {
        self.row
    }

    pub(super) fn select(&mut self, g: &Canvas, r: Rect, editor: &Editor, index: usize) {
        let report = &editor.report;
        let row = if g.clicked(button(r, false)) {
            self.row.saturating_sub(1)
        } else if g.clicked(button(r, true)) {
            (self.row + 1).min(last(report))
        } else {
            return;
        };
        if row != self.row
            && let Some(next) = Self::new(editor, index, Some(row))
        {
            *self = next;
        }
    }

    pub(super) fn draw(self, g: &mut Canvas, r: Rect, editor: &Editor, parked: bool) {
        let report = &editor.report;
        let prev = button(r, false);
        let next = button(r, true);
        let x = r.x + 14.;
        let y = prev.y;
        let (title, attach) = match self.check {
            Check::Drive(_) => ("Motor travel", "Attach the joint to check travel"),
            Check::Wing { .. } => ("Hinge travel", "Attach the panel to check travel"),
        };
        g.txt(x, y + 5., 13., WHITE, BOLD, title);
        if parked {
            g.txt(x, y + 34., 13., STEEL, NORMAL, attach);
            return;
        }
        well(
            g,
            rect(prev.right() + 4., y, next.x - prev.right() - 8., prev.h),
        );
        if self.row > 0 {
            key(g, prev, "-", false);
        }
        if self.row < last(report) {
            key(g, next, "+", false);
        }
        let cx = (prev.cx() + next.cx()) * 0.5;
        if self.row == report.groups.len() {
            g.center(cx, y + 6., 12., AMBER, MONO, "PAD");
        } else {
            g.center(
                cx,
                y + 6.,
                12.,
                AMBER,
                MONO,
                format_args!("STAGE {:02}", self.row),
            );
        }
        let parts = instances(report, self.row);
        let (check, copies) = match self.check {
            Check::Drive(limit) => return drive(g, r, editor, parts, limit),
            Check::Wing { clearance, copies } => (clearance, copies),
        };
        let Some(check) = check else {
            g.txt(x, y + 34., 13., STEEL, NORMAL, "Panel absent in this stage");
            return;
        };
        let mut selected = check
            .limits
            .into_iter()
            .flatten()
            .filter(|l| l.point.is_some())
            .min_by(|a, b| a.radians.total_cmp(&b.radians));
        for (i, limit) in check.limits.into_iter().enumerate() {
            let angle = limit
                .map_or(PanelClearance::THROW, |v| v.radians)
                .to_degrees();
            let sign = if i == 0 { '-' } else { '+' };
            let tint = if limit.is_none() { MINT } else { AMBER };
            let top = y + 31. + 18. * i as f32;
            g.txt(
                x,
                top,
                12.,
                tint,
                MONO,
                format_args!("{sign}{angle:.2} deg"),
            );
            if g.over(rect(x, top - 2., r.w - 28., 17.)) {
                selected = limit;
            }
            let Some(HingeLimit {
                slots: [_, obstacle],
                point,
                ..
            }) = limit
            else {
                g.txt(x + 87., top, 12., STEEL, NORMAL, "Clear");
                continue;
            };
            let copy = copies[i];
            // Reserve three digits for a u8 copy number. Write directly
            // into the canvas's reusable text buffer each frame.
            let (what, prefix) = if point.is_none() {
                ("uncertain at", "Copy 888 uncertain at ")
            } else {
                ("hits", "Copy 888 hits ")
            };
            let other = &parts[obstacle];
            let name = other.wing.map_or(other.part, |w| w.preset);
            let label = &name.spec().label;
            let width = |s| crate::platform::measure(s, 12., NORMAL);
            if width(prefix) + width(label) <= r.w - 115. {
                g.txt(
                    x + 87.,
                    top,
                    12.,
                    tint,
                    NORMAL,
                    format_args!("Copy {copy} {what} {label}"),
                );
            } else {
                g.txt(
                    x + 87.,
                    top,
                    12.,
                    tint,
                    NORMAL,
                    format_args!("Copy {copy} {what} #{}", obstacle + 1),
                );
            }
        }
        if let Some(HingeLimit {
            point: Some(point), ..
        }) = selected
        {
            mark(g, r, editor, point, None);
        }
    }
}

fn mark(g: &mut Canvas, r: Rect, editor: &Editor, point: Vec3, section: Option<CrossSection>) {
    let camera = editor
        .view
        .camera(rect(0., TOP, g.w, g.h - TOP - FOOT), &editor.orbit);
    let top = Tools::bounds().bottom();
    let bay = rect(LEFT, top, g.w - LEFT - RIGHT, g.h - top - FOOT);
    if let Some(section) = section {
        boundary(g, &camera, bay, r, section);
    }
    contact_marker(g, &camera, bay, r, point);
}

// A cabin's visible shell can be narrower than its collision envelope.
// Trace the latter at the actual contact height, in assembly coordinates.
fn boundary(
    g: &mut Canvas,
    camera: &spatial::Camera,
    bay: Rect,
    panel: Rect,
    section: CrossSection,
) {
    let mut dash = |a: Vec3, b: Vec3| {
        let b = a + (b - a) * 0.68;
        if camera.view_point(a).z < 0.1 || camera.view_point(b).z < 0.1 {
            return;
        }
        let project = |p: Vec3| camera.project(p.x as f32, -p.y as f32, p.z as f32);
        let (a, b) = (project(a), project(b));
        if !bay.inset(2.).has(a.0, a.1)
            || !bay.inset(2.).has(b.0, b.1)
            || (a.0.max(b.0) >= panel.x
                && a.0.min(b.0) <= panel.right()
                && a.1.max(b.1) >= panel.y
                && a.1.min(b.1) <= panel.bottom())
        {
            return;
        }
        g.line(a, b, 3., alpha(BLACK, 160));
        g.line(a, b, 1.3, GOLD);
    };
    match section {
        CrossSection::Disk {
            center,
            axis,
            radius,
        } => {
            let basis = if axis.x.abs() < 0.8 { Vec3::X } else { Vec3::Z };
            let u = axis.cross(basis).normalized() * radius;
            let v = axis.cross(u);
            static CIRCLE: std::sync::LazyLock<[(f64, f64); 48]> = std::sync::LazyLock::new(|| {
                std::array::from_fn(|i| ((i + 1) as f64 * std::f64::consts::TAU / 48.).sin_cos())
            });
            let mut a = center + u;
            for &(sin, cos) in CIRCLE.iter() {
                let b = center + u * cos + v * sin;
                dash(a, b);
                a = b;
            }
        }
        CrossSection::Rectangle { center, u, v } => {
            let mut a = center + u + v;
            for side in [u * -2., v * -2., u * 2., v * 2.] {
                let delta = side * (1. / 12.);
                for _ in 0..12 {
                    dash(a, a + delta);
                    a = a + delta;
                }
            }
        }
    }
}

fn drive(g: &mut Canvas, r: Rect, editor: &Editor, parts: &[Instance], limit: Option<JointTravel>) {
    let x = r.x + 14.;
    let y = button(r, false).y;
    let Some(limit) = limit else {
        g.txt(x, y + 34., 13., STEEL, NORMAL, "Joint absent in this stage");
        return;
    };
    let fraction = match limit {
        JointTravel::Limited { fraction, .. } => fraction,
        JointTravel::NoOutput | JointTravel::Braced => 0.,
        JointTravel::Clear => 1.,
    };
    let color = if limit == JointTravel::Clear {
        MINT
    } else {
        AMBER
    };
    let bar = rect(x, y + 40., r.w - 140., 10.);
    well(g, bar);
    let bar = bar.inset(2.);
    let w = bar.w * fraction as f32;
    if w > 0. {
        g.fill(rect(bar.x, bar.y, w, bar.h), color);
    }
    g.fill(rect(bar.x + w - 1., bar.y - 4., 2., bar.h + 8.), WHITE);
    let status = match limit {
        JointTravel::Clear => "clear",
        JointTravel::Limited { contact: None, .. } => "tested",
        _ => "limit",
    };
    g.right(
        r.right() - 14.,
        y + 36.,
        13.,
        color,
        MONO,
        format_args!("{:.1}% {status}", 100. * fraction),
    );
    let line = y + 61.;
    let message = match limit {
        JointTravel::Clear => "Full stroke available",
        JointTravel::NoOutput => "Fit a payload above the joint",
        JointTravel::Braced => "Check for a brace across the joint",
        JointTravel::Limited {
            slots: [a, b],
            contact,
            ..
        } => {
            let name = |i: usize| {
                let p = &parts[i];
                &p.wing.map_or(p.part, |w| w.preset).spec().label
            };
            let (first, second) = (name(a), name(b));
            let action = if contact.is_some() { "hits" } else { "near" };
            let width = |v| crate::platform::measure(v, 12., NORMAL);
            if width(first) + width(second) + width(" near ") <= r.w - 30. {
                g.txt(
                    x,
                    line,
                    12.,
                    color,
                    NORMAL,
                    format_args!("{first} {action} {second}"),
                );
            } else {
                g.txt(
                    x,
                    line,
                    12.,
                    color,
                    NORMAL,
                    format_args!("Part #{} {action} part #{}", a + 1, b + 1),
                );
            }
            if let Some((point, section)) = contact {
                mark(g, r, editor, point, Some(section));
            }
            ""
        }
    };
    if !message.is_empty() {
        g.txt(x, line, 12., color, NORMAL, message);
    }
    g.txt(
        x,
        y + 88.,
        12.,
        STEEL,
        NORMAL,
        "From zero with the gear stowed",
    );
}
