pub use crate::blood::*;
pub mod blood_art {
    use super::*;
    use crate::world::shaping;
    pub fn puncture(mesh: &mut Mesh, first: usize, frame: &shaping::Frame, hole: &BloodOpening) { todo!() }
    pub fn outside(mesh: &mut Mesh, flow: &Blood, frame: impl Fn(i32) -> shaping::Frame, cutaway: bool) { todo!() }
}
