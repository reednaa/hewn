//! What things are made of. Every law that asks for weight, strength, heat or
//! looks reads this one table.
use crate::mesh::*;
use crate::slicing::Fill;

/// Values at room temperature.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Substance {
    pub name: &'static str,
    /// Kilograms per cubic metre.
    pub density: f32,
    /// Resistance against a point that presses in, in pascals.
    pub hardness: f32,
    /// Joules to part a square metre, as worked by hand tools.
    pub fracture_energy: f32,
    pub friction: f32,
    /// Stiffness in pascals.
    pub modulus: f32,
    /// Tension that breaks it, in pascals.
    pub strength: f32,
    /// Joules that warm a kilogram by a degree, and watts through a metre for each degree.
    pub capacity: f32, pub conduction: f32,
    /// Kelvin at which it melts, chars or boils away.
    pub limit: f32,
    /// Colour of a fresh cut, its roughness and how metallic it looks.
    pub color: C, pub rough: f32, pub metal: f32,
}
const fn s(name: &'static str, density: f32, contact: [f32; 4], strength: f32, heat: [f32; 3], color: C, look: [f32; 2]) -> Substance {
    Substance { name, density, hardness: contact[0], fracture_energy: contact[1], friction: contact[2], modulus: contact[3], strength,
        capacity: heat[0], conduction: heat[1], limit: heat[2], color, rough: look[0], metal: look[1] }
}
/// Bloomery iron, as it has always been in this world.
pub const IRON: Substance = s("iron", 7850., [1.6e8, 18000., 0.47, 200.0e9], 3.0e8, [450., 60., 1811.], 0x9a9c9e, [0.45, 1.]);
pub const ROCK: Substance = s("rock", 2500., [6.0e7, 1260., 0.61, 60.0e9], 1.2e7, [790., 2.8, 1500.], 0x8f8a80, [0.9, 0.]);
pub const ORE: Substance = s("ore", 3900., [7.0e7, 1480., 0.61, 80.0e9], 1.4e7, [650., 6., 1840.], 0x7a4a38, [0.85, 0.]);
pub const SLAG: Substance = s("slag", 2800., [4.0e7, 860., 0.59, 48.0e9], 9.0e6, [800., 1.2, 1450.], 0x413c3b, [0.5, 0.]);
pub const CHARCOAL: Substance = s("charcoal", 290., [1.2e6, 125., 0.52, 1.0e9], 1.0e6, [1000., 0.1, 620.], 0x1d1b1a, [0.95, 0.]);
/// Pine. `Species::wood` scales it for the others.
pub const WOOD: Substance = s("wood", 420., [4.0e6, 460., 0.48, 9.0e9], 4.0e7, [1700., 0.14, 520.], 0xdfae72, [0.8, 0.]);
pub const PLANT: Substance = s("plant", 220., [2.0e5, 280., 0.72, 1.0e9], 8.0e6, [2500., 0.1, 500.], 0x9aa35a, [0.9, 0.]);
pub const CORD: Substance = s("cord", 360., [3.0e5, 560., 0.72, 1.4e9], 1.0e8, [1500., 0.06, 500.], 0xb79b6a, [0.95, 0.]);

/// Grey iron. It casts well, carries pressure and breaks without bending.
pub const CAST_IRON: Substance = s("cast iron", 7200., [2.0e8, 6500., 0.42, 110.0e9], 2.2e8, [500., 50., 1450.], 0x7e8082, [0.55, 1.]);
/// The steel of plates, hulls and shafts. `ShellMaterial::STEEL` is the same metal under a blast.
pub const STEEL_BAR: Substance = s("steel", 7850., [1.9e8, 300000., 0.42, 200.0e9], 5.5e8, [470., 45., 1750.], 0xb2b4b7, [0.30, 1.]);
pub const BRONZE: Substance = s("bronze", 8800., [9.0e7, 60000., 0.16, 105.0e9], 3.0e8, [380., 60., 1220.], 0xb98a4a, [0.32, 1.]);
pub const COPPER: Substance = s("copper", 8940., [5.0e7, 80000., 0.36, 120.0e9], 2.2e8, [385., 390., 1358.], 0xc1764e, [0.30, 1.]);
/// Fired clay, as in the insulator of a spark plug.
pub const CERAMIC: Substance = s("ceramic", 2400., [6.0e8, 30., 0.45, 70.0e9], 6.0e7, [850., 1.5, 1900.], 0xe9e3d6, [0.25, 0.]);
/// Liquid petrol. Its vapour is `gas::FUEL`.
pub const PETROL: Substance = s("petrol", 740., [0., 0., 0., 1.3e9], 0., [2220., 0.13, 390.], 0xcf9a3f, [0.05, 0.]);
/// Clay kneaded with chopped straw, which burns out and leaves it full of holes.
pub const DAUB: Substance = s("daub", 1200., [6.0e6, 90., 0.6, 2.0e9], 4.0e5, [1000., 0.3, 1650.], 0x895438, [0.95, 0.]);
pub const LEATHER: Substance = s("leather", 900., [2.0e6, 9000., 0.52, 1.0e8], 2.5e7, [1500., 0.15, 480.], 0x7a4e2c, [0.8, 0.]);
pub const RUBBER: Substance = s("rubber", 1150., [1.0e6, 8000., 0.8, 5.0e6], 1.5e7, [1900., 0.16, 520.], 0x24211f, [0.85, 0.]);

pub const ALL: [Substance; 17] = [IRON, ROCK, ORE, SLAG, CHARCOAL, WOOD, PLANT, CORD, CAST_IRON, STEEL_BAR, BRONZE, COPPER, CERAMIC, PETROL, DAUB, LEATHER, RUBBER];
pub fn named(name: &str) -> Option<&'static Substance> { ALL.iter().find(|s| s.name == name) }

impl Substance {
    /// Surface tag for a piece of this, at its own temperature in kelvin.
    pub fn attrs(&self, kelvin: f32) -> u32 { worked(self.rough, self.metal, (kelvin - 700.) / 1500.) }
    /// A fresh cut through it. Saw marks scatter light, so even dark iron looks pale.
    pub fn cut(&self) -> Fill {
        if self.metal == 0. { return self.fill(293.); }
        Fill { color: shade(self.color, 1.28), attrs: worked(max(self.rough, 0.5), 0.35 * self.metal, 0.) }
    }
    pub fn fill(&self, kelvin: f32) -> Fill { Fill { color: self.color, attrs: self.attrs(kelvin) } }
}

#[cfg(test)]
mod checks {
    use super::*;
    #[test]
    fn steel_is_one_metal() {
        let shell = engine::shell::ShellMaterial::STEEL;
        assert_eq!((STEEL_BAR.density, STEEL_BAR.modulus, STEEL_BAR.strength), (shell.density, shell.modulus, shell.flow));
    }
    #[test]
    fn names_are_unique() { for s in &ALL { assert!(std::ptr::eq(named(s.name).unwrap(), named(s.name).unwrap()) && ALL.iter().filter(|o| o.name == s.name).count() == 1); } }
}
