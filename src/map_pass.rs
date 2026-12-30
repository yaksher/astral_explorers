//! Only refresh the numerical search when a path changes or the minimum
//! has gone by. Camera and countdown updates only project two positions.
use super::*;
use astral_explorers::flight::{ClosestPass, PassError};
use map_camera::Projection;

struct Saved {
    revisions: [u64; 2],
    result: Result<ClosestPass, PassError>,
}

#[derive(Default)]
pub(super) struct Passes {
    coast: Option<Saved>,
    planned: Option<Saved>,
    pinned: [bool; 2],
}

fn update(slot: &mut Option<Saved>, pilot: &Track, target: &Track, from: f64) {
    let revisions = [pilot.revision, target.revision];
    if let Some(old) = slot
        && old.revisions == revisions
        && match &old.result {
            Ok(pass) => pass.steady || pass.at[0].time >= from,
            Err(_) => true,
        }
    {
        return;
    }
    *slot = Some(Saved {
        revisions,
        result: pilot.data.closest_pass(&target.data, from),
    });
}

fn row(w: f32, i: usize) -> Rect {
    rect(w - 195., 523. + 68. * i as f32, 171., 63.)
}

pub(super) fn clear_button(w: f32) -> Rect {
    rect(w - 78., 493., 54., 27.)
}

impl Passes {
    pub fn update(&mut self, now: f64, pilot: &Track, target: &Track, planner: &Planner) {
        update(&mut self.coast, pilot, target, now);
        if let Some(n) = planner.preview_start() {
            let from = planner.track.data.nodes[n - 1].sample.time;
            update(&mut self.planned, &planner.track, target, from);
        } else {
            self.planned = None;
        }
    }
    pub fn input(&mut self, g: &Canvas) {
        for (i, slot) in [&self.coast, &self.planned].into_iter().enumerate() {
            if slot.as_ref().is_none_or(|s| s.result.is_err()) {
                self.pinned[i] = false;
            } else if g.i.right_pressed && g.over(row(g.w, i)) {
                self.pinned[i] = !self.pinned[i];
            }
        }
    }
    pub fn panel(&self, g: &mut Canvas, now: f64, comparison: Option<&str>) {
        let h = if self.planned.is_some() { 173. } else { 105. };
        if let Some(name) = comparison {
            g.rounded(rect(g.w - 205., 489., 191., h + 4.), 5., 0x171d22ef);
            g.txt(g.w - 194., 492., 10., WHITE, BOLD, "CLOSEST APPROACH");
            g.txt(
                g.w - 194.,
                504.,
                13.,
                TARGET,
                BOLD,
                crate::center::fit(name, 112., 13., BOLD),
            );
            key(g, clear_button(g.w), "CLEAR", false);
        } else {
            g.rounded(rect(g.w - 205., 493., 191., h), 5., 0x171d22ef);
            g.txt(g.w - 190., 502., 12., WHITE, BOLD, "CLOSEST APPROACH");
        }
        for (i, (slot, name, color)) in [
            (&self.coast, "COAST", ORBIT),
            (&self.planned, "AFTER BURN", PLAN),
        ]
        .into_iter()
        .enumerate()
        {
            let Some(entry) = slot.as_ref() else { continue };
            let r = row(g.w, i);
            let (x, y, right) = (r.x + 9., r.y, r.right() - 9.);
            well(g, r);
            let color = if self.pinned[i] {
                g.fill(r.inset(1.), alpha(MUTED, 24));
                mix(color, MUTED, 0.48)
            } else {
                if g.over(r) {
                    g.fill(r.inset(1.), alpha(color, 25));
                }
                color
            };
            g.txt(x, y + 7., 10., color, BOLD, name);
            let p = match &entry.result {
                Ok(p) => p,
                Err(e) => {
                    let reason = match e {
                        PassError::NoSharedCoast => "No shared coast",
                        PassError::SearchLimit => "Search limit",
                        PassError::InvalidArc => "Path unavailable",
                    };
                    g.txt(x, y + 30., 13., MUTED, NORMAL, reason);
                    continue;
                }
            };
            let eta = (p.at[0].time - now).max(0.);
            if p.steady || eta < 0.05 || p.at[0].time == p.window[1] {
                let state = if p.steady {
                    "STEADY"
                } else if eta < 0.05 {
                    "NOW"
                } else {
                    "AT LIMIT"
                };
                g.right(right, y + 7., 10., WHITE, BOLD, state);
            } else if eta < 6000. {
                let ticks = (eta * 10.).round() as u32;
                g.right(
                    right,
                    y + 5.,
                    12.,
                    WHITE,
                    MONO,
                    format_args!("T-{:02}:{:02}.{}", ticks / 600, ticks / 10 % 60, ticks % 10),
                );
            } else {
                let t = eta.round() as u64;
                g.right(
                    right,
                    y + 5.,
                    11.,
                    WHITE,
                    MONO,
                    format_args!("-{:02}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60),
                );
            }
            let (distance, unit) = if p.range < 1. {
                (p.range * 1000., "mm")
            } else {
                distance_units(p.range)
            };
            let (speed, v_unit) = if p.speed < 1000. {
                (p.speed, "m/s")
            } else {
                (p.speed * 0.001, "km/s")
            };
            g.txt(x, y + 25., 10., MUTED, BOLD, "CENTRES");
            g.right(
                right,
                y + 21.,
                15.,
                TARGET,
                MONO,
                format_args!("{distance:.2} {unit}"),
            );
            g.txt(x, y + 44., 10., MUTED, BOLD, "REL. SPEED");
            g.right(
                right,
                y + 42.,
                13.,
                WHITE,
                MONO,
                format_args!("{speed:.2} {v_unit}"),
            );
        }
    }
    pub fn markers(
        &self,
        g: &mut Canvas,
        map: &Projection,
        pilot: &Track,
        target: &Track,
        plan: &Track,
        foreground: bool,
    ) {
        for (i, (slot, track, color)) in [(&self.coast, pilot, ORBIT), (&self.planned, plan, PLAN)]
            .into_iter()
            .enumerate()
        {
            let Some(Saved {
                result: Ok(pass),
                revisions,
            }) = slot
            else {
                continue;
            };
            let hot = self.pinned[i] || g.over(row(g.w, i));
            // A node edit between the two layers can rebuild the track
            // before the updated path is laid out on the next frame.
            if hot != foreground
                || *revisions != [track.revision, target.revision]
                || pass.steady
                || pass.at[0].time == pass.window[1]
                || !hot && pass.at[0].time == pass.window[0]
            {
                continue;
            }
            let [a, b] = pass.at.map(|s| map.origin.position(s));
            let (u, v) = (map.project(a), map.project(b));
            if hot
                && ((a - b).len() - pass.range).abs() < 0.01
                && let Some((p, q)) = map.segment(g, map.view_point(a), map.view_point(b))
            {
                g.line(p, q, 1.1, alpha(WHITE, 180));
            }
            let size = if hot { 10. } else { 6. };
            // Put simultaneous pairs on opposite sides of the orbit so
            // coast and burn cues can coincide without hiding one another.
            for (point, sign, ink) in [(u, -1., color), (v, 1., TARGET)] {
                let Some((x, y)) = point else { continue };
                if !rect(-24., -24., g.w + 48., g.h + 48.).has(x, y) {
                    continue;
                }
                let dx = if i == 0 { -1. } else { 1. };
                let tip = (x + dx * 4., y + sign * 4.);
                let left = (tip.0 + dx * size, tip.1 + sign * size * 0.2);
                let right = (tip.0 + dx * size * 0.2, tip.1 + sign * size);
                let r = if ink == TARGET { 16. } else { 22. };
                let ink = if self.pinned[i] {
                    mix(ink, MUTED, 0.48)
                } else {
                    ink
                };
                if hot {
                    g.ring(x, y, r, 4., DARK);
                    g.ring(x, y, r, 2., ink);
                }
                for (w, c) in [(4.8, DARK), (2.4, ink)] {
                    g.line(tip, left, w, c);
                    g.line(tip, right, w, c);
                }
            }
        }
    }
}

#[test]
fn rendezvous_passes_follow_node_edits_and_expire_on_contact() {
    use crate::platform::{Frame, test_input};
    use astral_explorers::{craft::Craft, flight::Approach};
    let mut f = Flight::try_new(&Craft::decode(include_str!("../examples/vernier.craft")).unwrap())
        .unwrap();
    f.rendezvous_test(&Craft::decode("KSP7 0 AaBaDa").unwrap(), Approach::Closing)
        .unwrap();
    let mut chart = Chart::default();
    let mut output = Frame::default();
    let input = test_input();
    let mut draw = |chart: &mut Chart, f: &Flight| {
        let mut g = Canvas::new(&mut output, &input);
        g.mx = row(g.w, 1).cx();
        g.my = row(g.w, 1).cy();
        chart.draw(&mut g, f, false);
        assert!(
            g.f.texts[..g.text_count]
                .iter()
                .any(|t| t.text == "CLOSEST APPROACH")
        );
        let coast = chart.passes.coast.as_ref().unwrap();
        (coast.revisions, coast.result.unwrap())
    };
    let (revisions, coast) = draw(&mut chart, &f);
    assert!(chart.passes.planned.is_none() && coast.range < 0.02);
    chart.add_node(Maneuver {
        time: 5.,
        normal: 1.,
        ..Default::default()
    });
    chart.camera.set_view(60., 35., 4.);
    assert_eq!(draw(&mut chart, &f).0, revisions);
    let planned = chart.passes.planned.as_ref().unwrap().result.unwrap();
    assert!((planned.range - 17.858).abs() < 0.001, "{planned:?}");
    chart.add_node(Maneuver {
        time: 10.,
        normal: -1.,
        ..Default::default()
    });
    assert_eq!(draw(&mut chart, &f).0, revisions);
    let changed = chart.passes.planned.as_ref().unwrap().result.unwrap();
    assert!(changed.range < 6.);
    f.time_warp_to(60., 10.);
    assert!(f.last_collision.is_some());
    let (_, after) = draw(&mut chart, &f);
    assert_eq!(after.window[0], f.time);
    assert!(chart.passes.planned.is_none());
}
