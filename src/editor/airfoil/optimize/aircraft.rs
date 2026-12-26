//! Score installed sections with the production wind tunnel. Layout checks,
//! area-rule bakes and sweeps run on a private copy and only on request.
use super::*;
use astral_explorers::flight::wind::{LiftSweep, Reading, Tunnel, Wind};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc::{Receiver, TryRecvError, channel},
};

pub(super) struct ResultPlot {
    pub section: Airfoil,
    pub chart: Sweep,
    pub means: [f64; 2],
}

type Outcome = Result<ResultPlot, &'static str>;

pub(super) struct Job {
    cancel: Arc<AtomicBool>,
    result: Receiver<Outcome>,
}

impl Job {
    pub fn start(
        assembly: Assembly<'_>,
        target: Target,
        draft: Airfoil,
    ) -> Result<Self, &'static str> {
        let Assembly {
            craft,
            index,
            horizontal,
        } = assembly;
        if craft.is_floating(index) {
            return Err("Attach this wing before testing the aircraft");
        }
        let mut copy = craft.clone();
        let (sender, result) = channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&cancel);
        std::thread::Builder::new()
            .name("airfoil-search".into())
            .spawn(move || {
                let answer = search_aircraft(&mut copy, index, horizontal, target, draft, &stop);
                let _ = sender.send(answer);
            })
            .map_err(|_| "Could not start aircraft search")?;
        Ok(Self { cancel, result })
    }

    pub fn poll(&self) -> Option<Outcome> {
        match self.result.try_recv() {
            Ok(result) => Some(result),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Err("Aircraft search interrupted")),
        }
    }

    /// Only the single-frame capture command waits for the result.
    pub fn wait(self) -> Outcome {
        self.result
            .recv()
            .map_err(|_| "Aircraft search interrupted")?
    }
}

impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

fn search_aircraft(
    craft: &mut Craft,
    index: usize,
    horizontal: bool,
    target: Target,
    draft: Airfoil,
    stop: &AtomicBool,
) -> Outcome {
    if stop.load(Ordering::Relaxed) {
        return Err("Search cancelled");
    }
    let mut config = craft.config(index).ok_or("Missing wing")?;
    let wing = config.wing.ok_or("Missing wing")?;
    let report = craft.check();
    let mut previous = Tunnel::new(&report)?;
    // Airfoil edits preserve staging. Evaluate the same launch layout
    // and incidence plane that Apply + Wind will open.
    let row = report.groups.len() - 1;
    let reference = Wind {
        incidence: target.radians(),
        ..crate::editor::wind::reference_flow(horizontal)
    };
    let mut sweep = LiftSweep::new(
        reference.altitude,
        reference.incidence,
        reference.roll,
        (target.low..=target.high).map(Target::mach),
    )?;
    let sample = |tunnel: &mut Tunnel, mach| {
        let wind = Wind { mach, ..reference };
        tunnel
            .sample(row, wind)
            .expect("valid launch layout and wind")
    };
    let ratio = |r: Reading| if r.drag > 0. { r.lift / r.drag } else { 0. };
    let installed = sweep.mean_lift_drag(&report).unwrap_or(f64::NEG_INFINITY);
    let (best, score) = {
        let mut trial = sweep.section_scores(craft, index)?;
        refine(draft, |section| {
            if stop.load(Ordering::Relaxed) || !feasible(section) {
                return f64::NEG_INFINITY;
            }
            if Some(section) == wing.airfoil {
                return installed;
            }
            trial(section).unwrap_or(f64::NEG_INFINITY)
        })
    };
    if stop.load(Ordering::Relaxed) {
        return Err("Search cancelled");
    }
    if !score.is_finite() {
        return Err("No unstalled fit. Try a smaller angle.");
    }
    if score <= installed + 1e-9 {
        return Err("No gain over the installed aircraft");
    }
    config.wing = Some(Wing {
        airfoil: Some(best),
        ..wing
    });
    let mut candidate = craft.clone();
    candidate.set_config(index, config)?;
    let mut next = Tunnel::new(&candidate.check())?;
    let mut chart = Sweep::new(target);
    // Confirm against the actual chart samples, including both endpoints.
    // Ranking may have regrouped the body pressure terms.
    let mut total = 0.;
    chart.sample(|i, mach| {
        let point = sample(&mut next, mach);
        let value = ratio(point);
        if (target.low..=target.high).contains(&(i as i32 + 1)) {
            if point.stalled != 0 || point.lift <= 0. || point.drag <= 0. {
                total = f64::NEG_INFINITY;
            }
            total += value;
        }
        [ratio(sample(&mut previous, mach)), value]
    });
    let confirmed = total / f64::from(target.high - target.low + 1);
    if !confirmed.is_finite() || confirmed <= installed + 1e-9 {
        return Err("No gain over the installed aircraft");
    }
    *craft = candidate;
    Ok(ResultPlot {
        section: best,
        chart,
        means: [installed, confirmed],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAMBERED: &str = include_str!("../../../../benchmarks/air/cambered-jet.craft");

    fn design(text: &str) -> (Craft, usize, Airfoil) {
        let mut e = Editor::plane_bench();
        e.replace(Craft::decode(text).unwrap());
        e.capture_airfoil().unwrap();
        let d = e.airfoil.unwrap();
        (e.craft, d.index, d.draft)
    }

    #[test]
    fn airfoil_aircraft_cancel_drops_results_and_preserves_the_hand_edited_draft() {
        let (craft, index, mut draft) = design(CAMBERED);
        let wing = craft.config(index).unwrap().wing.unwrap();
        let mut opt = Optimizer::new(wing, draft);
        let assembly = Assembly {
            craft: &craft,
            index,
            horizontal: true,
        };
        for manual in [false, true] {
            let job = Job::start(assembly, opt.target, draft).unwrap();
            let stop = Arc::clone(&job.cancel);
            opt.goal = Goal::Running(job);
            if manual {
                draft = Airfoil::THIN;
                opt.manual(wing, draft);
            } else {
                opt.cancel_pending();
            }
            assert!(stop.load(Ordering::Relaxed));
            assert!(!opt.busy());
            assert!(opt.whole_aircraft());
            assert_eq!(
                search_aircraft(&mut craft.clone(), index, true, opt.target, draft, &stop).err(),
                Some("Search cancelled")
            );
            let expected = draft;
            opt.poll(&mut draft);
            assert_eq!(draft, expected);
            assert!(!opt.improved(draft));
        }
    }

    #[test]
    fn airfoil_aircraft_search_keeps_the_installed_winner() {
        let (mut craft, index, draft) = design(CAMBERED);
        let target = Target::default();
        let stop = AtomicBool::new(false);
        let winner = search_aircraft(&mut craft, index, true, target, draft, &stop).unwrap();
        assert_ne!(winner.section, draft);
        // The same starting draft produces the same candidates. None can
        // strictly beat the section already installed by the first run.
        let again = search_aircraft(&mut craft, index, true, target, draft, &stop);
        assert_eq!(again.err(), Some("No gain over the installed aircraft"));
    }

    #[test]
    fn airfoil_aircraft_winner_matches_a_fresh_tunnel_for_every_trial() {
        for text in [
            CAMBERED,
            include_str!("../../../../examples/sonic-jet.craft"),
            include_str!("../../../../benchmarks/air/panel-stress.craft"),
        ] {
            let (craft, index, draft) = design(text);
            let config = craft.config(index).unwrap();
            for (low, high, angle) in [(6, 16, 8), (17, 24, 12), (30, 60, 6), (1, 100, 8)] {
                let target = Target { low, high, angle };
                let direct = |assembly: &Craft| {
                    let report = assembly.check();
                    let mut tunnel = Tunnel::new(&report).ok()?;
                    let mut sum = 0.;
                    for step in low..=high {
                        let wind = Wind {
                            mach: Target::mach(step),
                            incidence: target.radians(),
                            ..crate::editor::wind::reference_flow(true)
                        };
                        let r = tunnel.sample(report.groups.len() - 1, wind).ok()?;
                        if r.stalled != 0 || r.drag <= 0. || r.lift <= 0. {
                            return None;
                        }
                        sum += r.lift / r.drag;
                    }
                    Some(sum / f64::from(high - low + 1))
                };
                let installed = direct(&craft).unwrap_or(f64::NEG_INFINITY);
                let (best, score) = refine(draft, |section| {
                    if !feasible(section) {
                        return f64::NEG_INFINITY;
                    }
                    let mut trial = craft.clone();
                    let mut edit = config;
                    edit.wing.as_mut().unwrap().airfoil = Some(section);
                    trial
                        .set_config(index, edit)
                        .ok()
                        .and_then(|()| direct(&trial))
                        .unwrap_or(f64::NEG_INFINITY)
                });
                let mut copy = craft.clone();
                let result = search_aircraft(
                    &mut copy,
                    index,
                    true,
                    target,
                    draft,
                    &AtomicBool::new(false),
                );
                if score > installed + 1e-9 {
                    let result = result.unwrap();
                    assert_eq!(result.section, best, "{target:?}");
                    assert_eq!(result.means, [installed, score]);
                } else {
                    assert!(result.is_err());
                    assert_eq!(copy.config(index), Some(config));
                }
            }
        }
    }

    #[test]
    fn airfoil_aircraft_search_compares_whole_designs_and_fits_mirrored_wings() {
        let (original, index, draft) = design(CAMBERED);
        let mut old = Tunnel::new(&original.check()).unwrap();
        for (low, high) in [(6, 16), (36, 60)] {
            let target = Target {
                low,
                high,
                angle: 8,
            };
            let run = |copy: &mut Craft| {
                search_aircraft(copy, index, true, target, draft, &AtomicBool::new(false)).unwrap()
            };
            let mut copy = original.clone();
            let answer = run(&mut copy);
            assert_eq!(run(&mut original.clone()).section, answer.section);
            assert!(feasible(answer.section));
            assert_eq!(
                copy.config(index).unwrap().wing.unwrap().airfoil,
                Some(answer.section)
            );
            let mut new = Tunnel::new(&copy.check()).unwrap();
            let mut sum = [0.; 2];
            for step in 1..=high + 20 {
                let w = Wind {
                    mach: Target::mach(step),
                    incidence: target.radians(),
                    roll: std::f64::consts::FRAC_PI_2,
                    ..Wind::default()
                };
                let points = [old.sample(0, w).unwrap(), new.sample(0, w).unwrap()];
                let pair = points.map(|r| r.lift / r.drag);
                assert_eq!(answer.chart.at(step), pair);
                if (low..=high).contains(&step) {
                    assert!(points[1].lift > 0. && points[1].stalled == 0);
                    for i in 0..2 {
                        sum[i] += pair[i];
                    }
                }
            }
            let actual = sum.map(|v| v / f64::from(high - low + 1));
            eprintln!(
                "Aircraft L/D M{:.2}–{:.2} {:.4} to {:.4}",
                Target::mach(low),
                Target::mach(high),
                actual[0],
                actual[1]
            );
            assert_eq!(actual, answer.means);
            assert!(actual[1] > actual[0]);
        }
    }

    #[test]
    #[ignore = "release CPU timing of the complete aircraft search"]
    fn airfoil_aircraft_search_timing() {
        use crate::thread_clock::thread_ns;
        for (name, text) in [
            ("Cambered", CAMBERED),
            (
                "Spear",
                include_str!("../../../../examples/sonic-jet.craft"),
            ),
            (
                "Stress",
                include_str!("../../../../benchmarks/air/panel-stress.craft"),
            ),
        ] {
            let (craft, index, draft) = design(text);
            for (low, high) in [(6, 16), (1, 100)] {
                let target = Target {
                    low,
                    high,
                    angle: 8,
                };
                let mut samples = [0; 11];
                for time in &mut samples {
                    let mut copy = craft.clone();
                    let start = thread_ns();
                    let _ = std::hint::black_box(search_aircraft(
                        &mut copy,
                        index,
                        true,
                        target,
                        draft,
                        &AtomicBool::new(false),
                    ));
                    *time = thread_ns() - start;
                }
                samples.sort_unstable();
                eprintln!(
                    "{name} M{:.2}–{:.2} median {:.3} ms worker CPU",
                    Target::mach(low),
                    Target::mach(high),
                    samples[5] as f64 / 1e6
                );
            }
        }
    }
}
