//! Dimensions travel with the placed panel. Catalogue entries only provide
//! starting geometry, skin thickness and the mass of that size of panel.
use super::{Airfoil, Instance, Part, TankShape};
use std::ops::RangeInclusive;

/// The control configuration of a wing panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum WingControl {
    Fixed,
    Movable,
    Aileron,
}

/// Chords and span in centimetres. Positive sweep moves the tip mid-chord
/// aft. The root stays at the original wall socket through every edit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Wing {
    pub preset: Part,
    pub span_cm: u16,
    pub root_cm: u16,
    pub tip_cm: u16,
    pub sweep_deg: i16,
    pub control: WingControl,
    pub airfoil: Option<Airfoil>,
}

impl Wing {
    pub const SPAN_CM: RangeInclusive<i32> = 25..=1200;
    pub const ROOT_CM: RangeInclusive<i32> = 20..=600;
    pub const TIP_CM: RangeInclusive<i32> = 0..=600;
    pub const SWEEP_DEG: RangeInclusive<i32> = -60..=60;
    pub const AILERON_START: f64 = 0.5;
    pub const AILERON_END: f64 = 0.93;
    pub const AILERON_HINGE: f64 = 0.75;

    pub fn for_preset(preset: Part) -> Option<Self> {
        let s = preset.spec();
        (s.wing_area > 0.).then(|| Self {
            preset,
            span_cm: (100. * s.mount_depth).round() as u16,
            root_cm: (100. * s.height).round() as u16,
            tip_cm: (100. * s.wing_tip_chord()).round() as u16,
            sweep_deg: s.wing_sweep_deg,
            control: if s.control_surface {
                WingControl::Movable
            } else {
                WingControl::Fixed
            },
            airfoil: None,
        })
    }

    pub fn movable(self) -> bool {
        matches!(self.control, WingControl::Movable | WingControl::Aileron)
    }

    /// Coordinates relative to panel centre, in the part's local frame.
    pub fn moving_skin(self, y: f64, z: f64) -> bool {
        match self.control {
            WingControl::Fixed => false,
            WingControl::Movable => true,
            WingControl::Aileron => {
                let t = z / self.span() + 0.5;
                let chord = self.root() + t * (self.tip() - self.root());
                (Self::AILERON_START..=Self::AILERON_END).contains(&t)
                    && y + t * self.sweep_offset() <= (0.5 - Self::AILERON_HINGE) * chord
            }
        }
    }

    pub fn valid(self) -> bool {
        self.preset.spec().wing_area > 0.
            && self.airfoil.is_none_or(Airfoil::valid)
            && Self::SPAN_CM.contains(&self.span_cm.into())
            && Self::ROOT_CM.contains(&self.root_cm.into())
            && Self::TIP_CM.contains(&self.tip_cm.into())
            && Self::SWEEP_DEG.contains(&self.sweep_deg.into())
    }

    pub fn span(self) -> f64 {
        f64::from(self.span_cm) / 100.
    }
    pub fn root(self) -> f64 {
        f64::from(self.root_cm) / 100.
    }
    pub fn tip(self) -> f64 {
        f64::from(self.tip_cm) / 100.
    }
    pub fn sweep_offset(self) -> f64 {
        self.span() * f64::from(self.sweep_deg).to_radians().tan()
    }
    /// Aft displacement per metre along the span at the trailing edge.
    pub(crate) fn trailing_slope(self) -> f64 {
        (self.sweep_offset() + 0.5 * (self.tip() - self.root())) / self.span()
    }
    pub fn area(self) -> f64 {
        self.span() * (self.root() + self.tip()) * 0.5
    }
    pub fn width(self) -> f64 {
        // A centered envelope for clearance, inertia and the contact boxes.
        self.airfoil.map_or_else(
            || f64::from(self.preset.spec().width),
            |foil| foil.envelope() * self.root().max(self.tip()),
        )
    }
    pub fn dry(self) -> f64 {
        // Keep the preset's areal density, including the rounding of its
        // nominal tip chord to the editor's centimetre grid.
        let original = Self::for_preset(self.preset).unwrap();
        self.preset.spec().dry * (self.area() / original.area())
    }

    /// Axial offsets aft of the socket at the leading and trailing extremes.
    pub fn limits(self) -> (f32, f32) {
        let tip = self.sweep_offset();
        (
            (-0.5 * self.root()).min(tip - 0.5 * self.tip()) as f32,
            (0.5 * self.root()).max(tip + 0.5 * self.tip()) as f32,
        )
    }
}

impl Instance {
    pub fn height(self) -> f32 {
        if let Some(engine) = self.engine {
            return engine.height(self.part);
        }
        self.wing.map_or_else(
            || {
                self.tank
                    .map_or_else(|| self.part.spec().height, TankShape::height)
            },
            |w| w.root() as f32,
        )
    }
    pub fn width(self) -> f32 {
        if self.deployed && self.part.leaves() > 1 {
            return self.part.spec().width * self.part.leaves() as f32;
        }
        if self.part.box_member() {
            return self.hardware().width;
        }
        if let Some(ring) = self.separator {
            return ring.diameter();
        }
        if self.sleeved() {
            return self.shroud_width;
        }
        self.wing.map_or_else(
            || {
                self.tank
                    .map_or_else(|| self.part.spec().width, TankShape::width)
            },
            |w| w.width() as f32,
        )
    }
    pub fn wall_depth(self) -> f32 {
        if self.part.box_member() {
            return self.hardware().mount_depth;
        }
        if let Some(ring) = self.separator {
            return ring.diameter();
        }
        if self.sleeved() {
            return self.shroud_width;
        }
        self.wing.map_or_else(
            || {
                self.tank
                    .map_or_else(|| self.part.wall_depth(), TankShape::width)
            },
            |w| w.span() as f32,
        )
    }
    pub fn dry(self) -> f64 {
        let dry = self.wing.map_or_else(|| self.hardware().dry, Wing::dry);
        self.fairing.map_or(dry, |shell| dry + shell.shell_mass())
    }
    pub fn movable_panel(self) -> bool {
        self.wing.is_some_and(Wing::movable)
    }
}
