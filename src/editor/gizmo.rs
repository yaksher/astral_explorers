//! Project attachment axes through the same camera used to pick the mesh.
//! A drag measures from its initial pose. Only mouse-up enters history.
use super::*;
use astral_explorers::craft::{Instance, Pose};
use spatial::Camera;
#[path = "handles.rs"]
mod handles;
pub(super) use handles::Drag;

const COLORS: [Color; 3] = [RED, MINT, BLUE];
const AXES: [&str; 3] = ["X", "Y", "Z"];
type Point = (f32, f32);

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Tool {
    #[default]
    Place,
    Translate,
    Rotate,
}
pub(super) fn keyboard(g: &Canvas) -> Option<(usize, i16)> {
    [(b'S', b'W'), (b'Q', b'E'), (b'D', b'A')]
        .into_iter()
        .enumerate()
        .find_map(|(axis, (negative, positive))| {
            let sign = i16::from(g.hit(positive)) - i16::from(g.hit(negative));
            (sign != 0).then_some((axis, sign))
        })
}
fn wrap(angle: i32) -> i16 {
    ((angle + 180).rem_euclid(360) - 180) as i16
}

impl Grip {
    pub(super) fn rotate_input(&mut self, g: &Canvas) {
        if g.hit(b' ') {
            self.turns = 0;
            self.tilt = [0; 3];
        } else if let Some((axis, sign)) = keyboard(g) {
            let fine = g.i.keys[crate::platform::SHIFT] != 0;
            if axis == 1 && !fine {
                self.turns = (self.turns + if sign < 0 { 23 } else { 1 }) % 24;
            } else {
                self.tilt[axis] = wrap(i32::from(
                    self.tilt[axis] + sign * if fine { 5 } else { 90 },
                ));
            }
        }
    }
}

fn center(camera: &Camera, part: Instance) -> Point {
    let [x, y, z] = part.center();
    camera.project(x, -y, z)
}
impl Editor {
    fn increment(&self, g: &Canvas) -> i32 {
        if g.i.keys[crate::platform::SHIFT] != 0 || !self.tools.snap {
            1
        } else if self.tools.tool == Tool::Translate {
            10
        } else {
            15
        }
    }
    fn adjusted(&self, index: usize, axis: usize, delta: i32) -> Pose {
        let mut pose = self.craft.pose(index).unwrap();
        let delta = if self.craft.mirror_group(index)
            && self.copy == 1
            && ((self.tools.tool == Tool::Translate) == (axis == 0))
        {
            -delta
        } else {
            delta
        };
        if self.tools.tool == Tool::Translate {
            pose.offset[axis] = (i32::from(pose.offset[axis]) + delta).clamp(-1000, 1000) as i16;
        } else {
            pose.rotation[axis] = wrap(i32::from(pose.rotation[axis]) + delta);
        }
        pose
    }
    fn vehicle_shift(&self, index: usize, axis: usize, delta: i32) -> Option<BayView> {
        if self.tools.tool != Tool::Translate || index != self.view.root {
            return None;
        }
        let mut local = [0.; 3];
        local[axis] = delta as f32 * 0.01;
        let translation = self.report.instances()[index].mount_direction(local);
        Some(self.view.shifted(
            floating::vec3(translation),
            self.report.size,
            self.is_hangar(),
        ))
    }
    pub(super) fn step(&mut self, g: &Canvas, index: usize, axis: usize, sign: i16) {
        let delta = i32::from(sign) * self.increment(g);
        if let Some(view) = self.vehicle_shift(index, axis, delta) {
            self.commit_move(view);
        } else {
            self.pose_edit(index, self.adjusted(index, axis, delta));
        }
    }
    fn pose_edit(&mut self, index: usize, pose: Pose) {
        if self.craft.pose(index) == Some(pose) {
            return;
        }
        let mut c = self.craft.clone();
        self.apply(c.set_pose(index, pose).map(|()| (c, index)));
    }
    pub(super) fn drag_handle(&mut self, g: &mut Canvas, bay: Rect) -> Option<Candidate> {
        let drag = self.handle?;
        let index = self.selected?;
        let units = drag.units((g.mx, g.my));
        let increment = self.increment(g);
        let delta = (units / increment as f32).round() as i32 * increment;
        let (craft, report, view) = if let Some(view) = self.vehicle_shift(index, drag.axis, delta)
        {
            if g.i.released {
                self.commit_move(view);
                return None;
            }
            (self.craft.clone(), self.report.clone(), view)
        } else {
            let pose = self.adjusted(index, drag.axis, delta);
            if g.i.released {
                self.handle = None;
                self.pose_edit(index, pose);
                return None;
            }
            let mut craft = self.craft.clone();
            craft.set_pose(index, pose).ok()?;
            let report = craft.check();
            (craft, report, self.view)
        };
        let camera = view.draw_assembly(g, bay, &self.orbit, &craft, &report);
        self.balance
            .markers(g, &camera, self.estimates.report(&report));
        spatial::highlight(g, Some(index), None);
        if let Some(part) = self.focus_part(&craft, &report, index) {
            self.handles(g, &camera, part, false);
        }
        Some(Candidate {
            craft,
            index,
            report,
            view,
        })
    }
    pub(super) fn focus_part(
        &self,
        craft: &Craft,
        report: &Report,
        index: usize,
    ) -> Option<Instance> {
        if craft.is_floating(index) {
            return self
                .view
                .parked(craft)
                .into_iter()
                .find(|v| v.index == index);
        }
        let mut copies = report
            .instances()
            .iter()
            .copied()
            .filter(|v| v.index == index);
        copies.clone().nth(self.copy).or_else(|| copies.next())
    }
    pub(super) fn closest_copy(&self, g: &Canvas, camera: &Camera, index: usize) -> usize {
        self.report
            .instances()
            .iter()
            .filter(|v| v.index == index)
            .enumerate()
            .min_by_key(|(_, v)| {
                let (x, y) = center(camera, **v);
                (g.mx - x).hypot(g.my - y) as u32
            })
            .map_or(0, |(i, _)| i)
    }
    /// Return true when a handle owns this press, so mesh picking and
    /// orbit never compete with the manipulator.
    pub(super) fn handles(
        &mut self,
        g: &mut Canvas,
        camera: &Camera,
        v: Instance,
        active: bool,
    ) -> bool {
        let Some(handles) = handles::Handles::new(camera, v, self.tools.tool, self.handle) else {
            return false;
        };
        if let Some(drag) = handles.show(camera, g, active, self.handle) {
            if g.i.down {
                self.handle = Some(drag);
            }
            return true;
        }
        false
    }

    pub(super) fn inspector(&mut self, g: &mut Canvas, index: usize, pose: Pose, view: BayView) {
        let r = rect(g.w - RIGHT + 4., TOP + 14., RIGHT - 16., 194.);
        panel(g, r);
        let move_tool = self.tools.tool == Tool::Translate;
        let whole = move_tool && index == view.root;
        let (values, unit) = if whole {
            let part = self.report.instances()[index];
            let pos = view.tip + floating::vec3(part.center());
            let local = part.local_offset([pos.x as f32, pos.y as f32, pos.z as f32]);
            (local.map(|v| (v * 100.).round() as i32), "cm")
        } else if move_tool {
            (
                pose.for_copy(self.copy == 1 && self.craft.mirror_group(index))
                    .offset
                    .map(i32::from),
                "cm",
            )
        } else {
            (
                pose.for_copy(self.copy == 1 && self.craft.mirror_group(index))
                    .rotation
                    .map(i32::from),
                "deg",
            )
        };
        lamp(g, r.x + 17., r.y + 20., MINT);
        g.txt(
            r.x + 31.,
            r.y + 11.,
            14.,
            WHITE,
            BOLD,
            if whole {
                "Move entire craft"
            } else {
                config::fitted_title(
                    self.craft.part(index).unwrap(),
                    self.craft.config(index).unwrap(),
                    r.w - 41.,
                    14.,
                    BOLD,
                )
            },
        );
        for axis in 0..3 {
            let y = r.y + 38. + axis as f32 * 36.;
            let x = r.x + 10.;
            well(g, rect(x, y, 132., 32.));
            g.txt(x + 9., y + 7., 14., COLORS[axis], BOLD, AXES[axis]);
            g.right(
                x + 123.,
                y + 7.,
                14.,
                WHITE,
                MONO,
                format_args!("{:+} {unit}", values[axis]),
            );
            for (j, (label, sign)) in [("-", -1), ("+", 1)].into_iter().enumerate() {
                if key(
                    g,
                    rect(x + 136. + 39. * j as f32, y, 37., 32.),
                    label,
                    false,
                ) {
                    self.step(g, index, axis, sign);
                }
            }
        }
        if key(
            g,
            rect(r.x + 10., r.y + 150., 103., 32.),
            if whole { "Recenter" } else { "Reset pose" },
            false,
        ) {
            if whole {
                self.commit_move(BayView {
                    tip: BayView::assembly(self.report.size).tip,
                    ..view
                });
            } else {
                self.pose_edit(index, Pose::default());
            }
        }
        if key(g, rect(r.x + 118., r.y + 150., 104., 32.), "Place", false) {
            self.tools.tool = Tool::Place;
        }
    }
}
