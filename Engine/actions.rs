pub use crate::archery::*;
pub use crate::edge_wear::*;
pub use crate::flight::*;
pub use crate::forearm_art::*;
pub use crate::hauling::*;
pub use crate::housing::*;
pub use crate::human_art::*;
pub use crate::soil_impact::*;
pub use crate::tool::*;
use crate::world::{World, shaping};
pub const BELT: [Item; 5] = [Item::Count, Item::Axe, Item::Pick, Item::Bow, Item::Spade];
pub fn slot_for(item: Item) -> i32 { todo!() }
#[derive(Clone)]
pub struct Actions {
    pub held: Item, pub motion: Motion, pub grip: V3, pub quarter: i32, pub estimates: bool,
    pub bow: Archery, pub airborne: Airborne, pub haul: Hauling,
    pub remainder: f64, pub swing: f32, pub notice: f32, pub repeating: bool, pub hit: bool,
    pub message: String, pub edge: StoneEdge, pub impact_phase: f32,
    pub previous_eye: Eye, pub impact_eye: Eye, pub cues: Vec<Cue>,
}
/// These ray tests can visit a very dense notch. Keep their results
/// separate from text, inventory and tool state, which can change
/// between frames without moving the camera or any solid.
#[derive(Clone)]
pub struct HintTargets { pub body: i32, pub resource: i32, pub tree: i32, pub sight: ForestHit }
impl HintTargets {
    /// -1 is a real query result when there is no target.
    pub const UNTESTED: i32 = -2;
}
impl Default for HintTargets { fn default() -> HintTargets { todo!() } }
impl Default for Actions { fn default() -> Actions { todo!() } }
impl Actions {
    pub const PERIOD: f32 = 0.53;
    pub const CONTACT: f32 = 0.55 * Actions::PERIOD;
    pub fn striking(&self) -> bool { todo!() }
    pub fn drawing_tool(&self) -> bool { todo!() }
    pub fn use_object(w: &mut World, object: &ArtifactRef, how: Motion, hand: V3) -> bool { todo!() }
    /// Show a message for the usual 2.2 seconds.
    pub fn flash(&mut self, text: impl Into<String>) { todo!() }
    pub fn flash_for(&mut self, text: impl Into<String>, length: f32) { todo!() }
    pub fn sound(&mut self, cue: Cue) { todo!() }
    pub fn release(&mut self) { todo!() }
    pub fn clear_swing(&mut self) { todo!() }
    pub fn equip(w: &mut World, item: Item) -> bool { todo!() }
    pub fn unlash(w: &mut World, joint: &ArtifactRef) -> bool { todo!() }
    pub fn craft(w: &mut World, item: Item) -> bool { todo!() }
    pub fn set_down(w: &mut World, e: Eye) -> bool { todo!() }
    /// `chosen` is a specimen id, or zero for the first of its kind.
    pub fn discard(w: &mut World, e: Eye, amount: Stack, chosen: u64) -> bool { todo!() }
    pub fn build_mode(w: &mut World) -> bool { todo!() }
    pub fn build(w: &mut World, e: Eye, remove: bool) -> bool { todo!() }
    pub fn visible(w: &World, e: Eye, point: V3) -> bool { todo!() }
    pub fn resource(w: &World, e: Eye) -> i32 { todo!() }
    pub fn downed(w: &World, e: Eye) -> ForestHit { todo!() }
    pub fn downed_at(w: &World, e: Eye, hit: &ForestHit) -> ForestHit { todo!() }
    pub fn tree(w: &World, e: Eye) -> i32 { todo!() }
    pub fn tree_at(w: &World, e: Eye, sight: &ForestHit) -> i32 { todo!() }
    pub fn embedded(w: &World, e: Eye) -> i32 { todo!() }
    pub fn harvest(w: &mut World, id: i32, e: Eye) -> bool { todo!() }
    pub fn cast(w: &mut World, e: Eye, chosen: Option<&ArtifactRef>) -> bool { todo!() }
    pub fn mount(w: &mut World) { todo!() }
    pub fn turn_face(w: &mut World, delta: i32) -> bool { todo!() }
    pub fn display_phase(&self) -> f32 { todo!() }
    pub fn use_(w: &mut World, e: Eye) -> bool { todo!() }
    pub fn release_use(w: &mut World, e: Eye) { todo!() }
    pub fn recover_chip(w: &mut World, eye: Eye, quiet: bool) -> bool { todo!() }
    pub fn interact(w: &mut World, e: Eye) -> bool { todo!() }
    pub fn interpolate(a: Eye, b: Eye, t: f32) -> Eye { todo!() }
    pub fn contact_at(w: &World, e: Eye, start: f32, end: f32, from: Option<Eye>) -> WoodImpact { todo!() }
    pub fn loosen(w: &mut World, a: &ArtifactRef, pose: &shaping::Frame, hit: &WoodImpact, energy: f32) { todo!() }
    pub fn resource_strike(w: &mut World, hit: WoodImpact, load: &EdgeContact) { todo!() }
    pub fn strike(w: &mut World, e: Eye, start: f32, end: f32) { todo!() }
    pub fn hint_body(w: &World, e: Eye, target: &mut HintTargets) -> i32 { todo!() }
    pub fn hint_resource(w: &World, e: Eye, target: &mut HintTargets) -> i32 { todo!() }
    pub fn hint(w: &World, e: Eye, cached: Option<&mut HintTargets>) -> String { todo!() }
    pub fn update(w: &mut World, eye: Eye, dt: f64) { todo!() }
    pub fn retract(w: &World, e: Eye, phase: f32, time: f32) -> f32 { todo!() }
    pub fn draw(w: &mut World, eye: Eye) { todo!() }
}
