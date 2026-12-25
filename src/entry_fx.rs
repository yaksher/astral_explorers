//! View the posed hull head-on along the relative wind. Its nearest
//! surfaces emit reentry light. Only condensation uses a single cone.
use super::*;
use astral_explorers::flight::{AirData, EntryHeating, PartPose};
use astral_explorers::render::MAX_PLASMA;

#[derive(Default)]
pub(super) struct Entry {
    pub(super) plasma: Vec<Effect>,
    projected: Vec<[f32; 3]>,
    depth: Vec<f32>,
}

fn smooth(a: f64, b: f64, x: f64) -> f64 {
    let u = ((x - a) / (b - a)).clamp(0., 1.);
    u * u * (3. - 2. * u)
}

// Optical calibration only. Gas must be hot enough to radiate and
// receive appreciable aerodynamic power, even at extreme entry speeds.
fn shock_light(heat: EntryHeating) -> f64 {
    smooth(1150., 3500., heat.recovery_kelvin) * -(-heat.shock_flux / 900_000.).exp_m1()
}

fn wake(heat: EntryHeating, point: Vec3, axis: Vec3, time: f64, seed: u32) -> Option<Effect> {
    let shock = shock_light(heat);
    let area = std::f64::consts::PI * heat.radius.powi(2);
    // Vapor column density scales with the mass shed per unit area.
    // Pure shock heating leaves a short, translucent wake without grit.
    let vapor = -(-heat.ablation_rate / (2. * area)).exp_m1();
    if shock.max(vapor) < 0.008 {
        return None;
    }
    let length = (heat.velocity.len() * (0.012 * shock + 0.43 * vapor)).min(4200.);
    Some(Effect {
        center: packed(point),
        direction: packed(axis * -length),
        normal: [vapor as f32, 0., 0.],
        scale: heat.radius as f32,
        air: shock as f32,
        age: time.rem_euclid(128.) as f32,
        kind: Effect::ENTRY_WAKE,
        seed,
    })
}

fn condensation(air: AirData, body: Body) -> Option<(u32, f32)> {
    let cloud = smooth(0.79, 0.985, air.mach)
        * (1. - smooth(1.04, 1.28, air.mach))
        * smooth(2500., 24_000., air.pressure);
    (body == Body::Earth && cloud > 0.012).then_some((Effect::VAPOR, cloud as f32))
}

fn packed(p: Vec3) -> [f32; 3] {
    [p.x as f32, p.y as f32, p.z as f32]
}

/// Support of each end disc along the stream and two transverse axes.
/// Keep flex in vehicle space and subtract the mass centre before turning
/// the offsets into the camera's east/up/south frame.
fn vapor_bounds(parts: &[Instance], poses: &[PartPose], axes: [Vec3; 3]) -> [[f64; 2]; 3] {
    let mut extent = [[f64::INFINITY, f64::NEG_INFINITY]; 3];
    for (i, p) in parts.iter().enumerate() {
        let flex = poses.get(i).copied().unwrap_or(PartPose::IDENTITY);
        let part = p.transform();
        let center = flex.point(vector(part.center()));
        let up = flex.direction(vector(part.direction([0., 1., 0.])));
        let hardware = p.hardware();
        let height = f64::from(p.height());
        for (axis, range) in axes.into_iter().zip(&mut extent) {
            let c = center.dot(axis);
            let u = up.dot(axis).clamp(-1., 1.);
            let radial = (1. - u * u).sqrt();
            if let Some(wing) = p.wing {
                let right = flex.direction(vector(part.direction([1., 0., 0.])));
                let out = right.cross(up);
                let reach = 0.5
                    * (right.dot(axis).abs() * wing.width()
                        + out.dot(axis).abs() * wing.span()
                        + u.abs() * (wing.root().max(wing.tip()) + 2. * wing.sweep_offset().abs()));
                range[0] = range[0].min(c - reach);
                range[1] = range[1].max(c + reach);
            } else {
                for (end, diameter) in [(0.5, hardware.top_width), (-0.5, hardware.bottom_width)] {
                    let z = c + end * height * u;
                    let r = 0.5 * f64::from(diameter) * radial;
                    range[0] = range[0].min(z - r);
                    range[1] = range[1].max(z + r);
                }
            }
        }
    }
    extent
}

impl Entry {
    pub(super) fn draw(
        &mut self,
        out: &mut Vec<Effect>,
        model: &Model,
        cam: &Camera,
        f: &Flight,
        (w, h): (f32, f32),
    ) {
        self.plasma.clear();
        let up = f.up();
        let east = f.east();
        let south = east.cross(up);
        let local = |v: Vec3| Vec3::new(v.dot(east), v.dot(up), v.dot(south));
        for (i, d) in f.debris().iter().enumerate() {
            if out.len() == MAX_EFFECTS {
                break;
            }
            if d.body != f.body {
                continue;
            }
            let Some(heat) = d.entry_heating() else {
                continue;
            };
            let point = local(d.pos - f.pos) - cam.eye;
            let axis = local(heat.velocity.normalized());
            let seed = (i as u32 + 1).wrapping_mul(0x85eb_ca6b);
            if let Some(effect) = wake(heat, point, axis, d.time, seed) {
                let half = vector(effect.direction) * 0.5;
                // The plume flares to 51 radii. Individual streaks can
                // reach 64 radii behind the source even with a short trail.
                if cam.visible(point + half, half.len() + 66. * heat.radius, w, h) {
                    out.push(effect);
                }
            }
        }
        // Match the order of the visible hulls retained by Model::flight.
        let peers = f
            .ships()
            .skip(1)
            .filter(|ship| {
                !ship.pressure_loss() && !f.suit().is_some_and(|s| std::ptr::eq(*ship, s))
            })
            .enumerate()
            .map(|(i, ship)| (Some(i), ship));
        for (peer, ship) in std::iter::once((None, f)).chain(peers) {
            if ship.status != Status::Flying {
                continue;
            }
            // A resolved ship distributes this same shock light over
            // the exposed silhouette instead of one compact emitter.
            let plasma = ship.entry_heating().map(shock_light).filter(|&v| v > 0.012);
            let Some((kind, intensity)) = plasma
                .map(|v| (Effect::PLASMA, v as f32))
                .or_else(|| ship.air_data().and_then(|air| condensation(air, ship.body)))
            else {
                continue;
            };
            let nose = ship.direction();
            let right = ship.right();
            let back = right.cross(nose);
            let to_world = |v: Vec3| right * v.x + nose * v.y + back * v.z;
            let travel = ship.surface_velocity().normalized();
            let n = Vec3::new(travel.dot(right), travel.dot(nose), travel.dot(back));
            let across = if n.y.abs() < 0.94 { Vec3::Y } else { Vec3::X };
            let major = (across - n * across.dot(n)).normalized();
            let minor = n.cross(major);
            if kind == Effect::PLASMA {
                if let Some(hull) = model.posed_hull(peer, f.fin_angles()) {
                    let axes = [major, minor, n];
                    let (offset, half) = ship.model_frame();
                    let eye = local(ship.pos - f.pos) - cam.eye;
                    if !cam.visible(eye, 9. * half.len(), w, h) {
                        continue;
                    }
                    let tip = eye + local(offset);
                    self.front(
                        &hull,
                        axes,
                        WindPlane {
                            tip,
                            axes: axes.map(|a| local(to_world(a))),
                            age: ship.time.rem_euclid(256.) as f32,
                            intensity,
                        },
                    );
                }
                continue;
            }
            if out.len() + 6 > MAX_EFFECTS {
                continue;
            }
            let [z, a, b] = vapor_bounds(
                &ship.display_group().instances,
                ship.part_poses(),
                [n, major, minor],
            );
            let range = |[lo, hi]: [f64; 2]| 0.5 * (hi - lo);
            let mid = |[lo, hi]: [f64; 2]| 0.5 * (hi + lo);
            let ry = range(b).max(0.1);
            let rx = range(a).max(0.1);
            let lead = z[1] - 0.64 * range(z);
            let center = n * lead + major * mid(a) + minor * mid(b) - ship.center_and_spin().0;
            let point = local((ship.pos - f.pos) + to_world(center)) - cam.eye;
            let normal = local(travel);
            let size = (rx * ry).sqrt();
            if !cam.visible(point - normal * (3. * size), 6. * size + rx.max(ry), w, h) {
                continue;
            }
            for seed in 0..6 {
                out.push(Effect {
                    center: packed(point),
                    direction: packed(local(to_world(major)) * rx),
                    normal: packed(normal),
                    age: ship.time.rem_euclid(256.) as f32,
                    scale: ry as f32,
                    air: intensity,
                    kind,
                    seed,
                });
            }
        }
    }

    fn front(&mut self, hull: &PosedHull, axes: [Vec3; 3], plane: WindPlane) {
        let budget = (MAX_PLASMA - self.plasma.len()).min(56 * 56);
        if budget < 64 || hull.indices.is_empty() {
            return;
        }
        // Project each indexed vertex once. Unindexed hinges, hidden skins
        // and the launch platform must not affect even the grid spacing.
        let first = *hull.indices.iter().min().unwrap() as usize;
        let last = *hull.indices.iter().max().unwrap() as usize;
        self.projected.clear();
        self.projected.resize(last + 1 - first, [f32::NAN; 3]);
        let mut lo = [f32::INFINITY; 2];
        let mut hi = [f32::NEG_INFINITY; 2];
        for &id in hull.indices {
            let slot = &mut self.projected[id as usize - first];
            if slot[0].is_nan() && hull.vertices[id as usize].part & 0x4000_0000 == 0 {
                let point = hull.point(id);
                *slot = axes.map(|a| point.dot(a) as f32);
                for k in 0..2 {
                    lo[k] = lo[k].min(slot[k]);
                    hi[k] = hi[k].max(slot[k]);
                }
            }
        }
        // A long rocket broadside needs many more samples along its axis
        // than across. Fit the entire silhouette even at a reduced budget.
        let [w, h] = [0, 1].map(|k| hi[k] - lo[k]);
        if w <= 0. || h <= 0. {
            return;
        }
        let cols = ((budget as f32 * w / h).sqrt() as usize).clamp(1, 128.min(budget));
        let rows = (budget / cols).min(128);
        let pitch = (w / cols as f32).max(h / rows as f32);
        // Two sub-samples per axis pick up thin leading edges. Record
        // the furthest upstream intersection, even across separate parts.
        let origin = [0, 1].map(|k| (lo[k] + hi[k] - pitch * [cols, rows][k] as f32) * 0.5);
        let scale = 2. / pitch;
        for [x, y, _] in &mut self.projected {
            *x = (*x - origin[0]) * scale;
            *y = (*y - origin[1]) * scale;
        }
        let stride = cols + 4; // empty border for edge queries
        self.depth.clear();
        self.depth.resize(stride * (rows + 4), f32::NEG_INFINITY);
        for triangle in hull.indices.as_chunks::<3>().0 {
            let points = triangle.map(|i| self.projected[i as usize - first]);
            if points[0][0].is_finite() {
                raster(&mut self.depth, [cols, rows], points);
            }
        }
        for y in 0..rows {
            for x in 0..cols {
                let i = (y + 2) * stride + x + 2;
                let z = self.depth[i];
                if !z.is_finite() {
                    continue;
                }
                let (inset, wake) = profile(&self.depth, i, stride, pitch, plane.axes);
                let [u, v, n] = plane.axes;
                let dx = origin[0] + pitch * (x as f32 + 0.5);
                let dy = origin[1] + pitch * (y as f32 + 0.5);
                let stand = pitch * (1.05 + (0.22 + 0.085 * plane.intensity) * inset as f32);
                let center = plane.tip + u * dx.into() + v * dy.into() + n * (z + stand).into();
                self.plasma.push(Effect {
                    center: packed(center),
                    normal: packed(n),
                    direction: packed(wake),
                    age: plane.age,
                    air: plane.intensity,
                    scale: pitch,
                    kind: Effect::PLASMA,
                    seed: ((y as u32) << 16) | x as u32,
                });
            }
        }
    }
}

struct WindPlane {
    tip: Vec3,
    axes: [Vec3; 3],
    age: f32,
    intensity: f32,
}

// Use the local distance to an edge for bow stand-off. Stop at depth
// discontinuities as well as holes. Only the upstream side sheds a wake.
fn profile(
    depth: &[f32],
    i: usize,
    stride: usize,
    pitch: f32,
    [u, v, n]: [Vec3; 3],
) -> (usize, Vec3) {
    let mut inset = usize::MAX;
    let mut width = usize::MAX;
    let mut rim = false;
    for step in [1, stride as isize] {
        let mut span = 1;
        for delta in [-step, step] {
            let mut j = i;
            let mut run = 0;
            loop {
                let next = j.wrapping_add_signed(delta);
                let drop = depth[j] - depth[next];
                if drop.abs() > 4. * pitch {
                    rim |= run == 0 && drop > 0.;
                    break;
                }
                run += 1;
                j = next;
            }
            inset = inset.min(run);
            span += run;
        }
        width = width.min(span);
    }
    if !rim {
        return (inset, Vec3::ZERO);
    }
    // Average the outward direction over a small neighbourhood so that
    // adjacent streams spread smoothly around a curved lip.
    let mut edge = Vec3::ZERO;
    for dy in -2..=2 {
        for dx in -2..=2 {
            let k = i.wrapping_add_signed(dy * stride as isize + dx);
            if depth[i] - depth[k] > 4. * pitch {
                edge = edge + u * dx as f64 + v * dy as f64;
            }
        }
    }
    let length = f64::from(pitch) * (width.max(8) as f64 * 3.5);
    (inset, (edge.normalized() * 0.14 - n) * length)
}

fn raster(
    depth: &mut [f32],
    [cols, rows]: [usize; 2],
    [[ax, ay, az], [bx, by, bz], [cx, cy, cz]]: [[f32; 3]; 3],
) {
    let det = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
    if det.abs() < 1e-7 {
        return;
    }
    let span = |a: f32, b: f32, c: f32, side: usize| {
        (a.min(b).min(c) + 0.5) as usize..((a.max(b).max(c) + 0.5) as usize).min(2 * side)
    };
    let xs = span(ax, bx, cx, cols);
    let inv = det.recip();
    for y in span(ay, by, cy, rows) {
        let dy = y as f32 + 0.5 - ay;
        for x in xs.clone() {
            let dx = x as f32 + 0.5 - ax;
            let b = (dx * (cy - ay) - dy * (cx - ax)) * inv;
            let c = (dy * (bx - ax) - dx * (by - ay)) * inv;
            if b.min(c) >= -1e-5 && b + c <= 1.00001 {
                let index = (2 + y / 2) * (cols + 4) + 2 + x / 2;
                depth[index] = depth[index].max(az + b * (bz - az) + c * (cz - az));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shock_and_ablation_control_distinct_parts_of_the_wake() {
        let mut heat = EntryHeating {
            velocity: Vec3::X * 6000.,
            radius: 1.,
            shock_flux: 0.,
            recovery_kelvin: 9000.,
            ablation_rate: 0.,
        };
        let packet = |h| wake(h, Vec3::ZERO, Vec3::X, 1., 2);
        assert!(packet(heat).is_none());
        heat.shock_flux = 5e6;
        let gas = packet(heat).unwrap();
        assert!(gas.air > 0.9);
        assert_eq!(gas.normal[0], 0.);
        heat.ablation_rate = 2.;
        let thin = packet(heat).unwrap();
        heat.ablation_rate = 20.;
        let heavy = packet(heat).unwrap();
        assert_eq!(gas.air, heavy.air);
        assert!(thin.normal[0] > 0. && thin.normal[0] < heavy.normal[0]);
        assert!(heavy.direction[0] < thin.direction[0] && thin.direction[0] < gas.direction[0]);
        heat.ablation_rate = 0.;
        heat.recovery_kelvin = 700.;
        assert!(packet(heat).is_none());
    }

    #[test]
    fn plasma_resolves_gaps_shielding_and_independent_member_motion() {
        // Two staggered plates and a third directly behind the left one.
        // Deck and facility triangles cover the gap in the same index stream.
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        for (x, z, slot, part) in [
            (-2., 3., 0, 0),
            (2., 0., 1, 0),
            (-2., -2., 2, 0),
            (0., 8., 0, 1 << 30),
            (0., 9., 1, 0x4000_0003),
        ] {
            let base = vertices.len() as u32;
            for [dx, y] in [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]] {
                vertices.push(Vertex {
                    pos: [x + dx, y, z],
                    normal: [0., 0., 1.],
                    slot,
                    part,
                    logical: slot,
                    color: 0,
                });
            }
            indices.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
        }
        let mut entry = Entry::default();
        let axes = [Vec3::X, Vec3::Y, Vec3::Z];
        let mut sample = |indices: &[u32], flex: &[[f32; 8]], intensity| {
            entry.plasma.clear();
            let hull = PosedHull {
                vertices: &vertices,
                indices,
                flex,
                fins: [0.; 4],
            };
            entry.front(
                &hull,
                axes,
                WindPlane {
                    tip: Vec3::ZERO,
                    axes,
                    age: 0.,
                    intensity,
                },
            );
            entry.plasma.clone()
        };
        let lit = sample(&indices, &[], 1.);
        assert_eq!(lit, sample(&indices[..12], &[], 1.));
        // Stronger heating bows the front farther upstream over the
        // broad faces without moving its roots at the exposed edges.
        let faint = sample(&indices, &[], 0.1);
        assert_eq!(faint.len(), lit.len());
        let mut offset = 0_f32;
        for (hot, cool) in lit.iter().zip(&faint) {
            let dz = hot.center[2] - cool.center[2];
            assert!(dz >= 0.);
            if hot.direction != [0.; 3] {
                assert_eq!(dz, 0.);
            }
            offset = offset.max(dz);
        }
        assert!(offset > 0.04);
        assert!(lit.iter().any(|p| p.center[0] < -2.));
        assert!(lit.iter().any(|p| p.center[0] > 2.));
        for p in lit {
            let [x, _, z] = p.center;
            assert!(x.abs() > 0.95);
            let face = if x < 0. { 3. } else { 0. };
            assert!((0.0..0.4).contains(&(z - face)));
        }
        // Moving the foremost plate aside uncovers the third plate.
        let mut flex = [PartPose::IDENTITY.packed(); 4];
        flex[1][4] = 2.;
        let moved = sample(&indices, &flex, 1.);
        assert!(
            moved
                .iter()
                .any(|p| p.center[0] < -1. && p.center[2] < -1.5)
        );
        assert!(
            moved
                .iter()
                .any(|p| p.center[0].abs() < 0.5 && p.center[2] > 3.)
        );
        assert!(moved.iter().all(|p| p.direction[2] <= 0.));
    }
}
