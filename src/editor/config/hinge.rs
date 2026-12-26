//! The part window owns the inspection row. Changing the view has no
//! effect on the stage list, undo history or physical control commands.
use super::*;
use astral_explorers::{
    craft::Instance,
    flight::{HingeLimit, PanelClearance},
};

pub(super) const HEIGHT: f32 = 76.;

#[derive(Clone, Copy)]
pub(super) struct Preview {
    row: usize,
    clearance: Option<PanelClearance>,
    copies: [usize; 2],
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
        r.bottom() - 44. - HEIGHT,
        29.,
        27.,
    )
}

impl Preview {
    pub(super) fn new(
        report: &Report,
        index: usize,
        wing: Option<Wing>,
        row: Option<usize>,
    ) -> Option<Self> {
        if !wing?.movable() {
            return None;
        }
        let row = row.map_or(last(report), |r| r.min(last(report)));
        Some(Self::at(report, index, row))
    }

    fn at(report: &Report, index: usize, row: usize) -> Self {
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
        Self {
            row,
            clearance,
            copies,
        }
    }

    pub(super) fn row(self) -> usize {
        self.row
    }

    pub(super) fn select(&mut self, g: &Canvas, r: Rect, report: &Report, index: usize) {
        let row = if g.clicked(button(r, false)) {
            self.row.saturating_sub(1)
        } else if g.clicked(button(r, true)) {
            (self.row + 1).min(last(report))
        } else {
            return;
        };
        if row != self.row {
            *self = Self::at(report, index, row);
        }
    }

    pub(super) fn draw(self, g: &mut Canvas, r: Rect, editor: &Editor, parked: bool) {
        let report = &editor.report;
        let prev = button(r, false);
        let next = button(r, true);
        let x = r.x + 14.;
        let y = prev.y;
        g.txt(x, y + 5., 13., WHITE, BOLD, "Hinge travel");
        if parked {
            g.txt(
                x,
                y + 34.,
                13.,
                STEEL,
                NORMAL,
                "Attach the panel to check travel",
            );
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
        let Some(check) = self.clearance else {
            g.txt(x, y + 34., 13., STEEL, NORMAL, "Panel absent in this stage");
            return;
        };
        let parts = instances(report, self.row);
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
            let copy = self.copies[i];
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
            let camera = editor
                .view
                .camera(rect(0., TOP, g.w, g.h - TOP - FOOT), &editor.orbit);
            let top = Tools::bounds().bottom();
            let bay = rect(LEFT, top, g.w - LEFT - RIGHT, g.h - top - FOOT);
            contact_marker(g, &camera, bay, r, point);
        }
    }
}
