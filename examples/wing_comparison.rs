//! Compare whole Survey Planes with 7 m² per main panel at 10 km.
//! Run with no arguments for the reference cases, or pass MACH LIFT_N.
//! Trim matches lift and zero aerodynamic pitch moment about the wet CG.
use astral_explorers::{
    craft::{Craft, Part, Wing},
    flight::wind::{Reading, Tunnel, Wind},
};
use std::{
    env,
    f64::consts::FRAC_PI_2,
    io::{self, Write},
};

type Trim = Result<Option<(Wind, Reading)>, &'static str>;

// Look for a rising lift crossing before bisecting. Near stall, lift at the
// upper end of the sweep can be lower than the requested value.
fn match_lift(tunnel: &mut Tunnel, mut wind: Wind, target: f64) -> Trim {
    let mut lower = None;
    for deg in -20..=20 {
        wind.incidence = f64::from(deg).to_radians();
        if tunnel.sample(0, wind)?.lift < target {
            lower = Some(wind.incidence);
            continue;
        }
        let Some(mut lo) = lower.take() else { continue };
        let mut hi = wind.incidence;
        for _ in 0..42 {
            wind.incidence = (lo + hi) * 0.5;
            let r = tunnel.sample(0, wind)?;
            if (r.lift - target).abs() < 1e-6 {
                if r.stalled == 0 {
                    return Ok(Some((wind, r)));
                }
                break;
            }
            if r.lift < target {
                lo = wind.incidence;
            } else {
                hi = wind.incidence;
            }
        }
    }
    Ok(None)
}

fn trim(tunnel: &mut Tunnel, flow: Wind, target: f64) -> Trim {
    // Bracket pitch only between adjacent controls that can both deliver
    // the requested lift. Saturation and stall can leave gaps in this range.
    let mut previous = None;
    for step in -100..=100 {
        let control = f64::from(step) / 100.;
        let Some((w, r)) = match_lift(tunnel, Wind { control, ..flow }, target)? else {
            previous = None;
            continue;
        };
        if r.pitch.abs() < 1e-4 {
            return Ok(Some((w, r)));
        }
        if let Some((mut lo, pitch)) = previous
            && pitch * r.pitch < 0.
        {
            let mut hi = control;
            for _ in 0..32 {
                let control = (lo + hi) * 0.5;
                let Some((w, r)) = match_lift(tunnel, Wind { control, ..flow }, target)? else {
                    break;
                };
                if r.pitch.abs() < 1e-4 {
                    return Ok(Some((w, r)));
                }
                if pitch * r.pitch > 0. {
                    lo = control;
                } else {
                    hi = control;
                }
            }
        }
        previous = Some((control, r.pitch));
    }
    Ok(None)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = env::args().skip(1).collect();
    let cases = match args.as_slice() {
        [] => vec![
            (0.3, 8000.),
            (0.8, 26400.),
            (1.05, 26400.),
            (1.2, 26400.),
            (2., 26400.),
        ],
        [mach, lift] => {
            let (m, n) = (mach.parse::<f64>()?, lift.parse::<f64>()?);
            if !(m > 0. && m <= 100. && n.is_finite()) {
                return Err("Expected Mach in (0, 100] and finite lift in newtons".into());
            }
            vec![(m, n)]
        }
        _ => return Err("Usage: wing_comparison [MACH LIFT_N]".into()),
    };
    let mut craft = Craft::decode(include_str!("survey-plane.craft"))?;
    let index = craft
        .check()
        .instances()
        .iter()
        .find(|v| v.wing.is_some_and(|w| w.preset == Part::SurveyWing))
        .ok_or("Missing Survey wing")?
        .index;
    let mut config = craft.config(index).unwrap();
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "planform,span_m,root_m,tip_m,sweep_deg,altitude_m,mach,target_lift_n,status,incidence_deg,control,lift_n,drag_n,pitch_nm,lift_to_drag"
    )?;
    // The stock tail limits sweep. At 60 degrees the bay rejects the fit.
    for (shape, root_cm, tip_cm, sweep_deg) in [
        ("rectangle", 140, 140, 0),
        ("triangle", 280, 0, 0),
        ("triangle", 280, 0, 23),
        ("triangle", 280, 0, 45),
    ] {
        let wing = Wing {
            span_cm: 500,
            root_cm,
            tip_cm,
            sweep_deg,
            ..config.wing.unwrap()
        };
        config.wing = Some(wing);
        craft.set_config(index, config)?;
        let mut tunnel = Tunnel::new(&craft.check())?;
        for &(mach, target) in &cases {
            let flow = Wind {
                mach,
                altitude: 10_000.,
                roll: FRAC_PI_2,
                ..Wind::default()
            };
            write!(
                out,
                "{shape},{},{},{},{sweep_deg},{},{mach},{target},",
                wing.span(),
                wing.root(),
                wing.tip(),
                flow.altitude
            )?;
            match trim(&mut tunnel, flow, target)? {
                Some((w, r)) => writeln!(
                    out,
                    "trimmed,{:.6},{:.8},{:.3},{:.3},{:.6},{:.6}",
                    w.incidence.to_degrees(),
                    w.control,
                    r.lift,
                    r.drag,
                    r.pitch,
                    r.lift / r.drag
                )?,
                None => writeln!(out, "no_attached_trim,,,,,,")?,
            }
        }
    }
    out.flush()?;
    Ok(())
}
