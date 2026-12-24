//! Opens a closed skin where matter is gone from behind it. The hole gets a
//! wall that is closed in itself. Skin and wall are then cut where they go
//! through each other, and the rest of both is one surface. Nothing here knows
//! what the skin belongs to.
//!
//! All lengths follow from one step, `grid`. The hole is linear between the
//! corners of a grid that far apart.
use crate::crossing::{Crossing, Surface};
use crate::error::{FastMap, FastSet};
use crate::math::*;
use crate::slicing::Fill;

/// What the hole is made in. Many places are asked side by side.
pub trait Matter: Sync {
    /// Above zero where the matter is gone, below zero where it stands. Asked
    /// once at each corner of the grid. Three steps from every gone place it
    /// must be below zero.
    fn gone(&self, p: V3) -> f32;
    /// What the wall shows at `p`. `into` points at what is left.
    fn wall(&self, p: V3, into: V3) -> Fill;
}
/// How a point follows from up to three points of the original skin. A point on
/// the skin is their weighted mean. For a point of the wall that mean is the
/// nearest place on the skin.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Origin { pub from: [u32; 3], pub share: [f32; 3] }
impl Origin {
    pub fn of(i: u32) -> Origin { Origin { from: [i; 3], share: [1., 0., 0.] } }
    /// The mean of anything that the original points carry.
    pub fn mean<T: Copy + std::ops::Mul<f32, Output = T> + std::ops::Add<Output = T>>(&self, at: impl Fn(u32) -> T) -> T {
        at(self.from[0]) * self.share[0] + at(self.from[1]) * self.share[1] + at(self.from[2]) * self.share[2]
    }
    /// Between two points of the same original face.
    fn between(a: Origin, b: Origin, u: f32) -> Origin {
        let mut o = Origin { from: a.from, share: a.share.map(|s| s * (1. - u)) };
        for (i, s) in b.from.into_iter().zip(b.share).filter(|x| x.1 > 0.) {
            let k = (0..3).find(|&k| o.from[k] == i && a.share[k] > 0.).or_else(|| (0..3).find(|&k| o.share[k] == 0.));
            debug_assert!(k.is_some(), "two points of different faces");
            if let Some(k) = k { o.from[k] = i; o.share[k] += s * u; }
        }
        o
    }
}

/// Where the skin has to be fine, and where it may be torn.
#[derive(Clone, Default)]
pub struct Zone { step: f32, bins: FastMap<Key, bool>, around: Option<Box<(Zone, f32)>> }
type Key = [i32; 3];
impl Zone {
    /// `places` are the spots of matter that is or was missing, and whether it
    /// still is.
    pub fn new(grid: f32, places: impl IntoIterator<Item = (V3, bool)>) -> Zone {
        let mut z = Zone { step: 4. * grid, ..Default::default() };
        for (p, gone) in places {
            let b = z.bin(p);
            for x in -1..=1 { for y in -1..=1 { for w in -1..=1 { *z.bins.entry([b[0] + x, b[1] + y, b[2] + w]).or_insert(false) |= gone; } } }
        }
        z
    }
    /// Keep edges below `step` within `reach` of the same places as well, for
    /// what is painted on the skin around the hole.
    pub fn around(mut self, reach: f32, step: f32) -> Zone {
        let places: Vec<V3> = self.bins.keys().map(|k| (v3(k[0] as f32, k[1] as f32, k[2] as f32) + 0.5) * self.step).collect();
        self.around = Some(Box::new((Zone::new(0.25 * reach, places.into_iter().map(|p| (p, false))), step)));
        self
    }
    #[inline] fn bin(&self, p: V3) -> Key { let q = p / self.step; [q.x.floor() as i32, q.y.floor() as i32, q.z.floor() as i32] }
    /// Is the skin refined here?
    pub fn near(&self, p: V3) -> bool { self.bins.contains_key(&self.bin(p)) }
    /// May a face have to be refined?
    pub fn touches(&self, v: [V3; 3]) -> bool { self.meets(v).next().is_some() || self.around.as_ref().is_some_and(|a| a.0.touches(v)) }
    fn torn(&self, v: [V3; 3]) -> bool { self.meets(v).any(|k| self.bins[&k]) }
    fn meets(&self, v: [V3; 3]) -> impl Iterator<Item = Key> + '_ {
        let (a, b) = (self.bin(vmin(vmin(v[0], v[1]), v[2])), self.bin(vmax(vmax(v[0], v[1]), v[2])));
        let empty = self.bins.is_empty();
        (a[0]..=b[0]).flat_map(move |x| (a[1]..=b[1]).flat_map(move |y| (a[2]..=b[2]).map(move |z| [x, y, z]))).filter(move |k| !empty && self.bins.contains_key(k))
    }
}

/// The skin with its hole.
#[derive(Clone, Default)]
pub struct Opened {
    pub points: Vec<V3>, pub origins: Vec<Origin>, pub tris: Vec<[u32; 3]>,
    /// The original face that each face of the skin is a part of.
    pub source: Vec<u32>,
    /// The points from here on belong to the wall of the hole.
    pub first: usize,
    /// What the wall shows, for each of its points.
    pub wall: Vec<Fill>,
    /// The faces from here on are the wall and the strip that joins it.
    pub inner: usize,
    /// Points where the skin is torn, and the edges between them.
    pub rim: Vec<u32>, pub seam: Vec<[u32; 2]>,
    /// Faces that could not be cut. None, if the skin is closed.
    pub loose: usize,
}

/// The hole at the corners of the grid. Those near it are known in advance.
struct Field<'a, M: Matter + ?Sized> { matter: &'a M, grid: f32, value: FastMap<Key, f32> }
impl<M: Matter + ?Sized> Field<'_, M> {
    fn at(&self, k: Key) -> V3 { v3(k[0] as f32, k[1] as f32, k[2] as f32) * self.grid }
    fn node(&self, k: Key) -> f32 { self.value.get(&k).copied().unwrap_or_else(|| self.matter.gone(self.at(k))) }
    /// Linear inside each of six tetrahedra per cube, like the wall itself.
    fn sample(&self, p: V3) -> f32 {
        let q = p / self.grid;
        let k = [q.x.floor() as i32, q.y.floor() as i32, q.z.floor() as i32];
        let f = [q.x - k[0] as f32, q.y - k[1] as f32, q.z - k[2] as f32];
        let mut order = [0, 1, 2];
        order.sort_by(|&a, &b| f[b].total_cmp(&f[a]));
        let mut c = k;
        let mut value = self.node(c) * (1. - f[order[0]]);
        for i in 0..3 {
            c[order[i]] += 1;
            value += self.node(c) * (f[order[i]] - if i < 2 { f[order[i + 1]] } else { 0. });
        }
        value
    }
    /// The whole wall around the hole, closed in itself. It faces the hole.
    fn wall(&mut self, gone: &[V3]) -> (Vec<V3>, Vec<[u32; 3]>) {
        let mut seen: FastSet<Key> = FastSet::default();
        let mut cubes = Vec::new();
        for &p in gone {
            let q = p / self.grid;
            let q = [q.x.floor() as i32, q.y.floor() as i32, q.z.floor() as i32];
            for x in -3..=3 { for y in -3..=3 { for z in -3..=3 { let k = [q[0] + x, q[1] + y, q[2] + z]; if seen.insert(k) { cubes.push(k); } } } }
        }
        let mut seen: FastSet<Key> = FastSet::default();
        let mut nodes = Vec::with_capacity(cubes.len() * 2);
        for k in &cubes { for i in 0..8 { let k = [k[0] + (i & 1), k[1] + (i >> 1 & 1), k[2] + (i >> 2)]; if seen.insert(k) { nodes.push(k); } } }
        let found = crate::scheduler::map(nodes.len(), 0., &|i| self.matter.gone(self.at(nodes[i])));
        self.value = nodes.into_iter().zip(found).collect();
        let (mut points, mut tris): (Vec<V3>, Vec<[u32; 3]>) = (Vec::new(), Vec::new());
        let mut corner: FastMap<(Key, Key), u32> = FastMap::default();
        const ORDERS: [[usize; 3]; 6] = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];
        for cube in cubes {
            let all: [f32; 8] = std::array::from_fn(|i| self.node([cube[0] + (i & 1) as i32, cube[1] + (i >> 1 & 1) as i32, cube[2] + (i >> 2) as i32]));
            if all.iter().all(|&f| (f > 0.) == (all[0] > 0.)) { continue; }
            for order in ORDERS {
                let mut k = [cube; 4];
                let mut bit = [0; 4];
                for i in 0..3 { k[i + 1] = k[i]; k[i + 1][order[i]] += 1; bit[i + 1] = bit[i] | 1 << order[i]; }
                let f = bit.map(|i| all[i]);
                let (mut void, mut solid): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
                for i in 0..4 { if f[i] > 0. { void.push(i) } else { solid.push(i) } }
                if void.is_empty() || solid.is_empty() { continue; }
                let mut ring: Vec<u32> = Vec::with_capacity(4);
                let mut edge = |a: usize, b: usize| {
                    let (a, b) = if k[a] < k[b] { (a, b) } else { (b, a) };
                    ring.push(*corner.entry((k[a], k[b])).or_insert_with(|| { points.push(blend(self.at(k[a]), self.at(k[b]), f[a] / (f[a] - f[b]))); points.len() as u32 - 1 }));
                };
                match void.len() {
                    1 => for &b in &solid { edge(void[0], b); },
                    3 => for &a in &void { edge(a, solid[0]); },
                    _ => { edge(void[0], solid[0]); edge(void[0], solid[1]); edge(void[1], solid[1]); edge(void[1], solid[0]); }
                }
                // The order of the corners tells the side even where the cut
                // shrinks to a point.
                let odd = |l: &[usize]| (0..l.len()).flat_map(|i| (0..i).map(move |j| (i, j))).filter(|&(i, j)| l[j] > l[i]).count() % 2 == 1;
                if odd(&order) == odd(&[void, solid].concat()) { ring.reverse(); }
                for i in 2..ring.len() { tris.push([ring[0], ring[i - 1], ring[i]]); }
            }
        }
        (points, tris)
    }
}

/// Open the closed skin of `points` and `tris` where `matter` is gone. `gone`
/// lists the places of the missing matter, all of them inside `zone`.
pub fn open(points: &[V3], tris: &[[u32; 3]], matter: &(impl Matter + ?Sized), zone: &Zone, gone: &[V3]) -> Opened {
    let grid = zone.step * 0.25;
    let mut s = Opened { points: points.to_vec(), origins: (0..points.len() as u32).map(Origin::of).collect(), ..Default::default() };
    // Only the skin near the hole can be torn.
    let (mut near, mut from) = (Vec::new(), Vec::new());
    let mut faces: Vec<([u32; 3], u32)> = tris.iter().copied().zip(0..).collect();
    if let Some(a) = &zone.around { faces = s.refine(&faces, &a.0, a.1); }
    for (t, f) in s.refine(&faces, zone, 1.1 * grid) {
        if zone.torn(t.map(|i| s.points[i as usize])) { near.push(t); from.push(f); } else { s.tris.push(t); s.source.push(f); }
    }
    let mut field = Field { matter, grid, value: FastMap::default() };
    let (wall, faces) = field.wall(gone);
    let skin = s.points.clone();
    let crossing = Crossing::new(Surface { points: &skin, tris: &near }, Surface { points: &wall, tris: &faces }, grid);
    let kept = crossing.keep(0, |i| -field.sample(skin[i as usize]));
    s.tris.extend(kept.tris.iter().map(|t| t.0));
    s.source.extend(kept.tris.iter().map(|t| from[t.1 as usize]));
    // An edge of the wall comes through inside a face of the skin.
    let own = skin.len() as u32;
    for h in &crossing.through {
        let o = if h.of == 0 { Origin::between(s.origins[h.edge[0] as usize], s.origins[h.edge[1] as usize], h.share) } else {
            let (t, whole) = (near[h.face as usize], tris[from[h.face as usize] as usize]);
            let [a, b, c] = t.map(|i| skin[i as usize]);
            let mut o = Origin { from: whole, share: [0.; 3] };
            for (i, part) in t.into_iter().zip(nearest(h.p, a, b, c).1) {
                let at = s.origins[i as usize];
                for k in 0..3 { if at.share[k] > 0. { o.share[whole.iter().position(|&w| w == at.from[k]).unwrap()] += part * at.share[k]; } }
            }
            o
        };
        s.points.push(o.mean(|i| points[i as usize]));
        s.origins.push(o);
    }
    s.seam = crossing.seam().map(|e| e.map(|i| own + i)).collect();
    s.rim = (own..s.points.len() as u32).collect();
    (s.first, s.inner) = (s.points.len(), s.tris.len());
    let depth = Depth { points, tris, reach: 2. * zone.step };
    let inner = crossing.keep(1, |i| depth.at(wall[i as usize]));
    s.loose = kept.failed + inner.failed;
    let mut name = vec![u32::MAX; wall.len()];
    for (t, _) in &inner.tris {
        let t = t.map(|i| {
            if i as usize >= wall.len() { return own + i - wall.len() as u32; }
            let n = &mut name[i as usize];
            if *n == u32::MAX { *n = s.points.len() as u32; s.points.push(wall[i as usize]); }
            *n
        });
        s.tris.push(t);
    }
    let at = &s.points[s.first..];
    s.wall = crate::scheduler::map(at.len(), Fill { color: 0, attrs: 0 }, &|i| {
        // Away from the hole, towards the matter that this face belongs to.
        let slope = |d: V3| field.sample(at[i] + d) - field.sample(at[i] - d);
        let h = 0.5 * grid;
        matter.wall(at[i], -unit(v3(slope(X * h), slope(Y * h), slope(Z * h))))
    });
    s.settle(points, tris);
    s
}

impl Opened {
    /// A point on the skin between two others.
    fn between(&mut self, a: u32, b: u32, u: f32) -> u32 {
        let (i, j) = (a as usize, b as usize);
        self.points.push(if u == 0.5 { (self.points[i] + self.points[j]) * 0.5 } else { blend(self.points[i], self.points[j], u) });
        self.origins.push(Origin::between(self.origins[i], self.origins[j], u));
        self.points.len() as u32 - 1
    }
    /// Split long edges near the hole. The choice belongs to the edge, so the
    /// two triangles that share it always agree.
    fn refine(&mut self, tris: &[([u32; 3], u32)], zone: &Zone, step: f32) -> Vec<([u32; 3], u32)> {
        let mut split: FastMap<(u32, u32), u32> = FastMap::default();
        // Edges that may be split: those of every face near the hole, and all
        // that come of splitting them. A near face may split any of its sides,
        // so it always halves its longest. A far one only follows its
        // neighbour's edge. Either way the lengths fall and the work ends.
        let mut soft: FastSet<(u32, u32)> = FastSet::default();
        let key = |a: u32, b: u32| (a.min(b), a.max(b));
        let mut work: Vec<([u32; 3], bool, u32)> = Vec::with_capacity(tris.len());
        for &(t, from) in tris {
            let near = zone.meets(t.map(|i| self.points[i as usize])).next().is_some();
            if near { for i in 0..3 { soft.insert(key(t[i], t[(i + 1) % 3])); } }
            work.push((t, near, from));
        }
        let mut fine = Vec::new();
        while let Some((t, near, from)) = work.pop() {
            let l = |i: usize| distance_squared(self.points[t[i] as usize], self.points[t[(i + 1) % 3] as usize]);
            let long = (0..3).filter(|&i| l(i) > sq(step) && soft.contains(&key(t[i], t[(i + 1) % 3])))
                .max_by(|&i, &j| l(i).total_cmp(&l(j)).then((t[i] + t[(i + 1) % 3]).cmp(&(t[j] + t[(j + 1) % 3]))));
            let Some(i) = long else { fine.push((t, from)); continue };
            let (a, b, c) = (t[i], t[(i + 1) % 3], t[(i + 2) % 3]);
            let m = *split.entry(key(a, b)).or_insert_with(|| self.between(a, b, 0.5));
            soft.insert(key(a, m));
            soft.insert(key(m, b));
            if near { soft.insert(key(m, c)); }
            work.push(([a, m, c], near, from));
            work.push(([m, b, c], near, from));
        }
        fine
    }
    /// Find the place on the original skin that each point of the wall is
    /// nearest to.
    fn settle(&mut self, points: &[V3], tris: &[[u32; 3]]) {
        let wall = &self.points[self.first..];
        if wall.is_empty() { return; }
        // No point of the wall is farther from the skin than from the rim.
        let (mut lo, mut hi) = (wall[0], wall[0]);
        for &p in wall { lo = vmin(lo, p); hi = vmax(hi, p); }
        let reach = self.rim.first().map_or(f32::INFINITY, |&i| { let r = self.points[i as usize]; length(vmax(hi - r, r - lo)) });
        let (lo, hi) = (lo - reach, hi + reach);
        let near: Vec<[u32; 3]> = tris.iter().copied().filter(|t| {
            let v = t.map(|i| points[i as usize]);
            !(vmin(vmin(v[0], v[1]), v[2]).gt(hi).any() || vmax(vmax(v[0], v[1]), v[2]).lt(lo).any())
        }).collect();
        let tree = Tree::new(points, near);
        let found = crate::scheduler::map(wall.len(), Origin::of(0), &|i| tree.nearest(wall[i]));
        self.origins.extend(found);
    }
    /// Follow the original skin from `rest` to wherever its points are now. A
    /// point of the wall keeps its place beside the face it is nearest to.
    pub fn follow(&self, rest: &[V3], now: &[V3]) -> Vec<V3> {
        self.origins.iter().enumerate().map(|(i, o)| {
            let to = o.mean(|k| now[k as usize]);
            if i < self.first { return to; }
            let d = self.points[i] - o.mean(|k| rest[k as usize]);
            let sides = |at: &[V3]| { let [a, b, c] = o.from.map(|k| at[k as usize]); let n = cross(b - a, c - a); (b - a, c - a, n / max(1e-30, length(n))) };
            let ((e, f, n), (e2, f2, n2)) = (sides(rest), sides(now));
            let (h, k) = (dot(cross(f, n), e), dot(cross(n, e), f));
            if h == 0. || k == 0. { return to + d; }
            to + e2 * (dot(d, cross(f, n)) / h) + f2 * (dot(d, cross(n, e)) / k) + n2 * dot(d, n)
        }).collect()
    }
}

/// Depth below the closed skin. Beyond `reach` of it all counts as inside.
struct Depth<'a> { points: &'a [V3], tris: &'a [[u32; 3]], reach: f32 }
impl Depth<'_> {
    fn at(&self, p: V3) -> f32 {
        let (mut best, mut side) = (self.reach, -1.);
        for t in self.tris {
            let [a, b, c] = t.map(|i| self.points[i as usize]);
            if (vmin(vmin(a, b), c) - p).gt(best).any() || (p - vmax(vmax(a, b), c)).gt(best).any() { continue; }
            let q = nearest(p, a, b, c).0;
            let (d, s) = (distance(p, q), dot(p - q, face(a, b, c)));
            // At a shared edge, trust the face that looks at the point.
            if d < best - 1e-6 || (d < best + 1e-6 && s.abs() > f32::abs(side)) { best = d; side = s; }
        }
        if side > 0. { -best } else { best }
    }
}
/// The place on a triangle nearest to `p`, and the shares of its corners.
pub fn nearest(p: V3, a: V3, b: V3, c: V3) -> (V3, [f32; 3]) {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (dot(ab, ap), dot(ac, ap));
    if d1 <= 0. && d2 <= 0. { return (a, [1., 0., 0.]); }
    let bp = p - b;
    let (d3, d4) = (dot(ab, bp), dot(ac, bp));
    if d3 >= 0. && d4 <= d3 { return (b, [0., 1., 0.]); }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0. && d1 >= 0. && d3 <= 0. { let u = d1 / (d1 - d3); return (a + ab * u, [1. - u, u, 0.]); }
    let cp = p - c;
    let (d5, d6) = (dot(ab, cp), dot(ac, cp));
    if d6 >= 0. && d5 <= d6 { return (c, [0., 0., 1.]); }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0. && d2 >= 0. && d6 <= 0. { let u = d2 / (d2 - d6); return (a + ac * u, [1. - u, 0., u]); }
    let va = d3 * d6 - d5 * d4;
    if va <= 0. && d4 - d3 >= 0. && d5 - d6 >= 0. { let u = (d4 - d3) / ((d4 - d3) + (d5 - d6)); return (b + (c - b) * u, [0., 1. - u, u]); }
    let n = 1. / (va + vb + vc);
    (a + ab * (vb * n) + ac * (vc * n), [1. - vb * n - vc * n, vb * n, vc * n])
}
/// Faces halved by the middle of their longest side, again and again.
struct Tree<'a> { points: &'a [V3], tris: Vec<[u32; 3]>, boxes: Vec<(V3, V3)> }
impl<'a> Tree<'a> {
    const LEAF: usize = 4;
    fn new(points: &'a [V3], tris: Vec<[u32; 3]>) -> Tree<'a> {
        let mut t = Tree { points, boxes: Vec::new(), tris };
        let n = t.tris.len();
        t.build(0, 0, n);
        t
    }
    fn build(&mut self, node: usize, lo: usize, hi: usize) {
        let at = |i: u32| self.points[i as usize];
        let (mut a, mut b) = (V3::splat(f32::INFINITY), V3::splat(f32::NEG_INFINITY));
        for t in &self.tris[lo..hi] { for &i in t { a = vmin(a, at(i)); b = vmax(b, at(i)); } }
        if self.boxes.len() <= node { self.boxes.resize(node + 1, Default::default()); }
        self.boxes[node] = (a, b);
        if hi - lo <= Self::LEAF { return; }
        let d = b - a;
        let axis = if d.x >= d.y && d.x >= d.z { X } else if d.y >= d.z { Y } else { Z };
        let mid = (lo + hi) / 2;
        let middle = |t: &[u32; 3]| dot(at(t[0]) + at(t[1]) + at(t[2]), axis);
        self.tris[lo..hi].select_nth_unstable_by(mid - lo, |s, t| middle(s).total_cmp(&middle(t)));
        self.build(2 * node + 1, lo, mid);
        self.build(2 * node + 2, mid, hi);
    }
    fn nearest(&self, p: V3) -> Origin {
        let mut best = (f32::INFINITY, Origin::of(0));
        self.search(p, 0, 0, self.tris.len(), &mut best);
        best.1
    }
    fn search(&self, p: V3, node: usize, lo: usize, hi: usize, best: &mut (f32, Origin)) {
        if hi - lo <= Self::LEAF {
            for &t in &self.tris[lo..hi] {
                let [a, b, c] = t.map(|i| self.points[i as usize]);
                let (q, share) = nearest(p, a, b, c);
                let d = distance_squared(p, q);
                if d < best.0 { *best = (d, Origin { from: t, share }); }
            }
            return;
        }
        let mid = (lo + hi) / 2;
        let far = |n: usize| { let (a, b) = self.boxes[n]; distance_squared(p, vmin(vmax(p, a), b)) };
        let (l, r) = ((far(2 * node + 1), 2 * node + 1, lo, mid), (far(2 * node + 2), 2 * node + 2, mid, hi));
        for (d, n, lo, hi) in if l.0 <= r.0 { [l, r] } else { [r, l] } { if d < best.0 { self.search(p, n, lo, hi, best); } }
    }
}
