pub use crate::field_run::*;
use crate::error::Res;

/// Reproducible camera positions only. Every swing, crack, release and
/// landing goes through the same fixed-step player actions as a live run.
#[derive(Clone, Copy, Debug)]
pub struct ImpactStudy {
    pub player: Eye,
    pub site: V3, pub normal: V3, pub edge_point: V3, pub foundation: V3,
    pub swings: i32, pub tree: i32,
    pub clock: f32,
}
impl Default for ImpactStudy {
    fn default() -> Self {
        ImpactStudy { player: Eye::default(), site: V3::ZERO, normal: V3::ZERO, edge_point: V3::ZERO, foundation: V3::ZERO, swings: 0, tree: -1, clock: 0. }
    }
}
impl ImpactStudy {
    pub fn has(name: &str) -> bool { matches!(name, "knap" | "scar" | "worn" | "fresh" | "ruin" | "pickwood" | "post" | "struck") }
    pub fn start(&mut self, w: &mut World, name: &str) -> Res { todo!() }
    pub fn frame(&mut self, w: &mut World, name: &str, t: f32, dt: f32) -> Eye { todo!() }
}
