pub use crate::math::*;

/// Integer surface tag, combined with a wind weight by `wind`.
pub type Material = u32;
macro_rules! materials { ($($n:ident)*) => { materials!(@ 0u32; $($n)*); }; (@ $i:expr; $n:ident $($r:ident)*) => { #[allow(dead_code)] pub const $n: Material = $i; materials!(@ $i + 1; $($r)*); }; (@ $i:expr;) => {}; }
materials!(EARTH STONE TIMBER LEAF GRASS PETAL PLASTER METAL WATER SNOW LAMP HIGHLAND BLOOM FOLIAGE WHEEL FALLEN FALLS STEEL HANDLE LOOSE);

#[derive(Clone, Copy, Debug, PartialEq, Default)]
#[repr(C)]
pub struct Vertex { pub x: f32, pub y: f32, pub z: f32, pub albedo: u32, pub normal: u32, pub attrs: u32 }
const _: () = assert!(size_of::<Vertex>() == 24);
impl Vertex {
    #[inline(always)] pub fn new(p: V3, n: V3, c: C, mat: u32) -> Vertex {
        Vertex { x: p.x, y: p.y, z: p.z, albedo: c, normal: Self::encode(n), attrs: mat }
    }
    #[inline(always)] pub fn pack(n: f32) -> u32 { (127.5 + 127. * n) as u32 }
    #[inline(always)] pub fn encode(n: V3) -> u32 { Self::pack(n.x) | (Self::pack(n.y) << 8) | (Self::pack(n.z) << 16) }
}
#[inline] pub fn radial(angle: f32) -> V3 { v3(angle.cos(), 0., angle.sin()) }
#[inline] pub fn wind(m: Material, weight: f32) -> u32 { m | (((255. * saturate(weight)) as u32) << 8) }

#[derive(Clone, Default, Debug)]
pub struct Mesh { pub v: Vec<Vertex> }
impl Mesh {
    /// `tri` with an explicit normal.
    #[inline] pub fn tri_n(&mut self, a: V3, b: V3, c: V3, tint: C, m: u32, n: V3) {
        self.v.extend_from_slice(&[Vertex::new(a, n, tint, m), Vertex::new(b, n, tint, m), Vertex::new(c, n, tint, m)]);
    }
    #[inline] pub fn tri(&mut self, a: V3, b: V3, c: V3, tint: C, m: u32) { self.tri_n(a, b, c, tint, m, face(a, b, c)); }
    #[inline] pub fn quad(&mut self, a: V3, b: V3, c: V3, d: V3, tint: C, m: u32) {
        self.tri(a, b, c, tint, m);
        self.tri(a, c, d, tint, m);
    }
    #[allow(clippy::too_many_arguments)]
    #[inline] pub fn rod(&mut self, a: V3, b: V3, r1: f32, r2: f32, sides: i32, color: C, m: u32) { self.rod_at(a, b, r1, r2, sides, color, m, 0.); }
    /// `rod` with a starting angle.
    #[allow(clippy::too_many_arguments)]
    pub fn rod_at(&mut self, a: V3, b: V3, r1: f32, r2: f32, sides: i32, color: C, m: u32, angle: f32) {
        let axis = unit(b - a);
        let x = unit(cross(axis, if axis.y.abs() < 0.93 { Y } else { Z }));
        let z = cross(x, axis);
        let dir = |i: i32| { let t = angle + TAU * i as f32 / sides as f32; x * t.cos() + z * t.sin() };
        let mut l = dir(0);
        for i in 1..=sides {
            let r = dir(i);
            self.tri(a + r1 * l, b + r2 * l, a + r1 * r, color, m);
            if r2 > 0. {
                self.tri(a + r1 * r, b + r2 * l, b + r2 * r, color, m);
                self.tri(b, b + r2 * r, b + r2 * l, color, m);
            }
            l = r;
        }
    }
    /// A box from its centre and three half axes.
    pub fn cuboid(&mut self, center: V3, x: V3, y: V3, z: V3, color: C, m: u32) {
        for s in [-1f32, 1.] {
            let (a, b, c) = (x * s, y * s, z * s);
            self.quad(center + a - b - c, center + a + b - c, center + a + b + c, center + a - b + c, color, m);
            self.quad(center + b - c - a, center + b + c - a, center + b + c + a, center + b - c + a, color, m);
            self.quad(center + c - a - b, center + c + a - b, center + c + a + b, center + c - a + b, color, m);
        }
    }
    pub fn block(&mut self, center: V3, r: V3, tint: C, m: u32) { self.cuboid(center, X * r.x, Y * r.y, Z * r.z, tint, m); }
    #[allow(clippy::too_many_arguments)]
    pub fn stone(&mut self, base: V3, radius: V3, color: C, sides: i32, skew: f32, mat: u32, r: &mut RNG) {
        let (mut mid, mut cap, mut foot) = ([V3::ZERO; 16], [V3::ZERO; 16], [V3::ZERO; 16]);
        let n = sides as usize;
        let angle = r.f() * TAU;
        let shift = radial(r.f() * TAU) * skew;
        for i in 0..n {
            let v = radial(angle + (i as f32 + r.range(-0.19, 0.19)) * TAU / sides as f32) * r.range(0.85, 1.15);
            foot[i] = base + (v * r.range(0.72, 0.97) - Y * 0.91 - shift) * radius;
            mid[i] = base + (v + Y * r.range(-0.1, 0.46)) * radius;
            cap[i] = base + (v * r.range(0.42, 0.8) + Y * r.range(0.65, 0.98) + shift) * radius;
        }
        let peak = base + (Y + shift) * radius;
        for i in 0..n {
            let j = (i + 1) % n;
            let c = shade(color, r.range(0.94, 1.04));
            self.tri(peak, cap[j], cap[i], color, mat);
            self.quad(mid[i], cap[i], cap[j], mid[j], c, mat);
            self.quad(foot[i], mid[i], mid[j], foot[j], c, mat);
            self.tri(base - Y * radius.y, foot[i], foot[j], c, mat);
        }
    }
    /// A sparse outer layer of irregular leaves breaks the edges of a denser crown.
    pub fn sprig(&mut self, p: V3, dx: V3, dz: V3, n: V3, color: C, m: u32) {
        self.tri_n(p - dx, p + dz, p + dx, color, m, n);
        self.tri_n(p + dx, p - dz, p - dx, color, m, n);
    }
}
