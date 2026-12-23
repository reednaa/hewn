//! Where a piece of wood grew. Every timber vertex carries its own position
//! in the original stem, in bits that a wooden surface leaves unused. Bark,
//! rings and rays are drawn from it, so they stay with the wood through every
//! cut, fall, transform and save.
//!
//! `attrs`   8..18 x, 18 species, high bit, 19..32 along
//! `albedo` 24..32 z, low bits
//! `normal` 24..26 z, high bits, 26..28 species, low bits, 28..31 girth, 31 present
//!
//! Up to save version 24 bit 18 was the finest step along the stem. Clearing
//! it turns an old vertex into a new one, two millimetres off at most.
use crate::mesh::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u32)]
pub enum Species { #[default] Pine, Maple, Fir, Hazel, Birch, Oak, Willow, Juniper }
/// How the wood of a species behaves. Weight, cutting, bending and breaking
/// all read this one table.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Wood {
    /// Kilograms per cubic metre of the lightest tree, and how far others exceed it.
    pub density: f32, pub spread: u32,
    /// Stress at failure and work to part the fibres, relative to pine.
    pub strength: f32,
    /// Effective longitudinal modulus of the green wood in Pa.
    pub modulus: f32,
}
impl Species {
    pub const ALL: [Species; 8] = [Species::Pine, Species::Maple, Species::Fir, Species::Hazel, Species::Birch, Species::Oak, Species::Willow, Species::Juniper];
    pub fn from_index(i: u32) -> Species { Self::ALL[i as usize & 7] }
    pub fn wood(self) -> Wood {
        let wood = |density, spread, strength, modulus| Wood { density, spread, strength, modulus };
        match self {
            // The four species of revision 2 share one wood. Saved worlds rely on it.
            Species::Pine | Species::Maple | Species::Fir | Species::Hazel => wood(410., 153, 1., 3.5e9),
            Species::Birch => wood(540., 90, 1.15, 4.2e9),
            Species::Oak => wood(660., 110, 1.4, 4.4e9),
            Species::Willow => wood(370., 80, 0.9, 2.1e9),
            Species::Juniper => wood(500., 80, 1.05, 2.6e9),
        }
    }
}

impl Wood {
    /// The same wood after rot. It loses strength well before it loses weight.
    pub fn rotted(self, decay: u8) -> Wood {
        let rot = decay as f32 / 255.;
        Wood { density: self.density * (1. - 0.45 * rot), strength: self.strength * (1. - 0.88 * rot), modulus: self.modulus * (1. - 0.8 * rot), ..self }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Grain {
    /// Metres from the pith in x and z, and along the stem in y.
    pub p: V3,
    pub species: Species,
    /// Class of the limb's girth when it grew. It scales the bark plates.
    pub girth: u32,
}
impl Grain {
    /// Transverse and longitudinal steps, and the reach from the pith.
    const FINE: f32 = 1. / 800.;
    const LONG: f32 = 1. / 256.;
    const REACH: f32 = 511.;
    const LENGTH: f32 = 8191.;
    pub fn girth(radius: f32) -> u32 { clamp((radius / 0.012).log2().round() as i32, 0, 7) as u32 }
}
impl Vertex {
    #[inline(always)] pub fn grained(&self) -> bool { self.normal >> 31 != 0 }
    /// Handle of the soil column that supports this vertex, or zero.
    #[inline(always)] pub fn anchor(&self) -> u32 { if self.grained() { 0 } else { self.attrs >> 16 } }
    #[inline] pub fn grain(&self) -> Option<Grain> {
        if !self.grained() { return None; }
        let x = ((self.attrs >> 8) & 1023) as f32 - 512.;
        let z = ((self.albedo >> 24) | ((self.normal >> 24) & 3) << 8) as f32 - 512.;
        Some(Grain { p: v3(x * Grain::FINE, (self.attrs >> 19) as f32 * Grain::LONG, z * Grain::FINE),
            species: Species::from_index((self.normal >> 26) & 3 | (self.attrs >> 16) & 4), girth: (self.normal >> 28) & 7 })
    }
    #[inline] pub fn set_grain(&mut self, g: Grain) {
        let across = |v: f32| (clamp((v / Grain::FINE).round(), -Grain::REACH, Grain::REACH) + 512.) as u32;
        let (x, z) = (across(g.p.x), across(g.p.z));
        let y = clamp((g.p.y / Grain::LONG).round(), 0., Grain::LENGTH) as u32;
        let species = g.species as u32;
        self.attrs = (self.attrs & 255) | x << 8 | (species >> 2) << 18 | y << 19;
        self.albedo = (self.albedo & 0xffffff) | (z & 255) << 24;
        self.normal = (self.normal & 0xffffff) | (z >> 8) << 24 | (species & 3) << 26 | (g.girth & 7) << 28 | 1 << 31;
    }
    /// Bring a vertex saved up to version 24 into today's packing.
    #[inline] pub fn repack(&mut self) { if self.grained() { self.attrs &= !(1 << 18); } }
    /// Without its place in a stem.
    #[inline] pub fn plain(mut self) -> Vertex {
        if self.grained() { self.attrs &= 255; self.albedo &= 0xffffff; self.normal &= 0xffffff; }
        self
    }
    /// Turn the surface. The place in the stem stays.
    #[inline(always)] pub fn face(&mut self, n: V3) { self.normal = (self.normal & 0xff000000) | Self::encode(n); }
    /// Recolour the surface. The place in the stem or leaf stays.
    #[inline(always)] pub fn tint(&mut self, c: C) { self.albedo = (self.albedo & 0xff000000) | (c & 0xffffff); }
    #[inline] pub fn normal_vector(&self) -> V3 {
        unit(v3((self.normal & 255) as f32, ((self.normal >> 8) & 255) as f32, ((self.normal >> 16) & 255) as f32) - 127.5)
    }
}

/// The rigid map from a mesh to the stem its wood grew in.
#[derive(Clone, Copy, Debug)]
pub struct Stock { pub x: V3, pub y: V3, pub z: V3, pub origin: V3, pub species: Species, pub girth: u32 }
impl Stock {
    /// Axes of a newly grown rod. They agree with `Mesh::rod`.
    pub fn grown(a: V3, b: V3, along: f32, species: Species, girth: u32) -> Stock {
        let y = unit(b - a);
        let x = unit(cross(y, if y.y.abs() < 0.93 { Y } else { Z }));
        Stock { x, y, z: cross(x, y), origin: a - y * along, species, girth }
    }
    #[inline] pub fn local(&self, p: V3) -> V3 { let d = p - self.origin; v3(dot(d, self.x), dot(d, self.y), dot(d, self.z)) }
    #[inline] pub fn point(&self, q: V3) -> V3 { self.origin + self.x * q.x + self.y * q.y + self.z * q.z }
    #[inline] pub fn grain(&self, p: V3) -> Grain { Grain { p: self.local(p), species: self.species, girth: self.girth } }
    #[inline] pub fn mark(&self, v: &mut Vertex) { let g = self.grain(v.pos()); v.set_grain(g); }
    /// Direction away from the pith.
    #[inline] pub fn outward(&self, p: V3) -> V3 { let q = self.local(p); unit(self.x * q.x + self.z * q.z) }
    /// Recover the map of a limb from its axis and a vertex far from the pith.
    pub fn of(m: &Mesh, l: &TreeLimb) -> Option<Stock> {
        let y = unit(l.b - l.a);
        let mut best: Option<(f32, V3, Grain)> = None;
        let all = &m.v[l.first as usize..(l.first + l.count) as usize];
        for v in all.iter().step_by((all.len() / 96).max(1)) {
            let Some(g) = v.grain() else { continue };
            let r = length_squared(g.p.xz());
            if best.is_none_or(|b| r > b.0) { best = Some((r, v.pos(), g)); }
        }
        let (r, p, g) = best.filter(|b| b.0 > 1.0e-6)?;
        let mut d = p - l.a;
        d -= y * dot(d, y);
        let x = unit(d * g.p.x - cross(d, y) * g.p.z);
        if !(r > 0. && length_squared(x) > 0.5) { return None; }
        let z = cross(x, y);
        Some(Stock { x, y, z, origin: p - x * g.p.x - y * g.p.y - z * g.p.z, species: g.species, girth: g.girth })
    }
    /// Recover the map from one triangle of a worked piece without limbs.
    pub fn fit(t: &[Vertex]) -> Option<Stock> {
        let g = [t[0].grain()?, t[1].grain()?, t[2].grain()?];
        let basis = |a: V3, b: V3, c: V3| {
            let u = b - a;
            let n = cross(u, c - a);
            (length_squared(n) > 1.0e-10).then(|| { let (u, n) = (unit(u), unit(n)); (u, n, cross(n, u)) })
        };
        let (wu, wn, wv) = basis(t[0].pos(), t[1].pos(), t[2].pos())?;
        let (gu, gn, gv) = basis(g[0].p, g[1].p, g[2].p)?;
        let axis = |i: V3| wu * dot(gu, i) + wn * dot(gn, i) + wv * dot(gv, i);
        let (x, y, z) = (axis(X), axis(Y), axis(Z));
        let mean = (g[0].p + g[1].p + g[2].p) / 3.;
        let at = (t[0].pos() + t[1].pos() + t[2].pos()) / 3.;
        Some(Stock { x, y, z, origin: at - x * mean.x - y * mean.y - z * mean.z, species: g[0].species, girth: g[0].girth })
    }
}
/// A point on the edge from `a` to `b`. Bark keeps its roundness.
#[inline] pub fn between(a: &Vertex, b: &Vertex, t: f32, p: V3) -> Vertex {
    let mut v = *a;
    v.set_pos(p);
    if let (Some(g), Some(h)) = (a.grain(), b.grain()) {
        v.set_grain(Grain { p: blend(g.p, h.p, t), ..g });
        if a.normal & 0xffffff != b.normal & 0xffffff { v.face(unit(blend(a.normal_vector(), b.normal_vector(), t))); }
    }
    v
}

#[cfg(test)]
mod checks {
    use super::*;
    #[test]
    fn places_survive_packing_and_motion() {
        let mut m = Mesh { tree_id: 9, ..Default::default() };
        let (a, b) = (v3(3., 1., -2.), v3(3.4, 6., -2.3));
        m.rod(a, b, 0.31, 0.2, 14, 0x76503c, TIMBER);
        let s = Stock::grown(a, b, 2.5, Species::Fir, 5);
        for v in &mut m.v { s.mark(v); }
        let l = TreeLimb { a, b, r0: 0.31, r1: 0.2, count: m.v.len() as u32, ..Default::default() };
        let near = |t: Stock| for v in &m.v {
            assert!(distance(t.local(v.pos()), s.local(v.pos())) < 0.004, "{t:?} {s:?}");
            let g = v.grain().unwrap();
            assert!(distance(g.p, s.local(v.pos())) < 0.0023 && g.species == Species::Fir && g.girth == 5);
            assert_eq!((v.attrs & 255, v.albedo & 0xffffff, v.anchor()), (TIMBER, 0x76503c, 0));
        };
        near(Stock::of(&m, &l).unwrap());
        near(Stock::fit(&m.v[..3]).unwrap());
    }
    #[test]
    fn every_species_survives_packing() {
        for (i, species) in Species::ALL.into_iter().enumerate() {
            assert_eq!(species as usize, i);
            for y in [0., 7.3, 31.9] {
                let g = Grain { p: v3(0.2, y, -0.4), species, girth: 7 };
                let mut v = Vertex { attrs: TIMBER, albedo: 0x76503c, ..Vertex::default() };
                v.set_grain(g);
                let read = v.grain().unwrap();
                assert!(read.species == species && read.girth == 7 && distance(read.p, g.p) < 0.0023, "{read:?}");
                assert_eq!((v.attrs & 255, v.albedo & 0xffffff), (TIMBER, 0x76503c));
            }
        }
    }
    /// Packing of version 24: two bits of species, and 1/512 m along the stem.
    #[test]
    fn old_vertices_repack() {
        for y in [0u32, 1, 4097, 16383] { for species in 0..4 {
            let mut v = Vertex { attrs: HANDLE | 700 << 8 | y << 18, albedo: 9 << 24, normal: 1 << 24 | species << 26 | 3 << 28 | 1 << 31, ..Vertex::default() };
            v.repack();
            let g = v.grain().unwrap();
            assert!(g.species as u32 == species && g.girth == 3 && (g.p.y - y as f32 / 512.).abs() < 0.002);
            assert_eq!((g.p.x, g.p.z), (188. / 800., -247. / 800.));
        } }
    }
}
