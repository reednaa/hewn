pub use crate::contact::*;
pub use crate::gear::*;
use crate::world::shaping;

/// One occupied cell of a `BloodGrid`.
#[derive(Clone, Copy, Debug)]
pub struct BloodCell { pub p: V3, pub part: i32, pub trunk: bool }
/// Blood is coarser than the 2 mm tissue lattice. Each occupied cell
/// carries the same volume. Addresses stay in the moving part's frame.
#[derive(Clone, Debug, Default)]
pub struct BloodGrid { pub cells: Vec<BloodCell>, pub pitch: f32 }
#[derive(Clone, Copy, Debug, Default)]
pub struct BloodOpening { pub part: i32, pub p: V3, pub n: V3, pub feed: V3, pub area: f32, pub weight: f32 }
#[derive(Clone, Copy, Debug, Default)]
pub struct BloodDrop { pub part: i32, pub p: V3, pub v: V3, pub mouth: V3, pub normal: V3, pub travel: f32, pub age: f32, pub jet: f32, pub seed: u32, pub film: bool }
#[derive(Clone, Copy, Debug, Default)]
pub struct BloodSpot { pub p: V3, pub units: i32 }
/// Opening, transit through disrupted tissue, detached flight and rest are
/// distinct states. A clot of blood cannot be in two of them at once.
#[derive(Clone, Debug, Default)]
pub struct Blood {
    pub holes: Vec<BloodOpening>, pub drops: Vec<BloodDrop>, pub spots: Vec<BloodSpot>,
    /// One of `Blood::{RELEASED, WET, TRAPPED}` per packet.
    pub state: Vec<u8>,
    pub remaining: i32, pub inside: i32, pub prior: i32,
    pub out_due: f32, pub in_due: f32, pub beat: f32,
    pub dirty: bool, pub serial: u32,
}
impl Blood {
    pub const RELEASED: u8 = 0;
    pub const WET: u8 = 1;
    pub const TRAPPED: u8 = 2;
    pub fn outside(&self) -> i32 { todo!() }
    pub fn escaped(&self) -> i32 { todo!() }
    pub fn ml(&self, units: i32) -> i32 { todo!() }
    pub fn pulse(&self) -> f32 { todo!() }
    pub fn init(&mut self, grid: &BloodGrid, reserve: f32, cavity: f32) { todo!() }
    pub fn open(&mut self, part: i32, p: V3, normal: V3, amount: f32) { todo!() }
    pub fn connect(&mut self, part: i32, p: V3, weight: f32) { todo!() }
    pub fn random(seed: u32) -> f32 { todo!() }
    #[allow(clippy::too_many_arguments)]
    pub fn advance(&mut self, grid: &BloodGrid, dt: f32, pressure: f32, external: f32, cavity: f32, cavity_part: i32, cavity_at: V3, reserve: &mut f32) { todo!() }
    /// `frame(part, previous)` places a section. `contact` may deflect a drop.
    pub fn step<W: ContactWorld + ?Sized>(&mut self, w: &W, dt: f32, frame: impl Fn(i32, bool) -> shaping::Frame, contact: impl FnMut(&mut V3, &mut BloodDrop)) { todo!() }
}
