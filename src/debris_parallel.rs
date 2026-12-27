//! Independent fragment trajectories within a private encounter trial.
use super::Debris;
use rayon_core::{ThreadPool, ThreadPoolBuilder};
use std::sync::{Mutex, OnceLock};

// The nine-fragment ground impact still costs less to advance directly.
// Enter the pool once per interval so retries share the same workers.
const MIN_ACTIVE: usize = 10;
static POOL: OnceLock<Option<ThreadPool>> = OnceLock::new();

pub(in crate::flight) fn workers(pieces: &[Debris]) -> Option<&'static ThreadPool> {
    if pieces.len() < MIN_ACTIVE
        || pieces
            .iter()
            .filter(|p| !p.parked())
            .nth(MIN_ACTIVE - 1)
            .is_none()
    {
        return None;
    }
    POOL.get_or_init(|| {
        let available = std::thread::available_parallelism().ok()?.get();
        let threads = std::env::var("ASTRAL_PHYSICS_THREADS")
            .ok()
            .and_then(|s| s.parse::<usize>().ok())
            .unwrap_or(4)
            .min(available);
        if threads < 2 {
            return None;
        }
        ThreadPoolBuilder::new()
            .num_threads(threads)
            .thread_name(|i| format!("debris-{i}"))
            .build()
            .ok()
    })
    .as_ref()
}

pub(super) fn active() -> bool {
    POOL.get()
        .and_then(Option::as_ref)
        .and_then(ThreadPool::current_thread_index)
        .is_some()
}

#[derive(Clone, Copy)]
pub(super) enum Order {
    Oldest,
    Newest,
}

/// Claim in serial traversal order. A worker owns one disjoint piece
/// outside the lock. If it stops early, outstanding claims still finish
/// and an earlier claim takes precedence regardless of completion time.
pub(super) fn advance(
    pieces: &mut [Debris],
    original: &[Debris],
    order: Order,
    target: f64,
    step: impl Fn(usize, &mut Debris) + Sync,
) -> Option<usize> {
    debug_assert_eq!(pieces.len(), original.len());
    let jobs = Mutex::new((pieces.iter_mut().enumerate(), None::<usize>));
    let work = || loop {
        let job = {
            let mut guard = jobs.lock().unwrap();
            let (pending, stop) = &mut *guard;
            if stop.is_some() {
                break;
            }
            match order {
                Order::Oldest => pending.next(),
                Order::Newest => pending.next_back(),
            }
        };
        let Some((i, piece)) = job else { break };
        step(i, piece);
        if piece.time < target {
            let mut guard = jobs.lock().unwrap();
            let first = guard.1.unwrap_or(i);
            guard.1 = Some(match order {
                Order::Oldest => first.min(i),
                Order::Newest => first.max(i),
            });
            break;
        }
    };
    rayon_core::scope(|scope| {
        for _ in 1..rayon_core::current_num_threads() {
            scope.spawn(|_| work());
        }
        work();
    });

    // Restore precisely the claims past the serial stop. Even on a
    // rejected sweep, refinement can inspect other simultaneous onsets.
    let (pending, stop) = jobs.into_inner().unwrap();
    let i = stop?;
    let untouched = pending.len();
    let extra = match order {
        Order::Oldest => i + 1..pieces.len() - untouched,
        Order::Newest => untouched..i,
    };
    pieces[extra.clone()].clone_from_slice(&original[extra]);
    Some(i)
}
