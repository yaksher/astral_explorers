//! Retained 3D course and an orbit camera in a separate instance of Earth.
use super::*;
use crate::drive::{Target, slalom};
use astral_explorers::flight::road::{COURSE, Finish, Pose, Telemetry};

#[derive(Clone, Copy)]
pub(crate) struct TrackCamera {
    orbit: Orbit,
}

impl Default for TrackCamera {
    fn default() -> Self {
        Self {
            orbit: Orbit {
                yaw: 0.44,
                elevation: 0.23,
                ..Orbit::default()
            },
        }
    }
}

impl TrackCamera {
    const ZOOM: (f32, f32) = (0.2, 2.3);

    pub(crate) fn for_track(slalom: bool) -> Self {
        if slalom {
            Self {
                orbit: Orbit {
                    yaw: 0.,
                    elevation: 0.38,
                    // Keep the rear tires above the speedometer during a turn.
                    zoom: 0.72,
                    ..Orbit::default()
                },
            }
        } else {
            Self::default()
        }
    }

    pub fn angles(&self) -> (f64, f64, f32) {
        (self.orbit.yaw, self.orbit.elevation, self.orbit.zoom)
    }

    pub fn restore(yaw: f64, elevation: f64, zoom: f32) -> Option<Self> {
        (yaw.is_finite()
            && (-1.48..=1.48).contains(&elevation)
            && (Self::ZOOM.0..=Self::ZOOM.1).contains(&zoom))
        .then(|| Self {
            orbit: Orbit {
                yaw,
                elevation,
                zoom,
                ..Orbit::default()
            },
        })
    }

    pub fn release(&mut self) {
        self.orbit.drag = None;
    }

    pub fn draw(
        &mut self,
        g: &mut Canvas,
        data: &Telemetry,
        peer: Option<&Telemetry>,
        watch: Target,
        run: Option<slalom::Run>,
        interactive: bool,
    ) {
        let area = crate::draw::rect(0., 0., g.w, g.h);
        // Track uses a flight camera, but its pavement is the only site
        // geometry. Mode 3 excludes the spaceport terrain pass in Metal.
        g.scene(3, area, data.time as f32);
        if interactive {
            self.orbit.navigate(g, area, false, Self::ZOOM, 0.05);
        } else {
            self.release();
        }
        let body = if watch == Target::Blue {
            peer.unwrap_or(data).frame
        } else {
            data.frame
        };
        let heading = (-body.ahead.z).atan2(body.ahead.x);
        let lead =
            Vec3::new(heading.cos(), 0., -heading.sin()) * (0.56 / f64::from(self.orbit.zoom));
        let mut follow = Orbit {
            yaw: self.orbit.yaw + heading - std::f64::consts::FRAC_PI_2,
            ..self.orbit
        };
        let mut target = body.center + lead + Vec3::Y * 0.29;
        let mut size = 4.1;
        // Ease from a two-car view to the leader if the other rover
        // drives away. Wheel zoom and orbit remain relative to this view.
        if let Some(other) = peer
            && watch == Target::Both
        {
            let delta = other.frame.center - body.center;
            let gap = delta.len();
            let weight = ((11. - gap) / 6.).clamp(0., 1.);
            let mix = weight * weight * (3. - 2. * weight);
            target = target + delta * (0.5 * mix);
            size += 0.64 * gap * mix;
        }
        // Lift the sight line over a barrier between the lens and the
        // wheels. Do this in the local frame, before building the camera,
        // so orbit input stays continuous as the vehicle drives away.
        let (x, z) = follow.yaw.sin_cos();
        let distance = size * 1.38 / f64::from(follow.zoom);
        for wall in COURSE.iter().filter(|s| s.finish == Finish::Fence) {
            let (p, axis, center, width) = if wall.size.x > wall.size.z {
                (target.z, z, wall.center.z, wall.size.z)
            } else {
                (target.x, x, wall.center.x, wall.size.x)
            };
            let delta = center - p;
            if delta * axis <= 0. {
                continue;
            }
            let near = (delta.abs() - 0.5 * width) / axis.abs();
            if near < distance + 0.2 {
                let height = wall.center.y + 0.5 * wall.size.y + 0.14 - target.y;
                follow.elevation = follow.elevation.max(height.atan2(near.max(0.1)).min(1.46));
            }
        }
        let mut cam = Camera::new(&follow, area, target, data.frame.center, size, 0.);
        cam.center.1 = g.h * 0.515;
        let (a, b) = (Body::Earth.angular_speed() * data.time).sin_cos();
        let east = Vec3::new(b, -a, 0.);
        let up = Vec3::new(a, b, 0.);
        let local = |p: Vec3| Vec3::new(p.dot(east), p.dot(up), p.z);
        let inertial = |p: Vec3| east * p.x + up * p.y + Vec3::Z * p.z;
        let deck = astral_explorers::flight::road::DECK_HEIGHT;
        let center = up * (flight::EARTH_RADIUS + deck);
        let eye = center + inertial(cam.eye);
        let view = crate::landscape::View {
            axes: [cam.right, cam.up, cam.forward].map(inertial),
            size: [g.w as f64, 1.1 * g.h as f64],
            focal: cam.focal,
            map: false,
            angle: g.f.terrain_quality.radians(),
            time: data.time,
        };
        let eyes = Body::ALL.map(|body| eye - body.position(data.time));
        let terrain = astral_explorers::terrain::Terrain::default();
        let sky = g.f.terrain.draw_system(&terrain, eyes, &view);
        let s = &mut g.f.scene;
        s[8] = deck as f32;
        s[9] = flight::EARTH_RADIUS as f32;
        s[10] = f32::from(crate::landscape::terrain_key(Body::Earth));
        s[12] = (eye.len() - flight::EARTH_RADIUS) as f32;
        s[13] = s[12];
        put(s, 14, data.ball.center - cam.eye);
        // No navball on the track. Use those eight uniforms for
        // detached tire shadows, each with two 12-bit positions
        // inside the course. The authoritative poses are untouched.
        let mut detached = 0u32;
        for (rig, t) in std::iter::once(data).chain(peer).enumerate() {
            for (i, tire) in t.wheels.iter().enumerate() {
                if tire.mount == astral_explorers::flight::road::MountState::Detached {
                    let bit = rig * 4 + i;
                    detached |= 1 << bit;
                    if tire.pose.center.y < 0.37 {
                        detached |= 256 << bit;
                        let p = tire.pose.center;
                        let x = ((p.x + 25.) * 50.).round().clamp(0., 4095.) as u32;
                        let z = ((p.z + 16.) * 125.).round().clamp(0., 4095.) as u32;
                        s[74 + bit] = (x | (z << 12)) as f32;
                    }
                }
            }
        }
        s[17] = detached as f32;
        put(s, 43, east);
        put(s, 46, up);
        put(s, 49, Vec3::Z);
        s[52..54].copy_from_slice(&[a as f32, b as f32]);
        put(s, 84, ground_origin(eye, Body::Earth, data.time));
        cam.submit(s, data.frame.ahead, data.frame.up, Vec3::ZERO);
        sky.submit_flight(s, local);
        if let Some(other) = peer {
            // Water and editor selection are unused here.
            put(s, 68, other.frame.center - cam.eye);
            s[88] = other.frame.ahead.x as f32;
            s[89] = other.frame.ahead.z as f32;
        }
        g.f.model.course(cam.eye, data, peer, run);
    }
}

impl Model {
    fn course(
        &mut self,
        eye: Vec3,
        data: &Telemetry,
        peer: Option<&Telemetry>,
        run: Option<slalom::Run>,
    ) {
        if self
            .track
            .is_none_or(|parts| parts.signs.is_some() != run.is_some())
        {
            // Invalidate the flight and assembly spans together. Keep the
            // mesh allocation and advance the host's GPU upload revision.
            *self = Self {
                revision: self.revision + 1,
                mesh: std::mem::take(&mut self.mesh),
                ..Self::default()
            };
            let course = vehicle::rover::build(&mut self.mesh, run.is_some());
            self.active_count = course.fixed;
            self.track = Some(course);
        }
        let parts = self.track.unwrap();
        self.flex.clear();
        self.active_flex = 0;
        self.draws.clear();
        let mut draw = |mesh: vehicle::rover::Span, item: Pose| {
            let mut pose = [0.; 12];
            put(&mut pose, 0, item.center - eye);
            put(&mut pose, 3, item.ahead);
            put(&mut pose, 6, item.up);
            put(&mut pose, 9, item.ahead.cross(item.up));
            self.draws.push(DebrisDraw {
                first: mesh.first,
                count: mesh.count,
                pose,
                flex_start: 0,
                flex_count: 0,
            });
        };
        if let Some(other) = peer {
            draw(parts.partner, other.frame);
        }
        for data in std::iter::once(data).chain(peer) {
            let frame = data.frame;
            let across = frame.ahead.cross(frame.up);
            for (i, tire) in data.wheels.iter().enumerate() {
                draw(parts.wheel, tire.pose);
                if tire.mount == astral_explorers::flight::road::MountState::Detached {
                    continue;
                }
                let side = if i % 2 == 0 { -1. } else { 1. };
                draw(
                    parts.slide,
                    Pose {
                        center: tire.pose.center - across * (0.125 * side),
                        ahead: frame.ahead * side,
                        up: frame.up,
                    },
                );
            }
        }
        draw(parts.ball, data.ball);
        if let (Some(signs), Some(run)) = (parts.signs, run) {
            for (i, center) in slalom::GATES.into_iter().chain([slalom::STOP]).enumerate() {
                if let Some(active) = run.marker(i) {
                    let pair = if i == slalom::GATES.len() {
                        signs.stop
                    } else {
                        signs.gate
                    };
                    draw(
                        pair[usize::from(active)],
                        Pose {
                            center,
                            ahead: Vec3::X,
                            up: Vec3::Y,
                        },
                    );
                }
            }
        }
    }
}

#[test]
fn track_is_a_separate_scene_between_visits_to_the_space_center() {
    use crate::{
        Game, Screen,
        platform::{Frame, Input, measure, test_input},
    };
    let mut game = Game::default();
    let mut frame = Frame::default();
    let render = |game: &mut Game, frame: &mut Frame, input: &Input| {
        frame.vertices.clear();
        game.render(input, frame);
    };
    let click = |game: &mut Game, frame: &mut Frame, label: &str| {
        let text = frame.texts[..frame.active_labels]
            .iter()
            .find(|t| t.text == label)
            .unwrap_or_else(|| panic!("Missing {label}"));
        let input = Input {
            mx: text.x + measure(label, text.size, text.font) * 0.5,
            my: text.y + text.size * 0.5,
            pressed: true,
            ..test_input()
        };
        render(game, frame, &input);
        render(game, frame, &test_input());
    };
    // Reuse the same host frame throughout, with a real hull left at the pad.
    game.launch();
    game.mission().capture_menu(true);
    game.return_to_center();
    render(&mut game, &mut frame, &test_input());
    assert!(matches!(game.screen, Screen::Center));
    assert_eq!(frame.scene[2], 1.);
    assert_eq!(frame.model.peers.len(), 1);
    let center = frame.model.mesh.indices.len();
    click(&mut game, &mut frame, "VAB");
    let assembly = frame.model.mesh.indices.len();
    let bay_revision = frame.model.revision;
    for label in [
        "Space Center",
        "Menu   Esc",
        "MAIN MENU",
        "Scenarios",
        "Rover Track",
    ] {
        click(&mut game, &mut frame, label);
    }
    assert!(matches!(game.screen, Screen::Track(_)));
    assert_eq!(frame.scene[2], 3.);
    assert!(
        frame.texts[..frame.active_labels]
            .iter()
            .any(|t| t.text == "ROVER TRACK")
    );
    assert!(!frame.terrain.vertices.is_empty());
    assert!(frame.model.revision > bay_revision);
    assert!(frame.model.peers.is_empty() && frame.model.buildings.is_empty());
    assert!(frame.model.flex.is_empty() && frame.model.pick_count == 0);
    assert_eq!(frame.model.draws.len(), 9);
    let mut course = Mesh::default();
    vehicle::rover::build(&mut course, false);
    assert_eq!(frame.model.mesh.vertices, course.vertices);
    assert_eq!(frame.model.mesh.indices, course.indices);
    let revision = frame.model.revision;
    let mut escape = test_input();
    escape.hits[27] = 1;
    render(&mut game, &mut frame, &escape);
    assert_eq!(frame.model.revision, revision);
    assert!(
        frame.texts[..frame.active_labels]
            .iter()
            .any(|t| t.text == "Rover Track")
    );
    click(&mut game, &mut frame, "Back to Scenarios");
    assert!(matches!(game.screen, Screen::Menu));
    for label in ["Back   Esc", "Resume", "VAB"] {
        click(&mut game, &mut frame, label);
    }
    assert!(matches!(game.screen, Screen::Bay));
    assert_eq!(frame.scene[2], 0.);
    assert!(frame.model.revision > revision && frame.model.track.is_none());
    assert_eq!(frame.model.mesh.indices.len(), assembly);
    click(&mut game, &mut frame, "Space Center");
    assert_eq!(frame.scene[2], 1.);
    assert_eq!(frame.model.mesh.indices.len(), center);
    assert_eq!(frame.model.peers.len(), 1);
}
