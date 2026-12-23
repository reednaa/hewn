//! Vertex streams shared with the GPU.
use crate::error::{Error, Res, fail};
use crate::metal::{Buffer, Commands, DeviceRef, Draw, EncoderRef, done};
use crate::visibility::*;
use crate::work_ranges::Shared;

#[derive(Default)]
pub struct Geometry {
    pub vertices: Option<Buffer>,
    /// The last command that reads `vertices`.
    pub reader: Option<Commands>,
    pub count: i32,
    pub revision: i32,
    pub bounds: Bounds,
    pub batches: Batches,
    /// Vertex intervals replaced by the dynamic geometry pass.
    pub bent: Vec<(i32, i32)>,
    /// Some of it is a worked surface.
    pub worked: bool,
}
// SAFETY: a Metal command buffer may be retained, queried for its status and
// released on any thread. Workers fill whole pages before they are drawn.
unsafe impl Send for Geometry {}
unsafe impl Sync for Geometry {}

/// Fresh storage for `n` vertices. No command has seen it, so the caller is
/// the only user until it encodes a draw.
fn allocate<'a>(device: &DeviceRef, vertices: &'a mut Option<Buffer>, count: &mut i32, n: usize) -> Res<&'a mut [Vertex]> {
    *count = n as i32;
    *vertices = None;
    if n == 0 { return Ok(&mut []); }
    *vertices = Buffer::shared(device, n * size_of::<Vertex>());
    match vertices {
        // SAFETY: the buffer was created above and has room for n vertices.
        Some(b) => Ok(unsafe { b.slice_mut(n) }),
        None => fail!("Geometry allocation failed"),
    }
}

/// Copy the larger moving and settled meshes in disjoint ranges.
pub fn copy_vertices(target: &mut [Vertex], source: &[Vertex]) {
    let jobs = 8.min(1 + size_of_val(source) / (2 * 1024 * 1024));
    // On a normal valley frame a single copy beats dispatching two workers.
    if jobs < 4 { target.copy_from_slice(source); return; }
    let target = Shared::new(target);
    Batches::parallel(jobs, |i| {
        let (start, end) = (source.len() * i / jobs, source.len() * (i + 1) / jobs);
        // SAFETY: the jobs partition the target.
        unsafe { target.range(start, end) }.copy_from_slice(&source[start..end]);
    });
}

impl Geometry {
    pub fn allocate(&mut self, device: &DeviceRef, n: usize) -> Res<&mut [Vertex]> {
        allocate(device, &mut self.vertices, &mut self.count, n)
    }
    /// Extend the stream to match `mesh`, or replace it if `generation` changed.
    pub fn append(&mut self, device: &DeviceRef, mesh: &Mesh, generation: i32, cmd: Option<&Commands>) -> Res {
        let next = mesh.v.len();
        let replace = self.revision != generation || self.count as usize > next;
        // All readers are submitted in order on the renderer's one queue.
        let busy = replace && self.reader.as_ref().is_some_and(|r| !done(r));
        self.reader = cmd.cloned();
        if !replace && self.count as usize == next { return Ok(()); }
        if next == 0 {
            self.count = 0;
            self.revision = generation;
            self.vertices = None;
            return Ok(());
        }
        let limit = next * size_of::<Vertex>();
        if busy || self.vertices.as_ref().is_none_or(|v| v.size() < limit) {
            self.vertices = Some(Buffer::shared(device, 65536.max(2 * limit)).ok_or_else(|| Error::new("Debris allocation failed"))?);
            self.count = 0;
        }
        // A generation reset may reuse an idle allocation. An ordinary
        // append only writes beyond the prefix visible to earlier commands.
        if replace { self.count = 0; self.worked = false; }
        let first = self.count as usize;
        let source = &mesh.v[first..];
        self.worked |= has_finish(source);
        // SAFETY: no command reads past `first`, see above.
        let target = unsafe { std::slice::from_raw_parts_mut(self.vertices.as_ref().unwrap().ptr::<Vertex>().add(first), next - first) };
        copy_vertices(target, source);
        self.revision = generation;
        self.count = next as i32;
        Ok(())
    }
    pub fn set(&mut self, device: &DeviceRef, mesh: &Mesh) -> Res {
        // Nothing is drawn if the new buffer can't be had.
        self.count = 0;
        self.worked = has_finish(&mesh.v);
        if !mesh.v.is_empty() {
            self.vertices = Some(Buffer::with(device, &mesh.v).ok_or_else(|| Error::new("Vertex allocation failed"))?);
        }
        self.count = mesh.v.len() as i32;
        Ok(())
    }
    /// Publish `mesh` in spatial clusters. With `anchored`, `classify`
    /// divides the triangles between both streams, see `Batches::group`.
    pub fn group(&mut self, anchored: Option<&mut Geometry>, device: &DeviceRef, mesh: &Mesh, places: Option<&mut Vec<i32>>,
                 classify: impl Fn(usize, &Vertex) -> i32 + Sync) -> Res {
        self.worked = has_finish(&mesh.v);
        let mut failure = None;
        let mut spare = [Vec::new(), Vec::new()];
        let mut spares = spare.each_mut().map(Some);
        let (mut second, mut anchors) = (None, None);
        if let Some(g) = anchored { second = Some((&mut g.vertices, &mut g.count)); anchors = Some(&mut g.batches); }
        let mut streams = [Some((&mut self.vertices, &mut self.count)), second];
        Batches::group(mesh, &mut self.batches, anchors, places, classify, |kind, n| {
            let (vertices, count) = streams[kind].take().unwrap();
            allocate(device, vertices, count, n).unwrap_or_else(|e| {
                // Finish the sort in memory that is never drawn, then report.
                failure = Some(e);
                let spare = spares[kind].take().unwrap();
                spare.resize(n, Vertex::default());
                spare
            })
        });
        failure.map_or(Ok(()), Err)
    }
    /// Bend the triangles that start at these vertices, besides what is bent
    /// already.
    pub fn bend(&mut self, places: impl Iterator<Item = i32>) {
        self.bent.extend(places.map(|k| (k, k + 3)));
        self.bent.sort_unstable();
        self.bent.dedup_by(|next, last| { let joined = next.0 <= last.1; if joined { last.1 = last.1.max(next.1); } joined });
    }
    pub fn draw(&self, e: &EncoderRef, view: Option<&Frustum>) { self.draw_with(e, view, false) }
    /// `draw`, leaving out the bent intervals when `dynamic`.
    pub fn draw_with(&self, e: &EncoderRef, view: Option<&Frustum>, dynamic: bool) {
        if self.count == 0 { return; }
        e.vertex_buffer(self.vertices.as_ref(), 0, 0);
        let run = |first: i32, end: i32| if first < end { e.triangles(first as usize, (end - first) as usize) };
        let visible = |mut start: i32, n: i32| {
            let end = start + n;
            if dynamic {
                for &(lo, hi) in &self.bent {
                    if hi <= start { continue; }
                    if lo >= end { break; }
                    run(start, lo);
                    start = hi;
                }
            }
            run(start, end);
        };
        match view {
            Some(view) if !self.batches.groups.is_empty() => self.batches.visit(view, visible),
            _ => visible(0, self.count),
        }
    }
}
