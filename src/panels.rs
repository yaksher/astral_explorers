//! Physically mounted, symmetric game wing panels. +Y follows the chord,
//! +Z points outboard and +X is the local normal. Integral engine fins
//! use the independently calibrated short-fin law in strips.rs.
use super::{ControlSurface, Flow, Loads, Readings, Vec3, wave_drag};
use crate::craft::Wing;
use std::f64::consts::PI;

/// One aggregate bit. The low nibble is reserved for integral engine fins.
pub(super) const PANEL_STALL: u8 = 1 << 4;

// Authored symmetric polar. Work in sine space to avoid atan2 in each strip.
// Reverse flow mirrors the symmetric plate. It is not a measured tail-first polar.
#[derive(Clone, Copy, Debug)]
struct Polar {
    slope: f64,
    induced: f64,
}

impl Polar {
    fn new(wing: Wing) -> Self {
        // The nominal mirror pair excludes the fuselage gap. This is a panel
        // property, not a search for neighboring panels or a downwash solve.
        let span = wing.span();
        let ar = (2. * span * span / wing.area()).clamp(0.5, 30.);
        // Authored game polar. Keep the unswept Survey's 2:3 tip/root
        // taper at e=0.8. Penalize unequal span loading quadratically away
        // from there, including reverse taper. Sweep reduces both the
        // section slope and span efficiency by the mid-chord cosine.
        let taper = (wing.root() - wing.tip()) / (wing.root() + wing.tip());
        let cosine = span / span.hypot(wing.sweep_offset());
        let e = 0.8 * (1. - 0.35 * (taper - 0.2).powi(2)) * cosine;
        let induced = 1. / (PI * e * ar);
        let section = 2. * PI * cosine;
        Self {
            slope: section / (1. + section * induced),
            induced,
        }
    }

    fn coefficients(self, sine: f64, cosine: f64, mach: f64) -> (f64, f64, bool) {
        let x = sine.abs().min(1.);
        let wave = wave_drag(mach);
        let stall = 0.27564 - 0.16 * (wave - 1.);
        let slope = self.slope / (1. + 0.12 * (mach - 0.7).clamp(0., 4.));
        let stalled = x > stall;
        let (attached_or_plate, separation) = if !stalled {
            let z = x / stall;
            (slope * x * (1. - z * z / 3.), 0.)
        } else {
            let t = ((x - stall) / 0.15).min(1.);
            let mix = t * t * (3. - 2. * t);
            let peak = (2. / 3.) * slope * stall;
            (peak + mix * (1.15 * x * cosine.abs() - peak), mix)
        };
        let cl = attached_or_plate.copysign(sine * cosine);
        let cd = 0.014 * wave + self.induced * cl * cl + separation * 1.15 * x * x;
        (cl, cd, stalled)
    }
}

#[derive(Debug, Clone, Copy)]
struct Strip {
    /// Fraction of the root-to-tip pressure line relative to its centroid.
    offset: f64,
    area: f64,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Panel {
    pub site: usize,
    pub movable: bool,
    pub locked: bool,
    area: f64,
    polar: Polar,
    chord: Vec3,
    normal: Vec3,
    span: f64,
    hinge: f64,
    setback: f64,
    centroid: f64,
    strips: [Strip; 2],
    /// Neutral pressure centroid and root-to-tip quarter-chord vector.
    pressure: Vec3,
    line: Vec3,
}

impl Panel {
    pub fn new(site: usize, wing: Wing, chord: Vec3, normal: Vec3) -> Self {
        let (root, tip, span) = (wing.root(), wing.tip(), wing.span());
        // For a linear chord, two-point Gauss integration is exact for
        // area and its first two moments. Each station gets its own chord.
        let centroid = (root + 2. * tip) / (3. * (root + tip));
        let half_step = 0.5 / 3f64.sqrt();
        let strips = [0.5 - half_step, 0.5 + half_step].map(|u| Strip {
            offset: u - centroid,
            area: 0.5 * span * (root + (tip - root) * u),
        });
        let mut panel = Self {
            site,
            area: wing.area(),
            movable: wing.movable,
            locked: false,
            polar: Polar::new(wing),
            span,
            hinge: 0.25 * root,
            setback: wing.sweep_offset() + 0.25 * (root - tip),
            centroid,
            strips,
            chord: Vec3::ZERO,
            normal: Vec3::ZERO,
            pressure: Vec3::ZERO,
            line: Vec3::ZERO,
        };
        panel.reorient(chord, normal);
        panel
    }

    pub fn reorient(&mut self, chord: Vec3, normal: Vec3) {
        // Fresh authored transforms and live flex use the same basis.
        let span = normal.cross(chord).normalized();
        self.chord = chord;
        self.normal = chord.cross(span);
        self.line = span * self.span - chord * self.setback;
        let root = chord * self.hinge - span * (0.5 * self.span);
        self.pressure = root + self.line * self.centroid;
    }

    /// Signed rotation around the outboard span (+Z). Positive incidence
    /// turns the chord (+Y) toward the normal (+X), a negative rotation.
    fn angle(&self, middle: Vec3, command: Vec3) -> f64 {
        if !self.movable || self.locked || command == Vec3::ZERO {
            return 0.;
        }
        // Mix by the actual moment in the assembly frame. Opposite sides
        // pitch together and roll against each other. An ineffective axis
        // fades out near the center of mass.
        let axis = middle.cross(self.normal);
        let request = (command.dot(axis) / axis.len().max(0.25)).clamp(-1., 1.);
        -request * super::MAX_THROW
    }

    pub fn control(&self, site: Vec3, center: Vec3, command: Vec3) -> ControlSurface {
        ControlSurface {
            slot: self.site,
            angle: self.angle(site - center + self.pressure, command),
            locked: self.locked,
            pivot: site + self.chord * self.hinge,
            span: self.normal.cross(self.chord).normalized(),
        }
    }

    pub fn resolve(
        &self,
        flow: Flow,
        member: Vec3,
        total: &mut Loads,
        mut parts: Option<&mut Readings<'_>>,
    ) {
        let middle = member + self.pressure;
        let angle = self.angle(middle, flow.fins);
        let (chord, normal, middle, line) = if angle != 0. {
            let (s, c) = angle.sin_cos();
            let chord = self.chord * c - self.normal * s;
            // Rotate every pressure point with the blade about the fixed
            // spanwise bearing. Only the chordwise tip setback has to turn.
            let delta = (self.chord - chord) * self.setback;
            (
                chord,
                self.normal * c + self.chord * s,
                middle + delta * self.centroid,
                self.line + delta,
            )
        } else {
            (self.chord, self.normal, middle, self.line)
        };
        let mut sample = |arm: Vec3, velocity: Vec3, area: f64| {
            let u = velocity.dot(chord);
            let w = velocity.dot(normal);
            let v2 = u * u + w * w;
            if v2 < 1e-16 {
                return;
            }
            let speed = v2.sqrt();
            let (cl, cd, stalled) =
                self.polar
                    .coefficients(-w / speed, u / speed, speed * flow.inverse_sound);
            // Lift direction (-w,u) is orthogonal to the local projected flow;
            // drag (-u,-w) is antiparallel. Neither adds mechanical power.
            let q_over_v = 0.5 * flow.density * area * speed;
            let force =
                chord * (q_over_v * (-w * cl - u * cd)) + normal * (q_over_v * (u * cl - w * cd));
            total.apply(arm, force);
            if let Some(out) = &mut parts {
                out.sites[self.site].apply(arm - member, force);
                let loss = q_over_v * cd * v2;
                out.watts[self.site] += out.absorbed(self.site, v2, loss, 0.032);
                if stalled {
                    *out.stalled |= PANEL_STALL;
                }
            }
        };
        if flow.omega == Vec3::ZERO {
            // Uniform pressure integrates to one force at the weighted centroid.
            sample(middle, flow.velocity, self.area);
        } else {
            let v = flow.velocity + flow.omega.cross(middle);
            let delta = flow.omega.cross(line);
            for strip in self.strips {
                sample(
                    middle + line * strip.offset,
                    v + delta * strip.offset,
                    strip.area,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        airframe::{Airframe, Readings, vector},
        craft::{Craft, Part},
        flight::{
            Gear, PartPose,
            wind::{Tunnel, Wind},
        },
    };

    const FIXTURE: &str = include_str!("../benchmarks/air/panels.craft");

    const RECTANGLE: Wing = Wing {
        preset: Part::Wing,
        span_cm: 600,
        root_cm: 200,
        tip_cm: 200,
        sweep_deg: 0,
        movable: false,
    };
    const TRIANGLE: Wing = Wing {
        root_cm: 400,
        tip_cm: 0,
        ..RECTANGLE
    };

    #[test]
    fn t07_equal_area_planforms_change_lift_drag_and_pressure_center() {
        let (s, c) = 6_f64.to_radians().sin_cos();
        let along = Vec3::Y * c - Vec3::X * s;
        let up = Vec3::X * c + Vec3::Y * s;
        let sample = |wing: Wing, center: Vec3| {
            let panel = Panel::new(0, wing, Vec3::Y, Vec3::X);
            assert_eq!(panel.area, 12.);
            let mut load = Loads::default();
            panel.resolve(
                Flow {
                    density: 1.,
                    velocity: along * 80.,
                    inverse_sound: 1. / 340.,
                    omega: Vec3::ZERO,
                    fins: Vec3::ZERO,
                },
                Vec3::ZERO,
                &mut load,
                None,
            );
            assert!((center.cross(load.force) - load.torque).len() < 1e-9);
            (load.force.dot(up), -load.force.dot(along))
        };
        let (lift, drag) = sample(RECTANGLE, Vec3::Y * 0.5);
        // A triangle carries its force one third of the span from the
        // root, where the local quarter chord is 2/3 m ahead of midchord.
        let center = Vec3::new(0., 2. / 3., -1.);
        let (taper_lift, taper_drag) = sample(TRIANGLE, center);
        assert!(lift > 1.04 * taper_lift && taper_drag > 1.02 * drag);
        for sweep_deg in [-45, 45] {
            let swept = Wing {
                sweep_deg,
                ..TRIANGLE
            };
            let shift = f64::from(sweep_deg.signum()) * 2.;
            let (l, d) = sample(swept, center - Vec3::Y * shift);
            assert!(l > 0. && l < 0.8 * taper_lift);
            assert!(d > 0. && d < taper_drag);
        }
    }

    #[test]
    fn t07_edited_swept_control_moves_pressure_with_the_visible_blade() {
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        let slot = craft.attach(Part::Fin, 0, 0, 0, 1).unwrap();
        let mut config = craft.config(slot).unwrap();
        let wing = Wing {
            preset: Part::Fin,
            movable: true,
            sweep_deg: 45,
            ..TRIANGLE
        };
        config.wing = Some(wing);
        craft.set_config(slot, config).unwrap();
        let report = craft.check();
        let mut tunnel = Tunnel::new(&report).unwrap();
        let sample = tunnel
            .sample(
                0,
                Wind {
                    mach: 0.18,
                    altitude: 0.,
                    control: 1.,
                    ..Wind::default()
                },
            )
            .unwrap();
        assert!((sample.mass - report.mass).abs() < 1e-9);
        let control = tunnel.control_surfaces().next().unwrap();
        assert_eq!(control.slot, slot);
        assert!(control.angle.abs() > 0.01);
        let instance = report.instances()[slot];
        let mount = vector(instance.center());
        let hinge = mount + Vec3::Y;
        assert_eq!(ControlSurface::on_pad(slot, &instance).pivot, hinge);
        let pose = control.pose(PartPose::IDENTITY);
        assert!((pose.point(hinge) - hinge).len() < 1e-12);

        // The triangle's centroid is two metres aft of its unswept
        // quarter-chord centroid. Rotate that point as the renderer does.
        let center = pose.point(mount + Vec3::new(0., -4. / 3., -1.)) - mount;
        let site = tunnel.sites().nth(slot).unwrap();
        // At zero incidence the mount's only load is axial face pressure.
        let face = PI * (0.5 * wing.width()).powi(2) * instance.part.spec().face_cd;
        let force = site.force + Vec3::Y * (face * sample.pressure);
        assert!(force.x.abs() > 1.);
        assert!((center.cross(force) - site.couple).len() < 1e-8);
    }

    #[test]
    fn t07_tapered_spin_integrates_the_chord_weighted_drag() {
        // A spin about X gives V_y = 60 - 2z = 66 - 12u at span fraction u.
        // The area weighting of the triangle is 2(1-u). Its first two
        // moments are 1/3 and 1/6, so mean V_y² is known independently.
        let panel = Panel::new(0, TRIANGLE, Vec3::Y, Vec3::X);
        let mut load = Loads::default();
        panel.resolve(
            Flow {
                density: 1.,
                velocity: Vec3::Y * 60.,
                inverse_sound: 1. / 340.,
                omega: Vec3::X * 2.,
                fins: Vec3::ZERO,
            },
            Vec3::ZERO,
            &mut load,
            None,
        );
        let speed_sq = 66. * 66. - 2. * 66. * 12. / 3. + 12. * 12. / 6.;
        let drag = 0.5 * 12. * 0.014 * speed_sq;
        assert!((load.force + Vec3::Y * drag).len() < 1e-10);
        assert!(load.torque.x < 0.);
    }

    #[test]
    fn t07_extreme_panel_shapes_stay_inside_the_pressure_bound() {
        for (span_cm, root_cm, tip_cm) in [(25, 600, 0), (25, 20, 600), (1200, 20, 0)] {
            for sweep_deg in [-60, 0, 60] {
                let polar = Polar::new(Wing {
                    span_cm,
                    root_cm,
                    tip_cm,
                    sweep_deg,
                    ..RECTANGLE
                });
                for mach in [0.3, 0.8, 1.05, 1.2, 2., 5., 100.] {
                    for deg in -180..=180 {
                        let (s, c) = f64::from(deg).to_radians().sin_cos();
                        let (cl, cd, _) = polar.coefficients(s, c, mach);
                        assert!(cd > 0. && cl.hypot(cd) < 2.5);
                    }
                }
            }
        }
    }

    #[test]
    fn t07_survey_panel_wind_sweep_and_reference() {
        let c = Craft::decode(FIXTURE).unwrap();
        let report = c.check();
        let mut tunnel = Tunnel::new(&report).unwrap();
        // Subtract the unchanged thin mounting body's drag (including shelter).
        // The polar is defined for the incremental panel load, not for its bracket.
        let mut mounts = Airframe::new(&report);
        mounts.stacks[0].panels.clear();
        let props = mounts.properties(&report.stages().unwrap());
        let mut sample = |degrees: f64| {
            let w = Wind {
                mach: 0.18,
                altitude: 0.,
                roll: PI / 2.,
                incidence: degrees.to_radians(),
                ..Wind::default()
            };
            let r = tunnel.sample(0, w).unwrap();
            let [along, lift, _] = w.axes();
            assert!(r.has_panels && !r.has_fins);
            // Use the fixed 10 m² panels only; exclude fuselage, engine and controls.
            let mut bracket = vec![Loads::default(); report.instances().len()];
            mounts.loads(
                props,
                Gear::Stowed,
                Flow {
                    density: 2. * r.pressure / r.speed.powi(2),
                    inverse_sound: w.mach / r.speed,
                    velocity: along * r.speed,
                    omega: Vec3::ZERO,
                    fins: Vec3::ZERO,
                },
                Some(Readings {
                    entry: None,
                    sites: &mut bracket,
                    watts: &mut vec![0.; report.instances().len()],
                    stalled: &mut 0,
                }),
            );
            let pair: Vec<_> = report.groups[0]
                .instances
                .iter()
                .zip(tunnel.sites())
                .enumerate()
                .filter(|(_, (i, _))| i.wing.is_some_and(|w| w.area() == 10.))
                .map(|(slot, (_, load))| load.force - bracket[slot].force)
                .collect();
            assert_eq!(pair.len(), 2);
            let mean = (pair[0] + pair[1]) * (1. / (20. * r.pressure));
            (mean.dot(lift), -mean.dot(along), r.stalled)
        };
        let (zero, profile, _) = sample(0.);
        assert!(zero.abs() < 1e-8 && (profile - 0.014).abs() < 1e-8);
        let (negative, nd, _) = sample(-4.);
        let (positive, pd, _) = sample(4.);
        assert!((negative + positive).abs() < 1e-7 && (nd - pd).abs() < 1e-7);
        // Independent induced drag reference: mirror pair b=10m,S=20m²,
        // e=0.8 => k=1/(4*pi). Use the measured lift, not the solver's k.
        assert!((pd - profile - positive.powi(2) / (4. * PI)).abs() < 1e-8);
        let slope = (sample(0.1).0 - sample(-0.1).0) / 0.2;
        assert!((slope - 0.0731).abs() < 0.0002);
        let (peak, _, _) = sample(16.);
        let (post, post_drag, stall) = sample(24.);
        let (broad, broad_drag, _) = sample(90.);
        assert!(positive > 0.27 && peak > 0.75 && post < 0.7 * peak && post_drag > pd);
        assert_eq!(stall, PANEL_STALL);
        assert!(broad.abs() < 1e-7 && broad_drag > 1.);
        assert_eq!(sample(4.).2, 0);
        eprintln!(
            "Survey pair dCL/deg={slope:.5} CL4={positive:.5} CD4={pd:.5} CL16={peak:.5} CL24={post:.5} CD90={broad_drag:.5}"
        );
    }

    #[test]
    fn t07_survey_elevons_mix_at_the_physical_mounts() {
        let report = Craft::decode(FIXTURE).unwrap().check();
        let mut frame = Airframe::new(&report);
        let props = frame.properties(&report.stages().unwrap());
        let flow = Flow {
            density: 1.2,
            inverse_sound: 1. / 340.,
            velocity: Vec3::Y * 75.,
            omega: Vec3::ZERO,
            fins: Vec3::ZERO,
        };
        let read = |frame: &Airframe, flow: Flow| {
            let mut sites = vec![Loads::default(); report.instances().len()];
            let mut watts = vec![0.; report.instances().len()];
            let mut stalled = 0;
            let total = frame.loads(
                props,
                Gear::Stowed,
                flow,
                Some(Readings {
                    entry: None,
                    sites: &mut sites,
                    watts: &mut watts,
                    stalled: &mut stalled,
                }),
            );
            (total, sites, watts)
        };
        let (idle, sites, _) = read(&frame, flow);
        let installed = &frame.stacks[props.stack].panels;
        assert_eq!(installed.len(), 4);
        let wings: Vec<_> = installed
            .iter()
            .filter(|p| !p.movable)
            .map(|p| p.site)
            .collect();
        let tails: Vec<_> = installed
            .iter()
            .filter(|p| p.movable)
            .map(|p| p.site)
            .collect();
        let (pitch, pitched, _) = read(
            &frame,
            Flow {
                fins: Vec3::X,
                ..flow
            },
        );
        let (roll, rolled, _) = read(
            &frame,
            Flow {
                fins: Vec3::Y,
                ..flow
            },
        );
        assert!(pitch.torque.x - idle.torque.x > 100. && roll.torque.y - idle.torque.y > 100.);
        assert!(
            (pitch.torque.y - idle.torque.y).abs() < 1e-4
                && (roll.torque.x - idle.torque.x).abs() < 1e-4
        );
        for i in wings {
            assert_eq!(pitched[i].force, sites[i].force);
            assert_eq!(rolled[i].force, sites[i].force);
        }
        assert!(pitched[tails[0]].force.z * pitched[tails[1]].force.z > 0.);
        assert!(rolled[tails[0]].force.z * rolled[tails[1]].force.z < 0.);
        let coast = read(
            &frame,
            Flow {
                density: 0.,
                fins: Vec3::Y,
                ..flow
            },
        )
        .0;
        assert_eq!((coast.force, coast.torque), (Vec3::ZERO, Vec3::ZERO));
        // Disable only one servo; its passive panel still takes drag.
        frame.lock_fins(props.stack, |slot| slot == tails[0]);
        let (_, failed, _) = read(
            &frame,
            Flow {
                fins: Vec3::X,
                ..flow
            },
        );
        assert_eq!(failed[tails[0]].force, sites[tails[0]].force);
        assert_eq!(failed[tails[1]].force, pitched[tails[1]].force);
        assert!(failed[tails[0]].force.y < 0.);
        let controls = frame
            .control_surfaces(props.stack, props.center, Vec3::X)
            .collect::<Vec<_>>();
        assert_eq!(controls.len(), 2);
        assert!(controls[0].locked && controls[0].angle == 0.);
        assert!(!controls[1].locked && controls[1].angle.abs() > 0.01);
    }

    #[test]
    fn t07_first_row_cut_removes_pad_controls() {
        let c = Craft::default().assign_stage(4, 2).unwrap();
        let mut f = crate::flight::Flight::try_new(&c).unwrap();
        assert_eq!(f.control_surfaces().count(), 4);
        assert!(f.control_surfaces().all(|control| {
            control.angle == 0. && f.display_group().instances[control.slot].movable_panel()
        }));
        f.launch();
        assert_eq!(f.control_surfaces().count(), 0);
    }

    #[test]
    fn t07_survey_control_pose_follows_flex_and_the_root_hinge() {
        use crate::flight::Deflection;
        let report = Craft::decode(FIXTURE).unwrap().check();
        let mut frame = Airframe::new(&report);
        let props = frame.properties(&report.stages().unwrap());
        let row = props.stack;
        let panel = *frame.stacks[row].panels.iter().find(|p| p.movable).unwrap();
        let site = frame.stacks[row].sites[panel.site].center;
        let mount = PartPose::new(
            site,
            Deflection {
                translation: Vec3::new(0.01, -0.08, 0.025),
                rotation: Vec3::new(-0.14, 0.1, 0.05),
            },
        );
        frame.reposition(
            row,
            panel.site,
            mount.point(site),
            mount.direction(panel.chord),
            mount.direction(panel.normal),
        );
        let command = Vec3::new(0.8, -0.2, 0.);
        let surface = frame
            .control_surfaces(row, props.center, command)
            .next()
            .unwrap();
        let moving = surface.pose(mount);
        // The entire bearing line must remain in place during deflection.
        let wing = report.instances()[panel.site].wing.unwrap();
        for at in [-0.5, 0.5] {
            let p = site
                + panel.chord * (0.25 * wing.root())
                + panel.normal.cross(panel.chord) * (wing.span() * at);
            assert!((moving.point(p) - mount.point(p)).len() < 1e-12);
        }
        // Positive pitch turns the chord towards the commanded torque.
        let arm = mount.point(site + panel.pressure) - props.center;
        let delta = moving.direction(panel.chord) - mount.direction(panel.chord);
        assert!(arm.cross(delta).dot(command) > 0.01);
        assert!((moving.direction(panel.chord).len() - 1.).abs() < 1e-12);
    }

    #[test]
    fn t07_survey_uniform_flow_matches_two_physical_stations() {
        let report = Craft::decode(FIXTURE).unwrap().check();
        let frame = Airframe::new(&report);
        let props = frame.properties(&report.stages().unwrap());
        let stack = &frame.stacks[props.stack];
        for p in &stack.panels {
            let member = stack.sites[p.site].center - props.center;
            for mach in [0.18, 0.8, 1.05, 3.] {
                for degrees in [-170_f64, -32., -16., -4., 0., 7., 16., 28., 80., 150.] {
                    let (s, c) = degrees.to_radians().sin_cos();
                    let v = (p.chord * c + p.normal * s) * (340. * mach);
                    for fins in [Vec3::ZERO, Vec3::X, Vec3::Y * -0.6] {
                        // Spin about the actual deflected quarter-chord line.
                        // Both stations then see identical velocity, providing
                        // an independent input to the two-station solve.
                        let pose = p.control(member, Vec3::ZERO, fins).pose(PartPose::IDENTITY);
                        let middle = pose.point(member + p.pressure);
                        let spin = pose.direction(p.line).normalized() * 0.75;
                        let run = |velocity, omega| {
                            let mut total = Loads::default();
                            let mut sites = vec![Loads::default(); report.instances().len()];
                            let mut watts = vec![0.; report.instances().len()];
                            let mut stalled = 0;
                            let flow = Flow {
                                velocity,
                                omega,
                                fins,
                                density: 1.2,
                                inverse_sound: 1. / 340.,
                            };
                            p.resolve(
                                flow,
                                member,
                                &mut total,
                                Some(&mut Readings {
                                    entry: None,
                                    sites: &mut sites,
                                    watts: &mut watts,
                                    stalled: &mut stalled,
                                }),
                            );
                            (total, sites[p.site], watts[p.site], stalled)
                        };
                        let (a, ma, wa, sa) = run(v, Vec3::ZERO);
                        let (b, mb, wb, sb) = run(v - spin.cross(middle), spin);
                        let scale = 1. + p.area * v.dot(v);
                        assert!(
                            (a.force - b.force).len() + (a.torque - b.torque).len() < 1e-12 * scale
                        );
                        assert!(
                            (ma.force - mb.force).len() + (ma.torque - mb.torque).len()
                                < 1e-12 * scale
                        );
                        assert!((wa - wb).abs() < 1e-12 * (1. + wa) && sa == sb);
                    }
                }
            }
        }
    }

    #[test]
    fn t07_survey_panel_spin_power_forecast_and_flex() {
        let report = Craft::decode(FIXTURE).unwrap().check();
        let mut frame = Airframe::new(&report);
        let props = frame.properties(&report.stages().unwrap());
        let row = props.stack;
        let slot = frame.stacks[row].panels[0].site;
        let center = frame.stacks[row].sites[slot].center + Vec3::Z * 0.2;
        let chord = (Vec3::Y + Vec3::Z * 0.1).normalized();
        frame.reposition(row, slot, center, chord, Vec3::Z);
        frame.refresh_exposure(row);
        let mut copy = Airframe::default();
        let mut copied_props = props;
        copy.copy_active(&frame, &mut copied_props);
        for (v, omega) in [
            (Vec3::ZERO, Vec3::Y * 7.),
            (Vec3::Y * 48. + Vec3::Z * 3., Vec3::X * 0.32),
            (Vec3::Y * (-62.), Vec3::Y * 1.3),
            (Vec3::X * 26., Vec3::ZERO),
        ] {
            let flow = Flow {
                density: 1.,
                inverse_sound: 1. / 340.,
                velocity: v,
                omega,
                fins: Vec3::X * 0.4,
            };
            let mut sites = vec![Loads::default(); report.instances().len()];
            let mut watts = vec![0.; report.instances().len()];
            let mut stalled = 0;
            let total = frame.loads(
                props,
                Gear::Stowed,
                flow,
                Some(Readings {
                    entry: None,
                    sites: &mut sites,
                    watts: &mut watts,
                    stalled: &mut stalled,
                }),
            );
            let predicted = copy.loads(copied_props, Gear::Stowed, flow, None);
            assert_eq!(
                (total.force, total.torque),
                (predicted.force, predicted.torque)
            );
            let (mut force, mut torque) = (Vec3::ZERO, Vec3::ZERO);
            for (i, site) in frame.stacks[row].sites.iter().enumerate() {
                force = force + sites[i].force;
                torque =
                    torque + sites[i].torque + (site.center - props.center).cross(sites[i].force);
                assert!(watts[i] >= 0.);
            }
            let loss = -v.dot(force) - omega.dot(torque);
            assert!(loss > 0. && (watts.iter().sum::<f64>() - loss).abs() < 1e-10 * loss.max(1.));
            assert!((total.force - force).len() + (total.torque - torque).len() < 1e-8);
        }
    }
}
