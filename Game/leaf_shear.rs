pub use crate::foliage_contact::*;
pub use crate::wood_debris::*;

pub mod botany {
pub use crate::leaf_geometry::botany::*;
use super::*;

/// The folded blade has a material coordinate along its vein. A tear
/// follows the weak interval between two veins on each folded flank.
/// A physical cut partitions every intersected facet on that interface.
/// Offsets, velocities and pigment are interpolated on the original skin.
pub struct LeafShear;
#[derive(Clone, Copy)]
struct Sample { p: V3, n: V3, rgb: V3, state: FoliagePoint, uv: V2, at: f32, flex: f32, kind: u32 }
fn interpolate(a: Sample, b: Sample, limit: f32) -> Sample {
    // Always traverse a shared edge in the same order so the two
    // incident triangles meet at exactly the same material point.
    if a.at > b.at { return interpolate(b, a, limit); }
    let t = saturate((limit - a.at) / (b.at - a.at));
    if t == 0. { return a; }
    if t == 1. { return b; }
    Sample { p: blend(a.p, b.p, t), n: unit(blend(a.n, b.n, t)), rgb: blend(a.rgb, b.rgb, t),
        state: FoliagePoint { shift: blend(a.state.shift, b.state.shift, t), velocity: blend(a.state.velocity, b.state.velocity, t) },
        uv: blend(a.uv, b.uv, t), at: limit, flex: blend(a.flex, b.flex, t), kind: a.kind }
}
#[derive(Default)]
struct Half { mesh: Mesh, values: Vec<FoliagePoint>, area: f64 }
impl Half {
    fn clip(&mut self, tri: &[Sample], limit: f32, loose: bool) {
        let mut part = [tri[0]; 4];
        let mut count = 0;
        let mut push = |v: Sample| { part[count] = v; count += 1; };
        for k in 0..3 {
            let (a, b) = (tri[(k + 2) % 3], tri[k]);
            let (from, to) = ((a.at > limit) == loose, (b.at > limit) == loose);
            if from != to { push(interpolate(a, b, limit)); }
            if to { push(b); }
        }
        for j in 2..count {
            let corners = [part[0], part[j - 1], part[j]];
            let twice = length(cross(corners[1].p - corners[0].p, corners[2].p - corners[0].p));
            if twice <= 1.0e-12 { continue; }
            self.area += 0.5 * twice as f64;
            for v in corners {
                let color = surface(hex(v.rgb), v.uv.x, v.uv.y);
                let (p, material) = if loose { (v.p + v.state.shift, LEAF) } else { (v.p, wind(LEAF, v.flex)) };
                let mut leaf = Vertex::new(p, v.n, color, material);
                leaf.normal |= v.kind;
                self.mesh.v.push(leaf);
                if !loose { self.values.push(v.state); }
            }
        }
    }
}
impl LeafShear {
    pub fn sites(l: &TreeLimb) -> i32 { Veins::new(l).count }
    pub fn end(l: &TreeLimb) -> i32 { Veins::new(l).end }
    pub fn identify(part: &mut WoodChip, first: i32, end: i32) { part.atoms.extend(first..end); }
    /// The severed tip and the state of the remaining base. A cut at the
    /// attachment itself is refused and falls back to the normal stalk tear.
    pub fn divide(m: &mut Mesh, k: i32, leaves: &FoliageContact, h: &FoliageTouch) -> Option<(WoodChip, FoliageSeam)> {
        let l = m.limbs[k as usize];
        let range = l.first as usize..(l.first + l.count) as usize;
        if l.role != TreeRole::Foliage || l.milligrams() < 2 || Self::end(&l) < 3 || m.v[range.start].albedo >> 24 == 0 { return None; }
        let old = leaves.capture(l.uid).values;
        if old.len() != range.len() { return None; }
        let veins = Veins::new(&l);
        let index = if h.bond < 0 { veins.locate(m, &l, shaping::inverse_point(&h.pose, h.hit.point), |j| old[j as usize].shift) } else { h.bond };
        if index <= 0 || index >= veins.end { return None; }
        let limit = veins.boundary(index);
        let (mut base, mut tip) = (Half::default(), Half::default());
        for (t, state) in m.v[range.clone()].chunks_exact(3).zip(old.chunks_exact(3)) {
            let tri = [0, 1, 2].map(|j| {
                let v = &t[j];
                Sample { p: v.pos(), n: shaping::normal(v), rgb: rgb(v.albedo), state: state[j], uv: tissue(v.albedo),
                    at: veins.coordinate(&l, v), flex: ((v.attrs >> 8) & 255) as f32 / 255., kind: v.normal & 0xff000000 }
            });
            base.clip(&tri, limit, false);
            tip.clip(&tri, limit, true);
        }
        if base.area < 1.0e-9 || tip.area < 1.0e-9 { return None; }
        let mg = clamp((l.milligrams() as f64 * tip.area / (base.area + tip.area)).round() as i64, 1, l.milligrams() - 1);
        let mut chip = WoodChip { milligrams: mg as i32, origin: m.tree_id, uid: l.uid, foliage: true, pose: h.pose, shape: tip.mesh, ..Default::default() };
        Self::identify(&mut chip, index, veins.end);
        let count = base.mesh.v.len() as u32;
        m.v.splice(range, base.mesh.v);
        let kept = &mut m.limbs[k as usize];
        kept.count = count;
        kept.set_mass(l.milligrams() - mg);
        kept.u1 = limit;
        for next in &mut m.limbs[k as usize + 1..] { next.first = next.first + count - l.count; }
        Some((chip, FoliageSeam { uid: l.uid, values: base.values }))
    }
}
}
