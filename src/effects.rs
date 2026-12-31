//! Presentation of committed flight observations. Keep the listener and
//! rendering in the same camera frame. No mutable simulation access.
use super::*;
#[path = "entry_fx.rs"]
pub(super) mod entry_fx;
#[path = "exhaust_fx.rs"]
pub(super) mod exhaust_fx;
use crate::sound::{Channel, Mix};
use astral_explorers::{
    craft::Part,
    flight::{Cue, Event, relative_density},
    pilot::Run,
    render::{Effect, MAX_EFFECTS},
};

#[derive(Default)]
pub(crate) struct Effects {
    pub mix: Option<Mix>,
    heard: u64,
    entry: entry_fx::Entry,
    trails: exhaust_fx::Trails,
    // The writer sleeps once the last wreck parks. Finish the last short
    // burst in place without advancing the mission clock or orbit.
    tail: f64,
}

struct Listener {
    body: Body,
    time: f64,
    eye: Vec3,
    right: Vec3,
    air: f64,
}

#[derive(Clone, Copy)]
struct Path {
    gain: f32,
    pan: f32,
    cockpit: bool,
    air: f32,
}

impl Listener {
    fn new(cam: &Camera, f: &Flight) -> Self {
        let east = f.east();
        let up = f.up();
        let inertial = |v: Vec3| east * v.x + up * v.y + east.cross(up) * v.z;
        let eye = f.pos + inertial(cam.eye);
        Self {
            eye,
            right: inertial(cam.right),
            body: f.body,
            time: f.time,
            air: relative_density(f.body, f.time, eye),
        }
    }

    fn path(&self, pos: Vec3, cockpit: bool) -> Path {
        let delta = pos - self.eye;
        let distance = delta.len();
        // The thinnest end of the path limits transmission in the single,
        // radially stratified atmosphere. Hull vibration bypasses this path.
        let (gain, pan) = if cockpit {
            (1., 0.18)
        } else {
            (
                self.air
                    .min(relative_density(self.body, self.time, pos))
                    .sqrt(),
                0.91,
            )
        };
        let falloff = (1. + (distance / 38.).powi(2)).sqrt().recip();
        Path {
            gain: (gain * falloff) as f32,
            pan: (pan * self.right.dot(delta) / distance.max(1.)) as f32,
            cockpit,
            air: self.air.clamp(0., 1.).sqrt() as f32,
        }
    }
}

fn level(value: f64, reference: f64) -> f64 {
    (value / (value + reference)).sqrt()
}

impl Path {
    fn add(self, channel: &mut Channel, volume: f64) {
        channel.add(self.gain * volume as f32, self.pan, self.cockpit);
    }

    fn source(self, channel: &mut Channel, volume: f64, intensity: f64) {
        channel.add_with_intensity(
            self.gain * volume as f32,
            self.pan,
            self.cockpit,
            intensity as f32,
        );
    }

    fn vehicle(
        self,
        mix: &mut Mix,
        parts: &[Instance],
        mut output: impl FnMut(usize) -> f64,
        rating: impl Fn(usize) -> f64,
        shaft_hz: impl Fn(usize) -> Option<f64>,
        pressure: f64,
    ) {
        if self.gain == 0. {
            return;
        }
        let (mut engines, mut rated, mut jets) = (0., 0., 0.);
        for (i, p) in parts.iter().enumerate() {
            let spec = p.part.spec();
            if spec.airbreathing {
                let force = output(i);
                if crate::air_power::high_speed(spec) {
                    self.add(&mut mix.duct, level(force, 55_000.));
                    continue;
                }
                let load = (force / spec.thrust).clamp(0., 1.) as f32;
                let thrust = load.sqrt();
                // Approximate compressor pitch by installed family. The
                // shaft is independent and can spin with zero gas flow.
                let (frequency, volume) = if let Some(prop) = spec.prop_installation() {
                    let hz = shaft_hz(i).unwrap_or_default();
                    let rate = (hz * 60. / prop.rpm).clamp(0., 1.) as f32;
                    let amplitude = rate * (0.22 + 0.57 * thrust);
                    mix.rotor(prop.blades).add(
                        self.gain * amplitude,
                        self.pan,
                        self.cockpit,
                        hz as f32,
                        load,
                    );
                    if prop.piston {
                        continue;
                    }
                    (2050., 0.26)
                } else {
                    match p.part {
                        Part::Ghost => (2240., 0.63),
                        Part::HF120 => (1680., 0.54),
                        Part::PW1524G => (540., 0.89),
                        Part::Spear => (1280., 0.92),
                        _ => (940., 0.78),
                    }
                };
                mix.turbine.add(
                    self.gain * volume * thrust,
                    self.pan,
                    self.cockpit,
                    frequency * (0.47 + 0.53 * thrust),
                    load,
                );
            } else if p.part.jet() {
                jets += output(i);
            } else if spec.thrust > 0. {
                let force = output(i);
                if force > 0. {
                    engines += force;
                    rated += rating(i);
                }
            }
        }
        if engines > 0. {
            // Only firing motors contribute to the available thrust. A large
            // first stage still changes level even near the gain ceiling.
            let load = engines / rated.max(engines);
            let volume = level(engines, 120_000.) * (0.4 + 0.6 * load.sqrt());
            let intensity = load * (0.55 + 0.45 * level(rated, 1_000_000.));
            self.source(&mut mix.engine, volume, intensity);
        }
        self.add(&mut mix.jet, level(jets, 4000.));
        self.add(&mut mix.air, level(pressure, 7500.));
    }
}

// The stock hardware uses metal shells and shoes. A capsule can slide on
// its thermal shield. Distinguish the concrete apron and bare rock from
// soft soil, ice and the submerged seabed using the physical terrain.
fn metallic(f: &Flight, e: &Event, part: Part, other: Option<Part>) -> bool {
    if let Some(second) = other {
        return !part.pod() || !second.pod();
    }
    if part.pod() {
        return false;
    }
    if f.body != Body::Earth {
        return true;
    }
    let up = e.pos.normalized();
    if f.terrain().paved(up, e.time) {
        return true;
    }
    let surface = f.terrain().surface(Body::Earth, up, e.time);
    (850.0..1450.).contains(&surface.height) && surface.biome < 0.85
}

// One depth-tested halo per visible hot part. Use the same pose blocks
// and camera-relative transforms as the hull, including detached pieces.
fn draw_glow(out: &mut Vec<Effect>, model: &Model, scene: &crate::platform::Scene) {
    let mut hull = |instances: &[Instance], flex: &[[f32; 8]], axes: &[f32]| {
        if flex.is_empty() {
            return;
        }
        let read = |i| vector([axes[i], axes[i + 1], axes[i + 2]]);
        let [x, y, z] = [read(3), read(6), read(9)];
        let turn = |p: Vec3| x * p.x + y * p.y + z * p.z;
        for (part, &tag) in instances.iter().zip(&flex[1..]) {
            if out.len() == MAX_EFFECTS {
                break;
            }
            let Some((center, axis, heat)) = heat_view::glow(*part, flex, tag[7]) else {
                continue;
            };
            let p = posed_point(tag, center);
            let half = posed_point(tag, center + axis) - p;
            let pack = |v: Vec3| [v.x as f32, v.y as f32, v.z as f32];
            out.push(Effect {
                center: pack(read(0) + turn(p)),
                direction: pack(turn(half)),
                scale: (part.width() * 0.5).max(0.001),
                kind: Effect::GLOW,
                air: (heat / 11800.).min(1.),
                normal: [0.; 3],
                age: 0.,
                seed: 0,
            });
        }
    };
    hull(
        &model.instances,
        &model.flex[..model.active_flex],
        &scene[56..68],
    );
    for cached in &model.debris {
        if let Some(draw) = cached.draw.and_then(|i| model.draws.get(i))
            && draw.flex_count > 0
        {
            let start = draw.flex_start as usize;
            hull(
                &cached.instances,
                &model.flex[start..start + draw.flex_count as usize],
                &draw.pose,
            );
        }
    }
}

impl Effects {
    pub fn save_trails(&self, out: &mut crate::view_bytes::Output) {
        self.trails.save(out);
    }

    pub fn load_trails(input: &mut crate::view_bytes::Input<'_>, now: f64) -> Option<Self> {
        Some(Self {
            trails: exhaust_fx::Trails::load(input, now)?,
            ..Self::default()
        })
    }

    pub fn observe(&mut self, f: &Flight) {
        self.trails.observe(f);
    }

    pub fn begin(&mut self, run: &Run, silent: bool, dt: f32) {
        if run.running() {
            self.tail = 0.;
        } else if !run.paused() && run.sim.status == Status::Crashed {
            self.tail += f64::from(dt.clamp(0., 0.1));
        }
        self.mix = (!silent && !run.paused()).then(Mix::default);
        if self.mix.is_none()
            && let Some(event) = run.sim.events().last()
        {
            self.heard = event.id;
        }
    }

    pub fn listen(&mut self, cam: &Camera, f: &Flight) {
        let Some(mix) = &mut self.mix else { return };
        let ear = Listener::new(cam, f);
        ear.path(f.pos, true).vehicle(
            mix,
            &f.display_group().instances,
            f.engine_outputs(),
            |i| f.engine_rating(i).thrust,
            |i| f.propeller_hz(i),
            f.air_data().map_or(0., |a| a.pressure),
        );
        if ear.air > 0. {
            for d in f.debris() {
                let velocity = d.vel
                    - d.body.velocity(d.time)
                    - d.body.surface_velocity(d.pos - d.body.position(d.time));
                let pressure =
                    0.5 * 1.225 * relative_density(d.body, d.time, d.pos) * velocity.dot(velocity);
                ear.path(d.pos, false).vehicle(
                    mix,
                    d.instances(),
                    |i| d.engine_output(i),
                    |i| d.engine_rating(i).thrust,
                    |i| d.propeller_hz(i),
                    pressure,
                );
            }
        }
        for e in f.events() {
            let age = f.time - e.time + self.tail;
            let path = ear.path(e.pos + e.vel * (f.time - e.time), e.cockpit);
            if path.gain > 0. {
                Self::sample(mix, f, e, path, age, e.id > self.heard);
            }
            self.heard = self.heard.max(e.id);
        }
    }

    fn sample(mix: &mut Mix, f: &Flight, e: &Event, path: Path, age: f64, fresh: bool) {
        // Retain the direct thud in the pilot's frame even in vacuum.
        // Only sustained low-frequency air noise needs this second path.
        let rumble = |mix: &mut Mix, strength: f64| {
            if strength < 0.005 {
                return;
            }
            let air = if path.cockpit {
                path.air
                    .min(relative_density(f.body, e.time, e.pos).clamp(0., 1.).sqrt() as f32)
            } else {
                // External sources already include both atmospheric endpoints.
                1.
            };
            path.add(&mut mix.rumble, strength * f64::from(air));
        };
        match e.cue {
            Cue::Slide {
                slip, part, other, ..
            } if age < 0.085 => {
                let channel = if metallic(f, e, part, other) {
                    &mut mix.scrape
                } else {
                    &mut mix.drag
                };
                path.add(channel, level(slip.len(), 6.) * (1. - age / 0.085));
            }
            Cue::Leak { rate, .. } if age < 0.3 => {
                // Spray arrives every 100 ms. Three overlapping cosines a
                // third of a cycle apart give constant summed power. Leave
                // a little hiss on the first frame of an isolated vent.
                let fade = 0.30 - 0.25 * (std::f64::consts::TAU * age / 0.3).cos();
                let rush = level(rate, 4.);
                path.add(
                    &mut mix.leak,
                    0.90 * level(rate, 0.15) * (1. - 0.55 * rush) * fade,
                );
                path.add(&mut mix.spray, 0.86 * rush * fade);
            }
            Cue::Fire { .. } if age < 0.2 => {
                path.add(&mut mix.fire, 0.56 * (1. - age / 0.2));
            }
            Cue::Impact {
                closing,
                impulse,
                part,
                other,
                ..
            } if fresh => {
                // A gentle coupled impact starts before its impulse accrues.
                let weight = level(impulse, 400.);
                let energy = level(0.5 * closing * impulse, 24_000.);
                path.source(
                    &mut mix.impact,
                    level(closing, 4.) * (0.35 + 0.65 * weight),
                    energy,
                );
                rumble(
                    mix,
                    0.67 * level(impulse, 65_000.).powi(2) * level(closing, 40.),
                );
                if metallic(f, e, part, other) {
                    path.source(
                        &mut mix.clang,
                        level(closing, 1.8) * (1. - 0.35 * weight),
                        energy,
                    );
                }
                if let Some(kg) = e.cue.impact_flash_kg() {
                    // A flash adds a short pressure front under the collision.
                    // A simultaneous tank release shares the same voice.
                    path.source(&mut mix.explosion, 0.52 * level(kg, 280.), level(kg, 1800.));
                }
            }
            Cue::Failure { part } if fresh => {
                let size = level(part.spec().dry, 200.);
                path.source(&mut mix.fracture, size, size)
            }
            Cue::Fracture if fresh => path.source(&mut mix.fracture, 0.42, 0.4),
            Cue::Shot { .. } if fresh => {
                path.add(&mut mix.explosion, 0.42);
                path.add(&mut mix.clang, 0.56);
            }
            Cue::Explosion { kg, .. } if fresh => {
                path.source(&mut mix.explosion, level(kg, 280.), level(kg, 1800.));
                rumble(mix, level(kg, 2600.).powi(2));
            }
            _ => {}
        }
    }

    pub fn draw(&mut self, g: &mut Canvas, cam: &Camera, f: &Flight) {
        // Give failures priority over repeated spray packets. Reverse the
        // selection for drawing so flashes land on top of older smoke.
        let output = &mut g.f.effects;
        for failure in [true, false] {
            if !failure {
                self.entry.draw(output, &g.f.model, cam, f, (g.w, g.h));
            }
            for e in f.events().iter().rev() {
                if output.len() == MAX_EFFECTS {
                    break;
                }
                if failure
                    != (matches!(
                        e.cue,
                        Cue::Failure { .. } | Cue::Explosion { .. } | Cue::Fracture
                    ) || e.cue.impact_flash_kg().is_some())
                {
                    continue;
                }
                if let Some(effect) = self.burst(cam, f, e, g.w, g.h) {
                    output.push(effect);
                }
            }
        }
        // Draw the engine stream behind contact and heating observations.
        draw_glow(output, &g.f.model, &g.f.scene);
        rotor_fx::draw(output, &mut g.f.model, &g.f.scene);
        let remaining = MAX_EFFECTS - output.len();
        exhaust_fx::draw(output, cam, f, g.w, g.h);
        self.trails.draw(output, cam, f, g.w, g.h);
        output.reverse();
        for beam in f.ships().flat_map(Flight::beams).take(remaining) {
            let up = f.up();
            let east = f.east();
            let south = east.cross(up);
            let local = |v: Vec3| Vec3::new(v.dot(east), v.dot(up), v.dot(south));
            let packed = |v: Vec3| [v.x as f32, v.y as f32, v.z as f32];
            let start = local(beam.start - f.pos) - cam.eye;
            let delta = local(beam.end - beam.start);
            if cam.visible(start + delta * 0.5, 0.5 * delta.len() + 0.1, g.w, g.h) {
                output.push(Effect {
                    center: packed(start),
                    direction: packed(delta),
                    normal: [0.; 3],
                    age: 0.,
                    scale: 0.045,
                    air: 0.,
                    kind: Effect::BEAM,
                    seed: 0,
                });
            }
        }
        // The hosts expand the windward samples in a separate, two-quad draw.
        output.append(&mut self.entry.samples);
    }

    fn burst(&self, cam: &Camera, f: &Flight, e: &Event, w: f32, h: f32) -> Option<Effect> {
        let elapsed = f.time - e.time;
        let age = elapsed + self.tail;
        if !(0.0..e.cue.lifetime()).contains(&age) {
            return None;
        }
        let up = f.up();
        let east = f.east();
        let south = east.cross(up);
        let local = |v: Vec3| Vec3::new(v.dot(east), v.dot(up), v.dot(south));
        let floats = |v: Vec3| [v.x as f32, v.y as f32, v.z as f32];
        let mut n = Vec3::Y;
        let mut travel = Vec3::ZERO;
        let explosion = |kg: f64| {
            let scale = 0.11 * kg.cbrt() as f32 + 0.16 * e.radius;
            (Effect::EXPLOSION, scale.clamp(0.15, 28.))
        };
        let (kind, scale) = match e.cue {
            Cue::Impact {
                normal,
                closing,
                impulse,
                part,
                other,
            } => {
                if let Some(kg) = e.cue.impact_flash_kg() {
                    explosion(kg)
                } else {
                    if closing < 1.5 || impulse < 1. || normal.len() < 0.5 {
                        return None;
                    }
                    n = local(normal);
                    let kind = if metallic(f, e, part, other) {
                        Effect::METAL
                    } else if other.is_none() {
                        Effect::DUST
                    } else {
                        return None;
                    };
                    (
                        kind,
                        (closing * impulse * 0.0001).sqrt().sqrt().clamp(0.22, 3.) as f32,
                    )
                }
            }
            Cue::Slide {
                normal,
                slip,
                part,
                other,
            } => {
                let speed = slip.len();
                if speed < 1.8 || !metallic(f, e, part, other) {
                    return None;
                }
                n = local(normal);
                travel = local(slip) * (-1. / speed);
                (Effect::SPARKS, (speed as f32 / 10.).clamp(0.25, 2.))
            }
            Cue::Fracture => (Effect::FRAGMENTS, e.radius),
            Cue::Failure { .. } => (Effect::FRAGMENTS, e.radius),
            Cue::Shot { axis } => {
                travel = local(axis);
                (Effect::EXPLOSION, e.radius)
            }
            Cue::Explosion { part, kg } if part.natural() => {
                // Ejecta originate at a ground impact. The local horizon
                // need not be parallel to the pilot's at long range.
                n = local((e.pos - f.body.position(e.time)).normalized());
                let fuel = kg.cbrt() as f32;
                (
                    Effect::EJECTA,
                    (0.16 * fuel + 0.32 * e.radius).clamp(0.25, 28.),
                )
            }
            Cue::Explosion { kg, .. } => explosion(kg),
            Cue::Fire { .. } => (Effect::FIRE, e.radius),
            Cue::Leak {
                direction, rate, ..
            } => {
                n = local(direction);
                (Effect::LEAK, e.radius * level(rate, 1.) as f32)
            }
        };
        // Preserve sub-metre detail in orbit. Use a short ballistic arc for
        // the fragments. Sparks start on the surface and fall in the shader.
        let mut center = local((e.pos - f.pos) + e.vel * elapsed) - cam.eye;
        if !matches!(e.cue, Cue::Impact { other: None, .. })
            && !matches!(
                kind,
                Effect::SPARKS | Effect::DUST | Effect::METAL | Effect::EJECTA
            )
        {
            let gravity = f.body.mu() / (f.body.radius() + f.center_altitude()).powi(2);
            center.y -= 0.5 * gravity * age * age;
        }
        let bound = match kind {
            Effect::SPARKS | Effect::DUST | Effect::METAL => 8.,
            // Include the edge of the expanding skirt and its billows.
            Effect::EJECTA => 24. * f64::from(scale),
            _ => 20. * f64::from(scale),
        };
        cam.visible(center, bound, w, h).then(|| Effect {
            center: floats(center),
            age: age as f32,
            normal: floats(n),
            scale,
            direction: floats(travel),
            air: if matches!(e.cue, Cue::Shot { .. }) {
                // Sample the muzzle at discharge. Recoil and the camera's
                // present altitude must not change the expanding plume.
                let height = (e.pos - f.body.position(e.time)).len() - f.body.radius();
                exhaust_fx::plume_confinement(f.body.pressure_at_altitude(height), 1.) as f32
            } else {
                relative_density(f.body, e.time, e.pos).min(1.) as f32
            },
            kind,
            seed: (e.id as u32).wrapping_mul(0x85eb_ca6b),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::{
        craft::{Craft, EngineRole},
        flight::{ATMOSPHERE, Approach, EARTH_RADIUS},
        pilot::Command,
        recording::Session,
    };

    fn camera(distance: f64) -> Camera {
        Camera {
            eye: Vec3::Z * distance,
            tip: Vec3::ZERO,
            forward: Vec3::Z * -1.,
            right: Vec3::X,
            up: Vec3::Y,
            center: (720., 450.),
            focal: 860.,
        }
    }

    #[test]
    fn ablation_tracks_the_windward_face_as_the_hull_turns_and_shrinks() {
        use astral_explorers::recording::Start;
        let c = Craft::decode("KSP7 0 AaBa").unwrap();
        let mut f = Start::Meteors.run(&c).unwrap().sim;
        let mut model = Model::default();
        let mut strengths = Vec::new();
        for t in [0., 2., 6., 8.] {
            f.step_to(t);
            let d = &f.debris()[0];
            let local = |p: Vec3| {
                Vec3::new(
                    p.dot(f.east()),
                    p.dot(f.up()),
                    p.dot(f.east().cross(f.up())),
                )
            };
            let mut cam = camera(110.);
            cam.eye = cam.eye + local(d.pos - f.pos);
            model.flight(&f.display_group().instances, false, &f);
            model.draw_hulls(f.debris(), f.body, f.pos, local, &cam, (1440., 900.));
            let wake = &model.entry_wakes[0];
            let draw = &model.draws[0];
            if t == 0. {
                // A blue shock already exists before any material is lost.
                assert!(wake.air > 0.);
                assert_eq!(wake.normal[0], 0.);
                assert_eq!(draw.flex_count, 0);
                continue;
            }
            assert!(draw.flex_count >= 2);
            let header = model.flex[draw.flex_start as usize];
            let flow = vector([header[4], header[5], header[6]]);
            strengths.push(flow.len());
            assert!((flow.dot(flow) - f64::from(wake.normal[0])).abs() < 1e-6);
            // Reconstruct the displayed direction from the actual draw
            // axes, including the fragment's live change of scale.
            let axis = |i| vector([draw.pose[i], draw.pose[i + 1], draw.pose[i + 2]]);
            let front = axis(3) * flow.x + axis(6) * flow.y + axis(9) * flow.z;
            assert!(front.normalized().dot(vector(wake.direction).normalized()) < -0.999999);
            // A full particle budget must not switch off the skin.
            let mut full = vec![*wake; MAX_EFFECTS];
            let delta = local(d.pos - f.pos) - cam.eye;
            let skin = entry_fx::debris(&mut full, d, 0, delta, local, &cam, (1440., 900.));
            assert_eq!(full.len(), MAX_EFFECTS);
            assert_eq!(vector(skin), flow);
        }
        assert!(strengths[0] > 0. && strengths[0] < strengths[1]);
        let vacuum = Start::Asteroids.run(&c).unwrap().sim;
        model.flight(&vacuum.display_group().instances, false, &vacuum);
        assert!(model.entry_wakes.is_empty());
    }

    #[test]
    fn released_stage_shock_follows_its_leading_face_instead_of_its_mass_center() {
        let mut f = Flight::try_new(&Craft::lunar()).unwrap();
        f.launch();
        f.pos = Vec3::Y * (EARTH_RADIUS + 45_000.);
        let wind = f.body.surface_velocity(f.pos);
        f.vel = wind + f.direction() * 3000.;
        assert!(f.stage());
        // Isolate the detached stage in the surface sample buffer.
        f.vel = f.body.surface_velocity(f.pos);
        let d = &f.debris()[0];
        let travel = d.entry_heating().unwrap().velocity.normalized();
        let local = |p: Vec3| {
            Vec3::new(
                p.dot(f.east()),
                p.dot(f.up()),
                p.dot(f.east().cross(f.up())),
            )
        };
        let mut model = Model::default();
        let mut fx = entry_fx::Entry::default();
        let mut out = vec![];
        let cam = camera(165.);
        let size = (1440., 900.);
        model.flight(&f.display_group().instances, false, &f);
        model.draw_hulls(f.debris(), f.body, f.pos, local, &cam, size);
        fx.draw(&mut out, &model, &cam, &f, size);
        assert!(out.is_empty(), "a rocket stage must not get a meteor halo");
        let center = local(d.pos - f.pos) - cam.eye;
        let axis = local(travel);
        assert!(
            fx.samples
                .iter()
                .any(|p| (vector(p.center) - center).dot(axis) > 10.)
        );
        assert!(
            fx.samples
                .iter()
                .all(|p| p.kind == Effect::PLASMA && vector(p.normal).dot(axis) > 0.999)
        );
    }

    #[test]
    fn meteor_wake_trails_the_rotating_air_and_stops_in_vacuum() {
        use astral_explorers::recording::Start;
        let c = Craft::decode("KSP7 0 AaBa").unwrap();
        let mut flight = Start::Meteors.run(&c).unwrap().sim;
        flight.step_to(1.);
        flight.step_to(8.);
        assert_eq!(flight.debris().len(), 4);
        let d = &flight.debris()[0];
        let delta = d.pos - flight.pos;
        let east = flight.east();
        let up = flight.up();
        let local = |p: Vec3| Vec3::new(p.dot(east), p.dot(up), p.dot(east.cross(up)));
        let mut cam = camera(110.);
        cam.eye = cam.eye + local(delta);
        let draw = |f: &Flight| {
            let mut out = vec![];
            let mut model = Model::default();
            model.flight(&f.display_group().instances, false, f);
            model.draw_hulls(f.debris(), f.body, f.pos, local, &cam, (1440., 900.));
            entry_fx::Entry::default().draw(&mut out, &model, &cam, f, (1440., 900.));
            out
        };
        let out = draw(&flight);
        assert_eq!(out, draw(&flight));
        let wake = out.iter().find(|p| p.kind == Effect::ENTRY_WAKE).unwrap();
        let [x, y, z] = wake.direction.map(f64::from);
        let air = d.vel
            - d.body.velocity(d.time)
            - d.body.surface_velocity(d.pos - d.body.position(d.time));
        assert!(Vec3::new(x, y, z).normalized().dot(local(air).normalized()) < -0.999999);
        assert!(wake.air > 0.9);
        assert_eq!(wake.scale, d.entry_heating().unwrap().radius as f32);
        let sibling = &flight.debris()[3];
        assert!(out.iter().any(|p| p.kind == Effect::ENTRY_WAKE
            && p.seed != wake.seed
            && p.scale == sibling.entry_heating().unwrap().radius as f32));
        assert!(wake.normal[0] > 0.9);
        let vacuum = Start::Asteroids.run(&c).unwrap().sim;
        assert!(draw(&vacuum).is_empty());
    }

    #[test]
    fn entry_envelope_follows_rotating_air_and_pauses_without_history() {
        let mut f = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
        f.launch();
        let mut model = Model::default();
        let mut fx = entry_fx::Entry::default();
        let mut draw = |f: &Flight| {
            model.flight(&f.display_group().instances, false, f);
            let mut out = Vec::new();
            fx.draw(&mut out, &model, &camera(14.), f, (1440., 900.));
            out.append(&mut fx.samples);
            out
        };
        f.pos = Vec3::Y * (EARTH_RADIUS + 5500.);
        f.vel = f.body.surface_velocity(f.pos);
        assert!(draw(&f).is_empty());
        f.vel = f.vel + Vec3::X * 315.;
        let cloud = draw(&f);
        assert!(cloud.len() > 6);
        assert_eq!(cloud, draw(&f));
        assert!(cloud.iter().all(|v| v.kind == Effect::VAPOR && v.air > 0.9));
        f.vel = f.vel + Vec3::X * 180.;
        assert!(draw(&f).is_empty());
        f.pos = Vec3::Y * (EARTH_RADIUS + 70_000.);
        f.vel = f.body.surface_velocity(f.pos) - Vec3::Y * 7600.;
        let entry = draw(&f);
        assert!(!entry.is_empty());
        assert_eq!(entry, draw(&f));
        assert!(entry.iter().all(|p| p.kind == Effect::PLASMA
            && p.normal == [0., -1., 0.]
            && p.center[1] < 0.
            && p.air > 0.7
            && p.direction[1] >= 0.));
        assert!(entry.iter().any(|p| p.direction[1] > 0.));
        let radius = entry.iter().map(|p| p.center[0].abs()).fold(0., f32::max);
        assert!((radius - Part::Capsule.spec().width * 0.5).abs() < 0.08);
        f.vel = f.body.surface_velocity(f.pos) + Vec3::X * 7600.;
        let side = draw(&f);
        assert!(
            side.iter()
                .all(|p| p.normal[0] > 0.99 && p.direction[0] <= 0.)
        );
        // The narrow nose and the broad base have different forward depths.
        let extent = |axis: usize| {
            let values = side.iter().map(|p| p.center[axis]);
            values.clone().fold(f32::NEG_INFINITY, f32::max) - values.fold(f32::INFINITY, f32::min)
        };
        assert!(extent(0) > 0.22);
        assert!((extent(1) - Part::Capsule.spec().height).abs() < 0.08);
        f.pos = Vec3::Y * (EARTH_RADIUS + ATMOSPHERE);
        assert!(draw(&f).is_empty());
    }

    #[test]
    fn broadside_plasma_tracks_the_upstream_wing_and_recessed_fuselage() {
        use crate::platform::{Frame, test_input};
        let craft = Craft::decode(include_str!("../examples/survey-plane.craft")).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        f.set_throttle(0.);
        f.pos = Vec3::Y * (EARTH_RADIUS + 70_000.);
        let mut frame = Frame::default();
        let mut effects = Effects::default();
        let cam = camera(20.);
        for sign in [1., -1.] {
            f.vel = f.body.surface_velocity(f.pos) + Vec3::X * (7600. * sign);
            frame.effects.clear();
            frame.model.flight(&f.display_group().instances, false, &f);
            effects.draw(&mut Canvas::new(&mut frame, &test_input()), &cam, &f);
            let front = frame.effects.iter().filter(|p| p.kind == Effect::PLASMA);
            let x = |p: &Effect| p.center[0] * sign as f32;
            // Using the leading wingtip for the entire bow would put
            // the shock over two metres ahead of the exposed cabin.
            let cabin = f.model_tip_offset().y as f32 - Part::Capsule.spec().height;
            assert!(front.clone().any(|p| x(p) > 2.5));
            assert!(
                front
                    .clone()
                    .any(|p| p.center[1] > cabin && (0.2..0.9).contains(&x(p)))
            );
            assert!(front.clone().all(|p| x(p) > -2.5));
            assert!(front.filter(|p| p.center[1] > cabin).all(|p| x(p) < 1.));
        }
    }

    #[test]
    fn skid_crosses_from_concrete_onto_grass_then_ruptures_gradually() {
        let mut f = Flight::try_new(&Craft::decode("KSP7 0 AaBa").unwrap()).unwrap();
        f.launch();
        f.set_autopilot(false);
        f.set_throttle(0.);
        f.pos = f.pos + Vec3::Y * 0.07;
        f.vel = f.body.surface_velocity(f.pos) + Vec3::new(25., -1.2, 0.);
        let effects = Effects::default();
        let cam = camera(25.);
        let visible = |f: &Flight| {
            f.events()
                .iter()
                .filter_map(|e| effects.burst(&cam, f, e, 1440., 900.))
                .collect::<Vec<_>>()
        };
        for _ in 0..12 {
            f.step(1. / 60.);
        }
        let early = visible(&f);
        assert!(early.iter().any(|v| v.kind == Effect::LEAK));
        assert!(
            early
                .iter()
                .any(|v| v.kind == Effect::SPARKS && v.normal[1] > 0.99 && v.direction[0] < -0.9)
        );
        for _ in 0..62 {
            f.step(1. / 60.);
        }
        let late = visible(&f);
        assert!(late.iter().any(|v| v.kind == Effect::FIRE));
        assert!(late.iter().any(|v| v.kind == Effect::FRAGMENTS));
        assert!(
            late.iter()
                .all(|v| v.kind != Effect::EXPLOSION && v.kind != Effect::SPARKS)
        );
    }

    #[test]
    fn ground_explosion_anchors_the_fan_at_the_meteor_site() {
        use astral_explorers::recording::Start;
        let c = Craft::decode("KSP7 0 AaBa").unwrap();
        let mut flight = Start::Meteors.run(&c).unwrap().sim;
        flight.step_to(1.);
        flight.step_to(10.64);
        let event = flight
            .events()
            .iter()
            .find(|e| matches!(e.cue, Cue::Explosion { part, .. } if part.natural()))
            .unwrap();
        let up = flight.up();
        let east = flight.east();
        let local = |p: Vec3| Vec3::new(p.dot(east), p.dot(up), p.dot(east.cross(up)));
        let site = local(event.pos - flight.pos + event.vel * (flight.time - event.time));
        let mut cam = camera(160.);
        cam.eye = cam.eye + site;
        let packet = Effects::default()
            .burst(&cam, &flight, event, 1440., 900.)
            .unwrap();
        assert_eq!(packet.kind, Effect::EJECTA);
        assert!(packet.air > 0.9 && packet.scale > event.radius);
        assert!(packet.normal[1] > 0.999);
        assert!(packet.center[1].abs() < 1e-6);
        assert_eq!(packet.center[2], -160.);
        assert_eq!(packet.direction, [0.; 3]);
        let mut smaller = *event;
        if let Cue::Explosion { kg, .. } = &mut smaller.cue {
            *kg *= 0.001;
        }
        let puff = Effects::default()
            .burst(&cam, &flight, &smaller, 1440., 900.)
            .unwrap();
        assert!(puff.scale < packet.scale * 0.3);
    }

    #[test]
    fn vacuum_flashes_move_with_the_ship_and_expire_after_the_wreck_stops() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test();
        let cam = camera(25.);
        let mut fx = Effects::default();
        let e = Event {
            id: 12,
            time: f.time - 0.1,
            pos: f.pos - f.vel * 0.1 + f.east() * 0.25,
            vel: f.vel,
            cockpit: true,
            radius: 0.625,
            cue: Cue::Explosion {
                part: Part::Tank,
                kg: 500.,
            },
        };
        let flash = fx.burst(&cam, &f, &e, 1440., 900.).unwrap();
        assert_eq!(flash.air, 0.);
        assert_eq!(flash.kind, Effect::EXPLOSION);
        assert!((flash.center[0] - 0.25).abs() < 1e-5);
        assert_eq!(flash.center[2], -25.);
        assert_eq!(Some(flash), fx.burst(&cam, &f, &e, 1440., 900.));
        fx.tail = 1.6;
        assert!(fx.burst(&cam, &f, &e, 1440., 900.).is_none());
    }

    #[test]
    fn energetic_impacts_flash_and_outlast_contact_sparks() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test();
        let cam = camera(25.);
        let fx = Effects::default();
        let event = |cue, age| Event {
            id: 12,
            time: f.time - age,
            pos: f.pos,
            vel: Vec3::ZERO,
            cockpit: true,
            radius: 0.625,
            cue,
        };
        let impact = |closing, impulse| Cue::Impact {
            normal: f.up(),
            part: Part::Tank,
            other: Some(Part::Capsule),
            closing,
            impulse,
        };
        let packet = |e| fx.burst(&cam, &f, &e, 1440., 900.);
        let strong = impact(1000., 4000.);
        assert_eq!(packet(event(strong, 0.4)).unwrap().kind, Effect::EXPLOSION);
        assert_eq!(strong.lifetime(), 1.6);
        assert!(packet(event(strong, 1.61)).is_none());

        let weak = impact(3., 5.);
        assert_eq!(packet(event(weak, 0.1)).unwrap().kind, Effect::METAL);
        assert!(packet(event(weak, 0.4)).is_none());

        let hear = |cue, fresh| {
            let path = Listener::new(&cam, &f).path(f.pos, true);
            let mut mix = Mix::default();
            Effects::sample(&mut mix, &f, &event(cue, 0.), path, 0., fresh);
            mix
        };
        assert_eq!(hear(weak, true).explosion.gain(), 0.);
        let crash = hear(strong, true);
        assert!(crash.impact.gain() > 0. && crash.explosion.gain() > 0.);
        assert_eq!(crash.rumble.gain(), 0.);
        assert_eq!(hear(strong, false), Mix::default());

        let shot = packet(event(Cue::Shot { axis: f.east() }, 0.05)).unwrap();
        assert_eq!(shot.kind, Effect::EXPLOSION);
        assert_eq!(shot.direction, [1., 0., 0.]);
    }

    #[test]
    fn shot_confinement_samples_static_pressure_at_the_source() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test();
        let fx = Effects::default();
        let time = f.time - 0.1;
        let up = f.up();
        let east = f.east();
        let south = east.cross(up);
        for height in [0., 20_000., ATMOSPHERE + 100.] {
            let pos = f.body.position(time) + Vec3::Y * (f.body.radius() + height);
            let delta = pos - f.pos;
            let mut cam = camera(25.);
            cam.eye = cam.eye + Vec3::new(delta.dot(east), delta.dot(up), delta.dot(south));
            let event = Event {
                id: 12,
                time,
                pos,
                vel: Vec3::ZERO,
                cockpit: true,
                radius: 0.625,
                cue: Cue::Shot { axis: east },
            };
            let shot = fx.burst(&cam, &f, &event, 1440., 900.).unwrap();
            let expected = f
                .body
                .pressure_at_altitude(height)
                .clamp(0., 1.)
                .sqrt()
                .sqrt();
            assert!((f64::from(shot.air) - expected).abs() < 1e-6);
            let explosion = Event {
                cue: Cue::Explosion {
                    part: Part::Tank,
                    kg: 1.,
                },
                ..event
            };
            let burst = fx.burst(&cam, &f, &explosion, 1440., 900.).unwrap();
            assert!(
                (f64::from(burst.air) - relative_density(f.body, time, pos).min(1.)).abs() < 1e-6
            );
        }
    }

    #[test]
    fn external_path_requires_air_at_both_ends_and_tracks_pan_and_range() {
        let ear = |height| {
            let eye = Vec3::Y * (EARTH_RADIUS + height);
            Listener {
                eye,
                right: Vec3::X,
                body: Body::Earth,
                time: 0.,
                air: relative_density(Body::Earth, 0., eye),
            }
        };
        let sea = ear(0.);
        let thin = ear(9000.);
        let space = ear(ATMOSPHERE + 1.);
        let right = sea.path(sea.eye + Vec3::X * 10., false);
        assert!(right.pan > 0. && right.gain > 0.9);
        assert!(right.gain > sea.path(sea.eye + Vec3::X * 400., false).gain * 8.);
        assert!(right.gain > thin.path(thin.eye + Vec3::X * 10., false).gain);
        assert_eq!(space.path(sea.eye, false).gain, 0.);
        assert_eq!(sea.path(space.eye, false).gain, 0.);
        assert!(space.path(space.eye - Vec3::X, true).gain > 0.9);
    }

    #[test]
    fn orbital_throttle_and_impacts_conduct_once_while_dropped_motors_go_silent() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test();
        let mut fx = Effects {
            mix: Some(Mix::default()),
            ..Default::default()
        };
        let mut hear = |distance, flight: &Flight| {
            fx.mix = Some(Mix::default());
            fx.listen(&camera(distance), flight);
            fx.mix.unwrap()
        };
        let close = hear(10., &f);
        assert!(close.engine.gain() > 0.5);
        assert!(hear(1000., &f).engine.gain() < 0.06);
        assert_eq!(close.air.gain(), 0.);
        assert!(f.stage());
        f.set_throttle(0.);
        assert!(
            f.debris()
                .iter()
                .any(|d| d.instances().iter().any(|p| p.firing))
        );
        assert_eq!(hear(10., &f).engine.gain(), 0.);
        f.set_throttle(1.);
        assert!(hear(10., &f).engine.gain() > 0.3);

        let ship = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut pair = Flight::try_new(&ship).unwrap();
        pair.rendezvous_test(&ship, Approach::Closing).unwrap();
        pair.time_warp_to(60., 10.);
        assert!(hear(10., &pair).impact.gain() > 0.);
        assert_eq!(hear(10., &pair).impact.gain(), 0.);

        let mut muted = Effects::default();
        let run = Run::new(pair);
        muted.begin(&run, true, 0.016);
        assert!(muted.mix.is_none());
        muted.begin(&run, false, 0.016);
        muted.listen(&camera(10.), &run.sim);
        assert_eq!(muted.mix.unwrap().impact.gain(), 0.);
    }

    #[test]
    fn rocket_load_tracks_delivered_thrust_independently_of_zoom() {
        let c = Craft::decode("KSP7 0 ~02F0a~02AAa~01AEa").unwrap();
        let mut f = Flight::try_new(&c).unwrap();
        f.orbit_test();
        let hear = |f: &Flight, distance| {
            let mut fx = Effects {
                mix: Some(Mix::default()),
                ..Default::default()
            };
            fx.listen(&camera(distance), f);
            fx.mix.unwrap().engine
        };
        f.set_throttle(1.);
        let full = hear(&f, 10.);
        let far = hear(&f, 500.);
        assert!(full.gain() > 8. * far.gain());
        assert_eq!(full.source_intensity(), far.source_intensity());
        f.set_throttle(0.25);
        let partial = hear(&f, 10.);
        assert!(partial.gain() < 0.75 * full.gain());
        assert!((partial.source_intensity() * 4. - full.source_intensity()).abs() < 0.01);
        f.set_throttle(0.);
        assert_eq!(hear(&f, 10.), Channel::default());
    }

    #[test]
    fn wren_audio_follows_each_installed_shaft_and_quiets_at_cutoff() {
        for (part, blades) in [(Part::WrenProp, 2), (Part::WrenProp180, 3)] {
            let mut craft = Craft::empty();
            for p in [part, Part::WrenCabin, Part::DoveLfFuselage] {
                craft.insert(p, craft.stack_len()).unwrap();
            }
            let hear = |f: &Flight| {
                let mut fx = Effects {
                    mix: Some(Mix::default()),
                    ..Default::default()
                };
                fx.listen(&camera(10.), f);
                let mut mix = fx.mix.unwrap();
                assert_eq!(mix.engine.gain(), 0.);
                assert_eq!(mix.turbine.gain(), 0.);
                assert_eq!(mix.rotor(4).gain(), 0.);
                let rotor = mix.rotor(blades);
                let hz = f.propeller_hz(0).unwrap();
                assert!((f64::from(rotor.frequency()) - hz).abs() < 0.032);
                let load = (f.engine_output(0) / part.spec().thrust).clamp(0., 1.);
                let gain =
                    (hz / 40.) * (0.22 + 0.57 * load.sqrt()) / (1. + (10_f64 / 38.).powi(2)).sqrt();
                assert!((f64::from(rotor.gain()) - gain).abs() < 0.00001);
                rotor.gain()
            };
            let mut f = Flight::try_new(&craft).unwrap();
            assert_eq!(hear(&f), 0.);
            f.launch();
            f.step(1. / 60.);
            let onset = hear(&f);
            assert!(onset > 0.);
            for _ in 0..60 {
                f.step(1. / 60.);
            }
            let full = hear(&f);
            assert!(full > onset && full > 0.7);
            f.set_throttle(0.);
            let idle = hear(&f);
            assert!(idle > 0. && idle < full);
            f.step(0.1);
            assert!(hear(&f) < idle);

            let mut tank = craft.config(2).unwrap();
            tank.fuel = 0;
            craft.set_config(2, tank).unwrap();
            let mut dry = Flight::try_new(&craft).unwrap();
            dry.launch();
            dry.step(0.1);
            assert_eq!(dry.throttle, 1.);
            assert_eq!(hear(&dry), 0.);
        }
    }

    #[test]
    fn air_hardware_duct_noise_and_exhaust_follow_delivered_output() {
        use crate::air_power::tests::{design, start};
        let sample = |f: &Flight| {
            let mut fx = Effects {
                mix: Some(Mix::default()),
                ..Default::default()
            };
            let cam = camera(24.);
            fx.listen(&cam, f);
            let mix = fx.mix.unwrap();
            assert_eq!(mix.turbine.gain(), 0.);
            assert_eq!(mix.engine.gain(), 0.);
            let mut packets = Vec::new();
            exhaust_fx::draw(&mut packets, &cam, f, 1440., 900.);
            let thrust = f.engine_output(2);
            let gain = mix.duct.gain();
            if thrust > 0. {
                assert!(gain > 0.);
                assert_eq!(packets.len(), 1);
                let p = packets[0];
                assert_eq!(p.seed & 15, 10);
                let power = thrust / f.display_group().instances[2].part.spec().thrust;
                assert!((f64::from(p.normal[0]).powi(2) - power).abs() < 1e-5);
            } else {
                assert_eq!(gain, 0.);
                assert!(packets.is_empty());
            }
            gain
        };
        for (part, intake) in [
            (Part::DartRamjet, Part::ConeInlet),
            (Part::ArrowScramjet, Part::RampInlet),
        ] {
            let mut f = Flight::try_new(&design(part, Some(intake))).unwrap();
            start(&mut f, 0.35);
            let partial = sample(&f);
            assert!(partial > 0.);
            f.set_throttle(1.);
            assert_eq!(sample(&f), partial);
            f.step(0.1);
            assert!(sample(&f) > partial);
            f.set_throttle(0.);
            assert!(f.engine_response(2).unwrap() > 0.);
            assert_eq!(sample(&f), 0.);
            let mut wrong = Flight::try_new(&design(part, Some(Part::RootInlet))).unwrap();
            start(&mut wrong, 1.);
            assert_eq!(sample(&wrong), 0.);
        }
    }

    fn powered_dart(altitude: f64, speed: f64, pack_fill: u8) -> (Run, Instance) {
        let mut craft = crate::air_power::tests::design(Part::DartRamjet, Some(Part::ConeInlet));
        craft.insert(Part::StackSeparator, 1).unwrap();
        // Keep all liquid fuel local to the stage, in two small ASCENT packs.
        let packs = craft
            .attach(Part::from_code(688).unwrap(), 2, 0, 0, 2)
            .unwrap();
        for (index, fill) in [(2, 0), (packs, pack_fill)] {
            let mut config = craft.config(index).unwrap();
            config.fuel = fill;
            craft.set_config(index, config).unwrap();
        }
        let mut ring = craft.config(1).unwrap();
        ring.separator.as_mut().unwrap().charge_g = 500;
        craft.set_config(1, ring).unwrap();
        assert_eq!(craft.config(3).unwrap().role, EngineRole::Main);

        // Start in the Dart's envelope. Only the initial pose and speed
        // are prescribed. Ignition, ejection and fuel use are ordinary flight.
        let mut f = Flight::try_new(&craft).unwrap();
        f.set_autopilot(false);
        f.launch();
        f.pos = Vec3::Y * (EARTH_RADIUS + altitude);
        f.vel = f.body.surface_velocity(f.pos) + f.direction() * speed;
        let mut run = Run::new(f);
        for _ in 0..12 {
            run.tick();
        }
        let f = &run.sim;
        let dart = f.display_group().instances[3];
        assert_eq!(dart.part, Part::DartRamjet);
        assert!(run.running() && f.has_control() && f.debris().is_empty());
        assert!(f.engine_output(3) > 0. && f.engine_response(3).unwrap() > 0.5);
        println!(
            "{altitude} m  {speed} m/s  crew strain {:.4}  blackout {}",
            f.crew_strain(),
            f.blacked_out()
        );
        (run, dart)
    }

    #[test]
    fn air_hardware_released_duct_goes_quiet_at_fuel_cutoff_after_restore() {
        let (run, dart) = powered_dart(18_000., 650., 2);
        assert!(!run.sim.blacked_out());
        let mut live = Session::unrecorded(run);
        live.command(Command::Stage);
        check_released_duct(live, dart);
    }

    #[test]
    fn air_hardware_released_duct_blackout_blocks_pilot_command() {
        let (mut run, dart) = powered_dart(13_000., 900., 3);
        assert!(run.sim.blacked_out());
        let mut pilot = Session::unrecorded(run.clone());
        pilot.command(Command::Stage);
        let blocked = &pilot.run().sim;
        assert!(blocked.debris().is_empty());
        assert_eq!(blocked.topology_revision(), run.sim.topology_revision());
        assert_eq!(blocked.engine_output(3), run.sim.engine_output(3));

        // Independently match the physical cut in the library drive test.
        assert!(run.sim.stage());
        check_released_duct(Session::unrecorded(run), dart);
    }

    fn check_released_duct(mut live: Session, dart: Instance) {
        let release = live.run().sim.time;
        let cam = camera(24.);
        let sample = |run: &Run, fx: &mut Effects| {
            let f = &run.sim;
            assert_eq!(f.display_group().instances.len(), 1);
            let [d] = f.debris() else {
                panic!("expected one released stage")
            };
            assert_eq!(d.born_at(), release);
            assert_eq!(d.time, f.time);
            let parts = d.instances();
            // The only Dart moves to a different slot on the released hull.
            let slot = parts.iter().position(|p| p.index == dart.index).unwrap();
            assert_eq!(parts[slot].part, dart.part);
            assert_eq!(d.impact_damage()[slot], 0);
            let lf: f64 = (0..parts.len()).map(|i| d.propellants(i).unwrap()[0]).sum();
            let thrust = d.engine_output(slot);
            let rating = d.engine_rating(slot).thrust;
            assert!(rating > 0.);
            assert_eq!(parts[slot].firing, thrust > 0.);

            fx.begin(run, false, 1. / 60.);
            fx.listen(&cam, f);
            let duct = fx.mix.unwrap().duct;
            let mut packets = Vec::new();
            exhaust_fx::draw(&mut packets, &cam, f, 1440., 900.);
            if lf > 0. {
                assert!(thrust > 0. && duct.gain() > 0.);
                assert_eq!(packets.len(), 1);
                let p = packets[0];
                assert_eq!((p.kind, p.seed & 15), (Effect::EXHAUST, 10));
                let power = thrust / dart.part.spec().thrust;
                assert!((f64::from(p.normal[0]).powi(2) - power).abs() < 1e-5);
            } else {
                assert_eq!((lf, thrust, duct.gain()), (0., 0., 0.));
                assert!(packets.is_empty());
            }
            (d.time, lf, thrust, rating, duct, packets)
        };

        // Keep each listener alive across the transition to catch stale gain.
        let (mut a, mut b) = (Effects::default(), Effects::default());
        let at_cut = sample(live.run(), &mut a);
        assert!(at_cut.1 > 0.);
        live.command(Command::Suspend(true));
        let mut restored = Session::from_snapshot(&live.snapshot().unwrap()).unwrap();
        for s in [&mut live, &mut restored] {
            s.command(Command::Suspend(false));
        }
        assert_eq!(at_cut, sample(restored.run(), &mut b));
        let mut compare = |live: &Session, restored: &Session| {
            let observed = sample(live.run(), &mut a);
            assert_eq!(observed, sample(restored.run(), &mut b));
            let (time, lf, thrust, rating, duct, _) = observed;
            println!(
                "{time:.6} s  LF {lf:.6} kg  thrust {thrust:.1} / {rating:.1} N  gain {:.5}",
                duct.gain()
            );
            (time, lf, thrust / rating)
        };
        let (mut last, mut fuel, mut fraction) = compare(&live, &restored);
        assert_eq!(last, release);
        for tick in 1..=16 {
            live.tick();
            restored.tick();
            let (time, lf, delivered) = compare(&live, &restored);
            assert!(time > last && lf < fuel);
            if lf == 0. {
                // Even an immediate shutoff at the last lit sample cannot
                // dissipate that much drive in one tick. The thrust fraction
                // bounds the previous combustor response from below.
                let (_, fall) = dart.part.spec().air_response().unwrap();
                let residual = fraction * (-(time - last) / fall).exp();
                println!("dry tick +{tick}, residual drive lower bound {residual:.5}");
                assert!(tick > 1 && residual > 0.4);
                live.tick();
                restored.tick();
                let (next, dry, _) = compare(&live, &restored);
                assert!(next > time && dry == 0.);
                for s in [&mut live, &mut restored] {
                    s.command(Command::Suspend(true));
                }
                assert!(live.snapshot().unwrap() == restored.snapshot().unwrap());
                return;
            }
            (last, fuel, fraction) = (time, lf, delivered);
        }
        panic!("released Dart did not exhaust its fuel");
    }

    #[test]
    fn air_hardware_batch_keeps_a_mixed_shaft_and_turbine_separate_at_cutoff() {
        let mut craft = Craft::empty();
        for p in [Part::WrenProp, Part::WrenCabin, Part::Fuselage, Part::HF120] {
            craft.insert(p, craft.stack_len()).unwrap();
        }
        let mut f = Flight::try_new(&craft).unwrap();
        let sample = |f: &Flight| {
            let cam = camera(24.);
            let mut fx = Effects {
                mix: Some(Mix::default()),
                ..Default::default()
            };
            fx.listen(&cam, f);
            let mut mix = fx.mix.unwrap();
            let mut jets = Vec::new();
            exhaust_fx::draw(&mut jets, &cam, f, 1440., 900.);
            assert_eq!(mix.duct.gain(), 0.);
            let shaft = mix.rotor(2).frequency();
            let jet = mix.turbine.frequency();
            assert_eq!(jets.len(), usize::from(jet > 0.));
            if let Some(p) = jets.first() {
                assert_eq!(p.seed & 15, 8);
            }
            (shaft, jet, jets)
        };
        assert_eq!(sample(&f), (0., 0., vec![]));
        f.launch();
        f.step(0.15);
        let inventory = f.propellants(2);
        let active = sample(&f);
        assert!(active.0 > 0. && active.1 > 0.);
        assert_eq!(sample(&f), active);
        assert_eq!(f.propellants(2), inventory);
        f.set_throttle(0.);
        assert_eq!(sample(&f), (active.0, 0., vec![]));
    }

    #[test]
    fn aviation_audio_uses_delivered_thrust_and_measured_shaft_coast() {
        let hear = |flight: &Flight| {
            let mut fx = Effects {
                mix: Some(Mix::default()),
                ..Default::default()
            };
            fx.listen(&camera(10.), flight);
            let mix = fx.mix.unwrap();
            assert_eq!(mix.engine.gain(), 0.);
            mix
        };
        let c = Craft::decode(include_str!("../examples/caravan-pusher.craft")).unwrap();
        let mut f = Flight::runway(&c).unwrap();
        assert_eq!(hear(&f).rotor(4).frequency(), 0.);
        f.set_throttle(1.);
        for _ in 0..60 {
            f.step(1. / 60.);
        }
        let mut powered = hear(&f);
        let load = (f.engine_output(3) / Part::CaravanTurboprop.spec().thrust).clamp(0., 1.);
        let pitch = 2050. * (0.47 + 0.53 * load.sqrt());
        assert!((f64::from(powered.turbine.frequency()) - pitch).abs() < 0.032);
        assert!((powered.rotor(4).frequency() as f64 - f.propeller_hz(3).unwrap()).abs() < 0.032);
        assert!((10.0..31.7).contains(&powered.rotor(4).frequency()));
        f.set_throttle(0.);
        for _ in 0..42 {
            f.step(1. / 60.);
        }
        let mut coast = hear(&f);
        assert_eq!(coast.turbine.frequency(), 0.);
        assert!(coast.rotor(4).frequency() < powered.rotor(4).frequency());
        assert!((f64::from(coast.rotor(4).frequency()) - f.propeller_hz(3).unwrap()).abs() < 0.032);

        let jet = Craft::decode(include_str!("../examples/ducted-jet.craft")).unwrap();
        let mut j = Flight::runway(&jet).unwrap();
        j.set_throttle(0.3);
        assert_eq!(hear(&j).turbine.frequency(), 0.);
        j.step(0.4);
        let mut partial = hear(&j);
        assert_eq!(partial.rotor(4).frequency(), 0.);
        j.set_throttle(1.);
        assert_eq!(hear(&j).turbine.frequency(), partial.turbine.frequency());
        j.step(0.4);
        assert!(
            partial.turbine.frequency() > 0.
                && hear(&j).turbine.frequency() > partial.turbine.frequency()
        );
        j.set_throttle(0.);
        assert_eq!(hear(&j).turbine.frequency(), 0.);

        let sonic = Craft::decode(include_str!("../examples/sonic-jet.craft")).unwrap();
        let mut spear = Flight::runway(&sonic).unwrap();
        spear.set_throttle(1.);
        assert_eq!(hear(&spear).turbine.frequency(), 0.);
        for _ in 0..180 {
            spear.step(1. / 60.);
        }
        let pitch = hear(&spear).turbine.frequency();
        assert!((1200.0..=1280.0).contains(&pitch), "{pitch}");
    }

    #[test]
    fn steady_leak_does_not_pulse_with_the_spray_reports() {
        let f = Flight::try_new(&Craft::default()).unwrap();
        let path = Listener::new(&camera(12.), &f).path(f.pos, true);
        let gains = |phase: f64| {
            let mut mix = Mix::default();
            for age in [phase, phase + 0.1, phase + 0.2] {
                let event = Event {
                    id: 1,
                    time: f.time - age,
                    pos: f.pos,
                    vel: f.vel,
                    cockpit: true,
                    radius: 0.5,
                    cue: Cue::Leak {
                        part: Part::Tank,
                        direction: Vec3::Y,
                        rate: 4.,
                    },
                };
                Effects::sample(&mut mix, &f, &event, path, age, false);
            }
            [mix.leak.gain(), mix.spray.gain()]
        };
        let steady = gains(0.);
        for tick in 1..6 {
            for (gain, reference) in gains(tick as f64 / 60.).into_iter().zip(steady) {
                assert!(reference > 0.1 && (gain - reference).abs() < 1e-5);
            }
        }
        assert_eq!(gains(0.3), [0., 0.]);
    }

    #[test]
    fn leak_noise_follows_flow_and_a_hard_impact_rings_only_once() {
        let f = Flight::try_new(&Craft::default()).unwrap();
        let cam = camera(12.);
        let path = Listener::new(&cam, &f).path(f.pos, true);
        let make = |cue| Event {
            id: 1,
            time: f.time,
            pos: f.pos,
            vel: f.vel,
            cockpit: true,
            radius: 0.5,
            cue,
        };
        let hear = |e: &Event, fresh| {
            let mut mix = Mix::default();
            Effects::sample(&mut mix, &f, e, path, 0., fresh);
            mix
        };
        let leak = |rate| {
            hear(
                &make(Cue::Leak {
                    part: Part::Tank,
                    direction: Vec3::Y,
                    rate,
                }),
                false,
            )
        };
        let pinhole = leak(0.05);
        let split = leak(32.);
        let fire = hear(&make(Cue::Fire { part: Part::Tank }), false);
        assert!(fire.fire.gain() > 0.);
        assert_eq!(fire.engine.gain(), 0.);
        assert_eq!(pinhole.jet.gain(), 0.);
        assert!(pinhole.leak.gain() > pinhole.spray.gain());
        assert!(
            split.spray.gain() > split.leak.gain() && split.spray.gain() > pinhole.spray.gain()
        );
        let impact = |part| {
            make(Cue::Impact {
                part,
                other: None,
                normal: Vec3::Y,
                closing: 12.,
                impulse: 4200.,
            })
        };
        let hard = impact(Part::Tank);
        let soft = impact(Part::Capsule);
        assert!(hear(&hard, true).clang.gain() > 0.);
        assert_eq!(hear(&soft, true).clang.gain(), 0.);
        assert_eq!(hear(&hard, false), Mix::default());
        for (e, kind) in [(hard, Effect::METAL), (soft, Effect::DUST)] {
            let visible = Effects::default().burst(&cam, &f, &e, 1440., 900.).unwrap();
            assert_eq!(visible.kind, kind);
            assert_eq!(visible.normal, [0., 1., 0.]);
        }
    }

    #[test]
    fn heavy_burst_volume_follows_air_and_release_size() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        let hear = |f: &Flight, kg, cockpit, fresh| {
            let path = Listener::new(&camera(10.), f).path(f.pos, cockpit);
            let e = Event {
                id: 1,
                time: f.time,
                pos: f.pos,
                vel: f.vel,
                cockpit,
                radius: 1.,
                cue: Cue::Explosion {
                    part: Part::Tank,
                    kg,
                },
            };
            let mut mix = Mix::default();
            Effects::sample(&mut mix, f, &e, path, 0., fresh);
            mix
        };
        assert!(hear(&f, 100_000., false, true).rumble.gain() > 0.8);
        assert!(hear(&f, 100_000., true, true).rumble.gain() > 0.8);
        assert_eq!(hear(&f, 4., true, true).rumble.gain(), 0.);
        assert_eq!(hear(&f, 100_000., true, false), Mix::default());
        f.orbit_test();
        assert_eq!(hear(&f, 100_000., false, true), Mix::default());
        let inside = hear(&f, 100_000., true, true);
        assert!(inside.explosion.gain() > 0.8);
        assert_eq!(inside.rumble.gain(), 0.);
    }

    #[test]
    fn wind_requires_air_relative_motion() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        let mut fx = Effects {
            mix: Some(Mix::default()),
            ..Default::default()
        };
        fx.listen(&camera(15.), &f);
        assert!(fx.mix.unwrap().air.gain() < 0.0001);
        f.vel = f.vel + Vec3::X * 210.;
        fx.listen(&camera(15.), &f);
        assert!(fx.mix.unwrap().air.gain() > 0.6);
    }
}
