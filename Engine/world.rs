pub use crate::actions::*;
pub use crate::backdrop::*;
pub use crate::buildings::*;
pub use crate::forest::*;
pub use crate::headland::*;
pub use crate::home::*;
pub use crate::housing::*;
pub use crate::impact_estimate::*;
pub use crate::industry::*;
pub use crate::landscape::*;
pub use crate::mill::*;
pub use crate::mower_mesh::*;
pub use crate::plants::*;
pub use crate::stone_contact::*;
pub use crate::stone_damage::*;
pub use crate::storage::*;
pub use crate::surface_index::*;
pub use crate::survival::*;
pub use crate::tarn::*;
pub use crate::tool_mesh::*;
pub use crate::understory::*;
pub use crate::valley::*;
pub use crate::water::*;
pub use crate::wildlife::*;
pub use crate::windfall::*;
use crate::error::Res;
use std::cell::{Cell, Ref, RefCell};

#[derive(Clone, Copy, Debug)]
pub struct Support { pub p: V2, pub radius: f32, pub tree: i32 }

/// Dereferences to its `Landscape`. Write `w.base.scene` where another
/// field of the world is already borrowed.
pub struct World {
    pub base: Landscape,
    pub spawn: Eye,
    pub water: WaterSystem,
    pub land: Mesh,
    pub props: Mesh,
    pub bed: Bed,
    pub tool: Shovel,
    pub meadow: Meadow,
    pub litter: Litter,
    pub forest: Forest,
    pub wildlife: Wildlife,
    pub rock_index: ContactIndex,
    pub stone_contact: StoneContact,
    pub stone_damage: StoneDamage,
    pub survival: Survival,
    pub housing: Housing,
    pub home: Home,
    pub industry: Industry,
    pub storage: Storage,
    pub arm: Forearm,
    pub body: anatomy::Human,
    /// Additional poses in the crowd trial.
    pub figures: Vec<anatomy::Human>,
    pub actions: Actions,
    pub notebook: work::Notebook,
    pub structure_revision: i32,
    built: RefCell<SurfaceIndex>,
    built_stamp: Cell<Option<i32>>,
    /// Defer structural edits until the solver has released its references
    /// to the moving timber array. A collapsing post may add new bodies.
    pub frame_hit: WoodImpact,
    pub support_mask: Vec<V2>,
    pub anchor_cells: Vec<i32>,
    pub anchor_stone: Vec<bool>,
    pub trunks: Vec<Support>,
    /// Rendering mask is kept apart from the physics supports. Covering
    /// plants with a floor cannot create loose fibre or destroy soil.
    pub support_revision: i32,
    pub covered: Vec<i32>,
    pub aim: AimCache,
    pub rock_revision: i32,
    pub moving: Mesh,
    pub style: BedStyle,
    pub lights: [V3; 6],
    pub sun: V3,
}
impl std::ops::Deref for World { type Target = Landscape; #[inline(always)] fn deref(&self) -> &Landscape { &self.base } }
impl std::ops::DerefMut for World { #[inline(always)] fn deref_mut(&mut self) -> &mut Landscape { &mut self.base } }
impl Default for World { fn default() -> World { World::new() } }
impl World {
    pub fn new() -> World { todo!() }
    pub fn water_depth(&self, p: V2) -> f32 { todo!() }
    /// Triangles of the standing structure, refreshed when the housing changed.
    pub fn structure_index(&self) -> Ref<'_, SurfaceIndex> { todo!() }
    /// `add(point, normal, gap, face)` for the nearest solid face in reach.
    pub fn timber_solids(&self, p: V3, radius: f32, add: impl FnMut(V3, V3, f32, i32)) { todo!() }
    pub fn timber_house(&mut self, hit: &TimberStrike, face: i32) { todo!() }
    pub fn finish_timber(&mut self) { todo!() }
    pub fn anchor_support(&self, anchor: u32) -> V2 { todo!() }
    pub fn sync_anchors(&mut self) { todo!() }
    pub fn index_rocks(&mut self) { todo!() }
    pub fn strike_stone(&mut self, hit: &StoneStrike) -> StoneEffect { todo!() }
    pub fn arrow_impact(&mut self, s: &mut Shaft, start: V3, end: V3) { todo!() }
    pub fn timber_contact(&mut self, hit: &TimberStrike, rock: bool) { todo!() }
    pub fn available(&self, p: V2) -> bool { todo!() }
    pub fn clearing(&self, p: V2) -> bool { todo!() }
    pub fn solid(&mut self, p: V2, radius: f32, collision: f32) { todo!() }
    /// The mesh that receives a tree: a workable specimen or fixed scenery.
    pub fn tree(&mut self, p: V3, h: f32, lock: f32, radius: f32) -> &mut Mesh { todo!() }
    pub fn update_cover(&mut self) { todo!() }
    pub fn anchor(&mut self, start: usize, p: V2) -> Res { todo!() }
    pub fn slide_rock(&self, p: V2, previous: V2, ground_height: f32) -> V2 { todo!() }
    pub fn constrain(&self, p: V2, previous: V2, lift: f32) -> V2 { todo!() }
    pub fn floor(&self, p: V2) -> f32 { todo!() }
    pub fn sweep_plants(&mut self, edge: &StoneEdge, a: &shaping::Frame, b: &shaping::Frame, dt: f32, solid: &mut WoodImpact, driven: bool) -> f32 { todo!() }
    pub fn shaft_plants(&mut self, shaft: &mut Shaft, from: V3, to: V3) { todo!() }
    pub fn part_leaves(&mut self, base: V3, height: f32, velocity: V3) { todo!() }
    pub fn brush_foot(&mut self, at: V3, ahead: V2, pace: f32, drop: f32) { todo!() }
    pub fn step_on_soil(&mut self, p: V2, ahead: V2, pace: f32, landing: f32) { todo!() }
    pub fn step(&mut self, eye: Eye, dt: f64) { todo!() }
    pub fn ground(&self, x: f32, z: f32) -> f32 { todo!() }
    pub fn grass_camera(&self, f: f32) -> Eye { todo!() }
    pub fn camera(&self, t: f32) -> Eye { todo!() }
    pub fn build(&mut self, caps: Option<&mut dyn TerrainCaps>) -> Res { todo!() }
}
