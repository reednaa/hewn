pub use crate::mesh::*;
use crate::work_ranges::{work_ranges, Shared};

/// Destination addresses are fixed in source order before dispatch.
/// Each worker writes complete, disjoint runs of rigid vertices.
/// Each nonempty run supplies exactly `size(i)` vertices. Writing directly
/// to spare capacity avoids clearing the entire output on the main thread.
pub fn append_runs<I: Iterator<Item = Vertex>>(mesh: &mut Mesh, count: usize, size: impl Fn(usize) -> usize, vertices: impl Fn(usize) -> I + Sync) {
    if count == 0 { return; }
    let first = mesh.v.len();
    let mut end = 0usize;
    let mut offsets = Vec::with_capacity(count + 1);
    offsets.push(end);
    for i in 0..count { end = end.checked_add(size(i)).expect("vertex count overflow"); offsets.push(end); }
    if end == 0 { return; }
    mesh.v.reserve(end);
    const BLOCK: usize = 32;
    let out = Shared::new(&mut mesh.v.spare_capacity_mut()[..end]);
    let transform = |job: usize| {
        for i in job * BLOCK..count.min((job + 1) * BLOCK) {
            if offsets[i] == offsets[i + 1] { continue; }
            // SAFETY: offsets never decrease and each run belongs to one job.
            let dst = unsafe { out.range(offsets[i], offsets[i + 1]) };
            let mut src = vertices(i);
            for slot in dst { slot.write(src.next().expect("short vertex run")); }
            assert!(src.next().is_none(), "long vertex run");
        }
    };
    let jobs = count.div_ceil(BLOCK);
    if jobs >= 3 && end >= 16384 { work_ranges(jobs, transform); } else { (0..jobs).for_each(transform); }
    // SAFETY: reserve made room for end vertices. All jobs have joined and
    // each slot in the contiguous suffix was initialized by a checked next().
    unsafe { mesh.v.set_len(first + end); }
}
