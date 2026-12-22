pub use crate::inventory::*;
pub use crate::math::*;
pub struct Sprite { pub data: [C; Sprite::N * Sprite::N] }
impl Sprite {
    pub const N: usize = 20;
    pub fn new(kind: Item) -> Sprite { todo!() }
    pub fn pixel(&self, x: i32, y: i32) -> C { todo!() }
}
