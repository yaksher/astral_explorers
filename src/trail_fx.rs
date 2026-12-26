//! Short, bounded presentation history of exhaust mixed into the air.
//! Each particle covers the distance flown during one sample interval.
//! No particle connects two observations across a stage or focus change.
use super::*;
use crate::view_bytes::{Input, Output};
use astral_explorers::render::MAX_TRAILS;
use std::collections::VecDeque;

const HZ: f64 = 8.;

fn sample_tick(time: f64) -> f64 {
    (time * HZ + 1e-6).floor()
}

fn smooth(lo: f64, hi: f64, x: f64) -> f64 {
    let t = ((x - lo) / (hi - lo)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

#[derive(Clone, Copy)]
struct Mix {
    smoke: f64,
    ice: f64,
    lifetime: f64,
}

// Cold mixing can form ice even in dry air. Sustained growth needs an
// ice-saturated layer. The standard atmosphere has no humidity field,
// so approximate the wetter upper troposphere and a dry stratosphere.
// Solid propellant also sheds aerosol in warm air. The weights are
// relative optical yields, not thermochemical emission indices.
fn products(family: Flame, kelvin: f64, density: f64, moisture: f64) -> Mix {
    let air = smooth(0.008, 0.09, density);
    let solid = family == Flame::Solid;
    let water = match family {
        Flame::Ion | Flame::Storable => 0.,
        Flame::Hydrogen => 1.,
        Flame::Methane => 0.82,
        Flame::Solid => 0.26,
        _ => 0.60,
    };
    let cold = 1. - smooth(221., 230. + 10. * water + 5. * moisture, kelvin);
    Mix {
        smoke: if solid { air } else { 0. },
        ice: water * cold * smooth(0.045, 0.13, density) * (0.48 + 0.52 * moisture),
        lifetime: if solid {
            32. * air
        } else {
            2.5 + 42. * smooth(0.78, 1., moisture)
        },
    }
}

struct Parcel {
    time: f64,
    duration: f64,
    // Body-centred at deposition, with the local air motion removed.
    center: Vec3,
    half: Vec3,
    wind: Vec3,
    radius: f64,
    opacity: f64,
    smoke: f64,
    lifetime: f64,
    seed: u32,
}

#[derive(Default)]
pub(in crate::spatial::effects) struct Trails {
    last: Option<f64>,
    parcels: VecDeque<Parcel>,
}

impl Trails {
    // The sample clock also controls the partial interval behind the nozzle.
    // Retain it even when no older parcels are visible from the current camera.
    pub(in crate::spatial::effects) fn save(&self, out: &mut Output) {
        out.optional(self.last, |out, last| {
            out.number(last);
            out.count(self.parcels.len());
            for p in &self.parcels {
                out.number(p.time);
                out.number(p.duration);
                out.vector(p.center);
                out.vector(p.half);
                out.vector(p.wind);
                out.number(p.radius);
                out.number(p.opacity);
                out.number(p.smoke);
                out.number(p.lifetime);
            }
        });
    }

    pub(in crate::spatial::effects) fn load(input: &mut Input<'_>, now: f64) -> Option<Self> {
        let Some(last) = input.optional(|i| i.number(0., now))? else {
            return Some(Self::default());
        };
        let count = input.count(MAX_TRAILS)?;
        let mut parcels = VecDeque::with_capacity(count);
        let mut time = 0.;
        for _ in 0..count {
            // Ships and detached boosters may contribute at the same instant.
            time = input.number(time, last)?;
            let p = Parcel {
                time,
                duration: input.number(f64::MIN_POSITIVE, 0.5)?,
                center: input.vector(1e12)?,
                half: input.vector(1e12)?,
                wind: input.vector(8.)?,
                radius: input.number(1.2, 28.)?,
                opacity: input.number(0., 1.)?,
                smoke: input.number(0., 1.)?,
                // Allow rounding when averaging several streams at maximum life.
                lifetime: input.number(f64::MIN_POSITIVE, 44.500001)?,
                seed: sample_tick(time) as u32,
            };
            if last - time >= p.lifetime {
                return None;
            }
            parcels.push_back(p);
        }
        Some(Self {
            last: Some(last),
            parcels,
        })
    }

    pub(in crate::spatial::effects) fn observe(&mut self, focus: &Flight) {
        let now = focus.time;
        if focus.body != Body::Earth || self.last.is_some_and(|t| now < t) {
            self.parcels.clear();
            self.last = None;
        }
        if focus.body != Body::Earth {
            return;
        }
        if self
            .last
            .is_some_and(|t| sample_tick(now) == sample_tick(t))
        {
            return;
        }
        let Some(last) = self.last.replace(now) else {
            return;
        };
        self.parcels.retain(|p| now - p.time < p.lifetime);
        let dt = now - last;
        if dt > 0.5 {
            // A seek or a long warp jump gives no evidence of a continuous burn.
            return;
        }
        let mut add = |parcel| {
            if let Some(p) = parcel {
                if self.parcels.len() == MAX_TRAILS {
                    self.parcels.pop_front();
                }
                self.parcels.push_back(p);
            }
        };
        for f in focus.ships() {
            if f.body != Body::Earth || !f.under_thrust() || (f.pos - focus.pos).len() > 100_000. {
                continue;
            }
            add(deposit(Source::Ship(f, std::ptr::eq(f, focus)), dt));
        }
        for d in focus.debris() {
            if d.body == Body::Earth
                && (d.pos - focus.pos).len() < 100_000.
                && d.instances().iter().any(|p| p.firing)
            {
                add(deposit(Source::Stage(d), dt));
            }
        }
    }

    pub(in crate::spatial::effects) fn draw(
        &self,
        out: &mut Vec<Effect>,
        cam: &Camera,
        f: &Flight,
        w: f32,
        h: f32,
    ) {
        if f.body != Body::Earth || self.last.is_none() {
            return;
        }
        let up = f.up();
        let east = f.east();
        let south = east.cross(up);
        let local = |v: Vec3| Vec3::new(v.dot(east), v.dot(up), v.dot(south));
        let origin = f.pos - f.body.position(f.time);
        // Fill the incomplete leading interval each draw to prevent a gap
        // opening behind a fast rocket between samples. Reuse the next seed
        // so the texture stays attached as this particle joins the history.
        let head = self.last.and_then(|last| {
            let dt = f.time - last;
            if dt <= 0. || dt >= 0.5 || !f.under_thrust() {
                return None;
            }
            let mut p = deposit(Source::Ship(f, true), dt)?;
            p.seed = p.seed.wrapping_add(1);
            Some(p)
        });
        // The final effect batch is reversed before drawing.
        for p in head
            .iter()
            .chain(self.parcels.iter().rev())
            .take(MAX_TRAILS)
        {
            let age = f.time - p.time;
            let life = age / p.lifetime;
            if !(0.0..1.).contains(&life) {
                continue;
            }
            let carry = |v: Vec3| v.rotated(Vec3::Z, -f.body.angular_speed() * age);
            let center = local(carry(p.center + p.wind * age) - origin) - cam.eye;
            let half = local(carry(p.half));
            let radius = p.radius * (1. + 0.42 * age.sqrt()) + 0.63 * age;
            let reach = half.len() + 1.5 * radius;
            if !cam.visible(center, reach, w, h) {
                continue;
            }
            let fade = 1. - smooth(0.38, 1., life);
            let alpha = p.opacity * fade * (p.radius / radius).sqrt();
            if alpha < 0.003 {
                continue;
            }
            out.push(Effect {
                center: xyz(center),
                direction: xyz(half),
                normal: [p.smoke.clamp(0., 1.) as f32, p.duration as f32, 0.],
                age: age as f32,
                air: alpha as f32,
                scale: radius as f32,
                kind: Effect::TRAIL,
                seed: p.seed,
            });
        }
    }
}

enum Source<'a> {
    Ship(&'a Flight, bool),
    Stage(&'a Debris),
}

fn deposit(vehicle: Source<'_>, dt: f64) -> Option<Parcel> {
    let (time, pos, vel, air, pressure) = match vehicle {
        Source::Ship(f, _) => (f.time, f.pos, f.vel, f.air_data()?, f.pressure_atm()),
        Source::Stage(d) => (d.time, d.pos, d.vel, d.air_data()?, d.pressure_atm()),
    };
    if air.density < 0.008 || air.speed < 5. {
        return None;
    }
    let body = Body::Earth;
    let rel = pos - body.position(time);
    let h = rel.len() - body.radius();
    let up = rel.normalized();
    let east = up.clockwise().normalized();
    let layer = smooth(6500., 9700., h) * (1. - smooth(13_500., 18_000., h));
    let moisture = layer * (0.88 + 0.12 * (h / 790. + 9. * up.z).cos());
    // Merge nearby jets into their common turbulent wake, weighting
    // the mixing point and optical properties by delivered thrust.
    let mut source = Vec3::ZERO;
    let mut optical_thrust = 0.;
    let mut smoke = 0.;
    let mut life = 0.;
    let collect = |s: Stream| {
        let mix = products(s.family, air.temperature, air.density, moisture);
        let weight = s.force * (mix.smoke + mix.ice);
        if weight <= 0. {
            return;
        }
        let length = s.family.profile(s.exit_atm, pressure).0 * f64::from(s.radius) * s.power;
        source = source + (s.source + s.axis * (0.52 * length)) * weight;
        smoke += weight * mix.smoke;
        life += weight * mix.lifetime;
        optical_thrust += weight;
    };
    match vehicle {
        Source::Ship(f, steered) => ship_streams(f, steered, collect),
        Source::Stage(d) => detached_streams(d, collect),
    }
    if optical_thrust < 50. {
        return None;
    }
    let source = source * optical_thrust.recip();
    let offset = match vehicle {
        Source::Ship(f, _) => {
            let right = f.right();
            let nose = f.direction();
            f.model_tip_offset() + right * source.x + nose * source.y + right.cross(nose) * source.z
        }
        Source::Stage(d) => {
            let [x, y, z] = d.basis();
            let p = source - d.center_of_mass();
            x * p.x + y * p.y + z * p.z
        }
    };
    let half = (vel - body.velocity(time) - body.surface_velocity(rel)) * (0.5 * dt);
    let center = rel + offset - half;
    // Shear varies continuously with height. It only advects rendered
    // particles. The aerodynamic solver still sees co-rotating air.
    let wind = east * (2.5 + 3.1 * (h / 1450.).sin() + 0.55 * (h / 150.).sin())
        + east.cross(up) * (1.8 * (h / 920.).cos())
        + up * 0.85;
    let smoke_fraction = smoke / optical_thrust;
    let radius = ((0.005 + 0.004 * smoke_fraction) * optical_thrust.sqrt()).clamp(1.2, 28.);
    let opacity = (optical_thrust / 260_000.).sqrt().min(1.) * smooth(5., 30., air.speed);
    Some(Parcel {
        // Center and half are in the rotating frame at the END of
        // this interval. Carry them forward only from that instant.
        time,
        duration: dt,
        center,
        half,
        wind,
        radius,
        opacity,
        smoke: smoke_fraction,
        lifetime: life / optical_thrust,
        seed: sample_tick(time) as u32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::flight::EARTH_RADIUS;

    #[test]
    fn ice_needs_cold_air_and_persistence_needs_moisture() {
        let ice = |family| products(family, 218., 0.3, 1.);
        assert_eq!(products(Flame::F1, 285., 1.2, 1.).ice, 0.);
        assert!(products(Flame::Solid, 285., 1.2, 0.).smoke > 0.9);
        assert_eq!(ice(Flame::Ion).ice, 0.);
        assert_eq!(ice(Flame::Storable).ice, 0.);
        assert!(ice(Flame::Hydrogen).ice > ice(Flame::Methane).ice);
        assert!(ice(Flame::Methane).ice > ice(Flame::Merlin).ice);
        let dry = products(Flame::Merlin, 218., 0.3, 0.);
        assert!(dry.ice > 0. && dry.lifetime < 3.);
        assert!(ice(Flame::Merlin).lifetime > 40.);
        for family in [Flame::F1, Flame::MerlinVac, Flame::Hydrogen, Flame::Solid] {
            let vacuum = products(family, 200., 0., 1.);
            assert_eq!(vacuum.smoke + vacuum.ice, 0.);
        }
    }

    fn ascent() -> Flight {
        let mut f = Flight::try_new(&Craft::lunar()).unwrap();
        f.set_autopilot(false);
        f.launch();
        f.set_throttle(1.);
        f.pos = Vec3::Y * (EARTH_RADIUS + 11500.);
        f.vel = f.body.surface_velocity(f.pos) + Vec3::Y * 400.;
        f
    }

    fn view(t: &Trails, f: &Flight) -> Vec<Effect> {
        let mut out = Vec::new();
        let mut cam = camera();
        cam.eye = Vec3::Z * 800.;
        t.draw(&mut out, &cam, f, 1440., 900.);
        out
    }

    #[test]
    fn restore_retains_the_incomplete_interval_and_the_next_sample() {
        let mut f = ascent();
        let mut original = Trails::default();
        original.observe(&f);
        for _ in 0..6 {
            f.step(0.0625);
            let mut bytes = Output::default();
            original.save(&mut bytes);
            let mut input = Input(&bytes.0);
            let mut restored = Trails::load(&mut input, f.time).unwrap();
            assert!(input.0.is_empty());
            let before = view(&original, &f);
            assert!(!before.is_empty());
            assert_eq!(view(&restored, &f), before);
            original.observe(&f);
            restored.observe(&f);
            assert_eq!(view(&restored, &f), view(&original, &f));
        }
    }

    #[test]
    fn saved_trails_bound_the_history_and_reject_invalid_samples() {
        let mut f = ascent();
        let mut trails = Trails::default();
        trails.observe(&f);
        for _ in 0..2 {
            f.step(0.125);
            trails.observe(&f);
        }
        let mut bytes = Output::default();
        trails.save(&mut bytes);
        let load = |data: &[u8]| Trails::load(&mut Input(data), f.time);
        for n in 0..bytes.0.len() {
            assert!(load(&bytes.0[..n]).is_none());
        }
        let mut invalid = bytes.0.clone();
        invalid[9..13].copy_from_slice(&(MAX_TRAILS as u32 + 1).to_le_bytes());
        assert!(load(&invalid).is_none());
        const RECORD: usize = 15 * size_of::<f64>();
        for (index, bad) in [
            (1, f.time + 1.),        // future observation
            (13, f.time + 1.),       // future deposit
            (13 + RECORD, 0.),       // out of order
            (13 + 8, 0.),            // empty interval
            (13 + 16, f64::NAN),     // invalid position
            (13 + RECORD - 8, 0.01), // expired at the last observation
        ] {
            let mut invalid = bytes.0.clone();
            invalid[index..index + 8].copy_from_slice(&bad.to_le_bytes());
            assert!(load(&invalid).is_none());
        }
        while trails.parcels.len() < MAX_TRAILS {
            trails
                .parcels
                .push_back(deposit(Source::Ship(&f, true), 0.125).unwrap());
        }
        let mut full = Output::default();
        trails.save(&mut full);
        assert_eq!(full.0.len(), 13 + MAX_TRAILS * RECORD);
        assert_eq!(load(&full.0).unwrap().parcels.len(), MAX_TRAILS);
    }

    #[test]
    fn trail_stays_with_rotating_air_after_cutoff_then_dissipates() {
        let mut f = ascent();
        let mut t = Trails::default();
        t.observe(&f);
        f.step(0.125);
        t.observe(&f);
        let initial = view(&t, &f);
        assert_eq!(initial.len(), 1);
        let first = initial[0];
        assert_eq!(first.kind, Effect::TRAIL);
        assert!(first.center[1] < -50. && first.center[0].abs() < 1.);
        assert!((first.direction[1] - 25.).abs() < 1.);
        assert_eq!(view(&t, &f), initial);
        f.set_throttle(0.);
        f.step(0.5);
        t.observe(&f);
        let drifted = view(&t, &f);
        assert_eq!(drifted.len(), 1);
        assert_eq!(drifted[0].seed, first.seed);
        assert!(drifted[0].scale > first.scale);
        assert!(drifted[0].air < first.air);
        assert!(drifted[0].center[0].abs() < 6.);
        assert!((first.center[1] - drifted[0].center[1] - 200.).abs() < 4.);
        f.time += 50.;
        t.observe(&f);
        assert!(t.parcels.is_empty());
        assert!(view(&t, &f).is_empty());
    }

    #[test]
    fn warm_air_smoke_follows_each_live_booster_after_early_separation() {
        let craft = Craft::default();
        let mut f = Flight::try_new(&craft).unwrap();
        f.set_autopilot(false);
        f.launch();
        f.step(4.);
        let mut t = Trails::default();
        t.observe(&f);
        f.step(0.125);
        t.observe(&f);
        assert_eq!(t.parcels.len(), 1);
        assert!(f.stage());
        f.step(0.125);
        t.observe(&f);
        let firing = f
            .debris()
            .iter()
            .filter(|d| d.instances().iter().any(|p| p.firing))
            .count();
        assert_eq!(firing, 2);
        assert_eq!(t.parcels.len(), 3);
        assert!(t.parcels.iter().all(|p| p.smoke > 0.99));
        assert!((t.parcels[1].center - t.parcels[2].center).len() > 2.);
    }

    #[test]
    fn sampling_is_bounded_and_does_not_bridge_seeks_or_rewinds() {
        let mut t = Trails::default();
        let mut f = ascent();
        t.observe(&f);
        f.step(0.0625);
        assert_eq!(view(&t, &f).len(), 1);
        assert!(t.parcels.is_empty());
        for _ in 0..500 {
            f.time += 0.125;
            t.observe(&f);
            t.observe(&f);
            assert!(t.parcels.len() <= MAX_TRAILS);
        }
        assert!(t.parcels.len() > 10);
        f.time -= 10.;
        t.observe(&f);
        assert!(t.parcels.is_empty());
        f.time += 1.;
        t.observe(&f);
        assert!(view(&t, &f).is_empty());
        f.time += 0.125;
        t.observe(&f);
        assert_eq!(t.parcels.len(), 1);
        f.body = Body::Moon;
        t.observe(&f);
        assert!(t.parcels.is_empty());
    }
}
