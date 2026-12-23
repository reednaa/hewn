//! Three-dimensional Voronoi cells at any scale.
use crate::math::*;
use crate::voronoi::Patch;

/// A jittered 3D Voronoi diagram. One site per unit box, with reciprocal
/// links to the six face, twelve edge and eight corner neighbours. A link
/// exists only where the sites share a positive area of bisector.
#[derive(Clone, Copy, Debug, Default)]
pub struct Lattice {
    pub seed: u32,
    /// Integer address of a cropped grid in the parent.
    pub origin: V3,
}
impl Lattice {
    pub const AXES: usize = 13;
    pub const STEPS: [V3; Self::AXES] = [
        X, Y, Z, v3(1., 1., 0.), v3(1., -1., 0.), v3(1., 0., 1.), v3(1., 0., -1.), v3(0., 1., 1.), v3(0., 1., -1.),
        v3(1., 1., 1.), v3(1., 1., -1.), v3(1., -1., 1.), v3(1., -1., -1.),
    ];
    pub const fn new(seed: u32) -> Lattice { Lattice { seed, origin: V3::ZERO } }
    #[inline] pub fn key(&self, base: V3, salt: u32) -> u32 {
        let base = base + self.origin;
        hash32((base.x as i32 as u32).wrapping_mul(0x9e3779b9) ^ (base.y as i32 as u32).wrapping_mul(0x52dce729)
            ^ (base.z as i32 as u32).wrapping_mul(0x85ebca6b) ^ salt)
    }
    #[inline] pub fn site(&self, base: V3) -> V3 {
        let h = self.key(base, self.seed);
        // With displacement <= .12, even the worst site in the next
        // box beats a site two boxes away. At an axial distance .88
        // its squared advantage is .52, versus <= .48 across both
        // transverse axes (compare with the nearest transverse box).
        base + 0.5 + (v3((h & 1023) as f32, ((h >> 10) & 1023) as f32, ((h >> 20) & 1023) as f32) - 511.5) * (0.12f32 / 512.)
    }
    pub fn address(&self, p: V3) -> V3 {
        let base = v3(p.x.floor(), p.y.floor(), p.z.floor());
        let mut best = base;
        let mut distance = distance_squared(self.site(base), p);
        for step in Self::STEPS {
            for sign in [-1f32, 1.] {
                let q = base + step * sign;
                let d = distance_squared(self.site(q), p);
                if d < distance { distance = d; best = q; }
            }
        }
        best
    }
}
/// Work relative to the site to keep the clipping tolerances
/// independent of distance from the origin on kilometre-scale grids.
#[derive(Clone, Copy, Debug)]
pub struct Cell { pub center: V3, pub d: [V3; 2 * Lattice::AXES] }
impl Cell {
    pub fn new(grid: &Lattice, base: V3) -> Cell {
        let center = grid.site(base);
        let mut d = [V3::ZERO; 2 * Lattice::AXES];
        for (pair, step) in d.chunks_exact_mut(2).zip(Lattice::STEPS) {
            pair[0] = grid.site(base + step * -1.) - center;
            pair[1] = grid.site(base + step * 1.) - center;
        }
        Cell { center, d }
    }
    pub fn outside(&self, p: V3) -> f32 {
        self.d.iter().fold(f32::NEG_INFINITY, |gap, &v| max(gap, dot(p - self.center - v * 0.5, unit(v))))
    }
    /// Clip by every bisector except number `skip`.
    #[inline] pub fn clip<P: Patch>(&self, polygon: &mut P, skip: Option<usize>) {
        for (i, &d) in self.d.iter().enumerate() {
            if polygon.points().len() < 3 { return; }
            let land = 0.5 * length_squared(d);
            if Some(i) != skip && polygon.points().iter().any(|&p| dot(d, p) > land) { polygon.trim(d, land); }
        }
    }
    fn shift<P: Patch>(polygon: &mut P, by: V3) {
        let source = polygon.clone();
        polygon.clear();
        for &p in source.points() { polygon.push(p + by); }
    }
    #[inline] pub fn exterior<P: Patch>(&self, polygon: &mut P) {
        Self::shift(polygon, -self.center);
        self.clip(polygon, None);
        Self::shift(polygon, self.center);
    }
    /// Always emitted by the lower site, including for the other
    /// side of a bond. The same corners serve both fracture faces.
    /// Returns the in-plane axes.
    #[inline] pub fn panel<P: Patch>(&self, p: &mut P, axis: usize) -> (V3, V3) {
        let i = axis * 2 + 1;
        let (n, o) = (unit(self.d[i]), self.d[i] * 0.5);
        let u = unit(cross(if n.y.abs() < 0.9 { Y } else { X }, n));
        let v = cross(n, u);
        p.push(o - 2. * u - 2. * v);
        p.push(o + 2. * u - 2. * v);
        p.push(o + 2. * u + 2. * v);
        p.push(o - 2. * u + 2. * v);
        self.clip(p, Some(i));
        Self::shift(p, self.center);
        (u, v)
    }
}
