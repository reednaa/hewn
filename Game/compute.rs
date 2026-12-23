//! Optional, nonblocking Metal broad phase. Output is only a conservative
//! rejection mask. The ordinary ordered CPU narrow phase decides every hit.
use crate::forest::shaping::Extents;
use crate::metal::*;
use objc2_foundation::NSString;
use std::cell::RefCell;

const CAP: usize = 2048;
#[repr(C)]
#[derive(Clone, Copy)]
struct Bounds {
    lo: [u32; 4],
    hi: [u32; 4],
}
fn key(x: f32, unknown: u32) -> u32 {
    if !x.is_finite() {
        return unknown;
    }
    if x == 0. {
        return 1 << 31;
    }
    if x < 0. { !x.to_bits() } else { x.to_bits() ^ (1 << 31) }
}
impl From<&Extents> for Bounds {
    fn from(b: &Extents) -> Self {
        Self {
            lo: std::array::from_fn(|i| if i < 3 { key(b.lo[i], 0) } else { 0 }),
            hi: std::array::from_fn(|i| if i < 3 { key(b.hi[i], u32::MAX) } else { 0 }),
        }
    }
}

struct Pairs {
    queue: Queue,
    kernel: Kernel,
    current: Buffer,
    swept: Buffer,
    output: Buffer,
    pending: Option<Commands>,
    version: u64,
}
impl Pairs {
    fn new() -> Option<Self> {
        let d = MTLCreateSystemDefaultDevice()?;
        if !d.hasUnifiedMemory() {
            return None;
        }
        let code = NSString::from_str(include_str!("../Shaders/Contact.metal"));
        let library = d.newLibraryWithSource_options_error(&code, None).ok()?;
        let alloc = || Buffer::shared(&d, CAP * size_of::<Bounds>());
        Some(Self {
            kernel: kernel(&d, &library, "contactPairs")?,
            queue: d.newCommandQueue()?,
            current: alloc()?,
            swept: alloc()?,
            output: Buffer::shared(&d, CAP * CAP / 8)?,
            pending: None,
            version: 0,
        })
    }
    fn start(&mut self, current: &[Extents], swept: impl ExactSizeIterator<Item = Extents>) -> Option<Ticket> {
        let n = current.len();
        if !(1..=CAP).contains(&n) || n != swept.len() || self.pending.as_ref().is_some_and(|cmd| !done(cmd)) {
            return None;
        }
        // SAFETY: this thread owns both buffers, sized for CAP entries.
        // The previous command is terminal and the new one is still private.
        for (dst, src) in unsafe { self.current.slice_mut::<Bounds>(n) }.iter_mut().zip(current) {
            *dst = src.into();
        }
        for (dst, src) in unsafe { self.swept.slice_mut::<Bounds>(n) }.iter_mut().zip(swept) {
            *dst = (&src).into();
        }
        let cmd = self.queue.commandBuffer()?;
        let e = cmd.computeCommandEncoder()?;
        e.setLabel(Some(ns_string!("Swept timber candidate pairs")));
        e.setComputePipelineState(&self.kernel);
        e.buffer(Some(&self.current), 0, 0);
        e.buffer(Some(&self.swept), 0, 1);
        e.buffer(Some(&self.output), 0, 2);
        e.bytes(&(n as u32), 3);
        e.dispatchThreads_threadsPerThreadgroup(
            size(n.div_ceil(32), n, 1),
            size(1, self.kernel.threadExecutionWidth(), 1),
        );
        e.endEncoding();
        cmd.commit();
        self.pending = Some(cmd);
        self.version += 1;
        Some(Ticket { version: self.version, n })
    }
    fn read(&self, ticket: Ticket, into: &mut Vec<u32>) -> bool {
        if ticket.version != self.version
            || self.pending.as_ref().is_none_or(|c| c.status() != MTLCommandBufferStatus::Completed)
        {
            return false;
        }
        // SAFETY: status is completed, and the thread-local borrow excludes
        // reuse of this buffer until all words have been copied.
        into.clear();
        into.extend_from_slice(unsafe { self.output.slice(ticket.n * ticket.n.div_ceil(32)) });
        true
    }
}
thread_local! { static PAIRS: RefCell<Option<Pairs>> = RefCell::new(Pairs::new()); }
pub(crate) struct Ticket {
    version: u64,
    n: usize,
}
pub(crate) fn start(boxes: &[Extents], swept: impl ExactSizeIterator<Item = Extents>) -> Option<Ticket> {
    if !crate::scheduler::config().metal || !(4..=CAP).contains(&boxes.len()) {
        return None;
    }
    let _submit = crate::profile::Phase::Compute.begin();
    PAIRS.with_borrow_mut(|slot| slot.as_mut()?.start(boxes, swept))
}
pub(crate) fn read(ticket: Ticket, out: &mut Vec<u32>) -> bool {
    PAIRS.with_borrow(|slot| slot.as_ref().is_some_and(|gpu| gpu.read(ticket, out)))
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::*;
    #[test]
    #[ignore = "requires Apple Silicon Metal"]
    fn metal_matches_cpu_and_rejects_old_results() {
        objc2::rc::autoreleasepool(|_| {
            let mut gpu = Pairs::new().expect("Metal broad phase");
            let boxes: Vec<_> = (0..131)
                .map(|i| {
                    let x = (i - 65) as f32 * 0.25;
                    Extents { lo: v3(x, -0., -1.), hi: v3(x + 1., 0., 3.) }
                })
                .collect();
            let mut out = Vec::new();
            let t = gpu.start(&boxes, boxes.iter().copied()).unwrap();
            gpu.pending.as_ref().unwrap().waitUntilCompleted();
            assert!(gpu.read(t, &mut out));
            for (i, a) in boxes.iter().enumerate() {
                for (j, b) in boxes.iter().enumerate() {
                    assert_eq!(
                        out[i * boxes.len().div_ceil(32) + j / 32] & (1 << (j % 32)) != 0,
                        !a.lo.gt(b.hi).any() && !a.hi.lt(b.lo).any()
                    );
                }
            }
            let old = gpu.start(&boxes, boxes.iter().copied()).unwrap();
            gpu.pending.as_ref().unwrap().waitUntilCompleted();
            gpu.start(&boxes, boxes.iter().copied()).unwrap();
            gpu.pending.as_ref().unwrap().waitUntilCompleted();
            assert!(!gpu.read(old, &mut out));
        });
    }
}
