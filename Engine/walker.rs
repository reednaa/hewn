pub use crate::world::*;

/// Movement is subdivided to keep the player footprint from tunnelling
/// through a post, door or basket. Vertical camera damping is independent.
#[derive(Clone, Copy, Debug, Default)]
pub struct Walker {
    pub stride: f32, pub step_distance: f32, pub crouch: f32, pub height: f32, pub speed: f32, pub brush_distance: f32,
    pub airborne: bool, pub right_foot: bool, pub swimming: bool,
    pub velocity: V2,
}
impl Walker {
    pub fn jump(&mut self, w: &World) { todo!() }
    pub fn advance(&mut self, w: &mut World, e: &mut Eye, axes: V2, sprint: bool, duck: bool, dt: f32) { todo!() }
}
