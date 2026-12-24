//! Free positions use a camera-facing plane through the bay. Once dropped,
//! each group stays in that 3D location as the player orbits the camera.
use super::*;
use astral_explorers::{
    craft::{Instance, StackSize},
    flight::Vec3,
};
use spatial::Camera;

impl BayView {
    pub(super) fn assembly(size: StackSize) -> Self {
        // Leave room below a new vehicle for several stages. Long loaded
        // designs still have clearance for inspecting the engine bells.
        let tip = Vec3::Y * (f64::from(size.axial) + 3.).max(20.);
        Self {
            root: 0,
            tip,
            focus: tip,
            height: 0.,
        }
        .framed(size)
    }

    pub(super) fn framed(self, size: StackSize) -> Self {
        let center = 0.5 * f64::from(size.overhang - size.axial);
        Self {
            focus: self.tip + Vec3::Y * center,
            height: size.height().max(10.),
            ..self
        }
    }

    /// Keep the whole stack visible as it grows. Small edits, including
    /// the first click, leave the camera still. Only raise a very long
    /// vehicle when its tail would reach the deck.
    pub(super) fn fit(mut self, size: StackSize, horizontal: bool) -> Self {
        if horizontal {
            self.tip.z = self.tip.z.max(-4.);
        } else {
            self.tip.y = self.tip.y.max(f64::from(size.axial) + 1.);
        }
        let half = f64::from(self.height) * 0.6;
        if self.tip.y - f64::from(size.axial) < self.focus.y - half
            || self.tip.y + f64::from(size.overhang) > self.focus.y + half
            || size.height() > self.height
        {
            self.framed(size)
        } else {
            self
        }
    }

    /// Translate only the assembly origin. Keep the camera and detached
    /// groups in deck space, and use the same clearance as fit().
    pub(super) fn shifted(mut self, offset: Vec3, size: StackSize, horizontal: bool) -> Self {
        self.tip = self.tip + offset;
        if horizontal {
            self.tip.z = self.tip.z.max(-4.);
        } else {
            self.tip.y = self.tip.y.max(f64::from(size.axial) + 1.);
        }
        self
    }

    // Detached groups store deck coordinates. The mesh and the picker
    // take coordinates relative to the active stack's tip.
    pub(super) fn parked(self, craft: &Craft) -> Vec<Instance> {
        let mut parts = craft.floating_instances(self.tip.y as f32);
        for v in &mut parts {
            v.x -= self.tip.x as f32;
            v.z -= self.tip.z as f32;
        }
        parts
    }

    pub(super) fn draw_assembly(
        self,
        g: &mut Canvas,
        bay: Rect,
        orbit: &spatial::Orbit,
        craft: &Craft,
        report: &Report,
    ) -> Camera {
        let mut all;
        let instances = if craft.floating_count() == 0 {
            report.instances()
        } else {
            all = self.parked(craft);
            all.extend_from_slice(report.instances());
            &all
        };
        let struts = spatial::design_struts(craft, report, instances);
        self.draw(g, bay, orbit, instances, struts, false)
    }
}

pub(super) fn vec3([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(f64::from(x), f64::from(y), f64::from(z))
}

/// Reject a failed snap on a piece, even if the previous frame showed a
/// different tentative mesh. Clip the camera ray to the two end planes,
/// then find its closest approach to the cylinder axis in that interval.
fn over_hull(origin: Vec3, ray: Vec3, part: Instance) -> bool {
    let shape = part.transform();
    let axis = vec3(shape.direction([0., 1., 0.]));
    let p = origin - vec3(shape.center());
    let spec = part.part.spec();
    let half = f64::from(spec.height) * 0.5;
    let start = p.dot(axis);
    let rate = ray.dot(axis);
    let (lo, hi) = if rate.abs() < 1e-8 {
        if start.abs() > half {
            return false;
        }
        (0., f64::INFINITY)
    } else {
        let a = (-half - start) / rate;
        let b = (half - start) / rate;
        (a.min(b).max(0.), a.max(b))
    };
    if lo > hi {
        return false;
    }
    let v = ray - axis * rate;
    let lateral = p - axis * start;
    let t = (-lateral.dot(v) / v.dot(v).max(1e-16)).clamp(lo, hi);
    (lateral + v * t).len() <= f64::from(spec.width) * 0.5
}

impl Editor {
    pub(super) fn pick_up_vehicle(&mut self, g: &Canvas, camera: &Camera) {
        let root = self.view.root;
        let center = self.view.tip + vec3(self.report.instances()[root].center());
        let mut grip = Grip::new(Source::Existing(root), self.craft.clone(), root, self.view);
        // Use the point actually clicked so an off-centre pick never jumps.
        grip.vehicle_grab = Some(camera.bay_point(g.mx, g.my, center));
        self.grip = Some(grip);
    }

    pub(super) fn move_vehicle(
        &mut self,
        g: &mut Canvas,
        bay: Rect,
        work: Rect,
        inside: bool,
        grab: Vec3,
    ) {
        let camera = self.view.camera(bay, &self.orbit);
        let point = camera.bay_point(
            g.mx.clamp(work.x, work.right()),
            g.my.clamp(work.y, work.bottom()),
            grab,
        );
        let view = self
            .view
            .shifted(point - grab, self.report.size, self.is_hangar());
        let camera = view.draw_assembly(g, bay, &self.orbit, &self.craft, &self.report);
        self.balance
            .markers(g, &camera, self.estimates.report(&self.report));
        spatial::preview(g, view.root);
        if inside && g.i.pressed {
            self.commit_move(view);
        }
    }

    pub(super) fn commit_move(&mut self, view: BayView) {
        self.grip = None;
        self.handle = None;
        if (view.tip - self.view.tip).len() > 1e-8 {
            self.remember(self.craft.clone());
            self.view = view;
        }
    }

    /// Put a duplicate beside the vehicle, within the current camera view.
    pub(super) fn duplicate(&mut self, g: &Canvas, index: usize) {
        let bay = rect(0., TOP, g.w, g.h - TOP - FOOT);
        let camera = self.view.camera(bay, &self.orbit);
        let source = self.focus_part(&self.craft, &self.report, index).unwrap();
        let [x, y, z] = source.center();
        let (u, v) = camera.project(x, -y, z);
        let side = if u > bay.cx() + 80. { -1. } else { 1. };
        let cursor = (
            bay.cx() + side * ((g.w - LEFT - RIGHT) * 0.30),
            v.clamp(bay.y + 156., bay.bottom() - 118.),
        );
        let point = camera.bay_point(cursor.0, cursor.1, self.view.focus);
        let edit = self
            .craft
            .duplicated(index, [0; 3])
            .and_then(|(mut craft, id)| {
                let root = craft
                    .floating_instances(0.)
                    .into_iter()
                    .find(|p| p.index == id)
                    .unwrap();
                let delta = point - vec3(root.center());
                craft.position_floating(
                    id,
                    [delta.x, delta.y, delta.z].map(|n| (n * 100.).round() as i32),
                )?;
                Ok((craft, id))
            });
        self.tools.tool = Tool::Place;
        self.apply(edit);
    }
}

impl Grip {
    // Keep the pickup visible beside its tile even when an empty bay
    // or a close zoom makes the hull much wider than the tile.
    pub(super) fn beside_picker(&self, camera: &Camera, work: Rect, y: f32) -> (f32, f32) {
        use handle::Perspective;
        let view = self.lifted.view;
        let spec = self.lifted.craft.part(self.lifted.index).unwrap().spec();
        let center = view.focus - view.tip;
        let scale = camera.view_scale(camera.view_point(center).z) as f32;
        let inset = (spec.width * scale * 0.65 + 12.).min(work.w * 0.3);
        let half = (spec.height * scale * 0.6).min(work.h * 0.35);
        (
            work.x + inset,
            y.clamp(work.y + 72. + half, work.bottom() - half),
        )
    }

    pub(super) fn can_park(&self, g: &Canvas, camera: &Camera) -> bool {
        let lifted = &self.lifted;
        let (origin, ray) = camera.ray(g.mx, g.my);
        !lifted
            .report
            .instances()
            .iter()
            .any(|&part| over_hull(origin, ray, part))
            && !lifted
                .view
                .parked(&lifted.craft)
                .into_iter()
                .any(|v| v.index != lifted.index && over_hull(origin, ray, v))
    }

    pub(super) fn free_preview(
        &self,
        camera: &Camera,
        (mx, my): (f32, f32),
    ) -> Result<Candidate, &'static str> {
        let lifted = &self.lifted;
        let (mut craft, index) = lifted.craft.parked(lifted.index, [0; 3], self.turns)?;
        craft.tilt(index, self.tilt)?;
        let point = camera.bay_point(mx, my, lifted.view.focus);
        let origin = craft
            .floating_instances(0.)
            .into_iter()
            .find(|v| v.index == index)
            .expect("detached group has a root");
        let center = point - vec3(origin.center());
        craft.position_floating(
            index,
            [center.x, center.y, center.z].map(|x| (100. * x).round() as i32),
        )?;
        Ok(Candidate {
            craft,
            index,
            report: lifted.report.clone(),
            view: lifted.view,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, Input, test_input};

    fn camera(e: &Editor) -> Camera {
        let i = test_input();
        e.view
            .camera(rect(0., TOP, i.width, i.height - TOP - FOOT), &e.orbit)
    }

    fn move_part(e: &mut Editor, from: (f32, f32), to: (f32, f32), ctrl: bool) {
        let mut frame = Frame::default();
        for ((mx, my), pressed) in [(from, true), (to, false), (to, true)] {
            let mut input = Input {
                mx,
                my,
                pressed,
                released: pressed,
                press_control: ctrl,
                ..test_input()
            };
            input.keys[crate::platform::CONTROL] = u8::from(ctrl);
            e.draw(&mut Canvas::new(&mut frame, &input), 0.);
            if (mx, my) == from {
                assert!(e.grip.is_some(), "nothing picked at {from:?}");
            }
        }
    }

    #[test]
    fn parked_parent_and_children_follow_a_single_pick_and_undo() {
        let mut e = Editor::default();
        let c = e.craft.clone();
        let core = e
            .report
            .instances()
            .iter()
            .find(|v| v.part == Part::Core)
            .unwrap();
        let start = camera(&e).socket((core.depth + core.bottom()) * 0.5);
        let drop = (937., 315.);
        move_part(&mut e, start, drop, false);
        let i = e.selected.unwrap();
        assert_eq!(e.craft.floating_part(i), Some(Part::Core));
        assert_eq!(e.craft.floating_count(), c.count() - e.craft.count());
        let remaining = Craft::decode("KSP7 0 AaBaCaDaEaIaHa").unwrap();
        assert_eq!(e.report.mass, remaining.check().mass);
        // After a camera orbit a child still selects the whole parked group.
        e.orbit.yaw = 0.;
        let group = e.view.parked(&e.craft);
        let [x, y, z] = group
            .iter()
            .find(|v| v.part == Part::Booster && v.x > group[0].x)
            .unwrap()
            .center();
        let child = camera(&e).project(x, -y, z);
        let moved = (370., 400.);
        move_part(&mut e, child, moved, false);
        assert_eq!(e.selected, Some(i));
        let parked = e.craft.clone();
        let [x, y, z] = e.view.parked(&e.craft)[0].center();
        let p = camera(&e).project(x, -y, z);
        assert!((p.0 - moved.0).hypot(p.1 - moved.1) < 1.);
        let seam = camera(&e).socket(
            e.report
                .instances()
                .iter()
                .find(|v| v.part == Part::Main)
                .unwrap()
                .depth,
        );
        move_part(&mut e, moved, seam, true);
        assert_eq!(e.craft, c);
        e.history(true);
        assert_eq!(e.craft, parked);
        e.history(false);
        assert_eq!(e.craft, c);
    }

    #[test]
    fn a_blocked_joint_does_not_park_and_a_catalogue_drop_discards() {
        let mut e = Editor::default();
        let pod = camera(&e).socket(Part::Capsule.spec().height * 0.5);
        let occupied = camera(&e).socket(e.report.instances()[3].depth);
        move_part(&mut e, pod, occupied, true);
        assert_eq!(e.craft, Craft::default());
        assert!(e.undo.is_empty());
        assert!(e.grip.take().is_some());
        let parked = (375., 340.);
        move_part(&mut e, pod, parked, true);
        assert_eq!(e.craft.floating_count(), 1);
        move_part(&mut e, parked, (75., 195.), false);
        assert_eq!(e.craft, Craft::default().removed(0).unwrap());
        e.history(true);
        assert_eq!(e.craft.floating_count(), 1);
    }

    #[test]
    fn lone_root_can_move_twice_and_ctrl_still_detaches_it() {
        let mut e = Editor::default();
        let mut c = Craft::empty();
        c.insert(Part::Tank, 0).unwrap();
        e.replace(c.clone());
        let center = camera(&e).socket(Part::Tank.spec().height * 0.5);
        let left = (345., 274.);
        let right = (955., 301.);
        move_part(&mut e, center, left, false);
        assert_eq!(e.craft, c);
        move_part(&mut e, left, right, false);
        assert_eq!(e.craft, c);
        assert!(e.report.mass > 0.);
        move_part(&mut e, right, left, true);
        assert!(e.craft.is_empty() && e.report.stages().is_err());
        assert_eq!(e.craft.floating_count(), 1);
        assert_eq!(e.report.mass, 0.);
        let pad = camera(&e).socket(0.);
        move_part(&mut e, left, pad, false);
        assert_eq!(e.craft, c);
    }

    #[test]
    fn a_parked_single_rail_can_retrofit_a_pair_via_ctrl() {
        let mut c = crate::editor::tests::direct_mount_rocket();
        let initial = c.check().mass;
        let rail = c.attach(Part::Radial, 6, 0, 0, 1).unwrap();
        let (parked, id) = c.parked(rail, [-600, 1150, 250], 0).unwrap();
        let mut e = Editor::default();
        e.replace(parked);
        let project = |v: &Instance| {
            let [x, y, z] = v.center();
            camera(&e).project(x, -y, z)
        };
        let start = project(&e.view.parked(&e.craft)[0]);
        let booster = project(
            e.report
                .instances()
                .iter()
                .find(|v| v.part == Part::Booster)
                .unwrap(),
        );
        move_part(&mut e, start, booster, true);
        assert!(!e.craft.is_floating(id));
        let inserted = e.selected.unwrap();
        assert_eq!(e.craft.part(inserted), Some(Part::Radial));
        assert_eq!(e.craft.copies(inserted), 2);
        assert_eq!(e.report.mass, initial + 2. * Part::Radial.spec().dry);
    }
}
