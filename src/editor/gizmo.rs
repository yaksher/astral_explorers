//! Project attachment axes through the same camera used to pick the mesh.
//! A drag measures from its initial pose. Only mouse-up enters history.
use super::*;
use astral_explorers::craft::{Instance, Pose};
use astral_explorers::flight::Vec3;
use floating::vec3;
use spatial::Camera;
#[path = "handles.rs"]
mod handles;
pub(super) use handles::{Cache as HandleCache, Drag};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Axes {
    #[default]
    Relative,
    Absolute,
}

type V = [f32; 3];
const UNIT: [V; 3] = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]];

impl Axes {
    fn basis(self, part: Instance, horizontal: bool) -> [V; 3] {
        match self {
            Self::Relative => {
                let t = part.transform();
                UNIT.map(|v| t.direction(v))
            }
            // The hangar displays model +Z up and the nose along -Z.
            Self::Absolute if horizontal => [UNIT[0], UNIT[2], [0., -1., 0.]],
            Self::Absolute => UNIT,
        }
    }
}

/// Recover Rz Ry Rx in the whole degrees stored by Pose. At vertical Y
/// the first and last turns coincide, so keep just the net turn on Z.
fn euler([x, y, z]: [Vec3; 3]) -> [i16; 3] {
    let h = x.x.hypot(x.y);
    let (roll, yaw) = if h < 1e-6 {
        (0., (-y.x).atan2(y.y))
    } else {
        (y.z.atan2(z.z), x.y.atan2(x.x))
    };
    [roll, (-x.z).atan2(h), yaw].map(|angle| wrap(angle.to_degrees().round() as i32))
}

fn turned(pose: Pose, local: V, delta: i32) -> Pose {
    if delta % 360 == 0 {
        return pose;
    }
    let axis = vec3(local).normalized();
    let angle = f64::from(delta).to_radians();
    let rotation = euler(pose.axes().map(|v| vec3(v).rotated(axis, angle)));
    Pose { rotation, ..pose }
}

fn translated(mut pose: Pose, local: V, delta: i32) -> Pose {
    // Stop at the first component limit so diagonal drags stay on the shaft.
    let step = local.map(|x| x * delta as f32);
    let mut scale = 1_f32;
    for (d, old) in step.into_iter().zip(pose.offset) {
        if d.abs() > 1e-5 {
            scale = scale.min((d.signum() * 1000. - f32::from(old)) / d);
        }
    }
    for (old, d) in pose.offset.iter_mut().zip(step) {
        *old = (f32::from(*old) + d * scale).round() as i16;
    }
    pose
}

#[derive(Clone, Copy, PartialEq)]
struct HandleFrame {
    tool: Tool,
    origin: V,
    basis: [V; 3],
}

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
            let positive_hit =
                g.hit(positive) && !(positive == b'A' && g.i.hits[crate::platform::ALT_A] != 0);
            let sign = i16::from(positive_hit) - i16::from(g.hit(negative));
            (sign != 0).then_some((axis, sign))
        })
}
fn wrap(angle: i32) -> i16 {
    ((angle + 180).rem_euclid(360) - 180) as i16
}

impl Grip {
    pub(super) fn placement_rotation(&self) -> [i16; 3] {
        let mut tilt = self.tilt;
        tilt[1] += i16::from(self.turns) * 15;
        tilt
    }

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
        // Work in the physical copy's frame, then reflect back to the one
        // pose shared by the group. Use the unedited pose throughout a drag.
        let part = self.focus_part(&self.craft, &self.report, index).unwrap();
        let direction = self.tools.axes.basis(part, self.is_hangar())[axis];
        let local = part.local_offset(direction);
        let pose = if self.tools.tool == Tool::Translate {
            translated(part.pose, local, delta)
        } else {
            turned(part.pose, local, delta)
        };
        pose.for_copy(!part.floating && self.copy == 1 && self.craft.mirror_group(index))
    }
    fn vehicle_shift(&self, index: usize, axis: usize, delta: i32) -> Option<BayView> {
        if self.tools.tool != Tool::Translate || index != self.craft.root() {
            return None;
        }
        let part = self.report.instances()[index];
        let direction = self.tools.axes.basis(part, self.is_hangar())[axis];
        Some(self.view.shifted(
            vec3(direction) * (f64::from(delta) * 0.01),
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
        let edit = c.set_pose(index, pose).map(|()| {
            if !c.is_floating(index) {
                c.weld_new_contacts(&self.craft);
            }
            (c, index)
        });
        self.apply(edit);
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
            self.handles(g, &camera, part, false, delta);
        }
        Some(Candidate {
            held: Default::default(),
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
    fn handle_frame(&self, v: Instance) -> HandleFrame {
        HandleFrame {
            tool: self.tools.tool,
            origin: if self.tools.tool == Tool::Rotate {
                self.craft.attachment_point(v)
            } else {
                v.center()
            },
            basis: self.tools.axes.basis(v, self.is_hangar()),
        }
    }
    /// Return true when a handle owns this press, so mesh picking and
    /// orbit never compete with the manipulator.
    pub(super) fn handles(
        &mut self,
        g: &mut Canvas,
        camera: &Camera,
        v: Instance,
        active: bool,
        delta: i32,
    ) -> bool {
        let frame = self.handle_frame(v);
        let mut held = self.handle;
        if self.tools.axes == Axes::Absolute
            && let Some(drag) = &mut held
        {
            // The global ring stays still, but its grabbed point travels.
            drag.phase += f64::from(delta).to_radians();
        }
        if let Some(drag) = self.handle_cache.show(camera, g, v, frame, active, held) {
            if g.i.down {
                self.handle = Some(drag);
            }
            return true;
        }
        false
    }

    pub(super) fn inspector(&mut self, g: &mut Canvas, part: Instance, view: BayView) {
        let r = rect(g.w - RIGHT + 4., TOP + 14., RIGHT - 16., 194.);
        panel(g, r);
        let index = part.index;
        let move_tool = self.tools.tool == Tool::Translate;
        let whole = move_tool && index == self.craft.root();
        let basis = self.tools.axes.basis(part, self.is_hangar()).map(vec3);
        let (values, unit) = if move_tool {
            let shift = if whole {
                view.tip + vec3(part.center())
            } else {
                vec3(part.mount_direction(part.pose.offset.map(|v| f32::from(v) * 0.01)))
            };
            (basis.map(|v| (100. * v.dot(shift)).round() as i32), "cm")
        } else {
            let angles = if self.tools.axes == Axes::Absolute {
                let local = Axes::Relative.basis(part, self.is_hangar());
                euler(local.map(|v| {
                    let [x, y, z] = basis.map(|d| d.dot(vec3(v)));
                    Vec3::new(x, y, z)
                }))
            } else {
                part.pose.rotation
            };
            (angles.map(i32::from), "deg")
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wren_short_field_edit_uses_six_fine_turns_on_the_right_wing() {
        use crate::platform::{Frame, Input, SHIFT, test_input};
        let mut expected =
            Craft::decode(include_str!("../../examples/wren-trainer.craft")).unwrap();
        let mut e = Editor::with_design(expected.clone(), "Wren", true);
        e.orbit.yaw = 0.;
        e.orbit.elevation = 1.1;
        let draw = |e: &mut Editor, i: Input| {
            let mut frame = Frame::default();
            e.draw(&mut Canvas::new(&mut frame, &i), 0.);
            frame
        };
        let pick = |e: &mut Editor, copy: usize| {
            if e.selected.is_some() {
                let mut esc = test_input();
                esc.hits[27] = 1;
                draw(e, esc);
            }
            let mut rotate = test_input();
            rotate.hits[b'G' as usize] = 1;
            draw(e, rotate);
            let mut i = test_input();
            let camera = e
                .view
                .camera(rect(0., TOP, i.width, i.height - TOP - FOOT), &e.orbit);
            let wing = e.report.instances()[4 + copy];
            assert_eq!(wing.wing.unwrap().preset, Part::SkyhawkWing);
            assert_eq!(wing.center()[0] > 0., copy == 0);
            (i.mx, i.my) = center(&camera, wing);
            i.pressed = true;
            i.released = true;
            draw(e, i);
            assert_eq!((e.selected, e.copy), (Some(4), copy));
            draw(e, test_input())
        };
        assert!(pick(&mut e, 0).texts.iter().any(|t| t.text == "+5 deg"));
        for _ in 0..6 {
            let mut i = test_input();
            i.keys[SHIFT] = 1;
            i.hits[b'A' as usize] = 1;
            draw(&mut e, i);
        }
        assert!(pick(&mut e, 1).texts.iter().any(|t| t.text == "-11 deg"));
        assert!(pick(&mut e, 0).texts.iter().any(|t| t.text == "+11 deg"));
        expected.tilt(4, [0, 0, 6]).unwrap();
        assert_eq!(Craft::decode(&e.craft.encode()).unwrap(), expected);
    }

    #[test]
    fn mirrored_mount_edits_follow_the_picked_copy_in_both_spaces() {
        let (mut c, id) = Craft::decode("KSP7 0 Fa")
            .unwrap()
            .placed(
                Source::New(Part::Tank),
                craft::Placement::Mirror {
                    host: 0,
                    degrees: 65,
                    offset: 0,
                },
                false,
            )
            .unwrap();
        c.tilt(0, [12, -14, 19]).unwrap();
        c.tilt(id, [-25, 22, 11]).unwrap();
        let mut e = Editor::with_design(c, "Mirrored", false);
        e.copy = 1;
        let picked = |c: &Craft| c.check().instances()[2];
        let before = picked(&e.craft);
        for space in [Axes::Relative, Axes::Absolute] {
            e.tools.axes = space;
            for (axis, direction) in space.basis(before, false).map(vec3).into_iter().enumerate() {
                e.tools.tool = Tool::Rotate;
                let mut c = e.craft.clone();
                c.set_pose(id, e.adjusted(id, axis, 45)).unwrap();
                let after = picked(&c);
                let socket = |part| vec3(c.attachment_point(part));
                assert!((socket(after) - socket(before)).len() < 1e-5);
                for v in UNIT {
                    let expected =
                        vec3(before.direction(v)).rotated(direction, 45_f64.to_radians());
                    // Poses store integral Euler angles.
                    assert!((vec3(after.direction(v)) - expected).len() < 0.025);
                }

                e.tools.tool = Tool::Translate;
                c.set_pose(id, e.adjusted(id, axis, 100)).unwrap();
                let shift = vec3(picked(&c).center()) - vec3(before.center());
                assert!((shift - direction).len() < 0.009);
            }
        }
    }

    #[test]
    fn vertical_rotations_and_diagonal_limits_are_stable() {
        for y in [-90, 90] {
            let pose = Pose {
                rotation: [33, y, -17],
                ..Pose::default()
            };
            assert_eq!(turned(pose, UNIT[1], 0), pose);
            let result = turned(pose, UNIT[2], 15);
            for (a, b) in pose.axes().into_iter().zip(result.axes()) {
                assert!((vec3(a).rotated(Vec3::Z, 15_f64.to_radians()) - vec3(b)).len() < 1e-5);
            }
        }
        let pose = Pose {
            offset: [997, 0, 0],
            ..Pose::default()
        };
        assert_eq!(translated(pose, [0.6, 0.8, 0.], 50).offset, [1000, 4, 0]);
    }
}
