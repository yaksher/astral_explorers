//! Fleet edits are writer events at a suspended control boundary. Ship
//! indices follow Flight::ships(), with the current cockpit always first.
use super::*;
use crate::flight::{Debris, Status};

const MAX_NAME: usize = 48;
pub(super) const FIRST_EDIT: u8 = 27;
pub(super) const LAST_EDIT: u8 = 32;

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Vessel {
    pub name: String,
    pub launched: f64,
    /// Cosmetic identity follows the pilot across switches, retries and saves.
    pub pilot_seed: u64,
}

impl Default for Vessel {
    fn default() -> Self {
        Self {
            name: "Craft".into(),
            launched: 0.,
            pilot_seed: 0,
        }
    }
}

pub enum Edit {
    Name(String),
    Launch {
        name: String,
        craft: Box<Craft>,
        orbit: Option<Body>,
        boarding: bool,
    },
    Runway {
        name: String,
        craft: Box<Craft>,
    },
    Pilot(usize),
    Delete(usize),
    DeleteDebris(usize),
    Cull {
        keep: usize,
        oldest: bool,
    },
}

/// Size is the current physical part count. Earlier release wins age ties
/// in the size ordering. Use creation order as the final stable tie break.
pub fn cull_indices(pieces: &[Debris], keep: usize, oldest: bool) -> Vec<usize> {
    rank_cull(pieces.len(), keep, oldest, |i| {
        (pieces[i].instances().len(), pieces[i].born_at())
    })
}

fn rank_cull(
    len: usize,
    keep: usize,
    oldest: bool,
    key: impl Fn(usize) -> (usize, f64),
) -> Vec<usize> {
    if keep >= len {
        return Vec::new();
    }
    let mut ids: Vec<_> = (0..len).collect();
    ids.sort_unstable_by(|&i, &j| {
        let (a, b) = (key(i), key(j));
        let age = a.1.total_cmp(&b.1);
        let size = a.0.cmp(&b.0);
        (if oldest {
            age.then(size)
        } else {
            size.then(age)
        })
        .then(i.cmp(&j))
    });
    ids.truncate(len - keep);
    ids.sort_unstable();
    ids
}

impl Vessel {
    pub(super) fn assign_pilot(&mut self) {
        use std::hash::{BuildHasher, RandomState};
        self.pilot_seed = RandomState::new().hash_one(());
    }
}

impl Session {
    /// Empty after deletion of the last ship. The suspended simulation
    /// still owns the epoch, terrain and released bodies for the next launch.
    pub fn vessels(&self) -> &[Vessel] {
        &self.vessels
    }

    /// Keep the roster and retry design when forking a prepared state.
    pub fn preview(&self, run: Run) -> Self {
        let mut vessels = self.vessels.clone();
        // A preview without the live station has only the pilot's roster row.
        if self.run.sim.live_target().is_some() && run.sim.live_target().is_none() {
            vessels.truncate(1);
        }
        Self {
            run,
            warp_budget: WarpBudget::default(),
            log: Err(Error::Unrecorded),
            vessels,
            practice_craft: self.practice_craft.clone(),
        }
    }

    pub fn edit(&mut self, edit: Edit) -> std::result::Result<(), &'static str> {
        edit.validate().map_err(|_| "Invalid fleet change")?;
        if matches!(self.log, Err(Error::Unrecorded)) {
            let launch = matches!(edit, Edit::Launch { .. } | Edit::Runway { .. });
            edit.apply(&mut self.run, &mut self.vessels)?;
            if launch {
                self.vessels[0].assign_pilot();
            }
            return Ok(());
        }
        let Ok(log) = &mut self.log else {
            return Err("Flight recording unavailable");
        };
        let mut edge = Vec::new();
        edit.encode(&mut edge).map_err(|_| "Invalid fleet change")?;
        if log.edges.len() + 4 + edge.len() > MAX_EDGES {
            return Err("World recording is full");
        }
        edit.apply(&mut self.run, &mut self.vessels)?;
        log.edges.extend(log.ticks.to_le_bytes());
        log.edges.extend(edge);
        Ok(())
    }
}

pub(super) fn name(s: &str) -> Result<()> {
    if s.trim().is_empty() || !s.is_ascii() || s.len() > MAX_NAME || s.chars().any(char::is_control)
    {
        return Err(Error::Design);
    }
    Ok(())
}

impl Edit {
    fn validate(&self) -> Result<()> {
        match self {
            Self::Launch {
                orbit: Some(_),
                boarding: true,
                ..
            } => Err(Error::Design),
            Self::Name(s) | Self::Launch { name: s, .. } | Self::Runway { name: s, .. } => name(s),
            _ => Ok(()),
        }
    }

    fn encode(&self, out: &mut Vec<u8>) -> Result<()> {
        let index = |out: &mut Vec<u8>, tag: u8, i: usize| -> Result<()> {
            out.push(tag);
            out.extend(u32::try_from(i).map_err(|_| Error::Limit)?.to_le_bytes());
            Ok(())
        };
        match self {
            Self::Name(s) => {
                out.push(FIRST_EDIT);
                bytes(out, s.as_bytes());
            }
            Self::Launch { name: s, craft, .. } | Self::Runway { name: s, craft } => {
                let (site, boarding) = match self {
                    Self::Launch {
                        orbit, boarding, ..
                    } => (orbit.map_or(u8::MAX, |b| b as u8), *boarding),
                    Self::Runway { .. } => (254, false),
                    _ => unreachable!(),
                };
                let design = craft.encode();
                if design.len() > MAX_DESIGN {
                    return Err(Error::Design);
                }
                out.push(28);
                bytes(out, s.as_bytes());
                bytes(out, design.as_bytes());
                let (model, stamp) = model_and_catalogue(craft, &Start::Pad);
                out.extend(model.to_le_bytes());
                out.extend(stamp.to_le_bytes());
                out.extend([site, u8::from(boarding)]);
            }
            Self::Pilot(i) => index(out, 29, *i)?,
            Self::Delete(i) => index(out, 30, *i)?,
            Self::DeleteDebris(i) => index(out, 31, *i)?,
            Self::Cull { keep, oldest } => {
                index(out, LAST_EDIT, *keep)?;
                out.push(u8::from(*oldest));
            }
        }
        Ok(())
    }

    pub(super) fn decode(r: &mut Reader<'_>) -> Result<Self> {
        let read_name = |r: &mut Reader<'_>| {
            let s = r.text(MAX_NAME)?;
            name(s)?;
            Ok(s.to_owned())
        };
        Ok(match r.byte()? {
            FIRST_EDIT => Self::Name(read_name(r)?),
            28 => {
                let name = read_name(r)?;
                let craft = Box::new(r.craft()?);
                if (r.count()?, r.count()?) != model_and_catalogue(&craft, &Start::Pad) {
                    return Err(Error::Model);
                }
                let site = r.byte()?;
                let boarding = r.flag()?;
                if site == 254 && !boarding {
                    return Ok(Self::Runway { name, craft });
                }
                let orbit = match site {
                    u8::MAX => None,
                    id => Some(Body::from_id(id).ok_or(Error::Design)?),
                };
                if orbit.is_some() && boarding {
                    return Err(Error::Design);
                }
                Self::Launch {
                    name,
                    craft,
                    orbit,
                    boarding,
                }
            }
            29 => Self::Pilot(r.count()? as usize),
            30 => Self::Delete(r.count()? as usize),
            31 => Self::DeleteDebris(r.count()? as usize),
            LAST_EDIT => Self::Cull {
                keep: r.count()? as usize,
                oldest: r.flag()?,
            },
            _ => return Err(Error::Command),
        })
    }

    pub(super) fn apply(
        self,
        run: &mut Run,
        vessels: &mut Vec<Vessel>,
    ) -> std::result::Result<(), &'static str> {
        if let Self::Name(name) = self {
            vessels.first_mut().ok_or("Missing craft")?.name = name;
            return Ok(());
        }
        if !run.suspended || !run.sim.can_edit_fleet() {
            return Err("Finish EVA, rendezvous or contact before changing craft");
        }
        let sim = &mut run.sim;
        match self {
            Self::Name(_) => unreachable!(),
            launch @ (Self::Runway { .. } | Self::Launch { .. }) => {
                let replace = vessels.is_empty();
                let (name, slot) = match launch {
                    Self::Runway { name, craft } => (name, sim.launch_runway(&craft, replace)?),
                    Self::Launch {
                        name,
                        craft,
                        orbit,
                        boarding,
                    } => {
                        let slot = if replace {
                            sim.replace_last_ship(&craft, orbit, boarding)?;
                            0
                        } else {
                            sim.add_vehicle(&craft, orbit, boarding)?
                        };
                        (name, slot)
                    }
                    _ => unreachable!(),
                };
                if !replace {
                    sim.focus_ship(slot)?;
                }
                vessels.push(Vessel {
                    name,
                    launched: sim.time,
                    pilot_seed: 0,
                });
                vessels.swap(0, slot);
                run.reset_pilot();
            }
            Self::Pilot(i) if i < vessels.len() => {
                if sim.ship(i).ok_or("Missing craft")?.status == Status::Crashed {
                    return Err("Cannot pilot a wreck");
                }
                sim.focus_ship(i)?;
                vessels.swap(0, i);
                run.reset_pilot();
            }
            Self::Delete(i) if i < vessels.len() => {
                if vessels.len() > 1 {
                    sim.remove_ship(i)?;
                }
                vessels.remove(i);
                if i == 0 {
                    run.reset_pilot();
                }
            }
            Self::Pilot(_) | Self::Delete(_) => return Err("Missing craft"),
            Self::DeleteDebris(i) => sim.remove_debris(&[i])?,
            Self::Cull { keep, oldest } => {
                let ids = cull_indices(sim.debris(), keep, oldest);
                if !ids.is_empty() {
                    sim.remove_debris(&ids)?;
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_cull_orders_have_stable_secondary_keys_and_exact_limits() {
        let pieces = [(4, 1.), (3, 1.), (1, 3.), (1, 2.), (1, 2.)];
        let cull = |keep, oldest| rank_cull(pieces.len(), keep, oldest, |i| pieces[i]);
        assert_eq!(cull(4, true), [1]);
        assert_eq!(cull(4, false), [3]);
        assert_eq!(cull(2, false), [2, 3, 4]);
        assert_eq!(cull(2, true), [0, 1, 3]);
        assert_eq!(cull(0, true), [0, 1, 2, 3, 4]);
        assert_eq!(cull(7, false), []);
    }

    fn launch(s: &mut Session, name: &str, orbit: Option<Body>) {
        s.edit(Edit::Launch {
            craft: Box::new(Craft::decode(include_str!("../../examples/vernier.craft")).unwrap()),
            orbit,
            boarding: false,
            name: name.into(),
        })
        .unwrap();
    }

    #[test]
    fn pilot_appearance_survives_fleet_edits_and_snapshot() {
        let mut s = Session::new(Craft::default(), Start::Orbit(Body::Earth)).unwrap();
        s.command(Command::Suspend(true));
        let first = s.vessels[0].pilot_seed;
        launch(&mut s, "Second", None);
        let second = s.vessels[0].pilot_seed;
        assert_ne!(first, second);
        s.edit(Edit::Name("Renamed".into())).unwrap();
        s.edit(Edit::Pilot(1)).unwrap();
        let copy = Session::from_snapshot(&s.snapshot().unwrap()).unwrap();
        assert_eq!(copy.vessels[0].pilot_seed, first);
        assert_eq!(copy.vessels[1].pilot_seed, second);
    }

    #[test]
    fn wreck_can_be_deleted_but_not_piloted() {
        let mut s = Session::recorded(Craft::default(), Start::Orbit(Body::Earth)).unwrap();
        s.command(Command::Suspend(true));
        launch(&mut s, "Replacement", None);
        s.run.sim.ship_mut(1).unwrap().status = Status::Crashed;
        let before = s.recording().unwrap().clone();
        assert_eq!(s.edit(Edit::Pilot(1)), Err("Cannot pilot a wreck"));
        assert_eq!(s.recording().unwrap(), &before);
        assert_eq!(s.vessels[0].name, "Replacement");
        assert_eq!(s.run.sim.ship(1).unwrap().status, Status::Crashed);
        s.edit(Edit::Delete(1)).unwrap();
        assert_eq!(s.vessels.len(), 1);
    }

    fn reload(s: &Session) -> Session {
        let raw = s.recording().unwrap().encode().unwrap();
        let copy = Recording::decode(&raw).unwrap().resume().unwrap();
        assert_eq!(copy.recording(), s.recording());
        assert_eq!(copy.vessels.len(), s.vessels.len());
        for (a, b) in s.vessels.iter().zip(&copy.vessels) {
            assert_eq!((&a.name, a.launched), (&b.name, b.launched));
        }
        let signature = |s: &Session| {
            s.run
                .sim
                .ships()
                .map(|f| (f.sample(), f.mass(), f.status))
                .collect::<Vec<_>>()
        };
        assert_eq!(signature(s), signature(&copy));
        assert_eq!(s.run.sim.debris().len(), copy.run.sim.debris().len());
        copy
    }

    #[test]
    fn separate_orbit_launches_keep_own_port_consent_on_handoff_and_reload() {
        use crate::flight::DockState;
        let mut s = Session::recorded(Craft::solar_station(), Start::Orbit(Body::Earth)).unwrap();
        s.command(Command::Dock(DockState::Armed));
        s.command(Command::Suspend(true));
        s.edit(Edit::Name("Solar lab".into())).unwrap();
        s.edit(Edit::Launch {
            name: "Visitor".into(),
            craft: Box::new(Craft::station_visitor()),
            orbit: Some(Body::Earth),
            boarding: false,
        })
        .unwrap();
        assert!(s.run.sim.port_alignment().is_none());
        s.command(Command::Suspend(false));
        s.command(Command::Dock(DockState::Armed));
        s.tick();
        s.command(Command::Suspend(true));
        for expected in ["Solar lab", "Visitor"] {
            for copy in [
                reload(&s),
                Session::from_snapshot(&s.snapshot().unwrap()).unwrap(),
            ] {
                let f = &copy.run.sim;
                assert!(f.target_sample().is_none());
                let p = f.port_alignment().unwrap();
                let slot = p.nearby_ship.unwrap();
                assert!((70.0..90.0).contains(&p.gap));
                assert_eq!(copy.vessels()[slot].name, expected);
                assert!(f.ships().nth(slot).unwrap().dock_telemetry().unwrap().armed);
            }
            s.edit(Edit::Pilot(1)).unwrap();
        }
        s.edit(Edit::Delete(1)).unwrap();
        assert!(s.run.sim.port_alignment().is_none());
    }

    #[test]
    fn runway_accepts_wings_overhanging_the_strip() {
        let mut craft = Craft::decode(include_str!("../../examples/survey-plane.craft")).unwrap();
        let index = (0..craft.logical_len())
            .find(|&i| craft.config(i).and_then(|c| c.wing).is_some())
            .unwrap();
        let mut config = craft.config(index).unwrap();
        // Each wing spans the runway's half-width from its fuselage mount.
        config.wing.as_mut().unwrap().span_cm = 1200;
        craft.set_config(index, config).unwrap();
        Session::recorded(craft, Start::Runway).unwrap();
    }

    #[test]
    fn survey_runway_start_and_fleet_edit_replay_a_rotating_rolling_aircraft() {
        let craft = Craft::decode(include_str!("../../examples/survey-plane.craft")).unwrap();
        let mut s = Session::recorded(craft.clone(), Start::Runway).unwrap();
        let sim = &s.run.sim;
        assert_eq!(sim.throttle, 0.);
        assert!(sim.direction().dot(crate::flight::Vec3::X) > 0.999);
        assert!(sim.altitude() < 0.005 && sim.surface_velocity().len() < 1e-6);
        let fuel = sim.propellants(2).unwrap()[0] + sim.propellants(3).unwrap()[0];
        s.command(Command::Throttle(1.));
        for _ in 0..120 {
            s.tick();
        }
        let sim = &s.run.sim;
        assert!(
            sim.horizontal_speed() > 8.,
            "speed={} at={} status={:?}",
            sim.horizontal_speed(),
            sim.time,
            sim.status
        );
        assert_eq!(sim.impact_damage().iter().copied().max(), Some(0));
        assert!(sim.propellants(2).unwrap()[0] + sim.propellants(3).unwrap()[0] < fuel);
        assert_eq!(sim.propellants(2).unwrap()[1], 0.);
        assert_eq!(sim.propellants(3).unwrap()[1], 0.);
        reload(&s);
        let mut world = Session::recorded(Craft::default(), Start::Pad).unwrap();
        world.command(Command::Suspend(true));
        let launch = || Edit::Runway {
            name: "Survey Plane".into(),
            craft: Box::new(craft.clone()),
        };
        world.edit(launch()).unwrap();
        assert!(world.edit(launch()).is_err(), "occupied runway");
        reload(&world);
    }

    #[test]
    fn t09_world_replays_launch_focus_removal_and_a_new_ship_after_emptying() {
        let mut s = Session::recorded(Craft::default(), Start::Pad).unwrap();
        s.edit(Edit::Name("Original".into())).unwrap();
        assert!(s.edit(Edit::Delete(0)).is_err());
        s.command(Command::Stage);
        for _ in 0..30 {
            s.tick();
        }
        s.command(Command::Stage);
        s.command(Command::Suspend(true));
        assert!(!s.run.sim.debris().is_empty());
        let before = s.run.sim.sample();
        launch(&mut s, "Far", Some(Body::Titan));
        assert_eq!(s.run.sim.body, Body::Titan);
        assert_eq!(s.run.sim.ships().nth(1).unwrap().sample(), before);
        launch(&mut s, "Pad", None);
        s.command(Command::Suspend(false));
        for _ in 0..12 {
            s.tick();
        }
        assert_eq!(s.run.sim.status, Status::Pad);
        assert!(s.run.sim.time > before.time);
        assert!(s.run.sim.ships().all(|f| f.time == s.run.sim.time));
        s.command(Command::Suspend(true));
        let mut s = reload(&s);
        s.edit(Edit::Pilot(2)).unwrap();
        assert_eq!(s.vessels[0].name, "Far");
        let known = s.recording().unwrap().clone();
        for bad in [
            Edit::Delete(12),
            Edit::Pilot(10),
            Edit::DeleteDebris(usize::MAX),
            Edit::Name("".into()),
        ] {
            assert!(s.edit(bad).is_err());
            assert_eq!(s.recording().unwrap(), &known);
        }
        s.edit(Edit::Delete(0)).unwrap();
        assert_eq!(s.vessels[0].name, "Original");
        s.edit(Edit::Delete(1)).unwrap();
        s.edit(Edit::Delete(0)).unwrap();
        let mut s = reload(&s);
        let time = s.run.sim.time;
        assert!(s.vessels.is_empty() && !s.run.sim.debris().is_empty());
        s.edit(Edit::DeleteDebris(0)).unwrap();
        s.edit(Edit::Cull {
            keep: 0,
            oldest: true,
        })
        .unwrap();
        assert!(s.run.sim.debris().is_empty());
        launch(&mut s, "Again", Some(Body::Earth));
        assert_eq!(s.run.sim.time, time);
        assert_eq!(reload(&s).vessels[0].name, "Again");
    }
}
