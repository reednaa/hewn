//! Breaking wood by hand. Two hands bend whatever limb the player holds, and
//! the fibres decide: a bush stem, a bough, a sapling, a log and a loose stick
//! all go through `wood::bending`. A pull that is too weak can still leave a
//! crack, and the crack stays in the wood.
use crate::shaping::shaping::Frame;
use crate::world::*;
use wood::bending::{self, Grip};

const HOLD: f32 = 0.38;
/// A hard pull with one arm, in newtons, and the widest useful grip in metres.
const PULL: f32 = 115.;
const LEVER: f32 = 0.32;
/// How far the hands can follow the wood while it gives way, in radians.
const FOLLOW: f32 = 0.35;
/// Seconds to reach the full pull, and to give up.
const RISE: f32 = 0.9;
const PATIENCE: f32 = 2.2;
const REACH: f32 = 1.75;

#[derive(Clone)]
enum Wood { Tree(usize), Body(u64), Loose(SourceContact),
    /// Shaped at the bench, so it has a section but no limbs.
    Worked(SourceContact) }

pub struct Breaking {
    held: f32,
    start: Eye,
    wood: Wood,
    limb: u32,
    /// Where the hand is on the limb, in the limb's own frame.
    at: V3,
    /// Share of the full pull at which the wood fails, once known.
    need: Option<f32>,
    /// Where the hand and the limb were at the start.
    place: V3,
    span: (V3, V3),
    cracked: bool,
}

/// A piece of wood as it stands, with the frame its limbs are drawn in.
struct Piece<'a> { shape: &'a Mesh, frame: Frame, ground: Option<f32> }

/// The limb under the hand. A hand that takes hold of leaves holds their twig.
fn limb_at(m: &Mesh, face: i32) -> Option<usize> {
    if m.limbs.is_empty() || face < 0 { return None; }
    let i = m.limbs.partition_point(|l| (l.first + l.count) as i32 <= face);
    let l = m.limbs.get(i)?;
    let i = if l.role == TreeRole::Foliage { l.parent as usize } else { i };
    m.limbs.get(i).filter(|l| l.role != TreeRole::Root && l.role != TreeRole::Foliage).map(|_| i)
}
/// The two hands on a limb. A fork or the soil can serve as the lower one.
fn hands(p: &Piece, i: usize, at: V3) -> Option<(f32, f32)> {
    let l = &p.shape.limbs[i];
    if l.grams < 2 { return None; }
    let length = distance(l.a, l.b);
    let axis = (l.b - l.a) / length;
    let root = if l.role == TreeRole::Branch && l.parent >= 0 {
        // The limb begins at the pith of its parent. Its free wood starts at the bark.
        let stem = &p.shape.limbs[l.parent as usize];
        let t = saturate(treeparts::projection(stem, l.a));
        let bark = blend(stem.r0, stem.r1, t) - distance(l.a, blend(stem.a, stem.b, t));
        max(0., bark) / max(0.45, length_of_cross(unit(stem.b - stem.a), axis))
    } else if let (Some(y), true) = (p.ground, i == 0) { max(0., y - l.a.y) / max(0.3, axis.y) + 0.02 } else { 0. };
    let along = saturate(treeparts::projection(l, at)) * length;
    let push = clamp(along + 0.12, min(length, root + LEVER), length);
    let hold = max(root, push - LEVER);
    (push - hold > 0.09).then_some((hold, push))
}
/// How a worked piece is held to break it at the height `y` of its length: the
/// height that both hands can reach around, the lever, and the resistance of the
/// weakest way through the actual section, in cubic metres.
fn brace(a: &Artifact, y: f32) -> Option<(f32, f32, f32)> {
    let ext = shaping::bounds(&a.shape);
    let size = ext.size();
    if size.y < 0.2 || size.y < 3. * max(size.x, size.z) { return None; }
    let y = clamp(y, ext.lo.y + 0.09, ext.hi.y - 0.09);
    let seams = shaping::cleave(&a.shape, Y, y, None).seams;
    let around: f32 = seams.iter().map(|s| distance(s.p, s.q)).sum();
    if around <= 0. { return None; }
    let middle = seams.iter().fold(V2::ZERO, |m, s| m + (s.p + s.q).xz() * (0.5 * distance(s.p, s.q) / around));
    let least = (0..12).map(|k| {
        let d = radial(k as f32 * PI / 12.).xz();
        let (mut second, mut far) = (0., 0f32);
        for s in &seams {
            let (p, q) = (s.p.xz() - middle, s.q.xz() - middle);
            let (u, v) = (dot(p, d), dot(q, d));
            second += (p.x * q.y - p.y * q.x).abs() * (u * u + v * v + (u + v) * (u + v)) / 24.;
            far = far.max(u.abs()).max(v.abs());
        }
        second / far.max(1.0e-6)
    }).fold(f32::INFINITY, f32::min);
    Some((y, min(min(y - ext.lo.y, ext.hi.y - y), LEVER), least))
}
/// Share of a full pull that parts a worked piece.
fn yields(a: &Artifact, y: f32, vigour: f32) -> Option<f32> {
    let (_, lever, section) = brace(a, y)?;
    Some(bending::COMPRESSION * treeparts::timber(&a.shape).strength * section / (PULL * vigour * lever).max(1.0e-6))
}
fn length_of_cross(a: V3, b: V3) -> f32 { length(cross(a, b)) }

/// The strength of both hands, from zero to one.
pub(crate) fn vigour(w: &World) -> f32 {
    if w.body.active { min(w.body.grip(0), w.body.grip(1)) } else if w.arm.active { saturate(w.arm.limit()) } else { 1. }
}

impl Breaking {
    pub(crate) fn ready(w: &World) -> bool {
        !w.housing.active && !w.carving.active() && !w.tool.equipped && !w.meadow.mower.equipped && !w.body.inspect && !w.arm.inspecting
            && !w.actions.bow.drawing && w.actions.swing == 0. && w.survival.inv.hauled().is_none()
    }
    fn piece<'a>(w: &'a World, wood: &'a Wood, limb: Option<u32>) -> Option<Piece<'a>> {
        match wood {
            Wood::Tree(i) => w.forest.trees.get(*i).filter(|t| !t.falling()).map(|t| Piece { shape: &t.shape, frame: Frame::default(), ground: Some(t.base.y) }),
            Wood::Body(id) => {
                let b = w.forest.wood.iter().find(|b| b.id == *id && !b.moving())?;
                let i = limb.and_then(|uid| b.shape.limbs.iter().position(|l| l.uid == uid)).unwrap_or(0);
                Some(Piece { shape: &b.shape, frame: b.motion.branches.frame(&b.pose, i as i32), ground: None })
            }
            Wood::Worked(_) => None,
            Wood::Loose(at) => at.object.as_ref().map(|a| Piece { shape: &a.shape, frame: at.pose, ground: None }),
        }
    }
    /// What the player could take hold of, with the limb and the place on it.
    fn aim(w: &World, eye: Eye, sight: &ForestHit) -> Option<(Wood, u32, V3)> {
        if !Self::ready(w) { return None; }
        let end = sight.location - eye.forward() * 0.018;
        let (wood, face, p) = if sight.face >= 0 && distance(sight.location, eye.p) <= REACH && !crate::actions::blocked(w, eye.p, end)
            && w.storage.trace(eye.p, end).is_none() && !w.survival.trace(eye.p, end, &mut { V3::ZERO }) {
            let wood = if sight.tree >= 0 { Wood::Tree(sight.tree as usize) } else { Wood::Body(w.forest.wood.get(sight.body as usize)?.id) };
            (wood, sight.face, sight.location)
        } else {
            let id = Actions::resource(w, eye);
            if id < 0 || !matches!(w.survival.nodes[id as usize].item(), Item::Log | Item::Stick) { return None; }
            let (at, face, p) = w.survival.aimed_part(eye, id)?;
            let a = at.object.as_ref()?;
            if at.id != id || !crate::handcraft::wood(a) || distance(p, eye.p) > REACH
                || !Actions::visible(w, eye, p) || w.storage.trace(eye.p, p).is_some() { return None; }
            if a.shape.tree_id == 0 {
                let p = shaping::inverse_point(&at.pose, p);
                return Some((Wood::Worked(at), 0, p));
            }
            (Wood::Loose(at), face, p)
        };
        let shape = Self::piece(w, &wood, None)?.shape;
        let i = limb_at(shape, face)?;
        let uid = shape.limbs[i].uid;
        let at = shaping::inverse_point(&Self::piece(w, &wood, Some(uid))?.frame, p);
        Some((wood, uid, at))
    }
    /// The prompt for this limb, if two hands stand a chance.
    pub(crate) fn offer(w: &World, eye: Eye, sight: &ForestHit) -> Option<&'static str> {
        let (wood, uid, at) = Self::aim(w, eye, sight)?;
        if let Wood::Worked(c) = &wood { return (yields(c.object.as_ref()?, at.y, vigour(w))? <= 1.).then_some("Break"); }
        let p = Self::piece(w, &wood, Some(uid))?;
        let i = p.shape.limbs.iter().position(|l| l.uid == uid)?;
        let (hold, push) = hands(&p, i, at)?;
        let l = &p.shape.limbs[i];
        let r = blend(l.r0, l.r1, hold / distance(l.a, l.b));
        let stress = 4. * PULL * vigour(w) * (push - hold) / (PI * r * r * r);
        // Weak grain and old cracks can let go well below the typical stress.
        if stress < 0.6 * bending::COMPRESSION * treeparts::wood(p.shape, l).strength {
            // Wood that was cut or cracked before may hold by a few fibres.
            if !p.shape.grids.iter().any(|g| g.uid == uid) || Self::bears(&p, i, &Self::load(&p, i, at, eye, vigour(w))?)? > 1. { return None; }
        }
        Some(if matches!(wood, Wood::Tree(_)) && l.role != TreeRole::Trunk { "Break off" } else { "Break" })
    }
    pub fn offered(w: &World, eye: Eye) -> bool { Self::offer(w, eye, &w.forest.sight(eye)).is_some() }
    pub fn press(w: &mut World, eye: Eye) -> bool {
        if w.breaking.is_some() || w.housing.door_near(eye) || Actions::embedded(w, eye) >= 0 { return false; }
        let sight = w.forest.sight(eye);
        if Self::offer(w, eye, &sight).is_none() { return false; }
        let Some((wood, limb, at)) = Self::aim(w, eye, &sight) else { return false };
        let Some((place, span)) = Self::position(w, &wood, limb, at) else { return false };
        w.breaking = Some(Breaking { held: 0., start: eye, wood, limb, at, need: None, place, span, cracked: false });
        true
    }
    pub fn pending(&self) -> bool { self.held < HOLD }
    /// A tap still does what it always did to the same target.
    pub fn release(w: &mut World) {
        let Some(job) = w.breaking.take() else { return };
        if job.pending() { Actions::interact(w, job.start); }
    }
    pub fn cancel(w: &mut World) -> bool { w.breaking.take().is_some() }
    pub(crate) fn progress(&self) -> f32 { if self.pending() { self.held / HOLD } else { self.pull() } }
    pub(crate) fn hint(&self) -> String {
        if self.pending() { "Hold E   Break     Release   Take" } else if self.cracked { "Fibres tearing   Keep pulling" } else { "Bending" }.into()
    }
    pub(crate) fn inspect(&self) -> serde_json::Value {
        serde_json::json!({"pending":self.pending(),"pull":self.pull(),"needed":self.need,"cracked":self.cracked})
    }
    /// Share of the full pull that the hands have reached.
    fn pull(&self) -> f32 { smooth(0., 1., (self.held - HOLD) / RISE) }
    fn grip(&self, w: &World, eye: Eye) -> Option<Grip> {
        let p = Self::piece(w, &self.wood, Some(self.limb))?;
        Self::load(&p, p.shape.limbs.iter().position(|l| l.uid == self.limb)?, self.at, eye, vigour(w))
    }
    fn position(w: &World, wood: &Wood, limb: u32, at: V3) -> Option<(V3, (V3, V3))> {
        if let Wood::Worked(c) = wood { return Some((c.pose.point(at), (V3::ZERO, V3::ZERO))); }
        let p = Self::piece(w, wood, Some(limb))?;
        let l = p.shape.limbs.iter().find(|l| l.uid == limb)?;
        Some((p.frame.point(at), (l.a, l.b)))
    }
    /// The same limb must still be where the hands took hold of it. Someone
    /// else may have cut it shorter, taken it or dug the ground away.
    fn holding(&mut self, w: &World) -> bool {
        if let Wood::Loose(at) | Wood::Worked(at) = &mut self.wood {
            let Some(now) = w.survival.current(at) else { return false };
            *at = now;
        }
        Self::position(w, &self.wood, self.limb, self.at).is_some_and(|(p, span)| span == self.span && distance(p, self.place) < 0.12)
    }
    /// A full pull on this limb.
    fn load(p: &Piece, i: usize, at: V3, eye: Eye, vigour: f32) -> Option<Grip> {
        let (hold, push) = hands(p, i, at)?;
        let l = &p.shape.limbs[i];
        let axis = unit(l.b - l.a);
        // Pull towards the chest and down, square to the grain.
        let towards = inverse_direction(&p.frame, -eye.forward() - Y * 0.4);
        let side = towards - axis * dot(towards, axis);
        let side = if length_squared(side) > 0.02 { unit(side) } else { unit(cross(axis, inverse_direction(&p.frame, eye.right()))) };
        let moment = PULL * vigour * (push - hold);
        Some(Grip { limb: i as i32, hold, push, moment: cross(axis, side) * moment, energy: moment * FOLLOW })
    }
    /// Ask a copy of the held limb how much of the pull it can bear.
    fn measure(&self, w: &World, eye: Eye) -> Option<f32> {
        if let Wood::Worked(c) = &self.wood { return yields(c.object.as_ref()?, self.at.y, vigour(w)); }
        let grip = self.grip(w, eye)?;
        Self::bears(&Self::piece(w, &self.wood, Some(self.limb))?, grip.limb as usize, &grip)
    }
    fn bears(p: &Piece, i: usize, grip: &Grip) -> Option<f32> {
        let shape = p.shape;
        debug_assert_eq!(grip.limb as usize, i);
        let l = shape.limbs[grip.limb as usize];
        let mut copy = Mesh { tree_id: shape.tree_id, decay: shape.decay, v: shape.v[l.first as usize..(l.first + l.count) as usize].to_vec(),
            limbs: vec![TreeLimb { parent: -1, first: 0, ..l }], grids: shape.grids.iter().filter(|g| g.uid == l.uid).cloned().collect(), ..Default::default() };
        Some(1. / bending::strain(&mut copy, &Grip { limb: 0, ..*grip })?.demand.sqrt())
    }
    pub(crate) fn tick(w: &mut World, eye: Eye, dt: f32) {
        let Some(mut job) = w.breaking.take() else { return };
        if job.advance(w, eye, dt) { w.breaking = Some(job); }
    }
    fn advance(&mut self, w: &mut World, eye: Eye, dt: f32) -> bool {
        self.held += dt;
        if !Self::ready(w) || distance(eye.p, self.start.p) > 0.6 || !self.holding(w) { return false; }
        if self.pending() { return true; }
        let need = match self.need {
            Some(n) => n,
            None => {
                let Some(n) = self.measure(w, eye) else { return false };
                if !self.cracked { w.actions.sound(Cue::Twist); }
                self.need = Some(n);
                n
            }
        };
        let pull = self.pull();
        if pull >= need { return self.part(w, eye, pull); }
        if self.held < HOLD + PATIENCE { return true; }
        w.actions.flash_for(if self.cracked { "Cracked   Still holding" } else { "Too strong to break by hand" }, 1.3);
        false
    }
    /// The wood gives way at this pull. Returns whether the hands keep going.
    fn part(&mut self, w: &mut World, eye: Eye, pull: f32) -> bool {
        if let Wood::Worked(at) = &self.wood {
            let Some(a) = at.object.clone() else { return false };
            let Some((y, ..)) = brace(&a, self.at.y) else { return false };
            let halves = work::divide(&a, shaping::fracture(&a, &a.shape, Y, y, shaping::Method::Strike));
            if halves.len() != 2 || !w.survival.replace(at, None) { w.actions.flash_for("The wood holds", 1.); return false; }
            for half in halves {
                let pose = Frame { origin: at.pose.point(half.cell_origin - a.cell_origin), ..at.pose };
                w.housing.toss(half, pose, V3::ZERO, V3::ZERO, Mesh::default());
            }
            w.actions.sound(Cue::Chop);
            w.actions.flash_for("Snapped in two", 1.3);
            return false;
        }
        // A stick on the ground joins the loose timber once it is really bent.
        if let Wood::Loose(at) = &self.wood {
            let Some(obj) = at.object.clone() else { return false };
            if !w.survival.replace(at, None) { return false; }
            let body = Downwood { shape: obj.shape.clone(), pose: at.pose, grams: obj.grams, id: obj.id, record: Some(obj.clone()), resting: true, ..Default::default() };
            w.forest.wood.push(body);
            self.wood = Wood::Body(obj.id);
        }
        let Some(mut grip) = self.grip(w, eye) else { return false };
        (grip.moment, grip.energy) = (grip.moment * pull, grip.energy * pull);
        let (tree, body) = match &self.wood {
            Wood::Tree(i) => (Some(*i), None),
            Wood::Body(id) => (None, w.forest.wood.iter().position(|b| b.id == *id)),
            Wood::Loose(_) | Wood::Worked(_) => unreachable!(),
        };
        let snap = w.forest.snap(tree, body, &grip);
        self.need = None;
        match snap {
            Snap::Held => { w.actions.flash_for("The wood holds", 1.); false }
            Snap::Cracked => {
                if !self.cracked { w.actions.sound(Cue::Knock); }
                self.cracked = true;
                self.held < HOLD + PATIENCE
            }
            Snap::Broken(piece) => {
                w.actions.sound(Cue::Chop);
                let mut words = "Snapped in two";
                if let Some(mut piece) = piece {
                    words = "Broke off a piece";
                    // It is already in the hands. Only a heavy or bulky piece falls.
                    let own = treeparts::to_artifact(&piece.shape, piece.id).filter(|a| a.length <= 2.2 && a.grams <= 7000);
                    if own.is_some_and(|a| w.survival.inv.put(a)) { words = "Broke off a stick"; }
                    else { piece.wake(); w.forest.wood.push(*piece); w.forest.rebuild(false); }
                }
                w.actions.flash_for(words, 1.3);
                false
            }
        }
    }
}
fn inverse_direction(f: &Frame, d: V3) -> V3 { v3(dot(f.x, d), dot(f.y, d), dot(f.z, d)) }
