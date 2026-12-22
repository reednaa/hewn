pub use crate::forearm::*;
pub mod anatomy {
    pub use crate::anatomy::anatomy::*;
    use crate::blood::*;
    pub fn circulation() -> &'static BloodGrid { todo!() }
    pub fn skin_normal(part: Part, p: V3) -> V3 { todo!() }
}
