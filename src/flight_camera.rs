//! Follow frames are inertial until the final conversion into the renderer's
//! local tangent frame. The camera never feeds a pose back to the simulation.
use super::*;
use crate::draw::{self, rect};
#[path = "camera_pose.rs"]
mod pose;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Follow {
    #[default]
    Auto,
    Pair,
    Free,
    Orbital,
    Chase,
    Locked,
    Cabin,
}
impl Follow {
    fn next(self) -> Self {
        match self {
            Self::Auto | Self::Pair => Self::Free,
            Self::Free => Self::Orbital,
            Self::Orbital => Self::Chase,
            Self::Chase => Self::Locked,
            Self::Locked | Self::Cabin => Self::Auto,
        }
    }
    fn resolve(self, f: &Flight) -> Self {
        if self != Self::Auto {
            return self;
        }
        if let Some(t) = f.target()
            && f.body == t.body
            && f.center_altitude() > 5000.
        {
            let delta = t.pos - f.pos;
            if delta.dot(delta) < 2000. * 2000. {
                return Self::Pair;
            }
        }
        let floor = f.body.atmosphere();
        if f.status == Status::Flying && f.orbit().periapsis > floor {
            Self::Orbital
        } else {
            Self::Free
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "AUTO",
            Self::Pair => "PAIR",
            Self::Free => "FREE",
            Self::Orbital => "ORBITAL",
            Self::Chase => "CHASE",
            Self::Locked => "LOCKED",
            Self::Cabin => "CABIN",
        }
    }
}

// Unit vectors pointing from the subject toward the eye and to screen right.
#[derive(Clone, Copy)]
struct Look {
    back: Vec3,
    right: Vec3,
}
impl Look {
    fn turn(self, axis: Vec3, angle: f64) -> Self {
        Self {
            back: self.back.rotated(axis, angle),
            right: self.right.rotated(axis, angle),
        }
    }
    fn orbit(self, yaw: f64, elevation: f64) -> Self {
        let side = self.turn(self.back.cross(self.right), yaw);
        side.turn(side.right, -elevation)
    }
    // Swing the sight line on a great circle, then level the horizon.
    // Linear interpolation would collapse the axes at a half turn.
    fn blend(self, to: Self, t: f64) -> Self {
        let cross = self.back.cross(to.back);
        let angle = cross.len().atan2(self.back.dot(to.back));
        let axis = if cross.len() > 1e-10 {
            cross.normalized()
        } else {
            self.right
        };
        let end = self.turn(axis, angle);
        let roll = end
            .right
            .cross(to.right)
            .dot(to.back)
            .atan2(end.right.dot(to.right));
        let pose = self.turn(axis, angle * t);
        pose.turn(pose.back, roll * t)
    }
    // Keep the segment from the subject to the eye clear of the surface.
    // Up to the horizon use sphere intersection, beyond it use the tangent.
    fn above_ground(self, target: Vec3, f: &Flight, distance: f64) -> Self {
        let r = target.len();
        let up = target.normalized();
        let radius = f.body.radius();
        let floor = radius + f.terrain().height(f.body, up, f.time) + 0.55;
        let tangent = ((r - floor) * (r + floor)).max(0.).sqrt();
        let mut limit = if distance < tangent {
            -(tangent * tangent + distance * distance) / (2. * r * distance)
        } else {
            -tangent / r
        };
        let sine = up.dot(self.back).clamp(-1., 1.);
        // Sample the sight line from the eye inward at successively
        // shorter ranges. Only the part inside the relief shell needs
        // height queries. Lift the sight line over the highest obstruction.
        let side = (self.back - up * sine).normalized();
        let mut d = distance;
        while d > 0.4 {
            let s = sine.max(limit);
            let at = target + (up * s + side * (1. - s * s).max(0.).sqrt()) * d;
            if at.len() < radius + astral_explorers::terrain::MAX_HEIGHT + 1. {
                let floor = radius + f.terrain().height(f.body, at.normalized(), f.time) + 0.55;
                limit = limit
                    .max(((floor - r) * (floor + r) - d * d) / (2. * r * d))
                    .min(1.);
            }
            d *= 0.6;
        }
        if sine >= limit {
            return self;
        }
        let axis = self.back.cross(up);
        let axis = if axis.len() > 1e-9 {
            axis.normalized()
        } else {
            self.right
        };
        self.turn(axis, limit.asin() - sine.asin())
    }
}

#[derive(Clone, Copy)]
struct Framing {
    from_tip: f64,
    span: f64,
}
impl Framing {
    fn fit(size: StackSize, f: &Flight) -> Self {
        let h = f64::from(size.height());
        let scale = 1.43 + 0.38 * (1. - (-f.center_altitude().max(0.) / 600.).exp());
        Self {
            from_tip: h * 0.5 - f64::from(size.axial),
            span: h.max(9.) * scale,
        }
    }
    fn blend(self, to: Self, t: f64) -> Self {
        Self {
            from_tip: self.from_tip + (to.from_tip - self.from_tip) * t,
            span: self.span + (to.span - self.span) * t,
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct FlightCamera {
    pub mode: Follow,
    orbit: Orbit,
    active: Option<Follow>,
    heading: f64,
    look: Option<Look>,
    transition: Option<(Look, f64)>,
    fit: Option<Framing>,
    size: (f32, f32),
    separation: Option<(Framing, f64)>,
    pub distance: f64,
}

fn ease(t: f64) -> f64 {
    t * t * (3. - 2. * t)
}

impl FlightCamera {
    pub fn set_view(&mut self, name: &str, zoom: f64) -> Result<(), &'static str> {
        self.mode = match name {
            "auto" => Follow::Auto,
            "free" => Follow::Free,
            "orbital" => Follow::Orbital,
            "chase" => Follow::Chase,
            "locked" => Follow::Locked,
            "cabin" => Follow::Cabin,
            _ => return Err("Expected auto, free, orbital, chase, locked or cabin"),
        };
        self.orbit.zoom = zoom.clamp(1e-6, 3.) as f32;
        Ok(())
    }
    pub fn toggle_cabin(&mut self) {
        self.mode = if self.mode == Follow::Cabin {
            Follow::Auto
        } else {
            Follow::Cabin
        };
        self.active = None;
        self.orbit = Orbit::default();
        self.look = None;
    }
    pub fn cancel_drag(&mut self) {
        self.orbit.drag = None;
    }
    pub fn update(&mut self, g: &Canvas, cycle: bool, captured: bool) {
        if cycle {
            self.mode = self.mode.next();
            self.active = None;
        }
        if g.hit(b'C') {
            *self = Self::default();
        }
        let viewport = rect(0., 0., g.w, g.h);
        self.orbit
            .navigate(g, viewport, !captured, (1e-6, 3.), 0.112);
    }
    pub fn active(&self) -> Follow {
        self.active.unwrap_or(self.mode)
    }
    fn follow(&mut self, f: &Flight, dt: f64) -> Look {
        let up = f.up();
        let east = f.east();
        let south = east.cross(up);
        let surface = Look {
            back: south,
            right: east,
        };
        let mode = self.mode.resolve(f);
        let frame = match mode {
            Follow::Auto => unreachable!(),
            Follow::Free => surface,
            Follow::Cabin => f.hatch().map_or(surface, |h| Look {
                back: h.out,
                right: h.right,
            }),
            Follow::Pair => Look {
                back: Vec3::Z,
                right: Vec3::X,
            },
            // +X east and -Z north at the launch site. These axes stay
            // fixed in space even as the local vertical rotates underneath.
            Follow::Orbital => Look {
                back: Vec3::Y,
                right: Vec3::X,
            },
            Follow::Chase => {
                let v = f.surface_velocity();
                let (x, z) = (v.dot(east), v.dot(south));
                if x.hypot(z) > 0.5 {
                    self.heading = (-x).atan2(-z);
                }
                surface.orbit(self.heading, 0.)
            }
            Follow::Locked => Look {
                back: f.direction() * -1.,
                right: f.right(),
            },
        };
        let pitch = if mode == Follow::Free && self.mode == Follow::Auto {
            let height = match f.body.atmosphere() {
                0. => flight::ATMOSPHERE,
                depth => depth,
            };
            -0.15 + 0.44 * ease((f.center_altitude() / height).clamp(0., 1.))
        } else {
            0.
        };
        if self.active != Some(mode) {
            self.transition = self.look.map(|prev| (prev, 0.));
            if mode == Follow::Pair && self.look.is_none() {
                self.orbit.yaw = -0.32;
                self.orbit.elevation = 0.42;
            } else if matches!(mode, Follow::Chase | Follow::Locked) {
                self.orbit.yaw = 0.;
                self.orbit.elevation = 0.18;
            } else if self.look.is_some() || mode == Follow::Orbital {
                // Keep the current bearing when switching reference frames.
                let prev = self.look.unwrap_or_else(|| {
                    // At the first orbital view keep the limb in frame even
                    // when the orbit is several radii above a small moon.
                    let r = f.body.radius();
                    let limb = (r / (r + f.center_altitude().max(0.))).acos();
                    surface.orbit(
                        self.orbit.yaw,
                        (self.orbit.elevation + 0.29).max(limb - 0.10),
                    )
                });
                let vertical = frame.back.cross(frame.right);
                self.orbit.yaw = prev.back.dot(frame.right).atan2(prev.back.dot(frame.back));
                self.orbit.elevation =
                    (prev.back.dot(vertical).clamp(-1., 1.).asin() - pitch).clamp(-1.48, 1.48);
            }
            self.active = Some(mode);
        }
        let desired = frame.orbit(
            self.orbit.yaw,
            (self.orbit.elevation + pitch).clamp(-1.5, 1.5),
        );
        if let Some((start, elapsed)) = self.transition {
            let t = (elapsed + dt) / 0.45;
            self.transition = (t < 1.).then_some((start, elapsed + dt));
            if t < 1. {
                return start.blend(desired, ease(t));
            }
        }
        desired
    }

    fn framing(&mut self, f: &Flight, size: StackSize, dt: f64) -> Framing {
        let dimensions = (size.axial, size.overhang);
        if self.size != dimensions {
            // The model tip is continuous through a cut, even when the
            // mass origin jumps. A second cut starts at the displayed pose.
            self.separation = self.fit.map(|prev| (prev, 0.));
            self.size = dimensions;
        }
        let mut fit = Framing::fit(size, f);
        if let Some((start, elapsed)) = self.separation {
            let t = elapsed / 0.78;
            self.separation = (t < 1.).then_some((start, elapsed + dt));
            if t < 1. {
                fit = start.blend(fit, ease(t));
            }
        }
        self.fit = Some(fit);
        fit
    }

    fn view(&mut self, area: Rect, size: StackSize, f: &Flight, dt: f64) -> Camera {
        let fit = self.framing(f, size, dt);
        let tip = f.model_tip_offset();
        let mut target = tip + f.direction() * fit.from_tip;
        let mut near = fit.span * 1.38;
        let mut suit_view = None;
        if let Some(eva) = f.eva()
            && let Some(hatch) = f.hatch()
        {
            use flight::astronaut::Motion;
            let (right, back) = if matches!(eva.motion, Motion::Jetpack | Motion::Gripping) {
                (hatch.right, hatch.out)
            } else {
                hatch.surface_axes(f.up())
            };
            let arm = eva.motion == Motion::AccessArm;
            let free = eva.motion == Motion::Jetpack;
            let delta = hatch.sill - eva.feet;
            let yaw = if arm {
                0.87
            } else if free {
                0.23
            } else {
                0.41
            };
            let look = Look { back, right }.orbit(self.orbit.yaw + yaw, self.orbit.elevation);
            target = eva.feet - f.pos + back.cross(right) * 0.71;
            if arm {
                target = target + delta * 0.42;
            }
            near = if arm { 5.3 + delta.len() * 0.62 } else { 4.9 };
            suit_view = Some(look);
        } else if self.mode == Follow::Cabin
            && let Some(hatch) = f.hatch()
        {
            target = hatch.sill - f.pos + hatch.up * 0.98 - hatch.out * 1.2;
            near = 3.6;
        } else if self.mode.resolve(f) == Follow::Pair
            && let Some(other) = f.target()
        {
            let delta = other.pos - f.pos;
            let distance = delta.len();
            // Aim between the outer ends, accounting for different
            // vehicle sizes. Keep the player's zoom and orbit controls.
            let a = f64::from(size.height()) * 0.56;
            let b = other.radius();
            let shift = (0.5 * (distance + b - a)).clamp(0., distance);
            target = delta.normalized() * shift;
            let span = (a + shift).max(b + distance - shift) * 2.;
            let aspect = f64::from(area.h / area.w);
            near = near.max(b * 3.1).max(span * (2.24 * aspect).max(0.96));
        }
        // Interpolate in log distance. At full pullback even a small lander
        // has the same range as a tall booster, independent of stage changes.
        let zoom = f64::from(self.orbit.zoom);
        self.distance = if zoom >= 1. {
            near / zoom
        } else {
            near * (30_000_000. / near).powf(zoom.log10() / -6.)
        };
        let primary = f.up() * (f.body.radius() + f.center_altitude());
        let look = suit_view
            .unwrap_or_else(|| self.follow(f, dt))
            .above_ground(primary + target, f, self.distance);
        self.look = Some(look);
        let east = f.east();
        let up = f.up();
        let south = east.cross(up);
        let local = |v: Vec3| Vec3::new(v.dot(east), v.dot(up), v.dot(south));
        Camera {
            eye: local(target + look.back * self.distance),
            forward: local(look.back * -1.),
            right: local(look.right),
            up: local(look.back.cross(look.right)),
            center: (area.cx(), area.cy()),
            focal: 1.38 * f64::from(area.h),
            tip: local(tip),
        }
    }

    pub(super) fn compose(
        &mut self,
        g: &mut Canvas,
        area: Rect,
        size: StackSize,
        f: &Flight,
    ) -> Camera {
        let cam = self.view(area, size, f, f64::from(g.i.dt.clamp(0., 0.1)));
        let pixels = f64::from(size.height()) * cam.focal / self.distance;
        if pixels < 16. {
            let opacity = ((16. - pixels) / 9.).min(1.);
            let (x, y) = cam.screen(cam.view_vector(cam.eye * -1.));
            for (c, w) in [(draw::INK, 4.), (draw::WHITE, 1.8)] {
                let color = draw::alpha(c, (255. * opacity) as u8);
                g.ring(x, y, 7., w, color);
                for side in [-1., 1.] {
                    g.line((x + 7. * side, y), (x + 13. * side, y), w, color);
                }
            }
            g.fill(rect(x - 1.5, y - 1.5, 3., 3.), draw::GOLD);
        }
        cam
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::craft::Craft;

    const AREA: Rect = rect(0., 77., 1340., 520.);

    fn parking() -> Flight {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.launch();
        f.set_throttle(0.);
        f.pos = Vec3::Y * 690_000.;
        f.vel = Vec3::X * (flight::VALE_G * flight::VALE_RADIUS.powi(2) / f.pos.len()).sqrt();
        f
    }

    #[test]
    fn initial_orbital_camera_shows_the_limb_of_small_moons() {
        for body in [Body::Fleck, Body::Sulfur, Body::Rime] {
            let mut f = Flight::try_new(&Craft::default()).unwrap();
            f.orbit_test_at(body);
            let mut camera = FlightCamera::default();
            let look = camera.follow(&f, 0.);
            let limb = (body.radius() / (body.radius() + f.center_altitude())).asin();
            let angle = look.back.dot(f.up()).acos();
            assert!((angle - limb).abs() < 0.12, "{body:?}");
        }
    }

    #[test]
    fn flight_camera_inputs_keep_their_own_view_while_paused() {
        use crate::{
            Game,
            mission::View,
            platform::{Frame, test_input},
        };

        let mut game = Game::default();
        game.launch();
        let mut frame = Frame::default();
        let mut input = test_input();
        input.hits[b'P' as usize] = 1;
        game.render(&input, &mut frame);
        let camera = |game: &Game| {
            let crate::Screen::Flight(m) = &game.screen else {
                panic!("expected flight")
            };
            let camera = &m.camera;
            (camera.mode, camera.orbit.yaw, camera.distance)
        };
        let original = camera(&game);
        input.hits.fill(0);
        input.mx = input.width - 90.;
        input.my = 70.;
        input.pressed = true;
        input.down = true;
        game.render(&input, &mut frame);
        assert_eq!(camera(&game).0, Follow::Free);
        input.mx = 44.;
        input.my = 410.;
        input.pressed = false;
        game.render(&input, &mut frame);
        assert!((camera(&game).1 - original.1).abs() < 1e-12);

        // Open sky at the left edge, outside the central framing area.
        input.down = false;
        input.right_pressed = true;
        input.right_down = true;
        input.scroll = -6.;
        game.render(&input, &mut frame);
        input.mx += 45.;
        input.right_pressed = false;
        input.scroll = 0.;
        game.render(&input, &mut frame);
        let adjusted = camera(&game);
        assert!((adjusted.1 - original.1).abs() > 0.1);
        assert!(adjusted.2 > original.2);

        input.hits[b'M' as usize] = 1;
        game.render(&input, &mut frame);
        assert!(game.mission().view == View::Map);
        input.mx += 350.;
        game.render(&input, &mut frame);
        assert!(game.mission().view == View::Pilot);
        assert_eq!(camera(&game), adjusted);

        for (key, mode) in [
            (b'V', Follow::Orbital),
            (b'V', Follow::Chase),
            (b'V', Follow::Locked),
            (b'C', Follow::Auto),
        ] {
            let mut input = test_input();
            input.hits[key as usize] = 1;
            game.render(&input, &mut frame);
            assert_eq!(camera(&game).0, mode);
        }
        assert_eq!(camera(&game), original);
        // Recovery shortcuts open the menu without discarding the flight.
        game.mission().run.sim.launch();
        for (key, label) in [(b'R', "REVERT TO LAUNCH"), (27, "REVERT TO VAB")] {
            let mut input = test_input();
            input.hits[key as usize] = 1;
            game.render(&input, &mut frame);
            assert_eq!(
                game.mission().run.sim.status,
                if key == b'R' {
                    Status::Flying
                } else {
                    Status::Pad
                }
            );
            input.hits.fill(0);
            let button = frame.texts[..frame.active_labels]
                .iter()
                .find(|t| t.text == label)
                .unwrap();
            input.mx = button.x + 10.;
            input.my = button.y + button.size * 0.5;
            input.pressed = true;
            game.render(&input, &mut frame);
        }
        assert!(matches!(game.screen, crate::Screen::Bay));
    }

    #[test]
    fn follow_frames_use_inertial_north_local_horizon_surface_heading_and_ship_roll() {
        let mut f = parking();
        let mut camera = FlightCamera::default();
        let a = camera.follow(&f, 0.);
        assert_eq!(camera.active(), Follow::Orbital);
        assert!(a.right.z.abs() < 1e-12);
        f.pos = Vec3::X * 690_000.;
        f.vel = Vec3::Y * -f.vel.len();
        assert!((camera.follow(&f, 1.).back - a.back).len() < 1e-12);
        f.vel = f.body.surface_velocity(f.pos) + Vec3::Z * 25.;
        let free = camera.follow(&f, 1.);
        assert_eq!(camera.active(), Follow::Free);
        assert!(free.right.dot(f.up()).abs() < 1e-12);
        camera.mode = Follow::Chase;
        let chase = camera.follow(&f, 1.);
        assert!(chase.back.z < -0.98);
        f.vel = f.body.surface_velocity(f.pos);
        assert_eq!(camera.follow(&f, 1.).back, chase.back);
        camera.mode = Follow::Locked;
        let locked = camera.follow(&f, 1.);
        assert_eq!(locked.right, f.right());
        assert!(locked.back.dot(f.direction()) < -0.98);
        f.vel = Vec3::Y * -2262.;
        f.steer(0., 0., 1.);
        f.step(0.5);
        let rolled = camera.follow(&f, 1.);
        assert!((rolled.right - locked.right).len() > 0.01);
        assert!((rolled.right - f.right()).len() < 1e-10);
    }

    #[test]
    fn landing_does_not_reframe_the_vehicle() {
        let craft = Craft::default();
        let mut f = Flight::try_new(&craft).unwrap();
        f.launch();
        let size = craft.check().size;
        let mut camera = FlightCamera::default();
        camera.set_view("auto", 1.4).unwrap();
        let before = camera.view(AREA, size, &f, 0.);
        let distance = camera.distance;
        f.status = Status::Landed;
        let after = camera.view(AREA, size, &f, 0.1);
        assert_eq!(camera.distance, distance);
        assert_eq!(after.eye, before.eye);
        assert_eq!(after.forward, before.forward);
    }

    #[test]
    fn cut_preserves_tip_on_screen_then_pans_and_zooms_to_survivor() {
        let mut f = parking();
        assert!(f.stage()); // Drop the side motors before testing the axial cut.
        let report = Craft::default().check();
        let size = |ship: &Flight| report.groups[ship.stages().len() - 1].size;
        let mut camera = FlightCamera::default();
        let before = camera.view(AREA, size(&f), &f, 0.);
        let distance = camera.distance;
        assert!(f.stage());
        let start = camera.view(AREA, size(&f), &f, 0.1);
        assert!((before.eye - before.tip - (start.eye - start.tip)).len() < 1e-8);
        let mut previous = distance;
        for _ in 0..8 {
            camera.view(AREA, size(&f), &f, 0.1);
            assert!(camera.distance <= previous);
            assert!(previous - camera.distance < distance * 0.25);
            previous = camera.distance;
        }
        let goal = Framing::fit(size(&f), &f);
        assert!(camera.distance < distance);
        assert_eq!(camera.distance, goal.span * 1.38);
        assert_eq!(camera.fit.unwrap().from_tip, goal.from_tip);
    }

    #[test]
    fn flight_zoom_clears_surface_and_leaves_coast_unchanged() {
        let mut f = parking();
        f.step(1.);
        let state = (f.time, f.coast_epoch(), f.pos, f.vel);
        let mut camera = FlightCamera::default();
        let size = Craft::default().check().size;
        let mut input = crate::platform::test_input();
        input.mx = 540.;
        input.my = 320.;
        input.scroll = -200.;
        let mut frame = crate::platform::Frame::default();
        camera.update(&Canvas::new(&mut frame, &input), false, false);
        let view = camera.view(AREA, size, &f, 0.);
        assert!(camera.distance > 20_000_000.);
        assert!((view.eye + Vec3::Y * f.pos.len()).len() > f.body.radius());
        assert_eq!(state, (f.time, f.coast_epoch(), f.pos, f.vel));
        let pad = Flight::try_new(&Craft::default()).unwrap();
        for mode in [
            Follow::Auto,
            Follow::Free,
            Follow::Orbital,
            Follow::Chase,
            Follow::Locked,
        ] {
            camera.mode = mode;
            camera.orbit.elevation = -1.48;
            let view = camera.view(AREA, size, &pad, 1.);
            let center = view.eye + Vec3::Y * pad.pos.len();
            let nearest =
                center - view.forward * center.dot(view.forward).clamp(-camera.distance, 0.);
            assert!(nearest.len() >= pad.body.radius());
            assert!((view.forward.cross(view.up) - view.right).len() < 1e-9);
        }
    }
}
