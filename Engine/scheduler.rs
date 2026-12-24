//! Scoped fork/join dependencies. Jobs borrow their inputs until their parent
//! joins. The work-stealing backend uses the same deque for nested forks, so
//! a waiting parent can execute its children or another ready branch.
use crate::profile::Phase;
use rayon_core::{ThreadPool, ThreadPoolBuilder};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::{AcqRel, Acquire, Relaxed, Release}, fence};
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

pub fn parallel(jobs: usize, run: &(impl Fn(usize) + Sync)) {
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
    if n < 2 {
        return lane();
    }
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

/// The results of many small jobs, in their order.
pub fn map<T: Clone + Send>(count: usize, blank: T, run: &(impl Fn(usize) -> T + Sync)) -> Vec<T> {
    const SPAN: usize = 128;
    let mut out = vec![blank; count];
    let parts: Vec<std::sync::Mutex<&mut [T]>> = out.chunks_mut(SPAN).map(std::sync::Mutex::new).collect();
    parallel(parts.len(), &|c| for (i, v) in parts[c].lock().unwrap().iter_mut().enumerate() { *v = run(c * SPAN + i); });
    drop(parts);
    out
}

/// Workers that stay awake through thousands of short rounds. Waking them for
/// each round would cost more than the work. The caller can finish every round
/// alone, so a helper that never gets a thread delays nothing.
pub struct Crew {
    /// Number of the round, then the next unclaimed job in the lower half.
    ticket: AtomicU64,
    jobs: AtomicUsize,
    finished: AtomicUsize,
    data: AtomicUsize,
    call: AtomicUsize,
    stop: AtomicBool,
}
struct OnDrop<F: Fn()>(F);
impl<F: Fn()> Drop for OnDrop<F> { fn drop(&mut self) { (self.0)() } }
impl Crew {
    const HELPERS: usize = 4;
    /// No helpers. For work already on a background thread.
    pub fn alone() -> Crew {
        Crew { ticket: AtomicU64::new(0), jobs: AtomicUsize::new(0), finished: AtomicUsize::new(0),
            data: AtomicUsize::new(0), call: AtomicUsize::new(0), stop: AtomicBool::new(false) }
    }
    /// Run `body` with helpers standing by.
    pub fn gather<R: Send>(body: impl FnOnce(&Crew) -> R + Send) -> R {
        let crew = Crew::alone();
        let helpers = Self::HELPERS.min(config().workers.saturating_sub(1));
        let pool = if helpers == 0 || config().backend == Backend::Serial { None } else { foreground() };
        let Some(pool) = pool else { return body(&crew) };
        pool.in_place_scope(|scope| {
            for _ in 0..helpers { scope.spawn(|_| crew.help()); }
            let _dismiss = OnDrop(|| crew.stop.store(true, Release));
            body(&crew)
        })
    }
    fn help(&self) {
        let mut idle = 0u32;
        while !self.stop.load(Acquire) {
            if self.claim() { idle = 0; continue; }
            idle += 1;
            if idle < 4000 { std::hint::spin_loop(); } else { std::thread::yield_now(); }
        }
    }
    /// Take one job of the current round, if any is left.
    fn claim(&self) -> bool {
        let ticket = self.ticket.load(Acquire);
        let i = (ticket & 0xffff_ffff) as usize;
        if i >= self.jobs.load(Relaxed) { return false; }
        let (data, call) = (self.data.load(Relaxed), self.call.load(Relaxed));
        fence(Acquire);
        // The number of the round is part of the ticket. Success proves that
        // the job read above belongs to a round which is still open.
        if self.ticket.compare_exchange(ticket, ticket + 1, AcqRel, Relaxed).is_err() { return true; }
        let _done = OnDrop(|| { self.finished.fetch_add(1, Release); });
        // SAFETY: `round` published this pair and waits for `finished`, so the
        // closure is alive. It is Sync.
        unsafe { std::mem::transmute::<usize, unsafe fn(usize, usize)>(call)(data, i) };
        true
    }
    /// Run `run(0..jobs)` and wait for all of it.
    pub fn round<F: Fn(usize) + Sync>(&self, jobs: usize, run: F) {
        unsafe fn call<F: Fn(usize) + Sync>(data: usize, i: usize) { unsafe { (*(data as *const F))(i) } }
        if jobs < 2 { return (0..jobs).for_each(run); }
        // Close the last round before any of its description changes.
        let next = (self.ticket.load(Relaxed) >> 32) + 1;
        self.ticket.store(next << 32 | 0xffff_ffff, Relaxed);
        fence(Release);
        self.finished.store(0, Relaxed);
        self.jobs.store(jobs, Relaxed);
        self.data.store(&run as *const F as usize, Relaxed);
        self.call.store(call::<F> as *const () as usize, Relaxed);
        self.ticket.store((next + 1) << 32, Release);
        // `run` must outlive every job that has started, even in a panic.
        let _wait = OnDrop(|| {
            // After a panic nobody claims the rest.
            let started = if std::thread::panicking() { (self.ticket.swap((next + 1) << 32 | 0xffff_ffff, AcqRel) & 0xffff_ffff) as usize } else { jobs };
            let mut idle = 0u32;
            while self.finished.load(Acquire) < started {
                idle += 1;
                // On a busy machine the helper may have lost its core.
                if idle < 4000 { std::hint::spin_loop(); } else { std::thread::yield_now(); }
            }
        });
        while self.claim() {}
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
pub fn try_background<T: Send + 'static>(run: impl FnOnce() -> T + Send + 'static) -> Option<Receiver<T>> {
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
pub fn transaction<T: Send + 'static>(run: impl FnOnce() -> T + Send + 'static) -> Receiver<T> {
    let (tx, rx) = mpsc::sync_channel(1);
    let job: Job = Box::new(move || {
        let _ = tx.send(run());
    });
    if let Err(error) = background().send(job) {
        (error.0)();
    }
    rx
}
