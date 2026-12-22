pub use crate::world::*;
use crate::error::{Error, FastMap, FastSet, Res};
use std::path::Path;

pub type Bytes = Vec<u8>;
pub const MAX_SIZE: usize = 192 * 1024 * 1024;
pub const GENERATED_MAGIC: i32 = 0x48575631;
#[track_caller]
pub fn check(ok: bool) -> Res {
    if ok { return Ok(()); }
    Err(Error(format!("Damaged or incompatible save at {}", std::panic::Location::caller().line())))
}
pub fn world_seed(bytes: &[u8]) -> Option<u64> { todo!() }
/// A plain value in the save. Reading replaces it, writing appends it.
pub trait Value { fn archive(&mut self, ar: &mut Archive) -> Res; }
/// `fields!(ar; a.b, c, d)` archives each place in order.
#[macro_export]
macro_rules! fields { ($ar:expr; $($place:expr),* $(,)?) => { $( $crate::archive::Value::archive(&mut $place, $ar)?; )* }; }
pub use crate::fields;

/// One schema for both directions. `reading` selects the direction, so a
/// field cannot be written and read in a different order.
pub struct Archive<'a> {
    pub src: &'a [u8],
    pub out: Bytes,
    pub cursor: usize,
    pub version: i32,
    pub reading: bool,
    pub generated: bool,
    library: FastMap<u64, Option<ArtifactRef>>,
    held: FastSet<u64>,
    parents: FastSet<u64>,
}
impl<'a> Archive<'a> {
    pub fn writer() -> Archive<'a> { todo!() }
    pub fn reader(src: &'a [u8]) -> Archive<'a> { todo!() }
    pub fn value<T: Value>(&mut self, v: &mut T) -> Res { v.archive(self) }
    pub fn expect(&mut self, reference: i32) -> Res { todo!() }
    pub fn list<T: Default>(&mut self, a: &mut Vec<T>, maximum: usize, fields: impl FnMut(&mut Archive<'a>, &mut T) -> Res) -> Res { todo!() }
    pub fn pose(&mut self, p: &mut shaping::Frame) -> Res { todo!() }
    pub fn geometry(&mut self, m: &mut Mesh) -> Res { todo!() }
    /// A reference can occur many times in the history of a split. Exactly
    /// one object definition is written for each identity. `None` is only
    /// valid while reading.
    pub fn specimen(&mut self, entry: &mut Option<ArtifactRef>) -> Res { todo!() }
    pub fn stock(&mut self, items: &mut Stock, limit: usize) -> Res { todo!() }
    pub fn scene(&mut self, w: &mut World, eye: &mut Eye, clock: &mut f32) -> Res { todo!() }
}
pub fn checksum(bytes: &[u8]) -> u32 { todo!() }
pub fn capture(w: &mut World, eye: Eye, time: f32) -> Res<Bytes> { todo!() }
/// Always read into an independently generated world. A bad file cannot
/// partially replace the live world, camera or renderer buffers.
pub fn resume(fresh: &mut World, eye: &mut Eye, time: &mut f32, bytes: &[u8]) -> Res { todo!() }
pub fn load(path: &Path) -> Res<Bytes> { todo!() }
pub fn store(path: &Path, data: &[u8]) -> Res { todo!() }
