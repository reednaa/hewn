pub use crate::world::*;
use crate::error::Res;

/// Staging for deterministic captures and integration tests. Camera cuts
/// skip travel. Each interaction still checks aim, reach, tools and capacity.
pub struct FieldRun<'a> { pub w: &'a mut World, pub eye: Eye, pub visits: i32, pub working_line: f32 }
impl<'a> FieldRun<'a> {
    pub fn new(w: &'a mut World) -> FieldRun<'a> { let eye = w.camera(0.); FieldRun { w, eye, visits: 0, working_line: 0. } }
    pub fn require(&self, ok: bool, what: &str) -> Res { todo!() }
    pub fn quarry(&self) -> Eye { todo!() }
    pub fn building_view(&self) -> Eye { todo!() }
    pub fn wait(&mut self, seconds: f32) { todo!() }
    pub fn equip(&mut self, item: Item) -> Res { todo!() }
    pub fn craft(&mut self, item: Item, count: i32) -> Res { todo!() }
    pub fn face_source(&mut self, item: Item, tool: Item) -> Res<i32> { todo!() }
    pub fn collect(&mut self, item: Item, total: i32, tool: Item) -> Res { todo!() }
    pub fn start(&mut self) -> Res { todo!() }
    pub fn first_tools(&mut self) -> Res { todo!() }
    pub fn backpack(&mut self) -> Res { todo!() }
    pub fn stone(&mut self) -> Res { todo!() }
    pub fn supply(&mut self, part: HousePart) -> Res { todo!() }
    pub fn fit(&mut self) -> Res { todo!() }
    pub fn house(&mut self, count: i32) -> Res { todo!() }
    pub fn wood_view(&self, id: i32, limb: i32, s: f32) -> Option<Eye> { todo!() }
    pub fn body_of(&self, tree: u64, trunk: bool) -> i32 { todo!() }
    pub fn aim_section(&mut self, index: i32, length: f32, pass: i32) -> bool { todo!() }
    pub fn face_section(&mut self, tree: i32, length: f32) -> Res<i32> { todo!() }
    pub fn section(&mut self, tree: i32, length: f32) -> Res<i32> { todo!() }
    pub fn take_wood(&mut self, index: i32) -> Res<ArtifactRef> { todo!() }
    pub fn gather_brush(&mut self) -> Res { todo!() }
    pub fn lace(&mut self) -> Res<bool> { todo!() }
    pub fn cladding(&mut self) -> Res { todo!() }
    /// Rehearse the identical fixed-step edge sweep used by the hand.
    pub fn forecast(&self, at: Eye) -> WoodImpact { todo!() }
    pub fn cut_site(t: &Tree) -> V3 { todo!() }
    pub fn aim_blow(&mut self, id: i32, n: i32) -> bool { todo!() }
    pub fn aim_post(&mut self, a: &ArtifactRef, target: V3, pass: i32) -> bool { todo!() }
    pub fn chop(&mut self) -> Res { todo!() }
    pub fn weaken(&mut self, id: i32, first_pass: i32) -> Res { todo!() }
    pub fn settle(&mut self, tree: i32) -> Res { todo!() }
    pub fn fell(&mut self, footing: bool) -> Res<i32> { todo!() }
    pub fn fallen_view(&self, tree: i32, t: f32) -> Eye { todo!() }
    pub fn face_tree(&mut self, footing: bool) -> Res<i32> { todo!() }
}
