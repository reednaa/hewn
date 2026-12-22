pub use crate::blood_art::*;
pub mod anatomy {
pub use crate::human::anatomy::*;
use super::Mesh;
use crate::world::shaping;
/// Build both views in the same section frames as the collision solver.
pub struct Figure<'a> { pub mesh: &'a mut Mesh, pub body: &'a Human, pub f: shaping::Frame }
impl<'a> Figure<'a> {
    pub fn new(mesh: &'a mut Mesh, body: &'a Human) -> Figure<'a> { Figure { mesh, body, f: Default::default() } }
    pub fn anatomy_view(&mut self, part: Part, shape: &Section) { todo!() }
    pub fn exterior(&mut self, part: Part, grasp: bool) { todo!() }
    pub fn moving(&mut self) { todo!() }
}
}
