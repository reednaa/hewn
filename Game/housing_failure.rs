pub use crate::housing_damage::*;
pub use crate::housing_art::*;
use crate::plant_sweep::SweepHit;
use crate::world::{shaping, treeparts, wood, Downwood, FoliageTouch, Forest, WoodImpact};
use house_art::Member;
use crate::world::shaping::Frame;
use std::sync::Arc;

/// Damage travels through the actual fitted members. Once released, a post
/// or bough enters the same strained timber solver as a felled branch.
pub struct HouseFailure<'a> {
    pub drops: &'a mut HouseRelease,
    pub forest: &'a mut Forest,
    pub plan: &'a mut HousePlan,
    pub solids: &'a Mesh,
    pub members: &'a [Member],
    pub target: Member,
    pub hit: &'a WoodImpact,
    pub feedback: &'a mut String,
    pub released: i32,
    moved_wood: bool, roof_fell: bool, frame_fell: bool,
    root: Mesh,
}
impl<'a> HouseFailure<'a> {
    /// A side shoot can be removed without severing the shaft underneath.
    /// A plain stick's load-bearing path starts at its first branch and
    /// continues through its extensions. Sibling forks have their own path.
    pub fn shaft(shape: &Mesh, mut limb: i32) -> bool {
        if shape.limbs[limb as usize].role == TreeRole::Trunk { return true; }
        while limb > 0 && shape.limbs[limb as usize].role == TreeRole::Extension { limb = shape.limbs[limb as usize].parent; }
        limb == 0
    }
    #[allow(clippy::too_many_arguments)]
    pub fn new(drops: &'a mut HouseRelease, forest: &'a mut Forest, plan: &'a mut HousePlan, solids: &'a Mesh, members: &'a [Member],
               target: Member, hit: &'a WoodImpact, feedback: &'a mut String) -> HouseFailure<'a> {
        HouseFailure { drops, forest, plan, solids, members, target, hit, feedback, released: 0, moved_wood: false, roof_fell: false, frame_fell: false, root: Mesh::default() }
    }
    fn placement(&self, id: u64) -> Member { *self.members.iter().find(|m| m.id == id).expect("unplaced house member") }
    fn timber(&mut self, shape: Mesh, pose: Frame, share: f32, record: Option<ArtifactRef>) {
        let id = match &record {
            Some(a) => a.id,
            None => { self.forest.cuts += 1; specimen_id(shape.tree_id, 0x220000 + self.forest.cuts - 1) }
        };
        let mut body = Downwood { id, record, shape, pose, ..Default::default() };
        if body.wake() {
            if share > 0. {
                let hit = self.hit;
                let incoming = 2. * hit.energy / max(1.0e-6, hit.momentum);
                body.motion.receive_strike(&body.pose, hit.point, unit(hit.motion) * (hit.momentum * share), hit.energy * 0.22 * share, incoming);
            }
        } else { body.resting = true; }
        self.forest.wood.push(body);
        self.moved_wood = true;
        self.released += 1;
    }
    fn let_go(&mut self, a: ArtifactRef) {
        let (seat, hit) = (self.placement(a.id), self.hit);
        let direct = seat.id == self.target.id;
        if direct && !self.root.v.is_empty() {
            let root = std::mem::take(&mut self.root);
            self.timber(root, seat.pose, 0.23, None);
            return;
        }
        if a.shape.tree_id != 0 {
            self.timber(a.shape.clone(), seat.pose, if direct { 0.36 } else { 0. }, Some(a));
            return;
        }
        let (mut speed, mut spin) = (V3::ZERO, V3::ZERO);
        if direct {
            let kg = a.milligrams() as f32 * 1.0e-6;
            let limit = min(6.3, (0.27 * hit.energy / kg).sqrt());
            speed = unit(hit.motion) * min(limit, 0.34 * hit.momentum / kg);
            spin = cross(hit.point - seat.pose.origin, speed) / max(0.005, 0.22 * sq(a.length));
            if length_squared(spin) > sq(46.) { spin = unit(spin) * 46.; }
        }
        let mut wound = Mesh::default();
        if a.item == Item::Cord {
            // The binding is a bent article. Start from its actual wound
            // triangles, including the original colour and cross section.
            let f = &seat.pose;
            wound.v.extend(self.solids.v[seat.first as usize..seat.end as usize].iter().map(|v| {
                let n = shaping::normal(v);
                let mut w = *v;
                w.set_pos(shaping::inverse_point(f, v.pos()));
                w.face(v3(dot(n, f.x), dot(n, f.y), dot(n, f.z)));
                w
            }));
        }
        self.drops.toss(a, seat.pose, speed, spin, wound);
        self.released += 1;
    }
    /// A course weaves into the courses below it, and the two opposing
    /// bearing frames carry the roof. Side panels remain independent.
    fn peel(&mut self, slot: i32, first: i32) {
        while self.plan.stock[slot as usize].len() > first as usize {
            let a = self.plan.stock[slot as usize].pop().unwrap();
            self.let_go(a);
        }
    }
    fn unseat(&mut self, slot: i32, index: i32) {
        let ordinal = self.plan.ordinal(slot, index);
        let a = self.plan.stock[slot as usize].remove(index as usize);
        self.let_go(a);
        self.plan.lost[slot as usize] |= 1 << ordinal;
    }
    fn release_frame(&mut self, slot: i32) {
        if slot == 5 {
            if !self.plan.roof { return; }
            self.roof_fell = true;
            self.plan.roof = false;
        } else {
            let side = slot as usize - 1;
            if self.plan.panels[side] == HousePart::Empty { return; }
            if self.plan.bears_roof(side as i32) { self.release_frame(5); }
            self.plan.panels[side] = HousePart::Empty;
            self.plan.open[side] = false;
            self.frame_fell = true;
        }
        self.peel(slot, 0);
        self.plan.lost[slot as usize] = 0;
    }
    fn say(&mut self, text: impl Into<String>) { *self.feedback = text.into(); }
    fn support_loss(&mut self, slot: i32, index: i32, material: Item) {
        let kind = self.plan.part_at(slot);
        let base = self.plan.base_count(slot);
        if index >= base {
            self.peel(slot, base + 3 * ((index - base) / 3));
            self.say("Boughs unlashed");
            return;
        }
        if slot == 0 {
            let ordinal = self.plan.ordinal(0, index);
            self.unseat(0, index);
            if material == Item::Stone {
                // Each corner stone beds one end of two adjoining frames.
                let corner = ordinal - 2;
                self.release_frame(1 + corner);
                self.release_frame(1 + ((corner + 1) & 3));
            } else {
                // A sill runs across one side. The other sill and both
                // end frames still stand on their own stones.
                self.release_frame(if ordinal != 0 { 2 } else { 4 });
            }
            if self.plan.stock[0].is_empty() { for i in 1..=5 { self.release_frame(i); } }
            self.say("Footing dislodged");
        } else if material == Item::Log {
            self.release_frame(slot);
            self.say("Frame failed");
        } else {
            let knot = if kind == HousePart::Door { self.plan.fitted(slot, Item::Cord, 0).map_or(0, |c| c.id) } else { 0 };
            self.unseat(slot, index);
            if kind == HousePart::Door {
                let bars = (0..3).any(|i| self.plan.fitted(slot, Item::Stick, i).is_some());
                if knot == self.target.id || !bars {
                    for k in (3..self.plan.base_count(slot)).rev() { self.unseat(slot, k); }
                    self.plan.open[slot as usize - 1] = false;
                    self.say("Gate came off its hinge");
                } else if material == Item::Cord {
                    // The loose end of the spars no longer traps the stems.
                    for k in (3..self.plan.base_count(slot)).rev() {
                        if self.plan.stock[slot as usize][k as usize].item == Item::Fibre { self.unseat(slot, k); }
                    }
                    self.say("Gate binding torn loose");
                }
            }
            let bound = |p: &HousePlan, n: i32| (0..n).any(|i| p.fitted(slot, Item::Cord, i).is_some());
            if kind == HousePart::Wall && material == Item::Cord && !bound(self.plan, 2) {
                self.release_frame(slot);
                self.say("Both rail bindings lost");
            }
            if kind == HousePart::Roof && material == Item::Cord && !bound(self.plan, 3) { self.release_frame(5); }
            if self.feedback.is_empty() { self.say(format!("{} knocked loose", item_name(material))); }
        }
        if self.roof_fell { self.say(if self.frame_fell { "Bearing failed   Roof falling" } else { "Roof falling" }); }
    }

    fn foliage(&mut self, slot: i32, index: i32, face: i32) -> bool {
        let article = self.plan.stock[slot as usize][index as usize].clone();
        let (shape, hit) = (&article.shape, self.hit);
        let Some(limb) = shape.limbs.iter().position(|l| l.role == TreeRole::Foliage && face >= l.first as i32 && face < (l.first + l.count) as i32) else { return false };
        let it = &shape.limbs[limb];
        if it.milligrams() == 0 || hit.energy < it.milligrams() as f32 * 0.0000038 { return false; }
        let mut body = Downwood { pose: self.target.pose, shape: shape.clone(), id: article.id, ..Default::default() };
        if !body.wake() { return false; }
        body.leaves.torn = limb as i32;
        body.leaves.tear_impulse = unit(hit.motion) * (hit.momentum * 0.01);
        let contact = FoliageTouch { limb: limb as i32, pose: body.pose, hit: SweepHit { point: hit.point, ..Default::default() }, flight: V3::ZERO, spin: V3::ZERO, tear: true, bond: -1 };
        if let Some((mut leaf, _)) = crate::leaf_shear::botany::LeafShear::divide(&mut body.shape, contact.limb, &body.leaves, &contact) {
            leaf.velocity = unit(hit.motion) * min(3., 0.29 * length(hit.motion));
            leaf.omega = cross(hit.point - body.pose.point(it.a), leaf.velocity) * 4.;
            self.forest.debris.launch(leaf);
        } else if !Forest::release_leaves(&mut self.forest.debris, &mut body) { return false; }
        let mut after = Artifact::clone(&article);
        after.shape = body.shape;
        let mass = treeparts::milligrams(&after.shape);
        after.set_mass(mass);
        self.plan.stock[slot as usize][index as usize] = Arc::new(after);
        self.say("Leaf torn loose");
        true
    }
    fn wood_hit(&mut self, slot: i32, index: i32) -> bool {
        let article = self.plan.stock[slot as usize][index as usize].clone();
        let f = self.target.pose;
        let mut local = self.hit.local(&f);
        local.face = self.hit.face - self.target.first;
        let limb = wood::selected_limb(&article.shape, local.face);
        if limb < 0 { return self.foliage(slot, index, local.face); }
        let mut after = Artifact::clone(&article);
        let gravity = v3(f.x.y, f.y.y, f.z.y) * -9.81;
        // The edge still does work at the point it touches. Only a share
        // of the transverse shock flexes this member. The other fitted
        // members react at their seats. Opposing frames share the roof.
        if article.item == Item::Log && Self::shaft(&after.shape, limb) {
            let mut attached = stock_milligrams(&self.plan.stock[slot as usize]) as f32 * 1.0e-6;
            if slot > 0 && slot < 5 && self.plan.bears_roof(slot - 1) { attached += 0.5 * stock_milligrams(&self.plan.stock[5]) as f32 * 1.0e-6; }
            let kg = article.milligrams() as f32 * 1.0e-6;
            local.momentum *= kg / max(kg, attached);
        }
        let mut result = wood::fracture(&mut after.shape, &local, gravity, false);
        if result.limb < 0 || (!result.separated && result.removed.is_empty()) { return false; }
        let primary = Self::shaft(&after.shape, limb);
        let uid = after.shape.limbs[limb as usize].uid;
        let mut distal = Mesh::default();
        let free = result.separated && wood::detach(&mut after.shape, &result, &mut distal);
        if !free && result.removed.is_empty() { return false; }
        // Do not modify any owner until both the remaining skin and all
        // liberated material have passed the mass and topology checks.
        let remaining = Downwood::weigh(&after.shape);
        if !treeparts::valid(&after.shape) || remaining <= 0 || (free && (!treeparts::valid(&distal) || Downwood::weigh(&distal) <= 0))
            || article.milligrams() != treeparts::milligrams(&after.shape) + treeparts::milligrams(&distal) + result.grams as i64 * 1000 { return false; }
        let tree = after.shape.tree_id;
        Forest::eject(&mut self.forest.debris, &mut self.forest.chips, &mut result, self.hit, &f, tree, uid);
        if free {
            self.timber(distal, f, 0.45, None);
            if primary {
                self.root = after.shape;
                self.support_loss(slot, index, article.item);
                return true;
            }
        }
        let mass = treeparts::milligrams(&after.shape);
        after.set_mass(mass);
        self.plan.stock[slot as usize][index as usize] = Arc::new(after);
        self.say(if free { "Side branch separated".into() } else { format!("Timber cut   {} g loose", result.grams) });
        true
    }
    pub fn run(&mut self) -> bool {
        let (slot, hit) = (self.target.slot, self.hit);
        let group = &self.plan.stock[slot as usize];
        let Some(index) = group.iter().position(|a| a.id == self.target.id) else { return false };
        let (a, index) = (&group[index], index as i32);
        if a.shape.tree_id != 0 {
            if !self.wood_hit(slot, index) { return false; }
        } else {
            let incidence = if length_squared(hit.normal) > 0.5 { dot(unit(hit.motion), hit.normal).abs() } else { 1. };
            let work = hit.energy * sq(incidence);
            let resistance = if a.item == Item::Stone { a.milligrams() as f32 * 1.0e-6 * 9.81 * (0.051 + 0.86 * a.diameter) }
                else { sq(a.diameter) * (0.12 + 0.88 * a.flex) * if a.item == Item::Cord { 2730. } else { 355. * treeparts::timber(&a.shape).strength } };
            if work < resistance { return false; }
            let item = a.item;
            self.support_loss(slot, index, item);
        }
        if self.moved_wood { self.forest.rebuild(false); }
        true
    }
}
