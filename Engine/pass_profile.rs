//! What each render pass draws and how long the GPU spends on it. Only a
//! trial that asked for it on its own thread pays for any of this.
use crate::error::{Error, Res};
use crate::metal::*;
use objc2::rc::Retained;
use std::cell::{Cell, RefCell};

const PASSES: usize = 16;
#[derive(Clone, Copy, Default, Debug)]
pub struct Tally { pub draws: usize, pub vertices: usize }
#[derive(Clone, Default, Debug)]
pub struct Pass { pub name: String, pub drawn: Tally, pub vertex_ms: f64, pub fragment_ms: f64 }
struct Probe { samples: Retained<objc2::runtime::ProtocolObject<dyn MTLCounterSampleBuffer>>, passes: Vec<Pass> }
thread_local! {
    static COUNTING: Cell<bool> = const { Cell::new(false) };
    static PROBE: RefCell<Option<Probe>> = const { RefCell::new(None) };
}

/// Record the passes that this thread encodes from now on, up to `take`.
pub fn begin(device: &DeviceRef) -> Res {
    let fail = || Error::new("GPU timestamps unavailable");
    let sets = device.counterSets().ok_or_else(fail)?;
    // SAFETY: the name is a constant string of the framework.
    let wanted = unsafe { MTLCommonCounterSetTimestamp };
    let set = sets.iter().find(|s| *s.name() == *wanted).ok_or_else(fail)?;
    let d = MTLCounterSampleBufferDescriptor::new();
    d.setCounterSet(Some(&set));
    d.setStorageMode(MTLStorageMode::Shared);
    // SAFETY: a small constant within the limit of every device.
    unsafe { d.setSampleCount(4 * PASSES); }
    let samples = device.newCounterSampleBufferWithDescriptor_error(&d).map_err(|_| fail())?;
    PROBE.with(|p| *p.borrow_mut() = Some(Probe { samples, passes: Vec::new() }));
    COUNTING.set(true);
    Ok(())
}
/// Stop recording and return the passes. Their command must have completed.
pub fn take() -> Vec<Pass> {
    COUNTING.set(false);
    let Some(mut p) = PROBE.take() else { return Vec::new() };
    // SAFETY: the range lies inside the sample buffer.
    let Some(data) = (unsafe { p.samples.resolveCounterRange(range(0, 4 * p.passes.len())) }) else { return p.passes };
    let bytes = data.to_vec();
    let at = |i: usize| bytes.get(8 * i..8 * i + 8).map_or(u64::MAX, |b| u64::from_le_bytes(b.try_into().unwrap()));
    let ms = |a: u64, b: u64| if a == u64::MAX || b == u64::MAX { 0. } else { b.saturating_sub(a) as f64 * 1e-6 };
    for (i, pass) in p.passes.iter_mut().enumerate() {
        (pass.vertex_ms, pass.fragment_ms) = (ms(at(4 * i), at(4 * i + 1)), ms(at(4 * i + 2), at(4 * i + 3)));
    }
    p.passes
}
/// Called for every render pass before its encoder is made.
#[inline] pub fn attach(rp: &MTLRenderPassDescriptor, name: &objc2_foundation::NSString) {
    if !COUNTING.get() { return; }
    PROBE.with(|p| {
        let mut p = p.borrow_mut();
        let Some(p) = p.as_mut().filter(|p| p.passes.len() < PASSES) else { return };
        let i = 4 * p.passes.len();
        // SAFETY: attachment 0 exists and the four samples are in range.
        unsafe {
            let a = rp.sampleBufferAttachments().objectAtIndexedSubscript(0);
            a.setSampleBuffer(Some(&p.samples));
            a.setStartOfVertexSampleIndex(i);
            a.setEndOfVertexSampleIndex(i + 1);
            a.setStartOfFragmentSampleIndex(i + 2);
            a.setEndOfFragmentSampleIndex(i + 3);
        }
        p.passes.push(Pass { name: name.to_string(), ..Pass::default() });
    });
}
/// Count a direct draw. Indirect draws are decided on the GPU and not seen here.
#[inline] pub fn count(vertices: usize) {
    if !COUNTING.get() { return; }
    PROBE.with(|p| if let Some(pass) = p.borrow_mut().as_mut().and_then(|p| p.passes.last_mut()) {
        pass.drawn.draws += 1;
        pass.drawn.vertices += vertices;
    });
}
