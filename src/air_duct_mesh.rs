//! Ram-compression hardware. The intake opens at local +Y, the radial
//! saddle seats at -Z and the engine's exit plane is at its full depth.
use super::*;
use astral_explorers::craft::AirClass;

const VERMILION: u32 = 0xe45527ff;
const COBALT: u32 = 0x2169b4ff;
const CERAMIC: u32 = 0x343942ff;
const TITANIUM: u32 = 0x77797aff;

pub(super) fn exit_radius(spec: &Spec) -> f32 {
    let ratio = match spec.air_class() {
        Some(AirClass::Ramjet) => 0.64,
        // Equal-area round source for the rectangular 1.48 x 0.76 exit.
        Some(AirClass::Scramjet) => (1.48 * 0.76 / PI).sqrt(),
        _ => 0.42,
    };
    spec.width * 0.5 * ratio
}

impl Builder<'_> {
    pub(super) fn combustor(&mut self, part: Part, r: f32, h: f32) {
        let ram = part.spec().air_class() == Some(AirClass::Ramjet);
        let paint = if ram { VERMILION } else { COBALT };
        self.sides = 32;
        // Both bolt up to a round fuselage. No fan, shaft or spinner.
        self.lathe(&[
            (0., 0., IRON),
            (0., r, STEEL),
            (0.022 * h, r, INK),
            (0.034 * h, r, HULL),
            (0.105 * h, r, paint),
            (0.155 * h, r, IRON),
            (0.19 * h, 0.94 * r, STEEL),
            (0.19 * h, 0., 0),
        ]);
        if ram {
            let heavy = part == Part::LanceRamjet;
            let waist = if heavy { 0.8 } else { 0.69 };
            let exit = exit_radius(part.spec());
            self.lathe(&[
                (0.19 * h, 0.93 * r, PANEL),
                (0.32 * h, waist * r, IRON),
                (0.36 * h, waist * r, STEEL),
                (0.46 * h, 0.88 * r, HULL),
                (0.56 * h, 0.88 * r, VERMILION),
                (0.60 * h, 0.88 * r, CERAMIC),
                (0.75 * h, 0.88 * r, TITANIUM),
                (0.79 * h, 0.92 * r, INK),
                (0.81 * h, 0.92 * r, IRON),
                (h, 0.7 * r, STEEL),
                (h, exit, CERAMIC),
                (0.85 * h, 0.44 * r, BLACK),
                (0.78 * h, 0.57 * r, BLACK),
                (0.78 * h, 0., 0),
            ]);
            // Feed lines bridge the waist and the darker exhaust petals
            // overlap the conical backing, leaving narrow grooves between.
            let pipes = if heavy { 12 } else { 6 };
            for i in 0..pipes {
                let a = TAU * i as f32 / pipes as f32;
                self.tube(
                    at(a, 0.18 * h, 0.89 * r),
                    at(a, 0.47 * h, 0.85 * r),
                    0.032 * r,
                    COPPER,
                );
                self.paint(a, 0.886 * r, 0.61 * h, 0.74 * h, 0.055, STEEL);
            }
            for i in 0..16 {
                let a = TAU * i as f32 / 16.;
                self.strip(
                    (0.813 * h, 0.924 * r, a, 0.375, TITANIUM),
                    (h, 0.704 * r, a + 0.025, 0.324, CERAMIC),
                    3,
                );
            }
        } else {
            // Insulated box duct, injector rails and diverging planar nozzle.
            let heavy = part == Part::MeteorScramjet;
            let w = if heavy { 0.77 } else { 0.71 };
            self.duct_skin(
                r,
                h,
                &[
                    (0.19, 0.66, -0.65, 0.65, STEEL),
                    (0.27, w, -0.56, 0.56, PANEL),
                    (0.45, w, -0.56, 0.56, COBALT),
                    (0.535, w, -0.56, 0.56, CERAMIC),
                    (0.68, w, -0.56, 0.56, TITANIUM),
                    (0.77, 0.68, -0.34, 0.34, IRON),
                    (1., 0.8, -0.44, 0.44, STEEL),
                    (1., 0.74, -0.38, 0.38, CERAMIC),
                    (0.77, 0.60, -0.21, 0.21, BLACK),
                    (0.71, 0.60, -0.21, 0.21, BLACK),
                ],
            );
            self.block(0., 0.70 * h, 0., [1.22 * r, 0.02 * h, 0.44 * r], BLACK);
            for a in [0., PI] {
                for i in -2..=2 {
                    let x = i as f32 * 0.25;
                    if heavy || i != 0 {
                        self.box_at(
                            [x * r, -0.48 * h, a.cos() * 0.58 * r],
                            [0.08 * r, 0.39 * h, 0.09 * r],
                            IRON,
                        );
                    }
                }
            }
            for a in [-FRAC_PI_2, FRAC_PI_2] {
                self.block(a, 0.465 * h, w * r, [0.20 * r, 0.40 * h, 0.10 * r], INK);
                self.block(
                    a,
                    0.465 * h,
                    (w + 0.05) * r,
                    [0.09 * r, 0.33 * h, 0.03 * r],
                    STEEL,
                );
            }
        }
    }

    // Successive stations give depth, half-width, lower and upper surfaces
    // and material. Reversing the stations lines the inside of a duct.
    fn duct_skin(&mut self, r: f32, h: f32, stations: &[(f32, f32, f32, f32, u32)]) {
        let ring = |(d, w, lo, hi, _): (f32, f32, f32, f32, u32)| {
            [
                [-w * r, -d * h, hi * r],
                [w * r, -d * h, hi * r],
                [w * r, -d * h, lo * r],
                [-w * r, -d * h, lo * r],
            ]
        };
        for pair in stations.windows(2) {
            let a = ring(pair[0]);
            let b = ring(pair[1]);
            for i in 0..4 {
                let j = (i + 1) % 4;
                self.face([a[i], b[i], b[j], a[j]], pair[0].4);
            }
        }
    }

    pub(super) fn compression_inlet(&mut self, part: Part, r: f32, h: f32) {
        if part.spec().air_class() == Some(AirClass::Ramjet) {
            let long = part == Part::SpikeInlet;
            let lip = if long { 0.33 } else { 0.21 };
            self.sides = 32;
            self.lathe(&[
                (0.58 * h, 0., BLACK),
                (0.58 * h, 0.73 * r, INK),
                (lip * h, 0.88 * r, STEEL),
                (lip * h, 0.94 * r, VERMILION),
                ((lip + 0.045) * h, r, HULL),
                (0.56 * h, r, VERMILION),
                (0.60 * h, r, PANEL),
                (0.91 * h, 0.6 * r, IRON),
                (h, 0.43 * r, STEEL),
                (h, 0., 0),
            ]);
            // The compression cone stands ahead of the sharp cowl.
            self.lathe(&[
                (0., 0., TITANIUM),
                (0.09 * h, 0.09 * r, STEEL),
                (0.41 * h, 0.47 * r, IRON),
                (0.455 * h, 0.47 * r, INK),
                (0.58 * h, 0.4 * r, 0),
            ]);
            for i in 0..4 {
                let a = i as f32 * FRAC_PI_2;
                self.block(a, 0.46 * h, 0.61 * r, [0.05 * r, 0.12 * h, 0.48 * r], IRON);
            }
            self.block(0., 0.65 * h, -0.71 * r, [0.7 * r, 0.66 * h, 0.58 * r], IRON);
        } else {
            let twin = part == Part::WedgeInlet;
            // Forward ramp leading into a recessed throat. Side fences
            // terminate in a blue cowl, clear of the flush mounting foot.
            self.duct_skin(
                r,
                h,
                &[
                    (0.53, 0.81, 0.14, 0.55, INK),
                    (0.23, 0.89, -0.49, 0.72, STEEL),
                    (0.23, 0.98, -0.61, 0.82, COBALT),
                    (0.29, 1., -0.73, 0.91, HULL),
                    (0.58, 1., -0.87, 0.95, COBALT),
                    (0.66, 0.96, -0.87, 0.87, PANEL),
                    (0.96, 0.54, -0.84, -0.17, IRON),
                    (1., 0.54, -0.84, -0.17, INK),
                ],
            );
            self.block(
                0.,
                0.54 * h,
                0.30 * r,
                [1.72 * r, 0.02 * h, 0.62 * r],
                BLACK,
            );
            self.block(
                0.,
                0.995 * h,
                -0.505 * r,
                [1.08 * r, 0.01 * h, 0.67 * r],
                IRON,
            );
            self.block(
                0.,
                0.5 * h,
                -0.875 * r,
                [1.16 * r, 0.98 * h, 0.25 * r],
                IRON,
            );
            self.duct_skin(
                r,
                h,
                &[
                    (0., 0.82, -0.95, -0.89, TITANIUM),
                    (0.24, 0.89, -0.92, -0.43, STEEL),
                    (0.55, 0.82, -0.88, 0.23, INK),
                ],
            );
            self.block(
                0.,
                0.006 * h,
                -0.92 * r,
                [1.64 * r, 0.012 * h, 0.06 * r],
                STEEL,
            );
            if twin {
                self.block(
                    0.,
                    0.34 * h,
                    -0.04 * r,
                    [0.08 * r, 0.39 * h, 1.64 * r],
                    IRON,
                );
            }
            for i in 0..3 {
                self.block(
                    0.,
                    (0.365 + i as f32 * 0.048) * h,
                    0.943 * r,
                    [1.48 * r, 0.02 * h, 0.07 * r],
                    INK,
                );
            }
        }
    }
}

#[test]
fn air_hardware_mesh_agrees_with_exit_area_and_inlet_mounts() {
    use crate::air_power::tests::design;
    for (part, inlet) in [
        (Part::DartRamjet, Part::ConeInlet),
        (Part::LanceRamjet, Part::SpikeInlet),
        (Part::ArrowScramjet, Part::RampInlet),
        (Part::MeteorScramjet, Part::WedgeInlet),
    ] {
        let report = design(part, Some(inlet)).check();
        let instances = report.instances();
        let mut mesh = Mesh::default();
        build(&mut mesh, instances, false, &[], &[], None);
        for (slot, v) in instances.iter().enumerate().skip(2) {
            let verts = mesh.vertices.iter().filter(|p| p.slot == slot as u32);
            let mut min = f32::INFINITY;
            let mut max = f32::NEG_INFINITY;
            for vertex in verts {
                let [x, y, z] = vertex.normal;
                assert!((x * x + y * y + z * z - 1.).abs() < 1e-4);
                min = min.min(-vertex.pos[1]);
                max = max.max(-vertex.pos[1]);
            }
            assert!(
                (min - v.depth).abs() < 1e-5 && (max - v.depth - v.height()).abs() < 1e-5,
                "{:?} {min}..{max}, depth {}, length {}",
                v.part,
                v.depth,
                v.height()
            );
        }
        let spec = part.spec();
        let r = spec.width * 0.5;
        let mut exits = 0;
        each_bell(
            2,
            instances[2],
            PartCrush::default(),
            |bell, exit, radius| {
                assert_eq!(bell.slot, 2);
                assert_eq!(bell.axis, Vec3::Y);
                let area = if spec.air_class() == Some(AirClass::Ramjet) {
                    PI * (0.64 * r).powi(2)
                } else {
                    1.48 * 0.76 * r * r
                };
                assert!((PI * radius * radius - area).abs() < 1e-6);
                let [x, y, z] = instances[2].transform().point([0., -spec.height, 0.]);
                assert!((exit - Vec3::new(x.into(), y.into(), z.into())).len() < 1e-6);
                assert!(
                    mesh.vertices
                        .iter()
                        .any(|p| p.slot == 2 && (p.pos[1] - y).abs() < 1e-5)
                );
                exits += 1;
            },
        );
        assert_eq!(exits, 1);
    }
}
