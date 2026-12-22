pub use crate::math::*;
use crate::error::Res;

/// A blade retains all three material segments. Contact changes their
/// directions, never the rest lengths, root identity or surviving fraction.
/// The same packed directions feed the CPU cutter and both Metal passes.
#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct GrassPose { pub retained: f32, pub joints: [u32; 3] }
const _: () = assert!(size_of::<GrassPose>() == 16);
impl Default for GrassPose { fn default() -> Self { GrassPose::upright(1.) } }
impl GrassPose {
    #[inline] pub const fn upright(retained: f32) -> GrassPose { GrassPose { retained, joints: [0; 3] } }
    #[inline] pub fn bent(&self) -> bool { self.joints[0] != 0 }
    pub fn encode(n: V3) -> u32 {
        let denom = n.x.abs() + n.y.abs() + n.z.abs();
        if denom < 1.0e-9 { return 0x80008000; }
        let mut p = n.xz() / denom;
        if n.y < 0. { p = Self::fold(p); }
        let pack = |v: f32| clamp((32768.5 + 32767. * v) as i32, 1, 65535) as u32;
        pack(p.x) | (pack(p.y) << 16)
    }
    pub fn decode(q: u32) -> V3 {
        let mut p = (v2((q & 65535) as f32, (q >> 16) as f32) - 32768.) / 32767.;
        let y = 1. - p.x.abs() - p.y.abs();
        if y < 0. { p = Self::fold(p); }
        unit(up(p, y))
    }
    /// Reflect the lower half of the octahedron.
    #[inline] fn fold(p: V2) -> V2 { v2((1. - p.y.abs()).copysign(p.x), (1. - p.x.abs()).copysign(p.y)) }
}

/// Dimensions and wind are growth data. Positions along the geometry are
/// parameterized by the amount of the original blade, including cut edges.
#[derive(Clone, Copy, Default, Debug)]
#[repr(C)]
pub struct Stem {
    /// root.xyz, vertical reach
    pub base: V4,
    /// tip displacement.xz, base half-width vector.xz
    pub shape: V4,
    pub color: C,
    pub cell: i32,
    pub bend: f32, pub phase: f32,
}
const _: () = assert!(size_of::<Stem>() == 48);
impl Stem {
    #[inline] fn breeze(&self, time: f32) -> V2 {
        v2(1., 0.43) * (self.bend * ((self.phase + 1.42 * time).sin() + 0.44 * (0.67 * self.phase + 2.31 * time).sin()))
    }
    /// The four knots of the free blade, relative to its root.
    #[inline] pub fn curve(&self, time: f32) -> [V3; 4] {
        let (lean, breeze) = (self.shape.xy(), self.breeze(time));
        [0f32, 1. / 3., 2. / 3., 1.].map(|t| up(lean * (0.21 * t + 0.79 * t * t) + breeze * (t * t), t * self.base.w))
    }
    #[inline] pub fn segment(&self, k: usize) -> V3 {
        up(self.shape.xy() * (0.21 + 0.79 * (2 * k + 1) as f32 / 3.), self.base.w) / 3.
    }
    /// Rest length along the three segments.
    #[inline] pub fn arc(&self) -> f32 { length(self.segment(0)) + length(self.segment(1)) + length(self.segment(2)) }
    /// The material line is a 1D Voronoi diagram. Sites vary within
    /// their stratum and reflect across the centre of the blade. Generate
    /// just the two sites bounding a cut, even for a long undisturbed stem.
    pub fn cells(&self) -> i32 { 2 * ((self.arc() / 0.005).ceil() as i32).max(1) }
    pub fn seed(&self) -> u32 {
        self.cell as u32 ^ (((self.base.x * 4096.) as i32) as u32).wrapping_mul(0xc57d667b)
            ^ (((self.base.z * 4096.) as i32) as u32).wrapping_mul(0x5716b453)
    }
    pub fn site(&self, i: i32, n: i32) -> f32 {
        let j = i.min(n - 1 - i);
        let delta = ((hash32(self.seed().wrapping_add((j as u32).wrapping_mul(0x496f5477))) >> 16) as f32 * (1. / 65536.) - 0.5) * 0.48;
        let t = (j as f32 + 0.5 + delta) / n as f32;
        if i == j { t } else { 1. - t }
    }
    pub fn interface_at(&self, depth: f32) -> f32 {
        let n = self.cells();
        let k = clamp((depth * n as f32) as i32, 0, n - 1);
        let i = if depth < self.site(k, n) { k } else { k + 1 };
        if i == 0 || i == n { return (i > 0) as i32 as f32; }
        0.5 * (self.site(i - 1, n) + self.site(i, n))
    }
    /// The same interface keeps its strength on a loose cutting.
    pub fn shear_work(&self, at: f32) -> f32 {
        let i = (at * self.cells() as f32).round() as i32;
        0.086 * length(self.shape.zw()) * (1. - at) * (0.75 + 0.5 * random2(i, 19, self.seed()))
    }
    /// The taper is linear, so the integral of its remaining width is
    /// proportional to 2t - t^2. Differences of rounded cumulative masses
    /// telescope exactly under repeated cuts.
    pub fn micrograms(&self, t: f32) -> i64 {
        let area = length(self.shape.zw()) * (sq(self.base.w) + length_squared(self.shape.xy())).sqrt();
        let t = t as f64;
        (3.6e7 * area as f64 * (2. * t - t * t)).round() as i64
    }
}

#[derive(Clone, Copy, Debug)]
pub struct GrassRibbon { pub p: [V3; 4], pub edge: [V3; 4] }
impl GrassRibbon {
    pub fn new(s: &Stem, pose: GrassPose, clock: f32, offset: f32) -> GrassRibbon {
        let root = s.base.xyz() + Y * offset;
        let mut side = s.shape.zw();
        let foot = up(side, 0.);
        if !pose.bent() {
            return GrassRibbon { p: s.curve(clock).map(|k| root + k), edge: [foot, foot * (2. / 3.), foot * (1. / 3.), V3::ZERO] };
        }
        let mut r = GrassRibbon { p: [root; 4], edge: [foot; 4] };
        let width = length(side);
        for k in 0..3 {
            let axis = GrassPose::decode(pose.joints[k]);
            r.p[k + 1] = r.p[k] + axis * length(s.segment(k));
            let next = v2(axis.z, -axis.x);
            if length_squared(next) > 0.00001 { side = normalize(next) * width.copysign(dot(side, next)); }
            r.edge[k + 1] = up(side * (1. - (k + 1) as f32 / 3.), 0.);
        }
        r
    }
    #[inline] fn mix(q: &[V3; 4], t: f32) -> V3 {
        let i = ((t * 3.) as usize).min(2);
        blend(q[i], q[i + 1], t * 3. - i as f32)
    }
    #[inline] pub fn at(&self, t: f32) -> V3 { Self::mix(&self.p, t) }
    #[inline] pub fn width(&self, t: f32) -> V3 { Self::mix(&self.edge, t) }
}

/// A break keeps the source curve at the instant of severance. Motion then
/// changes only the frame of that interval. A later gust at the rooted stump
/// cannot move the severed tip or straighten its creases.
#[derive(Clone, Copy, Debug)]
pub struct Cutting {
    pub source: i32,
    pub lo: f32, pub hi: f32,
    pub p: V3, pub velocity: V3, pub axis: V3,
    pub spin: f32, pub age: f32,
    pub pose: GrassPose,
    pub time: f32,
    pub transverse: V3,
}
impl Default for Cutting {
    fn default() -> Self {
        Cutting { source: 0, lo: 0., hi: 0., p: V3::ZERO, velocity: V3::ZERO, axis: V3::ZERO, spin: 0., age: 0.,
            pose: GrassPose::default(), time: 0., transverse: X }
    }
}
impl Cutting {
    /// The fields that follow the plain motion state in a save.
    pub fn archive(&mut self, ar: &mut crate::archive::Archive) -> Res {
        crate::archive::fields!(ar; self.pose.joints[0], self.pose.joints[1], self.pose.joints[2], self.time, self.transverse);
        self.pose.retained = self.hi;
        let bent = self.pose.joints.map(|j| j != 0);
        crate::archive::check(self.time >= 0. && length_squared(self.transverse) < 1.01 && bent[0] == bent[1] && bent[0] == bent[2])
    }
}

pub fn grass_across(axis: V3, candidate: V3) -> V3 {
    let mut transverse = candidate - axis * dot(axis, candidate);
    if length_squared(transverse) < 1.0e-12 { transverse = cross(axis, if axis.y.abs() < 0.91 { Y } else { Z }); }
    unit(transverse)
}

#[derive(Clone, Copy, Debug)]
pub struct ClippedRibbon { pub p: [V3; 4], pub edge: [V3; 4], pub t: [f32; 4], pub count: usize }
impl ClippedRibbon {
    pub fn new(s: &Stem, cut: &Cutting) -> ClippedRibbon {
        let original = GrassRibbon::new(s, cut.pose, cut.time, 0.);
        let (a, b) = (original.at(cut.lo), original.at(cut.hi));
        let y = unit(b - a);
        let x = grass_across(y, original.width(cut.lo));
        let z = cross(x, y);
        let side = grass_across(cut.axis, cut.transverse);
        let normal = cross(side, cut.axis);
        let spin = |v: V3| side * dot(v, x) + cut.axis * dot(v, y) + normal * dot(v, z);
        let mut r = ClippedRibbon { p: [V3::ZERO; 4], edge: [V3::ZERO; 4], t: [0.; 4], count: 0 };
        for u in [cut.lo, 1. / 3., 2. / 3., cut.hi] {
            let k = r.count;
            if k > 0 && u != cut.hi && !(u > cut.lo && u < cut.hi) { continue; }
            r.p[k] = cut.p + spin(original.at(u) - 0.5 * (a + b));
            r.edge[k] = spin(original.width(u));
            r.t[k] = u;
            r.count += 1;
            if k > 0 && u == cut.hi { break; }
        }
        r
    }
    /// A second cut changes the chord used as the local frame. Rebuild it
    /// from the current world-space endpoints and the original transverse
    /// direction so that both sides meet at the same bent seam.
    pub fn interval(&self, mut c: Cutting, lo: f32, hi: f32) -> Cutting {
        let sample = |q: &[V3; 4], u: f32| {
            let mut k = 1;
            while k + 1 < self.count && self.t[k] < u { k += 1; }
            blend(q[k - 1], q[k], saturate((u - self.t[k - 1]) / (self.t[k] - self.t[k - 1])))
        };
        let (a, b) = (sample(&self.p, lo), sample(&self.p, hi));
        c.lo = lo;
        c.hi = hi;
        c.pose.retained = hi;
        c.p = 0.5 * (a + b);
        c.axis = unit(b - a);
        c.transverse = grass_across(c.axis, sample(&self.edge, lo));
        c
    }
    /// The two triangles of each span with the material depth of the corners.
    /// The last span of an uncut tip ends at a point.
    #[inline] pub fn facets(&self) -> impl Iterator<Item = ([V3; 3], f32, f32)> + '_ {
        (1..self.count).flat_map(|k| {
            let (a, b, u, v, s, e) = (self.p[k - 1], self.p[k], self.edge[k - 1], self.edge[k], self.t[k - 1], self.t[k]);
            [([a - u, a + u, b - v], s, e), ([b - v, b + v, a + u], e, s)]
        })
    }
}
