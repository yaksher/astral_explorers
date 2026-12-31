//! Read only the selected physical member. No simulation commands or edits.
use super::*;
use astral_explorers::craft::{Config, EngineRole};
use std::fmt::{Display, Write};

struct Conductivity(f64);

impl Display for Conductivity {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let k = self.0;
        // A custom decimal must fit alongside its label at either UI scale.
        if k.fract() == 0. {
            write!(out, "{k} W/(m K)")
        } else if (0.1..10_000.).contains(&k) {
            write!(out, "{k:.2} W/(m K)")
        } else {
            write!(out, "{k:.2e} W/(m K)")
        }
    }
}

#[derive(Default)]
pub(super) struct Row {
    pub label: &'static str,
    pub value: String,
    pub color: Color,
    pub bar: Option<f32>,
}

#[derive(Default)]
pub(super) struct Readings {
    used: usize,
    pub title: &'static str,
    pub state: &'static str,
    pub ink: Color,
    pub rows: Vec<Row>,
}

impl Readings {
    // Reuse each open window's strings as values change every frame.
    fn line(&mut self, label: &'static str, value: impl Display, color: Color) -> &mut Row {
        if self.used == self.rows.len() {
            self.rows.push(Row::default());
        }
        let row = &mut self.rows[self.used];
        self.used += 1;
        row.label = label;
        row.color = color;
        row.bar = None;
        row.value.clear();
        write!(&mut row.value, "{value}").unwrap();
        row
    }

    fn meter(&mut self, label: &'static str, value: impl Display, ratio: f64, color: Color) {
        self.line(label, value, color).bar = Some(ratio.clamp(0., 1.) as f32);
    }

    pub fn refresh(&mut self, f: &Flight, i: usize) {
        self.used = 0;
        let v = f.display_group().instances[i];
        let s = v.wing.map_or(v.part, |wing| wing.preset).spec();
        let ion = s.ion_kw > 0.;
        let prop = f.propeller_output(i);
        let rpm = prop
            .as_ref()
            .and_then(|_| f.propeller_hz(i))
            .unwrap_or_default()
            * 60.;
        let supply = f.part_supply(i).unwrap();
        let heat = f.part_heat(i).unwrap_or_default();
        let impact = f.impact_damage().get(i).copied().unwrap_or(0);
        let failed = heat.damage >= 1. || impact >= 100;
        let on_pad = f.status == Status::Pad;
        let jammed = !on_pad && f.jammed(i);
        let leak = f.leak_rate(0, i);
        let damage = f64::from(impact).max(heat.damage * 100.);
        let thrust = prop
            .as_ref()
            .map_or_else(|| f.engine_output(i), |p| p.thrust);
        let (state, ink) = if failed {
            ("FAILED", RED)
        } else if leak > 0. {
            ("LEAKING", RED)
        } else if jammed {
            ("JAMMED", AMBER)
        } else if damage > 0. {
            ("DAMAGED", AMBER)
        } else if ion
            && f.throttle > 0.
            && supply.enabled
            && supply.supplied
            && supply.limiter > 0.
            && f.pressure_atm() == 0.
            && f.electricity().ion_scale() < 1.
        {
            ("POWER LIMIT", AMBER)
        } else if s.airbreathing {
            air::state(f, i, supply, thrust)
        } else if thrust > 0. {
            ("FIRING", LAMP)
        } else if s.thrust > 0. || prop.is_some() {
            if supply.limiter == 0. {
                ("DISABLED", MUTED)
            } else if ion && f.pressure_atm() > 0. {
                ("VACUUM ONLY", AMBER)
            } else if on_pad || !supply.enabled {
                (if on_pad { "STAGED" } else { "INACTIVE" }, SILVER)
            } else if ion && supply.amounts[2] == 0. {
                ("NO XENON", AMBER)
            } else if !ion && !supply.supplied {
                ("NO FUEL", AMBER)
            } else {
                ("IDLE", MINT)
            }
        } else if s.fuel > 0. && supply.amounts.iter().all(|&a| a == 0.) {
            ("EMPTY", AMBER)
        } else {
            ("NOMINAL", LAMP)
        };
        self.title = s
            .booster_titles
            .as_ref()
            .map_or(&s.title, |names| &names[usize::from(supply.solid)]);
        self.state = state;
        self.ink = ink;
        if let Some(ring) = v.separator {
            self.line("Diameter", format_args!("{} m", ring.diameter()), MINT);
            self.line(
                "Explosive charge",
                format_args!("{} g", ring.charge_g),
                AMBER,
            );
            self.line(
                "Reinforcement",
                format_args!("{}%", ring.reinforcement_pct),
                BLUE,
            );
        }
        if ion {
            let fraction = (thrust / s.thrust).clamp(0., 1.);
            let power = fraction * s.ion_kw;
            let flow = thrust / (s.isp * flight::G0) * 1e6;
            let xenon = supply.amounts[2];
            self.meter(
                "Thrust",
                format_args!("{:.1} mN", thrust * 1000.),
                fraction,
                MINT,
            );
            self.line(
                "Thrust limit",
                format_args!("{:.0}%", supply.limiter * 100.),
                WHITE,
            );
            self.line("Specific impulse", format_args!("{:.1} s", s.isp), WHITE);
            self.meter(
                "Input power",
                format_args!("{power:.2} / {:.2} kW", s.ion_kw),
                fraction,
                MINT,
            );
            self.meter(
                "Xenon",
                format_args!("{xenon:.1} / {:.1} kg", s.fuel),
                xenon / s.fuel,
                BLUE,
            );
            self.line("Xenon flow", format_args!("{flow:.3} mg/s"), WHITE);
            if leak > 0. {
                self.line("Xenon leak", format_args!("{leak:.2} kg/s"), RED);
            }
        } else if let (Some(p), Some(installation)) = (prop, s.prop_installation()) {
            let rated = installation.shaft_kw;
            self.meter(
                "Shaft power",
                format_args!("{:.1} / {rated:.0} kW", p.shaft_kw),
                p.shaft_kw / rated.max(1e-9),
                MINT,
            );
            self.line(
                "Propeller",
                format_args!("{rpm:.0} rpm / {:.4} m", installation.diameter_m),
                SILVER,
            );
            self.line("Thrust", format_args!("{:.2} kN", p.thrust * 0.001), MINT);
            self.line("Fuel flow", format_args!("{:.4} kg/s", p.fuel_kg_s), WHITE);
            self.meter(
                "Propulsive efficiency",
                format_args!("{:.1}%", p.efficiency * 100.),
                p.efficiency,
                MINT,
            );
            self.line(
                if installation.tractor {
                    "Nose tractor"
                } else {
                    "Aft pusher"
                },
                format_args!("{} blades", installation.blades),
                SILVER,
            );
        } else if s.thrust > 0. {
            let role = match supply.role {
                EngineRole::Main => "Main",
                EngineRole::Reaction => "RCS",
                EngineRole::Shared => "Main + RCS",
            };
            let rating = f.engine_rating(i);
            let isp = rating.isp;
            let rated = rating.thrust;
            let ratio = v
                .engine
                .map(|design| design.propellant.oxidizer_ratio())
                .or(s.oxidizer_ratio);
            let mixture = v
                .engine
                .map(|design| design.propellant.mixture())
                .or_else(|| s.liquid_mixture());
            if let Some(design) = v.engine {
                self.line(
                    "Propellant",
                    format_args!("{} / LOX", design.propellant.name()),
                    MINT,
                );
            }
            if let Some(ratio) = ratio {
                self.line("O/F by mass", format_args!("{ratio:.2} / 1"), WHITE);
            }
            if !s.airbreathing {
                self.line("Engine", role, SILVER);
            }
            if let Some(gimbal) = f.gimbal_reading(i) {
                self.line(
                    "Tilt / target",
                    format_args!(
                        "{:.1} / {:.1} deg",
                        gimbal.angle.to_degrees(),
                        gimbal.target.to_degrees()
                    ),
                    WHITE,
                );
                self.travel("Gimbal", gimbal.remaining);
            }
            self.meter(
                "Thrust",
                format_args!("{:.2} kN", thrust * 0.001),
                thrust / rated.max(1e-9),
                MINT,
            );
            if s.airbreathing {
                let hot = crate::air_power::high_speed(s);
                let response = f.engine_response(i).unwrap_or_default();
                self.meter(
                    if hot { "Burn response" } else { "Spool" },
                    format_args!("{:.0}%", 100. * response),
                    response,
                    if thrust > 0. { MINT } else { SILVER },
                );
                if s.air_draw_kg_s > 0. {
                    self.meter(
                        if f.throttle == 0. && !f.jet_controlled(i) {
                            "Air at full load"
                        } else {
                            "Class air supply"
                        },
                        format_args!("{:.0}%", 100. * supply.intake),
                        supply.intake,
                        if supply.intake < 0.999 { AMBER } else { MINT },
                    );
                }
                // Leave room for all three meters on the smallest first page.
                self.line("Engine", role, SILVER);
            }
            if supply.solid {
                self.line(
                    "Thrust limit",
                    format_args!("{:.0}%", supply.limiter * 100.),
                    WHITE,
                );
            }
            self.line("Specific impulse", format_args!("{isp:.1} s"), WHITE);
            let flow = thrust / (isp * flight::G0).max(1e-9);
            if let Some(mixture) = mixture {
                let [fuel, oxidizer] = mixture.map(|share| flow * share);
                self.line("Fuel flow", format_args!("{fuel:.2} kg/s"), MINT);
                self.line(
                    if v.engine.is_some() {
                        "Oxygen flow"
                    } else {
                        "Oxidizer flow"
                    },
                    format_args!("{oxidizer:.2} kg/s"),
                    BLUE,
                );
            } else {
                self.line("Fuel flow", format_args!("{flow:.2} kg/s"), WHITE);
            }
        }
        if let Some(e) = s.air_envelope() {
            if let Some(class) = s.air_class() {
                self.line(
                    if s.intake_kg_s > 0. {
                        "Feeds"
                    } else {
                        "Intake type"
                    },
                    class.label(),
                    SILVER,
                );
            }
            if let Some(air) = f.air_data() {
                self.line(
                    "Conditions",
                    format_args!("M{:.2} / {:.4} atm", air.mach, f.pressure_atm()),
                    WHITE,
                );
            }
            self.line(
                "Mach range",
                format_args!("{} - {}", e.min_mach, e.max_mach),
                SILVER,
            );
            self.line(
                "Pressure",
                format_args!("{} - {} atm", e.min_atm, e.max_atm),
                SILVER,
            );
        }
        if s.intake_kg_s > 0. {
            self.line(
                "Rated intake",
                format_args!("{:.1} kg/s", s.intake_kg_s),
                SILVER,
            );
        }
        if s.fuel > 0. && !ion {
            let capacity = Config {
                solid: supply.solid,
                tank: v.tank,
                ..Config::default()
            }
            .amounts_for(v.part, supply.tank_mix);
            for (j, (name, color)) in [
                ("Liquid fuel", MINT),
                ("Oxidizer", BLUE),
                ("Solid fuel", AMBER),
            ]
            .into_iter()
            .enumerate()
            {
                let full = capacity[j];
                let amount = supply.amounts[j];
                if full > 0. {
                    self.meter(
                        name,
                        format_args!("{amount:.1} / {full:.0} kg"),
                        amount / full,
                        color,
                    );
                }
            }
            if leak > 0. {
                self.line("Fuel leak", format_args!("{leak:.2} kg/s"), RED);
            }
        }
        if v.part.deployable_gear() {
            let gear = f.part_gear(i);
            let text = match gear {
                _ if f.part_gear_jammed(i) => "Jammed",
                _ if gear.blocked() => "Blocked",
                _ if gear.stalled() => "Stalled",
                Gear::Stowed => "Stowed",
                Gear::Deployed => "Deployed",
                Gear::Travel(_) if gear.extending() => "Extending",
                Gear::Travel(_) => "Retracting",
                Gear::Missing => "Missing",
            };
            self.meter(
                "Landing gear",
                text,
                gear.fraction(),
                if gear == Gear::Deployed { LAMP } else { AMBER },
            );
        }
        if let Some(chute) = f.parachute(i) {
            let state = if chute.spent {
                "Spent"
            } else if chute.opening >= 1. {
                "Deployed"
            } else if chute.opening > 0. {
                "Opening"
            } else if chute.armed {
                "Armed"
            } else {
                "Packed"
            };
            self.meter("Parachute", state, chute.opening, BLUE);
            self.line(
                "Deploy altitude",
                format_args!("{:.0} m", s.deploy_altitude),
                SILVER,
            );
        }
        if s.crew > 0 {
            let occupied = u8::from(f.pilot_slot() == Some(i) && f.eva().is_none());
            self.line("Crew", format_args!("{occupied} / {}", s.crew), WHITE);
        }
        if v.part.command() {
            self.line(
                "Ship control",
                if f.has_control() { "Online" } else { "Offline" },
                if f.has_control() { MINT } else { RED },
            );
        }
        if s.capacity > 0. {
            let charge = f.part_charge(i);
            let capacity = s.capacity * v.part.equipment_scale(v.tank);
            self.meter(
                "Charge",
                ChargeReading(charge, capacity),
                charge / capacity,
                LAMP,
            );
        }
        if s.solar + s.generator + s.alternator > 0. {
            let solar = f.panel_generation(i);
            let power = if failed {
                0.
            } else {
                solar
                    + s.generator
                    + s.alternator * (thrust / f.engine_rating(i).thrust.max(1e-9)).clamp(0., 1.)
            };
            self.line("Generation", PowerReading(power), MINT);
        }
        if let Some(row) = (0..f.stages().len())
            .rev()
            .find(|&r| f.group(r).actions.contains(&v.index))
        {
            self.line("Stage", row, SILVER);
        }
        if let Some(wing) = v.wing {
            self.line("Panel area", format_args!("{:.2} m^2", wing.area()), SILVER);
            self.line("Span", format_args!("{:.2} m", wing.span()), SILVER);
            self.line("Sweep", format_args!("{:+} deg", wing.sweep_deg), SILVER);
            self.line(
                "Root / tip",
                format_args!("{:.2} / {:.2} m", wing.root(), wing.tip()),
                SILVER,
            );
        }
        if v.movable_panel()
            && let Some(panel) = f.control_surfaces().find(|c| c.slot == i)
        {
            let label = if panel.aileron {
                "Aileron"
            } else {
                "Deflection"
            };
            if panel.locked {
                self.line(label, "Locked", RED);
            } else {
                self.line(
                    label,
                    format_args!("{:+.1} deg", panel.angle.to_degrees()),
                    MINT,
                );
                if let Some(target) = f.panel_target(i) {
                    self.line(
                        "Target",
                        format_args!("{:+.1} deg", target.to_degrees()),
                        WHITE,
                    );
                    self.travel("Hinge", (target - panel.angle).abs());
                }
            }
        }
        if s.fins
            && v.column == 0
            && v.exposed
            && let Some(fins) = f.fin_condition()
        {
            let (label, color) = if fins.locked {
                ("Locked", RED)
            } else if !fins.can_steer() {
                ("Folded", RED)
            } else if f.stalled_fins() != 0 {
                ("Stalled", AMBER)
            } else {
                ("Free", MINT)
            };
            self.line("Steering fins", label, color);
            if let Some(left) = f.fin_travel() {
                self.travel("Fin travel", left);
            }
        }
        if let Some(&crush) = f.part_crush().get(i) {
            self.deformation(crush, v.height());
        }
        self.line("Mass", format_args!("{:.1} kg", supply.mass), WHITE);
        self.line(
            "Peak / limit",
            format_args!("{:.0} / {:.0} K", heat.kelvin, s.heat_limit),
            if heat.kelvin >= s.heat_limit {
                RED
            } else {
                WHITE
            },
        );
        if heat.kelvin - heat.coldest_kelvin() >= 1. {
            self.line(
                "Min / mean",
                format_args!("{:.0} / {:.0} K", heat.coldest_kelvin(), heat.mean_kelvin()),
                WHITE,
            );
        }
        self.line("Conductivity", Conductivity(s.conductivity()), SILVER);
        if let Some(load) = f
            .attachment_loads()
            .filter(|a| a.slots.contains(&i))
            .map(|a| a.utilization())
            .reduce(f64::max)
        {
            self.line(
                "Peak joint load",
                format_args!("{:.1}%", 100. * load),
                if load >= 1. {
                    RED
                } else if load > 0.75 {
                    AMBER
                } else {
                    WHITE
                },
            );
        }
        if damage > 0. {
            if impact > 0 {
                self.line("Impact damage", format_args!("{impact}%"), RED);
            }
            if heat.damage > 0. {
                self.line(
                    "Heat damage",
                    format_args!("{:.1}%", heat.damage * 100.),
                    RED,
                );
            }
        }
        self.rows.truncate(self.used);
    }

    fn travel(&mut self, label: &'static str, radians: f64) {
        let degrees = radians.to_degrees();
        if degrees < 1e-6 {
            self.line(label, "At target", MINT);
        } else if degrees < 0.1 {
            self.line(label, "<0.1 deg left", AMBER);
        } else {
            self.line(label, format_args!("{degrees:.1} deg left"), AMBER);
        }
    }

    fn deformation(&mut self, crush: flight::PartCrush, height: f32) {
        use flight::ShellSection;
        match crush.section {
            ShellSection::Whole => {}
            ShellSection::Fore => {
                self.line("Torn shell", "Fore half", RED);
            }
            ShellSection::Aft => {
                self.line("Torn shell", "Aft half", RED);
            }
        }
        let lost = crush.fins.iter().filter(|&&x| x > 0).count();
        if lost > 0 {
            self.line("Bent fins", lost, AMBER);
        }
        for (label, metres) in [
            ("Axial shortening", crush.shortening(height)),
            ("Width loss", 2. * crush.radial()),
        ] {
            if metres > 0. {
                self.line(label, format_args!("{:.1} mm", 1000. * metres), AMBER);
            }
        }
    }
}

#[test]
fn part_readout_separates_shortening_from_dents_and_clears_on_selection() {
    use astral_explorers::craft::{Craft, Part};
    use flight::{PartCrush, ShellSection};

    let mut data = Readings::default();
    let mut fold = PartCrush {
        inset: [0.03, -0.04],
        ..PartCrush::default()
    };
    data.deformation(fold, Part::Capsule.spec().height);
    assert_eq!(data.used, 1);
    assert_eq!(data.rows[0].label, "Width loss");
    assert_eq!(data.rows[0].value, "100.0 mm");

    data.used = 0;
    fold.axial = 0.125;
    data.deformation(fold, Part::Capsule.spec().height);
    assert_eq!(data.rows[0].value, "125.0 mm");
    assert_eq!(data.rows[1].value, "100.0 mm");

    let height = Part::Adapter.spec().height;
    for (section, half) in [
        (ShellSection::Fore, "Fore half"),
        (ShellSection::Aft, "Aft half"),
    ] {
        data.used = 0;
        data.deformation(
            PartCrush {
                section,
                ..PartCrush::default()
            },
            height,
        );
        assert_eq!(data.rows[0].value, half);
        assert_eq!(data.rows[1].label, "Axial shortening");
        assert_eq!(data.rows[1].value, format!("{:.1} mm", height * 500.));
    }
    data.refresh(&Flight::try_new(&Craft::default()).unwrap(), 0);
    assert!(
        data.rows
            .iter()
            .all(|r| !matches!(r.label, "Torn shell" | "Axial shortening" | "Width loss"))
    );
}

#[test]
fn temperature_readout_distinguishes_peak_from_mean_and_shows_material() {
    use astral_explorers::craft::Craft;
    use flight::Vec3;
    assert_eq!(Conductivity(0.).to_string(), "0 W/(m K)");
    assert_eq!(Conductivity(0.0034).to_string(), "3.40e-3 W/(m K)");
    assert_eq!(Conductivity(12.34567).to_string(), "12.35 W/(m K)");
    assert_eq!(Conductivity(1e6).to_string(), "1000000 W/(m K)");
    let mut f = Flight::try_new(&Craft::decode("KSP7 0 Aa").unwrap()).unwrap();
    let mut data = Readings::default();
    data.refresh(&f, 0);
    assert!(
        data.rows
            .iter()
            .any(|r| r.label == "Conductivity" && r.value == "4 W/(m K)")
    );
    assert!(!data.rows.iter().any(|r| r.label == "Min / mean"));
    f.launch();
    f.set_throttle(0.);
    f.pos = Vec3::Y * (flight::EARTH_RADIUS + 65_000.);
    f.vel = f.body.surface_velocity(f.pos) + Vec3::new(3600., -1250., 0.);
    f.step(25.);
    data.refresh(&f, 0);
    let heat = f.part_heat(0).unwrap();
    let row = |key| &data.rows.iter().find(|r| r.label == key).unwrap().value;
    assert_eq!(row("Peak / limit"), &format!("{:.0} / 1800 K", heat.kelvin));
    assert_eq!(
        row("Min / mean"),
        &format!("{:.0} / {:.0} K", heat.coldest_kelvin(), heat.mean_kelvin())
    );
    assert!(heat.kelvin > heat.mean_kelvin() + 100.);
}

#[test]
fn liquid_engine_readout_tracks_stock_and_custom_mixtures() {
    use astral_explorers::craft::{Craft, EngineDesign, Part, Propellant};

    for (part, custom, ratio) in [
        (Part::F1, false, 2.27),
        (Part::J2Engine, false, 5.5),
        (Part::LMDE, false, 1.6),
        (Part::J2Engine, true, 3.4),
    ] {
        let mut craft = Craft::empty();
        for p in [Part::FriendshipCommand, Part::Tank, part] {
            craft.insert(p, craft.stack_len()).unwrap();
        }
        if custom {
            let design = EngineDesign {
                propellant: Propellant::Methane,
                ..EngineDesign::for_part(part).unwrap()
            };
            let mut config = craft.config(2).unwrap();
            config.engine = Some(design);
            craft.set_config(2, config).unwrap();
        }
        let mut f = Flight::try_new(&craft).unwrap();
        f.orbit_test();
        let mut data = Readings::default();
        let value = |data: &Readings, label| {
            data.rows[..data.used]
                .iter()
                .find(|r| r.label == label)
                .unwrap()
                .value
                .clone()
        };
        data.refresh(&f, 2);
        assert_eq!(value(&data, "O/F by mass"), format!("{ratio:.2} / 1"));
        assert_eq!(value(&data, "Fuel flow"), "0.00 kg/s");
        let oxidizer_label = if custom {
            "Oxygen flow"
        } else {
            "Oxidizer flow"
        };
        assert_eq!(value(&data, oxidizer_label), "0.00 kg/s");
        let before = f.propellants(1).unwrap();
        f.set_throttle(0.5);
        f.step(0.1);
        let after = f.propellants(1).unwrap();
        assert!(before[0] > after[0] && before[1] > after[1], "{part:?}");
        assert!(((before[1] - after[1]) / (before[0] - after[0]) - ratio).abs() < 1e-7);
        let flow = f.engine_output(2) / (f.engine_rating(2).isp * flight::G0);
        data.refresh(&f, 2);
        assert_eq!(
            value(&data, "Fuel flow"),
            format!("{:.2} kg/s", flow / (1. + ratio))
        );
        assert_eq!(
            value(&data, oxidizer_label),
            format!("{:.2} kg/s", flow * ratio / (1. + ratio))
        );
    }
}

#[test]
fn air_hardware_engine_inspector_shows_three_live_meters_on_the_first_page() {
    use crate::{
        air_power::tests::{design, start},
        platform::{Frame, measure, test_input},
        ui_scale::UiScale,
    };
    use astral_explorers::craft::Part;
    for (part, duct) in [
        (Part::Ghost, Part::RootInlet),
        (Part::DartRamjet, Part::ConeInlet),
        (Part::ArrowScramjet, Part::RampInlet),
    ] {
        let mut f = Flight::try_new(&design(part, Some(duct))).unwrap();
        let drive_label = if part == Part::Ghost {
            f.set_autopilot(false);
            f.launch();
            f.set_throttle(0.35);
            f.step(1. / 60.);
            "Spool"
        } else {
            start(&mut f, 0.35);
            "Burn response"
        };
        let mut window = Window {
            id: f.part_id(2).unwrap(),
            pinned: false,
            bounds: rect(302., 112., WIDTH, 300.),
            data: Readings::default(),
            controls: Controls::default(),
            first: 0,
        };
        window.data.refresh(&f, 2);
        window.controls.refresh(&f, 2, true, false);
        let force = f.engine_output(2);
        let response = f.engine_response(2).unwrap();
        let air = f.part_supply(2).unwrap().intake;
        assert!(force > 0. && response > 0. && response < 0.35 && air > 0.);
        for scale in [UiScale::MIN, UiScale::MAX] {
            let input = test_input();
            let mut frame = Frame::default();
            let mut g = Canvas::scaled(&mut frame, &input, scale);
            window.draw(&mut g, false);
            for (label, value) in [
                ("Thrust", format!("{:.2} kN", force * 0.001)),
                (drive_label, format!("{:.0}%", response * 100.)),
                ("Class air supply", format!("{:.0}%", air * 100.)),
            ] {
                let pair = g.f.texts[..g.text_count]
                    .windows(2)
                    .find(|p| p[0].text == label)
                    .unwrap_or_else(|| panic!("{part:?} missing {label}"));
                let t = &pair[0];
                assert!(t.x + measure(&t.text, t.size, t.font) < pair[1].x);
                assert_eq!(pair[1].text, value);
            }
        }
    }
}

#[test]
fn wren_inspector_tracks_limited_output_and_measured_spin_after_reload() {
    use crate::{
        platform::{Frame, measure, test_input},
        ui_scale::UiScale,
    };
    use astral_explorers::craft::{Craft, Part};

    for (part, rated, blades, diameter) in [
        (Part::WrenProp, 140, 2, "1.9000"),
        (Part::WrenProp180, 180, 3, "2.0000"),
    ] {
        let mut craft = Craft::empty();
        for p in [part, Part::WrenCabin, Part::DoveLfFuselage] {
            craft.insert(p, craft.stack_len()).unwrap();
        }
        let mut config = craft.config(0).unwrap();
        config.limit = 50;
        craft.set_config(0, config).unwrap();
        let mut f = Flight::try_new(&Craft::decode(&craft.encode()).unwrap()).unwrap();
        let mut window = Window {
            id: f.part_id(0).unwrap(),
            pinned: false,
            bounds: rect(302., 112., WIDTH, 300.),
            data: Readings::default(),
            controls: Controls::default(),
            first: 0,
        };
        let mut check = |f: &Flight, state, kw| {
            window.data.refresh(f, 0);
            window.controls.refresh(f, 0, true, false);
            let data = &window.data;
            assert_eq!(data.state, state);
            let rpm = f.propeller_hz(0).unwrap() * 60.;
            for (name, value) in [
                ("Shaft power", format!("{kw:.1} / {rated} kW")),
                ("Propeller", format!("{rpm:.0} rpm / {diameter} m")),
                ("Nose tractor", format!("{blades} blades")),
                (
                    "Fuel flow",
                    format!("{:.4} kg/s", f.propeller_output(0).unwrap().fuel_kg_s),
                ),
            ] {
                let row = data.rows.iter().find(|r| r.label == name).unwrap();
                assert_eq!(row.value, value);
            }
            for scale in [UiScale::MIN, UiScale::MAX] {
                let input = test_input();
                let mut frame = Frame::default();
                let mut g = Canvas::scaled(&mut frame, &input, scale);
                window.draw(&mut g, false);
                let texts = &g.f.texts[..g.text_count];
                let label = texts.iter().find(|t| t.text == "Power limit").unwrap();
                assert!(
                    label.x + measure(&label.text, label.size, label.font)
                        < (window.bounds.x + 95.) * g.scale
                );
                assert!(texts.iter().any(|t| t.text == "50%"));
                assert!(
                    texts
                        .iter()
                        .any(|t| t.text == format!("{rpm:.0} rpm / {diameter} m"))
                );
            }
            rpm
        };
        assert_eq!(check(&f, "STAGED", 0.), 0.);
        f.launch();
        f.step(1. / 60.);
        let kw = f.propeller_output(0).unwrap().shaft_kw;
        assert!(kw > 0. && kw < f64::from(rated) / 2.);
        let rpm = check(&f, "RUNNING", kw);
        assert!((0.1..2400.).contains(&rpm));
        f.set_throttle(0.);
        f.step(0.1);
        let coast = check(&f, "COASTING", 0.);
        assert!(coast > 0. && coast < rpm);

        let mut vacuum = Flight::try_new(&craft).unwrap();
        vacuum.orbit_test();
        vacuum.set_throttle(1.);
        assert_eq!(check(&vacuum, "ATMOSPHERE ONLY", 0.), 0.);
        let mut tank = craft.config(2).unwrap();
        tank.fuel = 0;
        craft.set_config(2, tank).unwrap();
        let mut dry = Flight::try_new(&craft).unwrap();
        dry.launch();
        assert_eq!(check(&dry, "NO FUEL", 0.), 0.);
    }
}

#[test]
fn caravan_readout_tracks_shaft_power_thrust_and_fuel() {
    use crate::{
        platform::{Frame, Text, measure, test_input},
        ui_scale::UiScale,
    };
    use astral_explorers::craft::{Craft, Part};

    let mut craft = Craft::empty();
    for part in [Part::FriendshipCommand, Part::Tank, Part::CaravanTurboprop] {
        craft.insert(part, craft.stack_len()).unwrap();
    }
    let mut f = Flight::try_new(&craft).unwrap();
    let mut window = Window {
        id: 2,
        pinned: false,
        bounds: rect(450., 120., WIDTH, 340.),
        data: Readings::default(),
        controls: Controls::default(),
        first: 0,
    };
    let value = |data: &Readings, label| {
        data.rows
            .iter()
            .find(|r| r.label == label)
            .unwrap()
            .value
            .clone()
    };
    window.data.refresh(&f, 2);
    let data = &window.data;
    assert_eq!(value(data, "Shaft power"), "0.0 / 647 kW");
    assert_eq!(value(data, "Thrust"), "0.00 kN");
    assert_eq!(value(data, "Fuel flow"), "0.0000 kg/s");
    assert_eq!(value(data, "Propulsive efficiency"), "0.0%");
    assert_eq!(value(data, "Propeller"), "0 rpm / 2.5908 m");
    assert!(!data.rows.iter().any(|r| r.label == "Specific impulse"));

    f.set_throttle(0.5);
    f.launch();
    f.step(1. / 60.);
    let output = f.propeller_output(2).unwrap();
    assert!(output.shaft_kw > 0. && output.shaft_kw < 647.);
    assert!(output.thrust > 0. && output.fuel_kg_s > 0.);
    window.data.refresh(&f, 2);
    let data = &window.data;
    assert_eq!(
        value(data, "Shaft power"),
        format!("{:.1} / 647 kW", output.shaft_kw)
    );
    assert_eq!(
        value(data, "Thrust"),
        format!("{:.2} kN", output.thrust * 0.001)
    );
    assert_eq!(
        value(data, "Fuel flow"),
        format!("{:.4} kg/s", output.fuel_kg_s)
    );
    assert_eq!(
        value(data, "Propulsive efficiency"),
        format!("{:.1}%", output.efficiency * 100.)
    );

    f.set_throttle(1.);
    f.step(1. / 60.);
    let full = f.propeller_output(2).unwrap();
    assert!(full.thrust > output.thrust && full.thrust < 13_305.);
    assert!(full.fuel_kg_s > output.fuel_kg_s && full.fuel_kg_s < 0.11923);
    window.data.refresh(&f, 2);
    assert_eq!(
        value(&window.data, "Shaft power"),
        format!("{:.1} / 647 kW", full.shaft_kw)
    );

    let check_propeller = |window: &Window, rpm: f64| {
        let expected = format!("{rpm:.0} rpm / 2.5908 m");
        assert_eq!(value(&window.data, "Propeller"), expected);
        let input = test_input();
        for scale in [UiScale::MIN, UiScale::MAX] {
            let mut frame = Frame::default();
            let mut g = Canvas::scaled(&mut frame, &input, scale);
            window.draw(&mut g, false);
            let texts = &g.f.texts[..g.text_count];
            let label = texts.iter().find(|t| t.text == "Propeller").unwrap();
            let reading = texts.iter().find(|t| t.text == expected).unwrap();
            let right = |t: &Text| t.x + measure(&t.text, t.size, t.font);
            assert!((label.y - reading.y).abs() <= 2. * g.scale);
            assert!(right(label) < reading.x);
            assert!(right(reading) <= window.bounds.right() * g.scale);
        }
    };
    for _ in 0..60 {
        f.step(1. / 60.);
    }
    let powered_rpm = f.propeller_hz(2).unwrap() * 60.;
    assert!(powered_rpm >= 1000.);
    window.data.refresh(&f, 2);
    let row_count = window.data.rows.len();
    check_propeller(&window, powered_rpm);

    f.set_throttle(0.);
    f.step(0.1);
    let coasting_rpm = f.propeller_hz(2).unwrap() * 60.;
    assert!(coasting_rpm > 0. && coasting_rpm < powered_rpm);
    window.data.refresh(&f, 2);
    assert_eq!(value(&window.data, "Shaft power"), "0.0 / 647 kW");
    assert_eq!(window.data.rows.len(), row_count);
    check_propeller(&window, coasting_rpm);

    let mut rocket = Craft::empty();
    for part in [Part::FriendshipCommand, Part::Tank, Part::Engine] {
        rocket.insert(part, rocket.stack_len()).unwrap();
    }
    window.data.refresh(&Flight::try_new(&rocket).unwrap(), 2);
    let data = &window.data;
    assert!(data.rows.iter().any(|r| r.label == "Specific impulse"));
    assert!(!data.rows.iter().any(|r| r.label == "Shaft power"));
}
