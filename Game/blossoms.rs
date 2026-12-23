pub use crate::grass_pose::*;
pub use crate::plant_sweep::*;
pub use crate::vertex_runs::*;
use crate::meadow::Meadow;
use crate::world::World;

#[derive(Clone, Copy, Debug)]
pub struct Head { pub stem: i32, pub first: usize, pub end: usize, pub micrograms: i64, pub radius: f32 }
#[derive(Clone, Copy, Debug)]
pub struct BlossomPoint { pub p: V3, pub n: V3, pub tint: C }

/// The head belongs to the distal interval of one stem. Store the local
/// geometry only once, and use its frame for drawing, collision and landing.
#[derive(Clone, Debug)]
pub struct Blossoms { pub points: Vec<BlossomPoint>, pub heads: Vec<Head>, pub stems_by_anchor: Vec<i32> }
impl Default for Blossoms { fn default() -> Self { Self::NONE } }
impl Blossoms {
    /// In the top byte of a petal's colour, which holds none. Such a petal is
    /// drawn only as far as the grass around it, see `placed` in World.metal.
    pub const ROOTED: u32 = 1 << 24;
    pub const NONE: Blossoms = Blossoms { points: Vec::new(), heads: Vec::new(), stems_by_anchor: Vec::new() };
    #[inline] pub fn find(&self, id: i32) -> Option<&Head> {
        // Later stems belong to later heads, also after more land has grown.
        self.heads.binary_search_by_key(&id, |h| h.stem).ok().map(|k| &self.heads[k])
    }
    /// The flower of a cutting stays with its tip.
    #[inline] pub fn carried(&self, c: &Cutting) -> Option<&Head> { if c.hi == 1. { self.find(c.source) } else { None } }
    pub fn stem(&self, anchor: u32) -> i32 { self.stems_by_anchor.get(anchor as usize).copied().unwrap_or(-1) }
    /// Frame of the head on the last span of a ribbon.
    fn mount(p: &[V3], edge: &[V3]) -> shaping::Frame {
        let i = p.len() - 1;
        shaping::along_ref(p[i], p[i] - p[i - 1], unit(edge[i - 1]))
    }
    pub fn frame(r: &GrassRibbon) -> shaping::Frame { Self::mount(&r.p, &r.edge) }
    pub fn clipped_frame(r: &ClippedRibbon) -> shaping::Frame { Self::mount(&r.p[..r.count], &r.edge) }
    /// Give every flower among the props a living stem of its own.
    pub fn grow(w: &mut World) {
        if w.base.study { return; }
        w.meadow.flowers.stems_by_anchor.clear();
        Self::grow_from(w, 0);
    }
    /// `grow` for the props that were added since the vertex `i`.
    pub(crate) fn grow_from(w: &mut World, mut i: usize) {
        w.meadow.flowers.stems_by_anchor.resize(w.anchor_cells.len() + 1, -1);
        let kind = |v: &Vertex| (v.attrs & 255, v.attrs >> 16);
        while i + 8 < w.props.v.len() {
            let v = &w.props.v;
            let (material, anchor) = kind(&v[i]);
            if anchor == 0 || material != GRASS || kind(&v[i + 6]) != (PETAL, anchor) { i += 3; continue; }
            let mut end = i + 6;
            while end < v.len() && kind(&v[end]) == (PETAL, anchor) { end += 3; }
            let (a, b, tip) = (v[i].pos(), v[i + 1].pos(), v[i + 2].pos());
            let p = (a + b) * 0.5;
            let ground = match &w.bed.terrain { Some(t) if t.shed.is_some() => t.height(p.xz()), _ => w.ground(p.x, p.z) };
            let height = tip.y - ground + 0.008;
            if !(height > 0.06 && height < 1.1) { i += 3; continue; }
            let side = unit(a - b);
            let width = clamp(0.016 * height, 0.0038, 0.009);
            let m = &mut w.meadow;
            let id = m.stems.len() as i32;
            if !m.plant(&w.bed, p.xz(), tip.xz() - p.xz(), side.xz() * width, height, 0x869936) { i += 3; continue; }
            let stem = &mut m.stems[id as usize];
            stem.bend *= 0.57;
            let cell = stem.cell;
            m.flowers.stems_by_anchor[anchor as usize] = id;
            let local = shaping::along_ref(tip, tip - p, side);
            let start = m.flowers.points.len();
            let (mut area, mut r) = (0f32, 0f32);
            for t in w.props.v[i + 6..end].chunks_exact(3) {
                let q = [0, 1, 2].map(|k| shaping::inverse_point(&local, t[k].pos()));
                for (v, d) in t.iter().zip(q) {
                    let n = shaping::normal(v);
                    m.flowers.points.push(BlossomPoint { p: d, n: v3(dot(local.x, n), dot(local.y, n), dot(local.z, n)), tint: v.albedo & 0xffffff | Self::ROOTED });
                    r = max(r, length(d));
                }
                area += 0.5 * length(cross(q[1] - q[2], q[0] - q[2]));
            }
            m.flowers.heads.push(Head { stem: id, first: start, end: m.flowers.points.len(), micrograms: (2.8e7 * area as f64).round() as i64, radius: r });
            let bin = m.bin(&w.bed, cell);
            let root = m.bins[bin].last_mut().unwrap();
            root.bound += r;
            m.max_lean = max(m.max_lean, root.bound);
            i = end;
        }
    }
    #[inline] fn vertices(&self, h: &Head, f: shaping::Frame) -> impl ExactSizeIterator<Item = Vertex> + use<'_> {
        self.points[h.first..h.end].iter().map(move |p| Vertex::new(f.point(p.p), f.direction(p.n), p.tint, PETAL))
    }
    pub fn draw(&self, out: &mut Mesh, h: &Head, f: &shaping::Frame) {
        // A cut flower no longer stands in the grass.
        out.v.extend(self.vertices(h, *f).map(|v| Vertex { albedo: v.albedo & !Self::ROOTED, ..v }));
    }
    pub(crate) fn visible(m:&Meadow,mask:&[V2],i:usize)->bool {
        let id = m.flowers.heads[i].stem as usize;
        m.retained[id] == 1. && !mask.get(m.stems[id].cell as usize).is_some_and(|s| s.y > 1.99)
    }
    /// Draw the heads of uncut stems outside the covered cells of `mask`.
    pub fn living(out: &mut Mesh, m: &Meadow, bed: &Bed, mask: &[V2]) {
        let _span = crate::profile::Phase::Flower.begin();
        let flowers = &m.flowers;
        append_runs(out, flowers.heads.len(), |i| {
            if !Self::visible(m,mask,i) { return 0; }
            flowers.heads[i].end - flowers.heads[i].first
        }, |i| flowers.vertices(&flowers.heads[i], Self::frame(&m.ribbon(bed, flowers.heads[i].stem))));
    }
    pub fn test(&self, h: &Head, f: &shaping::Frame, sweep: &PlantSweep, hit: &mut SweepHit) {
        if !sweep.near(f.origin - h.radius, f.origin + h.radius) { return; }
        for t in self.points[h.first..h.end].chunks_exact(3) { sweep.triangle(f.point(t[0].p), f.point(t[1].p), f.point(t[2].p), hit); }
    }
}
use crate::bed::Bed;
