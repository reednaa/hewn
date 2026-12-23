//! What a wide land shows beyond the part that has grown: a light sheet of
//! ground, and a simple shape for every tree, bush and boulder that will
//! stand there. Each shape comes from the record of the real thing, so it has
//! the same place, height, spread and colour as what replaces it up close.
use crate::ecology::{Ecology, Stem};
use crate::geometry::Geometry;
use crate::error::Res;
use crate::metal::{DeviceRef, Draw, EncoderRef};
use crate::plots::{Plots, SIDE};
use crate::visibility::{Bounds, Cluster, Frustum};
use crate::work_ranges::work_each;
use crate::world::*;
use treeparts::Species;

/// Side of a block of ground in metres. A block is drawn either as one sheet
/// or as the pages that lie on it.
pub const BLOCK: i32 = 40;
/// Bushes and boulders are drawn this far away.
const SMALL: f32 = 170.;

#[derive(Default)]
pub struct FarLand {
    ground: Geometry,
    pub blocks: Vec<Cluster>,
    plants: Geometry,
    /// Trees of each plot, its bushes, and its boulders.
    plots: Vec<[Cluster; 3]>,
    /// Whether the real plants and the real boulders are there instead.
    hidden: Vec<[bool; 2]>,
}

fn leaf(m: &mut Mesh, a: V3, b: V3, c: V3, heart: V3, tint: C, low: f32, high: f32) {
    let first = m.v.len();
    m.tri(a, b, c, tint, LEAF);
    // The faces are few, so the light follows the crown as a whole.
    for v in &mut m.v[first..] {
        let p = v.pos();
        v.normal = Vertex::encode(unit(unit(p - heart) + Y * 0.25));
        v.albedo = shade(tint, blend(0.68, 1.12, saturate((p.y - low) / max(0.1, high - low))));
    }
}
/// A lump with a ragged outline between two heights.
fn lump(m: &mut Mesh, r: &mut RNG, foot: V3, low: f32, high: f32, radius: f32, sides: usize, tint: C) {
    let turn = r.f() * TAU;
    let ring = |r: &mut RNG, h: f32, wide: f32| -> Vec<V3> {
        (0..sides).map(|k| foot + radial(turn + (k as f32 + 0.5 * (h > 0.5) as i32 as f32) * TAU / sides as f32) * (radius * wide * r.range(0.8, 1.16)) + Y * blend(low, high, h + r.range(-0.05, 0.05))).collect()
    };
    let (a, b) = (ring(r, 0.27, 0.93), ring(r, 0.68, 0.84));
    let (base, top) = (foot + Y * low, foot + Y * high);
    let heart = foot + Y * blend(low, high, 0.42);
    let (lo, hi) = (foot.y + low, foot.y + high);
    for k in 0..sides {
        let n = (k + 1) % sides;
        leaf(m, base, a[n], a[k], heart, tint, lo, hi);
        leaf(m, a[k], a[n], b[k], heart, tint, lo, hi);
        leaf(m, a[n], b[n], b[k], heart, tint, lo, hi);
        leaf(m, b[k], b[n], top, heart, tint, lo, hi);
    }
}
fn stem(m: &mut Mesh, foot: V3, height: f32, wide: f32, tint: C) {
    let ring = |y: f32, r: f32| [0, 1, 2].map(|k| foot + radial(k as f32 * TAU / 3.) * r + Y * y);
    let (a, b) = (ring(-0.3, wide), ring(height, wide * 0.4));
    for k in 0..3 { let n = (k + 1) % 3; m.quad(a[n], a[k], b[k], b[n], tint, HANDLE); }
}
pub(crate) fn tree(m: &mut Mesh, t: &Stem, y: f32, tint: C) {
    let mut r = RNG::new(t.seed ^ 0xfa7);
    let (foot, h) = (up(t.p, y), t.height);
    let wide = 0.024 * h;
    let bark = match t.species { Species::Birch => 0xd8d2c4, Species::Pine => 0x8d6a4c, Species::Fir => 0x5b4636, _ => 0x5f5140 };
    if t.dead { stem(m, foot, h * 0.85, wide, 0x857a6b); return; }
    match t.species {
        Species::Fir | Species::Pine => {
            // Skirts of boughs, each narrower than the one below. A pine
            // starts higher up and is looser.
            let pine = t.species == Species::Pine;
            let (open, taper, reach) = match (pine, h > 4.) { (true, true) => (0.34, 0.5, 1.15), (true, false) => (0.16, 0.6, 1.05), _ => (0.1, 0.72, 0.95) };
            stem(m, foot, h * (open + 0.3), wide, bark);
            let span = 1. - open;
            for k in 0..3 {
                let s = k as f32 / 3.;
                let low = h * (open + span * 0.88 * s);
                let tip = h * min(1., open + span * (0.52 + 0.8 * s));
                let spread = max(0.13 * h, t.crown * reach) * (1. - taper * s);
                let turn = r.f() * TAU;
                let rim: Vec<V3> = (0..7).map(|i| foot + radial(turn + i as f32 * TAU / 7.) * (spread * r.range(0.62, 1.2)) + Y * (low + r.range(-0.045, 0.045) * h)).collect();
                for i in 0..7 { leaf(m, rim[(i + 1) % 7], rim[i], foot + Y * tip, foot + Y * low, tint, foot.y + h * open * 0.6, foot.y + h); }
            }
        }
        _ => {
            let open = if h > 3. { 0.24 } else { 0.08 };
            stem(m, foot, h * (open + 0.25), wide, bark);
            lump(m, &mut r, foot, h * open, h, max(0.17 * h, t.crown * 1.2), 6, tint);
        }
    }
}
fn boulder(m: &mut Mesh, g: &WorldGenerator, p: V2, size: f32) {
    let mut r = RNG::new(hash32((p.x * 100.) as i32 as u32 ^ ((p.y * 100.) as i32 as u32).rotate_left(16)));
    let foot = up(p, g.height(p) - 0.25 * size);
    let turn = r.f() * TAU;
    let rim: Vec<V3> = (0..5).map(|k| foot + radial(turn + k as f32 * TAU / 5.) * (size * r.range(0.8, 1.2))).collect();
    let top: Vec<V3> = rim.iter().map(|&q| foot + (q - foot) * 0.55 + Y * (size * r.range(0.85, 1.2))).collect();
    let tint = shade(0xa39c8d, r.range(0.85, 1.1));
    for k in 0..5 {
        let n = (k + 1) % 5;
        m.quad(rim[k], top[k], top[n], rim[n], tint, HIGHLAND);
        if k > 0 && k < 4 { m.tri(top[0], top[k + 1], top[k], tint, HIGHLAND); }
    }
}
/// The ground of one block, with a skirt that hides the step to its finer
/// neighbours.
fn sheet(g: &WorldGenerator, low: V2) -> Mesh {
    const N: usize = 16;
    let step = BLOCK as f32 / N as f32;
    let mut m = Mesh::default();
    let points: Vec<(V3, u32, C)> = (0..(N + 1) * (N + 1)).map(|k| {
        let p = low + v2((k % (N + 1)) as f32, (k / (N + 1)) as f32) * step;
        let h = |x: f32, z: f32| g.height(p + v2(x, z));
        let y = g.height(p);
        (up(p, y), Vertex::encode(unit(v3(h(-step, 0.) - h(step, 0.), 2. * step, h(0., -step) - h(0., step)))), g.tint(p, y))
    }).collect();
    let mut tri = |a: (V3, u32, C), b: (V3, u32, C), c: (V3, u32, C)| {
        let first = m.v.len();
        m.tri(a.0, b.0, c.0, a.2, EARTH);
        for (v, s) in m.v[first..].iter_mut().zip([a, b, c]) { v.normal = s.1; v.albedo = s.2; }
    };
    let at = |x: usize, z: usize| points[z * (N + 1) + x];
    for z in 0..N { for x in 0..N {
        let (a, b, c, d) = (at(x, z), at(x, z + 1), at(x + 1, z + 1), at(x + 1, z));
        tri(a, b, c);
        tri(a, c, d);
    } }
    let down = |q: (V3, u32, C)| (q.0 - Y * 2., q.1, q.2);
    for k in 0..N { for (a, b) in [(at(k + 1, 0), at(k, 0)), (at(k, N), at(k + 1, N)), (at(0, k), at(0, k + 1)), (at(N, k + 1), at(N, k))] {
        tri(a, down(a), down(b));
        tri(a, down(b), b);
    } }
    m
}
/// Join meshes in one buffer and note where each begins.
fn join(device: &DeviceRef, into: &mut Geometry, parts: &[Mesh]) -> Res<Vec<Cluster>> {
    let target = into.allocate(device, parts.iter().map(|m| m.v.len()).sum())?;
    let mut start = 0;
    Ok(parts.iter().map(|m| {
        target[start..start + m.v.len()].copy_from_slice(&m.v);
        let mut c = Cluster { bounds: Bounds::default(), start: start as i32, count: m.v.len() as i32 };
        for v in &m.v { c.bounds.include_vertex(v); }
        start += m.v.len();
        c
    }).collect())
}
impl FarLand {
    pub fn new(device: &DeviceRef, g: &WorldGenerator, plots: &Plots) -> Res<FarLand> {
        let mut far = FarLand::default();
        let side = g.extent().metres / BLOCK;
        let mut sheets = vec![Mesh::default(); (side * side) as usize];
        work_each(&mut sheets, |i, m| *m = sheet(g, v2((i as i32 % side * BLOCK) as f32, (i as i32 / side * BLOCK) as f32) - g.extent().half()));
        far.blocks = join(device, &mut far.ground, &sheets)?;
        drop(sheets);
        let e = Ecology::new(g);
        let mut parts = vec![Mesh::default(); 3 * plots.count()];
        let mut pairs: Vec<&mut [Mesh]> = parts.chunks_mut(3).collect();
        work_each(&mut pairs, |k, pair| {
            let [trees, small, stones] = pair else { unreachable!() };
            plots.each(k, |t, bush| {
                let y = g.height(t.p);
                let tint = crate::undergrowth::tone(g, t, bush);
                if bush { lump(small, &mut RNG::new(t.seed), up(t.p, y), 0., t.height, 0.5 * t.height, 4, tint); }
                else if !crate::undergrowth::fallen(t) { tree(trees, t, y, tint); }
            });
            for (p, size) in plots.boulders(g, &e, k as i32) { if size > 0.6 { boulder(stones, g, p, size / 1.25); } }
        });
        let runs = join(device, &mut far.plants, &parts)?;
        far.plots = runs.chunks(3).map(|c| [c[0], c[1], c[2]]).collect();
        far.follow(plots);
        Ok(far)
    }
    pub fn used(&self) -> bool { !self.blocks.is_empty() }
    pub fn vertices(&self) -> (i32, i32) { (self.ground.count, self.plants.count) }
    /// Take away what stands for the plots that have grown since.
    pub fn follow(&mut self, plots: &Plots) {
        self.hidden.clear();
        self.hidden.extend((0..self.plots.len()).map(|k| [plots.awake(k), plots.done(k)]));
    }
    /// Draw the blocks that `skip` does not take.
    pub fn draw_ground(&self, e: &EncoderRef, view: Option<&Frustum>, skip: impl Fn(usize) -> bool) {
        Self::draw(&self.ground, e, view, self.blocks.iter().enumerate().filter(|(i, _)| !skip(*i)).map(|(_, c)| *c));
    }
    pub fn draw_plants(&self, e: &EncoderRef, view: Option<&Frustum>, eye: V2) {
        let near = |c: &Cluster| {
            let (lo, hi) = (c.bounds.lo.xz(), c.bounds.hi.xz());
            distance_squared(eye, vclamp(eye, lo, hi)) < sq(SMALL)
        };
        let shown = self.plots.iter().zip(&self.hidden).flat_map(|(p, h)| {
            let keep = |c: Cluster, yes: bool| if yes { c } else { Cluster::default() };
            [keep(p[0], !h[0]), keep(p[1], !h[0] && near(&p[1])), keep(p[2], !h[1] && near(&p[2]))]
        });
        Self::draw(&self.plants, e, view, shown);
    }
    fn draw(g: &Geometry, e: &EncoderRef, view: Option<&Frustum>, runs: impl Iterator<Item = Cluster>) {
        if g.count == 0 { return; }
        e.vertex_buffer(g.vertices.as_ref(), 0, 0);
        let (mut start, mut end) = (0, 0);
        for c in runs.filter(|c| c.count > 0 && view.is_none_or(|v| v.sees(&c.bounds))) {
            if c.start != end {
                if end > start { e.triangles(start as usize, (end - start) as usize); }
                start = c.start;
            }
            end = c.start + c.count;
        }
        if end > start { e.triangles(start as usize, (end - start) as usize); }
    }
}
const _: () = assert!(BLOCK % SIDE == 0 && BLOCK % WorldSpec::PAGE == 0);
