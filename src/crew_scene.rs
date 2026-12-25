//! Rigid draws use the same camera-relative transform as a released hull.
//! Build the rig once per mesh generation and draw the glass last.
use super::*;
use astral_explorers::craft::Spec;
use flight::astronaut::{Expression, Motion};
use std::ops::Range;

#[derive(Clone, Copy)]
struct Frame {
    origin: Vec3,
    x: Vec3,
    y: Vec3,
    z: Vec3,
}

impl Frame {
    fn direction(self, v: Vec3) -> Vec3 {
        self.x * v.x + self.y * v.y + self.z * v.z
    }

    fn at(self, v: Vec3) -> Self {
        Self {
            origin: self.origin + self.x * v.x + self.y * v.y + self.z * v.z,
            ..self
        }
    }
    fn scaled(self, x: f64, y: f64, z: f64) -> Self {
        Self {
            x: self.x * x,
            y: self.y * y,
            z: self.z * z,
            ..self
        }
    }
    fn draw(self, draws: &mut Vec<DebrisDraw>, span: &Range<u32>) {
        let mut pose = [0.; 12];
        for (i, v) in [self.origin, self.x, self.y, self.z]
            .into_iter()
            .enumerate()
        {
            put(&mut pose, i * 3, v);
        }
        draws.push(DebrisDraw {
            first: span.start,
            count: span.end - span.start,
            pose,
            flex_start: 0,
            flex_count: 0,
        });
    }
    fn segment(self, a: Vec3, b: Vec3, radius: f64) -> Self {
        let y = b - a;
        let x = y
            .cross(if y.z.abs() < 0.9 * y.len() {
                Vec3::Z
            } else {
                Vec3::X
            })
            .normalized();
        let z = x.cross(y).normalized();
        Self {
            origin: self.at(a).origin,
            x: self.direction(x) * radius,
            y: self.direction(y),
            z: self.direction(z) * radius,
        }
    }
}

fn retain_rig(model: &mut Model, inset: impl FnOnce() -> f32) {
    model.rig.get_or_insert_with(|| {
        model.revision += 1;
        vehicle::yaktoron::build(&mut model.mesh, inset())
    });
}

pub(super) fn portrait(g: &mut Canvas, bounds: Rect, f: &Flight) {
    let points = [bounds.x, bounds.y, bounds.w, bounds.h].map(|v| v * g.scale);
    if points[0] < 0.
        || points[1] < 0.
        || points[0] + points[2] > g.i.width
        || points[1] + points[3] > g.i.height
    {
        return;
    }

    let model = &mut g.f.model;
    retain_rig(model, || {
        f.hatch()
            .and_then(|hatch| f.part_crush().get(hatch.slot))
            .copied()
            .unwrap_or_default()
            .radial()
    });
    let yaw = -0.13 + 0.045 * (f.time * 1.9).sin();
    let stance = Frame {
        origin: Vec3::new(0., -1.088, -2.48),
        x: Vec3::X.rotated(Vec3::Y, yaw),
        y: Vec3::Y,
        z: Vec3::Z.rotated(Vec3::Y, yaw),
    };
    character(
        &mut g.f.portrait_draws,
        model.rig.as_ref().unwrap(),
        stance,
        f,
    );
    g.f.portrait = Some(astral_explorers::render::Portrait {
        bounds: points,
        before: g.f.vertices.len() as u32,
    });
}

pub(super) fn draw(model: &mut Model, cam: &Camera, f: &Flight) {
    let Some(hatch) = f.hatch() else { return };
    let pod = f.display_group().instances[hatch.slot].part;
    let up = f.up();
    let east = f.east();
    let south = east.cross(up);
    let local = |v: Vec3| Vec3::new(v.dot(east), v.dot(up), v.dot(south));
    let offset = |world| local(world - f.pos) - cam.eye;
    let sill = Frame {
        origin: offset(hatch.sill),
        x: local(hatch.right),
        y: local(hatch.up),
        z: local(hatch.out),
    };
    let outside = f.eva();
    if outside.is_none() && !pod.pod() {
        return;
    }
    let fold = f.part_crush().get(hatch.slot).copied().unwrap_or_default();
    let inset = fold.radial();
    retain_rig(model, || inset);
    let rig = model.rig.as_ref().unwrap();
    let draws = &mut model.draws;
    let pos = Vec3::new;
    // The window and seated pilot share the pod template. The exterior
    // suit and ladder keep their own dimensions when the hatch extends.
    let sx = f64::from(Spec::POD_SCALE);
    let sy = f64::from(Spec::POD_HEIGHT_SCALE);
    let cabin = sill
        .at(pos(
            0.,
            f64::from(pod.spec().height * 0.84),
            -f64::from(pod.spec().width * 0.5 - inset) - hatch.stand_off,
        ))
        .scaled(sx, sy, sx);
    let scale = f64::from(vehicle::cabin_scale(fold, pod.spec().crush_depth));
    let shoulder = f64::from(Spec::POD_TEMPLATE[14][0]);
    let window = cabin
        .at(pos(0., -shoulder * (1. - scale), 0.))
        .scaled(1., scale, 1.);
    if outside.is_none() && sill.origin.len() > 450. {
        window.draw(draws, &rig.pane);
        return;
    }
    // Lower the seat with the header. Keep the pilot and EVA rig at
    // their usual proportions even when the opening has shortened.
    let drop = (shoulder - 1.31) * (1. - scale);
    let mut stance = cabin.at(pos(0., -2.835 - drop, 0.395));
    if let Some(eva) = outside {
        let ship = f.suit().unwrap();
        let (side, out) = hatch.surface_axes(up);
        let rail = Frame {
            origin: sill.origin,
            x: local(side),
            y: Vec3::Y,
            z: local(out),
        };
        let access = if matches!(f.status, Status::Pad | Status::Landed) {
            rail
        } else {
            sill
        };
        access.draw(draws, &rig.rail);
        access
            .scaled(1., 1., hatch.stand_off + 0.125)
            .draw(draws, &rig.step);
        if f.status == Status::Pad {
            rail.draw(draws, &rig.bridge);
            let height = (f.ladder_length(hatch) - 0.17).max(0.);
            let sections = (height / 1.6).ceil().clamp(1., 128.) as usize;
            let step = height / sections as f64;
            for i in 0..sections {
                rail.at(pos(0., -0.17 - step * i as f64, 0.))
                    .scaled(1., step, 1.)
                    .draw(draws, &rig.tower);
            }
        }
        if matches!(f.status, Status::Pad | Status::Landed) {
            let length = f.ladder_length(hatch);
            let count = length.ceil().clamp(1., 128.) as usize;
            let h = length / count as f64;
            for i in 0..count {
                rail.at(pos(0., -h * i as f64, 0.))
                    .scaled(1., h, 1.)
                    .draw(draws, &rig.ladder);
            }
        }
        stance = Frame {
            origin: offset(eva.feet),
            x: local(ship.right()),
            y: local(ship.direction()),
            z: local(eva.facing),
        };
    }
    character(draws, rig, stance, f);
    if outside.is_none() && pod.pod() {
        window.draw(draws, &rig.pane);
    }
}

fn pack_jets(draws: &mut Vec<DebrisDraw>, jet: &Range<u32>, torso: Frame, thrust: Vec3) {
    let vector = |[x, y, z]: [f32; 3]| Vec3::new(x.into(), y.into(), z.into());
    for side in [-1., 1.] {
        for (exit, axis) in vehicle::yaktoron::pack_nozzles(side) {
            let axis = vector(axis);
            let strength = -axis.dot(thrust);
            if strength > 0.01 {
                let x = if axis.x == 0. { Vec3::X } else { Vec3::Y };
                let length = (strength * 0.5).min(1.).sqrt();
                Frame {
                    origin: torso.at(vector(exit)).origin,
                    x: torso.direction(x),
                    y: torso.direction(axis) * length,
                    z: torso.direction(x.cross(axis)),
                }
                .draw(draws, jet);
            }
        }
    }
}

fn character(draws: &mut Vec<DebrisDraw>, rig: &vehicle::yaktoron::Rig, stance: Frame, f: &Flight) {
    let pos = Vec3::new;
    let outside = f.eva();
    let motion = outside.map(|e| e.motion);
    let phase = outside.filter(|e| e.moving).map_or(0., |e| e.stride);
    let walking = outside.is_some_and(|e| e.moving)
        && matches!(motion, Some(Motion::Walking | Motion::AccessArm));
    let climbing = matches!(motion, Some(Motion::Climbing | Motion::Gripping));
    let flying = motion == Some(Motion::Jetpack);
    let bob = if walking {
        phase.sin().abs() * 0.029
    } else {
        0.
    };
    let torso = stance.at(pos(0., bob, 0.));
    torso.draw(draws, &rig.body);
    if outside.is_some() {
        torso.draw(draws, &rig.pack);
    }
    for side in [-1., 1.] {
        let swing = phase.sin() * side;
        let lift = (phase.cos() * side).max(0.);
        let boot = if climbing {
            pos(0.135 * side, 0.09 + 0.115 * swing, 0.127)
        } else if walking {
            pos(0.126 * side, 0.1 * lift, 0.18 * swing)
        } else {
            pos(0.124 * side, 0., if flying { 0.08 * side } else { 0. })
        };
        stance.at(boot).draw(draws, &rig.boot);
        for lower in [false, true] {
            let shoulder = pos(0.194 * side, if lower { 0.424 } else { 0.628 }, 0.);
            let sign = if lower { 1. } else { -1. };
            let wrist = if climbing {
                pos(
                    0.315 * side,
                    if lower { 0.43 } else { 0.86 } + sign * 0.135 * swing,
                    0.254,
                )
            } else if outside.is_none() {
                pos(0.27 * side, if lower { 0.37 } else { 0.61 }, 0.3)
            } else if flying {
                pos(
                    (if lower { 0.441 } else { 0.588 }) * side,
                    if lower { 0.194 } else { 0.81 },
                    0.18,
                )
            } else if lower {
                // The weight-bearing palms plant opposite the advancing boot.
                pos(
                    0.332 * side,
                    0.108 - bob
                        + if walking {
                            0.116 * (-phase.cos() * side).max(0.)
                        } else {
                            0.
                        },
                    0.12 - 0.211 * swing,
                )
            } else {
                pos(0.446 * side, 0.497, 0.191 + 0.113 * swing)
            };
            let elbow = (shoulder + wrist) * 0.5 + pos(0.092 * side, 0.017, -0.093);
            let radius = if lower { 0.093 } else { 0.067 };
            torso
                .segment(shoulder, elbow, radius)
                .draw(draws, &rig.sleeve);
            torso
                .segment(elbow, wrist, radius * 0.92)
                .draw(draws, &rig.sleeve);
            let scale = if lower { 1.05 } else { 0.81 };
            let hand = if lower { &rig.knuckle } else { &rig.glove };
            let mut grasp = torso.at(wrist);
            if (flying && !lower) || climbing {
                grasp.x = grasp.x.rotated(grasp.z, side * 1.72);
                grasp.y = grasp.y.rotated(grasp.z, side * 1.72);
            }
            grasp.scaled(scale * side, scale, scale).draw(draws, hand);
        }
    }
    let face = f.pilot_face();
    let [gx, gy] = face.gaze;
    let mut head = torso.at(pos(0., 1.015, 0.022));
    let angle = gx * 0.17
        + if outside.is_some_and(|e| e.motion == Motion::AccessArm) {
            if walking { -0.14 } else { -0.68 }
        } else {
            0.
        };
    head.x = head.x.rotated(head.y.normalized(), angle);
    head.z = head.z.rotated(head.y.normalized(), angle);
    head.draw(draws, &rig.helmet);
    for side in [-1., 1.] {
        let mut stem = head.at(pos(side * 0.155, 0.276, 0.117));
        let tilt =
            -side * (if walking { phase.cos() * 0.17 } else { 0. } + (f.load_g * 0.04).min(0.56));
        stem.x = stem.x.rotated(head.z.normalized(), tilt);
        stem.y = stem.y.rotated(head.z.normalized(), tilt);
        stem.scaled(side, 1., 1.).draw(draws, &rig.antenna);
    }
    if face.blink {
        head.draw(draws, &rig.closed);
    } else {
        head.draw(draws, &rig.eyes);
        head.at(pos(gx * 0.009, gy * 0.008, 0.))
            .draw(draws, &rig.pupils);
    }
    let lip = head.at(pos(0., -0.151, 0.345));
    use Expression::*;
    match face.expression {
        Calm => lip.draw(draws, &rig.smile),
        Blackout | Focus => lip.scaled(0.67, -0.32, 1.).draw(draws, &rig.smile),
        Strain => lip.draw(draws, &rig.grit),
        Alarm => lip.draw(draws, &rig.gasp),
        Joy => lip.draw(draws, &rig.mouth),
    }
    head.draw(draws, &rig.visor);
    if let Some(eva) = outside.filter(|eva| flying && eva.thrust.len() > 0.01)
        && let Some(suit) = f.suit()
    {
        pack_jets(
            draws,
            &rig.jet,
            torso,
            Vec3::new(
                eva.thrust.dot(suit.right()),
                eva.thrust.dot(suit.direction()),
                eva.thrust.dot(eva.facing),
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{draw::rect, platform, ui_scale::UiScale};
    use astral_explorers::{
        pilot::{Command, Run},
        recording::Start,
    };

    #[test]
    fn pilot_portrait_reuses_the_rig_and_updates_live_face_and_suit_poses() {
        let mut run = Run::new(Flight::try_new(&Craft::default()).unwrap());
        let mut frame = platform::Frame::default();
        let input = platform::test_input();
        let bounds = rect(9., 8., 90., 79.);
        let mut g = Canvas::scaled(&mut frame, &input, UiScale::MAX);
        portrait(&mut g, bounds, &run.sim);
        let revision = frame.model.revision;
        let rig = frame.model.rig.as_ref().unwrap();
        let has = |draws: &[DebrisDraw], span: &Range<u32>| {
            draws
                .iter()
                .any(|d| d.first == span.start && d.count == span.end - span.start)
        };
        assert!(has(&frame.portrait_draws, &rig.body));
        assert!(!has(&frame.portrait_draws, &rig.pack));
        assert!(has(&frame.portrait_draws, &rig.eyes));
        assert!(has(&frame.portrait_draws, &rig.smile));
        let seated = frame.portrait_draws.clone();

        run.sim.time = 4.6;
        run.sim.load_g = 4.5;
        let mut g = Canvas::scaled(&mut frame, &input, UiScale::MIN);
        assert!(g.f.portrait_draws.is_empty());
        g.fill(bounds, 0xffffffff);
        portrait(&mut g, bounds, &run.sim);
        let tile = frame.portrait.unwrap();
        assert_eq!(tile.before, 6);
        assert_eq!(
            tile.bounds,
            [9., 8., 90., 79.].map(|v| v * UiScale::MIN.factor())
        );
        let rig = frame.model.rig.as_ref().unwrap();
        assert!(has(&frame.portrait_draws, &rig.closed));
        assert!(has(&frame.portrait_draws, &rig.grit));
        assert_eq!(frame.model.revision, revision);

        run.sim.time = 0.;
        run.sim.load_g = 0.;
        run.command(Command::Eva);
        assert!(run.sim.eva().is_some());
        let mut g = Canvas::scaled(&mut frame, &input, UiScale::MAX);
        portrait(&mut g, bounds, &run.sim);
        let rig = frame.model.rig.as_ref().unwrap();
        assert!(has(&frame.portrait_draws, &rig.pack));
        assert!(!has(&frame.portrait_draws, &rig.jet));
        assert_ne!(frame.portrait_draws, seated);
        assert_eq!(frame.model.revision, revision);
    }

    #[test]
    fn eva_pack_plumes_follow_the_powered_outlets_in_both_views() {
        let craft = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut run = Start::Orbit(Body::Earth).run(&craft).unwrap();
        run.command(Command::Eva);

        let count_jets = |draws: &[DebrisDraw], rig: &vehicle::yaktoron::Rig| {
            draws.iter().filter(|d| d.first == rig.jet.start).count()
        };
        let mut frame = platform::Frame::default();
        let input = platform::test_input();
        let bounds = rect(9., 8., 90., 79.);
        let paint = |frame: &mut platform::Frame, sim: &Flight| {
            frame.model.draws.clear();
            let cam = FlightCamera::default().view(
                rect(0., 0., 1340., 850.),
                sim.display_group().size,
                sim,
                0.,
            );
            draw(&mut frame.model, &cam, sim);
            let mut g = Canvas::scaled(frame, &input, UiScale::MAX);
            portrait(&mut g, bounds, sim);
        };

        paint(&mut frame, &run.sim);
        let rig = frame.model.rig.as_ref().unwrap();
        assert_eq!(count_jets(&frame.model.draws, rig), 0);
        assert_eq!(count_jets(&frame.portrait_draws, rig), 0);
        let revision = frame.model.revision;

        run.command(Command::SuitSticks(Vec3::new(1., 1., -1.)));
        run.tick();
        paint(&mut frame, &run.sim);
        let rig = frame.model.rig.as_ref().unwrap();
        for draws in [&frame.model.draws, &frame.portrait_draws] {
            assert_eq!(count_jets(draws, rig), 5);
            let pack = draws.iter().find(|d| d.first == rig.pack.start).unwrap();
            let vector = |pose: [f32; 12], i: usize| {
                Vec3::new(pose[i].into(), pose[i + 1].into(), pose[i + 2].into())
            };
            let project = |v: Vec3| {
                Vec3::new(
                    v.dot(vector(pack.pose, 3)),
                    v.dot(vector(pack.pose, 6)),
                    v.dot(vector(pack.pose, 9)),
                )
            };
            for plume in draws.iter().filter(|d| d.first == rig.jet.start) {
                let direction = project(vector(plume.pose, 6)).normalized();
                let exit = project(vector(plume.pose, 0) - vector(pack.pose, 0));
                if direction.x < -0.9 {
                    assert!(exit.x < -0.4);
                } else if direction.y < -0.9 {
                    assert!(exit.y < 0.38);
                } else {
                    assert!(direction.z > 0.9 && exit.z > -0.27);
                }
            }
        }
        assert_eq!(frame.model.revision, revision);

        run.command(Command::SuitSticks(Vec3::ZERO));
        run.tick();
        paint(&mut frame, &run.sim);
        let rig = frame.model.rig.as_ref().unwrap();
        assert_eq!(count_jets(&frame.model.draws, rig), 0);
        assert_eq!(count_jets(&frame.portrait_draws, rig), 0);
    }
}
