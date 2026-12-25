//! The same coast and selected maneuver as the map. Only an actual event
//! on the current patch gets a time next to its osculating altitude.
use super::*;
use flight::{Maneuver, Sample, Vec3};
use std::fmt;

struct Clock(f64);
impl fmt::Display for Clock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let t = self.0.abs().ceil() as u64;
        if t >= 360_000 {
            write!(f, "{}d {:02}h", t / 86400, t / 3600 % 24)
        } else {
            write!(f, "{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60)
        }
    }
}

// Tenths of a second matter on short burns. Round once before
// splitting minutes and seconds so a carry never reads 00:60.0.
struct BurnClock(f64);
impl fmt::Display for BurnClock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ticks = (self.0.abs() * 10.).round() as u64;
        if ticks < 36_000 {
            write!(
                f,
                "{:02}:{:02}.{}",
                ticks / 600,
                ticks / 10 % 60,
                ticks % 10
            )
        } else {
            Clock(self.0).fmt(f)
        }
    }
}

struct Altitude(Option<f64>);
impl fmt::Display for Altitude {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            None => write!(f, "Unbound"),
            Some(m) if m.abs() < 1e3 => write!(f, "{m:.0} m"),
            Some(m) if m.abs() < 1e8 => write!(f, "{:.1} km", m / 1e3),
            Some(m) => write!(f, "{:.2} Mm", m / 1e6),
        }
    }
}

const CYAN: Color = 0x54efffff;
const VIOLET: Color = 0xc6a0ffff;

fn apsis(g: &mut Canvas, y: f32, apo: bool, altitude: Option<f64>, eta: Option<f64>) {
    let color = if altitude.is_some_and(|m| m < 0.) {
        RED
    } else {
        CYAN
    };
    let sign = if apo { 1. } else { -1. };
    let cy = y + 20.;
    g.triangle(
        (24., cy - sign * 5.),
        (19., cy + sign * 4.),
        (29., cy + sign * 4.),
        color,
    );
    g.txt(
        37.,
        y + 5.,
        11.,
        SILVER,
        BOLD,
        if apo { "APOAPSIS" } else { "PERIAPSIS" },
    );
    if let Some(seconds) = eta {
        g.txt(
            37.,
            y + 20.,
            12.,
            MINT,
            MONO,
            format_args!("T- {}", Clock(seconds)),
        );
    } else {
        g.txt(37., y + 20., 12., DIM, MONO, "--:--:--");
    }
    g.right(238., y + 9., 17., color, MONO, Altitude(altitude));
}

fn event(g: &mut Canvas, y: f32, label: &str, color: Color, seconds: f64) {
    g.fill(rect(17., y, 221., 1.), 0xffffff21);
    lamp(g, 24., y + 15., color);
    g.txt(37., y + 9., 11., color, BOLD, label);
    g.right(
        238.,
        y + 6.,
        14.,
        color,
        MONO,
        format_args!("T- {}", Clock(seconds)),
    );
}

impl Mission {
    pub(super) fn trajectory(&self, g: &mut Canvas) {
        let f = &self.run.sim;
        // Glyphs are submitted on top of every panel, including help.
        if self.hud.help {
            return;
        }
        let coast = self.chart.coast();
        let apsides = coast.patches[0].apsides;
        let next_body = coast
            .patches
            .get(1)
            .map(|patch| coast.samples[patch.samples.start]);
        let orbit = f.orbit();
        let y = 105.;
        let rows = u8::from(next_body.is_some()) + u8::from(coast.impact.is_some());
        g.rounded(
            rect(-6., y, 262., 114. + 34. * f32::from(rows)),
            5.,
            0x10161def,
        );
        let eta = |s: Sample| (s.time - f.time).max(0.);
        apsis(g, y + 2., true, orbit.apoapsis, apsides.apo.map(eta));
        apsis(
            g,
            y + 42.,
            false,
            Some(orbit.periapsis),
            apsides.peri.map(eta),
        );
        g.fill(rect(17., y + 84., 221., 1.), 0xffffff21);
        g.txt(19., y + 92., 10., MUTED, BOLD, "INC");
        g.right(
            99.,
            y + 91.,
            12.,
            SILVER,
            MONO,
            format_args!("{:.1} deg", orbit.inclination),
        );
        g.txt(118., y + 92., 10., MUTED, BOLD, "PERIOD");
        if let Some(t) = orbit.period {
            g.right(238., y + 91., 12., SILVER, MONO, Clock(t.round()));
        } else {
            g.right(238., y + 91., 12., DIM, MONO, "--");
        }
        let mut row = y + 110.;
        if let Some(s) = next_body {
            let (body, action) = if f.body.parent() == Some(s.body) {
                (f.body, "EXIT")
            } else {
                (s.body, "ENTRY")
            };
            event(
                g,
                row,
                &format!("{} {action}", body.name().to_uppercase()),
                VIOLET,
                eta(s),
            );
            row += 34.;
        }
        if let Some(s) = coast.impact {
            event(
                g,
                row,
                &format!("{} IMPACT", s.body.name().to_uppercase()),
                RED,
                eta(s),
            );
        }
    }

    pub(super) fn maneuver(&mut self, g: &mut Canvas) {
        let Some((index, node)) = self.chart.selected_node() else {
            self.hud.burn = None;
            return;
        };
        let f = &self.run.sim;
        let remaining = node.time - f.time;
        let planned = node.magnitude();
        let target = self.chart.target().map(|(_, v)| v);
        let marker = planned < 1e-6;
        // Lock the inertial goal on the first powered step. The forecast
        // itself continues to update under thrust, even across staging.
        let active = self
            .hud
            .burn
            .filter(|b| b.selection == (index, node) && b.baseline != f.thrust_delta_v);
        let dv = active.map_or(planned, |b| b.residual(f.thrust_delta_v));
        let duration = f.burn_time(dv);
        let lead = remaining - 0.5 * duration.unwrap_or_default();
        if active.is_none() {
            // Start sampling a minute before the suggested burn so that
            // an earlier launch or transfer doesn't drain a future gauge.
            self.hud.burn = target
                .filter(|_| !marker && lead <= 60.)
                .map(|goal| BurnProgress {
                    selection: (index, node),
                    baseline: f.thrust_delta_v,
                    goal,
                });
        }
        let r = maneuver_panel(g.w, g.h);
        let (x, y, right) = (r.x + 12., r.y, r.right() - 12.);
        let unavailable = target.is_none() && remaining >= 0. && active.is_none();
        let ink = if unavailable || marker {
            MUTED
        } else if duration.is_none() {
            AMBER
        } else {
            0xb4f653ff
        };
        let fraction = if marker || unavailable {
            0.
        } else {
            (dv / planned) as f32
        };
        skin::burn_arc(g, fraction, ink);
        g.rounded(r, 6., 0x10161def);
        direction::symbol(g, x + 8., y + 15., 9., Hold::Maneuver, BLUE, 1.6);
        g.txt(
            x + 23.,
            y + 9.,
            11.,
            SILVER,
            BOLD,
            format_args!("MANEUVER {}", index + 1),
        );
        let remove = remove_maneuver(g.w, g.h);
        let hot = g.over(remove);
        g.rounded(remove, 4., if hot { 0x8b4237ff } else { 0x49332fff });
        for side in [-1., 1.] {
            g.line(
                (remove.cx() - 4., remove.cy() - 4. * side),
                (remove.cx() + 4., remove.cy() + 4. * side),
                1.9,
                if hot { WHITE } else { RED },
            );
        }
        well(g, rect(r.x + 6., y + 31., r.w - 12., 35.));
        g.center(r.cx(), y + 36., 20., ink, MONO, format_args!("{dv:.1} m/s"));
        g.txt(x, y + 77., 11., SILVER, BOLD, "NODE");
        let sign = if remaining >= 0. { '-' } else { '+' };
        g.right(
            right,
            y + 73.,
            15.,
            if remaining >= 0. { BLUE } else { AMBER },
            MONO,
            format_args!("T{sign} {}", BurnClock(remaining)),
        );
        g.fill(rect(x, y + 97., right - x, 1.), 0xffffff21);
        if marker || unavailable || duration.is_none() {
            let label = if marker {
                "TIME MARKER"
            } else if unavailable {
                "OUTSIDE FORECAST"
            } else {
                "STAGE LIMIT"
            };
            g.center(r.cx(), y + 120., 12., ink, BOLD, label);
        } else if let Some(seconds) = duration {
            g.txt(
                x,
                y + 108.,
                11.,
                SILVER,
                BOLD,
                if active.is_some() {
                    "BURN LEFT"
                } else {
                    "EST. BURN"
                },
            );
            g.right(
                right,
                y + 105.,
                14.,
                MINT,
                MONO,
                format_args!("{seconds:.1} s"),
            );
            if active.is_some() {
                g.txt(x, y + 133., 11., SILVER, BOLD, "PLANNED");
                g.right(
                    right,
                    y + 130.,
                    13.,
                    SILVER,
                    MONO,
                    format_args!("{planned:.1} m/s"),
                );
            } else {
                g.txt(
                    x,
                    y + 133.,
                    11.,
                    SILVER,
                    BOLD,
                    if lead >= 0. { "START IN" } else { "LATE BY" },
                );
                g.right(
                    right,
                    y + 130.,
                    14.,
                    if lead > 5. { MINT } else { AMBER },
                    MONO,
                    BurnClock(lead),
                );
            }
        }
    }
}

/// HUD-only measurement. Never rewrite a plan or steer the spacecraft.
#[derive(Clone, Copy)]
pub(super) struct BurnProgress {
    selection: (usize, Maneuver),
    baseline: Vec3,
    goal: Vec3,
}

impl BurnProgress {
    fn residual(self, current: Vec3) -> f64 {
        (self.goal - (current - self.baseline)).len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{Frame, test_input};

    fn render(m: &mut Mission) -> Vec<String> {
        let mut frame = Frame::default();
        let mut input = test_input();
        input.dt = 0.;
        m.draw(
            &mut Canvas::new(&mut frame, &input),
            0.,
            &mut None,
            &mut Default::default(),
        );
        frame.texts.into_iter().map(|t| t.text).collect()
    }

    #[test]
    fn both_views_share_the_measured_burn_through_cutoff_and_node_time() {
        let mut editor = Editor::default();
        editor.craft.set_config(9, Default::default()).unwrap();
        let mut m = Mission::new(&editor).unwrap();
        m.run.sim.orbit_test();
        m.run.sim.set_throttle(0.);
        let node = Maneuver {
            time: 2.,
            prograde: 75.,
            ..Default::default()
        };
        m.chart.add_node(node);
        let initial = render(&mut m);
        assert!(initial.contains(&"75.0 m/s".into()));
        assert!(initial.contains(&"EST. BURN".into()));
        let goal = m.chart.target().unwrap().1;
        let before = m.run.sim.thrust_delta_v;
        m.run.sim.set_throttle(0.5);
        m.advance(0.5);
        m.view = View::Map;
        let map = render(&mut m);
        let remaining = (goal - (m.run.sim.thrust_delta_v - before)).len();
        assert!(remaining > 0. && remaining < 74.);
        let expected = format!("{remaining:.1} m/s");
        assert!(map.contains(&expected) && map.contains(&"BURN LEFT".into()));
        assert!(map.contains(&"PLANNED".into()));
        assert_eq!(m.chart.selected_node(), Some((0, node)));
        m.run.sim.set_throttle(0.);
        m.advance(2.);
        m.view = View::Pilot;
        let after = render(&mut m);
        assert!(after.contains(&expected) && after.contains(&"T+ 00:00.5".into()));
        m.chart.add_node(Maneuver {
            time: 20.,
            normal: 12.,
            ..Default::default()
        });
        let next = render(&mut m);
        assert!(next.contains(&"12.0 m/s".into()) && !next.contains(&"BURN LEFT".into()));
        m.run.sim.set_throttle(0.75);
        m.advance(0.5);
        render(&mut m);
        let active = m.hud.burn.unwrap();
        assert!(active.residual(m.run.sim.thrust_delta_v) > 12.);
    }

    #[test]
    fn maneuver_close_button_deletes_only_the_selected_node_in_both_views() {
        use crate::ui_scale::UiScale;
        for view in [View::Pilot, View::Map] {
            for scale in [UiScale::MIN, UiScale::MAX] {
                let mut m = Mission::new(&Editor::default()).unwrap();
                m.run.sim.orbit_test();
                m.view = view;
                let first = Maneuver {
                    time: 50.,
                    prograde: 10.,
                    ..Default::default()
                };
                m.chart.add_node(first);
                m.chart.add_node(Maneuver {
                    time: 250.,
                    ..Default::default()
                });
                assert!(render(&mut m).contains(&"TIME MARKER".into()));
                let mut input = test_input();
                input.dt = 0.;
                input.pressed = true;
                let k = scale.factor();
                let r = remove_maneuver(input.width / k, input.height / k);
                (input.mx, input.my) = (r.cx() * k, r.cy() * k);
                let mut frame = Frame::default();
                let mut g = Canvas::scaled(&mut frame, &input, scale);
                assert!(m.flight_control_pressed(&g));
                m.draw(&mut g, 0., &mut None, &mut Default::default());
                assert_eq!(m.chart.selected_node(), Some((0, first)));
                assert!(m.burn_vector.is_some());
                assert!(render(&mut m).contains(&"MANEUVER 1".into()));
                m.draw(&mut g, 0., &mut None, &mut Default::default());
                assert!(m.chart.selected_node().is_none() && m.burn_vector.is_none());
                assert!(!render(&mut m).iter().any(|s| s.starts_with("MANEUVER ")));
            }
        }
    }

    #[test]
    fn flight_refreshes_apsides_and_node_without_visiting_map() {
        let editor = Editor::lunar();
        let mut m = Mission::new(&editor).unwrap();
        assert!(!render(&mut m).iter().any(|s| s.contains("IMPACT")));
        m.run.sim.launch();
        m.run.sim.step(660.);
        // Stay within the S-II residual before the next stage cut.
        let node = Maneuver {
            time: m.run.sim.time + 20.28,
            prograde: 20.,
            ..Default::default()
        };
        m.chart.add_node(node);
        let f = &m.run.sim;
        let before = (f.time, f.pos, f.vel, f.mass(), f.coast_epoch());
        let labels = render(&mut m);
        let f = &m.run.sim;
        assert_eq!(before, (f.time, f.pos, f.vel, f.mass(), f.coast_epoch()));
        let apsides = m.chart.coast().patches[0].apsides;
        for s in [apsides.apo.unwrap(), apsides.peri.unwrap()] {
            assert!(labels.contains(&format!("T- {}", Clock(s.time - f.time))));
        }
        assert!(labels.contains(&"T- 00:20.3".to_string()));
        assert!(labels.contains(&"START IN".to_string()));
        assert!(
            f.burn_time(node.prograde)
                .is_some_and(|t| t > 0. && t < 10.)
        );
        assert!(f.burn_time(1e5).is_none());
        let target = m.chart.target().unwrap();
        assert_eq!(target.0, node.time);
        m.advance(21.);
        assert!(render(&mut m).contains(&"T+ 00:00.7".to_string()));
        assert_eq!(m.chart.target(), Some(target));
    }

    #[test]
    fn countdowns_use_reachable_events_and_recompute_during_ascent() {
        let editor = Editor::lunar();
        let mut m = Mission::new(&editor).unwrap();
        m.run.sim.launch();
        m.advance(42.);
        let ascent = render(&mut m);
        assert!(ascent.contains(&"EARTH IMPACT".to_string()));
        assert!(ascent.contains(&"--:--:--".to_string()));
        while m.run.sim.time < 660. && m.run.running() {
            m.advance(1.);
        }
        let orbit = render(&mut m);
        assert!(
            !orbit.iter().any(|s| s.contains("IMPACT")),
            "{:?} t={} {} {orbit:?}",
            m.run.sim.status,
            m.run.sim.time,
            m.run.sim.guidance()
        );
        while m.run.sim.time < 1800. && m.run.running() {
            m.advance(1.);
        }
        let transfer = render(&mut m);
        assert!(transfer.contains(&"MOON ENTRY".to_string()));
        // The transfer would fly by the Moon without the approach correction.
        assert!(m.chart.coast().impact.is_none());
        while m.run.sim.body != flight::Body::Moon && m.run.sim.time < 420_000. {
            m.advance_preview(420_000.);
        }
        m.advance(120.);
        let arrival = render(&mut m);
        assert!(
            arrival.contains(&"MOON IMPACT".to_string()),
            "{arrival:?} {}",
            m.run.sim.guidance()
        );
        let eta = m.chart.coast().impact.unwrap().time - m.run.sim.time;
        assert!(arrival.contains(&format!("T- {}", Clock(eta))));
        m.view = View::Map;
        let labels = render(&mut m);
        assert!(labels.contains(&Clock(eta).to_string()));
        assert!(
            !labels
                .iter()
                .any(|s| matches!(s.as_str(), "MOON ENTRY" | "MOON EXIT"))
        );
    }
}
