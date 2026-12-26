//! Short-lived observations carried by the same snapshot as their source.
//! No device, camera, random generator or callback on the simulation path.
//! Abandoning a trial also abandons its observations.
use super::*;
use crate::airframe::Properties;

/// Local density in units of Earth sea-level density.
pub fn relative_density(body: Body, time: f64, pos: Vec3) -> f64 {
    air_density(body, (pos - body.position(time)).len() - body.radius()) / 1.225
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Cue {
    Impact {
        normal: Vec3,
        part: Part,
        other: Option<Part>,
        closing: f64,
        impulse: f64,
    },
    /// Velocity of the sliding material relative to the opposing surface.
    Slide {
        normal: Vec3,
        slip: Vec3,
        part: Part,
        other: Option<Part>,
    },
    Fracture,
    Shot {
        axis: Vec3,
    },
    Leak {
        part: Part,
        direction: Vec3,
        rate: f64,
    },
    Fire {
        part: Part,
    },
    /// Equivalent combustible mass for the visual effect. A dedicated
    /// charge has no propellant to remove.
    Explosion {
        part: Part,
        kg: f64,
    },
    Failure {
        part: Part,
    },
}

impl Cue {
    /// Equivalent visual fuel mass from normal impulse and approach speed. This
    /// never spends energy or changes the physical contact response.
    pub fn impact_flash_kg(self) -> Option<f64> {
        if let Self::Impact {
            closing, impulse, ..
        } = self
        {
            let joules = 0.5 * closing * impulse;
            if joules >= 250_000. {
                return Some(joules / blast::BURST_J_PER_KG);
            }
        }
        None
    }

    pub fn lifetime(self) -> f64 {
        match self {
            Self::Failure { .. } | Self::Fracture => 1.2,
            Self::Explosion { .. } => 1.6,
            Self::Fire { .. } => 0.6,
            Self::Leak { .. } => 0.45,
            Self::Slide { .. } => 0.32,
            Self::Impact { .. } if self.impact_flash_kg().is_some() => 1.6,
            Self::Impact { .. } => 0.25,
            Self::Shot { .. } => 0.22,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Event {
    pub id: u64,
    pub time: f64,
    pub pos: Vec3,
    pub vel: Vec3,
    pub cockpit: bool,
    /// Physical shell radius at the source, captured before any stage cut.
    pub radius: f32,
    pub cue: Cue,
}

#[derive(Debug, Copy, Clone)]
pub(super) struct Contact {
    pub time: f64,
    pub pos: Vec3,
    pub vel: Vec3,
    pub normal: Vec3,
    pub slip: Vec3,
    pub closing: f64,
    pub impulse: f64,
    pub part: Part,
    pub other: Option<Part>,
    pub cockpit: bool,
}

// Keep failures through a full burst, even if many contacts arrive on top
// of them. A display can skip snapshots or read one several times.
const LIMIT: usize = 96;
pub(super) const MIN_SLIP: f64 = 0.12;
pub(super) const MIN_CLOSING: f64 = 0.25;
#[derive(Debug, Default, serde::Serialize, serde::Deserialize)]
pub(super) struct History {
    events: Vec<Event>,
    cursor: u64,
}
reuse_clone!(History { events, cursor });

impl History {
    pub fn fractures(
        &mut self,
        time: f64,
        state: State,
        props: Properties,
        attitude: &Attitude,
        cockpit: bool,
        joints: impl Iterator<Item = AttachmentLoad>,
    ) {
        for joint in joints.filter(|j| j.damage >= 1.) {
            let arm = joint.socket - props.center;
            self.push(Event {
                id: 0,
                time,
                pos: state.r + attitude.basis.world(arm),
                vel: state.v
                    + attitude
                        .basis
                        .world(attitude.omega(props.inertia).cross(arm)),
                cockpit,
                radius: 0.45,
                cue: Cue::Fracture,
            });
        }
    }

    pub(super) fn push(&mut self, mut e: Event) {
        // Coalesce solver substeps on a single patch in its moving frame.
        if matches!(e.cue, Cue::Slide { .. } | Cue::Impact { .. })
            && self.events.iter().rev().any(|old| {
                let dt = e.time - old.time;
                if old.cockpit != e.cockpit || !(0.0..0.06).contains(&dt) {
                    return false;
                }
                let same = match (old.cue, e.cue) {
                    (Cue::Slide { .. }, Cue::Slide { .. }) => dt < 0.05,
                    (Cue::Impact { closing: a, .. }, Cue::Impact { closing: b, .. }) => {
                        b < 2. * a
                            && (old.cue.impact_flash_kg().is_some()
                                || e.cue.impact_flash_kg().is_none())
                    }
                    _ => false,
                };
                let gap = e.pos - old.pos - old.vel * dt;
                same && gap.dot(gap) < 2.25
            })
        {
            return;
        }
        if self.events.len() == LIMIT {
            let slot = self
                .events
                .iter()
                .position(|v| {
                    matches!(
                        v.cue,
                        Cue::Slide { .. } | Cue::Leak { .. } | Cue::Fire { .. }
                    )
                })
                .or_else(|| {
                    self.events.iter().position(|v| {
                        matches!(v.cue, Cue::Impact { .. }) && v.cue.impact_flash_kg().is_none()
                    })
                });
            if slot.is_none()
                && !matches!(e.cue, Cue::Failure { .. } | Cue::Explosion { .. })
                && e.cue.impact_flash_kg().is_none()
            {
                return;
            }
            self.events.remove(slot.unwrap_or(0));
        }
        self.cursor += 1;
        e.id = self.cursor;
        self.events.push(e);
    }

    /// An observation has one world pose but a different sound path
    /// for a participant and a nearby spectator. Each history assigns
    /// its own monotonically increasing IDs after coalescing.
    pub(super) fn share(&mut self, companions: &mut [Companion], bodies: &[usize], event: Event) {
        self.push(event);
        for (i, ship) in companions.iter_mut().enumerate() {
            ship.observations().push(Event {
                cockpit: bodies.contains(&(i + 1)),
                ..event
            });
        }
    }

    pub(super) fn contact(&mut self, c: Contact) {
        if c.impulse <= 0. {
            return;
        }
        let event = |cue| Event {
            id: 0,
            time: c.time,
            pos: c.pos,
            vel: c.vel,
            cockpit: c.cockpit,
            radius: 0.5 * c.part.spec().width,
            cue,
        };
        if c.closing > MIN_CLOSING && c.impulse > 0.5 {
            self.push(event(Cue::Impact {
                normal: c.normal,
                part: c.part,
                other: c.other,
                closing: c.closing,
                impulse: c.impulse,
            }));
        }
        if c.slip.dot(c.slip) > MIN_SLIP * MIN_SLIP {
            self.push(event(Cue::Slide {
                normal: c.normal,
                slip: c.slip,
                part: c.part,
                other: c.other,
            }));
        }
    }

    fn expire(&mut self, now: f64) {
        self.events.retain(|v| now - v.time <= v.cue.lifetime());
    }
}

pub(super) struct Assembly<'a> {
    pub hull: &'a contact::Hull,
    pub props: Properties,
    pub attitude: &'a Attitude,
    pub loss: &'a [f64],
    pub failed: &'a Slots,
    pub time: f64,
    pub state: State,
    pub cockpit: bool,
}

impl Assembly<'_> {
    /// Read the old hull before applying wear, or the fresh thermal edge.
    /// Physical ordinals survive stage cuts, unlike the display slots.
    pub fn failures(&self, history: &mut History, burned: &Slots) {
        for (slot, &wear) in self.hull.damage.iter().enumerate() {
            let id = self.hull.id(slot);
            let crushed = self.loss[id] >= 1. && !self.failed.contains(id);
            if wear == 100 || (!crushed && !burned.contains(id)) {
                continue;
            }
            let (part, center) = self.hull.member(slot);
            let basis = self.attitude.basis;
            let arm = center - self.props.center;
            let spin = self.attitude.omega(self.props.inertia);
            history.push(Event {
                id: 0,
                time: self.time,
                pos: self.state.r + basis.world(arm),
                vel: self.state.v + basis.world(spin.cross(arm)),
                cockpit: self.cockpit,
                radius: self.hull.release_radius(slot),
                cue: Cue::Failure { part },
            });
        }
    }
}

impl Flight {
    pub(crate) fn copy_observations(&mut self, source: &Self) {
        self.feedback.clone_from(&source.feedback);
    }

    /// Recent observations. IDs increase within one flight, including
    /// across cuts and subsequent failures on detached bodies.
    pub fn events(&self) -> &[Event] {
        &self.feedback.events
    }

    pub(super) fn record_failures(&mut self, burned: &Slots) {
        let row = self.stages.len() - 1;
        Assembly {
            hull: &self.ground.hulls[row],
            props: self.airframe.properties(&self.stages),
            attitude: &self.attitude,
            loss: &self.ground.loss,
            failed: self.thermal.failed(),
            time: self.time,
            state: State {
                r: self.pos,
                v: self.vel,
            },
            cockpit: true,
        }
        .failures(&mut self.feedback, burned);
    }

    pub(super) fn collect_feedback(&mut self) {
        for d in &mut self.debris {
            for e in d.feedback.events.drain(..) {
                self.feedback.share(&mut self.companions, &[], e);
            }
        }
        for c in &self.contacts.starts {
            let [a, b] = c.bodies;
            let velocity = |index: usize| {
                if let Some(ship) = self.ship(index) {
                    ship.vel
                } else {
                    self.piece(index).vel
                }
            };
            let event = Event {
                id: 0,
                time: c.time,
                pos: c.position,
                vel: (velocity(a) + velocity(b)) * 0.5,
                cockpit: a == 0 || b == 0,
                radius: 0.5 * c.parts[0].spec().width.min(c.parts[1].spec().width),
                cue: Cue::Impact {
                    normal: c.impulse.normalized(),
                    part: c.parts[0],
                    other: Some(c.parts[1]),
                    closing: c.closing_speed,
                    impulse: c.impulse.len(),
                },
            };
            self.feedback.share(&mut self.companions, &c.bodies, event);
        }
        self.feedback.expire(self.time);
        for ship in &mut self.companions {
            ship.observations().expire(self.time);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t10_tank_cues_reach_all_pilots_and_expire_on_the_same_clock() {
        let tank = Craft::decode("KSP7 0 Ba").unwrap();
        let mut f = Flight::formation(&tank, Site::Orbit).unwrap();
        f.add_ship(&tank, Site::Orbit).unwrap();
        f.add_ship(&tank, Site::Orbit).unwrap();
        f.vent(1, 0, 8.);
        let leak = f.events()[0];
        for (id, ship) in f.ships().enumerate() {
            assert_eq!(
                ship.events(),
                &[Event {
                    cockpit: id == 1,
                    ..leak
                }]
            );
        }
        f.step(leak.cue.lifetime() + CONTROL_DT);
        assert!(f.ships().all(|ship| ship.events().is_empty()));
    }

    #[test]
    fn leak_origin_follows_the_mounted_shell() {
        let mut tank = Craft::decode("KSP15 0 Ba[3.07:3.07:1.5:M]").unwrap();
        tank.tilt(0, [0, 0, 30]).unwrap();
        let mut f = Flight::try_new(&tank).unwrap();
        f.orbit_test();
        f.vent(0, 0, 8.);
        let e = f.events()[0];
        let Cue::Leak {
            part, direction, ..
        } = e.cue
        else {
            panic!()
        };
        assert!((direction.dot(f.direction()).abs() - 0.5).abs() < 1e-6);
        assert_eq!(part, Part::Tank);
        assert_eq!(e.radius, 1.535);
        let radius = f64::from(e.radius);
        assert!((e.pos - f.pos - direction * radius).len() < 1e-7);
    }

    #[test]
    fn failures_survive_publication_but_not_abandoned_trials_or_planned_cuts() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test();
        assert!(f.stage());
        assert!(f.events().is_empty());
        let mut trial = f.clone();
        let destroy = |ship: &mut Flight| {
            ship.strike(intercraft::Strike {
                slot: 0,
                arm: Vec3::ZERO,
                impulse: Vec3::ZERO,
                joules: 0.,
                work: Part::Capsule.spec().impact,
            })
        };
        destroy(&mut trial);
        destroy(&mut trial);
        assert!(f.events().is_empty());
        assert_eq!(trial.events().len(), 1);
        let first = trial.events()[0];
        assert_eq!(
            first.cue,
            Cue::Failure {
                part: Part::Capsule
            }
        );
        assert!(first.cockpit && (first.pos - f.pos).len() < 30.);
        f.clone_from(&trial);
        assert_eq!(f.events(), &[first]);
        f.feedback.expire(f.time + 2.);
        assert!(f.events().is_empty());
    }

    #[test]
    fn simultaneous_contacts_cannot_evict_a_recent_failure() {
        let mut h = History::default();
        let first = Event {
            id: 1,
            time: 0.,
            pos: Vec3::ZERO,
            vel: Vec3::ZERO,
            cockpit: true,
            radius: 0.625,
            cue: Cue::Failure { part: Part::Tank },
        };
        h.push(first);
        for i in 0..300 {
            h.push(Event {
                pos: Vec3::X * (i as f64 * 5.),
                cue: Cue::Impact {
                    normal: Vec3::Y,
                    part: Part::Tank,
                    other: None,
                    closing: 1.,
                    impulse: 10.,
                },
                ..first
            });
        }
        assert_eq!(h.events.len(), LIMIT);
        assert_eq!(h.events[0], first);
    }

    #[test]
    fn gentle_orbital_contact_is_a_single_conducted_impact() {
        let ship = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let mut f = Flight::try_new(&ship).unwrap();
        f.rendezvous_test(&ship, Approach::Closing).unwrap();
        f.time_warp_to(60., 10.);
        assert_eq!(f.events().len(), 1);
        let event = f.events()[0];
        assert!(event.cockpit && matches!(event.cue, Cue::Impact { .. }));
        assert_eq!(relative_density(Body::Earth, event.time, event.pos), 0.);
        f.step(CONTROL_DT);
        assert_eq!(f.events(), &[event]);
    }
}
