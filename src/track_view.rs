//! Retained 3D course and an orbit camera in the rotating launch frame.
use super::*;
use crate::drive::Target;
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
        interactive: bool,
    ) {
        let area = crate::draw::rect(0., 0., g.w, g.h);
        g.scene(1, area, data.time as f32);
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
        let (a, b) = (Body::Vale.angular_speed() * data.time).sin_cos();
        let east = Vec3::new(b, -a, 0.);
        let up = Vec3::new(a, b, 0.);
        let local = |p: Vec3| Vec3::new(p.dot(east), p.dot(up), p.z);
        let inertial = |p: Vec3| east * p.x + up * p.y + Vec3::Z * p.z;
        let deck = astral_explorers::flight::road::DECK_HEIGHT;
        let center = up * (flight::VALE_RADIUS + deck);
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
        s[9] = flight::VALE_RADIUS as f32;
        s[12] = (eye.len() - flight::VALE_RADIUS) as f32;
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
        put(s, 84, ground_origin(eye, Body::Vale, data.time));
        cam.submit(s, data.frame.ahead, data.frame.up, Vec3::ZERO);
        sky.submit_flight(s, local);
        if let Some(other) = peer {
            // Water and editor selection are unused here.
            put(s, 68, other.frame.center - cam.eye);
            s[88] = other.frame.ahead.x as f32;
            s[89] = other.frame.ahead.z as f32;
        }
        g.f.model.course(cam.eye, data, peer);
    }
}

impl Model {
    fn course(&mut self, eye: Vec3, data: &Telemetry, peer: Option<&Telemetry>) {
        let parts = *self.track.get_or_insert_with(|| {
            self.revision += 1;
            self.last_pick = None;
            self.pick_count = 0;
            let course = vehicle::rover::build(&mut self.mesh);
            self.opaque_count = course.fixed;
            self.active_count = course.fixed;
            course
        });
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
    }
}
