pub use crate::forage_site::*;
pub use crate::inventory::*;
pub use crate::resource_geometry::*;
pub use crate::resource_mesh::*;
use crate::world::{World, shaping};
use std::sync::Weak;
/// IDs are stable across collection and restores. A spent cluster retains its
/// identity with zero quantity. Its terrain support and mesh are derived data.
#[derive(Clone, Default)]
pub struct Survival {
    pub inv: Inventory, pub nodes: Vec<Resource>, original: Vec<Vec<Weak<Artifact>>>, pub mesh: Mesh, pub revision: i32,
    geometry: ResourceGeometry, pending: usize, ground: Vec<V2>, last_bed: i32,
}
/// A single object within a resource cluster, found by a contacted face.
#[derive(Clone)]
pub struct SourceContact { pub id: i32, pub part: i32, pub first: i32, pub object: Option<ArtifactRef>, pub pose: shaping::Frame, pub embedded: bool }
impl Survival {
    pub const REACH: f32 = 2.76;
    pub fn remember(&mut self) { todo!() }
    pub fn untouched(&self, k: usize) -> bool { todo!() }
    /// `untouched(k)` with the node passed in, for a caller that has the list borrowed.
    pub fn untouched_node(&self, k: usize, node: &Resource) -> bool { todo!() }
    pub fn active(&self, id: i32) -> bool { todo!() }
    pub fn focus(&self, id: i32) -> V3 { todo!() }
    pub fn nearest(&self, p: V3, item: Item, tool: Item) -> i32 { todo!() }
    pub fn target(&self, eye: Eye, held: Item) -> i32 { todo!() }
    pub fn approach(&self, w: &World, id: i32) -> Eye { todo!() }
    pub fn guidance(&self, goal: Item) -> String { todo!() }
    pub fn lift_count(&self, node: &Resource) -> i32 { todo!() }
    pub fn can_lift(&self, node: &Resource) -> bool { todo!() }
    pub fn hint(&self, id: i32) -> String { todo!() }
    pub fn harvest(&mut self, id: i32, eye: Eye, held: Item) -> bool { todo!() }
    pub fn contact(&self, id: i32, face: i32) -> SourceContact { todo!() }
    pub fn replace(&mut self, hit: &SourceContact, remnant: Option<ArtifactRef>) -> bool { todo!() }
    pub fn drop_stock(&mut self, p: V3, objects: &Stock, direction: V2) -> i32 { todo!() }
    pub fn drop(&mut self, p: V3, object: ArtifactRef, direction: V2) -> i32 { todo!() }
    pub fn landed(&mut self, p: V3, object: &ArtifactRef, frame: &shaping::Frame, axis: V2) -> i32 { todo!() }
    pub fn discard(&mut self, p: V3, which: Stack, direction: V2) -> bool { todo!() }
    pub fn discard_id(&mut self, p: V3, id: u64, direction: V2) -> bool { todo!() }
    /// `visit(id, first, end)` vertex ranges that may touch the box.
    pub fn in_reach(&self, lo: V3, hi: V3, visit: impl FnMut(i32, i32, i32)) { todo!() }
    pub fn trace(&self, from: V3, to: V3, hit: &mut V3) -> bool { todo!() }
    // `world` must not be the owner. For `w.survival` itself use
    // `Survival::{seed_world, restore_world, update_world}(w)`.
    pub fn seed(&mut self, world: &World) { todo!() }
    pub fn restore(&mut self, world: &World) { todo!() }
    pub fn update(&mut self, world: &World) { todo!() }
    pub fn seed_world(w: &mut World) { todo!() }
    pub fn restore_world(w: &mut World) { todo!() }
    pub fn update_world(w: &mut World) { todo!() }
}
