use crate::math::*;

/// Each polygon edge carries the cell on the other side. The index stored with
/// a corner belongs to the edge arriving at it. The rim winds upward in XZ.
#[derive(Clone, Copy, Default, Debug)]
pub struct EdgePoint { pub p: V2, pub other: i32 }
#[derive(Clone, Copy, Debug)]
pub struct Polygon { pub points: [EdgePoint; Polygon::CAPACITY], pub count: usize }
impl Default for Polygon { fn default() -> Self { Self::new() } }
impl Polygon {
    pub const CAPACITY: usize = 32;
    pub const fn new() -> Self { Polygon { points: [EdgePoint { p: V2::ZERO, other: 0 }; 32], count: 0 } }
    #[inline] pub fn rim(&self) -> &[EdgePoint] { &self.points[..self.count] }
    #[inline] pub fn add(&mut self, p: V2, other: i32) {
        self.points[self.count] = EdgePoint { p, other };
        self.count += 1;
    }
    /// Clip against the perpendicular bisector of two sites. All calculations
    /// use coordinates relative to the site to retain precision along the rim.
    #[inline] pub fn trim(&mut self, towards: V2, neighbor: i32) {
        // Bed.metal clips with the same unfused products. A CPU cap must meet
        // its GPU neighbours exactly, so do not use the fused math::dot here.
        let dot = |a: V2, b: V2| a.x * b.x + a.y * b.y;
        let half = 0.5 * dot(towards, towards);
        // Most bisectors miss the current cap.
        if self.rim().iter().all(|e| dot(e.p, towards) <= half) { return; }
        let mut next = [EdgePoint { p: V2::ZERO, other: 0 }; Self::CAPACITY];
        let mut size = 0;
        let mut a = self.points[self.count - 1].p;
        let mut da = dot(a, towards) - half;
        for e in self.rim() {
            let b = e.p;
            let db = dot(b, towards) - half;
            if (da <= 0.) != (db <= 0.) {
                next[size] = EdgePoint { p: blend(a, b, da / (da - db)), other: if da <= 0. { e.other } else { neighbor } };
                size += 1;
            }
            if db <= 0. { next[size] = *e; size += 1; }
            a = b;
            da = db;
        }
        self.count = size;
        self.points[..size].copy_from_slice(&next[..size]);
    }
}
#[inline(always)] pub fn cross2(a: V2, b: V2) -> f32 { a.x * b.y - a.y * b.x }

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
#[repr(i32)]
pub enum BedStyle { Shared, Steps, #[default] Voronoi, Joined }
impl BedStyle {
    pub fn from_index(i: i32) -> BedStyle { [BedStyle::Shared, BedStyle::Steps, BedStyle::Voronoi, BedStyle::Joined][i as usize] }
}
#[derive(Clone, Copy, Debug)]
pub struct Rim { pub p: V2, pub y: f32, pub other: i32, pub joint: i32 }

/// Shared-memory output of Bed.metal. A zero count requests the CPU
/// clipper for that site, including when an intermediate polygon overflows.
#[derive(Clone, Copy)]
#[repr(C)]
pub struct TerrainCap { pub p: [V2; 12], pub other: [i32; 12], pub count: u32 }
const _: () = assert!(size_of::<TerrainCap>() == 152);

/// Asynchronous producer of the bed's clipped caps.
pub trait TerrainCaps {
    /// One site per cell. None when the producer is unavailable.
    fn centres(&self) -> Option<&[V2]>;
    /// Wait for the results. None falls back to the CPU clipper.
    fn finish(&mut self) -> Option<&[TerrainCap]>;
    fn discard(&mut self);
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Layout { pub style: BedStyle }
impl Layout {
    pub const PER_METRE: i32 = 16;
    pub const PITCH: f32 = 1. / Self::PER_METRE as f32;
    // The border is beyond the player's reach, with an apron for thrown
    // soil and the crowns of trees rooted near the edge of the valley.
    pub const X0: f32 = -25.;
    pub const Z0: f32 = -9.5;
    pub const X1: f32 = 25.;
    pub const Z1: f32 = 30.5;
    pub const SEED_X: i32 = ((-5. - Self::X0) * Self::PER_METRE as f32) as i32;
    pub const SEED_Z: i32 = ((-2. - Self::Z0) * Self::PER_METRE as f32) as i32;
    pub const COLS: i32 = (Self::X1 - Self::X0) as i32 * Self::PER_METRE;
    pub const ROWS: i32 = (Self::Z1 - Self::Z0) as i32 * Self::PER_METRE;
    pub const COUNT: i32 = Self::COLS * Self::ROWS;
    pub const TILE: i32 = 20;
    pub const ACROSS: i32 = Self::COLS / Self::TILE;
    pub const DOWN: i32 = Self::ROWS / Self::TILE;
    #[inline(always)] pub fn index(i: i32, j: i32) -> i32 {
        if i >= 0 && i < Self::COLS && j >= 0 && j < Self::ROWS { i + j * Self::COLS } else { -1 }
    }
    #[inline(always)] pub fn inside(p: V2) -> bool { p.x >= Self::X0 && p.x < Self::X1 && p.y >= Self::Z0 && p.y < Self::Z1 }
    #[inline(always)] pub fn block(i: i32, j: i32) -> i32 { (i / Self::TILE) + (j / Self::TILE) * Self::ACROSS }
    #[inline(always)] pub fn corner(i: i32, j: i32) -> V2 { v2(Self::X0 + i as f32 * Self::PITCH, Self::Z0 + j as f32 * Self::PITCH) }
    #[inline] pub fn centre(&self, i: i32, j: i32) -> V2 {
        let mut mid = Self::corner(i, j) + 0.5 * Self::PITCH;
        if self.style >= BedStyle::Voronoi {
            let (u, v) = (i - Self::SEED_X, j - Self::SEED_Z);
            mid += v2(random2(u, v, 846) - 0.5, random2(u, v, 39) - 0.5) * (Self::PITCH * 0.82);
        }
        mid
    }
    pub fn make(&self, i: i32, j: i32, sites: Option<&[V2]>) -> Polygon {
        let mut poly = Polygon::new();
        if self.style < BedStyle::Voronoi {
            poly.add(Self::corner(i, j), Self::index(i, j - 1));
            poly.add(Self::corner(i, j + 1), Self::index(i - 1, j));
            poly.add(Self::corner(i + 1, j + 1), Self::index(i, j + 1));
            poly.add(Self::corner(i + 1, j), Self::index(i + 1, j));
            return poly;
        }
        let at = |x, z| match sites { Some(s) => s[Self::index(x, z) as usize], None => self.centre(x, z) };
        let site = at(i, j);
        let p = Self::PITCH;
        let (a, b) = (max(-2. * p, Self::X0 - site.x), min(2. * p, Self::X1 - site.x));
        let (c, d) = (max(-2. * p, Self::Z0 - site.y), min(2. * p, Self::Z1 - site.y));
        poly.add(v2(a, c), -1);
        poly.add(v2(a, d), -1);
        poly.add(v2(b, d), -1);
        poly.add(v2(b, c), -1);
        // The nearest ring forms nearly every cap. Bed.metal visits the sites in
        // the same order, which decides the rounding of a corner. After each ring,
        // only a site less than twice as far as the furthest corner can still cut.
        let mut limit = f32::INFINITY;
        for ring in 1..=3i32 {
            for v in max(0, j - ring)..=min(Self::ROWS - 1, j + ring) {
                let step = if (v - j).abs() == ring { 1 } else { 2 * ring };
                for u in (i - ring..=i + ring).step_by(step as usize) {
                    if u < 0 || u >= Self::COLS { continue; }
                    let towards = at(u, v) - site;
                    if length_squared(towards) < limit { poly.trim(towards, Self::index(u, v)); }
                }
            }
            limit = 4.001 * poly.rim().iter().fold(0f32, |r, e| r.max(length_squared(e.p)));
        }
        for k in 0..poly.count { poly.points[k].p += site; }
        poly
    }
}
