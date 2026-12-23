//! Optional engine counters. Timing is inclusive. Parallel work is summed
//! across lanes, so it can exceed elapsed time. Never consulted by physics.
use std::sync::{
    OnceLock,
    atomic::{AtomicU64, Ordering::Relaxed},
};
use std::time::Instant;

#[derive(Clone, Copy)]
#[repr(usize)]
pub enum Phase {
    App,
    Drawable,
    Busy,
    Simulation,
    Water,
    Timber,
    Pairs,
    Collision,
    Leaves,
    Debris,
    Fracture,
    Geometry,
    Upload,
    Encode,
    Hud,
    Fork,
    Worker,
    Wait,
    Background,
    Accepted,
    Compute,
    GpuPairs,
    Flower,
    Input,
    Latency,
}
const N: usize = Phase::Latency as usize + 1;
const NAMES: [&str; N] = [
    "app",
    "drawable",
    "busy",
    "simulation",
    "water",
    "timber",
    "pairs",
    "collision",
    "leaves",
    "debris",
    "fracture",
    "geometry",
    "upload",
    "encode",
    "hud",
    "fork",
    "worker",
    "wait",
    "background",
    "accepted",
    "compute",
    "gpu_pairs",
    "flower",
    "input",
    "latency",
];
// Fixed 25 us bins up to 204.8 ms. A separate overflow bin distinguishes
// a slow frame from one just inside the measurable interval.
const BINS: usize = 8193;
static HIST: [[AtomicU64; BINS]; N] = [const { [const { AtomicU64::new(0) }; BINS] }; N];
static TIME: [AtomicU64; N] = [const { AtomicU64::new(0) }; N];
static CALLS: [AtomicU64; N] = [const { AtomicU64::new(0) }; N];
#[inline]
pub fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("HEWN_PROFILE").is_some())
}
pub struct Span(Phase, Option<Instant>);
impl Phase {
    #[inline]
    pub fn begin(self) -> Span {
        Span(self, enabled().then(Instant::now))
    }
    pub fn record(self, start: Instant) {
        let ns = start.elapsed().as_nanos() as u64;
        TIME[self as usize].fetch_add(ns, Relaxed);
        HIST[self as usize][(ns as usize / 25000).min(BINS - 1)].fetch_add(1, Relaxed);
        CALLS[self as usize].fetch_add(1, Relaxed);
    }
}
impl Span {
    /// Keep display synchronization separate from application work. The
    /// enclosing callback still counts everything before and after acquisition.
    pub(crate) fn drawable<T>(&mut self, acquire: impl FnOnce() -> T) -> T {
        let Some(origin) = &mut self.1 else { return acquire() };
        let start = Instant::now();
        let value = acquire();
        *origin += start.elapsed();
        Phase::Drawable.record(start);
        value
    }
    pub(crate) fn busy(&mut self) {
        self.0 = Phase::Busy;
    }
}
impl Drop for Span {
    #[inline]
    fn drop(&mut self) {
        if let Some(start) = self.1 {
            self.0.record(start);
        }
    }
}
pub fn report() {
    if !enabled() {
        return;
    }
    for (i, name) in NAMES.iter().enumerate() {
        let count = CALLS[i].swap(0, Relaxed);
        let ms = TIME[i].swap(0, Relaxed) as f64 * 1e-6;
        if count == 0 {
            continue;
        }
        let (mut p95, mut seen) = (0, 0);
        for (k, b) in HIST[i].iter().enumerate() {
            seen += b.swap(0, Relaxed);
            if p95 == 0 && seen * 100 >= count * 95 {
                p95 = k + 1;
            }
        }
        let limit = if p95 == BINS { f64::INFINITY } else { p95 as f64 * 0.025 };
        eprintln!("profile,{name},{count},{ms:.3},{limit:.3}");
    }
}
