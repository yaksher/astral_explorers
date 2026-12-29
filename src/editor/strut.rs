//! Keep the first point in design space across camera changes. Expand
//! the resulting pair using installed copies before preview or commit.
use super::*;
use astral_explorers::{craft::Strut, flight::Vec3};

#[derive(Default)]
pub(super) struct Preview {
    first: Option<(usize, Vec3)>,
    // A stationary pointer may publish the same millimetre-rounded
    // anchors for many frames. Any edit changes the editor revision.
    checked: Option<Checked>,
    scope: link_scope::Scope,
    problem: Option<&'static str>,
}

struct Checked {
    key: (u64, Strut, bool),
    changes: Vec<Strut>,
    warning: Option<spatial::StrutHit>,
}

impl std::fmt::Display for spatial::StrutHit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Part(i) => write!(f, "Touches part #{:02}", i + 1),
            Self::Shaft(i) => write!(f, "Touches strut #{:02}", i + 1),
            Self::NewCopy => f.write_str("New struts touch each other"),
        }
    }
}

pub(super) fn icon(g: &mut Canvas, x: f32, y: f32, color: Color) {
    let size = 23.;
    if g.f.thumbnails.push_strut(
        (x - size * 0.5) * g.scale,
        (y - size * 0.5) * g.scale,
        size * g.scale,
        g.f.vertices.len(),
    ) {
        return;
    }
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
        // The visible tube joins the raised sockets. Keep its highlight
        // and removal target centered on that tube at every zoom level.
        // A parked assembly can contribute more shafts after the attached ones.
        for i in 0..self.craft.struts().len() {
            let [a, b] = g.f.model.strut_shafts[i].ends;
            if c.view_point(a).z < 0.1 || c.view_point(b).z < 0.1 {
                continue;
            }
            let mid = project(c, (a + b) * 0.5);
            let (a, b) = (project(c, a), project(c, b));
            // Leave the 3D shaft visible. A faint line identifies
            // the ends of a brace on the far side of the vehicle.
            let blocked = g.f.model.installed_strut_hits()[i].is_some();
            let tint = if blocked { AMBER } else { MINT };
            g.line(a, b, 1.5, alpha(tint, if blocked { 225 } else { 110 }));
            if can_remove {
                remove_button(g, mid, tint);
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
        let strut = &self.craft.struts()[i];
        let warning = g.f.model.installed_strut_hits()[i];
        let [from, to] = strut.points(self.report.instances());
        let w = 250.;
        let height = if warning.is_some() { 96. } else { 76. };
        let left = if mid.0 + 15. + w <= g.w - 8. {
            mid.0 + 15.
        } else {
            mid.0 - 15. - w
        };
        let box_rect = rect(
            left.clamp(8., g.w - w - 8.),
            (mid.1 - 42.).clamp(TOP + 8., g.h - FOOT - height - 8.),
            w,
            height,
        );
        panel(g, box_rect);
        for (j, slot) in strut.slots.into_iter().enumerate() {
            let name = format!(
                "#{:02} {}",
                slot + 1,
                self.report.instances()[slot].part.spec().label
            );
            let size =
                (13. * (box_rect.w - 24.) / crate::platform::measure(&name, 13., BOLD)).min(13.);
            g.txt(
                box_rect.x + 12.,
                box_rect.y + 8. + 20. * j as f32,
                size,
                WHITE,
                BOLD,
                name,
            );
        }
        g.txt(
            box_rect.x + 12.,
            box_rect.y + 50.,
            13.,
            MINT,
            MONO,
            format_args!("Length {:.2} m", (to - from).len()),
        );
        if let Some(warning) = warning {
            g.right(
                box_rect.right() - 12.,
                box_rect.y + 50.,
                13.,
                STEEL,
                MONO,
                format_args!("Strut #{:02}", i + 1),
            );
            g.txt(
                box_rect.x + 12.,
                box_rect.y + 70.,
                13.,
                AMBER,
                BOLD,
                warning,
            );
        }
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
        let remove = self
            .strut_markers(g, &camera, plan.first.is_none())
            .filter(|_| inside);
        let hit = if inside && remove.is_none() && self.report.instances().len() >= 2 {
            camera.strut_hit(g)
        } else {
            None
        };
        let parts = self.report.instances();
        let mut warning = None;
        let mut affected = 0;
        let edit = (|| {
            let seed = match (remove, plan.first, hit) {
                (Some(i), _, _) => self.craft.struts()[i],
                (_, Some((a, p)), Some((b, q))) => {
                    self.craft.preview_strut(parts, [a, b], [p, q])?
                }
                (_, _, Some((slot, point))) => {
                    Strut::anchor(parts[slot], point)?;
                    return Ok(None);
                }
                _ => return Ok(None),
            };
            let grouped = plan.scope.grouped(g);
            let key = (self.revision, seed, grouped);
            if plan.checked.as_ref().is_none_or(|old| old.key != key) {
                let changes = if grouped {
                    self.craft.strut_copies(parts, seed)?
                } else {
                    vec![seed]
                };
                let warning = if remove.is_none() {
                    g.f.model
                        .preview_struts(changes.iter().map(|s| (s.slots, s.points(parts))))?
                } else {
                    None
                };
                plan.checked = Some(Checked {
                    key,
                    changes,
                    warning,
                });
            }
            let checked = plan.checked.as_ref().unwrap();
            let changes = &checked.changes;
            affected = changes.len();
            warning = checked.warning;
            for brace in &changes[1..] {
                let ends = if remove.is_some() {
                    let i = self.craft.struts().binary_search(brace).unwrap();
                    g.f.model.strut_shafts[i].ends
                } else {
                    brace.points(parts)
                };
                if ends.iter().any(|&p| camera.view_point(p).z < 0.1) {
                    continue;
                }
                let [a, b] = ends.map(|p| project(&camera, p));
                let color = if remove.is_some() {
                    RED
                } else if warning.is_some() {
                    AMBER
                } else {
                    MINT
                };
                g.line(a, b, 5., BLACK);
                g.line(a, b, 2.5, color);
                if remove.is_some() {
                    remove_button(g, project(&camera, (ends[0] + ends[1]) * 0.5), RED);
                } else {
                    pin(g, a, color);
                    pin(g, b, color);
                }
            }
            if !g.i.pressed {
                return Ok(None);
            }
            if remove.is_some() {
                Ok(Some(self.craft.without_struts(changes)))
            } else {
                self.craft.with_struts(changes).map(Some)
            }
        })();
        if g.i.pressed || hit.is_some() || remove.is_some() || g.hit(27) {
            plan.problem = edit.as_ref().err().copied();
        }
        let (hint, color) = match edit.as_ref().err().copied().or(plan.problem) {
            Some(problem) => (problem, RED),
            _ if remove.is_some() => ("Click to remove", RED),
            _ if warning.is_some() => ("", AMBER),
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
        let count = self.craft.struts().len();
        let hits = g.f.model.installed_strut_hits()[..count]
            .iter()
            .flatten()
            .count();
        if hits == 0 {
            g.txt(
                58.,
                34.,
                12.,
                STEEL,
                MONO,
                format_args!("{count} INSTALLED"),
            );
        } else {
            g.txt(
                58.,
                34.,
                12.,
                AMBER,
                MONO,
                format_args!("{hits} OF {count} TOUCHING"),
            );
        }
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
        if let Some(warning) = warning {
            g.txt(524., 22., 14., color, BOLD, warning);
        } else {
            g.txt(524., 22., 14., color, BOLD, hint);
        }
        if affected > 1 {
            g.right(
                g.w - 416.,
                22.,
                14.,
                if remove.is_some() { RED } else { MINT },
                BOLD,
                format_args!("{affected} struts"),
            );
        }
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
            "Struts release when stages separate.",
        );
        plan.scope.draw(g);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, Input, test_input};
    use astral_explorers::craft::stock::{Booster, Core};

    fn redraw(e: &mut Editor, f: &mut Frame, input: Input) {
        f.active_labels = 0;
        f.texts.clear();
        f.vertices.clear();
        assert!(e.draw(&mut Canvas::new(f, &input), 0.).is_none());
    }

    #[test]
    fn strut_clearance_tracks_preview_removal_and_history_in_both_hangars() {
        for horizontal in [false, true] {
            let craft = Craft::decode("KSP7 0 BaBaBa").unwrap();
            let mut e = Editor::with_design(craft, "Three tanks", horizontal);
            e.open_struts();
            let mut f = Frame::default();
            let camera = |e: &Editor| {
                let input = test_input();
                e.view.camera(
                    rect(0., TOP, input.width, input.height - TOP - FOOT),
                    &e.orbit,
                )
            };
            let pick = |e: &Editor, slot: usize, pressed| {
                let [x, y, z] = e.report.instances()[slot].center();
                let (mx, my) = camera(e).project(x, -y, z);
                Input {
                    mx,
                    my,
                    pressed,
                    ..test_input()
                }
            };
            let first = pick(&e, 0, true);
            redraw(&mut e, &mut f, first);
            e.orbit.yaw += std::f64::consts::PI;
            let last = pick(&e, 2, false);
            redraw(&mut e, &mut f, last);
            assert!(f.texts.iter().any(|t| t.text == "Touches part #02"));
            assert!(e.craft.struts().is_empty());
            let last = pick(&e, 2, true);
            redraw(&mut e, &mut f, last);
            redraw(&mut e, &mut f, test_input());
            assert_eq!(
                f.model.installed_strut_hits(),
                [Some(spatial::StrutHit::Part(1))]
            );
            assert!(f.texts.iter().any(|t| t.text == "1 OF 1 TOUCHING"));
            let installed = f.model.revision;
            let [a, b] = f.model.strut_shafts[0].ends;
            let (mx, my) = project(&camera(&e), (a + b) * 0.5);
            redraw(
                &mut e,
                &mut f,
                Input {
                    mx,
                    my,
                    ..test_input()
                },
            );
            assert_eq!(installed, f.model.revision);
            assert!(f.texts.iter().any(|t| t.text == "Touches part #02"));
            redraw(
                &mut e,
                &mut f,
                Input {
                    mx,
                    my,
                    pressed: true,
                    ..test_input()
                },
            );
            for (key, count) in [(None, 0), (Some(b'Z'), 1), (Some(b'Y'), 0)] {
                if let Some(key) = key {
                    let mut i = test_input();
                    i.hits[key as usize] = 1;
                    redraw(&mut e, &mut f, i);
                }
                redraw(&mut e, &mut f, test_input());
                assert_eq!(e.craft.struts().len(), count);
                assert_eq!(
                    f.model.installed_strut_hits().iter().flatten().count(),
                    count
                );
            }
        }
    }

    #[test]
    fn crossing_struts_report_each_other_even_on_the_same_two_hosts() {
        let craft = Craft::decode("KSP9 0 BaBa@0,1,-625,0,0,625,0,0 0,1,625,0,0,-625,0,0").unwrap();
        let mut e = Editor::with_design(craft, "Crossing", false);
        e.open_struts();
        let mut f = Frame::default();
        redraw(&mut e, &mut f, test_input());
        assert_eq!(
            f.model.installed_strut_hits(),
            [
                Some(spatial::StrutHit::Shaft(1)),
                Some(spatial::StrutHit::Shaft(0))
            ]
        );
    }

    #[test]
    fn strut_clearance_ignores_hosts_and_parked_slots() {
        let craft =
            Craft::decode("KSP9 0 BaBaBa@0,1,625,0,0,625,0,0 0,2,0,0,625,0,0,-625").unwrap();
        let (parked, _) = craft.loose_part(Core).unwrap();
        for craft in [craft, parked] {
            let mut e = Editor::with_design(craft, "Braces", false);
            e.open_struts();
            let mut f = Frame::default();
            redraw(&mut e, &mut f, test_input());
            assert_eq!(
                f.model.installed_strut_hits(),
                [None, Some(spatial::StrutHit::Part(1))]
            );
        }
    }

    #[test]
    fn hovering_two_physical_struts_follows_camera_removal_and_undo() {
        let mut e = Editor::default();
        let parts = e.report.instances();
        let core = parts.iter().position(|v| v.part == Core).unwrap();
        let boosters: Vec<_> = parts
            .iter()
            .enumerate()
            .filter(|(_, v)| v.part == Booster)
            .map(|(i, _)| i)
            .collect();
        assert_eq!(boosters.len(), 2);
        let center = |i: usize| {
            let [x, y, z] = parts[i].center();
            Vec3::new(x.into(), y.into(), z.into())
        };
        let mut craft = e.craft.clone();
        for booster in boosters {
            craft = craft
                .with_strut([core, booster], [center(core), center(booster)])
                .unwrap();
        }
        e.replace(craft.clone());
        e.open_struts();
        let mid = |e: &Editor, i: usize| {
            let [a, b] = e.craft.struts()[i].points(e.report.instances());
            let input = test_input();
            let camera = e.view.camera(
                rect(0., TOP, input.width, input.height - TOP - FOOT),
                &e.orbit,
            );
            project(&camera, (a + b) * 0.5)
        };
        let draw = |e: &mut Editor, input: Input| {
            let mut frame = Frame::default();
            assert!(e.draw(&mut Canvas::new(&mut frame, &input), 0.).is_none());
            frame
        };
        let hover = |e: &mut Editor, i: usize| {
            let (mx, my) = mid(e, i);
            let strut = e.craft.struts()[i];
            let labels = strut.slots.map(|s| {
                format!(
                    "#{:02} {}",
                    s + 1,
                    e.report.instances()[s].part.spec().label
                )
            });
            let [a, b] = strut.points(e.report.instances());
            let length = format!("Length {:.2} m", (b - a).len());
            let f = draw(
                e,
                Input {
                    mx,
                    my,
                    ..test_input()
                },
            );
            for label in labels.into_iter().chain([length]) {
                assert!(f.texts.iter().any(|t| t.text == label), "missing {label}");
            }
        };
        // Choose a camera that separates the symmetric midpoint markers.
        let mut separated = false;
        for i in 0..16 {
            e.orbit.yaw = i as f64 * 0.35;
            let (a, b) = (mid(&e, 0), mid(&e, 1));
            if (a.0 - b.0).hypot(a.1 - b.1) > 24. {
                separated = true;
                break;
            }
        }
        assert!(separated);
        let history = e.undo.len();
        hover(&mut e, 0);
        hover(&mut e, 1);
        e.orbit.yaw += 0.12;
        hover(&mut e, 1);
        let f = draw(&mut e, test_input());
        assert!(!f.texts.iter().any(|t| t.text.starts_with("Length ")));
        assert_eq!(e.craft, craft);
        assert_eq!(e.undo.len(), history);
        let (mx, my) = mid(&e, 1);
        let mut remove = Input {
            mx,
            my,
            pressed: true,
            ..test_input()
        };
        remove.hits[crate::platform::OPTION_CLICK] = 1;
        remove.released = true;
        draw(&mut e, remove);
        assert_eq!(e.craft.struts().len(), 1);
        assert_eq!(e.undo.len(), history + 1);
        let mut input = test_input();
        input.hits[b'Z' as usize] = 1;
        draw(&mut e, input);
        assert_eq!(e.craft, craft);
        assert_eq!(e.undo.len(), history);
        hover(&mut e, 1);
    }

    #[test]
    fn rotated_and_mirrored_fittings_seat_on_the_installed_tanks() {
        for group in ["2", "3", "4", "6", "8", "m2"] {
            let craft = Craft::decode(&format!("KSP8 0 Ba 0,90,0,{group},0,0,Ba")).unwrap();
            let mut e = Editor::with_design(craft, "Symmetric tanks", false);
            e.open_struts();
            let mut frame = Frame::default();
            redraw(&mut e, &mut frame, test_input());
            let parts = e.report.instances();
            let feet = [
                parts[0].anchor_point([625, 0, 0]),
                parts[1].anchor_point([0, 0, 625]),
            ];
            let seed = e.craft.preview_strut(parts, [0, 1], feet).unwrap();
            let copies = e.craft.strut_copies(parts, seed).unwrap();
            assert_eq!(copies.len(), parts.len() - 1);
            frame
                .model
                .preview_struts(copies.iter().map(|s| (s.slots, s.points(parts))))
                .unwrap_or_else(|why| panic!("{group}: {why}"));
        }
    }

    #[test]
    fn copied_fittings_require_actual_material_and_exclude_parked_mesh_slots() {
        let c = Craft::decode("KSP7 0 BaBa")
            .unwrap()
            .loose_part(Core)
            .unwrap()
            .0;
        let mut e = Editor::with_design(c, "Parked neighbor", false);
        e.open_struts();
        let mut frame = Frame::default();
        redraw(&mut e, &mut frame, test_input());
        let parts = e.report.instances();
        let foot = |slot: usize, point| parts[slot].anchor_point(point);
        let seed = ([0, 1], [foot(0, [0, 0, 625]), foot(1, [0, 0, 625])]);
        let copy = ([0, 1], [foot(0, [0, 0, -625]), foot(1, [0, 0, -625])]);
        assert!(frame.model.preview_struts([seed, copy].into_iter()).is_ok());
        // An interior anchor passes the storage envelope. There is
        // no triangle under the copied fitting.
        let through = ([0, 1], [copy.1[0], foot(1, [0; 3])]);
        assert!(e.craft.preview_strut(parts, through.0, through.1).is_ok());
        assert_eq!(
            frame.model.preview_struts([seed, through].into_iter()),
            Err("No matching surface. Try Single copy")
        );
    }

    fn aim_at(e: &Editor, part: Part, pressed: bool) -> Input {
        let p = e
            .report
            .instances()
            .iter()
            .rev()
            .find(|p| p.part == part)
            .unwrap();
        let [x, y, z] = p.center();
        let input = test_input();
        let c = e.view.camera(
            rect(0., TOP, input.width, input.height - TOP - FOOT),
            &e.orbit,
        );
        let (mx, my) = c.project(x, -y, z);
        Input {
            mx,
            my,
            pressed,
            ..input
        }
    }

    #[test]
    fn strut_commit_uses_option_at_press_even_when_the_hover_was_different() {
        for (at_press, live, copies) in [(1, 0, 1), (0, 1, 2)] {
            let mut e = Editor::default();
            e.open_struts();
            let mut frame = Frame::default();
            let first = aim_at(&e, Booster, true);
            redraw(&mut e, &mut frame, first);
            e.orbit.yaw += 0.12;
            let mut end = aim_at(&e, Core, false);
            end.keys[crate::platform::ALT] = live;
            redraw(&mut e, &mut frame, end.clone());
            assert_eq!(frame.texts.iter().any(|t| t.text == "2 struts"), live == 0);
            // Mouse-down and release both occurred before the next frame.
            end.pressed = true;
            end.released = true;
            end.hits[crate::platform::OPTION_CLICK] = at_press;
            redraw(&mut e, &mut frame, end);
            assert_eq!(e.craft.struts().len(), copies);
            assert_eq!(e.undo.len(), 1);
        }
    }

    #[test]
    fn single_copy_control_changes_the_pending_brace_without_losing_the_first_foot() {
        let mut e = Editor::default();
        e.open_struts();
        let mut frame = Frame::default();
        let first = aim_at(&e, Booster, true);
        redraw(&mut e, &mut frame, first);
        e.orbit.yaw += 0.12;
        let over = aim_at(&e, Core, false);
        redraw(&mut e, &mut frame, over);
        assert!(frame.texts.iter().any(|t| t.text == "2 struts"));
        let toggle = frame
            .texts
            .iter()
            .find(|t| t.text == "Symmetry on")
            .unwrap();
        let button = Input {
            mx: toggle.x + 3.,
            my: toggle.y + 3.,
            pressed: true,
            ..test_input()
        };
        redraw(&mut e, &mut frame, button);
        assert!(e.struts.as_ref().unwrap().first.is_some() && e.undo.is_empty());
        let last = aim_at(&e, Core, true);
        redraw(&mut e, &mut frame, last);
        assert_eq!(e.craft.struts().len(), 1);
        assert_eq!(Craft::decode(&e.craft.encode()).unwrap(), e.craft);
        assert_eq!(e.undo.len(), 1);
    }
}
