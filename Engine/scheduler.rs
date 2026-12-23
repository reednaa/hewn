//! Scoped fork/join dependencies. Jobs borrow their inputs until their parent
//! joins. The work-stealing backend uses the same deque for nested forks, so
//! a waiting parent can execute its children or another ready branch.
use crate::profile::Phase;
use rayon_core::{ThreadPool, ThreadPoolBuilder};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::{
    OnceLock,
    mpsc::{self, Receiver, SyncSender},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    Serial,
    Dispatch,
    Pool,
}

#[derive(Debug)]
pub struct Config {
    pub backend: Backend,
    pub workers: usize,
    pub reference: bool,
    pub metal: bool,
    pub geometry: bool,
}
pub fn config() -> &'static Config {
    static SETTINGS: OnceLock<Config> = OnceLock::new();
    SETTINGS.get_or_init(|| {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        let workers = std::env::var("HEWN_WORKERS")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or_else(|| cores.saturating_sub(2).min(6))
            .clamp(1, cores);
        let mode = std::env::var("HEWN_BACKEND").unwrap_or_default();
        let backend = match mode.as_str() {
            "serial" => Backend::Serial,
            "dispatch" => Backend::Dispatch,
            _ if workers == 1 => Backend::Serial,
            _ => Backend::Pool,
        };
        Config {
            backend,
            workers: if backend == Backend::Serial { 1 } else { workers },
            reference: std::env::var_os("HEWN_REFERENCE").is_some(),
            metal: matches!(mode.as_str(), "metal" | "metal-pairs"),
            geometry: matches!(mode.as_str(), "metal" | "metal-geometry"),
        }
    })
}
fn foreground() -> Option<&'static ThreadPool> {
    static POOL: OnceLock<Option<ThreadPool>> = OnceLock::new();
    POOL.get_or_init(|| {
        ThreadPoolBuilder::new()
            .num_threads(config().workers)
            .thread_name(|i| format!("hewn-worker-{i}"))
            .stack_size(4 << 20)
            .build()
            .ok()
    })
    .as_ref()
}

pub(crate) fn parallel(jobs: usize, run: &(impl Fn(usize) + Sync)) {
    if jobs < 2 {
        return (0..jobs).for_each(run);
    }
    let _fork = Phase::Fork.begin();
    let Some(pool) = foreground() else {
        (0..jobs).for_each(run);
        return;
    };
    // Bounded number of stack jobs even for millions of independent ranges.
    // Claim additional grain as a lane finishes, preserving caller indices.
    let next = AtomicUsize::new(0);
    let grain = jobs.div_ceil(config().workers * 16);
    let lane = || {
        let _worker = Phase::Worker.begin();
        loop {
            let first = next.fetch_add(grain, Relaxed);
            if first >= jobs {
                break;
            }
            (first..(first + grain).min(jobs)).for_each(run);
        }
    };
    fn split(n: usize, run: &(impl Fn() + Sync)) {
        if n == 1 {
            run();
        } else {
            rayon_core::join(|| split(n / 2, run), || split(n - n / 2, run));
        }
    }
    let n = jobs.min(config().workers);
    if pool.current_thread_index().is_some() {
        split(n, &lane);
    } else {
        // Keep the caller productive while workers wake up. Only a single
        // branch enters the queue regardless of the number of material runs.
        pool.in_place_scope(|scope| {
            scope.spawn(|_| split(n - 1, &lane));
            lane();
        });
    }
}

// Speculative work has a separate small, bounded queue. It cannot occupy a
// physics worker while the simulation is trying to meet a deadline.
type Job = Box<dyn FnOnce() + Send>;
fn background() -> &'static SyncSender<Job> {
    static QUEUE: OnceLock<SyncSender<Job>> = OnceLock::new();
    QUEUE.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel::<Job>(6);
        let rx = std::sync::Arc::new(std::sync::Mutex::new(rx));
        for i in 0..2 {
            let rx = rx.clone();
            std::thread::Builder::new()
                .name(format!("hewn-background-{i}"))
                .stack_size(8 << 20)
                .spawn(move || {
                    unsafe extern "C" {
                        fn pthread_set_qos_class_self_np(class: u32, priority: i32) -> i32;
                    }
                    // SAFETY: sets only this thread's scheduling class (UTILITY).
                    unsafe {
                        pthread_set_qos_class_self_np(0x11, 0);
                    }
                    loop {
                        let Ok(job) = rx.lock().unwrap().recv() else { return };
                        let _span = Phase::Background.begin();
                        job();
                    }
                })
                .expect("start background worker");
        }
        tx
    })
}

/// An obsolete result is dropped with its receiver. Enqueue failure is
/// explicit so callers can retry or do required work synchronously.
pub(crate) fn try_background<T: Send + 'static>(run: impl FnOnce() -> T + Send + 'static) -> Option<Receiver<T>> {
    let (tx, rx) = mpsc::sync_channel(1);
    background()
        .try_send(Box::new(move || {
            let _ = tx.send(run());
        }))
        .ok()?;
    Some(rx)
}

/// Required transactions (load, generate, save) apply backpressure. Unlike a
/// preview, a transaction owns the current session until it publishes it back.
pub(crate) fn transaction<T: Send + 'static>(run: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (tx, rx) = mpsc::sync_channel(1);
    let job: Job = Box::new(move || {
        let _ = tx.send(run());
    });
    if let Err(error) = background().send(job) {
        (error.0)();
    }
    rx
}
