//! Placed shell geometry is value data. Edits never change the catalogue or
//! intern new part IDs, even during a continuous drag.
use super::{Config, EngineDesign, Instance, Part, Profile, Spec, catalog::Wall};
use std::{
    f64::consts::PI,
    ops::{Deref, RangeInclusive},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Contents {
    Mixture,
    Fuel,
    Oxidizer,
}

impl Contents {
    pub fn label(self) -> &'static str {
        match self {
            Self::Mixture => "LF + oxidizer",
            Self::Fuel => "Liquid fuel",
            Self::Oxidizer => "Oxidizer",
        }
    }
}

/// Adjustable tanks, dry adapters, closed noses and solid motor cases.
/// A motor has equal case diameters. Its length includes nose and nozzle.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct TankShape {
    pub top_um: i32,
    pub bottom_um: i32,
    pub height_um: i32,
    pub contents: Contents,
    /// Relative load-bearing wall gauge or packing density. Stock is 100%.
    pub frame_pct: u8,
    /// Fullness of the adjustable nose, from conical to tangent at the base.
    pub nose_curve: u8,
    /// Aft center minus fore center along local X and Z in centimetres.
    pub skew_cm: [i16; 2],
}

impl Part {
    /// Identical cell or flywheel units share the available volume.
    /// Their mass, electrical rating and draw scale together.
    pub fn equipment_scale(self, shape: Option<TankShape>) -> f64 {
        if matches!(self, Self::GyroPod | Self::BrickCell)
            && let Some(fit) = shape
            && let Some(stock) = TankShape::for_part(self)
        {
            fit.packed_ratio(stock)
        } else {
            1.
        }
    }
}

impl TankShape {
    fn packed_ratio(self, stock: Self) -> f64 {
        let volume =
            |s: Self| f64::from(s.top_um) * f64::from(s.bottom_um) * f64::from(s.height_um);
        f64::from(self.frame_pct) * 0.01 * volume(self) / volume(stock)
    }

    pub const SKEW_CM: RangeInclusive<i32> = -500..=500;
    pub const THICKNESS: RangeInclusive<i32> = 25_000..=5_000_000;
    pub const TIP: RangeInclusive<i32> = 20_000..=180_000;
    pub const FRAME: RangeInclusive<i32> = 50..=200;
    pub const DIAMETER: RangeInclusive<i32> = 200_000..=15_000_000;
    pub const HEIGHT: RangeInclusive<i32> = 250_000..=65_000_000;

    // Preserve off-grid mating faces without float comparisons in undo or saves.
    pub fn micrometres(m: f32) -> i32 {
        (f64::from(m) * 1e6).round() as i32
    }

    pub fn metres(um: i32) -> f64 {
        f64::from(um) / 1e6
    }

    pub fn for_part(part: Part) -> Option<Self> {
        let spec = part.spec();
        if spec.imported
            || !spec.model.is_empty()
            || !part.box_member()
                && !part.adjustable_shell()
                && !part.cone()
                && !part.adapter()
                && ((!part.tank() && !part.booster()) || spec.fuel <= 0.)
        {
            return None;
        }
        let diameter = Self::micrometres(spec.width);
        Some(Self {
            frame_pct: 100,
            skew_cm: [0; 2],
            nose_curve: part.cone_curve().unwrap_or(0),
            top_um: match spec.profile {
                _ if part.adjustable_shell() => diameter,
                Profile::Nose { .. } => Self::micrometres(spec.wall_profile[0][1] * 2.),
                Profile::Adapter { top_width } => Self::micrometres(top_width),
                _ => diameter,
            },
            bottom_um: if part == Part::TailSpike {
                Self::micrometres(2. * spec.wall_profile.last().unwrap()[1])
            } else if part.box_member() {
                Self::micrometres(spec.mount_depth)
            } else {
                diameter
            },
            height_um: Self::micrometres(spec.height),
            contents: if spec.liquid_only {
                Contents::Fuel
            } else {
                Contents::Mixture
            },
        })
    }
    pub fn valid(self, part: Part) -> bool {
        if Self::for_part(part).is_none()
            || (self.skew_cm != [0; 2]
                && (!part.skewable()
                    || self
                        .skew_cm
                        .into_iter()
                        .any(|n| !Self::SKEW_CM.contains(&i32::from(n)))))
            || !(if part == Part::TailSpike {
                Self::TIP
            } else if part.box_member() {
                Self::THICKNESS
            } else {
                Self::DIAMETER
            })
            .contains(&self.bottom_um)
            || part.adjustable_shell() && self.top_um != self.bottom_um
            || part.docking_port() && self.height_um != Self::micrometres(part.spec().height)
            || !Self::HEIGHT.contains(&self.height_um)
            || !Self::FRAME.contains(&i32::from(self.frame_pct))
            || !part.tank() && self.contents != Contents::Mixture
        {
            return false;
        }
        if part.cone() {
            let upper = if part == Part::TailSpike {
                Self::DIAMETER
            } else {
                Self::TIP
            };
            return upper.contains(&self.top_um) && self.nose_curve <= 100;
        }
        Self::DIAMETER.contains(&self.top_um)
            && self.nose_curve == 0
            && (!part.booster() || self.top_um == self.bottom_um && self.frame_pct == 100)
    }
    pub fn skew(self) -> [f32; 2] {
        self.skew_cm.map(|n| f32::from(n) * 0.01)
    }
    pub fn top(self) -> f32 {
        Self::metres(self.top_um) as f32
    }
    pub fn bottom(self) -> f32 {
        Self::metres(self.bottom_um) as f32
    }
    pub fn height(self) -> f32 {
        Self::metres(self.height_um) as f32
    }
    pub fn width(self) -> f32 {
        self.top().max(self.bottom())
    }
    // The eight bands used by the mesh, mass tensor and collision rings.
    // Integrate the surface and volume of those same frusta for ratings.
    fn curved_measures(self) -> (f64, f64) {
        let shell = Hardware::needle_shell(
            self.height(),
            0.5 * self.top(),
            0.5 * self.bottom(),
            self.nose_curve,
        );
        let mut area = 0.;
        let mut volume = 0.;
        for edge in shell.windows(2) {
            let [y, a] = edge[0].map(f64::from);
            let [z, b] = edge[1].map(f64::from);
            area += (a + b) * (a - b).hypot(z - y);
            volume += (z - y) * (a * a + a * b + b * b);
        }
        let ends = f64::from(shell[0][1]).powi(2) + f64::from(shell[8][1]).powi(2);
        (PI * (area + ends), PI / 3. * volume)
    }

    /// External volume in cubic metres. The preset loading accounts for
    /// domes, insulation, ullage and fairings.
    pub fn volume(self) -> f64 {
        if self.nose_curve > 0 {
            return self.curved_measures().1;
        }
        let a = Self::metres(self.top_um);
        let b = Self::metres(self.bottom_um);
        PI / 12. * Self::metres(self.height_um) * (a * a + a * b + b * b)
    }
    fn area(self) -> f64 {
        if self.nose_curve > 0 {
            return self.curved_measures().0;
        }
        let a = Self::metres(self.top_um) / 2.;
        let b = Self::metres(self.bottom_um) / 2.;
        let h = Self::metres(self.height_um);
        let slant = if self.skew_cm == [0; 2] {
            (a - b).hypot(h)
        } else {
            // The surface area element of a skewed frustum depends on
            // azimuth. Its straight-sided volume stays exactly the same.
            let [x, z] = self.skew().map(f64::from);
            let offset = x.hypot(z);
            (0..32)
                .map(|i| h.hypot(b - a + offset * (PI * i as f64 / 16.).cos()))
                .sum::<f64>()
                / 32.
        };
        PI * (a * a + b * b + (a + b) * slant)
    }
}

/// Per-placement ratings. Static metadata and curves are shared between sizes.
#[derive(Clone, Copy, Debug)]
pub struct Hardware {
    base: &'static Spec,
    pub(crate) nose_curve: Option<u8>,
    capped: bool,
    shrouded: bool,
    pub height: f32,
    pub width: f32,
    pub top_width: f32,
    pub bottom_width: f32,
    pub dry: f64,
    pub fuel: f64,
    pub thrust: f64,
    pub impact: f64,
    pub mount_strength: f32,
    pub ejection_energy: f64,
    pub crush_depth: f32,
    pub mount_depth: f32,
    pub contents: Contents,
}

impl Deref for Hardware {
    type Target = Spec;
    fn deref(&self) -> &Spec {
        self.base
    }
}

impl Hardware {
    pub(crate) fn new(part: Part, shape: Option<TankShape>) -> Self {
        let s = part.spec();
        let mut result = Self {
            base: s,
            nose_curve: part
                .cone_curve()
                .map(|stock| shape.map_or(stock, |t| t.nose_curve)),
            capped: false,
            shrouded: false,
            height: s.height,
            width: s.width,
            top_width: match s.profile {
                Profile::Adapter { top_width } => top_width,
                Profile::Nose { .. } => 2. * s.wall_profile[0][1],
                _ => s.width,
            },
            bottom_width: if part == Part::TailSpike {
                2. * s.wall_profile.last().unwrap()[1]
            } else {
                s.width
            },
            dry: s.dry,
            fuel: s.fuel,
            thrust: s.thrust,
            impact: s.impact,
            mount_strength: s.mount_strength,
            ejection_energy: s.ejection_energy,
            crush_depth: s.crush_depth,
            mount_depth: s.mount_depth,
            contents: if s.liquid_only {
                Contents::Fuel
            } else {
                Contents::Mixture
            },
        };
        if let Some(t) = shape
            && let Some(stock) = TankShape::for_part(part)
        {
            result.contents = t.contents;
            result.height = t.height();
            result.width = t.width();
            result.top_width = t.top();
            result.bottom_width = t.bottom();
            result.mount_depth = t.width();
            let volume = if s.fuel > 0. {
                t.volume() / stock.volume()
            } else {
                1.
            };
            let skin = if part.box_member() {
                // For a rectangular member the stored pair measures beam
                // width and section depth. The load-bearing faces are flat.
                result.width = t.top();
                result.bottom_width = t.top();
                result.mount_depth = t.bottom();
                let area = |s: TankShape| {
                    let (w, d, h) = (
                        f64::from(s.top()),
                        f64::from(s.bottom()),
                        f64::from(s.height()),
                    );
                    (w + d) * h + w * d
                };
                area(t) / area(stock)
            } else {
                if part.docking_port() {
                    result.top_width = 2. * s.wall_profile[0][1] * t.top() / s.width;
                }
                t.area() / stock.area()
            };
            let gauge = f64::from(t.frame_pct) * 0.01;
            // Shell and fittings scale with area. Keep a structural
            // allowance proportional to the supported load at large scale.
            let structure = if part.packed() {
                t.packed_ratio(stock)
            } else if s.fuel == 0. {
                skin * (0.65 * gauge + 0.35)
            } else {
                0.65 * skin * gauge + 0.35 * volume
            };
            result.dry *= structure;
            result.impact *= structure;
            result.fuel *= volume;
            result.thrust *= (f64::from(t.bottom_um) / f64::from(stock.bottom_um)).powi(2);
            result.crush_depth *= t.height() / stock.height();
        }
        result
    }

    fn installed(part: Part, tank: Option<TankShape>, engine: Option<EngineDesign>) -> Self {
        let mut hardware = Self::new(part, tank);
        if let Some(design) = engine {
            hardware.dry = design.dry_mass(part);
            let shoulder = hardware.nozzles().shoulder;
            let height = design.height(part);
            // The bearing is rigid. Only the hardware below it can fold.
            hardware.crush_depth *= (height - shoulder) / (hardware.height - shoulder);
            hardware.height = height;
        }
        hardware
    }

    pub(super) fn set_diameter(&mut self, width: f32) {
        self.width = width;
        self.mount_depth = width;
        self.top_width = width;
        self.bottom_width = width;
    }

    pub fn tapered(&self) -> bool {
        self.top_width != self.bottom_width
    }

    /// Longitudinal cut giving each fragment half the original volume.
    /// The integral of a linear radius squared is linear in its cube.
    pub fn split_station(&self, inset: f32) -> f64 {
        // A dry adapter tears midway between its two reinforcement bands.
        if !self.tapered() || matches!(self.profile, Profile::Adapter { .. }) {
            return 0.5;
        }
        let a = f64::from(0.5 * self.top_width - inset);
        let b = f64::from(0.5 * self.bottom_width - inset);
        let middle = (0.5 * (a * a * a + b * b * b)).cbrt();
        (middle - a) / (b - a)
    }

    pub(crate) fn needle_shell(h: f32, tip: f32, base: f32, curve: u8) -> [[f32; 2]; 9] {
        let mut shell = std::array::from_fn(|i| {
            let t = i as f32 / 8.;
            // Fullness always bows away from the axis, including a tail
            // whose root is at depth zero and tip at the final station.
            let k = if tip > base { -0.01 } else { 0.01 } * f32::from(curve);
            let radius = tip + (base - tip) * t * (1. + k * (1. - t));
            [h * t, radius]
        });
        shell[8] = [h, base];
        shell
    }

    /// Use caller storage only for a procedural contour. A stock fairing,
    /// intake or pod borrows its catalogue rings directly.
    pub fn contour<'a>(&'a self, scratch: &'a mut [[f32; 2]; 9]) -> &'a [[f32; 2]] {
        if self.base.docking && self.width != self.base.width {
            let n = self.base.wall_profile.len();
            for (p, &[depth, r]) in scratch.iter_mut().zip(&self.base.wall_profile) {
                *p = [depth, r * self.width / self.base.width];
            }
            &scratch[..n]
        } else if let Some(curve) = self.nose_curve {
            *scratch = Self::needle_shell(
                self.height,
                self.top_width * 0.5,
                self.bottom_width * 0.5,
                curve,
            );
            scratch
        } else {
            &self.base.wall_profile
        }
    }

    pub fn adapter_shell(&self) -> [[f32; 2]; 4] {
        let top = self.top_width * 0.5;
        let base = self.bottom_width * 0.5;
        [
            [0., top],
            [Spec::ADAPTER_COLLAR, top],
            [self.height - Spec::ADAPTER_COLLAR, base],
            [self.height, base],
        ]
    }

    pub fn adapter_radius(&self, depth: f32) -> f32 {
        let t = (depth - Spec::ADAPTER_COLLAR) / (self.height - 2. * Spec::ADAPTER_COLLAR);
        0.5 * (self.top_width + (self.bottom_width - self.top_width) * t.clamp(0., 1.))
    }

    pub fn booster_shell(&self) -> [[f32; 2]; 9] {
        let mut shell =
            Spec::BOOSTER_SHELL.map(|[d, r]| [d * (self.height / 5.), r * (self.width / 1.25)]);
        let radius = self.width * 0.5;
        if self.capped {
            for p in &mut shell[..4] {
                p[1] = radius;
            }
        }
        if self.shrouded {
            for p in &mut shell[6..] {
                p[1] = radius;
            }
        }
        shell
    }

    pub(crate) fn wall_at(&self, offset: i16) -> Wall {
        if matches!(self.profile, Profile::Nose { .. }) {
            let depth = 0.5 * self.height + f32::from(offset) * 0.01;
            return Wall::on_profile(depth, self.contour(&mut [[0.; 2]; 9]));
        }
        if matches!(self.profile, Profile::Adapter { .. }) {
            let depth = 0.5 * self.height + f32::from(offset) * 0.01;
            return Wall::on_profile(depth, &self.adapter_shell());
        }
        if self.capped
            || self.shrouded
            || self.tapered()
            || self.base.height != self.height
            || self.base.width != self.width
        {
            let depth = 0.5 * self.height + f32::from(offset) / 100.;
            if matches!(self.profile, super::Profile::Booster) {
                return Wall::on_profile(depth, &self.booster_shell());
            }
            let slope = 0.5 * (self.bottom_width - self.top_width) / self.height;
            Wall {
                depth,
                slope,
                radius: 0.5 * self.top_width + depth * slope,
            }
        } else {
            self.base.wall_at(offset)
        }
    }
}

impl Config {
    pub fn hardware(self, part: Part) -> Hardware {
        let mut fitted = Hardware::installed(part, self.tank, self.engine);
        if let Some(fairing) = self.fairing {
            fitted.set_diameter(fairing.ring_width());
        }
        if let Some(ring) = self.separator {
            ring.fit(&mut fitted);
        }
        fitted
    }
    pub fn tank_shape(self, part: Part) -> Option<TankShape> {
        self.tank.or_else(|| TankShape::for_part(part))
    }
}

impl Instance {
    pub(crate) fn frame_scale(self) -> f64 {
        if let Some(ring) = self.separator {
            return ring.reinforcement();
        }
        self.tank.map_or(1., |t| f64::from(t.frame_pct) * 0.01)
    }

    /// A stack node may carry a load without offering a circular joint.
    /// Motors gain flat faces from their installed mounts and sleeves.
    pub fn flush_face(self, top: bool) -> bool {
        let spec = self.part.spec();
        if self.floating || self.wing.is_some() || spec.imported || !spec.model.is_empty() {
            return false;
        }
        match spec.profile {
            Profile::Booster => {
                if top {
                    self.capped
                } else {
                    !self.exposed
                }
            }
            Profile::Engine { .. } if self.part.tractor() => !top,
            Profile::Engine { .. } => !self.exposed || (top && !spec.airbreathing),
            _ => spec.flush_rim(top),
        }
    }

    /// Diameter of the opposite face at a concentric joint. Both the
    /// editor magnets and installed engine sleeves use the flown geometry.
    pub fn touching_diameter(self, other: Self, above: bool) -> Option<f32> {
        if self.column != other.column || !other.part.axial() || other.wing.is_some() {
            return None;
        }
        let (top, base) = if above { (other, self) } else { (self, other) };
        let a = top.transform();
        let b = base.transform();
        let close =
            |p: [f32; 3], q: [f32; 3]| p.into_iter().zip(q).all(|(x, y)| (x - y).abs() < 0.002);
        let up = [0., 1., 0.];
        if !close(a.point([0., -top.height(), 0.]), b.point([0.; 3]))
            || !close(a.direction(up), b.direction(up))
        {
            return None;
        }
        let shape = other.hardware();
        Some(if above {
            shape.bottom_width
        } else {
            shape.top_width
        })
    }

    /// Exact target shared by inline placement and the size sliders.
    /// An out-of-range face cannot be matched by clamping to a different size.
    pub fn socket_diameter_um(self, other: Self, above: bool) -> Option<i32> {
        let width = self.touching_diameter(other, above)?;
        // Keep the stored integer on a custom socket. A trip through f32 at
        // a large diameter can change a micrometre and break exact matches.
        let um = if let Some(t) = other.tank {
            if above { t.bottom_um } else { t.top_um }
        } else if let Some(r) = other.separator {
            r.diameter_um
        } else {
            TankShape::micrometres(width)
        };
        TankShape::DIAMETER.contains(&um).then_some(um)
    }

    pub(super) fn fit_shrouds(column: &mut [Self]) {
        // The release ring carries the sleeve mass. A single larger
        // neighbour alone must never enlarge the nozzle or its mount.
        for slot in 1..column.len().saturating_sub(1) {
            let v = column[slot];
            let base = column[slot + 1];
            if v.part.motor()
                && base.part.separator()
                && !v.part.spec().airbreathing
                && v.part.spec().model.is_empty()
                && let Some(top) = v.touching_diameter(column[slot - 1], true)
                && let Some(bottom) = v.touching_diameter(base, false)
                && (top * 100.).round() == (bottom * 100.).round()
                && bottom > v.width()
            {
                column[slot].shroud_width = bottom;
            }
        }
    }

    pub(super) fn sleeved(self) -> bool {
        self.shroud_width > 0. && (!self.exposed || self.part == Part::Fairing)
    }

    pub fn hardware(self) -> Hardware {
        let mut fitted = Hardware::installed(self.part, self.tank, self.engine);
        if self.exposed
            && let Some(prop) = fitted.prop_installation()
        {
            fitted.top_width = prop.mount;
            fitted.bottom_width = prop.mount;
        }
        if self.sleeved() {
            fitted.set_diameter(self.shroud_width);
        }
        if let Some(ring) = self.separator {
            ring.fit(&mut fitted);
        }
        if self.deployed && self.part.leaves() > 1 {
            fitted.width = self.width();
            fitted.top_width = fitted.width;
            fitted.bottom_width = fitted.width;
        }
        fitted.capped = self.capped;
        fitted.shrouded = self.part.booster() && !self.exposed;
        fitted
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        craft::{Craft, EngineDesign, stock::*},
        flight::Flight,
    };

    #[test]
    fn workshop_dimensions_drive_layout_mass_and_save() {
        use crate::flight::Flight;
        for member in [
            Part::Girder,
            Part::Deck,
            Part::Lattice,
            Part::LandingSkid,
            Part::TrimBlock,
        ] {
            let mut c = Craft::empty();
            c.insert(Part::Core, 0).unwrap();
            let id = if member.box_member() {
                c.attach(member, 0, 90, 0, 2).unwrap()
            } else {
                c.insert(member, 1).unwrap();
                1
            };
            let mut cfg = c.config(id).unwrap();
            let mut t = cfg.tank_shape(member).unwrap();
            t.top_um = 900_000;
            t.bottom_um = if member.box_member() {
                75_000
            } else {
                1_500_000
            };
            t.height_um = 4_000_000;
            t.frame_pct = 125;
            cfg.tank = Some(t);
            c.set_config(id, cfg).unwrap();
            assert_eq!(Craft::decode(&c.encode()).unwrap(), c);
            let r = c.check();
            let v = r.instances()[1];
            assert_eq!(v.height(), 4.);
            if member.box_member() {
                assert_eq!([v.width(), v.wall_depth()], [0.9, 0.075]);
            }
            assert_ne!(member.spec().dry, v.dry());
            if member == Part::TrimBlock {
                close(v.dry(), 0.9 * 0.075 * 4. * 2500. * 1.25);
            }
            assert!((Flight::try_new(&c).unwrap().mass() - r.mass).abs() < 1e-6);
        }
    }

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6 * b.abs().max(1.), "{a} != {b}");
    }

    fn set(c: &mut Craft, i: usize, shape: TankShape) -> Result<(), &'static str> {
        let mut config = c.config(i).unwrap();
        config.tank = Some(shape);
        c.set_config(i, config)
    }

    #[test]
    fn reverse_adapter_keeps_collars_wall_and_separate_tank_settings() {
        let c =
            Craft::decode("KSP15 0 AaBa[1.25:3.07:2:M]Ia[3.07:0.99:3.2:M]Ba[0.99:1.25:1.7:F]Da")
                .unwrap();
        let cfg = c.config(2).unwrap();
        let s = cfg.hardware(Adapter);
        assert_eq!((s.top_width, s.bottom_width, s.width), (3.07, 0.99, 3.07));
        assert!(s.dry > Adapter.spec().dry);
        assert_eq!(cfg.amounts(Adapter), [0.; 3]);
        assert_eq!(s.split_station(0.), 0.5);
        assert_eq!(s.wall_at(-154).slope, 0.);
        assert_eq!(s.wall_at(154).slope, 0.);
        close(s.wall_at(0).radius.into(), 1.015);
        close(s.wall_at(0).slope.into(), -1.04 / 2.96);
        let layout = c.check();
        let parts = layout.instances();
        close((parts[3].depth - parts[2].depth).into(), 3.2);
        assert_eq!(c, Craft::decode(&c.encode()).unwrap());
        assert!(Craft::decode("KSP15 0 Ia[1.25:2.5:1.7:F]").is_err());
        assert!(Craft::decode("KSP15 0 Ia[1.25:2.5:0.24:M]").is_err());
    }

    #[test]
    fn custom_cones_fit_opposite_sockets_and_remain_closed_at_the_tip() {
        use crate::craft::{Placement, Source};
        for p in [Part::VectorNose, Part::CrownNose, Part::TailSpike] {
            let aft = p == Part::TailSpike;
            let mut seed = Craft::empty();
            seed.insert(Part::SparFuselage, 0).unwrap();
            let (mut c, id) = seed
                .placed(
                    Source::New(p),
                    Placement::Node {
                        index: 0,
                        top: !aft,
                    },
                    false,
                )
                .unwrap();
            let mut cfg = c.config(id).unwrap();
            let mut shape = cfg.tank.unwrap();
            assert!(shape.valid(p));
            assert_eq!(if aft { shape.top() } else { shape.bottom() }, 1.9);
            let mut previous = 0.;
            for curve in [0, 50, 100] {
                shape.nose_curve = curve;
                shape.height_um = 3_750_000;
                cfg.tank = Some(shape);
                c.set_config(id, cfg).unwrap();
                let hw = c.check().instances()[id].hardware();
                let mut tmp = [[0.; 2]; 9];
                let rings = hw.contour(&mut tmp);
                assert_eq!(rings[0], [0., 0.5 * hw.top_width]);
                assert_eq!(rings[8], [3.75, 0.5 * hw.bottom_width]);
                assert_eq!(hw.wall_at(0).radius, rings[4][1]);
                assert!(hw.dry > previous);
                previous = hw.dry;
                assert!(!c.can_node(Source::New(Part::Tank), id, !aft, false));
                assert_eq!(Craft::decode(&c.encode()).unwrap(), c);
            }
        }
    }

    #[test]
    fn needle_matches_its_socket_and_rebuilds_the_same_wall_at_all_curvatures() {
        use crate::craft::{Placement, Source};
        let host = Part::SparFuselage;
        let mut seed = Craft::empty();
        seed.insert(host, 0).unwrap();
        let mut section = seed.config(0).unwrap();
        let mut f = section.tank_shape(host).unwrap();
        f.top_um = 1_250_000;
        section.tank = Some(f);
        seed.set_config(0, section).unwrap();
        let nose = Part::NeedleNose;
        let (mut craft, i) = seed
            .placed(
                Source::New(nose),
                Placement::Node {
                    index: 0,
                    top: true,
                },
                false,
            )
            .unwrap();
        let mut cfg = craft.config(i).unwrap();
        let mut t = cfg.tank_shape(nose).unwrap();
        assert_eq!(t.bottom(), f.top());
        t.height_um = 4_000_000;
        t.top_um = 120_000;
        let mut last = (0., 0., 0.);
        for curve in [0, 25, 75, 100] {
            t.nose_curve = curve;
            cfg.tank = Some(t);
            craft.set_config(i, cfg).unwrap();
            let report = craft.check();
            let instance = report.instances()[0];
            let shape = instance.hardware();
            let mut buf = [[0.; 2]; 9];
            let rings = shape.contour(&mut buf);
            assert_eq!(rings[0], [0., 0.06]);
            assert_eq!(rings[8], [4., f.top() * 0.5]);
            assert!(rings.windows(2).all(|p| p[1][1] > p[0][1]));
            let middle = shape.wall_at(0);
            assert_eq!(middle.radius, rings[4][1]);
            assert!(middle.radius > last.0 && t.volume() > last.1 && shape.dry > last.2);
            last = (middle.radius, t.volume(), shape.dry);
            assert_eq!(shape.fuel, 0.);
            assert_eq!(Craft::decode(&craft.encode()).unwrap(), craft);
        }
    }

    #[test]
    fn tank_shape_moves_sockets_centre_and_hull_with_the_wider_end() {
        let mut c = Craft::decode("KSP7 0 AaBaDa").unwrap();
        let t = TankShape {
            top_um: 1_250_000,
            bottom_um: 2_500_000,
            height_um: 3_400_000,
            ..TankShape::for_part(Tank).unwrap()
        };
        set(&mut c, 1, t).unwrap();
        let report = c.check();
        let p = report.instances()[1];
        let s = p.hardware();
        close(
            t.volume(),
            PI / 12. * 3.4 * (1.25 * 1.25 + 1.25 * 2.5 + 2.5 * 2.5),
        );
        close(s.fuel, Tank.spec().fuel * 14. / 3.);
        close(
            f64::from(report.instances()[2].depth),
            f64::from(Capsule.spec().height) + 3.4,
        );
        close(
            report.mass,
            Capsule.spec().dry + s.dry + s.fuel + Engine.spec().dry,
        );
        let a = Flight::try_new(&c).unwrap().center_and_spin().0;
        set(
            &mut c,
            1,
            TankShape {
                top_um: 2_500_000,
                bottom_um: 1_250_000,
                ..t
            },
        )
        .unwrap();
        let b = Flight::try_new(&c).unwrap().center_and_spin().0;
        close(b.y - a.y, (s.dry + s.fuel) / report.mass * 3.4 * 3. / 14.);
        let wall = s.wall_at(0);
        close(f64::from(wall.radius), 0.9375);
        close(f64::from(wall.slope), 0.625 / 3.4);
        c.attach(Solar, 1, 0, 120, 2).unwrap();
        let original = c.clone();
        assert!(
            set(
                &mut c,
                1,
                TankShape {
                    height_um: 1_500_000,
                    ..t
                }
            )
            .is_err()
        );
        assert_eq!(original, c);
        assert_eq!(c, Craft::decode(&c.encode()).unwrap());
    }

    #[test]
    fn tank_shape_separate_pools_feed_only_as_a_pair_and_retain_custom_engine() {
        let mut c = Craft::decode("KSP7 0 AaBaBaDa").unwrap();
        let stock = TankShape::for_part(Tank).unwrap();
        let mut engine = c.config(3).unwrap();
        engine.engine = EngineDesign::for_part(Engine);
        c.set_config(3, engine).unwrap();
        for i in 1..=2 {
            set(
                &mut c,
                i,
                TankShape {
                    contents: Contents::Fuel,
                    ..stock
                },
            )
            .unwrap();
        }
        close(c.check().dv, 0.);
        set(
            &mut c,
            2,
            TankShape {
                contents: Contents::Oxidizer,
                ..stock
            },
        )
        .unwrap();
        let mut ox = c.config(2).unwrap();
        ox.oxidizer = 50;
        c.set_config(2, ox).unwrap();
        let code = c.encode();
        assert!(code.starts_with("KSP15 "));
        assert_eq!(Craft::decode(&code).unwrap(), c);
        let mut f = Flight::try_new(&c).unwrap();
        let kg = Tank.spec().fuel;
        assert_eq!(f.propellants(1).unwrap(), [kg, 0., 0.]);
        assert_eq!(f.propellants(2).unwrap(), [0., 0.5 * kg, 0.]);
        f.orbit_test();
        f.set_throttle(1.);
        f.step(0.5);
        let lf = kg - f.propellants(1).unwrap()[0];
        let oxygen = 0.5 * kg - f.propellants(2).unwrap()[1];
        assert!(lf > 0.);
        close(oxygen / lf, 2.27); // The custom Pico defaults to kerosene and LOX.
        for bad in [
            "[0:1.25:1.7:F]",
            "[1.25:1.25:1.7:?]",
            "[1.25:1.25:70:F]",
            "[1.25:1.25:1.7:F:0]",
        ] {
            assert!(Craft::decode(&code.replacen("[1.25:1.25:1.7:F]", bad, 1)).is_err());
        }
        assert!(Craft::decode("KSP15 0 Aa[1.25:1.25:1.7:F]").is_err());
    }

    #[test]
    fn tank_shape_scales_both_solid_cases_and_preserves_limiting_fraction() {
        let mut c = Craft::decode("KSP7 0 AaFaHa 1,90,0,2,0,0,Ga").unwrap();
        let mut cfg = c.config(3).unwrap();
        let t = TankShape::for_part(Booster).unwrap();
        cfg.tank = Some(TankShape {
            top_um: t.top_um * 2,
            bottom_um: t.bottom_um * 2,
            height_um: t.height_um * 2,
            ..t
        });
        cfg.limit = 70;
        c.set_config(3, cfg).unwrap();
        let report = c.check();
        let mut f = Flight::try_new(&c).unwrap();
        f.orbit_test();
        for slot in [3, 4] {
            let v = report.instances()[slot];
            let supply = f.part_supply(slot).unwrap();
            close(supply.amounts[2], Booster.spec().fuel * 8.);
            close(f.engine_rating(slot).thrust, Booster.spec().thrust * 4.);
            close(supply.limiter, 0.7);
            close(f64::from(v.height()), f64::from(Booster.spec().height) * 2.);
            close(
                f64::from(v.x.abs()),
                (f64::from(v.width()) + f64::from(Core.spec().width)) * 0.5 + 0.01,
            );
        }
        assert_eq!(Craft::decode(&c.encode()).unwrap(), c);
        assert!(
            set(
                &mut c,
                3,
                TankShape {
                    top_um: 2_000_000,
                    ..t
                }
            )
            .is_err()
        );
    }
}
