//! Instrument cues are derived from the same physical slot as the plume.
//! A coasting drive can retain energy after its fuel valve has closed.
use super::trajectory::CYAN;
use super::*;
use astral_explorers::craft::EngineRole;
use flight::{Body, Flight, PartSupply};

pub(super) fn state(
    f: &Flight,
    slot: usize,
    supply: PartSupply,
    thrust: f64,
) -> (&'static str, Color) {
    let part = f.display_group().instances[slot];
    let spec = part.part.spec();
    let drive = f.engine_response(slot).unwrap_or_default();
    let lit = thrust > 0.;
    let requested = f.throttle > 0. && supply.role != EngineRole::Reaction;
    if f.part_heat(slot).is_some_and(|h| h.damage >= 1.)
        || f.impact_damage().get(slot).is_some_and(|&d| d >= 100)
    {
        return ("FAILED", RED);
    }
    if supply.limiter == 0. {
        return ("DISABLED", MUTED);
    }
    if f.status == Status::Pad || !part.exposed {
        return ("STAGED", SILVER);
    }
    if !supply.enabled {
        return ("INACTIVE", SILVER);
    }
    if lit {
        return if supply.intake < 0.999 {
            ("AIR LIMITED", AMBER)
        } else if spec.prop_installation().is_some() {
            ("RUNNING", LAMP)
        } else {
            ("FIRING", LAMP)
        };
    }
    if !supply.supplied {
        return ("NO FUEL", AMBER);
    }
    let atm = f.pressure_atm();
    if atm == 0. {
        return ("ATMOSPHERE ONLY", AMBER);
    }
    if f.body != Body::Earth {
        return ("NO OXYGEN", AMBER);
    }
    if f.engine_rating(slot).thrust <= 0. {
        if requested && drive > 0.005 {
            return ("FLAMEOUT", RED);
        }
        if let (Some(e), Some(air)) = (spec.air_envelope(), f.air_data()) {
            if e.min_mach > 0. && air.mach <= e.min_mach {
                return ("BOOST REQUIRED", AMBER);
            }
            if air.mach >= e.max_mach {
                return ("TOO FAST", AMBER);
            }
            if atm <= e.min_atm {
                return ("LOW PRESSURE", AMBER);
            }
            if atm >= e.max_atm {
                return ("HIGH PRESSURE", AMBER);
            }
        }
        return ("NO USABLE AIR", AMBER);
    }
    if requested {
        if supply.intake <= 0. {
            return ("NO INTAKE AIR", AMBER);
        }
        return ("STARTING", MINT);
    }
    if drive >= 0.005 || f.propeller_hz(slot).is_some_and(|hz| hz * 60. >= 0.5) {
        ("COASTING", SILVER)
    } else {
        ("IDLE", MINT)
    }
}

// Keep delivery and limits visible while accelerating on a booster.
// Prefer the unit delivering the most thrust. Show residual response
// after cutoff only when no high-speed unit is actually producing thrust.
pub(super) fn draw(g: &mut Canvas, f: &Flight) -> bool {
    let Some(air) = f.air_data() else {
        return false;
    };
    let mut output = f.engine_outputs();
    let Some((i, thrust)) = f
        .display_group()
        .instances
        .iter()
        .enumerate()
        .filter(|(_, p)| p.part.spec().airbreathing && crate::air_power::high_speed(p.part.spec()))
        .map(|(i, _)| (i, output(i)))
        .max_by(|(a, left), (b, right)| {
            left.total_cmp(right).then_with(|| {
                let drive = |i| f.engine_response(i).unwrap_or_default();
                drive(*a).total_cmp(&drive(*b))
            })
        })
    else {
        return false;
    };
    let s = f.display_group().instances[i].part.spec();
    let e = s.air_envelope().unwrap();
    let drive = f.engine_response(i).unwrap_or_default();
    let (status, color) = state(f, i, f.part_supply(i).unwrap(), thrust);
    let y = 105.;
    g.rounded(rect(-6., y, 262., 160.), 5., 0x10161def);
    lamp(g, 22., y + 18., color);
    g.txt(
        32.,
        y + 10.,
        12.,
        WHITE,
        BOLD,
        format_args!("{}  #{:02}", s.label, f.part_id(i).unwrap() + 1),
    );
    g.right(238., y + 11., 11., color, BOLD, status);
    for d in [34., 95., 135.] {
        g.fill(rect(17., y + d, 221., 1.), 0xffffff21);
    }
    g.txt(
        18.,
        y + 43.,
        16.,
        MINT,
        MONO,
        format_args!("M {:.2}", air.mach),
    );
    g.right(
        238.,
        y + 43.,
        16.,
        MINT,
        MONO,
        format_args!("{:.4} atm", f.pressure_atm()),
    );
    g.txt(
        18.,
        y + 70.,
        12.,
        SILVER,
        MONO,
        format_args!("M {}-{}", e.min_mach, e.max_mach),
    );
    g.right(
        238.,
        y + 70.,
        12.,
        SILVER,
        MONO,
        format_args!("{}-{} atm", e.min_atm, e.max_atm),
    );
    g.txt(
        18.,
        y + 106.,
        12.,
        WHITE,
        BOLD,
        format_args!("RESPONSE  {:.0}%", drive * 100.),
    );
    g.right(
        238.,
        y + 102.,
        18.,
        if thrust > 0. { CYAN } else { SILVER },
        MONO,
        format_args!("{:.2} kN", thrust / 1000.),
    );
    g.txt(18., y + 141., 11., MUTED, BOLD, "MAP  M");
    g.right(238., y + 140., 12., SILVER, NORMAL, "Unpowered forecast");
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        air_power::tests::{design, start},
        platform::{Frame, measure, test_input},
        ui_scale::UiScale,
    };
    use astral_explorers::craft::Part;

    #[test]
    fn air_hardware_shows_boost_air_shortage_fire_and_cutoff_at_both_scales() {
        for (engine, duct) in [
            (Part::DartRamjet, Part::ConeInlet),
            (Part::ArrowScramjet, Part::RampInlet),
        ] {
            let check = |f: &Flight, expected: &str| {
                let thrust = f.engine_output(2);
                let (code, _) = state(f, 2, f.part_supply(2).unwrap(), thrust);
                assert_eq!(code, expected, "{engine:?}");
                for scale in [UiScale::MIN, UiScale::MAX] {
                    let mut frame = Frame::default();
                    let input = test_input();
                    let mut g = Canvas::scaled(&mut frame, &input, scale);
                    assert!(draw(&mut g, f));
                    let texts = &g.f.texts[..g.text_count];
                    assert!(texts.iter().any(|t| t.text == expected));
                    assert!(
                        texts
                            .iter()
                            .any(|t| t.text == format!("{:.2} kN", thrust / 1000.))
                    );
                    for row in texts.chunks_exact(2) {
                        let right =
                            |i: usize| row[i].x + measure(&row[i].text, row[i].size, row[i].font);
                        assert!(
                            right(0) < row[1].x && right(1) <= 239. * g.scale,
                            "{} / {}",
                            row[0].text,
                            row[1].text
                        );
                    }
                }
            };
            let mut f = Flight::try_new(&design(engine, Some(duct))).unwrap();
            check(&f, "STAGED");
            f.launch();
            check(&f, "BOOST REQUIRED");
            start(&mut f, 0.35);
            check(&f, "FIRING");
            f.set_throttle(0.);
            check(&f, "COASTING");
            let mut wrong = Flight::try_new(&design(engine, Some(Part::RootInlet))).unwrap();
            start(&mut wrong, 1.);
            check(&wrong, "NO INTAKE AIR");
        }
    }
}
