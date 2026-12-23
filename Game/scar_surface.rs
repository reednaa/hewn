//! Prototype. A broken face drawn through the mineral cells rather than
//! along their walls. Cells still own mass, bonds and history. The surface is
//! a pure function of which cells are gone, so a save needs nothing extra.
//!
//! Occupancy is blurred onto a coarse grid and cut by marching tetrahedra.
//! The field is linear inside each tetrahedron. The original skin and the
//! broken face are both cut by that same plane and meet at one rim.
use crate::error::{FastMap, FastSet};
use crate::stone_damage::mineral::{self, Polygon, Triangle};
use crate::stone_damage::StoneRock;
use crate::world::*;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// Opt in with HEWN_STONE_SURFACE=smooth while this is a prototype.
pub fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var("HEWN_STONE_SURFACE").is_ok_and(|v| v == "smooth"))
}

/// Grid step and blur radius in cells.
const STEP: f32 = 2.1;
const BLUR: f32 = 2.2;
/// A corner outside the rock borrows from the nearest material.
const REACH: f32 = 4.5;
/// How far to look for the middle of a narrow scar.
const WIDE: f32 = STEP * 1.9;
type Key = [i32; 3];
const TETS: [[usize; 3]; 6] = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];

fn key(p: V3) -> Key { [p.x as i32, p.y as i32, p.z as i32] }
fn at(k: Key) -> V3 { v3(k[0] as f32, k[1] as f32, k[2] as f32) }

/// The grid is a cube grid squashed to half its length along the diagonal.
/// Its tetrahedra are near regular, and no plane follows the mineral cells.
fn node_at(k: Key) -> V3 { (at(k) - (k[0] + k[1] + k[2]) as f32 / 6.) * STEP }
fn coord(p: V3) -> V3 { (p + (p.x + p.y + p.z) / 3.) / STEP }
/// The gradient of one grid coordinate.
fn row(axis: usize) -> V3 { let mut n = V3::splat(1. / 3.); n[axis] += 1.; n / STEP }
fn corners(k: Key) -> impl Iterator<Item = Key> { (0..8).map(move |i| [k[0] + (i & 1), k[1] + (i >> 1 & 1), k[2] + (i >> 2)]) }
fn extents(k: Key) -> (V3, V3) {
    let mut e = shaping::Extents::default();
    for c in corners(k) { e.add(node_at(c)); }
    (e.lo, e.hi)
}
fn nodes_near(p: V3, radius: f32, mut visit: impl FnMut(Key)) {
    around(coord(p), radius * 1.4143 / STEP, 1., |k| if distance_squared(node_at(k), p) <= sq(radius) { visit(k) });
}

fn around(p: V3, radius: f32, scale: f32, mut visit: impl FnMut(Key)) {
    let lo = (p - radius) / scale;
    let hi = (p + radius) / scale;
    for i in lo.x.ceil() as i32..=hi.x.floor() as i32 {
        for j in lo.y.ceil() as i32..=hi.y.floor() as i32 {
            for k in lo.z.ceil() as i32..=hi.z.floor() as i32 { visit([i, j, k]) }
        }
    }
}

/// Work with what is known, and hand back what had to be measured.
struct Fills<'a> { r: &'a StoneRock, known: &'a FastMap<Key, f32>, fresh: FastMap<Key, f32> }
impl Fills<'_> {
    /// Roughly how much of a cell is rock. Immutable for the life of a rock.
    fn get(&mut self, k: Key) -> f32 {
        if let Some(&f) = self.known.get(&k) { return f; }
        *self.fresh.entry(k).or_insert_with(|| if self.r.grid.inside(at(k)) { mineral::occupancy(self.r, at(k)) } else { 0. })
    }
}

/// How far a blow can move the surface beyond the cells it frees, in cells.
pub const MARGIN: f32 = REACH + STEP;

/// Everything here is a pure function of the missing cells. After a blow only
/// its surroundings are evaluated again, with the same result as a new start.
#[derive(Clone, Debug, Default)]
pub struct Field {
    gone: FastSet<Key>,
    /// Missing share of the rock around each corner, before and after scaling.
    share: FastMap<Key, f32>,
    value: FastMap<Key, f32>,
    cubes: FastSet<Key>,
    walls: BTreeMap<Key, Vec<Vertex>>,
    seed: u32,
}
/// A corner belongs to the void above this share.
const LEVEL: f32 = 0.46;
/// Scale up a loose piece too slight to fill the blur, up to this share.
const PEAK: f32 = 0.6;
/// A narrow scar also counts once this many cells' worth of rock is missing
/// close to a corner. More missing rock can only ever deepen a scar.
const CLOSE: f32 = 1.5;
const FEW: f32 = 1.75;

impl Field {
    /// Take out more cells. Returns every cube whose shape can have changed.
    fn remove(&mut self, r: &StoneRock, fresh: &[V3]) -> Vec<Key> {
        let field = &r.grid.structure.field;
        self.seed = r.source as u32 ^ (r.source >> 32) as u32;
        let added: FastSet<Key> = fresh.iter().map(|&b| key(b)).collect();
        self.gone.extend(&added);
        let mut nodes = FastSet::default();
        for &b in fresh {
            let deep = (0..mineral::SIDES).all(|side| added.contains(&key(r.grid.step(b, side))));
            nodes_near(field.site(b), if deep { BLUR } else { REACH }, |k| { nodes.insert(k); });
        }
        let mut order: Vec<Key> = nodes.into_iter().collect();
        order.sort_unstable();
        let lanes = if order.len() < 96 { 1 } else { 12 };
        let size = order.len().div_ceil(lanes).max(1);
        let mut work: Vec<(&[Key], Vec<f32>, FastMap<Key, f32>)> = order.chunks(size).map(|c| (c, vec![], FastMap::default())).collect();
        mineral::striped(&mut work, lanes, |_, (nodes, out, measured)| {
                // Never hold this across a parallel loop. A waiting thread can
                // pick up another chip, which takes the lock to write.
                let known = r.fills.read().unwrap();
                let mut fill = Fills { r, known: &known, fresh: FastMap::default() };
                for &k in *nodes {
                    let mut share = 0.;
                    let mut close = 0.;
                    for radius in [BLUR, REACH] {
                        let p = node_at(k);
                        let (mut total, mut lost) = (0., 0.);
                        around(p - 0.5, radius + 0.2, 1., |c| {
                            let w = sq(max(0., 1. - distance_squared(field.site(at(c)), p) / sq(radius)));
                            if w <= 0. { return; }
                            let f = fill.get(c);
                            total += w * f;
                            if !self.gone.contains(&c) { return; }
                            lost += w * f;
                            if radius == BLUR { close += f * sq(max(0., 1. - distance_squared(field.site(at(c)), p) / sq(CLOSE))); }
                        });
                        if total >= 0.02 { share = lost / total; break; }
                    }
                    out.push(max(share, min(1., LEVEL * close / FEW)));
                }
                *measured = fill.fresh;
        });
        let mut known = r.fills.write().unwrap();
        let mut changed = FastSet::default();
        for (nodes, shares, measured) in work {
            known.extend(measured);
            for (&k, share) in nodes.iter().zip(shares) {
                if share <= 0. || self.share.insert(k, share) == Some(share) { continue; }
                changed.insert(k);
            }
        }
        drop(known);
        self.settle(changed, false)
    }
    /// The blur of a loose piece. It has no surroundings to compare with, so
    /// only its own cells count, against the weight of an unbroken lattice.
    fn gather(&mut self, r: &StoneRock, cells: &[V3]) -> Vec<Key> {
        self.seed = r.source as u32 ^ (r.source >> 32) as u32;
        const WHOLE: f32 = 32. / 105. * PI * BLUR * BLUR * BLUR;
        for &b in cells {
            let p = r.grid.structure.field.site(b);
            nodes_near(p, BLUR, |k| *self.share.entry(k).or_default() += sq(1. - distance_squared(node_at(k), p) / sq(BLUR)) / WHOLE);
        }
        let nodes = self.share.keys().copied().collect();
        self.settle(nodes, true)
    }
    /// Scale a loose piece and roughen the corners which changed, and find their cubes.
    fn settle(&mut self, changed: FastSet<Key>, loose: bool) -> Vec<Key> {
        let mut cubes = FastSet::default();
        for k in changed {
            let Some(&share) = self.share.get(&k) else { continue };
            let mut peak = share;
            if loose && share < PEAK { nodes_near(node_at(k), WIDE, |q| if let Some(&v) = self.share.get(&q) { peak = max(peak, v) }); }
            let mut v = if loose { share * max(1., PEAK / peak) } else { share };
            // Uneven chipping. Never enough to flip a wholly solid corner.
            // The offset fades out smoothly, so the sum still rises with the share.
            v += 0.07 * (1. - (2. * v - 1.).abs()) * (random2(k[0], k[1] ^ (k[2] << 12), self.seed) - 0.5);
            let old = self.value.insert(k, v);
            debug_assert!(loose || old.is_none_or(|old| old <= v + 1e-6), "a scar filled in again");
            if old != Some(v) { cubes.extend(corners([k[0] - 1, k[1] - 1, k[2] - 1])); }
        }
        let mut cubes: Vec<Key> = cubes.into_iter().collect();
        cubes.sort_unstable();
        for &c in &cubes { if corners(c).any(|k| self.node(k) > 0.) { self.cubes.insert(c); } else { self.cubes.remove(&c); } }
        cubes
    }
    /// Positive in the void. A corner right on the surface would pinch the
    /// facets around it to nothing, so keep it slightly to one side.
    fn node(&self, k: Key) -> f32 {
        let v = self.value.get(&k).copied().unwrap_or(0.) - LEVEL;
        if v > 0. { max(v, 0.006) } else { min(v, -0.006) }
    }
    /// Corners of one tetrahedron with the field there.
    fn tet(&self, cube: Key, axes: [usize; 3]) -> [(V3, f32); 4] {
        let mut k = cube;
        let mut out = [(node_at(k), self.node(k)); 4];
        for (i, a) in axes.into_iter().enumerate() { k[a] += 1; out[i + 1] = (node_at(k), self.node(k)); }
        out
    }
    /// The broken faces inside the rock, wound away from the solid that is
    /// left, or away from the piece that left.
    fn broken(&self, r: &StoneRock, dirty: &[Key], loose: bool) -> Vec<(Key, Mesh)> {
        let mut cubes: Vec<(Key, Mesh)> = dirty.iter().map(|&k| (k, Mesh::default())).collect();
        mineral::striped(&mut cubes, if dirty.len() < 32 { 1 } else { 12 }, |_, (cube, out)| {
            if !self.cubes.contains(cube) { return; }
            let (lo, hi) = extents(*cube);
            let near = mineral::touching(r, lo - 0.001, hi + 0.001);
            for axes in TETS {
                let t = self.tet(*cube, axes);
                let (hot, cold): (Vec<(V3, f32)>, Vec<(V3, f32)>) = t.iter().copied().partition(|c| c.1 > 0.);
                let cut = |i: usize, j: usize| Polygon::crossing(hot[i].0, cold[j].0, hot[i].1, cold[j].1);
                let mut rim = match (hot.len(), cold.len()) {
                    (1, 3) => vec![cut(0, 0), cut(0, 1), cut(0, 2)],
                    (3, 1) => vec![cut(0, 0), cut(1, 0), cut(2, 0)],
                    (2, 2) => vec![cut(0, 0), cut(0, 1), cut(1, 1), cut(1, 0)],
                    _ => continue,
                };
                // The diagonals, as neighbouring corners can nearly coincide.
                let mut n = cross(rim[rim.len() / 2] - rim[0], rim[rim.len() - 1] - rim[1]);
                if length_squared(n) < 1.0e-10 { continue; }
                if (dot(n, hot[0].0 - cold[0].0) > 0.) == loose { rim.reverse(); n = -n; }
                let n = unit(n);
                let u = unit(cross(if n.y.abs() < 0.9 { Y } else { X }, n));
                let mut pieces: Vec<Triangle> = vec![];
                mineral::within(r, &near, &rim, u, cross(n, u), &mut pieces);
                for t in pieces { self.paint(r, out, t, n, loose); }
            }
        });
        cubes
    }
    /// Colour varies with the bedding instead of from cell to cell.
    fn paint(&self, r: &StoneRock, dst: &mut Mesh, t: Triangle, n: V3, loose: bool) {
        let g = &r.grid;
        let [a, b, c] = t.map(|p| g.world(p * g.pitch));
        if length_squared(cross(b - a, c - a)) < 1.0e-25 { return; }
        let q = (t[0] + t[1] + t[2]) / 3.;
        let layer = noise(q.y * 0.31, (q.x + q.z) * 0.045, self.seed);
        let cloud = noise(q.x * 0.12 + q.y * 0.05, q.z * 0.12, self.seed ^ 0x51f3);
        let first = r.original.v[0];
        let mut color = shade(mix_color(first.albedo, 0xc8c9ce, 0.41), 0.87 + 0.1 * layer + 0.1 * cloud);
        if r.anchor != 0 { color = mix_color(color, 0xc25529, mineral::grade((a + b + c) / 3.)); }
        let attrs = (first.attrs & 255) | if loose { 0 } else { r.anchor << 16 };
        let color = crate::boulders::Rock::broken(&first, color);
        dst.tri_n(a, b, c, color, attrs, g.frame.direction(n));
    }
    /// Cut one original triangle. Keeps the solid side, or the loose one.
    /// Returns whether any of it lies on the other side.
    fn skin(&self, r: &StoneRock, i: usize, p: &Polygon, cubes: &mut [Key], loose: bool, dst: &mut Vec<Vertex>) -> bool {
        if p.count() < 3 { return false; }
        let keep = |p: &Polygon, dst: &mut Vec<Vertex>| {
            let p = p.points();
            for j in 2..p.len() { dst.extend([p[0], p[j - 1], p[j]].map(|q| mineral::surface_vertex(r, i, q, loose))); }
        };
        let mut e = shaping::Extents::default();
        for &q in p.points() { e.add(coord(q)); }
        let (lo, hi) = (e.lo, e.hi);
        let mut count = 0;
        for j in 0..cubes.len() {
            let q = at(cubes[j]);
            if q.lt(hi).all() && (q + 1.).gt(lo).all() { cubes.swap(j, count); count += 1; }
        }
        let cubes = &mut cubes[..count];
        if cubes.is_empty() { if !loose { keep(p, dst); } return loose; }
        let mut span = shaping::Extents::default();
        for &c in cubes.iter() { span.add(at(c)); span.add(at(c) + 1.); }
        let mut plane = None;
        let mut extent = 0.;
        for k in 0..3 {
            let (a, b, h) = (span.lo[k], span.hi[k], hi[k] - lo[k]);
            // Rounding grows with distance across a cliff. A split has to
            // make progress on both sides.
            let slack = max(1e-4, max(lo[k].abs(), hi[k].abs()) * 6e-7);
            let cut = if lo[k] < a - slack { a } else if hi[k] > b + slack { b } else { (0.5 * (lo[k] + hi[k])).round() };
            if h > extent && cut > lo[k] + slack && cut < hi[k] - slack { extent = h; plane = Some((k, cut)); }
        }
        if let Some((axis, cut)) = plane {
            let (mut low, mut high) = (p.clone(), p.clone());
            low.trim(row(axis), cut);
            high.trim(-row(axis), -cut);
            return self.skin(r, i, &low, cubes, loose, dst) | self.skin(r, i, &high, cubes, loose, dst);
        }
        let mid = (lo + hi) * 0.5;
        let cube = key(v3(mid.x.floor(), mid.y.floor(), mid.z.floor()));
        if !self.cubes.contains(&cube) { if !loose { keep(p, dst); } return loose; }
        let mut lost = false;
        for axes in TETS {
            let t = self.tet(cube, axes);
            let o = t[0].0;
            let mut q = p.clone();
            for w in axes.windows(2) {
                let n = row(w[1]) - row(w[0]);
                q.trim(n, dot(n, o));
            }
            if q.count() < 3 { continue; }
            let mut slope = V3::ZERO;
            for (j, a) in axes.into_iter().enumerate() { slope += row(a) * (t[j + 1].1 - t[j].1); }
            let level = dot(slope, o) - t[0].1;
            let mut other = q.clone();
            if loose { q.trim(-slope, -level); other.trim(slope, level); } else { q.trim(slope, level); other.trim(-slope, -level); }
            lost |= other.count() >= 3;
            if q.count() >= 3 { keep(&q, dst); }
        }
        lost
    }
    /// Cut the original triangles which meet any of the `dirty` cubes.
    fn skins(&self, r: &StoneRock, dirty: &[Key], loose: bool, out: &mut [Option<Vec<Vertex>>]) {
        let bounds = |cubes: &mut dyn Iterator<Item = &Key>| cubes.map(|&c| (c, extents(c))).collect::<Vec<_>>();
        let (dirty, all) = (bounds(&mut dirty.iter()), bounds(&mut self.cubes.iter()));
        mineral::striped(out, if dirty.len() < 64 { 1 } else { 12 }, |i, patch| {
            let f = &r.faces[i];
            if !dirty.iter().any(|(_, (lo, hi))| f.touches(*lo, *hi)) { return; }
            let mut cubes: Vec<Key> = all.iter().filter(|(_, (lo, hi))| f.touches(*lo, *hi)).map(|c| c.0).collect();
            cubes.sort_unstable();
            let mut v = vec![];
            let lost = self.skin(r, i, &Polygon::of(&[f.a, f.b, f.c]), &mut cubes, loose, &mut v);
            *patch = (loose || lost).then_some(v);
        });
    }
    /// Update the scar for newly missing cells, or for all of them.
    pub fn scar(r: &mut StoneRock, fresh: Option<&[i32]>) {
        let mut field = std::mem::take(&mut r.smooth);
        let bases = |ids: &[i32]| ids.iter().map(|&id| r.grid.base(id)).collect::<Vec<V3>>();
        let gone = match fresh {
            Some(ids) if ids.len() + field.gone.len() == r.removed.len() => bases(ids),
            _ => { field = Default::default(); r.patches.clear(); bases(&r.removed) }
        };
        let mut patches = std::mem::take(&mut r.patches);
        patches.resize(r.faces.len(), None);
        let dirty = field.remove(r, &gone);
        for (k, m) in field.broken(r, &dirty, false) { if m.v.is_empty() { field.walls.remove(&k); } else { field.walls.insert(k, m.v); } }
        field.skins(r, &dirty, false, &mut patches);
        let walls: Vec<&[Vertex]> = field.walls.values().map(|v| &v[..]).collect();
        r.skin.v = mineral::assemble(r, &patches, &walls);
        (r.patches, r.smooth) = (patches, field);
    }
}

/// A closed loose piece with the volume of its cells. The coarse grid would
/// otherwise shave a small one down. None if it is too slight to hold a shape.
pub fn chip(r: &StoneRock, ids: &[i32], grains: &mineral::Grains) -> Option<Mesh> {
    let gone: Vec<V3> = ids.iter().map(|&id| r.grid.base(id)).collect();
    let mut field = Field::default();
    let dirty = field.gather(r, &gone);
    let mut skins = vec![None; r.faces.len()];
    field.skins(r, &dirty, true, &mut skins);
    let mut m = Mesh::default();
    for v in skins.into_iter().flatten() { m.v.extend(v); }
    for (_, part) in field.broken(r, &dirty, true) { m.v.extend(part.v); }
    let volume = kerf::volume(&m).abs();
    if m.v.len() < 12 || volume < 1.0e-10 { return None; }
    let cells: f32 = ids.iter().zip(&gone).map(|(id, &b)| grains.get(id).map_or_else(|| mineral::occupancy(r, b), |g| g.atom.fill)).sum();
    let center = kerf::center(&m);
    let k = clamp((cells * r.grid.pitch.powi(3) / volume).cbrt(), 0.5, 2.);
    for v in &mut m.v { v.set_pos(center + (v.pos() - center) * k); }
    Some(m)
}

