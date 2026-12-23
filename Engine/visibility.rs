pub use crate::mesh::*;
use crate::work_ranges::{Shared, work_each, work_ranges};

#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Bounds { pub lo: V3, pub hi: V3 }
impl Default for Bounds {
    fn default() -> Bounds { Bounds { lo: V3::splat(f32::INFINITY), hi: V3::splat(f32::NEG_INFINITY) } }
}
impl Bounds {
    #[inline(always)] pub fn include(&mut self, v: V3) { self.lo = vmin(self.lo, v); self.hi = vmax(self.hi, v); }
    #[inline(always)] pub fn include_vertex(&mut self, v: &Vertex) {
        self.include(v.pos());
        if v.attrs & 255 == WHEEL {
            // The study's wheel rotates about the axle, independent of wind.
            self.include(v3(1.35 - 2., 1.64 - 2., v.z));
            self.include(v3(1.35 + 2., 1.64 + 2., v.z));
        }
    }
}

/// One side plane per NEON lane. The same four tests cover both the
/// perspective camera and the orthographic, camera-independent sun map.
#[derive(Clone, Copy, Debug)]
pub struct Frustum {
    pub eye: V3, pub x: V4, pub y: V4, pub z: V4, pub abs_x: V4, pub abs_y: V4, pub abs_z: V4, pub offset: f32,
    /// Nothing below this height is drawn.
    pub floor: f32,
}
impl Frustum {
    /// The clip includes the largest possible temporal jitter, even at 64 px.
    pub const CLIP: V4 = V4::splat(1.02);
    pub fn new(center: V3, forward: V3, right: V3, top: V3) -> Frustum {
        Frustum::with(center, forward, right, top, 0., Self::CLIP)
    }
    pub fn with(eye: V3, forward: V3, right: V3, top: V3, extent: f32, clip: V4) -> Frustum {
        let planes = |f: f32, r: f32, t: f32| f * clip + v4(r, -r, t, -t);
        let x = planes(forward.x, right.x, top.x);
        let y = planes(forward.y, right.y, top.y);
        let z = planes(forward.z, right.z, top.z);
        Frustum { eye, x, y, z, abs_x: vabs(x), abs_y: vabs(y), abs_z: vabs(z), offset: extent, floor: f32::NEG_INFINITY }
    }
    /// bedPos in World.metal uses the same two projection axes. Never
    /// reject casters along the light direction, even behind the camera.
    pub fn sunlight(center: V3, right: V3, top: V3) -> Frustum {
        Frustum::with(center, V3::ZERO, right, top, 1., Self::CLIP)
    }
    #[inline] pub fn sees(&self, b: &Bounds) -> bool {
        const SWAY: f32 = 0.082;
        if b.hi.y + SWAY < self.floor { return false; }
        let mid = (b.lo + b.hi) * 0.5 - self.eye;
        let width = (b.hi - b.lo) * 0.5 + SWAY;
        let distance = self.x * mid.x + self.y * mid.y + self.z * mid.z;
        let radius = self.abs_x * width.x + self.abs_y * width.y + self.abs_z * width.z;
        let (reach, limit) = (distance + radius, -self.offset);
        !(reach.x < limit || reach.y < limit || reach.z < limit || reach.w < limit)
    }
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Cluster { pub bounds: Bounds, pub start: i32, pub count: i32 }
#[derive(Clone, Default, Debug)]
pub struct Batches { pub groups: Vec<Cluster> }
const BINS: usize = 64 * 64;
impl Batches {
    #[inline] pub fn parallel(jobs: usize, task: impl Fn(usize) + Sync) { work_ranges(jobs, task) }
    pub fn bound(&mut self, vertices: &[Vertex], supports: bool) {
        work_each(&mut self.groups, |_, range| {
            let mut b = Bounds::default();
            for v in &vertices[range.start as usize..(range.start + range.count) as usize] { b.include_vertex(v); }
            // Soil can sink below them, or carry them up.
            if supports { b.lo.y -= 1.2; b.hi.y += 1.2; }
            range.bounds = b;
        });
    }
    /// Stable counting sort directly into the fixed and anchored GPU buffers.
    /// A rock edit can republish every prop at once. Classify each triangle
    /// once and prefix the per-worker counts in source order, so workers
    /// write nonoverlapping ranges with the same tie order as a serial sort.
    ///
    /// `classify` returns -1 to skip, 0 for fixed and 1 for anchored. `places`
    /// receives where the first corner of every triangle went, or -1.
    /// `allocate(kind, count)` hands out the destination of each stream.
    pub fn group<'a>(mesh: &Mesh, fixed: &mut Batches, mut anchors: Option<&mut Batches>, places: Option<&mut Vec<i32>>,
                     classify: impl Fn(usize, &Vertex) -> i32 + Sync, mut allocate: impl FnMut(usize, usize) -> &'a mut [Vertex]) {
        let triangles = mesh.v.len() / 3;
        let jobs = 8.min(triangles.div_ceil(4096));
        let mut offsets = vec![0i32; jobs * 2 * BINS];
        let mut keys = vec![0u16; triangles];
        {
            let (offsets, keys) = (Shared::new(&mut offsets), Shared::new(&mut keys));
            work_ranges(jobs, |job| {
                let (first, last) = (triangles * job / jobs, triangles * (job + 1) / jobs);
                // SAFETY: each job owns its own counts and its own run of keys.
                let (counts, keys) = unsafe { (offsets.range(job * 2 * BINS, (job + 1) * 2 * BINS), keys.range(first, last)) };
                for (i, (key, v)) in (first..).zip(keys.iter_mut().zip(mesh.v[3 * first..3 * last].chunks_exact(3))) {
                    let kind = classify(i, &v[0]);
                    if kind < 0 { *key = u16::MAX; continue; }
                    let bin = |s: f32| clamp((s / 12.).floor() as i32 + 32, 0, 63) as usize;
                    let x = bin(v[0].x + v[1].x + v[2].x);
                    let z = bin(v[0].z + v[1].z + v[2].z);
                    let bucket = x + 64 * z + kind as usize * BINS;
                    *key = bucket as u16;
                    counts[bucket] += 3;
                }
            });
        }
        let kinds = if anchors.is_some() { 2 } else { 1 };
        let mut out: [&mut [Vertex]; 2] = [&mut [], &mut []];
        for kind in 0..kinds {
            let groups = if kind == 1 { &mut anchors.as_mut().unwrap().groups } else { &mut fixed.groups };
            groups.clear();
            let mut count = 0;
            for k in kind * BINS..(kind + 1) * BINS {
                let start = count;
                for j in 0..jobs {
                    let at = &mut offsets[j * 2 * BINS + k];
                    let n = *at;
                    *at = count;
                    count += n;
                }
                if count > start { groups.push(Cluster { bounds: Bounds::default(), start, count: count - start }); }
            }
            out[kind] = allocate(kind, count as usize);
            assert!(out[kind].len() >= count as usize);
        }
        {
            let [a, b] = &mut out;
            let streams = [Shared::new(a), Shared::new(b)];
            let offsets = Shared::new(&mut offsets);
            let places = places.map(|p| { p.clear(); p.resize(triangles, -1); Shared::new(&mut p[..]) });
            work_ranges(jobs, |job| {
                let (first, last) = (triangles * job / jobs, triangles * (job + 1) / jobs);
                // SAFETY: a job owns its offsets, and the prefix sums give every
                // (bucket, job) pair a disjoint run of the destination.
                let at = unsafe { offsets.range(job * 2 * BINS, (job + 1) * 2 * BINS) };
                for (i, (&key, v)) in (first..).zip(keys[first..last].iter().zip(mesh.v[3 * first..3 * last].chunks_exact(3))) {
                    if key == u16::MAX { continue; }
                    let key = key as usize;
                    let start = at[key] as usize;
                    unsafe { streams[(key >= BINS) as usize].range(start, start + 3) }.copy_from_slice(v);
                    if let Some(p) = &places { *unsafe { p.at(i) } = start as i32; }
                    at[key] += 3;
                }
            });
        }
        fixed.bound(out[0], false);
        if let Some(a) = anchors { a.bound(out[1], true); }
    }
    /// Merge neighbouring visible clusters into `submit(first, count)` runs.
    pub fn visit(&self, view: &Frustum, submit: impl FnMut(i32, i32)) {
        Self::visit_groups(&self.groups, view, submit);
    }
    /// A contiguous subset, for example the intact panels between two edits.
    pub fn visit_groups(groups: &[Cluster], view: &Frustum, mut submit: impl FnMut(i32, i32)) {
        let (mut first, mut n) = (0, 0);
        for range in groups {
            if !view.sees(&range.bounds) {
                if n != 0 { submit(first, n); }
                n = 0;
            } else {
                if n == 0 { first = range.start; }
                n += range.count;
            }
        }
        if n != 0 { submit(first, n); }
    }
}
