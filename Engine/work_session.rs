pub use crate::world::*;
pub mod work {
    use super::*;
    pub use crate::world::work::*;
    pub use crate::forging::work::*;
    #[derive(Clone, Debug, Default)]
    pub struct Attempt { pub changed: bool, pub complete: bool, pub id: u64, pub message: String }
    pub fn site_at(w: &World, eye: Eye) -> V3 { todo!() }
    /// The preview and the physical fracture start from the same guide.
    pub fn cut_offset(a: &Artifact, s: &Step, n: V3) -> f32 { todo!() }
    pub fn shape(a: &ArtifactRef, b: Option<&ArtifactRef>, s: &Step) -> Result { todo!() }
    /// `target` and `tool` are identities, or 0 to choose automatically.
    pub fn perform(w: &mut World, eye: Eye, s: &Step, target: u64, tool: u64, following: bool, selected: &[Option<ArtifactRef>]) -> Attempt { todo!() }
}
