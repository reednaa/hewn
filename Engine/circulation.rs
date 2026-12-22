pub use crate::forearm::*;
pub mod anatomy {
pub use crate::body_blood::anatomy::*;
use super::*;
pub type Lane = usize;
#[derive(Clone, Debug, Default)]
pub struct Channel { pub packets: Vec<u16>, pub capacity: i32, pub rest: f32, pub pressure: f32, pub displacement: f32, pub leak: f32, pub internal: f32 }
impl Channel { pub fn fill(&self) -> f32 { todo!() } }
#[derive(Clone, Copy, Debug)]
pub struct Edge { pub from: usize, pub to: usize, pub conductance: f32, pub remainder: f32 }
#[derive(Clone, Copy, Debug, Default)]
pub struct Pool { pub part: i32, pub at: V3, pub units: i32 }
/// A packet is a conserved volume, independent of the detail used for drawing.
/// Each packet has exactly one owner until it leaves the circulation. Pressure
/// is in game units. Each edge integrates fractional packet flux between ticks.
#[derive(Clone, Debug)]
pub struct Circulation {
    pub channels: [Channel; Circulation::COUNT], pub edges: Vec<Edge>, pub trapped: Vec<Pool>,
    pub rate: f32, pub output: f32, pub return_flow: f32, pub beats: i32,
}
impl Default for Circulation { fn default() -> Circulation { todo!() } }
impl Circulation {
    pub const ARTERIAL: Lane = 0;
    pub const CAPILLARY: Lane = 1;
    pub const VENOUS: Lane = 2;
    pub const LEFT: usize = 3 * PARTS;
    pub const RIGHT: usize = Self::LEFT + 1;
    pub const LUNG_L: usize = Self::RIGHT + 1;
    pub const LUNG_R: usize = Self::LUNG_L + 1;
    pub const COUNT: usize = Self::LUNG_R + 1;
    pub const fn node(part: Part, lane: Lane) -> usize { part * 3 + lane }
    pub fn init(&mut self, blood: &Blood) { todo!() }
    pub fn pump(&mut self, blood: &mut Blood, dt: f32, strength: f32, effort: f32, lost: &[[f64; TISSUES]; PARTS]) { todo!() }
}
}
