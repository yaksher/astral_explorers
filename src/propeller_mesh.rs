//! Exposed pusher and tractor installations.
//! Only the spinner and blades follow the shaft. The nacelle stays on
//! the parent transform for picking, flex and damage.
use super::*;

pub(crate) fn has_rotor(v: &Instance) -> bool {
    v.exposed && !v.floating && v.part.spec().prop_installation().is_some()
}

pub(crate) fn blade_origin(blades: u8) -> f32 {
    if blades == 3 { 0.16 } else { 0.68 }
}

impl Builder<'_> {
    pub(super) fn tractor(
        &mut self,
        prop: &astral_explorers::craft::PropInstallation,
        tag: u32,
        live: bool,
    ) {
        // The bearing stays fixed. A narrow dark gap separates it from the
        // spinning, polished nose cone and the red spinner backplate.
        let axis = prop.depth;
        self.sides = 32;
        self.lathe(&[
            (axis + 0.044, 0., IRON),
            (axis + 0.044, 0.126, INK),
            (0.30, 0.126, STEEL),
            (0.30, 0., 0),
        ]);
        self.part |= tag;
        let [[d, r], [e, s], [f, t]] = prop.casing[..3] else {
            unreachable!()
        };
        self.lathe(&[
            (d, 0., PANEL),
            (d, r, HULL),
            (e, s, PANEL),
            (f, t, STEEL),
            (axis + 0.026, t, 0xd93622ff),
            (axis + 0.041, t, IRON),
            (axis + 0.041, 0., 0),
        ]);
        // Only the swept hardware is replaced during a fast exposure.
        // The spinner retains its unmodified, opaque secondary pose.
        if live && tag != 0 {
            self.part |= BLADE;
        }
        let three = prop.blades == 3;
        for j in 0..prop.blades {
            let angle = TAU * j as f32 / f32::from(prop.blades) + blade_origin(prop.blades);
            let root = |r| at(angle, axis, r);
            self.tube(root(0.131), root(0.212), 0.041, IRON);
            self.tube(root(0.155), root(0.177), 0.046, STEEL);
            self.tractor_blade(angle, axis, 0.5 * prop.diameter_m as f32, three);
        }
    }

    fn tractor_blade(&mut self, angle: f32, axis: f32, radius: f32, three: bool) {
        // The faster tip needs less pitch. Use a narrower, swept planform
        // on the three-blade prop and a broad rounded tip on the two-blade.
        let stations = [
            (0.18, 0.069, 0., INK),
            (0.22, 0.086, 0., BLACK),
            (0.33, 0.136, -0.008, INK),
            (0.48, 0.155, -0.012, INK),
            (0.65, 0.142, -0.004, INK),
            (0.81, 0.121, 0.009, INK),
            (0.85, 0.116, 0.013, IVORY_TIP),
            (0.884, 0.112, 0.018, INK),
            (0.913, 0.107, 0.023, GOLD),
            (0.97, 0.090, 0.037, GOLD),
            (0.99, 0.065, 0.041, GOLD),
            (1., 0.035, 0.044, GOLD),
        ];
        const IVORY_TIP: u32 = 0xfffbebff;
        let section = |(r, chord, sweep, _): (f32, f32, f32, u32)| {
            let (s, c) = (0.76 - 0.56 * r).sin_cos();
            let width = if three { 0.87 * chord } else { chord };
            let thickness = width * (0.24 - 0.16 * r);
            [
                (-0.5, 0.),
                (-0.40, -0.38),
                (-0.2, -0.54),
                (0.19, -0.31),
                (0.5, 0.),
                (0.19, 0.37),
                (-0.2, 0.64),
                (-0.40, 0.45),
            ]
            .map(|(x, y)| {
                let along = x * width;
                let up = y * thickness;
                let tangent = along * c - up * s - sweep * if three { 2.2 } else { 0.65 };
                let depth = axis - along * s - up * c;
                let reach = ((radius * r).powi(2) - tangent * tangent).sqrt();
                add(at(angle, depth, reach), at(angle + FRAC_PI_2, 0., tangent))
            })
        };
        let mut inner = section(stations[0]);
        for pair in stations.windows(2) {
            let outer = section(pair[1]);
            for i in 0..8 {
                let j = (i + 1) % 8;
                let color = if i == 3 && pair[0].3 == INK {
                    IRON
                } else {
                    pair[0].3
                };
                self.face([inner[i], inner[j], outer[j], outer[i]], color);
            }
            inner = outer;
        }
        for i in 1..7 {
            self.facet([inner[0], inner[i], inner[i + 1]], GOLD);
        }
    }

    pub(super) fn turboprop(&mut self, radius: f32, tag: u32) {
        const BLUE: u32 = 0x284669ff;
        let casing = Spec::PROP_CASING;
        let section = |i: usize, color| (casing[i][0], casing[i][1], color);
        self.lathe(&[
            (0., 0., IRON),
            section(0, STEEL),
            (0.05, 0.45, BLUE),
            (0.116, 0.45, GOLD),
            (0.135, 0.45, BLUE),
            section(1, PANEL),
            section(2, HULL),
            section(3, BLUE),
            section(4, IRON),
            section(5, BLACK),
            (1.635, 0.204, INK),
            (1.635, 0., 0),
        ]);
        // Split the cowl at its inspection doors with an intake and
        // shallow cooling louvres on both flanks.
        for angle in [FRAC_PI_2, -FRAC_PI_2] {
            self.block(angle, 0.52, 0.407, [0.23, 0.39, 0.036], BLUE);
            self.block(angle, 0.51, 0.426, [0.183, 0.315, 0.008], BLACK);
            for i in 0..6 {
                self.block(
                    angle,
                    0.38 + 0.051 * i as f32,
                    0.432,
                    [0.183, 0.013, 0.009],
                    STEEL,
                );
            }
            for i in -1..=1 {
                self.block(
                    angle + 0.4 * i as f32,
                    0.93,
                    0.405,
                    [0.014, 0.385, 0.017],
                    STEEL,
                );
            }
        }
        self.band(1.155, 1.18, 0.402, GOLD);
        self.band(0.742, 0.753, 0.411, STEEL);
        self.part |= tag;
        self.lathe(&[
            (1.638, 0., IRON),
            (1.638, 0.204, STEEL),
            section(6, PANEL),
            section(7, STEEL),
            section(8, IRON),
            (2.05, 0., 0),
        ]);
        for i in 0..4 {
            let angle = i as f32 * FRAC_PI_2 + 0.48;
            let axis = |r| at(angle, Spec::PROP_DEPTH, r);
            self.tube(axis(0.189), axis(0.251), 0.062, IRON);
            self.tube(axis(0.223), axis(0.243), 0.065, STEEL);
            self.scimitar(angle, radius);
        }
    }

    fn scimitar(&mut self, angle: f32, radius: f32) {
        // Radial stations with approximate chord and sweep. The pitch
        // flattens toward the faster-moving tip. Keep the outermost point
        // on the contact disk even on the swept trailing edge.
        let profile = [
            (0.176, 0.094, 0., INK),
            (0.245, 0.124, -0.007, INK),
            (0.340, 0.192, -0.019, INK),
            (0.494, 0.202, -0.022, INK),
            (0.680, 0.180, -0.003, INK),
            (0.832, 0.154, 0.030, HULL),
            (0.864, 0.146, 0.046, INK),
            (0.910, 0.129, 0.069, GOLD),
            (0.978, 0.091, 0.125, GOLD),
            (1., 0.047, 0.159, GOLD),
        ];
        let mut previous = None;
        for (r, chord, sweep, color) in profile {
            let (sin, cos) = (0.79_f32 - r * 0.58).sin_cos();
            let thickness = chord * (0.127 - r * 0.088);
            let section = [
                (-0.50, 0.),
                (-0.29, -1.),
                (0.23, -0.56),
                (0.50, 0.),
                (0.23, 0.56),
                (-0.29, 1.),
            ]
            .map(|(x, y)| {
                let tangent = (x * chord * cos - y * thickness * sin) - sweep;
                let depth = Spec::PROP_DEPTH - (x * chord * sin + y * thickness * cos);
                let radial = ((radius * r).powi(2) - tangent * tangent).sqrt();
                add(at(angle, depth, radial), at(angle + FRAC_PI_2, 0., tangent))
            });
            if let Some((inner, paint)) = previous {
                let inner: [V; 6] = inner;
                for side in 0..6 {
                    let next = (side + 1) % 6;
                    self.face(
                        [inner[side], inner[next], section[next], section[side]],
                        paint,
                    );
                }
            }
            previous = Some((section, color));
        }
        let ([a, b, c, d, e, f], color) = previous.unwrap();
        self.face([a, b, c, d], color);
        self.face([a, d, e, f], color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turboprop_tips_fit_the_swept_disk_and_the_mount_stays_fixed() {
        let mut mesh = Mesh::default();
        let radius = 0.5 * Part::CaravanTurboprop.spec().propeller_diameter_m() as f32;
        Builder {
            out: &mut mesh,
            origin: [0.; 3],
            part: 0,
            sides: 48,
        }
        .turboprop(radius, GIMBAL | 5);
        let mut tips = [false; 4];
        let mut mount = 0_f32;
        for v in &mesh.vertices {
            let [x, y, z] = v.pos;
            assert!(v.normal.into_iter().all(f32::is_finite));
            let r = x.hypot(z);
            if y == 0. {
                mount = mount.max(r);
            }
            if v.part == 0 {
                assert!(
                    r <= Spec::PROP_MOUNT * 0.5 + 1e-6 && -y < Spec::PROP_DEPTH,
                    "{:?} {r}",
                    v.pos
                );
            } else if r > 0.21 {
                assert_eq!(v.part, GIMBAL | 5);
                assert!(r <= radius + 1e-6);
                assert!((y + Spec::PROP_DEPTH).abs() <= Spec::PROP_HALF);
                if r >= radius - 1e-6 {
                    tips[2 * usize::from(x < 0.) + usize::from(z < 0.)] = true;
                }
            }
        }
        assert_eq!(tips, [true; 4]);
        assert!((2. * mount - Spec::PROP_MOUNT).abs() < 1e-6);
    }
}
