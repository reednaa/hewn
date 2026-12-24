//! Bodies that are open. Wounds tear the skin that people wear and show the
//! tissue behind it, and a plane opens the picture of a whole person. Both take
//! what they show from `body_plan`, in the pose of the resting model, and both
//! bend with the bones of the skin.
use crate::body_plan::{Piece, Plan};
use crate::error::{FastMap, FastSet};
use crate::human::anatomy::*;
use crate::math::*;
use crate::mesh::Mesh;
use crate::opening::{self, Matter, Zone};
use crate::shaping::shaping::Frame;
use crate::skin::{inverse, Bone, Build, Level, Point, Skin, BONES, REGIONS};
use crate::slicing::{self, Fill, Flaw, Inside, Plane};
use std::sync::LazyLock;

const FLESH: u32 = crate::limb::FLESH;
/// Grid of a wound, the reach of each lost cell and the share of lost tissue
/// at which the wall stands. An arrow is about as wide as one cell, and the
/// share along a single row of lost cells never falls below 0.35.
const GRID: f32 = 0.001;
const REACH: f32 = 0.0029;
const LEVEL: f32 = 0.31;
/// How far the blood around a wound may reach, and how finely it is drawn.
const STAIN: (f32, f32) = (0.022, 0.0035);
type Key = [i32; 3];
fn floor(q: V3) -> V3 { v3(q.x.floor(), q.y.floor(), q.z.floor()) }

/// Whether a plane opens someone. Not so if they stand wholly behind it.
pub fn meets(body: &Human, plane: Plane) -> bool {
    let flesh = body.carried();
    (0..PARTS).any(|i| {
        let (f, half) = (flesh.frame(i, V3::ZERO), body.plan().bounds[i] + 0.055);
        plane.above(f.origin) + dot(v3(dot(plane.n, f.x).abs(), dot(plane.n, f.y).abs(), dot(plane.n, f.z).abs()), half) > 0.
    })
}
/// Cells that wounds have taken whole. This alone decides the shape of a wound.
pub fn gone(body: &Human) -> Vec<i32> { body.wounds.iter().filter(|w| *w.1 >= 1.).map(|w| *w.0).collect() }

/// The same cells in the resting model.
struct Gone { plan: &'static Plan, ids: FastSet<i32>, at: Vec<V3>, bins: FastMap<Key, Vec<u32>> }
impl Gone {
    fn new(plan: &'static Plan, ids: &[i32]) -> Gone {
        let at: Vec<V3> = ids.iter().map(|&id| plan.model((id >> 24) as usize, Human::site(id))).collect();
        let mut bins: FastMap<Key, Vec<u32>> = FastMap::default();
        for (i, &p) in at.iter().enumerate() { bins.entry(Self::bin(p)).or_default().push(i as u32); }
        Gone { plan, ids: ids.iter().copied().collect(), at, bins }
    }
    fn bin(p: V3) -> Key { let q = p / REACH; [q.x.floor() as i32, q.y.floor() as i32, q.z.floor() as i32] }
    fn near(&self, p: V3) -> impl Iterator<Item = V3> + '_ {
        let k = Self::bin(p);
        (0..if self.at.is_empty() { 0 } else { 27 }).filter_map(move |i| self.bins.get(&[k[0] + i % 3 - 1, k[1] + i / 3 % 3 - 1, k[2] + i / 9 - 1])).flatten().map(|&i| self.at[i as usize])
    }
    /// The structure that still stands at a place.
    fn left(&self, m: V3) -> Option<Piece> {
        self.plan.found(m).filter(|&(part, _)| self.ids.is_empty() || !self.ids.contains(&Human::address(part, self.plan.local(part, m)))).map(|f| f.1)
    }
}
impl Matter for Gone {
    fn gone(&self, p: V3) -> f32 {
        let weigh = |q: V3| max(0., 1. - distance_squared(p, q) / sq(REACH));
        let lost: f32 = self.near(p).map(weigh).sum();
        if lost == 0. { return -LEVEL; }
        let n = (REACH / Human::PITCH).ceil() as i32;
        let base = floor(p / Human::PITCH) + 0.5;
        let mut all = 0.;
        for x in -n..=n { for y in -n..=n { for z in -n..=n {
            let q = (base + v3(x as f32, y as f32, z as f32)) * Human::PITCH;
            let w = weigh(q);
            if w > 0. && self.plan.found(q).is_some() { all += w; }
        } } }
        lost / max(lost, all) - LEVEL
    }
    fn wall(&self, p: V3, into: V3) -> Fill {
        let piece = [0.0008, 0.0016, 0.0026, 0.004].iter().find_map(|&r| self.left(p + into * r));
        let t = piece.map_or(MUSCLE, |i| self.plan.things[i as usize].tissue);
        // Hard and pale tissue sheds the blood that soaks the rest.
        let soak = if matches!(t, BONE | TENDON | NERVE) { 0.10 } else { 0.24 };
        let c = mix_color(raw(t), 0x6a0f12, soak + 0.22 * noise(p.x * 420. + p.y * 230., p.z * 420. - p.y * 310., 5));
        Fill { color: c, attrs: FLESH | 215 << 8 }
    }
}
/// What tissue looks like in an open wound. The view into the body gives some
/// of it a colour that only sets it apart.
fn raw(t: Tissue) -> C {
    match t { SKIN => 0xd7a084, TENDON => 0xddd3bb, VEIN => 0x5a2436, VESSEL => 0xb3241f, NERVE => 0xdcc98c, LEFT_EYE | RIGHT_EYE => 0xd9d4cc, _ => MATERIALS[t].color }
}

/// The skin of someone with wounds, in the resting model.
pub struct Wounded {
    pub build: Build,
    pub level: Level,
    /// The points from here on belong to the walls of the wounds.
    pub first: usize,
    /// Whether any wound comes through the skin.
    pub torn: bool,
    /// Faces that could not be cut. Should be none.
    pub loose: usize,
}
/// Tear the skin of a body where cells are gone. Everything away from the
/// wounds keeps its points, its faces and their order.
pub fn open(build: Build, ids: &[i32]) -> Wounded { tear(build, &build.skin().levels[0], ids) }
fn tear(build: Build, base: &Level, ids: &[i32]) -> Wounded {
    let gone = Gone::new(Plan::of(build), ids);
    let zone = Zone::new(GRID, gone.at.iter().map(|&p| (p, true))).around(STAIN.0, STAIN.1);
    let (lo, hi) = gone.at.iter().fold((V3::splat(9.), V3::splat(-9.)), |b, &p| (vmin(b.0, p), vmax(b.1, p)));
    let (lo, hi) = (lo - 0.02 - 2. * STAIN.0, hi + 0.02 + 2. * STAIN.0);
    // Only the faces near a wound and their neighbours take part. The colours
    // of the eyes part some points that are one place.
    let tri = |t: usize| [base.index[3 * t], base.index[3 * t + 1], base.index[3 * t + 2]];
    let at = |i: u32| base.points[i as usize].at();
    let count = base.index.len() / 3;
    let mut state = vec![0u8; count];
    let mut number: FastMap<[u32; 3], u32> = FastMap::default();
    let mut place: Vec<u32> = Vec::new();
    let mut rim: FastSet<(u32, u32)> = FastSet::default();
    let bits = |p: V3| [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()];
    for t in 0..count {
        let v = tri(t).map(at);
        if vmin(vmin(v[0], v[1]), v[2]).gt(hi).any() || vmax(vmax(v[0], v[1]), v[2]).lt(lo).any() || !zone.touches(v) { continue; }
        state[t] = 2;
        for (i, p) in tri(t).into_iter().zip(v) { number.entry(bits(p)).or_insert_with(|| { place.push(i); place.len() as u32 - 1 }); }
        let k = v.map(|p| number[&bits(p)]);
        for i in 0..3 { let (a, b) = (k[i], k[(i + 1) % 3]); rim.insert((a.min(b), a.max(b))); }
    }
    let (mut faces, mut from) = (Vec::new(), Vec::new());
    for t in 0..count {
        let v = tri(t).map(at);
        if state[t] == 0 {
            if vmin(vmin(v[0], v[1]), v[2]).gt(hi + 0.05).any() || vmax(vmax(v[0], v[1]), v[2]).lt(lo - 0.05).any() { continue; }
            let k = v.map(|p| number.get(&bits(p)).copied());
            if !(0..3).any(|i| k[i].zip(k[(i + 1) % 3]).is_some_and(|(a, b)| rim.contains(&(a.min(b), a.max(b))))) { continue; }
            state[t] = 1;
            for (i, p) in tri(t).into_iter().zip(v) { number.entry(bits(p)).or_insert_with(|| { place.push(i); place.len() as u32 - 1 }); }
        }
        faces.push(v.map(|p| number[&bits(p)]));
        from.push(t as u32);
    }
    let points: Vec<V3> = place.iter().map(|&i| at(i)).collect();
    let cut = opening::open(&points, &faces, &gone, &zone, &gone.at);

    let old = |i: u32| &base.points[place[i as usize] as usize];
    let mut level = Level::default();
    (level.points, level.tint) = (base.points.clone(), base.tint.clone());
    let known = points.len();
    for (&p, o) in cut.points[known..cut.first].iter().zip(&cut.origins[known..]) {
        let tone = |shift: u32| ((o.mean(|i| (base.tint[place[i as usize] as usize] >> shift & 255) as f32) + 0.5) as u32) << shift;
        level.points.push(Point::new(p, o.mean(|i| old(i).normal()), &[(old(o.from[0]), o.share[0]), (old(o.from[1]), o.share[1]), (old(o.from[2]), o.share[2])]));
        level.tint.push(tone(0) | tone(8) | tone(16) | tone(24));
    }
    let first = level.points.len();
    // Skin is raw where it is torn, and sore a little further.
    let torn: Vec<V3> = cut.rim.iter().map(|&i| cut.points[i as usize]).collect();
    let sore = crate::scheduler::map(first, 0, &|i| {
        let (p, c) = (level.points[i].at(), level.tint[i]);
        if (vmin(p, lo) != lo) || (vmax(p, hi) != hi) || c >> 24 == 250 { return c; }
        let d = torn.iter().map(|&q| distance_squared(p, q)).fold(sq(0.012), f32::min).sqrt() * (0.8 + 0.5 * noise(p.x * 300. + p.y * 170., p.z * 300. - p.y * 230., 7));
        let (raw, sore) = (1. - smooth(0.0008, 0.0035, d), 1. - smooth(0.002, 0.009, d));
        mix_color(mix_color(c & 0xffffff, 0xb0503f, 0.5 * sore), 0x8c1712, 0.8 * raw) | (max((c >> 24) as f32, 200. * raw) as u32) << 24
    });
    level.tint = sore;
    // Where the skin is torn its edge belongs to the wall as well, with the
    // light and the colour of the wall.
    let mut out = vec![V3::ZERO; cut.points.len()];
    for t in &cut.tris[cut.inner..] {
        let [a, b, c] = t.map(|i| cut.points[i as usize]);
        let n = cross(b - a, c - a);
        for &i in t { out[i as usize] += n; }
    }
    let within = (cut.points.len() > cut.first).then(|| Within::of(build));
    let mut inner = vec![u32::MAX; cut.points.len()];
    for t in &cut.tris[cut.inner..] { for &i in t {
        let i = i as usize;
        if inner[i] != u32::MAX { continue; }
        inner[i] = level.points.len() as u32;
        let (p, o, n) = (cut.points[i], &cut.origins[i], unit(out[i]));
        let mut with: Vec<(&Point, f32)> = Vec::with_capacity(11);
        // Deep inside, a place moves with all of the flesh around it.
        let deep = if i < cut.first { 0. } else if known == 0 { 1. } else { smooth(0.002, 0.012, distance(p, o.mean(|i| old(i).at()))) };
        if deep < 1. { for k in 0..3 { with.push((old(o.from[k]), o.share[k] * (1. - deep))); } }
        if deep > 0. { with.extend(within.unwrap().around(p).map(|(n, w)| (n, w * deep))); }
        level.points.push(Point::new(p, n, &with));
        let fill = if i < cut.first { gone.wall(p, -n) } else { cut.wall[i - cut.first] };
        level.tint.push(fill.color | (fill.attrs >> 8) << 24);
    } }
    let mut region = [const { Vec::new() }; REGIONS];
    let of = |t: usize| (0..REGIONS).find(|&k| 3 * t < base.region[k + 1]).unwrap();
    for t in (0..count).filter(|&t| state[t] == 0) { region[of(t)].extend(tri(t)); }
    // A wound far from any skin goes with the trunk.
    let mut home = vec![0; known.max(1)];
    for (f, &t) in faces.iter().zip(&from) { for &i in f { home[i as usize] = of(t as usize); } }
    let fresh = (base.points.len() - known) as u32;
    for (t, &s) in cut.tris[..cut.inner].iter().zip(&cut.source) {
        // A face that kept its corners keeps their colours too.
        let (own, whole) = (faces[s as usize], tri(from[s as usize] as usize));
        region[of(from[s as usize] as usize)].extend(t.map(|i| if let Some(k) = own.iter().position(|&o| o == i) { whole[k] } else if (i as usize) < known { place[i as usize] } else { fresh + i }));
    }
    for t in &cut.tris[cut.inner..] { region[home[cut.origins[t[0] as usize].from[0] as usize]].extend(t.map(|i| inner[i as usize])); }
    for (k, r) in region.iter().enumerate() { level.index.extend(r); level.region[k + 1] = level.index.len(); }
    Wounded { build, level, first, torn: !cut.rim.is_empty(), loose: cut.loose }
}
impl Wounded {
    /// Its colours, with the blood and bruises around each wound.
    pub fn paint(&self, body: &Human) -> Vec<u32> {
        let mut tint = self.level.tint.clone();
        Skin::stain(body, &self.level.points[..self.first], &mut tint[..self.first], false);
        tint
    }
}

/// Something whose motion is known: a point of the skin that faces `out`, or a
/// piece of bone, which counts by `all` from every side.
#[derive(Clone, Copy)]
struct Source { at: V3, out: V3, all: f32, with: Point }
/// Sources close to each other count as one from afar.
struct Patch<'a> { whole: Source, parts: Vec<&'a Source> }
impl<'a> Patch<'a> {
    const BIN: f32 = 0.02;
    const AFAR: f32 = 0.04;
    fn group(all: &'a [Source]) -> Vec<Patch<'a>> {
        let mut bins: FastMap<Key, usize> = FastMap::default();
        let mut found: Vec<Patch> = Vec::new();
        for s in all {
            let n = *bins.entry(floor(s.at / Self::BIN).array().map(|f| f as i32)).or_insert_with(|| { found.push(Patch { whole: *s, parts: Vec::new() }); found.len() - 1 });
            found[n].parts.push(s);
        }
        for p in &mut found {
            let share: Vec<(&Point, f32)> = p.parts.iter().map(|s| (&s.with, length(s.out) + s.all)).collect();
            let sum: f32 = share.iter().map(|s| s.1).sum();
            let at = p.parts.iter().zip(&share).fold(V3::ZERO, |a, (s, w)| a + s.at * (w.1 / sum));
            p.whole = Source { at, out: p.parts.iter().fold(V3::ZERO, |a, s| a + s.out), all: p.parts.iter().map(|s| s.all).sum(), with: Point::new(at, Y, &share) };
        }
        found
    }
    /// What a place goes by: the sources that it can see, the nearest most.
    fn gather<'b>(p: V3, round: impl Iterator<Item = &'b Patch<'b>> + Clone, found: &mut Vec<(&'b Point, f32)>) {
        let mut near = f32::INFINITY;
        for b in round.clone() { if distance(p, b.whole.at) < near + 2. * Self::BIN { for s in &b.parts { near = min(near, distance(p, s.at)); } } }
        let far = 2.2 * near + 0.01;
        found.clear();
        let mut add = |s: &'b Source| {
            let d = s.at - p;
            let q = max(length_squared(d), 1e-6);
            if q >= sq(far) { return; }
            // Skin that turns its outer side here covers something else.
            let sees = dot(d, s.out) * rsqrt(q);
            found.push((&s.with, sq(1. / q - 1. / sq(far)) * (s.all + if sees > 0. { sees } else { -0.05 * sees })));
        };
        for b in round {
            if near > Self::AFAR { add(&b.whole); } else if distance(p, b.whole.at) < far + 2. * Self::BIN { for s in &b.parts { add(s); } }
        }
    }
}
/// How each place inside the skin moves, as shares of bones on a coarse grid.
/// It follows the skin and the bone that it can see, the nearest most, so they
/// agree where they meet and nothing jumps in between.
pub struct Within {
    low: V3, size: [usize; 3], nodes: Vec<Point>,
    /// How much more each structure counts for being thin.
    thin: Vec<f32>,
}
impl Within {
    const STEP: f32 = 0.008;
    pub fn of(build: Build) -> &'static Within {
        static BOTH: [LazyLock<Within>; 2] = [LazyLock::new(|| Within::new(Build::Man)), LazyLock::new(|| Within::new(Build::Woman))];
        &BOTH[build as usize]
    }
    fn new(build: Build) -> Within {
        let (skin, plan) = (build.skin().levels.last().unwrap(), Plan::of(build));
        let (lo, hi) = plan.blocks().fold((V3::splat(9.), V3::splat(-9.)), |b, p| (vmin(b.0, p), vmax(b.1, p + Plan::BLOCK)));
        let low = lo - Self::STEP;
        let size = ((hi - low) / Self::STEP).array().map(|f| f.round() as usize + 2);
        let mut asked = vec![false; size[0] * size[1] * size[2]];
        for b in plan.blocks() {
            let c = ((b - low) / Self::STEP).array().map(|f| f.round() as usize);
            for z in c[2] - 1..=c[2] + 3 { for y in c[1] - 1..=c[1] + 3 { for x in c[0] - 1..=c[0] + 3 {
                if x < size[0] && y < size[1] && z < size[2] { asked[x + size[0] * (y + size[1] * z)] = true; }
            } } }
        }
        // The skin's points, each with the area around it.
        let mut area = vec![0f32; skin.points.len()];
        for t in skin.index.chunks_exact(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| skin.points[i as usize].at());
            for &i in t { area[i as usize] += length(cross(b - a, c - a)); }
        }
        let skin: Vec<Source> = skin.points.iter().zip(area).filter(|p| p.1 > 0.).map(|(p, a)| Source { at: p.at(), out: p.normal() * a, all: 0., with: *p }).collect();
        // Bone does not bend. Inside a limb it goes with its section, and inside
        // the trunk with what moves the trunk around it.
        let mut bone: FastMap<(Key, Part), (V3, f32)> = FastMap::default();
        for part in 0..PARTS {
            plan.each(part, |q, piece| {
                if plan.things[piece as usize].tissue != BONE { return; }
                let m = plan.model(part, q);
                let e = bone.entry((floor(m / 0.01).array().map(|f| f as i32), part)).or_insert((V3::ZERO, 0.));
                *e = (e.0 + m, e.1 + 1.);
            });
        }
        let mut bone: Vec<(V3, f32, Part)> = bone.into_iter().map(|((_, part), (sum, n))| (sum / n, 6. * sq(Human::PITCH) * n.powf(2. / 3.), part)).collect();
        bone.sort_by(|a, b| a.0.array().map(f32::to_bits).cmp(&b.0.array().map(f32::to_bits)));
        let around = Patch::group(&skin);
        let blank = Point::new(V3::ZERO, Y, &[]);
        let bone: Vec<Source> = crate::scheduler::map(bone.len(), None, &|i| {
            let (at, all, part) = bone[i];
            let mut found = Vec::new();
            if part <= HIPS { Patch::gather(at, around.iter(), &mut found); }
            Point::within(at, part, &found).map(|with| Source { at, out: V3::ZERO, all, with })
        }).into_iter().flatten().collect();
        let mut patches = around;
        patches.extend(Patch::group(&bone));
        const SIDE: usize = 8;
        let cubes = size.map(|n| n.div_ceil(SIDE));
        let done = crate::scheduler::map(cubes[0] * cubes[1] * cubes[2], Vec::new(), &|c| {
            let first = [c % cubes[0] * SIDE, c / cubes[0] % cubes[1] * SIDE, c / (cubes[0] * cubes[1]) * SIDE];
            let mine: Vec<(usize, V3)> = (0..SIDE * SIDE * SIDE).filter_map(|i| {
                let k = [first[0] + i % SIDE, first[1] + i / SIDE % SIDE, first[2] + i / (SIDE * SIDE)];
                let n = k[0] + size[0] * (k[1] + size[1] * k[2]);
                ((0..3).all(|a| k[a] < size[a]) && asked[n]).then(|| (n, low + v3(k[0] as f32, k[1] as f32, k[2] as f32) * Self::STEP))
            }).collect();
            if mine.is_empty() { return Vec::new(); }
            let (lo, hi) = mine.iter().fold((mine[0].1, mine[0].1), |b, m| (vmin(b.0, m.1), vmax(b.1, m.1)));
            let (middle, half) = ((lo + hi) * 0.5, 0.5 * distance(lo, hi) + 2. * Patch::BIN);
            let near = patches.iter().map(|b| distance(middle, b.whole.at)).fold(f32::INFINITY, min);
            let round: Vec<&Patch> = patches.iter().filter(|b| distance(middle, b.whole.at) < 2.2 * (near + half) + half + 0.01).collect();
            let mut found: Vec<(&Point, f32)> = Vec::new();
            mine.into_iter().map(|(n, p)| { Patch::gather(p, round.iter().copied(), &mut found); (n as u32, Point::new(p, Y, &found)) }).collect()
        });
        let mut nodes = vec![blank; asked.len()];
        for (n, p) in done.into_iter().flatten() { nodes[n as usize] = p; }
        Within { low, size, nodes, thin: Self::thin(plan) }
    }
    fn thin(plan: &Plan) -> Vec<f32> {
        let blocks: Vec<V3> = plan.blocks().collect();
        let side = (Plan::BLOCK / Human::PITCH).round() as usize;
        // Every third cell tells enough.
        let counted = crate::scheduler::map(blocks.len(), Vec::new(), &|b| {
            let mut seen: Vec<(Piece, u32, u32)> = Vec::new();
            for i in 0..side * side * side {
                let k = [i % side, i / side % side, i / (side * side)];
                if (k[0] + k[1] + k[2]) % 3 != 0 { continue; }
                let p = blocks[b] + (v3(k[0] as f32, k[1] as f32, k[2] as f32) + 0.5) * Human::PITCH;
                let Some((_, own)) = plan.found(p) else { continue };
                let bare = [X, -X, Y, -Y, Z, -Z].iter().filter(|&&d| plan.found(p + d * Human::PITCH).is_none_or(|f| f.1 != own)).count() as u32;
                if let Some(s) = seen.iter_mut().find(|s| s.0 == own) { s.1 += 1; s.2 += bare; } else { seen.push((own, 1, bare)); }
            }
            seen
        });
        let mut sums = vec![(0u32, 0u32); plan.things.len()];
        for (i, n, bare) in counted.into_iter().flatten() { let s = &mut sums[i as usize]; *s = (s.0 + n, s.1 + bare); }
        // Cells across, if the structure were a sheet.
        sums.into_iter().map(|(n, bare)| 1. + 0.9 * (1. - smooth(1.5, 5., 3. * n as f32 / max(1., bare as f32)))).collect()
    }
    /// The grid points around a place, and the share of each.
    fn corners(&self, p: V3) -> impl Iterator<Item = (usize, f32)> + '_ {
        let q = vmax((p - self.low) / Self::STEP, V3::ZERO);
        let k: [usize; 3] = std::array::from_fn(|i| (q.array()[i] as usize).min(self.size[i] - 2));
        let f: [f32; 3] = std::array::from_fn(|i| clamp(q.array()[i] - k[i] as f32, 0., 1.));
        (0..8).map(move |i| {
            let on = [i & 1, i >> 1 & 1, i >> 2];
            let w: f32 = (0..3).map(|a| if on[a] == 1 { f[a] } else { 1. - f[a] }).product();
            (k[0] + on[0] + self.size[0] * (k[1] + on[1] + self.size[1] * (k[2] + on[2])), w)
        }).filter(|&(i, w)| w > 0. && self.nodes[i].bound())
    }
    fn around(&self, p: V3) -> impl Iterator<Item = (&Point, f32)> { self.corners(p).map(|(i, w)| (&self.nodes[i], w)) }
}

/// The inside of a person as they stand.
pub struct Flesh { gone: Gone, within: &'static Within, nodes: Vec<Bone>, carried: [Frame; PARTS] }
impl Flesh {
    pub fn new(body: &Human) -> Flesh {
        let (skin, within) = (body.build.skin(), Within::of(body.build));
        let bones = bones(body);
        let nodes = crate::scheduler::map(within.nodes.len(), Bone::default(), &|i| if within.nodes[i].bound() { Bone::mix(&bones, &within.nodes[i]) } else { Bone::default() });
        Flesh { gone: Gone::new(body.plan(), &gone(body)), within, nodes, carried: skin.carried(body, &body.pose).map(|f| inverse(&f)) }
    }
    fn motion(&self, m: V3) -> Option<Bone> {
        let mut near = self.within.corners(m).map(|(i, w)| (self.nodes[i], w)).peekable();
        near.peek()?;
        Some(Bone::blend(near))
    }
    /// The place in the resting model that is now at `p`. The section that
    /// holds it there says about where, and then the flesh around it exactly.
    pub fn rest(&self, p: V3) -> Option<V3> {
        let plan = self.gone.plan;
        let mut spare = None;
        // First the sections whose tissue is there, then any that is near.
        for sure in [true, false] {
            for part in 0..PARTS {
                let mut m = self.carried[part].point(p);
                let q = plan.local(part, m);
                if vabs(q).gt(plan.bounds[part] + 0.03).any() || plan.joined(part, q).is_some() != sure { continue; }
                let (mut last, mut step) = (f32::INFINITY, 1.);
                for _ in 0..16 {
                    let Some(b) = self.motion(m) else { break };
                    let d = b.back(p) - m;
                    let size = length(d);
                    if size > 0.7 * last { step *= 0.6; }
                    last = size;
                    m += d * step;
                    if size < 1e-4 { break; }
                }
                if last < 1e-3 {
                    if plan.found(m).is_some() { return Some(m); }
                    spare = spare.or(Some(m));
                }
            }
        }
        spare
    }
    /// The structure that fills most of the space around a place, and its
    /// share. That way borders run smoothly and single cells don't show. Thin
    /// structures count for more, or their own surroundings would hide them.
    fn tissue(&self, m: V3) -> Option<(Piece, f32)> {
        const N: usize = 5;
        let hurt = self.gone.near(m).next().is_some();
        let q = m / Human::PITCH;
        let k = floor(q);
        let near = |x: usize, y: usize, z: usize| {
            let at = (k + v3(x as f32, y as f32, z as f32) - 1.5) * Human::PITCH;
            if hurt { self.gone.left(at) } else { self.gone.plan.found(at).map(|f| f.1) }
        };
        // Deep inside one structure there is nothing to weigh.
        if let Some(p) = near(2, 2, 2) && [0, 4, 20, 24, 100, 104, 120, 124, 12, 112, 60, 64, 52, 72].iter().all(|&i| near(i % 5, i / 5 % 5, i / 25) == Some(p)) { return Some((p, 1.)); }
        let weigh = (q - k).array().map(|f| std::array::from_fn::<f32, N, _>(|i| (-0.5 * sq(i as f32 - 1.5 - f)).exp()));
        let mut found = [(0, 0f32); 24];
        let (mut n, mut all) = (0, 0.);
        for z in 0..N { for y in 0..N { for x in 0..N {
            let Some(piece) = near(x, y, z) else { continue };
            let w = weigh[0][x] * weigh[1][y] * weigh[2][z];
            all += w;
            if let Some(e) = found[..n].iter_mut().find(|e| e.0 == piece) { e.1 += w; } else if n < found.len() { found[n] = (piece, w); n += 1; }
        } } }
        let most = |e: &(Piece, f32)| e.1 * self.within.thin[e.0 as usize];
        found[..n].iter().copied().max_by(|a, b| most(a).total_cmp(&most(b))).map(|(piece, w)| (piece, w / all))
    }
    fn paint(&self, m: V3, piece: Piece, share: f32) -> Fill {
        let plan = self.gone.plan;
        let thing = &plan.things[piece as usize];
        let t = thing.tissue;
        // As in the view into the body, neighbours stand apart.
        let mut c = shade(MATERIALS[t].color, 0.86 + 0.24 * (hash32(piece as u32) % 97) as f32 / 97.);
        match t {
            // A pale sheath parts each muscle from the next.
            MUSCLE => c = mix_color(c, 0xe0b9a2, 0.6 * (1. - smooth(0.45, 0.75, share))),
            // Dense outside, a sponge inside.
            BONE => if [X, -X, Y, -Y, Z, -Z].iter().all(|&d| plan.found(m + d * 0.0045).is_some_and(|f| plan.things[f.1 as usize].tissue == BONE)) {
                c = mix_color(0xd98f6c, 0xefc792, smooth(0.3, 0.7, noise(m.x * 460. + m.y * 270., m.z * 460. - m.y * 230., 8)));
            },
            HEART if thing.name.starts_with("cavity") => c = mix_color(c, 0x5e0d18, 0.6),
            _ => {}
        }
        // A slightly different sheen on each side keeps borders sharp.
        Fill { color: c, attrs: FLESH | (60 + 4 * t as u32 + piece as u32 % 4) << 8 }
    }
}
impl Inside for Flesh {
    fn fill(&self, p: V3) -> Option<Fill> {
        let found = self.rest(p).and_then(|m| self.tissue(m).map(|(piece, share)| self.paint(m, piece, share)));
        // The skin stands a little farther out than its cells.
        Some(found.unwrap_or(Fill { color: MATERIALS[SKIN].color, attrs: FLESH | (60 + 4 * SKIN as u32) << 8 }))
    }
    fn fills(&self, at: &[V3]) -> Vec<Option<Fill>> { crate::scheduler::map(at.len(), None, &|i| self.fill(at[i])) }
    fn detail(&self) -> f32 { 0.8 * Human::PITCH }
}
fn bones(body: &Human) -> [Bone; BONES] { let m = body.build.skin().pose(body); std::array::from_fn(|i| Bone::new(&m[i])) }

/// The skin without its pockets. The mouth and the sockets of the eyes are
/// lined with skin, but the plan fills them with the tongue, the teeth and the
/// eyes. Here they are cut off at the rim and closed there, so that a plane
/// goes through what is inside them.
fn sealed(build: Build) -> &'static Level {
    static BOTH: [LazyLock<Level>; 2] = [LazyLock::new(|| seal(Build::Man)), LazyLock::new(|| seal(Build::Woman))];
    &BOTH[build as usize]
}
fn seal(build: Build) -> Level {
    // Between toes that touch there is a little tissue outside the skin too.
    const POCKET: f32 = 8e-4;
    let (base, plan) = (&build.skin().levels[0], Plan::of(build));
    let count = base.index.len() / 3;
    let mut number: FastMap<[u32; 3], u32> = FastMap::default();
    let name: Vec<u32> = base.points.iter().enumerate().map(|(i, p)| *number.entry(p.at().array().map(f32::to_bits)).or_insert(i as u32)).collect();
    let tri = |t: usize| [name[base.index[3 * t] as usize], name[base.index[3 * t + 1] as usize], name[base.index[3 * t + 2] as usize]];
    let at = |i: u32| base.points[i as usize].at();
    // An eye is a shell of its own.
    let eye = |t: usize| (0..3).any(|k| base.tint[base.index[3 * t + k] as usize] >> 24 == 250);
    let size = |t: usize| { let [a, b, c] = tri(t).map(at); length(cross(b - a, c - a)) * 0.5 };
    let inner: Vec<bool> = (0..count).map(|t| {
        let [a, b, c] = tri(t).map(at);
        let n = face(a, b, c);
        !eye(t) && [0.003, 0.005, 0.008].iter().filter(|&&d| plan.found((a + b + c) / 3. + n * d).is_some()).count() > 1
    }).collect();
    let mut up: Vec<u32> = (0..count as u32).collect();
    fn root(up: &mut [u32], mut i: u32) -> u32 { while up[i as usize] != i { up[i as usize] = up[up[i as usize] as usize]; i = up[i as usize]; } i }
    let mut beside: FastMap<(u32, u32), u32> = FastMap::default();
    for t in 0..count { for k in 0..3 {
        let (a, b) = (tri(t)[k], tri(t)[(k + 1) % 3]);
        if let Some(&o) = beside.get(&(a.min(b), a.max(b))) {
            if inner[t] == inner[o as usize] { let (x, y) = (root(&mut up, t as u32), root(&mut up, o)); up[x as usize] = y; }
        } else { beside.insert((a.min(b), a.max(b)), t as u32); }
    } }
    let piece: Vec<u32> = (0..count as u32).map(|t| root(&mut up, t)).collect();
    let mut area = vec![0f32; count];
    for t in 0..count { area[piece[t] as usize] += size(t); }
    let whole = (0..count).filter(|&t| !inner[t]).max_by(|&a, &b| area[piece[a] as usize].total_cmp(&area[piece[b] as usize])).unwrap();
    // Islands inside a pocket go with it.
    let keep = |t: usize| piece[t] == piece[whole] || eye(t) || (inner[t] && area[piece[t] as usize] < POCKET);
    let mut level = Level::default();
    (level.points, level.tint) = (base.points.clone(), base.tint.clone());
    let mut open: FastMap<(u32, u32), i32> = FastMap::default();
    let mut order = Vec::new();
    for r in 0..REGIONS {
        for t in (base.region[r] / 3..base.region[r + 1] / 3).filter(|&t| keep(t)) {
            level.index.extend(&base.index[3 * t..3 * t + 3]);
            for k in 0..3 {
                let (a, b) = (tri(t)[k], tri(t)[(k + 1) % 3]);
                *open.entry((a.min(b), a.max(b))).or_insert_with(|| { order.push((a.min(b), a.max(b))); 0 }) += if a < b { 1 } else { -1 };
            }
        }
        level.region[r + 1] = level.index.len();
    }
    // Each rim runs around a pocket. Follow it and lay a lid on it.
    let mut next: FastMap<u32, Vec<u32>> = FastMap::default();
    let mut starts = Vec::new();
    for e in order { let n = open[&e]; for _ in 0..n.abs() { let (a, b) = if n > 0 { (e.1, e.0) } else { e }; next.entry(a).or_default().push(b); starts.push(a); } }
    for s in starts {
        let mut ring = Vec::new();
        let mut at_end = s;
        while let Some(to) = next.get_mut(&at_end).and_then(Vec::pop) { ring.push(at_end); at_end = to; if to == s { break; } }
        if ring.len() < 3 { continue; }
        let n = (0..ring.len()).fold(V3::ZERO, |n, i| n + cross(at(ring[i]) - at(ring[0]), at(ring[(i + 1) % ring.len()]) - at(ring[0])));
        let n = unit(n);
        let x = unit(cross(if n.y.abs() < 0.9 { Y } else { X }, n));
        let flat: Vec<[f64; 2]> = ring.iter().map(|&i| [dot(at(i), x) as f64, dot(at(i), cross(n, x)) as f64]).collect();
        let mut lid = Vec::new();
        crate::cover::clip(&flat, &[(0..ring.len() as u32).collect()], &mut lid);
        level.index.extend(lid.iter().flatten().map(|&i| ring[i as usize]));
    }
    level.region[REGIONS] = level.index.len();
    level
}

fn pose(body: &Human, level: &Level, mut tint: Vec<C>) -> Mesh {
    let pale = Skin::pallor(body);
    if pale > 0. { for c in &mut tint { if *c >> 24 < 200 { *c = *c & 0xff000000 | mix_color(*c & 0xffffff, 0x997d66, pale); } } }
    let mut m = Mesh::default();
    level.bend(&bones(body), &tint, 0..level.index.len(), &mut m);
    m
}
/// The skin of a person as they stand, with their wounds. It is closed, and so
/// are the eyes, which are shells of their own.
pub fn posed(body: &Human, wounds: Option<&Wounded>) -> Mesh {
    let level = &body.build.skin().levels[0];
    match wounds { Some(w) => pose(body, &w.level, w.paint(body)), None => pose(body, level, level.tint.clone()) }
}
/// What is left of the picture of a person behind a plane of the world. All
/// their wounds are open in it, also those that don't show from outside.
pub fn behind(body: &Human, plane: Plane) -> Result<Mesh, Flaw> {
    let (level, ids) = (sealed(body.build), gone(body));
    let skin = if ids.is_empty() { pose(body, level, level.tint.clone()) } else { let w = tear(body.build, level, &ids); pose(body, &w.level, w.paint(body)) };
    slicing::behind(&skin, plane, &Flesh::new(body))
}
