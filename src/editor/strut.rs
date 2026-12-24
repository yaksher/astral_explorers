//! Each click targets one physical copy. Keep the first surface point in
//! design space so the camera can orbit between clicks.
use super::*;
use astral_explorers::{craft::Strut, flight::Vec3};

#[derive(Default)]
pub(super) struct Preview {
    first: Option<(usize, Vec3)>,
}

pub(super) fn icon(g: &mut Canvas, x: f32, y: f32, color: Color) {
    let ends = [(x - 8., y + 7.), (x + 8., y - 7.)];
    g.line(ends[0], ends[1], 3.5, color);
    for (x, y) in ends {
        g.circle(x, y, 4., color);
        g.circle(x, y, 2., BLACK);
    }
}

fn project(camera: &spatial::Camera, p: Vec3) -> (f32, f32) {
    camera.project(p.x as f32, -p.y as f32, p.z as f32)
}

fn pin(g: &mut Canvas, (x, y): (f32, f32), color: Color) {
    g.circle(x, y, 7., BLACK);
    g.ring(x, y, 5., 2., color);
    g.circle(x, y, 2., color);
}

fn remove_button(g: &mut Canvas, (x, y): (f32, f32), color: Color) {
    g.circle(x, y, 11., INK);
    g.ring(x, y, 9., 2., color);
    for s in [-4., 4.] {
        g.line((x - 4., y + s), (x + 4., y - s), 2., color);
    }
}

impl Editor {
    pub(crate) fn open_struts(&mut self) {
        self.part_window = None;
        self.right_click = None;
        self.struts = Some(Preview::default());
    }

    // Only the midpoint removes a strut. The hull beside either end
    // remains available for a second brace, even on small parts.
    fn strut_markers(
        &self,
        g: &mut Canvas,
        c: &spatial::Camera,
        can_remove: bool,
    ) -> Option<usize> {
        let mut closest = 11.;
        let mut focus = None;
        for (i, strut) in self.craft.struts().iter().enumerate() {
            let [a, b] = strut.points(self.report.instances());
            if c.view_point(a).z < 0.1 || c.view_point(b).z < 0.1 {
                continue;
            }
            let mid = project(c, (a + b) * 0.5);
            let (a, b) = (project(c, a), project(c, b));
            // Leave the 3D shaft visible. A faint line identifies
            // the ends of a brace on the far side of the vehicle.
            g.line(a, b, 1.5, alpha(MINT, 110));
            if can_remove {
                remove_button(g, mid, MINT);
                let distance = (mid.0 - g.mx).hypot(mid.1 - g.my);
                if distance < closest && !g.i.right_down {
                    focus = Some((i, a, b, mid));
                    closest = distance;
                }
            }
        }
        let (i, a, b, mid) = focus?;
        g.line(a, b, 5., BLACK);
        g.line(a, b, 2., RED);
        remove_button(g, mid, RED);
        Some(i)
    }

    pub(super) fn draw_struts(&mut self, g: &mut Canvas, time: f32, already_open: bool) {
        let mut plan = self.struts.take().expect("strut tool");
        let bay = rect(0., TOP, g.w, g.h - TOP - FOOT);
        if g.hit(b'C') {
            self.reset_view();
        }
        self.orbit.update_bay(g, bay, false);
        g.scene(0, bay, time);
        let camera = self
            .view
            .draw_assembly(g, bay, &self.orbit, &self.craft, &self.report);
        let inside = already_open && g.over(bay) && !g.i.right_down;
        let remove = self.strut_markers(g, &camera, plan.first.is_none());
        let hit = if inside && remove.is_none() && self.report.instances().len() >= 2 {
            camera.strut_hit(g)
        } else {
            None
        };
        let edit = match (remove, plan.first, hit) {
            (Some(i), _, _) if g.i.pressed => self.craft.without_strut(i).map(Some),
            (_, Some((a, p)), Some((b, q))) if g.i.pressed => {
                self.craft.with_strut([a, b], [p, q]).map(Some)
            }
            (_, Some((a, p)), Some((b, q))) => self
                .craft
                .preview_strut(self.report.instances(), [a, b], [p, q])
                .map(|_| None),
            (_, _, Some((slot, _))) => {
                Strut::check_host(self.report.instances()[slot].part).map(|()| None)
            }
            _ => Ok(None),
        };
        let (hint, color) = match &edit {
            Err(problem) => (*problem, RED),
            _ if remove.is_some() => ("Click to remove this strut", RED),
            _ if self.report.instances().len() < 2 => ("Attach at least two parts first", AMBER),
            _ if plan.first.is_some() => ("Click a different part to finish", BLUE),
            _ => ("Click a part to start a strut", MINT),
        };
        if let Some((_, p)) = plan.first {
            let a = project(&camera, p);
            if inside {
                let b = (g.mx, g.my);
                g.line(a, b, 6., BLACK);
                g.line(a, b, 3., if hit.is_some() { color } else { STEEL });
            }
            pin(g, a, GOLD);
        }
        if hit.is_some() {
            pin(g, (g.mx, g.my), color);
        }

        rails(g);
        icon(g, 33., 31., GOLD);
        g.txt(57., 11., 18., WHITE, BOLD, "RIGID STRUT");
        g.txt(
            58.,
            34.,
            12.,
            STEEL,
            MONO,
            format_args!("{} INSTALLED", self.craft.struts().len()),
        );
        well(g, rect(212., 9., 290., 44.));
        g.txt(
            226.,
            23.,
            13.,
            WHITE,
            MONO,
            format_args!(
                "{:.0} kN compression   {:.0} MN tension",
                Strut::COMPRESSION / 1e3,
                Strut::TENSION / 1e6
            ),
        );
        g.txt(524., 22., 14., color, BOLD, hint);
        if edit.is_ok()
            && let (Some((_, a)), Some((_, b))) = (plan.first, hit)
        {
            g.right(
                g.w - 328.,
                22.,
                14.,
                WHITE,
                MONO,
                format_args!("{:.2} m", (b - a).len()),
            );
        }
        let y = g.h - FOOT + 14.;
        g.txt(
            22.,
            y,
            13.,
            WHITE,
            BOLD,
            if plan.first.is_some() {
                "Esc   Cancel first end"
            } else {
                "Click the X to remove a strut"
            },
        );
        g.txt(
            256.,
            y,
            13.,
            STEEL,
            NORMAL,
            "Place each copy separately. Struts release when stages separate.",
        );
        g.right(
            g.w - 22.,
            y,
            13.,
            WHITE,
            NORMAL,
            "Right-drag to orbit     Scroll to zoom     C to reset",
        );
        let undo = key(g, rect(g.w - 302., 11., 82., 40.), "Z   Undo", false);
        let redo = key(g, rect(g.w - 214., 11., 82., 40.), "Y   Redo", false);
        let done = key(g, rect(g.w - 126., 11., 112., 40.), "L   Done", true);
        if done || (already_open && g.hit(b'L')) || g.hit(13) || (g.hit(27) && plan.first.is_none())
        {
            return;
        }
        if g.hit(27) {
            plan.first = None;
        } else if undo || redo || g.hit(b'Z') || g.hit(b'Y') {
            self.history(undo || g.hit(b'Z'));
            plan.first = None;
        } else if inside && g.i.pressed {
            match edit {
                Ok(Some(craft)) => {
                    let report = craft.check();
                    self.commit(craft, report, self.selected);
                    plan.first = None;
                }
                Ok(None) if hit.is_some() => plan.first = hit,
                _ => {}
            }
        }
        self.struts = Some(plan);
    }
}
