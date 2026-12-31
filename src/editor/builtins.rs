//! Stock designs built into the Load browser.

pub(super) struct Example {
    pub(super) name: &'static str,
    pub(super) hint: &'static str,
    pub(super) design: &'static str,
}

pub(super) const EXAMPLES: &[Example] = &[
    Example {
        name: "Adapter Fit",
        hint: "VAB / fit capsule and tank",
        design: include_str!("../../examples/adapter-fit.craft"),
    },
    Example {
        name: "Caravan Pusher",
        hint: "Runway / turboprop pusher",
        design: include_str!("../../examples/caravan-pusher.craft"),
    },
    Example {
        name: "Dove Jet",
        hint: "Runway / ducted jet trainer",
        design: include_str!("../../examples/ducted-jet.craft"),
    },
    Example {
        name: "Dove Jet Roll",
        hint: "Runway / paired wing ailerons",
        design: include_str!("../../examples/aileron-jet.craft"),
    },
    Example {
        name: "Friendship 7",
        hint: "Sea / Mercury flotation",
        design: include_str!("../../examples/friendship.craft"),
    },
    Example {
        name: "Inspection Arm",
        hint: "Orbit / powered arm test",
        design: include_str!("../../examples/inspection-arm.craft"),
    },
    Example {
        name: "Ion Probe",
        hint: "Orbit / xenon ion drive",
        design: include_str!("../../examples/ion-probe.craft"),
    },
    Example {
        name: "MarCO Probe",
        hint: "Orbit / pulsed monopropellant",
        design: include_str!("../../examples/marco-probe.craft"),
    },
    Example {
        name: "Mercury RCS",
        hint: "Orbit / rendezvous with RCS jets",
        design: include_str!("../../examples/rendezvous.craft"),
    },
    Example {
        name: "Mercury Visitor",
        hint: "Orbit / station docking",
        design: include_str!("../../examples/mercury-visitor.craft"),
    },
    Example {
        name: "Payload Fairing",
        hint: "Launch / jettison the shell",
        design: include_str!("../../examples/payload-fairing.craft"),
    },
    Example {
        name: "Peregrine Scramjet",
        hint: "Launch / rocket to scramjet",
        design: include_str!("../../examples/peregrine-scramjet.craft"),
    },
    Example {
        name: "Reach Gear",
        hint: "Orbit / ram and landing gear",
        design: include_str!("../../examples/reach-gear.craft"),
    },
    Example {
        name: "Saturn V",
        hint: "Launch / guided Moon landing",
        design: include_str!("../../examples/saturn-v.craft"),
    },
    Example {
        name: "Shrike Ramjet",
        hint: "Launch / rocket to ramjet",
        design: include_str!("../../examples/shrike-ramjet.craft"),
    },
    Example {
        name: "Solar Station",
        hint: "Orbit / powered station target",
        design: include_str!("../../examples/solar-station.craft"),
    },
    Example {
        name: "Spear Mach 2",
        hint: "Runway / swept supersonic jet",
        design: include_str!("../../examples/sonic-jet.craft"),
    },
    Example {
        name: "Survey Rover",
        hint: "Runway / electric rover",
        design: include_str!("../../examples/survey-rover.craft"),
    },
    Example {
        name: "Trail Rover",
        hint: "Runway / I K drive, J L steer",
        design: include_str!("../../examples/trail-rover.craft"),
    },
    Example {
        name: "Workshop",
        hint: "Orbit / cargo and folding arrays",
        design: include_str!("../../examples/workshop.craft"),
    },
    Example {
        name: "Wren Trainer",
        hint: "Runway / high-wing prop trainer",
        design: include_str!("../../examples/wren-trainer.craft"),
    },
];

#[test]
fn embedded_examples_fit_and_use_stock_picker_parts() {
    use astral_explorers::craft::{Craft, parts};
    use std::collections::HashSet;

    assert_eq!(EXAMPLES.len(), 21);
    let printable = |s: &str, limit| {
        !s.is_empty()
            && s.len() <= limit
            && s == s.trim()
            && s.bytes().all(|b| (b' '..=b'~').contains(&b))
    };
    let mut designs = HashSet::new();
    for example in EXAMPLES {
        assert!(printable(example.name, 22), "{:?}", example.name);
        assert!(printable(example.hint, 34), "{:?}", example.hint);
        assert!(super::super::files::validate(example.name).is_ok());
        assert!(designs.insert(example.design), "{}", example.name);
        let craft = Craft::decode(example.design)
            .unwrap_or_else(|error| panic!("{}: {error}", example.name));
        let report = craft.check();
        assert!(report.stages().is_ok(), "{}", example.name);
        for instance in report
            .instances()
            .iter()
            .chain(&craft.floating_instances(0.))
        {
            let preset = instance.wing.map_or(instance.part, |wing| wing.preset);
            assert!(
                parts().contains(&preset),
                "{} uses {} outside the stock picker",
                example.name,
                preset.spec().label,
            );
        }
    }
    for pair in EXAMPLES.windows(2) {
        assert!(pair[0].name.to_ascii_lowercase() < pair[1].name.to_ascii_lowercase());
    }
}
