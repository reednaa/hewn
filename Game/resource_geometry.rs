pub use crate::mesh::*;

#[derive(Clone, Copy, Default, Debug)]
struct Run { first: usize, lo: V3, hi: V3 }

/// Draw everything in one buffer. A change regenerates just its own geometry.
/// A spent source keeps an empty span, preserving all other source IDs.
#[derive(Clone, Default, Debug)]
pub struct ResourceGeometry { runs: Vec<Run>, solids: Vec<usize>, scratch: Mesh }
impl ResourceGeometry {
    #[inline] fn end(&self, mesh: &Mesh, id: usize) -> usize { self.runs.get(id + 1).map_or(mesh.v.len(), |s| s.first) }
    fn bounds(&mut self, mesh: &Mesh, id: usize) {
        let last = self.end(mesh, id);
        let s = &mut self.runs[id];
        if s.first == last { return; }
        s.lo = mesh.v[s.first].pos();
        s.hi = s.lo;
        for v in &mesh.v[s.first + 1..last] {
            let p = v.pos();
            s.lo = vmin(s.lo, p);
            s.hi = vmax(s.hi, p);
        }
    }
    /// `visit(id, first, end)` for every non-empty source touching the box.
    pub fn overlaps(&self, mesh: &Mesh, lo: V3, hi: V3, mut visit: impl FnMut(i32, i32, i32)) {
        for (i, s) in self.runs.iter().enumerate() {
            if lo.gt(s.hi).any() || hi.lt(s.lo).any() { continue; }
            let end = self.end(mesh, i);
            if s.first < end { visit(i as i32, s.first as i32, end as i32); }
        }
    }
    pub fn first(&self, id: i32) -> i32 { self.runs[id as usize].first as i32 }
    pub fn size(&self) -> usize { self.runs.len() }
    pub fn clear(&mut self, mesh: &mut Mesh) {
        mesh.v.clear();
        self.runs.clear();
        self.solids.clear();
    }
    pub fn append(&mut self, mesh: &mut Mesh, solid: bool, emit: impl FnOnce(&mut Mesh)) {
        let id = self.runs.len();
        self.runs.push(Run { first: mesh.v.len(), ..Default::default() });
        emit(mesh);
        if solid { self.solids.push(id); }
        self.bounds(mesh, id);
    }
    pub fn replace(&mut self, mesh: &mut Mesh, id: usize, emit: impl FnOnce(&mut Mesh)) {
        let (first, last) = (self.runs[id].first, self.end(mesh, id));
        let old = last - first;
        self.scratch.v.clear();
        emit(&mut self.scratch);
        let src = &self.scratch.v;
        let next = src.len();
        if next == old { mesh.v[first..last].copy_from_slice(src); }
        else {
            mesh.v.splice(first..last, src.iter().copied());
            for s in &mut self.runs[id + 1..] { s.first = s.first - old + next; }
        }
        self.bounds(mesh, id);
    }
    /// Coarse rejection on the updated bounds, then exact segment contact
    /// with the same triangles sent to the renderer.
    pub fn trace(&self, mesh: &Mesh, from: V3, to: V3) -> Option<V3> {
        self.trace_face(mesh, from, to, None).map(|(_, _, p)| p)
    }
    pub(crate) fn trace_face(&self, mesh: &Mesh, from: V3, to: V3, extra: Option<usize>) -> Option<(i32, i32, V3)> {
        let (lo, hi, ray) = (vmin(from, to), vmax(from, to), to - from);
        let mut nearest = 1f32;
        let mut found = None;
        for id in self.solids.iter().copied().chain(extra.filter(|&i| i < self.runs.len())) {
            let s = &self.runs[id];
            if lo.gt(s.hi).any() || hi.lt(s.lo).any() { continue; }
            for (i, t) in mesh.v[s.first..self.end(mesh, id)].chunks_exact(3).enumerate() {
                let a = t[0].pos();
                let (v, w) = (t[1].pos() - a, t[2].pos() - a);
                let h = cross(ray, w);
                let det = dot(v, h);
                if det.abs() < 1.0e-10 { continue; }
                let ap = from - a;
                let u = dot(ap, h) / det;
                if u < 0. || u > 1. { continue; }
                let q = cross(ap, v);
                let t = dot(ray, q) / det;
                if t < 0. || u + t > 1. { continue; }
                let d = dot(w, q) / det;
                if d >= 0. && d <= nearest { nearest = d; found = Some((id as i32, (s.first + i * 3) as i32)); }
            }
        }
        found.map(|(id, face)| (id, face, from + nearest * ray))
    }
}
