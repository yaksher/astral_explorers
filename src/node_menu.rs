//! Alternate controls on a maneuver hub. A revolution belongs to the
//! incoming patch, which can be quite different from the live ship's orbit.
use super::*;

#[derive(Clone, Copy, Default)]
pub(super) struct OrbitMenu {
    previous: Option<f64>,
    next: Option<f64>,
}

impl Planner {
    pub(super) fn orbit_menu(&mut self, f: &Flight) -> Option<OrbitMenu> {
        if self.selected < self.upcoming {
            return None;
        }
        let i = self.selected.checked_sub(self.first)?;
        let path = &self.track.data;
        let state = path.nodes.get(i)?;
        let Some(period) = state.incoming_period else {
            return Some(OrbitMenu::default()); // Delete still works on open arcs.
        };
        let time = state.sample.time;
        let incoming = path.patches.iter().take_while(|p| p.burns <= i).count();
        let start = path.samples[path.patches[incoming - 1].samples.start].time;
        let earlier = time - period;
        let previous = (earlier >= start
            && earlier >= f.time
            && (i == 0 || earlier > self.nodes[self.selected - 1].time))
            .then_some(earlier);
        let later = time + period;
        let mut next = None;
        if later.is_finite()
            && self
                .nodes
                .get(self.selected + 1)
                .is_none_or(|n| later < n.time)
        {
            // The moon may intercept a bound coast before the next pass.
            // Probe the delayed plan in the idle drag buffer, excluding later
            // burns. Require the same incoming patch and a reachable hub.
            let preview = &mut self.nodes[self.first..=self.selected];
            preview[i].time = later;
            self.drag_path.forecast(f, preview);
            preview[i].time = time;
            let probe = &self.drag_path.data;
            if probe.nodes.len() == i + 1
                && probe.patches.iter().take_while(|p| p.burns <= i).count() == incoming
            {
                next = Some(later);
            }
        }
        Some(OrbitMenu { previous, next })
    }
}

impl OrbitMenu {
    // Fan the three actions toward the chart interior at the screen edges.
    pub(super) fn bounds((x, y): Point, area: Rect) -> Rect {
        let left = (x - 100.).clamp(node_controls::PANEL.right() + 6., area.right() - 204.);
        let top = if y >= area.y + 96. { y - 96. } else { y };
        rect(left, top, 200., 96.)
    }

    pub(super) fn draw(
        self,
        g: &mut Canvas,
        area: Rect,
        hub: Point,
        node: Maneuver,
        now: f64,
    ) -> (bool, Action) {
        let r = Self::bounds(hub, area);
        let side = if hub.1 == r.y { 1. } else { -1. };
        let mut action = Action::None;
        let mut captured = false;
        let buttons = [
            (-64., "-1 ORBIT", self.previous.filter(|&time| time >= now)),
            (64., "+1 ORBIT", self.next),
            (0., "DELETE", None),
        ]
        .map(|(dx, label, time)| {
            let remove = dx == 0.;
            let x = r.cx() + dx;
            let y = hub.1 + side * if remove { 56. } else { 36. };
            let color = if remove {
                RED
            } else if time.is_some() {
                BLUE
            } else {
                0x67788bff
            };
            g.line(hub, (x, y), 4., DARK);
            g.line(hub, (x, y), 1.5, color);
            (dx, label, time, x, y, color)
        });
        for (dx, label, time, x, y, color) in buttons {
            let remove = dx == 0.;
            let enabled = time.is_some() || remove;
            let caption = rect(x - 33., y + side * 26. - 9., 66., 18.);
            let hover = distance_sq((x, y), (g.mx, g.my)) <= 18. * 18. || g.over(caption);
            captured |= hover;
            let edge = if hover && enabled { WHITE } else { color };
            g.circle(x, y, 17., DARK);
            g.circle(x, y, 15., mix(color, INK, 0.55));
            g.circle(x, y - 1.5, 13.5, mix(color, WHITE, 0.42));
            g.circle(x, y, 13., color);
            if hover && enabled {
                g.ring(x, y, 15., 1.5, WHITE);
            }
            if remove {
                for d in [-5.5, 5.5] {
                    g.line((x - 5.5, y - d), (x + 5.5, y + d), 3., INK);
                }
            } else {
                g.line((x - 7., y), (x + 7., y), 3., INK);
                if dx > 0. {
                    g.line((x, y - 7.), (x, y + 7.), 3., INK);
                }
            }
            g.rounded(caption, 4., DARK);
            g.center(
                x,
                caption.y + 2.,
                11.,
                if enabled { edge } else { DIM },
                BOLD,
                label,
            );
            if hover && g.i.pressed && enabled {
                action = match time {
                    Some(time) => Action::Edit(Maneuver { time, ..node }),
                    None => Action::Remove,
                };
            }
        }
        (captured, action)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, Input, test_input};
    use astral_explorers::{craft::Craft, flight::EARTH_G};
    use std::f64::consts::TAU;

    const RADIUS: f64 = EARTH_RADIUS + 180_000.;
    const MU: f64 = EARTH_G * EARTH_RADIUS * EARTH_RADIUS;

    fn parking_orbit() -> Flight {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.launch();
        f.set_throttle(0.);
        f.pos = Vec3::Y * RADIUS;
        f.vel = Vec3::X * (MU / RADIUS).sqrt();
        f
    }

    fn node(time: f64, prograde: f64) -> Maneuver {
        Maneuver {
            time,
            prograde,
            ..Default::default()
        }
    }

    #[test]
    fn orbit_buttons_use_the_incoming_patch_and_stop_at_other_burns() {
        let f = parking_orbit();
        let mut p = Planner::default();
        p.insert(node(100., 100.));
        p.insert(node(400., 3500.));
        p.refresh(&f, true);
        let a = 1. / (2. / RADIUS - (f.vel.len() + 100.).powi(2) / MU);
        let period = TAU * (a.powi(3) / MU).sqrt();
        let menu = p.orbit_menu(&f).unwrap();
        assert!(menu.previous.is_none());
        assert!((menu.next.unwrap() - 400. - period).abs() < 1e-8);
        p.selected = 0;
        assert!(p.orbit_menu(&f).unwrap().next.is_none());
        p.insert(node(500., 0.));
        p.refresh(&f, true);
        // The 3500 m/s impulse sent the craft onto an escape trajectory.
        assert!(p.track.data.nodes[2].incoming_period.is_none());
        assert!(p.orbit_menu(&f).unwrap().next.is_none());
    }

    #[test]
    fn a_lunar_encounter_interrupts_the_next_revolution() {
        let f = parking_orbit();
        let mut p = Planner::default();
        p.insert(node(900., 3150.));
        p.insert(node(1000., 0.));
        p.refresh(&f, true);
        assert!(p.track.data.nodes[1].incoming_period.is_some());
        assert!(p.track.data.samples.iter().any(|s| s.body == Body::Moon));
        assert!(p.orbit_menu(&f).unwrap().next.is_none());
    }

    #[test]
    fn right_click_selects_without_rotating_and_orbit_buttons_keep_the_burn() {
        let f = parking_orbit();
        let initial = (f.time, f.pos, f.vel, f.mass());
        let area = rect(210., 105., 925., 500.);
        let frame = Reference::new(&f, Focus::Body(Body::Earth));
        let mut camera = MapCamera::default();
        let map = camera.view(area, Focus::Body(Body::Earth), frame, &f, &[], true);
        let mut p = Planner::default();
        let burn = Maneuver {
            normal: 15.,
            radial: -2.,
            ..node(370., 30.)
        };
        p.insert(burn);
        p.refresh(&f, true);
        p.track.layout(frame);
        let hub = p.marker(0, &map).unwrap().hub.p;
        let click = |p: &mut Planner, camera: &mut MapCamera, (mx, my), right: bool| {
            p.refresh(&f, false);
            p.track.layout(frame);
            let mut output = Frame::default();
            let input = Input {
                mx,
                my,
                right_pressed: right,
                right_down: right,
                pressed: !right,
                down: !right,
                ..test_input()
            };
            let mut g = Canvas::new(&mut output, &input);
            let action = p.interact(
                &mut g,
                Interaction {
                    area,
                    map: &map,
                    frame,
                    base: &Track::default(),
                    coast_pick: None,
                    f: &f,
                    warping: true,
                    over_vessel: false,
                    apsis_hover: None,
                },
                camera,
            );
            assert!(!camera.dragging());
            (action, output)
        };
        let (action, menu) = click(&mut p, &mut camera, hub, true);
        assert!(matches!(action, MapAction::Cancel));
        let button = |name| {
            let t = menu.texts.iter().find(|t| t.text == name).unwrap();
            (t.x + 10., t.y + 5.)
        };
        click(&mut p, &mut camera, button("-1 ORBIT"), false);
        assert_eq!(p.nodes, [burn]);
        let (action, _) = click(&mut p, &mut camera, button("+1 ORBIT"), false);
        assert!(matches!(action, MapAction::Cancel));
        assert!((p.nodes[0].time - burn.time - f.orbit().period.unwrap()).abs() < 1e-8);
        assert_eq!(
            Maneuver {
                time: burn.time,
                ..p.nodes[0]
            },
            burn
        );
        click(&mut p, &mut camera, button("-1 ORBIT"), false);
        assert!((p.nodes[0].time - burn.time).abs() < 1e-8);
        // A click on the underlying path only dismisses the open menu.
        let path = map.project(p.track.points[1]).unwrap();
        click(&mut p, &mut camera, path, false);
        assert!(p.menu.is_none());
        assert_eq!(p.nodes.len(), 1);
        click(&mut p, &mut camera, hub, true);
        assert!(p.menu.is_some());
        click(&mut p, &mut camera, hub, true);
        assert!(p.menu.is_none());
        click(&mut p, &mut camera, hub, true);
        let (action, _) = click(&mut p, &mut camera, button("DELETE"), false);
        assert!(matches!(action, MapAction::Cancel));
        assert!(!p.active());
        assert_eq!(initial, (f.time, f.pos, f.vel, f.mass()));
    }
}
