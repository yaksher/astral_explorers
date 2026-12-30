//! Tracking station view of the same planets, terrain and conics as the
//! flight chart. Only the station's filtered rows can contribute overlays.
use super::*;
use crate::center::{Id, Row};
use astral_explorers::terrain::Terrain;
use map_camera::Projection;

struct Icon {
    index: usize,
    point: Point,
}

pub(crate) struct StationMap {
    camera: MapCamera,
    focus: Focus,
    selected: Option<Id>,
    primary: Body,
    track: Track,
    icons: Vec<Icon>,
    tags: Tags,
    apsides: Vec<apsis_ui::Pair>,
}

impl Default for StationMap {
    fn default() -> Self {
        Self {
            camera: MapCamera::default(),
            focus: Focus::Body(Body::Earth),
            selected: None,
            primary: Body::Earth,
            track: Track::default(),
            icons: Vec::new(),
            tags: Tags::default(),
            apsides: Vec::new(),
        }
    }
}

impl StationMap {
    fn controls(area: Rect) -> Rect {
        rect(area.right() - 268., area.y + 12., 256., 32.)
    }

    pub(crate) fn touch_scene_contains(area: Rect, x: f32, y: f32) -> bool {
        area.has(x, y)
            && !Self::controls(area).has(x, y)
            && !rect(area.x, area.bottom() - 48., area.w, 48.).has(x, y)
    }

    pub(crate) fn touch_camera(&mut self, delta: crate::touch_gesture::Delta) {
        self.camera.touch_camera(delta);
    }

    #[cfg(test)]
    pub(crate) fn touch_camera_values(&self) -> (f64, f64, f64) {
        self.camera.touch_camera_values()
    }

    fn focus(&mut self, focus: Focus) {
        self.focus = focus;
        self.camera.refit();
    }

    pub(crate) fn focus_object(&mut self, id: Id) {
        if self.selected != Some(id) {
            self.track.clear();
        }
        self.selected = Some(id);
        self.focus(Focus::Craft);
    }

    pub(crate) fn draw(
        &mut self,
        g: &mut Canvas,
        area: Rect,
        flight: Option<&Flight>,
        rows: &[&Row],
        selected: Option<Id>,
    ) -> Option<Id> {
        let index = rows.iter().position(|r| Some(r.id) == selected);
        let item = index.map(|i| rows[i]);
        if let Some(row) = item {
            self.primary = row.body;
            if self.selected != Some(row.id) {
                self.focus_object(row.id);
            }
        } else if self.selected.take().is_some() {
            // A filter can remove the followed craft during warp.
            self.track.clear();
            if self.focus == Focus::Craft {
                self.focus(Focus::Body(self.primary));
            }
        }
        let body = match self.focus {
            Focus::Body(body) => body,
            Focus::System => Body::Sun,
            _ => self.primary,
        };
        let frame = Reference {
            origin: Origin::new(body, flight.map_or(0., |f| f.time)),
            node: None,
            target: None,
            entry: None,
        };
        let controls = Self::controls(area);
        let over_map = g.over(area) && !g.over(controls);
        self.camera.orbit(g.i);
        let map = self
            .camera
            .station(g, area, frame, self.focus, item.map(|r| r.sample));
        let terrain = Terrain::default();
        map.submit_terrain(g, frame, flight.map_or(&terrain, Flight::terrain));
        let worlds = map_worlds::Worlds::new(&map, frame);
        worlds.orbits(g, &map, frame.origin.time);
        for row in rows {
            if !row.grounded && (flight.is_none() || Some(row.id) != self.selected) {
                parking_orbit(g, &map, worlds.disks(), row);
            }
        }
        self.apsides.clear();
        if let Some(row) = item
            && !row.grounded
            && let Some(f) = flight
        {
            self.selected_path(g, row, f, &map, worlds.disks());
        }

        self.tags.used.clear();
        self.tags.reserve(controls);
        // The navigation hint and ruler occupy the bottom strip.
        self.tags
            .reserve(rect(area.x, area.bottom() - 48., area.w, 48.));
        let hovered = self.markers(g, &map, area, rows, index);
        let picked = self
            .icons
            .first()
            .filter(|icon| Some(icon.index) == index)
            .map(|icon| icon.point);
        apsis_ui::markers(g, area, &mut self.tags, &self.apsides, picked, false);
        worlds.markers(g, &map, area, &mut self.tags, picked, body);
        ruler(g, map.scale, (area.right() - 91., area.bottom() - 18.));
        if let Some(focus) = map_worlds::selector(g, (controls.x, controls.y), self.focus, body) {
            self.focus(focus);
        }
        if g.hit(b'C') {
            self.camera = MapCamera::default();
            self.focus(Focus::Body(Body::Earth));
        }
        self.camera
            .navigate(g, area, !over_map || hovered.is_some() && g.i.pressed);
        if g.i.pressed && over_map {
            if let Some(id) = hovered {
                self.focus_object(id);
                return Some(id);
            }
            if g.i.hits[crate::platform::DOUBLE_CLICK] != 0
                && let Some(body) = map.pick_body((g.mx, g.my), frame)
            {
                self.focus(Focus::Body(body));
            }
        }
        None
    }

    fn markers(
        &mut self,
        g: &mut Canvas,
        map: &Projection,
        area: Rect,
        rows: &[&Row],
        selected: Option<usize>,
    ) -> Option<Id> {
        self.icons.clear();
        // Anchor the selected craft first. Its neighbors can fan out.
        let others = (0..rows.len()).filter(|&i| Some(i) != selected);
        for index in selected.into_iter().chain(others) {
            let row = rows[index];
            let Some(anchor) = map.project(map.origin.position(row.sample)) else {
                continue;
            };
            if !area.inset(12.).has(anchor.0, anchor.1) {
                continue;
            }
            let body = (map.scale * row.body.radius() < 12.)
                .then(|| map.project(map.origin.center_at(row.body, row.sample.time)))
                .flatten();
            let point = map_vessels::place(
                self.icons.iter().map(|icon| icon.point),
                anchor,
                None,
                body,
                area,
            );
            self.icons.push(Icon { index, point });
            self.tags
                .reserve(rect(point.0 - 16., point.1 - 16., 32., 32.));
            if point != anchor {
                g.line(anchor, point, 3., DARK);
                g.line(anchor, point, 1., WHITE);
                g.circle(anchor.0, anchor.1, 2., WHITE);
            }
        }
        let mut hovered = None;
        for icon in &self.icons {
            let row = rows[icon.index];
            let picked = Some(row.id) == self.selected;
            let over = distance_sq(icon.point, (g.mx, g.my)) <= 14. * 14.;
            if over {
                hovered = Some(row.id);
            }
            let color = if picked {
                GOLD
            } else if over {
                ORBIT
            } else if matches!(row.id, Id::Debris(_)) {
                MUTED
            } else {
                WHITE
            };
            row.icon.draw(g, icon.point, color, row.grounded);
            if over || picked {
                g.ring(icon.point.0, icon.point.1, 14., 2., color);
                self.tags
                    .callout(g, area.inset(10.), icon.point, &row.name, color);
            }
        }
        hovered
    }

    // Only the selected vehicle needs a full patched trajectory. LAN copies
    // represent peer ships as passive hulls, independent of station IDs.
    fn selected_path(
        &mut self,
        g: &mut Canvas,
        row: &Row,
        flight: &Flight,
        map: &Projection,
        disks: &[(Vec3, f64)],
    ) {
        let sample = row.sample;
        if self.track.data.samples.first() != Some(&sample) {
            if let Id::Ship(_) = row.id
                && let Some(ship) = flight.ships().find(|s| s.sample() == sample)
            {
                if self.track.expired(sample, ship.coast_epoch().is_some()) {
                    self.track.forecast(ship, &[]);
                }
            } else {
                // Real debris keeps its index. LAN hulls follow it at the
                // end of the same slice, in a separate ship ID namespace.
                let piece = match row.id {
                    Id::Debris(i) => flight.debris().get(i).filter(|d| d.sample() == sample),
                    Id::Ship(_) => flight.debris().iter().rfind(|d| d.sample() == sample),
                };
                let Some(piece) = piece else {
                    self.track.clear();
                    parking_orbit(g, map, disks, row);
                    return;
                };
                if self.track.expired(sample, piece.coast_epoch().is_some()) {
                    self.track.forecast_target(piece, flight.terrain());
                }
            }
        }
        let view = map_track::View {
            map,
            disks,
            ship: sample,
            readout: (Path::Pilot, 0),
        };
        self.track
            .plot(g, &view, &mut self.apsides, Path::Pilot, None);
    }
}

fn parking_orbit(g: &mut Canvas, map: &Projection, disks: &[(Vec3, f64)], row: &Row) {
    let tint = if matches!(row.id, Id::Debris(_)) {
        alpha(MUTED, 155)
    } else {
        alpha(ORBIT, 195)
    };
    draw_ellipse(g, map, disks, row.sample, tint);
}

/// A bound vacuum ellipse can be drawn directly from its eccentricity vector.
/// Don't close a path through atmosphere, a surface or a possible encounter.
pub(super) fn draw_ellipse(
    g: &mut Canvas,
    map: &Projection,
    disks: &[(Vec3, f64)],
    sample: Sample,
    tint: Color,
) {
    let body = sample.body;
    let orbit = sample.orbit();
    let Some(apo) = orbit.apoapsis else { return };
    let far = apo + body.radius();
    let near = orbit.periapsis + body.radius();
    if orbit.periapsis <= body.atmosphere().max(body.terrain_bounds().1)
        || far >= body.soi()
        || far * map.scale_at(body) < 8.
        || body
            .children()
            .iter()
            .any(|b| near < b.orbit_radius() + b.soi() && far > b.orbit_radius() - b.soi())
    {
        return;
    }
    let r = sample.local();
    let v = sample.vel - body.velocity(sample.time);
    let h = r.cross(v);
    let e = v.cross(h) * body.mu().recip() - r.normalized();
    let axis = if e.len() < 1e-10 {
        r.normalized()
    } else {
        e.normalized()
    };
    let major = 0.5 * (far + near);
    let minor = (near * far).sqrt();
    let center =
        map.view_point(body.relative_position(map.origin.body, map.origin.time) - e * major);
    let axes = [
        map.view_vector(axis * major),
        map.view_vector(h.normalized().cross(axis) * minor),
    ];
    map.circle(rect(0., 0., g.w, g.h), center, axes, |a, b| {
        map.orbit_segment(g, disks, a.p, b.p, |g, a, b, hidden| {
            g.line(a, b, 1.4, orbit_color(tint, hidden));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{DOUBLE_CLICK, Frame, Input, test_input};
    use astral_explorers::{craft::Craft, flight::Site};

    const AREA: Rect = rect(340., 80., 1000., 770.);

    fn draw(
        station: &mut StationMap,
        input: &Input,
        flight: Option<&Flight>,
        rows: &[&Row],
        selected: Option<Id>,
    ) -> (Frame, Option<Id>) {
        let mut frame = Frame::default();
        let mut g = Canvas::new(&mut frame, input);
        let hit = station.draw(&mut g, AREA, flight, rows, selected);
        (frame, hit)
    }

    #[test]
    fn filtered_rows_alone_supply_paths_picks_and_focus() {
        let f = Flight::formation(&Craft::default(), Site::Orbit).unwrap();
        let ship = Row {
            id: Id::Ship(0),
            sample: f.sample(),
            icon: Kind::Rocket,
            name: "Pioneer".into(),
            status: f.status,
            grounded: false,
            body: f.body,
            altitude: f.altitude(),
            parts: 1,
            debris_mass: None,
            age: 0.,
            pilot_access: true,
            delete: true,
        };
        let other = Row {
            id: Id::Debris(0),
            icon: Kind::Debris,
            name: "Booster".into(),
            ..ship
        };
        let mut map = StationMap::default();
        let mut i = test_input();
        let (both, _) = draw(&mut map, &i, Some(&f), &[&ship, &other], None);
        assert_eq!(map.icons.len(), 2);
        assert!(distance_sq(map.icons[0].point, map.icons[1].point) > 24. * 24.);
        assert!(both.vertices.iter().any(|v| v.color == alpha(ORBIT, 195)));
        (i.mx, i.my) = map.icons[1].point;
        let (hover, _) = draw(&mut map, &i, Some(&f), &[&ship, &other], None);
        assert!(hover.texts.iter().any(|t| t.text == "Booster"));
        i.pressed = true;
        let (filtered, pick) = draw(&mut map, &i, Some(&f), &[&ship], None);
        assert!(pick.is_none());
        assert!(
            !filtered
                .vertices
                .iter()
                .any(|v| v.color == alpha(MUTED, 155))
        );
        (i.mx, i.my) = map.icons[0].point;
        assert_eq!(
            draw(&mut map, &i, Some(&f), &[&ship], None).1,
            Some(ship.id)
        );
        i.pressed = false;
        draw(&mut map, &i, Some(&f), &[&ship], Some(ship.id));
        assert!(map.focus == Focus::Craft && !map.track.data.samples.is_empty());
        assert!(distance_sq(map.icons[0].point, (AREA.cx(), AREA.cy())) < 1.);
        i.pressed = true;
        let (hidden, hit) = draw(&mut map, &i, Some(&f), &[], Some(ship.id));
        assert!(hit.is_none() && map.selected.is_none() && map.icons.is_empty());
        assert!(map.track.data.samples.is_empty() && map.apsides.is_empty());
        assert!(map.focus == Focus::Body(Body::Earth));
        assert!(!hidden.texts.iter().any(|t| t.text == "Pioneer"));
        assert!(!hidden.vertices.iter().any(|v| v.color == alpha(ORBIT, 195)));

        // The sample alone must not reconnect a hidden pilot to a debris
        // marker, even at identical coordinates and velocity.
        i.pressed = false;
        draw(&mut map, &i, Some(&f), &[&other], Some(other.id));
        assert!(map.track.data.samples.is_empty());
        assert_eq!(map.icons.len(), 1);
    }

    #[test]
    fn empty_station_navigates_worlds_but_ignores_sidebar_wheel() {
        let mut station = StationMap::default();
        let mut i = test_input();
        let (first, _) = draw(&mut station, &i, None, &[], None);
        assert_eq!(&first.scene[16..18], &[AREA.cx(), AREA.cy()]);
        i.mx = 120.;
        i.my = 300.;
        i.scroll = 4.;
        draw(&mut station, &i, None, &[], None);
        i.mx = AREA.cx();
        let (before, _) = draw(&mut station, &i, None, &[], None);
        assert_eq!(first.scene[10], before.scene[10]);
        i.scroll = 0.;
        let (after, _) = draw(&mut station, &i, None, &[], None);
        assert!(after.scene[10] < before.scene[10]);
        i.hits[b']' as usize] = 1;
        draw(&mut station, &i, None, &[], None);
        assert!(station.focus == Focus::Body(Body::Moon));
        i.hits.fill(0);
        i.hits[DOUBLE_CLICK] = 1;
        i.pressed = true;
        i.my = AREA.cy();
        draw(&mut station, &i, None, &[], None);
        assert!(station.focus == Focus::Body(Body::Moon));
        i.mx = AREA.right() - 250.;
        i.my = AREA.y + 22.;
        draw(&mut station, &i, None, &[], None);
        assert!(station.focus == Focus::System);
    }
}
