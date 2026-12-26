//! The rotating campus camera and the passive scene shared with free cam.
//! The observer needs no pilot, even when a fleet is parked on other worlds.
use super::*;
use crate::draw::rect;
use observer::Tangent;

const TARGET: Vec3 = Vec3::new(0., 49., -17.);

impl Camera {
    pub(crate) fn center_range(&self) -> f64 {
        (self.eye - TARGET).len()
    }
}

pub(super) const RANGE: f64 = 12_000.;

pub(crate) struct SpaceportCamera {
    orbit: Orbit,
}

impl Default for SpaceportCamera {
    fn default() -> Self {
        Self {
            orbit: Orbit {
                yaw: 0.14,
                elevation: 0.202,
                ..Orbit::default()
            },
        }
    }
}

impl SpaceportCamera {
    pub(crate) fn touch_camera(&mut self, delta: crate::touch_gesture::Delta) {
        self.orbit.touch_camera(delta, (0.35, 4.));
        if delta != crate::touch_gesture::Delta::default() {
            self.orbit.elevation = self.orbit.elevation.clamp(0.05, 1.40);
        }
    }
    #[cfg(test)]
    pub(crate) fn touch_camera_values(&self) -> (f64, f64, f32) {
        (self.orbit.yaw, self.orbit.elevation, self.orbit.zoom)
    }

    pub fn draw(
        &mut self,
        g: &mut Canvas,
        world: Option<&Flight>,
        occupied: bool,
        interactive: bool,
    ) -> Camera {
        let time = world.map_or(0., |f| f.time);
        let area = rect(0., 0., g.w, g.h);
        g.scene(1, area, time.rem_euclid(4096.) as f32);
        if interactive {
            if g.hit(b'C') {
                *self = Self::default();
            }
            self.orbit
                .navigate(g, rect(0., 75., g.w, g.h - 75.), true, (0.35, 4.), 0.045);
            self.orbit.elevation = self.orbit.elevation.clamp(0.05, 1.40);
        } else {
            self.orbit.drag = None;
        }
        let span = f64::from((291. * g.h / g.w).max(222.));
        let mut cam = Camera::new(&self.orbit, area, TARGET, Vec3::ZERO, span, 0.);
        cam.center.1 = g.h * 0.585;
        Tangent::port(time).draw_passive(g, &cam, world, occupied, true);
        cam
    }
}

impl Tangent {
    pub(super) fn draw_passive(
        &self,
        g: &mut Canvas,
        cam: &Camera,
        world: Option<&Flight>,
        occupied: bool,
        port: bool,
    ) {
        let time = world.map_or(0., |f| f.time);
        let body = self.body;
        let local = |v| self.local(v);
        let inertial = |v| self.inertial(v);
        let eye = self.origin + inertial(cam.eye);
        let eyes = Body::ALL.map(|other| eye - other.relative_position(body, time));
        let clean = astral_explorers::terrain::Terrain::default();
        let terrain = world.map_or(&clean, Flight::terrain);
        let view = crate::landscape::View {
            axes: [cam.right, cam.up, cam.forward].map(inertial),
            size: [
                2. * f64::from(cam.center.0.max(g.w - cam.center.0)),
                2. * f64::from(cam.center.1.max(g.h - cam.center.1)),
            ],
            focal: cam.focal,
            map: false,
            angle: g.f.terrain_quality.radians(),
            time,
        };
        let sky = g.f.terrain.draw_system(terrain, eyes, &view);
        let s = &mut g.f.scene;
        s[8] = if port {
            0.
        } else {
            (self.origin.len() - body.radius()) as f32
        };
        s[9] = body.radius() as f32;
        s[10] = f32::from(crate::landscape::terrain_key(body));
        s[12] = (eye.len() - body.radius()).max(0.1) as f32;
        s[13] = s[8].max(0.);
        put(s, 43, self.east);
        put(s, 46, self.up);
        put(s, 49, self.south);
        let (sn, cs) = (Body::Earth.angular_speed() * time).sin_cos();
        let (sl, cl) = (body.angular_speed() * time).sin_cos();
        s[52..56].copy_from_slice(&[sn as f32, cs as f32, sl as f32, cl as f32]);
        put(s, 84, ground_origin(eye, body, time));
        s[87] = time.rem_euclid(256.) as f32;
        let deck = port && terrain.has_launch_deck();
        cam.submit(
            s,
            Vec3::X,
            Vec3::Y,
            if deck {
                Vec3::ZERO
            } else {
                cam.eye + Vec3::Y * flight::EARTH_RADIUS
            },
        );
        sky.submit_flight(s, local);
        // LAN publications already include other stations as passive hulls.
        // In a solo world, deletion can leave fragments but no live pilot.
        let model = &mut g.f.model;
        let mut peers = std::mem::take(&mut model.peers);
        peers.clear();
        let center = body.position(time);
        // Keep nearby poses resident when the observer turns. A zoomed-in
        // lens may still resolve ships well beyond the port's draw radius.
        let delta = |p: Vec3| (p - center) - eye;
        let visible = |p, radius| cam.visible(local(p), radius, g.w, g.h);
        if let Some(f) = world {
            if occupied {
                peers.extend(
                    std::iter::once(f)
                        .chain(f.render_companions())
                        .filter(|v| {
                            let d = delta(v.pos);
                            !v.pressure_loss()
                                && (d.len() < RANGE
                                    || !port
                                        && v.body == body
                                        && visible(d, v.model_frame().1.len()))
                        })
                        .map(Flight::passive_image),
                );
            }
            peers.extend(
                f.debris()
                    .iter()
                    .filter(|d| {
                        let p = delta(d.pos);
                        p.len() < RANGE || !port && d.body == body && visible(p, d.radius())
                    })
                    .cloned(),
            );
        }
        model.update(
            &[],
            [],
            Configuration {
                deck,
                site: if port {
                    SiteView::Overview {
                        runway: terrain.has_runway(),
                    }
                } else {
                    SiteView::None
                },
                ..Default::default()
            },
            (&[], &[]),
            &peers,
        );
        let origin = center + self.origin;
        effects::exhaust_fx::detached(
            &mut g.f.effects,
            astral_explorers::render::MAX_EXHAUST,
            cam,
            (g.w, g.h),
            origin,
            local,
            &peers,
        );
        model.peers = peers;
        let reach = model.draw_hulls(&[], body, origin, local, cam, (g.w, g.h));
        shadow_radius(s, reach);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, test_input};
    use astral_explorers::{craft::Craft, facilities::TOWER, flight::Site};

    #[test]
    fn spaceport_camera_picks_the_visible_buildings_after_orbit_and_zoom() {
        let mut frame = Frame::default();
        let mut view = SpaceportCamera::default();
        let mut input = test_input();
        input.mx = 720.;
        input.my = 430.;
        input.right_pressed = true;
        input.right_down = true;
        for i in 0..2 {
            let mut g = Canvas::new(&mut frame, &input);
            let cam = view.draw(&mut g, None, false, true);
            assert_eq!(g.f.scene[2], 1.);
            assert!(g.f.model.draws.is_empty());
            assert_eq!(g.f.model.revision, 1);
            for (id, point) in [
                (1, Vec3::new(-85., 16., -56.)),
                (2, Vec3::new(TOWER[0].into(), 14., TOWER[2].into())),
                (3, Vec3::new(85., 4., -56.)),
            ] {
                (g.mx, g.my) = cam.screen(cam.view_point(point));
                assert_eq!(cam.pick(&mut g), Some(id), "facility {id}, view {i}");
            }
            input.right_pressed = false;
            input.mx += 48.;
            input.my += 33.;
            input.scroll = 2.;
        }
        assert!(view.orbit.yaw < 0. && view.orbit.zoom > 1.);
    }

    #[test]
    fn spaceport_follows_vale_with_local_ships_and_a_distant_pilot() {
        let jets = Craft::decode(include_str!("../examples/vernier.craft")).unwrap();
        let mut f = Flight::formation(&jets, Site::Orbit).unwrap();
        f.step_to(1450.);
        assert!(f.time > 1400.);
        f.add_ship(&Craft::default(), Site::Apron).unwrap();
        f.add_ship(&jets, Site::Apron).unwrap();
        let mut frame = Frame::default();
        let mut view = SpaceportCamera::default();
        let input = test_input();
        let mut g = Canvas::new(&mut frame, &input);
        let cam = view.draw(&mut g, Some(&f), true, true);
        let model = &g.f.model;
        assert_eq!(model.peers.len(), 2);
        assert_eq!(model.draws.len(), 2);
        assert!(g.f.scene[42] > 80.);
        for (draw, x) in model.draws.iter().zip([0., 80.]) {
            assert!((f64::from(draw.pose[0]) + cam.eye.x - x).abs() < 0.01);
            assert!((f64::from(draw.pose[2]) + cam.eye.z).abs() < 0.01);
        }
        f.focus_ship(1).unwrap();
        f.remove_ship(2).unwrap();
        let mut g = Canvas::new(&mut frame, &input);
        view.draw(&mut g, Some(&f), true, true);
        assert_eq!(g.f.model.draws.len(), 1);
        let area = rect(0., 77., g.w, g.h - 330.);
        pilot(
            &mut g,
            area,
            &mut FlightCamera::default(),
            f.display_group(),
            &f,
        );
        let structures = g.f.model.buildings.clone();
        assert!(!structures.is_empty());
        let buildings =
            g.f.model
                .draws
                .iter()
                .find(|d| d.first == structures.start)
                .unwrap();
        assert_eq!(buildings.pose[..3], g.f.scene[71..74]);
        assert_eq!(buildings.count as usize, structures.len());
        let mut g = Canvas::new(&mut frame, &input);
        view.draw(&mut g, Some(&f), false, true);
        assert!(g.f.model.draws.is_empty());
        assert_eq!(g.f.scene[42], 0.);
    }
}
