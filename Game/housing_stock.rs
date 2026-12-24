pub use crate::housing_parts::*;
use crate::cutting::{Outfit, Purpose};
use crate::world::{shaping, Downwood, World};
use std::sync::Arc;

/// Lend the player's own inventory to an operation which also needs the
/// world that owns it.
pub fn with_bag<R>(w: &mut World, run: impl FnOnce(&mut World, &mut Inventory) -> R) -> R {
    let mut inv = std::mem::take(&mut w.survival.inv);
    let result = run(w, &mut inv);
    w.survival.inv = inv;
    result
}

/// Only sections previously handled and set down by the player are staged.
/// A naturally fallen object or an unhandled cut stays where it fell.
pub fn house_yard(w: &World, site: V2) -> Stock {
    w.forest.wood.iter().filter(|body| body.resting && !(distance_squared(body.pose.origin.xz(), site) > sq(4.35)))
        .filter_map(|body| body.record.as_ref()).filter(|a| a.item == Item::Log).cloned().collect()
}

pub fn use_staged(w: &mut World, staged: &Stock) -> bool {
    if staged.is_empty() { return true; }
    let wood = &mut w.forest.wood;
    let mut indices = Vec::with_capacity(staged.len());
    for a in staged {
        let Some(i) = wood.iter().position(|b| b.resting && b.id == a.id && b.record.as_ref().is_some_and(|r| Arc::ptr_eq(r, a))) else { return false };
        indices.push(i);
    }
    indices.sort_unstable();
    if indices.windows(2).any(|p| p[0] == p[1]) { return false; }
    for &i in indices.iter().rev() { wood.remove(i); }
    w.forest.rebuild(false);
    true
}

/// Return specific objects or leave the inventory untouched. A section that
/// was hauled into the frame can leave in the same hauling slot.
pub fn reclaim_house_stock(inv: &mut Inventory, objects: &Stock) -> bool {
    if inv.put_stock(objects) { return true; }
    if inv.hauled().is_some() { return false; }
    let mut heavy = None::<usize>;
    for (i, a) in objects.iter().enumerate() {
        if crate::joinery::portable(a) && heavy.is_none_or(|h| a.grams > objects[h].grams) { heavy = Some(i); }
    }
    let Some(heavy) = heavy else { return false };
    let mut candidate = inv.clone();
    let mut rest = objects.clone();
    let log = rest.remove(heavy);
    if !candidate.haul(log) || !candidate.put_stock(&rest) { return false; }
    *inv = candidate;
    true
}

/// If several individually hauled trunks are released together, they may
/// exceed even an empty pack. Find clear ground beside the work before
/// changing ownership of anything. Every resting body keeps its record.
/// Returns how many sections were set down, or `None` without room.
pub fn return_timber(w: &mut World, plan: &HousePlan, inv: &mut Inventory, returned: &Stock,
                     clear: impl Fn(&World, &HouseRect) -> bool) -> Option<i32> {
    if reclaim_house_stock(inv, returned) { return Some(0); }
    let mut candidate = inv.clone();
    let (mut logs, loose): (Stock, Stock) = returned.iter().cloned().partition(|a| a.item == Item::Log);
    if logs.is_empty() || !candidate.put_stock(&loose) { return None; }
    logs.sort_by(|a, b| b.grams.cmp(&a.grams));
    if candidate.hauled().is_none() && candidate.haul(logs[0].clone()) { logs.remove(0); }
    let mut check = inv.stock().clone();
    check.extend(inv.hauled());
    if !append_stock(&mut check, returned) { return None; }
    let mut queue: Vec<Downwood> = Vec::new();
    let mut occupied: Vec<HouseRect> = Vec::new();
    for a in logs {
        if candidate.put(a.clone()) { continue; }
        if a.shape.tree_id == 0 || a.shape.limbs.is_empty() { return None; }
        let half = 0.5 * a.length;
        let mut found = false;
        for i in 0..20 {
            // Try the sides first, leaving the path to the entry clear.
            let side = (i + 1) & 3;
            let (along, out) = (plan.right(side), plan.front(side));
            let q = plan.world(0., HousePlan::RADIUS + 0.76 + (i / 4) as f32 * 0.502, side);
            let rest = HouseRect::new(q, along, out, half + 0.1, 0.5 * a.diameter + 0.095);
            if !clear(w, &rest) || occupied.iter().any(|b| rest.overlaps(b)) { continue; }
            let altitude = |at: V2| w.ground(at.x, at.y);
            let (u, v) = (altitude(q - half * along), altitude(q + half * along));
            if min(u, v) < 0.08 || (u - v).abs() > 1.65 { continue; }
            let mut body = Downwood { shape: a.shape.clone(), grams: a.grams, id: a.id, resting: true, ..Default::default() };
            body.pose = shaping::along_ref(up(q, altitude(q)), up(along, (v - u) / a.length), up(out, 0.));
            body.record = Some(a.clone());
            body.pose.origin.y -= body.clearance(w, &body.pose, false);
            queue.push(body);
            occupied.push(rest);
            found = true;
            break;
        }
        if !found { return None; }
    }
    *inv = candidate;
    let set_down = queue.len() as i32;
    if set_down != 0 {
        w.forest.wood.append(&mut queue);
        w.forest.rebuild(false);
    }
    Some(set_down)
}

#[derive(Clone, Default)]
pub struct HouseTrade {
    pub pay: Cost, pub back: Cost, pub missing: Cost,
    pub fitted: Stock, pub retired: Stock, pub staged: Stock,
    pub after: Inventory,
    pub too_heavy: bool,
    /// Wood that is cut to length for this part, and whether an axe is missing
    /// to do so.
    pub cut: Outfit,
    pub axeless: bool,
}
impl HouseTrade {
    /// Cut what neither the pack nor the yard can supply as it is.
    fn dress(&mut self, inv: &Inventory, yard: &Stock, jobs: &[(Purpose, i32)]) {
        self.after = inv.clone();
        match crate::cutting::missing(inv, yard, jobs) {
            Ok(cut) if cut.cuts() => {
                self.after = cut.inv.clone();
                self.staged = cut.staged.clone();
                self.cut = cut;
            }
            Err(why) => self.axeless = !why.is_empty(),
            Ok(_) => {}
        }
    }
    fn purpose(kind: HousePart, item: Item) -> Option<Purpose> {
        match item { Item::Log => Some(Purpose::Post(kind)), Item::Stick => Some(Purpose::Rod(kind)), _ => None }
    }
    /// Fill only the empty sockets. A damaged rail retains its previous
    /// position and every neighboring member keeps its own identity.
    pub fn repair(&mut self, p: &mut HousePlan, slot: i32, inv: &Inventory, yard: &Stock) {
        *self = HouseTrade { after: inv.clone(), ..Default::default() };
        let kind = p.part_at(slot);
        let mut holes = 0;
        let jobs: Vec<_> = house_cost(kind).iter().filter_map(|r| {
            let lost = (p.lost[slot as usize] >> holes & ((1 << r.count) - 1)).count_ones() as i32;
            holes += r.count;
            Some((Self::purpose(kind, r.item)?, lost))
        }).collect();
        self.dress(inv, yard, &jobs);
        let stock = &p.stock[slot as usize];
        let (mut index, mut used) = (0, 0);
        for request in house_cost(kind) {
            let (mut need, mut shortage) = (0, 0);
            for _ in 0..request.count {
                let empty = p.lost[slot as usize] & (1 << index) != 0;
                index += 1;
                if !empty {
                    self.fitted.push(stock[used].clone());
                    used += 1;
                    continue;
                }
                need += 1;
                let mut fill = None;
                for a in self.after.of(request.item) {
                    if house_fits(kind, &a) { fill = self.after.take_id(a.id); }
                    if fill.is_some() { break; }
                }
                if fill.is_none() {
                    fill = yard.iter().find(|a| a.item == request.item && house_fits(kind, a) && !self.staged.iter().any(|b| Arc::ptr_eq(a, b))).cloned();
                    self.staged.extend(fill.clone());
                }
                match fill { Some(a) => self.fitted.push(a), None => shortage += 1 }
            }
            if need != 0 { self.pay.push(Stack::new(request.item, need)); }
            if shortage != 0 { self.missing.push(Stack::new(request.item, shortage)); }
        }
        if !self.missing.is_empty() { return; }
        self.fitted.extend_from_slice(&stock[used..]);
        p.lost[slot as usize] = 0;
        self.cut.settle(&mut self.after);
    }
    pub fn plan(&mut self, kind: HousePart, installed: &Stock, inv: &Inventory, yard: &Stock, weave: bool, retain: bool) {
        *self = HouseTrade { after: inv.clone(), ..Default::default() };
        if weave || retain { self.fitted = installed.clone(); }
        if retain { return; }
        let mut pool: Vec<Option<ArtifactRef>> = if weave { Vec::new() } else { installed.iter().cloned().map(Some).collect() };
        let jobs: Vec<_> = if weave { vec![(Purpose::Brush, 2)] } else {
            house_cost(kind).iter().filter_map(|r| {
                let have = pool.iter().flatten().filter(|a| a.item == r.item && house_fits(kind, a)).count() as i32;
                Some((Self::purpose(kind, r.item)?, r.count - have))
            }).collect()
        };
        self.dress(inv, yard, &jobs);
        let inv = &self.after.clone();
        for request in if weave { brush_cost() } else { house_cost(kind) } {
            let mut request = *request;
            for slot in &mut pool {
                if request.count == 0 { break; }
                if !slot.as_ref().is_some_and(|a| a.item == request.item && house_fits(kind, a)) { continue; }
                self.fitted.extend(slot.take());
                request.count -= 1;
            }
            if request.count == 0 { continue; }
            self.pay.push(request);
            for obj in inv.of(request.item) {
                if request.count == 0 { break; }
                if !(if weave && request.item == Item::Stick { fits_brush(&obj) } else { house_fits(kind, &obj) }) { continue; }
                let Some(taken) = self.after.take_id(obj.id) else { continue };
                self.fitted.push(taken);
                request.count -= 1;
            }
            for obj in yard {
                if request.count == 0 { break; }
                if obj.item != request.item || !house_fits(kind, obj) { continue; }
                self.staged.push(obj.clone());
                self.fitted.push(obj.clone());
                request.count -= 1;
            }
            if request.count != 0 { self.missing.push(request); }
        }
        // Arrange only the actual timbers just selected. Prefer a matched
        // pair of posts over a tall spike beside the door, and give the
        // two longest rafters to the crossed front braces.
        if installed.is_empty() && self.missing.is_empty() && !weave {
            if kind == HousePart::Roof { self.fitted[..4].sort_by(|a, b| b.length.total_cmp(&a.length)); }
            if kind == HousePart::Door {
                let (mut best, mut crossbar) = (f32::INFINITY, 2);
                for i in 0..3 {
                    let (a, b) = (self.fitted[(i + 1) % 3].length, self.fitted[(i + 2) % 3].length);
                    let score = sq(a - b) + sq(a - 2.955) + sq(b - 2.955);
                    if score < best { best = score; crossbar = i; }
                }
                self.fitted.swap(crossbar, 2);
            }
        }
        self.retired.extend(pool.into_iter().flatten());
        self.back = stock_cost(&self.retired);
        if self.missing.is_empty() {
            self.too_heavy = !reclaim_house_stock(&mut self.after, &self.retired);
            self.cut.settle(&mut self.after);
        }
    }
}

pub fn validate_house_stock(plan: &HousePlan, used: &mut Stock) -> bool {
    for i in 0..6 {
        let parts = &plan.stock[i as usize];
        let lost = plan.lost[i as usize];
        let kind = plan.part_at(i);
        if lost >> house_count(kind) != 0 { return false; }
        let base = plan.base_count(i);
        if i == 0 && base == 0 { return false; }
        let extra = parts.len() as i32 - base;
        if extra < 0 || extra % 3 != 0 || extra > 3 * house_limit(kind) { return false; }
        for (k, a) in (0..).zip(parts) {
            if !valid_artifact(a) { return false; }
            if k < base {
                if !house_fits(kind, a) { return false; }
            } else if (k - base) % 3 == 2 {
                if a.item != Item::Cord || !house_fits(kind, a) { return false; }
            } else if !fits_brush(a) { return false; }
        }
        let sockets = house_cost(kind).iter().flat_map(|r| std::iter::repeat_n(r.item, r.count as usize));
        let mut present = parts.iter();
        for (number, item) in sockets.enumerate() {
            if lost & (1 << number) != 0 {
                if item == Item::Log && i != 0 { return false; }
            } else if present.next().is_none_or(|a| a.item != item) { return false; }
        }
        if kind == HousePart::Door {
            let bar = (0..3).any(|k| plan.fitted(i, Item::Stick, k).is_some());
            if plan.gate(i - 1) != bar || (!bar && (base != 3 || plan.open[i as usize - 1])) { return false; }
        }
        if !append_stock(used, parts) { return false; }
    }
    true
}
