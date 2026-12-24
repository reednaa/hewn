//! Cover a flat region with triangles. Directed edges bound the region, which
//! lies to the left of each. Every edge of the outline is used once and every
//! edge inside twice in opposite directions, whatever rounding does, because a
//! step only ever cuts off a corner, divides a face or turns an edge.
use crate::error::{FastMap, FastSet};

pub type P2 = [f64; 2];
/// Rings of edge numbers. The first bounds a piece, the others its holes.
pub type Region = Vec<Vec<u32>>;

/// Twice the area of a triangle, positive when it runs counterclockwise.
#[inline(always)] fn turn(a: P2, b: P2, c: P2) -> f64 { (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]) }
#[inline(always)] fn apart(a: P2, b: P2) -> f64 { (b[0] - a[0]) * (b[0] - a[0]) + (b[1] - a[1]) * (b[1] - a[1]) }

/// Follow edges into closed rings. An edge and its reverse cancel. Where rings
/// touch, each keeps to its own piece. The error is the number of loose ends.
pub fn rings(at: &[P2], edges: &[[u32; 2]]) -> Result<Vec<Vec<u32>>, usize> {
    let mut first = vec![0u32; at.len() + 1];
    for e in edges { first[e[0] as usize + 1] += 1; }
    for i in 0..at.len() { first[i + 1] += first[i]; }
    let mut exits = vec![0u32; edges.len()];
    let mut end = first.clone();
    for (i, e) in edges.iter().enumerate() {
        let k = &mut end[e[0] as usize];
        exits[*k as usize] = i as u32;
        *k += 1;
    }
    let leaving = |p: u32| &exits[first[p as usize] as usize..first[p as usize + 1] as usize];
    let mut gone = vec![false; edges.len()];
    let mut excess = vec![0i32; at.len()];
    for (i, &[a, b]) in edges.iter().enumerate() {
        if gone[i] { continue; }
        if a == b { gone[i] = true; continue; }
        if let Some(&j) = leaving(b).iter().find(|&&j| !gone[j as usize] && edges[j as usize][1] == a) { gone[i] = true; gone[j as usize] = true; continue; }
        excess[a as usize] += 1;
        excess[b as usize] -= 1;
    }
    let loose: i32 = excess.iter().map(|&n| n.max(0)).sum();
    if loose > 0 { return Err(loose as usize); }
    let mut next = vec![u32::MAX; edges.len()];
    let mut taken = vec![false; edges.len()];
    for (i, &[a, b]) in edges.iter().enumerate() {
        if gone[i] { continue; }
        let ways = leaving(b);
        let on = if let [one] = ways { *one } else {
            // The piece on the left ends at the first exit clockwise from here.
            let (p, back) = (at[b as usize], at[a as usize]);
            let angle = |j: u32| {
                let q = at[edges[j as usize][1] as usize];
                let (q, r) = ([q[0] - p[0], q[1] - p[1]], [back[0] - p[0], back[1] - p[1]]);
                let t = (q[0] * r[1] - q[1] * r[0]).atan2(q[0] * r[0] + q[1] * r[1]);
                if t <= 0. { t + std::f64::consts::TAU } else { t }
            };
            *ways.iter().filter(|&&j| !gone[j as usize] && !taken[j as usize]).min_by(|&&i, &&j| angle(i).total_cmp(&angle(j))).expect("as many ways out as in")
        };
        taken[on as usize] = true;
        next[i] = on;
    }
    let mut found = Vec::new();
    for i in 0..edges.len() {
        if gone[i] { continue; }
        let (mut ring, mut e) = (Vec::new(), i);
        while !gone[e] { gone[e] = true; ring.push(e as u32); e = next[e] as usize; }
        found.push(ring);
    }
    Ok(found)
}
/// The points where an open path ends, whichever way its edges run.
pub fn loose(points: usize, edges: &[[u32; 2]]) -> FastSet<u32> {
    let mut odd = vec![false; points];
    for &[a, b] in edges { odd[a as usize] ^= true; odd[b as usize] ^= true; }
    (0..points as u32).filter(|&i| odd[i as usize]).collect()
}
/// Part of an outline between two loose ends. `sweep` is twice the area between
/// it and the origin.
struct Path { tail: u32, head: u32, long: f64, sweep: f64, edges: Vec<u32> }
/// Close every open path with straight edges, or drop it if `may` says no.
/// Paths whose ends nearly meet, beside their own length, are parts of one
/// torn outline and are joined first. What is left closes on itself.
pub fn close(at: &[P2], edges: &mut Vec<[u32; 2]>, may: impl Fn(&[u32]) -> bool) {
    let mut ways: Vec<Vec<u32>> = vec![Vec::new(); at.len()];
    for (i, &[a, b]) in edges.iter().enumerate() { if a != b { ways[a as usize].push(i as u32); ways[b as usize].push(i as u32); } }
    let mut used = vec![false; edges.len()];
    let origin = at.first().copied().unwrap_or_default();
    let sweep = |a: u32, b: u32| turn(origin, at[a as usize], at[b as usize]);
    let gap = |a: u32, b: u32| apart(at[a as usize], at[b as usize]).sqrt();
    let mut paths: Vec<Path> = Vec::new();
    let mut dropped = Vec::new();
    for start in 0..at.len() as u32 {
        if ways[start as usize].len() % 2 == 0 { continue; }
        let mut path = Path { tail: start, head: start, long: 0., sweep: 0., edges: Vec::new() };
        while let Some(&e) = ways[path.head as usize].iter().find(|&&e| !used[e as usize]) {
            used[e as usize] = true;
            let [a, b] = edges[e as usize];
            let to = if a == path.head { b } else { a };
            path.edges.push(e);
            path.long += gap(a, b);
            path.sweep += sweep(path.head, to);
            path.head = to;
        }
        // The other end of a path that was followed before has no way left.
        let Some(&first) = path.edges.first() else { continue };
        if !may(&path.edges) { dropped.extend(path.edges); continue; }
        if edges[first as usize][0] != start { (path.tail, path.head, path.sweep) = (path.head, path.tail, -path.sweep); }
        paths.push(path);
    }
    // One that runs straight, such as that of a loose sheet, bounds nothing.
    let flat = |p: &Path| (p.sweep + sweep(p.head, p.tail)).abs() < 1e-5 * p.long * p.long;
    loop {
        // Ends are numbered twice their path, and one more for the head.
        let point = |e: usize| if e & 1 == 0 { paths[e / 2].tail } else { paths[e / 2].head };
        let mut ends: Vec<usize> = (0..2 * paths.len()).collect();
        ends.sort_by(|&a, &b| at[point(a) as usize][0].total_cmp(&at[point(b) as usize][0]));
        let most = paths.iter().fold(0f64, |m, p| m.max(p.long));
        let mut near: Vec<(f64, usize, usize)> = Vec::new();
        for (k, &e) in ends.iter().enumerate() {
            for &f in ends[k + 1..].iter().take_while(|&&f| at[point(f) as usize][0] <= at[point(e) as usize][0] + 0.1 * most) {
                let d = gap(point(e), point(f));
                // Two heads or two tails meet only where faces are turned over.
                if e / 2 != f / 2 && d <= 0.1 * paths[e / 2].long.max(paths[f / 2].long) { near.push((if e & 1 == f & 1 { 4. * d } else { d }, e.min(f), e.max(f))); }
            }
        }
        for (i, p) in paths.iter().enumerate() { let d = gap(p.tail, p.head); if d < 0.5 * p.long && !flat(p) { near.push((d, 2 * i, 2 * i + 1)); } }
        if near.is_empty() { break; }
        near.sort_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
        let mut mate = vec![usize::MAX; 2 * paths.len()];
        for (_, e, f) in near {
            if mate[e] != usize::MAX || mate[f] != usize::MAX { continue; }
            (mate[e], mate[f]) = (f, e);
            let (a, b) = if e & 1 == 1 { (point(e), point(f)) } else { (point(f), point(e)) };
            if a != b { edges.push([a, b]); }
        }
        // Each row of joined paths is one path from here on.
        let mut rows = Vec::new();
        for e in 0..mate.len() {
            if mate[e] != usize::MAX || paths[e / 2].edges.is_empty() { continue; }
            let (mut e, mut row): (usize, Option<Path>) = (e, None);
            loop {
                let p = &mut paths[e / 2];
                let mut p = Path { edges: std::mem::take(&mut p.edges), ..*p };
                if e & 1 == 1 { (p.tail, p.head, p.sweep) = (p.head, p.tail, -p.sweep); }
                row = Some(match row {
                    None => p,
                    Some(mut r) => { r.long += p.long; r.sweep += sweep(r.head, p.tail) + p.sweep; r.head = p.head; r.edges.append(&mut p.edges); r }
                });
                if mate[e ^ 1] == usize::MAX { break; }
                e = mate[e ^ 1];
            }
            rows.extend(row);
        }
        paths = rows;
    }
    for p in paths { if flat(&p) { dropped.extend(p.edges); } else { edges.push([p.head, p.tail]); } }
    for e in dropped { let a = edges[e as usize][0]; edges[e as usize] = [a, a]; }
}
/// An outline after something was taken from it. Points are numbered through
/// its own, then those of the other outline, then the crossings.
pub struct Less { pub edges: Vec<[u32; 2]>, pub crossings: Vec<P2>, /** The own edge that each came from. */ pub source: Vec<u32> }
/// Take away whatever another outline surrounds. None if that changes nothing.
pub fn without(at: &[P2], edges: &[[u32; 2]], other: &[P2], others: &[[u32; 2]]) -> Option<Less> {
    let count = at.len() as u32;
    let mut cuts: [Vec<Vec<(f64, u32)>>; 2] = [vec![Vec::new(); edges.len()], vec![Vec::new(); others.len()]];
    let mut crossings: Vec<P2> = Vec::new();
    let mut order: Vec<(f64, f64, u32)> = others.iter().enumerate().map(|(j, e)| { let [c, d] = e.map(|i| other[i as usize]); (c[0].min(d[0]), c[0].max(d[0]), j as u32) }).collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    let widest = order.iter().fold(0f64, |w, o| w.max(o.1 - o.0));
    for (i, e) in edges.iter().enumerate() {
        let [a, b] = e.map(|i| at[i as usize]);
        let (low, high) = (a[0].min(b[0]), a[0].max(b[0]));
        for &(_, end, j) in &order[order.partition_point(|o| o.0 < low - widest)..] {
            let [c, d] = others[j as usize].map(|i| other[i as usize]);
            if c[0].min(d[0]) > high { break; }
            if end < low || c[1].max(d[1]) < a[1].min(b[1]) || c[1].min(d[1]) > a[1].max(b[1]) { continue; }
            let (s, t) = (turn(a, b, c), turn(a, b, d));
            let (u, v) = (turn(c, d, a), turn(c, d, b));
            if (s > 0.) == (t > 0.) || (u > 0.) == (v > 0.) { continue; }
            let f = u / (u - v);
            let n = count + other.len() as u32 + crossings.len() as u32;
            crossings.push([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]);
            cuts[0][i].push((f, n));
            cuts[1][j as usize].push((s / (s - t), n));
        }
    }
    let place = |i: u32| if i < count { at[i as usize] } else if (i - count) < other.len() as u32 { other[(i - count) as usize] } else { crossings[i as usize - at.len() - other.len()] };
    let within = |at: &[P2], edges: &[[u32; 2]], p: P2| edges.iter().map(|e| {
        let [a, b] = e.map(|i| at[i as usize]);
        if (a[1] > p[1]) == (b[1] > p[1]) || (turn(a, b, p) > 0.) != (b[1] > a[1]) { 0 } else if b[1] > a[1] { 1 } else { -1 }
    }).sum::<i32>() > 0;
    let mut less = Less { edges: Vec::new(), crossings: Vec::new(), source: Vec::new() };
    let mut changed = false;
    for (which, edges_of) in [edges, others].into_iter().enumerate() {
        for (i, e) in edges_of.iter().enumerate() {
            let [first, last] = if which == 0 { *e } else { e.map(|i| i + count) };
            let cuts = &mut cuts[which][i];
            cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut p = first;
            for q in cuts.iter().map(|c| c.1).chain([last]) {
                let (a, b) = (place(p), place(q));
                let mid = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
                if which == 0 {
                    if within(other, others, mid) { changed = true; } else { less.edges.push([p, q]); less.source.push(i as u32); }
                } else if within(at, edges, mid) { changed = true; less.edges.push([q, p]); less.source.push(u32::MAX); }
                p = q;
            }
        }
    }
    less.crossings = crossings;
    changed.then_some(less)
}
/// Turn the edges of a skin whose faces disagree about which way is out, so that
/// matter is on the left of each. A ring inside an odd number of others is a
/// hole. The error is the number of gaps in the outline.
pub fn orient(at: &[P2], edges: &mut [[u32; 2]]) -> Result<(), usize> {
    let mut single: FastMap<(u32, u32), usize> = FastMap::default();
    for i in 0..edges.len() {
        let [a, b] = edges[i];
        if a == b { continue; }
        if let Some(j) = single.remove(&(a.min(b), a.max(b))) { (edges[i], edges[j]) = ([a, a], [a, a]); } else { single.insert((a.min(b), a.max(b)), i); }
    }
    let mut ways: Vec<Vec<u32>> = vec![Vec::new(); at.len()];
    for (i, &[a, b]) in edges.iter().enumerate() { if a != b { ways[a as usize].push(i as u32); ways[b as usize].push(i as u32); } }
    let odd = ways.iter().filter(|w| w.len() % 2 == 1).count();
    if odd > 0 { return Err(odd.div_ceil(2)); }
    let mut used = vec![false; edges.len()];
    let mut found: Vec<Vec<u32>> = Vec::new();
    for i in 0..edges.len() {
        let [start, mut p] = edges[i];
        if used[i] || start == p { continue; }
        used[i] = true;
        let mut ring = vec![i as u32];
        while p != start {
            let Some(&e) = ways[p as usize].iter().find(|&&e| !used[e as usize]) else { break };
            used[e as usize] = true;
            let [a, b] = &mut edges[e as usize];
            if *a != p { std::mem::swap(a, b); }
            p = *b;
            ring.push(e);
        }
        found.push(ring);
    }
    let inside: Vec<bool> = found.iter().enumerate().map(|(k, ring)| {
        let long = |e: u32| { let [a, b] = edges[e as usize]; apart(at[a as usize], at[b as usize]) };
        let [a, b] = edges[ring.iter().copied().max_by(|&a, &b| long(a).total_cmp(&long(b))).unwrap() as usize].map(|i| at[i as usize]);
        let p = [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5];
        found.iter().enumerate().filter(|&(j, r)| j != k && around(at, edges, r, p)).count() % 2 == 1
    }).collect();
    for (ring, inside) in found.iter().zip(inside) { if (area(at, edges, ring) < 0.) != inside { for &e in ring { edges[e as usize].swap(0, 1); } } }
    Ok(())
}
fn around(at: &[P2], edges: &[[u32; 2]], ring: &[u32], p: P2) -> bool {
    ring.iter().filter(|&&e| {
        let [a, b] = edges[e as usize].map(|i| at[i as usize]);
        (a[1] > p[1]) != (b[1] > p[1]) && p[0] < a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1])
    }).count() % 2 == 1
}
fn area(at: &[P2], edges: &[[u32; 2]], ring: &[u32]) -> f64 {
    let o = at[edges[ring[0] as usize][0] as usize];
    ring.iter().map(|&e| { let [a, b] = edges[e as usize]; turn(o, at[a as usize], at[b as usize]) }).sum::<f64>() * 0.5
}
/// Give each hole to the smallest ring around it. The direction of a ring says
/// whether it is a hole, so a solid inside another solid stays whole, and
/// where solids overlap, each of them is covered.
pub fn regions(at: &[P2], edges: &[[u32; 2]], rings: Vec<Vec<u32>>) -> Vec<Region> {
    let mut solid: Vec<(f64, [f64; 4], Region)> = Vec::new();
    let mut holes = Vec::new();
    for ring in rings {
        let a = area(at, edges, &ring);
        if a < 0. { holes.push(ring); continue; }
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for &e in &ring { let p = at[edges[e as usize][0] as usize]; b = [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]; }
        solid.push((a, b, vec![ring]));
    }
    for hole in holes {
        // Test a place just beside the longest edge, on the side of the matter.
        // A corner of the hole may lie on the ring itself.
        let long = |e: u32| { let [a, b] = edges[e as usize]; apart(at[a as usize], at[b as usize]) };
        let e = hole.iter().copied().max_by(|&a, &b| long(a).total_cmp(&long(b))).unwrap_or(0);
        let [a, b] = edges[e as usize].map(|i| at[i as usize]);
        let p = [(a[0] + b[0]) * 0.5 - (b[1] - a[1]) * 1e-4, (a[1] + b[1]) * 0.5 + (b[0] - a[0]) * 1e-4];
        let own = solid.iter_mut().filter(|(_, b, r)| p[0] >= b[0] && p[1] >= b[1] && p[0] <= b[2] && p[1] <= b[3] && around(at, edges, &r[0], p))
            .min_by(|a, b| a.0.total_cmp(&b.0));
        match own {
            Some(s) => s.2.push(hole),
            // A shell turned inside out. It keeps its direction.
            None => solid.push((0., [f64::MAX, f64::MAX, f64::MIN, f64::MIN], vec![hole])),
        }
    }
    solid.into_iter().map(|s| s.2).collect()
}

/// A corner of the ring that is still to be covered.
#[derive(Clone, Copy)]
struct Corner { i: u32, prev: u32, next: u32, gone: bool, dull: bool }
/// Corners that could lie in the way of a cut, by place.
struct Near { low: P2, scale: f64, wide: usize, high: usize, first: Vec<u32>, corner: Vec<u32> }
impl Near {
    fn new(at: &[P2], ring: &[Corner]) -> Near {
        let dull: Vec<u32> = (0..ring.len() as u32).filter(|&k| ring[k as usize].dull).collect();
        if dull.len() < 24 { return Near { low: [0.; 2], scale: 0., wide: 1, high: 1, first: vec![0, dull.len() as u32], corner: dull }; }
        let (mut low, mut top) = ([f64::MAX; 2], [f64::MIN; 2]);
        for c in ring { let p = at[c.i as usize]; for k in 0..2 { low[k] = low[k].min(p[k]); top[k] = top[k].max(p[k]); } }
        let (w, h) = (top[0] - low[0], top[1] - low[1]);
        let size = (w * h / dull.len() as f64).sqrt().max(w.max(h) / 1024.).max(1e-30);
        let (wide, high) = ((w / size) as usize + 1, (h / size) as usize + 1);
        let mut n = Near { low, scale: 1. / size, wide, high, first: vec![0; wide * high + 1], corner: vec![0; dull.len()] };
        let cells: Vec<usize> = dull.iter().map(|&k| n.cell(at[ring[k as usize].i as usize])).collect();
        for &c in &cells { n.first[c + 1] += 1; }
        for c in 0..wide * high { n.first[c + 1] += n.first[c]; }
        let mut end = n.first.clone();
        for (&k, &c) in dull.iter().zip(&cells) { n.corner[end[c] as usize] = k; end[c] += 1; }
        n
    }
    fn column(&self, p: P2) -> [usize; 2] { [(((p[0] - self.low[0]) * self.scale) as usize).min(self.wide - 1), (((p[1] - self.low[1]) * self.scale) as usize).min(self.high - 1)] }
    fn cell(&self, p: P2) -> usize { let [x, y] = self.column(p); y * self.wide + x }
    /// Whether a corner lies in the triangle or within `slack` of it, other than
    /// at its own corners.
    fn blocks(&self, at: &[P2], ring: &[Corner], [a, b, c]: [P2; 3], slack: f64) -> bool {
        let lo = self.column([a[0].min(b[0]).min(c[0]) - slack, a[1].min(b[1]).min(c[1]) - slack]);
        let hi = self.column([a[0].max(b[0]).max(c[0]) + slack, a[1].max(b[1]).max(c[1]) + slack]);
        let least = [(a, b), (b, c), (c, a)].map(|(a, b)| if slack > 0. { -slack * apart(a, b).sqrt() } else { 0. });
        (lo[1]..=hi[1]).any(|y| self.corner[self.first[y * self.wide + lo[0]] as usize..self.first[y * self.wide + hi[0] + 1] as usize].iter().any(|&k| {
            let n = &ring[k as usize];
            if n.gone || !n.dull { return false; }
            let p = at[n.i as usize];
            p != a && p != b && p != c && turn(a, b, p) >= least[0] && turn(b, c, p) >= least[1] && turn(c, a, p) >= least[2]
        }))
    }
}
/// Join a hole to the ring around it by a cut that is used in both directions.
fn bridge(at: &[P2], ring: &mut Vec<Corner>, start: u32, hole: u32) {
    let place = |c: &Corner| at[c.i as usize];
    let h = place(&ring[hole as usize]);
    let count = ring.len();
    let after = |ring: &[Corner], k: u32| ring[k as usize].next;
    // The nearest edge to the left, and of its two ends the one farther left.
    let (mut best, mut m) = (f64::NEG_INFINITY, None);
    let mut k = start;
    for _ in 0..count {
        let (p, q) = (place(&ring[k as usize]), place(&ring[after(ring, k) as usize]));
        if h[1] <= p[1] && h[1] >= q[1] && p[1] != q[1] {
            let x = p[0] + (h[1] - p[1]) * (q[0] - p[0]) / (q[1] - p[1]);
            if x <= h[0] && x > best { best = x; m = Some(if p[0] < q[0] { k } else { after(ring, k) }); }
        }
        k = after(ring, k);
        if k == start { break; }
    }
    let sees = |ring: &[Corner], k: u32| {
        let c = &ring[k as usize];
        let (a, p, n) = (place(c), place(&ring[c.prev as usize]), place(&ring[c.next as usize]));
        if turn(p, a, n) > 0. { turn(a, h, n) <= 0. && turn(a, p, h) <= 0. } else { turn(a, h, p) > 0. || turn(a, n, h) > 0. }
    };
    let to = match m {
        Some(first) if best < h[0] => {
            // Anything inside the triangle up to that end hides it. Take what
            // lies closest to the line straight to the left.
            let far = place(&ring[first as usize]);
            let (mut m, mut slope) = (first, f64::INFINITY);
            let mut k = first;
            for _ in 0..count {
                let p = place(&ring[k as usize]);
                let s = [turn([best, h[1]], h, p), turn(h, far, p), turn(far, [best, h[1]], p)];
                if p[0] < h[0] && p[0] >= far[0] && (s.iter().all(|&s| s >= 0.) || s.iter().all(|&s| s <= 0.)) && sees(ring, k) {
                    let t = (h[1] - p[1]).abs() / (h[0] - p[0]);
                    let within = |ring: &[Corner]| {
                        let (m, k) = (&ring[m as usize], &ring[k as usize]);
                        let o = place(m);
                        turn(place(&ring[m.prev as usize]), o, place(&ring[k.prev as usize])) > 0. && turn(place(&ring[k.next as usize]), o, place(&ring[m.next as usize])) > 0.
                    };
                    let o = place(&ring[m as usize]);
                    if t < slope || (t == slope && (p[0] > o[0] || (p[0] == o[0] && within(ring)))) { m = k; slope = t; }
                }
                k = after(ring, k);
                if k == first { break; }
            }
            m
        }
        Some(m) => m,
        // Rounding hid the ring. Any corner closes the surface.
        None => {
            let (mut k, mut near) = (start, (f64::MAX, start));
            for _ in 0..count {
                let d = apart(place(&ring[k as usize]), h);
                if d < near.0 { near = (d, k); }
                k = after(ring, k);
                if k == start { break; }
            }
            near.1
        }
    };
    let (a2, b2) = (count as u32, count as u32 + 1);
    let (a, b) = (ring[to as usize], ring[hole as usize]);
    ring.push(Corner { prev: b2, ..a });
    ring.push(Corner { next: a2, ..b });
    ring[a.next as usize].prev = a2;
    ring[to as usize].next = hole;
    ring[hole as usize].prev = to;
    ring[b.prev as usize].next = b2;
}
/// Cut a piece into triangles between the points of its own outline.
pub fn clip(at: &[P2], piece: &[Vec<u32>], out: &mut Vec<[u32; 3]>) {
    let mut ring: Vec<Corner> = Vec::with_capacity(piece.iter().map(|r| r.len() + 2).sum());
    let mut heads = Vec::with_capacity(piece.len());
    for r in piece {
        let (first, n) = (ring.len() as u32, r.len() as u32);
        ring.extend(r.iter().zip(0..).map(|(&i, k)| Corner { i, prev: first + (k + n - 1) % n, next: first + (k + 1) % n, gone: false, dull: false }));
        // Holes are joined at their leftmost corner.
        heads.push((first..first + n).min_by(|&a, &b| { let p = |k: u32| at[ring[k as usize].i as usize]; p(a)[0].total_cmp(&p(b)[0]).then(p(a)[1].total_cmp(&p(b)[1])) }).unwrap_or(first));
    }
    let twice: f64 = piece[0].iter().zip(piece[0].iter().cycle().skip(1)).map(|(&a, &b)| turn(at[piece[0][0] as usize], at[a as usize], at[b as usize])).sum();
    let back = twice < 0.;
    if back { for c in &mut ring { std::mem::swap(&mut c.prev, &mut c.next); } }
    heads[1..].sort_by(|&a, &b| at[ring[a as usize].i as usize][0].total_cmp(&at[ring[b as usize].i as usize][0]));
    for k in 1..heads.len() { bridge(at, &mut ring, heads[0], heads[k]); }
    let corner = |ring: &[Corner], k: u32| { let c = &ring[k as usize]; [ring[c.prev as usize].i, c.i, ring[c.next as usize].i].map(|i| at[i as usize]) };
    // A corner that hardly bends would give a sliver.
    let sharp = |[a, b, c]: [P2; 3]| { let t = turn(a, b, c); t > 0. && t * t > 1e-8 * apart(a, b) * apart(b, c) };
    for k in 0..ring.len() as u32 { ring[k as usize].dull = !sharp(corner(&ring, k)); }
    let near = Near::new(at, &ring);
    let (mut left, mut k, mut tries, mut ease) = (ring.len(), heads[0], 0, 0);
    let mut cut = |ring: &mut [Corner], left: &mut usize, k: u32| {
        let c = ring[k as usize];
        let [a, d] = [ring[c.prev as usize].i, ring[c.next as usize].i];
        out.push(if back { [d, c.i, a] } else { [a, c.i, d] });
        ring[k as usize].gone = true;
        ring[c.prev as usize].next = c.next;
        ring[c.next as usize].prev = c.prev;
        for e in [c.prev, c.next] { ring[e as usize].dull = !sharp(corner(ring, e)); }
        *left -= 1;
    };
    // Where a face almost lies in the plane, rounding leaves spikes and knots
    // along the outline. They have no area, but would hide which corners are real.
    let blur = 1e-6 * piece[0].iter().fold(0f64, |s, &i| s.max(at[i as usize][0].abs()).max(at[i as usize][1].abs()));
    let spike = |ring: &[Corner], k: u32| {
        let [a, b, c] = corner(ring, k);
        let (t, s, l) = (turn(a, b, c), apart(a, b), apart(b, c));
        if s.min(l) <= blur * blur { return true; }
        (b[0] - a[0]) * (c[0] - b[0]) + (b[1] - a[1]) * (c[1] - b[1]) <= 0. && t * t <= (1e-8 * s.min(l)).max(blur * blur) * s.max(l)
    };
    for mut e in 0..ring.len() as u32 {
        while left > 3 && !ring[e as usize].gone && spike(&ring, e) { cut(&mut ring, &mut left, e); e = ring[e as usize].prev; if !spike(&ring, e) { e = ring[e as usize].next; } }
    }
    while ring[k as usize].gone { k = ring[k as usize].next; }
    while left > 2 {
        let c = ring[k as usize];
        let t = corner(&ring, k);
        // Keep clear of a corner that all but touches the cut. If that leaves no
        // way on, come closer, and at last take slivers.
        if left > 3 && !((if ease > 1 { turn(t[0], t[1], t[2]) > 0. } else { !c.dull }) && !near.blocks(at, &ring, t, if ease == 0 { blur } else { 0. })) {
            k = c.next;
            tries += 1;
            if tries < left { continue; }
            tries = 0;
            ease += 1;
            if ease < 3 { continue; }
            // The outline crosses itself. Give up the flattest corner.
            let (mut e, mut flat) = (k, (f64::MAX, k));
            for _ in 0..left { let [a, b, c] = corner(&ring, e); let t = turn(a, b, c).abs(); if t < flat.0 { flat = (t, e); } e = ring[e as usize].next; }
            k = flat.1;
        }
        cut(&mut ring, &mut left, k);
        let c = ring[k as usize];
        let (mut p, mut n) = (c.prev, c.next);
        while left > 3 {
            if spike(&ring, p) { cut(&mut ring, &mut left, p); p = ring[p as usize].prev; }
            else if spike(&ring, n) { cut(&mut ring, &mut left, n); n = ring[n as usize].next; }
            else { break; }
        }
        // Skip one, so that a round outline isn't cut from a single corner.
        k = ring[n as usize].next;
        (tries, ease) = (0, 0);
    }
}

/// Faces that can be divided and turned.
struct Patch<'a> { at: &'a mut Vec<P2>, faces: Vec<[u32; 3]>, side: FastMap<u64, u32>, fixed: FastSet<u64> }
#[inline] fn edge(a: u32, b: u32) -> u64 { (a as u64) << 32 | b as u64 }
impl Patch<'_> {
    fn new(at: &mut Vec<P2>, faces: Vec<[u32; 3]>) -> Patch<'_> {
        let mut p = Patch { at, side: FastMap::default(), fixed: FastSet::default(), faces };
        p.side.reserve(p.faces.len() * 3);
        for (f, t) in p.faces.iter().enumerate() {
            // Where the outline touches itself, two edges can have the same ends.
            for k in 0..3 { let e = edge(t[k], t[(k + 1) % 3]); if p.side.insert(e, f as u32).is_some() { p.fixed.insert(e); } }
        }
        p
    }
    fn set(&mut self, f: u32, t: [u32; 3]) {
        if f as usize == self.faces.len() { self.faces.push(t) } else { self.faces[f as usize] = t }
        for k in 0..3 { self.side.insert(edge(t[k], t[(k + 1) % 3]), f); }
    }
    /// Both faces of an inner edge and the corners across it.
    fn pair(&self, a: u32, b: u32) -> Option<[(u32, u32); 2]> {
        let (f, g) = (*self.side.get(&edge(a, b))?, *self.side.get(&edge(b, a))?);
        if !self.fixed.is_empty() && (self.fixed.contains(&edge(a, b)) || self.fixed.contains(&edge(b, a))) { return None; }
        let third = |f: u32| self.faces[f as usize].into_iter().find(|&i| i != a && i != b);
        Some([(f, third(f)?), (g, third(g)?)])
    }
    /// Turn edges until no circle around a face holds another point.
    fn settle(&mut self, mut work: Vec<(u32, u32)>) {
        let mut budget = 64 * self.faces.len() + 64;
        while let Some((a, b)) = work.pop() {
            let Some([(f, c), (g, e)]) = self.pair(a, b) else { continue };
            let [pa, pb, pc, pe] = [a, b, c, e].map(|i| self.at[i as usize]);
            let toward = |o: P2| (pa[0] - o[0]) * (pb[0] - o[0]) + (pa[1] - o[1]) * (pb[1] - o[1]);
            let (s, t) = (turn(pa, pb, pc), turn(pb, pa, pe));
            let least = 1e-9 * apart(pa, pb);
            if toward(pc) * t + toward(pe) * s >= -1e-9 * (s * t).abs() || turn(pa, pe, pc) <= least || turn(pe, pb, pc) <= least { continue; }
            if c == e || self.side.contains_key(&edge(c, e)) || self.side.contains_key(&edge(e, c)) || budget == 0 { continue; }
            budget -= 1;
            self.side.remove(&edge(a, b));
            self.side.remove(&edge(b, a));
            self.set(f, [a, e, c]);
            self.set(g, [e, b, c]);
            work.extend([(a, e), (e, b), (b, c), (c, a)]);
        }
    }
    fn refine(&mut self, step: f64) {
        let inner: Vec<(u32, u32)> = self.faces.iter().flat_map(|t| (0..3).map(|k| (t[k], t[(k + 1) % 3]))).filter(|e| e.0 < e.1).collect();
        self.settle(inner);
        // The outline itself is never divided. Beside a longer side of it no face
        // can get smaller, only thinner.
        let mut rim = vec![0f64; self.at.len()];
        for t in &self.faces { for k in 0..3 { let (a, b) = (t[k], t[(k + 1) % 3]); if !self.side.contains_key(&edge(b, a)) { let d = apart(self.at[a as usize], self.at[b as usize]); for i in [a, b] { rim[i as usize] = rim[i as usize].max(d); } } } }
        let rim = |i: u32| rim.get(i as usize).copied().unwrap_or(0.);
        let long = |at: &[P2], a: u32, b: u32| { let d = apart(at[a as usize], at[b as usize]); (d > (2.25 * step * step).max(rim(a)).max(rim(b))).then_some(d) };
        for _ in 0..24 {
            let mut work: Vec<(f64, u32, u32)> = self.faces.iter().flat_map(|t| (0..3).map(|k| (t[k], t[(k + 1) % 3]))).filter(|&(a, b)| a < b && self.side.contains_key(&edge(b, a)))
                .filter_map(|(a, b)| long(self.at, a, b).map(|d| (d, a, b))).collect();
            if work.is_empty() { break; }
            work.sort_by(|a, b| b.0.total_cmp(&a.0));
            for (_, a, b) in work {
                let Some([(f, c), (g, e)]) = self.pair(a, b).filter(|p| p[0].1 != p[1].1) else { continue };
                let (p, q, m) = (self.at[a as usize], self.at[b as usize], self.at.len() as u32);
                self.at.push([(p[0] + q[0]) * 0.5, (p[1] + q[1]) * 0.5]);
                self.side.remove(&edge(a, b));
                self.side.remove(&edge(b, a));
                self.set(f, [a, m, c]);
                self.set(self.faces.len() as u32, [m, b, c]);
                self.set(g, [b, m, e]);
                self.set(self.faces.len() as u32, [m, a, e]);
                self.settle(vec![(b, c), (c, a), (a, e), (e, b)]);
            }
        }
    }
}
/// Cover a piece with even triangles about `step` wide. New points are added
/// to `at`. They lie on a lattice that stays in place when the outline moves.
fn weave(at: &mut Vec<P2>, piece: &[Vec<u32>], step: f64, out: &mut Vec<[u32; 3]>) {
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for &i in piece.iter().flatten() { let p = at[i as usize]; for k in 0..2 { lo[k] = lo[k].min(p[k]); hi[k] = hi[k].max(p[k]); } }
    let step = step.max((hi[0] - lo[0]).max(hi[1] - lo[1]) / 2048.);
    let rise = step * 0.75f64.sqrt();
    let (left, low) = ((lo[0] / step).floor() as i64 - 1, (lo[1] / rise).floor() as i64);
    let (wide, high) = (((hi[0] / step).ceil() as i64 - left + 1) as usize, ((hi[1] / rise).ceil() as i64 - low + 1) as usize);
    let odd = |j: usize| (low + j as i64) & 1 == 1;
    let site = |i: usize, j: usize| [(left + i as i64) as f64 * step + if odd(j) { 0.5 * step } else { 0. }, (low + j as i64) as f64 * rise];
    // Points of the lattice inside the piece, but clear of its outline.
    let mut hits: Vec<(u32, f64, i32)> = Vec::new();
    let mut free = vec![false; wide * high];
    let sides = || piece.iter().flat_map(|r| r.iter().zip(r.iter().cycle().skip(1)));
    for (&a, &b) in sides() {
        let (p, q) = (at[a as usize], at[b as usize]);
        let (y0, y1, way) = if p[1] < q[1] { (p[1], q[1], -1) } else { (q[1], p[1], 1) };
        let (first, end) = ((y0 / rise).ceil() as i64, (y1 / rise).ceil() as i64);
        for j in first..end { let y = j as f64 * rise; hits.push(((j - low) as u32, p[0] + (y - p[1]) * (q[0] - p[0]) / (q[1] - p[1]), way)); }
    }
    hits.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut around = 0;
    for h in hits.windows(2) {
        around += h[0].2;
        if h[0].0 != h[1].0 { around = 0; continue; }
        if around <= 0 { continue; }
        let j = h[0].0 as usize;
        let column = |x: f64| x / step - left as f64 - if odd(j) { 0.5 } else { 0. };
        let (a, b) = (column(h[0].1).ceil().max(0.) as usize, (column(h[1].1).floor() as usize + 1).min(wide));
        if a < b { free[j * wide + a..j * wide + b].fill(true); }
    }
    let clear = 0.62 * step;
    for (&a, &b) in sides() {
        let (p, q) = (at[a as usize], at[b as usize]);
        let (d, l) = ([q[0] - p[0], q[1] - p[1]], apart(p, q));
        let row = |y: f64| ((y / rise).floor() as i64 - low).clamp(0, high as i64 - 1) as usize;
        for j in row(p[1].min(q[1]) - clear)..=row(p[1].max(q[1]) + clear) {
            let column = |x: f64| ((x / step - left as f64 - if odd(j) { 0.5 } else { 0. }).floor() as i64).clamp(0, wide as i64 - 1) as usize;
            for i in column(p[0].min(q[0]) - clear)..=column(p[0].max(q[0]) + clear) {
                let s = site(i, j);
                let t = if l > 0. { (((s[0] - p[0]) * d[0] + (s[1] - p[1]) * d[1]) / l).clamp(0., 1.) } else { 0. };
                if apart(s, [p[0] + d[0] * t, p[1] + d[1] * t]) < clear * clear { free[j * wide + i] = false; }
            }
        }
    }
    // Two kinds of triangle stand on each row, one on its base and one on its tip.
    let node = |i: i64, j: i64| i >= 0 && j >= 0 && (i as usize) < wide && (j as usize) < high && free[j as usize * wide + i as usize];
    let base = |i: i64, j: i64| { let o = odd(j as usize) as i64; [(i, j), (i + 1, j), (i + o, j + 1)] };
    let tip = |i: i64, j: i64| { let o = 1 - odd(j as usize) as i64; [(i + o, j), (i + 1, j + 1), (i, j + 1)] };
    let whole = |t: [(i64, i64); 3]| t.iter().all(|&(i, j)| node(i, j));
    let mut own: Vec<u32> = piece.iter().flatten().copied().collect();
    let mut place: Vec<P2> = own.iter().map(|&i| at[i as usize]).collect();
    let outline = place.len();
    let mut edges = Vec::new();
    let mut start = 0;
    for r in piece { let n = r.len() as u32; edges.extend((0..n).map(|k| [start + k, start + (k + 1) % n])); start += n; }
    let mut number = vec![u32::MAX; wide * high];
    let mut inner: Vec<[u32; 3]> = Vec::new();
    for j in 0..high as i64 { for i in 0..wide as i64 {
        if !node(i, j) && !node(i, j + 1) { continue; }
        let o = odd(j as usize) as i64;
        for (t, beside) in [(base(i, j), [(j > 0).then(|| tip(i, j - 1)), Some(tip(i + o, j)), Some(tip(i - 1 + o, j))]),
            (tip(i, j), [Some(base(i + 1 - o, j)), Some(base(i, j + 1)), Some(base(i - o, j))])] {
            if !whole(t) { continue; }
            let t = t.map(|(i, j)| {
                let n = &mut number[j as usize * wide + i as usize];
                if *n == u32::MAX { *n = place.len() as u32; place.push(site(i as usize, j as usize)); }
                *n
            });
            inner.push(t);
            for k in 0..3 { if !beside[k].is_some_and(whole) { edges.push([t[(k + 1) % 3], t[k]]); } }
        }
    } }
    // What is left is a band along the outline, which any triangles may fill.
    let mut band = Vec::new();
    if inner.is_empty() {
        let mut k = 0;
        let piece: Vec<Vec<u32>> = piece.iter().map(|r| r.iter().map(|_| { k += 1; k - 1 }).collect()).collect();
        clip(&place, &piece, &mut band);
    } else {
        let found = rings(&place, &edges).unwrap_or_default();
        for r in regions(&place, &edges, found) { clip(&place, &points(&edges, &r), &mut band); }
    }
    let mut patch = Patch::new(&mut place, band);
    patch.refine(step);
    let band = patch.faces;
    own.extend((outline..place.len()).map(|k| (at.len() + k - outline) as u32));
    at.extend(&place[outline..]);
    out.extend(inner.iter().chain(&band).map(|t| t.map(|i| own[i as usize])));
}
/// The points that a piece runs through.
pub fn points(edges: &[[u32; 2]], piece: &Region) -> Vec<Vec<u32>> { piece.iter().map(|r| r.iter().map(|&e| edges[e as usize][0]).collect()).collect() }
/// Cover one piece. With a finite `step` its triangles are about that wide, and
/// new points are added to `at`.
pub fn cover(at: &mut Vec<P2>, piece: &[Vec<u32>], step: f64, out: &mut Vec<[u32; 3]>) {
    if step.is_finite() && step > 0. { weave(at, piece, step, out) } else { clip(at, piece, out) }
}
