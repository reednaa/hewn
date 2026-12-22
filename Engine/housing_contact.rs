pub use crate::housing_parts::*;

#[derive(Clone, Copy, Default, Debug)]
struct Bounds { lo: V3, hi: V3 }
impl Bounds { #[inline(always)] fn overlaps(&self, a: V3, b: V3) -> bool { !self.hi.lt(a).any() && !self.lo.gt(b).any() } }
#[derive(Clone, Debug)]
struct Part { house: i32, kind: HousePart, side: i32, first: usize, end: usize, offset: usize, bounds: Bounds }

/// A panel, floor or roof is already emitted as a contiguous range. Keep
/// bounds for short runs of adjacent triangles within each range. A passing
/// arrow can skip whole walls and most of the branches and lashings inside
/// a wall's bounds, without rebuilding a spatial tree when a gate swings.
#[derive(Clone, Default, Debug)]
pub struct HouseContact { parts: Vec<Part>, groups: Vec<Bounds> }

const BATCH: usize = 24 * 3;
#[inline(always)] fn cross2d(a: V2, b: V2) -> f32 { a.x * b.y - a.y * b.x }
#[inline(always)] fn hard(v: &Vertex) -> bool { matches!(v.attrs & 255, TIMBER | HANDLE | STONE | FALLEN) }

/// Test the player's circular cross section against the projection of
/// the actual triangle clipped to ankle and shoulder height.
fn touches(a: V3, b: V3, c: V3, p: V2, low: f32, high: f32, radius: f32) -> bool {
    let (mut poly, mut out) = ([V3::ZERO; 8], [V3::ZERO; 8]);
    poly[..3].copy_from_slice(&[a, b, c]);
    let mut count = 3;
    for (plane, above) in [(low, true), (high, false)] {
        let inside = |y: f32| if above { y >= plane } else { y <= plane };
        let mut n = 0;
        for k in 0..count {
            let (u, v) = (poly[k], poly[(k + 1) % count]);
            let (first, next) = (inside(u.y), inside(v.y));
            if first { out[n] = u; n += 1; }
            if first != next { out[n] = blend(u, v, (plane - u.y) / (v.y - u.y)); n += 1; }
        }
        if n == 0 { return false; }
        count = n;
        poly = out;
    }
    let (mut pos, mut neg, mut area) = (false, false, 0f32);
    for i in 0..count {
        let (u, v) = (poly[i].xz() - p, poly[(i + 1) % count].xz() - p);
        let d = v - u;
        let t = saturate(-dot(u, d) / max(1.0e-14, length_squared(d)));
        if length_squared(u + d * t) < sq(radius) { return true; }
        let side = cross2d(u, v);
        area += side; pos |= side > 0.; neg |= side < 0.;
    }
    area.abs() > 1.0e-9 && !(pos && neg)
}

impl HouseContact {
    fn measure(groups: &mut [Bounds], v: &[Vertex], part: &mut Part) {
        let p = v[part.first].pos();
        part.bounds = Bounds { lo: p, hi: p };
        for (run, group) in v[part.first..part.end].chunks(BATCH).zip(&mut groups[part.offset..]) {
            let mut low = run[0].pos();
            let mut high = low;
            for q in &run[1..] { let q = q.pos(); low = vmin(low, q); high = vmax(high, q); }
            *group = Bounds { lo: low, hi: high };
            part.bounds.lo = vmin(part.bounds.lo, low);
            part.bounds.hi = vmax(part.bounds.hi, high);
        }
    }
    /// Triangles of a part whose run of faces overlaps the box.
    #[inline(always)] fn faces<'a>(&'a self, v: &'a [Vertex], part: &'a Part, low: V3, high: V3) -> impl Iterator<Item = &'a [Vertex]> {
        v[part.first..part.end].chunks(BATCH).zip(&self.groups[part.offset..])
            .filter(move |(_, g)| g.overlaps(low, high)).flat_map(|(run, _)| run.chunks_exact(3))
    }
    pub fn clear(&mut self) { self.parts.clear(); self.groups.clear(); }
    pub fn add(&mut self, mesh: &Mesh, first: usize, house: i32, kind: HousePart, side: i32) {
        let end = mesh.v.len();
        if first == end { return; }
        let offset = self.groups.len();
        self.groups.resize(offset + (end - first).div_ceil(BATCH), Bounds::default());
        let mut part = Part { house, kind, side, first, end, offset, bounds: Bounds::default() };
        Self::measure(&mut self.groups, &mesh.v, &mut part);
        self.parts.push(part);
    }
    pub fn top(&self, mesh: &Mesh, p: V2, kind: HousePart, lower: f32, upper: f32) -> f32 {
        let (low, high) = (up(p, lower), up(p, upper));
        let mut best = lower;
        for part in &self.parts {
            if part.kind != kind || !part.bounds.overlaps(low, high) { continue; }
            for t in self.faces(&mesh.v, part, low, high) {
                if kind == HousePart::Deck && !hard(&t[0]) { continue; }
                let a = t[0].pos();
                let (b, c) = (t[1].pos() - a, t[2].pos() - a);
                let d = p - a.xz();
                let det = cross2d(b.xz(), c.xz());
                if det.abs() < 1.0e-11 { continue; }
                let (x, y) = (cross2d(d, c.xz()) / det, cross2d(b.xz(), d) / det);
                if x < 0. || y < 0. || x + y > 1. { continue; }
                let alt = a.y + b.y * x + c.y * y;
                if alt > best && alt < upper { best = alt; }
            }
        }
        best
    }
    pub fn blocked(&self, mesh: &Mesh, house: i32, q: V2, base: f32, radius: f32) -> bool {
        let (low, high) = (up(q - radius, base + 0.284), up(q + radius, base + 1.73));
        for part in &self.parts {
            if part.house != house || !part.bounds.overlaps(low, high) { continue; }
            for t in self.faces(&mesh.v, part, low, high) {
                if !hard(&t[0]) { continue; }
                let (a, b, c) = (t[0].pos(), t[1].pos(), t[2].pos());
                if vmax(a, vmax(b, c)).lt(low).any() || vmin(a, vmin(b, c)).gt(high).any() { continue; }
                if touches(a, b, c, q, low.y, high.y, radius) { return true; }
            }
        }
        false
    }
    pub fn trace(&self, mesh: &Mesh, from: V3, to: V3) -> Option<V3> {
        // The triangle edge tolerance also applies to its enclosing bounds.
        const MARGIN: V3 = v3(0.0001, 0.0001, 0.0001);
        let (d, low, high) = (to - from, vmin(from, to) - MARGIN, vmax(from, to) + MARGIN);
        let mut best = f32::INFINITY;
        for part in &self.parts {
            if !part.bounds.overlaps(low, high) { continue; }
            for f in self.faces(&mesh.v, part, low, high) {
                let a = f[0].pos();
                let (u, v) = (f[1].pos() - a, f[2].pos() - a);
                let (p, s) = (cross(d, v), from - a);
                let det = dot(p, u);
                if det.abs() < 1.0e-10 { continue; }
                let x = dot(s, p) / det;
                if x < -0.00001 || x > 1.00001 { continue; }
                let q = cross(s, u);
                let y = dot(d, q) / det;
                if y < -0.00001 || x + y > 1.00001 { continue; }
                let t = dot(v, q) / det;
                if t >= 0. && t <= 1. && t < best { best = t; }
            }
        }
        if best > 1. { None } else { Some(from + d * best) }
    }
}
