pub use crate::connections::*;
pub mod work {
    use super::*;
    pub use crate::connections::work::*;
    /// Existing hand motions have different effects when the workpiece can flow.
    pub fn forging_verb(op: Op) -> &'static str { todo!() }
    #[derive(Clone, Copy, Debug, Default)]
    pub struct Forging { pub contact: V3, pub normal: V3, pub along: V3, pub across: V3, pub radius: f32, pub spread: f32, pub pressure: f32 }
    impl Forging {
        pub fn new(a: &Artifact, hammer: Option<&Artifact>, step: &Step) -> Forging { todo!() }
        pub fn draw(&self, m: &mut Mesh, a: &Artifact) { todo!() }
        pub fn strike(&self, a: &ArtifactRef, tool: Option<&ArtifactRef>, step: &Step) -> Result { todo!() }
    }
}
