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
            tip,
            focus: tip,
            height: 0.,
        }
        .centered(size)
    }

    fn centered(self, size: StackSize) -> Self {
        let center = 0.5 * f64::from(size.overhang - size.axial);
        Self {
            focus: self.tip + Vec3::Y * center,
            height: if size.height() > 0. {
                size.height().max(0.6)
            } else {
                10.
            },
            ..self
        }
    }

    /// A narrow bus can carry broad arrays and a short ring can carry a
    /// very wide tank. Fit the actual extremities, including a single
    /// offset panel. Only committed layouts can change the camera scale.
    fn framed(self, report: &Report) -> Self {
        let mut frame = self.centered(report.size);
        let mut low = [0_f32; 3];
        let mut high = [0_f32; 3];
        for v in report.instances() {
            let pose = v.transform();
            let center = pose.center();
            let x = pose.direction([v.width(), 0., 0.]);
            let [dx, dz] = v.skew();
            let y = pose.direction([-dx / v.height(), 1., -dz / v.height()]);
            let z = pose.direction([
                0.,
                0.,
                if v.part.jet() {
                    v.width()
                } else {
                    v.wall_depth()
                },
            ]);
            let (a, b) = v
                .wing
                .map_or((-0.5 * v.height(), 0.5 * v.height()), |wing| wing.limits());
            for k in [0, 2] {
                let top = center[k] - a * y[k];
                let base = center[k] - b * y[k];
                let transverse = if v.part.radial_module() || v.part.rail() {
                    x[k].abs() + z[k].abs()
                } else {
                    x[k].hypot(z[k])
                };
                low[k] = low[k].min(top.min(base) - 0.5 * transverse);
                high[k] = high[k].max(top.max(base) + 0.5 * transverse);
            }
        }
        for k in [0, 2] {
            frame.height = frame.height.max(high[k] - low[k]);
        }
        frame.focus.x += 0.5 * f64::from(high[0] + low[0]);
        frame.focus.z += 0.5 * f64::from(high[2] + low[2]);
        frame
    }

    pub(super) fn frame_all(self, report: &Report, craft: &Craft) -> Self {
        let mut frame = self.framed(report);
        if craft.floating_count() > 0 {
            for v in self.parked(craft) {
                let d = self.tip + vec3(v.center()) - frame.focus;
                let [dx, dz] = v.skew();
                let diameter = v.width().hypot(v.height()).hypot(v.wall_depth()) + dx.hypot(dz);
                frame.height = frame.height.max((2. * d.len()) as f32 + diameter);
            }
        }
        frame
    }

    /// Keep the whole stack visible as it grows. Small edits, including
    /// the first click, leave the camera still. Only raise a very long
    /// vehicle when its tail would reach the deck.
    pub(super) fn fit(mut self, report: &Report, horizontal: bool) -> Self {
        let size = report.size;
        // Keep the last parked part under the cursor and return the green
        // restart socket to the work area, even if the old nose was offscreen.
        if report.instances().is_empty() {
            self.tip = self.focus;
            return self;
        }
        if horizontal {
            self.tip.z = self.tip.z.max(-4.);
        } else {
            self.tip.y = self.tip.y.max(f64::from(size.axial) + 1.);
        }
        let framed = self.framed(report);
        let half = f64::from(self.height) * 0.6;
        if self.tip.y - f64::from(size.axial) < self.focus.y - half
            || self.tip.y + f64::from(size.overhang) > self.focus.y + half
            || framed.height > self.height
        {
            framed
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
        let up = if orbit.horizontal { Vec3::Z } else { Vec3::Y };
        g.f.model
            .plan_stands(craft.stands(), report.instances(), up, None);
        self.draw(g, bay, orbit, instances, struts, false)
    }
}

/// One exact committed parked assembly layout. The ordinary bay redraw
/// previously reconstructed every detached group's local layout and remapped
/// every brace, even when only the camera or UI pointer moved.
#[derive(Default)]
pub(super) struct ParkedScene {
    source: Option<Craft>,
    cutaway: Option<usize>,
    tip: [u32; 3],
    parked: usize,
    visible: Vec<Instance>,
    braces: Vec<crate::vehicle::Brace>,
    #[cfg(test)]
    layout_builds: usize,
    #[cfg(test)]
    brace_builds: usize,
    #[cfg(test)]
    force_fresh: bool,
}

impl ParkedScene {
    pub(super) fn prepare<'a>(
        &'a mut self,
        view: BayView,
        craft: &Craft,
        report: &Report,
        cutaway: Option<usize>,
    ) -> (&'a [Instance], &'a [crate::vehicle::Brace]) {
        // parked() consumes these exact f32 coordinates, not orbit/focus.
        // Compare full design contents as well as bit patterns: a direct
        // edit, undo, load, or signed-zero shift cannot reuse stale poses.
        let tip = [view.tip.x as f32, view.tip.y as f32, view.tip.z as f32].map(f32::to_bits);
        let retained =
            self.cutaway == cutaway && self.tip == tip && self.source.as_ref() == Some(craft);
        if !retained {
            self.visible = view.parked(craft);
            self.cutaway = cutaway;
            self.parked = self.visible.len();
            self.source = Some(craft.clone());
            self.tip = tip;
            #[cfg(test)]
            {
                self.layout_builds += 1;
            }
        }
        let active = report.instances();
        // For the common brace-free design, copying the active suffix is
        // cheaper than a second complete geometry equality scan. Brace
        // anchors and physical-copy remapping additionally depend on that
        // suffix, so retain their exact original iterator result only
        // when every active geometry input also matches.
        let reuse_braces = retained
            && !craft.struts().is_empty()
            && self.visible[self.parked..].len() == active.len()
            && self.visible[self.parked..]
                .iter()
                .zip(active)
                .all(|(a, b)| a.same_assembly_geometry(*b));
        if !reuse_braces {
            self.visible.truncate(self.parked);
            self.visible.extend_from_slice(active);
            if let Some(index) = cutaway {
                for part in &mut self.visible {
                    if part.index == index {
                        part.fairing = None;
                    }
                }
            }
            self.braces.clear();
            self.braces
                .extend(spatial::design_struts(craft, report, &self.visible));
            #[cfg(test)]
            {
                self.brace_builds += 1;
            }
        }
        (&self.visible, &self.braces)
    }

    pub(super) fn draw(
        &mut self,
        view: BayView,
        g: &mut Canvas,
        bay: Rect,
        orbit: &spatial::Orbit,
        craft: &Craft,
        report: &Report,
    ) -> Camera {
        #[cfg(test)]
        if self.force_fresh {
            return view.draw_assembly(g, bay, orbit, craft, report);
        }
        let groups = craft.floating_group_count();
        // Retain substantial detached subassemblies, not hundreds of loose
        // pieces: a full design equality scan for many small allocations
        // costs more than their direct layout. Skip counting those groups
        // twice before the original renderer builds their layout.
        let count = if groups == 0 || groups > 32 {
            0
        } else {
            craft.floating_count()
        };
        // Tiny assemblies likewise keep the simple path. Bound the retained
        // layout size.
        if count == 0
            || ((count < 16 || count < groups.saturating_mul(4)) && craft.struts().is_empty())
            || count.saturating_add(report.instances().len()) > 16_384
        {
            if self.source.is_some() {
                *self = Self::default();
            }
            return view.draw_assembly(g, bay, orbit, craft, report);
        }
        let (visible, braces) = self.prepare(view, craft, report, None);
        let up = if orbit.horizontal { Vec3::Z } else { Vec3::Y };
        g.f.model
            .plan_stands(craft.stands(), report.instances(), up, None);
        view.draw(g, bay, orbit, visible, braces.iter().copied(), false)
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
    let spec = part.hardware();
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
    let [dx, dz] = part.skew();
    let line = vec3(shape.direction([-dx / spec.height, 1., -dz / spec.height]));
    let v = ray - line * rate;
    let lateral = p - line * start;
    // Along the clipped ray the squared distance to the axis minus
    // the squared local radius is quadratic. Test ends and any minimum.
    let slope = f64::from(spec.top_width - spec.bottom_width) / (4. * half);
    let r0 = 0.25 * f64::from(spec.top_width + spec.bottom_width) + slope * start;
    let dr = slope * rate;
    let inside = |t: f64| (lateral + v * t).len() <= r0 + dr * t;
    let a = v.dot(v) - dr * dr;
    inside(lo)
        || hi.is_finite() && inside(hi)
        || a > 0. && inside(((r0 * dr - lateral.dot(v)) / a).clamp(lo, hi))
}

impl Editor {
    pub(super) fn pick_up_vehicle(&mut self, g: &Canvas, camera: &Camera) {
        let root = self.craft.root();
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
        spatial::preview(g, self.craft.root());
        if inside && g.pointer.place(g.i) {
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
        let part = self.lifted.craft.part(self.lifted.index).unwrap();
        let spec = self
            .lifted
            .craft
            .config(self.lifted.index)
            .unwrap()
            .hardware(part);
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
        let (mut craft, index) = lifted.craft.parked(lifted.index, [0; 3], 0)?;
        craft.tilt(index, self.placement_rotation())?;
        let point = camera.bay_point(mx, my, lifted.view.focus);
        let origin = craft
            .floating_instances(0.)
            .into_iter()
            .find(|v| v.index == index)
            .expect("detached group has a root");
        let center = point - vec3(craft.attachment_point(origin));
        craft.position_floating(
            index,
            [center.x, center.y, center.z].map(|x| (100. * x).round() as i32),
        )?;
        Ok(Candidate {
            held: Default::default(),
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
    fn skewed_hull_frames_both_ends_and_only_catches_rays_on_the_shell() {
        let mut craft = Craft::empty();
        craft.insert(Part::Spine, 0).unwrap();
        let mut cfg = craft.config(0).unwrap();
        let mut t = cfg.tank_shape(Part::Spine).unwrap();
        t.skew_cm = [420, 0];
        cfg.tank = Some(t);
        craft.set_config(0, cfg).unwrap();
        let report = craft.check();
        let v = report.instances()[0];
        let view = BayView::assembly(report.size).framed(&report);
        assert!(view.height >= v.width() + 4.19);
        let ray = Vec3::Z;
        let p = vec3(v.point([0., -v.height() * 0.1, -4.]));
        assert!(over_hull(p, ray, v));
        assert!(!over_hull(p - Vec3::X * p.x, ray, v));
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
        // A normal pick also takes the motor below the core.
        let remaining = Craft::decode("KSP7 0 AaBaCaDaEaIa").unwrap();
        assert!(e.view.parked(&e.craft).iter().any(|p| p.part == Part::Main));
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
                .find(|v| v.part == Part::Adapter)
                .unwrap()
                .bottom(),
        );
        move_part(&mut e, moved, seam, false);
        // Reattaching the whole branch welds only the new collar joint.
        let c = c.with_welds(vec![[5, 6]]).unwrap();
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
    fn camera_fits_a_small_probe_and_two_full_span_arrays_in_either_room() {
        let probe = Craft::decode(include_str!("../../examples/marco-probe.craft")).unwrap();
        let wings = Craft::decode("KSP7 0 ~02EFa~02F8a~02F9a 1,90,0,2,0,0,~026Ea").unwrap();
        for horizontal in [false, true] {
            let mut e = Editor::with_design(probe.clone(), "", horizontal);
            let cam = camera(&e);
            let a = cam.socket(0.);
            let b = cam.socket(e.report.size.axial);
            assert!((a.0 - b.0).hypot(a.1 - b.1) > 320.);
            e.replace(wings.clone());
            let cam = camera(&e);
            let i = test_input();
            for &v in &e.report.instances()[3..] {
                for edge in [0., -v.height()] {
                    let [x, y, z] = v.point([0., edge, 0.5 * v.wall_depth()]);
                    let (x, y) = cam.project(x, -y, z);
                    assert!(
                        x > LEFT && x < i.width - RIGHT && y > TOP && y < i.height - FOOT,
                        "{horizontal} {x} {y}"
                    );
                }
            }
            let initial = cam.projection_bits();
            e.reset_view();
            assert_eq!(initial, camera(&e).projection_bits());
        }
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

#[cfg(test)]
mod parked_scene_cache_tests {
    use super::*;

    fn check(cache: &mut ParkedScene, view: BayView, craft: &Craft, report: &Report) {
        let mut expected = view.parked(craft);
        expected.extend_from_slice(report.instances());
        let expected_braces: Vec<_> = spatial::design_struts(craft, report, &expected).collect();
        let (actual, braces) = cache.prepare(view, craft, report, None);
        assert_eq!(actual.len(), expected.len());
        assert!(
            actual
                .iter()
                .zip(&expected)
                .all(|(a, b)| a.same_assembly_geometry(*b))
        );
        let bits = |&(slots, p): &crate::vehicle::Brace| {
            (
                slots,
                p.map(|v| [v.x.to_bits(), v.y.to_bits(), v.z.to_bits()]),
            )
        };
        assert!(braces.iter().map(bits).eq(expected_braces.iter().map(bits)));
    }

    #[test]
    fn retained_parked_layout_matches_fresh_after_move_edit_and_tip_shift() {
        let c = Craft::decode("KSP7 0 AaBaBaDa").unwrap();
        let (mut c, id) = c.duplicated(1, [800, 300, 500]).unwrap();
        let mut cache = ParkedScene::default();
        let report = c.check();
        let mut view = BayView::assembly(report.size);
        check(&mut cache, view, &c, &report);
        check(&mut cache, view, &c, &report);
        assert_eq!(cache.layout_builds, 1);
        view.tip.x = -0.;
        check(&mut cache, view, &c, &report);
        assert_eq!(cache.layout_builds, 2);
        view.tip = view.tip + Vec3::new(2.125, 0.5, -1.75);
        check(&mut cache, view, &c, &report);
        assert_eq!(cache.layout_builds, 3);
        (c, _) = c.parked(id, [900, 410, -170], 1).unwrap();
        let report = c.check();
        check(&mut cache, view, &c, &report);
        assert_eq!(cache.layout_builds, 4);
        let mut edited = c.clone();
        edited.insert(Part::Tank, 1).unwrap();
        let changed = edited.check();
        check(&mut cache, view, &edited, &changed);
        check(&mut cache, view, &c, &report);
        assert_eq!(cache.layout_builds, 6);
    }

    #[test]
    fn retained_braces_follow_exact_current_active_report_and_physical_slots() {
        let c = Craft::decode(include_str!("../../examples/struts.craft")).unwrap();
        let (c, _) = c.duplicated(0, [800, 400, 500]).unwrap();
        assert!(!c.struts().is_empty());
        let mut report = c.check();
        let view = BayView::assembly(report.size);
        let mut cache = ParkedScene::default();
        check(&mut cache, view, &c, &report);
        check(&mut cache, view, &c, &report);
        assert_eq!(cache.layout_builds, 1);
        assert_eq!(cache.brace_builds, 1);

        // The public report can be replaced independently of the editor's
        // craft. Never retain brace points based on design identity alone.
        let slot = c.struts()[0].slots[0];
        let group = match &mut report.pad {
            Some(pad) => pad,
            None => std::sync::Arc::make_mut(&mut report.groups)
                .last_mut()
                .unwrap(),
        };
        group.instances[slot].x += 0.125;
        check(&mut cache, view, &c, &report);
        assert_eq!(cache.layout_builds, 1);
        assert_eq!(cache.brace_builds, 2);
        check(&mut cache, view, &c, &report);
        assert_eq!(cache.brace_builds, 2);
    }
}

#[cfg(test)]
mod static_scene_performance {
    use super::*;
    use crate::{
        Game, Screen,
        platform::{Frame, Input, test_input},
        thread_clock::thread_ns,
        ui_scale::UiScale,
    };
    use std::{
        hash::{Hash, Hasher},
        hint::black_box,
        time::Instant,
    };

    fn render(game: &mut Game, frame: &mut Frame, input: &Input) {
        frame.vertices.clear();
        frame.thumbnails.begin();
        game.render(input, frame);
        frame.thumbnails.finish();
    }

    fn stack(n: usize) -> Craft {
        Craft::decode(&format!("KSP7 0 Aa{}Da", "Ba".repeat(n))).unwrap()
    }

    fn fixture(case: &str) -> Option<Craft> {
        match case {
            "stock" | "hangar-stock" => None,
            "small-parked" => Some(stack(2).duplicated(1, [800, 500, 500]).unwrap().0),
            "parked-stack" | "parked-orbit" => {
                let (c, _) = stack(512).duplicated(1, [800, 500, 500]).unwrap();
                assert!(c.floating_count() >= 512);
                Some(c)
            }
            "many-parked" => {
                let mut c = Craft::decode("KSP7 0 Ba").unwrap();
                for i in 0..512 {
                    let position = [300 + 300 * (i % 16), 200, 300 * (i / 16)];
                    c = c.duplicated(0, position).unwrap().0;
                }
                assert_eq!(c.floating_count(), 512);
                Some(c)
            }
            "braced-parked" => {
                let mut c = stack(192);
                let layout = c.check().instances().to_vec();
                for i in 0..32 {
                    let slots = [2 * i + 1, 2 * i + 3];
                    let points = slots.map(|s| {
                        let p = layout[s];
                        vec3(p.center()) + Vec3::X * f64::from(p.part.spec().width * 0.45)
                    });
                    c = c.with_strut(slots, points).unwrap();
                }
                c = c.duplicated(1, [800, 500, 500]).unwrap().0;
                assert_eq!(c.struts().len(), 32);
                assert!(c.floating_count() >= 192);
                Some(c)
            }
            "large-mass" => Some(stack(1024)),
            _ => unreachable!(),
        }
    }

    fn run(case: &str, profile: bool) {
        let mut game = Game {
            ui_scale: UiScale::MAX,
            ..Game::default()
        };
        if case == "hangar-stock" {
            game.open_bench(true);
        }
        if let Some(craft) = fixture(case) {
            game.editor.replace(craft);
        }
        let active = game.editor.report.instances().len();
        let parked = game.editor.craft.floating_count();
        let original = game.editor.craft.encode();
        let mut frame = Frame::default();
        let mut input = test_input();
        input.dt = 1. / 60.;
        if case == "large-mass" {
            input.hits[b'M' as usize] = 1;
            render(&mut game, &mut frame, &input);
            input.hits[b'M' as usize] = 0;
        }
        if case == "parked-orbit" {
            input.mx = input.width * 0.5;
            input.my = input.height * 0.5;
            input.right_pressed = true;
            input.right_down = true;
            render(&mut game, &mut frame, &input);
            input.right_pressed = false;
        }
        for _ in 0..24 {
            render(&mut game, &mut frame, &input);
        }
        let revision = frame.model.revision;
        let n = if profile { 3000 } else { 360 };
        let mut digest = std::collections::hash_map::DefaultHasher::new();
        for i in 0..n {
            if case == "parked-orbit" {
                let t = i as f32;
                input.mx = 670. + (t * 0.041).sin() * 120.;
                input.my = 425. + (t * 0.031).cos() * 48.;
            }
            let wall = Instant::now();
            let start = thread_ns();
            render(&mut game, &mut frame, &input);
            black_box(&frame);
            let c = thread_ns() - start;
            let w = wall.elapsed().as_nanos() as u64;
            if !profile {
                frame.scene.map(f32::to_bits).hash(&mut digest);
                for v in &frame.vertices {
                    [v.x.to_bits(), v.y.to_bits(), v.color].hash(&mut digest);
                }
                for t in &frame.texts[..frame.active_labels] {
                    [
                        t.x.to_bits(),
                        t.y.to_bits(),
                        t.size.to_bits(),
                        t.color,
                        t.font,
                    ]
                    .hash(&mut digest);
                    t.text.hash(&mut digest);
                }
                frame.model.revision.hash(&mut digest);
                frame.thumbnails.revision.hash(&mut digest);
                println!("static,{case},{i},{c},{w}");
            }
        }
        // Exact final hull positions, normals, tags and ordered indices.
        // Hash outside the measured callbacks, so large meshes do not
        // create artificial per-frame cache-warming work.
        if !profile {
            for v in &frame.model.mesh.vertices {
                v.pos.map(f32::to_bits).hash(&mut digest);
                v.normal.map(f32::to_bits).hash(&mut digest);
                [v.color, v.part, v.logical, v.slot].hash(&mut digest);
            }
            frame.model.mesh.indices.hash(&mut digest);
            frame.thumbnails.pixels.hash(&mut digest);
        }
        assert!(matches!(game.screen, Screen::Bay));
        assert_eq!(game.editor.craft.encode(), original);
        assert_eq!(frame.model.revision, revision, "static mesh changed");
        println!(
            "static-end,{case},{active},{parked},{n},{revision},{:016x}",
            digest.finish()
        );
    }

    #[test]
    #[ignore = "native offscreen parked assembly capture; set ASTRAL_EDITOR_STATIC_CAPTURE"]
    fn civilian_parked_native_capture() {
        let path = std::env::var("ASTRAL_EDITOR_STATIC_CAPTURE").expect("PNG path");
        let case =
            std::env::var("ASTRAL_EDITOR_STATIC_CASE").unwrap_or_else(|_| "braced-parked".into());
        let fresh = std::env::var_os("ASTRAL_EDITOR_STATIC_FRESH").is_some();
        let mut game = Game {
            ui_scale: UiScale::MAX,
            ..Game::default()
        };
        game.editor.replace(fixture(&case).expect("parked fixture"));
        game.editor.parked_scene.force_fresh = fresh;
        let mut warm = Frame::default();
        let mut warmed = false;
        // Use the production native font/renderer callback, not test_input
        // (which installs synthetic font advances). Warm the editor with
        // the same native input before drawing the recorded real frame.
        assert!(crate::platform::screenshot(
            &path,
            1440,
            900,
            |input, frame| {
                let mut input = input.clone();
                input.dt = 1. / 60.;
                input.mx = 0.;
                input.my = 0.;
                if !warmed {
                    render(&mut game, &mut warm, &input);
                    warmed = true;
                }
                game.render(&input, frame);
            }
        ));
        assert!(warmed);
        if !fresh {
            let retained = matches!(
                case.as_str(),
                "parked-stack" | "parked-orbit" | "braced-parked"
            );
            assert_eq!(
                game.editor.parked_scene.layout_builds,
                usize::from(retained)
            );
            if case == "braced-parked" {
                assert_eq!(game.editor.parked_scene.brace_builds, 1);
            }
        }
    }

    #[test]
    #[ignore = "release static editor callback CPU diagnostic"]
    fn civilian_static_assembly_frames() {
        let only = std::env::var("ASTRAL_EDITOR_STATIC_CASE").ok();
        let profile = std::env::var_os("ASTRAL_EDITOR_STATIC_PROFILE").is_some();
        for case in [
            "stock",
            "hangar-stock",
            "small-parked",
            "parked-stack",
            "parked-orbit",
            "many-parked",
            "braced-parked",
            "large-mass",
        ] {
            if only.as_deref().is_none_or(|s| s == case) {
                run(case, profile);
            }
        }
    }
}
