//! Scoped, deterministic work distribution.
//!
//! All workers complete before the caller combines their disjoint ranges.
//! Use small fixed partitions to keep scratch space bounded and merge in
//! material order, including identical stress scores and triangle windings.
use std::ffi::c_void;
use std::marker::PhantomData;

unsafe extern "C" {
    fn dispatch_apply_f(iterations: usize, queue: *const c_void, context: *mut c_void, work: extern "C" fn(*mut c_void, usize));
}

/// Run `run(0..jobs)` in parallel. A panic in a worker aborts the process:
/// it cannot unwind through libdispatch.
pub fn work_ranges<F: Fn(usize) + Sync>(jobs: usize, run: F) {
    if jobs <= 1 {
        if jobs == 1 { run(0); }
        return;
    }
    use crate::scheduler::{self, Backend};
    match scheduler::config().backend {
        Backend::Serial => return (0..jobs).for_each(run),
        Backend::Pool => return scheduler::parallel(jobs, &run),
        Backend::Dispatch => {}
    }
    let _fork = crate::profile::Phase::Fork.begin();
    extern "C" fn call<F: Fn(usize) + Sync>(context: *mut c_void, i: usize) {
        let _worker = crate::profile::Phase::Worker.begin();
        unsafe { (*(context as *const F))(i) }
    }
    // SAFETY: dispatch_apply_f returns after every iteration has finished,
    // so `run` outlives all uses. F is Sync. A null queue is DISPATCH_APPLY_AUTO.
    unsafe { dispatch_apply_f(jobs, std::ptr::null(), &run as *const F as *mut c_void, call::<F>) }
}

/// Parallel iteration over one mutable element per job.
pub fn work_each<T: Send, F: Fn(usize, &mut T) + Sync>(items: &mut [T], run: F) {
    let shared = Shared::new(items);
    // SAFETY: every index is visited exactly once.
    work_ranges(shared.len(), |i| run(i, unsafe { shared.at(i) }));
}

/// A slice whose disjoint elements are written by different workers.
pub struct Shared<'a, T> { data: *mut T, len: usize, life: PhantomData<&'a mut [T]> }
unsafe impl<T: Send> Sync for Shared<'_, T> {}
unsafe impl<T: Send> Send for Shared<'_, T> {}
impl<'a, T> Shared<'a, T> {
    pub fn new(items: &'a mut [T]) -> Self { Shared { data: items.as_mut_ptr(), len: items.len(), life: PhantomData } }
    pub fn len(&self) -> usize { self.len }
    pub fn is_empty(&self) -> bool { self.len == 0 }
    /// # Safety
    /// No other worker may access element `i` while the result is alive.
    #[allow(clippy::mut_from_ref)]
    pub unsafe fn at(&self, i: usize) -> &mut T { assert!(i < self.len); unsafe { &mut *self.data.add(i) } }
    /// # Safety
    /// No other worker may access `first..last` while the result is alive.
    #[allow(clippy::mut_from_ref)]
    pub unsafe fn range(&self, first: usize, last: usize) -> &mut [T] {
        assert!(first <= last && last <= self.len);
        unsafe { std::slice::from_raw_parts_mut(self.data.add(first), last - first) }
    }
}
