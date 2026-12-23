//! Opens a closed skin where matter is gone from behind it. The skin is torn
//! along the edge of the hole, and the wall of the hole is joined to it, so
//! that both are one surface. Nothing here knows what the skin belongs to.
//!
//! All lengths follow from one step, `grid`. The hole is linear between the
//! corners of a grid that far apart, for the skin and for the wall alike.
use crate::error::FastMap;
use crate::math::*;
use crate::slicing::Fill;
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// What the hole is made in.
pub trait Matter {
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
pub struct Zone { step: f32, bins: FastMap<Key, bool> }
type Key = [i32; 3];
impl Zone {
    /// `places` are the spots of matter that is or was missing, and whether it
    /// still is.
    pub fn new(grid: f32, places: impl IntoIterator<Item = (V3, bool)>) -> Zone {
        let mut z = Zone { step: 4. * grid, bins: FastMap::default() };
        for (p, gone) in places {
            let b = z.bin(p);
            for x in -1..=1 { for y in -1..=1 { for w in -1..=1 { *z.bins.entry([b[0] + x, b[1] + y, b[2] + w]).or_insert(false) |= gone; } } }
        }
        z
    }
    #[inline] fn bin(&self, p: V3) -> Key { let q = p / self.step; [q.x.floor() as i32, q.y.floor() as i32, q.z.floor() as i32] }
    /// Is the skin refined here?
    pub fn near(&self, p: V3) -> bool { self.bins.contains_key(&self.bin(p)) }
    fn torn(&self, p: V3) -> bool { self.bins.get(&self.bin(p)) == Some(&true) }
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
    /// The points from here on belong to the wall of the hole.
    pub first: usize,
    /// What the wall shows, for each of its points.
    pub wall: Vec<Fill>,
    /// The faces from here on are the wall and the strip that joins it.
    pub inner: usize,
    /// Points where the skin is torn, and the edges between them.
    pub rim: Vec<u32>, pub seam: Vec<[u32; 2]>,
    /// Rings of torn skin or wall that found no partner. Should be none.
    pub loose: usize,
}

/// Nodes of the hole, remembered.
struct Field<'a, M: Matter + ?Sized> { matter: &'a M, grid: f32, value: FastMap<Key, f32> }
impl<M: Matter + ?Sized> Field<'_, M> {
    fn at(&self, k: Key) -> V3 { v3(k[0] as f32, k[1] as f32, k[2] as f32) * self.grid }
    fn node(&mut self, k: Key) -> f32 {
        if let Some(&f) = self.value.get(&k) { return f; }
        let f = self.matter.gone(self.at(k));
        self.value.insert(k, f);
        f
    }
    /// Linear inside each of six tetrahedra per cube, like the wall itself.
    fn sample(&mut self, p: V3) -> f32 {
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
}

/// Open the closed skin of `points` and `tris` where `matter` is gone. `gone`
/// lists the places of the missing matter, all of them inside `zone`.
pub fn open(points: &[V3], tris: &[[u32; 3]], matter: &(impl Matter + ?Sized), zone: &Zone, gone: &[V3]) -> Opened {
    let grid = zone.step * 0.25;
    let mut s = Opened { points: points.to_vec(), origins: (0..points.len() as u32).map(Origin::of).collect(), ..Default::default() };
    let mut field = Field { matter, grid, value: FastMap::default() };
    let mut value: FastMap<u32, f32> = FastMap::default();
    let mut torn: FastMap<(u32, u32), u32> = FastMap::default();
    for t in s.refine(tris, zone, 1.1 * grid) {
        let near = t.iter().any(|&i| zone.torn(s.points[i as usize]));
        if !near { s.tris.push(t); continue; }
        let f = t.map(|i| *value.entry(i).or_insert_with(|| field.sample(s.points[i as usize])));
        if f.iter().all(|&f| f <= 0.) { s.tris.push(t); continue; }
        let mut ring = Vec::with_capacity(4);
        let mut across = Vec::with_capacity(2);
        for i in 0..3 {
            let j = (i + 1) % 3;
            if f[i] <= 0. { ring.push(t[i]); }
            if (f[i] <= 0.) != (f[j] <= 0.) {
                let (a, b, fa, fb) = if t[i] < t[j] { (t[i], t[j], f[i], f[j]) } else { (t[j], t[i], f[j], f[i]) };
                let id = *torn.entry((a, b)).or_insert_with(|| s.between(a, b, clamp(fa / (fa - fb), 0.02, 0.98)));
                ring.push(id);
                across.push(id);
            }
        }
        if let [a, b] = across[..] { s.seam.push([a, b]); }
        for i in 2..ring.len() { s.tris.push([ring[0], ring[i - 1], ring[i]]); }
    }
    s.rim = torn.into_values().collect();
    s.rim.sort_unstable();
    (s.first, s.inner) = (s.points.len(), s.tris.len());
    if gone.is_empty() { return s; }
    let lips = s.cavity(&mut field, &Shell::new(points, tris, zone), gone);
    s.weld(lips, grid);
    for i in s.first..s.points.len() {
        let p = s.points[i];
        // Away from the hole, towards the matter that this face belongs to.
        let mut slope = |d: V3| field.sample(p + d) - field.sample(p - d);
        let h = 0.5 * grid;
        let g = v3(slope(X * h), slope(Y * h), slope(Z * h));
        s.wall.push(matter.wall(p, -unit(g)));
    }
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
    fn refine(&mut self, tris: &[[u32; 3]], zone: &Zone, step: f32) -> Vec<[u32; 3]> {
        let mut split: FastMap<(u32, u32), u32> = FastMap::default();
        // Edges that may be split: those of every face near the hole, and all
        // that come of splitting them. A near face may split any of its sides,
        // so it always halves its longest. A far one only follows its
        // neighbour's edge. Either way the lengths fall and the work ends.
        let mut soft: HashSet<(u32, u32)> = Default::default();
        let key = |a: u32, b: u32| (a.min(b), a.max(b));
        let mut work: Vec<([u32; 3], bool)> = Vec::with_capacity(tris.len());
        for &t in tris {
            let near = zone.meets(t.map(|i| self.points[i as usize])).next().is_some();
            if near { for i in 0..3 { soft.insert(key(t[i], t[(i + 1) % 3])); } }
            work.push((t, near));
        }
        let mut fine = Vec::new();
        while let Some((t, near)) = work.pop() {
            let l = |i: usize| distance_squared(self.points[t[i] as usize], self.points[t[(i + 1) % 3] as usize]);
            let long = (0..3).filter(|&i| l(i) > sq(step) && soft.contains(&key(t[i], t[(i + 1) % 3])))
                .max_by(|&i, &j| l(i).total_cmp(&l(j)).then((t[i] + t[(i + 1) % 3]).cmp(&(t[j] + t[(j + 1) % 3]))));
            let Some(i) = long else { fine.push(t); continue };
            let (a, b, c) = (t[i], t[(i + 1) % 3], t[(i + 2) % 3]);
            let m = *split.entry(key(a, b)).or_insert_with(|| self.between(a, b, 0.5));
            soft.insert(key(a, m));
            soft.insert(key(m, b));
            if near { soft.insert(key(m, c)); }
            work.push(([a, m, c], near));
            work.push(([m, b, c], near));
        }
        fine
    }
    /// The wall of the hole, cut from the same field as the edge of the skin.
    /// Returns the edges where it ends at the skin.
    fn cavity(&mut self, field: &mut Field<impl Matter + ?Sized>, shell: &Shell, gone: &[V3]) -> Vec<[u32; 2]> {
        let mut cubes: BTreeSet<Key> = BTreeSet::new();
        for &p in gone {
            let q = p / field.grid;
            for x in -3..=2 { for y in -3..=2 { for z in -3..=2 { cubes.insert([q.x.floor() as i32 + x, q.y.floor() as i32 + y, q.z.floor() as i32 + z]); } } }
        }
        let mut depth: FastMap<Key, f32> = FastMap::default();
        let mut corner: FastMap<(Key, Key), u32> = FastMap::default();
        let mut trim: FastMap<[(Key, Key); 2], u32> = FastMap::default();
        let mut lips: Vec<[u32; 2]> = Vec::new();
        const ORDERS: [[usize; 3]; 6] = [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]];
        for cube in cubes {
            for order in ORDERS {
                let mut k = [cube; 4];
                for i in 0..3 { k[i + 1] = k[i]; k[i + 1][order[i]] += 1; }
                let f = k.map(|k| field.node(k));
                let inside = f.iter().filter(|&&f| f > 0.).count();
                if inside == 0 || inside == 4 { continue; }
                let at = k.map(|k| field.at(k));
                let d: [f32; 4] = std::array::from_fn(|i| *depth.entry(k[i]).or_insert_with(|| shell.depth(at[i])));
                // Corners of the cut, each with its depth below the skin.
                let (mut void, mut solid): (Vec<usize>, Vec<usize>) = (Vec::new(), Vec::new());
                for i in 0..4 { if f[i] > 0. { void.push(i) } else { solid.push(i) } }
                let mut ring: Vec<(V3, f32, (Key, Key))> = Vec::new();
                let mut edge = |a: usize, b: usize| {
                    let (a, b) = if k[a] < k[b] { (a, b) } else { (b, a) };
                    let u = f[a] / (f[a] - f[b]);
                    ring.push((blend(at[a], at[b], u), blend(d[a], d[b], u), (k[a], k[b])));
                };
                match void.len() {
                    1 => for &b in &solid { edge(void[0], b); },
                    3 => for &a in &void { edge(a, solid[0]); },
                    _ => { edge(void[0], solid[0]); edge(void[0], solid[1]); edge(void[1], solid[1]); edge(void[1], solid[0]); }
                }
                // Face the hole. The order of the corners tells the side even
                // where the cut shrinks to a point.
                let odd = |l: &[usize]| (0..l.len()).flat_map(|i| (0..i).map(move |j| (i, j))).filter(|&(i, j)| l[j] > l[i]).count() % 2 == 1;
                if odd(&order) == odd(&[void, solid].concat()) { ring.reverse(); }
                // Trim what would stand out of the skin.
                let (mut face, mut lip): (Vec<u32>, Vec<u32>) = (Vec::new(), Vec::new());
                for i in 0..ring.len() {
                    let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
                    if a.1 >= 0. { face.push(*corner.entry(a.2).or_insert_with(|| { self.points.push(a.0); self.points.len() as u32 - 1 })); }
                    if (a.1 >= 0.) != (b.1 >= 0.) {
                        // The neighbour across this face finds the same point.
                        let id = *trim.entry(if a.2 < b.2 { [a.2, b.2] } else { [b.2, a.2] }).or_insert_with(|| {
                            self.points.push(blend(a.0, b.0, a.1 / (a.1 - b.1)));
                            self.points.len() as u32 - 1
                        });
                        face.push(id);
                        lip.push(id);
                    }
                }
                if let [a, b] = lip[..] { if a != b { lips.push([a, b]); } }
                for i in 2..face.len() { self.tris.push([face[0], face[i - 1], face[i]]); }
            }
        }
        lips
    }
    /// Join the wall to the torn skin with faces that use the points of both,
    /// so the two are one surface and nothing can part them.
    fn weld(&mut self, lips: Vec<[u32; 2]>, grid: f32) {
        let (skin, wall) = (loops(&self.seam), loops(&lips));
        let mut taken = vec![false; wall.len()];
        for a in &skin {
            let gap = |b: &[u32]| a.iter().map(|&i| b.iter().map(|&j| distance(self.points[i as usize], self.points[j as usize])).fold(f32::INFINITY, min)).sum::<f32>() / a.len() as f32;
            let Some((g, k)) = (0..wall.len()).filter(|&k| !taken[k]).map(|k| (gap(&wall[k]), k)).min_by(|a, b| a.0.total_cmp(&b.0)) else { self.cap(a, grid); continue };
            if g > 1.5 * grid { self.cap(a, grid); continue; }
            taken[k] = true;
            self.zip(a, &wall[k]);
        }
        for (ring, taken) in wall.iter().zip(taken) { if !taken { self.cap(ring, grid); } }
    }
    /// Close a speck that only one of the two surfaces shows. Anything larger
    /// is a mistake and stays open to be counted.
    fn cap(&mut self, ring: &[u32], grid: f32) {
        let at = |i: u32| self.points[i as usize];
        if ring.iter().any(|&i| distance(at(i), at(ring[0])) > 2. * grid) { self.loose += 1; return; }
        let along = |a: u32, b: u32| self.tris.iter().any(|t| (0..3).any(|k| t[k] == a && t[(k + 1) % 3] == b));
        let same = along(ring[0], ring[1]);
        for i in 2..ring.len() { self.tris.push(if same { [ring[0], ring[i], ring[i - 1]] } else { [ring[0], ring[i - 1], ring[i]] }); }
    }
    fn zip(&mut self, a: &[u32], b: &[u32]) {
        let at = |i: u32| self.points[i as usize];
        // Start both rings side by side and run them the same way around.
        let start = (0..b.len()).min_by(|&i, &j| distance(at(b[i]), at(a[0])).total_cmp(&distance(at(b[j]), at(a[0])))).unwrap();
        let area = |l: &[u32]| (0..l.len()).fold(V3::ZERO, |n, i| n + cross(at(l[i]) - at(l[0]), at(l[(i + 1) % l.len()]) - at(l[0])));
        let way = if dot(area(a), area(b)) < 0. { b.len() - 1 } else { 1 };
        let b: Vec<u32> = (0..b.len()).map(|i| b[(start + i * way) % b.len()]).collect();
        // The cheapest strip between the rings, by the length of its rungs.
        let (n, m) = (a.len(), b.len());
        let rung = |i: usize, j: usize| distance(at(a[i % n]), at(b[j % m]));
        let mut cost = vec![f32::MAX; (n + 1) * (m + 1)];
        cost[0] = 0.;
        for i in 0..=n { for j in 0..=m {
            if i + j == 0 { continue; }
            let from = min(if i > 0 { cost[(i - 1) * (m + 1) + j] } else { f32::MAX }, if j > 0 { cost[i * (m + 1) + j - 1] } else { f32::MAX });
            cost[i * (m + 1) + j] = from + rung(i, j);
        } }
        let (mut i, mut j, mut strip) = (n, m, Vec::new());
        while i + j > 0 {
            let back = i > 0 && (j == 0 || cost[(i - 1) * (m + 1) + j] <= cost[i * (m + 1) + j - 1]);
            if back { strip.push([a[i % n], a[i - 1], b[j % m]]); i -= 1; } else { strip.push([b[j - 1], b[j % m], a[i % n]]); j -= 1; }
        }
        // Face the same way as the skin, whose own faces run along `a`.
        let along = |t: &[u32; 3]| (0..3).any(|k| t[k] == a[0] && t[(k + 1) % 3] == a[1 % n]);
        if self.tris[..self.inner].iter().any(along) == strip.iter().any(along) { for t in &mut strip { t.swap(0, 1); } }
        self.tris.extend(strip);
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
        let found: Vec<Origin> = wall.iter().map(|&p| tree.nearest(p)).collect();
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

/// Follow edges from end to end into closed rings.
fn loops(edges: &[[u32; 2]]) -> Vec<Vec<u32>> {
    let mut next: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
    for &[a, b] in edges { next.entry(a).or_default().push(b); next.entry(b).or_default().push(a); }
    let mut out = Vec::new();
    while let Some(&first) = next.keys().next() {
        let (mut ring, mut at) = (vec![first], first);
        while let Some(to) = next.get_mut(&at).and_then(|n| n.pop()) {
            if next[&at].is_empty() { next.remove(&at); }
            if let Some(n) = next.get_mut(&to) {
                if let Some(k) = n.iter().position(|&x| x == at) { n.swap_remove(k); }
                if n.is_empty() { next.remove(&to); }
            }
            if to == first { break; }
            ring.push(to);
            at = to;
        }
        next.remove(&first).filter(|n| !n.is_empty()).map(|n| next.insert(first, n));
        if ring.len() > 2 { out.push(ring); }
    }
    out
}

/// Signed depth below the original skin, near the hole.
struct Shell<'a> { zone: &'a Zone, tris: Vec<[V3; 3]>, bins: FastMap<Key, Vec<u32>> }
impl<'a> Shell<'a> {
    fn new(points: &[V3], tris: &[[u32; 3]], zone: &'a Zone) -> Shell<'a> {
        let mut s = Shell { zone, tris: Vec::new(), bins: FastMap::default() };
        for t in tris {
            let v = t.map(|i| points[i as usize]);
            let before = s.tris.len() as u32;
            let mut met = false;
            for k in zone.meets(v) { s.bins.entry(k).or_default().push(before); met = true; }
            if met { s.tris.push(v); }
        }
        s
    }
    fn depth(&self, p: V3) -> f32 {
        let (k, mut best, mut side) = (self.zone.bin(p), f32::MAX, 1.);
        for x in -1..=1 { for y in -1..=1 { for z in -1..=1 {
            for &t in self.bins.get(&[k[0] + x, k[1] + y, k[2] + z]).into_iter().flatten() {
                let [a, b, c] = self.tris[t as usize];
                let q = nearest(p, a, b, c).0;
                let (d, s) = (distance(p, q), dot(p - q, face(a, b, c)));
                // At a shared edge, trust the face that looks at the point.
                if d < best - 1e-6 || (d < best + 1e-6 && s.abs() > f32::abs(side)) { best = d; side = s; }
            }
        } } }
        if best == f32::MAX { self.zone.step } else if side > 0. { -best } else { best }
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
