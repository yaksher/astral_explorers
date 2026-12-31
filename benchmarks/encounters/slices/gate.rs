//! Private single-writer continuation. The driver explicitly grants one poll
//! at a time. There is no background executor, timer, wakeup or partial view.
use crate::{flight::Flight, recording::Session};
use std::{
    future::{Future, poll_fn},
    pin::{Pin, pin},
    task::{Context, Poll, Waker},
    time::{Duration, Instant},
};

#[derive(Default, Debug)]
pub struct Counts {
    pub units: usize,
    pub yields: usize,
    pub retries: usize,
    pub loaded: usize,
    pub same_epoch: usize,
}

pub struct Budget {
    limit: usize,
    left: usize,
    clock: Option<(Instant, Duration)>,
    audit: bool,
    last: Option<f64>,
    counts: Counts,
}

impl Budget {
    pub fn new(limit: usize, width: Option<Duration>, audit: bool) -> Self {
        assert!(limit > 0);
        Self {
            limit,
            left: limit,
            clock: width.map(|d| (Instant::now(), d)),
            audit,
            last: None,
            counts: Counts::default(),
        }
    }

    pub(crate) fn full() -> Self {
        Self::new(usize::MAX, None, false)
    }

    // A grant always gets at least one iteration. This also bounds
    // consecutive zero-time retries without changing their step limits.
    pub(crate) async fn before(&mut self, world: &Flight, retry: bool, loaded: bool) {
        if self.left == 0
            || (self.left < self.limit && self.clock.is_some_and(|(start, d)| start.elapsed() >= d))
        {
            if self.audit {
                assert!(world.ships().all(|s| s.time == world.time));
                assert!(world.debris().iter().all(|d| d.time == world.time));
                assert!(self.last.is_none_or(|t| t <= world.time));
                self.counts.retries += usize::from(retry);
                self.counts.loaded += usize::from(loaded);
                self.counts.same_epoch += usize::from(self.last == Some(world.time));
                self.last = Some(world.time);
            }
            self.counts.yields += 1;
            let mut pending = true;
            poll_fn(|_| {
                if std::mem::take(&mut pending) {
                    Poll::Pending
                } else {
                    Poll::Ready(())
                }
            })
            .await;
            self.left = self.limit;
            if let Some((start, _)) = &mut self.clock {
                *start = Instant::now();
            }
        }
        self.counts.units += 1;
        self.left -= 1;
    }
}

fn poll<T>(job: Pin<&mut (impl Future<Output = T> + ?Sized)>) -> Poll<T> {
    job.poll(&mut Context::from_waker(Waker::noop()))
}

pub(crate) fn finish<T>(job: impl Future<Output = T>) -> T {
    let Poll::Ready(result) = poll(pin!(job)) else {
        panic!("unlimited synchronous step yielded");
    };
    result
}

// Keep the original pool choice across the step, even when pieces split.
// Every install returns (including the joined debris scope) before the
// driver sees Pending. The pinned future may move between pool threads.
pub(crate) async fn install<T: Send>(
    pool: Option<&'static rayon_core::ThreadPool>,
    job: impl Future<Output = T> + Send,
) -> T {
    let mut job = pin!(job);
    poll_fn(|_| match pool {
        Some(pool) => pool.install(|| poll(job.as_mut())),
        None => poll(job.as_mut()),
    })
    .await
}

type Completed<T> = (Box<T>, bool, Counts);
pub struct Job<T>(Pin<Box<dyn Future<Output = Completed<T>> + Send>>);

impl<T> Job<T> {
    pub fn service(&mut self) -> Poll<Completed<T>> {
        poll(self.0.as_mut())
    }

    pub fn bytes(&self) -> usize {
        std::mem::size_of_val(self.0.as_ref().get_ref())
    }
}

impl Flight {
    /// The benchmark's ordinary non-pad 60 Hz step. A dropped Job retires
    /// the entire private writer, never a partly advanced reusable Flight.
    pub fn job(mut self: Box<Self>, mut budget: Budget) -> Job<Self> {
        assert!(!self.waiting_on_pad());
        Job(Box::pin(async move {
            self.advance_sliced(self.time + 1. / 60., None, &mut budget)
                .await;
            (self, false, budget.counts)
        }))
    }
}

impl Session {
    pub fn job(mut self: Box<Self>, mut budget: Budget) -> Job<Self> {
        Job(Box::pin(async move {
            let stop = self.tick_sliced(&mut budget).await;
            (self, stop, budget.counts)
        }))
    }
}
