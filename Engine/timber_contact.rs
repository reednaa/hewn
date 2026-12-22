pub use crate::branch_strain::*;

/// A tapered limb axis with its radius at either end.
#[derive(Clone, Copy, Debug)]
pub struct TimberAxis { pub a: V3, pub b: V3, pub start: f32, pub end: f32, pub limb: i32 }
impl Default for TimberAxis { fn default() -> TimberAxis { TimberAxis { a: V3::ZERO, b: V3::ZERO, start: 0., end: 0., limb: -1 } } }
impl TimberAxis {
    #[inline] pub fn at(&self, t: f32) -> V3 { blend(self.a, self.b, t) }
    #[inline] pub fn radius(&self, t: f32) -> f32 { blend(self.start, self.end, t) }
    pub fn world(&self, pose: &shaping::Frame) -> TimberAxis { TimberAxis { a: pose.point(self.a), b: pose.point(self.b), ..*self } }
}

/// A narrow phase query carries the two actual tapered limb axes, and
/// enough information to deliver the opposite impulse to a second body.
#[derive(Clone, Copy, Debug)]
pub struct TimberNeighbor {
    pub own: TimberAxis, pub peer: TimberAxis,
    pub pose: shaping::Frame,
    pub resting: bool,
    /// Index of a loose body in the solver's `Peers`, or -1 for a rooted tree.
    pub body: i32,
}
impl Default for TimberNeighbor {
    fn default() -> TimberNeighbor { TimberNeighbor { own: TimberAxis::default(), peer: TimberAxis::default(), pose: shaping::Frame::default(), resting: false, body: -1 } }
}
impl TimberNeighbor {
    /// Parameters of the nearest points on both axes.
    pub fn closest(a: &TimberAxis, b: &TimberAxis) -> V2 {
        let (u, v, w) = (a.b - a.a, b.b - b.a, a.a - b.a);
        let (aa, bb, cc) = (dot(u, u), dot(u, v), dot(v, v));
        let (d, e) = (dot(u, w), dot(v, w));
        let determinant = aa * cc - bb * bb;
        let s = if determinant > aa * cc * 1.0e-6 { saturate((bb * e - cc * d) / determinant) } else { 0.5 };
        let t = saturate((bb * s + e) / cc);
        v2(saturate((bb * t - d) / aa), t)
    }
}
