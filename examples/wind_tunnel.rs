//! Write the frozen flight-model curves to stdout. An optional .craft
//! path replaces the included launch vehicle. Stage indices are zero based.
use astral_explorers::{
    craft::Craft,
    flight::wind::{Tunnel, Wind},
};
use std::{
    env, fs,
    io::{self, Write},
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let craft = match env::args_os().nth(1) {
        Some(path) => Craft::decode(&fs::read_to_string(path)?)?,
        None => Craft::default(),
    };
    let report = craft.check();
    let mut tunnel = Tunnel::new(&report)?;
    let mut out = io::BufWriter::new(io::stdout().lock());
    writeln!(
        out,
        "stage,altitude_m,propellant_fraction,mass_kg,mach,re_per_m,incidence_deg,roll_deg,control,gear_down,q_pa,speed_m_s,drag_n,lift_n,pitch_nm,d_pitch_d_alpha_nm_rad,fx_n,fy_n,fz_n,mx_nm,my_nm,mz_nm,heat_w,stall_mask,model"
    )?;
    for (row, group) in report.groups.iter().enumerate().rev() {
        let gear = group.instances.iter().any(|p| p.part.gear());
        let tail = group
            .instances
            .iter()
            .any(|p| (p.part.spec().fins && p.exposed) || p.part.spec().control_surface);
        // Keep the legacy Kestrel sweep unchanged. A survey plane needs the
        // vertical incidence plane to load its horizontal wings (and the
        // lateral plane for the dorsal tail).
        let rolls: &[f64] = if group.instances.iter().any(|p| p.part.spec().wing_area > 0.) {
            &[0., 90.]
        } else {
            &[0.]
        };
        for &roll in rolls {
            for (control, gear_down) in [(0., false), (-1., false), (1., false), (0., true)] {
                if (control != 0. && !tail) || (gear_down && !gear) {
                    continue;
                }
                for mach in [0.3, 0.8, 1., 1.2, 2., 5.] {
                    for deg in (-20..=20).step_by(2) {
                        let incidence = (deg as f64).to_radians();
                        let w = Wind {
                            mach,
                            incidence,
                            roll: roll.to_radians(),
                            control,
                            gear_down,
                            ..Wind::default()
                        };
                        let r = tunnel.sample(row, w)?;
                        let eps = 0.05_f64.to_radians();
                        let above = tunnel.sample(
                            row,
                            Wind {
                                incidence: incidence + eps,
                                ..w
                            },
                        )?;
                        let below = tunnel.sample(
                            row,
                            Wind {
                                incidence: incidence - eps,
                                ..w
                            },
                        )?;
                        let slope = (above.pitch - below.pitch) / (2. * eps);
                        writeln!(
                            out,
                            "{row},{},{},{:.5},{mach},{:.4},{deg},{roll},{control},{gear_down},{:.6},{:.6},{:.8},{:.8},{:.8},{slope:.8},{:.8},{:.8},{:.8},{:.8},{:.8},{:.8},{:.8},{},game_extrapolation",
                            w.altitude,
                            w.fuel,
                            r.mass,
                            r.reynolds_per_m,
                            r.pressure,
                            r.speed,
                            r.drag,
                            r.lift,
                            r.pitch,
                            r.force.x,
                            r.force.y,
                            r.force.z,
                            r.moment.x,
                            r.moment.y,
                            r.moment.z,
                            r.watts,
                            r.stalled
                        )?;
                    }
                }
            }
        }
    }
    out.flush()?;
    Ok(())
}
