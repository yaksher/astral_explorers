//! Read-only chart layers over the detached camera's existing scene.
use super::*;
use crate::free_cam::Pose;
use astral_explorers::{flight::Gear, terrain::Terrain};
use map_camera::Projection;

#[derive(Default)]
pub(crate) struct FreeMap {
    track: Track,
    source: Option<(usize, Gear, Option<f64>)>,
    terrain: Terrain,
    pins: Vec<apsis_ui::Pair>,
    tags: Tags,
    vessels: map_vessels::Markers,
}

impl FreeMap {
    pub(crate) fn draw(
        &mut self,
        g: &mut Canvas,
        pose: &Pose,
        time: f64,
        flight: Option<&Flight>,
        occupied: bool,
    ) {
        let mut map = Projection::detached(pose, time);
        let frame = Reference {
            origin: map.origin,
            node: None,
            target: None,
            entry: None,
        };
        let worlds = map_worlds::Worlds::new(&map, frame);
        worlds.orbits(g, &map, time);
        let area = rect(12., 72., g.w - 24., g.h - 135.);
        self.tags.used.clear();
        let mut primary = pose.body;
        let mut pilot = None;
        let disks = worlds.disks();
        if let Some(f) = flight {
            // A world can retain debris after the last vessel is removed.
            // LAN peers and practice targets are also passive hulls.
            for piece in f.debris().iter().filter(|v| !v.parked()) {
                let color = if f.target().is_some_and(|t| std::ptr::eq(t, piece)) {
                    TARGET
                } else {
                    alpha(MUTED, 155)
                };
                station_map::draw_ellipse(g, &map, disks, piece.sample(), color);
            }
            if occupied {
                primary = f.body;
                for ship in f.ships().skip(1).filter(|v| !v.grounded()) {
                    station_map::draw_ellipse(g, &map, disks, ship.sample(), alpha(ORBIT, 195));
                }

                // Keep the same full, patched forecast for the active craft.
                // At system scale the gold ring on its primary replaces a
                // subpixel orbit, but an escape or transfer can still resolve.
                let scale = map.scale_at(primary);
                map.show_paths = f
                    .orbit()
                    .apoapsis
                    .is_none_or(|h| (primary.radius() + h).max(primary.radius()) * scale >= 8.);
                self.pins.clear();
                if map.show_paths && !f.grounded() {
                    self.plot(g, f, &map, disks);
                }
                self.vessels.layout(g, &map, f, Roster::local(None), None);
                self.vessels.draw(g, area, &mut self.tags);
                let here = frame.position(f.sample());
                if map.show_paths
                    && let Some(p) = map.project(here).filter(|p| area.has(p.0, p.1))
                {
                    let heading = map
                        .project(here + f.direction() * (25. / scale))
                        .unwrap_or(p);
                    spacecraft(g, p, heading);
                    self.tags.reserve(rect(p.0 - 16., p.1 - 16., 32., 32.));
                    pilot = Some(p);
                }
                for pair in &mut self.pins {
                    for point in &mut pair.points {
                        *point = point.filter(|((x, y), _)| area.has(*x, *y));
                    }
                }
                apsis_ui::markers(g, area, &mut self.tags, &self.pins, pilot, false);
            }
        }
        worlds.markers(g, &map, area, &mut self.tags, pilot, primary);
    }

    fn plot(&mut self, g: &mut Canvas, f: &Flight, map: &Projection, disks: &[(Vec3, f64)]) {
        let source = (f.stages().len(), f.gear(), f.coast_epoch());
        let ship = f.sample();
        if self.track.gear_changed(f.gears())
            || self.source != Some(source)
            || !self.terrain.same_snapshot(f.terrain())
            || self.track.expired(ship, f.coast_epoch().is_some())
        {
            self.track.forecast(f, &[]);
            self.source = Some(source);
            self.terrain = f.terrain().clone();
        }
        let view = map_track::View {
            map,
            disks,
            ship,
            readout: (Path::Pilot, 0),
        };
        self.track.plot(g, &view, &mut self.pins, Path::Pilot, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, test_input};
    use astral_explorers::{craft::Craft, flight::Site};

    fn overhead(body: Body, height: f64) -> Pose {
        Pose {
            body,
            eye: Vec3::Z * height,
            right: Vec3::X,
            up: Vec3::Y,
            forward: Vec3::Z * -1.,
            center: (611., 371.),
            focal: 750.,
        }
    }

    #[test]
    fn regular_chart_reports_the_drawn_pose_and_visible_span() {
        let f = Flight::formation(&Craft::default(), Site::Orbit).unwrap();
        let mut chart = Chart::default();
        chart.focus_body(Body::Moon);
        chart.camera.set_view(19., 53., 0.8);
        let mut output = Frame::default();
        let input = test_input();
        let mut g = Canvas::new(&mut output, &input);
        chart.draw(&mut g, &f, false);
        let (pose, span) = chart.last_pose.unwrap();
        assert_eq!(pose.body, Body::Moon);
        assert!((span - f64::from(g.h) * pose.eye.len() / pose.focal).abs() < 1e-6);
        let map = Projection::detached(&pose, f.time);
        for (slot, body) in [(8, Body::Earth), (12, Body::Moon)] {
            let v = map.view_point(body.relative_position(pose.body, f.time));
            assert_eq!(
                &g.f.scene[slot..slot + 3],
                &[v.x as f32, v.y as f32, v.z as f32]
            );
        }
        assert_eq!(map.pose(), pose);
    }

    #[test]
    fn empty_center_shows_planet_orbits_without_replacing_the_scene() {
        let mut output = Frame::default();
        let input = test_input();
        let mut g = Canvas::new(&mut output, &input);
        g.scene(1, rect(0., 0., g.w, g.h), 12.);
        let scene = g.f.scene;
        let pose = overhead(Body::Sun, 16e12);
        let time = 1234.5;
        FreeMap::default().draw(&mut g, &pose, time, None, false);
        assert_eq!(scene, g.f.scene);
        let body = Body::Neptune;
        assert!(g.f.texts.iter().any(|t| t.text == world_name(body)));
        // The opposite side of Neptune's orbit has no marker or label.
        let p = Projection::detached(&pose, time)
            .project(body.orbit_offset(time + body.period() * 0.5))
            .unwrap();
        assert!(g.f.vertices.iter().any(|v| distance_sq(p, (v.x, v.y)) < 1.));
        assert!(!g.f.vertices.iter().any(|v| v.color == GOLD));
    }

    #[test]
    fn a_grazing_orbit_keeps_the_visible_end_of_a_gigametre_chord() {
        let mut output = Frame::default();
        let input = test_input();
        let g = Canvas::new(&mut output, &input);
        let pose = overhead(Body::Earth, EARTH_RADIUS + 2.);
        let map = Projection::detached(&pose, 0.);
        let outside = Vec3::new(1e9, 0., -1.);
        let inside = Vec3::Z * 1000.;
        let (a, b) = map.segment(&g, outside, inside).unwrap();
        assert_eq!(a, (g.w + 6., pose.center.1));
        assert_eq!(b, pose.center);
        assert_eq!(map.segment(&g, inside, outside), Some((b, a)));
    }

    #[test]
    fn fleet_paths_and_arrow_follow_the_local_lens_without_retargeting() {
        let mut f = Flight::formation(&Craft::default(), Site::Orbit).unwrap();
        f.add_ship(&Craft::default(), Site::Orbit).unwrap();
        let mut output = Frame::default();
        let input = test_input();
        let mut overlay = FreeMap::default();
        let mut g = Canvas::new(&mut output, &input);
        // Far enough above the pole to see the 180 km orbit over Earth's limb.
        let pose = overhead(Body::Earth, 6. * EARTH_RADIUS);
        let map = Projection::detached(&pose, f.time);
        assert!(map.resolved(Body::Moon) && !map.resolved(Body::Io));
        overlay.draw(&mut g, &pose, f.time, Some(&f), false);
        assert!(!g.f.vertices.iter().any(|v| v.color == GOLD));
        overlay.draw(&mut g, &pose, f.time, Some(&f), true);
        assert!(overlay.track.data.closed);
        assert!(g.f.vertices.iter().any(|v| v.color == alpha(ORBIT, 195)));
        assert!(g.f.vertices.iter().any(|v| v.color == 0x020916ac));
        let p = map.project(f.pos).unwrap();
        let neighbor = map.project(f.ships().nth(1).unwrap().pos).unwrap();
        assert!(distance_sq(p, neighbor) < 1.);
        let icon = map_vessels::place(
            std::iter::empty(),
            neighbor,
            Some(p),
            None,
            rect(0., 0., g.w, g.h),
        );
        assert!(distance_sq(p, icon) > 32. * 32.);
        assert!(overlay.vessels.hit(icon).is_some());
        assert!(
            g.f.vertices
                .iter()
                .any(|v| { v.color == GOLD && distance_sq((v.x, v.y), p) <= 15. * 15. })
        );
        let revision = overlay.track.revision;
        // Moving closer to the pole puts the same ellipse behind the limb.
        let low = overhead(Body::Earth, 4. * EARTH_RADIUS);
        g.f.vertices.clear();
        overlay.draw(&mut g, &low, f.time, Some(&f), true);
        assert!(g.f.vertices.iter().any(|v| v.color == alpha(ORBIT, 39)));
        assert!(!g.f.vertices.iter().any(|v| v.color == alpha(ORBIT, 195)));
        let close = Pose {
            eye: f.pos + Vec3::Z * 3.,
            ..pose
        };
        g.f.vertices.clear();
        overlay.draw(&mut g, &close, f.time, Some(&f), true);
        assert_eq!(overlay.track.revision, revision);
        assert!(
            g.f.vertices
                .iter()
                .any(|v| { v.color == GOLD && distance_sq((v.x, v.y), close.center) <= 15. * 15. })
        );
        assert!(
            g.f.vertices
                .iter()
                .all(|v| (-20. ..=g.w + 20.).contains(&v.x) && (-20. ..=g.h + 20.).contains(&v.y))
        );
    }
}
