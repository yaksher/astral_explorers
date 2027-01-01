//! Presentation history for the pilot's structural display. Display slots and
//! reaction indices can change on a cut, so resolve them afresh on every draw.
use super::damage::{Focus, Target};
use astral_explorers::flight::{Actuator, AttachmentLoad, Flight, PartCrush, ShellSection};
use std::collections::HashMap;

type Lease = Option<(usize, u64)>;

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
enum Site {
    Part(usize),
    // A mount, a weld and even several struts can share the same two parts.
    // Strut ends are permanent design points, independent of flex and pose.
    Joint([usize; 2], bool, Option<[[u64; 3]; 2]>),
}

#[derive(Clone, Copy, Default)]
struct Damage {
    hit: u8,
    crush: PartCrush,
    jam: bool,
    // Accumulated thermal damage for parts, permanent wear for connections.
    fraction: f64,
}

impl Damage {
    // Prefer failures and new jams, then local hits / deformation, then
    // increasing dose. Live stress, temperature and old damage have no vote.
    fn increase(self, old: Self) -> Option<(u8, f64)> {
        let (a, b) = (old.crush, self.crush);
        let hit = self.hit.saturating_sub(old.hit);
        let dose = self.fraction - old.fraction;
        let rank = if (hit > 0 && self.hit == 100)
            || (dose > 0. && self.fraction >= 1.)
            || (a.section == ShellSection::Whole && b.section != ShellSection::Whole)
        {
            4
        } else if self.jam && !old.jam {
            3
        } else if hit > 0
            || b.axial > a.axial
            || b.pod_floor > a.pod_floor
            || b.radial() > a.radial()
            || b.fins.iter().zip(a.fins).any(|(&new, old)| new > old)
        {
            2
        } else if dose > 0. {
            1
        } else {
            return None;
        };
        Some((rank, dose.max(f64::from(hit) / 100.)))
    }
}

fn readings<'a>(
    f: &'a Flight,
    links: &'a [AttachmentLoad],
) -> impl Iterator<Item = (Site, Target, Damage)> + 'a {
    let parts = (0..f.display_group().instances.len()).filter_map(move |slot| {
        Some((
            Site::Part(f.part_id(slot)?),
            Target::Part(slot),
            Damage {
                hit: f.impact_damage().get(slot).copied().unwrap_or_default(),
                crush: f.part_crush().get(slot).copied().unwrap_or_default(),
                jam: f.jammed(slot),
                fraction: f.part_heat(slot)?.damage,
            },
        ))
    });
    let joints = links.iter().enumerate().filter_map(move |(index, link)| {
        let [a, b] = link.slots;
        let mut ids = [f.part_id(a)?, f.part_id(b)?];
        let mut anchors = link
            .strut
            .map(|ends| ends.map(|p| [p.x, p.y, p.z].map(f64::to_bits)));
        if ids[0] > ids[1] {
            ids.reverse();
            if let Some(ends) = &mut anchors {
                ends.reverse();
            }
        }
        Some((
            Site::Joint(ids, link.weld, anchors),
            Target::Joint(index),
            Damage {
                fraction: link.damage,
                jam: link.actuator == Actuator::Jammed,
                ..Default::default()
            },
        ))
    });
    parts.chain(joints)
}

const PAN: f64 = 0.36;
const HOLD: f64 = 1.20;
const RETURN: f64 = 0.60;
const RELEASE: f64 = 0.30;

fn ease(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

struct Motion {
    site: Option<Site>,
    elapsed: f64,
    release_from: Option<f64>,
}

impl Motion {
    fn amount(&self) -> f64 {
        if let Some(start) = self.release_from {
            start * (1. - ease(self.elapsed / RELEASE))
        } else if self.elapsed < PAN {
            ease(self.elapsed / PAN)
        } else {
            1. - ease((self.elapsed - PAN - HOLD) / RETURN)
        }
    }
}

struct History {
    damage: Damage,
    changed: f64,
    present: bool,
}

#[derive(Default)]
pub(super) struct Tracker {
    last: Option<(f64, Lease)>,
    history: HashMap<Site, History>,
    motion: Option<Motion>,
}

impl Tracker {
    pub(super) fn reset(&mut self) {
        self.last = None;
        self.history.clear();
        self.reset_view();
    }

    pub(super) fn reset_view(&mut self) {
        self.motion = None;
    }

    pub(super) fn update(
        &mut self,
        f: &Flight,
        links: &[AttachmentLoad],
        lease: Lease,
        manual: bool,
    ) -> Option<Focus> {
        self.observe(f.time, lease, manual, readings(f, links))
    }

    fn observe(
        &mut self,
        time: f64,
        lease: Lease,
        manual: bool,
        samples: impl IntoIterator<Item = (Site, Target, Damage)>,
    ) -> Option<Focus> {
        if !time.is_finite() {
            self.reset();
            return None;
        }
        if self
            .last
            .is_some_and(|(t, pilot)| time < t || pilot != lease)
        {
            self.reset();
        }
        // A slow presentation or a warp jump must not skip the entire move.
        // Paused redraws spend nothing, including redraws after a single step.
        let dt = self.last.map_or(0., |(t, _)| (time - t).min(0.10));
        self.last = Some((time, lease));
        let mut following = None;
        let mut best = None;
        for (site, target, damage) in samples {
            if self.motion.as_ref().is_some_and(|m| m.site == Some(site)) {
                following = Some(target);
            }
            let entry = self.history.entry(site).or_insert(History {
                damage,
                changed: f64::NEG_INFINITY,
                present: true,
            });
            entry.present = true;
            if let Some(priority) = damage.increase(entry.damage) {
                // Treat continuous heating or yielding as a single event,
                // unless it progresses to a jam or outright failure.
                let fresh = time - entry.changed > 0.4 || priority.0 >= 3;
                entry.changed = time;
                if fresh && dt > 0. && !manual && self.motion.is_none() {
                    let key = (priority, std::cmp::Reverse(site));
                    if best.is_none_or(|(current, _)| key > current) {
                        best = Some((key, target));
                    }
                }
            }
            entry.damage = damage;
        }
        self.history.retain(|_, h| std::mem::take(&mut h.present));
        // Lock the burst winner through the return. If it disappears, release
        // from its last framing, never from the new occupant of its slot.
        if let Some(((_, std::cmp::Reverse(site)), target)) = best {
            following = Some(target);
            self.motion = Some(Motion {
                site: Some(site),
                elapsed: 0.,
                release_from: None,
            });
        }
        let motion = self.motion.as_mut()?;
        if following.is_none() {
            motion.site = None;
        }
        if (manual || following.is_none()) && motion.release_from.is_none() {
            motion.release_from = Some(motion.amount());
            motion.elapsed = 0.;
        }
        motion.elapsed += dt;
        let amount = motion.amount();
        if amount <= 0. {
            self.reset_view();
            return None;
        }
        Some(Focus {
            target: following.unwrap_or(Target::Lost),
            amount,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use astral_explorers::craft::{Craft, Part};

    fn part(id: usize, hit: u8) -> (Site, Target, Damage) {
        (
            Site::Part(id),
            Target::Part(id),
            Damage {
                hit,
                ..Damage::default()
            },
        )
    }

    #[test]
    fn real_nose_strike_finds_the_crushed_capsule() {
        let mut f = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
        f.nose_test();
        let mut tracker = Tracker::default();
        assert!(tracker.update(&f, &[], None, false).is_none());
        for _ in 0..8 {
            f.step(1. / 60.);
        }
        assert!(f.part_crush()[0].axial > 0.);
        let focus = tracker.update(&f, &[], None, false).unwrap();
        assert_eq!(focus.target, Target::Part(0));
        assert!(focus.amount > 0. && focus.amount < 1.);
        assert_eq!(tracker.update(&f, &[], None, false), Some(focus));
    }

    #[test]
    fn staged_symmetric_boosters_keep_their_physical_identity() {
        // As in radial_pairs_across_slot_64_stage_independently, a different
        // booster moves into slot 64. Inject a hit on each copy separately.
        let mut craft = Craft::decode(&format!("KSP7 0 Aa{}FaHa", "La".repeat(60))).unwrap();
        let first = craft.attach(Part::Radial, 61, 0, 0, 2).unwrap();
        craft.mount(Part::Booster, first).unwrap();
        let later = craft.attach(Part::Radial, 61, 90, 0, 2).unwrap();
        craft.mount(Part::Booster, later).unwrap();
        let staged = craft
            .insert_stage(1)
            .unwrap()
            .assign_stage(first, 1)
            .unwrap();
        let mut f = Flight::try_new(&staged).unwrap();
        f.orbit_test();
        f.step(1. / 60.);
        let mut before = Tracker::default();
        let mut after = Tracker::default();
        let sample = |t: &mut Tracker, f: &Flight, id, time| {
            t.observe(
                time,
                None,
                false,
                readings(f, &[]).map(|(site, slot, mut d)| {
                    if site == Site::Part(id) {
                        d.hit = 50;
                    }
                    (site, slot, d)
                }),
            )
            .unwrap()
        };
        for t in [&mut before, &mut after] {
            assert!(t.update(&f, &[], None, false).is_none());
        }
        let lost = sample(&mut before, &f, 64, 0.1);
        let kept = sample(&mut after, &f, 68, 0.1);
        assert_eq!(lost.target, Target::Part(64));
        assert_eq!(kept.target, Target::Part(68));
        assert!(f.stage());
        assert_eq!(f.part_id(64), Some(68));
        let release = sample(&mut before, &f, 64, 0.1);
        assert_eq!(release.target, Target::Lost);
        assert_eq!(release.amount, lost.amount);
        assert!(sample(&mut before, &f, 64, 0.2).amount < lost.amount);
        assert_eq!(sample(&mut after, &f, 68, 0.2).target, Target::Part(64));
    }

    #[test]
    fn parallel_struts_ignore_live_load_and_reordered_old_wear() {
        let craft = Craft::decode(include_str!("../../examples/struts.craft")).unwrap();
        let mut f = Flight::try_new(&craft).unwrap();
        let mut links: Vec<_> = f
            .attachment_loads()
            .filter(|a| a.strut.is_some())
            .take(2)
            .collect();
        assert_eq!(links[0].slots, links[1].slots);
        assert_ne!(links[0].strut, links[1].strut);
        links[0].damage = 0.38;
        let mut t = Tracker::default();
        assert!(t.update(&f, &links, None, false).is_none());
        links.swap(0, 1);
        links[0].wall_ratio = 1.6;
        links[0].fitting_ratio = 2.;
        f.time += 0.05;
        assert!(t.update(&f, &links, None, false).is_none());
        links[0].damage = 0.01;
        f.time += 0.05;
        let focused = t.update(&f, &links, None, false).unwrap();
        assert_eq!(focused.target, Target::Joint(0));
        links.swap(0, 1);
        links[1].slots.reverse();
        links[1].strut.as_mut().unwrap().reverse();
        assert_eq!(
            t.update(&f, &links, None, false).unwrap().target,
            Target::Joint(1)
        );
        t.reset_view();
        links[1].actuator = Actuator::Jammed;
        f.time += 0.05;
        assert_eq!(
            t.update(&f, &links, None, false).unwrap().target,
            Target::Joint(1)
        );
    }

    #[test]
    fn new_partial_damage_is_visible_before_total_failure() {
        let clean = Damage::default();
        for crush in [
            PartCrush {
                axial: 0.01,
                ..Default::default()
            },
            PartCrush {
                inset: [-0.02, 0.],
                ..Default::default()
            },
            PartCrush {
                fins: [0, 0, 5, 0],
                ..Default::default()
            },
            PartCrush {
                section: ShellSection::Fore,
                ..Default::default()
            },
        ] {
            let dent = Damage { crush, ..clean };
            assert!(dent.increase(clean).is_some());
            assert!(dent.increase(dent).is_none());
            assert!(clean.increase(dent).is_none());
        }
        assert!(Damage { jam: true, ..clean }.increase(clean).is_some());
    }

    #[test]
    fn one_burst_eases_in_holds_and_returns_only_on_positive_time() {
        let mut t = Tracker::default();
        assert!(
            t.observe(0., None, false, [part(2, 0), part(1, 0)])
                .is_none()
        );
        let first = t
            .observe(1. / 60., None, false, [part(2, 90), part(1, 5)])
            .unwrap();
        assert_eq!(first.target, Target::Part(2));
        assert!(first.amount > 0. && first.amount < 0.01);
        let burst = [part(1, 100), part(2, 90)];
        for _ in 0..5 {
            assert_eq!(t.observe(1. / 60., None, false, burst), Some(first));
        }
        let mut previous = first.amount;
        for tick in 1..=22 {
            let view = t.observe(1. / 60. + f64::from(tick) * 0.1, None, false, burst);
            if tick == 22 {
                assert!(view.is_none());
                break;
            }
            let view = view.unwrap();
            assert_eq!(view.target, first.target);
            match tick {
                1..=4 => assert!(view.amount > previous),
                5..=15 => assert_eq!(view.amount, 1.),
                _ => assert!(view.amount < previous),
            }
            previous = view.amount;
        }
    }

    #[test]
    fn drag_overrides_auto_and_a_new_pilot_rewind_or_load_rebaselines() {
        let mut t = Tracker::default();
        let lease = Some((1, 2));
        assert!(t.observe(0., lease, false, [part(0, 5)]).is_none());
        let view = t.observe(0.1, lease, false, [part(0, 10)]).unwrap();
        assert_eq!(t.observe(0.1, lease, true, [part(0, 10)]), Some(view));
        let release = t.observe(0.2, lease, true, [part(0, 20)]).unwrap();
        assert!(release.amount < view.amount);
        for tick in 3..=7 {
            let _ = t.observe(f64::from(tick) * 0.1, lease, true, [part(0, tick * 10)]);
        }
        assert!(t.observe(1., lease, false, [part(0, 70)]).is_none());
        assert!(t.observe(2., lease, false, [part(0, 80)]).is_some());
        assert!(t.observe(1., lease, false, [part(0, 95)]).is_none());
        assert!(t.observe(2., Some((1, 3)), false, [part(0, 100)]).is_none());
        t.reset();
        assert!(t.observe(3., lease, false, [part(0, 100)]).is_none());
    }

    #[test]
    fn continuous_heating_does_not_replay_the_same_move() {
        let mut tracker = Tracker::default();
        let mut sample = part(3, 0);
        assert!(tracker.observe(0., None, false, [sample]).is_none());
        for tick in 1..=60 {
            sample.2.fraction += 0.001;
            let view = tracker.observe(f64::from(tick) * 0.1, None, false, [sample]);
            if tick == 1 {
                assert_eq!(view.unwrap().target, Target::Part(3));
            } else if tick >= 23 {
                assert!(view.is_none());
            }
        }
        sample.2.fraction = 1.;
        assert!(tracker.observe(6.1, None, false, [sample]).is_some());
    }
}
