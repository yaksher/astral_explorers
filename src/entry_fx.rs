//! The leading envelope follows the projected hardware and relative wind.
//! Every band is reconstructed at the simulation epoch by the GPU.
use super::*;
use astral_explorers::flight::{AirData, PartPose};

fn smooth(a: f64, b: f64, x: f64) -> f64 {
    let u = ((x - a) / (b - a)).clamp(0., 1.);
    u * u * (3. - 2. * u)
}

/// Approximate relative stagnation heating and transonic condensation.
/// The former is an optical response only. Actual heat and damage come
/// from the simulation's part exposures and thermal stores.
fn envelope(air: AirData, body: Body) -> Option<(u32, f32)> {
    let heat = (air.density / 1.225).sqrt() * (air.speed / 1000.).powi(3);
    let plasma = smooth(1_450., 2_850., air.speed) * (1. - (-heat * 0.65).exp());
    if plasma > 0.012 {
        return Some((Effect::PLASMA, plasma as f32));
    }
    let cloud = smooth(0.79, 0.985, air.mach)
        * (1. - smooth(1.04, 1.28, air.mach))
        * smooth(2500., 24_000., air.pressure);
    (body == Body::Earth && cloud > 0.012).then_some((Effect::VAPOR, cloud as f32))
}

fn xyz([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x.into(), y.into(), z.into())
}

fn packed(p: Vec3) -> [f32; 3] {
    [p.x as f32, p.y as f32, p.z as f32]
}

/// Support of each end disc along the stream and two transverse axes.
/// Keep flex in vehicle space and subtract the mass centre before turning
/// the offsets into the camera's east/up/south frame.
fn bounds(parts: &[Instance], poses: &[PartPose], axes: [Vec3; 3]) -> [[f64; 2]; 3] {
    let mut extent = [[f64::INFINITY, f64::NEG_INFINITY]; 3];
    for (i, p) in parts.iter().enumerate() {
        let flex = poses.get(i).copied().unwrap_or(PartPose::IDENTITY);
        let part = p.transform();
        let center = flex.point(xyz(part.center()));
        let up = flex.direction(xyz(part.direction([0., 1., 0.])));
        let hardware = p.hardware();
        let height = f64::from(p.height());
        for (axis, range) in axes.into_iter().zip(&mut extent) {
            let c = center.dot(axis);
            let u = up.dot(axis).clamp(-1., 1.);
            let radial = (1. - u * u).sqrt();
            if let Some(wing) = p.wing {
                let right = flex.direction(xyz(part.direction([1., 0., 0.])));
                let out = right.cross(up);
                let reach = 0.5
                    * (right.dot(axis).abs() * wing.width()
                        + out.dot(axis).abs() * wing.span()
                        + u.abs() * (wing.root().max(wing.tip()) + 2. * wing.sweep_offset().abs()));
                range[0] = range[0].min(c - reach);
                range[1] = range[1].max(c + reach);
            } else {
                for (end, diameter) in [(0.5, hardware.top_width), (-0.5, hardware.bottom_width)] {
                    let z = c + end * height * u;
                    let r = 0.5 * f64::from(diameter) * radial;
                    range[0] = range[0].min(z - r);
                    range[1] = range[1].max(z + r);
                }
            }
        }
    }
    extent
}

pub(super) fn draw(out: &mut Vec<Effect>, cam: &Camera, f: &Flight, w: f32, h: f32) {
    let up = f.up();
    let east = f.east();
    let south = east.cross(up);
    let local = |v: Vec3| Vec3::new(v.dot(east), v.dot(up), v.dot(south));
    for (i, d) in f.debris().iter().enumerate() {
        if out.len() == MAX_EFFECTS {
            return;
        }
        if !d.natural() || d.parked() || d.body != f.body {
            continue;
        }
        let r = d.pos - d.body.position(d.time);
        let v = d.vel - d.body.velocity(d.time) - d.body.surface_velocity(r);
        let speed = v.len();
        let density = relative_density(d.body, d.time, d.pos);
        let heat = density.sqrt() * (speed / 1000.).powi(3);
        let light = smooth(1050., 2350., speed) * (1. - (-heat * 1.9).exp());
        if light < 0.008 {
            continue;
        }
        let radius = 0.5 * f64::from(d.instances()[0].width());
        let point = local(d.pos - f.pos) - cam.eye;
        let axis = local(v.normalized());
        // A short, wind-relative luminous path. Use the same moving
        // atmosphere for its direction and the heat estimate.
        let path = axis * -(speed * 0.44).min(4200.);
        if !cam.visible(point + path * 0.5, path.len() * 0.5 + 20. * radius, w, h) {
            continue;
        }
        out.push(Effect {
            center: packed(point),
            direction: packed(path),
            normal: packed(axis),
            scale: radius as f32,
            air: light as f32,
            age: d.time.rem_euclid(128.) as f32,
            kind: Effect::METEOR,
            seed: (i as u32 + 1).wrapping_mul(0x85eb_ca6b),
        });
    }
    for ship in f.ships() {
        if out.len() + 6 > MAX_EFFECTS {
            break;
        }
        if ship.status != Status::Flying {
            continue;
        }
        let Some((kind, intensity)) = ship.air_data().and_then(|air| envelope(air, ship.body))
        else {
            continue;
        };
        let nose = ship.direction();
        let right = ship.right();
        let back = right.cross(nose);
        let to_world = |v: Vec3| right * v.x + nose * v.y + back * v.z;
        let travel = ship.surface_velocity().normalized();
        let n = Vec3::new(travel.dot(right), travel.dot(nose), travel.dot(back));
        let across = if n.y.abs() < 0.94 { Vec3::Y } else { Vec3::X };
        let major = (across - n * across.dot(n)).normalized();
        let minor = n.cross(major);
        let [z, a, b] = bounds(
            &ship.display_group().instances,
            ship.part_poses(),
            [n, major, minor],
        );
        let range = |[lo, hi]: [f64; 2]| 0.5 * (hi - lo);
        let mid = |[lo, hi]: [f64; 2]| 0.5 * (hi + lo);
        let ry = range(b).max(0.1);
        let rx = range(a).max(0.1);
        let lead = if kind == Effect::VAPOR {
            z[1] - 0.64 * range(z)
        } else {
            z[1]
        };
        let center = n * lead + major * mid(a) + minor * mid(b) - ship.center_and_spin().0;
        let point = local((ship.pos - f.pos) + to_world(center)) - cam.eye;
        let normal = local(travel);
        let size = (rx * ry).sqrt();
        if !cam.visible(point - normal * (3. * size), 6. * size + rx.max(ry), w, h) {
            continue;
        }
        // Six bands of sixteen sectors and a diffuse plasma halo.
        // Emit complete envelopes even at the effect budget limit.
        let count = if kind == Effect::PLASMA { 7 } else { 6 };
        if out.len() + count > MAX_EFFECTS {
            continue;
        }
        for seed in 0..count {
            out.push(Effect {
                center: packed(point),
                direction: packed(local(to_world(major)) * rx),
                normal: packed(normal),
                age: ship.time.rem_euclid(256.) as f32,
                scale: ry as f32,
                air: intensity,
                kind,
                seed: seed as u32,
            });
        }
    }
}
