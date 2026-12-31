//! Camera-relative sources derived from the same effect records on live
//! frames and replay. The opaque passes share one fixed-size uniform block.
use super::{Effect, Scene};
use astral_explorers::flight::Vec3;

const LIMIT: usize = 8;
#[derive(Default)]
#[repr(C)]
pub(super) struct Lighting {
    count: f32,
    distortion: f32,
    nearest: f32,
    farthest: f32,
    // Three float4s per light. See localIrradiance in pipeline.metal.
    records: [[[f32; 4]; 3]; LIMIT],
}

#[derive(Default, Clone, Copy)]
struct Source {
    start: Vec3,
    span: Vec3,
    range2: f64,
    rgb: [f32; 3],
    heat: f32,
}

fn vector([x, y, z]: [f32; 3]) -> Vec3 {
    Vec3::new(x.into(), y.into(), z.into())
}

// Directional explosions are the cannon's short exhaust pulse.
pub(super) fn flash(e: &Effect) -> bool {
    let delta = vector(e.direction);
    e.kind == Effect::EJECTA || (e.kind == Effect::EXPLOSION && delta.dot(delta) <= 0.5)
}

impl Source {
    fn from_effect(e: &Effect) -> Option<Self> {
        let center = vector(e.center);
        let delta = vector(e.direction);
        let r = f64::from(e.scale);
        let ground = e.kind == Effect::EJECTA;
        if flash(e) {
            let air = e.air.sqrt();
            let flash = (1. - e.age / 0.16).max(0.).powi(2);
            let glow = (1. - e.age / (0.45 + 0.5 * air)).max(0.).powi(2);
            if glow < 0.001 {
                return None;
            }
            // Raise the source above the lip and carry the amber afterglow
            // up with the fireball. The initial flash also lights vacuum.
            let lift = if ground { 1.35 } else { 0. };
            let height = r * (lift + 3.2 * f64::from(air * (e.age - 0.052).max(0.)));
            return Some(Self {
                start: center + vector(e.normal) * height,
                range2: (r * if ground { 15. } else { 11. }).powi(2),
                rgb: [
                    9. * flash + 2.5 * glow,
                    7. * flash + 0.64 * glow,
                    5. * flash + 0.11 * glow,
                ],
                ..Self::default()
            });
        }
        if e.kind == Effect::GLOW {
            // Follow the shared exposure curve. The shader evaluates the
            // same Planck spectrum as the incandescent hull.
            let heat = e.air * 11800.;
            let exposure = 1. - (-(f64::from(heat) / 480.).powi(2)).exp2();
            let half = delta * 0.76;
            return Some(Self {
                start: center - half,
                span: half * 2.,
                range2: (11. * r).powi(2) * exposure,
                rgb: [1.; 3],
                heat,
            });
        }
        if e.kind != Effect::EXHAUST {
            return None;
        }
        // Integrated flame color and reach in exit radii by ExhaustFamily.
        let (rgb, reach) = match e.seed & 15 {
            1 => ([1.7, 0.43, 0.043], 25.),    // F-1
            2 | 3 => ([1.6, 0.79, 0.31], 22.), // Merlin
            4 => ([0.15, 0.28, 0.65], 13.),    // hydrogen
            5 => ([0.29, 0.52, 1.15], 18.),    // methane
            6 => ([1.8, 1.23, 0.71], 24.),     // solid
            7 => ([0.84, 0.43, 0.2], 12.),
            8 => ([0.18, 0.044, 0.009], 4.), // dry turbine
            9 => ([0.08, 0.27, 0.79], 5.),   // ion
            10 => ([0.33, 0.27, 0.61], 8.),  // ramjet or scramjet
            _ => ([1.39, 0.44, 0.096], 21.),
        };
        let length = delta.len();
        let power = f64::from(e.normal[0]);
        if length < 0.001 || power <= 0. {
            return None;
        }
        let axis = delta * length.recip();
        let ground = f64::from(e.normal[1]);
        let luminous = length * (0.24 + 0.42 * f64::from(e.air));
        let end = if ground > 0. {
            luminous.min(ground * 0.88)
        } else {
            luminous
        };
        let start = (1.6 * r).min(end * 0.45);
        Some(Self {
            start: center + axis * start,
            span: axis * (end - start),
            range2: (r * reach * power).powi(2),
            rgb,
            heat: 0.,
        })
    }

    // Group nearby parallel bells by their combined power and centroid.
    fn merge(&mut self, other: Self) -> bool {
        if self.heat != 0. || self.rgb != other.rgb || self.span.dot(other.span) <= 0. {
            return false;
        }
        let near = self.range2.min(other.range2) * 0.12;
        let offset = self.start - other.start;
        let drift = self.span - other.span;
        if offset.dot(offset) > near || drift.dot(drift) > near {
            return false;
        }
        self.range2 += other.range2;
        let weight = other.range2 / self.range2;
        self.start = self.start - offset * weight;
        self.span = self.span - drift * weight;
        true
    }

    fn importance(self) -> f64 {
        let mid = self.start + self.span * 0.5;
        self.range2 / (1. + mid.dot(mid))
    }
}

pub(super) fn collect(scene: &Scene, effects: &[Effect]) -> Lighting {
    let mut out = Lighting::default();
    if scene[2] != 1. {
        return out;
    }
    // Only split the opaque pass for a visible hot jet in appreciable
    // atmosphere. Skip ion thrusters and subpixel sources at a distance.
    if scene[83] > 0.
        && effects.iter().any(|e| {
            e.kind == Effect::EXHAUST
                && e.seed & 15 != 9
                && e.air > 0.28
                && e.normal[0] > 0.
                && e.scale * scene[34] > 0.15 * vector(e.center).len() as f32
        })
    {
        out.distortion = 1.;
    }
    if scene[68] == 0. {
        return out;
    }
    let mut lights = [Source::default(); LIMIT];
    let mut count = 0;
    for e in effects.iter().take_while(|e| !e.surface_sample()) {
        let Some(source) = Source::from_effect(e) else {
            continue;
        };
        if lights[..count].iter_mut().any(|light| light.merge(source)) {
            continue;
        }
        if count < LIMIT {
            lights[count] = source;
            count += 1;
        } else {
            let weakest = lights
                .iter_mut()
                .min_by(|a, b| a.importance().total_cmp(&b.importance()))
                .unwrap();
            if source.importance() > weakest.importance() {
                *weakest = source;
            }
        }
    }
    out.count = count as f32;
    out.nearest = f32::MAX;
    for (light, record) in lights[..count].iter().zip(&mut out.records) {
        let mid = (light.start + light.span * 0.5).len();
        let extent = light.range2.sqrt() + light.span.len() * 0.5;
        out.nearest = out.nearest.min((mid - extent) as f32);
        out.farthest = out.farthest.max((mid + extent) as f32);
        let pack = |v: Vec3, last: f64| [v.x as f32, v.y as f32, v.z as f32, last as f32];
        let [r, g, b] = light.rgb;
        *record = [
            pack(light.start, 1. / light.range2.max(1e-8)),
            pack(light.span, 1. / light.span.dot(light.span).max(1e-8)),
            [r, g, b, light.heat],
        ];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jet(x: f32) -> Effect {
        Effect {
            center: [x, 3., -40.],
            normal: [1., 3., 0.],
            direction: [0., -40., 0.],
            age: 1.,
            kind: Effect::EXHAUST,
            scale: 0.8,
            seed: 2,
            air: 1.,
        }
    }

    #[test]
    fn hide_flashes_keeps_nonflash_packets_and_lights_in_order() {
        let mut frame = super::super::Frame::default();
        frame.scene[2] = 1.;
        frame.scene[68] = 1.;
        let burst = Effect {
            kind: Effect::EXPLOSION,
            age: 0.,
            direction: [0.; 3],
            ..jet(8.)
        };
        let ejecta = Effect {
            kind: Effect::EJECTA,
            ..burst
        };
        let pulse = Effect {
            direction: [0., 1., 0.],
            ..burst
        };
        let spark = Effect {
            kind: Effect::SPARKS,
            ..burst
        };
        let fragment = Effect {
            kind: Effect::FRAGMENTS,
            ..burst
        };
        let keep = [pulse, spark, jet(-8.), fragment];
        let expected = collect(&frame.scene, &keep);
        assert!(expected.count > 0.);
        frame
            .effects
            .extend([pulse, burst, spark, jet(-8.), ejecta, fragment]);
        assert!(collect(&frame.scene, &frame.effects).count > expected.count);
        frame.hide_flashes();
        assert_eq!(frame.effects, keep);
        let lights = collect(&frame.scene, &frame.effects);
        assert_eq!(lights.records, expected.records);
        assert_eq!(lights.count, expected.count);
        assert_eq!(lights.distortion, expected.distortion);
    }

    #[test]
    fn flash_lights_the_rim_then_fades_with_the_rising_fireball() {
        let mut scene = [0.; 92];
        scene[2] = 1.;
        let mut burst = Effect {
            kind: Effect::EJECTA,
            direction: [0.; 3],
            normal: [0., 1., 0.],
            age: 0.,
            ..jet(0.)
        };
        assert_eq!(collect(&scene, &[burst]).count, 0.);
        scene[68] = 1.;
        let [initial, _, flash] = collect(&scene, &[burst]).records[0];
        assert!(initial[1] > burst.center[1] && flash[2] > 4.);
        burst.age = 0.5;
        let [later, _, glow] = collect(&scene, &[burst]).records[0];
        assert!(later[1] > initial[1] && glow[0] < flash[0] && glow[0] > 3. * glow[1]);
        burst.air = 0.;
        assert_eq!(collect(&scene, &[burst]).count, 0.);
        burst.kind = Effect::EXPLOSION;
        burst.age = 0.;
        assert_eq!(collect(&scene, &[burst]).records[0][2], flash);
        burst.direction = [1., 0., 0.];
        assert_eq!(collect(&scene, &[burst]).count, 0.);
    }

    #[test]
    fn air_hardware_duct_light_fades_with_delivered_power() {
        let mut plume = jet(0.);
        plume.seed = 0xfeed_000a;
        let full = Source::from_effect(&plume).unwrap();
        assert!(full.rgb[2] > full.rgb[0]);
        plume.normal[0] = 0.5;
        let dim = Source::from_effect(&plume).unwrap();
        assert_eq!(dim.range2 * 4., full.range2);
        plume.normal[0] = 0.;
        assert!(Source::from_effect(&plume).is_none());
    }

    #[test]
    fn cluster_lights_are_power_weighted_and_end_above_the_pad() {
        let mut scene = [0.; 92];
        scene[2] = 1.;
        let jets = std::array::from_fn::<_, 9, _>(|i| jet(i as f32 - 4.));
        assert_eq!(collect(&scene, &jets).count, 0.);
        scene[68] = 1.;
        let single = collect(&scene, &jets[..1]);
        let lights = collect(&scene, &jets);
        assert_eq!(lights.count, 1.);
        let [start, span, _] = lights.records[0];
        assert!(start[0].abs() < 0.001);
        assert!(start[1] + span[1] > 0. && span[1] < 0.);
        assert!((single.records[0][0][3] / start[3] - 9.).abs() < 1e-4);
        assert!(lights.nearest < 40. && lights.farthest > 40.);
        scene[2] = 3.;
        assert_eq!(collect(&scene, &jets).count, 0.);
    }

    #[test]
    fn distortion_runs_only_for_resolved_hot_jets_in_air_even_without_lighting() {
        let mut scene = [0.; 92];
        scene[2] = 1.;
        scene[34] = 400.;
        assert_eq!(collect(&scene, &[jet(0.)]).distortion, 0.);
        scene[83] = 1.;
        let active = collect(&scene, &[jet(0.)]);
        assert_eq!(active.count, 0.);
        assert_eq!(active.distortion, 1.);
        scene[68] = 1.;
        let skipped = [
            jet(1e5),
            Effect { air: 0., ..jet(0.) },
            Effect { seed: 9, ..jet(0.) },
            Effect {
                kind: Effect::GLOW,
                ..jet(0.)
            },
        ];
        assert_eq!(collect(&scene, &skipped).distortion, 0.);
        assert_eq!(collect(&scene, &[]).distortion, 0.);
    }

    #[test]
    fn closest_hot_part_survives_a_full_light_list() {
        let mut scene = [0.; 92];
        scene[2] = 1.;
        scene[68] = 1.;
        let mut parts = vec![
            Effect {
                kind: Effect::GLOW,
                air: 0.1,
                ..jet(80.)
            };
            LIMIT
        ];
        parts.push(Effect {
            kind: Effect::GLOW,
            air: 0.15,
            ..jet(0.)
        });
        let block = collect(&scene, &parts);
        assert_eq!(block.count, LIMIT as f32);
        assert!(
            block
                .records
                .iter()
                .any(|p| p[0][0] == 0. && (p[2][3] - 1770.).abs() < 0.01)
        );
    }
}
