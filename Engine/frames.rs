//! Rigid placements. `origin` and three orthonormal axes.
use crate::math::*;

#[derive(Clone, Copy, Debug, PartialEq)]
#[repr(C)]
pub struct Frame { pub origin: V3, pub x: V3, pub y: V3, pub z: V3 }
impl Default for Frame { #[inline] fn default() -> Self { Frame { origin: V3::ZERO, x: X, y: Y, z: Z } } }
impl Frame {
    #[inline(always)] pub fn new(origin: V3, x: V3, y: V3, z: V3) -> Frame { Frame { origin, x, y, z } }
    #[inline(always)] pub fn direction(&self, p: V3) -> V3 { (self.x * p.x).madd(self.y, p.y).madd(self.z, p.z) }
    #[inline(always)] pub fn point(&self, p: V3) -> V3 { self.origin.madd(self.x, p.x).madd(self.y, p.y).madd(self.z, p.z) }
}
#[inline] pub fn combined(a: &Frame, b: &Frame) -> Frame {
    Frame { origin: a.point(b.origin), x: a.direction(b.x), y: a.direction(b.y), z: a.direction(b.z) }
}
#[inline] pub fn inverse_point(f: &Frame, p: V3) -> V3 {
    let v = p - f.origin;
    v3(dot(v, f.x), dot(v, f.y), dot(v, f.z))
}
/// The same for a frame whose axes were stretched.
pub fn inverse_stretched(f: &Frame, p: V3) -> V3 {
    let v = p - f.origin;
    let (a, b, c) = (cross(f.y, f.z), cross(f.z, f.x), cross(f.x, f.y));
    v3(dot(v, a), dot(v, b), dot(v, c)) / dot(f.x, a)
}
#[inline] pub fn along(center: V3, axis: V3) -> Frame { along_ref(center, axis, X) }
/// `along` with an explicit reference for the roll.
pub fn along_ref(center: V3, axis: V3, mut reference: V3) -> Frame {
    let y = unit(axis);
    if dot(y, reference).abs() > 0.98 { reference = if y.z.abs() < 0.8 { Z } else { Y }; }
    let z = unit(cross(reference, y));
    Frame { origin: center, x: cross(y, z), y, z }
}
