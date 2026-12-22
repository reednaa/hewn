pub use crate::forearm::*;
pub use crate::timber_dynamics::*;
pub mod anatomy {
pub use crate::circulation::anatomy::*;
pub use crate::player_physics::anatomy::*;
use super::{Blood, BloodDrop, Eye, Forearm, V3};
use crate::world::shaping;
use std::collections::BTreeMap;
pub struct Target { pub label: &'static str, pub part: Part, pub at: V3, pub behind: bool }
pub const TARGET_COUNT: i32 = 33;
pub const TARGETS: [Target; TARGET_COUNT as usize] = [const { Target { label: "", part: 0, at: V3::ZERO, behind: false } }; TARGET_COUNT as usize];
pub type Pose = [shaping::Frame; PARTS];
#[derive(Clone, Copy, Debug)]
pub struct Passage { pub initial: f32, pub energy: f32, pub part: i32, pub anchor: V3, pub spent: [f32; PARTS], pub center: [V3; PARTS] }
#[derive(Clone)]
pub struct Human {
    pub active: bool, pub practice: bool, pub inspect: bool, pub inside: bool,
    pub target: i32, pub orbit: f32, pub zoom: f32, pub vascular: bool,
    pub fluid: Blood, pub circuit: Circulation, pub physics: PlayerPhysics,
    pub view: Eye, pub pose: Pose, pub previous: Pose,
    pub stride: f32, pub moving: f32, pub crouch: f32, pub reach: f32, pub breath: f32, pub blood: f32, pub internal: f32, pub effort: f32,
    /// Tissue damage is local and persistent. The same fibre can only
    /// lose its remaining strength once, even across multiple sections.
    pub wounds: BTreeMap<i32, f32>, pub fibres: BTreeMap<i32, f32>, pub lost: [[f64; TISSUES]; PARTS],
    pub last_part: i32, pub last_tissue: i32, pub priority: i32,
}
impl Default for Human { fn default() -> Human { todo!() } }
impl Human {
    pub const PITCH: f32 = Forearm::PITCH;
    pub fn site(id: i32) -> V3 { todo!() }
    pub fn address(part: Part, p: V3) -> i32 { todo!() }
    pub fn damage(&mut self, id: i32, t: Tissue, fraction: f32) { todo!() }
    pub fn function(&self, part: Part, t: Tissue, budget: f32) -> f32 { todo!() }
    pub fn sight(&self, i: usize) -> f32 { todo!() }
    pub fn pump(&self) -> f32 { todo!() }
    pub fn lungs(&self) -> f32 { todo!() }
    pub fn alert(&self) -> f32 { todo!() }
    pub fn motor(&self) -> f32 { todo!() }
    pub fn limb(&self, p: Part) -> f32 { todo!() }
    pub fn grip(&self, i: usize) -> f32 { todo!() }
    pub fn leg(&self, i: usize) -> f32 { todo!() }
    pub fn pace(&self) -> f32 { todo!() }
    pub fn draw(&self) -> f32 { todo!() }
    pub fn vision(&self) -> f32 { todo!() }
    pub fn leak(&self, cavity: bool) -> f32 { todo!() }
    pub fn openings(&mut self) { todo!() }
    pub fn advance(&mut self, dt: f32, pulling: bool) { todo!() }
    pub fn status(&self) -> &'static str { todo!() }
    pub fn mark(&self) -> V3 { todo!() }
    pub fn camera(&self) -> Eye { todo!() }
    pub fn place(&mut self, eye: Eye, left: V3, right: V3, hold: f32) { todo!() }
    pub fn start(&mut self, eye: Eye, trial: bool) { todo!() }
    pub fn transfer(&mut self, path: &Passage, velocity: V3, kg: f32) { todo!() }
    pub fn contact(&self, next: &mut V3, drop: &mut BloodDrop, dt: f32) { todo!() }
    pub fn sweep(&mut self, start: V3, end: V3, fraction: f32, edge: f32, enter: impl FnMut(f32) -> f32) -> Passage { todo!() }
}
}
