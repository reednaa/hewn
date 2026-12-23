pub use crate::bed::*;

#[derive(Clone, Copy, Debug)]
struct Edge { a: V3, b: V3, site: i32 }
#[inline] fn orientation(a: V3, b: V3, c: V3) -> f32 { cross2(c.xz() - a.xz(), b.xz() - a.xz()) }
#[inline] fn contains(a: V3, b: V3, c: V3, p: V3) -> bool {
    orientation(a, b, p) >= 0. && orientation(b, c, p) >= 0. && orientation(c, a, p) >= 0.
}

/// Every triangle of a cap is retained by the bed and the contact solver.
/// For a remote untouched patch, share groups of interior vertices while
/// keeping the *actual* perimeter, including each irregular Voronoi corner.
/// A camera or an edit can select the full mesh without a seam or a skirt.
#[derive(Clone, Default, Debug)]
pub struct DistantGround { perimeter: Vec<Edge> }
impl DistantGround {
    fn panel(&mut self, out: &mut Mesh, bed: &Bed, x: i32, z: i32, side: i32) -> bool {
        let edges = &mut self.perimeter;
        edges.clear();
        for j in z..z + side { for i in x..x + side {
            if i > x + 1 && j > z + 1 && i < x + side - 2 && j < z + side - 2 { continue; }
            let site = Bed::index(i, j);
            let rims = bed.rims.of(&bed.cells[site as usize]);
            let mut a = match rims.last() { Some(r) => up(r.p, r.y), None => continue };
            for r in rims {
                let b = up(r.p, r.y);
                let (ox, oz) = (r.other % Bed::COLS, r.other / Bed::COLS);
                if r.other < 0 || ox < x || oz < z || ox >= x + side || oz >= z + side { edges.push(Edge { a, b, site }); }
                a = b;
            }
        } }
        if edges.len() < 3 { return false; }
        // Follow the perimeter using adjacent corners. Tiny differences
        // between two clipping orders stay below floating point tolerance.
        for k in 0..edges.len() {
            let end = edges[k].b.xz();
            let gap = |e: &Edge| distance_squared(e.a.xz(), end);
            let next = (k + 1) % edges.len();
            if next != 0 {
                let best = (next..edges.len()).min_by(|&i, &j| gap(&edges[i]).total_cmp(&gap(&edges[j]))).unwrap();
                edges.swap(next, best);
            }
            if gap(&edges[next]) > sq(0.000015) { return false; }
        }
        let p = Bed::corner(x + side / 2, z + side / 2);
        let center = bed.at(p);
        let mid = up(p, bed.sample(center, p));
        let middle = bed.slope(center);
        let shared = bed.cells[center as usize].albedo();
        let mut emit = |a: V3, b: V3, c: V3, site: i32| {
            let col = &bed.cells[site as usize];
            out.tri(a, b, c, mix_color(col.albedo(), shared, 0.49), EARTH | ((col.cover() as u32 + 1) << 8));
            // Each corner takes the slope of the cell it belongs to, as up close.
            let first = out.v.len() - 3;
            for v in &mut out.v[first..] { v.normal = Vertex::encode(if v.pos() == mid { middle } else { bed.slope(site) }); }
        };
        // A clipped cell may have a re-entrant edge. Clip its local ear
        // first so the remaining fan has no overlaps or reversed faces.
        let mut k = 0;
        while k < edges.len() {
            let n = edges.len();
            let next = (k + 1) % n;
            if orientation(mid, edges[k].a, edges[next].a) >= 0. { k += 1; continue; }
            let ear = [k, next].into_iter().find(|&i| {
                let (before, after) = ((i + n - 1) % n, (i + 1) % n);
                let (a, b, c) = (edges[before].a, edges[i].a, edges[after].a);
                orientation(a, b, c) >= 0. && !contains(a, b, c, mid)
                    && (0..n).all(|j| j == i || j == before || j == after || !contains(a, b, c, edges[j].a))
            });
            let Some(i) = ear else { return false };
            emit(edges[(i + n - 1) % n].a, edges[i].a, edges[(i + 1) % n].a, edges[i].site);
            edges.remove(i);
            if edges.len() < 3 { return false; }
            k = 0;
        }
        for (i, e) in edges.iter().enumerate() { emit(mid, e.a, edges[(i + 1) % edges.len()].a, e.site); }
        true
    }
    /// Append the reduced surface of an untouched patch. False leaves `out` as it was.
    pub fn patch(&mut self, out: &mut Mesh, bed: &Bed, index: i32) -> bool {
        if bed.patches[index as usize].revision != 1 || bed.style == BedStyle::Steps { return false; }
        const N: i32 = Bed::TILE / 2;
        let (x, z) = (index % Bed::ACROSS * Bed::TILE, index / Bed::ACROSS * Bed::TILE);
        let old = out.v.len();
        let done = [(0, 0), (N, 0), (0, N), (N, N)].into_iter().all(|(i, j)| self.panel(out, bed, x + i, z + j, N));
        if !done { out.v.truncate(old); }
        done
    }
}
