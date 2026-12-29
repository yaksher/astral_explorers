//! Shared by the diagnostic and clock binaries. No instrumentation here.
use astral_explorers::{
    craft::{Craft, Part, Placement, Source},
    flight::{Body, Flight, Site, Status, Vec3},
};

pub struct Case {
    pub flight: Flight,
    pub steps: usize,
    pub hz: usize,
    ring: bool,
    pitch: bool,
}

impl Case {
    pub fn new(name: &str, steps: usize, hz: usize) -> Self {
        assert!(matches!(hz, 60 | 120) && steps > 0);
        let bare = || Craft::decode("KSP7 0 AaBaCaDaEaIaFaHa").unwrap();
        let craft = match name {
            "ring" => {
                // Match wreck_perf --case 103 8 powered turn.
                let mut core = bare();
                let ring = core
                    .attach(Part::Booster, 6, 90, Part::Core.spec().wall_offset_cm, 8)
                    .unwrap();
                core.placed(Source::New(Part::Radial), Placement::UnderRing(ring), true)
                    .unwrap()
                    .0
            }
            "tear" | "stack8" => bare(),
            "small8" | "smallpair8" => Craft::decode("KSP7 0 AaBaDa").unwrap(),
            "fly" | "250" | "500" => Craft::lunar(),
            _ => panic!("unknown case {name}"),
        };
        let mut f = Flight::try_new(&craft).unwrap();
        match name {
            "250" | "500" | "smallpair8" => {
                let speed = if name == "smallpair8" {
                    8000.
                } else {
                    name.parse().unwrap()
                };
                parked(&mut f, &craft, speed).unwrap();
            }
            "tear" => f.tear_test(),
            "small8" | "stack8" => {
                f.nose_test();
                // nose_test seats the lowest point 1 mm above the deck.
                f.vel = f.body.surface_velocity(f.pos) - Vec3::Y * 8_000.;
            }
            "fly" => {
                f.launch();
                f.set_throttle(1.);
                f.set_sas(true);
            }
            "ring" => f.launch(),
            _ => unreachable!(),
        }
        Self {
            flight: f,
            steps,
            hz,
            ring: name == "ring",
            pitch: name == "fly",
        }
    }

    pub fn advance(&mut self, i: usize) {
        let f = &mut self.flight;
        if self.pitch && i == 120 * (self.hz / 60) {
            f.steer(1., 0., 0.);
        }
        if self.ring {
            let stride = self.hz / 60;
            if i == 51 * stride {
                f.steer(0., 1., 0.);
            }
            if i == 103 * stride {
                assert!(f.stage());
            }
            if i == 108 * stride {
                f.steer(0., 0., 0.);
            }
        }
        f.step(1. / self.hz as f64);
    }

    pub fn check(&self, before: f64) {
        let f = &self.flight;
        assert!(
            f.time > before && !f.encounters.limited,
            "stalled at {before} s"
        );
        assert!(f.ships().all(|s| s.time == f.time));
        assert!(f.debris().iter().all(|d| d.time == f.time));
    }
}

// build.sh appends parked() from the pinned saturn_crash example.
