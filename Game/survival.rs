pub use crate::forage_site::*;
pub use crate::inventory::*;
pub use crate::resource_geometry::*;
use crate::world::{World, forage, shaping, treeparts};
use std::sync::{Arc, Weak};

/// IDs are stable across collection and restores. A spent cluster retains its
/// identity with zero quantity. Its terrain support and mesh are derived data.
#[derive(Clone, Default)]
pub struct Survival {
    pub inv: Inventory,
    pub nodes: Vec<Resource>,
    /// Unaltered specimens already have a lossless description in the world
    /// seed. A replacement with the same ID (e.g. a chip taken) must be saved.
    original: Vec<Vec<Weak<Artifact>>>,
    /// In a land of plots: the number of each node among those that the land
    /// itself holds, or -1 for what somebody put down.
    pub(crate) origin: Vec<i32>,
    native: i32,
    /// Stones taken out of the soil since `open_hollows` last ran.
    pub(crate) sockets: Vec<crate::hollow::Socket>,
    pub mesh: Mesh,
    pub revision: i32,
    geometry: ResourceGeometry,
    pending: usize,
    ground: Vec<V2>,
    /// Bed revision of the current supports, None before the first update.
    last_bed: Option<i32>,
    last_housing: i32,
}
/// A single object within a resource cluster, found by a contacted face.
#[derive(Clone)]
pub struct SourceContact { pub id: i32, pub part: i32, pub first: i32, pub object: Option<ArtifactRef>, pub pose: shaping::Frame, pub embedded: bool }
impl Default for SourceContact {
    fn default() -> Self { SourceContact { id: -1, part: -1, first: -1, object: None, pose: Default::default(), embedded: false } }
}
impl Survival {
    pub const REACH: f32 = 2.76;
    pub fn remember(&mut self) { self.original = self.nodes.iter().map(|n| n.objects.iter().map(Arc::downgrade).collect()).collect(); }
    /// Take in the finds of new land, from the node `first` on.
    pub(crate) fn adopt(&mut self, first: usize) {
        self.original.resize_with(first, Vec::new);
        self.origin.resize(first, -1);
        for i in first..self.nodes.len() {
            self.original.push(self.nodes[i].objects.iter().map(Arc::downgrade).collect());
            self.origin.push(self.native);
            self.native += 1;
            self.ground.push(V2::ZERO);
            self.append(i);
        }
        self.revision += 1;
    }
    /// Follow the finds to the places that a save gave them.
    pub(crate) fn realign(&mut self) {
        let mut old = std::mem::take(&mut self.original);
        self.original = self.origin.iter().map(|&o| if o < 0 { Vec::new() } else { std::mem::take(&mut old[o as usize]) }).collect();
    }
    pub fn untouched(&self, k: usize) -> bool { self.untouched_node(k, &self.nodes[k]) }
    /// `untouched(k)` with the node passed in, for a caller that has the list borrowed.
    pub fn untouched_node(&self, k: usize, node: &Resource) -> bool {
        // A live weak reference pins the allocation, so equal addresses mean the same specimen.
        self.original.get(k).is_some_and(|old| old.len() == node.objects.len()
            && old.iter().zip(&node.objects).all(|(a, b)| std::ptr::eq(a.as_ptr(), Arc::as_ptr(b))))
    }
    /// The node, unless it is spent or `id` is out of range.
    fn node(&self, id: i32) -> Option<&Resource> { self.nodes.get(usize::try_from(id).ok()?).filter(|n| !n.objects.is_empty()) }
    fn live(&self) -> impl Iterator<Item = (i32, &Resource)> { (0..).zip(&self.nodes).filter(|(_, n)| !n.objects.is_empty()) }
    fn center(node: &Resource) -> V3 { node.p + if node.posed { node.settled.origin } else { Y * node.aim_height() } }
    pub fn active(&self, id: i32) -> bool { self.node(id).is_some() }
    pub fn focus(&self, id: i32) -> V3 { self.node(id).map_or(V3::ZERO, Self::center) }

    /// Useful for replay and agent queries. A tool filter also admits loose
    /// materials, e.g. an axe can gather a log that was already cut.
    pub fn nearest(&self, p: V3, item: Item, tool: Item) -> i32 {
        self.live().filter(|(_, n)| n.item() == item && (!valid_item(n.tool) || n.tool == tool))
            .map(|(i, n)| (distance_squared(p, Self::center(n)), i))
            .min_by(|a, b| a.0.total_cmp(&b.0)).map_or(-1, |best| best.1)
    }
    /// Foreground selection tolerates the lower part of the view for sticks
    /// at the player's feet. A directly sighted object always wins.
    pub fn target(&self, eye: Eye, held: Item) -> i32 {
        let mut best = (f32::INFINITY, -1);
        let front = eye.forward();
        for (i, node) in self.live() {
            let d = Self::center(node) - eye.p;
            let (dist, radius) = (length(d), node.radius());
            if dist > Self::REACH + radius || dist < 0.001 { continue; }
            let cosine = dot(d, front) / dist;
            if cosine < 0.76 - 0.41 * radius / dist { continue; }
            let mut score = 1. - cosine + dist * 0.007 + if valid_item(node.tool) && node.tool != held { 0.035 } else { 0. };
            if score < best.0 && !self.can_lift(node) { score += 0.025; }
            if score < best.0 { best = (score, i); }
        }
        best.1
    }
    /// A place to stand from which `id` can be gathered.
    pub fn approach(&self, w: &World, id: i32) -> Eye {
        let Some(node) = self.node(id) else { return w.camera(0.) };
        let q = Self::center(node);
        let mut best = (f32::INFINITY, Eye::default());
        for i in 0..18 {
            let a = (if i % 2 != 0 { -1. } else { 1. }) * ((i + 1) / 2) as f32 * TAU / 18.;
            let p = q.xz() + v2(a.sin(), a.cos()) * 1.55;
            let inside = if w.terrain.is_some() { w.bed.extent.inside(p, 0.25) } else { p.x.abs() <= 17.95 && p.y >= -1.66 && p.y <= 21.96 };
            if !inside { continue; }
            let mut e = Eye::at(up(p, forage::floor(w, p, w.ground(p.x, p.y)) + 1.58));
            e.look_at(q);
            let mut penalty = 0.013 * i as f32 + (e.p.y - q.y - 1.48).abs();
            if w.terrain.is_none() { penalty += 0.058 * min(5., (p.x - w.path(p.y)).abs()); }
            if penalty >= best.0 { continue; }
            if distance(w.constrain(p, p, 0.), p) > 0.02 { penalty += 5.; }
            if self.target(e, node.tool) != id || !forage::clear_sight(w, e.p, q) { penalty += 10.; }
            if penalty < best.0 { best = (penalty, e); }
        }
        best.1
    }

    /// A suggested next step, never a quest lock. Selecting a recipe overrides
    /// the default route and resolves shortages from the current bag contents.
    pub fn guidance(&self, goal: Item) -> String {
        use Item::*;
        let has = |item, n| self.inv.has(item, n);
        if !valid_item(goal) {
            return if self.inv.stock().iter().any(|a|a.item==Assembly && a.form != Form::Book) { "Turn a tool to use a different face" }
                else if !has(Stone, 1) { "Pick up a stone to work an outcrop" }
                else if !self.inv.stock().iter().any(|a|crate::handcraft::handle(a) || crate::cutting::serves(&self.inv, a, &crate::cutting::Purpose::Handle)) { "Gather wood for a handle" }
                else if !has(Cord, 1) { "Twist two fibres into cord" }
                else { "Drag a branch onto stone to bind it" }.into();
        }
        if goal == Pack && has(Pack, 1) { return "Frame pack already worn".into(); }
        if goal == Stone { return if has(Stone, 2) { "Work two stones together" } else { "Gather stones with a pale band" }.into(); }
        let Some(recipe) = recipe_for(goal) else {
            if self.inv.grams() >= self.inv.capacity() { return "Set down supplies to free space".into(); }
            return match goal {
                Assembly => "Open the workbench to design a joint",
                Stick => "Pick up forked branches along the path",
                Fibre => "Strip blue flax on golden stems",
                Log => "Cut or haul thicker wood for shelter",
                _ => "",
            }.into();
        };
        let why = self.inv.reason(goal, false);
        if why.is_empty() { return recipe.action.into(); }
        if why == crate::cutting::NO_AXE { return why; }
        for s in recipe.inputs {
            if has(s.item, s.count + (s.item == recipe.tool) as i32) { continue; }
            if s.item == Stone && has(Stone, 1) { return "Find a second stone for striking".into(); }
            return self.guidance(s.item);
        }
        if matches!(goal, Arrow | Axe | Bow | Pick | Spade) { "Select a different branch in the pack".into() } else { why }
    }

    /// Only whole objects that actually fit may leave the field. An oversized
    /// pole can instead be hauled outside the pack, one at a time.
    pub fn lift_count(&self, node: &Resource) -> i32 {
        let pack = node.item() == Item::Pack;
        if pack && self.inv.has(Item::Pack, 1) { return 0; }
        let capacity = if pack { Inventory::PACK_CAPACITY } else { self.inv.capacity() };
        let mut available = capacity as i64 * 1000 - stock_milligrams(self.inv.stock());
        // Copying the bag is the costly part. Weight alone rules out most poles.
        if node.objects.first().is_none_or(|a| a.milligrams() > available) { return 0; }
        let mut trial = self.inv.clone();
        let mut count = 0;
        for a in &node.objects {
            if a.milligrams() > available || !trial.put(a.clone()) { break; }
            available -= a.milligrams();
            count += 1;
            if a.item == Item::Pack { break; }
        }
        count
    }
    pub fn can_lift(&self, node: &Resource) -> bool {
        // One object is enough. The layout only has to admit the first.
        if node.objects.first().is_some_and(|a| crate::joinery::portable(a)) && self.inv.hauled().is_none() { return true; }
        let Some(a) = node.objects.first() else { return false };
        let pack = a.item == Item::Pack;
        if pack && self.inv.has(Item::Pack, 1) { return false; }
        let capacity = if pack { Inventory::PACK_CAPACITY } else { self.inv.capacity() };
        a.milligrams() <= capacity as i64 * 1000 - stock_milligrams(self.inv.stock()) && self.inv.can_put(a)
    }
    pub fn hint(&self, id: i32) -> String {
        let Some(node) = self.node(id) else { return String::new() };
        if valid_item(node.tool) {
            return if node.objects[0].matter.ore != 0 { "Strike the rust band to free iron ore" } else { "Strike the embedded stone to loosen it" }.into();
        }
        let (amount, item) = (self.lift_count(node), node.item());
        if crate::joinery::portable(&node.objects[0]) && (amount != 0 || self.inv.hauled().is_none()) {
            return format!("{} {}   ·   {} cm", if amount != 0 { "Lift" } else { "Haul" }, specimen_name(&node.objects[0]), (node.objects[0].length * 100.).round() as i32);
        }
        if amount == 0 { return if item == Item::Pack { "Pack already worn" } else { "No carrying room" }.into(); }
        let verb = if node.tool == Item::Pick { "Free" } else if node.dropped { "Recover" } else if item == Item::Fibre { "Strip" } else { "Gather" };
        if amount == 1 && node.objects[0].form != Form::Raw { return format!("{verb} {}",specimen_name(&node.objects[0])); }
        format!("{verb} {amount} {}", item_label(item, amount))
    }
    pub fn harvest(&mut self, id: i32, eye: Eye, held: Item) -> bool {
        if self.target(eye, held) != id { return false; }
        let Some(node) = self.node(id) else { return false };
        if valid_item(node.tool) { return false; } // A real impact must break the ground contact.
        let mut amount = self.lift_count(node) as usize;
        let k = id as usize;
        if amount > 0 {
            if !self.inv.put_stock(&self.nodes[k].objects[..amount]) { return false; }
        } else {
            if !self.inv.haul(self.nodes[k].objects[0].clone()) { return false; }
            amount = 1;
        }
        for part in 0..amount { self.uproot(k, part); }
        self.nodes[k].objects.drain(..amount);
        self.redraw(k);
        true
    }
    /// Note the place of a stone which is about to leave the soil.
    fn uproot(&mut self, k: usize, part: usize) {
        let node = &self.nodes[k];
        if !node.sunk() { return; }
        let a = &node.objects[part];
        let frame = forage::resting_frame(node, a, self.ground[k]);
        self.sockets.push(a.shape.v.iter().map(|v| frame.point(v.pos())).collect());
    }
    pub fn contact(&self, id: i32, face: i32) -> SourceContact {
        let Some(node) = self.node(id).filter(|_| (id as usize) < self.geometry.size()) else { return SourceContact::default() };
        let mut first = self.geometry.first(id);
        for (part, a) in (0..).zip(&node.objects) {
            let last = first + a.shape.v.len() as i32;
            if (first..last).contains(&face) {
                return SourceContact { id, part, first, object: Some(a.clone()),
                    pose: forage::resting_frame(node, a, self.ground[id as usize]), embedded: valid_item(node.tool) };
            }
            first = last;
        }
        SourceContact::default()
    }
    /// Where the object found by `contact` lies now, if it is still there.
    pub(crate) fn current(&self, hit: &SourceContact) -> Option<SourceContact> {
        let node = self.node(hit.id)?;
        let object = hit.object.as_ref()?;
        let part = node.objects.iter().position(|a| Arc::ptr_eq(a, object))?;
        let first = self.geometry.first(hit.id) + node.objects[..part].iter().map(|a| a.shape.v.len() as i32).sum::<i32>();
        Some(SourceContact { part: part as i32, first, pose: forage::resting_frame(node, object, self.ground[hit.id as usize]), ..hit.clone() })
    }
    /// Remove the object found by `contact`, or put what is left of it back.
    pub fn replace(&mut self, hit: &SourceContact, remnant: Option<ArtifactRef>) -> bool {
        let Some(object) = &hit.object else { return false };
        if !self.active(hit.id) { return false; }
        let (id, part) = (hit.id as usize, hit.part as usize);
        if !self.nodes[id].objects.get(part).is_some_and(|a| Arc::ptr_eq(a, object)) { return false; }
        if remnant.is_none() { self.uproot(id, part); }
        let stock = &mut self.nodes[id].objects;
        match remnant {
            Some(a) if a.id != object.id || a.item != object.item => return false,
            Some(a) => stock[part] = a,
            None => { stock.remove(part); }
        }
        self.redraw(id);
        true
    }

    /// Drop takes already detached material. Discard transfers from inventory.
    /// Neither can create an object from a requested kind or count.
    pub fn drop_stock(&mut self, p: V3, objects: &Stock, direction: V2) -> i32 {
        if self.admits(p, objects, direction, &self.inv) { self.place(p, objects.clone(), direction) } else { -1 }
    }
    pub fn drop(&mut self, p: V3, object: ArtifactRef, direction: V2) -> i32 { self.drop_stock(p, &vec![object], direction) }
    pub fn landed(&mut self, p: V3, object: &ArtifactRef, frame: &shaping::Frame, axis: V2) -> i32 {
        let k = self.drop(p, object.clone(), axis);
        if k >= 0 {
            let r = &mut self.nodes[k as usize];
            r.posed = true;
            r.settled = shaping::Frame { origin: frame.origin - p, ..*frame };
            self.redraw(k as usize);
        }
        k
    }
    fn release(&mut self, p: V3, direction: V2, take: impl FnOnce(&mut Inventory) -> Option<Stock>) -> bool {
        let mut next = self.inv.clone();
        let Some(chosen) = take(&mut next) else { return false };
        if !self.admits(p, &chosen, direction, &next) { return false; }
        self.place(p, chosen, direction);
        self.inv = next;
        true
    }
    pub fn discard(&mut self, p: V3, which: Stack, direction: V2) -> bool {
        self.release(p, direction, |inv| { let mut out = Stock::new(); inv.extract(&[which], &mut out).then_some(out) })
    }
    pub fn discard_id(&mut self, p: V3, id: u64, direction: V2) -> bool { self.release(p, direction, |inv| Some(vec![inv.take_id(id)?])) }

    /// `visit(id, first, end)` vertex ranges that may touch the box.
    pub fn in_reach(&self, lo: V3, hi: V3, visit: impl FnMut(i32, i32, i32)) { self.geometry.overlaps(&self.mesh, lo, hi, visit); }
    pub(crate) fn aimed_part(&self, eye: Eye, target: i32) -> Option<(SourceContact, i32, V3)> {
        let (id, face, p) = self.geometry.trace_face(&self.mesh, eye.p, eye.p + eye.forward() * Self::REACH,
            (!self.node(target)?.solid()).then_some(target as usize))?;
        let contact = self.contact(id, face);
        let local = face - contact.first;
        Some((contact, local, p))
    }
    pub fn trace(&self, from: V3, to: V3, hit: &mut V3) -> bool {
        self.geometry.trace(&self.mesh, from, to).inspect(|&p| *hit = p).is_some()
    }

    // `world` must not be the owner. For `w.survival` itself use
    // `Survival::{seed_world, restore_world, update_world}(w)`.
    pub fn seed(&mut self, world: &World) {
        self.inv = Inventory::default();
        forage::populate(world, &mut self.nodes);
        // The exposed, wedged nodules supply larger pieces than loose spalls.
        for node in self.nodes.iter_mut().filter(|n| valid_item(n.tool) && n.item() == Item::Stone).step_by(2) {
            for stone in &mut node.objects {
                let rich = Arc::make_mut(stone);
                rich.matter.ore = (rich.milligrams() as f64 * (0.45 + 0.28 * random2(rich.seed as i32, 2, 1) as f64)).round() as _;
                for v in &mut rich.shape.v { v.tint(mix_color(v.albedo, 0xcb5627, 0.65 + 0.31 * (121. * v.y + 44. * v.x).sin())); }
            }
        }
        self.restore(world);
    }
    pub fn restore(&mut self, world: &World) {
        self.last_bed = None;
        self.ground.clear();
        self.update(world);
    }
    pub fn update(&mut self, world: &World) {
        let full = self.last_bed.is_none() || self.geometry.size() != self.nodes.len();
        let terrain = self.last_bed != Some(world.bed.revision);
        if !full && !terrain && self.pending >= self.nodes.len() { return; }
        self.ground.resize(self.nodes.len(), V2::ZERO);
        let first = if full || terrain { 0 } else { self.pending };
        let since = self.last_bed.unwrap_or(0);
        let local = !full && since <= world.bed.revision && self.last_housing == world.housing.revision;
        for i in first..self.nodes.len() {
            let n = &self.nodes[i];
            if n.objects.is_empty() { continue; }
            let (x, z) = (n.p.x, n.p.z);
            let d = if n.item() == Item::Log { 0.48 * n.objects[0].length } else { 0.21 };
            // A footprint usually disturbs only one or two tiles. Check all
            // tiles under the slope samples, including the ends of a log.
            if local && i < self.pending {
                let reach = if n.item() == Item::Log { d * max(1., max(n.axis.x.abs(), n.axis.y.abs())) } else { d };
                if !world.bed.changed_near(n.p.xz(), reach, since) { continue; }
            }
            let base = world.ground(x, z);
            let mut h = if valid_item(n.tool) || n.sunk() { base } else { forage::floor(world, n.p.xz(), base) };
            let mut grad = V2::ZERO;
            if h <= base {
                grad = v2(world.ground(x + d, z) - world.ground(x - d, z), world.ground(x, z + d) - world.ground(x, z - d));
                grad = vclamp(grad * (0.5 / d), V2::splat(-1.), V2::splat(1.));
                if n.item() == Item::Log && length_squared(n.axis) > 0.5 {
                    let span = n.axis * d;
                    let (a, b) = (world.ground(x - span.x, z - span.y), world.ground(x + span.x, z + span.y));
                    grad += n.axis * ((b - a) * (0.5 / d) - dot(n.axis, grad));
                    h = max(h, 0.5 * (a + b));
                }
            }
            // A new find takes its exact place, as it does after a load.
            if full || i >= self.pending || (n.p.y - h).abs() > 0.001 || distance(grad, self.ground[i]) > 0.003 {
                self.nodes[i].p.y = h;
                self.ground[i] = grad;
                if !full { self.redraw(i); }
            }
        }
        self.last_bed = Some(world.bed.revision);
        self.last_housing = world.housing.revision;
        self.pending = self.nodes.len();
        if full {
            self.geometry.clear(&mut self.mesh);
            for i in 0..self.nodes.len() { self.append(i); }
            self.revision += 1;
        }
    }
    /// Run `f` on the survival state of `w` while it reads the rest of the world.
    fn lend(w: &mut World, f: impl FnOnce(&mut Survival, &World)) {
        let mut own = std::mem::take(&mut w.survival);
        f(&mut own, w);
        w.survival = own;
    }
    pub fn seed_world(w: &mut World) { Self::lend(w, |s, w| s.seed(w)); }
    pub fn restore_world(w: &mut World) { Self::lend(w, |s, w| s.restore(w)); }
    pub fn update_world(w: &mut World) { Self::lend(w, |s, w| s.update(w)); }

    /// Whether the objects can lie at `p`, once the bag holds just `after`.
    pub(crate) fn admits(&self, p: V3, objects: &Stock, dir: V2, after: &Inventory) -> bool {
        let Some(first) = objects.first() else { return false };
        if !treeparts::finite(p) || !length(dir).is_finite() || !append_stock(&mut Stock::new(), objects) { return false; }
        let hauled = after.hauled();
        objects.iter().all(|a| a.item == first.item
            && !hauled.iter().chain(after.stock()).chain(self.nodes.iter().flat_map(|n| &n.objects)).any(|b| overlaps(a, b)))
    }
    fn place(&mut self, p: V3, objects: Stock, dir: V2) -> i32 {
        let length = length(dir);
        let id = self.nodes.len();
        let seed = (hash32(objects[0].id as u32) & !1) | (objects.len() > 1) as u32;
        let axis = if length > 0.0001 { dir / length } else { radial((seed & 255) as f32 * TAU / 256.).xz() };
        self.nodes.push(Resource { p, objects, seed, dropped: true, axis, ..Default::default() });
        self.ground.push(V2::ZERO);
        self.append(id);
        self.revision += 1;
        id as i32
    }
    fn append(&mut self, i: usize) {
        let (node, slope) = (&self.nodes[i], self.ground[i]);
        self.geometry.append(&mut self.mesh, node.solid(), |out| if !node.objects.is_empty() { resource_mesh(out, node, slope) });
    }
    pub(crate) fn redraw(&mut self, i: usize) {
        let (node, slope) = (&self.nodes[i], self.ground[i]);
        self.geometry.replace(&mut self.mesh, i, |out| if !node.objects.is_empty() { resource_mesh(out, node, slope) });
        self.revision += 1;
    }
}
