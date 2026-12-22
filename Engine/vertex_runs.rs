pub use crate::mesh::*;
use crate::work_ranges::{work_ranges, Shared};

/// Destination addresses are fixed in source order before dispatch.
/// Each worker writes complete, disjoint runs of rigid vertices.
/// `write` receives exactly `size(i)` vertices to fill.
pub fn append_runs(mesh: &mut Mesh, count: usize, size: impl Fn(usize) -> usize, write: impl Fn(usize, &mut [Vertex]) + Sync) {
    let first = mesh.v.len();
    let mut end = first;
    let mut offsets = Vec::with_capacity(count + 1);
    offsets.push(end);
    for i in 0..count { end += size(i); offsets.push(end); }
    if end == first { return; }
    mesh.v.resize(end, Vertex::default());
    const BLOCK: usize = 32;
    let out = Shared::new(&mut mesh.v);
    let transform = |job: usize| {
        for i in job * BLOCK..count.min((job + 1) * BLOCK) {
            // SAFETY: the runs are disjoint and each belongs to one job.
            if offsets[i] != offsets[i + 1] { write(i, unsafe { out.range(offsets[i], offsets[i + 1]) }); }
        }
    };
    let jobs = count.div_ceil(BLOCK);
    if jobs >= 3 && end - first >= 16384 { work_ranges(jobs, transform); } else { (0..jobs).for_each(transform); }
}
