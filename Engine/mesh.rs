pub use crate::math::*;
pub use crate::wood_grid::*;

/// Integer surface tag, combined with a wind weight by `wind`.
pub type Material = u32;
macro_rules! materials { ($($n:ident)*) => { materials!(@ 0u32; $($n)*); }; (@ $i:expr; $n:ident $($r:ident)*) => { pub const $n: Material = $i; materials!(@ $i + 1; $($r)*); }; (@ $i:expr;) => {}; }
materials!(EARTH STONE TIMBER LEAF GRASS PETAL PLASTER METAL WATER SNOW LAMP HIGHLAND BLOOM FOLIAGE WHEEL FALLEN FALLS STEEL HANDLE LOOSE CONTACT_LINE DAMAGE_LINE RELEASE_PATCH WOUND);
/// A worked surface with its own polish. `worked` packs how it looks.
pub const FINISH: Material = 25;
/// How a worked surface looks. `rough` runs from a mirror at 0 to chalk at 1,
/// `metal` from paint or clay at 0 to bare metal at 1. `heat` is the share of
/// 1500 K above 700 K, where things begin to glow.
#[inline] pub fn worked(rough: f32, metal: f32, heat: f32) -> u32 {
    let byte = |v: f32| (clamp(v, 0., 1.) * 255.).round() as u32;
    FINISH | byte(rough) << 8 | byte(metal) << 16 | byte(heat) << 24
}
/// Is anything in this mesh a worked surface?
pub fn has_finish(v: &[Vertex]) -> bool { v.iter().step_by(3).any(|v| v.attrs & 255 == FINISH) }

#[derive(Clone, Copy, Debug, PartialEq, Default)]
#[repr(C)]
pub struct Vertex { pub x: f32, pub y: f32, pub z: f32, pub albedo: u32, pub normal: u32, pub attrs: u32 }
const _: () = assert!(size_of::<Vertex>() == 24);
impl Vertex {
    #[inline(always)] pub fn new(p: V3, n: V3, c: C, mat: u32) -> Vertex {
        use core::arch::aarch64::*;
        // SAFETY: NEON is part of the target. The colour takes the unused
        // fourth lane, so that most of a vertex is written by one store.
        let [x, y, z, albedo]: [u32; 4] = unsafe { core::mem::transmute(vsetq_lane_u32(c, vreinterpretq_u32_f32(p.q()), 3)) };
        Vertex { x: f32::from_bits(x), y: f32::from_bits(y), z: f32::from_bits(z), albedo, normal: Self::encode(n), attrs: mat }
    }
    /// Name the moving part, from 1 to 255, that a worked surface belongs to.
    /// Its grain and tool marks then move with it. Zero stays in the world.
    #[inline] pub fn on_part(self, part: u8) -> Vertex { Vertex { albedo: self.albedo & 0xffffff | (part as u32) << 24, ..self } }
    #[inline(always)] pub fn pos(&self) -> V3 { v3(self.x, self.y, self.z) }
    #[inline(always)] pub fn set_pos(&mut self, p: V3) { self.x = p.x; self.y = p.y; self.z = p.z; }
    #[inline(always)] pub fn pack(n: f32) -> u32 { (127.5 + 127. * n) as u32 }
    #[inline(always)] pub fn encode(n: V3) -> u32 {
        use core::arch::aarch64::*;
        // SAFETY: NEON is part of the target. The narrowing keeps one byte per axis.
        unsafe {
            let q = vmovn_u32(vcvtq_u32_f32(vfmaq_n_f32(vdupq_n_f32(127.5), n.q(), 127.)));
            vget_lane_u32(vreinterpret_u32_u8(vmovn_u16(vcombine_u16(q, q))), 0) & 0xffffff
        }
    }
}
/// Raw bytes for archives, digests and Metal buffers.
pub fn vertex_bytes(v: &[Vertex]) -> &[u8] {
    // SAFETY: Vertex is repr(C), Copy and has no padding.
    unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, size_of_val(v)) }
}
#[inline] pub fn radial(angle: f32) -> V3 { v3(angle.cos(), 0., angle.sin()) }
#[inline] pub fn wind(m: Material, weight: f32) -> u32 { m | (((255. * saturate(weight)) as u32) << 8) }

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
#[repr(u32)]
pub enum TreeRole { #[default] Trunk, Root, Branch, Extension, Foliage }
impl TreeRole {
    pub fn from_index(i: u32) -> Option<TreeRole> {
        use TreeRole::*;
        [Trunk, Root, Branch, Extension, Foliage].get(i as usize).copied()
    }
}
/// For a harvestable tree, each original wood segment or attached spray
/// owns a contiguous run of vertices. Parent indices are local to this mesh.
/// The source interval and uid survive remapping into a detached section.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct TreeLimb {
    pub a: V3, pub b: V3,
    pub r0: f32, pub r1: f32,
    pub u0: f32, pub u1: f32, pub attach: f32,
    pub parent: i32,
    pub uid: u32, pub first: u32, pub count: u32, pub sides: u32, pub grams: u32,
    pub role: TreeRole,
    /// Zero for the original rod. On a cut limb, the side polygons
    /// precede both end faces. A set bit marks a two-triangle quad.
    pub faces: u32, pub quads: u32,
    /// A bitten limb is no longer a whole taper. Its measured solid
    /// volume and exposed cell faces travel with the surviving mesh.
    pub net_volume: f32,
    /// A cut through a thin plate can release less than a gram. Keep
    /// sub-gram mass on this exact range through every later operation.
    pub extra_mg: u32,
}
impl Default for TreeLimb {
    fn default() -> Self {
        TreeLimb { a: V3::ZERO, b: V3::ZERO, r0: 0., r1: 0., u0: 0., u1: 1., attach: 0., parent: -1, uid: 0, first: 0, count: 0,
            sides: 0, grams: 0, role: TreeRole::Trunk, faces: 0, quads: 0, net_volume: 0., extra_mg: 0 }
    }
}
impl TreeLimb {
    #[inline] pub fn milligrams(&self) -> i64 { self.grams as i64 * 1000 + self.extra_mg as i64 }
    #[inline] pub fn set_mass(&mut self, mg: i64) { self.grams = (mg / 1000) as u32; self.extra_mg = (mg % 1000) as u32; }
    #[inline] pub fn kilograms(&self) -> f32 { self.grams as f32 * 0.001 + self.extra_mg as f32 * 1.0e-6 }
}
/// Where a branch or a length of wood came off. Coordinates are those of the
/// stem the scar is in, as in `grain`, and times are ticks of the world.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Scar {
    pub limb: u32,
    pub p: V3,
    /// Out of the wood that stayed.
    pub axis: V3,
    pub radius: f32,
    /// Across the stem itself, rather than on its side.
    pub end: bool,
    /// Pulled apart rather than cut.
    pub torn: bool,
    /// Zero until the cut is committed.
    pub born: u64,
    /// When the wood lost its roots. Zero while it lives.
    pub died: u64,
}
impl Scar {
    pub const HOUR: u64 = 3600 * 120;
    /// One step of the packed birth time, 16 seconds.
    pub const STEP: u64 = 16 * 120;
    /// How far living bark has closed over the wound at time `now`.
    pub fn healed(&self, now: u64) -> f32 {
        let until = if self.died == 0 { now } else { self.died };
        let hours = until.saturating_sub(self.born) as f32 / Self::HOUR as f32;
        if self.born == 0 { 0. } else { saturate((hours - 0.75) / (2.5 + self.radius * 130.)) }
    }
    /// Size, kind and birth for the shader: 6 bits of radius, 2 of kind, 14 of
    /// birth and 1 for dead wood. The clock wraps after three days, so older
    /// wounds are drawn as two and a half days old.
    pub fn word(&self, now: u64) -> u32 {
        let size = clamp(((self.radius / 0.002).max(1.).log2() * 8.).round() as i32, 0, 63) as u32;
        let born = if self.born == 0 { now } else { self.born.max(now.saturating_sub(60 * Self::HOUR)) };
        size | (self.end as u32) << 6 | (self.torn as u32) << 7 | ((born / Self::STEP) as u32 & 16383) << 8 | ((self.died != 0) as u32) << 22
    }
}
#[derive(Clone, Default, Debug)]
pub struct Mesh {
    pub v: Vec<Vertex>, pub tree_id: u64, pub limbs: Vec<TreeLimb>, pub grids: Vec<WoodGrid>, pub scars: Vec<Scar>,
    /// How far rot has gone in this piece of wood, from 0 for sound to 255.
    pub decay: u8,
}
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
        // Share the closing edge exactly. sin(2*pi) can round to a
        // different vertex after translation, leaving a slit at a cut.
        let first = dir(0);
        let mut l = first;
        for i in 1..=sides {
            let r = if i == sides { first } else { dir(i) };
            self.tri(a + r1 * l, b + r2 * l, a + r1 * r, color, m);
            if r2 > 0. {
                self.tri(a + r1 * r, b + r2 * l, b + r2 * r, color, m);
                self.tri(b, b + r2 * r, b + r2 * l, color, m);
            }
            l = r;
        }
    }
    /// `box` in C++, a reserved word here.
    pub fn cuboid(&mut self, center: V3, x: V3, y: V3, z: V3, color: C, m: u32) {
        for s in [-1f32, 1.] {
            let (a, b, c) = (x * s, y * s, z * s);
            self.quad(center + a - b - c, center + a + b - c, center + a + b + c, center + a - b + c, color, m);
            self.quad(center + b - c - a, center + b + c - a, center + b + c + a, center + b - c + a, color, m);
            self.quad(center + c - a - b, center + c + a - b, center + c + a + b, center + c - a + b, color, m);
        }
    }
    pub fn block(&mut self, center: V3, r: V3, tint: C, m: u32) { self.cuboid(center, X * r.x, Y * r.y, Z * r.z, tint, m); }
    pub fn stone(&mut self, r: &mut RNG, base: V3, radius: V3, color: C) { self.stone_as(r, base, radius, color, 7, 0.12, STONE); }
    #[allow(clippy::too_many_arguments)]
    pub fn stone_as(&mut self, r: &mut RNG, base: V3, radius: V3, color: C, sides: i32, skew: f32, mat: u32) {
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
