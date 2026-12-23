//! The lie of a large land: broad relief, the valleys that running water has
//! cut into it, lakes behind their sills and rivers which reach them or the sea.
//!
//! Everything is worked out once from the seed on a coarse lattice and does not
//! depend on who asks first. The fine ground adds its folds to this shape.
use crate::math::*;
use crate::world_generator::{Extent, Region};
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Metres between two points of the lattice.
pub const PITCH: f32 = 4.;
/// Points beyond each edge, so that rivers arrive from somewhere.
const MARGIN: i32 = 40;
/// Ground which has to drain through a point before a stream shows there.
const STREAM: f32 = 26_000.;
/// Water per square metre of catchment, in cubic metres per second. More than
/// real rain gives, so that a square kilometre has rivers and not only brooks.
const RUNOFF: f32 = 7.2e-6;

/// One bend of a river. `level` is the surface of the water.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Reach { pub p: V2, pub level: f32, pub half: f32, pub flow: f32, pub deep: f32 }
#[derive(Clone, PartialEq, Debug)]
pub struct River { pub course: Vec<Reach> }
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Lake { pub level: f32, pub sill: V2, pub area: f32, pub deep: f32 }
/// The water at a place: its level, and how far inside (below zero) or
/// outside the bank the place lies.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shore { pub level: f32, pub bank: f32, pub deep: f32 }

#[derive(Clone, Debug)]
pub struct Watershed {
    n: i32,
    half: f32,
    /// Ground before the river beds are cut.
    ground: Vec<f32>,
    /// Lake over each point, or -1.
    lake: Vec<i32>,
    pub lakes: Vec<Lake>,
    pub rivers: Vec<River>,
    /// Segments of rivers near each square of the lattice.
    near: Vec<Vec<(u16, u16)>>,
}

const AROUND: [(i32, i32); 8] = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, 1), (1, -1), (-1, -1)];

/// Where each point drains to, the level it fills to and the order from the
/// outlets upwards.
struct Drainage { to: Vec<i32>, fill: Vec<f32>, order: Vec<i32> }
fn drain(n: i32, h: &[f32]) -> Drainage {
    let size = (n * n) as usize;
    let mut d = Drainage { to: vec![-1; size], fill: vec![f32::INFINITY; size], order: Vec::with_capacity(size) };
    // The lowest open point is always the next to be reached. Ties go by
    // address, so the result is the same on every machine.
    let key = |v: f32| ((v + 1000.) * 4096.) as i64;
    let mut open = BinaryHeap::new();
    for i in 0..n * n {
        let (x, z) = (i % n, i / n);
        if x == 0 || z == 0 || x == n - 1 || z == n - 1 || h[i as usize] < 0. {
            d.fill[i as usize] = h[i as usize];
            open.push(Reverse((key(h[i as usize]), i)));
        }
    }
    let mut seen = vec![false; size];
    while let Some(Reverse((_, i))) = open.pop() {
        if std::mem::replace(&mut seen[i as usize], true) { continue; }
        d.order.push(i);
        let (x, z) = (i % n, i / n);
        for (a, b) in AROUND {
            let (x, z) = (x + a, z + b);
            if x < 0 || z < 0 || x >= n || z >= n { continue; }
            let k = (z * n + x) as usize;
            if seen[k] || d.fill[k].is_finite() { continue; }
            d.fill[k] = max(h[k], d.fill[i as usize]);
            d.to[k] = i;
            open.push(Reverse((key(d.fill[k]), k as i32)));
        }
    }
    // Open slopes run down their steepest side. Only a hollow follows the
    // way that the flood came in.
    for i in 0..n * n {
        let k = i as usize;
        if d.to[k] < 0 || d.fill[k] > h[k] { continue; }
        let (x, z) = (i % n, i / n);
        let mut steepest = 0.;
        for (a, b) in AROUND {
            let j = (z + b) * n + x + a;
            let fall = (d.fill[k] - d.fill[j as usize]) / length(v2(a as f32, b as f32));
            if fall > steepest { steepest = fall; d.to[k] = j; }
        }
    }
    d
}
impl Drainage {
    /// Catchment of every point in square metres.
    fn gather(&self) -> Vec<f32> {
        let mut area = vec![PITCH * PITCH; self.to.len()];
        // A steepest side can lie later in the flood order when both filled
        // to one level, so follow falling levels instead.
        let mut order = self.order.clone();
        order.sort_by(|&a, &b| self.fill[b as usize].total_cmp(&self.fill[a as usize]));
        let mut rank = vec![0u32; self.to.len()];
        for (r, &i) in self.order.iter().enumerate() { rank[i as usize] = r as u32; }
        order.sort_by(|&a, &b| self.fill[b as usize].total_cmp(&self.fill[a as usize]).then(rank[b as usize].cmp(&rank[a as usize])));
        for i in order { if self.to[i as usize] >= 0 { area[self.to[i as usize] as usize] += area[i as usize]; } }
        area
    }
}

impl Watershed {
    pub fn new(seed: u32, land: Extent, region: Region, rain: f32) -> Watershed {
        let n = land.metres / PITCH as i32 + 2 * MARGIN + 1;
        let half = land.half() + MARGIN as f32 * PITCH;
        let mut r = RNG::new(seed);
        let turn = r.f() * TAU;
        let down = v2(turn.cos(), turn.sin());
        let field = |p: V2, kind: u32| noise(p.x, p.y, seed.wrapping_add(kind.wrapping_mul(7937)));
        // How high the inland stands, how rough it is and how much is sea.
        let (high, rough, sea) = match region {
            Region::Highlands => (62., 44., 0.10),
            Region::Reach => (30., 22., 0.12),
            Region::Heath => (20., 14., 0.10),
            Region::Overlook => (44., 30., 0.22),
            Region::Estuary => (26., 22., 0.26),
            Region::Islands => (24., 26., 0.42),
        };
        let wide = land.half();
        let mut ground: Vec<f32> = (0..n * n).map(|i| {
            let p = v2((i % n) as f32, (i / n) as f32) * PITCH - half;
            // Bays and headlands at the size of a biome.
            let ragged = 260. * (field(p * 0.0042, 101) - 0.5) + 70. * (field(p * 0.015, 102) - 0.5);
            let inland = 1. - (dot(p, down) + ragged + wide) / (2. * wide);
            let t = (inland - sea) / (1. - sea);
            let hills = field(p * 0.0061, 103) * 0.6 + field(p * 0.014, 104) * 0.28 + field(p * 0.034, 105) * 0.12;
            // Sharp crests between the valleys, as in folded rock.
            let crest = 1. - (2. * field(p * 0.0047, 106) - 1.).abs();
            let mut h = if t < 0. { 26. * t - 0.4 } else { high * t.powf(1.25) + rough * smooth(0., 0.3, t) * (hills * 0.75 + 0.55 * sq(crest) - 0.36) };
            if region == Region::Islands { h += 21. * smooth(0.52, 0.8, field(p * 0.0075, 107)) * smooth(0.12, -0.1, t); }
            max(-9., h)
        }).collect();
        // Running water cuts valleys in proportion to what drains through.
        for _ in 0..14 {
            let d = drain(n, &ground);
            let area = d.gather();
            for &i in &d.order {
                let k = i as usize;
                let Ok(to) = usize::try_from(d.to[k]) else { continue };
                if ground[k] <= 0. { continue; }
                let step = PITCH * if (i % n - to as i32 % n).abs() + (i / n - to as i32 / n).abs() == 2 { 1.4142 } else { 1. };
                let cut = 0.021 * area[k].sqrt() / step;
                let floor = max(ground[to], -0.5);
                if ground[k] > floor { ground[k] = (ground[k] + cut * floor) / (1. + cut); }
            }
            // Slopes creep, so a valley has sides rather than a slit.
            let old = ground.clone();
            for z in 1..n - 1 { for x in 1..n - 1 {
                let k = (z * n + x) as usize;
                let mean = 0.25 * (old[k - 1] + old[k + 1] + old[k - n as usize] + old[k + n as usize]);
                ground[k] += 0.22 * (mean - old[k]);
            } }
        }
        // Ice and slides left hollows on the way of the water.
        let bowls = 3 + r.pick(4) as i32 + if region == Region::Heath { 3 } else { 0 };
        let area = drain(n, &ground).gather();
        for _ in 0..bowls {
            let mut best = (f32::NEG_INFINITY, V2::ZERO, 0.);
            for _ in 0..24 {
                let p = v2(r.range(-0.86, 0.86), r.range(-0.86, 0.86)) * wide;
                let size = r.range(20., 58.);
                let k = Self::point(n, half, p);
                if ground[k] < 3. { continue; }
                let fit = area[k].max(1.).ln() - 0.08 * ground[k];
                if fit > best.0 { best = (fit, p, size); }
            }
            let (fit, p, size) = best;
            if !fit.is_finite() { continue; }
            let floor = ground[Self::point(n, half, p)] - r.range(1.6, 4.6);
            for i in 0..n * n {
                let q = v2((i % n) as f32, (i / n) as f32) * PITCH - half;
                let edge = size * (0.7 + 0.6 * field(q * 0.021, 108));
                let within = smooth(1., 0.35, distance(p, q) / edge);
                let h = &mut ground[i as usize];
                if within > 0. { *h = blend(*h, min(*h, floor), within); }
            }
        }
        let d = drain(n, &ground);
        let area = d.gather();
        let mut w = Watershed { n, half, lake: vec![-1; ground.len()], ground, lakes: Vec::new(), rivers: Vec::new(), near: vec![Vec::new(); ((n - 1) * (n - 1)) as usize] };
        w.flood(&d);
        w.trace(&d, &area, rain, seed);
        w.sort();
        w
    }
    fn point(n: i32, half: f32, p: V2) -> usize {
        let at = |v: f32| clamp(((v + half) / PITCH + 0.5) as i32, 0, n - 1);
        (at(p.y) * n + at(p.x)) as usize
    }
    fn place(&self, i: i32) -> V2 { v2((i % self.n) as f32, (i / self.n) as f32) * PITCH - self.half }
    /// Keep hollows that make a lake. The rest are filled with sediment.
    fn flood(&mut self, d: &Drainage) {
        let n = self.n;
        let mut seen = vec![false; self.ground.len()];
        for start in 0..n * n {
            if seen[start as usize] || d.fill[start as usize] <= self.ground[start as usize] + 0.001 || self.ground[start as usize] < 0. { continue; }
            let level = d.fill[start as usize];
            let (mut members, mut k) = (vec![start], 0);
            seen[start as usize] = true;
            while k < members.len() {
                let i = members[k];
                k += 1;
                for (a, b) in AROUND {
                    let (x, z) = (i % n + a, i / n + b);
                    if x < 0 || z < 0 || x >= n || z >= n { continue; }
                    let j = (z * n + x) as usize;
                    if !seen[j] && (d.fill[j] - level).abs() < 0.0005 && d.fill[j] > self.ground[j] + 0.001 { seen[j] = true; members.push(j as i32); }
                }
            }
            let deep = members.iter().map(|&i| level - self.ground[i as usize]).fold(0., max);
            let area = members.len() as f32 * PITCH * PITCH;
            if area < 420. || deep < 0.7 {
                for i in members { self.ground[i as usize] = level; }
                continue;
            }
            // The water leaves where a member drains to dry land.
            let sill = members.iter().copied().find(|&i| d.to[i as usize] >= 0 && !members.contains(&d.to[i as usize])).unwrap_or(start);
            let id = self.lakes.len() as i32;
            for i in members { self.lake[i as usize] = id; }
            self.lakes.push(Lake { level, sill: self.place(sill), area, deep });
        }
    }
    /// Follow every stream from its head to a larger one, a lake or the sea.
    fn trace(&mut self, d: &Drainage, area: &[f32], rain: f32, seed: u32) {
        let stream = STREAM / (0.45 + 0.8 * rain);
        let wet = |i: i32| area[i as usize] >= stream && self.ground[i as usize] > 0. && self.lake[i as usize] < 0;
        let mut inlet = vec![false; area.len()];
        for i in 0..self.n * self.n { if wet(i) && d.to[i as usize] >= 0 { inlet[d.to[i as usize] as usize] = true; } }
        let mut heads: Vec<i32> = (0..self.n * self.n).filter(|&i| wet(i) && !inlet[i as usize]).collect();
        // A lake sends its water on from the sill.
        for i in 0..self.n * self.n {
            let to = d.to[i as usize];
            if self.lake[i as usize] >= 0 && to >= 0 && wet(to) { heads.push(to); }
        }
        heads.sort_by(|&a, &b| area[b as usize].total_cmp(&area[a as usize]).then(a.cmp(&b)));
        heads.dedup();
        // The longest way down belongs to the main river.
        let mut length_of: Vec<(f32, i32)> = heads.iter().map(|&h| {
            let (mut i, mut long) = (h, 0.);
            while i >= 0 && self.ground[i as usize] > 0. { long += PITCH; i = d.to[i as usize]; }
            (long, h)
        }).collect();
        length_of.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        let mut owner: Vec<Option<(usize, usize)>> = vec![None; area.len()];
        let mut courses: Vec<Vec<Reach>> = Vec::new();
        // Where each one joins an earlier river.
        let mut joins: Vec<Option<(usize, usize)>> = Vec::new();
        for (_, head) in length_of {
            if owner[head as usize].is_some() { continue; }
            let id = courses.len();
            let mut course = Vec::new();
            let mut join;
            let mut i = head;
            loop {
                let k = i as usize;
                let flow = RUNOFF * area[k] * (0.4 + 0.9 * rain);
                course.push(Reach { p: self.place(i), level: d.fill[k], half: 0.55 + 3.6 * flow.sqrt(), flow, deep: 0. });
                // The last point lies inside the water that it joins.
                join = owner[k];
                if join.is_some() || self.lake[k] >= 0 || self.ground[k] <= 0. { break; }
                owner[k] = Some((id, course.len() - 1));
                if d.to[k] < 0 { break; }
                i = d.to[k];
            }
            if course.len() < 4 { for c in owner.iter_mut() { if c.is_some_and(|c| c.0 == id) { *c = None; } } continue; }
            courses.push(course);
            joins.push(join);
        }
        for (id, course) in courses.iter_mut().enumerate() {
            // Round the corners of the lattice. The ends stay where they join.
            for _ in 0..3 {
                let old = course.clone();
                for k in 1..old.len() - 1 { course[k].p = old[k].p * 0.5 + (old[k - 1].p + old[k + 1].p) * 0.25; }
            }
            // On its flat valley floor a river swings from side to side.
            let last = course.len() - 1;
            let old = course.clone();
            for k in 1..last {
                let along = old[k + 1].p - old[k - 1].p;
                let side = v2(-along.y, along.x) / max(0.01, length(along));
                let s = k as f32 * PITCH;
                let swing = noise(s / 27., id as f32 * 7.3, seed ^ 0x3ea4) + 0.5 * noise(s / 11., id as f32 * 3.1, seed ^ 0x51c7) - 0.75;
                let free = smooth(0., 7., min(k as f32, (last - k) as f32));
                course[k].p = old[k].p + side * (swing * (9. + 3.2 * old[k].half) * free);
            }
            // The bed lies below the land beside it, and never rises.
            let mut level = f32::INFINITY;
            for (k, c) in course.iter_mut().enumerate() {
                let sunk = 0.25 + 0.16 * c.half;
                level = min(level, max(0., c.level - sunk * smooth(0., 4., min(k as f32, (last - k) as f32))));
                c.level = level;
            }
        }
        // The larger river has moved in its valley. Lead each side stream to
        // where it now flows, down to the same water. Owners come first.
        for (id, join) in joins.into_iter().enumerate() {
            let Some((o, i)) = join else { continue };
            let to = courses[o][i];
            let course = &mut courses[id];
            let last = course.len() - 1;
            let (shift, drop) = (to.p - course[last].p, course[last].level - to.level);
            for (k, c) in course.iter_mut().enumerate() {
                let near = smooth(8., 0., (last - k) as f32) * if k == 0 { 0. } else { 1. };
                c.p = c.p + shift * near;
                c.level = min(c.level, max(to.level, c.level - max(0., drop) * near));
            }
            let mut level = f32::INFINITY;
            for c in course { level = min(level, max(c.level, to.level)); c.level = level; }
        }
        for course in &mut courses { Self::dig(course); }
        self.rivers = courses.into_iter().map(|course| River { course }).collect();
    }
    /// Give each bed the depth at which its slope and friction carry just the
    /// water that comes down it. The numbers are those of `WaterSystem`.
    fn dig(course: &mut [Reach]) {
        const SPAN: usize = 6;
        let last = course.len() - 1;
        let deep: Vec<f32> = (0..=last).map(|k| {
            let (a, b) = (k.saturating_sub(SPAN), (k + SPAN).min(last));
            let run: f32 = course[a..=b].windows(2).map(|s| distance(s[0].p, s[1].p)).sum();
            let slope = max(0.0012, (course[a].level - course[b].level) / max(1., run));
            // The banks slope, so the outer part carries little.
            let q = course[k].flow / max(0.7, 1.6 * course[k].half);
            let mut h = 0.5f32;
            for _ in 0..24 { h = 0.5 * (h + (0.34 * q + 0.085 * sq(q / h)) / (9.81 * slope)); }
            clamp(h, 0.14, 1.5)
        }).collect();
        for (c, d) in course.iter_mut().zip(deep) { c.deep = d; }
    }
    /// List the segments that a place has to be compared with.
    fn sort(&mut self) {
        let n = self.n;
        for (r, river) in self.rivers.iter().enumerate() {
            for (k, s) in river.course.windows(2).enumerate() {
                let reach = 12. + max(s[0].half, s[1].half);
                let at = |v: f32| ((v + self.half) / PITCH).floor() as i32;
                let (lo, hi) = (vmin(s[0].p, s[1].p) - reach, vmax(s[0].p, s[1].p) + reach);
                for z in at(lo.y).max(0)..=at(hi.y).min(n - 2) { for x in at(lo.x).max(0)..=at(hi.x).min(n - 2) {
                    self.near[(z * (n - 1) + x) as usize].push((r as u16, k as u16));
                } }
            }
        }
    }
    /// Places where water comes out of the ground, and how much. A side stream
    /// brings its own, so a jump where it joins is not counted twice.
    pub fn sources(&self) -> Vec<(V2, f32)> {
        const STEP: usize = 10;
        let mut out = Vec::new();
        for r in &self.rivers {
            let Some(first) = r.course.first() else { continue };
            out.push((first.p, first.flow));
            for part in r.course.chunks(STEP) {
                let seep: f32 = part.windows(2).map(|w| w[1].flow - w[0].flow).filter(|&d| d > 0. && d < 0.05 * part[0].flow).sum();
                if seep > 0. { out.push((part[part.len() / 2].p, seep)); }
            }
        }
        out
    }
    /// Smooth land before any river bed is cut into it.
    pub fn land(&self, p: V2) -> f32 {
        let q = (p + self.half) / PITCH;
        let q = vclamp(q, V2::ZERO, V2::splat(self.n as f32 - 1.001));
        let (i, j) = (q.x as i32, q.y as i32);
        let weights = |t: f32| {
            let u = 1. - t;
            [u * u * u / 6., (3. * t * t * t - 6. * t * t + 4.) / 6., (3. * u * u * u - 6. * u * u + 4.) / 6., t * t * t / 6.]
        };
        let (a, b) = (weights(q.x - i as f32), weights(q.y - j as f32));
        let mut sum = 0.;
        for (z, w) in b.iter().enumerate() { for (x, v) in a.iter().enumerate() {
            let at = |c: i32, k: usize| clamp(c + k as i32 - 1, 0, self.n - 1);
            sum += w * v * self.ground[(at(j, z) * self.n + at(i, x)) as usize];
        } }
        sum
    }
    /// The nearest river or lake, if one is close enough to shape the land.
    pub fn shore(&self, p: V2) -> Option<Shore> {
        let q = (p + self.half) / PITCH;
        if q.lt(0.).any() || q.ge((self.n - 1) as f32).any() { return None; }
        let (i, j) = (q.x as i32, q.y as i32);
        let mut best: Option<Shore> = None;
        for &(r, k) in &self.near[(j * (self.n - 1) + i) as usize] {
            let s = &self.rivers[r as usize].course[k as usize..k as usize + 2];
            let along = s[1].p - s[0].p;
            let t = saturate(dot(p - s[0].p, along) / max(0.01, length_squared(along)));
            let bank = distance(p, blend(s[0].p, s[1].p, t)) - blend(s[0].half, s[1].half, t);
            if best.is_none_or(|b| bank < b.bank) { best = Some(Shore { level: blend(s[0].level, s[1].level, t), bank, deep: blend(s[0].deep, s[1].deep, t) }); }
        }
        // A lake covers whatever lies below its own level around it.
        for z in 0..2 { for x in 0..2 {
            let Ok(id) = usize::try_from(self.lake[((j + z) * self.n + i + x) as usize]) else { continue };
            let level = self.lakes[id].level;
            let bank = clamp((self.land(p) - level) * 3., -12., 4.);
            if best.is_none_or(|b| bank < b.bank) { best = Some(Shore { level, bank, deep: 1.05 }); }
        } }
        best
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Water runs down all the way, and every river ends in other water.
    #[test]
    fn rivers_fall_and_arrive() {
        let land = Extent { metres: 1000 };
        let regions = [Region::Estuary, Region::Highlands, Region::Reach, Region::Islands, Region::Heath, Region::Overlook];
        let (mut rivers, mut lakes) = (0, 0);
        for seed in 1..=24u32 {
            let w = Watershed::new(hash32(seed), land, regions[seed as usize % 6], 0.6);
            assert!(w.ground.iter().all(|h| h.is_finite()));
            for r in &w.rivers {
                assert!(r.course.windows(2).all(|s| s[1].level <= s[0].level && s[1].flow > 0.));
                let end = r.course.last().unwrap();
                let k = Watershed::point(w.n, w.half, end.p);
                let edge = vabs(end.p).ge(w.half - 2. * PITCH).any();
                let joins = w.rivers.iter().any(|o| !std::ptr::eq(o, r) && o.course.iter().any(|c| distance(c.p, end.p) < 2. * PITCH));
                assert!(edge || joins || w.lake[k] >= 0 || w.ground[k] <= 0.5, "seed {seed}: a river ends on dry land at {:?}, {} m", end.p, w.ground[k]);
            }
            rivers += w.rivers.len();
            lakes += w.lakes.len();
            let same = Watershed::new(hash32(seed), land, regions[seed as usize % 6], 0.6);
            assert!(same.ground == w.ground && same.rivers == w.rivers && same.lakes == w.lakes);
        }
        assert!(rivers >= 48 && lakes >= 24, "{rivers} rivers and {lakes} lakes in 24 lands");
    }
}
