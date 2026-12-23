use crate::math::*;
use crate::voronoi;

#[derive(Clone, Copy, Default, Debug)]
pub struct WorldSpec { pub seed: u64, pub revision: i32 }
impl WorldSpec {
    /// Which generators grew a world. Damaged rock and cut soil refer to
    /// generated triangles and columns, so a save only opens in a world of
    /// the same revision.
    pub const REVISION: i32 = 2;
    /// The first world with biomes. Ask for it with `--world-revision 3`.
    pub const WOODS: i32 = 3;
    /// What a new valley grows with, unless somebody asks for another.
    pub const PLAYED: i32 = Self::WIDE;
    /// The newest generator this build can grow or reopen.
    pub const NEWEST: i32 = Self::WIDE;
    /// A kilometre of land with rivers that have carved their own valleys.
    pub const WIDE: i32 = 4;
    /// Metres along one side of a square of terrain.
    pub const PAGE: i32 = 10;
    /// The size of the land follows from its generator, as everything else.
    #[inline] pub fn extent(&self) -> Extent { if self.revision >= Self::WIDE { Extent { metres: 1000 } } else { Extent::default() } }
    #[inline] pub fn stream(&self, channel: u32) -> u32 {
        hash32(hash32(self.seed as u32).wrapping_add(hash32((self.seed >> 32) as u32 ^ 0xdcb5)).wrapping_add(channel))
    }
}

/// The side of a square world in metres, and the addresses that follow from it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Extent { pub metres: i32 }
impl Default for Extent { fn default() -> Self { Extent { metres: 240 } } }
impl Extent {
    #[inline(always)] pub fn half(self) -> f32 { (self.metres / 2) as f32 }
    /// Pages along one side.
    #[inline(always)] pub fn side(self) -> i32 { self.metres / WorldSpec::PAGE }
    #[inline(always)] pub fn columns(self) -> i32 { self.metres * 16 }
    #[inline] pub fn sites(self) -> i32 { self.columns() * self.columns() }
    /// Soil tiles along one side.
    #[inline(always)] pub fn wide(self) -> i32 { self.columns() / crate::bed::Layout::TILE }
    #[inline] pub fn inside(self, p: V2, margin: f32) -> bool {
        p.ge(-self.half() + margin).all() && p.lt(self.half() - margin).all()
    }
    #[inline] pub fn key(self, x: i32, z: i32) -> i32 { (z + self.columns() / 2) * self.columns() + x + self.columns() / 2 }
    #[inline] pub fn x(self, key: i32) -> i32 { key % self.columns() - self.columns() / 2 }
    #[inline] pub fn z(self, key: i32) -> i32 { key / self.columns() - self.columns() / 2 }
    #[inline] pub fn page_at(self, p: V2) -> i32 {
        let at = |v: f32| clamp(((v + self.half()) / WorldSpec::PAGE as f32) as i32, 0, self.side() - 1);
        at(p.y) * self.side() + at(p.x)
    }
    #[inline] pub fn corner(self, id: i32) -> V2 {
        v2((id % self.side() * WorldSpec::PAGE) as f32, (id / self.side() * WorldSpec::PAGE) as f32) - self.half()
    }
    #[inline] pub fn site_at(self, p: V2) -> i32 {
        let a = voronoi::address(up(p * 16., 0.));
        let h = self.columns() / 2;
        self.key(clamp(a.x as i32, -h, h - 1), clamp(a.z as i32, -h, h - 1))
    }
    #[inline] pub fn centre(self, id: i32) -> V2 {
        (v2(self.x(id) as f32, self.z(id) as f32) + v2(0.5 + voronoi::stagger(self.z(id)), 0.5)) / 16.
    }
    /// Where a walker or a stray thing is stopped.
    #[inline] pub fn hold(self, p: V2) -> V2 { vclamp(p, V2::splat(0.3 - self.half()), V2::splat(self.half() - 0.3)) }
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
    /// Valleys, lakes and rivers of a wide land.
    pub shed: Option<std::sync::Arc<crate::watershed::Watershed>>,
    /// Biome and colour of the ground on a two metre grid, from revision 3.
    pub cover: Vec<(crate::ecology::Biome, V3)>,
}
impl std::ops::Deref for WorldGenerator { type Target = WorldSpec; fn deref(&self) -> &WorldSpec { &self.base } }
impl WorldGenerator {
    /// Samples of the elevation along one side, half a metre apart.
    #[inline(always)] pub fn samples(&self) -> usize { self.extent().metres as usize * 2 + 1 }
    #[inline(always)] fn plots(&self) -> usize { self.extent().metres as usize / 2 + 1 }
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
        let shed = (revision >= WorldSpec::WIDE).then(|| std::sync::Arc::new(crate::watershed::Watershed::new(base.stream(301), base.extent(), region, rain)));
        WorldGenerator { base, region, shed, key_seed: base.stream(37), phase, bend, rain, warmth, flow, shore, east,
            north: v2(-east.y, east.x), elevation: Vec::new(), cover: Vec::new() }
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
        if let Some(w) = &self.shed { return self.valleys(w, p); }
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
        max(-5., h + outer * (5. + 55. * sq(folds)) * if region == Islands { 0.28 } else { 1. })
    }
    /// The ground of a wide land: its valleys, with folds on the slopes and a
    /// bed under every water.
    fn valleys(&self, w: &crate::watershed::Watershed, p: V2) -> f32 {
        let land = w.land(p);
        let folds = self.field(p * 0.047, 2) * 0.7 + self.field(p * 0.13, 3) * 0.3 - 0.5;
        let fine = (self.field(p * 0.28, 5) - 0.5) * 0.23 + (self.field(p * 0.81, 9) - 0.5) * 0.088;
        let shore = w.shore(p);
        // Level ground by the water stays level. Slopes may roll.
        let calm = shore.map_or(1., |s| smooth(0., 12., s.bank)) * smooth(0.4, 5., land.abs());
        let h = land + fine + 3.4 * folds * calm;
        let Some(s) = shore else { return h };
        let ragged = s.bank + 1.1 * (self.field(p * 0.21, 17) - 0.5);
        if ragged < 0. {
            // Pools and riffles follow each other down the river.
            let deep = s.deep * (0.65 + 0.7 * self.field(p * 0.055, 18));
            return min(h, s.level - min(-0.42 * ragged, deep) - 0.04 + fine * 0.5);
        }
        // A bank stands a little above the water before the land takes over.
        let edge = s.level + 0.1 + min(0.34 * ragged, 1.6) + 0.6 * fine;
        // At its mouth a river has no banks. It opens into the sea.
        blend(h, blend(edge, max(h, s.level + 0.12), smooth(0.5, 7., ragged)), smooth(-0.5, 0.9, land))
    }
    /// How far a place lies above the water beside it.
    pub fn dry(&self, p: V2, h: f32) -> f32 {
        let above = |s: crate::watershed::Shore| h - s.level + max(0., s.bank - 10.) * 0.09;
        self.shed.as_ref().and_then(|w| w.shore(p)).map_or(h, |s| min(h, above(s)))
    }
    pub fn generate(&mut self) {
        let mut out = vec![0f32; self.samples() * self.samples()];
        // Rows are independent samples of the global field.
        let mut rows: Vec<&mut [f32]> = out.chunks_mut(self.samples()).collect();
        let g = &*self;
        crate::work_ranges::work_each(&mut rows, |j, row| {
            for (i, h) in row.iter_mut().enumerate() {
                *h = g.relief(v2(i as f32 * 0.5 - self.extent().half(), j as f32 * 0.5 - self.extent().half()));
            }
        });
        self.elevation = out;
        if self.revision >= WorldSpec::WOODS {
            let mut rows = vec![Vec::new(); self.plots()];
            let e = crate::ecology::Ecology::new(self);
            crate::work_ranges::work_each(&mut rows, |j, row: &mut Vec<_>| {
                row.extend((0..self.plots()).map(|i| {
                    let p = v2(i as f32, j as f32) * 2. - self.extent().half();
                    let s = e.site(p);
                    (e.biome(p, &s), e.floor(p, &s))
                }));
            });
            let mut cover = rows.concat();
            // Roots and litter spread past the line where a biome begins.
            for _ in 0..2 {
                let old: Vec<V3> = cover.iter().map(|c| c.1).collect();
                let n = self.plots() as i32;
                for (k, c) in cover.iter_mut().enumerate() {
                    let (x, z) = (k as i32 % n, k as i32 / n);
                    let near = |i: i32, j: i32| old[(clamp(z + j, 0, n - 1) * n + clamp(x + i, 0, n - 1)) as usize];
                    c.1 = old[k] * 0.36 + (near(1, 0) + near(-1, 0) + near(0, 1) + near(0, -1)) * 0.16;
                }
            }
            self.cover = cover;
        }
    }
    #[inline] pub fn height(&self, p: V2) -> f32 {
        let q = (p + self.extent().half()) * 2.;
        if self.elevation.is_empty() || q.lt(0.).any() || q.ge((self.samples() - 1) as f32).any() { return self.relief(p); }
        let (i, j) = (q.x as i32, q.y as i32);
        let k = j as usize * self.samples() + i as usize;
        let h = &self.elevation;
        let (u, v) = (q.x - i as f32, q.y - j as f32);
        blend(blend(h[k], h[k + 1], u), blend(h[k + self.samples()], h[k + self.samples() + 1], u), v)
    }
    #[inline] pub fn level(&self, p: V2) -> f32 {
        if let Some(w) = &self.shed { return w.shore(p).filter(|s| s.bank < 2.).map_or(0., |s| s.level); }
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
    /// Metres of leaves and needles on the ground, which is none outside a wood.
    pub(crate) fn litter(&self, p: V2) -> f32 {
        use crate::ecology::Biome;
        if self.revision < WorldSpec::WOODS { return 0.; }
        let deep = match self.sampled(p) {
            Some(Biome::Oakwood) => 0.034, Some(Biome::Pinewood) => 0.030, Some(Biome::Firwood) => 0.040,
            Some(Biome::Birchwood) => 0.018, Some(Biome::Carr) => 0.022, _ => return 0.,
        };
        // It drifts together in the lee of roots and humps.
        deep * (0.6 + 0.8 * self.field(p * 0.9, 71))
    }
    /// The colour that plants and litter give the ground at a place.
    fn floor(&self, p: V2) -> V3 {
        // Ragged edges, at the size of a clump and of a single tuft.
        let stray = |kind: i32| self.field(p * 0.45, kind) - 0.5 + 0.45 * (self.field(p * 1.7, kind) - 0.5);
        let p = p + v2(stray(61), stray(62)) * 3.6;
        let q = (p + self.extent().half()) * 0.5;
        let n = self.plots();
        if self.cover.is_empty() || q.lt(0.).any() || q.ge((n - 1) as f32).any() {
            let e = crate::ecology::Ecology::new(self);
            return e.floor(p, &e.site(p));
        }
        let (i, j) = (q.x as usize, q.y as usize);
        let c = |x: usize, z: usize| self.cover[z * n + x].1;
        let (u, v) = (q.x - i as f32, q.y - j as f32);
        blend(blend(c(i, j), c(i + 1, j), u), blend(c(i, j + 1), c(i + 1, j + 1), u), v)
    }
    /// The biome of the nearest sampled place, if the land has been sampled.
    pub(crate) fn sampled(&self, p: V2) -> Option<crate::ecology::Biome> {
        let q = (p + self.extent().half()) * 0.5 + 0.5;
        let q = v2(q.x.floor(), q.y.floor());
        let n = self.plots() as f32;
        if self.cover.is_empty() || q.lt(0.).any() || q.ge(n).any() { return None; }
        Some(self.cover[q.y as usize * self.plots() + q.x as usize].0)
    }
    /// Reuse the height above the water profile when sampling a column.
    pub(crate) fn tint_at(&self, p: V2, h: f32, dry: f32) -> C {
        let (r, f) = (self.field(p * 0.31, 21), self.field(p * 0.058, 22));
        if self.revision >= WorldSpec::WOODS {
            let floor = shade(hex(self.floor(p)), 0.84 + 0.2 * r + 0.14 * f);
            let pale = mix_color(0xc99564, 0xffedb2, 0.43 * r + 0.55 * f);
            return mix_color(pale, floor, smooth(0.05, 0.5, dry + 0.3 * (r - 0.5)));
        }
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
