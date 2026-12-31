//! Read-only presentation of installed engine maps and current feed state.
use astral_explorers::craft::{AirClass, Spec};

pub(crate) fn high_speed(spec: &Spec) -> bool {
    matches!(
        spec.air_class(),
        Some(AirClass::Ramjet | AirClass::Scramjet)
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use astral_explorers::{
        craft::{Craft, Part},
        flight::{EARTH_RADIUS, Flight, Vec3},
    };

    // Controlled atmospheric starts isolate ignition from booster staging.
    // All subsequent acceleration, allocation, pressure and fuel are live.
    pub(crate) fn design(engine: Part, inlet: Option<Part>) -> Craft {
        let mut craft = Craft::empty();
        for p in [Part::SwiftCockpit, Part::SparFuselage, engine] {
            craft.insert(p, craft.stack_len()).unwrap();
        }
        if let Some(inlet) = inlet {
            craft.attach(inlet, 1, 90, 0, 2).unwrap();
        }
        craft
    }

    pub(crate) fn start(f: &mut Flight, command: f64) {
        let ram = f.display_group().instances[2].part.spec().air_class() == Some(AirClass::Ramjet);
        let (alt, speed) = if ram {
            (13_000., 900.)
        } else {
            (18_000., 1540.)
        };
        f.set_autopilot(false);
        f.launch();
        f.pos = Vec3::Y * (EARTH_RADIUS + alt);
        f.vel = f.body.surface_velocity(f.pos) + f.direction() * speed;
        f.set_throttle(command);
        for _ in 0..12 {
            f.step(1. / 60.);
        }
    }

    #[test]
    #[ignore = "export native hangar and powered flight KFRs to ASTRAL_DUCT_CAPTURE"]
    fn air_hardware_views() {
        use crate::{Game, platform, touch_gesture::Delta, ui_scale::UiScale};
        let prefix = std::env::var("ASTRAL_DUCT_CAPTURE").unwrap();
        for (part, inlet) in [
            (Part::DartRamjet, Part::ConeInlet),
            (Part::LanceRamjet, Part::SpikeInlet),
            (Part::ArrowScramjet, Part::RampInlet),
            (Part::MeteorScramjet, Part::WedgeInlet),
        ] {
            let mut game = Game::default();
            game.open_bench(true);
            game.editor.replace(design(part, Some(inlet)));
            let mut input = platform::test_input();
            input.width = 1800.;
            input.height = 1125.;
            input.dt = 0.;
            let export = |game: &mut Game, name: &str| {
                let frame = platform::test_record(game, &input);
                std::fs::write(
                    format!("{prefix}-{}-{name}.kfr", part.spec().label),
                    frame.encode().unwrap(),
                )
                .unwrap();
            };
            let (az, el, zoom) = game.editor.touch_camera_values();
            let nose = matches!(part, Part::DartRamjet | Part::ArrowScramjet);
            let target = if nose { -2.28 } else { -0.87 };
            game.editor.touch_camera(Delta {
                orbit_x: ((az - target) / 0.008) as f32,
                orbit_y: ((0.36 - el) / 0.007) as f32,
                pinch: (1.39 / zoom).ln(),
                ..Delta::default()
            });
            game.editor
                .filter_parts(part.spec().air_class().unwrap().label())
                .unwrap();
            export(&mut game, "bay");
            if !nose {
                continue;
            }
            game.editor.capture_config(2).unwrap();
            game.ui_scale = UiScale::MAX;
            export(&mut game, "fit");
            for (name, inlet, throttle) in [
                ("partial", Some(inlet), 0.35),
                ("full", Some(inlet), 1.),
                ("starved", Some(Part::RootInlet), 1.),
            ] {
                let mut game = Game::default();
                game.editor.replace(design(part, inlet));
                game.launch();
                let m = game.mission();
                start(&mut m.run.sim, throttle);
                let f = &m.run.sim;
                println!(
                    "{} {name} {:.3} M {:.5} atm {:.3} N {:.3} drive {:.3} intake",
                    part.spec().label,
                    f.air_data().unwrap().mach,
                    f.pressure_atm(),
                    f.engine_output(2),
                    f.engine_response(2).unwrap(),
                    f.part_supply(2).unwrap().intake
                );
                assert_eq!(f.engine_output(2) > 0., name != "starved");
                m.camera.set_view("free", 1.8).unwrap();
                export(&mut game, name);
            }
        }
    }
}
