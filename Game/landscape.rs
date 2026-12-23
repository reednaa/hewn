use crate::math::*;
pub use crate::world_generator::*;
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct Landscape { pub scene: i32, pub island: i32, pub study: bool, pub revision: i32, pub terrain: Option<Arc<WorldGenerator>> }
impl Default for Landscape { fn default() -> Self { Landscape { scene: 0, island: 1, study: false, revision: WorldSpec::REVISION, terrain: None } } }
impl Landscape {
    pub fn generate(&mut self, seed: u64) { self.generate_on(seed, Default::default()); }
    pub fn generate_on(&mut self, seed: u64, ground: crate::arena::Ground) {
        let mut g = WorldGenerator::revised(seed, self.revision);
        // A river through a battle would drown one side of it.
        if ground != Default::default() { (g.region, g.flow, g.ground) = (Region::Heath, 0., ground); }
        g.generate();
        self.terrain = Some(Arc::new(g));
    }
    #[inline] pub fn path(&self, z: f32) -> f32 {
        match self.scene {
            1 => (z * 0.41 - 0.91).sin() * 1.41 - 0.54,
            2 => (0.37 * z - 1.22).sin() * 1.68 + 0.36,
            _ => (z * 0.32).sin() * 1.45 - 0.4,
        }
    }
    pub fn cove_height(&self, x: f32, z: f32) -> f32 {
        let edge = z + 0.8 * (0.6 * x).sin() + 1.7 * (0.16 * x).sin();
        let mut h = 0.20 * edge + 0.76 * smooth(3., 10., edge);
        h += smooth(2., 11., (x - self.path(z)).abs()) * smooth(-5., 7., z) * (3. * fbm(x * 0.18, z * 0.2) + 0.35);
        h += smooth(-1., 6., z) * 0.75 * (fbm(0.38 * x, 0.38 * z) - 0.5);
        h += 0.065 * (noise(2.5 * x, 2.5 * z, 7) - 0.5);
        h = max(h, -3.5);
        let mut inlet = -2. + 6.8 * gauss(x + 7., z + 28., 11., 7.) + 2.6 * (fbm(x * 0.2, z * 0.2) - 0.5);
        if self.island == 1 && !self.study { inlet -= 7. * smooth(6.71, 3.23, (x + 6.8).abs()); }
        h = max(h, inlet);
        max(h, -3. + 11. * gauss(x - 18., z + 7., 8., 13.) + 3.3 * (fbm(x * 0.21, z * 0.18) - 0.4))
    }
    #[inline] pub fn brook(&self, x: f32) -> f32 { -2.43 + 1.68 * (x * 0.27 + 0.4).sin() }
    pub fn mill_height(&self, x: f32, z: f32) -> f32 {
        let river = self.brook(x);
        let distance = (z - river).abs() - 2.97 - 0.41 * (x * 0.81).sin();
        let bed = 0.387 * min(2.75, distance) + 0.278 * (noise(x, z, 7) - 0.48);
        let rise = smooth(1.3, 14., distance);
        let edge = smooth(1., 8., min(12., (x - self.path(z)).abs()));
        let mut h = bed + rise * (1.18 + edge * (1.1 + 1.25 * fbm(x * 0.38, z * 0.39)));
        h += smooth(2., 14., -z - 8.) * (6. + 12. * fbm(x * 0.12, z * 0.12));
        h += smooth(11., 24., x.abs()) * (2. + 5.2 * noise(x * 0.09, z * 0.1, 7));
        if z < 0. {
            h = blend(h, 0.7 + 0.06 * noise(x, z, 7), smooth(4.7, 2.9, (x - 3.64).abs()) * smooth(3.83, 1.93, (z + 5.83).abs()));
        }
        h
    }
    pub fn tarn_height(&self, x: f32, z: f32) -> f32 {
        let shore = z + 1.1 * (x * 0.49).sin() + 0.9 * (x * 0.68).cos();
        let bank = 0.214 * shore + smooth(2., 11., shore) * 1.02;
        let detail = fbm(0.26 * x, 0.27 * z) - 0.5;
        let mut h = max(-2.1, bank + 0.58 * detail);
        h += smooth(2., 12., (x - self.path(z)).abs()) * smooth(-4., 8., z) * (1.6 + detail * 3.7);
        let fall = 12.5 * gauss(x + 10., z + 23., 8., 5.7);
        let ridge = 18. * gauss(x + 21., z + 24., 7.9, 11.) + 10. * gauss(x - 18., z + 15., 6.2, 11.);
        h = max(h, max(fall, ridge) - 2.78 + detail * 3.4);
        let chute = smooth(4.3, 2.8, (x + 8.17).abs()) * smooth(-20.55, -19.33, z) * smooth(-9., -14., z);
        blend(h, -1.4 + 0.44 * detail, chute)
    }
    #[inline] pub fn height(&self, x: f32, z: f32) -> f32 {
        if let Some(t) = &self.terrain { return t.height(v2(x, z)); }
        match self.scene { 2 => self.tarn_height(x, z), 1 => self.mill_height(x, z), _ => self.cove_height(x, z) }
    }
    pub fn tint(&self, x: f32, z: f32, y: f32) -> C {
        if let Some(t) = &self.terrain { return t.tint(v2(x, z), y); }
        let r = fbm(0.85 * x, 0.85 * z);
        let mut sand = smooth(1.23, 0.51, y + (r - 0.5) * 1.5);
        if z > 0. {
            let offset = (x - self.path(z)).abs() + (r - 0.5) * if self.study { 1.2 } else { 2. };
            let opening = if self.study { 1. } else { 0.44 + 0.55 * noise(0.5 * x, 0.63 * z, 7) };
            sand = max(sand, opening * smooth(1.48, 0.27, offset));
        }
        let mut green = mix_color(0x5a8c49, 0xc6cc55, r * 1.2);
        let mut pale = mix_color(0xc98954, 0xffe9aa, r);
        if self.scene == 2 {
            green = mix_color(0x105653, 0x67cb8d, r);
            pale = mix_color(0x83575b, 0xffcda2, r);
        }
        if self.scene == 1 {
            green = mix_color(0x61432e, 0xd6a437, r);
            pale = mix_color(0x6f4333, 0xe4ad61, r);
            if y < 0.33 { pale = mix_color(0x80624c, 0xdca669, r); }
        }
        shade(mix_color(green, pale, sand), 0.95 + 0.09 * noise(7. * x, 7. * z, 7))
    }
}
