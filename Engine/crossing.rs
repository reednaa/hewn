//! Where two surfaces go through each other, and the part of each that lies
//! inside the other.
//!
//! All decisions are signs of whole numbers. A tie is broken as if the second
//! surface were moved by the least bit, so no point ever lies on a face. That
//! way both surfaces always agree on their common edge, and what is kept of
//! two closed surfaces is closed, however they graze each other.
use crate::cover;
use crate::error::{FastMap, FastSet};
use crate::math::*;

/// Faces that share points and look out of the matter that they bound.
#[derive(Clone, Copy)]
pub struct Surface<'a> { pub points: &'a [V3], pub tris: &'a [[u32; 3]] }
/// An edge of one surface goes through a face of the other.
#[derive(Clone, Copy, Debug)]
pub struct Through { pub p: V3, pub of: usize, pub edge: [u32; 2], pub share: f32, pub face: u32 }

type Whole = [i128; 3];
fn less(a: Whole, b: Whole) -> Whole { [a[0] - b[0], a[1] - b[1], a[2] - b[2]] }
fn times(a: Whole, b: Whole) -> Whole { [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]] }
fn along(a: Whole, b: Whole) -> i128 { a[0] * b[0] + a[1] * b[1] + a[2] * b[2] }
/// The sign of `v`, or of the first part of the move that decides a tie.
fn above(v: i128, slope: Whole, way: i128) -> bool { [v, slope[0] * way, slope[1] * way, slope[2] * way].into_iter().find(|&v| v != 0).is_none_or(|v| v > 0) }

/// Points along an edge from its lower end, and whether the edge gets out there.
type Stops = FastMap<(u32, u32), Vec<(f64, u32, bool)>>;
pub struct Crossing<'a> {
    of: [Surface<'a>; 2],
    pub through: Vec<Through>,
    stops: [Stops; 2],
    /// Common edges on each crossed face, with the kept part to their left.
    seams: [FastMap<u32, Vec<[u32; 2]>>; 2],
}
/// A part of a surface. Points from the number of its own points on are those
/// of `through`. Each face comes with the face that it is cut from.
#[derive(Default)]
pub struct Part { pub tris: Vec<([u32; 3], u32)>, pub failed: usize }

impl<'a> Crossing<'a> {
    /// `step` is about the size of a face.
    pub fn new(a: Surface<'a>, b: Surface<'a>, step: f32) -> Crossing<'a> {
        let mut s = Crossing { of: [a, b], through: Vec::new(), stops: Default::default(), seams: Default::default() };
        let fine = 4096. / step as f64;
        let whole = |f: &Surface| -> Vec<Whole> { f.points.iter().map(|p| p.array().map(|f| (f as f64 * fine).round() as i128)).collect() };
        let at = [whole(&a), whole(&b)];
        const BIN: i128 = 8192;
        let span = |of: usize, t: &[u32; 3]| {
            let v = t.map(|i| at[of][i as usize]);
            [std::array::from_fn::<i32, 3, _>(|k| v.iter().map(|p| p[k]).min().unwrap().div_euclid(BIN) as i32), std::array::from_fn(|k| v.iter().map(|p| p[k]).max().unwrap().div_euclid(BIN) as i32)]
        };
        let bins = |[lo, hi]: [[i32; 3]; 2]| (lo[0]..=hi[0]).flat_map(move |x| (lo[1]..=hi[1]).flat_map(move |y| (lo[2]..=hi[2]).map(move |z| [x, y, z])));
        let mut near: FastMap<[i32; 3], Vec<(u32, [i32; 3])>> = FastMap::default();
        let met: FastSet<[i32; 3]> = a.tris.iter().flat_map(|t| bins(span(0, t))).collect();
        for (j, t) in b.tris.iter().enumerate() { let q = span(1, t); for k in bins(q) { if met.contains(&k) { near.entry(k).or_default().push((j as u32, q[0])); } } }
        let mut known: [FastMap<([u32; 2], u32), u32>; 2] = Default::default();
        for (i, t) in a.tris.iter().enumerate() {
            let q = span(0, t);
            for k in bins(q) { for &(j, low) in near.get(&k).into_iter().flatten() {
                // Two faces may share several bins. The first of them counts.
                if (0..3).any(|x| k[x] != low[x].max(q[0][x])) { continue; }
                s.meet(&at, [i as u32, j], &mut known);
            } }
        }
        for stops in &mut s.stops { for l in stops.values_mut() { l.sort_by(|a, b| a.0.total_cmp(&b.0)); } }
        s
    }
    fn meet(&mut self, at: &[Vec<Whole>; 2], face: [u32; 2], known: &mut [FastMap<([u32; 2], u32), u32>; 2]) {
        let t = [self.of[0].tris[face[0] as usize], self.of[1].tris[face[1] as usize]];
        let v = [t[0].map(|i| at[0][i as usize]), t[1].map(|i| at[1][i as usize])];
        // How far the corners of each face lie outside the other.
        let far = |of: usize| {
            let [a, b, c] = v[1 - of];
            let n = times(less(b, a), less(c, a));
            (v[of].map(|p| { let d = along(n, less(p, a)); (d, above(d, n, if of == 1 { 1 } else { -1 })) }), n != [0; 3])
        };
        let out = [far(0), far(1)];
        // A face that has shrunk to a line has no plane to be on one side of,
        // but its edges still go through others.
        if out.iter().any(|(o, flat)| *flat && o.iter().all(|c| c.1 == o[0].1)) { return; }
        let out = out.map(|o| o.0);
        let mut ends = [None; 2];
        for of in 0..2 { for k in 0..3 {
            let l = (k + 1) % 3;
            let up = out[of][l].1;
            if out[of][k].1 == up { continue; }
            let (p, q) = (v[of][k], v[of][l]);
            let d = less(q, p);
            let side = |i: usize| {
                let (a, b) = (v[1 - of][i], v[1 - of][(i + 1) % 3]);
                above(along(d, times(less(a, p), less(b, p))), times(d, less(a, b)), if of == 0 { 1 } else { -1 })
            };
            let first = side(0);
            if side(1) != first || side(2) != first { continue; }
            let turned = t[of][k] > t[of][l];
            let edge = if turned { [t[of][l], t[of][k]] } else { [t[of][k], t[of][l]] };
            let id = *known[of].entry((edge, face[1 - of])).or_insert_with(|| {
                let (a, b) = if turned { (out[of][l].0, out[of][k].0) } else { (out[of][k].0, out[of][l].0) };
                let (a, b) = (a.unsigned_abs() as f64, b.unsigned_abs() as f64);
                let u = if a + b > 0. { a / (a + b) } else { 0.5 };
                let id = self.through.len() as u32;
                let ends = edge.map(|i| self.of[of].points[i as usize]);
                self.through.push(Through { p: blend(ends[0], ends[1], u as f32), of, edge, share: u as f32, face: face[1 - of] });
                self.stops[of].entry((edge[0], edge[1])).or_default().push((u, id, up != turned));
                id
            });
            ends[(up == (of == 1)) as usize] = Some(id);
        } }
        if let [Some(a), Some(b)] = ends {
            self.seams[0].entry(face[0]).or_default().push([a, b]);
            self.seams[1].entry(face[1]).or_default().push([b, a]);
        } else { debug_assert!(ends == [None; 2]); }
    }
    /// The edges that both surfaces share, as points of `through`.
    pub fn seam(&self) -> impl Iterator<Item = [u32; 2]> + '_ {
        (0..self.of[0].tris.len() as u32).filter_map(|i| self.seams[0].get(&i)).flatten().copied()
    }
    /// The part of one surface inside the other. `inside` tells for a point how
    /// surely it is, below zero if it isn't. It is asked for a few points of
    /// each piece, and the rest follows from the crossings.
    pub fn keep(&self, of: usize, mut inside: impl FnMut(u32) -> f32) -> Part {
        const ASK: usize = 24;
        let Surface { points, tris } = self.of[of];
        let stops = |a: u32, b: u32| self.stops[of].get(&(a.min(b), a.max(b))).map_or(&[][..], |l| &l[..]);
        // How often each point is inside, first only against its piece.
        let mut tree: Vec<(u32, i32)> = (0..points.len() as u32).map(|i| (i, 0)).collect();
        fn root(tree: &mut [(u32, i32)], i: u32) -> (u32, i32) {
            let (mut at, mut sum) = (i, 0);
            while tree[at as usize].0 != at { sum += tree[at as usize].1; at = tree[at as usize].0; }
            let (mut j, mut left) = (i, sum);
            while tree[j as usize].0 != at && j != at { let (up, d) = tree[j as usize]; tree[j as usize] = (at, left); left -= d; j = up; }
            (at, sum)
        }
        for t in tris { for k in 0..3 {
            let (a, b) = (t[k].min(t[(k + 1) % 3]), t[k].max(t[(k + 1) % 3]));
            let step: i32 = stops(a, b).iter().map(|s| if s.2 { -1 } else { 1 }).sum();
            let ((ra, da), (rb, db)) = (root(&mut tree, a), root(&mut tree, b));
            if ra != rb { tree[rb as usize] = (ra, da + step - db); }
        } }
        let mut used = vec![false; points.len()];
        for &i in tris.iter().flatten() { used[i as usize] = true; }
        let mut pieces: FastMap<u32, (i32, Vec<u32>)> = FastMap::default();
        for i in (0..points.len() as u32).filter(|&i| used[i as usize]) {
            let (r, d) = root(&mut tree, i);
            let p = pieces.entry(r).or_insert((d, Vec::new()));
            if d < p.0 { *p = (d, Vec::new()); }
            if d == p.0 { p.1.push(i); }
        }
        let base: FastMap<u32, i32> = pieces.into_iter().map(|(r, (low, l))| {
            let sure = l.iter().step_by(l.len().div_ceil(ASK)).map(|&i| inside(i)).max_by(|a, b| a.abs().total_cmp(&b.abs())).unwrap();
            (r, (sure > 0.) as i32 - low)
        }).collect();
        let mut out = Part::default();
        let own = points.len() as u32;
        for (i, &t) in tris.iter().enumerate() {
            let count = t.map(|c| { let (r, d) = root(&mut tree, c); base[&r] + d });
            let seams = self.seams[of].get(&(i as u32)).map_or(&[][..], |l| &l[..]);
            if seams.is_empty() && (0..3).all(|k| stops(t[k], t[(k + 1) % 3]).is_empty()) {
                for _ in 0..count[0].abs() { out.tris.push((if count[0] > 0 { t } else { [t[0], t[2], t[1]] }, i as u32)); }
                continue;
            }
            let (mut names, mut edges): (Vec<u32>, Vec<[u32; 2]>) = (t.to_vec(), Vec::new());
            let local = |names: &mut Vec<u32>, id: u32| names.iter().position(|&n| n == id).unwrap_or_else(|| { names.push(id); names.len() - 1 }) as u32;
            for k in 0..3 {
                let l = (k + 1) % 3;
                let (mut last, mut n) = (k as u32, count[k]);
                let mut side = |a: u32, b: u32, n: i32| for _ in 0..n.abs() { edges.push(if n > 0 { [a, b] } else { [b, a] }); };
                let list = stops(t[k], t[l]);
                let turned = t[k] > t[l];
                for m in 0..list.len() {
                    let (_, id, up) = list[if turned { list.len() - 1 - m } else { m }];
                    let here = local(&mut names, own + id);
                    side(last, here, n);
                    n += if up != turned { -1 } else { 1 };
                    last = here;
                }
                side(last, l as u32, n);
            }
            for s in seams { edges.push(s.map(|id| local(&mut names, own + id))); }
            // Flat on the face.
            let place = |id: u32| if id < own { points[id as usize] } else { self.through[(id - own) as usize].p }.array().map(f64::from);
            let [a, b, c] = t.map(place);
            let take = |p: [f64; 3], q: [f64; 3]| [p[0] - q[0], p[1] - q[1], p[2] - q[2]];
            let mul = |p: [f64; 3], q: [f64; 3]| p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
            let (e, f) = (take(b, a), take(c, a));
            let n = [e[1] * f[2] - e[2] * f[1], e[2] * f[0] - e[0] * f[2], e[0] * f[1] - e[1] * f[0]];
            let up = [n[1] * e[2] - n[2] * e[1], n[2] * e[0] - n[0] * e[2], n[0] * e[1] - n[1] * e[0]];
            let (le, lu) = (mul(e, e).sqrt().max(1e-300), mul(up, up).sqrt().max(1e-300));
            let at: Vec<cover::P2> = names.iter().map(|&id| { let d = take(place(id), a); [mul(d, e) / le, mul(d, up) / lu] }).collect();
            let Ok(rings) = cover::rings(&at, &edges) else { out.failed += 1; continue };
            let mut faces = Vec::new();
            for piece in cover::regions(&at, &edges, rings) { cover::clip(&at, &cover::points(&edges, &piece), &mut faces); }
            out.tris.extend(faces.into_iter().map(|f| (f.map(|k| names[k as usize]), i as u32)));
        }
        out
    }
}
