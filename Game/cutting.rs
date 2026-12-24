//! Wood is cut to length as part of the work that needs it. Every cut follows
//! the same laws as a cut made by hand: it falls between the fibres of the
//! actual limb, and both sides keep their surface, ancestry and mass.
use crate::handcraft::{handle, wood};
use crate::housing_parts::{fits_brush, fits_log, house_fits, HousePart};
use crate::industry::{Bloomery, Cart};
use crate::world::shaping::{self, Frame};
use crate::world::*;
use std::cell::RefCell;
use std::sync::{Arc, Weak};

pub const NO_AXE: &str = "Bring an axe to cut this to length";

/// What a piece of wood is cut for. Each purpose asks the recipe itself
/// whether a piece will do.
#[derive(Clone, PartialEq, Debug)]
pub enum Purpose {
    Bench,
    Board,
    /// An upright of a woven panel.
    Rail,
    Handle,
    Splint,
    /// The wood of a recipe in the pack.
    Shaft(Item),
    Rib,
    /// A stick of a house frame, and a log of one.
    Rod(HousePart),
    Post(HousePart),
    Brush,
    Cart(usize),
    Furnace(usize),
    Role(work::Role),
}
impl Purpose {
    /// Shortest, best and longest cut.
    fn length(&self) -> [f32; 3] {
        match self {
            Purpose::Bench => [1.1, 1.34, 1.46],
            Purpose::Board => [1.7, 2.04, 2.16],
            Purpose::Rail => [0.42, 1.05, 1.15],
            Purpose::Handle | Purpose::Splint => [0.23, 0.7, 1.15],
            Purpose::Shaft(Item::Bow) => [0.45, 0.8, 1.15],
            Purpose::Shaft(_) => [0.35, 0.7, 1.15],
            Purpose::Rib => [0.6, 0.8, 1.15],
            Purpose::Rod(_) => [0.54, 1., 1.46],
            Purpose::Post(HousePart::Deck) => [0.68, 1.8, 3.95],
            Purpose::Post(_) => [2.55, 2.95, 3.95],
            Purpose::Brush => [0.42, 1.2, 2.2],
            Purpose::Cart(_) => [0.38, 1.1, 2.4],
            Purpose::Furnace(_) => [0.3, 0.9, 2.4],
            Purpose::Role(r) if r.length > 0. => [r.length * (1. - r.tolerance).max(0.05), r.length, r.length * (1. + r.tolerance)],
            Purpose::Role(_) => [0.2, 0.8, 3.],
        }
    }
    /// Thinnest and thickest middle worth trying.
    fn girth(&self) -> [f32; 2] {
        match self {
            Purpose::Bench => [0.074, 9.],
            Purpose::Board => [0.06, 9.],
            Purpose::Rail | Purpose::Handle | Purpose::Splint | Purpose::Shaft(_) | Purpose::Rib => [0.012, 0.073],
            Purpose::Rod(_) => [0.012, 0.12],
            Purpose::Post(HousePart::Deck) => [0., 0.48],
            Purpose::Post(_) => [0., 0.23],
            Purpose::Brush => [0., 0.19],
            Purpose::Cart(_) | Purpose::Furnace(_) => [0.012, 0.3],
            Purpose::Role(r) if r.diameter > 0. => [r.diameter * (1. - r.tolerance), r.diameter * (1. + r.tolerance)],
            Purpose::Role(_) => [0., 9.],
        }
    }
    pub fn fits(&self, a: &Artifact) -> bool {
        let raw = |low: f32, thick: f32| wood(a) && a.form == Form::Raw && a.length >= low && a.diameter >= thick;
        match self {
            Purpose::Bench => raw(1.1, 0.074),
            Purpose::Board => raw(1.7, 0.06),
            Purpose::Rail => handle(a) && a.length >= 0.42,
            Purpose::Handle => handle(a),
            Purpose::Splint => a.item == Item::Stick && handle(a),
            Purpose::Shaft(item) => a.item == Item::Stick && handle(a) && a.length >= 0.35 && (*item != Item::Arrow || (a.grams >= 3 && shaft_fit::check(a).is_none())),
            Purpose::Rib => a.item == Item::Stick && handle(a) && a.length >= 0.6,
            Purpose::Rod(part) => a.item == Item::Stick && house_fits(*part, a),
            Purpose::Post(part) => fits_log(*part, a),
            Purpose::Brush => fits_brush(a),
            Purpose::Cart(i) => wood(a) && Cart::accepts(*i, a),
            Purpose::Furnace(i) => wood(a) && Bloomery::accepts(*i, a),
            Purpose::Role(r) => wood(a) && r.fits(a),
        }
    }
    /// A section of a trunk is a log. Everything that grew from it is a stick.
    fn takes(&self, role: TreeRole) -> bool {
        match self {
            Purpose::Splint | Purpose::Shaft(_) | Purpose::Rib | Purpose::Rod(_) | Purpose::Brush | Purpose::Cart(_) | Purpose::Furnace(_) => role != TreeRole::Trunk,
            Purpose::Post(_) => role == TreeRole::Trunk,
            _ => true,
        }
    }
    /// Side branches come off, except where the leaves are the point.
    fn prunes(&self) -> bool { *self != Purpose::Brush }
}

/// One piece cut from another. `place` is where a part lay in the original.
#[derive(Clone)]
pub struct Cut { pub piece: ArtifactRef, pub offcuts: Vec<(ArtifactRef, Frame)> }

/// Limbs which continue each other, from the thick end. A fork ends one run
/// for every arm but the first.
struct Stem { limbs: Vec<usize>, ends: Vec<f32> }
impl Stem {
    fn length(&self) -> f32 { *self.ends.last().unwrap() }
    /// The limb at a distance along the stem, and the share of it.
    fn at(&self, m: &Mesh, s: f32) -> (usize, f32) {
        let k = self.ends.iter().position(|&end| s <= end).unwrap_or(self.ends.len() - 1);
        let (from, i) = (if k == 0 { 0. } else { self.ends[k - 1] }, self.limbs[k]);
        (i, saturate((s - from) / distance(m.limbs[i].a, m.limbs[i].b).max(1.0e-6)))
    }
}
fn stems(m: &Mesh) -> Vec<Stem> {
    let grows = |l: &TreeLimb| matches!(l.role, TreeRole::Trunk | TreeRole::Extension);
    let mut next = vec![None; m.limbs.len()];
    let mut starts = vec![];
    for (i, l) in m.limbs.iter().enumerate() {
        if matches!(l.role, TreeRole::Foliage | TreeRole::Root) && i != 0 { continue; }
        match usize::try_from(l.parent) {
            Ok(p) if grows(l) && next[p].is_none() => next[p] = Some(i),
            _ => starts.push(i),
        }
    }
    let mut out: Vec<Stem> = starts.into_iter().map(|start| {
        let (mut limbs, mut ends, mut total) = (vec![], vec![], 0.);
        let mut at = Some(start);
        while let Some(i) = at {
            total += distance(m.limbs[i].a, m.limbs[i].b);
            limbs.push(i);
            ends.push(total);
            at = next[i];
        }
        Stem { limbs, ends }
    }).collect();
    // The main stem first, then the longest branches.
    if out.len() > 1 { out[1..].sort_by(|a, b| b.length().total_cmp(&a.length())); }
    out
}

/// Crosscut one limb near a point and return the far side. Chopped wood can
/// only part between two rows of its fibres.
fn crosscut(m: &mut Mesh, uid: u32, p: V3) -> Option<Mesh> {
    let i = m.limbs.iter().position(|l| l.uid == uid)?;
    let l = m.limbs[i];
    let along = saturate(treeparts::projection(&l, p));
    let mut spots = vec![];
    if let Some(g) = m.grids.iter().find(|g| g.uid == uid) {
        let (low, high) = (kerf::detail::local(g, l.a).y, kerf::detail::local(g, l.b).y);
        let row = blend(low, high, along).round();
        for k in [0., 1., -1., 2., -2., 4., -4., 8., -8.] { spots.push((row + k - low) / (high - low)); }
    } else { spots.push(along); }
    for along in spots {
        let cut = treeparts::cut_at(m, i as i32, along);
        let mut high = Mesh::default();
        if along > 0. && along < 1. && cut.valid() && kerf::separate(m, cut, &mut high, None) { return Some(high); }
    }
    None
}
/// Take a limb off where it joins its parent.
fn detach(m: &mut Mesh, uid: u32) -> Option<Mesh> {
    let i = m.limbs.iter().position(|l| l.uid == uid)?;
    let cut = treeparts::cut_at(m, i as i32, 0.);
    let mut high = Mesh::default();
    (cut.valid() && cut.along == 0. && kerf::separate(m, cut, &mut high, None)).then_some(high)
}

fn whole(m: &Mesh) -> Frame {
    let f = treeparts::frame(m);
    Frame { origin: f.center, x: f.x, y: f.y, z: f.z }
}
fn descend(a: &ArtifactRef, piece: &mut ArtifactRef) {
    let p = Arc::make_mut(piece);
    p.ancestors = a.ancestors.clone();
    p.ancestors.push(a.id);
    p.matter.temperature = a.matter.temperature;
    p.wear = a.wear;
}
const JOINT: f32 = 0.016;
fn take(a: &ArtifactRef, stem: &Stem, from: f32, length: Option<f32>, prune: bool) -> Option<Cut> {
    let source = &a.shape;
    let mut piece = source.clone();
    let mut rest = vec![];
    // Whatever is cut off next keeps the coordinates of the original.
    let part = |m: &mut Mesh, s: f32| -> Option<Mesh> {
        let (mut i, t) = stem.at(source, s);
        let l = &source.limbs[i];
        let p = blend(l.a, l.b, t);
        let (near, far) = (distance(p, l.a), distance(p, l.b));
        let k = stem.limbs.iter().position(|&j| j == i).unwrap();
        if far < JOINT && k + 1 < stem.limbs.len() { i = stem.limbs[k + 1]; }
        let l = &source.limbs[i];
        if (near < JOINT || far < JOINT) && l.parent >= 0 && l.role != TreeRole::Trunk { return detach(m, l.uid); }
        crosscut(m, l.uid, p)
    };
    let first = &source.limbs[stem.limbs[0]];
    if first.parent >= 0 {
        let high = detach(&mut piece, first.uid)?;
        rest.push(std::mem::replace(&mut piece, high));
    }
    if from > 0. {
        let high = part(&mut piece, from)?;
        rest.push(std::mem::replace(&mut piece, high));
    }
    if let Some(length) = length { rest.push(part(&mut piece, from + length)?); }
    if prune {
        let mut i = 1;
        while i < piece.limbs.len() {
            let l = piece.limbs[i];
            if matches!(l.role, TreeRole::Branch | TreeRole::Root) {
                let mut core = piece.clone();
                // A stub too light to handle stays on.
                if let Some(branch) = detach(&mut core, l.uid) && treeparts::to_artifact(&branch, 1).is_some() {
                    piece = core;
                    rest.push(branch);
                    continue;
                }
            }
            i += 1;
        }
    }
    let make = |m: &Mesh, k: usize| {
        let mut p = treeparts::to_artifact(m, specimen_id(a.id, 800 + k as u32))?;
        descend(a, &mut p);
        Some(p)
    };
    let offcuts = rest.iter().enumerate().map(|(k, m)| Some((make(m, k + 1)?, whole(m)))).collect::<Option<Vec<_>>>()?;
    let piece = make(&piece, 0)?;
    whole_mass(a, Cut { piece, offcuts })
}
fn whole_mass(a: &Artifact, cut: Cut) -> Option<Cut> {
    (cut.piece.milligrams() + cut.offcuts.iter().map(|o| o.0.milligrams()).sum::<i64>() == a.milligrams()).then_some(cut)
}
/// Wood which was ripped before has no limbs. It is cut square to its length.
fn saw(a: &ArtifactRef, length: f32) -> Option<Cut> {
    let low = shaping::bounds(&a.shape).lo.y;
    let [piece, rest]: [ArtifactRef; 2] = work::divide(a, shaping::cleave(&a.shape, Y, low + length, None)).try_into().ok()?;
    let place = Frame { origin: rest.cell_origin - a.cell_origin, ..Default::default() };
    whole_mass(a, Cut { piece, offcuts: vec![(rest, place)] })
}

/// Try the legal cuts of one piece in a fixed order, until one passes both
/// the purpose and the test. The butt end comes first.
pub fn find<T>(a: &ArtifactRef, purpose: &Purpose, mut test: impl FnMut(Cut) -> Option<T>) -> Option<T> {
    if !wood(a) || a.form != Form::Raw || !a.parts.is_empty() || a.ancestors.len() >= 250 { return None; }
    let [short, best, long] = purpose.length();
    let [thin, thick] = purpose.girth();
    let mut pass = |cut: Cut| if purpose.fits(&cut.piece) { test(cut) } else { None };
    // Lengths to try on a run with this much left. `None` leaves the end on.
    let lengths = |left: f32| {
        let mut out: Vec<Option<f32>> = [best, short * 1.05, (best + long) * 0.5].into_iter().filter(|l| l + 0.12 < left).map(Some).collect();
        if left >= short && left <= long * 1.02 { out.insert(if left <= best + 0.12 { 0 } else { out.len().min(1) }, None); }
        out
    };
    if a.shape.limbs.is_empty() {
        return lengths(a.length).into_iter().find_map(|l| pass(match l {
            Some(l) => saw(a, l)?,
            None => Cut { piece: a.clone(), offcuts: vec![] },
        }));
    }
    if !treeparts::valid(&a.shape) { return None; }
    let mut tries = 0;
    for stem in stems(&a.shape) {
        let total = stem.length();
        let mut from = 0.;
        while total - from >= short {
            let (i, t) = stem.at(&a.shape, from);
            let rooted = a.shape.limbs[i].role;
            let above = stem.limbs.iter().skip_while(|&&k| k != i).nth(1);
            let rooted = if (1. - t) * distance(a.shape.limbs[i].a, a.shape.limbs[i].b) < JOINT { above.map_or(rooted, |&k| a.shape.limbs[k].role) } else { rooted };
            for length in if purpose.takes(rooted) { lengths(total - from) } else { vec![] } {
                let (i, t) = stem.at(&a.shape, from + 0.5 * length.unwrap_or(total - from));
                let across = 2. * blend(a.shape.limbs[i].r0, a.shape.limbs[i].r1, t);
                if across < thin * 0.9 || across > thick * 1.1 { continue; }
                tries += 1;
                if tries > 32 { return None; }
                if let Some(done) = take(a, &stem, from, length, purpose.prunes()).and_then(&mut pass) { return Some(done); }
            }
            from += (short * 0.35).max(0.18);
        }
    }
    None
}

type Known = (Weak<Artifact>, Purpose, Option<Cut>);
thread_local! { static KNOWN: RefCell<Vec<Known>> = const { RefCell::new(vec![]) }; }
/// The first cut that will do. Pieces never change in place, so menus and
/// previews can ask again on every frame.
pub fn first(a: &ArtifactRef, purpose: &Purpose) -> Option<Cut> {
    if !wood(a) { return None; }
    let key = Arc::downgrade(a);
    let known = KNOWN.with_borrow(|k| k.iter().find(|k| k.0.ptr_eq(&key) && k.1 == *purpose).map(|k| k.2.clone()));
    known.unwrap_or_else(|| {
        let cut = find(a, purpose, Some);
        KNOWN.with_borrow_mut(|k| {
            k.retain(|k| k.0.strong_count() > 0);
            if k.len() >= 256 { k.drain(..64); }
            k.push((key, purpose.clone(), cut.clone()));
        });
        cut
    })
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Origin { Pack, Hauled, Yard(u64) }
#[derive(Clone)]
struct Offcut { piece: ArtifactRef, place: Frame, origin: Origin }

/// A pack in which the missing wood has been cut already. Nothing in the world
/// has changed until the work is done and the offcuts are put down.
#[derive(Clone, Default)]
pub struct Outfit {
    pub inv: Inventory,
    /// Timber lying at the site that was cut.
    pub staged: Stock,
    pub pieces: Stock,
    offcuts: Vec<Offcut>,
    hauled: Option<(ArtifactRef, Frame)>,
}

/// Cut `count` pieces for each purpose. `keep` is in use as it is. `only`
/// names the one piece that may be cut.
pub fn outfit(inv: &Inventory, yard: &[ArtifactRef], jobs: &[(Purpose, i32)], keep: &[u64], only: Option<u64>) -> Result<Outfit, &'static str> {
    struct Stick { a: ArtifactRef, place: Frame, origin: Origin, root: u64 }
    let hauled = inv.hauled();
    let sources = hauled.iter().map(|a| (a, Origin::Hauled)).chain(inv.stock().iter().map(|a| (a, Origin::Pack))).chain(yard.iter().map(|a| (a, Origin::Yard(a.id))));
    let mut pool: Vec<Stick> = sources.filter(|(a, _)| wood(a) && !keep.contains(&a.id) && only.is_none_or(|id| id == a.id))
        .map(|(a, origin)| Stick { a: a.clone(), place: Frame::default(), origin, root: a.id }).collect();
    let mut jobs: Vec<_> = jobs.iter().filter(|j| j.1 > 0).collect();
    jobs.sort_by(|a, b| b.0.length()[0].total_cmp(&a.0.length()[0]));
    let mut out = Outfit { inv: inv.clone(), ..Default::default() };
    let mut used: Vec<u64> = vec![];
    for (purpose, count) in jobs {
        for _ in 0..*count {
            // Offcuts first, then the smallest piece that will do.
            pool.sort_by_key(|s| (s.root == s.a.id, s.a.milligrams()));
            // What is in the hands may do as it is.
            let whole = pool.iter().position(|s| s.origin == Origin::Hauled && s.root == s.a.id && purpose.fits(&s.a));
            let found = whole.map(|k| (k, Cut { piece: pool[k].a.clone(), offcuts: vec![] }))
                .or_else(|| pool.iter().enumerate().find_map(|(k, s)| Some((k, first(&s.a, purpose)?))));
            let Some((k, cut)) = found else { return Err("") };
            let s = pool.remove(k);
            if s.root == s.a.id { used.push(s.root); }
            pool.extend(cut.offcuts.into_iter().map(|(a, place)| Stick { a, place: shaping::combined(&s.place, &place), ..s }));
            out.pieces.push(cut.piece);
        }
    }
    if !crate::joinery::axe(inv) && out.pieces.iter().any(|p| !used.contains(&p.id)) { return Err(NO_AXE); }
    for id in used {
        if let Some(a) = yard.iter().find(|a| a.id == id) { out.staged.push(a.clone()); }
        else if out.inv.take_id(id).is_none() { return Err(""); }
    }
    out.inv.carried.splice(0..0, out.pieces.iter().cloned());
    out.offcuts = pool.into_iter().filter(|s| s.root != s.a.id).map(|s| Offcut { piece: s.a, place: s.place, origin: s.origin }).collect();
    Ok(out)
}
/// Fill in only what is missing. Wood that fits already is left whole.
pub fn missing(inv: &Inventory, yard: &[ArtifactRef], jobs: &[(Purpose, i32)]) -> Result<Outfit, &'static str> { fill(inv, yard, jobs, inv.hauled()) }
/// The same for a recipe that only takes from the pack. A hauled piece that
/// fits is put with it whole.
pub fn packed(inv: &Inventory, jobs: &[(Purpose, i32)]) -> Result<Outfit, &'static str> { fill(inv, &[], jobs, None) }
fn fill(inv: &Inventory, yard: &[ArtifactRef], jobs: &[(Purpose, i32)], hauled: Option<ArtifactRef>) -> Result<Outfit, &'static str> {
    let mut keep = vec![];
    let short: Vec<_> = jobs.iter().map(|(purpose, count)| {
        let have: Vec<u64> = hauled.iter().chain(inv.stock()).chain(yard).filter(|a| !keep.contains(&a.id) && purpose.fits(a)).take(*count as usize).map(|a| a.id).collect();
        let short = *count - have.len() as i32;
        keep.extend(have);
        (purpose.clone(), short)
    }).collect();
    if short.iter().all(|j| j.1 <= 0) { return Ok(Outfit { inv: inv.clone(), ..Default::default() }); }
    outfit(inv, yard, &short, &keep, None)
}

/// Offcuts in the world, ready to be put down.
#[derive(Default)]
pub struct Heap(Vec<(ArtifactRef, Frame)>);
impl Outfit {
    /// What is left of one piece after a recipe has cut it by itself.
    pub fn rest(inv: &Inventory, a: &ArtifactRef, rest: Vec<(ArtifactRef, Frame)>) -> Outfit {
        let origin = if inv.hauled().is_some_and(|h| h.id == a.id) { Origin::Hauled } else { Origin::Pack };
        Outfit { offcuts: rest.into_iter().map(|(piece, place)| Offcut { piece, place, origin }).collect(), ..Default::default() }
    }
    /// A pack that needs no cuts.
    pub fn whole(inv: &Inventory) -> Outfit { Outfit { inv: inv.clone(), ..Default::default() } }
    pub fn cuts(&self) -> bool { !self.pieces.is_empty() }
    /// Put offcuts of carried wood back in the pack, and keep hold of the
    /// hauled timber. What is left has to lie on the ground.
    pub fn settle(&mut self, inv: &mut Inventory) {
        let (back, mut rest): (Vec<_>, Vec<_>) = self.offcuts.drain(..).partition(|o| o.origin == Origin::Pack);
        for o in back { if !inv.stow(&o.piece) { rest.push(o); } }
        if inv.hauled().is_none()
            && let Some(k) = (0..rest.len()).filter(|&k| rest[k].origin == Origin::Hauled).max_by_key(|&k| rest[k].piece.milligrams())
            && inv.haul(rest[k].piece.clone())
        {
            let o = rest.remove(k);
            self.hauled = Some((o.piece, o.place));
        }
        self.offcuts = rest;
    }
    /// Nothing has to be put down.
    pub fn settled(&self) -> bool { self.offcuts.is_empty() && self.hauled.is_none() }
    /// Find where each offcut lay, while the timber it came from is there.
    pub fn locate(&self, w: &World) -> Heap {
        let e = &w.actions.here;
        let floor = w.ground(e.p.x, e.p.z);
        let feet = Frame { origin: up(e.p.xz(), floor + 0.1), ..shaping::along_ref(V3::ZERO, e.right(), Y) };
        Heap(self.offcuts.iter().map(|o| {
            let base = match o.origin {
                Origin::Hauled => w.actions.haul.pose,
                Origin::Yard(id) => w.forest.wood.iter().find(|b| b.id == id).map_or(feet, |b| b.pose),
                Origin::Pack => return (o.piece.clone(), feet),
            };
            (o.piece.clone(), shaping::combined(&base, &o.place))
        }).collect())
    }
    /// Lay down the offcuts at the end of the work.
    pub fn lay(self, w: &mut World, heap: Heap) {
        if let Some((a, place)) = &self.hauled { w.actions.haul.shorten(a, place); }
        heap.lay(w);
    }
}
impl Heap {
    pub fn milligrams(&self) -> i64 { self.0.iter().map(|o| o.0.milligrams()).sum() }
    pub fn lay(self, w: &mut World) {
        // Only wood that still has its limbs can lie about as timber. A sawn
        // offcut is a loose object like any other.
        let (timber, sawn): (Vec<_>, Vec<_>) = self.0.into_iter().partition(|o| !o.0.shape.limbs.is_empty());
        for (a, pose) in sawn {
            let p = up(pose.origin.xz(), w.floor(pose.origin.xz()));
            w.survival.drop(p, a, pose.y.xz());
        }
        if timber.is_empty() { return; }
        for (a, pose) in timber {
            let mut body = Downwood { id: a.id, grams: a.grams, pose, shape: a.shape.clone(), record: Some(a), ..Default::default() };
            body.resting = !body.wake();
            w.forest.wood.push(body);
        }
        w.forest.rebuild(false);
    }
}

/// Do some work with a pack in which the missing wood is cut to length. If the
/// work fails, nothing was cut.
pub fn work_with(w: &mut World, outfit: Outfit, run: impl FnOnce(&mut World) -> bool) -> bool {
    let mut inv = std::mem::take(&mut w.survival.inv);
    let ok = lent(w, &mut inv, outfit, |w, bag| {
        w.survival.inv = std::mem::take(bag);
        let ok = run(w);
        *bag = std::mem::take(&mut w.survival.inv);
        ok
    });
    w.survival.inv = inv;
    ok
}
/// The same for work which holds the pack itself.
pub fn lent(w: &mut World, inv: &mut Inventory, mut outfit: Outfit, run: impl FnOnce(&mut World, &mut Inventory) -> bool) -> bool {
    let mut bag = std::mem::take(&mut outfit.inv);
    if !run(w, &mut bag) { return false; }
    outfit.settle(&mut bag);
    *inv = bag;
    let heap = outfit.locate(w);
    outfit.lay(w, heap);
    true
}
/// Whether a piece will do, as it is or cut to length.
pub fn serves(inv: &Inventory, a: &ArtifactRef, purpose: &Purpose) -> bool {
    purpose.fits(a) || (crate::joinery::axe(inv) && first(a, purpose).is_some())
}
/// How many pieces the pack can supply, up to `need`.
pub fn supply(inv: &Inventory, purpose: &Purpose, need: i32) -> i32 {
    (1..=need).rev().find(|&n| missing(inv, &[], &[(purpose.clone(), n)]).is_ok()).unwrap_or(0)
}
