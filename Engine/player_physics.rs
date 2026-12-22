pub use crate::forearm::*;
pub use crate::timber_dynamics::*;
pub mod anatomy {
pub use crate::anatomy::anatomy::*;
use super::{TimberDynamics, V3};
use crate::world::{World, shaping};
#[derive(Clone, Default)]
pub struct Segment { pub motion: TimberDynamics, pub offset: shaping::Frame }
pub type Frames = [shaping::Frame; PARTS];
/// A driven rigid body for each anatomical section. Walking and aiming
/// supply the unloaded frames. Dynamics produces the displacement from them.
#[derive(Clone, Default)]
pub struct PlayerPhysics { pub segments: Vec<Segment>, pub falling: bool }
impl PlayerPhysics {
    pub const PARENT: [i32; PARTS] = [1, 2, 3, 4, -1, 2, 2, 5, 6, 7, 8, 4, 4, 11, 12, 13, 14];
    pub fn fit(&mut self) { todo!() }
    pub fn attachment(part: Part) -> V3 { todo!() }
    pub fn impact(&mut self, part: Part, pose: &shaping::Frame, local: V3, impulse: V3, work: f32, speed: f32) { todo!() }
    pub fn step(&mut self, w: &World, pose: &mut Frames, dt: f32, limp: bool) { todo!() }
}
}
