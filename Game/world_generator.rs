use crate::math::*;
use crate::voronoi;

#[derive(Clone, Copy, Default, Debug)]
pub struct WorldSpec { pub seed: u64, pub revision: i32 }
impl WorldSpec {
    /// Which generators grew a world. Damaged rock and cut soil refer to
    /// generated triangles and columns, so a save only opens in a world of
    /// the same revision.
    pub const REVISION: i32 = 2;
    pub const EXTENT: i32 = 240;
    pub const HALF: i32 = Self::EXTENT / 2;
    pub const PAGE: i32 = 10;
    pub const SIDE: i32 = Self::EXTENT / Self::PAGE;
    pub const COLUMNS: i32 = Self::EXTENT * 16;
    pub const SITES: i32 = Self::COLUMNS * Self::COLUMNS;
    #[inline] pub fn inside(p: V2, margin: f32) -> bool {
        p.ge(-Self::HALF as f32 + margin).all() && p.lt(Self::HALF as f32 - margin).all()
    }
    #[inline] pub fn key(x: i32, z: i32) -> i32 { (z + Self::COLUMNS / 2) * Self::COLUMNS + x + Self::COLUMNS / 2 }
    #[inline] pub fn x(key: i32) -> i32 { key % Self::COLUMNS - Self::COLUMNS / 2 }
    #[inline] pub fn z(key: i32) -> i32 { key / Self::COLUMNS - Self::COLUMNS / 2 }
    #[inline] pub fn page_at(p: V2) -> i32 {
        let x = clamp(((p.x + Self::HALF as f32) / Self::PAGE as f32) as i32, 0, Self::SIDE - 1);
        let z = clamp(((p.y + Self::HALF as f32) / Self::PAGE as f32) as i32, 0, Self::SIDE - 1);
        z * Self::SIDE + x
    }
    #[inline] pub fn corner(id: i32) -> V2 {
        v2((id % Self::SIDE * Self::PAGE - Self::HALF) as f32, (id / Self::SIDE * Self::PAGE - Self::HALF) as f32)
    }
    #[inline] pub fn site_at(p: V2) -> i32 {
        let a = voronoi::address(up(p * 16., 0.));
        let h = Self::COLUMNS / 2;
        Self::key(clamp(a.x as i32, -h, h - 1), clamp(a.z as i32, -h, h - 1))
    }
    #[inline] pub fn centre(id: i32) -> V2 {
        (v2(Self::x(id) as f32, Self::z(id) as f32) + v2(0.5 + voronoi::stagger(Self::z(id)), 0.5)) / 16.
    }
    #[inline] pub fn stream(&self, channel: u32) -> u32 {
        hash32(hash32(self.seed as u32).wrapping_add(hash32((self.seed >> 32) as u32 ^ 0xdcb5)).wrapping_add(channel))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Region { Estuary, Highlands, Reach, Islands, Heath, Overlook }

/// The global fields and the river profile can be sampled without allocating
/// any editable soil. Heights used by both contact and drawing are interpolated
/// from a common lattice. Neighbouring pages never seed their own noise.
/// `base.seed` is the world seed.
#[derive(Clone, Debug)]
pub struct WorldGenerator {
    pub base: WorldSpec,
    pub region: Region,
    pub key_seed: u32,
    pub phase: f32, pub bend: f32, pub rain: f32, pub warmth: f32, pub flow: f32, pub shore: f32,
    pub east: V2, pub north: V2,
    pub elevation: Vec<f32>,
    pub ground: crate::arena::Ground,
}
impl std::ops::Deref for WorldGenerator { type Target = WorldSpec; fn deref(&self) -> &WorldSpec { &self.base } }
impl WorldGenerator {
    pub const N: usize = WorldSpec::EXTENT as usize * 2 + 1;
    pub fn new(seed: u64) -> WorldGenerator { Self::revised(seed, WorldSpec::REVISION) }
    pub fn revised(seed: u64, revision: i32) -> WorldGenerator {
        let base = WorldSpec { seed, revision };
        let mut r = RNG::new(base.stream(1));
        use Region::*;
        let region = [Estuary, Highlands, Reach, Islands, Heath, Overlook][r.pick(6) as usize];
        let phase = r.range(-PI, PI);
        let bend = r.range(5., 25.);
        let rain = r.range(0.3, 1.);
        let warmth = r.f();
        let flow = if region == Heath || region == Islands { 0. } else { r.range(0.09, 0.33) };
        let shore = r.range(-55., 40.);
        let a = r.range(-0.62, 0.62);
        let east = v2(a.cos(), a.sin());
        WorldGenerator { base, region, key_seed: base.stream(37), phase, bend, rain, warmth, flow, shore, east,
            north: v2(-east.y, east.x), elevation: Vec::new(), ground: Default::default() }
    }
    #[inline] pub fn field(&self, p: V2, kind: i32) -> f32 {
        noise(p.x, p.y, self.key_seed.wrapping_add((kind as u32).wrapping_mul(7937)))
    }
    #[inline] pub fn channel(&self, v: f32) -> f32 {
        self.bend * (v * 0.041 + self.phase).sin() + 4.4 * (0.097 * v - self.phase).sin() + 6. * self.phase.cos()
    }
    #[inline] pub fn stage(&self, u: f32) -> f32 {
        let (offset, slope) = match self.region {
            Region::Islands => return 0.,
            Region::Heath => return -15.,
            Region::Highlands => (151., 0.042),
            Region::Reach => (95., 0.008),
            _ => (64., 0.018),
        };
        max(0., (u + offset) * slope)
    }
    #[inline] pub fn basin(&self, p: V2) -> V2 {
        let v = dot(p, self.north);
        v2(dot(p, self.east) - self.channel(v), v)
    }
    #[inline] pub fn breadth(&self, v: f32) -> f32 {
        (if self.region == Region::Reach { 5.6 } else { 2.65 }) + 1.07 * (v * 0.116 + self.phase).cos()
            + if self.region == Region::Overlook { 15. * (-sq((v - 40.) / 17.)).exp() } else { 0. }
    }
    pub fn relief(&self, p: V2) -> f32 {
        use Region::*;
        let region = self.region;
        let q = self.basin(p);
        let (d, v) = (q.x.abs(), q.y);
        let folds = self.field(p * 0.019, 1) * 0.66 + self.field(p * 0.047, 2) * 0.24 + self.field(p * 0.13, 3) * 0.10;
        let fine = (self.field(p * 0.28, 5) - 0.5) * 0.23 + (self.field(p * 0.81, 9) - 0.5) * 0.088;
        let mass = sq(self.field(p * 0.009, 4)) * match region { Highlands => 63., Reach => 17., _ => 34. };
        let base = mass + 15. * (folds - 0.40) + fine;
        let band = self.field(p * 0.058, 17) - 0.5;
        let mut h;
        if region == Islands {
            h = base * 0.47 - 2.4 + 5. * band + 2.5 * gauss(p.x, p.y, 29., 26.);
        } else if region == Heath {
            h = base * 0.86 + 1.9 + 1.4 * band;
        } else {
            let bank = d - self.breadth(v) + band * 1.2;
            let lift = smooth(1., if region == Highlands { 21. } else { 44. }, bank);
            let slope = clamp(bank * 0.26, -0.78, 1.15);
            h = self.stage(v) + slope + fine + lift * (max(0.5, base) + 3. * band);
            if region == Estuary || region == Overlook {
                let coast = v + 59. + 0.46 * self.shore + 13. * band + 8. * (0.075 * q.x).sin();
                h -= smooth(8., -18., coast) * (4.8 + lift * 4.6);
            }
        }
        // Higher breaks on the outer flanks continue into the distant ridges.
        let outer = smooth(57., 140., q.x.abs());
        self.ground.shape(p, max(-5., h + outer * (5. + 55. * sq(folds)) * if region == Islands { 0.28 } else { 1. }), fine)
    }
    pub fn generate(&mut self) {
        let mut out = vec![0f32; Self::N * Self::N];
        // Rows are independent samples of the global field.
        let mut rows: Vec<&mut [f32]> = out.chunks_mut(Self::N).collect();
        let g = &*self;
        crate::work_ranges::work_each(&mut rows, |j, row| {
            for (i, h) in row.iter_mut().enumerate() {
                *h = g.relief(v2(i as f32 * 0.5 - WorldSpec::HALF as f32, j as f32 * 0.5 - WorldSpec::HALF as f32));
            }
        });
        self.elevation = out;
    }
    #[inline] pub fn height(&self, p: V2) -> f32 {
        let q = (p + WorldSpec::HALF as f32) * 2.;
        if self.elevation.is_empty() || q.lt(0.).any() || q.ge((Self::N - 1) as f32).any() { return self.relief(p); }
        let (i, j) = (q.x as i32, q.y as i32);
        let k = j as usize * Self::N + i as usize;
        let h = &self.elevation;
        let (u, v) = (q.x - i as f32, q.y - j as f32);
        blend(blend(h[k], h[k + 1], u), blend(h[k + Self::N], h[k + Self::N + 1], u), v)
    }
    #[inline] pub fn level(&self, p: V2) -> f32 {
        if self.region == Region::Islands { return 0.; }
        let q = self.basin(p);
        if q.x.abs() < self.breadth(q.y) + 2. { self.stage(q.y) } else { 0. }
    }
    #[inline] pub fn moisture(&self, p: V2, h: f32) -> f32 {
        self.moisture_at(p, h, h - self.level(p))
    }
    #[inline] pub(crate) fn moisture_at(&self, p: V2, h: f32, dry: f32) -> f32 {
        saturate(0.48 * self.rain + 0.29 * (self.field(p * 0.086, 8) - 0.5) + 0.71 * smooth(1.5, 0., dry) - 0.013 * h)
    }
    #[inline] pub fn forest(&self, p: V2) -> f32 {
        self.field(p * 0.035, 11) * 0.67 + self.field(p * 0.095, 15) * 0.33 + self.rain * 0.19
    }
    #[inline] pub fn stratum(&self, p: V2, h: f32) -> f32 {
        (0.95 * h + 0.18 * dot(p, self.east) + 2.6 * self.field(p * 0.024, 6) + self.phase).sin()
    }
    pub fn tint(&self, p: V2, h: f32) -> C {
        self.tint_at(p, h, h - self.level(p))
    }
    /// What the top layer of a site is made of. Untouched ground is drawn by
    /// the same rule as a column which has been dug or trodden on.
    pub(crate) fn skin(&self, p: V2, h: f32, level: f32) -> crate::matter::Substance {
        use crate::matter::*;
        if self.stratum(p, h) > 0.8 { GRAVEL } else if h < level + 0.55 { SAND } else { LOAM }
    }
    /// Reuse the height above the water profile when sampling a column.
    pub(crate) fn tint_at(&self, p: V2, h: f32, dry: f32) -> C {
        let (r, f) = (self.field(p * 0.31, 21), self.field(p * 0.058, 22));
        let shade_forest = smooth(0.49, 0.82, self.forest(p));
        let mut turf = mix_color(if self.region == Region::Heath { 0xa98040 } else { 0x699442 },
            if self.region == Region::Highlands { 0x95ba62 } else { 0xccce58 }, 0.47 * r + 0.48 * f);
        turf = mix_color(turf, mix_color(0x3d653c, 0x86663a, f), shade_forest * 0.83);
        let pale = mix_color(0xc99564, 0xffedb2, 0.43 * r + 0.55 * f);
        let earth = mix_color(pale, turf, smooth(0.13, 0.73, dry + 0.45 * (r - 0.5)));
        let ledge = smooth(13., 28., h + 9. * (f - 0.5));
        mix_color(earth, mix_color(0x786b5d, 0xccbea1, r), ledge)
    }
}
