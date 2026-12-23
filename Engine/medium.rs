//! What surrounds a moving body. A game supplies this at every position, so
//! flight, falling and drag never assume a particular planet.
use crate::math::*;

/// Uniform acceleration, fluid and carrier around one point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Medium {
    /// Acceleration in metres per second squared.
    pub gravity: V3,
    /// Kilograms per cubic metre. Zero in a vacuum.
    pub density: f32,
    /// Ambient pressure in pascals.
    pub pressure: f32,
    /// Motion of the ground, hull or air that carries the point.
    pub carrier: Carrier,
}
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Carrier { pub origin: V3, pub velocity: V3, pub spin: V3 }
impl Carrier {
    pub fn at(&self, p: V3) -> V3 { self.velocity + cross(self.spin, p - self.origin) }
}
impl Medium {
    pub const STANDARD_AIR: f32 = 1.225;
    /// Negative zeros leave the other components untouched to the last bit.
    pub const EARTH: Medium = Medium {
        gravity: v3(-0., -9.81, -0.), density: Self::STANDARD_AIR, pressure: 101325.,
        carrier: Carrier { origin: V3::ZERO, velocity: V3::ZERO, spin: V3::ZERO },
    };
    pub const VACUUM: Medium = Medium { gravity: V3::ZERO, density: 0., pressure: 0., carrier: Self::EARTH.carrier };
    /// Scale for drag that was measured in ordinary air.
    #[inline] pub fn thickness(&self) -> f32 { self.density / Self::STANDARD_AIR }
    /// Direction away from the pull of gravity, if there is any.
    pub fn up(&self) -> Option<V3> { (length_squared(self.gravity) > 1e-6).then(|| -unit(self.gravity)) }
}
impl Default for Medium { fn default() -> Medium { Medium::EARTH } }
