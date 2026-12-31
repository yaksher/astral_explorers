//! Relative readings use the mass centres until the pilot arms the ports.
use super::*;
use flight::{RelativeMotion, Vec3};

pub(super) const VIOLET: Color = 0xe2a4ffff;

pub(super) fn draw(g: &mut Canvas, mission: &Mission) {
    let f = &mission.run.sim;
    let names = mission.origin.as_deref().map_or(&[][..], |s| s.vessels());
    let solo = if mission.network.is_none() {
        mission
            .chart
            .solo_target(f, crate::chart::Roster::local(mission.origin.as_ref()))
    } else {
        None
    };
    readings(g, f, names, solo);
}

// Camera::submit publishes the local eye, forward, right, up and lens in
// the pilot's east / up / south frame. Test the actual off-centre view,
// independently of the bearing read from the ship's centre.
fn visibility(g: &Canvas, f: &flight::Flight, offset: Vec3) -> &'static str {
    let s = &g.f.scene;
    let axis = |i: usize| Vec3::new(s[i].into(), s[i + 1].into(), s[i + 2].into());
    let eye = axis(20);
    let ray = offset - eye;
    // Only the intervening part of the reference sphere hides the target.
    // Do not count an endpoint in a valley below the datum as an occultation.
    let radius = f.body.radius();
    let from_center = eye + Vec3::Y * (radius + f.center_altitude());
    let along = -from_center.dot(ray);
    let length2 = ray.dot(ray);
    if along > 0. && along < length2 && (from_center + ray * (along / length2)).len() < radius {
        return "OCCULTED";
    }
    let depth = ray.dot(axis(23));
    if depth > 0. && s[34] > 0. {
        let k = f64::from(s[34]) / depth;
        let x = s[32] + (k * ray.dot(axis(26))) as f32;
        let y = s[33] - (k * ray.dot(axis(29))) as f32;
        if rect(0., 0., g.w, g.h).has(x, y) {
            return "IN FRAME";
        }
    }
    "OFFSCREEN"
}

// Use spare space within each cell for larger lettering on small screens.
// Preserve the same 338-point footprint beside the landing and port keys.
fn solo_label(g: &Canvas) -> f32 {
    (8. / g.scale).clamp(11., 14.)
}

fn solo_strip(
    g: &mut Canvas,
    f: &flight::Flight,
    name: &str,
    motion: RelativeMotion,
    x: f32,
    y: f32,
) {
    // Same north and east as the pilot's heading tape. Keep the compass
    // north-up when the camera pans, rolls or moves behind the ship.
    let east = f.east();
    let up = f.up();
    let v = motion.bearing;
    let local = Vec3::new(v.dot(east), v.dot(up), v.dot(east.cross(up)));
    let horizontal = local.x.hypot(local.z);
    let elevation = local.y.atan2(horizontal).to_degrees().round() as i32;
    let state = visibility(g, f, local * motion.range);
    let label = solo_label(g);
    well(g, rect(x + 6., y + 51., 326., 39.));
    let name = fitted_telemetry_name(name, name, 150. * TELEMETRY_NAME_SIZE / label);
    g.txt(x + 13., y + 54., label, VIOLET, NORMAL, name);
    g.txt(
        x + 13.,
        y + 71.,
        label,
        if state == "OCCULTED" { AMBER } else { SILVER },
        BOLD,
        state,
    );
    g.fill(rect(x + 169., y + 56., 1., 29.), METAL);
    let (cx, cy) = (x + 193., y + 70.5);
    g.ring(cx, cy, 14., 1., METAL);
    g.line((cx, cy - 14.), (cx, cy - 11.), 2., SILVER);
    g.txt(x + 221., y + 54., label, SILVER, BOLD, "BRG");
    g.txt(x + 282., y + 54., label, SILVER, BOLD, "ELEV");
    if horizontal > 1e-6 {
        let bearing = local.x.atan2(-local.z);
        let degrees = (bearing.to_degrees().round() as i32).rem_euclid(360);
        let point = |r, angle| radial(cx, cy, r, bearing as f32 - PI * 0.5 + angle);
        g.triangle(point(11., 0.), point(7., 2.45), point(7., -2.45), VIOLET);
        g.txt(
            x + 221.,
            y + 70.,
            15.,
            MINT,
            MONO,
            format_args!("{degrees:03}"),
        );
    } else {
        g.txt(x + 221., y + 70., 15., SILVER, MONO, "---");
    }
    g.txt(
        x + 282.,
        y + 70.,
        15.,
        MINT,
        MONO,
        format_args!("{elevation:+}"),
    );
}

fn readings(
    g: &mut Canvas,
    f: &flight::Flight,
    names: &[astral_explorers::recording::Vessel],
    solo: Option<(&str, RelativeMotion)>,
) {
    let flying = f.status == Status::Flying && !f.grounded();
    if !flying && solo.is_none() {
        return;
    }
    let faces = flying.then(|| f.port_alignment()).flatten();
    let solo = solo.filter(|_| faces.is_none() && !f.docked());
    let (range, closing, cross) = if let Some(p) = faces {
        (p.gap, p.closing, p.offset_magnitude())
    } else if let Some(motion) = solo.map(|(_, m)| m).or_else(|| f.relative_motion()) {
        (motion.range, motion.closing, motion.drift)
    } else {
        return;
    };
    let nearby = faces.and_then(|p| p.nearby_ship);
    let x = g.w * 0.5 - 169.;
    let y = if f.immersion().is_some() || flying && f.air_data().is_some() {
        112.
    } else {
        85.
    };
    let station = f.live_target();
    panel(
        g,
        rect(
            x,
            y,
            338.,
            if solo.is_some() {
                95.
            } else if station.is_some() || nearby.is_some() {
                80.
            } else {
                54.
            },
        ),
    );
    well(g, rect(x + 6., y + 5., 326., 44.));
    if let Some(p) = faces {
        sight::draw(g, f, p, x, y);
    }
    let resolution = if faces.is_some() { 0.0005 } else { 0.005 };
    let radial = if solo.is_none() && closing < -resolution {
        "OPENING"
    } else {
        "CLOSING"
    };
    for (i, (label, value, suffix, ink)) in [
        (
            if faces.is_some() { "PORT GAP" } else { "RANGE" },
            range,
            "",
            VIOLET,
        ),
        (
            radial,
            closing.abs(),
            "/s",
            if faces.is_some_and(|p| !p.closing_in_range()) && !f.docked() {
                AMBER
            } else {
                MINT
            },
        ),
        if faces.is_some() {
            (
                "OFFSET",
                cross,
                "",
                if cross > flight::PortAlignment::GAP_LIMIT {
                    AMBER
                } else {
                    MINT
                },
            )
        } else {
            ("DRIFT", cross, "/s", MINT)
        },
    ]
    .into_iter()
    .enumerate()
    {
        let cx = x + 61. + 108. * i as f32;
        if i > 0 {
            g.fill(rect(cx - 54., y + 10., 1., 34.), METAL);
        }
        if solo.is_some() {
            g.center(cx, y + 8., solo_label(g), SILVER, BOLD, label);
        } else {
            g.center(cx, y + 10., 10., SILVER, BOLD, label);
        }
        let (v, metres) = crate::chart::distance_units(value);
        let sign = if solo.is_some() && i == 1 {
            if closing <= -resolution { "-" } else { "+" }
        } else {
            ""
        };
        let decimals = if faces.is_some() && i == 1 && (0.0005..0.1).contains(&value) {
            3
        } else if v < 100. {
            2
        } else {
            1
        };
        g.center(
            cx,
            y + 24.,
            if solo.is_some() { 15. } else { 14. },
            ink,
            MONO,
            format_args!("{sign}{v:.decimals$} {metres}{suffix}"),
        );
    }
    if let Some((name, motion)) = solo {
        solo_strip(g, f, name, motion, x, y);
    } else if let Some(id) = nearby
        && let Some(peer) = f.ships().nth(id)
    {
        let (status, ink) = if peer.docked() {
            ("PORT MATED", MINT)
        } else if peer.dock_telemetry().is_some_and(|d| d.armed) {
            ("PORT ARMED", MINT)
        } else {
            ("PORT CLOSED", AMBER)
        };
        well(g, rect(x + 6., y + 54., 326., 21.));
        if let Some(v) = names.get(id) {
            let name = fitted_telemetry_name(&v.name, &v.name, 214.);
            g.txt(x + 13., y + 58., TELEMETRY_NAME_SIZE, VIOLET, NORMAL, name);
        } else {
            g.txt(
                x + 13.,
                y + 58.,
                11.,
                VIOLET,
                NORMAL,
                format_args!("Ship {}", id + 1),
            );
        }
        g.right(x + 325., y + 58., 11., ink, MONO, status);
    } else if let Some(t) = station {
        let e = t.electricity();
        let status = if t.docked() {
            "STATION MATED"
        } else if !e.control || t.status == Status::Crashed {
            "STATION NO CONTROL"
        } else if t.dock_telemetry().is_some_and(|d| d.armed) {
            "STATION ARMED"
        } else {
            "STATION CLOSED"
        };
        well(g, rect(x + 6., y + 54., 326., 21.));
        g.txt(x + 13., y + 58., 11., VIOLET, MONO, status);
        let charge = if e.capacity > 0. {
            format!("BAT {:.0}%", 100. * e.charge / e.capacity)
        } else {
            "BAT --".into()
        };
        g.center(x + 172., y + 58., 11., SILVER, MONO, charge);
        let net = e.generation - e.demand;
        g.right(
            x + 325.,
            y + 58.,
            11.,
            if net < 0. { AMBER } else { MINT },
            MONO,
            format_args!("NET {net:+.3} kW"),
        );
    }
}

#[cfg(test)]
#[test]
fn station_strip_and_slow_port_speed_fit_at_both_scales() {
    use crate::{
        platform::{Frame, test_input},
        ui_scale::UiScale,
    };
    use astral_explorers::{craft::Craft, flight::Approach};

    let mut station = flight::Flight::try_new(&Craft::station_visitor()).unwrap();
    station
        .rendezvous_test(&Craft::solar_station(), Approach::Station)
        .unwrap();
    let mut ordinary = flight::Flight::try_new(&Craft::docking_trainer()).unwrap();
    ordinary
        .rendezvous_test(&Craft::docking_trainer(), Approach::Dock)
        .unwrap();

    for scale in [UiScale::MIN, UiScale::MAX] {
        let input = test_input();
        let mut frame = Frame::default();
        let mut g = Canvas::scaled(&mut frame, &input, scale);
        readings(&mut g, &station, &[], None);
        g.f.active_labels = g.text_count;
        let labels = &frame.texts[..frame.active_labels];
        let find = |text: &str| labels.iter().find(|t| t.text == text).unwrap();
        let status = find("STATION ARMED");
        let battery = labels.iter().find(|t| t.text.starts_with("BAT ")).unwrap();
        let power = labels.iter().find(|t| t.text.starts_with("NET ")).unwrap();
        assert!(power.text.ends_with(" kW"));
        let right =
            |t: &crate::platform::Text| t.x + crate::platform::measure(&t.text, t.size, t.font);
        assert!(right(status) < battery.x);
        assert!(right(battery) < power.x);
        assert!(find("0.075 m/s").y < status.y);
        for (title, value) in [
            ("PORT ETA", "20.0 s"),
            ("MISS", "0.0 cm"),
            ("DRIFT", "0.00 m/s"),
            ("TILT", "0.0 deg"),
            ("SPIN", "0.00 rad/s"),
        ] {
            assert!(right(find(title)) < find(value).x);
            assert!(right(find(value)) < find("PORT GAP").x);
        }
        assert!(find("J").x > 256. * scale.factor());
        assert!(right(find("L")) < find("DRIFT").x);
        assert!(find("U").y < find("J").y && find("O").y > find("J").y);

        let mut frame = Frame::default();
        let mut g = Canvas::scaled(&mut frame, &input, scale);
        readings(&mut g, &ordinary, &[], None);
        g.f.active_labels = g.text_count;
        assert!(
            !frame.texts[..frame.active_labels]
                .iter()
                .any(|t| t.text.starts_with("STATION ") || t.text.starts_with("BAT "))
        );
    }
}

#[test]
fn solo_sight_names_the_other_ship_and_never_assumes_consent() {
    use crate::{
        platform::{Frame, measure, test_input},
        ui_scale::UiScale,
    };
    use astral_explorers::{
        craft::Craft,
        flight::{DockState, Site},
        recording::Vessel,
    };

    let mut f = flight::Flight::formation(&Craft::solar_station(), Site::Orbit).unwrap();
    f.add_ship(&Craft::station_visitor(), Site::Orbit).unwrap();
    f.focus_ship(1).unwrap();
    assert!(f.dock_command(DockState::Armed));
    let mut names = [Vessel::default(), Vessel::default()];
    names[1].name = "Wide ".repeat(9);
    for status in ["PORT CLOSED", "PORT ARMED"] {
        for scale in [UiScale::MIN, UiScale::MAX] {
            let input = test_input();
            let mut frame = Frame::default();
            let mut g = Canvas::scaled(&mut frame, &input, scale);
            readings(&mut g, &f, &names, None);
            let labels = &g.f.texts[..g.text_count];
            let id = labels.iter().find(|t| t.text.starts_with("Wide ")).unwrap();
            let info = labels.iter().find(|t| t.text == status).unwrap();
            assert!(id.x + measure(&id.text, id.size, id.font) < info.x);
            assert!(labels.iter().any(|t| t.text == "BEHIND"));
            assert!(labels.iter().all(|t| !t.text.starts_with("STATION ")));
        }
        f.focus_ship(1).unwrap();
        f.dock_command(DockState::Armed);
        f.focus_ship(1).unwrap();
    }
}

#[cfg(test)]
impl Mission {
    // Exercise the complete KFS payload, including the pilot's camera and
    // chart pose. A session-only comparison would miss view-state changes.
    pub(crate) fn solo_cue_save(&self) -> Vec<u8> {
        use crate::mission::save;
        let mut session = self.origin.as_ref().unwrap().preview((*self.run).clone());
        session.command(Command::Suspend(true));
        save::encode(&session, &save::Display::capture(self)).unwrap()
    }
}

#[test]
fn solo_cue_uses_the_camera_lens_but_bearings_stay_north_up() {
    use crate::platform::{Frame, measure, test_input};
    use crate::ui_scale::UiScale;
    use astral_explorers::craft::Craft;
    let mut f = flight::Flight::try_new(&Craft::default()).unwrap();
    f.orbit_test();
    let east = f.east();
    let north = f.up().cross(east);
    let name = "Width".repeat(9);
    for scale in [UiScale::MIN, UiScale::MAX] {
        let mut input = test_input();
        (input.width, input.height) = (960., 720.);
        for (offset, closing, direction, elev, speed, state) in [
            (east * 100., 2.5, "090", "+0", "+2.50 m/s", "IN FRAME"),
            (east * -100., -2.5, "270", "+0", "-2.50 m/s", "OFFSCREEN"),
            (
                north * 100. + east,
                0.,
                "001",
                "+0",
                "+0.00 m/s",
                "OFFSCREEN",
            ),
            (f.up() * 100., -0.01, "---", "+90", "-0.01 m/s", "OFFSCREEN"),
            (
                f.pos * -2.,
                87_654.,
                "---",
                "-90",
                "+87.65 km/s",
                "OCCULTED",
            ),
        ] {
            let mut frame = Frame::default();
            let mut g = Canvas::scaled(&mut frame, &input, scale);
            // Look east from 10 m behind the pilot with an offset lens.
            g.f.scene[20..35].copy_from_slice(&[
                -10.,
                0.,
                0.,
                1.,
                0.,
                0.,
                0.,
                0.,
                1.,
                0.,
                1.,
                0.,
                g.w * 0.7,
                g.h * 0.4,
                700.,
            ]);
            let motion = RelativeMotion {
                range: offset.len(),
                bearing: offset.normalized(),
                closing,
                drift: 4.25,
            };
            readings(&mut g, &f, &[], Some((&name, motion)));
            let labels = &g.f.texts[..g.text_count];
            for expected in [direction, elev, speed, "4.25 m/s", "CLOSING", state] {
                assert!(
                    labels.iter().any(|t| t.text == expected),
                    "missing {expected}"
                );
            }
            assert!(labels.iter().any(|t| t.text.ends_with("...")));
            let left = (g.w / 2. - 169.) * g.scale;
            for t in labels {
                let end = t.x + measure(&t.text, t.size, t.font);
                assert!(t.x >= left && end <= left + 338. * g.scale);
                assert!(t.size >= 5.8, "small label {} at {scale:?}", t.text);
                for other in labels {
                    if other.x > t.x && (other.y - t.y).abs() <= 2. * g.scale {
                        assert!(end < other.x, "{} overlaps {}", t.text, other.text);
                    }
                }
            }
        }
    }
}
