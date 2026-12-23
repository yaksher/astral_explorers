//! One accepted tank or burst charge release, resolved at the common flight epoch. The
//! inventory owner chooses the mass and schedules any resulting failures.
use super::{
    intercraft::{self, Strike},
    *,
};
use crate::encounter::Piece;

pub(super) const BURST_J_PER_KG: f64 = 2200.;
const EJECTA: f64 = 7.;
const PRESSURE: f64 = 16.;

/// Joules from all tank and charge releases in the last accepted flight step.
/// Each release uses the inertial frame moving with its source point.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct ReleaseEnergy {
    pub released: f64,
    /// Signed change in translation and spin of the recipients.
    pub kinetic: f64,
    /// Work handed to the transient solver. Unused work dissipates there.
    pub structural: f64,
    /// Energy deposited in the exposed parts' existing heat stores.
    pub heat: f64,
}

impl ReleaseEnergy {
    /// Escaping gas, uncovered area and local losses. A negative result
    /// beyond rounding indicates that the release overspent its budget.
    pub fn sink(self) -> f64 {
        self.released - (self.kinetic + self.structural + self.heat)
    }
}

/// Scratch for one common instant. Mass centers can move when a
/// tank empties, but the physical roster stays fixed until the next cut.
#[derive(Default)]
pub(super) struct Batch {
    seen: bool,
    neighborhood: Option<Neighborhood>,
    targets: Vec<Receiver>,
    screens: Vec<Screen>,
}

/// Sort centers on the widest axis once. Keep IDs in their original
/// order for all physical work, including screen tests and reductions.
struct Neighborhood {
    axis: usize,
    keys: Vec<f64>,
    order: Vec<usize>,
    pad: f64,
    nearby: Vec<usize>,
}

impl Neighborhood {
    fn new(world: &Flight) -> Self {
        let n = world.body_count();
        let axis = intercept::sweep_axis((0..n).map(|i| {
            let pos = world.ship(i).map_or_else(|| world.piece(i).pos, |s| s.pos);
            (pos, pos, 1.)
        }));
        let mut pad = 0_f64;
        let keys: Vec<_> = (0..n)
            .map(|i| {
                let v = world.collider(i);
                pad = pad.max(v.hull.radius(v.props.center));
                intercept::coordinate(v.pos, axis)
            })
            .collect();
        let mut order: Vec<_> = (0..n).collect();
        order.sort_unstable_by(|&a, &b| keys[a].total_cmp(&keys[b]));
        Self {
            axis,
            keys,
            order,
            pad,
            nearby: Vec::new(),
        }
    }

    // A drain can recenter a body. Widen its old interval instead of
    // resorting, including for inert releases with no outgoing pulse.
    fn include(&mut self, id: usize, v: &intercraft::View<'_>) {
        let shift = (intercept::coordinate(v.pos, self.axis) - self.keys[id]).abs();
        self.pad = self.pad.max(shift + v.hull.radius(v.props.center));
    }

    fn query(&mut self, pos: Vec3, arm: Vec3, reach: f64) -> Option<&[usize]> {
        let p = intercept::coordinate(pos, self.axis);
        let a = intercept::coordinate(arm, self.axis);
        let delta = |&id: &usize| (self.keys[id] - p) - a;
        let width = (reach + self.pad) * (1. + 16. * f64::EPSILON);
        let lo = self.order.partition_point(|id| delta(id) < -width);
        let hi = self.order.partition_point(|id| delta(id) <= width);
        if hi - lo > self.order.len() / 2 {
            return None;
        }
        self.nearby.clear();
        self.nearby.extend_from_slice(&self.order[lo..hi]);
        self.nearby.sort_unstable();
        Some(&self.nearby)
    }
}

struct Screen {
    id: (usize, usize),
    shape: Piece,
}

impl Screen {
    // One sample on the centre ray per convex solid. This approximates
    // partial coverage of a wide face or a sloping edge.
    fn blocks(&self, target: &Receiver) -> bool {
        if self.id == (target.body, target.hit.slot) {
            return false;
        }
        let (center, radius) = self.shape.bounds();
        let along = center.dot(target.ray);
        if along <= 0. || along >= target.range {
            return false;
        }
        let at = target.ray * along;
        let delta = center - at;
        delta.dot(delta) < radius * radius && self.shape.nearest(at).0 < 0.
    }
}

struct Receiver {
    body: usize,
    hit: Strike,
    ray: Vec3,
    range: f64,
    share: f64,
}

impl Flight {
    #[cfg(test)]
    fn blast(&mut self, body: usize, slot: usize, kg: f64, sudden: bool) {
        self.burst(&mut Batch::default(), body, slot, kg, sudden);
    }

    /// Debit the actual change in kinetic energy at this point of
    /// delivery. Reading the current velocities includes the cross terms
    /// when several exposed parts belong to one rotating assembly.
    fn absorb(&mut self, id: usize, mut hit: Strike, velocity: Vec3, heat: f64) {
        let v = self.collider(id);
        let speed = v.vel - velocity + v.spin.cross(hit.arm);
        let j = hit.impulse;
        let spin = v.basis.local(hit.arm.cross(j));
        let kinetic = j.dot(speed)
            + 0.5 * (j.dot(j) / v.props.mass + spin.dot(v.props.inertia.inverse.apply(spin)));
        if v.hull.damage.len() == 1 || j == Vec3::ZERO {
            // A rigid singleton has no internal modes. The unused
            // structural allowance goes to the sink.
            hit.joules = 0.;
        }
        let budget = &mut self.encounters.release;
        budget.kinetic += kinetic;
        budget.structural += hit.joules;
        budget.heat += heat;
        let slot = hit.slot;
        self.deliver(id, hit);
        if let Some(ship) = self.ship_mut(id) {
            let row = ship.stages.len() - 1;
            let burned = ship
                .thermal
                .deposit(row, slot, ship.stages[row].loads[slot], heat);
            if burned != 0 {
                ship.apply_failures(burned);
                ship.record_failures(burned);
            }
        } else {
            self.piece_mut(id).absorb_heat(slot, heat);
        }
    }

    /// Return the first body that could have another sudden release.
    pub(super) fn burst(
        &mut self,
        batch: &mut Batch,
        body: usize,
        slot: usize,
        kg: f64,
        sudden: bool,
    ) -> usize {
        let source = self.collider(body);
        if let Some(index) = &mut batch.neighborhood {
            index.include(body, &source);
        }
        if kg <= 0. || !kg.is_finite() {
            return body;
        }
        if batch.seen && batch.neighborhood.is_none() && self.body_count() >= 32 {
            batch.neighborhood = Some(Neighborhood::new(self));
        }
        batch.seen = true;
        let (tank, center) = source.hull.member(slot);
        let arm = source.basis.world(center - source.props.center);
        let velocity = source.vel + source.spin.cross(arm);
        let density = air_density(
            source.body,
            (source.pos + arm - source.body.position(self.time)).len() - source.body.radius(),
        ) / 1.225;
        let reach = if density > 0. { PRESSURE } else { EJECTA };

        // Game tuning per kg of lost inventory, in J and N·s. Reserve a
        // quarter for bulk and spin, half for internal motion and a
        // quarter for heat. Wear describes the local damage from both
        // heat and deformation without spending those joules again.
        // A slow burn uses the full store for the ceiling so subdividing the
        // same exposure into smaller releases does not amplify its kick.
        let (energy, push, ceiling) = if sudden {
            (BURST_J_PER_KG, 22_f64, kg)
        } else {
            (180., 1.2, tank.spec().fuel.max(kg))
        };
        let targets = &mut batch.targets;
        let screens = &mut batch.screens;
        targets.clear();
        screens.clear();
        let select = batch
            .neighborhood
            .as_mut()
            .and_then(|index| index.query(source.pos, arm, reach));
        for i in 0..select.map_or(self.body_count(), |ids| ids.len()) {
            let id = select.map_or(i, |ids| ids[i]);
            if self.ship(id).is_some_and(|s| s.status == Status::Pad) {
                continue;
            }
            let view = self.collider(id);
            let offset = (view.pos - source.pos) - arm;
            if offset.len() > reach + view.hull.radius(view.props.center) {
                continue;
            }
            let source_local = view.props.center - view.basis.local(offset);
            // Gather from one unchanged revision. A cluster of bells or
            // several feet is one recipient, at its nearest physical face.
            for solids in view.hull.solids().chunk_by(|a, b| a.slot == b.slot) {
                let index = solids[0].slot;
                if (id, index) == (body, slot) {
                    continue;
                }
                let mut range = reach;
                let mut ray = Vec3::ZERO;
                for solid in solids {
                    if solid.leg() && view.gear == Gear::Missing {
                        continue;
                    }
                    let shape = intercraft::placed(
                        view.hull.member_piece(solid, view.gear),
                        view.hull.pose(index),
                        source_local,
                        view.basis,
                    );
                    let (distance, normal) = shape.nearest(Vec3::ZERO);
                    if distance < reach {
                        screens.push(Screen {
                            id: (id, index),
                            shape,
                        });
                    }
                    if distance < range {
                        range = distance.max(0.);
                        ray = normal * -1.;
                    }
                }
                if range >= reach {
                    continue;
                }
                let lever = ray * range - offset;
                let local = view.basis.local(lever.cross(ray));
                let inverse_mass =
                    view.props.mass.recip() + local.dot(view.props.inertia.inverse.apply(local));
                let speed = (view.vel - velocity + view.spin.cross(lever))
                    .dot(ray)
                    .max(0.);
                // Limit the positive kinetic work in the source frame. This
                // includes spin even on long, light assemblies. The weighted
                // sum obeys the same bound by convexity of kinetic energy.
                let twice_budget = energy * 0.5;
                let cap = twice_budget
                    / (speed + (speed * speed + twice_budget * ceiling * inverse_mass).sqrt());
                let radius = f64::from(view.hull.member(index).0.spec().width) * 0.5;
                targets.push(Receiver {
                    body: id,
                    ray,
                    range,
                    share: 0.5 * radius.powi(2) / (radius.powi(2) + range.powi(2)),
                    hit: Strike {
                        slot: index,
                        arm: lever,
                        impulse: ray * push.min(cap),
                        joules: energy * 0.5,
                        work: energy * 0.75,
                    },
                });
            }
        }
        self.encounters.release.released += energy * kg;
        let mut total = 0.;
        for target in targets.iter_mut() {
            let blocked = screens.iter().any(|s| s.blocks(target));
            let falloff = |limit: f64| (1. - (target.range / limit).powi(2)).max(0.).powi(2);
            // Ejecta need line of sight. Only a little of the atmospheric
            // disturbance wraps around an intervening piece.
            let direct = if blocked { 0. } else { 0.35 * falloff(EJECTA) };
            let air = density * 0.65 * falloff(PRESSURE) * if blocked { 0.08 } else { 1. };
            // The wear display rounds every positive loss up to at least
            // one percent, which also opens a leak. Drop negligible exposure
            // before scaling by the dose, so a longer timestep gains nothing.
            target.share = (target.share * (direct + air) - 0.0001).max(0.);
            total += target.share;
        }
        if total <= 0. {
            return body;
        }

        // A crowded stack shares one budget. Leave uncovered energy and
        // momentum in the escaping exhaust.
        let scale = kg / total.max(1.);
        let mut first = body;
        for mut target in targets.drain(..).filter(|t| t.share > 0.) {
            let amount = scale * target.share;
            target.hit.impulse = target.hit.impulse * amount;
            target.hit.joules *= amount;
            target.hit.work *= amount;
            first = first.min(target.body);
            self.absorb(target.body, target.hit, velocity, energy * 0.25 * amount);
            if let Some(index) = &mut batch.neighborhood {
                index.include(target.body, &self.collider(target.body));
            }
        }
        self.recheck_supports();
        first
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn design(parts: &[Part]) -> Craft {
        let mut craft = Craft::empty();
        for &part in parts {
            craft.insert(part, craft.stack_len()).unwrap();
        }
        craft
    }

    fn pair(height: f64, spacing: f64) -> Flight {
        let tank = design(&[Part::Tank]);
        let mut f = Flight::try_new(&tank).unwrap();
        f.rendezvous_test(&tank, Approach::Formation).unwrap();
        f.pos = Vec3::Y * (VALE_RADIUS + height);
        f.vel = Vec3::ZERO;
        f.debris[0].pos = f.pos + Vec3::Y * spacing;
        f.debris[0].vel = Vec3::ZERO;
        f
    }

    #[test]
    fn attached_parts_receive_one_structural_pulse_and_slow_doses_add() {
        let mut f = Flight::try_new(&design(&[Part::Capsule, Part::Tank, Part::Engine])).unwrap();
        f.orbit_test();
        let before = f.vel;
        let mut split = f.clone();
        let mut fast = f.clone();
        f.blast(0, 1, 1000., false);
        for _ in 0..100 {
            split.blast(0, 1, 10., false);
        }
        fast.blast(0, 1, 1000., true);
        assert_eq!(f.impact_damage()[1], 0);
        assert!(f.impact_damage()[0] > 0 && f.impact_damage()[2] > 0);
        assert_eq!(f.impact_damage(), split.impact_damage());
        assert!((f.pending_work() - split.pending_work()).abs() < 1e-7);
        assert!((f.vel - split.vel).len() < 1e-9);
        assert!(fast.pending_work() > f.pending_work());
        assert!(fast.impact_damage()[2] > f.impact_damage()[2]);

        let budget = f.encounters.release;
        let dv = f.vel - before;
        let work = 0.5 * (f.mass() * dv.dot(dv) + f.angular_momentum().dot(f.collider(0).spin));
        let heat = [0, 2]
            .into_iter()
            .map(|i| {
                let capacity = f.display_group().instances[i].part.spec().dry * 850.;
                let t = f.part_heat(i).unwrap().kelvin;
                assert!((t - split.part_heat(i).unwrap().kelvin).abs() < 1e-9);
                capacity * (t - PartHeat::default().kelvin)
            })
            .sum::<f64>();
        assert_eq!(budget.released, 180_000.);
        assert!((budget.kinetic - work).abs() < 1e-7);
        assert!((budget.structural - f.pending_work()).abs() < 1e-7);
        assert!((budget.heat - heat).abs() < 1e-6);
        assert!(budget.sink() >= 0. && heat > 0.);
    }

    #[test]
    fn t06_release_heat_can_open_a_tank_and_stays_with_the_member_on_cut() {
        let mut f = pair(100_000., 3.);
        let spec = Part::Tank.spec();
        f.thermal.seed(
            0,
            PartHeat {
                kelvin: spec.heat_limit - 1e-6,
                damage: 0.,
            },
        );
        f.blast(1, 0, 10., true);
        assert!(f.impact_damage()[0] < 100);
        assert!(f.overheated(0) && f.rupturing());
        let mass = f.mass();
        f.combust(0.);
        assert_eq!(f.mass(), mass);
        f.combust(CONTROL_DT);
        assert!(f.mass() < mass && f.mass() > spec.dry);

        let mut other = pair(100_000., 3.);
        let mut hot = Flight::try_new(&design(&[Part::Tank])).unwrap();
        hot.thermal.seed(
            0,
            PartHeat {
                kelvin: spec.heat_limit - 1e-6,
                damage: 0.,
            },
        );
        let mut loose = Debris::unfired(&hot, other.attitude.basis);
        loose.pos = other.debris[0].pos;
        loose.vel = Vec3::ZERO;
        other.debris[0] = loose;
        other.blast(0, 0, 10., true);
        assert_eq!(other.debris[0].part_heat(0).unwrap().damage, 1.);
        assert!(other.debris[0].impact_damage()[0] < 100);
        other.combust(CONTROL_DT);
        assert_eq!(other.debris[0].mass(), f.mass());

        let craft = Craft::decode("KSP7 0 AaEaBaDa").unwrap();
        let mut stack = Flight::try_new(&craft).unwrap();
        stack.orbit_test();
        stack.blast(0, 2, 10., true);
        let engine = stack.part_heat(3).unwrap();
        assert!(engine.kelvin > PartHeat::default().kelvin);
        assert!(stack.stage());
        let cut = stack
            .debris
            .iter()
            .find(|d| d.instances().iter().any(|p| p.part == Part::Engine))
            .unwrap();
        let i = cut
            .instances()
            .iter()
            .position(|p| p.part == Part::Engine)
            .unwrap();
        assert_eq!(cut.part_heat(i), Some(engine));
    }

    #[test]
    fn both_directions_wake_and_propel_only_the_recipient() {
        let mut f = pair(0., 3.);
        f.park_on_hardware();
        f.debris[0].vel = f.vel;
        let before = f.vel;
        f.blast(1, 0, 0., true);
        assert!(f.grounded());
        f.blast(1, 0, 100., true);
        assert!(!f.grounded() && f.vel.y < before.y);
        assert!(f.impact_damage()[0] > 0);
        assert_eq!(f.debris[0].impact_damage(), [0]);
        assert_eq!(f.debris[0].vel, before);

        let mut space = pair(100_000., 3.);
        space.blast(0, 0, 100., true);
        assert_eq!(space.vel, Vec3::ZERO);
        assert!(space.debris[0].vel.y > 0.);
        assert!(space.debris[0].vel.y < before.y - f.vel.y);
    }

    #[test]
    fn pressure_falls_off_and_only_direct_ejecta_reach_vacuum_neighbors() {
        let response = |height, distance, shield| {
            let mut f = pair(height, distance);
            if shield {
                let mut screen = f.debris[0].clone();
                screen.pos = f.pos + Vec3::Y * 3.;
                f.debris.push(screen);
            }
            f.blast(0, 0, 100., true);
            let d = &f.debris[0];
            assert_eq!(
                d.part_heat(0).unwrap().kelvin > PartHeat::default().kelvin,
                d.vel.y > 0.
            );
            d.vel.y
        };
        let air = response(0., 6., false);
        let screened = response(0., 6., true);
        assert!(screened > 0. && screened < air);
        assert!(response(100_000., 6., false) > 0.);
        assert_eq!(response(100_000., 6., true), 0.);
        assert_eq!(response(100_000., 10., false), 0.);
        assert_eq!(response(ATMOSPHERE - 1., 10., false), 0.);
        assert!(response(0., 10., false) > 0. && response(0., 10., false) < air);
        assert_eq!(response(0., 20., false), 0.);
    }

    #[test]
    fn receding_neighbors_share_a_finite_kinetic_budget() {
        let mut f = pair(0., 3.);
        let speed = 1000.;
        // Strike the cylindrical wall off centre to include angular work.
        f.debris[0].pos = f.debris[0].pos + Vec3::X;
        f.debris[0].vel = Vec3::Y * speed;
        f.debris.resize(16, f.debris[0].clone());
        f.blast(0, 0, 2000., true);
        assert!(f.debris[0].angular_momentum().len() > 0.);
        let work = f
            .debris
            .iter()
            .map(|d| {
                0.5 * d.mass() * (d.vel.dot(d.vel) - speed * speed)
                    + 0.5 * d.angular_momentum().dot(d.collider().spin)
            })
            .sum::<f64>();
        assert!(work > 0. && work <= 2000. * 2200. * 0.25);
        let spec = Part::Tank.spec();
        let capacity = spec.dry * 850. + spec.fuel * 1500.;
        let heat = f
            .debris
            .iter()
            .map(|d| capacity * (d.part_heat(0).unwrap().kelvin - PartHeat::default().kelvin))
            .sum::<f64>();
        let budget = f.encounters.release;
        assert!((budget.heat - heat).abs() < 1e-5);
        assert!((budget.kinetic - work).abs() < 1e-4);
        assert_eq!(budget.structural, 0.);
        assert!(budget.sink() >= 0.5 * budget.released - 1e-7);
    }
}
