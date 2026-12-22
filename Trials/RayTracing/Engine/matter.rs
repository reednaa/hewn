use crate::mesh::*;

/// A volume unit is a cubic millimetre of bulk material. Each component keeps its
/// own fixed density. Transfer the integer component counts, never rounded mass.
pub type Units = i64;
pub const CUBIC_METRE: f64 = 1.0e9;
pub const LITRE: Units = 1000000;
pub type Substance = usize;
pub const SAND: Substance = 0;
pub const LOAM: Substance = 1;
pub const CLAY: Substance = 2;
pub const GRAVEL: Substance = 3;
pub const SUBSTANCES: usize = 4;
pub const DENSITY: [f64; SUBSTANCES] = [1580., 1250., 1720., 1840.];
pub const FRESH: [C; SUBSTANCES] = [0xeeb466, 0x985531, 0xb55c3a, 0xa68b75];

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Mix { pub amount: [Units; SUBSTANCES] }
impl core::ops::AddAssign for Mix {
    #[inline] fn add_assign(&mut self, b: Mix) { for j in 0..SUBSTANCES { self.amount[j] += b.amount[j]; } }
}
impl core::ops::Add for Mix {
    type Output = Mix;
    #[inline] fn add(mut self, b: Mix) -> Mix { self += b; self }
}
impl Mix {
    #[inline] pub fn volume(&self) -> Units { self.amount[SAND] + self.amount[LOAM] + self.amount[CLAY] + self.amount[GRAVEL] }
    pub fn kg(&self) -> f64 {
        let mut mass = 0.;
        for j in 0..SUBSTANCES { mass += self.amount[j] as f64 * DENSITY[j]; }
        mass / CUBIC_METRE
    }
    pub fn take(&mut self, requested: Units) -> Mix {
        let mut result = Mix::default();
        let mut total = self.volume();
        let mut n = min(total, requested);
        if n <= 0 { return result; }
        // Split by proportion, carrying the remainder to the last nonempty constituent.
        for i in 0..SUBSTANCES {
            if n <= 0 { break; }
            let available = self.amount[i];
            let moved = if total == n { available } else { (n as i128 * available as i128 / total as i128) as Units };
            result.amount[i] = moved;
            self.amount[i] -= moved;
            n -= moved;
            total -= available;
        }
        result
    }
    pub fn tint(&self) -> C {
        let mut color = V3::ZERO;
        for i in 0..SUBSTANCES { color += rgb(FRESH[i]) * self.amount[i] as f32; }
        hex(color / max(1, self.volume()) as f32)
    }
    pub fn majority(&self) -> Substance {
        let mut best = 0;
        for i in 1..SUBSTANCES { if self.amount[best] < self.amount[i] { best = i; } }
        best
    }
}
/// Bedrock is outside the model. Initially the lower horizon is clay.
#[derive(Clone, Copy, Default, Debug)]
pub struct Column {
    pub subsoil: Units, pub top: Units, pub initial: Units,
    pub loose: Mix,
    pub skin: Substance,
    pub area: f32, pub base: f32, pub moisture: f32, pub relief: f32,
    pub site: V2,
    pub color: C,
    pub start: i32, pub count: i32,
    pub fixed: bool,
}
impl Column {
    #[inline] pub fn volume(&self) -> Units { self.subsoil + self.top + self.loose.volume() }
    #[inline] pub fn metres(&self, v: Units) -> f32 { (v as f64 / (CUBIC_METRE * self.area as f64)) as f32 }
    #[inline] pub fn units(&self, h: f32) -> Units { ((h * self.area) as f64 * CUBIC_METRE).round() as Units }
    #[inline] pub fn offset(&self) -> f32 { self.metres(self.volume() - self.initial) }
    #[inline] pub fn elevation(&self) -> f32 { self.base + self.offset() }
    #[inline] pub fn rim(&self) -> core::ops::Range<usize> { self.start as usize..(self.start + self.count) as usize }
    pub fn extract(&mut self, mut request: Units) -> Mix {
        if self.fixed || request <= 0 { return Mix::default(); }
        let mut moved = self.loose.take(request);
        request -= moved.volume();
        let a = min(self.top, request);
        self.top -= a;
        moved.amount[self.skin] += a;
        let b = min(self.subsoil, request - a);
        self.subsoil -= b;
        moved.amount[CLAY] += b;
        moved
    }
    pub fn cover(&self) -> Substance {
        if self.loose.volume() != 0 { self.loose.majority() } else if self.top != 0 { self.skin } else { CLAY }
    }
    /// Higher slopes persist in cohesive material. Loose grains flow first.
    pub fn repose(&self) -> f32 {
        const DRY: [f32; SUBSTANCES] = [0.61, 0.82, 1.18, 0.74];
        DRY[self.cover()] + 0.33 * self.moisture + if self.loose.volume() != 0 { 0. } else { 0.18 }
    }
    pub fn albedo(&self) -> C {
        let mut tint = mix_color(FRESH[CLAY], self.color, smooth(0., 0.018, self.metres(self.top)));
        tint = mix_color(tint, self.loose.tint(), smooth(0., 0.006, self.metres(self.loose.volume())));
        let disturbed = smooth(0., 0.034, self.offset().abs());
        let light = 1. + self.relief * 0.14;
        shade(tint, light * (1. - disturbed * (0.06 + 0.21 * self.moisture)))
    }
}
