//! Keep the walking surface, skinned suit and helmet in one camera-relative frame.
//! Build the rig once per mesh generation and draw the glass last.
use super::*;
use astral_explorers::craft::{Part, Spec};
use flight::astronaut::{Canopy, Expression, Motion, Pace};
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
    let rig = model.rig.get_or_insert_with(|| {
        model.revision += 1;
        vehicle::yaktoron::build(&mut model.mesh, inset(), model.friendship_window)
    });
    if rig.suit.recolor(&mut model.mesh, model.pilot_skin) {
        model.revision += 1;
    }
}

pub(super) fn portrait(g: &mut Canvas, bounds: Rect, f: &Flight) {
    if f.eva_lost() {
        return;
    }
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

fn draw_harness(
    draws: &mut Vec<DebrisDraw>,
    rig: &vehicle::yaktoron::Rig,
    pack: Frame,
    c: Canopy,
    junctions: [Vec3; 2],
) {
    pack.draw(draws, &rig.harness);
    for (side, junction) in [-1., 1.].into_iter().zip(junctions) {
        let glove = pack.at(vehicle::yaktoron::toggle(side, c)).origin;
        let [x, y, z] = vehicle::yaktoron::pulley(side as f32).map(f64::from);
        let pulley = pack.at(Vec3::new(x, y, z)).origin;
        let along = |origin: Vec3, line: Vec3| {
            let y = line.normalized();
            let x = y.cross(pack.z).normalized();
            Frame {
                origin,
                x,
                y,
                z: x.cross(y),
            }
        };
        let line = pulley - glove;
        let handle = along(glove, line);
        handle.draw(draws, &rig.handle);
        handle
            .scaled(1., line.len(), 1.)
            .draw(draws, &rig.brake_line);
        let strap = junction - pulley;
        along(pulley, strap)
            .scaled(1., strap.len(), 1.)
            .draw(draws, &rig.riser);
    }
}

pub(super) fn draw(model: &mut Model, cam: &Camera, f: &Flight) {
    if f.eva_lost() {
        return;
    }
    let up = f.up();
    let east = f.east();
    let south = east.cross(up);
    let local = |v: Vec3| Vec3::new(v.dot(east), v.dot(up), v.dot(south));
    if !f.pressure_loss()
        && let Some(hatch) = f.hatch()
    {
        draw_cabin(model, cam, f, hatch, local);
    }
    let (Some(eva), Some(ship)) = (f.eva(), f.suit()) else {
        return;
    };
    // Even after destruction of the capsule the suit has a complete pose.
    retain_rig(model, || 0.);
    let rig = model.rig.as_ref().unwrap();
    let offset = |world| local(world - f.pos) - cam.eye;
    let suspended = canopy::personal_length(f) > 0.;
    let stance = if suspended {
        // Hang the suit by the harness, keeping the centre of mass on the
        // simulation trajectory while the opening canopy turns into the wind.
        let [x, y, z] = canopy::personal_axes(f);
        Frame {
            origin: offset(ship.pos - y * flight::astronaut::half_height()),
            x: local(x),
            y: local(y),
            z: local(z),
        }
    } else if eva.motion == Motion::Climbing || eva.on_rail() {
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
    let pack = character(&mut model.draws, Some(&mut model.flex), rig, stance, f);
    if suspended {
        let [x, y, z] = vehicle::yaktoron::YOKE.map(f64::from);
        let anchor = pack.at(Vec3::new(x, y, z)).origin;
        let junctions = canopy::draw_personal(model, f, anchor, [stance.x, stance.y, stance.z]);
        draw_harness(
            &mut model.draws,
            model.rig.as_ref().unwrap(),
            pack,
            eva.canopy,
            junctions,
        );
    }
}

fn draw_cabin(
    model: &mut Model,
    cam: &Camera,
    f: &Flight,
    hatch: flight::astronaut::Hatch,
    local: impl Fn(Vec3) -> Vec3,
) {
    let pod = f.display_group().instances[hatch.slot];
    let sill = Frame {
        origin: local(hatch.sill - f.pos) - cam.eye,
        x: local(hatch.right),
        y: local(hatch.up),
        z: local(hatch.out),
    };
    let outside = f.eva();
    let glazed = pod.part == Part::Capsule || model.friendship_window;
    if outside.is_none() && !glazed {
        return;
    }
    let fold = f.part_crush().get(hatch.slot).copied().unwrap_or_default();
    let inset = fold.radial();
    retain_rig(model, || inset);
    let rig = model.rig.as_ref().unwrap();
    let draws = &mut model.draws;
    let pos = Vec3::new;
    if outside.is_some() {
        let (side, out) = hatch.surface_axes(f.up());
        let rail = Frame {
            origin: sill.origin,
            x: local(side),
            y: Vec3::Y,
            z: local(out),
        };
        let access = if f.status == Status::Pad { rail } else { sill };
        access.draw(draws, &rig.rail);
        access
            .scaled(1., 1., hatch.stand_off + 0.125)
            .draw(draws, &rig.step);
        if f.status == Status::Pad {
            rail.draw(draws, &rig.bridge);
            let length = f.ladder_length(hatch);
            let height = (length - 0.17).max(0.);
            let sections = (height / 1.6).ceil().clamp(1., 128.) as usize;
            let step = height / sections as f64;
            for i in 0..sections {
                rail.at(pos(0., -0.17 - step * i as f64, 0.))
                    .scaled(1., step, 1.)
                    .draw(draws, &rig.tower);
            }
            let count = length.ceil().clamp(1., 128.) as usize;
            let h = length / count as f64;
            for i in 0..count {
                rail.at(pos(0., -h * i as f64, 0.))
                    .scaled(1., h, 1.)
                    .draw(draws, &rig.ladder);
            }
        }
    }
    if !glazed {
        return;
    }

    // Seat and glazing are authored relative to the top of the cabin.
    let [_, y, z] = pod.boarding_hatch().unwrap().threshold;
    let crown = sill.at(pos(
        0.,
        -f64::from(y),
        f64::from(inset - z) - hatch.stand_off,
    ));
    let sx = f64::from(Spec::POD_SCALE);
    let sy = f64::from(Spec::POD_HEIGHT_SCALE);
    let cabin = crown.scaled(sx, sy, sx);
    let scale = f64::from(vehicle::cabin_scale(fold, pod.part.spec().crush_depth));
    let shoulder = f64::from(Spec::POD_TEMPLATE[14][0]);
    let window = if model.friendship_window {
        crown.draw(draws, &rig.surround);
        crown
    } else {
        cabin
            .at(pos(0., -shoulder * (1. - scale), 0.))
            .scaled(1., scale, 1.)
    };
    if outside.is_some() {
        return;
    }
    if sill.origin.len() <= 450. {
        // Lower the seat with the header. Keep the pilot at normal proportions.
        let drop = (shoulder - 1.31) * (1. - scale);
        let stance = if model.friendship_window {
            crown.at(pos(0., -1.994, 0.216)).scaled(0.86, 0.86, 0.86)
        } else {
            cabin.at(pos(0., -2.835 - drop, 0.395))
        };
        character(draws, Some(&mut model.flex), rig, stance, f);
    }
    window.draw(draws, &rig.pane);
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
            Motion::Falling if f.status == Status::Pad => {
                // The launch clock is frozen. A drop from the tower gains
                // one Earth gravity of downward speed per second.
                let seconds = -f.suit().unwrap().vertical_speed() / 9.81;
                return (Gait::Idle, seconds.rem_euclid(4.) / 4.);
            }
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

pub(super) fn tumble(suit: &Flight) -> f64 {
    ((suit.angular_velocity().len() - 2.) / 3.).clamp(0., 1.)
}

fn support(f: &Flight) -> Support {
    match f.eva() {
        Some(eva) if canopy::personal_length(f) > 0. => Support::Harness(eva.canopy),
        Some(eva) if eva.motion == Motion::Climbing || eva.on_rail() => Support::Rail,
        Some(eva) if matches!(eva.motion, Motion::Falling | Motion::Jetpack) => {
            let suit = f.suit().unwrap();
            // Ordinary running jumps and orbital drift keep the steady pose.
            // Measure the suit, even if its parent capsule is tumbling.
            let amount = if f.blacked_out() || f.eva_lost() || eva.thrust != Vec3::ZERO {
                0.
            } else if suit.in_atmosphere() {
                (-suit.vertical_speed() - 6.) / 12.
            } else {
                tumble(suit)
            };
            let a = amount.clamp(0., 1.);
            Support::Free(a * a * (3. - 2. * a))
        }
        _ => Support::Plane,
    }
}

fn character(
    draws: &mut Vec<DebrisDraw>,
    flex: Option<&mut Vec<[f32; 8]>>,
    rig: &vehicle::yaktoron::Rig,
    stance: Frame,
    f: &Flight,
) -> Frame {
    let (gait, phase) = locomotion(f);
    let support = support(f);
    let mut face = f.pilot_face();
    if matches!(support, Support::Free(amount) if amount > 0.15) {
        face.expression = Expression::Alarm;
    }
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
    let load = (f.suit().unwrap_or(f).load_g * 0.04).clamp(0., 0.56);
    let turn = Vec3::new(
        -0.105 * gy + 0.16 * load,
        gx * 0.17,
        if eyes == Look::Curious { 0.06 } else { 0. },
    );
    // Only the world suit uses terrain and hull contacts. The portrait
    // shares its rig but has a fixed camera and shoulder frame.
    let patch = if flex.is_some() && support == Support::Plane {
        f.eva_support()
    } else {
        None
    };
    let probe = |x, z| patch.as_ref()?.sample(x, z);
    let pose = vehicle::yaktoron::animate(
        gait,
        phase,
        support,
        turn,
        load,
        flex,
        patch.as_ref().map(|_| &probe as &_),
    );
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
        let [x, y, z] = if matches!(support, Support::Harness(_)) {
            canopy::personal_axes(f)
        } else {
            [suit.right(), suit.direction(), eva.facing]
        };
        let thrust = Vec3::new(eva.thrust.dot(x), eva.thrust.dot(y), eva.thrust.dot(z));
        pack_jets(draws, &rig.jet, pack, thrust);
    }
    for (stem, span) in antennae.into_iter().zip(&costume.cover) {
        stem.draw(draws, span);
    }
    head.draw(draws, &costume.visor);
    pack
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
    fn climbing_skin_is_identical_across_cameras_and_replay() {
        use astral_explorers::recording::Session;
        let mut session = Session::recorded(
            Craft::decode("KSP7 0 AaBaDa").unwrap(),
            Start::Orbit(Body::Earth),
        )
        .unwrap();
        session.command(Command::Eva);
        session.command(Command::Grip);
        session.command(Command::SuitSticks(Vec3::Z));
        for _ in 0..120 {
            session.tick();
        }
        let tape = session.recording().unwrap();
        let out = std::env::var_os("ASTRAL_EVA_FRAMES").map(std::path::PathBuf::from);
        for tick in [25, 76, 120] {
            let (mut m, _) = crate::Mission::replay_at(tape, tick).unwrap();
            let snapshot = bincode::serialize(&m.run.sim).unwrap();
            m.camera.set_view("free", 2.35).unwrap();
            let mut game = crate::Game {
                screen: crate::Screen::Flight(Box::new(m)),
                ..Default::default()
            };
            let mut input = platform::test_input();
            input.dt = 0.;
            input.width = 1440.;
            input.height = 900.;
            input.right_pressed = true;
            input.right_down = true;
            input.mx = 990.;
            input.my = 470.;
            let rear = platform::test_record(&mut game, &input);
            input.right_pressed = false;
            input.mx = 680.;
            input.my = 336.;
            let side = platform::test_record(&mut game, &input);
            assert_ne!(rear.draws, side.draws);
            assert!(rear.poses.len() >= 48);
            assert_eq!(rear.poses, side.poses);
            assert!(snapshot == bincode::serialize(&game.mission().run.sim).unwrap());
            if let Some(dir) = &out {
                std::fs::write(dir.join(format!("side-{tick}.kfr")), side.encode().unwrap())
                    .unwrap();
            }
        }
    }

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
    fn personal_chute_follows_the_suit_and_reuses_the_wing_mesh() {
        let mut f = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
        f.drop_offshore();
        f.pos = f.up() * (flight::EARTH_RADIUS + 600.);
        f.vel = f.body.surface_velocity(f.pos) - f.up() * 24.;
        let mut run = Run::new(f);
        run.command(Command::Eva);
        run.command(Command::SuitChute);
        let mut model = Model::default();
        let mut revision = None;
        for remote in [false, true] {
            if remote {
                run.command(Command::SuitSticks(Vec3::X));
            }
            for _ in 0..30 {
                run.tick();
            }
            let f = &mut run.sim;
            if remote {
                // A faraway capsule must not move either end of the lines.
                f.pos = f.pos + f.east() * 35_000.;
            }
            assert!(canopy::personal_length(f) > 0.);
            let cam = FlightCamera::default().view(
                rect(0., 0., 1340., 850.),
                f.display_group().size,
                f,
                0.,
            );
            model.draws.clear();
            draw(&mut model, &cam, f);
            let rig = model.rig.as_ref().unwrap();
            let item = |span: &Range<u32>| model.draws.iter().find(|d| d.first == span.start);
            assert!(item(&rig.ladder).is_none());
            let harness = item(&rig.harness).unwrap().pose;
            assert!(model.canopy.is_empty());
            let wing = item(&rig.wing).unwrap();
            assert_eq!(wing.flex_count, 4);
            let chute = wing.pose;
            let risers = model
                .draws
                .iter()
                .filter(|d| d.first == rig.riser.start)
                .collect::<Vec<_>>();
            assert_eq!(risers.len(), 2);
            let controls = f.eva().unwrap().canopy;
            let lines: Vec<_> = model
                .draws
                .iter()
                .filter(|d| d.first == rig.brake_line.start)
                .collect();
            assert_eq!(lines.len(), 2);
            for ((side, line), riser) in [-1., 1.].into_iter().zip(lines).zip(risers) {
                let grip = vehicle::yaktoron::toggle(side, controls);
                let [x, y, z] = vehicle::yaktoron::pulley(side as f32).map(f64::from);
                let pulley = Vec3::new(x, y, z);
                for i in 0..3 {
                    let at = |p: Vec3| {
                        harness[i]
                            + p.x as f32 * harness[i + 3]
                            + p.y as f32 * harness[i + 6]
                            + p.z as f32 * harness[i + 9]
                    };
                    assert!((line.pose[i] - at(grip)).abs() < 1e-5);
                    assert!((line.pose[i] + line.pose[i + 6] - at(pulley)).abs() < 1e-5);
                    let ring = chute[i]
                        + side as f32 * vehicle::yaktoron::paraglider::RISER * chute[i + 3];
                    assert!((riser.pose[i] - at(pulley)).abs() < 1e-5);
                    assert!((riser.pose[i] + riser.pose[i + 6] - ring).abs() < 1e-5);
                }
            }
            let point = Vec3::new(chute[0].into(), chute[1].into(), chute[2].into());
            assert!(point.len() < 20. && cam.visible(point, 0.1, 1340., 850.));
            let [x, y, z] = vehicle::yaktoron::YOKE;
            for i in 0..3 {
                let hook =
                    harness[i] + x * harness[i + 3] + y * harness[i + 6] + z * harness[i + 9];
                assert!((chute[i] - hook).abs() < 1e-5);
            }
            let up = f.up();
            let east = f.east();
            let axis = east * f64::from(chute[6])
                + up * f64::from(chute[7])
                + east.cross(up) * f64::from(chute[8]);
            assert!((axis - canopy::personal_axis(f) * canopy::personal_length(f)).len() < 1e-5);
            if remote {
                let right = controls.heading.cross(f.suit().unwrap().up());
                assert!(controls.turn > 0.9 && axis.dot(right) > 0.);
            }
            assert_eq!(*revision.get_or_insert(model.revision), model.revision);
        }
    }

    #[test]
    fn flailing_requires_unpowered_freefall_or_rapid_tumbling() {
        let craft = Craft::decode("KSP7 0 Aa").unwrap();
        let mut run = Start::Orbit(Body::Earth).run(&craft).unwrap();
        let mut coast = run.clone();
        coast.command(Command::Eva);
        assert_eq!(support(&coast.sim), Support::Free(0.));
        run.sim.set_sas(false);
        run.command(Command::Sticks(astral_explorers::pilot::Sticks {
            pitch: 1,
            ..Default::default()
        }));
        for _ in 0..300 {
            run.tick();
        }
        run.command(Command::Eva);
        assert!(run.sim.suit().unwrap().angular_velocity().len() > 5.);
        assert_eq!(support(&run.sim), Support::Free(1.));
        let mut camera = FlightCamera::default();
        let view = |cam: &mut FlightCamera, f: &Flight| {
            cam.view(
                rect(0., 0., 1440., 900.),
                f.display_group().size,
                f,
                1. / 60.,
            )
        };
        let before = view(&mut camera, &run.sim);
        for _ in 0..30 {
            run.tick();
        }
        let after = view(&mut camera, &run.sim);
        assert!(before.up.dot(after.up) > 0.999);
        assert!(before.forward.dot(after.forward) > 0.999);

        let mut f = Flight::try_new(&craft).unwrap();
        f.drop_offshore();
        f.pos = f.up() * (flight::EARTH_RADIUS + 600.);
        let fall = |speed: f64| {
            let mut run = Run::new(f.clone());
            run.sim.vel = f.body.surface_velocity(f.pos) - f.up() * speed;
            run.command(Command::Eva);
            run
        };
        assert_eq!(support(&fall(4.).sim), Support::Free(0.));
        assert!(matches!(support(&fall(12.).sim), Support::Free(a) if a > 0. && a < 1.));
        let mut run = fall(24.);
        assert_eq!(support(&run.sim), Support::Free(1.));
        run.command(Command::SuitSticks(Vec3::Y));
        run.tick();
        assert_eq!(support(&run.sim), Support::Free(0.));
        run.command(Command::SuitSticks(Vec3::ZERO));
        run.command(Command::SuitChute);
        for _ in 0..30 {
            run.tick();
        }
        assert!(matches!(support(&run.sim), Support::Harness(_)));

        let mut run = fall(450.);
        for _ in 0..60 {
            run.tick();
            if run.sim.blacked_out() {
                break;
            }
        }
        assert!(run.sim.blacked_out() && !run.sim.eva_lost());
        assert_eq!(support(&run.sim), Support::Free(0.));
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
