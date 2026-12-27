//! Keep the walking surface, skinned suit and helmet in one camera-relative frame.
//! Build the rig once per mesh generation and draw the glass last.
use super::*;
use astral_explorers::craft::Spec;
use flight::astronaut::{Expression, Motion, Pace};
use std::ops::Range;
use vehicle::yaktoron::{Gait, Joint, Look, Support};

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
    fn attached(self, joint: Joint) -> Self {
        Self {
            origin: self.at(joint.origin).origin,
            x: self.direction(joint.x),
            y: self.direction(joint.y),
            z: self.direction(joint.z),
        }
    }
}

fn retain_rig(model: &mut Model, inset: impl FnOnce() -> f32) {
    model.rig.get_or_insert_with(|| {
        model.revision += 1;
        vehicle::yaktoron::build(&mut model.mesh, inset(), model.friendship_window)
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
        origin: Vec3::new(0., -1.047, -2.53),
        x: Vec3::X.rotated(Vec3::Y, yaw),
        y: Vec3::Y,
        z: Vec3::Z.rotated(Vec3::Y, yaw),
    };
    character(
        &mut g.f.portrait_draws,
        None,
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
    if outside.is_none() && !pod.pod() && !model.friendship_window {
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
    let crown = sill.at(pos(
        0.,
        f64::from(pod.spec().height * 0.84),
        -f64::from(pod.spec().width * 0.5 - inset) - hatch.stand_off,
    ));
    let cabin = crown.scaled(sx, sy, sx);
    let scale = f64::from(vehicle::cabin_scale(fold, pod.spec().crush_depth));
    let shoulder = f64::from(Spec::POD_TEMPLATE[14][0]);
    let window = if model.friendship_window {
        crown.draw(draws, &rig.surround);
        crown
    } else {
        cabin
            .at(pos(0., -shoulder * (1. - scale), 0.))
            .scaled(1., scale, 1.)
    };
    if outside.is_none() && sill.origin.len() > 450. {
        window.draw(draws, &rig.pane);
        return;
    }
    // Lower the seat with the header. Keep the pilot and EVA rig at
    // their usual proportions even when the opening has shortened.
    let drop = (shoulder - 1.31) * (1. - scale);
    let mut stance = if model.friendship_window {
        crown.at(pos(0., -1.994, 0.216)).scaled(0.86, 0.86, 0.86)
    } else {
        cabin.at(pos(0., -2.835 - drop, 0.395))
    };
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
        stance = if eva.motion == Motion::Climbing || eva.on_rail() {
            // Climbing clips are authored on a horizontal contact plane,
            // moving along +Z. Turn that plane onto the ladder. Centre the
            // pads on the near face of its rails, above the boot reference.
            Frame {
                origin: offset(eva.feet + eva.facing * 0.225 + ship.direction() * 0.43),
                x: local(ship.right()),
                y: local(eva.facing * -1.),
                z: local(ship.direction()),
            }
        } else {
            Frame {
                origin: offset(eva.feet),
                x: local(ship.right()),
                y: local(ship.direction()),
                z: local(eva.facing),
            }
        };
    }
    character(draws, Some(&mut model.flex), rig, stance, f);
    if outside.is_none() {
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

fn locomotion(f: &Flight) -> (Gait, f64) {
    if let Some(eva) = f.eva() {
        let phase = eva.stride / std::f64::consts::TAU;
        match eva.motion {
            Motion::Climbing | Motion::Gripping => return (Gait::Climb, phase),
            Motion::Walking | Motion::AccessArm if eva.moving => {
                let gait = match eva.pace {
                    Pace::Walk => Gait::Walk,
                    Pace::Trot => Gait::Trot,
                    Pace::Gallop => Gait::Gallop,
                };
                return (gait, phase);
            }
            _ => {}
        }
    }
    (Gait::Idle, f.time.rem_euclid(4.) / 4.)
}

fn character(
    draws: &mut Vec<DebrisDraw>,
    flex: Option<&mut Vec<[f32; 8]>>,
    rig: &vehicle::yaktoron::Rig,
    stance: Frame,
    f: &Flight,
) {
    let (gait, phase) = locomotion(f);
    let face = f.pilot_face();
    let [gx, gy] = face.gaze;
    let (eyes, mouth) = match face.expression {
        Expression::Calm => {
            let look = vehicle::yaktoron::relaxed(f.time.rem_euclid(16.).min(8.));
            (look, look)
        }
        Expression::Focus | Expression::Strain => (Look::Focused, Look::Focused),
        Expression::Blackout => (Look::Blink, Look::Focused),
        Expression::Alarm => (Look::Curious, Look::Curious),
        Expression::Joy => {
            let eyes = match gait {
                Gait::Trot | Gait::Climb => Look::Curious,
                Gait::Gallop => Look::Focused,
                _ => Look::Mischief,
            };
            (eyes, Look::Mischief)
        }
    };
    let eyes = if face.blink { Look::Blink } else { eyes };
    let load = (f.load_g * 0.04).clamp(0., 0.56);
    let turn = Vec3::new(
        -0.105 * gy + 0.16 * load,
        gx * 0.17,
        if eyes == Look::Curious { 0.06 } else { 0. },
    );
    let support = match f.eva() {
        Some(eva) if eva.motion == Motion::Climbing || eva.on_rail() => Support::Rail,
        Some(eva) if matches!(eva.motion, Motion::Falling | Motion::Jetpack) => Support::Free,
        _ => Support::Plane,
    };
    let pose = vehicle::yaktoron::animate(gait, phase, support, turn, load, flex);
    let costume = &rig.suit;
    stance.draw(draws, &costume.body);
    let body = draws.last_mut().unwrap();
    body.flex_start = pose.members.start;
    body.flex_count = pose.members.len() as u32;

    let pack = stance.attached(pose.chest);
    if f.eva().is_some() {
        pack.draw(draws, &rig.pack);
    }
    let head = stance.attached(pose.head);
    head.draw(draws, &costume.helmet);
    head.draw(draws, &costume.eyes[eyes as usize]);
    head.draw(draws, &costume.mouth[mouth as usize]);
    let antennae = pose.antennae.map(|joint| stance.attached(joint));
    for (stem, span) in antennae.into_iter().zip(&costume.antenna) {
        stem.draw(draws, span);
    }
    if let Some(eva) = f.eva().filter(|eva| {
        matches!(eva.motion, Motion::Jetpack | Motion::Falling) && eva.thrust.len() > 0.01
    }) && let Some(suit) = f.suit()
    {
        let thrust = Vec3::new(
            eva.thrust.dot(suit.right()),
            eva.thrust.dot(suit.direction()),
            eva.thrust.dot(eva.facing),
        );
        pack_jets(draws, &rig.jet, pack, thrust);
    }
    for (stem, span) in antennae.into_iter().zip(&costume.cover) {
        stem.draw(draws, span);
    }
    head.draw(draws, &costume.visor);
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
        assert!(has(&frame.portrait_draws, &rig.suit.body));
        assert!(!has(&frame.portrait_draws, &rig.pack));
        assert!(has(
            &frame.portrait_draws,
            &rig.suit.eyes[Look::Rest as usize]
        ));
        assert!(has(
            &frame.portrait_draws,
            &rig.suit.mouth[Look::Rest as usize]
        ));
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
        assert!(has(
            &frame.portrait_draws,
            &rig.suit.eyes[Look::Blink as usize]
        ));
        assert!(has(
            &frame.portrait_draws,
            &rig.suit.mouth[Look::Focused as usize]
        ));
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
                    assert!(exit.x < -0.28);
                } else if direction.y < -0.9 {
                    assert!(exit.y < -0.02);
                } else {
                    assert!(direction.z > 0.9 && exit.z > -0.14);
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
