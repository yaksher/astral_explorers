//! Pilot readouts use the active airframe, independent of the navball reference.
use super::*;
use flight::Vec3;

// Project local up onto the plane normal to the nose. A low right wing
// means a right bank. At a vertical attitude there is no bank reference.
fn bank(up: Vec3, nose: Vec3, right: Vec3) -> Option<f64> {
    let down = -right.dot(up);
    let top = right.cross(nose).dot(up);
    let span = down.hypot(top);
    (span.is_finite() && span > 1e-6).then(|| down.atan2(top))
}

pub(super) struct Panel {
    speed: f64,
    bank: Option<f64>,
    rpm: Option<f64>,
    multiple: bool,
}

impl Panel {
    pub(super) fn sample(f: &flight::Flight) -> Option<Self> {
        let air = f.air_data()?;
        let parts = &f.display_group().instances;
        if !parts.iter().any(|p| p.wing.is_some()) {
            return None;
        }
        // Keep the panel through cutoff. Show the fastest attached shaft
        // when there are several, even if it is only spinning down.
        let mut count = 0;
        let mut rpm: Option<f64> = None;
        for (i, p) in parts.iter().enumerate() {
            if p.part.spec().prop_installation().is_some() {
                count += 1;
                if let Some(speed) = f.propeller_hz(i).map(|hz| hz * 60.)
                    && speed.is_finite()
                    && speed >= 0.
                {
                    rpm = Some(rpm.map_or(speed, |max| max.max(speed)));
                }
            }
        }
        (count > 0).then(|| Self {
            speed: air.speed,
            bank: bank(f.up(), f.direction(), f.right()),
            rpm,
            multiple: count > 1,
        })
    }

    pub(super) fn draw(&self, g: &mut Canvas) {
        let y = 105.;
        g.rounded(rect(-6., y, 262., 135.), 5., 0x10161def);
        for (i, label) in [
            "AIRSPEED",
            "BANK",
            if self.multiple {
                "FASTEST PROP"
            } else {
                "PROPELLER"
            },
        ]
        .into_iter()
        .enumerate()
        {
            let top = y + 34. * i as f32;
            g.txt(18., top + 13., 11., SILVER, BOLD, label);
            g.fill(rect(17., top + 36., 221., 1.), 0xffffff21);
        }
        if self.speed.is_finite() && self.speed >= 0. {
            g.right(
                238.,
                y + 8.,
                19.,
                CYAN,
                MONO,
                format_args!("{:.1} m/s", self.speed),
            );
        } else {
            g.right(238., y + 8., 19., DIM, MONO, "--");
        }
        if let Some(angle) = self.bank {
            // Seen from behind, with a fixed horizon and a dorsal tick.
            let (dy, dx) = (angle as f32).sin_cos();
            let (x, h) = (102., y + 53.);
            g.line((x - 21., h), (x + 21., h), 1., METAL);
            g.line(
                (x - 12. * dx, h - 12. * dy),
                (x + 12. * dx, h + 12. * dy),
                2.,
                MINT,
            );
            g.line((x, h), (x + 6. * dy, h - 6. * dx), 2., MINT);
            let deg = angle.to_degrees().round() as i32;
            match deg.abs() {
                0 => g.right(238., y + 43., 16., MINT, MONO, "LEVEL"),
                180 => g.right(238., y + 43., 16., MINT, MONO, "INVERTED"),
                n => {
                    let side = if deg > 0 { "R" } else { "L" };
                    g.right(
                        238.,
                        y + 43.,
                        16.,
                        MINT,
                        MONO,
                        format_args!("{side} {n} deg"),
                    );
                }
            }
        } else {
            g.right(238., y + 43., 16., DIM, MONO, "--");
        }
        if let Some(rpm) = self.rpm {
            g.right(238., y + 77., 16., MINT, MONO, format_args!("{rpm:.0} rpm"));
        } else {
            g.right(238., y + 77., 16., DIM, MONO, "--");
        }
        g.txt(18., y + 113., 11., MUTED, BOLD, "MAP  M");
        g.right(238., y + 112., 12., SILVER, NORMAL, "Unpowered forecast");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Departure,
        platform::{Frame, measure, test_input},
        ui_scale::UiScale,
    };
    use astral_explorers::craft::{Craft, Part};

    #[test]
    fn signed_bank_follows_the_lower_wing_at_both_scales() {
        // Eastbound, with local up +Y and the right wing along +Z.
        for (angle, expected) in [
            (0., "LEVEL"),
            (35., "R 35 deg"),
            (-128., "L 128 deg"),
            (180., "INVERTED"),
        ] {
            let (s, c) = f64::to_radians(angle).sin_cos();
            let roll = bank(Vec3::Y, Vec3::X, Vec3::new(0., -s, c)).unwrap();
            assert!((roll.to_degrees() - angle).abs() < 1e-9);
            let panel = Panel {
                speed: 103.2,
                bank: Some(roll),
                rpm: Some(2400.),
                multiple: true,
            };
            for scale in [UiScale::MIN, UiScale::MAX] {
                let mut frame = Frame::default();
                let input = test_input();
                let mut g = Canvas::scaled(&mut frame, &input, scale);
                panel.draw(&mut g);
                let find = |text: &str| g.f.texts.iter().find(|t| t.text == text).unwrap();
                for (label, reading) in [
                    ("AIRSPEED", "103.2 m/s"),
                    ("BANK", expected),
                    ("FASTEST PROP", "2400 rpm"),
                    ("MAP  M", "Unpowered forecast"),
                ] {
                    let (a, b) = (find(label), find(reading));
                    assert!(a.x + measure(&a.text, a.size, a.font) < b.x);
                    assert!(b.x + measure(&b.text, b.size, b.font) <= 239. * g.scale);
                }
            }
        }
    }

    #[test]
    fn missing_data_does_not_claim_level_or_stopped() {
        assert_eq!(bank(Vec3::Y, Vec3::Y, Vec3::X), None);
        assert_eq!(bank(Vec3::ZERO, Vec3::X, Vec3::Z), None);
        assert_eq!(bank(Vec3::new(f64::NAN, 0., 0.), Vec3::X, Vec3::Z), None);
        let mut frame = Frame::default();
        Panel {
            speed: f64::NAN,
            bank: None,
            rpm: None,
            multiple: false,
        }
        .draw(&mut Canvas::new(&mut frame, &test_input()));
        assert_eq!(frame.texts.iter().filter(|t| t.text == "--").count(), 3);
    }

    #[test]
    fn runway_prop_flight_uses_live_shaft_speed_through_shutdown_and_keeps_map() {
        let craft = Craft::decode(include_str!("../../examples/caravan-pusher.craft")).unwrap();
        let editor = Editor::with_design(craft, "Prop", true);
        let mut m = Mission::depart(&editor, Departure::Runway, false).unwrap();
        let render = |m: &mut Mission| {
            let mut frame = Frame::default();
            m.draw_instruments(&mut Canvas::new(&mut frame, &test_input()));
            frame.texts.into_iter().map(|t| t.text).collect::<Vec<_>>()
        };
        let idle = render(&mut m);
        assert!(idle.contains(&"GEAR".into()) && idle.contains(&"FIXED".into()));
        assert!(!idle.contains(&"GEAR  G".into()));
        assert!(idle.contains(&"LEVEL".into()) && idle.contains(&"0 rpm".into()));
        m.run.sim.set_throttle(1.);
        m.run.sim.step(1.);
        let powered = Panel::sample(&m.run.sim).unwrap().rpm.unwrap();
        assert!(powered > 1000.);
        m.run.sim.set_throttle(0.);
        m.run.sim.step(0.1);
        m.run.sim.reference = Reference::Orbit;
        let f = &m.run.sim;
        let before = (f.time, f.pos, f.vel, f.coast_epoch());
        let rpm = f.propeller_hz(3).unwrap() * 60.;
        let speed = f.air_data().unwrap().speed;
        assert!((speed - f.reference_velocity().len()).abs() > 100.);
        assert!(speed > 0. && rpm > 0. && rpm < powered);
        let labels = render(&mut m);
        assert!(labels.contains(&format!("{rpm:.0} rpm")));
        assert!(labels.contains(&format!("{speed:.1} m/s")));
        assert!(
            !labels
                .iter()
                .any(|s| s.contains("IMPACT") || s == "APOAPSIS")
        );
        let f = &m.run.sim;
        assert_eq!(before, (f.time, f.pos, f.vel, f.coast_epoch()));
        m.hud.help = true;
        assert!(!render(&mut m).contains(&"AIRSPEED".into()));
        m.hud.help = false;
        m.view = View::Map;
        assert!(!render(&mut m).contains(&"AIRSPEED".into()));
        let mut vacuum = flight::Flight::try_new(&editor.craft).unwrap();
        vacuum.orbit_test_at(flight::Body::Moon);
        assert!(vacuum.air_data().is_none());
        assert!(Panel::sample(&vacuum).is_none());
    }

    #[test]
    fn ordinary_jets_and_wingless_propellers_keep_the_trajectory() {
        let jet = flight::Flight::runway(&Editor::plane_bench().craft).unwrap();
        assert!(Panel::sample(&jet).is_none());
        let mut craft = Craft::empty();
        for p in [Part::WrenProp, Part::WrenCabin, Part::DoveLfFuselage] {
            craft.insert(p, craft.stack_len()).unwrap();
        }
        let mut m = Mission::new(&Editor::with_design(craft, "Bare", false)).unwrap();
        assert!(Panel::sample(&m.run.sim).is_none());
        let mut frame = Frame::default();
        m.landing_instruments(&mut Canvas::new(&mut frame, &test_input()), true);
        assert!(frame.texts.iter().any(|t| t.text == "NONE"));
        assert!(!frame.texts.iter().any(|t| t.text == "FIXED"));
    }
}
