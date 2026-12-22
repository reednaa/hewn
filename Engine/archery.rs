pub use crate::contact::*;
pub use crate::human::*;
pub use crate::survival::*;
use crate::world::{World, shaping};
#[derive(Clone, Default)]
pub struct Shaft {
    pub point: V3, pub velocity: V3,
    /// A resting shaft keeps its incoming vector.
    pub impact: Impact,
    pub time: f32, pub object: ArtifactRef, pub drag: f32,
    /// Arm-local tip and orientation while lodged.
    pub anchor: V3, pub axis: V3, pub part: i32,
}
impl Shaft {
    pub fn new(point: V3, velocity: V3, object: ArtifactRef) -> Shaft { todo!() }
    pub fn lodge(&mut self, pose: &shaping::Frame, local: V3, kind: Impact) { todo!() }
    pub fn follow(&mut self, pose: &shaping::Frame) { todo!() }
}
#[derive(Clone)]
pub struct Archery {
    pub shafts: Vec<Shaft>, pub outside: Stock, pub shots: i32,
    pub bed: i32, pub structure: i32, pub trees: i32, pub nodes: i32, pub baskets: i32,
    pub drawing: bool, pub draw: f32, pub recoil: f32,
}
impl Default for Archery { fn default() -> Archery { todo!() } }
impl Archery {
    pub fn can_shoot(a: &Artifact) -> bool { todo!() }
    pub fn projectile(inv: &Inventory) -> Option<ArtifactRef> { todo!() }
    pub fn start(&mut self, inv: &Inventory, held: Item) -> bool { todo!() }
    pub fn cancel(&mut self) { todo!() }
    pub fn trace(w: &mut World, s: &mut Shaft, end: V3, previous: &shaping::Frame, release: bool) { todo!() }
    /// `trace` with a replacement for `World::arrow_impact`.
    pub fn trace_with(w: &mut World, s: &mut Shaft, end: V3, previous: &shaping::Frame, release: bool, on_impact: impl FnMut(&mut World, &mut Shaft, V3, V3)) { todo!() }
    pub fn incoming(w: &mut World) -> bool { todo!() }
    pub fn incoming_at(w: &mut World, custom_aim: V3, custom_direction: V3) -> bool { todo!() }
    pub fn fire(w: &mut World, eye: Eye, held: Item) -> bool { todo!() }
    pub fn target(&self, eye: Eye, inspecting: bool) -> i32 { todo!() }
    pub fn recover(&mut self, id: i32, inv: &mut Inventory) -> bool { todo!() }
    pub fn recheck(w: &mut World) { todo!() }
    pub fn step(w: &mut World, dt: f32, eye: Eye) { todo!() }
    pub fn render(&self, mesh: &mut Mesh) { todo!() }
}
