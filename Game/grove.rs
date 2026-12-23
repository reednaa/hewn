//! Trees drawn with fewer triangles than they have.
//!
//! A tree far away keeps its own stem and boughs with fewer sides, and a share
//! of its own shoots, each a little larger. Nothing is replaced by a picture
//! of some other tree, so a lost bough leaves the same gap at any distance.
//!
//! The renderer knows such a tree only as a `DistantTree`. Today every one is
//! lent by the living forest. A record that regrows its limbs and applies its
//! cuts can lend one just as well, and may drop them once `reduce` returns.
use crate::error::{Error, Res};
use crate::metal::{Buffer, Commands, DeviceRef, done};
use crate::visibility::Bounds;
use crate::work_ranges::work_each;
use crate::world::*;
use std::collections::HashMap;
use std::sync::mpsc::{Receiver, TryRecvError};

/// All the renderer needs to know about a tree, or about one resting on the
/// ground. `limbs` are those it still has, and each owns a run of `skin`,
/// which is in world space. A tree with the same `id` and `stamp` is unchanged.
#[derive(Clone, Copy)]
pub struct DistantTree<'a> { pub id: u64, pub stamp: i32, pub limbs: &'a [TreeLimb], pub skin: &'a [Vertex] }

/// Distances over which one form gives way to the next, for a view of 1440
/// lines. Finer or narrower views push them out.
pub const MIDDLE: V2 = v2(19., 26.);
pub const FAR: V2 = v2(46., 58.);
/// Where what lies on the ground fades out. The longest stick is then about
/// ten lines long.
pub const FORAGE: V2 = v2(44., 56.);
/// A reduced tree is drawn in pieces of this many vertices, so that one
/// instanced call can draw any number of trees.
pub const PIECE: usize = 96;

/// The two reduced forms, middle then far. Each has wood and leaves, padded
/// to whole pieces with empty triangles.
#[derive(Clone, Default, Debug)]
pub struct Reduced { pub parts: [[Vec<Vertex>; 2]; 2] }
impl Reduced {
    pub fn triangles(&self, form: usize) -> usize {
        self.parts[form].iter().flat_map(|p| p.chunks_exact(3)).filter(|t| t[0].pos() != t[1].pos()).count()
    }
}

/// How a form is thinned.
struct Rule { sides: usize, shoot: f32, slack: f32, thin: f32, rough: usize }
const RULES: [Rule; 2] = [
    // Sides of a stem, length of a shoot, how far a shoot may outgrow its own
    // bough, the thinnest wood drawn and the most triangles of a worked limb.
    Rule { sides: 6, shoot: 0.62, slack: 0.65, thin: 0.0085, rough: 420 },
    Rule { sides: 3, shoot: 1.35, slack: 0.85, thin: 0.021, rough: 0 },
];

fn skin<'a>(t: &DistantTree<'a>, l: &TreeLimb) -> &'a [Vertex] { &t.skin[l.first as usize..(l.first + l.count) as usize] }

/// The ends of a chopped limb in the drawn frame, from its own surface. A fallen or
/// bent limb is not where its record says.
fn ends(t: &DistantTree, l: &TreeLimb) -> Option<[V3; 2]> {
    let own = skin(t, l);
    // Chopped wood keeps the place of each point along its stem.
    let (mut lo, mut hi) = ((f32::INFINITY, V3::ZERO, 0f32), (f32::NEG_INFINITY, V3::ZERO, 0f32));
    let along = |v: &Vertex| v.grain().map(|g| g.p.y);
    for y in own.iter().filter_map(along) { lo.0 = min(lo.0, y); hi.0 = max(hi.0, y); }
    if hi.0 <= lo.0 { return None; }
    let reach = max(0.02, 0.12 * (hi.0 - lo.0));
    for v in own {
        let Some(y) = along(v) else { continue };
        for (end, near) in [(&mut lo, y - reach), (&mut hi, y + reach)] {
            if (end.0 - y).abs() <= (near - y).abs() { end.1 += v.pos(); end.2 += 1.; }
        }
    }
    (lo.2 > 0. && hi.2 > 0.).then(|| [lo.1 / lo.2, hi.1 / hi.2])
}
/// Neither cut across nor chopped.
fn whole(l: &TreeLimb) -> bool { l.faces == 0 && l.net_volume <= 0. && l.sides >= 3 && l.count == l.sides * if l.r1 > 0. { 9 } else { 3 } }

/// A prism inside the limb, between points of its real surface. Those carry
/// their bark, so the pattern does not move when the form changes.
fn stem(t: &DistantTree, l: &TreeLimb, sides: usize, [foot, top]: [bool; 2], out: &mut Vec<Vertex>) {
    let own = skin(t, l);
    let mut rim: Vec<[Vertex; 2]> = Vec::with_capacity(sides);
    if whole(l) {
        let n = l.sides as usize;
        let step = own.len() / n;
        let sides = sides.min(n);
        rim.extend((0..sides).map(|k| { let i = k * n / sides * step; [own[i], own[i + 1]] }));
    } else {
        let Some([a, b]) = ends(t, l) else { return };
        let axis = unit(b - a);
        let x = unit(cross(axis, if axis.y.abs() < 0.9 { Y } else { X }));
        let z = cross(x, axis);
        let length = max(0.001, distance(a, b));
        for k in 0..sides {
            let angle = TAU * k as f32 / sides as f32;
            let out = x * angle.cos() + z * angle.sin();
            let pick = |end: V3| *own.iter().max_by(|p, q| {
                let score = |v: &Vertex| { let d = v.pos() - end; dot(d, out) - 4. * dot(d, axis).abs() * l.r0.max(l.r1) / length };
                score(p).total_cmp(&score(q))
            }).expect("a limb has vertices");
            rim.push([pick(a), pick(b)]);
        }
    }
    for k in 0..rim.len() {
        let ([a, b], [c, d]) = (rim[k], rim[(k + 1) % rim.len()]);
        out.extend([a, b, c]);
        if l.r1 > 0. { out.extend([c, b, d]); }
    }
    // Close an open end in the colour of the wood below the bark.
    let fresh = !whole(l);
    for end in [(0, foot), (1, top)].into_iter().filter(|e| e.1).map(|e| e.0) {
        let n = face(rim[0][end].pos(), rim[1][end].pos(), rim[2][end].pos());
        let n = if dot(n, rim[0][1].pos() - rim[0][0].pos()) * (end as f32 - 0.5) < 0. { -n } else { n };
        for k in 1..rim.len() - 1 {
            out.extend([rim[0], rim[k], rim[k + 1]].map(|r| {
                let mut v = r[end];
                if fresh { v.attrs = v.attrs & !255 | HANDLE; v.tint(0xd2a067); }
                v.face(n);
                v
            }));
        }
    }
}

/// One shoot as a single plate through its joint and tip. The cut-out leaves
/// on it are the same, at `scale` times their size.
fn shoot(own: &[Vertex], scale: f32, out: &mut Vec<Vertex>) -> bool {
    use crate::leaf_geometry::botany::{surface, tissue};
    // The six corners of a grown plate, see `botany::leaf`.
    let Some(g) = own.len().checked_sub(12).map(|k| &own[k..]).filter(|g| g.iter().all(|v| v.normal >> 24 & 127 != 0)) else { return false };
    // A torn leaf is made of other triangles. It has to keep its own.
    let joined = [(3, 1), (5, 2), (6, 0), (7, 2), (9, 8), (10, 2)].iter().all(|&(a, b)| g[a].pos() == g[b].pos());
    if !joined || own.len() > 18 || tissue(g[0].albedo).x != 0. || tissue(g[2].albedo).x != 1. { return false; }
    let (root, tip) = (g[0], g[2]);
    let run = tip.pos() - root.pos();
    let pin = root.pos() + run * 0.55;
    let corner = |v: &Vertex, t: f32| {
        let uv = tissue(v.albedo);
        let end = if t == 0. { &root } else { &tip };
        let p = v.pos() + run * (t - uv.x);
        let mut q = Vertex { albedo: surface(v.albedo, t, uv.y), attrs: end.attrs, ..*v };
        q.set_pos(pin + (p - pin) * scale);
        q
    };
    let (a, b, c, d) = (corner(&g[1], 0.), corner(&g[4], 1.), corner(&g[11], 1.), corner(&g[8], 0.));
    out.extend([a, b, c, a, c, d]);
    true
}

/// Both reduced forms of a tree. Independent of where it is seen from, and
/// the same for the same limbs.
pub fn reduce(t: &DistantTree) -> Reduced {
    let mut forms = Reduced::default();
    let limbs = t.limbs;
    // The bough each limb hangs from, or the stem itself.
    let mut bough = vec![0usize; limbs.len()];
    let mut carries = vec![false; limbs.len()];
    let mut goes_on = vec![false; limbs.len()];
    for (i, l) in limbs.iter().enumerate() {
        let Ok(p) = usize::try_from(l.parent) else { bough[i] = i; continue };
        let stem = limbs[p].role == TreeRole::Trunk;
        bough[i] = if stem && l.role != TreeRole::Foliage && l.role != TreeRole::Trunk { i } else if l.role == TreeRole::Trunk { i } else { bough[p] };
        if l.role == TreeRole::Foliage { carries[bough[i]] = true; }
        if matches!(l.role, TreeRole::Trunk | TreeRole::Extension) && l.attach > 0.98 { goes_on[p] = true; }
    }
    // Total area, reach and shoots of every bough.
    struct Spray { stem: bool, joint: V3, reach: f32, length: f32, shoots: Vec<usize> }
    let mut sprays: Vec<Option<Spray>> = (0..limbs.len()).map(|_| None).collect();
    for (i, l) in limbs.iter().enumerate().filter(|(_, l)| l.role == TreeRole::Foliage) {
        let own = skin(t, l);
        let k = bough[i];
        let s = sprays[k].get_or_insert_with(|| Spray { stem: limbs[k].role == TreeRole::Trunk, joint: skin(t, &limbs[k])[0].pos(), reach: 0., length: 0., shoots: Vec::new() });
        let tip = if own.len() >= 12 { own[own.len() - 10].pos() } else { own[own.len() - 1].pos() };
        s.reach = max(s.reach, distance(s.joint, tip));
        s.length += distance(own[own.len().saturating_sub(12)].pos(), tip);
        s.shoots.push(i);
    }
    for (rule, [wood, leaves]) in RULES.iter().zip(&mut forms.parts) {
        for (i, l) in limbs.iter().enumerate().filter(|(_, l)| l.role != TreeRole::Foliage) {
            // Bare wood shows where a leafy twig would not.
            let thin = if carries[bough[i]] || l.role == TreeRole::Root { rule.thin } else { rule.thin * 0.5 };
            if l.r0 < thin || (l.role == TreeRole::Root && rule.sides < 4) { continue; }
            if !whole(l) && l.count as usize <= 3 * rule.rough { wood.extend_from_slice(skin(t, l)); continue; }
            let sides = if l.role == TreeRole::Trunk { rule.sides } else { 3 };
            stem(t, l, sides, [l.parent < 0, !goes_on[i] && l.r1 > 0.012 && !carries[i]], wood);
        }
        for s in sprays.iter().flatten() {
            let n = s.shoots.len();
            // Only the bough itself counts. A cut elsewhere must not move it.
            let mean = s.length / n as f32;
            let scale = clamp(min(rule.shoot, rule.slack * s.reach) / max(mean, 0.001), 1., 5.);
            // The kept shoots cover the area of all, evenly along the bough.
            let keep = ((n as f32 / sq(scale)).round() as usize).clamp(1, n);
            // A leader is a tuft. One blade of it would vanish edge-on.
            let keep = if s.stem { keep.max(rule.sides.min(4)).min(n) } else { keep };
            let scale = (n as f32 / keep as f32).sqrt();
            for k in 0..keep {
                let own = skin(t, &limbs[s.shoots[(2 * k + 1) * n / (2 * keep)]]);
                // A torn or folded leaf stays as it is.
                if !shoot(own, scale, leaves) { leaves.extend_from_slice(own); }
            }
        }
        for part in [wood, leaves] {
            let pad = part.last().copied().unwrap_or_default();
            part.resize(part.len().next_multiple_of(PIECE), pad);
        }
    }
    forms
}

/// How much of each form of a tree a view draws. Zero is nothing and one is
/// all of it. Two forms which trade places split the samples of each pixel:
/// `m` takes the first share and `-m` leaves exactly that share out.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Detail { pub full: f32, pub middle: f32, pub far: f32 }
impl Detail {
    pub const FULL: Detail = Detail { full: 1., middle: 0., far: 0. };
    pub const NONE: Detail = Detail { full: 0., middle: 0., far: 0. };
    /// The full tree where any form of it would show.
    pub fn whole(self) -> Detail { if self == Self::NONE { self } else { Self::FULL } }
    /// For the eye itself, at `d` metres.
    pub fn seen(d: f32) -> Detail {
        let share = |band: V2| smooth(band.x, band.y, d);
        let (m, f) = (share(MIDDLE), share(FAR));
        let split = |m: f32| if m <= 0. { (1., 0.) } else if m >= 1. { (0., 1.) } else { (-m, m) };
        let (full, middle) = split(m);
        if f <= 0. { return Detail { full, middle, far: 0. }; }
        let (middle, far) = split(f);
        Detail { full, middle, far }
    }
    /// A ripple hides the needles, so water never shows the full mesh.
    pub fn mirrored(self) -> Detail { if self.full != 0. { Detail { full: 0., middle: 1., far: 0. } } else { self } }
    /// In the sun map, by distance from its centre. A sharp shadow falls close
    /// to the player. Others are a few texels wide per shoot.
    pub fn shading(d: f32) -> Detail { if d < 13. { Self::FULL } else { Detail { full: 0., middle: 1., far: 0. } } }
}

/// `struct Piece` in Grove.metal.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Piece { pub first: u32, pub share: f32 }

#[derive(Clone, Copy, Default, Debug)]
struct Run { page: u32, first: u32, count: u32 }
struct Entry { stamp: i32, runs: Option<[[Run; 2]; 2]>, bounds: Bounds, waiting: bool }
/// A buffer of reduced trees. Runs no command can read any more are reused.
struct Page { buffer: Buffer, free: Vec<(u32, u32)> }
struct Job { key: u64, stamp: i32, result: Receiver<Reduced> }

/// The reduced forms of all trees, in the order they were lent.
#[derive(Default)]
pub struct Grove {
    entries: HashMap<u64, Entry>,
    /// Key of every tree.
    order: Vec<u64>,
    pages: Vec<Page>,
    retired: Vec<(Option<Commands>, Run)>,
    jobs: Vec<Job>,
    /// The newest command that may read a page.
    pub reader: Option<Commands>,
}
/// Runs to draw in one pass, by page.
#[derive(Default)]
pub struct Pieces { pub solid: Vec<Piece>, pub fading: Vec<Piece>, pub leaves: Vec<Piece> }

impl Grove {
    /// Vertices of a page added after the landscape was loaded.
    const SPARE: usize = 1 << 17;
    const JOBS: usize = 2;
    fn bounds(skin: &[Vertex]) -> Bounds {
        let mut b = Bounds::default();
        for v in skin { b.include(v.pos()); }
        b
    }
    /// Reduce everything at once, for a new landscape.
    pub fn fill(&mut self, device: &DeviceRef, trees: &[DistantTree]) -> Res {
        *self = Grove::default();
        self.sync(trees);
        let mut work = vec![Reduced::default(); trees.len()];
        work_each(&mut work, |i, r| *r = reduce(&trees[i]));
        let total: usize = work.iter().flat_map(|r| r.parts.iter().flatten()).map(Vec::len).sum();
        if total != 0 { self.page(device, total + Self::SPARE)?; }
        for (i, r) in work.into_iter().enumerate() { self.place(device, self.order[i], &r)?; }
        Ok(())
    }
    fn page(&mut self, device: &DeviceRef, vertices: usize) -> Res {
        let n = vertices.next_multiple_of(PIECE);
        let buffer = Buffer::shared(device, n * size_of::<Vertex>()).ok_or_else(|| Error::new("Distant tree allocation failed"))?;
        self.pages.push(Page { buffer, free: vec![(0, n as u32)] });
        Ok(())
    }
    fn reserve(&mut self, device: &DeviceRef, n: usize) -> Res<Run> {
        let count = n as u32;
        if n == 0 { return Ok(Run::default()); }
        loop {
            for (page, p) in self.pages.iter_mut().enumerate() {
                let Some(k) = p.free.iter().position(|f| f.1 >= count) else { continue };
                let first = p.free[k].0;
                if p.free[k].1 == count { p.free.swap_remove(k); } else { p.free[k] = (first + count, p.free[k].1 - count); }
                return Ok(Run { page: page as u32, first, count });
            }
            self.page(device, n.max(Self::SPARE))?;
        }
    }
    fn place(&mut self, device: &DeviceRef, key: u64, forms: &Reduced) -> Res {
        let mut runs = [[Run::default(); 2]; 2];
        for (runs, parts) in runs.iter_mut().zip(&forms.parts) { for (run, part) in runs.iter_mut().zip(parts) {
            *run = self.reserve(device, part.len())?;
            if part.is_empty() { continue; }
            // SAFETY: a reserved run is read by no unfinished command.
            unsafe { self.pages[run.page as usize].buffer.write(run.first as usize, part); }
        } }
        let e = self.entries.get_mut(&key).expect("a known tree");
        e.runs = Some(runs);
        // A larger shoot can reach past the crown it stands for.
        for v in forms.parts.iter().flatten().flatten() { e.bounds.include(v.pos()); }
        e.waiting = false;
        Ok(())
    }
    fn retire(&mut self, runs: Option<[[Run; 2]; 2]>) {
        let reader = &self.reader;
        self.retired.extend(runs.iter().flatten().flatten().filter(|r| r.count != 0).map(|&r| (reader.clone(), r)));
    }
    /// Notice new, changed and vanished trees. Until its new form is ready a
    /// changed tree is drawn in full, so no frame shows a bough it has lost.
    pub fn sync(&mut self, trees: &[DistantTree]) {
        let mut old = std::mem::take(&mut self.entries);
        self.order.clear();
        for t in trees {
            let mut key = t.id;
            while self.entries.contains_key(&key) { key = key.wrapping_add(0x9e37_79b9_7f4a_7c15); }
            self.order.push(key);
            let e = match old.remove(&key) {
                Some(e) if e.stamp == t.stamp => e,
                prior => {
                    self.retire(prior.and_then(|e| e.runs));
                    // A tree that sleeps has nothing to draw.
                    let bare = t.skin.is_empty();
                    Entry { stamp: t.stamp, runs: bare.then(Default::default), waiting: !bare, bounds: Self::bounds(t.skin) }
                }
            };
            self.entries.insert(key, e);
        }
        for e in old.into_values() { self.retire(e.runs); }
    }
    /// Collect finished forms and start the next, in the background. True if
    /// any tree has got its forms, so shadows drawn from it are out of date.
    pub fn advance<'a>(&mut self, device: &DeviceRef, trees: impl FnOnce() -> Vec<DistantTree<'a>>) -> Res<bool> {
        let mut changed = false;
        let pages = &mut self.pages;
        self.retired.retain(|(reader, r)| {
            let busy = reader.as_ref().is_some_and(|c| !done(c));
            if !busy { pages[r.page as usize].free.push((r.first, r.count)); }
            busy
        });
        let mut i = 0;
        while i < self.jobs.len() {
            let result = match self.jobs[i].result.try_recv() {
                Ok(r) => Some(r),
                Err(TryRecvError::Empty) => { i += 1; continue; }
                Err(TryRecvError::Disconnected) => None,
            };
            let job = self.jobs.swap_remove(i);
            // The tree may have been struck again since.
            let Some(e) = self.entries.get_mut(&job.key).filter(|e| e.stamp == job.stamp && e.runs.is_none()) else { continue };
            match result { Some(r) => { self.place(device, job.key, &r)?; changed = true; } None => e.waiting = true }
        }
        if self.jobs.len() >= Self::JOBS || !self.entries.values().any(|e| e.waiting) { return Ok(changed); }
        for (t, key) in trees().iter().zip(&self.order) {
            let e = self.entries.get_mut(key).expect("a known tree");
            if !e.waiting { continue; }
            let (id, stamp, limbs, skin) = (t.id, t.stamp, t.limbs.to_vec(), t.skin.to_vec());
            let Some(result) = crate::scheduler::try_background(move || reduce(&DistantTree { id, stamp, limbs: &limbs, skin: &skin })) else { break };
            e.waiting = false;
            self.jobs.push(Job { key: *key, stamp, result });
            if self.jobs.len() >= Self::JOBS { break; }
        }
        Ok(changed)
    }
    /// Finish all outstanding forms. Only for captures, which must not depend
    /// on how busy the machine is.
    pub fn settle(&mut self, device: &DeviceRef, trees: &[DistantTree]) -> Res {
        if self.entries.values().all(|e| e.runs.is_some()) { return Ok(()); }
        self.jobs.clear();
        for (i, t) in trees.iter().enumerate() {
            if !self.ready(i) { self.place(device, self.order[i], &reduce(t))?; }
        }
        Ok(())
    }
    /// Is the reduced form of tree `i` the tree as it stands now?
    pub fn ready(&self, i: usize) -> bool { self.entry(i).is_some_and(|e| e.runs.is_some()) }
    fn entry(&self, i: usize) -> Option<&Entry> { self.entries.get(self.order.get(i)?) }
    pub fn extent(&self, i: usize) -> Option<&Bounds> { self.entry(i).map(|e| &e.bounds) }
    pub fn pages(&self) -> impl Iterator<Item = &Buffer> { self.pages.iter().map(|p| &p.buffer) }
    pub fn bytes(&self) -> usize { self.pages.iter().map(|p| p.buffer.size()).sum() }
    /// The pieces of the trees in `chosen`, in that order, for every page.
    pub fn gather(&self, chosen: impl Iterator<Item = (usize, Detail)>) -> Vec<Pieces> {
        let mut out: Vec<Pieces> = self.pages.iter().map(|_| Pieces::default()).collect();
        for (i, detail) in chosen {
            let Some(runs) = self.entry(i).and_then(|e| e.runs.as_ref()) else { continue };
            for (runs, share) in runs.iter().zip([detail.middle, detail.far]) {
                if share == 0. { continue; }
                for (tissue, run) in runs.iter().enumerate().filter(|(_, r)| r.count != 0) {
                    let p = &mut out[run.page as usize];
                    let list = if tissue == 1 { &mut p.leaves } else if share == 1. { &mut p.solid } else { &mut p.fading };
                    list.extend((run.first..run.first + run.count).step_by(PIECE).map(|first| Piece { first, share }));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod checks {
    use super::*;
    use crate::growth::plant;
    use crate::world_generator::WorldSpec;
    use treeparts::Species;
    fn grown(species: Species, quality: i32) -> Mesh {
        let mut m = Mesh { tree_id: 77, ..Default::default() };
        let r = &mut RNG::new(901 + quality as u32);
        match species {
            Species::Birch | Species::Oak | Species::Willow => crate::woodland::tree(&mut m, species, r, V3::ZERO, 6.4, 0x36774a, quality),
            _ => plant(&mut m, WorldSpec::REVISION, species, r, V3::ZERO, 6.4, 0x36774a, quality),
        }
        m
    }
    fn view(m: &Mesh) -> DistantTree<'_> { DistantTree { id: 77, stamp: 0, limbs: &m.limbs, skin: &m.v } }
    fn spread(v: &[Vertex]) -> shaping::Extents { let mut b = shaping::Extents::default(); v.iter().for_each(|v| b.add(v.pos())); b }
    fn area(v: &[Vertex]) -> f32 { v.chunks_exact(3).map(|t| 0.5 * length(cross(t[1].pos() - t[0].pos(), t[2].pos() - t[0].pos()))).sum() }

    #[test]
    fn a_reduced_tree_keeps_its_size_and_shade() {
        for species in [Species::Pine, Species::Maple, Species::Fir, Species::Birch, Species::Oak, Species::Willow] { for quality in [1, 2] {
            if species == Species::Fir && quality == 2 { continue; }
            let m = grown(species, quality);
            let r = reduce(&view(&m));
            println!("{species:?} {quality}: {} triangles, {} in the middle, {} far", m.v.len() / 3, r.triangles(0), r.triangles(1));
            assert!(r.triangles(0) * 2 < m.v.len() / 3 && r.triangles(1) * 4 < m.v.len() / 3);
            let leaves: Vec<Vertex> = m.v.iter().copied().filter(|v| v.attrs & 255 == LEAF).collect();
            for form in &r.parts {
                assert!(form.iter().all(|p| p.len() % PIECE == 0));
                let (a, b) = (spread(&leaves), spread(&form[1]));
                assert!(vabs(a.lo - b.lo).lt(0.75).all() && vabs(a.hi - b.hi).lt(0.75).all(), "{species:?} {quality} {a:?} {b:?}");
                let ratio = area(&form[1]) / area(&leaves);
                assert!((0.75..1.6).contains(&ratio), "{species:?} {quality} {ratio}");
            }
        } }
    }
    #[test]
    fn a_lost_bough_leaves_a_gap_in_every_form() {
        for species in [Species::Pine, Species::Maple, Species::Birch, Species::Oak, Species::Willow] {
            let mut m = grown(species, 1);
            let before = reduce(&view(&m));
            // The largest bough and all that grows on it.
            let i = (0..m.limbs.len()).filter(|&i| m.limbs[i].role == TreeRole::Branch && m.limbs[m.limbs[i].parent as usize].role == TreeRole::Trunk)
                .max_by(|&a, &b| distance(m.limbs[a].a, m.limbs[a].b).total_cmp(&distance(m.limbs[b].a, m.limbs[b].b))).unwrap();
            let mut lost = Mesh::default();
            let cut = treeparts::cut_at(&m, i as i32, 0.02);
            assert!(treeparts::split(&mut m, cut, &mut lost));
            let gone = spread(&lost.v);
            let after = reduce(&view(&m));
            // Exactly its own leaves are gone, and no others have moved.
            let near = |t: &[Vertex]| { let c = (t[0].pos() + t[1].pos() + t[2].pos()) / 3.; c.ge(gone.lo - 0.4).all() && c.le(gone.hi + 0.4).all() };
            for (a, b) in before.parts.iter().zip(&after.parts) {
                let real = |v: &[Vertex]| v.chunks_exact(3).filter(|t| t[0].pos() != t[1].pos()).map(<[Vertex]>::to_vec).collect::<Vec<_>>();
                let (a, b) = (real(&a[1]), real(&b[1]));
                let lost: Vec<_> = a.iter().filter(|t| !b.contains(t)).collect();
                assert!(!lost.is_empty(), "{species:?}");
                assert!(lost.iter().all(|t| near(t)), "{species:?}");
                assert!(b.iter().all(|t| a.contains(t)), "{species:?}");
                assert_eq!(a.len() - b.len(), lost.len());
            }
            // The fallen bough has forms of its own.
            assert!(reduce(&view(&lost)).triangles(1) > 0);
        }
    }
    #[test]
    fn a_felled_stem_is_closed_and_a_torn_leaf_stays_torn() {
        let mut m = grown(Species::Pine, 1);
        let cut = treeparts::cut_at(&m, 0, 0.5);
        let mut top = Mesh::default();
        assert!(treeparts::split(&mut m, cut, &mut top));
        for form in reduce(&view(&top)).parts {
            // Some triangle has to face down the stem at its lower end.
            let low = spread(&form[0]).lo.y;
            assert!(form[0].chunks_exact(3).any(|t| t.iter().all(|v| v.y < low + 0.12) && t[0].pos() != t[1].pos()
                && face(t[0].pos(), t[1].pos(), t[2].pos()).y.abs() > 0.8));
        }
        let m = grown(Species::Pine, 1);
        let l = m.limbs.iter().find(|l| l.role == TreeRole::Foliage).unwrap();
        let mut leaf = skin(&view(&m), l).to_vec();
        assert!(shoot(&leaf, 2., &mut Vec::new()));
        let n = leaf.len();
        let p = leaf[n - 2].pos() * 0.9;
        leaf[n - 2].set_pos(p);
        assert!(!shoot(&leaf, 2., &mut Vec::new()));
    }
    #[test]
    fn shares_of_two_forms_add_up() {
        for k in 0..900 {
            let d = Detail::seen(k as f32 * 0.1);
            let shown = [d.full, d.middle, d.far].map(|s| if s < 0. { 1. + s } else { s });
            assert!((shown.iter().sum::<f32>() - 1.).abs() < 1e-5, "{d:?}");
        }
    }
}
