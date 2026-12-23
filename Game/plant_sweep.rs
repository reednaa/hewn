pub use crate::contact::*;
pub use crate::shaping::*;
use crate::stroke::{Motion, StoneEdge};

/// Air speed falls off in the boundary layer near the ground. Detached
/// leaves and grass sample the same gust in the same part of the world.
pub fn plant_wind(p: V3, time: f32, clearance: f32) -> V3 {
    let gust = (p.x * 0.84 + p.z * 0.37 + time * 1.51).sin() + 0.48 * (p.z * 1.6 + time * 2.39 + p.y).sin();
    v3(0.46, 0., 0.24) * (saturate(clearance * 3.) * (0.52 + gust))
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SweepRay { pub a: V3, pub b: V3, pub velocity: V3 }
#[derive(Clone, Copy, Debug)]
pub struct SweepHit { pub point: V3, pub push: V3, pub velocity: V3, pub at: f32, pub pressure: f32 }
impl Default for SweepHit {
    fn default() -> Self { SweepHit { point: V3::ZERO, push: V3::ZERO, velocity: V3::ZERO, at: 2., pressure: 0. } }
}
impl SweepHit { #[inline] pub fn valid(&self) -> bool { self.at <= 1. } }

/// The same swept contact is available to flexible vegetation and its
/// detached litter. A hand, boot or stem has a radius. A sharp tool uses
/// the actual paths of its working vertices up to the first hard contact.
#[derive(Clone, Debug, Default)]
pub struct PlantSweep {
    pub path: Vec<SweepRay>,
    pub bounds: shaping::Extents,
    pub radius: f32,
    pub sharp: bool,
    pub energy: f32, pub spent: f32,
    pub bent: i32, pub torn: i32,
}
impl PlantSweep {
    #[inline] pub fn near(&self, lo: V3, hi: V3) -> bool { !lo.gt(self.bounds.hi).any() && !hi.lt(self.bounds.lo).any() }
    pub fn add(&mut self, a: V3, b: V3, velocity: V3) {
        self.path.push(SweepRay { a, b, velocity });
        self.bounds.add(vmin(a, b) - self.radius);
        self.bounds.add(vmax(a, b) + self.radius);
    }
    pub fn sweep(&mut self, tool: &StoneEdge, from: &shaping::Frame, to: &shaping::Frame, dt: f32, stop: f32, driven: bool) {
        if !(dt > 0. && stop > 0.) { return; }
        self.sharp = driven && tool.hard && tool.cutting > 0.08;
        self.radius = if self.sharp { 0. } else { 0.003 };
        for &sample in &tool.samples {
            let a = from.point(sample);
            let d = to.point(sample) - a;
            let velocity = d / dt;
            if driven && tool.mode == Motion::Standard && dot(velocity, from.x) <= 0. { continue; }
            let speed = length(velocity);
            if speed < 0.15 { continue; }
            self.energy = max(self.energy, 0.5 * tool.kg * sq(speed));
            self.add(a, a + d * stop, velocity);
        }
    }
    /// Closest points of two finite segments. Clamping on just one line
    /// would miss an impact on the short side of a tapered leaf.
    pub fn closest(a: V3, b: V3, c: V3, d: V3) -> V2 {
        let (u, v, w) = (b - a, d - c, a - c);
        let (uu, vv, uv) = (dot(u, u), dot(v, v), dot(u, v));
        let (uw, vw) = (dot(u, w), dot(v, w));
        let ratio = |n: f32, d: f32| if d > 1.0e-15 { saturate(n / d) } else { 0. };
        let t = ratio(uv * vw - vv * uw, uu * vv - uv * uv);
        let s = ratio(vw + t * uv, vv);
        v2(ratio(s * uv - uw, uu), s)
    }
    pub fn triangle(&self, a: V3, b: V3, c: V3, result: &mut SweepHit) {
        let (lo, hi) = (vmin(a, vmin(b, c)), vmax(a, vmax(b, c)));
        if !self.near(lo, hi) { return; }
        let u = b - a;
        let tri = ContactTriangle::new(a, b, c, 0);
        if length_squared(tri.normal) < 1.0e-21 { return; }
        let n = unit(tri.normal);
        let radius = self.radius;
        for ray in &self.path {
            if vmin(ray.a, ray.b).gt(hi + radius).any() || vmax(ray.a, ray.b).lt(lo - radius).any() { continue; }
            let d = ray.b - ray.a;
            let mut t = 1f32;
            if tri.trace(ray.a, d, &mut t) {
                if !result.valid() || t < result.at || result.pressure < radius {
                    let dir = if dot(n, ray.velocity) < 0. { -n } else { n };
                    *result = SweepHit { point: ray.a + d * t, push: dir * radius, velocity: ray.velocity, at: t, pressure: radius };
                }
                continue;
            }
            if radius <= 0. { continue; }
            let mut offer = |time: f32, q: V3| {
                let delta = q - (ray.a + time * d);
                let d2 = length_squared(delta);
                if d2 >= sq(radius - result.pressure) { return; }
                let size = d2.sqrt();
                let contact = radius - size;
                let normal = if size > 0.00001 { delta / size } else { unit(ray.velocity) };
                *result = SweepHit { point: q, push: normal * contact, velocity: ray.velocity, at: time, pressure: contact };
            };
            for (time, p) in [(0f32, ray.a), (1., ray.b)] {
                let q = p - n * dot(p - a, n);
                if dot(cross(u, q - a), n) >= 0. && dot(cross(c - b, q - b), n) >= 0. && dot(cross(a - c, q - c), n) >= 0. { offer(time, q); }
            }
            for (tail, end) in [(c, a), (a, b), (b, c)] {
                let st = Self::closest(ray.a, ray.b, tail, end);
                offer(st.x, blend(tail, end, st.y));
            }
        }
    }
}
