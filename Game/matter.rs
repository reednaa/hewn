pub use crate::mesh::*;

/// A volume unit is a cubic millimetre of bulk material. Each component keeps its
/// own fixed density. Transfer the integer component counts, never rounded mass.
pub type Units = i64;
pub const CUBIC_METRE: f64 = 1.0e9;
pub const LITRE: Units = 1000000;
pub type Substance = u32;
pub const SAND: Substance = 0;
pub const LOAM: Substance = 1;
pub const CLAY: Substance = 2;
pub const GRAVEL: Substance = 3;
/// Leaves, needles and rotting twigs on the floor of a wood.
pub const LITTER: Substance = 4;
pub const SUBSTANCES: usize = 5;
pub const DENSITY: [f64; SUBSTANCES] = [1580., 1250., 1720., 1840., 160.];
pub const FRESH: [C; SUBSTANCES] = [0xeeb466, 0x985531, 0xb55c3a, 0xa68b75, 0x6b4a2e];

/// An interval is a continuous portion of the original soil horizon.
/// Source cell, substance and the two limits distinguish even equal grains.
/// Only disturbed volumes need explicit intervals. Undisturbed horizons are
/// represented by the remaining contiguous part of their original column.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct Portion { pub start: u32, pub count: u32, pub source: u32, pub kind: u8 }
const _: () = assert!(size_of::<Portion>() == 16);

#[derive(Clone, Default, Debug)]
pub struct Mix { pub amount: [Units; SUBSTANCES], pub portions: Vec<Portion> }
/// Equality here compares measured component totals. The full spatial
/// partition is checked independently by the soil audit.
impl PartialEq for Mix { fn eq(&self, b: &Mix) -> bool { self.amount == b.amount } }
impl std::ops::AddAssign<&Mix> for Mix {
    fn add_assign(&mut self, b: &Mix) {
        for (a, b) in self.amount.iter_mut().zip(b.amount) { *a += b; }
        for &p in &b.portions { self.remember(p); }
    }
}
impl std::ops::AddAssign for Mix { fn add_assign(&mut self, b: Mix) { *self += &b; } }
impl std::ops::Add<&Mix> for &Mix {
    type Output = Mix;
    fn add(self, b: &Mix) -> Mix { let mut m = self.clone(); m += b; m }
}
impl std::ops::Add for Mix { type Output = Mix; fn add(mut self, b: Mix) -> Mix { self += &b; self } }
impl Mix {
    /// Measured components without provenance.
    pub fn of(amount: [Units; SUBSTANCES]) -> Mix { Mix { amount, portions: Vec::new() } }
    pub fn remember(&mut self, p: Portion) {
        if p.count == 0 { return; }
        if let Some(last) = self.portions.last_mut() {
            if last.source == p.source && last.kind == p.kind {
                if last.start.wrapping_add(last.count) == p.start { last.count = last.count.wrapping_add(p.count); return; }
                if p.start.wrapping_add(p.count) == last.start { last.start = p.start; last.count = last.count.wrapping_add(p.count); return; }
            }
        }
        self.portions.push(p);
    }
    /// Soil whose origin nature has blurred: the amount without an interval.
    pub fn blurred(&self) -> [Units; SUBSTANCES] {
        let mut rest = self.amount;
        for p in &self.portions { rest[p.kind as usize] -= p.count as Units; }
        rest
    }
    /// No component can have more intervals than material.
    pub fn accounted(&self) -> bool {
        let mut totals = [0; SUBSTANCES];
        for p in &self.portions {
            if p.kind as usize >= SUBSTANCES || p.count == 0 { return false; }
            totals[p.kind as usize] += p.count as Units;
        }
        totals.iter().zip(self.amount).all(|(&known, all)| known <= all)
    }
    #[inline] pub fn volume(&self) -> Units { self.amount.iter().sum() }
    pub fn kg(&self) -> f64 {
        let mut mass = 0.;
        for j in 0..SUBSTANCES { mass += self.amount[j] as f64 * DENSITY[j]; }
        mass / CUBIC_METRE
    }
    pub fn take(&mut self, requested: Units) -> Mix {
        let mut result = Mix::default();
        let mut total = self.volume();
        let mut n = total.min(requested);
        if n <= 0 { return result; }
        if n == total { return std::mem::take(self); }
        // Split by proportion, carrying the remainder to the last nonempty constituent.
        for i in 0..SUBSTANCES {
            if n <= 0 { break; }
            let available = self.amount[i];
            let moved = if total == n { available } else {
                // The product fits a word for any load that a tool can carry.
                n.checked_mul(available).map_or_else(|| (n as i128 * available as i128 / total as i128) as Units, |p| p / total)
            };
            result.amount[i] = moved;
            self.amount[i] -= moved;
            n -= moved;
            total -= available;
        }
        // Take the last exposed intervals first. At most one interval per
        // substance is split, even when several stones share a clod.
        if !self.portions.is_empty() {
            let mut left = result.amount;
            for layer in self.portions.iter_mut().rev() {
                let need = &mut left[layer.kind as usize];
                if *need == 0 { continue; }
                let moved = (*need).min(layer.count as Units) as u32;
                *need -= moved as Units;
                layer.count -= moved;
                result.remember(Portion { start: layer.start.wrapping_add(layer.count), count: moved, source: layer.source, kind: layer.kind });
            }
            self.portions.retain(|p| p.count != 0);
        }
        result
    }
    pub fn tint(&self) -> C {
        let mut color = V3::ZERO;
        for i in 0..SUBSTANCES { color += rgb(FRESH[i]) * self.amount[i] as f32; }
        hex(color / self.volume().max(1) as f32)
    }
    pub fn majority(&self) -> Substance {
        let mut best = 0;
        for i in 1..SUBSTANCES { if self.amount[best] < self.amount[i] { best = i; } }
        best as Substance
    }
}

/// The exposed material resisting a blow.
#[derive(Clone, Copy, Default, Debug)]
pub struct Layer { pub amount: Units, pub pressure: f32 }

/// Bedrock is outside the model. Initially the lower horizon is clay.
#[derive(Clone, Default, Debug)]
pub struct Column {
    pub subsoil: Units, pub top: Units, pub initial: Units,
    /// What lies over the soil of a wood, now and when the land was grown.
    pub litter: Units, pub strewn: Units,
    pub loose: Mix,
    pub skin: Substance,
    pub source: u32,
    pub area: f32, pub base: f32, pub moisture: f32, pub relief: f32,
    pub site: V2,
    pub color: C,
    pub start: i32, pub count: i32,
    pub fixed: bool,
}
impl Column {
    #[inline] pub fn volume(&self) -> Units { self.subsoil + self.top + self.litter + self.loose.volume() }
    /// Depth of soil that is gone. Roots reach through the litter, so losing that does them no harm.
    #[inline] pub fn uprooted(&self) -> f32 { self.metres(self.initial - self.strewn - self.top - self.subsoil) }
    /// The uppermost layer that nobody has moved.
    fn native(&self) -> (Substance, Units) {
        if self.litter != 0 { (LITTER, self.litter) } else if self.top != 0 { (self.skin, self.top) } else { (CLAY, self.subsoil) }
    }
    #[inline] pub fn metres(&self, v: Units) -> f32 { (v as f64 / (CUBIC_METRE * self.area as f64)) as f32 }
    #[inline] pub fn units(&self, h: f32) -> Units { ((h * self.area) as f64 * CUBIC_METRE).round() as Units }
    #[inline] pub fn offset(&self) -> f32 { self.metres(self.volume() - self.initial) }
    #[inline] pub fn elevation(&self) -> f32 { self.base + self.offset() }
    pub fn inventory(&self) -> Mix {
        let mut total = Mix::of(self.loose.amount);
        total.amount[LITTER as usize] += self.litter;
        total.amount[self.skin as usize] += self.top;
        total.amount[CLAY as usize] += self.subsoil;
        total
    }
    pub fn extract(&mut self, mut request: Units) -> Mix {
        if self.fixed || request <= 0 { return Mix::default(); }
        let mut moved = self.loose.take(request);
        request -= moved.volume();
        let l = self.litter.min(request);
        self.litter -= l;
        request -= l;
        moved.amount[LITTER as usize] += l;
        moved.remember(Portion { start: self.litter as u32, count: l as u32, source: self.source, kind: LITTER as u8 });
        let a = self.top.min(request);
        self.top -= a;
        moved.amount[self.skin as usize] += a;
        moved.remember(Portion { start: self.top as u32, count: a as u32, source: self.source, kind: self.skin as u8 });
        let b = self.subsoil.min(request - a);
        self.subsoil -= b;
        moved.amount[CLAY as usize] += b;
        moved.remember(Portion { start: self.subsoil as u32, count: b as u32, source: self.source, kind: CLAY as u8 });
        moved
    }
    pub fn cover(&self) -> Substance {
        if self.loose.volume() != 0 { self.loose.majority() } else { self.native().0 }
    }
    /// The exposed material can be a loose mixture, the native skin or
    /// a clay horizon. Compacted layers have a fixed depth scale and
    /// strength variation tied to the source column, independent of hits.
    pub fn bearing(&self) -> Layer {
        const DRY: [f32; SUBSTANCES] = [41000., 54000., 82500., 193000., 15000.];
        const THICKNESS: [f32; SUBSTANCES] = [0.003, 0.012, 0.009, 0.021, 0.006];
        const SCATTER: [f32; SUBSTANCES] = [0.06, 0.22, 0.16, 0.33, 0.30];
        let wet = 1. - 0.41 * self.moisture;
        let n = self.loose.volume();
        if n != 0 {
            let mut sum = 0f64;
            for k in 0..SUBSTANCES { sum += self.loose.amount[k] as f64 * DRY[k] as f64; }
            return Layer { amount: n, pressure: (sum / n as f64) as f32 * wet * 0.43 };
        }
        let (kind, left) = self.native();
        let k = kind as usize;
        if left == 0 { return Layer::default(); }
        let step = self.units(THICKNESS[k]).max(1);
        let row = (left - 1) / step;
        let bond = 1. + SCATTER[k] * (2. * random2(row as i32, kind as i32, self.source) - 1.);
        Layer { amount: left - row * step, pressure: DRY[k] * wet * bond }
    }
    pub fn repose(&self) -> f32 {
        // Higher slopes persist in cohesive material. Loose grains flow first.
        const DRY: [f32; SUBSTANCES] = [0.61, 0.82, 1.18, 0.74, 0.95];
        // Damp grains cling together. Soaked ones float apart.
        DRY[self.cover() as usize] + 0.33 * self.moisture - 1.9 * max(0., self.moisture - 0.74) + if self.loose.volume() != 0 { 0. } else { 0.18 }
    }
    pub fn albedo(&self) -> C {
        // The colour of a wood is that of its floor. Below it the soil shows.
        let soil = if self.strewn == 0 { self.color } else { mix_color(FRESH[self.skin as usize], self.color, smooth(0., 0.006, self.metres(self.litter))) };
        let mut tint = mix_color(FRESH[CLAY as usize], soil, if self.litter != 0 { 1. } else { smooth(0., 0.018, self.metres(self.top)) });
        let loose = self.loose.volume();
        if loose != 0 { tint = mix_color(tint, self.loose.tint(), smooth(0., 0.006, self.metres(loose))); }
        let disturbed = smooth(0., 0.034, self.offset().abs());
        let light = 1. + self.relief * 0.14;
        shade(tint, light * (1. - disturbed * (0.06 + 0.21 * self.moisture)))
    }
}
