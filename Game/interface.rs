pub use crate::panel_layout::*;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PanelAction { #[default] None, Search, Save, Size, ToolSize, Share, Rename, Write }
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gesture { #[default] None, Item, Aim, Turn, Inspect, Effort }
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drag { pub id: u64, pub model: Item, pub right: bool, pub moving: bool, pub start: V2 }

#[derive(Clone)]
pub struct Interface {
    pub hands: crate::field_ui::Hands,
    pub mode: crate::mode::Mode,
    /// The first screen, which stands where the field notes would.
    pub title: Option<crate::title::Title>,
    pub bench: work::Bench,
    pub projects: bool, pub wagon: bool, pub layering: bool,
    pub open: bool, pub notes: bool, pub hidden: bool, pub locked: bool,
    pub axe_practice: bool, pub survival: bool, pub home_hints: bool,
    pub catalog: bool, pub carried: bool, pub models: bool, pub grip: bool, pub orbiting: bool, pub using_tool: bool, pub adjusting: bool,
    pub basket: i32, pub pack_page: i32, pub storage_page: i32,
    pub selected_model: Item,
    pub focus: u64, pub pinned: u64,
    pub pointer: V2,
    pub rotation: f32,
    pub lineage: Vec<usize>,
    pub page: usize,
    pub gesture: Gesture,
    pub drag: Drag,
}
impl Default for Interface {
    fn default() -> Interface {
        Interface {
            hands: Default::default(), mode: Default::default(), title: None, bench: Default::default(), projects: false, wagon: false, layering: false, open: false, notes: false, hidden: false, locked: false,
            axe_practice: false, survival: false, home_hints: true, catalog: false, carried: true, models: false, grip: false, orbiting: false,
            using_tool: false, adjusting: false, basket: -1, pack_page: 0, storage_page: 0, selected_model: Item::Count, focus: 0, pinned: 0,
            pointer: v2(-1., -1.), rotation: -0.72, lineage: Vec::new(), page: 0, gesture: Gesture::None, drag: Drag::default(),
        }
    }
}
/// The same object, or neither.
#[inline] pub fn same_object(a: Option<&ArtifactRef>, b: Option<&ArtifactRef>) -> bool {
    match (a, b) { (Some(a), Some(b)) => Arc::ptr_eq(a, b), (None, None) => true, _ => false }
}
use std::sync::Arc;
use PanelLayout as L;

impl Interface {
    /// `pack_at` for a point outside the grid.
    pub const OUTSIDE: i32 = -99;
    pub fn tag(id: u64) -> String { format!("{:06X}", id & 0xffffff) }
    pub fn cancel(&mut self) { self.gesture = Gesture::None; self.drag = Drag::default(); }
    pub fn choose_model(&mut self, kind: Item) {
        self.selected_model = kind;
        self.bench.status = format!("{} model selected. Click a slot.", item_name(kind));
    }
    pub fn reset_inspection(&mut self) { self.lineage.clear(); self.page = 0; }
    pub fn back(&mut self) { self.lineage.pop(); self.page = 0; }
    pub fn rotate(&mut self, amount: f32) { self.rotation = (self.rotation + amount) % TAU; }
    pub fn working(&self) -> bool { self.bench.open && !self.catalog }
    pub fn storing(&self) -> bool { self.basket >= 0 && !self.bench.open }
    pub fn mockups(&self) -> bool { self.working() && self.models }
    pub fn layout<'a>(&self, w: &'a World, right: bool) -> &'a Pockets {
        if right { &w.storage.baskets[self.basket as usize].pockets } else { &w.survival.inv.pockets }
    }
    fn layout_mut<'a>(&self, w: &'a mut World, right: bool) -> &'a mut Pockets {
        if right { &mut w.storage.baskets[self.basket as usize].pockets } else { &mut w.survival.inv.pockets }
    }
    pub fn find(&self, w: &World, id: u64, right: bool) -> Option<ArtifactRef> {
        if id == 0 { return None; }
        if !right { return w.survival.inv.find_id(id); }
        if !w.storage.valid(self.basket) { return None; }
        w.storage.baskets[self.basket as usize].contents.iter().find(|a| a.id == id).cloned()
    }
    pub fn selected(&self, w: &World) -> Option<ArtifactRef> { self.find(w, self.focus, !self.carried) }
    pub fn subject_object(&self, w: &World) -> Option<ArtifactRef> {
        let mut object = self.selected(w)?;
        for &k in &self.lineage {
            let Some(part) = object.parts.get(k).cloned() else { break };
            object = part;
        }
        Some(object)
    }
    pub fn select(&mut self, w: &World, id: u64, right: bool, reveal: bool) {
        if self.find(w, id, right).is_none() { return; }
        if self.focus != id { self.reset_inspection(); }
        self.focus = id; self.carried = !right;
        if reveal {
            let page = max(0, self.layout(w, right).locate(id) / Pockets::PAGE_SIZE);
            if right { self.storage_page = page } else { self.pack_page = page }
        }
    }
    fn first_slot(&self, w: &World, right: bool) -> Option<u64> { self.layout(w, right).slots.iter().copied().find(|&id| id != 0) }
    pub fn sync(&mut self, w: &mut World) {
        let inv = &mut w.survival.inv;
        inv.arrange();
        self.pack_page = clamp(self.pack_page, 0, inv.pockets.pages() - 1);
        if !w.storage.valid(self.basket) { self.basket = -1; }
        else {
            let cargo = &mut w.storage.baskets[self.basket as usize];
            cargo.pockets.sync(&cargo.contents, None);
            cargo.pockets.packing.reconcile(&cargo.contents, true);
            self.storage_page = clamp(self.storage_page, 0, cargo.pockets.pages() - 1);
        }
        if inv.find_id(self.pinned).is_none() { self.pinned = 0; }
        if self.selected(w).is_none() || (!self.carried && !self.storing()) {
            self.reset_inspection(); self.focus = 0; self.carried = true;
            if let Some(id) = self.first_slot(w, false) { self.select(w, id, false, true); }
            if self.focus == 0 && self.storing() && let Some(id) = self.first_slot(w, true) { self.select(w, id, true, true); }
        }
    }
    /// Open the pack, beside a basket when `storage` is not negative.
    pub fn show(&mut self, w: &mut World, storage: i32) {
        self.hands = Default::default();
        if w.housing.active { w.housing.toggle(); }
        w.actions.release(); w.tool.tipping = false; w.meadow.mower.powered = false;
        self.open = true; self.notes = false; self.title = None; self.projects = false; self.bench.open = false; self.catalog = false; self.cancel();
        self.reset_inspection(); self.pinned = 0; self.rotation = -0.72; self.pointer = v2(-1., -1.);
        self.basket = storage; self.storage_page = 0; self.sync(w);
    }
    pub fn close(&mut self) {
        self.hands = Default::default();
        self.cancel();
        self.bench.open = false; self.catalog = false; self.open = false; self.notes = false; self.title = None; self.basket = -1;
    }
    pub fn inventory(&mut self, w: &mut World) {
        self.hands = Default::default();
        self.projects = false; self.bench.open = false; self.catalog = false; self.models = false; self.sync(w);
        if self.bench.show_result { self.select(w, self.bench.a, false, true); }
    }
    pub fn library(&mut self, w: &mut World) {
        self.hands = Default::default();
        if self.bench.key.is_empty() && self.bench.filter.is_empty() { self.bench.key = "field.Stone@1".into(); }
        self.projects = false; self.bench.open = true; self.catalog = true; self.bench.list(); self.sync(w);
    }
    pub fn work_view(&mut self, w: &mut World) {
        self.hands = Default::default();
        self.projects = false; self.catalog = false; self.models = false; self.grip = false; self.orbiting = false;
        self.using_tool = false; self.adjusting = false; self.selected_model = Item::Count;
        let b = &mut self.bench;
        b.open = true;
        if w.notebook.job.active() { b.show(w, None); }
        else if b.preview.is_none() && b.draft.steps.is_empty() { b.fresh(w, None); }
        else if b.show_result && w.survival.inv.find_id(b.a).is_none() { b.fresh(w, None); }
        else { b.refresh(w); }
        self.sync(w);
    }
    pub fn follow(&mut self, w: &mut World, start: bool) {
        if self.bench.key.is_empty() { return; }
        self.bench.edit(w, start); self.work_view(w); self.models = !start;
    }
    pub fn new_work(&mut self, w: &mut World, obj: Option<ArtifactRef>) { self.bench.fresh(w, obj); self.work_view(w); }
    pub fn cycle_object(&mut self, w: &World, delta: i32) {
        let Some(p) = self.selected(w) else { return };
        let list = if self.carried { w.survival.inv.of(p.item) } else { w.storage.baskets[self.basket as usize].of(p.item) };
        let n = list.len() as i32;
        let i = list.iter().position(|a| Arc::ptr_eq(a, &p)).unwrap_or(list.len()) as i32;
        self.select(w, list[((i + delta + n) % n) as usize].id, !self.carried, true);
    }
    pub fn navigate(&mut self, w: &World, x: i32, y: i32) {
        let grid = self.layout(w, !self.carried);
        let (mut i, n) = (grid.locate(self.focus), grid.pages() * Pockets::PAGE_SIZE);
        for _ in 0..n {
            i = (i + x + Pockets::COLUMNS * y + n) % n;
            if grid.at(i) != 0 { self.select(w, grid.at(i), !self.carried, true); return; }
        }
    }
    pub fn toggle_side(&mut self, w: &World) {
        if !self.storing() { return; }
        let right = self.carried;
        if let Some(id) = self.first_slot(w, right) { self.select(w, id, right, true); }
    }
    pub fn can_unlash(item: Item) -> bool {
        matches!(item, Item::Assembly | Item::Bow | Item::Axe | Item::Pick | Item::Spade | Item::Pack)
    }
    pub fn unlash(&mut self, w: &mut World) {
        if self.storing() || !self.carried || !self.lineage.is_empty() { return; }
        if let Some(obj) = self.selected(w) && Actions::unlash(w, &obj) {
            self.pinned = 0; self.sync(w); self.select(w, obj.parts[0].id, false, true);
        }
    }
    pub fn pair_branch(&mut self, w: &mut World) {
        let Some(obj) = self.selected(w).filter(|a| a.item == Item::Stick) else { return };
        if self.pinned == obj.id { self.pinned = 0; return; }
        if self.pinned != 0 {
            let first = w.survival.inv.find_id(self.pinned);
            self.new_work(w, first);
            self.bench.operation(w, work::Op::String);
            self.bench.assign(w, 1, Some(obj), Item::Count); self.bench.refresh(w); self.pinned = 0;
        } else { self.pinned = obj.id; self.cycle_object(w, 1); }
    }
    pub fn shortcut(inv: &Inventory, slot: i32) -> Option<ArtifactRef> {
        if slot <= 0 || slot > 4 { return None; }
        inv.find_id(inv.shortcuts[slot as usize - 1]).filter(|a| !same_object(Some(a), inv.hauled().as_ref()))
            .or_else(|| inv.find(BELT[slot as usize]))
    }
    pub fn equip(w: &mut World, obj: Option<&ArtifactRef>) -> bool {
        let inv = &mut w.survival.inv;
        let Some(obj) = obj.filter(|a| !same_object(Some(a), inv.hauled().as_ref())) else { return false };
        if obj.form == Form::Book { w.actions.flash("J   Read the logbook"); return false; }
        if obj.item == Item::Arrow && inv.has(Item::Bow, 1) {
            if !Actions::equip(w, Item::Bow) { return false; }
            w.survival.inv.prefer(obj.id);
            return true;
        }
        if slot_for(obj.item) > 0 {
            if w.tool.busy() || w.tool.load.volume() != 0 {
                w.actions.flash("Finish using the spade first"); return false;
            }
            inv.prefer(obj.id);
            return Actions::equip(w, obj.item);
        }
        Actions::use_object(w, obj, Motion::Swing, work::nearest(obj, obj.grip))
    }
    pub fn quick_use(w: &mut World, slot: i32) -> bool {
        let object = Self::shortcut(&w.survival.inv, slot);
        if object.is_some() { Self::equip(w, object.as_ref()) } else { Actions::equip(w, BELT[slot as usize]) }
    }
    pub fn place(&mut self, w: &mut World, obj: Option<ArtifactRef>) {
        let Some(obj) = obj else { return };
        if obj.item == Item::Cord || obj.item == Item::Fibre {
            w.actions.flash("Weave or bind loose strands before building"); return;
        }
        if !Actions::build_mode(w) { return; }
        let (h, inv) = (&mut w.housing, &w.survival.inv);
        h.free_build = true; h.hinged = false; h.tilt = Default::default(); h.selected_member = obj.id;
        let (stock, hauled) = (inv.stock(), inv.hauled());
        h.choice_index = if same_object(Some(&obj), hauled.as_ref()) { 0 } else {
            hauled.is_some() as i32 + stock.iter().position(|a| Arc::ptr_eq(a, &obj)).unwrap_or(stock.len()) as i32
        };
        self.close();
    }
    /// Move the selected piece, or everything like it, across the open basket.
    /// A negative `destination` leaves the placement to the packing.
    pub fn transfer(&mut self, w: &mut World, all: bool, destination: i32, turn: i32) {
        let Some(obj) = self.selected(w).filter(|_| self.storing()) else { return };
        let (deposit, kind, basket) = (self.carried, obj.item, self.basket);
        let inv = &w.survival.inv;
        if deposit && same_object(Some(&obj), inv.hauled().as_ref()) { w.actions.flash("Set the timber down first"); return; }
        let held = deposit && kind == w.actions.held && (all || same_object(Some(&obj), inv.find(kind).as_ref()));
        if held && (w.tool.busy() || w.tool.load.volume() != 0 || w.actions.swing > 0.) {
            w.actions.flash("Finish using the tool first"); return;
        }
        let mut planned = None;
        if destination >= 0 {
            let mut plan = self.layout(w, deposit).packing.clone();
            if !plan.shift(&obj, destination, turn) { w.actions.flash("That shape won't fit here"); return; }
            planned = Some(plan);
        }
        let qty = if all { w.storage.transfer_limit(basket, inv, kind, deposit) } else { 1 };
        if w.storage.shift(basket, &mut w.survival.inv, kind, if deposit { qty } else { -qty }, if all { 0 } else { obj.id }) {
            if held { Actions::equip(w, Item::Count); }
            w.actions.sound(Cue::Pickup);
            self.sync(w);
            if let Some(plan) = planned { self.layout_mut(w, deposit).packing = plan; }
            self.select(w, obj.id, deposit, true);
        }
        w.actions.flash(w.storage.feedback.clone());
    }
    pub fn primary(&mut self, w: &mut World, all: bool) {
        if self.storing() { self.transfer(w, all, -1, 0); return; }
        let Some(obj) = self.selected(w) else { return };
        if self.field() { self.hand_action(w, w.body.view, obj); return; }
        if slot_for(obj.item) > 0 { if Self::equip(w, Some(&obj)) { self.close(); } }
        else if obj.item == Item::Stick && w.survival.inv.has(Item::Stick, 2) { self.pair_branch(w); }
        else { self.new_work(w, Some(obj)); }
    }
    pub fn discard(&mut self, w: &mut World, e: Eye, all: bool) {
        let obj = self.selected(w);
        if !self.open || !self.carried || self.storing() || !self.lineage.is_empty() { return; }
        let Some(obj) = obj else { return };
        let item = obj.item;
        let count = if all { w.survival.inv.count(item) } else { 1 };
        Actions::discard(w, e, Stack::new(item, count), if all { 0 } else { obj.id });
        self.sync(w);
    }
    pub fn apply(&mut self, w: &mut World, eye: Eye, repeat: bool) {
        if self.bench.show_result { return; }
        if self.survival && !crate::joinery::nearby(w, eye)
            && !matches!(self.bench.cursor.op, work::Op::Strike | work::Op::Scrape | work::Op::Twist | work::Op::Bind | work::Op::Unbind) {
            self.bench.status = "Bring this project to a crafting bench".into();
            return;
        }
        self.bench.apply(w, eye, repeat);
        self.models = false; self.using_tool = false; self.grip = false; self.orbiting = false;
        self.sync(w);
        if self.bench.show_result {
            self.adjusting = false;
            self.select(w, self.bench.a, false, true);
            if let Some(result) = w.survival.inv.find_id(self.bench.a) {
                if result.item == Item::Assembly { self.bench.cursor.grip = result.grip; }
                self.bench.motion = match result.item { Item::Bow => 5, Item::Spade => 4, _ => 1 };
            }
        }
        self.bench.refresh(w);
    }
    pub fn undo(&mut self, w: &World) {
        let b = &mut self.bench;
        if b.following { return; }
        let Some(step) = b.draft.steps.pop() else { return };
        b.cursor = step; b.recorded = false;
        b.a = 0; b.b = 0; b.show_result = false; b.gather(&w.survival.inv); b.status = "Last step reopened".into();
    }
    pub fn link(&mut self, second: bool) {
        let b = &mut self.bench;
        if b.following || b.grouped() || b.draft.steps.is_empty() || (second && !b.cursor.needs_tool()) { return; }
        let last = b.draft.steps.len() as i32 - 1;
        let role = if second { &mut b.cursor.tool } else { &mut b.cursor.target };
        role.from = if role.from < 0 { last } else { -1 };
        b.status = if role.from < 0 { "Link removed".into() } else { format!("Linked to step {}", role.from + 1) };
        if second { b.b = 0 } else { b.a = 0 }
    }
    pub fn adjust(&mut self, index: i32, d: i32) {
        let s = &mut self.bench.cursor;
        let step = d as f32;
        match index {
            0 if s.op == work::Op::Weave => s.strands = clamp(s.strands + d, 2, 40),
            0 => s.effort = clamp(s.effort + step, 1., 50.),
            4 => s.at.z += step * 0.006,
            _ => s.angles[index as usize - 1] += step * PI / 24.,
        }
    }
    pub fn socket_at(&self, p: V2) -> i32 {
        let b = &self.bench;
        if !self.working() || b.show_result || self.using_tool { return -1; }
        let found = if b.grouped() { (0..b.inputs.len() as i32).find(|&i| L::supply_cell(i).contains(p)) }
            else { (0..=b.cursor.needs_tool() as i32).find(|&i| L::role_cell(i).contains(p)) };
        found.unwrap_or(-1)
    }
    pub fn view_rect(b: &work::Bench) -> Rect {
        let mut r = L::PREVIEW_WORK;
        if b.grouped() && !b.show_result && b.inputs.len() > 7 { r.y += 62.; r.h -= 62.; }
        r
    }
    pub fn tile_at(&self, p: V2, right: bool) -> i32 {
        (0..Pockets::PAGE_SIZE).find(|&i| L::cell(i, right).contains(p)).unwrap_or(-1)
    }
    pub fn index_at(&self, p: V2, right: bool) -> i32 {
        let i = self.tile_at(p, right);
        if i < 0 { -1 } else { i + if right { self.storage_page } else { self.pack_page } * Pockets::PAGE_SIZE }
    }
    pub fn pack_at(&self, w: &World, p: V2, right: bool) -> i32 {
        let pack = &self.layout(w, right).packing;
        let first = if right { 0 } else { PackingLayout::TOW };
        (first..pack.cols * pack.rows).find(|&at| L::pack_cell(pack, at, right).contains(p)).unwrap_or(Self::OUTSIDE)
    }
    pub fn id_at(&self, w: &World, p: V2, right: bool) -> u64 {
        if self.bench.open { return self.layout(w, right).at(self.index_at(p, right)); }
        let at = self.pack_at(w, p, right);
        if at == PackingLayout::TOW && let Some(hauled) = w.survival.inv.hauled() { return hauled.id; }
        self.layout(w, right).packing.top(at)
    }
    /// What dropping `a` on `b` starts. `Guide` when they do not combine.
    pub fn pairing(a: Item, b: Item) -> work::Op {
        use Item::*;
        match (a, b) {
            (Fibre, Fibre) => work::Op::Twist,
            (Stone, Stone) => work::Op::Strike,
            (Stick, Stick) => work::Op::String,
            (Stone, Stick | Log) => work::Op::Scrape,
            (Stick | Log | Assembly, Stone | Assembly) => work::Op::Bind,
            _ => work::Op::Guide,
        }
    }
    pub fn combine(&mut self, w: &mut World, mut source: ArtifactRef, mut dest: ArtifactRef) {
        let op = Self::pairing(source.item, dest.item);
        if op == work::Op::Bind { std::mem::swap(&mut source, &mut dest); }
        self.new_work(w, Some(dest));
        let b = &mut self.bench;
        b.b = source.id;
        b.cursor.tool = work::Role { kind: source.item, ..Default::default() };
        b.operation(w, op);
        b.refresh(w);
    }
    /// Where the dragged piece would lie with its grabbed cell on `to`,
    /// turned to the first orientation that fits.
    pub fn landing(&self, w: &World, d: &Drag, to: i32, right: bool) -> PackingEntry {
        let src = &self.layout(w, d.right).packing;
        let dst = &self.layout(w, right).packing;
        let Some(e) = src.find(d.id) else { return PackingEntry { id: 0, at: Self::OUTSIDE, turn: 0, shape: Default::default(), kind: Item::Count } };
        let mut result = e.clone();
        result.at = to;
        if to < 0 { return result; }
        let from = self.pack_at(w, d.start, d.right);
        let obj = self.find(w, d.id, d.right);
        for i in 0..4 {
            let mut trial = e.clone();
            trial.turn = (trial.turn + i) % 4;
            if i > 0 { trial.shape = PackingLayout::project(obj.as_ref().expect("dragged piece"), trial.turn); }
            let Some(&offset) = trial.shape.cells.first() else { continue };
            let (mut dx, mut dy) = (offset % trial.shape.w, offset / trial.shape.w);
            if i == 0 && e.at >= 0 && src.covers(e, from) {
                dx = from % src.cols - e.at % src.cols; dy = from / src.cols - e.at / src.cols;
            }
            let (x, y) = (to % dst.cols - dx, to / dst.cols - dy);
            trial.at = if x < 0 || y < 0 { Self::OUTSIDE } else { x + y * dst.cols };
            if i == 0 { result = trial.clone(); }
            if dst.fits(&trial) { return trial; }
        }
        result
    }
    pub fn change_page(&mut self, w: &World, right: bool, d: i32) {
        let last = self.layout(w, right).pages() - 1;
        let page = if right { &mut self.storage_page } else { &mut self.pack_page };
        *page = clamp(*page + d, 0, last);
    }
    pub fn scroll(&mut self, w: &mut World, pos: V2, delta: f32) {
        if delta == 0. { return; }
        let d = if delta > 0. { -1 } else { 1 };
        if pos.x < 477. || (self.storing() && pos.x > 800.) {
            if !self.mockups() { self.change_page(w, pos.x > 800., d); }
        } else if self.catalog { self.bench.browse(d); }
        else if self.working() && Self::view_rect(&self.bench).contains(pos) {
            self.bench.zoom = clamp(self.bench.zoom * (0.02 * delta).exp(), 0.35, 6.); self.bench.refresh(w);
        } else if !self.storing() { self.rotate(delta * 0.031); }
    }
    pub fn assign(&mut self, w: &mut World, index: i32, held: &Drag) {
        if held.right { return; }
        let object = self.find(w, held.id, held.right);
        if self.bench.assign(w, index, object, held.model) { self.selected_model = Item::Count; }
        self.bench.refresh(w);
    }
    pub fn release(&mut self, w: &mut World, eye: Eye, p: V2, twice: bool, all: bool) {
        self.pointer = p;
        let held = self.drag;
        let item = self.gesture == Gesture::Item;
        self.cancel();
        if !item || !self.open { return; }
        let obj = self.find(w, held.id, held.right);
        if !held.moving && distance(p, held.start) < 5. {
            if valid_item(held.model) { self.choose_model(held.model); return; }
            let Some(obj) = obj else { return };
            self.select(w, held.id, held.right, false);
            if !held.right && !self.bench.open && !self.storing() && obj.item == Item::Arrow && w.actions.held != Item::Arrow {
                w.survival.inv.prefer(obj.id);
            }
            if twice && !self.bench.open { self.primary(w, all); }
            return;
        }
        let index = self.socket_at(p);
        if index >= 0 { self.assign(w, index, &held); return; }
        let Some(obj) = obj else { return };
        if self.working() && L::PREVIEW_WORK.contains(p) && !self.bench.grouped() && !self.bench.show_result && !self.using_tool {
            let b = &self.bench;
            let second = b.cursor.needs_tool() && b.a != 0 && b.a != held.id;
            self.assign(w, second as i32, &held); return;
        }
        if self.field() && !held.right {
            if self.hands.reading || self.hands.station { return; }
            if crate::field_ui::MAT.contains(p) || L::MAKE_BUTTON.contains(p) {
                if self.hands.parts != [0;3] { self.add_part(w, &obj); }
                else if let Some(other) = self.selected(w) && other.id != obj.id { self.pair_in_hand(w, &obj, &other); }
                else { self.hand_action(w, eye, obj); }
                return;
            }
            if p.y < 128. || L::THROW_BUTTON.contains(p) { return; }
        }
        if !held.right && L::WORK_TAB.contains(p) {
            if self.survival && !crate::joinery::nearby(w, eye) { w.actions.flash("Use a crafting bench for designs"); }
            else { self.new_work(w, Some(obj)); }
            return;
        }
        let right = self.storing() && p.x > 800.;
        if !self.bench.open {
            let at = self.pack_at(w, p, right);
            if at != Self::OUTSIDE {
                let other = self.find(w, self.layout(w, right).packing.top(at), right);
                let dest = self.landing(w, &held, at, right);
                self.select(w, held.id, held.right, false);
                if self.field() && !all && !self.layering && let Some(o) = &other && o.id != obj.id {
                    if self.hands.parts != [0;3] && self.hands.parts.contains(&o.id) { self.add_part(w, &obj); return; }
                    if self.pair_in_hand(w, &obj, o) { return; }
                }
                let partner = other.filter(|o| !self.field() && !self.storing() && !self.layering && !all && !Arc::ptr_eq(o, &obj)
                    && Self::pairing(obj.item, o.item) != work::Op::Guide);
                if let Some(other) = partner { self.combine(w, obj, other); }
                else if held.right != right {
                    if dest.at >= 0 { self.transfer(w, false, dest.at, dest.turn); }
                    else { w.actions.flash("Choose a space on the grid"); }
                } else {
                    let pack = &mut self.layout_mut(w, right).packing;
                    if pack.find(held.id).is_none() || !pack.shift(&obj, dest.at, dest.turn) {
                        w.actions.flash("No room there. Try rotating the piece.");
                    }
                }
                return;
            }
        }
        let to = if self.bench.open { self.index_at(p, right) } else { -1 };
        if to >= 0 && !self.mockups() {
            if held.right == right {
                self.layout_mut(w, right).shift(held.id, to); self.sync(w); self.select(w, held.id, right, true);
            } else {
                self.select(w, held.id, held.right, false); self.transfer(w, false, to, 0);
            }
            return;
        }
        if self.working() { return; }
        if self.storing() {
            if L::STORE_BUTTON.contains(p) { self.select(w, held.id, held.right, false); self.transfer(w, false, -1, 0); }
            return;
        }
        if let Some(i) = (1..=4).find(|&i| L::quick(i).contains(p)) { w.survival.inv.pin(i - 1, held.id); return; }
        if self.catalog { return; }
        if self.projects {
            if p.x > 478. {
                let complete = if self.wagon { w.industry.cart.complete() } else { w.industry.hearth.complete() };
                let op = if !complete { 0 } else if !self.wagon && crate::handcraft::wood(&obj) { 1 } else { 2 };
                let message = Industry::act(w, eye, self.wagon, op, Some(obj));
                w.actions.flash(message); self.sync(w);
            }
            return;
        }
        if L::MAKE_BUTTON.contains(p) { self.new_work(w, Some(obj)); }
        else if L::PUT_BUTTON.contains(p) { if Self::equip(w, Some(&obj)) { self.close(); } }
        else if L::PLACE_BUTTON.contains(p) { self.place(w, Some(obj)); }
        else if L::DROP_BUTTON.contains(p) { self.select(w, held.id, false, false); self.discard(w, eye, false); }
        else if L::THROW_BUTTON.contains(p) && Actions::cast(w, eye, Some(&obj)) { self.close(); }
    }
    pub fn effort(&mut self, w: &World, p: V2) {
        self.bench.cursor.effort = clamp((50. * (p.x - L::EFFORT_BAR.x) / L::EFFORT_BAR.w).round(), 1., 50.);
        self.bench.status.clear(); self.bench.refresh(w);
    }
    /// The pointer moved to `p` by `delta`.
    pub fn shift(&mut self, w: &mut World, p: V2, delta: V2, mark: bool) {
        self.pointer = p;
        match self.gesture {
            Gesture::Effort => self.effort(w, p),
            Gesture::Item => if !self.drag.moving && distance(p, self.drag.start) >= 5. {
                self.drag.moving = true;
                if self.field() { self.preview_binding(w); }
            },
            Gesture::Inspect => self.rotate(delta.x * 0.016),
            Gesture::Turn => { self.bench.orbit += v3(delta.y, delta.x, 0.) * 0.013; self.bench.refresh(w); }
            Gesture::Aim if L::PREVIEW_WORK.contains(p) => { self.bench.point(w, p, mark || self.grip); self.bench.refresh(w); }
            _ => {}
        }
    }
    pub fn kit_click(&mut self, w: &mut World, e: Eye, p: V2, all: bool) {
        if self.storing() {
            if L::STORE_BUTTON.contains(p) || L::STORE_ALL_BUTTON.contains(p) {
                self.transfer(w, all || L::STORE_ALL_BUTTON.contains(p), -1, 0);
            } else if L::DISMANTLE_BUTTON.contains(p) && Storage::target(w, e) == self.basket {
                if Storage::dismantle(w, e) { w.actions.sound(Cue::Knock); self.close(); }
                w.actions.flash(w.storage.feedback.clone());
            }
            return;
        }
        if let Some(i) = (0..5).find(|&i| L::quick(i).contains(p)) {
            if Self::quick_use(w, i) { self.close(); }
            return;
        }
        let Some(obj) = self.selected(w) else {
            if L::MAKE_BUTTON.contains(p) { self.library(w); }
            return;
        };
        let whole = self.lineage.is_empty();
        if L::PREVIOUS_OBJECT.contains(p) { self.cycle_object(w, -1); }
        else if L::NEXT_OBJECT.contains(p) { self.cycle_object(w, 1); }
        else if L::PREVIEW_BOX.contains(p) { self.gesture = Gesture::Inspect; }
        else if L::TURN_BUTTON.contains(p) { self.rotate(0.72); }
        else if L::PARENT_BUTTON.contains(p) { self.back(); }
        else if L::MORE_BUTTON.contains(p) {
            let parts = self.subject_object(w).map_or(0, |a| a.parts.len());
            if parts > 6 { self.page = (self.page + 6) % (parts.div_ceil(6) * 6); }
        } else if L::UNLASH_BUTTON.contains(p) { self.unlash(w); }
        else if L::PAIR_BUTTON.contains(p) && whole { self.pair_branch(w); }
        else if whole && L::MAKE_BUTTON.contains(p) { self.new_work(w, Some(obj)); }
        else if whole && L::PUT_BUTTON.contains(p) { if Self::equip(w, Some(&obj)) { self.close(); } }
        else if whole && L::PLACE_BUTTON.contains(p) { self.place(w, Some(obj)); }
        else if L::DROP_BUTTON.contains(p) { self.discard(w, e, all); }
        else if whole && L::THROW_BUTTON.contains(p) { if Actions::cast(w, e, Some(&obj)) { self.close(); } }
        else {
            let parts = self.subject_object(w).map_or(0, |a| a.parts.len());
            if let Some(i) = (0..6).find(|&i| L::part_cell(i).contains(p) && i as usize + self.page < parts) {
                self.lineage.push(i as usize + self.page); self.page = 0;
            }
        }
    }
    /// The guide that follows a finished piece. Empty when there is none.
    pub fn suggestion(&self) -> &'static str {
        let b = &self.bench;
        if !b.show_result || b.book.is_none() { return ""; }
        match b.cursor.op {
            work::Op::Strike if self.axe_practice => "field.Cord@1",
            work::Op::Strike => "field.stake@1",
            work::Op::Twist => "field.hatchet@1",
            _ => "",
        }
    }
    fn work_click(&mut self, w: &mut World, e: Eye, p: V2, mark: bool) -> PanelAction {
        match self.work_press(w, e, p, mark) {
            Some(response) => response,
            None => { self.bench.refresh(w); PanelAction::None }
        }
    }
    /// None asks for a new preview.
    fn work_press(&mut self, w: &mut World, e: Eye, p: V2, mark: bool) -> Option<PanelAction> {
        const DONE: Option<PanelAction> = Some(PanelAction::None);
        let index = self.socket_at(p);
        if index >= 0 {
            if self.mockups() {
                if valid_item(self.selected_model) { self.assign(w, index, &Drag { model: self.selected_model, ..Default::default() }); }
                else { self.bench.status = "Choose a model on the left first".into(); }
            } else if let Some(obj) = self.selected(w) { self.assign(w, index, &Drag { id: obj.id, ..Default::default() }); }
            return DONE;
        }
        let b = &mut self.bench;
        if b.following && p.x < 477. && p.y > 500. { return DONE; }
        if b.show_result && L::WORK_MORE.contains(p) { let a = w.survival.inv.find_id(b.a); self.new_work(w, a); return DONE; }
        if b.show_result && L::NEXT_RECIPE.contains(p) {
            let next = self.suggestion();
            if !next.is_empty() {
                self.bench.filter.clear(); self.bench.key = next.into(); self.bench.list(); self.follow(w, true);
            }
            return DONE;
        }
        if L::ADD_BUTTON.contains(p) && !b.following && !b.show_result { b.append(false); }
        else if L::UNDO_BUTTON.contains(p) && !b.show_result { self.undo(w); }
        else if L::LEARN_BUTTON.contains(p) { b.learn(w, e); self.using_tool = false; }
        else if L::SAVE_BUTTON.contains(p) {
            if b.show_result {
                b.learn(w, e);
                if b.show_result { return DONE; }
                b.refresh(w);
            }
            return Some(PanelAction::Save);
        } else if L::MODEL_BUTTON.contains(p) && !b.following && !b.show_result && !b.grouped() { self.models = true; }
        else if L::REAL_BUTTON.contains(p) { self.models = false; }
        else if L::RESET_BUTTON.contains(p) { b.zoom = 1.; b.orbit = V3::ZERO; }
        else if L::AIM_BUTTON.contains(p) { self.orbiting = false; self.grip = false; }
        else if L::ORBIT_BUTTON.contains(p) { self.orbiting = true; self.grip = false; }
        else if L::ZOOM_IN.contains(p) || L::ZOOM_OUT.contains(p) {
            b.zoom = clamp(b.zoom * if L::ZOOM_IN.contains(p) { 1.25 } else { 0.8 }, 0.35, 6.);
        } else if Self::view_rect(b).contains(p) {
            let turn = self.orbiting || (b.show_result && !self.grip && !mark) || (!b.show_result && b.grouped());
            self.gesture = if turn { Gesture::Turn } else { Gesture::Aim };
            if !turn { b.point(w, p, self.grip || mark); }
        } else if b.show_result || self.using_tool {
            if L::MOTION_BUTTON.contains(p) { b.motion = b.motion % 5 + 1; }
            else if L::EQUIP_BUTTON.contains(p) {
                let motion = Motion::from_index(b.motion as _).expect("motion");
                let grip = b.cursor.grip;
                let used = w.survival.inv.find_id(b.a).is_some_and(|obj| {
                    let hand = work::nearest(&obj, grip);
                    Actions::use_object(w, &obj, motion, hand)
                });
                if used { self.close(); } else { b.status = "Choose an object you can use".into(); }
            } else if L::USE_BUTTON.contains(p) { self.grip = !self.grip; self.orbiting = false; }
            else if L::RETURN_BUTTON.contains(p) { if b.show_result { self.inventory(w); } else { self.using_tool = false; } }
            else if L::ANOTHER_BUTTON.contains(p) {
                if !b.key.is_empty() && b.show_result { self.library(w); }
                else { let a = w.survival.inv.find_id(b.a); self.new_work(w, a); }
            } else { for i in 0..5 { if L::motion_choice(i).contains(p) { b.motion = i + 1; } } }
        } else if L::APPLY_BUTTON.contains(p) {
            let repeat = b.multi_pass() && L::REPEAT_BUTTON.contains(p);
            self.apply(w, e, repeat);
        } else if !b.following && L::TRY_BUTTON.contains(p) && !b.grouped() && b.a != 0 { self.using_tool = true; }
        else if b.following && !self.adjusting && L::LEAVE_BUTTON.contains(p) { self.library(w); return DONE; }
        else if L::ADJUST_BUTTON.contains(p) && !b.grouped() { self.adjusting = !self.adjusting; }
        else if self.adjusting && !b.grouped() {
            if L::GRIP_BUTTON.contains(p) { self.grip = !self.grip; self.orbiting = false; }
            else if L::FLIP_BUTTON.contains(p) { b.cursor.side = 1 - b.cursor.side; }
            else if L::SIZE_BUTTON.contains(p) { return Some(PanelAction::Size); }
            else if L::TOOL_SIZE_BUTTON.contains(p) && b.cursor.needs_tool() { return Some(PanelAction::ToolSize); }
            else if L::LINK_BUTTON.contains(p) { self.link(false); }
            else if L::LINK_TOOL_BUTTON.contains(p) { self.link(true); }
            else {
                for i in 0..5 {
                    if L::minus(i).contains(p) || L::plus(i).contains(p) { self.adjust(i, if L::plus(i).contains(p) { 1 } else { -1 }); }
                }
            }
        }
        None
    }
    #[allow(clippy::too_many_arguments)]
    pub fn press(&mut self, w: &mut World, e: Eye, p: V2, twice: bool, alt: bool, all: bool, mark: bool) -> PanelAction {
        const NONE: PanelAction = PanelAction::None;
        self.cancel(); self.pointer = p;
        if L::CLOSE_BUTTON.contains(p) { self.close(); return NONE; }
        if !self.open { return NONE; }
        if self.hands.reading && self.hands.leaf >= 5 && crate::logbook::WRITE.contains(p) { return PanelAction::Write; }
        if self.field() && self.field_click(w, e, p) { return NONE; }
        if alt {
            if self.working() && Self::view_rect(&self.bench).contains(p) { self.gesture = Gesture::Turn; }
            else if !self.working() && !self.storing() {
                for i in 1..=4 { if L::quick(i).contains(p) { w.survival.inv.pin(i - 1, 0); } }
                let id = self.id_at(w, p, false);
                if id != 0 && !self.bench.open { self.select(w, id, false, false); self.discard(w, e, all); }
            }
            return NONE;
        }
        if L::KIT_TAB.contains(p) { self.basket = -1; self.inventory(w); return NONE; }
        if self.survival && !self.storing() && !crate::joinery::nearby(w, e) &&
            (L::BOOK_TAB.contains(p) || L::WORK_TAB.contains(p) || L::NEW_BUTTON.contains(p)) {
            w.actions.flash("Use a crafting bench for designs");
            return NONE;
        }
        if L::STORAGE_TAB.contains(p) { self.inventory(w); self.projects = self.basket < 0; return NONE; }
        if L::BOOK_TAB.contains(p) { self.library(w); return NONE; }
        if L::WORK_TAB.contains(p) { self.work_view(w); return NONE; }
        if !self.bench.open && self.basket < 0 && L::COMBINE_TOGGLE.contains(p) { self.layering = !self.layering; return NONE; }
        if L::NEW_BUTTON.contains(p) { self.new_work(w, None); return NONE; }
        if L::SHARE_BUTTON.contains(p) { if !self.bench.open { self.library(w); } return PanelAction::Share; }
        for right in [false, true] {
            if right && !self.storing() { break; }
            if !self.bench.open {
                if let Some(k) = (0..3).find(|&k| L::pack_option(k, right).contains(p)) {
                    return self.pack_choice(w, k, right);
                }
                if self.pack_at(w, p, right) == Self::OUTSIDE { continue; }
                let id = self.id_at(w, p, right);
                if id != 0 { self.gesture = Gesture::Item; self.drag = Drag { id, right, start: p, ..Default::default() }; }
                return NONE;
            }
            if L::pager(true, right).contains(p) || L::pager(false, right).contains(p) {
                if !self.working() {
                    self.change_page(w, right, if L::pager(true, right).contains(p) { 1 } else { -1 });
                    return NONE;
                }
            }
            let index = self.index_at(p, right);
            if index < 0 { continue; }
            if self.mockups() {
                let k = self.tile_at(p, false);
                if k < ITEM_COUNT as i32 {
                    self.gesture = Gesture::Item;
                    self.drag = Drag { model: Item::from_index(k as u32).expect("model"), start: p, ..Default::default() };
                }
                return NONE;
            }
            let id = self.layout(w, right).at(index);
            if id == 0 { return NONE; }
            self.gesture = Gesture::Item; self.drag = Drag { id, right, start: p, ..Default::default() };
            return NONE;
        }
        if self.catalog { return self.catalog_press(w, e, p, twice, all); }
        if self.working() {
            if !self.mockups() && self.layout(w, false).pages() > 1 && (L::work_pager(false).contains(p) || L::work_pager(true).contains(p)) {
                self.change_page(w, false, if L::work_pager(true).contains(p) { 1 } else { -1 }); return NONE;
            }
            let b = &mut self.bench;
            if !b.show_result && !self.using_tool && !b.following && !self.adjusting {
                if let Some(i) = (0..work::Op::Guide as i32).find(|&i| L::operation_cell(i).contains(p)) {
                    b.operation(w, work::Op::from_index(i as _).expect("operation")); b.refresh(w); return NONE;
                }
            }
            let shaping = !b.show_result && !self.using_tool && b.cursor.op <= work::Op::Grind;
            if shaping && !b.following && !self.adjusting && L::EFFORT_BAR.contains(p) {
                self.gesture = Gesture::Effort; self.effort(w, p); return NONE;
            }
            let response = self.work_click(w, e, p, mark);
            if twice && shaping && !self.mockups() && !self.grip && !mark && self.gesture == Gesture::Aim && self.bench.status.is_empty() {
                self.cancel(); self.apply(w, e, false);
            }
            return response;
        }
        if self.projects && p.x > 478. {
            for mode in [false, true] { if L::site_tab(mode).contains(p) { self.wagon = mode; return NONE; } }
            if let Some(i) = (0..7).find(|&i| L::site_action(i).contains(p)) {
                let wagon = self.wagon;
                let ready = if wagon { w.industry.cart.complete() } else { w.industry.hearth.complete() };
                if (!ready && i != 0 && i != 5) || (ready && i == 0) || (wagon && (i == 6 || i == 4)) { return NONE; }
                let obj = self.selected(w);
                let message = Industry::act(w, e, wagon, i, obj);
                w.actions.flash(message); self.sync(w);
                if !wagon && i == 4 && w.industry.hearth.charge.is_empty() && let Some(a) = w.survival.inv.find(Item::Stone) {
                    self.projects = false;
                    self.select(w, a.id, false, false);
                }
            }
            return NONE;
        }
        self.kit_click(w, e, p, all);
        NONE
    }
    /// Rotate, next layer and name, under the grid.
    fn pack_choice(&mut self, w: &mut World, k: i32, right: bool) -> PanelAction {
        let Some(obj) = self.selected(w).filter(|_| right != self.carried) else { return PanelAction::None };
        let focus = self.focus;
        let pack = &mut self.layout_mut(w, right).packing;
        match k {
            0 => if !pack.rotate(&obj) { w.actions.flash("Make space for the rotated piece"); },
            1 => {
                let Some(at) = pack.find(focus).map(|e| pack.first(e)) else { return PanelAction::None };
                if let Some(i) = pack.entries.iter().position(|row| pack.covers(row, at)) { pack.entries[i..].rotate_left(1); }
                let top = pack.top(at);
                self.select(w, top, right, false);
            }
            _ => if !right && !same_object(Some(&obj), w.survival.inv.hauled().as_ref()) { return PanelAction::Rename; },
        }
        PanelAction::None
    }
    fn catalog_press(&mut self, w: &mut World, e: Eye, p: V2, twice: bool, all: bool) -> PanelAction {
        const ROWS: i32 = work::Bench::ROWS;
        if (0..5).any(|i| L::quick(i).contains(p)) { self.kit_click(w, e, p, all); return PanelAction::None; }
        if L::SEARCH_BUTTON.contains(p) { return PanelAction::Search; }
        let b = &mut self.bench;
        let (n, first) = (b.visible.len() as i32, b.first());
        if L::PREVIOUS_LIST.contains(p) || L::NEXT_LIST.contains(p) {
            if n > 0 {
                let next = clamp(first + if L::PREVIOUS_LIST.contains(p) { -ROWS } else { ROWS }, 0, (n - 1) / ROWS * ROWS);
                b.key = b.visible[next as usize].clone();
            }
        } else if L::FOLLOW_BUTTON.contains(p) { self.follow(w, true); }
        else if L::EDIT_BUTTON.contains(p) { self.follow(w, false); }
        else if L::INCLUDE_BUTTON.contains(p) && !b.key.is_empty() && !b.following { b.append(true); self.work_view(w); }
        else if let Some(i) = (0..ROWS).find(|&i| i + first < n && L::recipe_cell(i).contains(p)) {
            b.key = b.visible[(i + first) as usize].clone(); b.status.clear();
            if twice { self.follow(w, true); }
        }
        PanelAction::None
    }
}
