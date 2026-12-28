//! A stand fixes one selected point to the launch site until ignition.
use super::*;

impl Editor {
    pub(super) fn open_supports(&mut self) {
        self.grip = None;
        self.part_window = None;
        self.right_click = None;
        self.stand_tool = true;
    }

    pub(super) fn auto_supports(&self) -> bool {
        self.craft.stands().automatic()
    }

    pub(super) fn toggle_auto_supports(&mut self) {
        let mut next = self.craft.clone();
        next.toggle_auto_stands();
        self.commit(next, self.report.clone(), self.selected);
        self.notify(if self.auto_supports() {
            "Auto stands on  /  0.305 m clearance"
        } else {
            "Auto stands off"
        });
    }

    pub(super) fn draw_stands(&mut self, g: &mut Canvas, time: f32) {
        let bay = rect(0., TOP, g.w, g.h - TOP - FOOT);
        if g.hit(b'C') {
            self.reset_view();
        }
        self.orbit.update_bay(g, bay, false);
        g.scene(0, bay, time);
        let camera = self
            .view
            .draw_assembly(g, bay, &self.orbit, &self.craft, &self.report);
        let mut remove = None;
        let mut count = 0;
        for (i, p) in self
            .craft
            .stands()
            .manual_points(self.report.instances())
            .enumerate()
        {
            count += 1;
            let (x, y) = camera.project(p.x as f32, -p.y as f32, p.z as f32);
            if !bay.has(x, y) {
                continue;
            }
            let hot = (x - g.mx).hypot(y - g.my) < 12.;
            if hot {
                remove = Some(i);
            }
            g.circle(x, y, 11., INK);
            g.ring(x, y, 9., 2., if hot { RED } else { GOLD });
            for h in [-4., 4.] {
                g.line((x - 4., y + h), (x + 4., y - h), 2., WHITE);
            }
        }
        let inside = g.over(bay) && !g.i.right_down;
        let hit = if inside && remove.is_none() {
            camera.strut_hit(g)
        } else {
            None
        };
        let anchor =
            hit.map(|(slot, point)| craft::Strut::anchor(self.report.instances()[slot], point));
        let (message, tint) = match anchor {
            Some(Err(reason)) => (reason, RED),
            Some(Ok(_)) => ("Click to fit stand", MINT),
            None if remove.is_some() => ("Click to remove stand", RED),
            _ => ("Pick a fixed surface", WHITE),
        };
        if let Some((_, point)) = hit {
            if matches!(anchor, Some(Ok(_)))
                && let Some(path) = g.f.model.stand_guide(point, self.is_hangar())
            {
                let path = path.map(|p| camera.project(p.x as f32, -p.y as f32, p.z as f32));
                for [a, b] in [[0, 1], [1, 2], [3, 4]] {
                    g.line(path[a], path[b], 5., INK);
                    g.line(path[a], path[b], 2.5, MINT);
                }
            }
            g.circle(g.mx, g.my, 6., BLACK);
            g.ring(g.mx, g.my, 5., 2., tint);
        }
        rails(g);
        g.txt(20., 10., 17., WHITE, BOLD, "LAUNCH STANDS");
        g.txt(
            20.,
            32.,
            12.,
            GOLD,
            MONO,
            format_args!("{count} MANUAL   0.305 m"),
        );
        let auto = key(
            g,
            rect(192., 11., 124., 40.),
            "Auto stands",
            self.auto_supports(),
        );
        g.txt(330., 22., 14., tint, BOLD, message);
        let undo = key(g, rect(g.w - 302., 11., 82., 40.), "Z   Undo", false);
        let redo = key(g, rect(g.w - 214., 11., 82., 40.), "Y   Redo", false);
        let done = key(g, rect(g.w - 126., 11., 112., 40.), "Done", true);
        g.txt(
            22.,
            g.h - FOOT + 14.,
            13.,
            WHITE,
            NORMAL,
            "Click X to remove    /    Right-drag to orbit    /    Stands release at launch",
        );
        if done || g.hit(13) || g.hit(27) {
            self.stand_tool = false;
            return;
        }
        if undo || redo || g.hit(b'Z') || g.hit(b'Y') {
            self.history(undo || g.hit(b'Z'));
        } else if auto {
            self.toggle_auto_supports();
        } else if inside && g.i.pressed {
            let mut next = self.craft.clone();
            if let Some(i) = remove {
                next.remove_stand(i);
            } else if let Some((slot, point)) = hit {
                if let Err(reason) = next.add_stand(slot, point) {
                    self.notify(reason);
                    return;
                }
            } else {
                return;
            }
            self.commit(next, self.report.clone(), self.selected);
        }
        self.stand_tool = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, Input, test_input};

    #[test]
    fn launch_stand_tool_places_removes_and_undoes_from_either_hangar() {
        for horizontal in [false, true] {
            let c = Craft::decode("KSP7 0 Ba").unwrap();
            let mut e = Editor::with_design(c.clone(), "Stand", horizontal);
            e.open_supports();
            let mut frame = Frame::default();
            let mut input = test_input();
            let bay = rect(0., TOP, input.width, input.height - TOP - FOOT);
            let camera = e.view.camera(bay, &e.orbit);
            let [x, y, z] = e.report.instances()[0].center();
            (input.mx, input.my) = camera.project(x, -y, z);
            input.pressed = true;
            input.released = true;
            let mut draw = |e: &mut Editor, input: &Input| {
                frame.vertices.clear();
                frame.texts.clear();
                e.draw(&mut Canvas::new(&mut frame, input), 0.);
            };
            draw(&mut e, &input);
            assert!(e.craft.stands().enabled());
            draw(&mut e, &input);
            assert_eq!(e.craft, c);
            let mut undo = test_input();
            undo.hits[b'Z' as usize] = 1;
            draw(&mut e, &undo);
            assert!(e.craft.stands().enabled());
            e.toggle_auto_supports();
            assert!(e.auto_supports());
            e.history(true);
            assert!(!e.auto_supports());
        }
    }
}
