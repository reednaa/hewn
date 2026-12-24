pub use crate::forest::*;
use crate::world::World;
use shaping::Frame;

/// Where a person can take up and put down articles.
pub trait HaulWorld: ForestWorld {
    fn inventory(&self) -> &Inventory;
    fn inventory_mut(&mut self) -> &mut Inventory;
    fn floor(&self, p: V2) -> f32 { self.ground(p.x, p.y) }
    /// Take the article out of the inventory and lay it on the ground.
    fn discard(&mut self, _p: V3, _id: u64, _direction: V2) -> bool { false }
}

/// Hauling is a change of custody. Only the transform is mutable while a
/// section is being pulled. The immutable local mesh is also what a builder
/// receives and what a later release places back in the scene.
#[derive(Clone, Copy, Default, Debug)]
pub struct Hauling { pub id: u64, pub pose: Frame, pub last: V2, pub grip: f32 }
impl Hauling {
    pub fn attach(&mut self, object: &Artifact, frame: &Frame, hand: V3) {
        let reach = 0.48 * object.length;
        *self = Hauling { id: object.id, pose: *frame, last: hand.xz(), grip: clamp(dot(hand - frame.origin, frame.y), -reach, reach) };
    }
    /// Hold on to what is left of the load after a part was cut off. `place`
    /// is where the rest lay in it.
    pub fn shorten(&mut self, object: &Artifact, place: &Frame) {
        let hand = self.pose.point(Y * self.grip);
        let (pose, last) = (shaping::combined(&self.pose, place), self.last);
        self.attach(object, &pose, hand);
        self.last = last;
    }
    /// Height of the origin at which the object rests on its supports.
    fn base<W: TimberWorld + ?Sized>(w: &W, object: &Artifact, mut pose: Frame) -> f32 {
        let mut rise = f32::NEG_INFINITY;
        pose.origin.y = 0.;
        let mut contact = |local: V3, r: f32| {
            let p = pose.point(local);
            rise = max(rise, wood_support(w, p.x, p.z) + r - p.y);
        };
        if object.shape.limbs.is_empty() {
            for k in -7..=7 { contact(Y * (object.length * k as f32 / 14.), 0.51 * object.diameter); }
        }
        for limb in object.shape.limbs.iter().filter(|l| l.role != TreeRole::Root && l.role != TreeRole::Foliage) {
            let n = clamp((distance(limb.a, limb.b) / 0.32) as i32, 1, 36);
            for j in 0..=n {
                let t = j as f32 / n as f32;
                contact(blend(limb.a, limb.b, t), 0.91 * blend(limb.r0, limb.r1, t));
            }
        }
        if rise.is_finite() { rise } else { w.ground(pose.origin.x, pose.origin.z) }
    }
    pub fn follow<W: HaulWorld + ?Sized>(&mut self, w: &W, eye: Eye) {
        let Some(object) = w.inventory().hauled() else { self.id = 0; return };
        if self.id != object.id {
            // A dismantled beam leaves the frame beside the player.
            let f = cross(Y, eye.right());
            let mut next = shaping::along_ref(eye.p + f * (0.75 + 0.5 * object.length) + eye.right() * 0.39, f, eye.right());
            next.origin.y = Self::base(w, &object, next);
            self.attach(&object, &next, eye.p);
            return;
        }
        let travel = eye.p.xz() - self.last;
        if length_squared(travel) < 1.0e-10 { return; }
        self.last = eye.p.xz();
        let mut q = self.pose;
        // The near end moves first. The rest trails behind, with a yaw
        // torque proportional to the lever arm of the point of purchase.
        let held = q.point(Y * self.grip);
        let r2 = max(0.009, sq(object.length) / 12. + sq(self.grip));
        let turn = clamp(self.grip * (travel.x * q.y.z - travel.y * q.y.x) / r2, -0.15, 0.15);
        let (s, c) = turn.sin_cos();
        let yaw = |a: V3| v3(c * a.x + s * a.z, a.y, c * a.z - s * a.x);
        q.y = unit(yaw(q.y));
        q.z = unit(cross(yaw(q.x), q.y));
        q.x = unit(cross(q.y, q.z));
        q.origin = held + up(travel, 0.) - q.y * self.grip;
        q.origin.y = Self::base(w, &object, q);
        self.pose = q;
    }
    pub fn release<W: HaulWorld + ?Sized>(&mut self, w: &mut W) -> bool {
        let Some(object) = w.inventory().hauled().filter(|o| o.id == self.id) else { return false };
        if object.shape.tree_id == 0 {
            let dir = self.pose.y.xz();
            let dir = if length_squared(dir) < 1.0e-6 { v2(1., 0.) } else { normalize(dir) };
            let site = self.pose.origin.xz();
            let p = up(site, w.floor(site));
            if !w.discard(p, self.id, dir) { return false; }
        } else {
            if !w.inventory_mut().release_haul(&mut Stock::new()) { return false; }
            let forest = w.forest_mut();
            forest.wood.push(Downwood { pose: self.pose, shape: object.shape.clone(), grams: object.grams, id: object.id,
                resting: true, record: Some(object), ..Default::default() });
            forest.rebuild(false);
        }
        self.id = 0;
        true
    }
    pub fn draw(&self, mesh: &mut Mesh, inv: &Inventory, look: Option<crate::slicing::Look>) {
        if let Some(object) = inv.hauled().filter(|o| o.id == self.id) { crate::opened::object(look, mesh, &object, &self.pose); }
    }
}

/// The part of the world that loose timber can touch, without the lazily
/// indexed structures. Workers may share it.
#[derive(Clone, Copy)]
pub struct Surroundings<'a> { w: &'a crate::landscape::Landscape, bed: &'a Bed, stone: &'a StoneContact, cells: &'a [i32], whole: &'a [bool], mask: &'a [V2], deck: Option<f32> }
impl<'a> Surroundings<'a> {
    pub fn new(w: &'a World) -> Self {
        Surroundings { w: &w.base, bed: &w.bed, stone: &w.stone_contact, cells: &w.anchor_cells, whole: &w.anchor_stone, mask: &w.support_mask, deck: w.room.map(|r| r.deck.y) }
    }
}
impl TimberWorld for Surroundings<'_> {
    fn surface_ceiling(&self, p: V2, radius: f32) -> Option<f32> { if self.deck.is_some() { return self.deck; } self.bed.ceiling(p, radius) }
    #[inline] fn ground(&self, x: f32, z: f32) -> f32 {
        let p = v2(x, z);
        if let Some(deck) = self.deck { return deck; }
        if self.w.terrain.is_some() { return self.bed.ground(p); }
        let k = self.bed.at(p);
        if k < 0 { self.w.height(x, z) } else { self.bed.sample(k, p) }
    }
    #[inline] fn stone_contact(&self) -> Option<&StoneContact> { Some(self.stone) }
    #[inline] fn anchor_shift(&self, anchor: u32) -> f32 {
        let k = anchor as usize - 1;
        let Some(&id) = self.cells.get(k) else { return 0. };
        if self.whole[k] { self.bed.cells[id as usize].offset() } else { self.mask.get(id as usize).unwrap_or_else(|| &self.bed.supports[id as usize]).x }
    }
}
impl TimberWorld for World {
    fn surface_ceiling(&self, p: V2, radius: f32) -> Option<f32> {
        if !self.machines.all.is_empty() { return None; }
        if let Some(r) = self.room { return Some(r.deck.y); }
        if !self.housing.solids.v.is_empty() { return None; }
        self.bed.ceiling(p, radius)
    }
    #[inline] fn ground(&self, x: f32, z: f32) -> f32 { Surroundings::new(self).ground(x, z) }
    #[inline] fn stone_contact(&self) -> Option<&StoneContact> { Some(&self.stone_contact) }
    #[inline] fn anchor_shift(&self, anchor: u32) -> f32 { Surroundings::new(self).anchor_shift(anchor) }
    fn timber_solids(&self, p: V3, radius: f32, add: &mut dyn FnMut(V3, V3, f32, i32)) { World::timber_solids(self, p, radius, add) }
}
impl DebrisWorld for World {
    type Still<'a> = Surroundings<'a>;
    fn still(&self) -> Surroundings<'_> { Surroundings::new(self) }
    fn wind_clock(&self) -> Option<f32> { Some(self.meadow.clock) }
    fn bed_revision(&self) -> Option<i32> { Some(self.bed.revision) }
    fn soil(&self) -> Option<&Bed> { Some(&self.bed) }
}
impl ForestWorld for World {
    fn forest(&self) -> &Forest { &self.forest }
    fn forest_mut(&mut self) -> &mut Forest { &mut self.forest }
    fn parallel_surfaces(&self) -> Option<i32> {
        (self.housing.solids.v.is_empty() && self.machines.all.is_empty()).then_some(self.rock_revision)
    }
    fn housing_revision(&self) -> i32 { self.housing.revision }
    fn soil_mut(&mut self) -> Option<&mut Bed> { Some(&mut self.bed) }
    fn timber_house(&mut self, hit: &TimberStrike, face: i32) { World::timber_house(self, hit, face) }
    fn timber_contact(&mut self, hit: &TimberStrike, rock: bool) { World::timber_contact(self, hit, rock) }
}
impl HaulWorld for World {
    fn inventory(&self) -> &Inventory { &self.survival.inv }
    fn inventory_mut(&mut self) -> &mut Inventory { &mut self.survival.inv }
    fn floor(&self, p: V2) -> f32 { World::floor(self, p) }
    fn discard(&mut self, p: V3, id: u64, direction: V2) -> bool { self.survival.discard_id(p, id, direction) }
}
