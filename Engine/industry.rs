pub use crate::connections::*;
pub use crate::storage::*;
use crate::world::World;
use std::ops::{Deref, DerefMut};

/// A work site owns the components installed there, including incomplete builds.
/// Its origin is fixed by the first piece. Loose cargo is separate from the frame.
#[derive(Clone, Default)]
pub struct ProjectSite { pub p: V3, pub yaw: f32, pub parts: Stock }
impl ProjectSite {
    pub fn near(&self, eye: Eye) -> bool { todo!() }
    pub fn distance(&self, eye: Eye) -> f32 { todo!() }
    pub fn reclaim(&mut self, bag: &mut Inventory) -> bool { todo!() }
}
#[derive(Clone)]
pub struct Bloomery {
    pub site: ProjectSite,
    pub charge: Stock,
    pub fuel: i64, pub exhaust: i64,
    pub heat: f32, pub air: f32, pub soak: f32, pub elapsed: f32,
    pub lit: bool,
}
impl Deref for Bloomery { type Target = ProjectSite; fn deref(&self) -> &ProjectSite { &self.site } }
impl DerefMut for Bloomery { fn deref_mut(&mut self) -> &mut ProjectSite { &mut self.site } }
impl Default for Bloomery { fn default() -> Self { todo!() } }
impl Bloomery {
    pub const BILL: [Item; 5] = [Item::Stone, Item::Stone, Item::Stone, Item::Stick, Item::Cord];
    pub fn complete(&self) -> bool { todo!() }
    pub fn accepts(i: usize, a: &Artifact) -> bool { todo!() }
    pub fn reheating(&self) -> bool { todo!() }
    pub fn ready(&self) -> bool { todo!() }
    pub fn feed(&mut self, bag: &mut Inventory, obj: Option<ArtifactRef>) -> bool { todo!() }
    pub fn char_wood(&mut self, bag: &mut Inventory, obj: Option<ArtifactRef>) -> bool { todo!() }
    pub fn advance(&mut self, dt: f32) { todo!() }
    pub fn pump(&mut self) -> bool { todo!() }
    pub fn lump(source: u64, mg: i64, temp: f32, iron: bool) -> ArtifactRef { todo!() }
    pub fn tap(&mut self, bag: &mut Inventory) -> bool { todo!() }
    pub fn draw(&self, m: &mut Mesh) { todo!() }
}
#[derive(Clone, Default)]
pub struct Cart { pub site: ProjectSite, pub cargo: Stock, pub hitched: bool, pub spin: [f32; 2] }
impl Deref for Cart { type Target = ProjectSite; fn deref(&self) -> &ProjectSite { &self.site } }
impl DerefMut for Cart { fn deref_mut(&mut self) -> &mut ProjectSite { &mut self.site } }
impl Cart {
    pub const BILL: [Item; 6] = [Item::Stick, Item::Stick, Item::Stick, Item::Stick, Item::Cord, Item::Cord];
    pub fn accepts(i: usize, a: &Artifact) -> bool { todo!() }
    pub fn complete(&self) -> bool { todo!() }
    pub fn radius(&self, axle: usize) -> f32 { todo!() }
    pub fn width(&self) -> f32 { todo!() }
    pub fn span(&self) -> f32 { todo!() }
    pub fn limit(&self) -> i32 { todo!() }
    pub fn load(&mut self, bag: &mut Inventory, obj: Option<ArtifactRef>) -> bool { todo!() }
    /// Follow the player while hitched.
    pub fn shift(w: &mut World, eye: Eye, dt: f32) { todo!() }
    pub fn draw(&self, m: &mut Mesh) { todo!() }
}
#[derive(Clone, Default)]
pub struct Industry { pub hearth: Bloomery, pub cart: Cart, pub cooling: f32 }
impl Industry {
    pub fn advance(w: &mut World, eye: Eye, dt: f32) { todo!() }
    pub fn act(w: &mut World, eye: Eye, wagon: bool, action: i32, obj: Option<ArtifactRef>) -> String { todo!() }
}
