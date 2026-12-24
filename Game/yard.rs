//! Ground and timber for heavy work: a level pavement of dressed stone and a
//! gallows of oak that carries sheaves. Any machine can stand on one and hang
//! its load from the other.
use crate::machines::stone_block;
use crate::world::World;
use engine::frames::Frame;
use engine::grain::{Grain, Species, Stock};
use engine::math::*;
use engine::mesh::*;

/// A squared beam with the grain of the tree it was sawn from.
pub fn beam(m: &mut Mesh, a: V3, b: V3, wide: f32, deep: f32, seed: u32) {
    let d = unit(b - a);
    let side = unit(cross(if d.y.abs() > 0.9 { Z } else { Y }, d));
    let up = cross(d, side);
    let first = m.v.len();
    let tone = 0.94 + 0.12 * random2(seed as i32, 3, 9);
    let (n, bevel) = ((distance(a, b) / 0.25).ceil() as i32, 0.007);
    // Edges are planed off, and hewn faces are never quite flat.
    let (w, h) = (0.5 * wide, 0.5 * deep);
    let rim = [(w - bevel, -h), (w, bevel - h), (w, h - bevel), (w - bevel, h), (bevel - w, h), (-w, h - bevel), (-w, bevel - h), (bevel - w, -h)];
    let at = |i: i32, k: usize| {
        let (x, y) = rim[k & 7];
        let wander = 0.0025 * (random2(i * 5 + (k as i32 & 7) / 2, seed as i32, 21) - 0.5);
        blend(a, b, i as f32 / n as f32) + side * (x + wander) + up * (y + wander)
    };
    for i in 0..n { for k in 0..8 { m.quad(at(i, k), at(i, k + 1), at(i + 1, k + 1), at(i + 1, k), shade(0xb98a55, tone), HANDLE); } }
    for (i, end) in [(0, -1.), (n, 1.)] {
        let mid = blend(a, b, i as f32 / n as f32);
        for k in 0..8 { let (p, q) = (at(i, k), at(i, k + 1)); if end > 0. { m.tri(mid, p, q, shade(0xc79a62, tone), HANDLE); } else { m.tri(mid, q, p, shade(0xc79a62, tone), HANDLE); } }
    }
    // The heart of the tree runs beside the beam, so its faces show long rings.
    let heart = side * (0.5 * wide * (random2(seed as i32, 7, 4) - 0.2)) + up * (0.62 * deep);
    let stock = Stock::grown(a - heart, b - heart, seed as f32 * 1.7 % 5., Species::Oak, Grain::girth(1.1 * max(wide, deep)));
    for v in &mut m.v[first..] { stock.mark(v); }
}

/// Level ground of dressed stone, from `low` to `high` along x and z of `at`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pavement { pub at: Frame, pub low: V2, pub high: V2 }
impl Pavement {
    pub fn covers(&self, p: V2, margin: f32) -> bool {
        let d = v3(p.x - self.at.origin.x, 0., p.y - self.at.origin.z);
        let q = v2(dot(d, self.at.x), dot(d, self.at.z));
        q.x > self.low.x - margin && q.x < self.high.x + margin && q.y > self.low.y - margin && q.y < self.high.y + margin
    }
}

impl World {
    /// Add something that stays to the scenery. The surfaces that blows have
    /// opened in the rock keep their place at the end of it.
    fn furnish(&mut self, build: impl FnOnce(&mut World)) {
        self.stone_damage.open_end(&mut self.props);
        build(self);
        self.stone_damage.close_end(&mut self.props);
        self.scenery_changed();
    }
    /// Lay a level pavement. `at` is the middle of its top. Grass under it
    /// goes, and nothing grows on it later. Trees that stand there stay.
    pub fn pave(&mut self, at: &Frame, low: V2, high: V2, flags: (i32, i32), seed: u32) { self.furnish(|w| w.flags(at, low, high, flags, seed)); }
    fn flags(&mut self, at: &Frame, low: V2, high: V2, flags: (i32, i32), seed: u32) {
        let size = v2((high.x - low.x) / flags.0 as f32, (high.y - low.y) / flags.1 as f32);
        for i in 0..flags.0 { for j in 0..flags.1 {
            // Every second row starts half a flag later.
            let r = |k: i32| random2(i * 31 + k, j, seed) - 0.5;
            let mid = v2(low.x + (i as f32 + 0.5) * size.x, low.y + (j as f32 + 0.5) * size.y);
            // Each one stands on firm ground, however far down that is.
            let corners = [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)].map(|(a, b)| { let p = at.point(v3(mid.x + a * size.x, 0., mid.y + b * size.y)); at.origin.y - self.ground(p.x, p.z) });
            let deep = max(0.24, corners.into_iter().fold(0f32, f32::max) + 0.12);
            // A flag on top, and rougher blocks in courses under it.
            let courses = max(1, ((deep - 0.16) / 0.30).round() as i32);
            let mut y = 0.006 * r(1);
            for k in 0..=courses {
                let high = if k == 0 { 0.16 } else { (deep - 0.16) / courses as f32 };
                let slip = if k == 0 { V2::ZERO } else { v2(r(k * 3 + 5), r(k * 3 + 6)) * 0.03 };
                let block = stone_block(v3(size.x - 0.012, high - 0.008, size.y - 0.012), 8, seed + (i * 17 + j + 131 * k) as u32, shade(0x9a9488, 1. - 0.05 * min(k, 2) as f32));
                shaping_into(&mut self.props, &block, &Frame { origin: at.point(v3(mid.x + slip.x, y - 0.5 * high, mid.y + slip.y)), ..*at });
                y -= high;
            }
        } }
        let ground = Pavement { at: *at, low, high };
        let middle = at.point(v3(0.5 * (low.x + high.x), 0., 0.5 * (low.y + high.y)));
        self.bed.nearby_mut(middle.xz(), 0.5 * length(high - low) + 0.2, |bed, id| { let c = &mut bed.cells[id as usize]; if ground.covers(c.site, 0.) { c.fixed = true; } });
        self.paved.push(ground);
        self.plots.keep_off(&ground);
        self.structure_revision = -1;
    }
    /// Two posts on sills with a beam across, braced both ways. `span` gives
    /// the posts along x, `height` the underside of the beam.
    pub fn gallows(&mut self, at: &Frame, span: V2, z: f32, height: f32, seed: u32) { self.furnish(|w| w.frame(at, span, z, height, seed)); }
    fn frame(&mut self, at: &Frame, span: V2, z: f32, height: f32, seed: u32) {
        let p = |x: f32, y: f32, z: f32| at.point(v3(x, y, z));
        let m = &mut self.props;
        let (post, tie) = (0.17, 0.12);
        beam(m, p(span.x - 0.30, height + 0.11, z), p(span.y + 0.30, height + 0.11, z), 0.17, 0.22, seed);
        for (k, (x, s)) in [(span.x, 1.), (span.y, -1.)].into_iter().enumerate() {
            let k = seed + 10 * k as u32;
            beam(m, p(x, 0.07, z - 0.72), p(x, 0.07, z + 0.72), 0.17, 0.14, k + 1);
            beam(m, p(x, 0.14, z), p(x, height, z), post, post, k + 2);
            for f in [-1., 1.] { beam(m, p(x, 0.12, z + 0.62 * f), p(x, 0.95, z + 0.06 * f), tie, tie * 0.8, k + 3 + (f > 0.) as u32); }
            beam(m, p(x + 0.06 * s, height - 0.62, z), p(x + 0.66 * s, height + 0.02, z), tie * 0.8, tie, k + 5);
        }
        for x in [span.x, span.y] { let q = p(x, 0., z); self.solid(q.xz(), 0.14, 0.12); }
    }
    /// After `props` changed: contacts, shadows and the picture follow.
    pub fn scenery_changed(&mut self) {
        self.stone_damage.revision += 1;
        self.index_rocks();
        self.update_cover();
    }
}
fn shaping_into(out: &mut Mesh, src: &Mesh, f: &Frame) { crate::shaping::shaping::rigid(out, src, f); }
