pub use crate::branch_failure::*;
pub use crate::contact::*;
pub use crate::foliage_contact::*;
pub use crate::inventory::*;
pub use crate::soil_impact::*;
pub use crate::stone_contact::*;
pub use crate::wood_debris::*;
use crate::grove::DistantTree;
use crate::work_ranges::work_each;
use crate::opened::{Opened, Source};
use shaping::Frame;
use crate::scars::Marks;
use std::mem::take;
use std::sync::OnceLock;

pub mod wood { pub use crate::branch_failure::wood::*; }
pub mod botany { pub use crate::leaf_shear::botany::*; }

#[derive(Clone)]
pub(crate) struct Segment { local: TimberAxis, world: TimberAxis, lo: V3, hi: V3, margin: f32 }

/// Whatever holds a forest. The defaults describe bare, rigid ground.
pub trait ForestWorld: DebrisWorld {
    fn forest(&self) -> &Forest;
    fn forest_mut(&mut self) -> &mut Forest;
    /// Some when still() exposes every collision surface. Changing this
    /// version invalidates outstanding solutions. Soil is tracked separately.
    fn parallel_surfaces(&self) -> Option<i32> { None }
    fn housing_revision(&self) -> i32 { 0 }
    /// Soil which yields to a falling trunk.
    fn soil_mut(&mut self) -> Option<&mut Bed> { None }
    // Consequences of a contact. The moving bodies are not in `forest().wood`
    // while these run. Debris and standing trees are.
    fn timber_house(&mut self, _hit: &TimberStrike, _face: i32) {}
    fn timber_contact(&mut self, _hit: &TimberStrike, _rock: bool) {}
    fn branch_break(&mut self, _body: &Downwood, _point: V3) {}
}

/// `Tree::Fracture`
#[derive(Clone, Copy, Default, Debug)]
pub struct TreeCut {
    pub removed: i32,
    pub direction: V3, pub pivot: V3,
    pub moving: u64,
    pub radius: f32,
    pub felled: bool, pub changed: bool,
}
#[derive(Clone, Default)]
pub struct Tree {
    pub base: V3,
    pub height: f32, pub radius: f32,
    /// The rooted portion. A cut changes this actual mesh.
    pub shape: Mesh,
    pub cut: TreeCut,
    pub leaves: FoliageContact,
    pub stir: f32,
    /// As for a fallen piece.
    pub marks: OnceLock<Marks>,
}
impl Tree {
    #[inline] pub fn falling(&self) -> bool { self.cut.moving != 0 }
    #[inline] pub fn pivot(&self) -> V3 { self.cut.pivot }
}

#[derive(Clone)]
pub struct Downwood {
    pub id: u64,
    pub shape: Mesh,
    pub pose: Frame,
    pub grams: i32,
    /// The stump that still holds this trunk, or -1.
    pub hinge: i32,
    pub motion: RigidMotion,
    pub bridge: wood::Bridge,
    pub leaves: FoliageContact,
    pub resting: bool,
    pub stir: f32,
    /// A handled section still owns its exact immutable record. No repeated
    /// recentering or rebuilding the grain when it is picked up and set down.
    pub record: Option<ArtifactRef>,
    /// What to add to a place in the shape to find it in the tree it grew on.
    pub home: V3,
    /// Worked out when it is first drawn. Whatever changes the wood clears it.
    pub marks: OnceLock<Marks>,
}
impl Default for Downwood {
    fn default() -> Self {
        Downwood { id: 0, shape: Mesh::default(), pose: Frame::default(), grams: 0, hinge: -1, motion: Default::default(),
            bridge: Default::default(), leaves: Default::default(), resting: false, stir: 0., record: None, home: V3::ZERO, marks: OnceLock::new() }
    }
}
impl Downwood {
    /// Wood cut from a tree still has the coordinates of the map. Far from
    /// the middle they are too coarse for a body that turns: rounding alone
    /// would keep it from ever lying still. There it gets an origin of its own.
    fn rehome(&mut self) {
        let p = self.shape.limbs.first().map_or(V3::ZERO, |l| (l.a + l.b) * 0.5);
        // No tree of a small land stands this far out.
        if max(p.x.abs(), p.z.abs()) < 125. { return; }
        let shift = v3(p.x.round(), p.y.round(), p.z.round());
        for v in &mut self.shape.v { (v.x, v.y, v.z) = (v.x - shift.x, v.y - shift.y, v.z - shift.z); }
        for l in &mut self.shape.limbs { (l.a, l.b) = (l.a - shift, l.b - shift); }
        for g in &mut self.shape.grids { g.origin -= shift; }
        // Grain and scars are kept along the limb, and move with it.
        self.pose.origin = self.pose.point(shift);
        self.home += shift;
        self.marks.take();
    }
    pub fn weigh(shape: &Mesh) -> i32 { (treeparts::milligrams(shape) / 1000) as i32 }
    #[inline] pub fn moving(&self) -> bool { !self.resting || self.hinge >= 0 }
    pub fn point(&self, limb: i32, material: V3) -> V3 { self.motion.branches.frame(&self.pose, limb).point(material) }
    pub fn velocity_at(&self, limb: i32, material: V3) -> V3 {
        if self.resting { V3::ZERO } else { self.motion.branch_velocity(&self.pose, limb, self.point(limb, material)) }
    }
    pub fn local(&self, p: V3) -> V3 { shaping::inverse_point(&self.pose, p) }
    /// Height of the lowest bark above its support. A `tipping` trunk ignores its own stump.
    pub fn clearance<W: TimberWorld + ?Sized>(&self, w: &W, frame: &Frame, tipping: bool) -> f32 {
        if self.motion.fitted() && !tipping { return self.motion.clearance(w, frame); }
        let mut gap = f32::INFINITY;
        for l in self.shape.limbs.iter().filter(|l| l.role != TreeRole::Foliage && l.role != TreeRole::Root) {
            let n = clamp((distance(l.a, l.b) / 0.28) as i32, 1, 44);
            for i in (tipping && l.parent < 0) as i32..=n {
                let t = i as f32 / n as f32;
                let p = frame.point(blend(l.a, l.b, t));
                gap = min(gap, p.y - wood_support(w, p.x, p.z) - 0.91 * blend(l.r0, l.r1, t));
            }
        }
        if gap.is_finite() { gap } else { 0. }
    }
    /// Draw the scars where the wood is now.
    pub fn wounds(&self, now: u64, g: &mut Mesh) {
        if self.shape.scars.is_empty() { return; }
        let frame = |limb: i32| self.motion.branches.frame(&self.pose, limb);
        let marks = self.marks.get_or_init(|| Marks::of(&self.shape));
        let (place, turn) = (|l, p| frame(l).point(p), |l, n| frame(l).direction(n));
        if marks.fresh(&self.shape) { marks.draw(&self.shape, now, g, place, turn); }
        else { crate::scars::dress(&self.shape, now, g, place, turn); }
    }
    pub fn submit(&self, g: &mut Mesh) { self.leaves.submit(g, &self.shape, &self.pose, Some(&self.motion.branches)); }
    /// Sleeping snapshots store geometry and kinematics, not the inertial
    /// cache. Restore that cache without changing the archived motion.
    pub fn prime(&mut self) -> bool {
        if self.motion.fitted() { return true; }
        let m = &mut self.motion;
        let (branches, velocity, omega, quiet, rest, soil) = (take(&mut m.branches), m.velocity, m.omega, m.quiet, m.rest, m.soil);
        let ok = m.fit(&self.shape, self.grams);
        (m.branches, m.velocity, m.omega, m.quiet, m.rest, m.soil) = (branches, velocity, omega, quiet, rest, soil);
        ok
    }
    /// The shape gained limbs where it lies. Fit everything that is measured
    /// from it, as loading a save would, and leave its rest and bends alone.
    pub fn regrown(&mut self) {
        self.marks.take();
        self.grams = Self::weigh(&self.shape);
        if let Some(a) = &mut self.record { std::sync::Arc::make_mut(a).shape = self.shape.clone(); }
        if !self.leaves.points.is_empty() { self.leaves.fit(&self.shape); }
        if !self.motion.branches.bends.is_empty() { self.motion.branches.fit(&self.shape); }
        if self.motion.fitted() {
            self.motion.mass = 0.;
            self.prime();
        }
    }
    pub fn wake(&mut self) -> bool {
        self.resting = false;
        self.stir = 0.;
        if self.marks.get().is_some_and(|m| !m.fresh(&self.shape)) { self.marks.take(); }
        self.grams = Self::weigh(&self.shape);
        self.leaves.fit(&self.shape);
        let prior = take(&mut self.motion.branches);
        if !self.motion.fit(&self.shape, self.grams) { return false; }
        self.motion.branches = prior;
        self.motion.branches.fit(&self.shape)
    }
    /// Hit a body where it lies. All that reaches it within one tick adds up in
    /// its velocity. It stays exactly in place until that beats the hold of
    /// its bed, and the next tick forgets what did not. True if it moves.
    pub fn struck(&mut self, point: V3, impulse: V3, work: f32, incoming: f32) -> bool {
        if !self.resting || !self.prime() { return false; }
        let quiet = self.motion.quiet;
        self.motion.receive_strike(&self.pose, point, impulse, work, incoming);
        let given = (self.motion.velocity, self.motion.omega);
        if !self.motion.let_go(&self.pose) {
            (self.motion.velocity, self.motion.omega, self.motion.quiet) = (given.0, given.1, quiet);
            return false;
        }
        let (velocity, omega) = (self.motion.velocity, self.motion.omega);
        if !self.wake() { self.resting = true; return false; }
        (self.motion.velocity, self.motion.omega) = (velocity, omega);
        true
    }
    /// A piece that just came loose where it lay. It settles anew, but the
    /// blow drives it only with what the hold of its bed leaves over.
    pub fn parted(&mut self, soil: f32, point: V3, impulse: V3, work: f32, incoming: f32) {
        self.motion.soil = soil;
        self.motion.receive_strike(&self.pose, point, impulse, work, incoming);
        if !self.motion.let_go(&self.pose) { (self.motion.velocity, self.motion.omega) = (V3::ZERO, V3::ZERO); }
        self.motion.soil = 0.;
    }
    /// How hard the earth on both sides of the wood holds it, in newtons.
    fn dug_in<W: TimberWorld + ?Sized>(&self, w: &W) -> f32 {
        // Undrained shear strength of firm soil, on both faces of the wedge it pushes up.
        const PASSIVE: f32 = 2. * 8000.;
        let mut area = 0.;
        for (i, l) in self.shape.limbs.iter().enumerate().filter(|(_, l)| Forest::solid_limb(l)) {
            let f = self.motion.branches.frame(&self.pose, i as i32);
            let (a, b) = (f.point(l.a), f.point(l.b));
            let across = cross(b - a, Y);
            // An upright piece is held all round, whichever side is tried.
            let across = if length_squared(across) > 1.0e-8 { unit(across) } else { X };
            let n = clamp((distance(a, b) / 0.28) as i32, 1, 44);
            for k in 0..n {
                let t = (k as f32 + 0.5) / n as f32;
                let (p, r) = (blend(a, b, t), blend(l.r0, l.r1, t));
                let side = across * (r + 0.1);
                let (q, s) = (p - side, p + side);
                let depth = min(w.ground(q.x, q.z), w.ground(s.x, s.z)) - p.y + r;
                area += clamp(depth, 0., 2. * r) * length(b.xz() - a.xz()) / n as f32;
            }
        }
        area * PASSIVE
    }
    /// After a fracture the material points retain their instantaneous
    /// velocity. Refit the inertia around each new mass centre. The rock
    /// impulse was applied by the contact solver and must not be applied twice.
    pub fn inherit(&mut self, origin: V3, translation: V3, rotation: V3) {
        self.record = None;
        self.wake();
        self.motion.velocity = translation + cross(rotation, self.motion.center(&self.pose) - origin);
        self.motion.omega = rotation;
    }
}

/// A run of `standing` which belongs to one tree or one resting body. `stamp`
/// is the last revision that changed any of its vertices.
#[derive(Clone, Copy, Default, Debug)]
pub struct ForestSpan { pub first: i32, pub end: i32, pub tree: i32, pub body: i32, pub foliage: shaping::Extents, pub id: u64, pub stamp: i32 }
#[derive(Clone, Copy, Debug)]
pub struct ForestHit { pub body: i32, pub tree: i32, pub face: i32, pub location: V3, pub plane: treeparts::Cut }
impl Default for ForestHit { fn default() -> Self { ForestHit { body: -1, tree: -1, face: -1, location: V3::ZERO, plane: Default::default() } } }
/// What became of wood that was bent by hand.
pub enum Snap { Held, Cracked, Broken(Option<Box<Downwood>>) }
#[derive(Clone, Copy, Debug)]
pub struct ForestDamage {
    pub p: V3, pub energy: f32,
    pub removed: i32, pub grams: i32, pub failed: i32, pub links: i32,
    pub tree: i32, pub body: i32,
    pub released: bool,
    /// It cut nothing, but it moved a loose piece.
    pub shoved: bool,
}
impl Default for ForestDamage {
    fn default() -> Self { ForestDamage { p: V3::ZERO, energy: 0., removed: 0, grams: 0, failed: 0, links: 0, tree: -1, body: -1, released: false, shoved: false } }
}
#[derive(Clone, Copy, Default, Debug)]
pub struct Landing {
    pub stone_atoms: i32, pub rock_impacts: i32,
    pub branch_breaks: i32, pub branch_bonds: i32,
    pub peak_strain: f32, pub peak_bend: f32,
    pub break_point: V3,
    pub displaced: Units,
    pub peak_stone: f32, pub peak_earth: f32,
    pub point: V3,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Pass { Sweep, Resolve, Skin, Separate, Fit, Ready }
/// Only a standing tree has a fixed material frame throughout an axe
/// swing. Work on an isolated mesh during the backswing and publish
/// nothing until the ordinary swept contact independently agrees.
#[derive(Clone)]
pub struct Windup { pass: Pass, hit: WoodImpact, source: Mesh, work: wood::FractureWork, loose: Downwood, detached: bool }
impl Windup {
    fn matches(&self, q: &WoodImpact) -> bool {
        let h = &self.hit;
        (h.tree, h.face, h.stone, h.energy, h.momentum, h.span, h.thickness) == (q.tree, q.face, q.stone, q.energy, q.momentum, q.span, q.thickness)
            && (h.point, h.motion, h.blade, h.edge, h.normal) == (q.point, q.motion, q.blade, q.edge, q.normal) && h.contacts == q.contacts
    }
    pub fn advance(&mut self) {
        let (m, hit, work) = (&mut self.source, &self.hit, &mut self.work);
        self.pass = match self.pass {
            Pass::Sweep => { work.sweep(m, hit); Pass::Resolve }
            Pass::Resolve => { work.resolve(m, hit, -9.81 * Y, true); Pass::Skin }
            Pass::Skin => { work.skin(m, hit); if work.result.separated { Pass::Separate } else { Pass::Ready } }
            Pass::Separate => {
                self.detached = wood::detach(m, &work.result, &mut self.loose.shape);
                if self.detached { self.loose.rehome(); }
                if self.detached { Pass::Fit } else { Pass::Ready }
            }
            Pass::Fit => { self.loose.wake(); Pass::Ready }
            Pass::Ready => Pass::Ready,
        }
    }
}

#[derive(Clone)]
pub struct Forest {
    pub trees: Vec<Tree>,
    pub wood: Vec<Downwood>,
    pub spans: Vec<ForestSpan>,
    pub standing: Mesh,
    pub index: ContactIndex,
    pub revision: i32, pub active: i32, pub bed_revision: i32,
    pub root_revision: i32, pub root_vertices: i32, pub root_spans: i32,
    pub support_revision: i32, pub house_revision: i32,
    pub cuts: u32,
    pub debris: WoodDebris,
    pub chips: RNG,
    /// Milligrams of wood and of plain stone that became soil.
    pub returned: [i64; 2],
    pub last: ForestDamage,
    pub landing: Landing,
    pub feedback: String,
    pub windup: Option<Box<Windup>>,
    /// The world's clock, for the age of wounds.
    pub now: u64,
    /// Wounds of all wood at rest, drawn over `standing`.
    pub wounds: Mesh,
    /// The end of each tree's and each log's part in `wounds`: tree, body, end.
    pub wounded: Vec<(i32, i32, u32)>,
    islands: crate::islands::Islands,
    /// Standing trees that have a mesh, in the order of `standing`.
    order: Vec<i32>,
    /// Trees come and go one by one, each in a stretch of `standing` of its own.
    pub loose: bool,
}
impl Default for Forest {
    fn default() -> Self {
        Forest { trees: vec![], wood: vec![], spans: vec![], standing: Mesh::default(), index: ContactIndex::default(),
            revision: 0, active: 0, bed_revision: 0, root_revision: 0, root_vertices: 0, root_spans: 0, support_revision: -1, house_revision: -1,
            cuts: 0, debris: WoodDebris::default(), chips: RNG::new(187043), returned: [0; 2], last: Default::default(), landing: Default::default(),
            feedback: String::new(), windup: None, now: 0, wounds: Mesh::default(), wounded: Vec::new(), islands: Default::default(), order: Vec::new(), loose: false }
    }
}

/// What a sweep did to the leaves of one plant.
struct Shorn { broken: bool, seams: Vec<FoliageSeam> }

impl Forest {
    fn next_id(&mut self, origin: u64) -> u64 { Self::cut_id(&mut self.cuts, origin) }
    /// The counter comes from the save and may wrap.
    fn cut_id(cuts: &mut u32, origin: u64) -> u64 {
        let id = specimen_id(origin, cuts.wrapping_add(0x220000));
        *cuts = cuts.wrapping_add(1);
        id
    }
    pub fn prepare(&mut self, contact: &WoodImpact) {
        let tree = self.trees.get(contact.tree as usize).filter(|t| contact.surface == Impact::Tree && contact.valid() && !t.falling());
        let Some(tree) = tree else { self.windup = None; return };
        let hit = contact.local(&Frame::default());
        if !self.windup.as_ref().is_some_and(|w| w.matches(&hit)) {
            self.windup = Some(Box::new(Windup { pass: Pass::Sweep, hit, source: tree.shape.clone(), work: Default::default(), loose: Default::default(), detached: false }));
        }
        self.windup.as_mut().unwrap().advance();
    }
    /// Refresh the contact mesh of everything at rest. `roots` includes the trees.
    pub fn rebuild(&mut self, roots: bool) { self.rebuild_from(roots,0,None); }
    /// `rebuild` after a change to no other trees than these.
    pub(crate) fn rebuild_trees(&mut self, changed: &[std::ops::Range<usize>]) { self.rebuild_from(true, 0, Some(changed)); }
    // Only tick_wood can certify a stable prefix. Edits, archive loads and
    // reordering through the public rebuild API always invalidate every body.
    fn rebuild_from(&mut self, roots: bool, mut first_body:usize, changed: Option<&[std::ops::Range<usize>]>) {
        let roots = roots || self.root_revision == 0 || self.root_spans as usize != self.trees.len();
        let (standing, spans) = (&mut self.standing, &mut self.spans);
        let revision = self.revision + 1;
        // The resting bodies before this change. Most of them stay as they are.
        // Where the first changed vertex is. The index stays valid before it.
        let mut same_until = 0;
        let rooted = spans.partition_point(|s| s.tree >= 0);
        let tail = if self.loose { self.root_vertices as usize } else { spans.get(rooted).map_or(standing.v.len(), |s| s.first as usize) };
        let same = |a: &[Vertex], b: &[Vertex]| vertex_bytes(a) == vertex_bytes(b);
        let extent = |v: &[Vertex]| {
            let mut foliage = shaping::Extents::default();
            for v in v.iter().filter(|v| v.attrs & 255 == LEAF) { foliage.add(v.pos()); }
            foliage
        };
        let old: (Vec<ForestSpan>, Vec<Vertex>, usize);
        if roots {
            first_body = 0;
            self.windup = None;
            old = (spans.split_off(rooted), standing.v.split_off(tail), tail);
            // One strike changes one tree. Only what follows it has to move.
            let kept: Vec<bool> = {
                let mut kept = vec![false; self.trees.len()];
                let (trees, spans, v) = (&self.trees, &*spans, &standing.v);
                if let Some(changed) = changed {
                    let old = spans.len().min(kept.len());
                    kept[..old].fill(true);
                    for r in changed { kept[r.clone()].fill(false); }
                } else {
                    work_each(&mut kept, |i, kept| *kept = spans.get(i).is_some_and(|s| s.id == trees[i].shape.tree_id && same(&v[s.first as usize..s.end as usize], &trees[i].shape.v)));
                }
                kept
            };
            if self.loose {
                same_until = Self::place(standing, spans, &mut self.index, &self.trees, &kept, revision, extent);
            } else {
            let steady = kept.iter().position(|k| !k).unwrap_or(kept.len());
            same_until = steady.checked_sub(1).map_or(0, |i| spans[i].end);
            standing.v.truncate(same_until as usize);
            let moved = spans.split_off(steady);
            for (i, t) in self.trees.iter().enumerate().skip(steady) {
                let first = standing.v.len();
                standing.v.extend_from_slice(&t.shape.v);
                let place = ForestSpan { first: first as i32, end: standing.v.len() as i32, ..Default::default() };
                spans.push(match moved.get(i - steady) {
                    Some(s) if kept[i] => ForestSpan { first: place.first, end: place.end, ..*s },
                    _ => ForestSpan { tree: i as i32, body: -1, foliage: extent(&t.shape.v), id: t.shape.tree_id, stamp: revision, ..place },
                });
            }
            }
            self.order.clear();
            self.order.extend((0..spans.len() as i32).filter(|&i| { let s = &spans[i as usize]; s.first < s.end }));
            if self.loose { self.order.sort_unstable_by_key(|&i| spans[i as usize].first); }
            self.root_revision += 1;
            self.root_vertices = standing.v.len() as i32;
            self.root_spans = self.trees.len() as i32;
        } else {
            let keep = spans.partition_point(|s| s.body < first_body as i32);
            let base = spans.get(keep).map_or(standing.v.len(), |s| s.first as usize);
            old = (spans.split_off(keep), standing.v.split_off(base), base);
        }
        let prefix = if roots { same_until } else { standing.v.len() as i32 };
        // Bodies keep their order, so the next one is nearly always next.
        let mut at = 0;
        self.active = self.wood[..first_body].iter().filter(|p|p.moving()).count() as i32;
        for (i, body) in self.wood.iter().enumerate().skip(first_body) {
            if body.moving() { self.active += 1; continue; }
            let first = standing.v.len();
            body.submit(standing);
            let v = &standing.v[first..];
            let place = ForestSpan { first: first as i32, end: standing.v.len() as i32, tree: -1, body: i as i32, id: body.id, ..Default::default() };
            let k = (at..old.0.len()).chain(0..at).find(|&k| old.0[k].id == body.id);
            if let Some(k) = k { at = k + 1; }
            let prior = k.map(|k| &old.0[k]).filter(|s| same(&old.1[s.first as usize - old.2..s.end as usize - old.2], v));
            spans.push(match prior {
                Some(s) => ForestSpan { foliage: s.foliage, stamp: s.stamp, ..place },
                None => ForestSpan { foliage: extent(v), stamp: revision, ..place },
            });
        }
        self.index.build(&self.standing, prefix, false);
        self.revision += 1;
        self.date();
    }
    /// Give every changed tree a stretch of the mesh that fits it, and leave
    /// all others where they are. Returns where the first new vertex at the
    /// end is. Only trees are in the mesh now.
    fn place(standing: &mut Mesh, spans: &mut Vec<ForestSpan>, index: &mut ContactIndex, trees: &[Tree], kept: &[bool], stamp: i32,
        extent: impl Fn(&[Vertex]) -> shaping::Extents) -> i32 {
        // The bodies that lay behind the trees go first.
        index.build(standing, standing.v.len() as i32, false);
        spans.resize(trees.len(), ForestSpan::default());
        let changed: Vec<usize> = (0..trees.len()).filter(|&i| !kept[i]).collect();
        for &i in &changed {
            let s = spans[i];
            if s.first == s.end { continue; }
            index.exchange(standing, s.first, s.end, false);
            standing.v[s.first as usize..s.end as usize].fill(Vertex::default());
            (spans[i].first, spans[i].end) = (0, 0);
        }
        // What lies free between the trees that stay.
        let mut used: Vec<(i32, i32)> = spans.iter().filter(|s| s.first < s.end).map(|s| (s.first, s.end)).collect();
        used.sort_unstable();
        let mut free = Vec::new();
        let mut at = 0;
        for (first, end) in used {
            if first > at { free.push((at, first)); }
            at = end;
        }
        standing.v.truncate(at as usize);
        let mut late = Vec::new();
        for &i in &changed {
            let v = &trees[i].shape.v;
            let n = v.len() as i32;
            spans[i] = ForestSpan { tree: i as i32, body: -1, foliage: extent(v), id: trees[i].shape.tree_id, stamp, ..Default::default() };
            if n == 0 { continue; }
            let Some(gap) = free.iter_mut().find(|g| g.1 - g.0 >= n) else { late.push(i); continue };
            let first = gap.0;
            gap.0 += n;
            standing.v[first as usize..(first + n) as usize].copy_from_slice(v);
            index.exchange(standing, first, first + n, true);
            (spans[i].first, spans[i].end) = (first, first + n);
        }
        let end = standing.v.len() as i32;
        for i in late {
            spans[i].first = standing.v.len() as i32;
            standing.v.extend_from_slice(&trees[i].shape.v);
            spans[i].end = standing.v.len() as i32;
        }
        end
    }
    /// Date new wounds and draw all of them again.
    pub fn date(&mut self) {
        let now = self.now;
        for t in &mut self.trees { crate::scars::settle(&mut t.shape, now, true); }
        for p in &mut self.wood {
            crate::scars::settle(&mut p.shape, now, false);
            if p.marks.get().is_some_and(|m| !m.fresh(&p.shape)) { p.marks.take(); }
        }
        self.wounds.v.clear();
        self.wounded.clear();
        for (i, t) in (0..).zip(&mut self.trees) {
            if !t.shape.scars.is_empty() {
                if t.marks.get().is_some_and(|m| !m.fresh(&t.shape)) { t.marks.take(); }
                t.marks.get_or_init(|| Marks::of(&t.shape)).draw(&t.shape, now, &mut self.wounds, |_, p| p, |_, n| n);
            }
            self.wounded.push((i, -1, self.wounds.v.len() as u32));
        }
        for (i, p) in (0..).zip(&self.wood).filter(|(_, p)| !p.moving()) {
            p.wounds(now, &mut self.wounds);
            self.wounded.push((-1, i, self.wounds.v.len() as u32));
        }
    }
    /// All wood at rest, as the renderer sees it. In the order of `spans`.
    pub fn distant(&self) -> Vec<DistantTree<'_>> {
        self.spans.iter().map(|s| {
            let shape = if s.tree >= 0 { &self.trees[s.tree as usize].shape } else { &self.wood[s.body as usize].shape };
            DistantTree { id: s.id, stamp: s.stamp, limbs: &shape.limbs, skin: &self.standing.v[s.first as usize..s.end as usize] }
        }).collect()
    }
    /// The owner of a face of `standing`.
    pub fn span_of(&self, face: i32) -> Option<&ForestSpan> {
        if face >= self.root_vertices {
            let bodies = self.spans.get(self.root_spans as usize..)?;
            return bodies.get(bodies.partition_point(|r| r.end <= face));
        }
        let i = self.order.partition_point(|&i| self.spans[i as usize].end <= face);
        self.order.get(i).map(|&i| &self.spans[i as usize]).filter(|s| s.first <= face)
    }
    pub fn sight(&self, eye: Eye) -> ForestHit {
        let (mut location, mut face) = (V3::ZERO, -1);
        if !self.index.trace_face(&self.standing, eye.p, eye.p + eye.forward() * 2.93, &mut location, &mut face) { return ForestHit::default(); }
        let Some(r) = self.span_of(face) else { return ForestHit::default() };
        let mut hit = ForestHit { tree: r.tree, body: r.body, face: face - r.first, location, ..Default::default() };
        if let Some(b) = self.wood.get(r.body as usize) {
            let frame = b.motion.branches.frame(&b.pose, wood::selected_limb(&b.shape, hit.face));
            hit.plane = treeparts::locate(&b.shape, shaping::inverse_point(&frame, location), hit.face);
        }
        hit
    }
    pub fn target(&self, eye: Eye) -> i32 { self.target_of(eye, &self.sight(eye)) }
    /// `target` for a known sight. The tree which can be felled from here, or -1.
    pub fn target_of(&self, eye: Eye, hit: &ForestHit) -> i32 {
        match self.trees.get(hit.tree as usize) {
            Some(t) if !t.falling() && !t.cut.felled && distance_squared(t.base.xz(), eye.p.xz()) <= sq(2.8) => hit.tree,
            _ => -1,
        }
    }
    /// Does any resting timber lie in an area, given its test for a disc?
    pub fn intersects(&self, touches: impl Fn(V2, f32) -> bool) -> bool {
        self.wood.iter().filter(|p| p.resting).any(|p| p.shape.limbs.iter().filter(|l| l.role != TreeRole::Foliage).any(|l| {
            let n = max(1, (distance(l.a, l.b) / 0.23) as i32);
            (0..=n).any(|i| {
                let s = i as f32 / n as f32;
                touches(p.pose.point(blend(l.a, l.b, s)).xz(), blend(l.r0, l.r1, s))
            })
        }))
    }
    pub fn constrain(&self, mut at: V2, height: f32) -> V2 {
        for body in self.wood.iter().filter(|b| b.resting) {
            for limb in body.shape.limbs.iter().filter(|l| l.role != TreeRole::Foliage && l.r0 >= 0.038) {
                let (a, b) = (body.pose.point(limb.a), body.pose.point(limb.b));
                let side = b.xz() - a.xz();
                let s = saturate(dot(side, at - a.xz()) / max(0.00001, length_squared(side)));
                let (p, r) = (blend(a, b, s), blend(limb.r0, limb.r1, s));
                if p.y + r < height + 0.32 || p.y - r > height + 1.61 { continue; }
                let d = at - p.xz();
                let d2 = length_squared(d);
                if d2 < sq(0.194 + r) && d2 > 1.0e-8 { at = p.xz() + normalize(d) * (0.194 + r); }
            }
        }
        at
    }
    /// Launch the chips of a cut, moving them out of the result.
    pub fn eject(debris: &mut WoodDebris, chips: &mut RNG, result: &mut wood::Result, impact: &WoodImpact, pose: &Frame, origin: u64, uid: u32) {
        let mut remaining = result.grams * 1000;
        if remaining == 0 || result.fragments.is_empty() { return; }
        let sizes: Vec<f32> = result.fragments.iter().map(kerf::volume).collect();
        let mut volume: f64 = sizes.iter().map(|&v| v as f64).sum();
        // Give each atom cluster its own share of the impact energy.
        // Avoid allocating energy per fragment (which would multiply it).
        let budget = result.energy * if impact.stone { 0.035 } else { 0.021 };
        let limit = (2. * budget / max(0.001, result.grams as f32 * 0.001)).sqrt();
        let normal = if length_squared(impact.normal) > 0.5 { impact.normal } else { -unit(impact.motion) };
        for (i, (shape, atoms)) in take(&mut result.fragments).into_iter().zip(take(&mut result.addresses)).enumerate() {
            let follow = (sizes.len() - i - 1) as i32;
            let share = (sizes[i] as f64 * remaining as f64 / volume.max(1.0e-14)).round() as i32;
            let milligrams = if follow == 0 { remaining } else { clamp(share, 1, remaining - follow) };
            remaining -= milligrams;
            volume -= sizes[i] as f64;
            let center = pose.point(kerf::center(&shape));
            let size = max(0.00000001, sizes[i]).cbrt();
            // The exit direction follows the actual surface normal and
            // the side of the wedge that released this portion. Thin
            // slivers carry more speed per gram than large knots.
            let outward = center - impact.point;
            let transverse = outward - normal * dot(outward, normal);
            let scatter = radial(chips.f() * TAU) + Y * chips.range(-0.84, 0.84);
            let out = unit(transverse + scatter * 0.014);
            let release = if impact.stone { unit(normal * 0.78 + out * 0.81) }
                else { unit(normal * 0.94 + out * 0.73 + Y * chips.range(0.04, 0.62)) };
            let speed = min(5.4, limit) * chips.range(0.37, 0.92) * clamp(0.022 / size, 0.36, 1.);
            debris.launch(WoodChip { shape, atoms, milligrams, origin, uid, pose: *pose, crushed: impact.stone, velocity: release * speed,
                omega: unit(cross(normal, scatter) + out * 0.27) * min(69., 0.41 * speed / size), ..Default::default() });
        }
    }
    /// Cut with a tool. False if nothing came loose.
    pub fn impact(&mut self, contact: &WoodImpact) -> bool {
        self.last = ForestDamage { tree: contact.tree, body: contact.body, ..Default::default() };
        if !contact.valid() { return false; }
        let rooted = contact.tree >= 0;
        // Exactly one of these is the struck piece.
        let mut tree = if rooted { self.trees.get_mut(contact.tree as usize) } else { None };
        let mut body = if rooted { None } else { self.wood.get_mut(contact.body as usize) };
        let (source, motion, body_pose) = match (&mut tree, &mut body) {
            (Some(t), _) if !t.falling() => (&mut t.shape, None, Frame::default()),
            (_, Some(b)) if b.resting => (&mut b.shape, Some(&b.motion), b.pose),
            _ => return false,
        };
        let selected = wood::selected_limb(source, contact.face);
        let Some(&TreeLimb { uid, role, .. }) = source.limbs.get(selected as usize) else { return false };
        let pose = motion.map_or(body_pose, |m| m.branches.frame(&body_pose, selected));
        let hit = contact.local(&pose);
        let gravity = v3(pose.x.y, pose.y.y, pose.z.y) * -9.81;
        let mut prepared = self.windup.take_if(|w| rooted && w.pass == Pass::Ready && w.matches(&hit));
        let mut result = match &mut prepared {
            Some(w) => { *source = take(&mut w.source); take(&mut w.work.result) }
            None => wood::fracture(source, &hit, gravity, rooted),
        };
        if result.limb < 0 || (!result.separated && result.failed==0 && result.removed.is_empty()) {
            // It cut nothing, but it can still knock a loose piece away.
            let moved = body.is_some_and(|b| b.struck(contact.point, unit(contact.motion) * contact.momentum, contact.energy * 0.25, length(contact.motion)));
            if moved { self.last.shoved = true; self.rebuild(false); }
            return false;
        }
        let origin = source.tree_id;
        self.last.p = contact.point;
        self.last.energy = result.energy;
        self.last.removed = result.removed.len() as i32;
        self.last.grams = result.grams;
        self.last.failed = result.failed;
        self.last.links = result.hinge.fibres.len() as i32;
        Self::eject(&mut self.debris, &mut self.chips, &mut result, contact, &pose, origin, uid);
        self.feedback = if result.grams==0 {"Fibres tearing".into()}else{format!("Cut   {} g of wood", result.grams)};
        let aim = unit(contact.motion);
        let impulse = aim * contact.momentum;
        // A light twig leaves the blade no faster than the blade drives it.
        let incoming = length(contact.motion);
        let mut loose = Downwood::default();
        if result.separated {
            self.last.released = match &mut prepared {
                Some(w) => { loose = take(&mut w.loose); w.detached }
                None => { let cut = wood::detach(source, &result, &mut loose.shape); if cut { loose.rehome(); } cut }
            };
        }
        let released = self.last.released;
        let mut shift = V3::ZERO;
        if released {
            shift = loose.pose.origin;
            loose.pose = Frame { origin: pose.point(shift), ..pose };
            loose.id = Self::cut_id(&mut self.cuts, origin);
        }
        if let Some(b) = &body { loose.home = b.home; }
        // Each surviving shoot carries its prior bend and velocity
        // onto the separated limb, matched by source and shoot uid.
        if let Some(b) = &mut body {
            b.record = None;
            b.grams = Downwood::weigh(&b.shape);
            if released { (loose.leaves, loose.motion.branches) = (b.leaves.clone(), b.motion.branches.clone()); }
            if !b.leaves.points.is_empty() { b.leaves.fit(&b.shape); }
        }
        if let Some(t) = &mut tree {
            t.cut.changed = true;
            t.cut.removed += self.last.removed;
            t.cut.direction = aim;
            if released && t.stir > 0. {
                loose.leaves = t.leaves.clone();
                t.leaves.fit(&t.shape);
                if t.leaves.points.is_empty() { t.stir = 0.; }
            }
        }
        if released {
            if prepared.is_none() { loose.wake(); } else if !loose.leaves.points.is_empty() { loose.leaves.fit(&loose.shape); }
            let (push, work) = (impulse * 0.45, contact.energy * 0.09);
            if let Some(b) = &body {
                let share = loose.grams as f32 / (loose.grams + b.grams).max(1) as f32;
                loose.parted(b.motion.soil * share, contact.point, push, work, incoming);
            } else { loose.motion.receive_strike(&loose.pose, contact.point, push, work, incoming); }
        }
        // Even when fibres survive, a loose piece can roll or recoil.
        if let Some(b) = &mut body {
            if released {
                b.id = Self::cut_id(&mut self.cuts, origin);
                let soil = b.motion.soil * b.grams as f32 / (loose.grams + b.grams).max(1) as f32;
                // The two halves no longer carry each other.
                b.wake();
                b.parted(soil, contact.point, impulse * 0.16, contact.energy * 0.04, incoming);
            } else {
                b.regrown();
                b.struck(contact.point, impulse * 0.37, contact.energy * 0.07, incoming);
            }
        }
        if released {
            self.feedback = if !rooted { "Timber separated" } else { "Branch detached" }.into();
            if let Some(t) = tree.filter(|t| role == TreeRole::Trunk && !t.cut.felled) {
                let s = &result.hinge;
                (t.cut.pivot, t.cut.radius, t.cut.moving) = (s.p, s.radius, loose.id);
                loose.hinge = contact.tree;
                if let Some(g) = t.shape.grids.iter().find(|g| g.uid == uid).filter(|_| !s.fibres.is_empty()) {
                    loose.bridge.setup(s, g, shift, &loose.pose, &loose.motion, impulse);
                }
                self.feedback = "Wood tearing   Stand clear".into();
            }
            self.wood.push(loose);
        }
        self.rebuild(rooted);
        true
    }
    /// Bend one limb of a standing tree or a resting timber with two hands. A
    /// piece broken off a tree is returned, since the hands are holding it.
    pub fn snap(&mut self, tree: Option<usize>, body: Option<usize>, grip: &wood::bending::Grip) -> Snap {
        let result = if let Some(i) = tree {
            let t = &mut self.trees[i];
            let role = t.shape.limbs[grip.limb as usize].role;
            let broken = wood::bending::wrench(&mut t.shape, grip);
            if broken.cut.failed == 0 { return Snap::Held; }
            t.cut.changed = true;
            if broken.cut.separated {
                let mut loose = Downwood::default();
                if wood::detach(&mut t.shape, &broken.cut, &mut loose.shape) {
                    loose.id = Self::cut_id(&mut self.cuts, t.shape.tree_id);
                    loose.rehome();
                    loose.grams = Downwood::weigh(&loose.shape);
                    if !t.leaves.points.is_empty() { t.leaves.fit(&t.shape); }
                    if t.leaves.points.is_empty() { t.stir = 0.; }
                    if role == TreeRole::Trunk { (t.cut.felled, t.cut.pivot, t.cut.radius) = (true, broken.cut.hinge.p, broken.cut.hinge.radius); }
                    crate::scars::settle(&mut loose.shape, self.now, false);
                    Snap::Broken(Some(Box::new(loose)))
                } else { broken.rollback(&mut t.shape); return Snap::Held; }
            } else { Snap::Cracked }
        } else {
            let Some(i) = body else { return Snap::Held };
            let mut p = std::mem::take(&mut self.wood[i]);
            let broken = wood::bending::wrench(&mut p.shape, grip);
            let mut freed = vec![];
            let result = if broken.cut.failed == 0 { Snap::Held } else {
                if !broken.cut.separated {
                    // A cracked piece is still the same object.
                    if let Some(r) = &mut p.record { std::sync::Arc::make_mut(r).shape = p.shape.clone(); }
                    Snap::Cracked
                }
                else if p.wake() && self.divide(&mut p, &broken.cut, &mut freed) { p.record = None; p.id = Self::cut_id(&mut self.cuts, p.shape.tree_id); Snap::Broken(None) }
                else { broken.rollback(&mut p.shape); Snap::Held }
            };
            self.wood[i] = p;
            self.wood.extend(freed);
            result
        };
        self.rebuild(true);
        result
    }
    /// `attachment` receives the pose of the record in the hand.
    pub fn pick(&mut self, body: i32, inv: &mut Inventory, attachment: Option<&mut Frame>) -> bool {
        let Some(p) = self.wood.get_mut(body as usize).filter(|p| p.resting) else { return false };
        let handled = p.record.is_some();
        let mut hold = p.pose;
        if !handled {
            let Some(record) = treeparts::to_artifact(&p.shape, p.id) else { self.feedback = "Leave the branch here".into(); return false };
            if record.grams != p.grams { self.feedback = "Invalid timber weight".into(); return false; }
            let f = treeparts::frame(&p.shape);
            hold = Frame { origin: p.pose.point(f.center), x: p.pose.direction(f.x), y: p.pose.direction(f.y), z: p.pose.direction(f.z) };
            p.record = Some(record);
        }
        if let Some(attachment) = attachment { *attachment = hold; }
        let object = p.record.clone().unwrap();
        let haul = crate::handcraft::wood(&object) && (object.length > 2.2 || object.grams > 7000);
        if !(if haul { inv.haul(object) } else { inv.put(object) }) {
            if !handled { p.record = None; }
            self.feedback = if haul { "Release the timber first" } else { "Make room for this wood" }.into();
            return false;
        }
        self.feedback = if haul { "Dragging timber   X to release" } else { "Picked up wood" }.into();
        self.wood.remove(body as usize);
        self.rebuild(false);
        true
    }
    /// A split liberates the moving material frame on the far side of the
    /// failed section. Transfer its bend velocity and the surviving shoots.
    /// The old body already received the contact impulse. Preserve total
    /// linear and angular momentum across the split without a second blow.
    fn divide(&mut self, p: &mut Downwood, result: &wood::Result, freed: &mut Vec<Downwood>) -> bool {
        let limb = result.limb;
        let m = &p.motion;
        let (origin, velocity, omega) = (m.center(&p.pose), m.velocity, m.omega);
        let spin = m.inertia(&p.pose, omega);
        let mut branch = Downwood { pose: m.branches.frame(&p.pose, limb), home: p.home, ..Default::default() };
        let rolling = p.pose.direction(m.branches.axis_rate(limb));
        if !wood::detach(&mut p.shape, result, &mut branch.shape) { return false; }
        branch.id = self.next_id(p.shape.tree_id);
        branch.leaves = p.leaves.clone();
        branch.motion.branches = p.motion.branches.clone();
        branch.inherit(origin, velocity, omega);
        let end = branch.motion.center(&branch.pose);
        branch.motion.velocity += p.pose.direction(p.motion.branches.velocity(limb, p.local(end)));
        branch.motion.omega += rolling;
        p.inherit(origin, velocity, omega);
        let (m, d) = (&mut p.motion, &mut branch.motion);
        // A crushing impact may also have liberated separate chips. Their
        // momentum has its own ejection path.
        if result.grams == 0 && m.fitted() && d.fitted() {
            let base = m.center(&p.pose);
            let total = m.mass + d.mass;
            let center = base + (end - base) * (d.mass / total);
            let (u, v) = (base - center, end - center);
            let remaining = spin + cross(origin - center, velocity * total) - m.inertia(&p.pose, m.omega) - d.inertia(&branch.pose, d.omega)
                - cross(u, m.velocity * m.mass) - cross(v, d.velocity * d.mass);
            let [x, y, z] = [X, Y, Z].map(|axis| m.inertia(&p.pose, axis) + d.inertia(&branch.pose, axis)
                + cross(u, cross(axis, u)) * m.mass + cross(v, cross(axis, v)) * d.mass);
            let determinant = dot(x, cross(y, z));
            if determinant > 0. {
                let correction = v3(dot(cross(y, z), remaining), dot(cross(z, x), remaining), dot(cross(x, y), remaining)) / determinant;
                let drift = velocity - (m.velocity * m.mass + d.velocity * d.mass) / total;
                m.velocity += drift + cross(correction, u);
                d.velocity += drift + cross(correction, v);
                m.omega += correction;
                d.omega += correction;
            }
        }
        freed.push(branch);
        true
    }
    /// Fail the most strained fork. Reports whether wood broke, and where a branch came off.
    fn bend(&mut self, p: &mut Downwood, freed: &mut Vec<Downwood>) -> (bool, Option<V3>) {
        let yielded = wood::bending::solve(&mut p.shape, &mut p.motion.branches, &mut self.landing.peak_strain, &mut self.landing.peak_bend);
        let cut = &yielded.cut;
        if cut.failed == 0 { return (false, None); }
        p.record = None;
        let mut point = None;
        if cut.separated {
            let at = p.point(cut.limb, cut.hinge.p);
            if !self.divide(p, cut, freed) { yielded.rollback(&mut p.shape); return (false, None); }
            self.landing.branch_breaks += 1;
            self.landing.break_point = at;
            point = Some(at);
        }
        self.landing.branch_bonds += cut.failed;
        (true, point)
    }
    fn strike_stone(&mut self, p: &mut Downwood, stone: &TimberStrike, freed: &mut Vec<Downwood>) -> bool {
        let Some(&l) = p.shape.limbs.get(stone.limb as usize).filter(|_| stone.joules > 0.) else { return false };
        self.landing.rock_impacts += 1;
        if stone.joules > self.landing.peak_stone { self.landing.peak_stone = stone.joules; self.landing.point = stone.point; }
        // Work at the contact includes rebound, vibration, flexion of the
        // whole crown and friction. Only the crushing part opens the bark.
        let available = stone.joules * 0.087;
        if available < 0.025 || l.role == TreeRole::Foliage { return false; }
        let origin = p.shape.tree_id;
        let contact = WoodImpact { stone: true, point: stone.point, normal: stone.normal, face: l.first as i32, energy: available,
            momentum: stone.impulse, motion: stone.normal, ..Default::default() };
        let fibre = p.motion.branches.frame(&p.pose, stone.limb);
        let hit = WoodImpact { point: stone.local, contacts: vec![stone.local], ..contact.local(&fibre) };
        let force = -v3(fibre.x.y, fibre.y.y, fibre.z.y) * 9.81;
        let mut result = wood::fracture(&mut p.shape, &hit, force, false);
        if result.removed.is_empty() && !result.separated { return false; }
        self.landing.stone_atoms += result.removed.len() as i32;
        let (com, velocity, omega) = (p.motion.center(&p.pose), p.motion.velocity, p.motion.omega);
        Self::eject(&mut self.debris, &mut self.chips, &mut result, &contact, &fibre, origin, l.uid);
        if !(result.separated && self.divide(p, &result, freed)) { p.inherit(com, velocity, omega); }
        true
    }
    /// One leaf can leave its parent only once. Material indices and the
    /// current bend are transferred before rebasing the remaining limbs.
    pub fn take_leaf(m: &mut Mesh, leaves: &FoliageContact, k: i32, pose: &Frame) -> Option<WoodChip> {
        let l = *m.limbs.get(k as usize).filter(|l| k > 0 && l.role == TreeRole::Foliage && l.milligrams() > 0)?;
        let mut shape = leaves.portion(m, k);
        if shape.v.is_empty() { return None; }
        for v in &mut shape.v { if !v.grained() { v.attrs &= !0xff00; } }
        let mut leaf = WoodChip { shape, pose: *pose, foliage: true, origin: m.tree_id, uid: l.uid, milligrams: l.milligrams() as i32, ..Default::default() };
        let veined = m.v[l.first as usize].albedo >> 24 != 0;
        botany::LeafShear::identify(&mut leaf, 0, if veined { botany::LeafShear::end(&l) } else { l.count as i32 / 3 });
        m.v.drain(l.first as usize..(l.first + l.count) as usize);
        m.limbs.remove(k as usize);
        for next in &mut m.limbs[k as usize..] {
            next.first -= l.count;
            if next.parent > k { next.parent -= 1; }
        }
        Some(leaf)
    }
    /// Bend and cut the leaves of one plant. `motion` is set for a moving body.
    #[allow(clippy::too_many_arguments)]
    fn shear(m: &mut Mesh, leaves: &mut FoliageContact, pose: &Frame, branches: &BranchStrain, motion: Option<&RigidMotion>,
             sweep: &mut PlantSweep, clock: f32, mut hard: Option<&mut WoodImpact>, debris: &mut WoodDebris) -> Option<Shorn> {
        let mut hits = leaves.probe(m, pose, branches, sweep, clock);
        if hits.is_empty() { return None; }
        leaves.open(m, pose, branches, clock);
        for h in &mut hits {
            if let Some(motion) = motion { h.hit.velocity -= motion.branch_velocity(pose, h.limb, h.hit.point); }
            leaves.respond(m, sweep, h);
        }
        let mut shorn = Shorn { broken: hits.iter().any(|h| h.tear), seams: vec![] };
        for h in hits.iter().rev().filter(|h| h.tear) {
            let end = { let l = &m.limbs[h.limb as usize]; (l.first + l.count) as i32 };
            let old = m.v.len() as i32;
            let cut = if sweep.sharp { botany::LeafShear::divide(m, h.limb, leaves, h) } else { None };
            let leaf = match cut {
                Some((leaf, seam)) => { shorn.seams.push(seam); Some(leaf) }
                None => Self::take_leaf(m, leaves, h.limb, &h.pose),
            };
            let Some(mut leaf) = leaf else { continue };
            // Solid contacts were resolved against the geometry before the soft
            // sweep. Keep their face references aligned with the surviving wood.
            if let Some(hard) = hard.as_mut().filter(|hard| hard.face >= end) { hard.face += m.v.len() as i32 - old; }
            (leaf.velocity, leaf.omega) = (h.flight, h.spin);
            if let Some(motion) = motion {
                leaf.velocity += motion.branch_velocity(pose, h.limb, h.hit.point);
                leaf.omega += motion.omega;
            }
            debris.launch(leaf);
        }
        Some(shorn)
    }
    /// Sweep the foliage. `hard` is the solid contact of the same stroke.
    pub fn brush(&mut self, sweep: &mut PlantSweep, clock: f32, mut hard: Option<&mut WoodImpact>) {
        if sweep.path.is_empty() { return; }
        const STIR: f32 = 0.88;
        let (mut changed, mut roots) = (false, false);
        for s in &self.spans {
            if !sweep.near(s.foliage.lo - 0.22, s.foliage.hi + 0.22) { continue; }
            let same = hard.as_deref_mut().filter(|h| h.valid() && h.surface == Impact::Tree && h.tree == s.tree && h.body == s.body);
            if s.tree >= 0 {
                let t = &mut self.trees[s.tree as usize];
                let Some(shorn) = Self::shear(&mut t.shape, &mut t.leaves, &Frame::default(), &BranchStrain::default(), None, sweep, clock, same, &mut self.debris) else { continue };
                t.stir = STIR;
                if !shorn.broken { continue; }
                t.cut.changed = true;
                (roots, changed) = (true, true);
                t.leaves.fit(&t.shape);
                if t.leaves.points.is_empty() { t.stir = 0.; }
                for seam in &shorn.seams { t.leaves.restore(seam); }
            } else {
                let b = &mut self.wood[s.body as usize];
                let Some(shorn) = Self::shear(&mut b.shape, &mut b.leaves, &b.pose, &b.motion.branches, None, sweep, clock, same, &mut self.debris) else { continue };
                if shorn.broken {
                    let (quiet, soil) = (b.motion.quiet, b.motion.soil);
                    b.record = None;
                    b.wake();
                    (b.motion.quiet, b.motion.soil) = (quiet, soil);
                    b.resting = true;
                    changed = true;
                }
                b.stir = if b.leaves.points.is_empty() { 0. } else { STIR };
                for seam in &shorn.seams { b.leaves.restore(seam); }
            }
        }
        if self.active > 0 {
            for b in self.wood.iter_mut().filter(|b| b.moving() && !b.leaves.points.is_empty()) {
                let Some(shorn) = Self::shear(&mut b.shape, &mut b.leaves, &b.pose, &b.motion.branches, Some(&b.motion), sweep, clock, None, &mut self.debris) else { continue };
                if !shorn.broken { continue; }
                b.inherit(b.motion.center(&b.pose), b.motion.velocity, b.motion.omega);
                for seam in &shorn.seams { b.leaves.restore(seam); }
            }
        }
        if changed { self.rebuild(roots); }
    }
    pub fn stirring(&self, s: &ForestSpan) -> bool {
        (if s.tree >= 0 { self.trees[s.tree as usize].stir } else { self.wood[s.body as usize].stir }) > 0.
    }
    pub fn release_leaves(debris: &mut WoodDebris, p: &mut Downwood) -> bool {
        let k = p.leaves.torn;
        if k <= 0 { return false; }
        let motion = &p.motion;
        let Some(mut spray) = Self::take_leaf(&mut p.shape, &p.leaves, k, &motion.branches.frame(&p.pose, k)) else { return false };
        let center = spray.pose.point(shaping::bounds(&spray.shape).mid());
        spray.velocity = motion.branch_velocity(&p.pose, k, center);
        let kick = p.leaves.tear_impulse * (1.0e6 / spray.milligrams as f32);
        let delta = length(kick);
        if delta > 0. { spray.velocity += kick * min(1., length(spray.velocity) / delta); }
        spray.omega = motion.omega + p.pose.direction(motion.branches.axis_rate(k));
        debris.launch(spray);
        p.inherit(motion.center(&p.pose), motion.velocity, motion.omega);
        true
    }
    fn solid_limb(l: &TreeLimb) -> bool {
        l.role != TreeRole::Foliage && l.role != TreeRole::Root && l.r0.max(l.r1) > 0. && distance_squared(l.a, l.b) > 1.0e-11
    }
    /// Union of exactly the deformed segment boxes used by `partners`.
    pub(crate) fn body_bounds(p: &Downwood) -> shaping::Extents {
        let mut bounds = shaping::Extents::default();
        for (i, l) in p.shape.limbs.iter().enumerate().filter(|(_, l)| Self::solid_limb(l)) {
            let f = p.motion.branches.frame(&p.pose, i as i32);
            let (a, b, r) = (f.point(l.a), f.point(l.b), l.r0.max(l.r1));
            bounds.add(vmin(a, b) - r);
            bounds.add(vmax(a, b) + r);
        }
        bounds
    }
    /// A swept bound for each moving segment rejects the distant forest.
    /// The narrow phase follows the actual deformed axes on every substep.
    /// `body` has been taken out of `wood`, which leaves an empty slot.
    fn partners(trees: &[Tree], wood: &mut [Downwood], body: &Downwood, dt: f32, boxes: &[shaping::Extents]) -> Vec<TimberNeighbor> {
        let mut result = vec![];
        Self::candidates(trees, wood, usize::MAX, body, dt, boxes, &mut result);
        result.retain(|n| n.body < 0 || wood[n.body as usize].prime());
        result
    }
    pub(crate) fn candidates(trees: &[Tree], wood: &[Downwood], own: usize, body: &Downwood, dt: f32,
                             boxes: &[shaping::Extents], result: &mut Vec<TimberNeighbor>) -> shaping::Extents {
        let mut moving = Vec::new();
        let bounds = Self::segments(body,dt,&mut moving);
        Self::overlaps(trees,wood,own,body,boxes,result,bounds,&moving,None);
        bounds
    }
    /// A round bar along the longest side, as thick as the other two on average.
    fn core(shape: &Mesh) -> TimberAxis {
        let b = shaping::bounds(shape);
        let s = b.size();
        let (axis, long, r) = if s.x >= s.y && s.x >= s.z { (X, s.x, (s.y + s.z) * 0.25) }
            else if s.y >= s.z { (Y, s.y, (s.x + s.z) * 0.25) } else { (Z, s.z, (s.x + s.y) * 0.25) };
        let half = axis * max(0.0005, long * 0.5 - r);
        TimberAxis { a: b.mid() - half, b: b.mid() + half, start: r, end: r, limb: -1 }
    }
    /// Move a loose thing that is not part of the forest among its timber, and
    /// wake whatever it shifts. `boxes` are the bounds of the timber. The caller
    /// rebuilds the forest if any is `woken`. Returns whether it came to rest.
    pub fn step_among<W: ForestWorld + ?Sized>(w: &mut W, p: &mut Downwood, dt: f32, boxes: &[shaping::Extents], woken: &mut bool) -> bool {
        let mut wood = take(&mut w.forest_mut().wood);
        let neighbors = Self::partners(&w.forest().trees, &mut wood, p, dt, boxes);
        let settled = p.motion.step(w, &mut p.pose, dt, None, None, &neighbors, &mut wood[..]);
        for b in wood.iter_mut().filter(|b| b.resting && b.motion.disturbed) {
            b.resting = false;
            b.motion.wake();
            b.motion.branches.fit(&b.shape);
            b.leaves.fit(&b.shape);
            *woken = true;
        }
        w.forest_mut().wood = wood;
        settled
    }
    pub(crate) fn segments(body:&Downwood, dt:f32, moving:&mut Vec<Segment>) -> shaping::Extents {
        moving.clear();
        let mut bounds = shaping::Extents::default();
        let rod = |l: &TreeLimb, limb: usize| TimberAxis { a: l.a, b: l.b, start: l.r0, end: l.r1, limb: limb as i32 };
        let motion = &body.motion;
        let center = motion.center(&body.pose);
        let (speed, turn) = (length(motion.velocity), length(motion.omega));
        moving.extend(body.shape.limbs.iter().enumerate().filter(|(_, l)| Self::solid_limb(l)).map(|(i, l)| {
            let local = rod(l, i);
            let world = local.world(&motion.branches.frame(&body.pose, i as i32));
            let speed = speed + turn * distance(world.a, center).max(distance(world.b, center));
            let margin = l.r0.max(l.r1) + 0.004 + dt * (speed + 10. * dt);
            let (lo, hi) = (vmin(world.a, world.b) - margin, vmax(world.a, world.b) + margin);
            bounds.add(lo);
            bounds.add(hi);
            Segment { local, world, lo, hi, margin }
        }));
        // A stone or a basket has no limbs. Its long core meets timber for it.
        if body.shape.limbs.is_empty() && motion.fitted() {
            let local = Self::core(&body.shape);
            let world = local.world(&body.pose);
            let speed = speed + turn * distance(world.a, center).max(distance(world.b, center));
            let margin = local.start + 0.004 + dt * (speed + 10. * dt);
            let (lo, hi) = (vmin(world.a, world.b) - margin, vmax(world.a, world.b) + margin);
            bounds.add(lo);
            bounds.add(hi);
            moving.push(Segment { local, world, lo, hi, margin });
        }
        bounds
    }
    pub(crate) fn overlaps(trees:&[Tree], wood:&[Downwood], own:usize, body:&Downwood,
        boxes:&[shaping::Extents], result:&mut Vec<TimberNeighbor>, bounds:shaping::Extents,
        moving:&[Segment], mask:Option<&[u32]>) {
        let _pairs = crate::profile::Phase::Pairs.begin();
        if moving.is_empty() { return; }
        let rod = |l: &TreeLimb, limb: usize| TimberAxis { a: l.a, b: l.b, start: l.r0, end: l.r1, limb: limb as i32 };
        let mut meet = |shape: &Mesh, home: V3, frame: &dyn Fn(i32) -> Frame, trunks: bool, pose: Frame, resting: bool, index: i32| {
            let common = shape.tree_id != 0 && shape.tree_id == body.shape.tree_id;
            let home = home - body.home;
            for (j, l) in shape.limbs.iter().enumerate() {
                if !Self::solid_limb(l) || (trunks && l.role != TreeRole::Trunk) { continue; }
                let axis = rod(l, j).world(&frame(j as i32));
                let r = l.r0.max(l.r1);
                let (lo, hi) = (vmin(axis.a, axis.b) - r, vmax(axis.a, axis.b) + r);
                if lo.gt(bounds.hi).any() || hi.lt(bounds.lo).any() { continue; }
                for a in moving {
                    if lo.gt(a.hi).any() || hi.lt(a.lo).any() { continue; }
                    let uv = TimberNeighbor::closest(&a.world, &axis);
                    if distance_squared(a.world.at(uv.x), axis.at(uv.y)) > sq(a.margin + r) { continue; }
                    // Forks overlap at birth. A newly severed joint is
                    // not an impact between two nested cylinders.
                    if common && distance_squared(a.local.at(uv.x), blend(l.a, l.b, uv.y) + home) < sq(a.local.radius(uv.x) + axis.radius(uv.y) + 0.001) { continue; }
                    result.push(TimberNeighbor { own: a.local, peer: axis, pose, resting, body: index });
                }
            }
        };
        for (i, o) in wood.iter().enumerate() {
            if i == own || mask.is_some_and(|bits| bits[i/32] & (1<<(i%32)) == 0) { continue; }
            if let Some(b) = boxes.get(i) && (b.lo.gt(bounds.hi).any() || b.hi.lt(bounds.lo).any()) { continue; }
            meet(&o.shape, o.home, &|j| o.motion.branches.frame(&o.pose, j), false, o.pose, o.resting, i as i32);
        }
        for tree in trees.iter().filter(|t| t.shape.tree_id != body.shape.tree_id) {
            let range = tree.radius + tree.height * 0.25 + 0.1;
            if tree.base.xz().gt(bounds.hi.xz() + range).any() || tree.base.xz().lt(bounds.lo.xz() - range).any() { continue; }
            meet(&tree.shape, V3::ZERO, &|_| Frame::default(), true, Frame::default(), true, -1);
        }
    }
    /// Is a sleeping body borne by something fixed? `on` receives the other
    /// resting bodies which it touches from above.
    fn supported<W: ForestWorld + ?Sized>(w: &W, wood: &mut [Downwood], i: usize, on: &mut Vec<i32>) -> bool {
        let mut p = take(&mut wood[i]);
        let peers = Self::partners(&w.forest().trees, wood, &p, 0., &[]);
        let fixed = p.motion.supported(w, &p.pose, &peers, wood, on);
        wood[i] = p;
        fixed
    }
    /// `supported` for a body in the world's forest.
    pub fn supports<W: ForestWorld + ?Sized>(w: &mut W, i: usize) -> (bool, Vec<i32>) {
        let mut wood = take(&mut w.forest_mut().wood);
        let mut on = vec![];
        let fixed = Self::supported(w, &mut wood, i, &mut on);
        w.forest_mut().wood = wood;
        (fixed, on)
    }
    pub fn tick<W: ForestWorld + ?Sized>(w: &mut W, dt: f32) {
        let _timber = crate::profile::Phase::Timber.begin();
        let mut debris = take(&mut w.forest_mut().debris);
        debris.tick(w, dt);
        w.forest_mut().debris = debris;
        let breeze = Some(w.wind_clock().unwrap_or(0.));
        for i in 0..w.forest().trees.len() {
            if w.forest().trees[i].stir <= 0. { continue; }
            let mut leaves = take(&mut w.forest_mut().trees[i].leaves);
            leaves.step(&w.still(), &w.forest().trees[i].shape, &Frame::default(), &mut RigidMotion::default(), dt, false, breeze);
            let t = &mut w.forest_mut().trees[i];
            t.stir = max(0., t.stir - dt);
            if t.stir > 0. { t.leaves = leaves; }
        }
        let mut wood = take(&mut w.forest_mut().wood);
        // The ground has taken up every blow that did not move a body.
        for m in wood.iter_mut().filter(|p| p.resting).map(|p| &mut p.motion) { (m.velocity, m.omega) = (V3::ZERO, V3::ZERO); }
        let mut first = wood.len();
        let changed = !wood.is_empty() && Self::tick_wood(w, &mut wood, dt, breeze, &mut first);
        let f = w.forest_mut();
        f.wood = wood;
        let undated = |m: &Mesh| m.scars.iter().any(|s| s.born == 0);
        if f.wood.iter().any(|p| undated(&p.shape)) { f.date(); }
        if changed { f.rebuild_from(false, if crate::scheduler::config().reference { 0 } else { first }, None); }
    }
    fn tick_wood<W: ForestWorld + ?Sized>(w: &mut W, wood: &mut Vec<Downwood>, dt: f32, breeze: Option<f32>, first: &mut usize) -> bool {
        let mut changed = false;
        for (i,p) in wood.iter_mut().enumerate().filter(|(_,p)| p.stir > 0. && p.resting) {
            p.stir = max(0., p.stir - dt);
            p.leaves.step(&w.still(), &p.shape, &p.pose, &mut p.motion, dt, p.stir == 0., breeze);
            *first = (*first).min(i);
            changed |= p.stir == 0.;
        }
        let (bed, house) = (w.bed_revision().unwrap_or(0), w.housing_revision());
        let f = w.forest_mut();
        let (since, earth_moved) = (f.bed_revision, f.bed_revision != bed);
        if earth_moved || f.support_revision != f.revision || f.house_revision != house {
            (f.bed_revision, f.support_revision, f.house_revision) = (bed, f.revision, house);
            if Self::wake_unsupported(w, wood, earth_moved.then_some(since)) { changed = true; *first = 0; }
        }
        if w.forest().active == 0 && !changed { return false; }
        // Several falling crowns can shed hundreds of pieces. A peer impulse
        // changes rates, not the current geometry. Only the body just stepped
        // needs its box refreshed before the next body searches for contacts.
        let mut islands = take(&mut w.forest_mut().islands);
        let surfaces = w.parallel_surfaces();
        let parallel = w.forest().active >= 4 && surfaces.is_some() && !crate::scheduler::config().reference;
        let indexed = w.forest().active >= 4;
        if parallel { islands.prepare(w, wood, dt); }
        else if indexed {
            islands.bounds.clear();
            islands.bounds.extend(wood.iter().map(Self::body_bounds));
        }
        let (mut freed, mut earth) = (vec![], false);
        for i in 0..wood.len() {
            if wood[i].resting { continue; }
            let mut p = take(&mut wood[i]);
            let boxes = if indexed { &islands.bounds[..] } else { &[] };
            let job = if parallel { Some(&mut islands.jobs[i]) } else { None };
            let job = job.filter(|j| j.ready && j.valid_peers(wood) && j.unaffected(w, earth) && !p.motion.disturbed && surfaces == w.parallel_surfaces());
            // Earlier commits may have moved a previously distant limb into
            // the swept volume. Repeat the narrow phase before accepting it.
            let job = job.filter(|j| {
                if !boxes[..i].iter().any(|b| !b.lo.gt(j.swept.hi).any() && !b.hi.lt(j.swept.lo).any()) { return true; }
                let mut new = Vec::new();
                Self::candidates(&[], &wood[..i], usize::MAX, &p, dt, &boxes[..i], &mut new);
                // Prior resting endpoints retained their exact axes. Reject
                // any newly overlapping body, including one just settled.
                new.iter().all(|n| j.peers.iter().any(|old|old.body==n.body && old.resting))
            });
            if Self::step_body(w, wood, &mut p, dt, &mut freed, &mut earth, boxes, job) {
                *first = (*first).min(i);
                changed = true;
            }
            if indexed { islands.bounds[i] = Self::body_bounds(&p); }
            wood[i] = p;
        }
        w.forest_mut().islands = islands;
        for (i,p) in wood.iter_mut().enumerate().filter(|(_,p)| p.resting && p.motion.disturbed) {
            *first = (*first).min(i);
            p.resting = false;
            p.motion.wake();
            p.motion.branches.fit(&p.shape);
            p.leaves.fit(&p.shape);
            changed = true;
        }
        if earth && let Some(bed) = w.soil_mut() { bed.update_meshes(); }
        if !crate::scheduler::config().reference && !freed.is_empty() && !changed && freed.iter().all(Downwood::moving) {
            // Motion and a new fracture change dependencies, but the
            // resting mesh and its triangle index have not changed.
            let forest = w.forest_mut();
            forest.active += freed.len() as i32;
            forest.revision += 1;
        } else { changed |= !freed.is_empty(); }
        wood.append(&mut freed);
        changed
    }
    /// Recheck a sleeping pile after its supporting timber is
    /// picked up, its roof collapses, or the soil is dug away.
    fn wake_unsupported<W: ForestWorld + ?Sized>(w: &W, wood: &mut [Downwood], since: Option<i32>) -> bool {
        let earth_moved = since.is_some();
        let mut held = vec![true; wood.len()];
        let mut supports = vec![];
        let mut on = vec![];
        for i in 0..wood.len() {
            let p = &mut wood[i];
            if !p.resting { held[i] = false; continue; }
            let solved = p.motion.quiet > 0.;
            if if solved { !p.prime() } else { !earth_moved } { continue; }
            let gap = if p.motion.fitted() {
                // A single low corner proves support unless the soil changed.
                // Then a deeper corner could indicate burial and must wake it.
                let stop = if solved && earth_moved { -0.002 } else { 0.023 };
                p.motion.clearance_until(w, &p.pose, stop)
            } else { p.clearance(w, &p.pose, false) };
            held[i] = gap <= 0.023 && (!solved || !earth_moved || gap >= -0.002);
            if gap > 0.023 && solved {
                on.clear();
                held[i] = Self::supported(w, wood, i, &mut on);
                supports.extend(on.iter().map(|&j| (i, j as usize)));
            }
        }
        // Every sleeping component needs a path back to a fixed
        // support. A pair in midair cannot hold one another up.
        let mut update = true;
        while update {
            update = false;
            for &(i, j) in &supports { if !held[i] && held[j] { held[i] = true; update = true; } }
        }
        if let (Some(since), Some(bed)) = (since, w.soil()) {
            for (p, _) in wood.iter_mut().zip(&held).filter(|(p, held)| p.resting && **held && p.motion.quiet > 0.) {
                let b = Self::body_bounds(p);
                if bed.changed_near(b.mid().xz(), 0.5 * length(b.size().xz()) + 0.2, since) { p.motion.soil = p.dug_in(w); }
            }
        }
        let mut woken = false;
        for (p, _) in wood.iter_mut().zip(held).filter(|(p, held)| p.resting && !held) { p.wake(); woken = true; }
        woken
    }
    /// Move one body, which is not in `wood`, and carry out what its contacts did.
    #[allow(clippy::too_many_arguments)]
    fn step_body<W: ForestWorld + ?Sized>(w: &mut W, wood: &mut [Downwood], p: &mut Downwood, dt: f32,
                                        freed: &mut Vec<Downwood>, earth: &mut bool, boxes: &[shaping::Extents], mut job: Option<&mut crate::islands::Prediction>) -> bool {
        if !p.motion.fitted() && !p.wake() { return false; }
        let trees = &w.forest().trees;
        let neighbors = if job.is_none() { Self::partners(trees, wood, p, dt, boxes) } else { vec![] };
        let tree = trees.get(p.hinge as usize);
        let mut settled = false;
        let surfaces = w.parallel_surfaces();
        if let Some(job) = &mut job {
            let _accepted = crate::profile::Phase::Accepted.begin();
            job.commit_motion(p,wood);
            settled = job.settled;
        } else if tree.is_some() && !p.bridge.ties.is_empty() {
            let bridge = &mut p.bridge;
            let tether = bridge.tether(dt, p.motion.about(&p.pose, bridge.anchor, bridge.axis));
            p.motion.step(w, &mut p.pose, dt, Some(&tether), None, &neighbors, wood);
            bridge.advance(p.motion.angle_change);
            let strength: f32 = bridge.ties.iter().map(|t| t.force).sum();
            if p.motion.impact_impulse > 0. && length(p.motion.reaction) > strength { bridge.ties.clear(); }
        } else {
            let stump = tree.map(|t| TimberStump { base: t.base, top: t.cut.pivot, radius: t.cut.radius,
                wood: t.shape.grids.iter().find(|g| g.uid == p.shape.limbs[0].uid) });
            settled = p.motion.step(w, &mut p.pose, dt, None, stump.as_ref(), &neighbors, wood);
        }
        let rooted = tree.is_some();
        if p.motion.house_face >= 0 { w.timber_house(&p.motion.house_hit, p.motion.house_face); }
        let (soil, stone) = (p.motion.soil_hit, p.motion.stone_hit);
        for contact in &p.motion.strikes { w.timber_contact(&contact.hit, contact.stone); }
        if soil.joules > 0. {
            let shifted = w.soil_mut().map_or(0, |bed| press_soil(bed, &soil, 0., V2::ZERO));
            let landing = &mut w.forest_mut().landing;
            landing.peak_earth = max(landing.peak_earth, soil.joules);
            landing.displaced += shifted;
            if shifted != 0 { *earth = true; settled = false; }
        }
        let _fracture = crate::profile::Phase::Fracture.begin();
        let old = freed.len();
        let struck = w.forest_mut().strike_stone(p, &stone, freed);
        if struck { settled = false; }
        let (broke, point) = w.forest_mut().bend(p, freed);
        settled &= !broke;
        if let Some(point) = point { w.branch_break(p, point); }
        drop(_fracture);
        // A freshly broken branch has already moved this tick. Resolve
        // its leaves once at the impact pose, before its first draw.
        for part in freed[old..].iter_mut() { Self::settle_leaves(w, part, dt, false); }
        if let Some(job) = job.filter(|j| j.settled == settled && !struck && !broke && j.unaffected(w, *earth) && surfaces == w.parallel_surfaces() && stone.joules == 0.) {
            job.commit_crown(p);
            p.pose.origin.y += p.leaves.joint_lift;
            if Self::release_leaves(&mut w.forest_mut().debris, p) { settled = false; }
        } else if Self::settle_leaves(w, p, dt, settled) { settled = false; }
        if rooted {
            let cut = &mut w.forest_mut().trees[p.hinge as usize].cut;
            let delta = p.motion.center(&p.pose) - cut.pivot;
            if length_squared(delta.xz()) > 0.01 { cut.direction = unit(up(delta.xz(), 0.)); }
            if settled { cut.moving = 0; cut.felled = true; p.hinge = -1; }
        }
        p.resting = settled;
        if settled { p.motion.soil = p.dug_in(w); }
        settled
    }
    /// Bend the leaves of a body that just moved. True if one tore off.
    pub(crate) fn settle_leaves<W: ForestWorld + ?Sized>(w: &mut W, p: &mut Downwood, dt: f32, settled: bool) -> bool {
        p.leaves.step(&w.still(), &p.shape, &p.pose, &mut p.motion, dt, settled, None);
        p.pose.origin.y += p.leaves.joint_lift;
        Self::release_leaves(&mut w.forest_mut().debris, p)
    }
    /// Whatever moves, except what a look has opened.
    pub fn draw(&self, mesh: &mut Mesh, opened: &Opened, look: Option<crate::slicing::Look>) {
        self.debris.draw(mesh, look);
        if look.is_none() { for p in self.wood.iter().filter(|p| p.moving()) { p.wounds(self.now, mesh); } }
        let shown = |tree: usize| opened.count(Source::Wood) == 0 || !self.spans.iter().any(|s| s.tree == tree as i32 && opened.hides(Source::Wood, s.first));
        for (_, t) in self.trees.iter().enumerate().filter(|(i, t)| t.stir > 0. && shown(*i)) { t.leaves.submit(mesh, &t.shape, &Frame::default(), None); }
        // A log at rest is opened as it lies, and its leaves with it.
        let whole = |body: usize| opened.count(Source::Wood) == 0 || !self.spans.iter().any(|s| s.body == body as i32 && opened.hides(Source::Wood, s.first));
        let drawn = || self.wood.iter().enumerate().filter(|(i, p)| p.moving() || (p.stir > 0. && whole(*i))).map(|(_, p)| p);
        if self.active < 4 || look.is_some() || crate::scheduler::config().reference {
            for p in drawn() {
                let open = crate::opened::moving(look, mesh, &p.pose, hash32(p.id as u32), |g| p.submit(g));
                if look.is_some() && p.moving() { crate::opened::surface(look.filter(|_| open), mesh, |g| p.wounds(self.now, g)); }
            }
            return;
        }
        // Assign destinations before issuing transforms. Flexible sprays and
        // rigid vertices keep their material order, including equal-depth hits.
        let mut size = 0usize;
        let runs: Vec<_> = drawn().map(|p| {
            let start = size;
            size = size.checked_add(p.leaves.vertex_count(&p.shape,&p.motion.branches)).unwrap();
            (p,start,size)
        }).collect();
        if size < 16384 {
            for (p,_,_) in runs { p.submit(mesh); }
            return;
        }
        let first = mesh.v.len();
        mesh.v.reserve(size);
        let dst = crate::work_ranges::Shared::new(&mut mesh.v.spare_capacity_mut()[..size]);
        crate::work_ranges::work_ranges(runs.len(), |i| {
            thread_local! { static BODY: std::cell::RefCell<Mesh> = Default::default(); }
            let (p,start,end) = runs[i];
            BODY.with_borrow_mut(|g| {
                g.v.clear();
                p.submit(g);
                assert_eq!(g.v.len(),end-start);
                // SAFETY: exclusive prefix sums give each body a disjoint run.
                for (d,&v) in unsafe {dst.range(start,end)}.iter_mut().zip(&g.v) { d.write(v); }
            });
        });
        // SAFETY: every checked run initialized its entire destination.
        unsafe { mesh.v.set_len(first + size); }
    }
}
impl Peers for [Downwood] {
    #[inline] fn peer(&mut self, body: i32) -> &mut RigidMotion { &mut self[body as usize].motion }
}
