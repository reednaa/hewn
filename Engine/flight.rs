pub use crate::archery::*;
pub use crate::cue::*;
pub use crate::edge_wear::*;
pub use crate::soil_impact::*;
use crate::archive::Archive;
use crate::error::Res;
use crate::world::{World, shaping};
/// Loose objects and arrows deliver their measured kinetic energy to a
/// contacted face. The object and its target share one energy budget.
/// Target-specific solvers determine what, if anything, comes loose.
pub struct FreeImpact;
impl FreeImpact {
    pub fn transfer(w: &mut World, hit: WoodImpact, area: f32, hard: bool) -> f32 { todo!() }
    pub fn arrow(w: &mut World, shaft: &mut Shaft, start: V3, end: V3) { todo!() }
}
/// A throw moves the selected record itself. A swept set of its unique
/// corners and long edge samples follows the rigid material frame through
/// the air, keeping each sample's original material and flake attachment.
#[derive(Clone, Default)]
pub struct Thrown {
    pub object: ArtifactRef, pub pose: shaping::Frame, pub velocity: V3, pub omega: V3, pub center: V3,
    pub age: f32, pub rebounds: i32, pub skin: StoneEdge, pub materials: Vec<u32>,
}
impl Thrown {
    /// At rest in the origin, with its contact skin fitted.
    pub fn new(object: ArtifactRef) -> Thrown { todo!() }
    pub fn fit(&mut self) { todo!() }
    pub fn launch(w: &mut World, eye: Eye, chosen: &ArtifactRef) -> Option<Thrown> { todo!() }
    pub fn step(&mut self, w: &mut World, dt: f32) -> bool { todo!() }
}
#[derive(Clone, Default)]
pub struct Airborne { pub moving: Vec<Thrown> }
impl Airborne {
    pub fn step(w: &mut World, dt: f32) { todo!() }
    pub fn archive(&mut self, ar: &mut Archive) -> Res { todo!() }
    pub fn draw(&self, out: &mut Mesh) { todo!() }
}
