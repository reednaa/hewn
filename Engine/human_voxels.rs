pub use crate::blood_art::*;
pub mod anatomy {
pub use crate::human_art::anatomy::*;
use super::{Mesh, V3};
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[repr(u32)]
pub enum Layer { Clothes, Anatomy, BloodView }
/// One local-space page table per section. A nonzero entry is an offset
/// into the same array, addressing an 8 x 8 x 8 block of two-mm cells.
/// Empty blocks consume one word. Interior tissue is queried procedurally
/// by the collision solver and does not require a dense render volume.
#[derive(Clone, Debug, Default)]
pub struct HumanVoxels { pub lower: V3, pub size: V3, pub data: Vec<u32>, pub occupied: i32 }
impl HumanVoxels {
    pub const PITCH: f32 = Human::PITCH;
    pub const TILE: i32 = 8;
    pub fn bake(&mut self, body: &Human, part: Part, layer: Layer, grasp: bool, source: &mut Mesh) { todo!() }
}
}
