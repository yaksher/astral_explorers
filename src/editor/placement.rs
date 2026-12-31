//! Screen-space sockets use the same projection as the mesh. Only a finite
//! capture radius can acquire a node. A hull wall uses an actual camera ray.
use super::*;
mod controls;
mod guide;
mod nodes;
use astral_explorers::craft::{Instance, Placement, SYMMETRY};
pub(super) use guide::outline;
pub(super) use nodes::{ghost_nodes, held_nodes};
use spatial::Camera;

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Mode {
    #[default]
    Auto,
    Nodes,
    Surface,
}
#[derive(Clone, Copy)]
pub(super) struct Tools {
    mode: Mode,
    copies: u8,
    pub(super) mirror: bool,
    radial_count: u8,
    pub(super) snap: bool,
    pub(super) tool: Tool,
    pub(super) axes: gizmo::Axes,
}
impl Default for Tools {
    fn default() -> Self {
        Self {
            mode: Mode::Auto,
            copies: 2,
            mirror: false,
            radial_count: 2,
            snap: true,
            tool: Tool::Place,
            axes: gizmo::Axes::default(),
        }
    }
}

impl Tools {
    pub(super) fn grab_ring(&mut self, copies: u8, mirror: bool) {
        self.mirror = mirror;
        self.copies = copies;
        if !mirror {
            self.radial_count = copies;
        }
    }
    fn nodes(self, p: Part, ctrl: bool) -> bool {
        p.axial() && (ctrl || self.mode != Mode::Surface)
    }
    fn surface(self, p: Part) -> bool {
        p.surface() && self.mode != Mode::Nodes
    }
}

fn free_face(g: &Canvas) -> bool {
    use crate::platform::{ALT, ALT_A, ALT_R, OPTION_CLICK};
    if g.i.pressed {
        // Use the modifier at the click, even if it changed before drawing.
        g.i.hits[OPTION_CLICK] != 0
    } else {
        g.i.keys[ALT] != 0 && g.i.hits[ALT_A] == 0 && g.i.hits[ALT_R] == 0
    }
}

fn project(camera: &Camera, [x, y, z]: [f32; 3]) -> (f32, f32) {
    camera.project(x, -y, z)
}

// Rank by screen miss first, then camera depth. A nearby silhouette
// must never steal the cursor from a part that the ray actually hits.
type WallRank = (f32, f64);

fn wall(
    camera: &Camera,
    cursor: (f32, f32),
    host: Instance,
    tools: Tools,
) -> Option<(WallRank, Placement)> {
    use astral_explorers::flight::Vec3;
    let (origin, ray) = camera.ray(cursor.0, cursor.1);
    // Rotate the ray into the actual host frame. The ray parameter stays
    // in camera metres for comparison with other candidate surfaces.
    let shape = host.transform();
    let vec3 = |[x, y, z]: [f32; 3]| Vec3::new(f64::from(x), f64::from(y), f64::from(z));
    let local = |v: Vec3| {
        let dot = |axis| v.dot(vec3(shape.direction(axis)));
        let [dx, dz] = host.skew().map(f64::from);
        let y = dot([0., 1., 0.]);
        let t = y / f64::from(host.height());
        Vec3::new(dot([1., 0., 0.]) + dx * t, y, dot([0., 0., 1.]) + dz * t)
    };
    let o = local(origin - vec3(shape.point([0.; 3])));
    let d = local(ray);
    let spec = host.hardware();
    let cylinder = [
        [0., spec.top_width * 0.5],
        [spec.height, spec.bottom_width * 0.5],
    ];
    let booster;
    let adapter;
    let mut scratch = [[0.; 2]; 9];
    let profile = if host.part.adapter() {
        adapter = spec.adapter_shell();
        &adapter[..]
    } else if host.part.booster() && (host.tank.is_some() || host.capped || !host.exposed) {
        booster = spec.booster_shell();
        &booster[..]
    } else if spec.wall_profile.is_empty() {
        &cylinder[..]
    } else {
        spec.contour(&mut scratch)
    };
    let mut best = None;
    for pair in profile.windows(2) {
        let [top, r] = pair[0].map(f64::from);
        let [bottom, end] = pair[1].map(f64::from);
        // Along the ray, radius = radius_at_eye + rate * t. Solve
        // x² + z² = radius² for the front (entering) intersection.
        let slope = (end - r) / (bottom - top);
        let radius_at_eye = r + slope * (-o.y - top);
        let rate = -slope * d.y;
        let a = d.x * d.x + d.z * d.z - rate * rate;
        let b = o.x * d.x + o.z * d.z - radius_at_eye * rate;
        let c = o.x * o.x + o.z * o.z - radius_at_eye * radius_at_eye;
        let disc = b * b - a * c;
        let t = if disc < 0. {
            // Near miss. Test the closest approach in screen pixels below.
            -b / a
        } else if b < 0. {
            // Stable even for rays parallel to the slope (a = 0).
            c / (disc.sqrt() - b)
        } else if a != 0. {
            (-b - disc.sqrt()) / a
        } else {
            continue;
        };
        let hit = o + d * t;
        if t <= 0. || !(top..=bottom).contains(&-hit.y) {
            continue;
        }
        let depth = -hit.y as f32;
        let angle = hit.x.atan2(hit.z) as f32;
        let mut miss = 0.;
        if disc < 0. {
            let radius = (radius_at_eye + rate * t) as f32;
            let (s, cos) = angle.sin_cos();
            let (x, y) = project(camera, shape.point([s * radius, -depth, cos * radius]));
            miss = (cursor.0 - x).hypot(cursor.1 - y);
            if miss > 15. {
                continue;
            }
        }
        let rank = (miss, t);
        if best.is_none_or(|(prior, _, _)| rank < prior) {
            best = Some((rank, depth, angle));
        }
    }
    let (rank, depth, angle) = best?;
    let angle_step = if tools.snap { 15. } else { 1. };
    let degrees = ((angle.to_degrees() / angle_step).round() * angle_step).rem_euclid(360.) as u16;
    let half = spec.height * 50.;
    let step = if tools.snap { 10. } else { 1. };
    let position = ((depth * 100. - half) / step).round() * step;
    let offset = position.clamp(5. - half, half - 5.) as i16;
    Some((
        rank,
        if tools.mirror && tools.copies == 2 {
            Placement::Mirror {
                host: host.index,
                degrees,
                offset,
            }
        } else {
            Placement::Surface {
                host: host.index,
                degrees,
                offset,
                copies: tools.copies,
            }
        },
    ))
}

fn marker(g: &mut Canvas, x: f32, y: f32, color: Color, hot: bool) {
    let r = if hot { 10. } else { 6. };
    g.circle(x, y, r + 2., 0x08111bbb);
    g.ring(x, y, r, 2., color);
    g.circle(x, y, if hot { 4. } else { 2. }, color);
}

pub(super) struct Candidate {
    pub held: craft::Slots,
    pub craft: Craft,
    pub index: usize,
    pub report: Report,
    pub view: BayView,
}

impl Editor {
    pub(super) fn placement_target(
        &self,
        g: &mut Canvas,
        work: Rect,
        camera: &Camera,
        grip: &Grip,
    ) -> Result<(Candidate, &'static str), PlacementError> {
        use Placement::*;
        let craft = &grip.lifted.craft;
        let report = &grip.lifted.report;
        let source = Source::Existing(grip.lifted.index);
        let p = craft.held_part(source).ok_or("Missing part")?;
        let ctrl = control(g);
        let free = free_face(g);
        let axial = !free && self.tools.nodes(p, ctrl);
        // Ctrl on an axial part requests insertion. A missed seam must
        // leave it in hand, including over a cylindrical wall or a rail.
        let insert = axial && ctrl;
        let radial = !free && !insert && self.tools.surface(p) && craft.can_surface(source);
        let skin = (free || (self.tools.mode != Mode::Nodes && !insert)) && !p.separator();
        // Project both endpoints of the loose ghost at the actual depth
        // of the parking plane. Compare the mating end to each socket.
        let endpoints = if axial && !craft.is_empty() {
            let ends = craft.floating_ends(grip.lifted.index, grip.placement_rotation())?;
            let center =
                camera.bay_point(g.mx, g.my, grip.lifted.view.focus) - grip.lifted.view.tip;
            Some(ends.map(|end| {
                let pos = center + floating::vec3(end);
                project(camera, [pos.x as f32, pos.y as f32, pos.z as f32])
            }))
        } else {
            None
        };
        let mut best = (2, f32::INFINITY);
        let mut selected = None;
        let mut surface = None;
        let cursor = (g.mx, g.my);
        let mut seen = vec![false; craft.logical_len()];
        for (slot, &v) in report.instances().iter().enumerate() {
            let mirrored_host = seen[v.index] && craft.mirror_group(v.index);
            seen[v.index] = true;
            let mut socket = |point, placement, color, compatible: bool| {
                let (x, y) = project(camera, point);
                if !work.has(x, y) {
                    return;
                }
                marker(g, x, y, if compatible { color } else { STEEL }, false);
                let end = match placement {
                    Node { top, .. } => endpoints.map(|ends| ends[usize::from(top)]),
                    _ => None,
                };
                // Inactive modes still show sockets. An incompatible axial
                // pair is an explicit rejection only when targeting nodes.
                if !compatible && end.is_none() {
                    return;
                }
                if let Some(rank) = nodes::rank(cursor, (x, y), end)
                    && rank < best
                {
                    best = rank;
                    selected = Some(nodes::Pick {
                        at: (x, y),
                        placement,
                        end,
                        compatible,
                        color,
                    });
                }
            };
            if v.part.axial() {
                for top in [true, false] {
                    let aft_occupied = !top && !Instance::last_in_column(report.instances(), slot);
                    if aft_occupied || !nodes::has_face(v.part, top) {
                        continue;
                    }
                    let occupied =
                        top && slot > 0 && report.instances()[slot - 1].column == v.column;
                    if occupied && !insert {
                        continue;
                    }
                    let compatible = axial && craft.can_node(source, v.index, top, ctrl);
                    if occupied && !compatible {
                        continue;
                    }
                    socket(
                        nodes::face(v, top),
                        Node {
                            index: v.index,
                            top,
                        },
                        if occupied { GOLD } else { MINT },
                        compatible,
                    );
                }
            }
            if !free && ctrl && p.rail() && craft.direct_mount(v.index) {
                socket(v.center(), UnderRing(v.index), GOLD, true);
            }
            if v.part.rail() && craft.open_rail(v.index) {
                socket(
                    nodes::rail_face(v),
                    Rail(v.index),
                    BLUE,
                    radial && !p.rail(),
                );
            }
            if radial
                && v.part.radial_host()
                // A solid barrel would intercept the ray across an open
                // door or between truss members. Pick their mesh below.
                && !v.part.bay()
                && v.part != Part::Lattice
                && let Some((rank, point)) = wall(camera, cursor, v, self.tools)
                && surface.is_none_or(|(closest, _)| rank < closest)
            {
                // Store the socket in copy zero's axes even if the pointer
                // hit its reflected mate. Child mounts inherit the parent group.
                let mut point = point;
                if mirrored_host {
                    match &mut point {
                        Surface { degrees, .. } | Mirror { degrees, .. } => {
                            *degrees = (360 - *degrees) % 360
                        }
                        _ => unreachable!(),
                    }
                }
                surface = Some((rank, point));
            }
        }
        if skin && selected.is_none() && !craft.is_empty() {
            let mesh = grip
                .surface_mesh
                .get_or_init(|| spatial::Model::placement_mesh(report.instances()));
            if let Some((slot, point, normal)) = mesh.placement_face(camera.ray(g.mx, g.my))
                && let Some(&host) = report.instances().get(slot)
                && !host.part.rail()
                && (free
                    || !radial
                    || !host.part.radial_host()
                    || surface.is_none_or(|(_, target)| match target {
                        Surface { host: i, .. } | Mirror { host: i, .. } => i != host.index,
                        _ => true,
                    })
                    || normal
                        .normalized()
                        .dot(floating::vec3(host.direction([0., 1., 0.])))
                        .abs()
                        > 0.98)
            {
                let reflected = craft.mirror_group(host.index)
                    && report.instances()[..slot]
                        .iter()
                        .any(|other| other.index == host.index);
                let edge = craft
                    .config(grip.lifted.index)
                    .and_then(|c| c.wing)
                    .filter(|_| !free)
                    .and_then(|blade| craft::Socket::trailing_edge(host, point, blade));
                if let Some(socket) =
                    edge.or_else(|| craft::Socket::pick(host, point, normal, reflected))
                {
                    let placement = Skin {
                        host: host.index,
                        socket,
                        // The opposite side of a fixed cradle is a door
                        // or empty space. Lateral reflection is still safe.
                        copies: if host.part.bay() && !self.tools.mirror {
                            1
                        } else {
                            self.tools.copies
                        },
                        mirror: self.tools.mirror && self.tools.copies == 2,
                    };
                    surface = Some(((0., 0.), placement));
                    marker(g, g.mx, g.my, MINT, true);
                }
            }
        }
        // Park only a clear-space miss. An explicitly targeted socket that
        // rejects the preview must leave the original design and grip intact.
        let empty_space = |g: &Canvas, message| {
            if grip.can_park(g, camera) {
                grip.free_preview(camera, cursor)
                    .map(|edit| (edit, "Park"))
                    .map_err(PlacementError::Invalid)
            } else {
                Err(PlacementError::Invalid(message))
            }
        };
        let target = if craft.is_empty() {
            if !p.axial() {
                return empty_space(g, "Start with a stack part");
            }
            // New parts start a live vehicle anywhere in the work area.
            // A detached part can still be parked or returned to its socket.
            if matches!(grip.source, Source::Existing(_)) {
                let (x, y) = camera.socket(0.);
                let hot = (g.mx - x).hypot(g.my - y) < 64.;
                marker(g, x, y, MINT, hot);
                if !hot {
                    return empty_space(
                        g,
                        if g.pointer.touch() {
                            "Drop on the green socket to restart the stack"
                        } else {
                            "Click the green socket to restart the stack"
                        },
                    );
                }
            }
            First
        } else if let Some(socket) = selected {
            if !socket.compatible {
                socket.highlight(g, false);
                return Err("Incompatible stack nodes".into());
            }
            socket.placement
        } else if let Some((_, point)) = surface {
            point
        } else {
            return empty_space(
                g,
                match (axial, radial) {
                    (true, true) => "Aim at a node or hull wall",
                    (false, true) if p.rail() => "Aim at a hull wall",
                    (false, true) => "Aim at a hull wall or blue rail",
                    _ if p.inline() && g.pointer.touch() => "Drop on a free node",
                    _ if p.inline() && !ctrl => "Aim at a free node or hold Ctrl to insert",
                    _ => "Aim at a compatible node",
                },
            );
        };
        // Coarse turns change a mount's azimuth. Keep the socket under
        // the pointer and turn the part within its attachment frame instead.
        let (turns, tilt) = if target == First {
            (grip.turns, grip.tilt)
        } else {
            (0, grip.placement_rotation())
        };
        let check = |t| craft.preview_group(source, t, ctrl, turns, tilt);
        let mut adjusted = false;
        let preview = match check(target) {
            Err(e @ PlacementError::Overlap(_)) => {
                adjusted = true;
                guide::nearby(target, cursor, camera, grip, |t| check(t).ok()).ok_or(e)
            }
            other => other,
        };
        if let Some(socket) = selected {
            socket.highlight(g, preview.is_ok());
        }
        let (next, index, held) = preview?;
        let report = next.check();
        let mut view = grip.lifted.view;
        match target {
            First => {
                let point = camera.bay_point(g.mx, g.my, view.focus);
                view.tip = point - floating::vec3(report.instances()[index].center());
            }
            Node {
                index: 0,
                top: true,
            } => {
                // Keep the original stack still when a graft extends the nose.
                let added = next.stack_len() - craft.stack_len();
                view.tip.y += f64::from(report.instances()[added].depth);
            }
            _ => {}
        }
        let kind = match target {
            First => "Root",
            Rail(_) => "Rail",
            UnderRing(_) => "Retrofit",
            Skin { .. } => "Face",
            Surface { .. } => "Surface",
            Mirror { .. } => "Mirror",
            Node { index, top } if ctrl && !craft.can_node(source, index, top, false) => "Insert",
            Node { top: true, .. } => "Bottom to top",
            Node { top: false, .. } => "Top to bottom",
        };
        let kind = if adjusted { "Fit" } else { kind };
        Ok((
            Candidate {
                held,
                craft: next,
                index,
                report,
                view,
            },
            kind,
        ))
    }
}

impl Candidate {
    // Draw the dark readout after the projected edges and all sockets.
    // At close zoom even a single tank can fill the entire bay.
    pub(super) fn placement_readout(&self, g: &mut Canvas, work: Rect, kind: &str) {
        let index = self.index;
        let copies = self.craft.copies(index);
        let angle = self.craft.degrees(index);
        let [x, yaw, z] = self.craft.pose(index).unwrap().rotation;
        let y = work.y + 87.;
        g.rounded(rect(work.cx() - 208., y - 13., 416., 26.), 6., 0x0b2023ee);
        g.center(
            work.cx(),
            y - 8.,
            13.,
            MINT,
            MONO,
            format_args!("{kind} {copies}x  {angle} deg  XYZ {x} / {yaw} / {z}"),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::craft::RAIL_DEPTH;

    #[test]
    fn auto_reaches_the_open_cargo_floor_without_a_phantom_copy() {
        use crate::platform::{Frame, test_input};
        for part in [Part::CargoBay, Part::ServiceBay] {
            let mut c = Craft::empty();
            c.insert(part, 0).unwrap();
            let mut config = c.config(0).unwrap();
            config.deployed = true;
            c.set_config(0, config).unwrap();
            let mut e = Editor::with_design(c, "Hold", false);
            e.capture_placement("Sun tile", 2).unwrap();
            let mut i = test_input();
            let bay = rect(0., TOP, i.width, i.height - TOP - FOOT);
            let camera = e.view.camera(bay, &e.orbit);
            let floor = e.report.instances()[0]
                .bay_plates()
                .find(|p| p.floor)
                .unwrap();
            let face = floor.center[2] + 0.5 * floor.size[2];
            (i.mx, i.my) = camera.project(0., -floor.center[1], face);
            let mut frame = Frame::default();
            let (edit, label) = e
                .placement_target(
                    &mut Canvas::new(&mut frame, &i),
                    bay,
                    &camera,
                    e.grip.as_ref().unwrap(),
                )
                .unwrap();
            assert_eq!(label, "Face");
            assert_eq!(edit.craft.count(), 2);
            // The rail on the floor stands proud of the plate. Allow for
            // the raised mesh and the millimetre socket grid.
            let seat = edit.report.instances()[1].wall_seat();
            assert!((face - 0.001..=face + 0.2 * floor.size[2] + 0.001).contains(&seat[2]));
        }
    }

    #[test]
    fn option_bypasses_endpoints_in_both_assembly_rooms() {
        use crate::platform::{ALT, Frame, Input, test_input};
        for horizontal in [false, true] {
            let c = Craft::decode("KSP7 0 Ba").unwrap();
            let mut e = Editor::with_design(c.clone(), "Seat", horizontal);
            e.tools.copies = 1;
            let (loose, id) = c.loose_part(Part::Battery).unwrap();
            let grip = Grip::new(Source::New(Part::Battery), loose, id, e.view);
            let mut input = test_input();
            let bay = rect(0., TOP, input.width, input.height - TOP - FOOT);
            let camera = e.view.camera(bay, &e.orbit);
            let (x, y) = camera.socket(0.);
            let (cx, cy) = camera.socket(0.8);
            let toward = (cx - x).hypot(cy - y);
            input = Input {
                mx: x + (cx - x) * 8. / toward,
                my: y + (cy - y) * 8. / toward,
                ..input
            };
            let mut frame = Frame::default();
            let mut attempt = |i: &Input| {
                e.placement_target(&mut Canvas::new(&mut frame, i), bay, &camera, &grip)
                    .unwrap()
                    .0
                    .craft
            };
            let snapped = attempt(&input);
            assert_eq!(snapped.stack_len(), 2);
            input.keys[ALT] = 1;
            let free = attempt(&input);
            assert_eq!(free.stack_len(), 1);
            assert_eq!(free.logical_len(), 2);
            assert_eq!(Craft::decode(&free.encode()).unwrap(), free);
            input.pressed = true;
            // Pressing Option after the click cannot turn it into a face drop.
            assert_eq!(attempt(&input), snapped);
            input.keys[ALT] = 0;
            input.hits[crate::platform::OPTION_CLICK] = 1;
            assert_eq!(attempt(&input), free);
        }
    }

    #[test]
    fn wall_hit_follows_the_transformed_capsule_taper() {
        let mut craft = Craft::decode("KSP7 0 Aa").unwrap();
        let pose = astral_explorers::craft::Pose {
            offset: [120, 35, -70],
            rotation: [-8, 5, 18],
        };
        craft.set_pose(0, pose).unwrap();
        let report = craft.check();
        let camera = BayView::assembly(report.size)
            .camera(rect(0., 64., 1440., 790.), &spatial::Orbit::bay());
        let host = report.instances()[0];
        let tools = Tools {
            snap: false,
            ..Tools::default()
        };
        // Known points on three different strips of the authored Aster shell.
        for (depth, radius, degrees, offset) in [
            (0.51, 0.318_848, 37, -29),
            (0.80, 0.431_211, 322, 0),
            (1.16, 0.556_826, 23, 36),
        ] {
            let (s, c) = f32::from(degrees).to_radians().sin_cos();
            let point = host.point([s * radius, -depth, c * radius]);
            let (rank, target) = wall(&camera, project(&camera, point), host, tools).unwrap();
            assert_eq!(rank.0, 0.);
            assert_eq!(
                target,
                Placement::Surface {
                    host: 0,
                    degrees,
                    offset,
                    copies: 2,
                }
            );
        }
    }

    #[test]
    fn wall_margin_starts_at_the_tapered_silhouette() {
        let report = Craft::decode("KSP7 0 Aa").unwrap().check();
        let mut orbit = spatial::Orbit::bay();
        orbit.elevation = 0.;
        orbit.zoom = 1.5;
        let camera = BayView::assembly(report.size).camera(rect(0., 64., 1440., 790.), &orbit);
        let host = report.instances()[0];
        let (x, y) = project(&camera, host.point([0.318_848, -0.51, 0.]));
        let pick = |dx| wall(&camera, (x + dx, y), host, Tools::default());
        let (exact, _) = pick(-5.).unwrap();
        let (near, _) = pick(12.).unwrap();
        assert_eq!(exact.0, 0.);
        assert!(exact < near);
        // Still inside the bounding cylinder, but outside the 15 px margin.
        assert!(pick(18.).is_none());
    }

    #[test]
    #[ignore = "requires a locally converted ASTRAL_KSP_PARTS catalogue"]
    fn installed_chute_picks_and_seats_on_a_pod_and_both_halves_of_a_sphere() {
        // Project independent measurements of the Mk1 and Stayputnik.
        // The Mk2-R plate should touch the wall and face along its normal.
        let chute = Part::from_code(23004).unwrap();
        for (code, offset, radius, up) in [
            (44322, 0, 0.47, 0.29),
            (37771, -22, 0.39, 0.47),
            (37771, 22, 0.38, -0.51),
        ] {
            let host = Part::from_code(code).unwrap();
            let mut craft = Craft::empty();
            craft.insert(host, 0).unwrap();
            let report = craft.check();
            let mut orbit = spatial::Orbit::bay();
            orbit.elevation = 0.;
            let camera = BayView::assembly(report.size).camera(rect(0., 64., 1440., 790.), &orbit);
            let y = -0.5 * host.spec().height - f32::from(offset) * 0.01;
            let cursor = project(&camera, [0., y, radius]);
            let tools = Tools {
                snap: false,
                ..Tools::default()
            };
            let ((miss, _), target) = wall(&camera, cursor, report.instances()[0], tools).unwrap();
            assert_eq!(miss, 0.);
            assert_eq!(
                target,
                Placement::Surface {
                    host: 0,
                    degrees: 0,
                    offset,
                    copies: 2
                }
            );
            let (preview, _) = craft
                .preview_placement(Source::New(chute), target, false, 0, [0; 3])
                .unwrap();
            let report = preview.check();
            let mounted = report.instances()[1];
            let [_, back_y, back_z] = mounted.point([
                0.,
                -chute.spec().height * 0.5,
                -chute.spec().mount_depth * 0.5,
            ]);
            assert!((back_y - y).abs() < 1e-5 && (back_z - radius).abs() < 0.01);
            assert!((mounted.direction([0., 0., 1.])[1] - up).abs() < 0.055);
        }
    }

    #[test]
    fn skewed_spar_wall_hit_and_rail_use_the_same_section() {
        let mut craft = Craft::empty();
        let p = Part::SparFuselage;
        craft.insert(p, 0).unwrap();
        let mut cfg = craft.config(0).unwrap();
        let mut tank = cfg.tank_shape(p).unwrap();
        tank.skew_cm = [115, -45];
        cfg.tank = Some(tank);
        craft.set_config(0, cfg).unwrap();
        let report = craft.check();
        let camera = BayView::assembly(report.size)
            .camera(rect(0., 64., 1440., 790.), &spatial::Orbit::bay());
        let host = report.instances()[0];
        let hit = host.point([0., -host.height() * 0.5 - 0.63, host.width() * 0.5]);
        let tools = Tools {
            snap: false,
            copies: 1,
            ..Tools::default()
        };
        let (_, target) = wall(&camera, project(&camera, hit), host, tools).unwrap();
        assert_eq!(
            target,
            Placement::Surface {
                host: 0,
                degrees: 0,
                offset: 63,
                copies: 1
            }
        );
        let (craft, _) = craft
            .placed(Source::New(Part::Radial), target, false)
            .unwrap();
        let rail = craft.check().instances()[1];
        let socket = rail.point([0., -0.8, -RAIL_DEPTH * 0.5]);
        assert!(socket.iter().zip(hit).all(|(a, b)| (a - b).abs() < 1e-5));
    }

    #[test]
    fn wall_hit_is_local_to_the_translated_and_rotated_tank() {
        let mut craft = Craft::decode("KSP7 0 Fb").unwrap();
        let pose = astral_explorers::craft::Pose {
            offset: [120, 35, -70],
            rotation: [-8, 5, 18],
        };
        craft.set_pose(0, pose).unwrap();
        let report = craft.check();
        let camera = BayView::assembly(report.size)
            .camera(rect(0., 64., 1440., 790.), &spatial::Orbit::bay());
        let host = report.instances()[0];
        let spec = host.part.spec();
        let hit = host.point([0., -0.5 * spec.height - 0.63, 0.5 * spec.width]);
        let cursor = project(&camera, hit);
        let tools = Tools {
            snap: false,
            ..Tools::default()
        };
        let (_, target) = wall(&camera, cursor, host, tools).unwrap();
        assert_eq!(
            target,
            Placement::Surface {
                host: 0,
                degrees: 0,
                offset: 63,
                copies: 2
            }
        );
        let (craft, _) = craft
            .placed(Source::New(Part::Radial), target, false)
            .unwrap();
        let rail = craft.check().instances()[1];
        let socket = rail.point([0., -0.8, -RAIL_DEPTH * 0.5]);
        assert!(socket.iter().zip(hit).all(|(a, b)| (a - b).abs() < 1e-5));
    }
}
