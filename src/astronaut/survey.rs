//! A field notebook belongs to the crew of one ship. Only the writer can
//! take a reading, and only a successful boarding can file a pair.
use super::*;
use surface::Kind;

pub const SITE_SPACING: f64 = 15.;
const BOOT_GAP: f64 = 0.002;

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Reading {
    pub body: Body,
    // A unit direction in the terrain atlas, independent of the epoch,
    // camera, elevation and the location of the primary in world space.
    fixed: Vec3,
    pub elevation: f64,
    /// Angle in degrees between local vertical and the terrain normal.
    pub slope: f64,
}

impl Reading {
    /// Degrees north and east. The atlas has north at -Z, zero east at +Y.
    pub fn coordinates(self) -> (f64, f64) {
        (
            -self.fixed.z.clamp(-1., 1.).asin().to_degrees(),
            self.fixed.x.atan2(self.fixed.y).to_degrees(),
        )
    }

    /// Great-circle distance between the two subpoints on the mean sphere.
    pub fn separation(self, other: Self) -> f64 {
        let (a, b) = (self.fixed, other.fixed);
        self.body.radius() * a.cross(b).len().atan2(a.dot(b))
    }

    fn valid(self) -> bool {
        let (low, high) = self.body.terrain_bounds();
        self.body.is_solid()
            && (self.fixed.len() - 1.).abs() < 1e-9
            && (low..=high).contains(&self.elevation)
            && (0. ..=90.).contains(&self.slope)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum FieldSurvey {
    First { site: Reading, walked: f64 },
    Ready([Reading; 2]),
    Filed([Reading; 2]),
}

/// The HUD and the command gate use the same check at their respective
/// committed epochs. A moving pilot can see the measurements but cannot log.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SiteCheck {
    NoHatch,
    OffGround,
    Paved,
    Water,
    Moving,
    Walk,
    Log,
    Return,
}

impl Flight {
    pub fn field_survey(&self) -> Option<&FieldSurvey> {
        self.crew.survey.as_deref()
    }

    // Accept an actual terrain contact. A walking suit can also be standing
    // on a roof or at water level. Ties and embedded boots go to hardware.
    fn soil(&self, feet: Vec3) -> Result<Reading, SiteCheck> {
        let body = self.body;
        let up = (feet - body.position(self.time)).normalized();
        let fixed = body.rotation().carry(up, -self.time);
        if !body.is_solid() {
            return Err(SiteCheck::OffGround);
        }
        let levels = self.terrain.fixed_levels(body, fixed);
        if levels.floor < levels.height {
            return Err(SiteCheck::Water);
        }
        if body == Body::Earth && self.terrain.paved_fixed(fixed) {
            return Err(SiteCheck::Paved);
        }
        let hit =
            surface::nearest(self, feet, Kind::Terrain, BOOT_GAP).ok_or(SiteCheck::OffGround)?;
        let reach = hit.distance + 1e-6;
        if self.ships().any(|ship| {
            ship.body == body
                && surface::hull_near(ship, feet, reach)
                    .is_some_and(|(probe, mut pieces)| pieces.any(|p| p.nearest(probe).0 <= reach))
        }) || body == Body::Earth
            && ground::site_solids(feet, self.time, reach)
                .any(|p| p.nearest(ground::site_position(feet, self.time)).0 <= reach)
        {
            return Err(SiteCheck::OffGround);
        }
        Ok(Reading {
            body,
            fixed,
            elevation: levels.floor,
            slope: up
                .cross(hit.normal)
                .len()
                .atan2(up.dot(hit.normal))
                .to_degrees(),
        })
    }

    fn ground_speed(&self, eva: &Eva) -> f64 {
        let center = self.body.center(self.time);
        (eva.velocity - center.v - self.body.surface_velocity(eva.feet - center.r)).len()
    }

    fn survey_hatch_available(&self) -> bool {
        self.status != Status::Crashed && self.pilot_slot().is_some()
    }

    /// Credit actual boot travel only during commanded steps on dry soil.
    /// A jump, ride, or long wait cannot replace walking between sites.
    pub(super) fn survey_step(&mut self, eva: &Eva, start: f64) {
        let Some(FieldSurvey::First { site, walked }) = self.field_survey() else {
            return;
        };
        if *walked >= SITE_SPACING
            || site.body != self.body
            || eva.motion != Motion::Walking
            || !eva.moving
            || !self.eva_controllable()
            || !self.survey_hatch_available()
            || self.soil(eva.feet).is_err()
        {
            return;
        }
        let dt = if self.status == Status::Pad {
            CONTROL_DT
        } else {
            self.time - start
        };
        let (stride, seconds) = eva.pace.cycle();
        let step = self.ground_speed(eva).min(stride / seconds) * dt;
        if let Some(FieldSurvey::First { walked, .. }) = self.crew.survey.as_deref_mut() {
            *walked = (*walked + step).min(SITE_SPACING);
        }
    }

    pub fn survey_site(&self) -> (SiteCheck, Option<Reading>) {
        if !self.survey_hatch_available() {
            return (SiteCheck::NoHatch, None);
        }
        let Some(eva) = self.eva().filter(|_| self.eva_controllable()) else {
            return (SiteCheck::OffGround, None);
        };
        if let Some(FieldSurvey::Ready(_)) = self.field_survey() {
            return (SiteCheck::Return, None);
        }
        if eva.motion != Motion::Walking {
            return (SiteCheck::OffGround, None);
        }
        let here = match self.soil(eva.feet) {
            Ok(reading) => reading,
            Err(why) => return (why, None),
        };
        let check = if let Some(FieldSurvey::First { site, walked }) = self.field_survey()
            && (site.body != here.body
                || *walked < SITE_SPACING
                || site.separation(here) < SITE_SPACING)
        {
            SiteCheck::Walk
        } else if eva.moving || !(0. ..=0.01).contains(&self.ground_speed(eva)) {
            SiteCheck::Moving
        } else {
            SiteCheck::Log
        };
        (check, Some(here))
    }

    pub(crate) fn log_site(&mut self) {
        let (SiteCheck::Log, Some(here)) = self.survey_site() else {
            return;
        };
        self.crew.survey = Some(Box::new(match self.field_survey() {
            Some(FieldSurvey::First { site, .. }) => FieldSurvey::Ready([*site, here]),
            _ => FieldSurvey::First {
                site: here,
                walked: 0.,
            },
        }));
    }

    pub(super) fn finish_survey(&mut self) {
        match self.field_survey().copied() {
            Some(FieldSurvey::Ready(pair)) => {
                self.crew.survey = Some(Box::new(FieldSurvey::Filed(pair)))
            }
            // Never let a later flight supply the other end of a walk.
            Some(FieldSurvey::First { .. }) => self.crew.survey = None,
            _ => {}
        }
    }

    pub(in crate::flight) fn valid_survey(&self) -> bool {
        let Some(survey) = self.field_survey() else {
            return true;
        };
        // The assigned pod can be destroyed during an EVA. The pilot may
        // still save the walk, but the normal boarding gate stays closed.
        if self.crew.pod.is_none_or(|id| id >= self.ground.loss.len())
            || self
                .pilot_slot()
                .is_some_and(|slot| !self.display_group().instances[slot].part.crewed_command())
        {
            return false;
        }
        match survey {
            FieldSurvey::First { site, walked } => {
                self.eva().is_some()
                    && site.valid()
                    && site.body == self.body
                    && (0. ..=SITE_SPACING).contains(walked)
            }
            FieldSurvey::Ready([a, b]) | FieldSurvey::Filed([a, b]) => {
                a.valid()
                    && b.valid()
                    && a.body == b.body
                    && a.separation(*b) >= SITE_SPACING
                    && (matches!(survey, FieldSurvey::Filed(_))
                        || self.eva().is_some() && a.body == self.body)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        pilot::{Command, Run},
        recording::{Edit, Recording, Session, Start},
    };

    fn walk(s: &mut Session, direction: Vec3, steps: usize) {
        s.command(Command::SuitSticks(direction));
        for _ in 0..steps {
            s.tick();
        }
        s.command(Command::SuitSticks(Vec3::ZERO));
        s.tick();
    }

    fn first() -> Session {
        let mut s = Session::recorded(Craft::decode("KSP7 0 AaBaDa").unwrap(), Start::Pad).unwrap();
        s.command(Command::Eva);
        s.command(Command::LogSite);
        assert!(s.run().sim.field_survey().is_none());
        walk(&mut s, Vec3::Y * -1., 220);
        assert_eq!(s.run().sim.survey_site().0, SiteCheck::Paved);
        s.command(Command::LogSite);
        assert!(s.run().sim.field_survey().is_none());
        walk(&mut s, Vec3::X, 600);
        assert_eq!(s.run().sim.survey_site().0, SiteCheck::Log);
        s.command(Command::Pause);
        s.command(Command::LogSite);
        s.command(Command::Pause);
        assert!(s.run().sim.field_survey().is_none());
        s.command(Command::LogSite);
        assert!(matches!(
            s.run().sim.field_survey(),
            Some(FieldSurvey::First { .. })
        ));
        s
    }

    fn replay(s: &Session) -> Session {
        let raw = s.recording().unwrap().encode().unwrap();
        Recording::decode(&raw).unwrap().resume().unwrap()
    }

    #[test]
    fn pad_walk_files_once_across_save_replay_and_fleet_changes() {
        let mut s = first();
        s.command(Command::Suspend(true));
        let mut restored = Session::from_snapshot(&s.snapshot().unwrap()).unwrap();
        let mut replayed = replay(&s);
        let mut reports = Vec::new();
        for run in [&mut s, &mut restored, &mut replayed] {
            run.command(Command::Suspend(false));
            walk(run, Vec3::X, 486); // 14.985 m
            run.command(Command::LogSite);
            assert_eq!(run.run().sim.survey_site().0, SiteCheck::Walk);
            walk(run, Vec3::X, 34);
            run.command(Command::LogSite);
            run.command(Command::LogSite);
            run.command(Command::Board);
            let Some(FieldSurvey::Ready([a, b])) = run.run().sim.field_survey().copied() else {
                panic!()
            };
            assert_eq!(a.body, Body::Earth);
            assert!((a.separation(b) - 520. * 1.85 / 60.).abs() < 0.001);
            assert!((b.coordinates().1 - a.coordinates().1).abs() > 0.0001);
            walk(run, Vec3::X * -1., 1120);
            walk(run, Vec3::Y, 220);
            assert!(run.run().sim.can_board());
            run.command(Command::Board);
            assert_eq!(
                run.run().sim.field_survey(),
                Some(&FieldSurvey::Filed([a, b]))
            );
            run.command(Command::Board);
            run.command(Command::Eva);
            run.command(Command::Board);
            run.command(Command::Suspend(true));
            assert!(run.run().sim.eva().is_none());
            assert_eq!(
                run.run().sim.field_survey(),
                Some(&FieldSurvey::Filed([a, b]))
            );
            reports.push(run.snapshot().unwrap());
        }
        assert!(reports.iter().all(|bytes| bytes == &reports[0]));
        assert!(replay(&s).snapshot().unwrap() == reports[0]);
        let filed = s.run().sim.field_survey().copied();
        s.edit(Edit::Launch {
            name: "Other".into(),
            craft: Box::new(Craft::default()),
            orbit: Some(Body::Earth),
            boarding: false,
        })
        .unwrap();
        assert!(s.run().sim.field_survey().is_none());
        let mut copy = Session::from_snapshot(&s.snapshot().unwrap()).unwrap();
        copy.edit(Edit::Pilot(1)).unwrap();
        assert_eq!(copy.run().sim.field_survey().copied(), filed);
    }

    #[test]
    fn filed_report_snapshots_after_a_pod_crash_or_fatal_eva() {
        let craft = Craft::decode("KSP7 0 AaEaIaFaHa").unwrap();
        let mut s = Session::recorded(craft, Start::Pad).unwrap();
        s.command(Command::Eva);
        walk(&mut s, Vec3::Y * -1., 400);
        walk(&mut s, Vec3::X, 600);
        s.command(Command::LogSite);
        walk(&mut s, Vec3::X, 520);
        s.command(Command::LogSite);
        walk(&mut s, Vec3::X * -1., 1120);
        walk(&mut s, Vec3::Y, 400);
        s.command(Command::Board);
        let filed = s.run().sim.field_survey().copied();
        assert!(matches!(filed, Some(FieldSurvey::Filed(_))));

        s.command(Command::Throttle(1.));
        s.command(Command::Stage);
        for _ in 0..900 {
            s.tick();
            if s.run().sim.altitude() > 120. {
                break;
            }
        }
        assert!(s.run().sim.altitude() > 120.);
        // Release the tank so the capsule itself hits the ground.
        s.command(Command::Throttle(0.));
        s.command(Command::Stage);
        assert_eq!(s.run().sim.stages().len(), 1);
        for _ in 0..1800 {
            s.tick();
            if s.run().sim.vertical_speed() < -10. {
                break;
            }
        }
        assert!(s.run().sim.vertical_speed() < -10.);
        for exit in [false, true] {
            let mut branch = s.clone();
            if exit {
                branch.command(Command::Eva);
                assert!(branch.run().sim.eva().is_some());
            }
            for _ in 0..1800 {
                branch.tick();
                let f = &branch.run().sim;
                if f.status == Status::Crashed && (!exit || f.eva_lost()) {
                    break;
                }
            }
            let f = &branch.run().sim;
            assert_eq!(f.status, Status::Crashed);
            assert!(f.pilot_slot().is_none());
            assert_eq!(f.eva_lost(), exit);
            assert_eq!(f.field_survey().copied(), filed);
            println!("pod lost at checkpoint {:.6} s, fatal EVA={exit}", f.time);
            branch.command(Command::Suspend(true));
            let bytes = branch.snapshot().unwrap();
            let loaded = Session::from_snapshot(&bytes).unwrap();
            assert!(loaded.snapshot().unwrap() == bytes);
            assert!(replay(&branch).snapshot().unwrap() == bytes);
        }
    }

    #[test]
    fn losing_the_hatch_freezes_the_report_but_not_the_walker() {
        let mut f = first().run().sim.clone();
        // Set up the drop with the normal flight test fixture. Its launch
        // check requires an occupied pod. Restore the walker before impact.
        let walker = f.crew.outside.take();
        f.nose_test();
        f.crew.outside = walker;
        assert_eq!(f.status, Status::Flying);
        f.vel = f.body.surface_velocity(f.pos) - Vec3::Y * 100.;
        for _ in 0..120 {
            f.step_suit(Vec3::ZERO);
            if f.pilot_slot().is_none() {
                break;
            }
        }
        assert!(
            f.pilot_slot().is_none(),
            "{:?} {:?}",
            f.status,
            f.impact_damage()
        );
        assert_eq!(f.survey_site().0, SiteCheck::NoHatch);
        assert!(f.eva_controllable());
        let saved = f.field_survey().copied().unwrap();
        let start = f.body.rotation().carry(f.eva().unwrap().feet, -f.time);
        for _ in 0..20 {
            f.step_suit(Vec3::X);
        }
        assert!(f.eva().unwrap().moving);
        let end = f.body.rotation().carry(f.eva().unwrap().feet, -f.time);
        assert!((end - start).len() > 0.2);
        assert_eq!(f.field_survey().copied(), Some(saved));
        f.log_site();
        f.board();
        assert!(f.eva().is_some());
        let mut s = Session::unrecorded(Run::new(f));
        s.command(Command::Suspend(true));
        let raw = s.snapshot().unwrap();
        let restored = Session::from_snapshot(&raw).unwrap();
        assert_eq!(restored.run().sim.field_survey().copied(), Some(saved));
        assert_eq!(restored.run().sim.survey_site().0, SiteCheck::NoHatch);
    }

    #[test]
    fn only_live_supported_stationary_boot_contacts_can_be_logged() {
        let mut f = first().run().sim.clone();
        f.crew.survey = None;
        f.step_suit(Vec3::X);
        assert_eq!(f.survey_site().0, SiteCheck::Moving);
        f.log_site();
        f.step_suit(Vec3::ZERO);
        f.crew.blackout = true;
        f.log_site();
        f.crew.blackout = false;
        f.jump();
        f.log_site();
        assert!(f.field_survey().is_none());

        // Force Walking over invalid supports so the mode cannot be the test.
        let check = |f: &mut Flight, feet| {
            let eva = f.crew.outside.as_mut().unwrap();
            eva.motion = Motion::Walking;
            eva.feet = feet;
            eva.moving = false;
            eva.velocity = f.body.surface_velocity(feet);
            f.log_site();
            assert!(f.field_survey().is_none());
        };
        let clear = f.eva().unwrap().feet;
        check(&mut f, clear + Vec3::Y * 0.1);
        let roof = Vec3::new(-85., 133.125, -56.);
        let platform = ground::site_world(roof, f.time);
        assert!(surface::nearest(&f, platform, Kind::Site, BOOT_GAP).is_some());
        check(&mut f, platform);
        f.terrain.excavate(Body::Earth, Vec3::Y, 16., 4.).unwrap();
        check(&mut f, Vec3::Y * EARTH_RADIUS);
        assert_eq!(f.survey_site().0, SiteCheck::Water);

        // Put the actual hull through otherwise eligible soil.
        let mut f = first().run().sim.clone();
        f.crew.survey = None;
        let feet = f.eva().unwrap().feet;
        assert!(f.soil(feet).is_ok());
        let mut other = Flight::try_new(&Craft::decode("KSP7 0 AaBaDa").unwrap()).unwrap();
        other.pos = feet;
        f.companions.push(other.into());
        assert_eq!(f.soil(feet), Err(SiteCheck::OffGround));
        f.companions.clear();
        f.pos = feet;
        assert_eq!(f.soil(feet), Err(SiteCheck::OffGround));
        f.log_site();
        assert!(f.field_survey().is_none());
    }

    #[test]
    fn rotating_lunar_cut_keeps_its_location_elevation_and_slope() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.body = Body::Moon;
        f.terrain.excavate(f.body, Vec3::Y, 32., 8.).unwrap();
        let fixed = (Vec3::Y * f.body.radius() + Vec3::Z * 24.).normalized();
        let [a, b] = [0., 21_000.].map(|time| {
            f.time = time;
            let up = f.body.rotation().carry(fixed, time);
            let ground = f.terrain.survey(f.body, up, time);
            let feet = f.body.position(time) + up * (f.body.radius() + ground.surface.height);
            let site = f.soil(feet).unwrap();
            let slope = up.dot(ground.normal).acos().to_degrees();
            assert!(slope > 1. && (site.slope - slope).abs() < 1e-5);
            assert!((site.elevation - ground.surface.height).abs() < 1e-6);
            let (north, east) = site.coordinates();
            assert!(north < 0. && east.abs() < 1e-9);
            site
        });
        assert!(a.separation(b) < 1e-6);
    }

    #[test]
    fn retries_early_boarding_lost_pod_and_invalid_snapshots() {
        let mut s = first();
        let f = &s.run().sim;
        let Some(FieldSurvey::First { site, .. }) = f.field_survey().copied() else {
            panic!()
        };
        let mut trial = f.clone_vehicle();
        for _ in 0..2 {
            trial.step_suit(Vec3::X);
            assert_ne!(trial.field_survey(), f.field_survey());
            trial.copy_vehicle(f);
            assert_eq!(trial.field_survey(), f.field_survey());
        }
        // A landed jump or a relocated suit cannot supply the missing walk.
        let mut lifted = trial.clone();
        let feet = lifted
            .eva()
            .unwrap()
            .feet
            .rotated(Vec3::Z, -20. / EARTH_RADIUS);
        let eva = lifted.crew.outside.as_mut().unwrap();
        eva.feet = feet;
        eva.velocity = Body::Earth.surface_velocity(feet);
        assert_eq!(lifted.survey_site().0, SiteCheck::Walk);
        lifted.log_site();
        assert_eq!(lifted.field_survey(), f.field_survey());
        let mut other = site;
        other.fixed = other.fixed.rotated(Vec3::Z, 0.001);
        let pair = [site, other];
        trial.crew.survey = Some(Box::new(FieldSurvey::Ready(pair)));
        trial.crew.outside.as_mut().unwrap().feet = trial.hatch().unwrap().sill;
        assert!(trial.can_board());
        trial.ground.loss[trial.crew.pod.unwrap()] = 1.;
        trial.board();
        assert!(trial.eva().is_some());
        assert_eq!(trial.survey_site().0, SiteCheck::NoHatch);
        assert_eq!(trial.field_survey(), Some(&FieldSurvey::Ready(pair)));
        assert!(trial.valid_survey());
        trial.crew.pod = Some(1); // Tank, still attached
        assert!(!trial.valid_survey());
        trial.crew.pod = Some(trial.ground.loss.len());
        assert!(!trial.valid_survey());
        trial.crew.pod = None;
        assert!(!trial.valid_survey());
        for invalid in [
            FieldSurvey::Ready([site, site]),
            FieldSurvey::Filed([
                site,
                Reading {
                    body: Body::Moon,
                    ..other
                },
            ]),
            FieldSurvey::First {
                site: Reading {
                    slope: f64::NAN,
                    ..site
                },
                walked: 0.,
            },
            FieldSurvey::First {
                site: Reading {
                    fixed: Vec3::ZERO,
                    ..site
                },
                walked: 0.,
            },
            FieldSurvey::First { site, walked: -1. },
        ] {
            let mut mock = f.clone();
            mock.crew.survey = Some(Box::new(invalid));
            let mut save = Session::unrecorded(Run::new(mock));
            save.command(Command::Suspend(true));
            assert!(Session::from_snapshot(&save.snapshot().unwrap()).is_err());
        }
        walk(&mut s, Vec3::X * -1., 600);
        walk(&mut s, Vec3::Y, 220);
        s.command(Command::Board);
        assert!(s.run().sim.eva().is_none() && s.run().sim.field_survey().is_none());
    }
}
