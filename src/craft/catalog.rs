//! Immutable part definitions. Only the dense, one-based handle travels with a
//! craft. Save codes are resolved at the file boundary, never during physics.
use std::num::NonZeroU16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct Part(NonZeroU16);

mod spec;
mod wall;
use Profile::*;
pub use spec::{
    AirClass, AirEnvelope, PartCategory, Profile, PropInstallation, Spec, Undercarriage,
};
pub(crate) use wall::Wall;
mod load;
pub(crate) use load::catalogue_stamp;
pub use load::{load_parts, parts, stock_content_dir};

// A snapshot stores the same stable key for a handle and a cached spec.
// Internal bodies have no design keys. Their placeholder numbers can
// coincide with imported parts and must not cross the catalogue boundary.
pub(super) mod saved_spec {
    use super::{Part, Spec};
    use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

    #[derive(Serialize, Deserialize)]
    enum Key {
        Suit,
        Hardware(u16),
        Rock(u8),
    }

    pub fn serialize<S: Serializer>(spec: &Spec, out: S) -> Result<S::Ok, S::Error> {
        let key = if std::ptr::eq(spec, Part::suit().spec()) {
            Key::Suit
        } else if let Some(index) =
            (0..Part::ROCKS).find(|&i| std::ptr::eq(spec, Part::rock(i).spec()))
        {
            Key::Rock(index as u8)
        } else {
            Key::Hardware(spec.code)
        };
        key.serialize(out)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(input: D) -> Result<&'static Spec, D::Error> {
        Part::deserialize(input).map(Part::spec)
    }

    impl Serialize for Part {
        fn serialize<S: Serializer>(&self, out: S) -> Result<S::Ok, S::Error> {
            serialize(self.spec(), out)
        }
    }

    impl<'de> Deserialize<'de> for Part {
        fn deserialize<D: Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
            match Key::deserialize(input)? {
                Key::Suit => Ok(Self::suit()),
                Key::Rock(i) if usize::from(i) < Self::ROCKS => Ok(Self::rock(i.into())),
                Key::Rock(_) => Err(de::Error::custom("unknown natural body")),
                Key::Hardware(code) => {
                    Self::from_code(code).ok_or_else(|| de::Error::custom("unknown part"))
                }
            }
        }
    }
}

// Only the presets referenced directly from Rust need a fixed slot. File
// order remains the order of the tiles, independent of these handles.
macro_rules! presets {
    ($($(#[$attr:meta])* $name:ident = $code:expr),+ $(,)?) => {
        // Preserve manifest identifiers such as LMDE and SIVB exactly.
        #[allow(clippy::upper_case_acronyms)]
        #[repr(u16)]
        enum Slot { $($(#[$attr])* $name,)+ }
        const PRESETS: &[(u16, &str)] = &[
            $($(#[$attr])* ($code, stringify!($name)),)+
        ];
        #[allow(non_upper_case_globals)]
        impl Part {
            $($(#[$attr])* pub const $name: Self = Self::at(Slot::$name as usize);)+
        }
        #[allow(non_upper_case_globals)]
        pub mod stock {
            use super::Part;
            $($(#[$attr])* pub const $name: Part = Part::$name;)+
        }
    };
}
presets! {
    Capsule = b'A' as u16,
    Tank = b'B' as u16,
    Gear = b'C' as u16,
    Engine = b'D' as u16,
    Split = b'E' as u16,
    Core = b'F' as u16,
    Booster = b'G' as u16,
    Main = b'H' as u16,
    Adapter = b'I' as u16,
    Radial = b'1' as u16,
    Jet = b'J' as u16,
    Probe = b'P' as u16,
    Battery = b'L' as u16,
    Solar = b'S' as u16,
    Wheel = b'W' as u16,
    Cabin = b'V' as u16,
    Generator = b'N' as u16,
    Parachute = b'R' as u16,
    SideChute = b'U' as u16,
    SpringRail = b'd' as u16,
    Fin = b'i' as u16,
    SteeringFin = b'r' as u16,
    SurveyWing = b'w' as u16,
    Elevon = b'e' as u16,
    Turbofan = b'j' as u16,
    Fuselage = b'f' as u16,
    RunwayWheel = b'g' as u16,
    SIC = 401,
    FiveF1 = 402,
    SII = 403,
    FiveJ2 = 404,
    SIVB = 405,
    J2 = 406,
    SICCollar = 407,
    SIICollar = 408,
    SIITaper = 409,
    LunarTaper = 410,
    DescentTank = 411,
    LMDE = 412,
    LunarCollar = 413,
    DockingRing = 420,
    PSOM = 421,
    P120C = 422,
    GR1 = 423,
    MR80 = 424,
    R4D = 425,
    SurveyorJet = 426,
    Rutherford = 427,
    NineRutherford = 428,
    RutherfordVac = 429,
    Merlin = 430,
    NineMerlin = 431,
    MerlinVac = 432,
    RL10 = 433,
    TwinRL10 = 434,
    RS25 = 435,
    F1 = 436,
    LMAPS = 437,
    AJ10 = 438,
    LMDPS = 439,
    Ghost = 440,
    JT8D = 441,
    HF120 = 442,
    PW1524G = 443,
    RootInlet = 444,
    SDuct = 445,
    Cannon = 446,
    Turret = 454,
    Ballast = 447,
    Spike = 455,
    Nova = 448,
    Slew = 449,
    Elbow = 450,
    Ram = 451,
    DoveFrontCabin = 605,
    AtrFrontCabin = 607,
    AtlasNose = 650,
    ElectronNose = 651,
    LunarDescentPlatformTank = 693,
    SicFixedFin = 720,
    DoveLfFuselage = 721,
    SkyhawkWing = 723,
    CubRudder = 725,
    ArcherStabilator = 726,
    CaravanGear = 728,
    Dash8Gear = 729,
    FriendshipCommand = 752,
    ColumbiaCommand = 753,
    EagleCommand = 754,
    SurveyorLandingGear = 758,
    EagleLandingGear = 759,
    NSTAR = 765,
    CaravanTurboprop = 766,
    Spear = 767,
    NeedleNose = 768,
    SparFuselage = 769,
    SwiftCockpit = 770,
    SwiftGear = 771,
    Fairing = 772,
    StackSeparator = 773,
    Aileron = 774,
    Lattice = 775,
    Girder = 776,
    Deck = 777,
    UnionPort = 778,
    DrumCell = 779,
    CellBank = 780,
    BrickCell = 781,
    GyroMini = 782,
    GyroHeavy = 783,
    GyroPod = 784,
    TileSolar = 785,
    StripSolar = 786,
    FolioSolar = 787,
    FanSolar = 788,
    Tandem = 789,
    CupolaCab = 790,
    ServiceBay = 791,
    CargoBay = 792,
    HeatShield = 793,
    VectorNose = 794,
    CrownNose = 795,
    TailSpike = 796,
    Spine = 797,
    LandingSkid = 800,
    TrimBlock = 801,
    WrenProp = 802,
    WrenCabin = 803,
    WrenProp180 = 804,
    KestrelGear = 805,
    MammothGear = 806,
    CondorGear = 807,
    TrailWheel = 808,
    QuarryWheel = 809,
    J2Engine = 453,
    DragonDockingPort = 700,
    StationDockingAdapter = 701,
    DartRamjet = 810,
    LanceRamjet = 811,
    ArrowScramjet = 812,
    MeteorScramjet = 813,
    ConeInlet = 814,
    SpikeInlet = 815,
    RampInlet = 816,
    WedgeInlet = 817,
    #[cfg(test)] TestFinnedEngine = 0xFF02,
    #[cfg(test)] ReferenceTank = 0xFF03,
    #[cfg(test)] SpinTank = 0xFF01,
    #[cfg(test)] TestTank = 0xFE,
    #[cfg(test)] TestRail = 0xFF,
}

impl Part {
    /// All wing picker entries instantiate this one hardware type.
    #[allow(non_upper_case_globals)]
    pub const Wing: Self = Self::SurveyWing;

    pub(crate) const ROCKS: usize = 3;
    pub(crate) fn rock(index: usize) -> Self {
        assert!(index < Self::ROCKS);
        Self::at(load::catalogue().specs.len() - 1 - Self::ROCKS + index)
    }

    pub fn natural(self) -> bool {
        (Self::rock(0).0..Self::suit().0).contains(&self.0)
    }

    pub(crate) fn suit() -> Self {
        Self::at(load::catalogue().specs.len() - 1)
    }

    const fn at(slot: usize) -> Self {
        Self(NonZeroU16::new(slot as u16 + 1).unwrap())
    }

    pub fn from_code(code: u16) -> Option<Self> {
        load::catalogue()
            .by_code
            .get(code as usize)
            .copied()
            .flatten()
    }

    #[inline]
    pub fn spec(self) -> &'static Spec {
        &load::catalogue().specs[self.0.get() as usize - 1]
    }

    /// Hand-written parts may omit the tab when the primary function
    /// already identifies it. Imported parts specify the editor category.
    pub fn category(self) -> PartCategory {
        use PartCategory::*;
        let s = self.spec();
        if let Some(category) = s.category {
            return category;
        }
        match s.profile {
            Pod => Pods,
            Nose { .. } if self.command() => Pods,
            Nose { .. } => Aerodynamics,
            Tank { .. } => FuelTanks,
            Engine { .. } | Booster => Engines,
            Jet => Control,
            Adapter { .. } => Structural,
            Separator | Rail => Coupling,
            Legs => Ground,
            Module { .. } if self.command() => Pods,
            Module { .. } if s.cabin || self.chute() => Utility,
            Module { .. } if s.torque > 0. || s.roll_torque > 0. => Control,
            Module { .. } if s.capacity > 0. || s.solar > 0. || s.generator > 0. => Electrical,
            Module { .. } => Structural,
        }
    }

    pub fn motor(self) -> bool {
        matches!(self.spec().profile, Engine { .. })
    }
    pub fn crush_depth(self) -> f32 {
        self.spec().crush_depth
    }
    pub fn adapter(self) -> bool {
        matches!(self.spec().profile, Adapter { .. })
    }
    pub fn tank(self) -> bool {
        matches!(self.spec().profile, Tank { .. })
    }
    /// Native continuous shells for which both sides of a transverse
    /// tear can keep their own collar, material and collision volume.
    pub(crate) fn can_tear(self) -> bool {
        let spec = self.spec();
        spec.model.is_empty()
            && match spec.profile {
                Tank { .. } => spec.crush_depth > 0.,
                Adapter { .. } => true,
                _ => false,
            }
    }
    pub fn rail(self) -> bool {
        matches!(self.spec().profile, Rail)
    }
    pub fn separator(self) -> bool {
        matches!(self.spec().profile, Separator)
    }
    pub fn booster(self) -> bool {
        matches!(self.spec().profile, Booster)
    }
    pub fn jet(self) -> bool {
        matches!(self.spec().profile, Jet)
    }
    pub fn pod(self) -> bool {
        matches!(self.spec().profile, Pod)
    }
    pub fn gear(self) -> bool {
        matches!(self.spec().profile, Legs)
    }
    /// Wheel installations with a powered stow mechanism, distinct from leg rings.
    pub fn retractable_wheel(self) -> bool {
        matches!(self, Self::SwiftGear | Self::CondorGear)
    }
    /// Both retractable wheels and landing rings use the pilot’s gear control.
    pub fn deployable_gear(self) -> bool {
        self.retractable_wheel() || self.gear()
    }
    pub fn chute(self) -> bool {
        self.spec().chute_area > 0.
    }
    pub fn command(self) -> bool {
        self.spec().probe || self.crewed_command()
    }
    pub fn crewed_command(self) -> bool {
        let spec = self.spec();
        spec.crew > 0 && !spec.cabin
    }
    pub fn skewable(self) -> bool {
        // Dry Spine or a native continuous LF fuselage. Small mission
        // propellant packs use dedicated crush and rupture sections.
        self == Self::Spine
            || (self.tank() && self.spec().liquid_only && !self.can_tear() && !self.spec().imported)
    }
    pub fn cone(self) -> bool {
        self.cone_curve().is_some()
    }
    pub(super) fn cone_curve(self) -> Option<u8> {
        match self {
            Self::VectorNose => Some(0),
            Self::CrownNose => Some(100),
            Self::NeedleNose => Some(75),
            Self::TailSpike => Some(50),
            _ => None,
        }
    }
    pub fn adjustable_shell(self) -> bool {
        matches!(self, Self::UnionPort | Self::Tandem | Self::HeatShield) || self.bay()
    }
    pub fn leaves(self) -> usize {
        match self {
            Self::FolioSolar => 3,
            Self::FanSolar => 7,
            _ => 1,
        }
    }
    pub fn deployable(self) -> bool {
        self.leaves() > 1 || self.bay()
    }
    pub fn packed(self) -> bool {
        matches!(self, Self::TrimBlock | Self::BrickCell | Self::GyroPod)
    }
    pub fn box_member(self) -> bool {
        matches!(self, Self::Girder | Self::Deck | Self::LandingSkid) || self.packed()
    }
    pub fn radial_module(self) -> bool {
        matches!(self.spec().profile, Module { radial: true })
    }
    pub(super) fn wall_depth(self) -> f32 {
        if self.jet() {
            self.spec().height
        } else {
            self.spec().mount_depth
        }
    }
    pub(super) fn wall_box(self) -> bool {
        self.rail()
            || self.radial_module()
            || ((self.booster() || self.jet()) && !self.spec().model.is_empty())
    }
    pub fn radial_host(self) -> bool {
        let spec = self.spec();
        spec.height >= 0.1
            && matches!(
                spec.profile,
                Tank { .. }
                    | Booster
                    | Pod
                    | Nose { .. }
                    | Adapter { .. }
                    | Module { radial: false }
            )
    }
    pub fn surface(self) -> bool {
        self.radial_module() || matches!(self.spec().profile, Tank { .. } | Booster | Jet | Rail)
    }
    pub fn robotic(self) -> bool {
        matches!(self, Self::Slew | Self::Elbow | Self::Ram | Self::Turret)
    }
    pub fn cannon(self) -> bool {
        matches!(self, Self::Cannon | Self::Turret)
    }
    pub fn docking_port(self) -> bool {
        self.spec().docking
    }
    pub fn inline(self) -> bool {
        self != Self::TailSpike
            && !self.docking_port()
            && matches!(
                self.spec().profile,
                Tank { .. }
                    | Booster
                    | Legs
                    | Separator
                    | Nose { socket: true }
                    | Adapter { .. }
                    | Module { radial: false }
            )
    }
    pub fn axial(self) -> bool {
        !self.radial_module() && !matches!(self.spec().profile, Jet | Rail)
    }
    pub fn stageable(self) -> bool {
        self == Self::Fairing || self.spec().stageable
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Part, parts,
        stock::{Engine, TestRail, TestTank},
    };
    use crate::{
        craft::{Config, Craft},
        flight::Flight,
    };

    #[test]
    fn handles_stay_compact_and_save_codes_round_trip() {
        assert_eq!(size_of::<Part>(), 2);
        assert_eq!(size_of::<Option<Part>>(), 2);
        for &part in parts() {
            assert_eq!(Part::from_code(part.spec().code), Some(part));
        }
        let craft = Craft::default();
        let wire = craft.encode();
        assert!(wire.starts_with("KSP10 "));
        assert!(wire.contains("wa[r:80:120:80:0:true]"));
        assert!(wire.contains("wa[i:65:110:38:0:false]"));
        assert_eq!(Craft::decode(&wire), Ok(craft));
    }

    #[test]
    fn heavy_wheels_are_selectable_radial_parts_with_stable_design_codes() {
        for (part, code, powered, retracts) in [
            (Part::KestrelGear, 805, false, false),
            (Part::MammothGear, 806, false, false),
            (Part::CondorGear, 807, false, true),
            (Part::TrailWheel, 808, true, false),
            (Part::QuarryWheel, 809, true, false),
        ] {
            assert_eq!(Part::from_code(code), Some(part));
            assert!(parts().contains(&part) && part.radial_module());
            assert_eq!(part.category(), super::PartCategory::Ground);
            assert_eq!(part.retractable_wheel(), retracts);
            assert_eq!(part.deployable_gear(), retracts);
            let spec = part.spec();
            assert!(spec.runway_wheel && spec.mount_strength > 1.);
            assert_eq!(spec.hub_nm > 0. && spec.hub_speed > 0., powered);
            assert_eq!(spec.undercarriage.is_some(), !powered);
            let mut craft = Craft::empty();
            craft.insert(Part::Tank, 0).unwrap();
            craft.attach(part, 0, 90, 0, 1).unwrap();
            let encoded = craft.encode();
            assert!(encoded.contains(&format!("~{code:04X}")));
            assert_eq!(Craft::decode(&encoded), Ok(craft));
        }
        assert!(Part::SwiftGear.retractable_wheel());
        assert!(!Part::Gear.retractable_wheel());
        assert!(!Part::Dash8Gear.deployable_gear());
    }

    #[test]
    fn snapshot_handles_keep_natural_bodies_and_the_suit_out_of_the_design_namespace() {
        let check = |part: Part, expected: Vec<u8>| {
            let bytes = bincode::serialize(&part).unwrap();
            assert_eq!(bytes, expected);
            assert_eq!(bincode::deserialize::<Part>(&bytes).unwrap(), part);
        };
        check(Part::suit(), bincode::serialize(&0_u32).unwrap());
        for &part in parts() {
            check(
                part,
                bincode::serialize(&(1_u32, part.spec().code)).unwrap(),
            );
            assert!(!part.natural());
        }
        for i in 0..Part::ROCKS {
            let part = Part::rock(i);
            check(part, bincode::serialize(&(2_u32, i as u8)).unwrap());
            assert!(part.natural());
            assert_ne!(Part::from_code(part.spec().code), Some(part));
        }
        let missing = (0..=u16::MAX)
            .find(|&n| Part::from_code(n).is_none())
            .unwrap();
        for bytes in [
            bincode::serialize(&(1_u32, missing)).unwrap(),
            bincode::serialize(&(2_u32, Part::ROCKS as u8)).unwrap(),
        ] {
            assert!(bincode::deserialize::<Part>(&bytes).is_err());
        }
    }

    #[test]
    fn saturn_stage_pack_has_liftoff_and_direct_landing_reserves() {
        let craft = Craft::lunar();
        assert_eq!(Craft::decode(&craft.encode()), Ok(craft.clone()));
        let report = craft.check();
        let sea = report.at_pressure(1.);
        assert_eq!(report.groups.len(), 4);
        let fins = &report
            .instances()
            .iter()
            .filter_map(|v| v.wing)
            .collect::<Vec<_>>();
        assert_eq!(fins.len(), 4);
        assert!(
            fins.iter()
                .all(|w| w.preset == Part::SicFixedFin && w.sweep_deg == 16)
        );
        assert!(report.groups[2].instances.iter().all(|v| v.wing.is_none()));
        let fin_mass = fins.iter().map(|w| w.dry()).sum::<f64>();
        assert!((Part::SIC.spec().dry + fin_mass - 66_859.52).abs() < 1.);
        for (shell, mount, motor, bells, height) in [
            (Part::SIC, Part::FiveF1, Part::F1, 5., 42.0624),
            (Part::SII, Part::FiveJ2, Part::J2Engine, 5., 24.81072),
            (Part::SIVB, Part::J2, Part::J2Engine, 1., 17.9832 + 0.9144),
        ] {
            assert_eq!(shell.spec().width, mount.spec().width);
            assert!((shell.spec().height + mount.spec().height - height).abs() < 1e-5);
            assert_eq!(mount.spec().thrust, motor.spec().thrust * bells);
            assert_eq!(
                mount.spec().isp_at_pressure(1.),
                motor.spec().isp_at_pressure(1.)
            );
        }
        assert!(
            (2_700_000. ..2_800_000.).contains(&report.mass),
            "{}",
            report.mass
        );
        assert!((1.2..1.3).contains(&sea.twr()), "{}", sea.twr());
        let lander = &report.groups[0];
        assert!((3950. ..4000.).contains(&lander.dv));
        let engine = &lander.instances[3];
        assert_eq!(engine.part, Part::LMDPS);
        assert!(engine.exposed);
        assert_eq!(engine.width(), 1.65);
        assert_eq!(engine.hardware().width, engine.width());
        let installed = report.instances()[3];
        assert!(!installed.exposed);
        assert_eq!(installed.width(), 4.27);
        assert_eq!(installed.hardware().width, installed.width());
        assert_eq!(installed.dry(), engine.dry());
        assert!(report.dv - report.groups[0].dv > 14_500., "{}", report.dv);
        let mut flight = crate::flight::Flight::try_new(&craft).unwrap();
        flight.launch();
        flight.step_to(2.);
        assert!(flight.altitude() > 4.);
        assert_eq!(flight.stages().len(), 4);
    }

    #[test]
    fn kestrel_uses_two_stack_sizes_and_level_motor_bells() {
        use Part as P;
        for (part, width, length) in [
            (P::Capsule, 1.25, 1.60),
            (P::Tank, 1.25, 1.70),
            (P::Gear, 1.25, 0.35),
            (P::Engine, 1.25, 0.80),
            (P::Split, 1.25, 0.20),
            (P::Adapter, 2.50, 1.1325925),
            (P::Core, 2.50, 4.30),
            (P::Main, 2.50, 1.50),
            (P::Booster, 1.25, 5.00),
        ] {
            let spec = part.spec();
            assert_eq!((spec.width, spec.height), (width, length), "{part:?}");
        }
        assert!(matches!(
            P::Adapter.spec().profile,
            super::Profile::Adapter { top_width: 1.25 }
        ));
        let taper = P::Adapter.spec().wall_at(0);
        assert!((1_f32.atan2(taper.slope).to_degrees() - 55.).abs() < 1e-4);
        let report = Craft::default().check();
        let motors: Vec<_> = report
            .instances()
            .iter()
            .filter(|v| v.part == P::Main || v.part == P::Booster)
            .collect();
        assert_eq!(motors.len(), 3);
        for motor in motors {
            assert!((motor.depth + motor.part.spec().height - 11.582_593).abs() < 1e-5);
        }
    }

    #[test]
    fn fairing_is_a_stageable_inline_ring_with_two_flush_faces() {
        let part = Part::Fairing;
        let spec = part.spec();
        assert_eq!(spec.code, 772);
        assert_eq!(part.category(), super::PartCategory::Aerodynamics);
        assert_eq!((spec.width, spec.height, spec.dry), (2.5, 0.24, 90.));
        assert!(part.inline() && part.axial() && part.stageable());
        assert!(spec.flush_rim(true) && spec.flush_rim(false));
        let mut craft = Craft::empty();
        craft.insert(Part::Core, 0).unwrap();
        craft.insert(part, 1).unwrap();
        craft.insert(Part::Main, 2).unwrap();
        assert_eq!(Craft::decode(&craft.encode()), Ok(craft));
        let mut motor = Craft::empty();
        motor.insert(part, 0).unwrap();
        motor.insert(Part::Engine, 0).unwrap();
    }

    #[test]
    fn stock_panels_mount_in_pairs_and_keep_their_area_and_controls() {
        for code in b"wskitrcea" {
            let part = Part::from_code(u16::from(*code)).unwrap();
            let spec = part.spec();
            let area = 0.5 * (spec.height + spec.wing_tip_chord()) * spec.mount_depth;
            assert!(
                (f64::from(area) - spec.wing_area).abs() < 1e-5,
                "{}",
                spec.title
            );
            let mut craft = Craft::decode("KSP7 0 AaFaHa").unwrap();
            craft.attach(part, 1, 90, 0, 2).unwrap();
            assert_eq!(craft.part(3), Some(Part::Wing));
            assert_eq!(craft.config(3).unwrap().wing.unwrap().preset, part);
            let restored = Craft::decode(&craft.encode()).unwrap();
            assert_eq!(craft, restored);
            let f = Flight::try_new(&restored).unwrap();
            let count = if b"rcea".contains(code) { 2 } else { 0 };
            assert_eq!(f.control_surfaces().count(), count, "{}", spec.title);
        }
    }

    #[test]
    #[ignore = "requires an installed ASTRAL_KSP_PARTS catalogue"]
    fn installed_parts_assemble_save_and_fly() {
        use super::stock::Tank;
        let mut count = 0;
        for &part in parts().iter().filter(|p| p.spec().imported) {
            let mut craft = Craft::empty();
            craft.insert(Tank, 0).unwrap();
            if !part.surface() {
                craft.insert(part, 1).unwrap();
                if part.separator() {
                    craft.insert(Tank, 2).unwrap();
                }
            } else {
                let index = craft
                    .attach(part, 0, 90, 0, 1)
                    .unwrap_or_else(|e| panic!("{}: {e}", part.spec().title));
                let center = craft.check().instances()[1].center();
                let gap = if part.rail() { 0. } else { 0.01 };
                let radius = (Tank.spec().width + part.wall_depth()) * 0.5 + gap;
                assert!((center[0] - radius).abs() < 1e-5);
                if part.rail() {
                    craft.mount(Tank, index).unwrap();
                }
                if part.booster() {
                    let mut config = Config::for_part(part);
                    config.solid = !config.solid;
                    assert!(craft.set_config(index, config).is_err());
                }
            }
            assert_eq!(Craft::decode(&craft.encode()), Ok(craft.clone()));
            let mut f = Flight::try_new(&craft)
                .unwrap_or_else(|err| panic!("{}: {err}", part.spec().title));
            f.orbit_test();
            let (s, bus) = (part.spec(), f.electricity());
            assert_eq!(bus.seats, u32::from(s.crew));
            assert_eq!(bus.probes, usize::from(s.probe));
            assert_eq!(bus.capacity, s.capacity);
            assert_eq!(bus.wheels.x, s.torque);
            assert_eq!(bus.wheels.y, s.roll_torque);
            let before = f.mass();
            f.set_throttle(1.);
            f.step(1. / 60.);
            assert!(f.altitude().is_finite() && f.mass() > 0.);
            if s.thrust > 0. && !part.jet() {
                assert!(f.mass() < before, "{} failed to ignite", s.title);
            }
            count += 1;
        }
        assert!(count > 0, "set ASTRAL_KSP_PARTS to the converted catalogue");
        eprintln!("assembled, saved and flew {count} installed parts");
    }

    #[test]
    fn data_only_parts_keep_their_geometry_and_feed_across_edits_and_staging() {
        let mut craft = Craft::empty();
        craft.insert(TestTank, 0).unwrap();
        craft.insert(Engine, 1).unwrap();
        let rail = craft.attach(TestRail, 0, 90, 0, 2).unwrap();
        craft.mount(TestTank, rail).unwrap();
        let text = "KSP7 0 ~00FEaDa 0,90,0,2,~00FF,0,~00FEa";
        assert_eq!(craft.encode(), text);
        assert_eq!(Craft::decode(text), Ok(craft.clone()));
        let report = craft.check();
        assert_eq!(report.mass, 3. * 1350. + Engine.spec().dry + 2. * 25.);
        assert_eq!(report.instances()[2].part, TestRail);
        assert_eq!(report.instances()[2].depth, 0.375);
        assert_eq!(report.groups[0].instances.len(), 2);
        assert_eq!(report.groups[1].stage.fuel, 1100.);

        craft
            .set_config(
                rail,
                Config {
                    crossfeed: true,
                    ..Config::default()
                },
            )
            .unwrap();
        let (parked, id) = craft.parked(rail, [0, 300, 0], 0).unwrap();
        let restored = Craft::decode(&parked.encode()).unwrap();
        assert_eq!(restored, parked);
        assert_eq!(restored.floating_part(id), Some(TestRail));

        let mut flight = Flight::try_new(&craft).unwrap();
        flight.launch();
        let core = flight.propellants(0);
        flight.step(0.1);
        assert_eq!(flight.propellants(0), core);
        assert!(flight.stages()[1].propellant_mass(3) < 1100.);
        assert!(flight.stage());
        assert_eq!(flight.mass(), 1350. + Engine.spec().dry);
        assert_eq!(flight.propellants(3), None);
    }
}
