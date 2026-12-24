pub use crate::assembly::*;
pub use crate::pockets::*;
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
pub struct Pattern {
    pub item: Item,
    pub yields: i32,
    pub inputs: &'static [Stack],
    pub action: &'static str,
    /// Tools remain available after use. Flaking needs a second stone to strike with.
    pub tool: Item,
}
macro_rules! recipes {
    ($($item:ident $n:literal [$($part:ident $count:literal),*] $action:literal $tool:ident;)*) => {
        [$(Pattern { item: Item::$item, yields: $n, inputs: &[$(Stack::new(Item::$part, $count)),*], action: $action, tool: Item::$tool }),*]
    };
}
/// In the last column `Count` stands for no extra tool.
pub static RECIPES: [Pattern; 8] = recipes! {
    Stone 0 [Stone 1] "Strike two stones, keep one" Stone;
    Cord 1 [Fibre 2] "Twist two fibres into cord" Count;
    Axe 1 [Stick 1, Stone 2, Cord 1] "Bind a stone edge to make an axe" Count;
    Pick 1 [Stick 2, Stone 3, Cord 2] "Lash a pointed head to make a pick" Count;
    Spade 1 [Stick 2, Stone 2, Cord 2] "Bind a broad edge to make a spade" Count;
    Bow 1 [Stick 2, Cord 2] "String a bow from two springy sticks" Count;
    Arrow 3 [Stick 1, Stone 1, Cord 1] "Split a stick for three stone arrows" Count;
    Pack 1 [Stick 2, Fibre 6, Cord 2] "Weave a frame pack for more room" Count;
};
pub fn recipe_for(item: Item) -> Option<&'static Pattern> { RECIPES.iter().find(|r| r.item == item) }

pub mod shaft_fit {
    use crate::assembly::*;

    /// Range of x over some vertices.
    fn span<'a>(v: impl Iterator<Item = &'a Vertex>) -> (f32, f32) {
        v.fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), v| (lo.min(v.x), hi.max(v.x)))
    }
    /// Both clipping planes must stay inside the actual wooden rings from one
    /// end of the shaft to the other. A wide fork alone cannot supply that wood.
    /// Read each ring's projection, including the cut surfaces on severed limbs.
    /// Returns the reason a stick is unsuitable.
    pub fn check(stick: &Artifact) -> Option<&'static str> {
        let m = &stick.shape;
        if m.limbs.is_empty() || stick.diameter <= 0. { return Some("Select a whole branch for shafts"); }
        let mut end = 0;
        let guide = SHAFT_CUT_RATIO * stick.diameter;
        for (i, l) in m.limbs.iter().enumerate() {
            let Some(vertices) = m.v.get(l.first as usize..l.first as usize + l.count as usize) else { return Some("Select an intact branch") };
            if i == 0 || (l.parent == end && l.role == TreeRole::Extension) {
                end = i as i32;
                let axis = unit(l.b - l.a);
                for at in [l.a, l.b] {
                    let (lo, hi) = span(vertices.iter().filter(|v| dot(v.pos() - at, axis).abs() < 0.00003));
                    if lo >= -guide || hi <= guide { return Some("Choose straighter wood for shafts"); }
                }
            } else {
                // A side twig which enters a strip only *after* leaving its
                // parent would form a separate floating fragment in that strip.
                if l.parent < 0 || l.parent >= i as i32 { return Some("Select an intact branch"); }
                let parent = &m.limbs[l.parent as usize];
                let x = blend(parent.a.x, parent.b.x, l.attach);
                let radius = blend(parent.r0, parent.r1, l.attach);
                if radius > x.abs() + guide { continue; }
                let (lo, hi) = span(vertices.iter());
                if (lo < -guide && x - radius >= -guide) || (hi > guide && x + radius <= guide)
                    || (lo < guide && hi > -guide && x.abs() - radius >= guide) { return Some("Choose a stick with shorter forks"); }
            }
        }
        None
    }
}

/// The stock order is the selection order, including after a save and reload.
/// There are no mutable counts. Every transfer moves the chosen physical objects.
#[derive(Clone, Debug, Default)]
pub struct Inventory {
    // A hand-arranged pack can fit when first-fit insertion would fail.
    // The archive validates its saved layout immediately after the stock.
    pub(crate) carried: Stock,
    pub(crate) external: Option<ArtifactRef>,
    pub pockets: Pockets,
    pub shortcuts: [u64; 4],
}
impl PartialEq for Inventory {
    fn eq(&self, other: &Inventory) -> bool {
        self.external.as_ref().map(|a| a.id) == other.external.as_ref().map(|a| a.id)
            && self.carried.iter().map(|a| a.id).eq(other.carried.iter().map(|a| a.id))
    }
}
impl Inventory {
    pub const HAND_CAPACITY: i32 = 8000;
    pub const PACK_CAPACITY: i32 = 26000;
    fn supported(pack: &Artifact) -> i32 {
        // Model the smaller of sling volume and strap tensile capacity.
        let (mut straps, mut width) = (0f32, 0f32);
        for part in &pack.parts {
            if part.item == Item::Cord { straps += sq(part.diameter) * 1.6e6 * (1. - saturate(part.wear / PI)); }
            if part.item == Item::Fibre { width = max(width, min(0.37, part.length * 0.75)); }
        }
        let extra = (straps * 1000. / 9.81).min(width * pack.length * 0.21 * 460000.);
        Self::HAND_CAPACITY + min(extra as i32, Self::PACK_CAPACITY - Self::HAND_CAPACITY)
    }
    fn limit(objects: &[ArtifactRef]) -> i32 {
        objects.iter().find(|p| p.item == Item::Pack).map_or(Self::HAND_CAPACITY, |p| Self::supported(p))
    }
    pub(crate) fn fits(objects: &[ArtifactRef]) -> bool {
        stock_count(objects, Item::Pack) <= 1 && stock_milligrams(objects) <= Self::limit(objects) as i64 * 1000
    }
    /// What the hands can reach. A hauled log comes first.
    fn reach(&self) -> impl Iterator<Item = &ArtifactRef> { self.external.iter().chain(&self.carried) }
    /// Inspect the exact chosen specimens. A failed fit does not alter the
    /// order or silently consume a different branch.
    fn fit_error(&self, item: Item) -> Option<&'static str> {
        let (overlap, need) = match item {
            Item::Arrow => {
                if [Item::Stick, Item::Stone, Item::Cord].iter().any(|&k| self.find(k).is_some_and(|a| a.grams < 3)) {
                    return Some("Choose heavier stock to split three ways");
                }
                return self.find(Item::Stick).and_then(|a| shaft_fit::check(&a));
            }
            Item::Axe => (0.062, 1),
            Item::Bow => (0.105, 2),
            Item::Pick | Item::Spade => (0.13, 2),
            _ => return None,
        };
        let short = self.carried.iter().filter(|a| a.item == Item::Stick).take(need).any(|a| a.length <= overlap);
        short.then_some("Choose a longer stick for binding")
    }
    fn is_hauled(&self, id: u64) -> bool { self.external.as_ref().is_some_and(|a| a.id == id) }
    fn carries(&self, id: u64) -> bool { !self.is_hauled(id) && self.carried.iter().any(|a| a.id == id) }
    pub fn arrange(&mut self) {
        self.pockets.sync(&self.carried, self.external.as_ref());
        self.pockets.packing.reconcile(&self.carried, false);
        self.shortcuts = self.shortcuts.map(|id| if self.carries(id) { id } else { 0 });
    }
    /// Assign a shortcut. Zero clears it.
    pub fn pin(&mut self, index: i32, id: u64) {
        if !(0..4).contains(&index) || (id != 0 && !self.carries(id)) { return; }
        for other in &mut self.shortcuts { if *other == id { *other = 0; } }
        self.shortcuts[index as usize] = id;
    }
    #[inline] pub fn stock(&self) -> &Stock { &self.carried }
    #[inline] pub fn hauled(&self) -> Option<ArtifactRef> { self.external.clone() }
    pub fn grams(&self) -> i32 { stock_grams(&self.carried) }
    pub fn capacity(&self) -> i32 { Self::limit(&self.carried) }
    pub fn count(&self, item: Item) -> i32 { self.reach().filter(|a| a.item == item).count() as i32 }
    pub fn has(&self, item: Item, n: i32) -> bool { valid_item(item) && n >= 0 && self.count(item) >= n }
    pub fn has_cost(&self, cost: &[Stack]) -> bool {
        cost.iter().all(|s| s.count >= 0 && self.has(s.item, cost.iter().filter(|t| t.item == s.item).map(|t| t.count).sum()))
    }
    pub fn of(&self, item: Item) -> Stock { self.reach().filter(|a| a.item == item).cloned().collect() }
    pub fn find(&self, item: Item) -> Option<ArtifactRef> { self.reach().find(|a| a.item == item).cloned() }
    pub fn find_id(&self, id: u64) -> Option<ArtifactRef> { self.reach().find(|a| a.id == id).cloned() }
    /// Replace an immutable snapshot after a material loss in place. This
    /// keeps selection and identity intact even with two axes in the pack.
    pub fn update_tool(&mut self, before: &ArtifactRef, after: &ArtifactRef) -> bool {
        if !valid_artifact(after) || after.id != before.id || after.item != before.item || after.milligrams() > before.milligrams() { return false; }
        let Some(i) = self.carried.iter().position(|a| Arc::ptr_eq(a, before)) else { return false };
        let old = std::mem::replace(&mut self.carried[i], after.clone());
        if before.shape.v.len() != after.shape.v.len() && !self.pockets.packing.reconcile(&self.carried, false) {
            self.carried[i] = old;
            return false;
        }
        true
    }
    pub fn prefer(&mut self, id: u64) -> bool {
        if self.is_hauled(id) { return true; }
        let Some(i) = self.carried.iter().position(|a| a.id == id) else { return false };
        self.carried[..=i].rotate_right(1);
        true
    }

    /// Stock and layout after adding objects, if there is room for them.
    fn admit(&self, objects: &[ArtifactRef]) -> Option<(Stock, PackingLayout)> {
        if self.external.as_ref().is_some_and(|e| objects.iter().any(|a| overlaps(a, e))) { return None; }
        let mut next = self.carried.clone();
        if !append_stock(&mut next, objects) || !Self::fits(&next) { return None; }
        let mut packing = self.pockets.packing.clone();
        let ok = match objects {
            // Leave the other places as they are.
            [a] if a.item != Item::Pack => packing.place(a, false),
            _ => packing.reconcile(&next, false),
        };
        ok.then_some((next, packing))
    }
    /// An unworn pack has no effect on carried weight. The candidate must
    /// already contain it for the higher limit to apply, even on a bulk transfer.
    pub fn can_put(&self, a: &ArtifactRef) -> bool { self.can_put_stock(std::slice::from_ref(a)) }
    pub fn put(&mut self, a: ArtifactRef) -> bool { self.put_stock(&[a]) }
    pub fn can_put_stock(&self, objects: &[ArtifactRef]) -> bool { objects.is_empty() || self.admit(objects).is_some() }
    /// Take all the objects or none.
    pub fn put_stock(&mut self, objects: &[ArtifactRef]) -> bool {
        if objects.is_empty() { return true; }
        let Some((next, packing)) = self.admit(objects) else { return false };
        self.carried = next;
        self.pockets.packing = packing;
        true
    }

    /// One timber section can be pulled alongside the player. Builders see it
    /// first. Only the physically carried objects contribute to pack weight.
    pub fn haul(&mut self, a: ArtifactRef) -> bool {
        if self.external.is_some() || !valid_artifact(&a) || !crate::joinery::portable(&a) || self.carried.iter().any(|b| overlaps(&a, b)) { return false; }
        self.external = Some(a);
        true
    }
    pub fn release_haul(&mut self, out: &mut Stock) -> bool {
        let released = self.external.is_some() && append_stock(out, self.external.as_slice());
        if released { self.external = None; }
        released
    }
    pub fn take_id(&mut self, id: u64) -> Option<ArtifactRef> {
        if self.is_hauled(id) { return self.external.take(); }
        let i = self.carried.iter().position(|a| a.id == id)?;
        if self.carried[i].item == Item::Pack {
            let mut rest = self.carried.clone();
            rest.remove(i);
            if stock_milligrams(&rest) > Self::HAND_CAPACITY as i64 * 1000 || !self.pockets.packing.reconcile(&rest, false) { return None; }
        }
        self.pockets.packing.entries.retain(|row| row.id != id);
        Some(self.carried.remove(i))
    }
    pub fn extract(&mut self, cost: &[Stack], out: &mut Stock) -> bool {
        let all: Stock = self.reach().cloned().collect();
        let Some((selected, mut rest)) = split_stock(&all, cost) else { return false };
        let hauling = rest.first().is_some_and(|a| self.is_hauled(a.id));
        if hauling { rest.remove(0); }
        let mut packing = self.pockets.packing.clone();
        if !Self::fits(&rest) || !packing.reconcile(&rest, false) || !append_stock(out, &selected) { return false; }
        self.pockets.packing = packing;
        if !hauling { self.external = None; }
        self.carried = rest;
        true
    }

    pub fn ingredients(&self, item: Item, manual: bool) -> Stock {
        let Some(recipe) = recipe_for(item) else { return Stock::new() };
        let mut all: Stock = self.reach().cloned().collect();
        // A guide prefers broad stock for knapping, smaller pieces for mounting.
        if !manual { all.sort_by_key(|a| a.item == Item::Stone && a.ancestors.is_empty() != (item == Item::Stone)); }
        split_stock(&all, recipe.inputs).map_or(Stock::new(), |s| s.0)
    }
    pub fn exchange(&mut self, inputs: &[ArtifactRef], results: &[ArtifactRef]) -> bool {
        if stock_milligrams(inputs) != stock_milligrams(results) { return false; }
        let mut next = self.clone();
        if !inputs.iter().all(|a| next.take_id(a.id).is_some_and(|old| Arc::ptr_eq(&old, a))) || !next.put_stock(results) { return false; }
        *self = next;
        true
    }
    /// `exchange` for work done out of an open pack. The space is there, but
    /// scattered, so everything else is laid out again around the new piece.
    fn rearrange(&mut self, inputs: &[ArtifactRef], results: &[ArtifactRef]) -> bool {
        let mut next = self.clone();
        if stock_milligrams(inputs) != stock_milligrams(results) || !inputs.iter().all(|a| next.take_id(a.id).is_some_and(|old| Arc::ptr_eq(&old, a))) { return false; }
        if results.iter().any(|a| next.external.as_ref().is_some_and(|e| overlaps(a, e))) { return false; }
        if !append_stock(&mut next.carried, results) || !Self::fits(&next.carried) || !next.pockets.packing.repack(&next.carried) { return false; }
        *self = next;
        true
    }
    /// Put one piece away, and lay out the pack again if it takes that.
    pub fn stow(&mut self, a: &ArtifactRef) -> bool {
        if self.put(a.clone()) { return true; }
        let mut next = self.clone();
        if next.external.as_ref().is_some_and(|e| overlaps(a, e)) || !append_stock(&mut next.carried, std::slice::from_ref(a))
            || !Self::fits(&next.carried) || !next.pockets.packing.repack(&next.carried) { return false; }
        *self = next;
        true
    }
    /// The pack once the sticks for a recipe are cut to length. The sticks
    /// chosen first are cut first. Without one that will do, the log gives one.
    fn cut_for(&self, item: Item) -> Result<crate::cutting::Outfit, &'static str> {
        use crate::cutting::{outfit, Purpose};
        let count = recipe_for(item).map_or(0, |r| r.inputs.iter().filter(|s| s.item == Item::Stick).map(|s| s.count).sum::<i32>());
        if count == 0 { return Err(""); }
        let purpose = Purpose::Shaft(item);
        let chosen: Stock = self.of(Item::Stick).into_iter().take(count as usize).collect();
        let keep: Vec<u64> = chosen.iter().filter(|a| purpose.fits(a)).map(|a| a.id).collect();
        let mut next = crate::cutting::Outfit::whole(self);
        let mut short = count - keep.len() as i32;
        for a in chosen.iter().filter(|a| !keep.contains(&a.id)) {
            if crate::cutting::first(a, &purpose).is_none() { continue; }
            if short == 1 { return outfit(self, &[], &[(purpose, 1)], &keep, Some(a.id)); }
            short -= 1;
        }
        short = count - keep.len() as i32;
        if short > 0 { next = outfit(self, &[], &[(purpose, short)], &keep, None)?; }
        for id in keep { next.inv.prefer(id); }
        Ok(next)
    }
    /// The object in this pack that a piece is, or was cut from.
    pub fn source(&self, a: &Artifact) -> u64 {
        if self.find_id(a.id).is_some() { return a.id; }
        a.ancestors.iter().rev().copied().find(|&id| self.find_id(id).is_some()).unwrap_or(a.id)
    }
    /// What a recipe would use up, with any wood cut to length.
    pub fn supplies(&self, item: Item, manual: bool) -> Stock {
        if !self.fault(item, manual).is_empty() && let Ok(cut) = self.cut_for(item) { return cut.inv.ingredients(item, manual); }
        self.ingredients(item, manual)
    }
    pub fn can_craft(&self, item: Item) -> bool { self.reason(item, false).is_empty() }
    /// Make an item from the pack alone.
    pub fn craft(&mut self, item: Item, manual: bool) -> bool {
        let mut next = self.clone();
        let done = next.craft_cut(item, manual).is_some_and(|rest| rest.settled());
        if done { *self = next; }
        done
    }
    /// Make an item and cut its wood to length. The result holds the offcuts
    /// that have to lie on the ground.
    pub fn craft_cut(&mut self, item: Item, manual: bool) -> Option<crate::cutting::Outfit> {
        if self.make(item, manual) { return Some(Default::default()); }
        let mut cut = self.cut_for(item).ok()?;
        let mut next = std::mem::take(&mut cut.inv);
        if !next.make(item, manual) { return None; }
        let made = next.carried[0].id;
        cut.settle(&mut next);
        next.prefer(made);
        *self = next;
        Some(cut)
    }
    fn make(&mut self, item: Item, manual: bool) -> bool {
        if !self.fault(item, manual).is_empty() { return false; }
        let inputs = self.ingredients(item, manual);
        if inputs.is_empty() { return false; }
        let mut next = self.clone();
        let products = if item == Item::Stone {
            // Strike with the heaviest other stone, the first of equals.
            let Some(original) = self.of(item).into_iter().rev().filter(|p| !Arc::ptr_eq(p, &inputs[0])).max_by_key(|p| p.milligrams()) else { return false };
            let mut hammer = original.clone();
            let products = work::knap(&inputs[0], &mut hammer);
            if !next.update_tool(&original, &hammer) { return false; }
            products
        } else { fabricate(item, &inputs) };
        if products.is_empty() || !(next.exchange(&inputs, &products) || next.rearrange(&inputs, &products)) { return false; }
        next.prefer(products[0].id);
        *self = next;
        true
    }
    /// Why an item cannot be made. Empty if it can.
    pub fn reason(&self, item: Item, manual: bool) -> String {
        let why = self.fault(item, manual);
        if why.is_empty() { return why; }
        match self.cut_for(item) {
            Ok(cut) => cut.inv.fault(item, manual),
            Err(axe) if !axe.is_empty() => axe.into(),
            Err(_) => why,
        }
    }
    fn fault(&self, item: Item, manual: bool) -> String {
        let Some(r) = recipe_for(item) else { return "Gather this in the world".into() };
        if item == Item::Pack && self.has(item, 1) { return "Frame pack already worn".into(); }
        for s in r.inputs {
            let missing = s.count + (s.item == r.tool) as i32 - self.count(s.item);
            if missing > 0 {
                if s.item == r.tool && self.has(s.item, 1) { return "Keep a second stone for striking".into(); }
                return format!("Need {missing} more {}", item_label(s.item, missing));
            }
        }
        if item != Item::Stone && self.ingredients(item, manual).iter().any(|p| p.item == Item::Stone && (p.milligrams() < 3000 || p.length < 0.01 || p.wear >= 2.)) {
            return "Select a larger usable stone edge".into();
        }
        self.fit_error(item).unwrap_or("").into()
    }
}
