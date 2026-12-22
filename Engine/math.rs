//! Vector and scalar foundation, on NEON.
//!
//! Products are fused with the sum that follows, as clang does for C++ on
//! this target. Results are deterministic for a given build.
use core::arch::aarch64::*;
use core::ops::*;

pub type C = u32;

#[derive(Clone, Copy, Default, Debug)]
#[repr(C, align(8))]
pub struct V2 { pub x: f32, pub y: f32 }
/// Sixteen bytes, like `simd_float3`. The last lane is padding.
#[derive(Clone, Copy, Default)]
#[repr(C, align(16))]
pub struct V3 { pub x: f32, pub y: f32, pub z: f32, pad: f32 }
#[derive(Clone, Copy, Default, Debug)]
#[repr(C, align(16))]
pub struct V4 { pub x: f32, pub y: f32, pub z: f32, pub w: f32 }

#[inline(always)] pub const fn v2(x: f32, y: f32) -> V2 { V2 { x, y } }
#[inline(always)] pub const fn v3(x: f32, y: f32, z: f32) -> V3 { V3 { x, y, z, pad: 0. } }
#[inline(always)] pub const fn v4(x: f32, y: f32, z: f32, w: f32) -> V4 { V4 { x, y, z, w } }

impl core::fmt::Debug for V3 {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "({}, {}, {})", self.x, self.y, self.z)
    }
}

/// Lane results of a comparison, the counterpart of `simd_int3`.
#[derive(Clone, Copy, Debug)]
pub struct B2(pub bool, pub bool);
#[derive(Clone, Copy, Debug)]
pub struct B3(uint32x4_t);
impl B2 {
    #[inline(always)] pub fn any(self) -> bool { self.0 | self.1 }
    #[inline(always)] pub fn all(self) -> bool { self.0 & self.1 }
}
impl B3 {
    #[inline(always)] pub fn any(self) -> bool {
        unsafe { vmaxvq_u32(vsetq_lane_u32::<3>(0, self.0)) != 0 }
    }
    #[inline(always)] pub fn all(self) -> bool {
        unsafe { vminvq_u32(vsetq_lane_u32::<3>(!0, self.0)) != 0 }
    }
    #[inline(always)] pub fn lane(self, i: usize) -> bool {
        let a: [u32; 4] = unsafe { core::mem::transmute(self.0) };
        a[i] != 0
    }
    /// `simd_select(no, yes, mask)`.
    #[inline(always)] pub fn select(self, yes: V3, no: V3) -> V3 {
        unsafe { V3::of(vbslq_f32(self.0, yes.q(), no.q())) }
    }
    #[inline(always)] pub fn and(self, b: B3) -> B3 { unsafe { B3(vandq_u32(self.0, b.0)) } }
    #[inline(always)] pub fn or(self, b: B3) -> B3 { unsafe { B3(vorrq_u32(self.0, b.0)) } }
}

impl V2 {
    pub const ZERO: V2 = v2(0., 0.);
    #[inline(always)] fn q(self) -> float32x2_t { unsafe { core::mem::transmute(self) } }
    #[inline(always)] fn of(q: float32x2_t) -> V2 { unsafe { core::mem::transmute(q) } }
    #[inline(always)] pub const fn splat(f: f32) -> V2 { v2(f, f) }
    #[inline(always)] pub fn lt(self, b: impl Into<V2>) -> B2 { let b = b.into(); B2(self.x < b.x, self.y < b.y) }
    #[inline(always)] pub fn le(self, b: impl Into<V2>) -> B2 { let b = b.into(); B2(self.x <= b.x, self.y <= b.y) }
    #[inline(always)] pub fn gt(self, b: impl Into<V2>) -> B2 { let b = b.into(); B2(self.x > b.x, self.y > b.y) }
    #[inline(always)] pub fn ge(self, b: impl Into<V2>) -> B2 { let b = b.into(); B2(self.x >= b.x, self.y >= b.y) }
    #[inline(always)] pub fn dot(self, b: V2) -> f32 { dot(self, b) }
    #[inline(always)] pub fn len(self) -> f32 { length(self) }
}
impl V3 {
    pub const ZERO: V3 = v3(0., 0., 0.);
    #[inline(always)] pub fn q(self) -> float32x4_t { unsafe { core::mem::transmute(self) } }
    #[inline(always)] pub fn of(q: float32x4_t) -> V3 { unsafe { core::mem::transmute(q) } }
    #[inline(always)] pub const fn splat(f: f32) -> V3 { V3 { x: f, y: f, z: f, pad: f } }
    #[inline(always)] pub const fn xz(self) -> V2 { v2(self.x, self.z) }
    #[inline(always)] pub const fn xy(self) -> V2 { v2(self.x, self.y) }
    #[inline(always)] pub const fn yz(self) -> V2 { v2(self.y, self.z) }
    #[inline(always)] pub fn set_xz(&mut self, p: V2) { self.x = p.x; self.z = p.y; }
    #[inline(always)] pub const fn array(self) -> [f32; 3] { [self.x, self.y, self.z] }
    #[inline(always)] pub fn lt(self, b: impl Into<V3>) -> B3 { unsafe { B3(vcltq_f32(self.q(), b.into().q())) } }
    #[inline(always)] pub fn le(self, b: impl Into<V3>) -> B3 { unsafe { B3(vcleq_f32(self.q(), b.into().q())) } }
    #[inline(always)] pub fn gt(self, b: impl Into<V3>) -> B3 { unsafe { B3(vcgtq_f32(self.q(), b.into().q())) } }
    #[inline(always)] pub fn ge(self, b: impl Into<V3>) -> B3 { unsafe { B3(vcgeq_f32(self.q(), b.into().q())) } }
    #[inline(always)] pub fn dot(self, b: V3) -> f32 { dot(self, b) }
    #[inline(always)] pub fn len(self) -> f32 { length(self) }
}
impl V4 {
    pub const ZERO: V4 = v4(0., 0., 0., 0.);
    #[inline(always)] pub fn q(self) -> float32x4_t { unsafe { core::mem::transmute(self) } }
    #[inline(always)] pub fn of(q: float32x4_t) -> V4 { unsafe { core::mem::transmute(q) } }
    #[inline(always)] pub const fn splat(f: f32) -> V4 { v4(f, f, f, f) }
    #[inline(always)] pub const fn xyz(self) -> V3 { v3(self.x, self.y, self.z) }
    #[inline(always)] pub const fn xy(self) -> V2 { v2(self.x, self.y) }
    #[inline(always)] pub const fn zw(self) -> V2 { v2(self.z, self.w) }
}
// A scalar broadcasts, as in the clang vector extensions.
impl From<f32> for V2 { #[inline(always)] fn from(f: f32) -> V2 { V2::splat(f) } }
impl From<f32> for V3 { #[inline(always)] fn from(f: f32) -> V3 { V3::splat(f) } }
impl From<f32> for V4 { #[inline(always)] fn from(f: f32) -> V4 { V4::splat(f) } }

/// `simd_equal`, including -0 == 0 and NaN != NaN.
impl PartialEq for V2 { #[inline(always)] fn eq(&self, b: &V2) -> bool { self.x == b.x && self.y == b.y } }
impl PartialEq for V3 { #[inline(always)] fn eq(&self, b: &V3) -> bool { self.x == b.x && self.y == b.y && self.z == b.z } }
impl PartialEq for V4 {
    #[inline(always)] fn eq(&self, b: &V4) -> bool { self.x == b.x && self.y == b.y && self.z == b.z && self.w == b.w }
}

macro_rules! lanes {
    ($t:ident, $n:expr, $dup:ident, $neg:ident; $($tr:ident $f:ident $tra:ident $fa:ident $op:ident),*) => {
        impl Neg for $t { type Output = $t; #[inline(always)] fn neg(self) -> $t { unsafe { $t::of($neg(self.q())) } } }
        impl Index<usize> for $t {
            type Output = f32;
            #[inline(always)] fn index(&self, i: usize) -> &f32 {
                assert!(i < $n);
                unsafe { &*(self as *const $t as *const f32).add(i) }
            }
        }
        impl IndexMut<usize> for $t {
            #[inline(always)] fn index_mut(&mut self, i: usize) -> &mut f32 {
                assert!(i < $n);
                unsafe { &mut *(self as *mut $t as *mut f32).add(i) }
            }
        }
        $(
        impl $tr for $t { type Output = $t; #[inline(always)] fn $f(self, b: $t) -> $t { unsafe { $t::of($op(self.q(), b.q())) } } }
        impl $tr<f32> for $t { type Output = $t; #[inline(always)] fn $f(self, b: f32) -> $t { unsafe { $t::of($op(self.q(), $dup(b))) } } }
        impl $tr<$t> for f32 { type Output = $t; #[inline(always)] fn $f(self, b: $t) -> $t { unsafe { $t::of($op($dup(self), b.q())) } } }
        impl $tra for $t { #[inline(always)] fn $fa(&mut self, b: $t) { *self = $tr::$f(*self, b); } }
        impl $tra<f32> for $t { #[inline(always)] fn $fa(&mut self, b: f32) { *self = $tr::$f(*self, b); } }
        )*
    };
}
lanes!(V2, 2, vdup_n_f32, vneg_f32; Add add AddAssign add_assign vadd_f32, Sub sub SubAssign sub_assign vsub_f32, Mul mul MulAssign mul_assign vmul_f32, Div div DivAssign div_assign vdiv_f32);
lanes!(V3, 3, vdupq_n_f32, vnegq_f32; Add add AddAssign add_assign vaddq_f32, Sub sub SubAssign sub_assign vsubq_f32, Mul mul MulAssign mul_assign vmulq_f32, Div div DivAssign div_assign vdivq_f32);
lanes!(V4, 4, vdupq_n_f32, vnegq_f32; Add add AddAssign add_assign vaddq_f32, Sub sub SubAssign sub_assign vsubq_f32, Mul mul MulAssign mul_assign vmulq_f32, Div div DivAssign div_assign vdivq_f32);

/// Shared by the overload sets `simd_dot`, `simd_length`, `simd_min` and so on.
pub trait Vector: Copy + Add<Output = Self> + Sub<Output = Self> + Mul<Output = Self> + Mul<f32, Output = Self> {
    fn vdot(self, b: Self) -> f32;
    /// `self + b * f` with one rounding.
    fn madd(self, b: Self, f: f32) -> Self;
    fn vmin(self, b: Self) -> Self;
    fn vmax(self, b: Self) -> Self;
    fn vabs(self) -> Self;
}
impl Vector for V2 {
    #[inline(always)] fn vdot(self, b: V2) -> f32 { self.y.mul_add(b.y, self.x * b.x) }
    #[inline(always)] fn madd(self, b: V2, f: f32) -> V2 { unsafe { V2::of(vfma_n_f32(self.q(), b.q(), f)) } }
    #[inline(always)] fn vmin(self, b: V2) -> V2 { unsafe { V2::of(vminnm_f32(self.q(), b.q())) } }
    #[inline(always)] fn vmax(self, b: V2) -> V2 { unsafe { V2::of(vmaxnm_f32(self.q(), b.q())) } }
    #[inline(always)] fn vabs(self) -> V2 { unsafe { V2::of(vabs_f32(self.q())) } }
}
impl Vector for V3 {
    #[inline(always)] fn vdot(self, b: V3) -> f32 { self.z.mul_add(b.z, self.y.mul_add(b.y, self.x * b.x)) }
    #[inline(always)] fn madd(self, b: V3, f: f32) -> V3 { unsafe { V3::of(vfmaq_n_f32(self.q(), b.q(), f)) } }
    #[inline(always)] fn vmin(self, b: V3) -> V3 { unsafe { V3::of(vminnmq_f32(self.q(), b.q())) } }
    #[inline(always)] fn vmax(self, b: V3) -> V3 { unsafe { V3::of(vmaxnmq_f32(self.q(), b.q())) } }
    #[inline(always)] fn vabs(self) -> V3 { unsafe { V3::of(vabsq_f32(self.q())) } }
}
impl Vector for V4 {
    #[inline(always)] fn vdot(self, b: V4) -> f32 { unsafe { vaddvq_f32(vmulq_f32(self.q(), b.q())) } }
    #[inline(always)] fn madd(self, b: V4, f: f32) -> V4 { unsafe { V4::of(vfmaq_n_f32(self.q(), b.q(), f)) } }
    #[inline(always)] fn vmin(self, b: V4) -> V4 { unsafe { V4::of(vminnmq_f32(self.q(), b.q())) } }
    #[inline(always)] fn vmax(self, b: V4) -> V4 { unsafe { V4::of(vmaxnmq_f32(self.q(), b.q())) } }
    #[inline(always)] fn vabs(self) -> V4 { unsafe { V4::of(vabsq_f32(self.q())) } }
}
#[inline(always)] pub fn dot<T: Vector>(a: T, b: T) -> f32 { a.vdot(b) }
#[inline(always)] pub fn length_squared<T: Vector>(a: T) -> f32 { dot(a, a) }
#[inline(always)] pub fn length<T: Vector>(a: T) -> f32 { length_squared(a).sqrt() }
#[inline(always)] pub fn distance<T: Vector>(a: T, b: T) -> f32 { length(a - b) }
#[inline(always)] pub fn distance_squared<T: Vector>(a: T, b: T) -> f32 { length_squared(a - b) }
/// `simd_normalize`. Unlike `unit` it does not protect against zero length.
#[inline(always)] pub fn normalize<T: Vector>(a: T) -> T { a * rsqrt(length_squared(a)) }
#[inline(always)] pub fn vmin<T: Vector>(a: T, b: T) -> T { a.vmin(b) }
#[inline(always)] pub fn vmax<T: Vector>(a: T, b: T) -> T { a.vmax(b) }
#[inline(always)] pub fn vabs<T: Vector>(a: T) -> T { a.vabs() }
#[inline(always)] pub fn vclamp<T: Vector>(a: T, lo: T, hi: T) -> T { a.vmax(lo).vmin(hi) }
#[inline(always)] pub fn reduce_min(v: V3) -> f32 { v.x.min(v.z).min(v.y) }
#[inline(always)] pub fn reduce_max(v: V3) -> f32 { v.x.max(v.z).max(v.y) }
/// The refined NEON estimate used by `simd_rsqrt`. It is not 1/sqrt(x).
#[inline(always)] pub fn rsqrt(x: f32) -> f32 {
    unsafe {
        let x = vdup_n_f32(x);
        let mut r = vrsqrte_f32(x);
        r = vmul_f32(r, vrsqrts_f32(x, vmul_f32(r, r)));
        r = vmul_f32(r, vrsqrts_f32(x, vmul_f32(r, r)));
        vget_lane_f32::<0>(r)
    }
}

pub const PI: f32 = 3.14159265359;
pub const TAU: f32 = 2. * PI;
pub const X: V3 = v3(1., 0., 0.);
pub const Y: V3 = v3(0., 1., 0.);
pub const Z: V3 = v3(0., 0., 1.);

/// `std::min` and `std::max`: the first argument wins ties and unordered pairs.
/// `f32::min` differs for NaN and signed zero, so keep these where C++ had them.
#[inline(always)] pub fn min<T: PartialOrd>(a: T, b: T) -> T { if b < a { b } else { a } }
#[inline(always)] pub fn max<T: PartialOrd>(a: T, b: T) -> T { if a < b { b } else { a } }
/// `std::clamp`. Never panics.
#[inline(always)] pub fn clamp<T: PartialOrd>(v: T, lo: T, hi: T) -> T { if v < lo { lo } else if hi < v { hi } else { v } }

#[inline(always)] pub fn saturate(x: f32) -> f32 { clamp(x, 0., 1.) }
#[inline(always)] pub fn sq(x: f32) -> f32 { x * x }
pub trait Blend { fn blend(self, b: Self, f: f32) -> Self; }
impl Blend for f32 { #[inline(always)] fn blend(self, b: f32, f: f32) -> f32 { (b - self).mul_add(f, self) } }
impl<T: Vector> Blend for T { #[inline(always)] fn blend(self, b: T, f: f32) -> T { self.madd(b - self, f) } }
#[inline(always)] pub fn blend<T: Blend>(a: T, b: T, f: f32) -> T { a.blend(b, f) }
#[inline(always)] pub fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let x = saturate((x - a) / (b - a));
    x * x * (3. - 2. * x)
}
#[inline] pub fn gauss(x: f32, z: f32, sx: f32, sz: f32) -> f32 { (-sq(x / sx) - sq(z / sz)).exp() }
#[inline(always)] pub fn up(xz: V2, h: f32) -> V3 { v3(xz.x, h, xz.y) }
#[inline(always)] pub fn unit(v: V3) -> V3 { v * rsqrt(max(1e-17, length_squared(v))) }
#[inline(always)] pub fn cross(a: V3, b: V3) -> V3 {
    // (a*b.yzx - a.yzx*b).yzx
    unsafe {
        let yzx = |q: float32x4_t| vsetq_lane_f32::<2>(vgetq_lane_f32::<0>(q), vextq_f32::<1>(q, q));
        let (a, b) = (a.q(), b.q());
        V3::of(yzx(vfmsq_f32(vmulq_f32(a, yzx(b)), yzx(a), b)))
    }
}
#[inline(always)] pub fn face(a: V3, b: V3, c: V3) -> V3 { unit(cross(b - a, c - a)) }
#[inline(always)] pub fn rgb(c: C) -> V3 { v3(((c >> 16) & 255) as f32, ((c >> 8) & 255) as f32, (c & 255) as f32) }
#[inline(always)] pub fn hex(v: V3) -> C {
    let v = vclamp(v + 0.5, V3::ZERO, V3::splat(255.));
    ((v.x as C) << 16) | ((v.y as C) << 8) | v.z as C
}
#[inline] pub fn mix_color(a: C, b: C, f: f32) -> C { hex(blend(rgb(a), rgb(b), saturate(f))) }
#[inline] pub fn shade(c: C, k: f32) -> C { hex(rgb(c) * k) }
#[inline(always)] pub const fn hash32(mut x: u32) -> u32 {
    x ^= x >> 16; x = x.wrapping_mul(0x7feb352d);
    x ^= x >> 15; x = x.wrapping_mul(0x846ca68b);
    x ^ (x >> 16)
}
#[inline(always)] pub fn random2(x: i32, z: i32, seed: u32) -> f32 {
    let h = (x as u32).wrapping_mul(0x9e3779b9).wrapping_add((z as u32).wrapping_mul(0x52dce729)).wrapping_add(seed);
    (hash32(h) >> 8) as f32 * (1. / 16777216.)
}
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct RNG { pub seed: u32 }
impl RNG {
    #[inline(always)] pub const fn new(seed: u32) -> RNG { RNG { seed } }
    #[inline(always)] pub fn f(&mut self) -> f32 {
        self.seed = self.seed.wrapping_add(0x9e3779b9);
        (hash32(self.seed) >> 8) as f32 * (1. / 16777216.)
    }
    #[inline(always)] pub fn skip(&mut self, draws: u32) { self.seed = self.seed.wrapping_add(0x9e3779b9u32.wrapping_mul(draws)); }
    #[inline(always)] pub fn range(&mut self, a: f32, b: f32) -> f32 { blend(a, b, self.f()) }
    #[inline(always)] pub fn pick(&mut self, n: i32) -> i32 { (self.f() * n as f32) as i32 }
    #[inline(always)] pub fn chance(&mut self, p: f32) -> bool { self.f() < p }
    #[inline] pub fn disk(&mut self) -> V2 {
        let t = self.f() * TAU;
        v2(t.cos(), t.sin()) * self.f().sqrt()
    }
}
#[inline] pub fn noise(x: f32, z: f32, seed: u32) -> f32 {
    let (i, j) = (x.floor() as i32, z.floor() as i32);
    let (a, b) = (smooth(0., 1., x - i as f32), smooth(0., 1., z - j as f32));
    blend(blend(random2(i, j, seed), random2(i + 1, j, seed), a),
          blend(random2(i, j + 1, seed), random2(i + 1, j + 1, seed), a), b)
}
#[inline] pub fn fbm(x: f32, z: f32) -> f32 {
    noise(x, z, 7) * 0.55 + noise(2.17 * x, 2.17 * z, 12) * 0.27
        + noise(4.4 * x, 4.4 * z, 18) * 0.13 + noise(9.3 * x, 9.3 * z, 22) * 0.05
}
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Eye { pub p: V3, pub yaw: f32, pub pitch: f32, pub fov: f32 }
impl Default for Eye { fn default() -> Eye { Eye::at(V3::ZERO) } }
impl Eye {
    #[inline] pub const fn at(p: V3) -> Eye { Eye { p, yaw: 0., pitch: 0., fov: 64. } }
    #[inline] pub const fn new(p: V3, yaw: f32, pitch: f32) -> Eye { Eye { p, yaw, pitch, fov: 64. } }
    pub fn forward(&self) -> V3 {
        v3(self.pitch.cos() * self.yaw.sin(), self.pitch.sin(), -self.pitch.cos() * self.yaw.cos())
    }
    pub fn right(&self) -> V3 { v3(self.yaw.cos(), 0., self.yaw.sin()) }
    pub fn top(&self) -> V3 { cross(self.right(), self.forward()) }
    pub fn look_at(&mut self, point: V3) {
        let n = unit(point - self.p);
        self.pitch = clamp(n.y, -1., 1.).asin();
        self.yaw = n.x.atan2(-n.z);
    }
}
