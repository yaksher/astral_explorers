//! Editor settings belong to the hardware, so moving a part or changing
//! staging never changes its fill levels or opens a separation boundary.
use super::{assembly::Location::*, *};

/// A shared motor has one throttle valve and a single physical limit.
/// Solid charges cannot be used as proportional reaction jets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum EngineRole {
    #[default]
    Main,
    Reaction,
    Shared,
}

impl EngineRole {
    pub fn main(self) -> bool {
        self != Self::Reaction
    }

    pub fn reaction(self) -> bool {
        self != Self::Main
    }
}

/// Percentages are independent controls on the fuel and oxygen compartments.
/// Routing sizes those compartments from the connected engine designs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Config {
    pub deployed: bool,
    pub crossfeed: bool,
    pub solid: bool,
    pub fuel: u8,
    pub oxidizer: u8,
    pub limit: u8,
    /// Percent of the engine's rated gimbal cone. Zero locks the nozzle.
    pub gimbal_limit: u8,
    pub priority: i8,
    pub role: EngineRole,
    pub wing: Option<Wing>,
    pub tank: Option<TankShape>,
    pub engine: Option<EngineDesign>,
    pub fairing: Option<Fairing>,
    pub separator: Option<SeparationRing>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            deployed: false,
            crossfeed: false,
            solid: false,
            fuel: 100,
            oxidizer: 100,
            limit: 100,
            gimbal_limit: 100,
            priority: 0,
            role: EngineRole::Main,
            wing: None,
            tank: None,
            engine: None,
            fairing: None,
            separator: None,
        }
    }
}

pub(super) const MIX: [f64; 2] = [0.45, 0.55];

impl Config {
    pub fn for_part(part: Part) -> Self {
        Self {
            solid: part.spec().solid,
            wing: Wing::for_preset(part),
            fairing: (part == Part::Fairing).then(Fairing::default),
            separator: (part == Part::StackSeparator).then(SeparationRing::default),
            role: if part.jet() {
                EngineRole::Reaction
            } else {
                EngineRole::Main
            },
            ..Self::default()
        }
    }
    fn valid(self, part: Part) -> bool {
        let s = part.spec();
        if self.deployed && !part.deployable()
            || self.fairing.is_some() != (part == Part::Fairing)
            || self.fairing.is_some_and(|f| !f.valid())
            || self.separator.is_some() != (part == Part::StackSeparator)
            || self.separator.is_some_and(|s| !s.valid())
            || self.tank.is_some_and(|t| !t.valid(part))
            || self.engine.is_some_and(|engine| !engine.valid(part))
            || self.wing.is_some() != (part == Part::Wing)
            || self.wing.is_some_and(|wing| !wing.valid())
        {
            return false;
        }
        self.fuel <= 100
            && self.oxidizer <= 100
            && (self.hardware(part).contents != Contents::Fuel || self.oxidizer == 100)
            && (self.hardware(part).contents != Contents::Oxidizer || self.fuel == 100)
            && self.limit <= 100
            && self.gimbal_limit <= 100
            && (s.gimbal_degrees > 0. || self.gimbal_limit == 100)
            && (-10..=10).contains(&self.priority)
            && (!self.crossfeed || part.rail() || part.separator())
            && (self.solid == s.solid || s.booster_titles.is_some())
            && (!self.role.reaction() || s.thrust > 0. && !self.solid && s.ion_kw == 0.)
            && (s.thrust > 0. || self.limit == 100)
            && (s.fuel > 0. || self.fuel == 100)
            && (s.fuel > 0. && !self.solid && s.ion_kw == 0.
                || self.oxidizer == 100 && self.priority == 0)
    }

    pub fn gimbal_degrees(self, part: Part) -> f64 {
        part.spec().limited_gimbal_degrees(self.gimbal_limit)
    }

    /// Standalone part with the catalogue mixture. Use Report::loaded_amounts
    /// for a tank installed on a craft.
    pub fn amounts(self, part: Part) -> [f64; 3] {
        self.amounts_for(part, part.spec().liquid_mixture().unwrap_or(MIX))
    }

    /// Kilograms of liquid fuel, oxidizer and local propellant (solid or xenon).
    pub fn amounts_for(self, part: Part, mix: [f64; 2]) -> [f64; 3] {
        let s = self.hardware(part);
        let capacity = s.fuel;
        let fuel = capacity * f64::from(self.fuel) / 100.;
        if self.solid || s.ion_kw > 0. {
            [0., 0., fuel]
        } else if s.contents == Contents::Oxidizer {
            [0., capacity * f64::from(self.oxidizer) / 100., 0.]
        } else if s.contents == Contents::Fuel {
            [fuel, 0., 0.]
        } else {
            [
                fuel * mix[0],
                capacity * f64::from(self.oxidizer) / 100. * mix[1],
                0.,
            ]
        }
    }
    pub fn dry(self, part: Part) -> f64 {
        let dry = self.wing.map_or_else(|| self.hardware(part).dry, Wing::dry);
        self.fairing.map_or(dry, |shell| dry + shell.shell_mass())
    }
    pub fn mass(self, part: Part) -> f64 {
        self.amounts(part).iter().sum()
    }
}

impl Craft {
    pub fn config(&self, index: usize) -> Option<Config> {
        if self.is_floating(index) {
            return self.floating_config(index);
        }
        Some(match self.locate(index)? {
            Center(i) => self.stack[i].config,
            Rail(b) => self.rings[b].rail_config,
            Side(b, i) => self.rings[b].stack[i].config,
        })
    }
    pub fn set_config(&mut self, index: usize, config: Config) -> Result<(), &'static str> {
        self.set_config_with_layout(index, config).map(drop)
    }

    /// Try a builder edit against the original design. A seam can come
    /// away as a surface shrinks. Keep the old set intact for cancel/undo
    /// and only join contacts that did not exist before the edit.
    pub fn reconfigured(&self, index: usize, config: Config) -> Result<Self, &'static str> {
        let mut next = self.clone();
        let seams = std::mem::take(&mut next.welds);
        let geometry = next.set_config_with_layout(index, config)?.is_some();
        next.welds = seams;
        if geometry {
            next.refit_links();
            next.weld_new_contacts(self);
        }
        Ok(next)
    }

    /// Return the physical copies when clearance validation already needed
    /// them. A design sweep can use them before discarding the trial craft.
    pub(crate) fn set_config_with_layout(
        &mut self,
        index: usize,
        config: Config,
    ) -> Result<Option<Vec<Instance>>, &'static str> {
        if self.is_floating(index) {
            return self.set_floating_config(index, config).map(|()| None);
        }
        if !config.valid(self.part(index).ok_or("Missing part")?) {
            return Err("Invalid part settings");
        }
        let location = self.locate(index).ok_or("Missing part")?;
        let dst = match location {
            Center(i) => &mut self.stack[i].config,
            Rail(b) => &mut self.rings[b].rail_config,
            Side(b, i) => &mut self.rings[b].stack[i].config,
        };
        let old = std::mem::replace(dst, config);
        if config.deployed != old.deployed
            || config.wing.is_some()
            || config.tank != old.tank
            || config.engine != old.engine
            || config.separator.map(|s| s.diameter_um) != old.separator.map(|s| s.diameter_um)
        {
            let validate = || {
                self.validate_attachments()?;
                if !self.welds.is_empty() {
                    self.with_welds(self.welds.clone())?;
                }
                let layout = self.layout();
                self.clearance(&layout)?;
                self.struts.iter().try_for_each(|s| s.validate(&layout))?;
                Ok(layout)
            };
            let checked = validate();
            if checked.is_err() {
                match location {
                    Center(i) => self.stack[i].config = old,
                    Side(b, i) => self.rings[b].stack[i].config = old,
                    Rail(_) => unreachable!(),
                }
            }
            return checked.map(Some);
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_invalid_settings() {
        let mut c = Craft::default();
        assert_eq!(
            c.config(9).unwrap().amounts(Booster),
            [0., 0., Booster.spec().fuel]
        );
        assert!(!c.config(8).unwrap().crossfeed);
        assert!(!c.config(4).unwrap().crossfeed);
        for (i, config) in [
            (
                4,
                Config {
                    fuel: 99,
                    ..Config::default()
                },
            ),
            (
                9,
                Config {
                    limit: 101,
                    ..Config::default()
                },
            ),
            (
                6,
                Config {
                    priority: -11,
                    ..Config::default()
                },
            ),
            (
                6,
                Config {
                    solid: true,
                    ..Config::default()
                },
            ),
            (
                7,
                Config {
                    crossfeed: true,
                    ..Config::default()
                },
            ),
        ] {
            assert!(c.set_config(i, config).is_err());
        }
        assert_eq!(c, Craft::default());
    }

    #[test]
    fn per_part_settings_survive_parking_saving_and_remounting() {
        let mut c = Craft::default();
        let rail = 8;
        let liquid = Config {
            fuel: 23,
            oxidizer: 45,
            priority: 3,
            limit: 76,
            role: EngineRole::Shared,
            ..Config::default()
        };
        c.set_config(rail + 1, liquid).unwrap();
        let (mut parked, id) = c.parked(rail, [30, 300, 120], 0).unwrap();
        let open = Config {
            crossfeed: true,
            ..Config::default()
        };
        parked.set_config(id, open).unwrap();
        let saved = parked.encode();
        assert!(Craft::decode(&saved.replace(",76,3,B", ",76,3,Z")).is_err());
        assert!(Craft::decode(&saved.replace(",76,3", ",101,3")).is_err());
        let loaded = Craft::decode(&saved).unwrap();
        assert_eq!(loaded, parked);
        let (restored, i) = loaded
            .reattach(
                id,
                Placement::Surface {
                    host: 6,
                    degrees: 90,
                    offset: 152,
                    copies: 2,
                },
                false,
                0,
            )
            .unwrap();
        assert_eq!(restored.config(i), Some(open));
        assert_eq!(restored.config(i + 1), Some(liquid));
    }
}
