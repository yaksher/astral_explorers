//! A local proving ground on Earth. Obstacles, the loose test weight and
//! every rolling assembly use the same contact solver with explicit pairs.
//! The renderer builds its course from the exact shapes installed here.
use super::{
    EARTH_G, Vec3,
    mechanism::{BodyId, ContactId, Drive, Mechanism, Rigid, RunningGear, Unresolved},
};
pub use crate::craft::structure::MountState;
use crate::{airframe::Loads, craft::structure::Bracket, encounter::Piece};
#[path = "road_checkpoint.rs"]
mod checkpoint;
#[path = "road_replay.rs"]
mod replay;
pub use replay::{InputLog, InputLogError};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finish {
    Concrete,
    Lip,
    Step,
    Slick,
    Ramp,
    Fence,
}

#[derive(Clone, Copy, Debug)]
pub struct Slab {
    pub center: Vec3,
    pub size: Vec3,
    pub tilt: f64,
    pub finish: Finish,
}

impl Slab {
    const fn new(finish: Finish, center: [f64; 3], size: [f64; 3], tilt: f64) -> Self {
        Self {
            finish,
            center: Vec3::new(center[0], center[1], center[2]),
            size: Vec3::new(size[0], size[1], size[2]),
            tilt,
        }
    }
    fn grip(self) -> f64 {
        match self.finish {
            Finish::Slick => 0.10,
            Finish::Fence => 0.5,
            _ => 0.95,
        }
    }
}

pub const COURSE: &[Slab] = &[
    Slab::new(Finish::Concrete, [15., -0.5, 0.], [80., 1., 32.], 0.),
    Slab::new(Finish::Lip, [5.5, 0.005, 0.], [3., 0.01, 4.5], 0.),
    Slab::new(Finish::Step, [11., 0.025, 0.], [4., 0.05, 4.5], 0.),
    Slab::new(Finish::Slick, [16., 0.002, -7.], [24., 0.004, 5.], 0.),
    Slab::new(Finish::Ramp, [9., -0.05, 7.], [5., 0.84, 4.5], 0.16),
    Slab::new(Finish::Fence, [15., 0.65, 16.], [80., 1.3, 0.30], 0.),
    Slab::new(Finish::Fence, [15., 0.65, -16.], [80., 1.3, 0.30], 0.),
    Slab::new(Finish::Fence, [-25., 0.65, 0.], [0.30, 1.3, 32.], 0.),
    Slab::new(Finish::Fence, [55., 0.65, 0.], [0.30, 1.3, 32.], 0.),
];

/// Course surface above the reference sphere, in metres.
pub const DECK_HEIGHT: f64 = 0.24;
pub const BALL: f64 = 0.31;
pub const BALL_KG: f64 = 14.;
pub const TICK: f64 = 1. / 60.;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Pedal {
    #[default]
    Coast,
    Forward,
    Reverse,
    Brake,
    Crawl,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Input {
    pub pedal: Pedal,
    /// Positive turns left.
    pub steering: i8,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub center: Vec3,
    pub ahead: Vec3,
    pub up: Vec3,
}
impl Pose {
    fn new(body: &Rigid) -> Self {
        Self {
            center: body.center(),
            ahead: body.direction(Vec3::X),
            up: body.direction(Vec3::Y),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tire {
    pub mount: MountState,
    pub peak: f64,
    pub pose: Pose,
    pub stroke: f64,
    pub support: f64,
    pub slip: f64,
    pub effort: f64,
    pub spin: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Telemetry {
    pub frame: Pose,
    pub wheels: [Tire; 4],
    pub ball: Pose,
    pub speed: f64,
    pub distance: f64,
    pub time: f64,
    pub motor_work: f64,
    pub power: f64,
}

#[derive(Clone)]
pub struct Road {
    rig: Mechanism,
    lead: Vehicle,
    partner: Option<Box<Vehicle>>,
    ball: BodyId,
    lane: f64,
    control_tick: u64,
    time: f64,
    dt: f64,
}

#[derive(Clone)]
struct Vehicle {
    topology: u64,
    rover: RunningGear,
    mounts: [Bracket; 4],
    pairs: Vec<[ContactId; 4]>,
    distance: f64,
    work: f64,
    power: f64,
}

fn chassis() -> Piece {
    Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, RunningGear::DECK * 0.5)
}

fn rim() -> Piece {
    Piece::tapered(
        Vec3::ZERO,
        Vec3::Z,
        RunningGear::WIDTH,
        RunningGear::RADIUS,
        RunningGear::RADIUS,
    )
}

impl Default for Road {
    fn default() -> Self {
        Self::new(0.)
    }
}

impl Road {
    /// Lane offset in metres. The start line spans every test surface.
    pub fn new(lane: f64) -> Self {
        assert!(lane.abs() <= 13.);
        Self::start(Vec3::Z * lane, None)
    }

    /// Two separate chassis share the course and test weight. The
    /// partner starts on smooth concrete alongside the step lane.
    pub fn paired() -> Self {
        Self::start(Vec3::ZERO, Some(Vec3::Z * -3.4))
    }

    fn start(start: Vec3, peer: Option<Vec3>) -> Self {
        let mut rig = Mechanism::default();
        let mut lead = Vehicle::install(&mut rig, start);
        let mut partner = peer.map(|p| Box::new(Vehicle::install(&mut rig, p)));
        let ball = rig.insert(Rigid::sphere(Vec3::new(17., BALL, 0.5), BALL, BALL_KG));
        let ball_shape = Piece::sphere(Vec3::ZERO, BALL);
        for &slab in COURSE {
            let base = rig.insert(Rigid::fixed(slab.center).rotated(Vec3::Z * slab.tilt));
            let shape = Piece::cuboid(Vec3::ZERO, Vec3::X, Vec3::Y, slab.size * 0.5);
            let mu = slab.grip();
            rig.collide([base, ball], [shape, ball_shape], mu);
            lead.surface(&mut rig, base, shape, mu);
            if let Some(other) = partner.as_mut() {
                other.surface(&mut rig, base, shape, mu);
            }
        }
        lead.surface(&mut rig, ball, ball_shape, 0.5);
        if let Some(other) = partner.as_mut() {
            other.surface(&mut rig, ball, ball_shape, 0.5);
            // A rounded rolling witness overstates wheel width by a
            // factor of three. Use the finite disk for mutual contact,
            // which remains valid after either suspension breaks.
            for (left, a) in lead.hull() {
                for (right, b) in other.hull() {
                    rig.collide([left, right], [a, b], 0.65);
                }
            }
        }
        Self {
            rig,
            lead,
            partner,
            ball,
            lane: start.z,
            control_tick: 0,
            time: 0.,
            dt: 0.,
        }
    }

    /// A shared control group fans out pilot intent, never impulses.
    pub fn tick(&mut self, input: Input) -> Result<(), Unresolved> {
        self.drive(input, input)
    }

    /// Both commands take effect on the same tick boundary. Units with
    /// no pilot coast. All controls use the same pre-step observations.
    pub fn drive(&mut self, lead: Input, partner: Input) -> Result<(), Unresolved> {
        self.drive_units(Some(lead), Some(partner))
    }

    /// None releases the steering servo as well as the shaft motor.
    /// A linked driver may instead coast while actively steering.
    pub fn drive_units(
        &mut self,
        lead: Option<Input>,
        partner: Option<Input>,
    ) -> Result<(), Unresolved> {
        // Count consumed control boundaries, including the last sample
        // when a cast stops short of the requested physical time.
        self.control_tick += 1;
        let before = self.lead.command(&mut self.rig, lead);
        let other = self
            .partner
            .as_ref()
            .map(|b| b.command(&mut self.rig, partner));
        let result = self.rig.step(TICK, Vec3::Y * (-EARTH_G));
        self.dt = result.map_or_else(|e| e.elapsed, |_| TICK);
        self.time += self.dt;
        let mut released = self.lead.accept(&mut self.rig, before, self.dt);
        if let (Some(peer), Some(start)) = (&mut self.partner, other) {
            released |= peer.accept(&mut self.rig, start, self.dt);
        }
        if released {
            self.rig.refit();
        }
        result
    }

    pub fn view(&self) -> Telemetry {
        self.lead.view(self)
    }
    pub fn partner(&self) -> Option<Telemetry> {
        self.partner.as_ref().map(|v| v.view(self))
    }
    pub fn revisions(&self) -> [u64; 2] {
        [
            self.lead.topology,
            self.partner.as_ref().map_or(0, |v| v.topology),
        ]
    }
}

impl Vehicle {
    fn install(rig: &mut Mechanism, start: Vec3) -> Self {
        let rover = RunningGear::install(rig, start, 0., EARTH_G);
        let origin = super::mechanism::Origin::new(start);
        rig.recenter(rover.frame, origin);
        for w in rover.wheels {
            rig.recenter(w.disk, origin);
        }
        let mounts = std::array::from_fn(|i| {
            let hub = RunningGear::hub(i);
            let axis = Vec3::Z * hub.z.signum();
            let root = Vec3::X * hub.x + axis * (RunningGear::DECK.z * 0.5);
            Bracket::new(root, hub, axis, 0.044)
        });
        Self {
            rover,
            mounts,
            pairs: Vec::with_capacity(COURSE.len() + 1),
            distance: 0.,
            work: 0.,
            power: 0.,
            topology: 0,
        }
    }

    fn surface(&mut self, rig: &mut Mechanism, body: BodyId, shape: Piece, grip: f64) {
        rig.collide([body, self.rover.frame], [shape, chassis()], grip);
        let tread = RunningGear::tread();
        self.pairs.push(
            self.rover
                .wheels
                .map(|w| rig.collide([body, w.disk], [shape, tread], grip)),
        );
    }

    fn hull(&self) -> impl Iterator<Item = (BodyId, Piece)> {
        std::iter::once((self.rover.frame, chassis()))
            .chain(self.rover.wheels.map(|w| (w.disk, rim())))
    }

    fn command(&self, rig: &mut Mechanism, input: Option<Input>) -> Vec3 {
        let body = rig.body(self.rover.frame);
        let before = body.center();
        let Some(input) = input else {
            for w in self.rover.wheels {
                rig.coast_wheel(w.drive);
            }
            return before;
        };
        let speed = body.velocity().dot(body.direction(Vec3::X));
        // Keep lateral acceleration manageable as speed rises. Coasting
        // unpowers the drives. Braking explicitly requests zero shaft rate.
        let curvature = 0.43 * f64::from(input.steering.clamp(-1, 1)) / (1. + speed * speed / 12.);
        let command = match input.pedal {
            Pedal::Coast => Drive::Off,
            Pedal::Brake => Drive::Rate(0.),
            Pedal::Crawl => Drive::Rate(-1. / RunningGear::RADIUS),
            Pedal::Forward | Pedal::Reverse => Drive::Off,
        };
        self.rover.command(rig, curvature, command);
        if matches!(input.pedal, Pedal::Forward | Pedal::Reverse) {
            // Torque falls to zero at the unloaded shaft speed. Read each
            // actual wheel, so an airborne or sliding tire cannot run away.
            let sign = if input.pedal == Pedal::Forward {
                -1.
            } else {
                1.
            };
            let frame_spin = rig.body(self.rover.frame).spin();
            for wheel in self.rover.wheels {
                let disk = rig.body(wheel.disk);
                let omega = (disk.spin() - frame_spin).dot(disk.direction(Vec3::Z));
                let torque = sign * 32. * ((32. - omega * sign) / 8.).clamp(0., 1.);
                rig.command(wheel.drive, Drive::Effort(torque));
            }
        }
        for (mount, wheel) in self.mounts.iter().zip(self.rover.wheels) {
            if matches!(mount.state, MountState::Disabled | MountState::Detached) {
                rig.command(wheel.drive, Drive::Off);
            }
        }
        before
    }
    fn accept(&mut self, rig: &mut Mechanism, before: Vec3, dt: f64) -> bool {
        let released = self.react(rig, dt);
        if released {
            self.topology += 1;
        }
        self.distance += (rig.body(self.rover.frame).center() - before).len();
        let work = self
            .rover
            .wheels
            .iter()
            .map(|w| {
                let r = rig.reading(w.drive);
                r.motor_work + r.steering_work
            })
            .sum::<f64>();
        self.power = if dt > 0. { (work - self.work) / dt } else { 0. };
        self.work = work;
        released
    }

    fn react(&mut self, rig: &mut Mechanism, dt: f64) -> bool {
        let frame = rig.body(self.rover.frame);
        let x = frame.direction(Vec3::X);
        let y = frame.direction(Vec3::Y);
        let z = x.cross(y);
        let local = |a: Vec3| Vec3::new(x.dot(a), y.dot(a), z.dot(a));
        let on_frame = |r: super::mechanism::Transmitted| Loads {
            force: local(r.push) * -1.,
            torque: local(r.angular[0]),
        };
        let mut released = false;
        for (i, wheel) in self.rover.wheels.iter().enumerate() {
            let mount = &mut self.mounts[i];
            if mount.state == MountState::Detached {
                continue;
            }
            let r = rig.reaction(wheel.drive);
            mount.respond(on_frame(r.support), on_frame(r.impact), dt);
            if mount.state == MountState::Detached {
                self.detach(rig, i);
                released = true;
            } else if mount.state != MountState::Sound {
                // A bottomed suspension may have blocked part of an
                // earlier bend. Refit it as the wheel unloads.
                self.rover.bend(rig, i, mount.set());
            }
        }
        released
    }

    /// Register the extra contacts in release order. Restore repeats
    /// these edits before applying the saved contact history.
    fn detach(&self, rig: &mut Mechanism, i: usize) {
        let wheel = self.rover.wheels[i];
        rig.release(wheel.drive);
        // Now free to tumble. Use the real disk width for
        // side contacts and let the rover roll over the wheel.
        let disk = rim();
        for pairs in &self.pairs {
            rig.reshape(pairs[i], wheel.disk, disk);
        }
        let shell = chassis();
        rig.collide([self.rover.frame, wheel.disk], [shell, disk], 0.75);
        for (j, peer) in self.rover.wheels.iter().enumerate() {
            if j != i && self.mounts[j].state != MountState::Detached {
                rig.collide([peer.disk, wheel.disk], [disk, disk], 0.75);
            }
        }
    }

    fn view(&self, road: &Road) -> Telemetry {
        let frame = road.rig.body(self.rover.frame);
        let wheels = std::array::from_fn(|i| {
            let w = self.rover.wheels[i];
            let disk = road.rig.body(w.disk);
            let mut impulse = 0.;
            let mut slip = 0_f64;
            for ids in &self.pairs {
                let c = road.rig.contact(ids[i]);
                if c.impulse.y > 0. {
                    impulse += c.impulse.y;
                    slip = slip.max(c.slip);
                }
            }
            let drive = road.rig.reading(w.drive);
            Tire {
                mount: self.mounts[i].state,
                peak: self.mounts[i].peak,
                pose: Pose::new(disk),
                stroke: if self.mounts[i].state == MountState::Detached {
                    0.
                } else {
                    drive.travel
                },
                effort: drive.effort,
                spin: disk.spin().dot(disk.direction(Vec3::Z)),
                support: if road.dt > 0. { impulse / road.dt } else { 0. },
                slip,
            }
        });
        Telemetry {
            frame: Pose::new(frame),
            wheels,
            ball: Pose::new(road.rig.body(road.ball)),
            speed: frame.velocity().dot(frame.direction(Vec3::X)),
            distance: self.distance,
            time: road.time,
            motor_work: self.work,
            power: self.power,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convoy_controls_share_a_tick_and_leave_both_frames_free() {
        let go = Input {
            pedal: Pedal::Forward,
            steering: 0,
        };
        let stop = Input {
            pedal: Pedal::Brake,
            steering: 0,
        };
        let mut road = Road::paired();
        for _ in 0..140 {
            road.tick(go).unwrap();
        }
        let lead = road.view();
        let other = road.partner().unwrap();
        assert_eq!(lead.time, other.time);
        assert!(lead.motor_work > 0. && other.motor_work > 0.);
        assert!((other.frame.center.x - lead.frame.center.x).abs() > 0.01);
        for _ in 0..100 {
            road.drive(stop, go).unwrap();
        }
        let a = road.view();
        let b = road.partner().unwrap();
        eprintln!(
            "independent speeds {:.3} {:.3} m/s, separation {:.3} m",
            a.speed,
            b.speed,
            (a.frame.center - b.frame.center).len()
        );
        assert!(a.speed.abs() < 0.05 && b.speed > 7.);
        assert_eq!(a.ball.center, b.ball.center);

        // Drive into the unpowered unit on an unobstructed lane.
        // Without an actual impact the latter cannot move horizontally.
        let mut road = Road::start(Vec3::Z * 11., Some(Vec3::new(3., 0., 11.)));
        for _ in 0..100 {
            road.drive_units(Some(go), None).unwrap();
        }
        let a = road.view();
        let b = road.partner().unwrap();
        eprintln!(
            "after push {:.3} {:.3} m, {:.3} {:.3} m/s",
            a.frame.center.x, b.frame.center.x, a.speed, b.speed
        );
        let readings = road
            .partner
            .as_ref()
            .unwrap()
            .rover
            .wheels
            .map(|w| road.rig.reading(w.drive));
        eprintln!(
            "work {} J steering {:?} drive {:?}",
            b.motor_work,
            readings.map(|r| r.steering_work),
            readings.map(|r| r.motor_work)
        );
        assert!(b.frame.center.x > 4. && b.speed > 1.);
        assert!(
            readings
                .iter()
                .all(|r| r.motor_work == 0. && r.effort == 0. && r.steering_work == 0.)
        );
        assert_eq!(b.motor_work, 0.);
        assert!(b.frame.center.x - a.frame.center.x > 1.5);
    }

    #[test]
    fn damaged_suspension_keeps_its_stroke_on_ramp_landing() {
        use Pedal::*;
        // Ramp runs 11, 23 and 41 of rover_stress. A hard landing can
        // bend a mount at full compression on either side of the frame.
        let mut peak = 0_f64;
        for commands in [
            &[(Forward, 0), (Forward, 0), (Forward, 1)][..],
            &[(Forward, 0), (Forward, 0), (Forward, -1)],
            &[
                (Forward, 0),
                (Crawl, -1),
                (Reverse, -1),
                (Crawl, -1),
                (Coast, 0),
                (Coast, -1),
                (Forward, 1),
                (Forward, 0),
            ],
        ] {
            let mut road = Road::new(7.);
            let mut bent = false;
            for tick in 0..commands.len() * 83 {
                let (pedal, steering) = commands[tick / 83];
                road.tick(Input { pedal, steering }).unwrap();
                for w in road.view().wheels {
                    peak = peak.max(w.stroke.abs());
                    if !bent && w.stroke > 0.099 && w.mount != MountState::Sound {
                        // The current socket and permanent material set
                        // may differ while the physical stop carries load.
                        let before = road.checkpoint().unwrap();
                        let mut copy = Road::from_checkpoint(&before).unwrap();
                        let next = Input { pedal, steering };
                        let mut reference = road.clone();
                        copy.tick(next).unwrap();
                        reference.tick(next).unwrap();
                        assert_eq!(copy.checkpoint().unwrap(), reference.checkpoint().unwrap());
                        bent = true;
                    }
                }
            }
            assert!(bent);
        }
        eprintln!("peak damaged suspension stroke {peak:.9} m");
        assert!(peak < RunningGear::TRAVEL_LIMIT + 0.0002);
    }

    #[test]
    fn paired_squeeze_respects_extension_stop_and_floor() {
        // Start at course 23, just before the partner's right front
        // wheel is pinched against the deck. Small changes much earlier
        // in the drive can send the vehicles past one another instead.
        let mut road =
            Road::from_checkpoint(include_bytes!("../benchmarks/rover/course23-304.ktr")).unwrap();
        assert_eq!(road.control_tick(), 304);
        let mut depth = 0_f64;
        let mut extension = 0_f64;
        let mut load = 0_f64;
        for _ in 304..332 {
            road.drive(
                Input {
                    pedal: Pedal::Forward,
                    steering: 0,
                },
                Input::default(),
            )
            .unwrap();
            let w = road.partner().unwrap().wheels[1];
            depth = depth.max(RunningGear::RADIUS - w.pose.center.y);
            extension = extension.max(-w.stroke);
            if w.stroke < -0.099 {
                load = load.max(w.support);
            }
        }
        eprintln!("squeeze depth {depth:.9} m, extension {extension:.9} m, support {load:.1} N");
        assert!(load > 500., "did not exercise the loaded stop");
        assert!(depth < 0.0002 && extension < RunningGear::TRAVEL_LIMIT + 0.0002);
        assert_eq!(road.control_tick(), 332);
    }

    #[test]
    fn drive_the_course() {
        for (lane, pedal, ticks) in [
            (0., Pedal::Crawl, 1200),
            (0., Pedal::Forward, 540),
            (7., Pedal::Forward, 420),
            (-7., Pedal::Forward, 420),
        ] {
            let mut run = Road::new(lane);
            let mut high = 0f64;
            let mut slip = 0f64;
            let mut unloaded = 0;
            for i in 0..ticks {
                run.tick(Input { pedal, steering: 0 })
                    .unwrap_or_else(|e| panic!("lane={lane} tick={i} {e:?}"));
                let v = run.view();
                high = high.max(v.frame.center.y);
                for wheel in v.wheels {
                    slip = slip.max(wheel.slip);
                }
                if v.wheels.iter().all(|wheel| wheel.support == 0.) {
                    unloaded += 1;
                }
            }
            let view = run.view();
            eprintln!("mounts {:?}", view.wheels.map(|w| (w.mount, w.peak)));
            assert!(view.frame.up.y > 0.98 && view.motor_work.is_finite());
            if pedal == Pedal::Crawl || lane != 0. {
                assert!(view.wheels.iter().all(|w| w.mount == MountState::Sound));
            }
            if pedal == Pedal::Crawl {
                assert!(view.frame.center.x > 19. && view.ball.center.x > 20.);
                assert!((view.speed - 1.).abs() < 0.005 && high > 0.57);
            } else if lane > 0. {
                assert!(high > 1.2 && unloaded > 15 && slip < 0.2);
            } else if lane < 0. {
                assert!(high < 0.55 && unloaded == 0 && slip > 1.);
            } else {
                // A simultaneous fence collision can leave a vanishing
                // fraction of a substep for the suspension constraints.
                assert!((53.5..54.4).contains(&view.frame.center.x));
                // The broken front end can rebound slightly while the
                // rear motors still run. It must stay inside the fence.
                assert!(view.speed.abs() < 0.5 && high < 1.5);
                let hits = view.wheels.map(|w| w.mount);
                assert!(hits.contains(&MountState::Detached));
                assert!(hits.contains(&MountState::Disabled));
                for t in view.wheels {
                    assert!(t.pose.center.y > 0.06 && t.pose.center.x < 54.86);
                    if t.mount == MountState::Detached || t.mount == MountState::Disabled {
                        assert_eq!(t.effort, 0.);
                    }
                }
            }
            eprintln!(
                "{lane} {pedal:?} pos {:?}, v {:.5} slip {slip:.4}, ypeak {high:.3} air {unloaded} ball {:?}",
                view.frame.center, view.speed, view.ball.center
            );
        }
    }
}
