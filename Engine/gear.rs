pub use crate::inventory::*;
pub use crate::mesh::*;
pub use crate::stroke::*;

pub mod gear {
    use super::*;
    use crate::world::{shaping, workshop};

    pub struct BowHold { pub frame: shaping::Frame, pub nock: V3, pub aim: V3 }
    pub fn arrow(mesh: &mut Mesh, object: &Artifact, tip: V3, direction: V3) { todo!() }
    /// `arrow` with an explicit sideways reference.
    pub fn arrow_facing(mesh: &mut Mesh, object: &Artifact, tip: V3, direction: V3, right: V3) { todo!() }
    pub fn grasp(g: &mut Mesh, eye: Eye, grip: V3, along: V3, left: bool) { todo!() }
    #[allow(clippy::too_many_arguments)]
    pub fn bow_hold(eye: Eye, weapon: &Artifact, draw: f32, recoil: f32, clock: f32, arrowhead: Option<&ArtifactRef>, draw_hand: bool,
        bent: Option<&mut Mesh>, full_body: bool) -> BowHold { todo!() }
    #[allow(clippy::too_many_arguments)]
    pub fn bow(g: &mut Mesh, eye: Eye, weapon: &Artifact, draw: f32, recoil: f32, clock: f32, arrowhead: Option<&ArtifactRef>, draw_hand: bool, show_hand: bool) { todo!() }
    pub fn stone_tool(g: &mut Mesh, eye: Eye, tool: &Artifact, edge: &StoneEdge, phase: f32, time: f32, pull: f32) { todo!() }
}
