//! The product of a planar site set and a line of sites is a 3D Voronoi
//! diagram. It supplies timber footprints and archived mineral prisms.
//! The hash varies the stagger between rows. Binary fractions make common
//! corners identical even if built from the opposite side of a tile.
use crate::math::*;

/// A convex patch which can be clipped in place.
pub trait Patch: Clone {
    fn points(&self) -> &[V3];
    fn clear(&mut self);
    fn push(&mut self, p: V3);
    /// Keep the part with `dot(n, p) <= land`.
    fn trim(&mut self, n: V3, land: f32);
}

#[inline(always)] pub fn stagger(row: i32) -> f32 {
    let d = (7 + (hash32(row as u32 ^ 0x33494df) % 9) as i32) as f32 * (1. / 64.);
    if row & 1 != 0 { d } else { -d }
}
#[inline(always)] pub fn step_x(row: i32, axis: i32, sign: i32) -> i32 {
    match axis { 0 => sign, 3 => if row & 1 != 0 { 1 } else { -1 }, _ => 0 }
}
#[inline(always)] pub fn step_z(axis: i32, sign: i32) -> i32 { if axis >= 2 { sign } else { 0 } }
#[inline(always)] pub fn site(base: V3) -> V3 { base + v3(0.5 + stagger(base.z as i32), 0.5, 0.5) }
#[inline(always)] pub fn adjacent(base: V3, axis: i32, sign: i32) -> V3 {
    base + v3(step_x(base.z as i32, axis, sign) as f32, if axis == 1 { sign } else { 0 } as f32, step_z(axis, sign) as f32)
}
/// Each row has unit horizontal spacing. The nearest site in a row is
/// analytic and a row two or more steps away can never be closer.
#[inline] pub fn address(p: V3) -> V3 {
    let k = p.z.floor() as i32;
    let vertical = |j: i32| sq(p.z - (j as f32 + 0.5));
    let row = |j, dz2| {
        let x = p.x - stagger(j);
        let i = x.floor() as i32;
        (i, dz2 + sq(x - (i as f32 + 0.5)))
    };
    // Most points are closer to their own site than to either adjacent
    // row, even before applying the stagger. The earlier row wins ties.
    let (mut best_x, mut best) = row(k, vertical(k));
    if !best.is_finite() { return v3(0., p.y.floor(), 0.); }
    let mut best_z = k;
    let above = vertical(k - 1);
    if above <= best {
        let (x, d) = row(k - 1, above);
        if d <= best { (best_x, best_z, best) = (x, k - 1, d); }
    }
    let below = vertical(k + 1);
    if below < best {
        let (x, d) = row(k + 1, below);
        if d < best { (best_x, best_z) = (x, k + 1); }
    }
    v3(best_x as f32, p.y.floor(), best_z as f32)
}

/// Each transverse polygon has six edges. The next row offers two
/// neighbours. Their bisectors meet at the displaced corner between them.
/// All offsets below are relative to the integer address, in pitch units.
#[derive(Clone, Copy, Debug)]
pub struct Footprint {
    /// Clockwise in XZ, upward in 3D.
    pub rim: [V2; 6],
    pub center: V2,
    pub side: i32,
}
impl Footprint {
    #[inline] pub fn new(k: i32) -> Footprint {
        let d = stagger(k);
        let side = if d > 0. { 1 } else { -1 };
        let center = v2(0.5 + d, 0.5);
        let mut rim = [V2::ZERO; 6];
        for s in [-1, 1] {
            let delta = d - stagger(k + s);
            let h = 0.5 * delta.abs() * (1. - delta.abs());
            let z = if s > 0 { 1. - h } else { h };
            rim[if s > 0 { 1 } else { 0 }] = v2(d, z);
            rim[if s > 0 { 3 } else { 4 }] = v2(1. + d, z);
            rim[if s > 0 { 2 } else { 5 }] = v2(center.x + side as f32 * 0.5 - delta, if s > 0 { 1. + h } else { -h });
        }
        Footprint { rim, center, side }
    }
    #[inline(always)] pub fn edge(&self, axis: i32, sign: i32) -> usize {
        if axis == 0 { return if sign < 0 { 0 } else { 3 }; }
        let left = (self.side > 0) == (axis == 2);
        if sign > 0 { if left { 1 } else { 2 } } else if left { 5 } else { 4 }
    }
    /// The cross section has unit area. For a varying stagger its first
    /// moment can differ slightly from the site itself.
    pub fn centroid(&self) -> V2 {
        let mut sum = V2::ZERO;
        for i in 0..6 {
            let (a, b) = (self.rim[i], self.rim[(i + 1) % 6]);
            sum += (a + b) * (a.y * b.x - a.x * b.y);
        }
        sum / 6.
    }
    #[inline] pub fn panel<P: Patch>(&self, out: &mut P, mut base: V3, axis: i32, sign: i32) {
        if axis == 1 {
            if sign > 0 { base.y += 1.; }
            for j in 0..6 { out.push(base + up(self.rim[if sign > 0 { j } else { 5 - j }], 0.)); }
        } else {
            let i = self.edge(axis, sign);
            let (a, b) = (base + up(self.rim[i], 0.), base + up(self.rim[(i + 1) % 6], 0.));
            out.push(a); out.push(b); out.push(b + Y); out.push(a + Y);
        }
    }
    #[inline] pub fn clip<P: Patch>(&self, p: &mut P, base: V3) {
        for k in 0..6 {
            if p.points().len() < 3 { break; }
            let (a, b) = (self.rim[k], self.rim[(k + 1) % 6]);
            let d = b - a;
            let n = v3(-d.y, 0., d.x);
            p.trim(n, dot(n, base + up(a, 0.)));
        }
    }
}

#[inline] pub fn normal(base: V3, axis: i32, sign: i32) -> V3 { unit(site(adjacent(base, axis, sign)) - site(base)) }
/// Signed perpendicular clearance to the most violated bisector.
#[inline] pub fn outside(base: V3, q: V3) -> f32 {
    let d = q - site(base);
    let mut worst = d.y.abs() - 0.5;
    for axis in [0, 2, 3] {
        for sign in [-1, 1] {
            let v = site(adjacent(base, axis, sign)) - site(base);
            worst = max(worst, dot(d - v * 0.5, unit(v)));
        }
    }
    worst
}
pub const MARGIN: V3 = v3(0.235, 0., 0.126);

/// Partition a convex patch lying inside one Cartesian search bin by actual
/// bisector faces. A patch on a pre-existing fracture belongs to the material
/// behind its winding. This makes subsequent cuts preserve the original skin.
pub fn partition<P: Patch>(p: &P, x: i32, y: i32, z: i32, outward: V3, mut visit: impl FnMut(i32, i32, i32, &P)) {
    let mut lo = p.points()[0];
    let mut hi = lo;
    for &q in &p.points()[1..] { lo = vmin(lo, q); hi = vmax(hi, q); }
    for k in z - 1..=z + 1 {
        if hi.z < k as f32 - MARGIN.z || lo.z > (k + 1) as f32 + MARGIN.z { continue; }
        let f = Footprint::new(k);
        let shift = f.rim[0].x;
        let left = x - (shift > 0.) as i32;
        for i in left..=left + 1 {
            if hi.x < i as f32 + shift - 0.001 || lo.x > (i + 1) as f32 + shift + 0.001 { continue; }
            let base = v3(i as f32, y as f32, k as f32);
            let mut q = p.clone();
            for e in 0..6 {
                if q.points().len() < 3 { break; }
                let (a, b) = (f.rim[e], f.rim[(e + 1) % 6]);
                let d = b - a;
                let (n, anchor) = (v3(-d.y, 0., d.x), base + up(a, 0.));
                let land = dot(n, anchor);
                let (mut low, mut high) = (f32::INFINITY, f32::NEG_INFINITY);
                for &v in q.points() {
                    let delta = dot(v - anchor, n);
                    low = min(low, delta);
                    high = max(high, delta);
                }
                // Reconstruct the side of a previous face after converting
                // through a world transform and packed float coordinates.
                let eps = 0.00058 * length(n);
                if low >= -eps && high <= eps {
                    if dot(outward, n) < 0. { q.clear(); }
                } else if high > 0. { q.trim(n, land); }
            }
            if q.points().len() >= 3 { visit(i, y, k, &q); }
        }
    }
}
