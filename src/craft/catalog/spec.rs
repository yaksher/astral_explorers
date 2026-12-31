//! Runtime part records. Decode and validate these once before publishing the catalogue.
use crate::craft::{Rating, Wing};
use serde::{Deserialize, Deserializer, de};

/// The assembly tab can differ from a part's physical role. For example,
/// a launch escape tower is a solid motor filed under Utility.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartCategory {
    Pods,
    FuelTanks,
    Engines,
    Control,
    Structural,
    Coupling,
    Aerodynamics,
    Ground,
    Electrical,
    Utility,
}

/// Circular rims available for a flush axial joint, independent of whether
/// a particular client loads the optional artwork.
#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum FlushEnds {
    #[default]
    None,
    Top,
    Bottom,
    Both,
}

/// Reusable socket and geometry templates shared by contact and both renderers.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case", deny_unknown_fields)]
pub enum Profile {
    Module {
        #[serde(default)]
        radial: bool,
    },
    #[serde(deserialize_with = "no_parameters")]
    Pod,
    /// A fixed body of revolution. Only a truncated tip with a
    /// dedicated fitting, such as a recovery pack seat, takes a part.
    Nose {
        #[serde(default)]
        socket: bool,
    },
    Tank {
        #[serde(default)]
        banded: bool,
    },
    #[serde(deserialize_with = "no_parameters")]
    Legs,
    Engine {
        #[serde(default)]
        cluster: bool,
    },
    #[serde(deserialize_with = "no_parameters")]
    Separator,
    Adapter {
        top_width: f32,
    },
    #[serde(deserialize_with = "no_parameters")]
    Rail,
    #[serde(deserialize_with = "no_parameters")]
    Booster,
    #[serde(deserialize_with = "no_parameters")]
    Jet,
}

// Serde otherwise discards extra fields on internally tagged unit variants.
fn no_parameters<'de, D: Deserializer<'de>>(input: D) -> Result<(), D::Error> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Empty {}
    Empty::deserialize(input).map(|_| ())
}

fn save_code<'de, D: Deserializer<'de>>(input: D) -> Result<u16, D::Error> {
    #[derive(Deserialize)]
    #[serde(
        untagged,
        expecting = "a single ASCII character or an integer from 0 to 65535"
    )]
    enum Code {
        Number(u16),
        Letter(char),
    }
    match Code::deserialize(input)? {
        Code::Number(n) => Ok(n),
        Code::Letter(c) if c.is_ascii() => Ok(c as u16),
        Code::Letter(_) => Err(de::Error::custom("part code must be ASCII")),
    }
}

#[path = "burn.rs"]
mod burn;
#[path = "intake.rs"]
mod intake;
pub use intake::{AirClass, AirEnvelope, PropInstallation};
#[path = "isp.rs"]
mod isp;
#[path = "nozzles.rs"]
mod nozzles;

fn unit_scale() -> f32 {
    1.
}
fn default_heat_limit() -> f64 {
    1100.
}
fn default_face_cd() -> f64 {
    0.82
}
fn default_side_cd() -> f64 {
    0.45
}

/// Passive landing gear. Each tyre is measured across the loaded tread.
/// Width of the whole axle and extended reach come from the module.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Undercarriage {
    pub radius: f32,
    pub tread: f32,
    pub twin: bool,
    pub rolling: f64,
    pub braking: f64,
}

impl Undercarriage {
    pub(crate) const ROVER_RESISTANCE: f64 = 0.045;

    /// The central strut must fit between the paired wheels.
    pub fn strut_half(self, width: f32) -> f32 {
        if self.twin {
            (0.275 * width).min(0.45 * (width - 2. * self.tread))
        } else {
            0.275 * width
        }
    }

    /// The two outer sidewalls of paired tyres lie at the ends of the axle.
    pub fn centers(self, width: f32) -> impl Iterator<Item = f32> {
        let half = if self.twin {
            0.5 * (width - self.tread)
        } else {
            0.
        };
        std::iter::once(-half).chain(self.twin.then_some(half))
    }
}

// Keep geometry, mass and attachment data together in the first 64 bytes.
// Strings and load coefficients are primarily used by UI or at launch.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
#[repr(C)]
pub struct Spec {
    pub dry: f64,
    #[serde(default)]
    pub fuel: f64,
    #[serde(default)]
    pub thrust: f64,
    #[serde(default)]
    pub isp: f64,
    pub height: f32,
    pub width: f32,
    pub profile: Profile,
    #[serde(default)]
    flush_ends: FlushEnds,
    #[serde(default)]
    pub wall_offset_cm: i16,
    #[serde(deserialize_with = "save_code")]
    pub code: u16,
    #[serde(skip)]
    pub(super) stageable: bool,
    #[serde(skip)]
    pub imported: bool,
    #[serde(default)]
    pub solid: bool,
    /// Normalized elapsed duration and fraction of peak vacuum thrust.
    #[serde(default)]
    burn_curve: burn::BurnCurve,
    /// Uses only the shared liquid fuel pool, including in vacuum.
    #[serde(default)]
    pub monopropellant: bool,
    /// Kilograms of oxidizer per kilogram of liquid fuel. On tanks this
    /// is the nominal partition before a connected engine sets demand.
    pub oxidizer_ratio: Option<f64>,
    /// Input at rated thrust for a vacuum-only engine with its own xenon pack.
    #[serde(default)]
    pub ion_kw: f64,
    nozzles: Option<nozzles::Nozzles>,
    #[serde(default)]
    pub fins: bool,
    /// A turbojet uses the LF pool and ambient air instead of onboard oxidizer.
    #[serde(default)]
    pub airbreathing: bool,
    pub air_engine: Option<intake::AirEngine>,
    air_inlet: Option<intake::AirInlet>,
    /// Rated inlet capacity or external demand in kg/s at the design point.
    /// Airbreathing engines with zero demand have integral inlets.
    #[serde(default)]
    pub intake_kg_s: f64,
    #[serde(default)]
    pub air_draw_kg_s: f64,
    /// A dedicated fuselage tank devotes its whole capacity to liquid fuel.
    #[serde(default)]
    pub liquid_only: bool,
    /// Wetted-area skin friction on a smooth, axial airframe shell.
    #[serde(default)]
    pub skin_cd: f64,
    /// One physical panel's planform area in m². Local +Y is forward, +Z outboard.
    #[serde(default)]
    pub wing_area: f64,
    #[serde(default)]
    pub wing_sweep_deg: i16,
    #[serde(default)]
    pub control_surface: bool,
    #[serde(default)]
    pub runway_wheel: bool,
    pub undercarriage: Option<Undercarriage>,
    /// Peak axle torque (N m) and tread speed (m/s), zero on passive gear.
    #[serde(default)]
    pub hub_nm: f64,
    #[serde(default)]
    pub hub_speed: f64,
    pub category: Option<PartCategory>,
    /// Mate the forward cap using the existing androgynous docking rules.
    #[serde(default)]
    pub docking: bool,
    /// Metres lost at failure. A motor folds up from the skirt.
    /// A rail folds across the mounting gap about its mass center.
    /// A tank can buckle axially toward its upper collar.
    #[serde(default)]
    pub crush_depth: f32,
    /// Extra compression, shear and bending travel at the installed
    /// fitting, in metres. Additional welds have no folding sleeve.
    #[serde(default)]
    pub mount_crush: f32,
    /// Yield multiplier for a panel root, wheel mount or separator's full-width faces.
    #[serde(default = "unit_scale")]
    pub mount_strength: f32,
    /// Multiplier on the elastic compliance of this member's shell.
    #[serde(default = "unit_scale")]
    pub flex: f32,
    pub impact: f64,
    #[serde(default = "default_heat_limit")]
    pub heat_limit: f64,
    /// Effective bulk conductivity in W/(m K). Omitted values use the
    /// material family of the installed hardware.
    heat_conductivity: Option<f64>,
    #[serde(default = "default_face_cd")]
    pub face_cd: f64,
    #[serde(default = "default_side_cd")]
    pub side_cd: f64,
    #[serde(default)]
    pub chute_area: f64,
    /// Single-use stored energy in joules, released on staging the fitting.
    #[serde(default)]
    pub ejection_energy: f64,
    /// Energy available to one staged pulse in joules.
    #[serde(default)]
    pub beam_energy: f64,
    /// One delayed release in joules, isolated from the propellant network.
    #[serde(default)]
    pub burst_energy: f64,
    #[serde(default)]
    pub deploy_altitude: f64,
    #[serde(default)]
    pub min_pressure: f64,
    #[serde(default)]
    pub crew: u16,
    #[serde(default)]
    pub probe: bool,
    #[serde(default)]
    pub cabin: bool,
    /// Local Z span in metres. The jet socket rotates this axis along the stack.
    #[serde(default)]
    pub mount_depth: f32,
    /// [depth from top, radius] pairs in metres. Empty means a cylinder.
    #[serde(default)]
    pub wall_profile: Box<[[f32; 2]]>,
    /// Stored charge and capacity in EC, rates in EC/s, wheel authority in N m.
    #[serde(default)]
    pub charge: f64,
    #[serde(default)]
    pub capacity: f64,
    #[serde(default)]
    pub drain: f64,
    #[serde(default)]
    pub solar: f64,
    #[serde(default)]
    pub generator: f64,
    #[serde(default)]
    pub alternator: f64,
    #[serde(default)]
    pub torque: f64,
    #[serde(default)]
    pub roll_torque: f64,
    #[serde(default)]
    pub wheel_drain: f64,
    #[serde(default)]
    pub model: Box<str>,
    /// Optional catalogue artwork alongside the mesh. Decoded on first use.
    #[serde(default)]
    pub thumbnail: Box<str>,
    pub name: Box<str>,
    pub label: Box<str>,
    pub title: Box<str>,
    pub kind: Box<str>,
    /// Maximum deflection from the installed thrust axis, in degrees.
    #[serde(default)]
    pub gimbal_degrees: f64,
    #[serde(default)]
    isp_curve: isp::Curve,
    /// Specific impulse at one atmosphere in seconds. Single-rating
    /// motors have the same specific impulse at both pressures.
    pub isp_sea_level: Option<f64>,
    /// Optional alternate display names in liquid and solid modes.
    pub booster_titles: Option<[Box<str>; 2]>,
}

impl Spec {
    /// Effective bulk thermal conductivity in W/(m K).
    pub fn conductivity(&self) -> f64 {
        use Profile::*;
        self.heat_conductivity.unwrap_or(match self.profile {
            Pod | Nose { .. } | Booster => 6.,
            Tank { .. } | Adapter { .. } => 150.,
            Engine { .. } | Jet => 65.,
            Separator | Rail | Legs => 35.,
            Module { .. } if self.wing_area > 0. => 80.,
            Module { .. } => 20.,
        })
    }

    pub(crate) fn flush_rim(&self, top: bool) -> bool {
        match self.flush_ends {
            FlushEnds::Both => true,
            FlushEnds::Top => top,
            FlushEnds::Bottom => !top,
            FlushEnds::None => false,
        }
    }

    /// On compact wheels the whole fitting is one tread wide and one
    /// wheel diameter long. Aircraft have distinct axle and tyre sizes.
    pub fn wheels(&self) -> Undercarriage {
        debug_assert!(self.runway_wheel);
        self.undercarriage.unwrap_or(Undercarriage {
            radius: self.height * 0.5,
            tread: self.width,
            twin: false,
            rolling: Undercarriage::ROVER_RESISTANCE,
            braking: 0.58,
        })
    }

    /// Tip chord of a trapezoidal lifting panel, in metres. Its root chord
    /// is the part height and its outboard span is the mounting depth.
    pub fn wing_tip_chord(&self) -> f32 {
        (2. * self.wing_area as f32 / self.mount_depth - self.height).max(0.)
    }

    /// Scale along the part's local Z axis on complete rail failure.
    pub fn failed_rail_scale(&self) -> Option<f32> {
        if matches!(self.profile, Profile::Rail) && self.crush_depth > 0. {
            Some((self.mount_depth - self.crush_depth) / self.mount_depth)
        } else {
            None
        }
    }

    /// Seconds of specific impulse at ambient static pressure in atmospheres.
    /// Older two-rating catalogues have no intermediate keys.
    pub fn isp_at_pressure(&self, atm: f64) -> f64 {
        if atm <= 0. {
            self.isp
        } else if self.isp_curve.is_empty() {
            self.isp + atm.min(1.) * (self.isp_sea_level.unwrap_or(self.isp) - self.isp)
        } else {
            self.isp_curve.sample(atm)
        }
    }

    pub fn fuel_only_motor(&self) -> bool {
        self.airbreathing || self.monopropellant
    }
    /// Mass fractions of the two shared liquid resources, when specified.
    pub fn liquid_mixture(&self) -> Option<[f64; 2]> {
        self.oxidizer_ratio.map(|ratio| {
            let fuel = (1. + ratio).recip();
            [fuel, 1. - fuel]
        })
    }

    /// Elapsed-time and thrust fractions. No knots means a constant rate.
    pub fn burn_profile(&self) -> &[[f64; 2]] {
        &self.burn_curve.knots
    }
    pub fn average_power(&self) -> f64 {
        if self.burn_curve.average > 0. {
            self.burn_curve.average
        } else {
            1.
        }
    }
    pub(crate) fn solid_power(&self, kg: f64, initial: f64) -> (f64, f64) {
        self.burn_curve.band(kg, initial)
    }
    pub fn jet_shoulder(&self) -> f32 {
        Self::JET_SHOULDER * (self.height / 0.26)
    }

    pub fn intake_fraction(&self, atm: f64) -> f64 {
        // The assembly report assumes still, oxygenated air at the requested pressure.
        if self.ion_kw > 0. && atm > 0. {
            0.
        } else if self.airbreathing {
            self.static_air_fraction(atm)
        } else {
            1.
        }
    }

    pub(crate) fn limited_gimbal_degrees(&self, percent: u8) -> f64 {
        self.gimbal_degrees * f64::from(percent) / 100.
    }

    pub fn rating(&self, atm: f64) -> Rating {
        let isp = self.isp_at_pressure(atm);
        let thrust = if self.thrust == 0. {
            0.
        } else {
            self.thrust * self.intake_fraction(atm) * (isp / self.isp)
        };
        Rating { thrust, isp }
    }

    pub fn thrust_at_pressure(&self, atm: f64) -> f64 {
        self.rating(atm).thrust
    }

    pub(super) fn checked(mut self) -> Result<Self, String> {
        use Profile::*;

        let require = |ok: bool, reason: &str| {
            if ok {
                Ok(())
            } else {
                Err(format!("{}: {reason}", self.name))
            }
        };
        require(
            !self.label.is_empty() && !self.title.is_empty() && !self.kind.is_empty(),
            "label, title and kind must be nonempty",
        )?;
        for (field, value) in [
            ("dry", self.dry),
            ("impact", self.impact),
            ("flex", self.flex.into()),
            ("mount_strength", self.mount_strength.into()),
            ("width", self.width.into()),
            ("height", self.height.into()),
        ] {
            if !value.is_finite() || value <= 0. {
                return Err(format!(
                    "{}: {field} must be finite and positive",
                    self.name
                ));
            }
        }
        for (field, value) in [
            ("face_cd", self.face_cd),
            ("side_cd", self.side_cd),
            ("fuel", self.fuel),
            ("thrust", self.thrust),
            ("isp", self.isp),
            ("crush_depth", self.crush_depth.into()),
            ("mount_crush", self.mount_crush.into()),
            ("mount_depth", self.mount_depth.into()),
            ("charge", self.charge),
            ("capacity", self.capacity),
            ("drain", self.drain),
            ("ion_kw", self.ion_kw),
            ("solar", self.solar),
            ("generator", self.generator),
            ("alternator", self.alternator),
            ("wheel_drain", self.wheel_drain),
            ("torque", self.torque),
            ("roll_torque", self.roll_torque),
            ("ejection_energy", self.ejection_energy),
            ("beam_energy", self.beam_energy),
            ("burst_energy", self.burst_energy),
            ("chute_area", self.chute_area),
            ("deploy_altitude", self.deploy_altitude),
            ("min_pressure", self.min_pressure),
        ] {
            if !value.is_finite() || value < 0. {
                return Err(format!(
                    "{}: {field} must be finite and nonnegative",
                    self.name
                ));
            }
        }
        require(
            self.mount_crush <= 0.25 * self.width.min(self.height),
            "mount_crush exceeds a quarter of the part's smaller dimension",
        )?;
        require(
            self.heat_limit.is_finite() && self.heat_limit > 288.,
            "heat_limit must be finite and above 288 K",
        )?;
        require(
            (0.0..=1e6).contains(&self.conductivity()),
            "heat_conductivity must be between 0 and 1000000 W/(m K)",
        )?;

        require(
            self.ion_kw == 0.
                || matches!(self.profile, Engine { cluster: false })
                    && !self.fuel_only_motor()
                    && self.alternator == 0.
                    && self.nozzles.is_some()
                    && self.gimbal_degrees == 0.,
            "ion_kw requires a fixed single ion engine with no alternator",
        )?;
        if let Some(ratio) = self.oxidizer_ratio {
            require(
                (0.1..=20.).contains(&ratio)
                    && !self.solid
                    && !self.fuel_only_motor()
                    && self.ion_kw == 0.
                    && matches!(self.profile, Tank { .. } | Engine { .. } | Jet | Booster),
                "oxidizer_ratio requires a two-liquid motor or tank and a mass ratio in 0.1..=20",
            )?;
        }
        let radial = matches!(self.profile, Module { radial: true });
        require(
            !self.monopropellant
                || !self.airbreathing && matches!(self.profile, Jet | Engine { .. }),
            "monopropellant requires a liquid rocket or jet",
        )?;
        require(
            self.burn_curve.average == 0. || self.solid && self.booster_titles.is_none(),
            "burn_curve requires an exclusively solid booster",
        )?;
        require(
            !self.airbreathing || matches!(self.profile, Engine { .. }),
            "airbreathing needs an axial engine",
        )?;
        require(
            !self.liquid_only || matches!(self.profile, Tank { .. }),
            "liquid_only needs a tank",
        )?;
        require(
            self.skin_cd == 0.
                || (0. ..=0.1).contains(&self.skin_cd)
                    && matches!(
                        self.profile,
                        Tank { .. } | Nose { .. } | Module { radial: false }
                    ),
            "skin_cd needs an axial shell and a coefficient up to 0.1",
        )?;
        require(
            self.wing_area.is_finite()
                && self.wing_area >= 0.
                && (self.wing_area == 0.
                    || radial
                        && Wing::SPAN_CM.contains(&((100. * self.mount_depth).round() as i32))
                        && Wing::ROOT_CM.contains(&((100. * self.height).round() as i32))
                        && self.wing_area + 1e-6
                            >= 0.5 * f64::from(self.height) * f64::from(self.mount_depth)
                        && Wing::TIP_CM.contains(&((100. * self.wing_tip_chord()).round() as i32))),
            "invalid radial wing area",
        )?;
        require(
            self.mount_strength == 1.
                || self.wing_area > 0.
                || self.runway_wheel
                || matches!(self.profile, Separator),
            "mount_strength needs a lifting panel, wheel or separator",
        )?;
        require(
            self.wing_sweep_deg == 0
                || self.wing_area > 0. && Wing::SWEEP_DEG.contains(&i32::from(self.wing_sweep_deg)),
            "wing sweep needs a lifting panel and an angle between -60 and 60 degrees",
        )?;
        require(
            !self.control_surface || self.wing_area > 0.,
            "control_surface needs wing_area",
        )?;
        require(
            !self.runway_wheel
                || radial
                    && self.wing_area == 0.
                    && (self.undercarriage.is_some() || self.mount_depth > 0.5 * self.height),
            "wheel needs a separate radial fitting",
        )?;
        require(
            self.undercarriage.is_none_or(|u| {
                self.runway_wheel
                    && self.hub_nm == 0.
                    && u.radius > 0.
                    && 2. * u.radius <= self.height.min(self.mount_depth)
                    && u.tread > 0.
                    && if u.twin {
                        2. * u.tread < self.width
                    } else {
                        u.tread <= self.width
                    }
                    && u.rolling > 0.
                    && u.rolling < u.braking
                    && u.braking <= 1.
            }),
            "invalid aircraft wheel envelope or friction",
        )?;
        require(
            self.hub_nm == 0. && self.hub_speed == 0.
                || self.runway_wheel
                    && self.height > 0.
                    && self.hub_nm.is_finite()
                    && self.hub_nm > 0.
                    && self.hub_speed.is_finite()
                    && self.hub_speed > 0.,
            "a driven wheel needs both axle torque and tread speed",
        )?;
        require(
            self.intake_kg_s.is_finite()
                && self.intake_kg_s >= 0.
                && self.air_draw_kg_s.is_finite()
                && self.air_draw_kg_s >= 0.
                && (self.intake_kg_s == 0. || radial && self.wing_area == 0. && !self.runway_wheel)
                && (self.airbreathing || self.air_engine.is_none() && self.air_draw_kg_s == 0.),
            "inlets need a radial module and external air demand needs an airbreathing engine",
        )?;
        require(
            self.valid_air_installation(),
            "air_engine and air_inlet must agree with external demand and inlet capacity",
        )?;
        require(
            !self.airbreathing || self.isp_curve.is_empty() && self.isp_sea_level.is_none(),
            "air_engine already supplies installed pressure performance",
        )?;
        if let Some(prop) = self.prop_installation() {
            require(
                matches!(self.profile, Engine { cluster: false })
                    && self.dry > prop.rotor_kg
                    && self.width >= prop.diameter_m as f32
                    && self.wall_profile.is_empty()
                    && self.model.is_empty()
                    && self.crush_depth == 0.
                    && self.gimbal_degrees == 0.,
                "propeller needs a fixed single installation with room for its casing and rotor",
            )?;
        }
        let local = !self.model.is_empty();
        require(
            local || self.thumbnail.is_empty(),
            "thumbnail needs a model",
        )?;
        match self.profile {
            Booster if local && !self.solid => {} // A radial motor can have an external feed.
            Tank { .. } | Booster => require(self.fuel > 0., "fuel must be positive")?,
            Engine { .. } if self.ion_kw > 0. => require(self.fuel > 0., "missing xenon capacity")?,
            _ => require(
                self.fuel == 0.,
                "only tanks, boosters and ion packs may store fuel",
            )?,
        }
        require(
            (0.0..=90.0).contains(&self.gimbal_degrees)
                && (self.gimbal_degrees == 0. || self.thrust > 0.),
            "gimbal_degrees must be 0 to 90 and requires a motor",
        )?;
        if !self.isp_curve.is_empty() {
            require(
                self.thrust > 0. && self.isp_curve.valid(self.isp),
                "isp_curve needs a matching vacuum key, ascending pressures, finite slopes and positive Isp",
            )?;
            let sea = self.isp_at_pressure(1.);
            require(
                self.isp_sea_level.is_none_or(|v| v == sea),
                "isp_sea_level disagrees with isp_curve",
            )?;
            self.isp_sea_level = Some(sea);
        }
        if let Some(isp) = self.isp_sea_level {
            require(
                self.thrust > 0. && isp.is_finite() && isp > 0.,
                "isp_sea_level requires a motor and a finite positive value",
            )?;
        }
        require(
            self.nozzles.is_none_or(|n| n.valid(&self)),
            "invalid nozzle count, spacing, diameter or thrust frame",
        )?;
        if matches!(self.profile, Engine { .. } | Booster | Jet) {
            require(
                self.thrust > 0. && self.isp > 0.,
                "thrust and isp must be positive",
            )?;
            let base = if local {
                0.
            } else {
                match self.profile {
                    Jet => self.jet_shoulder(),
                    Booster => self.height * (Self::BOOSTER_SHELL[7][0] / 5.),
                    Engine { .. } => self.nozzles().shoulder,
                    _ => unreachable!(),
                }
            };
            require(
                self.crush_depth < self.height - base,
                "crush_depth leaves no room for the motor",
            )?;
        } else {
            require(
                self.thrust == 0. && self.isp == 0.,
                "thrust and isp require a motor",
            )?;
            require(
                self.crush_depth == 0.
                    || matches!(self.profile, Rail)
                    || (matches!(self.profile, Pod)
                        && self.model.is_empty()
                        && self.crush_depth <= 0.75)
                    || (matches!(self.profile, Tank { .. })
                        && self.crush_depth < self.height * 0.5),
                "invalid crush_depth for this profile",
            )?;
        }
        require(
            self.wall_offset_cm == 0 || matches!(self.profile, Tank { .. }),
            "wall_offset_cm requires a tank",
        )?;
        require(
            !self.fins || matches!(self.profile, Engine { cluster: true }),
            "fins require a clustered engine",
        )?;
        require(
            !(self.solid || self.booster_titles.is_some()) || matches!(self.profile, Booster),
            "solid and booster_titles require a booster",
        )?;
        require(self.charge <= self.capacity, "charge exceeds capacity")?;
        require(
            self.alternator == 0. || self.thrust > 0.,
            "alternator requires thrust",
        )?;
        require(
            (self.torque > 0.) == (self.wheel_drain > 0.),
            "torque and wheel_drain must both be positive or both zero",
        )?;
        if self.roll_torque == 0. {
            self.roll_torque = self.torque;
        }
        if self.mount_depth == 0. {
            self.mount_depth = if matches!(self.profile, Rail) {
                crate::craft::RAIL_DEPTH
            } else {
                self.width
            };
        } else {
            require(
                matches!(
                    self.profile,
                    Module { radial: true } | Rail | Jet | Booster | Tank { .. }
                ),
                "mount_depth requires a surface mount",
            )?;
        }
        if matches!(self.profile, Rail) {
            require(
                self.crush_depth < self.mount_depth,
                "crush_depth must leave a positive rail thickness",
            )?;
        }
        require(
            !self.probe || self.crew == 0,
            "a probe cannot have crew seats",
        )?;
        require(!self.cabin || self.crew > 0, "a cabin requires crew seats")?;
        require(
            !self.docking
                || (matches!(self.profile, Nose { socket: false })
                    && self.model.is_empty()
                    && self.wall_profile.is_empty()
                    && self.width >= 2. * Self::PORT_NECK
                    && self.height >= 0.35),
            "a docking port requires a closed nose, 1.6 m base and 0.35 m depth for the mating face",
        )?;
        require(
            self.chute_area == 0.
                || self.deploy_altitude > 0. && matches!(self.profile, Module { .. }),
            "chute_area requires a module with positive deploy_altitude",
        )?;
        require(
            self.ejection_energy == 0. || matches!(self.profile, Rail | Separator),
            "ejection_energy requires a rail or separator",
        )?;
        require(
            self.beam_energy == 0.
                || matches!(self.profile, Module { radial: true }) && self.chute_area == 0.,
            "beam_energy requires a radial module without a canopy",
        )?;
        require(
            self.burst_energy == 0.
                || matches!(self.profile, Module { radial: true })
                    && self.chute_area == 0.
                    && self.beam_energy == 0.,
            "burst_energy requires a radial module without a canopy or beam",
        )?;
        self.stageable = self.burst_energy > 0.
            || self.beam_energy > 0.
            || self.chute_area > 0.
            || matches!(
                self.profile,
                Engine { .. } | Booster | Jet | Rail | Separator
            );
        if self.docking {
            self.wall_profile = self.port_shell();
        }
        self.check_dimensions()
            .and_then(|_| self.prepare_wall())
            .map_err(|reason| format!("{}: {reason}", self.name))?;
        Ok(self)
    }

    fn check_dimensions(&self) -> Result<(), &'static str> {
        use Profile::*;
        let (h, w) = (self.height, self.width);
        // Local meshes provide measured bounds. Procedural meshes also
        // require enough room for their fixed fittings and collision shapes.
        if !self.model.is_empty()
            && matches!(
                self.profile,
                Module { .. }
                    | Booster
                    | Jet
                    | Engine { cluster: false }
                    | Rail
                    | Separator
                    | Tank { .. }
            )
        {
            if [h, w, self.mount_depth]
                .iter()
                .all(|x| (0.05..=650.).contains(x))
            {
                return Ok(());
            }
            return Err("model height, width and mount_depth must each be 0.05–650 m");
        }

        match self.profile {
            Nose { socket }
                if !self.model.is_empty()
                    || !(2..=24).contains(&self.wall_profile.len())
                    || if socket && matches!(self.flush_ends, FlushEnds::Top) {
                        // A tail spike points aft. Only its shoulder is a socket.
                        self.wall_profile[0][1] != 0.5 * w
                            || self.wall_profile.last().unwrap()[1] <= 0.
                            || self.wall_profile.windows(2).any(|p| p[1][1] > p[0][1])
                    } else {
                        self.wall_profile[0][1] <= 0.
                            || self.wall_profile.last().unwrap()[1] != 0.5 * w
                            || self.wall_profile.windows(2).any(|p| p[1][1] < p[0][1])
                    } =>
            {
                Err(
                    "nose requires 2–24 wall_profile stations widening from a positive tip to the full base radius",
                )
            }
            Module { .. } if h > 650. => Err("module height exceeds 650 m"),
            Pod if h != 1.60 || w != 1.25 => Err("pod requires height 1.60 m and width 1.25 m"),
            Legs if h != 0.35 || w != if self.code == 759 { 4.27 } else { 1.25 } => {
                Err("landing ring dimensions must match the installed linkage")
            }
            Booster if !(0.25..=65.).contains(&h) || !(0.20..=15.).contains(&w) => {
                Err("booster dimensions outside the adjustable case range")
            }
            Tank { .. } if !(0.25..=650.).contains(&h) || w <= 0.14 => {
                Err("tank requires height 0.25–650 m and width above 0.14 m")
            }
            Tank { .. } if f32::from(self.wall_offset_cm).abs() > h * 50. - 5. => {
                Err("wall_offset_cm must leave 5 cm at both ends of the tank")
            }
            Engine { cluster: true } if self.nozzles.is_none() && w < 2.5 => {
                Err("cluster width must be at least 2.5 m")
            }
            Engine { .. } if self.nozzles.is_none() && !self.airbreathing && w < 1.25 => {
                Err("engine width must be at least 1.25 m")
            }
            Engine { .. } if self.fins && (h < 1.50 || w != 2.5) => {
                Err("fins require height at least 1.50 m and width 2.5 m")
            }
            Separator if h < 0.05 || w <= 0.08 => {
                Err("separator requires height at least 0.05 m and width above 0.08 m")
            }
            Adapter { .. } if h <= 2. * Self::ADAPTER_COLLAR => {
                Err("adapter height must exceed 0.24 m")
            }
            Adapter { top_width } if !top_width.is_finite() || top_width <= 0. || top_width > w => {
                Err("profile.top_width must be finite, positive and no larger than width")
            }
            Rail if h < 1. || w < 0.44 => Err("rail requires at least 1 m height and 0.44 m width"),
            Jet if h < 0.05 || w < 0.03 => Err("reaction jet too small"),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PartCategory, Profile, Spec};

    fn parse(profile: &str, extra: &str) -> Result<Spec, String> {
        let input = format!(
            r#"
            name = "Test"
            profile = {{ {profile} }}
            dry = 2
            impact = 120
            height = 1
            width = 1
            label = "Example"
            title = "Example unit"
            kind = "Fixture"
            {extra}
        "#
        );
        toml::from_str::<Spec>(&input)
            .map_err(|e| e.to_string())?
            .checked()
    }

    #[test]
    fn mount_strength_defaults_to_one_and_checks_the_fitting() {
        let ring = r#"shape = "separator""#;
        assert_eq!(parse(ring, "code = 1").unwrap().mount_strength, 1.);
        for bad in ["0", "-1", "inf", "nan"] {
            let fields = format!("code = 1\nmount_strength = {bad}");
            assert!(parse(ring, &fields).unwrap_err().contains("mount_strength"));
        }
        let tank = parse(
            r#"shape = "tank""#,
            "code = 1\nfuel = 50\nmount_strength = 2",
        );
        assert!(tank.unwrap_err().contains("mount_strength"));
    }

    #[test]
    fn oxidizer_ratio_belongs_to_two_liquid_parts() {
        let tank = |r: &str| {
            parse(
                r#"shape = "tank""#,
                &format!("code = 1\nfuel = 50\noxidizer_ratio = {r}"),
            )
        };
        assert_eq!(tank("5").unwrap().oxidizer_ratio, Some(5.));
        for bad in ["0", "-1", "inf", "nan", "22"] {
            assert!(tank(bad).unwrap_err().contains("oxidizer_ratio"));
        }
        for note in ["monopropellant", "airbreathing"] {
            let fields =
                format!("code = 1\nthrust = 1000\nisp = 250\noxidizer_ratio = 1.6\n{note} = true");
            assert!(
                parse(r#"shape = "engine""#, &fields)
                    .unwrap_err()
                    .contains("oxidizer_ratio")
            );
        }
        assert!(
            parse(
                r#"shape = "booster""#,
                "code = 1\nfuel = 2\nsolid = true\noxidizer_ratio = 3"
            )
            .unwrap_err()
            .contains("oxidizer_ratio")
        );
    }

    #[test]
    fn air_engines_require_one_consistent_map_and_duct_class() {
        let engine = |fields: &str| {
            parse(
                r#"shape = "engine""#,
                &format!("code = 1\nairbreathing = true\nthrust = 10000\nisp = 3000\n{fields}"),
            )
        };
        let duct = |fields: &str| {
            parse(
                r#"shape = "module", radial = true"#,
                &format!("code = 1\n{fields}"),
            )
        };
        assert!(engine("air_engine = 'dart'\nair_draw_kg_s = 120").is_ok());
        assert!(duct("air_inlet = 'cone'\nintake_kg_s = 65").is_ok());
        for invalid in [
            "",
            "air_engine = 'arrow'",
            "air_engine = 'light_fan'\nair_draw_kg_s = 10",
            "air_engine = 'breeze'\nisp_curve = [[0,3000],[1,2000]]",
            "air_engine = 'breeze'\nisp_sea_level = 2000",
        ] {
            assert!(engine(invalid).unwrap_err().contains("air_engine"));
        }
        for invalid in ["intake_kg_s = 65", "air_inlet = 'spike'"] {
            assert!(duct(invalid).unwrap_err().contains("air_inlet"));
        }
    }

    #[test]
    fn undercarriage_checks_each_tire_against_the_complete_mount() {
        let mount = |paired, radius, width, friction| {
            parse(
                r#"shape = "module", radial = true"#,
                &format!(
                    "code = 1\nmount_depth = 1\nrunway_wheel = true\n\
                    undercarriage = {{ radius = {radius}, tread = {width}, twin = {paired}, rolling = 0.022, braking = {friction} }}"
                ),
            )
        };
        assert!(mount(true, 0.39, 0.26, 0.42).is_ok());
        assert!(mount(false, 0.45, 0.5, 0.6).is_ok());
        assert!(mount(true, 0.39, 0.5, 0.42).is_err());
        assert!(mount(false, 0.51, 0.27, 0.42).is_err());
        assert!(mount(true, 0.39, 0.26, 0.01).is_err());
    }

    #[test]
    fn nose_contour_reaches_its_mount_and_never_folds_back() {
        let nose = |profile: &str| {
            parse(
                "shape = \"nose\"",
                &format!("code = 1\nwall_profile = [{profile}]"),
            )
        };
        assert!(nose("[0,0.05],[0.3,0.4],[1,0.5]").is_ok());
        for profile in [
            "",
            "[0,0],[1,0.5]",
            "[0,0.1],[1,0.35]",
            "[0,0.2],[0.7,0.15],[1,0.5]",
            "[0,0.2],[0,0.5],[1,0.5]",
        ] {
            assert!(nose(profile).is_err(), "{profile}");
        }
    }

    #[test]
    fn wall_samples_follow_a_hemisphere_and_reject_bad_strips() {
        // A half-metre dome followed by a straight skirt.
        let mut samples = (0..=90)
            .map(|degrees| {
                let a = (degrees as f32).to_radians();
                format!("[{}, {}]", 0.5 * (1. - a.cos()), 0.5 * a.sin())
            })
            .collect::<Vec<_>>();
        samples.push("[1, 0.5]".into());
        let profile = |points: &str| {
            parse(
                r#"shape = "module""#,
                &format!("code = 1\nwall_profile = [{points}]"),
            )
        };
        let dome = profile(&samples.join(",")).unwrap();
        for dy in [5, 17, 27, 40, 45] {
            let wall = dome.wall_at(-dy);
            let up = f32::from(dy) * 0.02;
            let out = (1. - up * up).sqrt();
            let [_, tangent, normal] = wall.axes(0., 1.);
            assert!((wall.radius - 0.5 * out).abs() < 0.0001);
            assert!((normal[1] - up).abs() < 0.01 && (normal[2] - out).abs() < 0.01);
            assert!((tangent[1] * normal[1] + tangent[2] * normal[2]).abs() < 1e-6);
        }
        for points in [
            "[0,0]",
            "[0,0],[0,0.2],[1,0.5]",
            "[0,0],[0.9,0.5]",
            "[0.1,0],[1,0.5]",
            "[0,0],[1,0.8]",
            "[0,nan],[1,0.5]",
        ] {
            assert!(
                profile(points).unwrap_err().contains("wall_profile"),
                "{points}"
            );
        }
    }

    #[test]
    fn picker_category_is_independent_of_shape() {
        let part = parse(
            r#"shape = "module""#,
            "code = 1\ncategory = \"aerodynamics\"",
        )
        .unwrap();
        assert_eq!(part.category, Some(PartCategory::Aerodynamics));
        assert!(parse(r#"shape = "module""#, "code = 1\ncategory = \"typo\"").is_err());
    }

    #[test]
    fn nozzle_spacing_checks_centres_neighbours_and_skirt() {
        let engine = |count, offset, diameter| {
            parse(
                r#"shape = "engine", cluster = true"#,
                &format!(
                    "code = 1\nthrust = 25000\nisp = 300\nnozzles = {{ count = {count}, offset = {offset}, diameter = {diameter}, shoulder = 0.125 }}"
                ),
            )
        };
        assert!(engine(9, 0.35, 0.25).is_ok());
        assert!(engine(9, 0.35, 0.28).is_err());
        assert!(engine(5, 0.25, 0.26).is_err());
        assert!(engine(2, 0.4, 0.25).is_err());
        assert!(engine(0, 0.35, 0.25).is_err());
        assert!(engine(1, 0., 0.25).is_err());
        let fixed = |count| {
            parse(
                r#"shape = "engine", cluster = true"#,
                &format!(
                    "code = 1\nthrust = 25000\nisp = 300\nnozzles = {{ count = {count}, fixed_center = true, offset = 0.25, diameter = 0.2, shoulder = 0.125 }}"
                ),
            )
        };
        assert!(fixed(5).is_ok());
        assert!(fixed(2).is_err());
    }

    #[test]
    fn engine_curves_honor_tangents_endpoints_and_legacy_ratings() {
        let engine = |s: &str| {
            parse(
                r#"shape = "engine""#,
                &format!("code = 1\nmodel = \"example\"\nthrust = 60000\nisp = 300\n{s}"),
            )
        };
        let curve = engine("isp_curve = [[0,300,0,-20],[1,240,-60,-40],[3,20,-10,0]]").unwrap();
        assert_eq!(curve.isp_at_pressure(-1.), 300.);
        assert_eq!(curve.isp_at_pressure(0.5), 275.);
        assert_eq!(curve.isp_at_pressure(1.), 240.);
        assert_eq!(curve.isp_at_pressure(2.), 122.5);
        assert_eq!(curve.isp_at_pressure(8.), 20.);
        assert_eq!(curve.thrust_at_pressure(1.), 48000.);
        assert_eq!(engine("").unwrap().isp_at_pressure(1.), 300.);
        assert_eq!(
            engine("isp_sea_level = 200").unwrap().isp_at_pressure(0.5),
            250.
        );
        assert_eq!(
            engine("isp_curve = [[0,300],[1,200]]")
                .unwrap()
                .isp_at_pressure(0.5),
            250.
        );
        for bad in [
            "[[1,300]]",
            "[[0,301]]",
            "[[0,300],[0,220]]",
            "[[0,300],[2,200],[1,100]]",
            "[[0,300],[1,-1]]",
            "[[0,300],[1,nan]]",
            "[[0,300],[1,220,inf,0]]",
            "[[0,300,1]]",
        ] {
            assert!(engine(&format!("isp_curve = {bad}")).is_err(), "{bad}");
        }
    }

    #[test]
    fn gimbal_cones_are_bounded_and_only_apply_to_engines() {
        let engine = |degrees: &str| {
            parse(
                r#"shape = "engine""#,
                &format!(
                    "code = 1\nmodel = \"example\"\nthrust = 60000\nisp = 300\ngimbal_degrees = {degrees}"
                ),
            )
        };
        assert_eq!(engine("7.5").unwrap().gimbal_degrees, 7.5);
        for bad in ["-1", "90.1", "nan", "inf"] {
            assert!(engine(bad).is_err(), "{bad}");
        }
        assert!(parse(r#"shape = "module""#, "code = 1\ngimbal_degrees = 1").is_err());
    }

    #[test]
    fn bare_upper_engines_fit_their_nozzles_without_a_stage_frame() {
        use crate::craft::Part;
        for (part, width, dry) in [
            (Part::RutherfordVac, 0.55, 38.),
            (Part::MerlinVac, 3.1, 530.),
            (Part::J2Engine, 2.05105, 1583.94),
        ] {
            let engine = part.spec();
            assert_eq!((engine.width, engine.dry), (width, dry));
            let nozzle = engine.nozzles();
            assert_eq!(nozzle.count, 1);
            assert!((0.90..=1.).contains(&(nozzle.diameter / width)));
        }
        let bare = Part::J2Engine.spec();
        let installed = Part::J2.spec();
        assert!(installed.dry > bare.dry && installed.width > bare.width);
        assert_eq!(bare.thrust_at_pressure(0.), 1_023_091.);
        assert!((bare.thrust_at_pressure(1.) - 718_601.).abs() < 25.);
        assert_eq!(bare.isp_at_pressure(1.), 298.44);
        assert_eq!(bare.isp_at_pressure(0.), 424.9);
    }

    #[test]
    fn stock_propellant_loads_and_pressure_ratings() {
        use crate::craft::Part;

        for (part, dry, fuel) in [
            (Part::Tank, 250., 2000.),
            (Part::Core, 2000., 16_000.),
            (Part::Booster, 1500., 6150.),
            (Part::Fuselage, 570., 4000.),
        ] {
            assert_eq!((part.spec().dry, part.spec().fuel), (dry, fuel));
        }
        for (part, dry, thrust, vacuum, sea, end) in [
            (Part::Engine, 500., 60_000., 345., 85., 3.),
            (Part::Main, 3000., 650_000., 320., 280., 6.),
            (Part::Booster, 1500., 300_000., 210., 175., 6.),
            (Part::Jet, 80., 12_000., 260., 140., 5.),
        ] {
            let motor = part.spec();
            assert_eq!((motor.dry, motor.thrust_at_pressure(0.)), (dry, thrust));
            assert_eq!(motor.isp_at_pressure(0.), vacuum);
            assert_eq!(motor.isp_at_pressure(1.), sea);
            assert_eq!(motor.isp_at_pressure(end), 0.001);
            // Check between keys too. The steep Pico curve must stay
            // positive and monotone, with the same mass flow at any pressure.
            let mut previous = vacuum;
            for i in 1..=120 {
                let atm = f64::from(i) / 20.;
                let isp = motor.isp_at_pressure(atm);
                assert!(isp > 0. && isp <= previous, "{part:?} at {atm} atm");
                assert!((motor.thrust_at_pressure(atm) / isp - thrust / vacuum).abs() < 1e-9);
                previous = isp;
            }
        }
        let fan = Part::Turbofan.spec();
        assert_eq!((fan.dry, fan.isp_at_pressure(1.)), (1500., 10_500.));
        assert_eq!(fan.thrust_at_pressure(1.), 120_000.);
        assert_eq!(fan.thrust_at_pressure(0.), 0.);
    }

    #[test]
    fn codes_defaults_and_derived_values() {
        let part = parse(
            r#"shape = "module""#,
            "code = \"Q\"\ntorque = 500\nwheel_drain = 1\nchute_area = 14\ndeploy_altitude = 600",
        )
        .unwrap();
        assert!(matches!(part.profile, Profile::Module { radial: false }));
        assert!(part.stageable && part.model.is_empty());
        assert_eq!(part.code, u16::from(b'Q'));
        assert_eq!(part.roll_torque, 500.);
        assert_eq!(part.mount_depth, part.width);
        assert_eq!(part.conductivity(), 20.);
        let insulated = parse(
            r#"shape = "tank""#,
            "code = 1\nfuel = 50\nheat_conductivity = 0",
        )
        .unwrap();
        assert_eq!(insulated.conductivity(), 0.);
        assert_eq!(
            (part.flex, part.heat_limit, part.face_cd, part.side_cd),
            (1., 1100., 0.82, 0.45)
        );

        let rail = parse(r#"shape = "rail""#, "code = 0xFFFF").unwrap();
        assert_eq!(rail.code, u16::MAX);
        assert_eq!(rail.mount_depth, crate::craft::RAIL_DEPTH);
        assert_eq!(rail.failed_rail_scale(), None);
        assert!(
            parse(
                r#"shape = "rail""#,
                "code = 1\nmount_depth = 0.2\ncrush_depth = 0.2"
            )
            .is_err()
        );
    }

    #[test]
    fn reject_unknown_fields_bad_codes_and_invalid_equipment() {
        let module = r#"shape = "module""#;
        for extra in [
            "code = -1",
            "code = 65536",
            "code = \"é\"",
            "code = \"AB\"",
            "code = 1\nstageable = true",
            "code = 1\nunknown = 3",
        ] {
            assert!(parse(module, extra).is_err(), "{extra}");
        }
        for profile in [
            r#"shape = "rail", radial = true"#,
            r#"shape = "tank", typo = 1"#,
        ] {
            assert!(
                parse(profile, "code = 1")
                    .unwrap_err()
                    .contains("unknown field")
            );
        }
        for (extra, field) in [
            ("capacity = inf", "capacity"),
            ("solar = nan", "solar"),
            ("heat_limit = 288", "heat_limit"),
            ("heat_conductivity = -1", "heat_conductivity"),
            ("heat_conductivity = nan", "heat_conductivity"),
            ("heat_conductivity = inf", "heat_conductivity"),
            ("heat_conductivity = 1000001", "heat_conductivity"),
            ("charge = 3\ncapacity = 2", "charge"),
            ("torque = 10", "wheel_drain"),
            ("chute_area = 1", "deploy_altitude"),
            ("ejection_energy = 1", "ejection_energy"),
            ("beam_energy = 1", "beam_energy"),
            ("burst_energy = 1", "burst_energy"),
            ("crew = 2\nprobe = true", "probe"),
        ] {
            let error = parse(module, &format!("code = 1\n{extra}")).unwrap_err();
            assert!(error.contains("Test") && error.contains(field), "{error}");
        }
        let adapter = parse(r#"shape = "adapter", top_width = nan"#, "code = 1");
        assert!(adapter.unwrap_err().contains("top_width"));
    }
}
