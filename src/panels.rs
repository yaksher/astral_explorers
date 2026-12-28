//! Physically mounted game wing panels. +Y follows the chord,
//! +Z points outboard and +X is the local normal. Integral engine fins
//! use the independently calibrated short-fin law in strips.rs.
use super::{ControlSurface, Flow, Hinges, Loads, Readings, Vec3};
use crate::craft::{Wing, WingControl};
use std::f64::consts::PI;

/// One aggregate bit. The low nibble is reserved for integral engine fins.
pub(super) const PANEL_STALL: u8 = 1 << 4;

/// Shared with the conservative force estimate used by flight stepping.
pub(super) const MAX_COEFFICIENT: f64 = 2.5;

fn smooth(t: f64) -> f64 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

#[path = "panels/section.rs"]
mod section;
use section::Section;

struct Response {
    slope: f64,
    bias: f64,
    profile: f64,
    wave_drag: f64,
    induced: f64,
    stall: f64,
    shock: f64,
    moment: f64,
}

/// Baked panel response shared by flight, wind tests and the section editor.
/// Work in sine space to avoid an inverse trig function at each strip.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Polar {
    section: Option<Section>,
    inv_section: f64,
    slope: f64,
    induced: f64,
    edge_cos: f64,
    edge_sin: f64,
    wave_peak: f64,
    vortex: f64,
}

impl Polar {
    pub fn new(wing: Wing) -> Self {
        // The nominal mirror pair excludes the fuselage gap. This is a panel
        // property, not a search for neighboring panels or a downwash solve.
        let span = wing.span();
        let sweep = wing.sweep_offset();
        let ar = (2. * span * span / wing.area()).clamp(0.5, 30.);
        // Authored game polar. Keep the unswept Survey's 2:3 tip/root
        // taper at e=0.8. Penalize unequal span loading quadratically away
        // from there, including reverse taper. Sweep reduces both the
        // section slope and span efficiency by the mid-chord cosine.
        let taper = (wing.root() - wing.tip()) / (wing.root() + wing.tip());
        let cosine = span / span.hypot(sweep);
        let e = 0.8 * (1. - 0.35 * (taper - 0.2).powi(2)) * cosine;
        let induced = 1. / (PI * e * ar);
        let section = 2. * PI * cosine;
        // The slider sweeps the mid-chord. The leading edge also recedes
        // as chord decreases. Keep the sign for sideslip and forward sweep.
        let setback = sweep + 0.5 * (wing.root() - wing.tip());
        let length = span.hypot(setback);
        let edge_cos = span / length;
        let edge_sin = setback / length;
        // Bound the effective thickness ratio for very short custom chords.
        // Thin-section wave drag scales with its square. Only aft-swept,
        // tapered edges build a coherent pair of leading-edge vortices.
        let thickness = (wing.width() * span / wing.area()).min(0.15);
        Self {
            section: wing.airfoil.map(|foil| Section::bake(foil, edge_cos)),
            inv_section: section.recip(),
            slope: section / (1. + section * induced),
            induced,
            edge_cos,
            edge_sin,
            wave_peak: (2. * thickness * edge_cos).powi(2),
            vortex: smooth((edge_sin - 0.5) * 2.5) * smooth(1.5 * taper),
        }
    }

    /// Lift and drag coefficients and separation flag for a panel with
    /// no sideslip or spin. Incidence in radians, positive toward local +X.
    #[inline]
    pub fn sample(&self, incidence: f64, mach: f64) -> (f64, f64, bool) {
        let (lift, drag, _, stalled) = self.sample_with_moment(incidence, mach);
        (lift, drag, stalled)
    }

    /// CL, CD, nose-up Cm about the moving aerodynamic center, and stall.
    /// Scale Cm by dynamic pressure, area and mean aerodynamic chord.
    #[inline]
    pub fn sample_with_moment(&self, incidence: f64, mach: f64) -> (f64, f64, f64, bool) {
        let (sine, cosine) = incidence.sin_cos();
        self.coefficients(sine, cosine, mach, 0.)
    }

    /// Weight of the supersonic lift law at zero sideslip.
    pub fn supersonic_fraction(&self, incidence: f64, mach: f64) -> f64 {
        let (sine, cosine) = incidence.sin_cos();
        section::supersonic_fraction(mach * (sine * sine + (cosine * self.edge_cos).powi(2)).sqrt())
    }

    // Keep the intermediate polar in registers. Spinning wings evaluate
    // it twice in the force loop, including the heat and moment paths.
    #[inline(always)]
    fn response(&self, normal_sq: f64, mach: f64) -> Response {
        if let Some(section) = self.section {
            return section.response(normal_sq, self.inv_section, self.induced);
        }
        // Preserve the calibrated stock section below the blend. At
        // high speed use the same finite-span linear limit as a drawn
        // symmetric section, including its lift-dependent wave drag.
        let mut r = Response {
            slope: self.slope,
            bias: 0.,
            profile: 0.014,
            wave_drag: 0.,
            induced: self.induced,
            stall: 0.27564,
            shock: 0.,
            moment: 0.,
        };
        if normal_sq > 0.65 * 0.65 {
            // At the upper edge both blends are exactly one. The same
            // denominator gives inverse lift slope and induced drag.
            if normal_sq >= section::SUPERSONIC_SQ {
                let (inv_supersonic, _) = section::inverse_supersonic(self.inv_section, normal_sq);
                r.induced += inv_supersonic;
                r.slope = r.induced.recip();
                r.shock = 1.;
            } else {
                let normal = normal_sq.sqrt();
                r.shock = smooth((normal - 0.65) * 2.5);
                r.slope = self.slope / (1. + 0.12 * (normal - 0.7).clamp(0., 0.5));
                if normal > 0.8 {
                    let mix = section::supersonic_fraction(normal);
                    let (inverse, _) = section::inverse_supersonic(self.inv_section, normal_sq);
                    r.slope = (1. - mix) * r.slope + mix / (inverse + self.induced);
                    r.induced += mix * inverse;
                }
            }
            let wave = r.shock / (1. + (mach - 1.05).max(0.).powi(2));
            r.wave_drag = self.wave_peak * wave;
            r.stall -= 0.0576 * wave;
        }
        r
    }

    #[inline(always)]
    fn coefficients(
        &self,
        sine: f64,
        cosine: f64,
        mach: f64,
        span_mach: f64,
    ) -> (f64, f64, f64, bool) {
        let across = mach * cosine * self.edge_cos + span_mach * self.edge_sin;
        let normal_sq = across * across + (mach * sine).powi(2);
        let response = self.response(normal_sq, mach);
        let slope = response.slope;
        // Fade the camber offset toward broadside. Reverse flow sees the
        // same symmetric plate law as stock, without camber or vortex lift.
        let effective = sine + response.bias * cosine.max(0.);
        let x = effective.abs().min(1.);
        let vortex = if cosine > 0. {
            self.vortex * (1. - response.shock)
        } else {
            0.
        };
        let stall = response.stall + 0.19 * vortex;
        let stalled = x > stall;
        let (attached_or_plate, separation) = if !stalled {
            let z = x / stall;
            let lift = slope * x * (1. - z * z / 3.);
            // Separation and vortex terms vanish on this branch, including
            // in attached reverse flow. Still enforce the force bound.
            if vortex == 0. {
                let drag = response.profile
                    + response.wave_drag * cosine * cosine
                    + response.induced * lift * lift;
                let moment = response.moment.clamp(-0.25, 0.25) * cosine.max(0.).powi(2);
                return Self::bounded(lift.copysign(effective * cosine), drag, moment, false);
            }
            (lift, 0.)
        } else {
            let mix = smooth((x - stall) / 0.15);
            let peak = (2. / 3.) * slope * stall;
            (
                peak * (1. - mix) + mix * (1.15 * sine.abs() * cosine.abs()),
                mix,
            )
        };
        // Polhamus-style vortex increment acts normal to the panel. Its
        // projection adds both lift and drag. Shed it into the plate law
        // through the same stall blend as the potential-flow component.
        let extra = 2.8 * vortex * x * x * (1. - separation);
        let cl = (attached_or_plate + extra * cosine.abs()).copysign(effective * cosine);
        // Supersonic lift-dependent wave drag belongs to attached flow.
        let induced = response.induced + (self.induced - response.induced) * separation;
        let cd = response.profile
            + response.wave_drag * cosine * cosine
            + induced * attached_or_plate * attached_or_plate
            + separation * 1.15 * sine * sine
            + extra * x;
        // Only forward attached flow carries a camber moment. Limit
        // extreme hand-drawn slopes outside the linear theory's range.
        let cm = response.moment.clamp(-0.25, 0.25) * (1. - separation) * cosine.max(0.).powi(2);
        Self::bounded(cl, cd, cm, stalled)
    }

    #[inline(always)]
    fn bounded(cl: f64, cd: f64, cm: f64, stalled: bool) -> (f64, f64, f64, bool) {
        let magnitude_sq = cl * cl + cd * cd;
        if magnitude_sq > MAX_COEFFICIENT * MAX_COEFFICIENT {
            let scale = MAX_COEFFICIENT / magnitude_sq.sqrt();
            return (cl * scale, cd * scale, cm * scale, stalled);
        }
        (cl, cd, cm, stalled)
    }
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
struct Strip {
    /// Fraction of the root-to-tip pressure line relative to its centroid.
    offset: f64,
    area: f64,
}

#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
pub(super) struct Panel {
    pub site: usize,
    pub movable: bool,
    // Zero for fixed and all-moving panels. Otherwise this is the
    // equivalent incidence per radian of trailing-edge motion.
    aileron_gain: f64,
    pub locked: bool,
    pub(super) throw: f64,
    pub(super) deflection: f64,
    // Last accepted hinge demand, independent of subsequent flex.
    #[serde(skip)]
    pub(super) target: Option<f64>,
    area: f64,
    polar: Polar,
    mass: crate::inertia::PanelMass,
    chord: Vec3,
    normal: Vec3,
    span_axis: Vec3,
    hinge: f64,
    setback: f64,
    strips: [Strip; 2],
    /// Neutral pressure centroid and root-to-tip quarter-chord vector.
    pressure: Vec3,
    line: Vec3,
}

/// The hinge follows the swept 75% chord line to the outboard end.
/// Any point on the axis works, including the extrapolated root.
pub(super) fn aileron_axis(
    site: Vec3,
    chord: Vec3,
    span: Vec3,
    root: f64,
    length: f64,
    sweep: f64,
    taper: f64,
) -> (Vec3, Vec3) {
    let offset = 0.5 - Wing::AILERON_HINGE;
    let pivot = site + chord * (root * offset) - span * (0.5 * length);
    let direction = span * length - chord * (sweep + offset * taper);
    (pivot, direction.normalized())
}

impl Panel {
    pub fn new(site: usize, wing: Wing, chord: Vec3, normal: Vec3) -> Self {
        let (root, tip, span) = (wing.root(), wing.tip(), wing.span());
        // For a linear chord, two-point Gauss integration is exact for
        // area and its first two moments. Each station gets its own chord.
        let mass = crate::inertia::PanelMass::new(wing);
        let half_step = 0.5 / 3f64.sqrt();
        let strips = [0.5 - half_step, 0.5 + half_step].map(|u| Strip {
            offset: u - mass.centroid,
            area: 0.5 * span * (root + (tip - root) * u),
        });
        // The outer Gauss station lies on the hinged span. Weight its
        // incidence change by the actual tapered area under the aileron.
        let aileron_gain = if wing.control == WingControl::Aileron {
            let (a, b) = (Wing::AILERON_START, Wing::AILERON_END);
            let area = span * (b - a) * (root + 0.5 * (a + b) * (tip - root));
            let hinge = span.hypot(mass.sweep + (0.5 - Wing::AILERON_HINGE) * (root - tip));
            // Gameplay effectiveness of a quarter-chord flap before sweep.
            0.60 * (span / hinge) * area / strips[1].area
        } else {
            0.
        };
        let mut panel = Self {
            site,
            area: wing.area(),
            movable: wing.movable(),
            aileron_gain,
            locked: false,
            throw: super::MAX_THROW,
            deflection: 0.,
            target: None,
            polar: Polar::new(wing),
            mass,
            hinge: 0.25 * root,
            setback: mass.sweep + 0.25 * (root - tip),
            strips,
            chord: Vec3::ZERO,
            normal: Vec3::ZERO,
            span_axis: Vec3::ZERO,
            pressure: Vec3::ZERO,
            line: Vec3::ZERO,
        };
        panel.reorient(chord, normal);
        panel
    }

    pub fn inertia(&self) -> crate::inertia::Tensor {
        self.mass.tensor(self.chord, self.span_axis)
    }

    pub fn reorient(&mut self, chord: Vec3, normal: Vec3) {
        // Fresh authored transforms and live flex use the same basis.
        let span = normal.cross(chord).normalized();
        self.span_axis = span;
        self.chord = chord;
        self.normal = chord.cross(span);
        self.line = span * self.mass.span - chord * self.setback;
        let root = chord * self.hinge - span * (0.5 * self.mass.span);
        self.pressure = root + self.line * self.mass.centroid;
    }

    // Sample the approach velocity once at the quarter-chord centroid.
    // Moving the resultant to local mid-chord changes both the centroid
    // and the pressure line of a tapered panel. Always use velocity at
    // the new arm for force, torque, dissipated work and heat.
    #[inline(always)]
    fn pressure_line(
        &self,
        flow: Flow,
        chord: Vec3,
        normal: Vec3,
        middle: Vec3,
        line: Vec3,
    ) -> (Vec3, Vec3) {
        let v = if flow.omega == Vec3::ZERO {
            flow.velocity
        } else {
            flow.velocity + flow.omega.cross(middle)
        };
        let across =
            v.dot(chord) * self.polar.edge_cos + v.dot(self.span_axis) * self.polar.edge_sin;
        let mn2 = (across * across + v.dot(normal).powi(2)) * flow.inverse_sound.powi(2);
        if mn2 <= 0.8 * 0.8 {
            return (middle, line);
        }
        let mix = if mn2 >= 1.2 * 1.2 {
            1.
        } else {
            section::supersonic_fraction(mn2.sqrt())
        };
        let shift = chord * mix;
        let taper = self.setback - self.mass.sweep;
        (
            middle - shift * (self.hinge - taper * self.mass.centroid),
            line + shift * taper,
        )
    }

    /// Estimate the per-axis torque per unit input in attached flow near trim.
    /// The mixer uses the mechanical mount. The aerodynamic lever moves
    /// with Mach. Spanwise flow produces no lift.
    pub(super) fn authority(&self, member: Vec3, flow: Flow) -> Vec3 {
        let mut mount = member + self.pressure;
        let (mut middle, line) =
            self.pressure_line(flow, self.chord, self.normal, mount, self.line);
        if self.aileron_gain > 0. {
            middle = middle + line * self.strips[1].offset;
            mount = mount + self.line * self.strips[1].offset;
        }
        let axis = middle.cross(self.normal);
        let mixer = mount.cross(self.normal);
        let v = flow.velocity + flow.omega.cross(middle);
        let u = v.dot(self.chord);
        let w = v.dot(self.normal);
        let speed2 = u * u + w * w;
        let across = u * self.polar.edge_cos + v.dot(self.span_axis) * self.polar.edge_sin;
        let normal_sq = (across * across + w * w) * flow.inverse_sound.powi(2);
        let r = self
            .polar
            .response(normal_sq, speed2.sqrt() * flow.inverse_sound);
        let slope = r.slope * (1. - (r.bias / r.stall).powi(2)).max(0.);
        let area = if self.aileron_gain > 0. {
            self.strips[1].area * self.aileron_gain
        } else {
            self.area
        };
        let gain = self.mixer(mixer);
        let lift = 0.5 * flow.density * speed2 * area * slope;
        Vec3::new(axis.x * gain.x, axis.y * gain.y, axis.z * gain.z) * (lift * self.throw)
    }

    // The outboard strip keeps full roll travel. Pitch and yaw fade as
    // the chordwise arm approaches zero. Only the combined travel clips.
    fn mixer(&self, lever: Vec3) -> Vec3 {
        let mut gain = lever * lever.len().max(0.25).recip();
        if self.aileron_gain > 0. {
            gain.y = lever.y / lever.y.abs().max(0.25);
        }
        gain
    }

    /// Signed rotation around the outboard span (+Z). Positive incidence
    /// turns the chord (+Y) toward the normal (+X), a negative rotation.
    fn target_for(&self, middle: Vec3, command: Vec3) -> f64 {
        let middle = if self.aileron_gain > 0. {
            middle + self.line * self.strips[1].offset
        } else {
            middle
        };
        // Mix by the actual moment in the assembly frame. Opposite sides
        // pitch together and roll against each other. An ineffective axis
        // fades out near the center of mass.
        let axis = middle.cross(self.normal);
        let request = command.dot(self.mixer(axis)).clamp(-1., 1.);
        -request * self.throw
    }

    fn angle(&self, middle: Vec3, hinges: Hinges) -> f64 {
        if !self.movable || self.locked {
            return 0.;
        }
        // A frozen pose already has its hinge angle. Only mix a new
        // demand when an actuator can advance or settle.
        if hinges.travel == 0. {
            return self.deflection;
        }
        hinges.approach(self.deflection, self.target_for(middle, hinges.command))
    }

    pub(super) fn advance(&mut self, member: Vec3, hinges: Hinges) {
        if self.locked {
            self.deflection = 0.;
            self.target = None;
        } else if hinges.travel > 0. {
            let target = self.target_for(member + self.pressure, hinges.command);
            self.deflection = hinges.approach(self.deflection, target);
            self.target = Some(target);
        }
    }

    pub fn control(&self, site: Vec3, center: Vec3, command: Hinges) -> ControlSurface {
        let aileron = self.aileron_gain > 0.;
        let (pivot, span) = if aileron {
            aileron_axis(
                site,
                self.chord,
                self.span_axis,
                self.hinge * 4.,
                self.mass.span,
                self.mass.sweep,
                (self.setback - self.mass.sweep) * 4.,
            )
        } else {
            (site + self.chord * self.hinge, self.span_axis)
        };
        ControlSurface {
            slot: self.site,
            aileron,
            angle: self.angle(site - center + self.pressure, command),
            locked: self.locked,
            pivot,
            span,
        }
    }

    // At zero spin with neutral hinges the entire wing is one station.
    // Its arm affects the moment only. These are all the inputs to force
    // and stall at a fixed wind, including spanwise flow at a swept edge.
    pub(super) fn same_neutral_force(&self, other: &Self) -> bool {
        self.area == other.area
            && self.chord == other.chord
            && self.normal == other.normal
            && self.span_axis == other.span_axis
            && self.polar == other.polar
    }

    #[inline(always)]
    pub fn resolve(
        &self,
        flow: Flow,
        member: Vec3,
        total: &mut Loads,
        mut parts: Option<&mut Readings<'_>>,
    ) -> bool {
        let mut any_stall = false;
        let middle = member + self.pressure;
        let angle = self.angle(middle, flow.fins);
        let flap = self.aileron_gain > 0. && angle != 0.;
        let (chord, normal, middle, line) = if angle != 0. && !flap {
            let (s, c) = angle.sin_cos();
            let chord = self.chord * c - self.normal * s;
            // Rotate every pressure point with the blade about the fixed
            // spanwise bearing. Only the chordwise tip setback has to turn.
            let delta = (self.chord - chord) * self.setback;
            (
                chord,
                self.normal * c + self.chord * s,
                middle + delta * self.mass.centroid,
                self.line + delta,
            )
        } else {
            (self.chord, self.normal, middle, self.line)
        };
        let (middle, line) = self.pressure_line(flow, chord, normal, middle, line);
        // One station suffices at uniform incidence and velocity. Integrate
        // both halves in spin or with a trailing-edge deflection. Keep the
        // strip loop together so force-only callers drop all work on heat
        // and moments, even when both stations participate.
        let uniform = !flap && flow.omega == Vec3::ZERO;
        let (v, delta) = if uniform || flap {
            (flow.velocity, Vec3::ZERO)
        } else {
            (
                flow.velocity + flow.omega.cross(middle),
                flow.omega.cross(line),
            )
        };
        let strips = [Strip {
            area: self.area,
            offset: 0.,
        }];
        let stations = if uniform {
            &strips[..]
        } else {
            &self.strips[..]
        };
        for (i, &strip) in stations.iter().enumerate() {
            let arm = if uniform {
                middle
            } else {
                middle + line * strip.offset
            };
            let velocity = if uniform {
                v
            } else if flap {
                flow.velocity + flow.omega.cross(arm)
            } else {
                v + delta * strip.offset
            };
            // Only the outer strip sees the aileron. Its pressure point
            // remains on the fixed wing's line.
            let (chord, normal) = if flap && i == 1 {
                let (s, c) = (angle * self.aileron_gain).sin_cos();
                (chord * c - normal * s, normal * c + chord * s)
            } else {
                (chord, normal)
            };
            let u = velocity.dot(chord);
            let w = velocity.dot(normal);
            let v2 = u * u + w * w;
            if v2 < 1e-16 {
                continue;
            }
            let speed = v2.sqrt();
            let inv_speed = speed.recip();
            let (cl, cd, cm, stalled) = self.polar.coefficients(
                -w * inv_speed,
                u * inv_speed,
                speed * flow.inverse_sound,
                velocity.dot(self.span_axis) * flow.inverse_sound,
            );
            any_stall |= stalled;
            // Lift direction (-w,u) is orthogonal to the local projected flow;
            // drag (-u,-w) is antiparallel. Neither adds mechanical power.
            let q_over_v = 0.5 * flow.density * strip.area * speed;
            let force =
                chord * (q_over_v * (-w * cl - u * cd)) + normal * (q_over_v * (u * cl - w * cd));
            total.apply(arm, force);
            let mut loss = q_over_v * cd * v2;
            if cm != 0. {
                let station = self.mass.centroid + strip.offset;
                let length = 4. * (self.hinge - (self.setback - self.mass.sweep) * station);
                // Positive nose-up is chord cross normal, i.e. -span.
                let mut torque = self.span_axis * (-cm * q_over_v * speed * length);
                let work = torque.dot(flow.omega);
                // A pitch-up can draw energy from the translational drag.
                // Reserve at least half the loss for dissipation even in
                // very rapid spin, where the static polar ceases to apply.
                if work > 0.5 * loss {
                    torque = torque * (0.5 * loss / work);
                    loss *= 0.5;
                } else {
                    loss -= work;
                }
                total.torque = total.torque + torque;
                if let Some(out) = &mut parts {
                    let site = &mut out.sites[self.site];
                    site.torque = site.torque + torque;
                }
            }
            if let Some(out) = &mut parts {
                out.sites[self.site].apply(arm - member, force);
                out.absorb(self.site, v2, loss, 0.032, || {
                    // Chord and normal follow the moving panel. In the
                    // material frame these are still +Y and +X. Each
                    // Gauss station heats its own half of the span (+Z
                    // outboard). The uniform-flow shortcut represents
                    // both stations with their original area weights.
                    let outer = if strip.offset == 0. {
                        self.strips[1].area / self.area
                    } else {
                        f64::from(strip.offset > 0.)
                    };
                    let mut q = super::windward(Vec3::new(w * w.abs(), u * u.abs(), 0.));
                    for i in 0..4 {
                        let pair = q[i] + q[i + 4];
                        q[i + 4] = pair * outer;
                        q[i] = pair - q[i + 4];
                    }
                    q
                });
            }
        }
        if any_stall && let Some(out) = parts {
            *out.stalled |= PANEL_STALL;
        }
        any_stall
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
        control: WingControl::Fixed,
        airfoil: None,
    };
    const TRIANGLE: Wing = Wing {
        root_cm: 400,
        tip_cm: 0,
        ..RECTANGLE
    };

    #[test]
    fn paired_ailerons_bank_without_pitch_or_net_lift() {
        let tunnel = |control: &str| {
            let design = format!("KSP18 0 0 Ba 0,90,0,m2,0,0,wa[w:500:240:160:0:{control}]");
            Tunnel::new(&Craft::decode(&design).unwrap().check()).unwrap()
        };
        let mut pair = tunnel("aileron");
        let mut fins = tunnel("true");
        let mut fixed = tunnel("false");
        for mach in [0.3, 2.] {
            let w = Wind {
                mach,
                roll: PI / 2.,
                control: 1.,
                ..Wind::default()
            };
            let trim = fixed.sample(0, w).unwrap();
            let neutral = pair.sample(0, Wind { control: 0., ..w }).unwrap();
            assert_eq!(neutral.force, trim.force);
            assert_eq!(neutral.moment, trim.moment);
            assert!(pair.control_surfaces().all(|c| c.aileron && c.angle == 0.));
            let mut roll = 0.;
            for roll_control in [1., -1.] {
                let w = Wind {
                    roll_control,
                    control: 0.,
                    ..w
                };
                let sample = pair.sample(0, w).unwrap();
                let moment = sample.moment.y * roll_control;
                assert!(moment > 1. && moment < fins.sample(0, w).unwrap().moment.y * roll_control);
                assert!(sample.drag > trim.drag && sample.drag.is_finite());
                assert!((sample.lift - trim.lift).abs() < 1e-8);
                assert!((sample.pitch - trim.pitch).abs() < 1e-8);
                let mut wings = pair.control_surfaces().map(|c| {
                    assert!((c.angle.abs().to_degrees() - 15.).abs() < 1e-10);
                    pair.sites().nth(c.slot).unwrap().force.z
                });
                let a = wings.next().unwrap();
                let b = wings.next().unwrap();
                assert!(a.abs() > 1. && (a + b).abs() < 1e-8);
                if roll_control > 0. {
                    roll = moment;
                } else {
                    assert!((moment - roll).abs() < 1e-8);
                }
            }
        }
        for roll_control in [1.1, f64::NAN] {
            assert!(
                pair.sample(
                    0,
                    Wind {
                        roll_control,
                        ..Wind::default()
                    }
                )
                .is_err()
            );
        }
    }

    #[test]
    fn paired_ailerons_pitch_together_and_clip_combined_travel() {
        let c =
            Craft::decode("KSP18 0 0 BaBaBa 2,90,0,m2,0,0,wa[w:250:140:80:10:aileron]").unwrap();
        let mut tunnel = Tunnel::new(&c.check()).unwrap();
        for mach in [0.3, 2.] {
            for control in [-1., 1.] {
                let wind = Wind {
                    mach,
                    control,
                    roll: PI / 2.,
                    ..Wind::default()
                };
                let pitch = tunnel.sample(0, wind).unwrap();
                assert!(control * pitch.pitch > 1., "{mach} {}", pitch.pitch);
                assert!(pitch.moment.y.abs() < 1e-7);
                {
                    let mut angles = tunnel.control_surfaces().map(|c| c.angle);
                    let a = angles.next().unwrap();
                    let b = angles.next().unwrap();
                    assert!(a.abs() > 0.01 && (a + b).abs() < 1e-8);
                }
                tunnel
                    .sample(
                        0,
                        Wind {
                            roll_control: 1.,
                            ..wind
                        },
                    )
                    .unwrap();
                assert!(
                    tunnel
                        .control_surfaces()
                        .all(|c| c.angle.abs().to_degrees() <= 15.00001)
                );
            }
        }
    }

    #[test]
    fn swept_aileron_turns_about_both_ends_of_the_trailing_hinge() {
        let wing = Wing {
            control: WingControl::Aileron,
            sweep_deg: 30,
            ..TRIANGLE
        };
        let mut panel = Panel::new(0, wing, Vec3::Y, Vec3::X);
        let site = Vec3::Z * 3.;
        let flow = Flow {
            density: 1.,
            velocity: Vec3::Y * 80.,
            inverse_sound: 1. / 340.,
            omega: Vec3::ZERO,
            fins: Vec3::Y.into(),
        };
        let authority = panel.authority(site, flow);
        // A swept blade has an aft arm as well as a lateral arm.
        assert!(authority.y > 0. && authority.x == 0. && authority.z > 0.);
        let control = panel.control(site, Vec3::ZERO, flow.fins);
        let pose = control.pose(PartPose::IDENTITY);
        for t in [Wing::AILERON_START, Wing::AILERON_END] {
            let chord = wing.root() * (1. - t);
            let pivot = Vec3::new(0., -t * wing.sweep_offset() - 0.25 * chord, t * wing.span());
            assert!((pose.point(pivot) - pivot).len() < 1e-12);
            let edge = pivot - Vec3::Y * (0.25 * chord);
            assert!((pose.point(edge) - edge).len() > 0.001);
        }
        assert!(panel.target.is_none());
        panel.advance(site, Hinges::after(Vec3::Y, 1. / 60.));
        assert_eq!(panel.target, Some(control.angle));
        assert!((panel.deflection.abs().to_degrees() - 6.).abs() < 1e-9);
        panel.locked = true;
        panel.advance(site, flow.fins);
        assert!(panel.target.is_none());
        assert_eq!(panel.control(site, Vec3::ZERO, flow.fins).angle, 0.);
    }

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
                    fins: Default::default(),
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
            control: WingControl::Movable,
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
    fn t07_airfoil_pitch_couple_preserves_energy_and_member_loads_in_spin() {
        let panel = Panel::new(
            0,
            Wing {
                airfoil: Some(crate::craft::Airfoil::CAMBERED),
                ..RECTANGLE
            },
            Vec3::Y,
            Vec3::X,
        );
        // Place the low-speed pressure line on the rotation axis.
        // Every strip sees 100 m/s, so drag power is independent of rate.
        let member = Vec3::ZERO - panel.pressure;
        let (_, cd, cm, _) = panel.polar.sample_with_moment(0., 0.3);
        let drag_power = 0.6 * 100_f64.powi(3) * panel.area * cd;
        let pitch = -0.6 * 100_f64.powi(2) * panel.area * RECTANGLE.root() * cm;
        assert!(pitch > 0.);
        for rate in [-200., -0.1, 0., 0.1, 200.] {
            let flow = Flow {
                density: 1.2,
                inverse_sound: 0.003,
                omega: Vec3::Z * rate,
                velocity: Vec3::Y * 100.,
                fins: Default::default(),
            };
            let mut total = Loads::default();
            let mut sites = [Loads::default()];
            let mut watts = [0.];
            panel.resolve(
                flow,
                member,
                &mut total,
                Some(&mut Readings {
                    entry: None,
                    sites: &mut sites,
                    watts: &mut watts,
                    stalled: &mut 0,
                }),
            );
            let mut prediction = Loads::default();
            panel.resolve(flow, member, &mut prediction, None);
            assert_eq!(
                (total.force, total.torque),
                (prediction.force, prediction.torque)
            );
            assert_eq!(total.force, sites[0].force);
            assert!((sites[0].torque + member.cross(total.force) - total.torque).len() < 1e-8);
            let expected = if rate == 200. {
                0.5 * drag_power / rate
            } else {
                pitch
            };
            assert!((total.torque.z - expected).abs() < 1e-8);
            let loss = -total.force.dot(flow.velocity) - total.torque.dot(flow.omega);
            assert!(loss >= 0.5 * drag_power - 1e-8 && (watts[0] - loss).abs() < 1e-8);
        }
    }

    #[test]
    fn t07_panel_heating_follows_the_moving_half_span() {
        use crate::{airframe::Entry, craft::structure::Structure, thermal::Thermal};
        let craft = Craft::decode("KSP18 0 0 Ba 0,90,0,1,0,0,wa[w:600:200:200:0:false]").unwrap();
        let report = craft.check();
        let props = Airframe::new(&report).properties(&report.stages().unwrap());
        let heat = Thermal::new(&report, &Structure::new(&craft, &report));
        let sample = |wing: Wing, spin: f64| {
            let panel = Panel::new(1, wing, Vec3::Y, Vec3::X);
            let flow = Flow {
                velocity: Vec3::Y * 450.,
                omega: Vec3::X * spin,
                density: 0.1,
                inverse_sound: 1. / 300.,
                fins: Default::default(),
            };
            let mut watts = [0.; 2];
            let mut zones = [[0.; 8]; 2];
            let mut load = Loads::default();
            panel.resolve(
                flow,
                Vec3::ZERO,
                &mut load,
                Some(&mut Readings {
                    sites: &mut [Loads::default(); 2],
                    watts: &mut watts,
                    entry: Some(Entry::new(&heat, props, flow.density, 288.).resolve(&mut zones)),
                    stalled: &mut 0,
                }),
            );
            let loss = -load.force.dot(flow.velocity) - load.torque.dot(flow.omega);
            assert!(watts[1] > 0. && watts[1] <= 0.4 * loss);
            assert!((zones[1].iter().sum::<f64>() - watts[1]).abs() < 1e-8);
            zones[1]
        };
        // Cancel the forward velocity at exactly one Gauss station.
        // Flip the spin and the moving station must switch sides.
        let rate = 450. * 2. * 3_f64.sqrt() / RECTANGLE.span();
        for (spin, moving) in [(rate, 0), (-rate, 4)] {
            let zones = sample(RECTANGLE, spin);
            for (i, q) in zones.into_iter().enumerate() {
                assert_eq!(q > 0., (i & 6) == (moving | 2), "{zones:?}");
            }
        }
        // The single uniform-flow sample must converge to the two
        // station result as spin vanishes, even with a pointed tip.
        for wing in [RECTANGLE, TRIANGLE] {
            let still = sample(wing, 0.);
            for (a, b) in still.into_iter().zip(sample(wing, 1e-10)) {
                assert!((a - b).abs() < 1e-6);
            }
            if wing == TRIANGLE {
                assert!(still[2] > still[6]);
            }
        }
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
                fins: Default::default(),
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
    fn t07_mach_moves_the_load_between_quarter_and_half_chord() {
        // Recover center of pressure from the measured moment, without
        // consulting the pressure model. The mount is at mid-chord.
        let incidence = 4_f64.to_radians();
        let (s, c) = incidence.sin_cos();
        for foil in [None, Some(crate::craft::Airfoil::THIN)] {
            let p = Panel::new(
                0,
                Wing {
                    airfoil: foil,
                    ..RECTANGLE
                },
                Vec3::Y,
                Vec3::X,
            );
            let sample = |m: f64| {
                let flow = Flow {
                    velocity: (Vec3::Y * c - Vec3::X * s) * (340. * m),
                    omega: Vec3::ZERO,
                    density: 1.,
                    inverse_sound: 1. / 340.,
                    fins: Default::default(),
                };
                let mut load = Loads::default();
                p.resolve(flow, Vec3::ZERO, &mut load, None);
                let x = 0.5 + load.torque.z / (2. * load.force.x);
                assert!(load.force.dot(flow.velocity) < 0.);
                x
            };
            for (m, x) in [(0.3, 0.25), (0.8, 0.25), (1., 0.375), (1.2, 0.5), (2., 0.5)] {
                assert!((sample(m) - x).abs() < 1e-12);
                assert!((sample(m + 1e-7) - sample(m - 1e-7)).abs() < 2e-7);
            }
            let slope = |m| p.polar.sample(1e-6, m).0 / 1e-6;
            let k = 1. / (PI * 6. * 0.8 * (1. - 0.35 * 0.2f64.powi(2)));
            for m in [1.2f64, 2., 5., 10.] {
                let inv = 0.25 * (m * m - 1.).sqrt() + k;
                assert!((slope(m) - inv.recip()).abs() < 1e-7);
                let (cl, cd, _) = p.polar.sample(incidence, m);
                let (cl0, cd0, _) = p.polar.sample(0., m);
                let profile = if foil.is_none() {
                    0.014
                } else {
                    p.polar.response(m * m, m).profile
                };
                assert_eq!(cl0, 0.);
                assert!((cd - profile - (cd0 - profile) * c * c - inv * cl * cl).abs() < 1e-10);
            }
            eprintln!(
                "custom={} CL/rad M0.3={:.4} M1.2={:.4} M2={:.4} M5={:.4}",
                foil.is_some(),
                slope(0.3),
                slope(1.2),
                slope(2.),
                slope(5.)
            );
        }
    }

    #[test]
    fn t07_swept_leading_edge_delays_wave_drag_and_tracks_sideslip() {
        let straight = Polar::new(RECTANGLE);
        let swept = Polar::new(Wing {
            sweep_deg: 60,
            ..RECTANGLE
        });
        let triangle = Polar::new(TRIANGLE);
        // Zero mid-chord sweep still sets a triangle's leading edge
        // back by half the root chord at the tip.
        assert!((triangle.edge_cos - 6. / 40_f64.sqrt()).abs() < 1e-12);
        let drag = |p: Polar, mach, slip| p.coefficients(0., 1., mach, slip).1;
        let base = drag(straight, 0.3, 0.);
        assert_eq!(drag(swept, 1.2, 0.), base);
        assert!(drag(straight, 0.8, 0.) > base);
        assert!(drag(straight, 1.05, 0.) > drag(triangle, 1.05, 0.));
        // A 60 degree edge meets the Mach cone at M=2. The wing
        // develops wave drag through that crossing, then it tails off.
        let sonic_edge = drag(swept, 2., 0.);
        assert!(sonic_edge > drag(swept, 5., 0.));
        assert!(sonic_edge < drag(straight, 2., 0.));
        assert!(sonic_edge > base);
        for mach in [1.3, 2., 2.1] {
            let jump = drag(swept, mach + 1e-7, 0.) - drag(swept, mach - 1e-7, 0.);
            assert!(jump.abs() < 1e-7);
        }
        let forward = Polar::new(Wing {
            sweep_deg: -60,
            ..RECTANGLE
        });
        assert!(drag(swept, 1.2, 0.5) > drag(swept, 1.2, -0.5));
        assert_eq!(drag(swept, 1.2, 0.5), drag(forward, 1.2, -0.5));
    }

    #[test]
    fn t07_delta_vortices_add_lift_and_drag_then_break_down() {
        let delta = Polar::new(Wing {
            sweep_deg: 60,
            ..TRIANGLE
        });
        let no_vortex = Polar {
            vortex: 0.,
            ..delta
        };
        let sample = |p: Polar, deg: f64, mach| p.sample(deg.to_radians(), mach);
        assert_eq!(Polar::new(TRIANGLE).vortex, 0.);
        assert_eq!(
            Polar::new(Wing {
                sweep_deg: -60,
                ..TRIANGLE
            })
            .vortex,
            0.
        );
        let (lift, drag, stalled) = sample(delta, 24., 0.3);
        let (baseline, _, separated) = sample(no_vortex, 24., 0.3);
        assert!(!stalled && separated && lift > 1.5 * baseline);
        assert_eq!(sample(delta, -24., 0.3), (-lift, drag, false));
        // At 12 degrees both have attached flow and the extra normal
        // force costs drag. At broadside and in reverse it disappears.
        let attached = sample(no_vortex, 12., 0.3);
        let vortex = sample(delta, 12., 0.3);
        assert!(vortex.0 > attached.0 && vortex.1 > attached.1);
        for (angle, mach) in [(42., 0.3), (90., 0.3), (156., 0.3), (24., 3.)] {
            assert_eq!(sample(delta, angle, mach), sample(no_vortex, angle, mach));
        }
        assert!(sample(delta, 42., 0.3).0 < lift);
        eprintln!("M0.3 24 deg delta CL={lift:.5} CD={drag:.5} without vortices CL={baseline:.5}");
    }

    #[test]
    fn t07_full_supersonic_slope_and_drag_share_the_same_denominator() {
        use crate::craft::Airfoil;
        for airfoil in [None, Some(Airfoil::CAMBERED), Some(Airfoil::THIN)] {
            let polar = Polar::new(Wing {
                sweep_deg: 45,
                airfoil,
                ..TRIANGLE
            });
            let edge = section::SUPERSONIC_SQ;
            for normal_sq in [edge.next_down(), edge, edge.next_up(), 4., 25.] {
                // Normal Mach governs the blend even in strong sideslip.
                let response = polar.response(normal_sq, 3.);
                let beta = (normal_sq - 1.).max(0.44).sqrt();
                let expected = polar.induced + polar.inv_section * (PI / 2.) * beta;
                assert_eq!(response.shock, 1.);
                assert_eq!(response.bias, 0.);
                assert_eq!(response.induced, expected);
                assert_eq!(response.slope, expected.recip());
            }
            assert_ne!(polar.response(1., 3.).slope, polar.response(edge, 3.).slope);
        }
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
                for mach in [0., 0.3, 0.65, 0.8, 1., 1.05, 1.2, 2., 5., 100.] {
                    for deg in -180..=180 {
                        let (s, c) = f64::from(deg).to_radians().sin_cos();
                        for slip in [-mach, 0., mach] {
                            let (cl, cd, _, _) = polar.coefficients(s, c, mach, slip);
                            assert!(cd > 0. && cl.hypot(cd) <= MAX_COEFFICIENT + 1e-12);
                        }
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
                    fins: Default::default(),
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
    fn t07_mach_authority_tracks_the_mixer_and_the_loaded_arm() {
        let member = Vec3::new(0., -4., 3.);
        for (control, axis) in [
            (WingControl::Movable, Vec3::Z),
            (WingControl::Aileron, Vec3::Y),
            (WingControl::Aileron, Vec3::Z),
        ] {
            for foil in [None, Some(crate::craft::Airfoil::THIN)] {
                let p = Panel::new(
                    0,
                    Wing {
                        control,
                        airfoil: foil,
                        ..RECTANGLE
                    },
                    Vec3::Y,
                    Vec3::X,
                );
                for mach in [0.3, 1., 1.2, 2., 5.] {
                    let flow = Flow {
                        velocity: Vec3::Y * (340. * mach),
                        omega: Vec3::ZERO,
                        inverse_sound: 1. / 340.,
                        density: 1.,
                        fins: Default::default(),
                    };
                    let torque = |request| {
                        let mut load = Loads::default();
                        p.resolve(
                            Flow {
                                fins: (axis * request).into(),
                                ..flow
                            },
                            member,
                            &mut load,
                            None,
                        );
                        load.torque.dot(axis)
                    };
                    let observed = (torque(1e-5) - torque(-1e-5)) / 2e-5;
                    let estimate = p.authority(member, flow).dot(axis);
                    assert!(
                        observed > 0. && (estimate / observed - 1.).abs() < 0.01,
                        "{mach} {control:?} {estimate} {observed}"
                    );
                }
            }
        }
    }

    #[test]
    fn panel_authority_matches_small_steering_inputs_near_trim() {
        let report = Craft::default().check();
        let mut frame = Airframe::new(&report);
        let props = frame.properties(&report.stages().unwrap());
        let flow = Flow {
            density: 1.2,
            inverse_sound: 1. / 340.,
            velocity: Vec3::Y * 100.,
            omega: Vec3::ZERO,
            fins: Default::default(),
        };
        let authority = frame.panel_authority(props, flow);
        for axis in [Vec3::X, Vec3::Y, Vec3::Z] {
            let moment = |fins: Vec3| {
                frame
                    .loads(
                        props,
                        Gear::Stowed,
                        Flow {
                            fins: fins.into(),
                            ..flow
                        },
                        None,
                    )
                    .torque
                    .dot(axis)
            };
            let input = axis * 1e-4;
            let slope = (moment(input) - moment(input * -1.)) / 2e-4;
            assert!(slope > 0.);
            assert!((authority.dot(axis) / slope - 1.).abs() < 0.01);
        }
        frame.lock_fins(props.stack, |_| true);
        assert_eq!(frame.panel_authority(props, flow), Vec3::ZERO);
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
            fins: Default::default(),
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
                fins: Vec3::X.into(),
                ..flow
            },
        );
        let (roll, rolled, _) = read(
            &frame,
            Flow {
                fins: Vec3::Y.into(),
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
                fins: Vec3::Y.into(),
                ..flow
            },
        )
        .0;
        assert_eq!((coast.force, coast.torque), (Vec3::ZERO, Vec3::ZERO));
        frame.advance_surfaces(props, Hinges::after(Vec3::X, 1. / 60.));
        assert!(
            tails
                .iter()
                .all(|&i| frame.panel_target(props.stack, i).is_some())
        );
        // Disable only one servo; its passive panel still takes drag.
        frame.lock_fins(props.stack, |slot| slot == tails[0]);
        assert_eq!(frame.panel_target(props.stack, tails[0]), None);
        assert!(frame.panel_target(props.stack, tails[1]).is_some());
        let (_, failed, _) = read(
            &frame,
            Flow {
                fins: Vec3::X.into(),
                ..flow
            },
        );
        assert_eq!(failed[tails[0]].force, sites[tails[0]].force);
        assert_eq!(failed[tails[1]].force, pitched[tails[1]].force);
        assert!(failed[tails[0]].force.y < 0.);
        let controls = frame
            .control_surfaces(props.stack, props.center, Vec3::X.into())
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
            .control_surfaces(row, props.center, command.into())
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
                        // Spin about the loaded line so both pressure
                        // stations see the same v as in the uniform solve.
                        let pose = p
                            .control(member, Vec3::ZERO, fins.into())
                            .pose(PartPose::IDENTITY);
                        let quarter = pose.point(member + p.pressure);
                        let chord = pose.direction(p.chord);
                        let normal = pose.direction(p.normal);
                        let span = p.span_axis;
                        let taper = p.setback - p.mass.sweep;
                        // Solve independently for the approach velocity at
                        // the reference quarter chord. The loaded line can
                        // shift slightly in the transonic band under spin.
                        let geometry = |approach: Vec3| {
                            let across = approach.dot(chord) * p.polar.edge_cos
                                + approach.dot(span) * p.polar.edge_sin;
                            let mn = across.hypot(approach.dot(normal)) / 340.;
                            let t = ((mn - 0.8) / 0.4).clamp(0., 1.);
                            let mix = t * t * (3. - 2. * t);
                            let center =
                                quarter - chord * ((p.hinge - p.mass.centroid * taper) * mix);
                            let axis = span * p.mass.span - chord * (p.setback - mix * taper);
                            (center, axis.normalized() * 0.75)
                        };
                        let (uniform, _) = geometry(v);
                        let (mut middle, mut spin) = geometry(v);
                        for _ in 0..6 {
                            (middle, spin) = geometry(v + spin.cross(quarter - middle));
                        }
                        let run = |velocity, omega| {
                            let mut total = Loads::default();
                            let mut sites = vec![Loads::default(); report.instances().len()];
                            let mut watts = vec![0.; report.instances().len()];
                            let mut stalled = 0;
                            let flow = Flow {
                                velocity,
                                omega,
                                fins: fins.into(),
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
                        let shift = (middle - uniform).cross(a.force);
                        assert!(
                            (a.force - b.force).len() + (a.torque + shift - b.torque).len()
                                < 1e-12 * scale
                        );
                        assert!(
                            (ma.force - mb.force).len() + (ma.torque + shift - mb.torque).len()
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
                fins: (Vec3::X * 0.4).into(),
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
