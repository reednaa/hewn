pub use crate::forage_site::*;
pub use crate::inventory::*;
pub use crate::resource_geometry::*;
pub use crate::storage_art::*;
use crate::housing_stock::with_bag;
use crate::world::{shaping::Frame, WoodImpact, World, Extent};
use std::sync::{Arc, LazyLock};

/// Operations named after a world take the player's own pack. Variants
/// ending in `_with` take any other inventory.
#[derive(Clone, Default)]
pub struct Storage {
    pub expanded: bool,
    /// Size of the land that it stands on.
    pub extent: Extent,
    pub baskets: Vec<Basket>,
    pub mesh: Mesh,
    pub revision: i32,
    pub feedback: String,
    geometry: ResourceGeometry,
    slopes: Vec<V2>,
    /// Revisions of the bed and floors the baskets were last seated on.
    seated: Option<(i32, i32)>,
}
static BILL: LazyLock<Cost> = LazyLock::new(|| [(Item::Stick, 4), (Item::Fibre, 8), (Item::Cord, 2)].map(|(item, n)| Stack::new(item, n)).to_vec());

fn surface(w: &World, p: V2) -> f32 { forage::floor(w, p, w.ground(p.x, p.y)) }
fn visible(w: &World, from: V3, to: V3) -> bool { !w.survival.trace(from, to, &mut { V3::ZERO }) && forage::clear_sight(w, from, to) }
fn stamp(w: &World) -> (i32, i32) { (w.bed.revision, w.housing.footprint_revision) }

impl Storage {
    pub const CAPACITY: i32 = Basket::CAPACITY;
    pub const REACH: f32 = 2.72;
    pub fn cost() -> &'static Cost { &BILL }

    fn lend<T>(w: &mut World, run: impl FnOnce(&mut Storage, &mut World) -> T) -> T {
        let mut s = std::mem::take(&mut w.storage);
        let result = run(&mut s, w);
        w.storage = s;
        result
    }
    fn fail(&mut self, note: &str) -> bool { self.feedback = note.into(); false }
    fn inside(&self, p: V2) -> bool {
        if self.expanded { return self.extent.inside(p, 0.42); }
        p.x.abs() <= 17.58 && p.y >= -1.28 && p.y <= 21.58
    }
    pub fn valid(&self, id: i32) -> bool { id >= 0 && (id as usize) < self.baskets.len() }
    pub fn focus(&self, id: i32) -> V3 { if self.valid(id) { self.baskets[id as usize].p + Y * 0.284 } else { V3::ZERO } }
    /// The basket with the lowest score, or -1.
    fn pick(&self, score: impl Fn(V3) -> Option<f32>) -> i32 {
        (0..self.baskets.len() as i32).filter_map(|i| Some((i, score(self.focus(i))?))).min_by(|a, b| a.1.total_cmp(&b.1)).map_or(-1, |b| b.0)
    }
    pub fn nearest(&self, p: V3) -> i32 { self.pick(|q| Some(distance_squared(p, q))) }
    /// The basket in view, whether or not something stands in between.
    pub fn aimed(&self, eye: Eye) -> i32 {
        let front = eye.forward();
        self.pick(|q| {
            let d = distance(q, eye.p);
            let score = 1. - dot(q - eye.p, front) / d + 0.009 * d;
            ((0.001..=Self::REACH).contains(&d) && score < 0.206).then_some(score)
        })
    }
    pub fn target(w: &World, eye: Eye) -> i32 { w.storage.reachable(w, eye) }
    fn reachable(&self, w: &World, eye: Eye) -> i32 {
        let id = self.aimed(eye);
        if self.valid(id) && visible(w, eye.p, self.focus(id)) { id } else { -1 }
    }
    pub fn approach(w: &World, id: i32) -> Eye {
        if !w.storage.valid(id) { return w.camera(0.); }
        let q = w.storage.focus(id);
        let (mut best, mut choice) = (f32::INFINITY, Eye::default());
        for d in [1.34f32, 0.88] {
            for k in 0..16 {
                let (sin, cos) = (TAU * k as f32 / 16.).sin_cos();
                let p = q.xz() + v2(sin, cos) * d;
                let mut e = Eye::at(up(p, surface(w, p) + 1.58));
                e.look_at(q);
                let mut score = 0.006 * k as f32 + (e.p.y - q.y - 1.296).abs() + 0.31 * (1.34 - d);
                if Self::target(w, e) != id { score += 10.; }
                score += 5. * w.trunks.iter().filter(|t| distance(t.p, p) < t.radius + 0.24).count() as f32;
                if score < best { best = score; choice = e; }
            }
        }
        choice
    }

    /// Look farther down for a close placement. Looking shallow still places
    /// the basket within the same reach used for retrieval and dismantling.
    pub fn site(eye: Eye) -> V2 { eye.p.xz() + v2(eye.yaw.sin(), -eye.yaw.cos()) * clamp(1.47 + (eye.pitch + 0.65), 0.875, 1.854) }

    /// The ground height at a free and level site, or what is in the way.
    fn survey(&self, w: &World, eye: Eye, p: V2) -> Result<f32, &'static str> {
        const R: f32 = Basket::RADIUS;
        let near = |q: V2, reach: f32| distance(q, p) < reach;
        if !self.inside(p) { return Err("Place the basket inside the valley"); }
        if w.home.marked() && near(w.home.position(), R + 0.35) { return Err("Leave room for the wind spindle"); }
        if !w.housing.fits_basket(p, R) { return Err("Keep doorways, steps and walls clear"); }
        if self.baskets.iter().any(|b| near(b.p.xz(), 2. * R + 0.04)) { return Err("Move away from the other basket"); }
        if w.trunks.iter().any(|t| near(t.p, t.radius + R)) { return Err("Move away from the trunk"); }
        if w.survival.nodes.iter().any(|n| n.count() > 0 && !n.flush() && near(n.p.xz(), n.radius() + R)) { return Err("Gather or move the material here first"); }
        let h = surface(w, p);
        let (mut lo, mut hi) = (h, h);
        for j in 0..8 {
            let y = surface(w, p + radial(TAU * j as f32 / 8.).xz() * 0.232);
            lo = min(lo, y);
            hi = max(hi, y);
        }
        let wet = if self.expanded { w.water.height(p) > lo + 0.015 } else { lo < 0.068 };
        if !h.is_finite() || wet { return Err("Choose dry ground for the basket"); }
        if hi - lo > 0.248 { return Err("Find a flatter spot for the basket"); }
        let focus = up(p, h) + Y * 0.284;
        if distance(focus, eye.p) > Self::REACH || !visible(w, eye.p, focus) { return Err("Place the basket within clear reach"); }
        Ok(h)
    }
    pub fn create(w: &mut World, eye: Eye) -> bool {
        match Self::ribs(&w.survival.inv) {
            Ok(cut) if cut.cuts() => crate::cutting::work_with(w, cut, |w| with_bag(w, |w, inv| Self::create_with(w, eye, inv))),
            Err(why) if !why.is_empty() => Self::lend(w, |s, _| s.fail(why)),
            _ => with_bag(w, |w, inv| Self::create_with(w, eye, inv)),
        }
    }
    /// The first four sticks make the ribs, if they bend far enough. Others
    /// are cut to length.
    fn ribs(inv: &Inventory) -> Result<crate::cutting::Outfit, &'static str> {
        use crate::cutting::{outfit, Outfit, Purpose};
        let sticks: Stock = inv.of(Item::Stick).into_iter().take(4).collect();
        if sticks.len() == 4 && basket_art::dimensions(&sticks).fits() { return Ok(Outfit::default()); }
        let keep: Vec<u64> = sticks.iter().filter(|a| Purpose::Rib.fits(a)).map(|a| a.id).collect();
        let mut next = outfit(inv, &[], &[(Purpose::Rib, 4 - keep.len() as i32)], &keep, None)?;
        for id in keep { next.inv.prefer(id); }
        Ok(next)
    }
    /// What a basket would use up, with the ribs cut to length.
    pub fn supplies(inv: &Inventory) -> Stock {
        match Self::ribs(inv) { Ok(cut) if cut.cuts() => cut.inv.stock().to_vec(), _ => inv.stock().to_vec() }
    }
    /// Whether the pack holds a basket, with any wood that has to be cut.
    pub fn ready(inv: &Inventory) -> bool {
        match Self::ribs(inv) { Ok(cut) if cut.cuts() => cut.inv.has_cost(Self::cost()), _ => inv.has_cost(Self::cost()) }
    }
    pub fn create_with(w: &mut World, eye: Eye, inv: &mut Inventory) -> bool {
        Self::lend(w, |s, w| {
            if !inv.has_cost(Self::cost()) { return s.fail("Basket needs 4 sticks, 8 fibre and 2 cord"); }
            let p = Self::site(eye);
            let h = match s.survey(w, eye, p) { Ok(h) => h, Err(why) => return s.fail(why) };
            let mut after = inv.clone();
            let mut frame = Stock::new();
            if !after.extract(Self::cost(), &mut frame) { return s.fail("Check your materials"); }
            if !basket_art::dimensions(&frame).fits() { return s.fail("Choose long, slender sticks for the ribs"); }
            *inv = after;
            s.baskets.push(Basket { p: up(p, h), yaw: eye.yaw, frame, ..Default::default() });
            s.settle(w, true);
            s.feedback = "Wove a storage basket".into();
            true
        })
    }

    /// Put a specimen first in line for withdrawal.
    pub fn prefer(&mut self, id: i32, specimen: u64) -> bool {
        if !self.valid(id) { return false; }
        let stock = &mut self.baskets[id as usize].contents;
        let Some(i) = stock.iter().position(|a| a.id == specimen) else { return false };
        stock[..=i].rotate_right(1);
        true
    }
    /// Bulk transfer is a prefix of the selection order, measured using each
    /// actual mass. The selected object is never skipped to make another fit.
    pub fn transfer_limit(&self, id: i32, inv: &Inventory, item: Item, deposit: bool) -> i32 {
        if !self.valid(id) || !valid_item(item) { return 0; }
        let b = &self.baskets[id as usize];
        let mut trial = inv.clone();
        if !deposit { return b.contents.iter().filter(|a| a.item == item).take_while(|a| trial.put((*a).clone())).count() as i32; }
        let mut free = basket_art::limit(b) as i64 * 1000 - stock_milligrams(&b.contents);
        let mut packing = b.pockets.packing.clone();
        inv.of(item).iter().take_while(|a| {
            free -= a.milligrams();
            free >= 0 && Basket::accepts(a) && !(item == Item::Pack && inv.grams() - a.grams > Inventory::HAND_CAPACITY)
                && trial.take_id(a.id).is_some() && packing.place(a, true)
        }).count() as i32
    }
    /// A transfer always moves its entire requested quantity. Positive counts
    /// deposit from the pack, negative counts withdraw from this basket.
    /// `specimen` picks one particular object, or zero for the first ones.
    pub fn shift(&mut self, id: i32, inv: &mut Inventory, item: Item, signed_quantity: i32, specimen: u64) -> bool {
        match self.transfer(id, inv, item, signed_quantity, specimen) {
            Ok(count) => {
                self.feedback = format!("{} {count} {}", if signed_quantity > 0 { "Stored" } else { "Took" }, item_label(item, count));
                self.redraw(id as usize);
                true
            }
            Err(why) => self.fail(why),
        }
    }
    fn transfer(&mut self, id: i32, inv: &mut Inventory, item: Item, quantity: i32, specimen: u64) -> Result<i32, &'static str> {
        if !self.valid(id) || !valid_item(item) { return Err("Choose a basket and an item"); }
        let b = &mut self.baskets[id as usize];
        let n = quantity.unsigned_abs() as usize;
        if n == 0 { return Err("No items fit this transfer"); }
        if quantity > 0 {
            if !inv.has(item, quantity) { return Err("Too few in your pack"); }
            let mut trial = inv.clone();
            let chosen = if specimen != 0 {
                trial.take_id(specimen).filter(|a| n == 1 && a.item == item).map(|a| vec![a]).ok_or("Check your selection and carrying weight")?
            } else {
                let mut chosen = Stock::new();
                if !trial.extract(&[Stack::new(item, quantity)], &mut chosen) { return Err("Lighten your pack before storing it"); }
                chosen
            };
            if !chosen.iter().all(|a| Basket::accepts(a)) { return Err("This timber is too long for a basket"); }
            if stock_milligrams(&chosen) + stock_milligrams(&b.contents) > basket_art::limit(b) as i64 * 1000 { return Err("No room in this basket"); }
            let mut packed = b.contents.clone();
            if !append_stock(&mut packed, &chosen) { return Err("Already stored"); }
            if !b.pockets.packing.reconcile(&packed, true) { return Err("No space in this basket"); }
            b.contents = packed;
            *inv = trial;
        } else {
            if n > b.count(item) as usize { return Err("Too few in this basket"); }
            let mut left = n;
            let (chosen, remaining): (Stock, Stock) = b.contents.iter().cloned().partition(|a| {
                let take = a.item == item && left > 0 && (specimen == 0 || a.id == specimen);
                left -= take as usize;
                take
            });
            if left != 0 || (specimen != 0 && n != 1) { return Err("Check your selection"); }
            if !inv.put_stock(&chosen) { return Err(if item == Item::Pack && inv.has(item, 1) { "Frame pack already worn" } else { "No carrying room" }); }
            b.contents = remaining;
            b.pockets.packing.reconcile(&b.contents, true);
        }
        Ok(n as i32)
    }

    pub fn dismantle(w: &mut World, eye: Eye) -> bool { with_bag(w, |w, inv| Self::dismantle_with(w, eye, inv)) }
    pub fn dismantle_with(w: &mut World, eye: Eye, inv: &mut Inventory) -> bool {
        Self::lend(w, |s, w| {
            let id = s.reachable(w, eye);
            if !s.valid(id) { return s.fail("Look at a nearby basket"); }
            let b = &s.baskets[id as usize];
            if !b.is_empty() { return s.fail("Empty the basket first"); }
            if !inv.put_stock(&b.frame) { return s.fail("Make room for the basket materials"); }
            s.baskets.remove(id as usize);
            s.settle(w, true);
            s.feedback = "Recovered sticks, fibre and cord".into();
            true
        })
    }

    fn check(&self, saved: &[Basket]) -> Result<(), &'static str> {
        let mut known = Stock::new();
        for (i, b) in saved.iter().enumerate() {
            if !self.inside(b.p.xz()) || !b.p.y.is_finite() || !b.yaw.is_finite() || stock_milligrams(&b.contents) > basket_art::limit(b) as i64 * 1000 {
                return Err("Invalid basket contents or placement");
            }
            if stock_cost(&b.frame) != *Self::cost() || !append_stock(&mut known, &b.frame) || !append_stock(&mut known, &b.contents)
                || !basket_art::dimensions(&b.frame).fits() { return Err("Missing or repeated basket materials"); }
            if !b.contents.iter().all(|a| Basket::accepts(a)) { return Err("Oversized basket contents"); }
            if saved[..i].iter().any(|a| distance(a.p.xz(), b.p.xz()) < 2. * Basket::RADIUS) { return Err("Overlapping baskets"); }
        }
        Ok(())
    }
    /// Validate and seat the given baskets. Also works on storage apart from
    /// the world's own. Nothing changes if they are refused.
    pub fn restore_from(&mut self, w: &World, saved: Vec<Basket>) -> bool {
        if let Err(why) = self.check(&saved) { return self.fail(why); }
        self.baskets = saved;
        self.settle(w, true);
        self.feedback.clear();
        true
    }
    /// Validate and seat the baskets already present, as after loading them.
    pub fn restore(w: &mut World) -> bool {
        Self::lend(w, |s, w| {
            if let Err(why) = s.check(&s.baskets) { return s.fail(why); }
            s.settle(w, true);
            s.feedback.clear();
            true
        })
    }
    pub fn update(w: &mut World) {
        if w.storage.seated != Some(stamp(w)) || w.storage.slopes.len() != w.storage.baskets.len() { Self::lend(w, |s, w| s.settle(w, false)); }
    }

    /// Trace a struck triangle back to one rib, strand or piece of cargo.
    /// Contents are independent bodies. Failure of the tensioned weave
    /// releases all original components at their current mounted positions.
    pub fn impact(w: &mut World, hit: &WoodImpact, mut launch: impl FnMut(&mut World, ArtifactRef, Frame, f32)) -> bool {
        if !w.storage.valid(hit.source) { return false; }
        Self::lend(w, |s, w| {
            let id = hit.source as usize;
            let face = hit.face - s.geometry.first(hit.source);
            let parts = basket_art::emit(&mut Mesh::default(), &s.baskets[id], s.slopes[id]);
            let Some(p) = parts.iter().find(|p| (p.first..p.end).contains(&face)) else { return false };
            let work = hit.energy * sq(saturate(-dot(unit(hit.motion), hit.normal)));
            let a = &p.object;
            if !p.bound {
                if work < a.grams as f32 * 0.00065 { return false; }
                launch(w, a.clone(), p.pose, work * 0.19);
                s.baskets[id].contents.retain(|b| !Arc::ptr_eq(a, b));
                s.redraw(id);
                s.feedback = format!("Knocked {} out of the basket", item_name(a.item));
                return true;
            }
            // A woven strand follows a curved path. Map the contacted
            // triangle back to a point on the unrolled constituent.
            let u = (face - p.first) as f32 / (p.end - p.first) as f32;
            let mut local = WoodImpact { face: face - p.first, ..hit.clone() };
            local.point = p.pose.point(Y * ((u - 0.5) * a.length * 0.92));
            if let Some(mut r) = crate::fracture::strike(a, p.pose, &local, (hit.span * hit.thickness).max(0.00001)) {
                s.feedback = r.message.into();
                if r.pieces.len() == 1 {
                    let Some(old) = s.baskets[id].frame.iter_mut().find(|b| b.id == a.id) else { return false };
                    *old = r.pieces.pop().unwrap().0;
                    s.redraw(id);
                    return true;
                }
                let broken = a.id;
                let total = stock_milligrams(&s.baskets[id].frame) + stock_milligrams(&s.baskets[id].contents);
                r.pieces.extend(parts.into_iter().filter(|p| p.object.id != broken).map(|p| (p.object, p.pose)));
                for (piece, pose) in r.pieces {
                    let energy = (work - r.spent).max(0.) * 0.12 * piece.milligrams() as f32 / total as f32;
                    launch(w, piece, pose, energy);
                }
                s.baskets.remove(id);
                s.settle(w, true);
                return true;
            }
            let strain = match a.item {
                Item::Stick => sq(a.diameter) * 10200.,
                Item::Cord => 1.72 + 0.006 * a.grams as f32,
                _ => 0.38 + 0.01 * a.grams as f32,
            };
            if work < strain { return false; }
            let total: i32 = parts.iter().map(|p| p.object.grams).sum();
            let count = parts.len();
            for p in parts {
                let energy = (work - strain) * 0.12 * p.object.grams as f32 / total as f32;
                launch(w, p.object, p.pose, energy);
            }
            s.baskets.remove(id);
            s.settle(w, true);
            s.feedback = format!("Basket split   {count} loose parts");
            true
        })
    }

    /// `visit(id, first, end)` vertex ranges that may touch the box.
    pub fn in_reach(&self, lo: V3, hi: V3, visit: impl FnMut(i32, i32, i32)) { self.geometry.overlaps(&self.mesh, lo, hi, visit); }
    pub fn trace(&self, from: V3, to: V3) -> Option<V3> { self.geometry.trace(&self.mesh, from, to) }

    /// Push a walking player out of every basket.
    pub fn constrain(&self, mut p: V2, previous: V2) -> V2 {
        const LIMIT: f32 = Basket::RADIUS + 0.206;
        for b in &self.baskets {
            let mut offset = p - b.p.xz();
            if length_squared(offset) >= sq(LIMIT) { continue; }
            if length_squared(offset) < 1.0e-8 { offset = previous - b.p.xz(); }
            if length_squared(offset) < 1.0e-8 { offset = v2(1., 0.); }
            p = b.p.xz() + normalize(offset) * LIMIT;
        }
        p
    }

    fn settle(&mut self, w: &World, force: bool) {
        let force = force || self.slopes.len() != self.baskets.len();
        self.slopes.resize(self.baskets.len(), V2::ZERO);
        const D: f32 = 0.205;
        for i in 0..self.baskets.len() {
            let p = self.baskets[i].p.xz();
            let h = surface(w, p);
            let rise = |d: V2| clamp((surface(w, p + d) - surface(w, p - d)) / (2. * D), -0.51, 0.51);
            let gradient = v2(rise(v2(D, 0.)), rise(v2(0., D)));
            if force || (self.baskets[i].p.y - h).abs() > 0.001 || distance(gradient, self.slopes[i]) > 0.003 {
                self.baskets[i].p.y = h;
                self.slopes[i] = gradient;
                if !force { self.redraw(i); }
            }
        }
        self.seated = Some(stamp(w));
        if force {
            self.geometry.clear(&mut self.mesh);
            for (b, &slope) in self.baskets.iter().zip(&self.slopes) { self.geometry.append(&mut self.mesh, true, |out| { basket_art::emit(out, b, slope); }); }
            self.revision += 1;
        }
    }
    fn redraw(&mut self, i: usize) {
        let (b, slope) = (&self.baskets[i], self.slopes[i]);
        self.geometry.replace(&mut self.mesh, i, |out| { basket_art::emit(out, b, slope); });
        self.revision += 1;
    }
}
