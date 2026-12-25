//! One independent coast prediction per chart. The renderer computes
//! the maneuver path and prepares the pilot view while the coast runs.
//! Only the forecast buffers and an owned input cross the thread boundary.
use super::Track;
use astral_explorers::flight::{Flight, Forecast, ForecastInput};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};

struct Job {
    input: ForecastInput,
    path: Forecast,
}

struct Link {
    send: SyncSender<Box<Job>>,
    receive: Receiver<Box<Job>>,
    spare: Option<Box<Job>>,
}

impl Link {
    fn start() -> Option<Self> {
        let (send, jobs) = sync_channel::<Box<Job>>(1);
        let (done, receive) = sync_channel(1);
        // The worker exits when its chart drops the only sender. A new
        // mission cannot see a late completion from an earlier one.
        std::thread::Builder::new()
            .name("coast-prediction".into())
            .spawn(move || {
                // Drawing waits for this frame's prediction. A default-priority
                // worker can spend longer waiting to run than the frame budget.
                crate::platform::frame_worker();
                while let Ok(mut job) = jobs.recv() {
                    job.input.forecast_into(&mut job.path, &[]);
                    if done.send(job).is_err() {
                        return;
                    }
                }
            })
            .ok()?;
        Some(Self {
            send,
            receive,
            spare: None,
        })
    }

    fn submit(&mut self, flight: &Flight, path: &mut Forecast) -> bool {
        let mut job = if let Some(mut job) = self.spare.take() {
            job.input.update(flight);
            job
        } else {
            Box::new(Job {
                input: ForecastInput::new(flight),
                path: Forecast::default(),
            })
        };
        std::mem::swap(&mut job.path, path);
        self.send.send(job).is_ok()
    }
}

#[derive(Default)]
pub(super) struct Worker {
    link: Option<Link>,
    disabled: bool,
}

impl Worker {
    /// Join before returning. Work on the main thread can never observe
    /// a partial coast, and there is no pending frame or work backlog.
    pub fn forecast<R>(
        &mut self,
        flight: &Flight,
        track: &mut Track,
        prepare: impl FnOnce() -> R,
    ) -> R {
        if !self.disabled && self.link.is_none() {
            self.link = Link::start();
        }
        // Keep the return channel private to this call until the matching
        // result is consumed. If preparation unwinds, drop this channel too.
        if let Some(mut link) = self.link.take()
            && link.submit(flight, &mut track.data)
        {
            let result = prepare();
            if let Ok(mut job) = link.receive.recv() {
                std::mem::swap(&mut track.data, &mut job.path);
                link.spare = Some(job);
                self.link = Some(link);
                track.invalidate_projection();
            } else {
                self.disabled = true;
                track.forecast(flight, &[]);
            }
            return result;
        }
        // Failed startup or a disconnected worker. Retain the serial path
        // for this chart, including this exact frame.
        self.disabled = true;
        track.forecast(flight, &[]);
        prepare()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart::{Chart, Focus, Reference};
    use astral_explorers::{craft::Craft, flight::Maneuver};

    #[test]
    fn overlapping_forecasts_match_serial_through_a_maneuver_and_stage_cut() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.set_autopilot(true);
        f.launch();
        f.step_to(45.);
        let mut serial = Chart::default();
        serial.worker.disabled = true;
        let mut parallel = Chart::default();
        for chart in [&mut serial, &mut parallel] {
            chart.add_node(Maneuver {
                time: f.time + 0.05,
                prograde: 12.,
                normal: -7.,
                radial: 5.,
            });
        }
        let mut spare = None;
        for step in 0..8 {
            if step == 5 {
                assert!(f.stage());
            }
            let view = Reference::new(&f, Focus::Craft);
            for chart in [&mut serial, &mut parallel] {
                chart.record(&f);
                let prepared = chart.refresh_during(&f, step % 2 == 0, || f.sample());
                assert_eq!(prepared, f.sample());
                chart.coast.layout(view);
                chart.planner.track.layout(view);
            }
            if step > 0 {
                let job = parallel
                    .worker
                    .link
                    .as_ref()
                    .unwrap()
                    .spare
                    .as_deref()
                    .unwrap();
                let address = std::ptr::from_ref(job);
                assert_eq!(address, *spare.get_or_insert(address));
            }
            assert_eq!(parallel.coast.data, serial.coast.data);
            assert_eq!(parallel.coast.points, serial.coast.points);
            assert_eq!(parallel.coast.revision, serial.coast.revision);
            assert_eq!(parallel.planner.track.data, serial.planner.track.data);
            assert_eq!(parallel.planner.track.points, serial.planner.track.points);
            assert_eq!(parallel.target(), serial.target());
            assert!(parallel.target().is_some());
            f.step(1. / 60.);
        }
    }

    #[test]
    fn disconnected_forecast_worker_recomputes_the_same_frame() {
        let mut f = Flight::try_new(&Craft::default()).unwrap();
        f.orbit_test();
        let mut expected = Forecast::default();
        f.forecast_into(&mut expected, &[]);
        for after_send in [false, true] {
            let (send, jobs) = sync_channel(1);
            let (done, receive) = sync_channel(1);
            let _pending = after_send.then_some(jobs);
            drop(done);
            let mut worker = Worker {
                link: Some(Link {
                    send,
                    receive,
                    spare: None,
                }),
                disabled: false,
            };
            let mut track = Track::default();
            for revision in 1..=2 {
                let mut calls = 0;
                worker.forecast(&f, &mut track, || calls += 1);
                assert_eq!(calls, 1);
                assert_eq!(track.data, expected);
                assert_eq!(track.revision, revision);
                assert!(worker.disabled && worker.link.is_none());
            }
        }
    }
}
