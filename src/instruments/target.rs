//! Relative readings use the mass centres until the pilot arms the ports.
use super::*;

pub(super) const VIOLET: Color = 0xe2a4ffff;

pub(super) fn draw(
    g: &mut Canvas,
    f: &flight::Flight,
    names: &[astral_explorers::recording::Vessel],
) {
    if f.status != Status::Flying || f.grounded() {
        return;
    }
    let faces = f.port_alignment();
    let (range, closing, cross) = if let Some(p) = faces {
        (p.gap, p.closing, p.offset_magnitude())
    } else if let Some(motion) = f.relative_motion() {
        (motion.range, motion.closing, motion.drift)
    } else {
        return;
    };
    let nearby = faces.and_then(|p| p.nearby_ship);
    let x = g.w * 0.5 - 169.;
    let y = if f.immersion().is_some() || f.air_data().is_some() {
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
            if station.is_some() || nearby.is_some() {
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
    let radial = if closing < -resolution {
        "OPENING"
    } else {
        "CLOSING"
    };
    for (i, (label, value, unit, ink)) in [
        (
            if faces.is_some() { "PORT GAP" } else { "RANGE" },
            range,
            "m",
            VIOLET,
        ),
        (
            radial,
            closing.abs(),
            "m/s",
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
                "m",
                if cross > flight::PortAlignment::GAP_LIMIT {
                    AMBER
                } else {
                    MINT
                },
            )
        } else {
            ("DRIFT", cross, "m/s", MINT)
        },
    ]
    .into_iter()
    .enumerate()
    {
        let cx = x + 61. + 108. * i as f32;
        if i > 0 {
            g.fill(rect(cx - 54., y + 10., 1., 34.), METAL);
        }
        g.center(cx, y + 10., 10., SILVER, BOLD, label);
        let (v, prefix) = if value >= 1e6 {
            (value * 1e-6, "M")
        } else if value >= 1000. {
            (value * 1e-3, "k")
        } else {
            (value, "")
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
            14.,
            ink,
            MONO,
            format_args!("{v:.decimals$} {prefix}{unit}"),
        );
    }
    if let Some(id) = nearby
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
        draw(&mut g, &station, &[]);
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
        draw(&mut g, &ordinary, &[]);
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
            draw(&mut g, &f, &names);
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
