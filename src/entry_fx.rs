//! View the posed hull head-on along the relative wind. Its nearest
//! surfaces emit reentry light and their exposed edges shed condensation.
use super::*;
use astral_explorers::flight::{AirData, EntryHeating};
use astral_explorers::render::MAX_SURFACE_SAMPLES;

#[derive(Default)]
pub(super) struct Entry {
    pub(super) samples: Vec<Effect>,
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

fn vapor_column(heat: EntryHeating) -> f64 {
    let area = std::f64::consts::PI * heat.radius.powi(2);
    // Vapor column density scales with the mass shed per unit area.
    // Pure shock heating leaves a short, translucent wake without grit.
    -(-heat.ablation_rate / (2. * area)).exp_m1()
}

fn wake(
    heat: EntryHeating,
    vapor: f64,
    point: Vec3,
    axis: Vec3,
    time: f64,
    seed: u32,
) -> Option<Effect> {
    let shock = shock_light(heat);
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

/// Return the leading direction in the posed hull's frame, before the
/// draw transform scales the mesh. Magnitude controls skin incandescence.
pub(in crate::spatial) fn debris(
    wakes: &mut Vec<Effect>,
    d: &Debris,
    i: usize,
    point: Vec3,
    local: impl Fn(Vec3) -> Vec3,
    cam: &Camera,
    (w, h): (f32, f32),
) -> [f32; 3] {
    let Some(heat) = d.entry_heating() else {
        return [0.; 3];
    };
    let windward = heat.velocity.normalized();
    let seed = (i as u32 + 1).wrapping_mul(0x85eb_ca6b);
    let vapor = vapor_column(heat);
    if wakes.len() < MAX_EFFECTS
        && let Some(effect) = wake(heat, vapor, point, local(windward), d.time, seed)
    {
        let half = vector(effect.direction) * 0.5;
        // Streaks can reach 64 radii even with a short trail.
        if cam.visible(point + half, half.len() + 66. * heat.radius, w, h) {
            wakes.push(effect);
        }
    }
    // Lift the first traces of ablation out of the dark. Gas heating
    // alone can light the shock without turning on surface emission.
    let strength = vapor.sqrt();
    d.basis().map(|axis| (windward.dot(axis) * strength) as f32)
}

fn condensation(air: AirData, body: Body) -> Option<(Flow, f32)> {
    let cloud = smooth(0.79, 0.985, air.mach)
        * (1. - smooth(1.06, 1.54, air.mach))
        * smooth(2500., 24_000., air.pressure);
    (body == Body::Earth && cloud > 0.012).then_some((Flow::Vapor { mach: air.mach }, cloud as f32))
}

fn packed(p: Vec3) -> [f32; 3] {
    [p.x as f32, p.y as f32, p.z as f32]
}

#[derive(Clone, Copy)]
enum Flow {
    Plasma,
    Vapor { mach: f64 },
}

fn wind_axes(n: Vec3) -> [Vec3; 3] {
    let across = if n.y.abs() < 0.94 { Vec3::Y } else { Vec3::X };
    let major = (across - n * across.dot(n)).normalized();
    [major, n.cross(major), n]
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
        self.samples.clear();
        let up = f.up();
        let east = f.east();
        let south = east.cross(up);
        let local = |v: Vec3| Vec3::new(v.dot(east), v.dot(up), v.dot(south));
        // The skinned pilot has no rigid hull in render_companions.
        // Use the suit's own committed shock flux and relative wind.
        if out.len() < MAX_EFFECTS
            && !f.eva_lost()
            && let Some(suit) = f.suit()
            && let Some(heat) = suit.entry_heating()
            && let Some(trail) = wake(
                heat,
                0.,
                local(suit.pos - f.pos) - cam.eye,
                local(heat.velocity.normalized()),
                suit.time,
                0,
            )
        {
            out.push(trail);
        }
        let remaining = MAX_EFFECTS.saturating_sub(out.len());
        out.extend(model.entry_wakes.iter().take(remaining).copied());
        // Match the order of the visible hulls retained by Model::flight.
        let peers = f
            .render_companions()
            .enumerate()
            .map(|(i, ship)| (Some(i), ship));
        for (peer, ship) in std::iter::once((None, f)).chain(peers) {
            if ship.status != Status::Flying {
                continue;
            }
            // A resolved ship distributes this same shock light over
            // the exposed silhouette instead of one compact emitter.
            let plasma = ship.entry_heating().map(shock_light).filter(|&v| v > 0.012);
            let Some((flow, intensity)) = plasma
                .map(|v| (Flow::Plasma, v as f32))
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
            if let Some(hull) = model.posed_hull(peer, f.fin_angles()) {
                let axes = wind_axes(n);
                let (offset, half) = ship.model_frame();
                let eye = local(ship.pos - f.pos) - cam.eye;
                if !cam.visible(eye, 9. * half.len(), w, h) {
                    continue;
                }
                let tip = eye + local(offset);
                self.front(
                    &hull,
                    &ship.display_group().instances,
                    axes,
                    WindPlane {
                        flow,
                        tip,
                        axes: axes.map(|a| local(to_world(a))),
                        age: ship.time.rem_euclid(256.) as f32,
                        intensity,
                    },
                );
            }
        }
        // A spent stage can be many diameters long. Project its actual
        // leading faces, using the same pose and flex range as the draw.
        // Reserve the first samples for the pilot and other live craft.
        for (d, cached) in f.debris().iter().zip(&model.debris) {
            if MAX_SURFACE_SAMPLES - self.samples.len() < 64 {
                break;
            }
            if d.body != f.body || d.natural() {
                continue;
            }
            let Some(draw) = cached.draw.and_then(|i| model.draws.get(i)) else {
                continue;
            };
            let Some(heat) = d.entry_heating() else {
                continue;
            };
            let intensity = shock_light(heat);
            if intensity <= 0.012 {
                continue;
            }
            let Some(hull) = model.drawn_hull(Some(draw), [0.; 4]) else {
                continue;
            };
            let travel = heat.velocity.normalized();
            let [x, y, z] = d.basis();
            let axes = wind_axes(Vec3::new(travel.dot(x), travel.dot(y), travel.dot(z)));
            let [px, py, pz, ..] = draw.pose;
            self.front(
                &hull,
                &[],
                axes,
                WindPlane {
                    flow: Flow::Plasma,
                    tip: vector([px, py, pz]),
                    axes: axes.map(|v| local(x * v.x + y * v.y + z * v.z)),
                    age: d.time.rem_euclid(256.) as f32,
                    intensity: intensity as f32,
                },
            );
        }
    }

    // A steep continuous slope (e.g. Spear's nose) can cross the depth
    // threshold at every pixel. Only shed vapor from a distinct shoulder.
    fn vapor_span(&self, i: usize, stride: usize, pitch: f32, step: [f64; 2]) -> f64 {
        let depth = |j: i32| {
            let [a, b] = step.map(|q| (q * f64::from(j)).round() as isize);
            self.depth[i.wrapping_add_signed(a + b * stride as isize)]
        };
        let (near, far) = (depth(-1), depth(-2));
        let drop = self.depth[i] - near;
        if far.is_finite() && near - far > 0.5 * drop.max(4. * pitch) {
            return 0.;
        }
        // A small fitting must not borrow the full width of the fuselage
        // behind it. Stop at the first gap or jump in either direction.
        let mut previous = self.depth[i];
        let mut chord = 1;
        for j in 1..16 {
            let next = depth(j);
            if (next - previous).abs() > 4. * pitch {
                break;
            }
            previous = next;
            chord += 1;
        }
        if chord == 1 {
            return 0.;
        }
        f64::from(pitch) * (8. + 0.8 * f64::from(chord))
    }

    fn front(&mut self, hull: &PosedHull, parts: &[Instance], axes: [Vec3; 3], plane: WindPlane) {
        let budget = (MAX_SURFACE_SAMPLES - self.samples.len()).min(56 * 56);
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
        let mut leading = f32::NEG_INFINITY;
        for &id in hull.indices {
            let slot = &mut self.projected[id as usize - first];
            if slot[0].is_nan() && hull.vertices[id as usize].part & 0x4000_0000 == 0 {
                let point = hull.point(id);
                *slot = axes.map(|a| point.dot(a) as f32);
                leading = leading.max(slot[2]);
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
                let (inset, edge, width) = profile(&self.depth, i, stride, pitch, plane.axes);
                let [u, v, n] = plane.axes;
                let dx = origin[0] + pitch * (x as f32 + 0.5);
                let dy = origin[1] + pitch * (y as f32 + 0.5);
                let (kind, stand, path) = match plane.flow {
                    Flow::Plasma => {
                        let stand =
                            pitch * (1.05 + (0.22 + 0.085 * plane.intensity) * inset as f32);
                        let wake = (edge * 0.14 - n) * (width * 3.5);
                        (Effect::PLASMA, stand, wake)
                    }
                    Flow::Vapor { mach } => {
                        if edge == Vec3::ZERO {
                            continue;
                        }
                        // Weak waves make a half-angle asin(1/M) with the aft
                        // axis. Near sonic speed use a finite collar for local
                        // expansion pockets, including just below Mach one.
                        let radial = mach.max(1.025).recip();
                        let aft = (1. - radial * radial).sqrt();
                        let span = self.vapor_span(i, stride, pitch, [-edge.dot(u), -edge.dot(v)]);
                        if span == 0. {
                            continue;
                        }
                        (
                            Effect::VAPOR,
                            0.35 * pitch,
                            (edge * radial - n * aft) * span,
                        )
                    }
                };
                let center = plane.tip + u * dx.into() + v * dy.into() + n * (z + stand).into();
                self.samples.push(Effect {
                    center: packed(center),
                    normal: packed(n),
                    direction: packed(path),
                    age: plane.age,
                    air: plane.intensity,
                    scale: pitch,
                    kind,
                    seed: ((y as u32) << 16) | x as u32,
                });
            }
        }
        if !matches!(plane.flow, Flow::Vapor { .. }) {
            return;
        }
        // The tip must reach the front of the windward silhouette. Apply
        // the same mount and member deflection as the rendered nose.
        for (slot, part) in parts.iter().enumerate() {
            if !matches!(part.part.spec().profile, Profile::Nose { .. }) || part.part.docking_port()
            {
                continue;
            }
            let mount = part.transform();
            let posed = |p| hull.member_point(slot, vector(mount.point(p)));
            let tip = posed([0.; 3]);
            if tip.dot(axes[2]) + f64::from(pitch) < f64::from(leading) {
                continue;
            }
            let world = |v: Vec3| {
                plane.axes[0] * axes[0].dot(v)
                    + plane.axes[1] * axes[1].dot(v)
                    + plane.axes[2] * axes[2].dot(v)
            };
            let basis = [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]].map(|p| world(posed(p) - tip));
            let mut scratch = [[0.; 2]; 9];
            self.nose_mist(
                part.hardware().contour(&mut scratch),
                plane.tip + world(tip),
                basis,
                &plane,
            );
        }
    }

    // The head-on depth grid compresses a long taper into a few cells.
    // Sample the same rings as the skin and carry vapor along each tangent.
    fn nose_mist(
        &mut self,
        shell: &[[f32; 2]],
        tip: Vec3,
        [x, nose, z]: [Vec3; 3],
        plane: &WindPlane,
    ) {
        const STATIONS: usize = 12;
        const SIDES: usize = 32;
        let alignment = smooth(0.85, 0.99, nose.dot(plane.axes[2]));
        if self.samples.len() + STATIONS * SIDES > MAX_SURFACE_SAMPLES || alignment == 0. {
            return;
        }
        let Some(last) = shell.windows(2).rfind(|p| p[1][1] > p[0][1]) else {
            return;
        };
        let [length, base] = last[1].map(f64::from);
        if length <= 0. || base <= 0. {
            return;
        }
        // Limit the thickness on very long, narrow custom noses. Stagger
        // adjacent rings by half a sample so they merge without striping.
        let length = length.min(6. * base);
        let span = 0.14 * length;
        let spokes: [_; 2 * SIDES] = std::array::from_fn(|k| {
            let (s, c) = (std::f64::consts::PI * k as f64 / SIDES as f64).sin_cos();
            x * s + z * c
        });
        for j in 1..=STATIONS {
            let t = (j as f64 - 0.25) * 0.8 / STATIONS as f64;
            let depth = t * length;
            let Some(pair) = shell.windows(2).find(|p| f64::from(p[1][0]) >= depth) else {
                break;
            };
            let [d0, r0] = pair[0].map(f64::from);
            let [d1, r1] = pair[1].map(f64::from);
            let slope = (r1 - r0) / (d1 - d0);
            let radius = r0 + slope * (depth - d0);
            // Leave the stagnation point clear, then let the veil evaporate
            // before the taper runs into the cylindrical fuselage.
            let fade = smooth(0.0, 0.09, t) * (1. - smooth(0.28, 0.81, t));
            let density = alignment * fade * 0.56 * (radius / base).cbrt();
            for k in 0..SIDES {
                let radial = spokes[2 * k + j % 2];
                self.samples.push(Effect {
                    center: packed(tip - nose * depth + radial * radius),
                    normal: packed((nose - radial * slope).normalized()),
                    direction: packed((radial + nose * slope).normalized() * span),
                    age: plane.age,
                    air: plane.intensity * density as f32,
                    scale: span as f32,
                    kind: Effect::VAPOR,
                    seed: ((j as u32) << 16) | k as u32,
                });
            }
        }
    }
}

struct WindPlane {
    flow: Flow,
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
    [u, v, _]: [Vec3; 3],
) -> (usize, Vec3, f64) {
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
        return (inset, Vec3::ZERO, 0.);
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
    (
        inset,
        edge.normalized(),
        f64::from(pitch) * width.max(8) as f64,
    )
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
    use astral_explorers::flight::PartPose;

    #[test]
    fn nose_mist_tracks_the_taper_and_thins_out_at_both_ends() {
        // Turn the nose toward +X. The taper changes slope at 1 m and
        // ends at 3 m, followed by a straight skirt.
        let shell = [[0., 0.02], [1., 0.42], [3., 0.82], [5., 0.82]];
        let plane = WindPlane {
            flow: Flow::Vapor { mach: 1. },
            tip: Vec3::new(9., 2., -7.),
            axes: wind_axes(Vec3::X),
            age: 4.,
            intensity: 1.,
        };
        let mut entry = Entry::default();
        let basis = [Vec3::Z, Vec3::X, Vec3::Y];
        entry.nose_mist(&shell, plane.tip, basis, &plane);
        let mut peak = 0_f32;
        for p in &entry.samples {
            let q = vector(p.center) - plane.tip;
            let d = -q.x;
            let (radius, slope) = if d < 1. {
                (0.02 + 0.4 * d, 0.4)
            } else {
                (0.42 + 0.2 * (d - 1.), 0.2)
            };
            assert!(d > 0. && d < 3.);
            assert!((q.y.hypot(q.z) - radius).abs() < 1e-5);
            let tangent = Vec3::X - Vec3::new(0., q.y, q.z).normalized() * slope;
            assert!(vector(p.normal).dot(tangent.normalized()) > 0.99999);
            assert!(vector(p.direction).dot(tangent).abs() < 1e-5);
            peak = peak.max(p.air);
        }
        assert!(peak > 0.);
        assert!(entry.samples.first().unwrap().air < 0.5 * peak);
        assert!(entry.samples.last().unwrap().air < 0.05 * peak);
        entry.samples.clear();
        entry.nose_mist(&shell, plane.tip, [Vec3::X, Vec3::Y, Vec3::Z], &plane);
        assert!(entry.samples.is_empty(), "no nose layer in broadside flow");
    }

    #[test]
    fn vapor_requires_a_distinct_lip_and_stops_at_the_next_surface() {
        // One row of the windward depth map, looking inward from cell 2.
        let span = |row: &[f32]| {
            let entry = Entry {
                depth: row.to_vec(),
                ..Default::default()
            };
            entry.vapor_span(2, row.len(), 1., [1., 0.])
        };
        let gap = f32::NEG_INFINITY;
        // A tapered nose, including the slightly flattened tip.
        assert_eq!(span(&[0., 5., 10., 12., gap]), 0.);
        assert_eq!(span(&[gap, gap, 10., 2., 2., gap]), 0.);
        let lip = span(&[0., 0., 10., 10., gap]);
        assert!(lip > 0.);
        assert_eq!(span(&[0., 0., 10., 10., 1., 1., gap]), lip);
        assert_eq!(span(&[0., 0., 10., 10., 19., 19., gap]), lip);
        assert!(span(&[gap, gap, 10., 10., 10., 10., gap]) > lip);
    }

    #[test]
    fn shock_and_ablation_control_distinct_parts_of_the_wake() {
        let mut heat = EntryHeating {
            velocity: Vec3::X * 6000.,
            radius: 1.,
            shock_flux: 0.,
            recovery_kelvin: 9000.,
            ablation_rate: 0.,
        };
        let packet = |h| wake(h, vapor_column(h), Vec3::ZERO, Vec3::X, 1., 2);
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
    fn windward_surface_resolves_gaps_shielding_and_independent_member_motion() {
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
        let mut sample = |indices: &[u32], flex: &[[f32; 8]], intensity, flow| {
            entry.samples.clear();
            let hull = PosedHull {
                vertices: &vertices,
                indices,
                flex,
                fins: [0.; 4],
            };
            entry.front(
                &hull,
                &[],
                axes,
                WindPlane {
                    flow,
                    tip: Vec3::ZERO,
                    axes,
                    age: 0.,
                    intensity,
                },
            );
            entry.samples.clone()
        };
        let lit = sample(&indices, &[], 1., Flow::Plasma);
        assert_eq!(lit, sample(&indices[..12], &[], 1., Flow::Plasma));
        // Stronger heating bows the front farther upstream over the
        // broad faces without moving its roots at the exposed edges.
        let faint = sample(&indices, &[], 0.1, Flow::Plasma);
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
        let moved = sample(&indices, &flex, 1., Flow::Plasma);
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

        for mach in [1.05, 1.2, 1.45] {
            let vapor = sample(&indices, &[], 1., Flow::Vapor { mach });
            assert!(vapor.iter().any(|p| p.center[0] > 2.));
            assert!(vapor.iter().any(|p| p.center[0] < -2.));
            for p in vapor {
                let [x, _, z] = p.center;
                assert!(x.abs() > 0.95 && z >= 0.);
                let path = vector(p.direction).normalized();
                assert!(path.z < 0.);
                assert!((path.cross(Vec3::Z).len() - mach.recip()).abs() < 1e-6);
            }
            let moved = sample(&indices, &flex, 1., Flow::Vapor { mach });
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
        }
    }
}
