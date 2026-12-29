//! Axial face exposure for two neighbours in one column. Precompute
//! the adjacency and radii. Only off-center exposed shoulders need extra
//! force sites. A sealed stack keeps the common one-site-per-part path.
use super::{Flow, Loads, Readings, Site, Slots, Vec3, wave_drag};
use std::f64::consts::PI;

pub(super) const BASE_DRAG: f64 = 0.73;

#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Face {
    slot: usize,
    radius: f64,
    disk: f64,
    cd: f64,
}
impl Face {
    fn live(self, site: &Site, front: bool) -> Self {
        let radius = f64::from(
            site.radius
                - if front {
                    site.taper.max(0.)
                } else {
                    (-site.taper).max(0.)
                },
        );
        if self.radius == radius {
            self
        } else {
            Self::new(self.slot, radius, self.cd)
        }
    }

    pub fn new(slot: usize, radius: f64, cd: f64) -> Self {
        Self {
            slot,
            radius,
            disk: PI * radius * radius,
            cd,
        }
    }
}
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Seam(pub Face, pub Face);

/// Off-axis exposed centroid, relative to a member center. The axial
/// distance cancels in both the axial velocity and the pressure moment.
#[derive(Clone, Copy, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Shoulder {
    pub slot: usize,
    offset: Vec3,
    area: f64,
    front: bool,
}

impl Shoulder {
    #[inline(always)]
    pub fn apply(
        &self,
        site: &Site,
        center: Vec3,
        flow: Flow,
        total: &mut Loads,
        parts: Option<&mut Readings<'_>>,
    ) {
        let arm = site.center - center + self.offset;
        let v = flow.velocity + flow.omega.cross(arm);
        let vn = v.dot(site.axis);
        if (vn > 0.) != self.front || vn == 0. {
            return;
        }
        let k = -0.5 * flow.density * self.area * wave_drag(v.len() * flow.inverse_sound);
        let force = site.axis * (k * vn * vn.abs());
        total.apply(arm, force);
        if let Some(out) = parts {
            let mut offset = self.offset;
            if site.shift_load() {
                offset = offset + (site.center - site.mass_center);
            }
            out.sites[self.slot].apply(offset, force);
            out.absorb(self.slot, v.dot(v), -force.dot(v), site.transfer, || {
                // For a streamlined profile the wall is already
                // accounted for by the central pressure site.
                if site.profile.fore > 0. {
                    super::windward(Vec3::Y * vn)
                } else {
                    site.heat_weights(Vec3::Y * vn, self.area, 1.)
                }
            });
        }
    }
}

/// Split the lens at the common chord. The first moments of the two
/// segments about their own centers are ±2h³/3, so they cancel. About
/// center A the overlap moment is just area(segment B) times B−A.
fn segments(a: Face, b: Face, d: f64) -> (f64, f64) {
    if d >= a.radius + b.radius {
        return (0., 0.);
    }
    if d <= (a.radius - b.radius).abs() {
        return if a.radius <= b.radius {
            (a.disk, 0.)
        } else {
            (0., b.disk)
        };
    }
    let x = (d * d + (a.radius - b.radius) * (a.radius + b.radius)) / (2. * d);
    let half = (a.radius * a.radius - x * x).max(0.).sqrt();
    // Both segments share this half-chord. Recover the angle from it
    // directly, even near a tangent where s / r rounds to one.
    let area = |r: f64, s: f64| r * r * half.atan2(s) - s * half;
    (area(a.radius, x), area(b.radius, d - x))
}

impl Seam {
    pub fn touches(&self, slots: &std::ops::Range<usize>) -> bool {
        slots.contains(&self.0.slot) || slots.contains(&self.1.slot)
    }

    pub fn update(&self, sites: &mut [Site], open: &mut Vec<Shoulder>) {
        let Self(a, b) = *self;
        let x = &sites[a.slot];
        let y = &sites[b.slot];
        let a = a.live(x, false);
        let b = b.live(y, true);
        let delta = (y.center - x.center) + x.axis * x.half + y.axis * y.half
            - (x.end_offset() + y.end_offset()) * 0.5;
        let turn = y.axis - x.axis;
        let r = a.radius.min(b.radius);
        // A submillimetre compression or slip leaves a fitting sealed.
        // This also avoids lens trigonometry on aligned flexing columns.
        let (covered, ma, mb, offset) = if delta.dot(delta) + r * r * turn.dot(turn) < 1e-6 {
            (a.disk.min(b.disk), 0., 0., Vec3::ZERO)
        } else if x.axis.dot(y.axis) <= 0. {
            (0., 0., 0., Vec3::ZERO)
        } else {
            let mid = (x.axis + y.axis).normalized();
            let gap = -delta.dot(mid);
            let offset = delta + mid * gap;
            // A gap or tilt admits flow around the rim. The ratio of
            // exposed skirt to disk area is a gameplay approximation.
            let seal =
                (1. - 2. * ((gap.max(0.) + r * turn.len()) - 0.001).max(0.) / r).clamp(0., 1.);
            let (ca, cb) = segments(a, b, offset.len());
            (
                (seal * (ca + cb)).clamp(0., a.disk.min(b.disk)),
                seal * cb,
                seal * ca,
                offset,
            )
        };
        let mut set = |f: Face, first: Vec3, cd: f64, front: bool| {
            // Only the socket disc can be sealed. For a smooth shell the
            // sloping wall has its own pressure law, always on the axis.
            // Blunt adapters retain their full projected skirt.
            let site = &sites[f.slot];
            let projected = if site.taper != 0. && site.profile.fore == 0. {
                PI * f64::from(site.radius).powi(2)
            } else {
                f.disk
            };
            let area = projected - covered;
            if area < 1e-12 {
                return 0.;
            }
            let first = first + site.end_offset() * (if front { -0.5 } else { 0.5 } * area);
            if first.dot(first) < 1e-20 {
                return cd * area;
            }
            let axis = sites[f.slot].axis;
            let offset = (first - axis * first.dot(axis)) * area.recip();
            open.push(Shoulder {
                slot: f.slot,
                offset,
                area: cd * area,
                front,
            });
            0.
        };
        let aft = set(a, offset * (-ma), BASE_DRAG, false);
        let fore = set(b, offset * mb, b.cd, true);
        sites[a.slot].aft = aft + f64::from(sites[a.slot].profile.aft);
        sites[b.slot].fore = fore + f64::from(sites[b.slot].profile.fore);
    }
}

/// Candidate blockers for a side projected onto the plane across the
/// crossflow. Keep this table immutable across simulation snapshots.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub(super) struct Side {
    radius: f64,
    half: f64,
    nearby: Slots,
    other_columns: Slots,
    // Min squared ratio of transverse to axial speed required for
    // any overlap. The first entry is for nose-first travel.
    clear_slope2: [f64; 2],
    // Blockers for forward and reverse flow within the shallow cone.
    shallow: [u64; 2],
    center: Vec3,
    axis: Vec3,
}

impl Side {
    // Reserve room for flex and a partially collapsed stack. Otherwise
    // even millimetres of deflection send every part through every
    // other column at every wind sample. These are search allowances,
    // never corrections to the current geometry used for pressure.
    const REACH_MARGIN: f64 = 0.6;
    const SLOPE_SQ: f64 = 0.4 * 0.4;
    const SHIFT: f64 = 0.015;
    const TURN: f64 = 0.002;
    const MOTION: f64 = 2. * Self::SHIFT + 1e-6;

    // A tank can shift a long way before a fresh search pays off. For a
    // close bank of small fittings that distance can span the whole bank.
    // Retain the full incidence allowance even on the narrowest parts.
    fn reach_margin(&self) -> f64 {
        self.radius.clamp(Self::SHIFT, Self::REACH_MARGIN)
    }

    // Distance depends only on center motion. The tighter incidence
    // test also requires an accurate receiving axis.
    pub fn bounds(&self, site: &Site) -> (bool, bool) {
        let delta = self.center - site.center;
        let shift = delta.dot(delta);
        let turn = self.axis - site.axis;
        (
            shift <= self.reach_margin().powi(2),
            shift <= Self::SHIFT.powi(2) && turn.dot(turn) <= Self::TURN.powi(2),
        )
    }

    /// d points from the receiver to its potential blocker. At transverse
    /// radius r, lateral overlap requires upstream depth q ≥ √(r² − width²).
    /// The wake stops at q = 3 widths and also has a finite 3-D reach.
    fn include(&mut self, j: usize, d: Vec3, half: f64, width: f64) {
        self.nearby.insert(j);
        let distance = d.len();
        let motion = Self::MOTION;
        let margin = motion + distance * Self::TURN;
        let r = (self.axis.cross(d).len() - margin).max(0.);
        let depth_sq = (r * r - width * width).max(0.);
        if depth_sq > 9. * width * width || distance - motion > half + 3.2 * width {
            return;
        }
        let z = self.axis.dot(d);
        let height = half + margin;
        // At slope s = |cross| / |along| axial overlap needs
        // q / s < height + sign(along) * z. A blocker aft of one cone
        // may still lie directly upstream in the other.
        for (i, limit) in [height + z, height - z].into_iter().enumerate() {
            if limit > 0. {
                let slope2 = depth_sq / (limit * limit);
                self.clear_slope2[i] = self.clear_slope2[i].min(slope2);
                if j < 64 && slope2 <= Self::SLOPE_SQ {
                    self.shallow[i] |= 1 << j;
                }
            }
        }
    }

    pub fn bake(sites: &[Site], parts: &[crate::craft::Instance]) -> std::sync::Arc<[Self]> {
        if parts.iter().all(|p| p.column == parts[0].column) {
            return std::sync::Arc::default();
        }
        let mut sides: Vec<_> = parts
            .iter()
            .zip(sites)
            .map(|(p, site)| Self {
                radius: f64::from(site.radius),
                half: 0.5 * f64::from(p.height()),
                nearby: Slots::new(),
                other_columns: Slots::new(),
                clear_slope2: [f64::MAX; 2],
                shallow: [0; 2],
                center: site.center,
                axis: site.axis,
            })
            .collect();
        for (i, a) in sites.iter().enumerate() {
            for (j, b) in sites[..i].iter().enumerate() {
                // A sliding wheel can disappear into the bay. Its full
                // extension is never a fixed blocker in the baked wake.
                if parts[i].column == parts[j].column
                    || a.part == crate::craft::Part::SwiftGear
                    || b.part == crate::craft::Part::SwiftGear
                {
                    continue;
                }
                let half = sides[i].half + sides[j].half;
                let width = sides[i].radius + sides[j].radius;
                sides[i].other_columns.insert(j);
                sides[j].other_columns.insert(i);
                // Either center may move inside the cached bounds.
                let reach =
                    half + 3.2 * width + sides[i].reach_margin() + sides[j].reach_margin() + 1e-9;
                let d = a.center - b.center;
                if d.dot(d) < reach * reach {
                    sides[i].include(j, b.center - a.center, half, width);
                    sides[j].include(i, d, half, width);
                }
            }
        }
        sides.into()
    }
}

/// At exactly zero upstream depth a wake switches off. If rescaling
/// the velocity could change that sign through cancellation, the editor
/// must resolve each speed independently. Used only on fresh geometry.
pub(super) fn near_tangent(sides: &[Side], d: Vec3) -> bool {
    for p in sides {
        let (cross, scale) = if p.axis == Vec3::Y {
            // An exact projection with one transverse component has no
            // subtraction and its sign is independent of speed.
            if d.x == 0. || d.z == 0. {
                continue;
            }
            let v = Vec3::new(d.x, 0., d.z);
            (v, Vec3::new(v.x.abs(), 0., v.z.abs()))
        } else {
            let a = p.axis;
            let bound = Vec3::new(
                d.x.abs() + a.x.abs(),
                d.y.abs() + a.y.abs(),
                d.z.abs() + a.z.abs(),
            );
            (d - a * d.dot(a), bound)
        };
        for j in p.nearby.iter() {
            let r = sides[j].center - p.center;
            let magnitude = scale.dot(Vec3::new(r.x.abs(), r.y.abs(), r.z.abs()));
            if magnitude > 0. && cross.dot(r).abs() <= 64. * f64::EPSILON * magnitude {
                return true;
            }
        }
    }
    false
}

#[derive(Clone, Copy)]
pub(super) struct Shadow {
    pub fraction: f64,
    pub centroid: Vec3,
}

#[path = "wake.rs"]
mod wake;

#[derive(Debug)]
struct WakeRow {
    wind: Vec3,
    slope: f64,
    ids: std::ops::Range<usize>,
}

// Share the ordered blocker lists across trajectory trials and snapshots.
// They depend on the immutable side geometry, never on a trial's live loads.
#[derive(Debug)]
pub(super) struct WakeCone {
    flow: Vec3,
    rows: Vec<WakeRow>,
    ids: Vec<usize>,
}

impl super::Airframe {
    pub(crate) fn prepare_wakes(&mut self, stage: usize, velocity: impl FnOnce() -> Vec3) {
        let stack = &mut self.stacks[stage];
        if stack.sides.len() < 32 || !stack.shifted.is_empty() || !stack.unbounded.is_empty() {
            return;
        }
        // Rebuild only when the bulk direction has changed appreciably.
        // This heuristic controls cost. Every site tests its actual local
        // flow including spin and every intermediate Runge-Kutta sample.
        let flow = velocity().normalized();
        if flow == Vec3::ZERO
            || stack.cone.as_ref().is_some_and(|c| {
                let dv = c.flow - flow;
                dv.dot(dv) < (0.6 * WakeCone::SPAN).powi(2)
            })
        {
            return;
        }
        stack.cone = Some(std::sync::Arc::new(WakeCone::new(&stack.sides, flow)));
    }
}

impl WakeCone {
    // Bound the chord between transverse unit vectors and the change
    // in axial speed per unit transverse speed independently.
    const SPAN: f64 = 0.05;

    fn new(sides: &[Side], flow: Vec3) -> Self {
        let mut ids = Vec::new();
        let rows = sides
            .iter()
            .map(|p| {
                let along = p.axis.dot(flow);
                let cross = flow - p.axis * along;
                let speed = cross.len();
                let start = ids.len();
                // A nearly axial flow is sensitive to small pose changes.
                // Limit storage to a linear number of indices even on dense
                // stacks. A zero wind cannot match an incoming unit vector.
                if speed < 0.5 || p.nearby.len() > 128 {
                    return WakeRow {
                        wind: Vec3::ZERO,
                        slope: 0.,
                        ids: start..start,
                    };
                }
                let wind = cross * speed.recip();
                let slope = along / speed;
                let across = p.axis.cross(wind);
                for j in p.nearby.iter() {
                    let d = sides[j].center - p.center;
                    let depth = wind.dot(d);
                    let width = p.radius + sides[j].radius;
                    let length = d.len();
                    // Both centres can shift. A change in wind direction
                    // moves the projected depth by at most |d| times SPAN.
                    let margin = Side::MOTION + length * Self::SPAN;
                    if depth <= -margin || depth >= 3. * width + margin {
                        continue;
                    }
                    if across.dot(d).abs() >= width + margin + length * Side::TURN {
                        continue;
                    }
                    let height = p.axis.dot(d) - depth * slope;
                    // Bound the two terms of depth * slope separately.
                    // A live blocker has depth below three widths.
                    let delta = Side::MOTION
                        + length * Side::TURN
                        + margin * slope.abs()
                        + (3. * width) * Self::SPAN;
                    if height.abs() < p.half + sides[j].half + delta {
                        ids.push(j);
                    }
                }
                WakeRow {
                    wind,
                    slope,
                    ids: start..ids.len(),
                }
            })
            .collect();
        Self { flow, rows, ids }
    }

    #[inline]
    fn candidates(&self, i: usize, cross: Vec3, speed: f64, along: f64) -> Option<&[usize]> {
        let row = &self.rows[i];
        let dw = cross * speed.recip() - row.wind;
        (dw.dot(dw) <= Self::SPAN.powi(2) && (along / speed - row.slope).abs() <= Self::SPAN)
            .then(|| &self.ids[row.ids.clone()])
    }
}

fn interval(center: f64, half: f64, wall: f64) -> [f64; 2] {
    [(center - half).max(-wall), (center + half).min(wall)]
}

/// Project nearby columns in the local incident direction. Each covered
/// region weakens with depth and relative tilt before taking the union.
#[inline(always)]
pub(super) fn shadow(
    stack: &super::Stack,
    i: usize,
    cross: Vec3,
    speed: f64,
    along: f64,
) -> Option<Shadow> {
    let sides = &stack.sides;
    let sites = &stack.sites;
    let target = sides.get(i)?;
    // A cached distance or incidence rejection is valid only while
    // BOTH ends of the pair are within their bake allowances. Always
    // include moved blockers, even ones absent from the original list.
    if speed <= 1e-8 * along.abs() {
        return None;
    }
    let dir = usize::from(along < 0.);
    let lateral = speed * speed;
    let axial = along * along;
    let shifted = &stack.shifted;
    let moved = &stack.unbounded;
    let clear = lateral < target.clear_slope2[dir] * axial;
    // When either endpoint moves outside the cone's allowances,
    // the general search below brings it back into consideration.
    if shifted.is_empty() && moved.is_empty() {
        if clear {
            return None;
        }
        if let Some(cone) = &stack.cone
            && let Some(ids) = cone.candidates(i, cross, speed, along)
        {
            if ids.is_empty() {
                return None;
            }
            return integrate(sites, i, cross, speed, along, ids.iter().copied());
        }
    }
    if sites.len() <= 64 {
        let nearby = target.nearby.word(0);
        let mut mask = if clear {
            0
        } else if lateral <= Side::SLOPE_SQ * axial {
            target.shallow[dir]
        } else {
            nearby
        };
        // A loose endpoint invalidates only the angular test. Moving
        // farther also invalidates the precomputed distance test.
        let loose = shifted.word(0);
        let far = moved.word(0);
        if loose | far != 0 {
            let bit = 1_u64 << i;
            let other = target.other_columns.word(0);
            if far & bit != 0 {
                mask = other;
            } else if loose & bit != 0 {
                mask = nearby | (far & other);
            } else {
                mask |= (nearby & loose) | (far & other);
            }
        }
        if mask == 0 {
            return None;
        }
        return integrate(sites, i, cross, speed, along, Slots::in_word(mask));
    }
    let eligible = if moved.contains(i) {
        &target.other_columns
    } else if shifted.contains(i) || !clear {
        &target.nearby
    } else {
        shifted
    };
    let blockers = target.other_columns.in_either(eligible, moved);
    integrate(sites, i, cross, speed, along, blockers)
}

// Keep the patch construction and union out of the per-site loop.
// Most sites return from shadow before any projection is necessary.
#[inline(never)]
fn integrate(
    sites: &[Site],
    i: usize,
    cross: Vec3,
    speed: f64,
    along: f64,
    mut blockers: impl Iterator<Item = usize>,
) -> Option<Shadow> {
    let p = &sites[i];
    let radius = f64::from(p.radius);
    let wind = cross * speed.recip();
    let across = p.axis.cross(wind);
    let slope = along / speed;
    let patches = std::iter::from_fn(|| {
        for j in blockers.by_ref() {
            if sites[j].covered {
                continue;
            }
            let delta = sites[j].center - p.center;
            let depth = wind.dot(delta);
            let other = f64::from(sites[j].radius);
            let width = radius + other;
            if depth <= 0. || depth >= 3. * width {
                continue;
            }
            // Define wake reach in current geometry in both paths. This
            // also excludes remote parts aligned with nearly axial flow.
            let reach = p.half + sites[j].half + 3.2 * width;
            if delta.dot(delta) >= reach * reach {
                continue;
            }
            let height = p.axis.dot(delta) - depth * slope;
            if height.abs() >= p.half + sites[j].half {
                continue;
            }
            let x = across.dot(delta);
            if x.abs() >= width {
                continue;
            }
            let alignment = p.axis.dot(sites[j].axis).clamp(-1., 1.);
            let wake = 1. - ((depth - width) / (2. * width)).clamp(0., 1.);
            let opacity = wake * alignment * alignment;
            if opacity > 0. {
                return Some(wake::Patch {
                    x: interval(x, other, radius),
                    y: interval(height, sites[j].half, p.half),
                    opacity,
                });
            }
        }
        None
    });
    let shadow = wake::union(patches)?;
    if shadow.area <= 0. {
        return None;
    }
    Some(Shadow {
        fraction: (shadow.area / (4. * p.half * radius)).min(1.),
        centroid: (across * shadow.x + p.axis * shadow.y) * shadow.area.recip(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        airframe::Airframe,
        craft::{Craft, Part},
        flight::Gear,
    };

    #[test]
    fn turboprop_seals_the_casing_and_keeps_the_full_rotor_inertia() {
        let c = Craft::decode("KSP15 0 ~02D1a[0.9:0.9:3:F]~02FEa").unwrap();
        let a = Airframe::new(&c.check());
        let sites = &a.stacks[0].sites;
        let prop = &sites[1];
        assert_eq!(prop.radius, 0.45);
        assert_eq!((sites[0].aft, prop.fore), (0., 0.));
        assert!((prop.aft - BASE_DRAG * PI * 0.45_f64.powi(2)).abs() < 1e-6);
        let axial = prop.tensor.apply(Vec3::Y).y;
        // 65 kg near the disk must turn more slowly under torque than
        // a 300 kg solid casing or a point mass at the same centre.
        assert!((0.20..0.3).contains(&axial), "{axial}");
    }

    #[test]
    fn propeller_mass_and_loads_follow_the_installation_after_a_turn() {
        // Midpoint integration with 32,768 thin circular slices per casing
        // band, plus the rotor at its own station. See tracker/20.md.
        for (part, kg, depth, pitch, roll, diameter, side) in [
            (
                Part::WrenProp,
                140.,
                0.74208253,
                27.24714,
                28.78389,
                1.3,
                1.06419,
            ),
            (
                Part::WrenProp180,
                165.,
                0.73235515,
                33.59027,
                35.87915,
                1.3,
                1.06419,
            ),
            (
                Part::CaravanTurboprop,
                300.,
                0.97979545,
                138.88902,
                73.18307,
                0.9,
                1.41903,
            ),
        ] {
            let mut c = Craft::empty();
            c.insert(part, 0).unwrap();
            let report = c.check();
            let mut frame = Airframe::fragment(report.instances());
            let spec = part.spec();
            let front = spec.face_cd * PI * (diameter * diameter / 4.);
            for axis in [Vec3::Y, Vec3::new(0., 0.8, 0.6)] {
                let center = Vec3::new(-1., 0.7, 0.3);
                frame.reposition(0, 0, center, axis, Vec3::X);
                let p = frame.moments(0, [0.].into_iter());
                assert_eq!(p.mass, kg);
                let tip = center + axis * (0.5 * f64::from(spec.height));
                assert!((p.center - (tip - axis * depth)).len() < 1e-6, "{part:?}");
                let inertia = p.inertia.body;
                for (direction, moment) in
                    [(axis, roll), (Vec3::X, pitch), (Vec3::X.cross(axis), pitch)]
                {
                    assert!(
                        (inertia.apply(direction) - direction * moment).len() < 2e-5,
                        "{part:?}"
                    );
                }
                // Unit dynamic pressure. The swept blades neither obstruct
                // incoming air nor enlarge the side silhouette.
                for (velocity, area) in [(axis, front), (Vec3::X, side * spec.side_cd)] {
                    let flow = Flow {
                        density: 2.,
                        inverse_sound: 1. / 340.,
                        velocity,
                        omega: Vec3::ZERO,
                        fins: Default::default(),
                    };
                    let f = frame.loads(p, Gear::Missing, flow, None);
                    assert!((f.force + velocity * area).len() < 1e-6, "{part:?}");
                    assert!((f.torque - (center - p.center).cross(f.force)).len() < 1e-8);
                }
            }
        }
    }

    #[test]
    fn propeller_rear_seal_leaves_the_front_inlet_open_after_installation() {
        for part in [Part::WrenProp, Part::WrenProp180] {
            let mut c = Craft::empty();
            c.insert(Part::WrenCabin, 0).unwrap();
            c.insert(part, 0).unwrap();
            c.insert(Part::Fuselage, 2).unwrap();
            let mut report = c.check().at_pressure(1.);
            let nose = report.instances()[0];
            assert!(nose.exposed && nose.flush_face(false));
            assert_eq!(nose.hardware().bottom_width, 1.30);
            let mut frame = Airframe::new(&report);
            let mut stages = report.stages().unwrap();
            let state = frame.properties(&stages);
            let area = PI * 0.65_f64.powi(2);
            let sites = &frame.stacks[0].sites;
            assert_eq!(sites[0].aft, 0.);
            assert_eq!(sites[1].fore, f64::from(sites[1].profile.fore));
            assert!((sites[0].fore - area * part.spec().face_cd).abs() < 1e-6);
            assert!((frame.thrust_axis(0) - Vec3::Y).len() < 1e-10);
            assert!((stages[0].outputs[0] - part.spec().thrust).abs() < 0.1);

            // A failed shaft stops producing thrust. It still carries the
            // same rotor and holds the same seal until physically detached.
            let loss = [100, 0, 0];
            report.routing.apply_damage(0, &loss);
            report.routing.update(0, &mut stages[0]);
            frame.apply_damage(0, &mut stages[0], &loss);
            assert_eq!(frame.thrust_axis(0), Vec3::ZERO);
            let after = frame.properties(&stages);
            assert_eq!((state.center, state.inertia), (after.center, after.inertia));
            assert_eq!(frame.stacks[0].sites[0].aft, 0.);
            let loose = Airframe::fragment(&report.instances()[..1]);
            assert!((loose.stacks[0].sites[0].aft - BASE_DRAG * area).abs() < 1e-6);
        }
    }

    #[test]
    fn sealed_tapers_keep_the_projected_skirt_in_both_directions() {
        let c = Craft::decode("KSP15 0 BaIa[1.25:2.5:1.5:M]Ia[2.5:1.25:1.5:M]Ba").unwrap();
        let a = Airframe::new(&c.check());
        let sites = &a.stacks[0].sites;
        let annulus = PI * (1.25_f64.powi(2) - 0.625_f64.powi(2));
        assert!((sites[1].fore - annulus * Part::Adapter.spec().face_cd).abs() < 1e-10);
        assert!((sites[2].aft - annulus * BASE_DRAG).abs() < 1e-10);
        assert_eq!(sites[1].aft, 0.);
        assert_eq!(sites[2].fore, 0.);
        // Integrate the annulus on either side of the midpoint radius.
        let far = (1.25_f64.powi(2) - 0.9375_f64.powi(2)) * PI / annulus;
        let nose = sites[1].heat_weights(Vec3::Y, sites[1].fore, 1.);
        let tail = sites[2].heat_weights(Vec3::Y * -1., sites[2].aft, 1.);
        assert!((nose[0] * 4. - far).abs() < 1e-12);
        assert!((tail[2] * 4. - far).abs() < 1e-12);
        assert!((nose.iter().sum::<f64>() - 1.).abs() < 1e-12);
        assert!((tail.iter().sum::<f64>() - 1.).abs() < 1e-12);
    }

    #[test]
    fn crossflow_swaps_the_sheltered_side_and_tracks_the_exposed_centroid() {
        let mut craft = Craft::empty();
        craft.insert(Part::TestTank, 0).unwrap();
        craft.insert(Part::TestTank, 1).unwrap();
        let mut pair = craft.check().instances().to_vec();
        pair[1].column = 1;
        pair[1].x = 2.;
        pair[1].depth = 0.;
        let mut a = Airframe::fragment(&pair);
        let face = a.stacks[0].sites[0].side;
        let sample = |frame: &Airframe, velocity| {
            let p = frame.moments(0, [0.; 2].into_iter());
            let mut loads = [Loads::default(); 2];
            let mut watts = [0.; 2];
            let flow = Flow {
                density: 2.,
                inverse_sound: 1. / 340.,
                velocity,
                omega: Vec3::ZERO,
                fins: Default::default(),
            };
            frame.loads(
                p,
                Gear::Stowed,
                flow,
                Some(Readings {
                    entry: None,
                    sites: &mut loads,
                    watts: &mut watts,
                    stalled: &mut 0,
                }),
            );
            (loads, watts)
        };
        for (v, expected) in [
            (Vec3::X, [0., face]),
            (Vec3::X * (-1.), [face, 0.]),
            (Vec3::Z, [face, face]),
        ] {
            let (loads, watts) = sample(&a, v);
            assert_eq!(watts, expected);
            for (w, p) in loads.iter().zip(expected) {
                assert_eq!(w.force, v * (-p));
            }
        }
        assert_eq!(a.stacks[0].unbounded, 0);
        let offset = a.stacks[0].sites[1].center + Vec3::Y;
        a.reposition(0, 1, offset, Vec3::Y, Vec3::X);
        a.refresh_exposure(0);
        assert_eq!(a.stacks[0].unbounded, 0b10);
        let (loads, watts) = sample(&a, Vec3::X);
        assert_eq!(watts, [0.5 * face, face]);
        assert_eq!(loads[0].torque, Vec3::Z * (-0.25 * face));
        // Two half-height shadows meet on the middle line.
        // Removing either one restores exactly half the exposed load.
        let mut lower = pair[1];
        lower.depth = 1.;
        let mut upper = pair[1];
        upper.depth = -1.;
        let trio = Airframe::fragment(&[pair[0], lower, upper]);
        let t = &trio.stacks[0];
        let union = shadow(t, 0, Vec3::X, 1., 0.).unwrap();
        assert_eq!(union.fraction, 1.);
        assert_eq!(union.centroid, Vec3::ZERO);

        // Separation bakes a new mask, removing the former neighbour.
        let solo = Airframe::fragment(&pair[..1]);
        assert_eq!(sample(&solo, Vec3::X).1, [face, 0.]);

        // Compare bounded rejections to the full candidate list across
        // axial, oblique, broadside and reverse flow with angular motion.
        let report = Craft::default().check();
        let fast = Airframe::new(&report);
        let p = fast.properties(&report.stages().unwrap());
        let mut direct = fast.clone();
        direct.stacks[p.stack].unbounded = Slots::all(direct.stacks[p.stack].sites.len());
        for i in 0..360 {
            let angle = (i as f64).to_radians();
            let (s, c) = angle.sin_cos();
            let flow = Flow {
                density: 1.,
                inverse_sound: 1. / 340.,
                velocity: Vec3::new(s, c, 0.4 * s * (3. * angle).cos()) * 404.,
                omega: Vec3::new(0.4, 0.03, 0.06),
                fins: Default::default(),
            };
            let a = fast.loads(p, Gear::Stowed, flow, None);
            let b = direct.loads(p, Gear::Stowed, flow, None);
            assert_eq!((a.force, a.torque), (b.force, b.torque));
        }
    }

    #[test]
    fn t07_small_wake_blockers_can_leave_and_reenter_the_baked_range() {
        let mut craft = Craft::decode("KSP7 0 Ba").unwrap();
        for row in -4..=4 {
            craft.attach(Part::GR1, 0, 0, row * 17, 8).unwrap();
        }
        let report = craft.check();
        let jets: Vec<_> = report
            .instances()
            .iter()
            .copied()
            .filter(|v| v.part == Part::GR1)
            .collect();
        let mut frame = Airframe::fragment(&jets);
        let stack = &frame.stacks[0];
        let [a, b] = [stack.sites[0], stack.sites[64]];
        assert!(stack.sides[0].other_columns.contains(64));
        assert!(!stack.sides[0].nearby.contains(64));
        assert!(stack.sides[0].nearby.len() < jets.len() / 2);
        let cross = a
            .axis
            .cross(if a.axis.x.abs() < 0.7 {
                Vec3::X
            } else {
                Vec3::Y
            })
            .normalized();
        let margin = stack.sides[64].reach_margin();
        for (center, outside) in [
            (b.center + cross * (0.99 * margin), false),
            (b.center + cross * (1.01 * margin), true),
            (a.center + cross * 0.08, true),
            (b.center, false),
        ] {
            frame.reposition(0, 64, center, b.axis, cross);
            let stack = &frame.stacks[0];
            assert_eq!(stack.unbounded.contains(64), outside);
            let mut full = stack.clone();
            full.unbounded = Slots::all(jets.len());
            // Exercise the moved site as both a blocker and a receiver.
            for (i, wind) in [(0, cross), (64, cross * -1.)] {
                for along in [-5., 0., 0.4] {
                    let measure = |s| {
                        shadow(s, i, wind, 1., along).map(|shade| (shade.fraction, shade.centroid))
                    };
                    assert_eq!(measure(stack), measure(&full));
                }
            }
            if (center - a.center).len() < 0.1 {
                assert!(shadow(stack, 0, cross, 1., 0.).is_some());
            }
        }
    }

    #[test]
    fn t07_refresh_matches_a_new_bake_when_a_moving_column_enters_the_wake() {
        let mut craft = Craft::empty();
        for i in 0..2 {
            craft.insert(Part::TestTank, i).unwrap();
        }
        let report = craft.check();
        let thermal = crate::thermal::Thermal::new(
            &report,
            &crate::craft::structure::Structure::new(&craft, &report),
        );
        let mut parts = report.instances().to_vec();
        parts[1].column = 1;
        parts[1].depth = 0.;
        parts[1].x = 20.;
        let mut changed = Airframe::fragment(&parts);
        assert_eq!(changed.stacks[0].sides[0].nearby, 0);
        for (x, depth) in [(2., 0.), (2.25, 1.), (2., 14.), (20., 0.)] {
            parts[1].x = x;
            parts[1].depth = depth;
            let rebuilt = Airframe::fragment(&parts);
            changed.reposition(0, 1, rebuilt.stacks[0].sites[1].center, Vec3::Y, Vec3::X);
            changed.refresh_exposure(0);
            // Returning inside the original allowance reuses the table.
            assert_eq!(changed.stacks[0].unbounded, if x == 20. { 0 } else { 2 });
            for theta in 0..180 {
                let (s, c) = (theta as f64 * std::f64::consts::PI / 90.).sin_cos();
                let flow = Flow {
                    density: 0.025,
                    inverse_sound: 1. / 310.,
                    velocity: Vec3::new(c, s, 0.) * 2200.,
                    omega: Vec3::Z * 4.,
                    fins: Default::default(),
                };
                let sample = |frame: &Airframe| {
                    let p = frame.moments(0, [0.; 2].into_iter());
                    let mut loads = [Loads::default(); 2];
                    let mut watts = [0.; 2];
                    let total = frame.loads(
                        p,
                        Gear::Stowed,
                        flow,
                        Some(Readings {
                            entry: Some(crate::airframe::Entry::new(
                                &thermal,
                                p,
                                flow.density,
                                238.,
                            )),
                            sites: &mut loads,
                            watts: &mut watts,
                            stalled: &mut 0,
                        }),
                    );
                    (
                        total.force,
                        total.torque,
                        loads.map(|l| (l.force, l.torque)),
                        watts,
                    )
                };
                assert_eq!(
                    sample(&changed),
                    sample(&rebuilt),
                    "offset {x}, {depth}, angle {theta}"
                );
            }
        }
    }

    #[test]
    fn t07_near_tangent_requires_cancellation_in_projected_wake_depth() {
        let mut craft = Craft::empty();
        craft.insert(Part::TestTank, 0).unwrap();
        let mut pair = [craft.check().instances()[0]; 2];
        pair[1].column = 1;
        pair[1].x = 1.;
        pair[1].z = -1.;
        let frame = Airframe::fragment(&pair);
        let sides = &frame.stacks[0].sides;
        assert!(near_tangent(sides, Vec3::new(0.1, 1., 0.1).normalized()));
        assert!(near_tangent(
            sides,
            Vec3::new(0.1, 1., 0.1_f64.next_up()).normalized()
        ));
        assert!(!near_tangent(sides, Vec3::new(0.1, 1., 0.099).normalized()));
        assert!(!near_tangent(sides, Vec3::Y));
    }

    #[test]
    fn t07_wake_cone_checks_each_incident_ray_and_both_moving_ends() {
        let mut craft = Craft::empty();
        craft.insert(Part::TestTank, 0).unwrap();
        let tank = craft.check().instances()[0];
        // Stagger the columns across both slot-set representations.
        let mut pruned_hits = 0;
        let mut outside = 0;
        for n in [32, 65, 130] {
            let mut parts = vec![tank; n];
            for (i, part) in parts.iter_mut().enumerate() {
                part.column = i;
                part.x = (i % 7) as f32 * 1.19;
                part.z = (i / 7 % 5) as f32 * 1.07;
                part.depth = (i / 35) as f32 * 1.3;
                part.pose.rotation[0] = (i % 9) as i16 * 3 - 12;
            }
            let mut frame = Airframe::fragment(&parts);
            let original = frame.stacks[0].sites.clone();
            for sign in [-1., 1.] {
                let flow = Vec3::new(sign, 0.18, -0.15);
                frame.prepare_wakes(0, || flow);
                let bytes = bincode::serialize(&frame).unwrap();
                let mut restored: Airframe = bincode::deserialize(&bytes).unwrap();
                assert!(restored.stacks[0].cone.is_none());
                for shift in [0., 0.01499, 0.01501, 4., 0.] {
                    for (i, p) in original.iter().enumerate() {
                        let s = if i % 2 == 0 { 1. } else { -1. };
                        for f in [&mut frame, &mut restored] {
                            f.reposition(
                                0,
                                i,
                                p.center + Vec3::X * (s * shift),
                                p.axis.rotated(Vec3::X, s * 0.00199),
                                p.right,
                            );
                        }
                    }
                    let stack = &frame.stacks[0];
                    let cone = stack.cone.as_ref().unwrap();
                    for (i, p) in stack.sites.iter().enumerate() {
                        let row = &cone.rows[i];
                        if row.wind == Vec3::ZERO {
                            continue;
                        }
                        for k in [-1.1, -0.95, 0., 0.95, 1.1] {
                            let delta = k * WakeCone::SPAN;
                            let ray = row.wind.rotated(p.axis, delta);
                            let cross = ray - p.axis * ray.dot(p.axis);
                            let speed = cross.len();
                            let along = speed * (row.slope + delta);
                            let all = stack.sides[i].other_columns.iter();
                            let exact = integrate(&stack.sites, i, cross, speed, along, all);
                            let hit = shadow(stack, i, cross, speed, along);
                            let read = |s: Shadow| (s.fraction, s.centroid);
                            assert_eq!(hit.map(read), exact.map(read), "{n} {shift} {i} {k}");
                            let cold = shadow(&restored.stacks[0], i, cross, speed, along);
                            assert_eq!(cold.map(read), exact.map(read));
                            if stack.shifted.is_empty() {
                                if let Some(ids) = cone.candidates(i, cross, speed, along) {
                                    pruned_hits += usize::from(
                                        hit.is_some() && ids.len() < stack.sides[i].nearby.len(),
                                    );
                                } else {
                                    outside += 1;
                                }
                            }
                        }
                    }
                    restored.prepare_wakes(0, || flow);
                }
                assert!(restored.stacks[0].cone.is_some());
            }
        }
        assert!(pruned_hits > 0 && outside > 0);
    }

    #[test]
    fn t07_directional_wakes_survive_motion_and_multiple_slot_words() {
        let mut craft = Craft::empty();
        craft.insert(Part::TestTank, 0).unwrap();
        let tank = craft.check().instances()[0];
        // Two tanks lie exactly upwind at opposite axial speeds. Repeat
        // with the three interacting sites in different words of the set.
        for (n, receiver, fore, aft) in [(3, 0, 1, 2), (130, 64, 0, 129)] {
            let mut parts = vec![tank; n];
            for (i, part) in parts.iter_mut().enumerate() {
                part.column = i;
                part.x = 20. * (i + 1) as f32;
            }
            parts[receiver].x = 0.;
            parts[receiver].depth = 6.;
            parts[fore].x = 1.;
            parts[fore].depth = 2.;
            parts[aft].x = 1.;
            parts[aft].depth = 10.;
            let mut frame = Airframe::fragment(&parts);
            let stack = &frame.stacks[0];
            let side = &stack.sides[receiver];
            if n <= 64 {
                assert_eq!(side.shallow, [1 << fore, 1 << aft]);
            }
            let origin = stack.sites[aft].center;
            for dy in [0., 0.0149, 0.0151, 0.61, 8., 0.] {
                frame.reposition(0, aft, origin + Vec3::Y * dy, Vec3::Y, Vec3::X);
                let stack = &frame.stacks[0];
                for i in [receiver, fore, aft] {
                    for sign in [-1., 1.] {
                        for slope in [0.01, 0.25, 0.4, 0.41, 1.] {
                            let v = Vec3::X * slope;
                            let actual = shadow(stack, i, v, slope, sign);
                            let all = stack.sides[i].other_columns.iter();
                            let expected = integrate(&stack.sites, i, v, slope, sign, all);
                            let load = |s: Shadow| (s.fraction, s.centroid);
                            if dy == 0. && i == receiver && slope == 0.25 {
                                assert!(expected.is_some());
                            }
                            assert_eq!(
                                actual.map(load),
                                expected.map(load),
                                "{n} {dy} {i} {sign} {slope}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    #[ignore = "compare 1.5 million moving wakes against every other column"]
    fn t07_directional_wake_survey() {
        let mut craft = Craft::empty();
        craft.insert(Part::TestTank, 0).unwrap();
        let tank = craft.check().instances()[0];
        // Fixed seed and order. Tilt the original fixtures independently
        // so neither the receiving axis nor the wind has a preferred plane.
        let mut seed = 92_853_379_u64;
        let mut unit = || {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 11) as f64 / (1_u64 << 53) as f64
        };
        let (mut total, mut positive, mut wide) = (0, 0, 0);
        for n in [12, 37, 64, 65, 130] {
            for _ in 0..24 {
                let mut parts = vec![tank; n];
                for (i, p) in parts.iter_mut().enumerate() {
                    p.column = i;
                    p.x = (unit() * 15. - 7.5) as f32;
                    p.z = (unit() * 15. - 7.5) as f32;
                    p.depth = (unit() * 16.) as f32;
                    p.pose.rotation = std::array::from_fn(|_| (unit() * 120. - 60.) as i16);
                }
                let mut frame = Airframe::fragment(&parts);
                let original = frame.stacks[0].sites.clone();
                for pass in 0..8 {
                    // Cross the translation and tilt bounds separately,
                    // then move just one in five blockers out of range.
                    for (i, site) in original.iter().enumerate() {
                        let mut axis =
                            || Vec3::new(unit() - 0.5, unit() - 0.5, unit() - 0.5).normalized();
                        let (a, b) = (axis(), axis());
                        let (dx, angle) = match pass {
                            0 | 7 => (0., 0.),
                            1 => (0.01499, 0.001999),
                            2 => (0.01501, 0.001999),
                            3 => (0.01499, 0.002001),
                            4 => (0.01499, 1.4 * unit()),
                            5 => (0.59 * unit(), 0.5 * unit()),
                            _ if i % 5 == 0 => (9. * unit(), 2. * unit()),
                            _ => (0.01 * unit(), 0.001 * unit()),
                        };
                        frame.reposition(
                            0,
                            i,
                            site.center + a * dx,
                            site.axis.rotated(b, angle),
                            site.right.rotated(b, angle),
                        );
                    }
                    let stack = &frame.stacks[0];
                    for (i, site) in stack.sites.iter().enumerate() {
                        let slopes = [
                            0.0001,
                            0.03,
                            0.11,
                            0.4_f64.next_down().next_down(),
                            0.4,
                            0.4_f64.next_up().next_up(),
                            0.69,
                            1.,
                            3.,
                            30.,
                            unit() * 0.42,
                            unit() * 0.42,
                            unit() * 0.42,
                        ];
                        for slope in slopes {
                            let a = Vec3::new(unit() - 0.5, unit() - 0.5, unit() - 0.5);
                            let v = site.axis.cross(a).normalized() * slope;
                            for along in [1., -1.] {
                                let read = |s: Shadow| (s.fraction, s.centroid);
                                let all = stack.sides[i].other_columns.iter();
                                let exact = integrate(&stack.sites, i, v, v.len(), along, all);
                                let actual = shadow(stack, i, v, v.len(), along);
                                total += 1;
                                positive += usize::from(exact.is_some());
                                wide += usize::from(n > 64);
                                assert_eq!(
                                    actual.map(read),
                                    exact.map(read),
                                    "n={n} pass={pass} i={i} slope={slope} along={along}"
                                );
                            }
                        }
                    }
                }
            }
        }
        eprintln!("{total} samples, {positive} nonzero, {wide} on frames over 64 parts");
        assert!(positive > 500_000);
    }

    #[test]
    fn t07_wake_masks_match_all_columns_at_the_angle_limit() {
        use crate::airframe::vector;
        let craft = Craft::decode(include_str!("../benchmarks/air/panel-stress.craft")).unwrap();
        let report = craft.check();
        let parts = report.instances();
        assert_eq!(parts.len(), 64);
        let mut frame = Airframe::fragment(parts);
        assert!(
            frame.stacks[0]
                .sides
                .iter()
                .any(|s| s.nearby.len() > s.shallow[1].count_ones() as usize)
        );
        // Exercise the high bit, both sides of the motion cutoff, full
        // dynamic search and a return to the cached geometry.
        let pose = parts[63].transform();
        for shift in [0., 0.0149, 0.0151, 0.8, 0.] {
            frame.reposition(
                0,
                63,
                vector(pose.center()) + Vec3::X * shift,
                vector(pose.direction([0., 1., 0.])),
                vector(pose.direction([1., 0., 0.])),
            );
            let s = &frame.stacks[0];
            assert_eq!(s.shifted.contains(63), shift > Side::SHIFT);
            let mut full = s.clone();
            full.unbounded = Slots::all(parts.len());
            for i in 0..parts.len() {
                for (dx, dz) in [(1., 0.), (0., -1.), (-0.8, 0.6), (0.6, 0.8)] {
                    for angle in [0.01, 0.139999, 0.14, 0.140001, 0.399999, 0.4, 0.400001, 1.] {
                        let v = Vec3::new(dx, 0., dz) * angle;
                        for along in [-1., 1.] {
                            let measure = |stack| {
                                shadow(stack, i, v, v.len(), along)
                                    .map(|value| (value.fraction, value.centroid))
                            };
                            assert_eq!(
                                measure(s),
                                measure(&full),
                                "i={i} shift={shift} angle={angle}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn t07_flexed_stack_matches_rebuild_and_unculled_forces() {
        use crate::airframe::{Entry, vector};
        let report = Craft::default().check();
        let launch = report.groups.last().unwrap();
        let original = &launch.instances;
        let mut changed = Airframe::fragment(original);
        let tail = changed.stacks[0].panels[0].site;
        let side = original.iter().position(|p| p.column != 0).unwrap();
        // Small flex, motion beyond both table bounds, then recovery.
        for (tilt, shift) in [(1, 0.008), (-4, -0.64), (0, 0.)] {
            let mut parts = original.clone();
            parts[tail].pose.rotation = [tilt, 3 * tilt, -tilt];
            parts[side].x += shift;
            parts[0].z += 0.0002 * f32::from(tilt);
            for i in [0, side, tail] {
                let pose = parts[i].transform();
                changed.reposition(
                    0,
                    i,
                    vector(pose.center()),
                    vector(pose.direction([0., 1., 0.])),
                    vector(pose.direction([1., 0., 0.])),
                );
            }
            changed.refresh_exposure(0);
            assert_eq!(
                changed.stacks[0].unbounded,
                if tilt == -4 { 1 << side } else { 0 }
            );
            assert_eq!(
                changed.stacks[0].shifted,
                match tilt {
                    1 => 1 << tail,
                    -4 => (1 << side) | (1 << tail),
                    _ => 0,
                }
            );
            let rebuilt = Airframe::fragment(&parts);
            let mut direct = rebuilt.clone();
            direct.stacks[0].unbounded = Slots::all(parts.len());
            for mach in [0.3, 0.8, 1., 1.2, 2., 5.] {
                for deg in (-20..=20).step_by(2) {
                    let (s, c) = (deg as f64).to_radians().sin_cos();
                    let flow = Flow {
                        density: 0.025,
                        inverse_sound: 1. / 310.,
                        velocity: Vec3::new(0.8 * s, c, -0.6 * s) * (mach * 310.),
                        omega: Vec3::new(0.3, 0.5, 0.7),
                        fins: Vec3::new(0.75, 0.45, -0.25).into(),
                    };
                    for gear in [Gear::Stowed, Gear::Deployed] {
                        let sample = |frame: &Airframe| {
                            let p = frame.moments(0, launch.stage.loads.iter().copied());
                            let mut sites = vec![Loads::default(); parts.len()];
                            let mut watts = vec![0.; parts.len()];
                            let mut stalled = 0;
                            let w = frame.loads(
                                p,
                                gear,
                                flow,
                                Some(Readings {
                                    entry: Some(Entry::cold(flow.density, 238.)),
                                    sites: &mut sites,
                                    watts: &mut watts,
                                    stalled: &mut stalled,
                                }),
                            );
                            (
                                w.force,
                                w.torque,
                                sites
                                    .into_iter()
                                    .map(|l| (l.force, l.torque))
                                    .collect::<Vec<_>>(),
                                watts,
                                stalled,
                            )
                        };
                        let expected = sample(&direct);
                        for (path, frame) in [("rebuilt", &rebuilt), ("flexed", &changed)] {
                            let observed = sample(frame);
                            assert!(
                                observed == expected,
                                "{path}, tilt {tilt} Mach {mach} incidence {deg} gear {gear:?}, force error {} N, moment error {} Nm",
                                (observed.0 - expected.0).len(),
                                (observed.1 - expected.1).len()
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn t07_near_tangent_shoulder_areas_share_the_same_chord() {
        let a = Face::new(0, 1., BASE_DRAG);
        let b = Face::new(1, 1., BASE_DRAG);
        // For a tiny half-chord h on a unit disk the segment area is
        // 2h³/3 + O(h⁵). Here h = 2⁻¹⁶ to within one part in 10¹⁰.
        let h = 1. / 65536.;
        let (left, right) = segments(a, b, 2. - h * h);
        let expected = (2. / 3.) * h * h * h;
        for area in [left, right] {
            assert!((area - expected).abs() < 5e-6 * expected);
        }
        assert_eq!(segments(a, b, 2.), (0., 0.));
    }

    #[test]
    fn t07_shoulder_area_center_and_heat_follow_the_current_seam() {
        let mut craft = Craft::empty();
        for i in 0..2 {
            craft.insert(Part::TestTank, i).unwrap();
        }
        let report = craft.check();
        let stages = report.stages().unwrap();
        let mut a = Airframe::new(&report);
        let original = a.stacks[0].sites[1].center;
        let mut loads = [Loads::default(); 2];
        let mut watts = [0.; 2];
        let cd = Part::TestTank.spec().face_cd;
        // Unit disks at one radius of lateral separation have an
        // overlap lens with two 120-degree sectors, centered midway.
        let lens = 2. * PI / 3. - 3_f64.sqrt() / 2.;
        for (x, y, blocked) in [
            (0., 0., PI),
            (1., 0., lens),
            (2., 0., 0.),
            (0., -1., 0.),
            (0., 0., PI),
        ] {
            a.reposition(0, 1, original + Vec3::new(x, y, 0.), Vec3::Y, Vec3::X);
            a.refresh_exposure(0);
            let p = a.properties(&stages);
            for forward in [true, false] {
                let (slot, sign, k) = if forward {
                    (1, 1., cd)
                } else {
                    (0, -1., BASE_DRAG)
                };
                let flow = Flow {
                    density: 2.,
                    inverse_sound: 1. / 340.,
                    velocity: Vec3::Y * sign,
                    omega: Vec3::ZERO,
                    fins: Default::default(),
                };
                loads.fill(Loads::default());
                watts.fill(0.);
                let w = a.loads(
                    p,
                    Gear::Stowed,
                    flow,
                    Some(Readings {
                        entry: None,
                        sites: &mut loads,
                        watts: &mut watts,
                        stalled: &mut 0,
                    }),
                );
                let expected = (PI - blocked) * k;
                assert!((loads[slot].force.y + sign * expected).abs() < 1e-10);
                assert!((watts[slot] - expected).abs() < 1e-10);
                assert!((loads[slot].torque.z + 0.5 * blocked * x * k).abs() < 1e-10);
                // The union of two equal disks is symmetric about the
                // stack center even when the individual loads are not.
                assert!(
                    w.torque.len() < 1e-10
                        && (w.force.y.abs() - k * (2. * PI - blocked)).abs() < 1e-10
                );
            }
        }
    }
}
