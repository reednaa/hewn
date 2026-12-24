pub use crate::ink::*;
use palette::{BARK, CORAL, CREAM, GOLD, GREY, LEAF, MINT, MUTED, NIGHT, SLATE, TEAL};
use std::sync::Arc;
use Face::{Body, Book, Mono};
use PanelLayout as L;

pub mod palette {
    use crate::math::C;
    pub const NIGHT: C = 0x0b161b;
    pub const BARK: C = 0x17272b;
    pub const LEAF: C = 0x2b4543;
    pub const TEAL: C = 0x1c3b3a;
    pub const SLATE: C = 0x314446;
    pub const GOLD: C = 0xffc578;
    pub const CREAM: C = 0xfff2d7;
    pub const MINT: C = 0x9bdfb4;
    pub const MUTED: C = 0xb7c6b9;
    pub const GREY: C = 0x899c96;
    pub const CORAL: C = 0xff997a;
}
/// The open pack, workbench, journal, projects and storage are drawn by `Ink::panels`.
pub type PanelArt = Ink;

pub fn mass(grams: i32) -> String { format!("{:.2} kg", grams as f32 * 0.001) }
pub fn weight(grams: i32) -> String { if grams < 1000 { format!("{grams} g") } else { mass(grams) } }
pub fn dimensions(a: &Artifact) -> String {
    format!("{:.1} cm   /   {:.1} mm thick   /   {}", a.length * 100., a.diameter * 1000., weight(a.grams))
}
/// The most telling measurement of a specimen, in one line.
pub fn property(a: &Artifact, inv: &Inventory) -> String {
    let m = &a.matter;
    if m.iron != 0 || m.ore != 0 {
        return format!("{} g iron   /   {} g ore   /   {:.0} °C", m.iron / 1000, m.ore / 1000, m.temperature);
    }
    let chipped = a.edge_loss() as f32 * 0.001;
    match a.item {
        Item::Stone | Item::Assembly => {
            let p = ContactProfile::measure(&a.shape, X, Y, a.wear);
            return format!("Face {:.1} × {:.1} mm    •    Cutting {:.0}%    •    Piercing {:.0}%    •    {chipped:.1} g lost",
                p.span * 1000., p.depth * 1000., 100. * p.edge, 100. * p.point);
        }
        Item::Axe | Item::Pick => {
            let mut edge = StoneEdge::default();
            edge.mount(a);
            if edge.loss == 0 { return "Fresh stone edge".into(); }
            return format!("{:.2} g chipped    {:.1} mm edge loss    {:.0}% cut", edge.loss as f32 * 0.001, edge.recession * 1000., edge.cutting * 100.);
        }
        _ => {}
    }
    if let Some(state) = &a.mineral_state {
        return format!("{chipped:.2} g chipped    {} cells lost    {} cracks", state.removed.len(), state.cracks.len());
    }
    match a.item {
        Item::Bow => {
            let profile = workshop::profile(&a.parts);
            return match inv.find(Item::Arrow) {
                Some(arrow) => format!("{:.0} N/m    {:.1} m/s with arrow {}", profile.stiffness, profile.speed(&arrow, 1.), Interface::tag(arrow.id)),
                None => format!("{:.0} N/m stiffness    {:.0} cm draw", profile.stiffness, profile.capacity * 100.),
            };
        }
        Item::Arrow => if let Some(weapon) = inv.find(Item::Bow) {
            let speed = workshop::profile(&weapon.parts).speed(a, 1.);
            return format!("{speed:.1} m/s   at full draw with bow {}", Interface::tag(weapon.id));
        },
        Item::Stick | Item::Log if a.shape.tree_id != 0 => {
            let branches = treeparts::measure(&a.shape).branches;
            return format!("Flex {:.0}%    Bend {:.1} mm    {branches} side shoots", a.flex * 100., a.curve.abs() * 1000.);
        }
        _ => {}
    }
    match a.parts.as_slice() {
        [] => "Gathered intact".into(),
        [only] => format!("Split from {}  {}", item_name(only.item), Interface::tag(only.id)),
        parts => format!("{} joined parts   /   Select one to inspect it", parts.len()),
    }
}
fn result_kind(s: &work::Step) -> Item {
    use work::Op::*;
    match s.op { Twist => Item::Cord, Bind | Weave => Item::Assembly, String => Item::Bow, Basket => Item::Pack, _ => s.target.kind }
}
/// Whether the pack can supply a step, counting wood that is cut to length.
fn stocked(inv: &Inventory, s: &work::Step) -> bool {
    match s.op {
        work::Op::Guide => inv.reason(s.target.kind, false).is_empty(),
        work::Op::Basket => Storage::ready(inv),
        _ => inv.has_cost(&needs(s)),
    }
}
fn needs(s: &work::Step) -> Cost {
    use work::Op;
    match s.op {
        Op::Guide => return recipe_for(s.target.kind).expect("guided recipe").inputs.to_vec(),
        Op::Basket => return Storage::cost().to_vec(),
        _ => {}
    }
    let mut cost = Cost::new();
    let mut add = |item, count| match cost.iter_mut().find(|part| part.item == item) {
        Some(part) => part.count += count,
        None => cost.push(Stack::new(item, count)),
    };
    if s.target.from < 0 { add(s.target.kind, 1); }
    if s.needs_tool() && s.tool.from < 0 { add(s.tool.kind, 1); }
    match s.op {
        Op::Bind => add(Item::Cord, 1),
        Op::String => add(Item::Cord, 2),
        Op::Weave => add(Item::Fibre, s.strands),
        _ => {}
    }
    cost
}
fn purpose(s: &work::Step) -> &'static str {
    use work::Op::*;
    match s.op {
        Strike => "Strike one piece with another.",
        Split => "Cut along the gold line.",
        Scrape => "Shave the surface with a sharp edge.",
        Grind => "Wear a face down with a hard tool.",
        Bend => "Curve a piece of flexible wood.",
        Twist => "Twist two fibres into cord.",
        Bind => "Fit two pieces and tie them with cord.",
        String => "Join two limbs and add a bowstring.",
        Weave => "Stretch fibre between two rails.",
        Unbind => "Separate a joint and recover its parts.",
        Place => "Position a member at the building site.",
        Hinge => "Fit a swinging part to a support.",
        Guide => recipe_for(s.target.kind).expect("guided recipe").action,
        Basket => "Weave a basket on dry ground.",
        _ => "Add another recipe.",
    }
}
/// Title, enabled, emphasised.
type Button<'a> = (Rect, &'a str, bool, bool);

impl Ink {
    pub fn bar(&mut self, x: f32, y: f32, w: f32, grams: i32, capacity: i32) {
        let ratio = saturate(grams as f32 / capacity as f32);
        self.line(x, y, w, 5., 0x050e12, 0.8);
        self.line(x, y, w * ratio, 5., if ratio < 0.89 { MINT } else { GOLD }, 1.);
        for i in 1..8 { self.line(x + i as f32 * w / 8., y, 1., 5., BARK, 0.8); }
    }
    pub fn button(&mut self, ui: &Interface, (r, title, ok, focus): Button) {
        let (face, color) = if ok && r.contains(ui.pointer) { (CREAM, NIGHT) } else if !ok { (SLATE, GREY) }
            else if focus { (GOLD, NIGHT) } else { (LEAF, CREAM) };
        self.bevel(r, 4., face);
        self.label_fit(r.cx(), r.cy() + 6., title, 17., color, Body, 0.5, r.w - 12.);
    }
    pub fn buttons(&mut self, ui: &Interface, row: &[Button]) { for &b in row { self.button(ui, b); } }
    /// Small spaced capitals.
    pub fn cap(&mut self, x: f32, y: f32, text: &str, color: C) { self.cap_fit(x, y, text, color, 0.); }
    fn cap_fit(&mut self, x: f32, y: f32, text: &str, color: C, limit: f32) {
        self.label_full(x, y, text, 14., color, Mono, 0., 1., 1.1, limit);
    }
    fn tab(&mut self, ui: &Interface, r: Rect, text: &str, active: bool) {
        if active || r.contains(ui.pointer) { self.bevel(r, 4., if active { 0x27413f } else { SLATE }); }
        if active { self.line(r.x + 4., r.y + r.h - 2., r.w - 8., 2., GOLD, 1.); }
        self.label_in(r.cx(), r.cy() + 6., text, 18., if active { GOLD } else { CREAM }, Body, 0.5);
    }
    /// A small numbered badge in the corner of a slot.
    fn badge(&mut self, r: Rect, text: &str, color: C) {
        self.bevel(rect(r.x + 3., r.y + 3., 16., 16.), 2., color);
        self.label_in(r.x + 11., r.y + 16., text, 12., NIGHT, Mono, 0.5);
    }
    /// One required material with the amount at hand. The two row heights in use set the type sizes.
    fn requirement(&mut self, r: Rect, item: Item, have: i32, need: i32) {
        let (ok, size, base) = (have >= need, r.h * 0.2 + 8., r.y + r.h * 0.4 + 10.);
        self.bevel(r, 4., if ok { 0x203c39 } else { 0x3a2e2b });
        self.icon(item, r.x + r.h * 0.8 - 10., r.cy(), r.h * 0.6 + 5.);
        self.label(r.x + r.h * 2. - 35., base, item_name(item), size, CREAM);
        self.label_in(r.x + r.w - 14., base, &format!("{have} / {need}"), size - 1., if ok { MINT } else { CORAL }, Mono, 1.);
    }
    /// A line of text on a dark strip, no wider than `limit`. `place` gives its corner for a width.
    fn note(&mut self, text: &str, size: f32, height: f32, limit: f32, margin: f32, color: C, place: impl Fn(f32) -> V2) {
        let width = min(limit, self.measure(text, size) + margin);
        let p = place(width);
        self.bevel(rect(p.x, p.y, width, height), 4., NIGHT);
        self.label_fit(p.x + width * 0.5, p.y + height * 0.5 + 5., text, size, color, Body, 0.5, width - 24.);
    }
    /// The dimmed screen and the panel on it.
    fn frame(&mut self, ui: &Interface) {
        self.fill(rect(-5000., -5000., 10000., 10000.), 0x031015, 0.53);
        let r = L::PANEL;
        self.bevel_at(rect(r.x - 5., r.y + 4., r.w + 10., r.h + 5.), 10., NIGHT, 0.58);
        self.bevel(r, 8., 0xa38453);
        self.bevel(r.inset(2.), 6., 0x102025);
        self.line(129., 125., 1023., 1., SLATE, 1.);
        self.line(476., 140., 1., 498., SLATE, 1.);
        let basket = ui.basket >= 0;
        if ui.field() {
            self.tab(ui, L::KIT_TAB, "Inventory", true);
            self.tab(ui, L::BOOK_TAB, "Logbook", false);
            self.button(ui,(L::CLOSE_BUTTON,"Close",true,false));
            return;
        }
        self.tab(ui, L::KIT_TAB, "Backpack", !ui.bench.open && !ui.storing() && !ui.projects);
        self.tab(ui, L::BOOK_TAB, "Journal", ui.catalog);
        self.tab(ui, L::WORK_TAB, "Workbench", ui.working());
        self.tab(ui, L::STORAGE_TAB, if basket { "Basket" } else { "Projects" }, if basket { ui.storing() } else { ui.projects });
        if !ui.bench.open && !basket {
            self.button(ui, (L::COMBINE_TOGGLE, if ui.layering { "Stack ▾" } else { "Combine ▾" }, true, ui.layering));
        }
        self.buttons(ui, &[(L::NEW_BUTTON, "+ New recipe", true, false), (L::SHARE_BUTTON, "Share...", true, false), (L::CLOSE_BUTTON, "Close", true, false)]);
    }
    fn slot(&mut self, ui: &Interface, r: Rect, obj: Option<&ArtifactRef>, kind: Item, border: C, faint: bool) {
        let over = r.contains(ui.pointer);
        self.bevel(r, 4., if over { CREAM } else { border });
        self.bevel(r.inset(if border == SLATE { 1. } else { 2. }), 3., if over { LEAF } else if obj.is_some() { 0x24393e } else { 0x152b30 });
        if !valid_item(kind) { return; }
        if obj.is_some() && !matches!(kind, Item::Cord | Item::Arrow | Item::Fibre) {
            self.preview_at(rect(r.x + 6., r.y + 6., r.w - 12., r.h - 29.), obj, 0.78, -0.54, 1.);
        } else { self.icon_at(kind, r.cx(), r.cy() - 8., 31., if faint { 0.48 } else { 1. }); }
        self.label_fit(r.cx(), r.y + r.h - 7., item_name(kind), 13., CREAM, Body, 0.5, r.w - 6.);
    }
    fn pack_view(&mut self, w: &World, ui: &Interface, right: bool, x: f32) {
        let pack = &ui.layout(w, right).packing;
        let hover = ui.id_at(w, ui.pointer, right);
        let to = ui.pack_at(w, ui.pointer, right);
        let (mut ghost, mut fits) = (None, false);
        if ui.drag.moving && to != Interface::OUTSIDE && let Some(piece) = ui.find(w, ui.drag.id, ui.drag.right) {
            let landing = ui.landing(w, &ui.drag, to, right);
            fits = pack.fits(&landing) || (!ui.layering && !ui.storing() && ui.find(w, hover, right)
                .is_some_and(|obj| !Arc::ptr_eq(&obj, &piece) && Interface::pairing(piece.item, obj.item) != work::Op::Guide));
            ghost = Some(landing).filter(|g| g.id != 0);
        }
        for at in if right { 0 } else { PackingLayout::TOW }..pack.cols * pack.rows {
            let r = L::pack_cell(pack, at, right);
            let id = match w.survival.inv.hauled() { Some(a) if at == PackingLayout::TOW => a.id, _ => pack.top(at) };
            let preview = ghost.as_ref().is_some_and(|g| pack.covers(g, at));
            let edge = match (preview, id) {
                (true, _) => if fits { MINT } else { CORAL },
                (_, 0) => SLATE,
                _ => if id == hover { CREAM } else if id == ui.focus { GOLD } else { SLATE },
            };
            self.bevel(r.inset(0.8), 3., edge);
            self.bevel(r.inset(if edge == SLATE { 1.7 } else { 2.8 }), 2., if preview { LEAF } else if id != 0 { TEAL } else { NIGHT });
            if at < 0 {
                let obj = ui.find(w, id, right);
                self.preview_at(rect(r.x + 3., r.y + 2., r.w - 6., 31.), obj.as_ref(), 1.35, -0.6, 1.);
                let name = ["Left", "Right", "Sling", "Frame", "Haul"][(-at - 1) as usize];
                self.label_in(r.cx(), r.y + 45., name, 12., if id != 0 { CREAM } else { GREY }, Body, 0.5);
            }
        }
        for e in &pack.entries {
            let first = pack.first(e);
            if e.at < 0 || pack.top(first) != e.id { continue; }
            let mut r = L::pack_cell(pack, e.at, right);
            r.w *= e.shape.w as f32; r.h *= e.shape.h as f32;
            if matches!(e.kind, Item::Cord | Item::Fibre) { self.icon(e.kind, r.cx(), r.cy(), 31.); }
            else { self.preview_at(r.inset(2.), ui.find(w, e.id, right).as_ref(), e.turn as f32 * PI * 0.5, 0., 1.); }
            let n = pack.entries.iter().filter(|other| other.at == e.at).count();
            let start = L::pack_cell(pack, first, right);
            if n > 1 {
                self.bevel(rect(start.x + 2., start.y + 2., 22., 16.), 3., NIGHT);
                self.label_in(start.x + 13., start.y + 15., &n.to_string(), 13., CREAM, Mono, 0.5);
            }
            let depth = pack.occupied(first, 0) as f32 / pack.depth as f32;
            self.line(start.x + 4., start.y + start.h - 6., (start.w - 8.) * depth, 3., if depth > 0.85 { GOLD } else { MINT }, 1.);
        }
        let e = pack.find(ui.focus);
        self.buttons(ui, &[(L::pack_option(0, right), "Rotate", e.is_some_and(|e| e.at >= 0), false),
            (L::pack_option(1, right), "Next layer", e.is_some_and(|e| pack.occupied(pack.first(e), e.id) != 0), false)]);
        if right { self.label(x, 477., "Bars show packed thickness", 15., MUTED); }
        else { self.button(ui, (L::pack_option(2, false), "Name", e.is_some(), false)); }
    }
    fn grid(&mut self, w: &World, ui: &Interface, right: bool) {
        let inv = &w.survival.inv;
        let layout = ui.layout(w, right);
        let (grams, capacity, page, x) = if right {
            let basket = &w.storage.baskets[ui.basket as usize];
            (basket.grams(), basket_art::limit(basket), ui.storage_page, 817.)
        } else { (inv.grams(), inv.capacity(), ui.pack_page, 129.) };
        let models = !right && ui.mockups();
        let paged = ui.working() && !models && layout.pages() > 1;
        if paged {
            self.cap(x + 49., 158., &format!("PAGE {} / {}", page + 1, layout.pages()), GOLD);
            self.label_in(x + 286., 159., &mass(grams), 15., MUTED, Mono, 1.);
        } else {
            self.cap(x, 159., if models { "MODELS" } else if right { "BASKET" } else if inv.has(Item::Pack, 1) { "FRAME PACK" } else if ui.survival { "POCKETS" } else { "DAY PACK" }, GOLD);
            let load = if models { "Planning only".into() } else { format!("{} / {}", mass(grams), mass(capacity)) };
            self.label_in(x + 335., 159., &load, 15., MUTED, Mono, 1.);
        }
        if !models { self.bar(x, 173., 335., grams, capacity); }
        let mut focused = ui.selected(w);
        if ui.bench.open { focused = self.slots(w, ui, right, x, models, page).or(focused); } else { self.pack_view(w, ui, right, x); }
        if ui.working() {
            if paged { self.buttons(ui, &[(L::work_pager(false), "<", page > 0, false), (L::work_pager(true), ">", page + 1 < layout.pages(), false)]); }
            self.bench_actions(ui, x, models);
            return;
        }
        if ui.bench.open {
            self.buttons(ui, &[(L::pager(false, right), "<", page > 0, false), (L::pager(true, right), ">", page + 1 < layout.pages(), false)]);
            self.label_in(x + 167., 531., &format!("Page {} / {}", page + 1, layout.pages()), 15., MUTED, Mono, 0.5);
        }
        if ui.storing() {
            if let Some(a) = focused.filter(|a| ui.find(w, a.id, right).is_some()) {
                self.label(x, 590., &format!("{}   {}", specimen_name(&a), weight(a.grams)), 19., CREAM);
                self.label_fit(x, 619., &dimensions(&a), 14., MUTED, Mono, 0., 330.);
            }
            return;
        }
        self.cap(x, 569., "QUICK BAR", GOLD);
        self.label_in(x + 335., 569., "Drag here to pin", 14., MUTED, Body, 1.);
        for i in 0..5 {
            let r = L::quick(i);
            let obj = Interface::shortcut(inv, i);
            let pinned = i > 0 && obj.as_ref().is_some_and(|a| inv.shortcuts[i as usize - 1] == a.id);
            self.bevel(r, 4., if pinned { MINT } else if r.contains(ui.pointer) { CREAM } else { SLATE });
            self.bevel(r.inset(1.), 3., NIGHT);
            match &obj {
                Some(a) if matches!(a.item, Item::Cord | Item::Arrow | Item::Fibre) => self.icon(a.item, r.cx() + 4., r.cy() + 3., 34.),
                Some(_) => self.preview(rect(r.x + 12., r.y + 8., 44., 44.), obj.as_ref()),
                None if i == 0 => self.icon(Item::Count, r.cx() + 4., r.cy() + 3., 34.),
                None => self.label_in(r.cx(), r.cy() + 7., "+", 21., GREY, Body, 0.5),
            }
            self.label_in(r.x + 6., r.y + 16., &(i + 1).to_string(), 13., if pinned { MINT } else { CREAM }, Mono, 0.);
        }
    }
    /// One page of slots beside the workbench and journal. Returns the object under the pointer.
    fn slots(&mut self, w: &World, ui: &Interface, right: bool, x: f32, models: bool, page: i32) -> Option<ArtifactRef> {
        if models {
            for (i, kind) in Item::ALL.into_iter().enumerate() {
                self.slot(ui, L::cell(i as i32, false), None, kind, if ui.selected_model == kind { GOLD } else { SLATE }, false);
            }
            self.label(x, 431., "Drag a model into a slot to plan a step.", 16., MINT);
            self.label(x, 456., "Models never use up your materials.", 15., MUTED);
            return None;
        }
        let (b, inv, layout) = (&ui.bench, &w.survival.inv, ui.layout(w, right));
        let mut hovered = None;
        for i in 0..Pockets::PAGE_SIZE {
            let r = L::cell(i, right);
            let id = layout.at(page * Pockets::PAGE_SIZE + i);
            let obj = ui.find(w, id, right);
            let marked = id != 0 && ui.working() && (id == b.a || (!b.show_result
                && ((id == b.b && b.cursor.needs_tool()) || b.inputs.iter().any(|part| part.id == id))));
            let edge = if id == 0 { SLATE } else if id == ui.focus { GOLD } else if marked || id == ui.pinned { MINT } else { SLATE };
            self.slot(ui, r, obj.as_ref(), obj.as_ref().map_or(Item::Count, |a| a.item), edge, false);
            let Some(obj) = obj else { continue };
            if marked { self.badge(r, if id == b.a { "1" } else if id == b.b { "2" } else { "+" }, MINT); }
            let held = !right && w.actions.held == obj.item && same_object(inv.find(obj.item).as_ref(), Some(&obj));
            if held || same_object(Some(&obj), inv.hauled().as_ref()) { self.line(r.cx() - 10., r.y + r.h - 3., 20., 2., GOLD, 1.); }
            if r.contains(ui.pointer) { hovered = Some(obj); }
        }
        hovered
    }
    /// Below the slots of the workbench.
    fn bench_actions(&mut self, ui: &Interface, x: f32, models: bool) {
        let b = &ui.bench;
        if b.following {
            self.cap(x, 536., "CHOOSING MATERIALS", GOLD);
            self.label(x, 568., "The slots fill with pieces that fit.", 16., CREAM);
            self.label(x, 594., "Drag an item to a slot to swap it,", 16., MUTED);
            self.label(x, 619., "or click the item and then the slot.", 16., MUTED);
            return;
        }
        if b.show_result {
            self.button(ui, (L::WORK_MORE, "Work on this piece", true, false));
            let next = ui.suggestion();
            if !next.is_empty() && let Some(book) = &b.book {
                self.button(ui, (L::NEXT_RECIPE, &format!("Next   /   {}", book.entries[next].name), true, ui.axe_practice));
            }
        } else {
            self.buttons(ui, &[(L::MODEL_BUTTON, "Models", !b.grouped(), models), (L::REAL_BUTTON, "My items", true, !models),
                (L::ADD_BUTTON, "Add step", true, false), (L::UNDO_BUTTON, "Undo step", !b.draft.steps.is_empty(), false)]);
        }
        self.buttons(ui, &[(L::LEARN_BUTTON, "Trace steps", b.show_result || b.a != 0 || b.cursor.placed(), false), (L::SAVE_BUTTON, "Save recipe", true, false)]);
    }
    fn storage_view(&mut self, w: &World, ui: &Interface) {
        self.grid(w, ui, true);
        let obj = ui.selected(w);
        self.label_in(640., 165., "Storage", 27., CREAM, Book, 0.5);
        self.label_in(640., 193., "Drag to an empty slot on either side.", 15., MINT, Body, 0.5);
        if let Some(a) = &obj {
            self.preview_at(rect(531., 216., 218., 66.), obj.as_ref(), 1.2, -0.55, 1.);
            self.label_in(640., 308., &format!("{}   {}", item_name(a.item), Interface::tag(a.id)), 16., CREAM, Mono, 0.5);
        }
        let (one, all) = if ui.carried { ("Store one  >", "Store matching items") } else { ("<  Take one", "Take matching items") };
        self.buttons(ui, &[(L::STORE_BUTTON, one, obj.is_some(), true), (L::STORE_ALL_BUTTON, all, obj.is_some(), false),
            (L::DISMANTLE_BUTTON, "Dismantle empty basket", w.storage.baskets[ui.basket as usize].is_empty(), false)]);
        self.label_in(640., 450., "Double-click to move one piece.", 15., MUTED, Body, 0.5);
    }
    fn project_view(&mut self, w: &World, ui: &Interface) {
        let (h, c, cart) = (&w.industry.hearth, &w.industry.cart, ui.wagon);
        let (ready, parts, bill) = if cart { (c.complete(), &c.site.parts, &Cart::BILL[..]) } else { (h.complete(), &h.site.parts, &Bloomery::BILL[..]) };
        let a = ui.selected(w);
        self.tab(ui, L::site_tab(false), "Charcoal bloomery", !cart);
        self.tab(ui, L::site_tab(true), "Roller cart", cart);
        for (i, &kind) in bill.iter().enumerate() {
            let fitted = parts.get(i);
            self.slot(ui, rect(489. + (i * 110) as f32, 202., 103., 85.), fitted, kind,
                if fitted.is_some() { MINT } else if i == parts.len() { GOLD } else { SLATE }, fitted.is_none());
        }
        if !ready {
            let fits = a.as_ref().is_some_and(|a| {
                let purpose = if cart { crate::cutting::Purpose::Cart(parts.len()) } else { crate::cutting::Purpose::Furnace(parts.len()) };
                (if cart { Cart::accepts(parts.len(), a) } else { Bloomery::accepts(parts.len(), a) }) || crate::cutting::serves(&w.survival.inv, a, &purpose)
            });
            let action = if !fits { "Select the highlighted material" } else if parts.is_empty() { "Start on the ground ahead" } else { "Fit next piece" };
            let (plan, tip) = if cart {
                ("Fit two rails, two round axles and a cord on each end.", "Choose sticks over 38 cm long. Thick axles roll farther per turn.")
            } else { ("Fit three stones, a wooden air pipe and a cord.", "Use stones over 100 g. Save rust-colored ore for the furnace.") };
            self.button(ui, (L::site_action(0), action, fits, true));
            self.label(489., 405., plan, 19., CREAM);
            self.label(489., 444., tip, 16., MINT);
            self.label(489., 488., "Drag a piece here to fit it. Close the pack to see your work.", 16., MUTED);
        } else if cart {
            let cargo = stock_grams(&c.cargo);
            let top = c.cargo.last().map_or("Drag cargo here to load it.".into(), |a| format!("On top    {}", specimen_name(a)));
            self.cap(489., 346., if c.hitched { "HITCHED" } else { "PARKED" }, GOLD);
            self.label(489., 395., &format!("Cargo    {} / {}", mass(cargo), mass(c.limit())), 24., CREAM);
            self.bar(489., 415., 635., cargo, c.limit());
            self.label(489., 453., &top, 16., MINT);
            self.buttons(ui, &[(L::site_action(1), if c.hitched { "Park cart" } else { "Hitch and pull" }, true, true),
                (L::site_action(2), "Load selected", a.is_some(), false), (L::site_action(3), "Take top piece", !c.cargo.is_empty(), false)]);
        } else {
            self.label_in(489., 339., &format!("{} °C", h.celsius() as i32), 29., CREAM, Book, 0.);
            let load = stock_grams(&h.charge) + (h.melt() / 1000) as i32;
            self.label_in(1146., 339., &format!("{} g charcoal   /   {} loaded", h.fuel() / 1000, mass(load)), 16., MINT, Mono, 1.);
            self.bar(489., 361., 659., (1000. * h.progress()) as i32, 1000);
            let yields = format!("{:.0} % of the ore is iron, {} g so far.{}", 100. * h.share(), (1e3 * h.bed.iron()) as i32, if h.runs() { "" } else { " The slag runs above 950 °C." });
            let tip = if h.ready() { "Draw the iron, then drop a stone onto it while it is hot." }
                else if h.fuel() == 0 { "Char wood for fuel. Look for rust bands on exposed rocks." }
                else if h.reheating() { "Pump until the iron glows at 850 °C." }
                else if h.charge.is_empty() && h.melt() == 0 { "Load ore or a piece of iron to reheat." }
                else if h.bed.freed <= 0. { "Ore gives up its iron in bright, blown coals." } else { &yields };
            self.label(489., 410., tip, 18., CREAM);
            self.label(489., 443., "Load as much charcoal as ore. A kilogram takes some ten minutes at the bellows.", 16., MUTED);
            let is = |test: fn(&Artifact) -> bool| a.as_ref().is_some_and(|a| test(a));
            self.buttons(ui, &[(L::site_action(1), if is(Bloomery::coal) { "Add charcoal" } else { "Char selected wood" }, is(|a| crate::handcraft::wood(a) || Bloomery::coal(a)), false),
                (L::site_action(2), "Load ore or iron", is(|a| a.matter.ore != 0 || a.matter.iron != 0), false),
                (L::site_action(3), if h.tends(w.party.active) { "Stop pumping" } else { "Pump bellows" }, h.fuel() != 0, !h.ready()), (L::site_action(4), if h.reheating() && !h.ready() { "Take iron out" } else { "Draw iron" }, h.reheating() || (h.runs() && h.melt() > 0), h.ready()),
                (L::site_action(6), "Bank and unload", true, false)]);
        }
        self.button(ui, (L::site_action(5), "Recover parts", !parts.is_empty(), false));
    }
    fn kit(&mut self, w: &World, ui: &Interface) {
        if ui.field() { return self.field_kit(w, ui); }
        if ui.projects { return self.project_view(w, ui); }
        if ui.storing() { return self.storage_view(w, ui); }
        let obj = ui.subject_object(w);
        let inv = &w.survival.inv;
        let Some(a) = &obj else {
            for (x, kind) in [(735., Item::Stick), (820., Item::Stone), (905., Item::Fibre)] { self.icon(kind, x, 287., 65.); }
            self.label_in(820., 387., "Empty hands", 31., CREAM, Book, 0.5);
            self.label_in(820., 427., "Look down at fallen sticks, stones or flax and gather with E.", 17., MINT, Body, 0.5);
            self.label_in(820., 460., "You can plan a recipe with models before you gather.", 16., MUTED, Body, 0.5);
            return self.button(ui, (L::MAKE_BUTTON, "See recipes", true, true));
        };
        let (whole, many) = (ui.lineage.is_empty(), inv.count(a.item) > 1);
        let strand = matches!(a.item, Item::Fibre | Item::Cord);
        self.label_fit(820., 167., &format!("{}{}", if whole { "" } else { "Part   /   " }, specimen_name(a)), 27., CREAM, Book, 0.5, 540.);
        self.bevel(L::PREVIEW_BOX.inset(-6.), 5., NIGHT);
        self.preview_at(L::PREVIEW_BOX, obj.as_ref(), if matches!(a.item, Item::Pack | Item::Stone) { 0.31 } else { 1.33 }, ui.rotation, 1.);
        self.label_fit(489., 404., &dimensions(a), 18., CREAM, Mono, 0., 536.);
        self.label_in(1152., 404., &Interface::tag(a.id), 16., MUTED, Mono, 1.);
        self.label_fit(489., 433., &property(a, inv), 16., MINT, Body, 0., 657.);
        if a.parts.is_empty() {
            let pack = &inv.pockets.packing;
            if let Some(e) = pack.find(a.id).filter(|e| e.at >= 0) {
                let text = format!("{} × {} cells     {} / {} mm packed{}", e.shape.w, e.shape.h, pack.occupied(pack.first(e), 0), pack.depth,
                    if strand { "    •    Compressed" } else { "" });
                self.label(489., 476., &text, 16., CREAM);
            }
            let guidance = w.survival.guidance(a.item);
            let tip = match a.item {
                _ if a.matter.iron != 0 && a.matter.temperature >= 640. => "Drop a stone onto this piece to forge a head.",
                _ if a.matter.iron != 0 => "Reheat in a bloomery or drop a handle onto the iron to bind it.",
                _ if a.matter.ore != 0 => "Open Projects to load this ore into a bloomery.",
                Item::Stone => "Drop onto stone to strike or wood to scrape. Drop wood onto stone to bind.",
                Item::Fibre => "Work on two fibres to twist cord. Drag the top layer to separate it.",
                Item::Stick => "Drop onto stone to bind, or a second stick for a bow.",
                _ => &guidance,
            };
            self.label_fit(489., 510., tip, 16., MINT, Body, 0., 652.);
        }
        for (i, part) in a.parts.iter().skip(ui.page).take(6).enumerate() {
            self.slot(ui, L::part_cell(i as i32), Some(part), part.item, SLATE, false);
        }
        if a.parts.len() > 6 { self.button(ui, (L::MORE_BUTTON, "More parts", true, false)); }
        if whole && Interface::can_unlash(a.item) { self.button(ui, (L::UNLASH_BUTTON, "Unlash", true, false)); }
        if whole && a.item == Item::Stick && many {
            let pair = if ui.pinned == 0 { "Hold first stick" } else if ui.pinned == a.id { "Release first" } else { "Pair for bow" };
            self.button(ui, (L::PAIR_BUTTON, pair, true, false));
        }
        let handy = whole && !same_object(obj.as_ref(), inv.hauled().as_ref());
        self.buttons(ui, &[(L::PREVIOUS_OBJECT, "<", many || !whole, false), (L::NEXT_OBJECT, ">", many || !whole, false),
            (L::TURN_BUTTON, "Turn", true, false), (L::PARENT_BUTTON, "Back", !whole, false),
            (L::MAKE_BUTTON, "Work on", whole, true), (L::PUT_BUTTON, "Equip", handy, false),
            (L::PLACE_BUTTON, "Place in world", whole && !strand, false),
            (L::DROP_BUTTON, "Drop", whole, false), (L::THROW_BUTTON, "Throw", handy, false)]);
    }
    fn recipes_view(&mut self, w: &World, ui: &Interface) {
        const ROWS: i32 = work::Bench::ROWS;
        let (b, inv) = (&ui.bench, &w.survival.inv);
        let search = if b.filter.is_empty() { "Find a recipe...".into() } else { format!("Search   {}", b.filter) };
        let (count, first) = (b.visible.len() as i32, b.first());
        self.buttons(ui, &[(L::SEARCH_BUTTON, &search, true, false), (L::PREVIOUS_LIST, "<", first > 0, false), (L::NEXT_LIST, ">", first + ROWS < count, false)]);
        let page = if count > 0 { format!("{} / {}", 1 + first / ROWS, (count + ROWS - 1) / ROWS) } else { "0".into() };
        self.label_in(625., 626., &page, 15., MUTED, Mono, 0.5);
        let Some(book) = b.book.as_ref().filter(|_| count > 0) else {
            self.label_in(789., 181., "No recipes found", 25., CREAM, Book, 0.);
            return self.label(789., 223., "Clear the search to see all your recipes.", 17., MINT);
        };
        for (i, key) in b.visible.iter().skip(first as usize).take(ROWS as usize).enumerate() {
            let (d, r, active) = (&book.entries[key], L::recipe_cell(i as i32), *key == b.key);
            self.bevel(r, 4., if active { GOLD } else if r.contains(ui.pointer) { MINT } else { SLATE });
            self.bevel(r.inset(if active { 2. } else { 1. }), 3., if active { 0x36443d } else { 0x1c3237 });
            self.icon(result_kind(d.steps.last().expect("recipe step")), r.x + 25., r.cy(), 32.);
            self.label_fit(r.x + 53., r.cy() + 6., &d.name, 17., if active { GOLD } else { CREAM }, Body, 0., 207.);
        }
        let d = &book.entries[&b.key];
        let steps = book.plan(&b.key).expect("listed recipe");
        let s = &steps[0];
        let cost = needs(s);
        self.cap_fit(789., 161., if d.collection.is_empty() { "PERSONAL RECIPE" } else { &d.collection }, GOLD, 223.);
        self.label_in(1152., 161., &format!("v{}", d.revision), 15., MUTED, Mono, 1.);
        self.label_fit(789., 201., &d.name, 29., CREAM, Book, 0., 363.);
        let credit = if d.author.is_empty() { d.description.clone() } else { format!("By {}   /   {}", d.author, d.description) };
        self.label_fit(789., 229., &credit, 15., MUTED, Body, 0., 363.);
        self.line(789., 247., 363., 1., SLATE, 1.);
        self.cap(789., 276., &format!("STEP 1 OF {}", steps.len()), MINT);
        self.label_fit(789., 303., purpose(s), 17., CREAM, Body, 0., 363.);
        for (i, c) in cost.iter().enumerate() {
            self.requirement(rect(789., (319 + i * 51) as f32, 363., 45.), c.item, inv.count(c.item), c.count);
        }
        let ready = stocked(inv, s);
        let line = if b.status.starts_with("Imported") || b.status.starts_with("Exported") { &b.status }
            else if s.tool.sharp { "Needs a sharp edge. Try Knap stone first." }
            else if ready { "Materials on hand. Check the fit next." } else { "Gather the missing pieces to do this step." };
        self.label_fit(789., 519., line, 16., if ready { MINT } else { GOLD }, Body, 0., 362.);
        self.buttons(ui, &[(L::INCLUDE_BUTTON, "Add to current draft", !b.following, false),
            (L::FOLLOW_BUTTON, "Start recipe", true, true), (L::EDIT_BUTTON, "Edit a copy", true, false)]);
    }
    /// The right column of the workbench.
    fn controls(&mut self, w: &World, ui: &Interface) {
        use work::Op;
        let (b, s, inv) = (&ui.bench, &ui.bench.cursor, &w.survival.inv);
        if ui.using_tool || b.show_result {
            self.cap(896., 158., "HOW TO USE IT", GOLD);
            for i in 0..5 { self.button(ui, (L::motion_choice(i), work::Bench::MODES[i as usize + 1], true, i + 1 == b.motion)); }
            return self.buttons(ui, &[(L::USE_BUTTON, if ui.grip { "Click the model to set grip" } else { "Set grip" }, true, ui.grip),
                (L::RETURN_BUTTON, if b.show_result { "View in inventory" } else { "Back to work" }, true, false),
                (L::ANOTHER_BUTTON, if b.show_result && !b.key.is_empty() { "More recipes" } else { "Work on this piece" }, true, false)]);
        }
        if ui.adjusting && !b.grouped() { return self.adjustments(ui); }
        if b.following {
            self.cap(896., 158., "THIS STEP", GOLD);
            self.icon(result_kind(s), 921., 200., 42.);
            self.label_fit(954., 207., if s.op == Op::Guide { "Assemble" } else { work::verb(s.op) }, 22., CREAM, Book, 0., 195.);
            self.line(896., 234., 256., 1., SLATE, 1.);
            self.cap(896., 264., "HAVE / NEED", MUTED);
            for (i, c) in needs(s).iter().enumerate() {
                self.requirement(rect(896., (277 + i * 46) as f32, 256., 40.), c.item, inv.count(c.item), c.count);
            }
            if s.tool.sharp { self.label(896., 456., "Use a sharp edge for this step.", 15., MINT); }
            if b.multi_pass() { self.label(896., 483., "Repeat to work the same piece.", 15., MUTED); }
            let tip = if s.op <= Op::Grind { "Drag to move the white outline." } else if s.op == Op::Bind { "Drag to position the second part." }
                else if b.grouped() { "Check the selected materials." } else { "" };
            self.label(896., 505., tip, 15., MUTED);
            self.button(ui, (L::LEAVE_BUTTON, "Browse recipes", true, false));
        } else { self.draft_view(ui, inv.find_id(b.a).is_some_and(|a| a.matter.iron != 0)); }
        if !b.grouped() { self.button(ui, (L::ADJUST_BUTTON, "Adjust fit and angle", true, false)); }
    }
    fn adjustments(&mut self, ui: &Interface) {
        let (b, s) = (&ui.bench, &ui.bench.cursor);
        let side = match (s.placed(), s.side != 0) { (true, true) => "On ground", (true, false) => "At height", (false, true) => "Side B", _ => "Side A" };
        self.cap(896., 158., "ADJUSTMENTS", GOLD);
        let turn = |name: &str, angle: f32| format!("{name}  {} deg", (angle * 180. / PI).round() as i32);
        let first = if s.op == work::Op::Weave { format!("{} fibres", s.strands) } else { format!("{} J", s.effort as i32) };
        let settings = [first, turn("Tilt", s.angles.x), turn("Turn", s.angles.y), turn("Roll", s.angles.z),
            format!("Depth  {} mm", (s.at.z * 1000.).round() as i32)];
        for (i, text) in (0..).zip(&settings) {
            self.buttons(ui, &[(L::minus(i), "-", true, false), (L::plus(i), "+", true, false)]);
            self.label_fit(1024., L::minus(i).cy() + 5., text, 15., CREAM, Body, 0.5, 161.);
        }
        let link = !b.following && !b.draft.steps.is_empty();
        self.buttons(ui, &[(L::ADJUST_BUTTON, "Done", true, false), (L::GRIP_BUTTON, if ui.grip { "Grip on" } else { "Set grip" }, true, ui.grip),
            (L::FLIP_BUTTON, side, true, false), (L::SIZE_BUTTON, "Size 1", true, false), (L::TOOL_SIZE_BUTTON, "Size 2", s.needs_tool(), false),
            (L::LINK_BUTTON, if s.target.from < 0 { "Link 1" } else { "Unlink 1" }, link, false),
            (L::LINK_TOOL_BUTTON, if s.tool.from < 0 { "Link 2" } else { "Unlink 2" }, link && s.needs_tool(), false)]);
    }
    /// The choice of action, its energy and the recorded steps.
    fn draft_view(&mut self, ui: &Interface, iron: bool) {
        use work::Op;
        let (b, s) = (&ui.bench, &ui.bench.cursor);
        self.cap(896., 158., "CHOOSE AN ACTION", GOLD);
        for i in 0..Op::Guide as i32 {
            let op = Op::from_index(i as _).expect("operation");
            self.button(ui, (L::operation_cell(i), if iron { work::forging_verb(op) } else { work::verb(op) }, true, op == s.op));
        }
        self.line(896., 335., 256., 1., SLATE, 1.);
        let count = b.draft.steps.len() + !b.already_added() as usize;
        let (shown, y0) = if s.op <= Op::Grind {
            let r = L::EFFORT_BAR;
            let level = r.w * s.effort / 50.;
            self.cap(896., 364., "STRIKE ENERGY", MINT);
            self.label_in(1152., 364., &format!("{} J", s.effort as i32), 16., CREAM, Mono, 1.);
            self.line(r.x, r.cy() - 2., r.w, 4., SLATE, 1.);
            self.line(r.x, r.cy() - 2., level, 4., GOLD, 1.);
            self.bevel(rect(r.x + level - 5., r.cy() - 10., 10., 20.), 3., CREAM);
            self.label_fit(896., 424., "Double-click the surface to work it.", 15., MUTED, Body, 0., 256.);
            (3, 454.)
        } else { (5, 364.) };
        self.cap(896., y0, &format!("DRAFT   /   {count} STEP{}", if count == 1 { "" } else { "S" }), MUTED);
        let first = count.saturating_sub(shown);
        for i in first..count {
            let step = b.draft.steps.get(i).unwrap_or(s);
            let (number, text) = if i == count - 1 { (GOLD, GOLD) } else { (MUTED, CREAM) };
            let y = y0 + 26. + ((i - first) * 39) as f32;
            let verb = if step.target.substance == 1 + cells::Kind::Iron as i32 { work::forging_verb(step.op) } else { work::verb(step.op) };
            self.label_in(896., y + 6., &(i + 1).to_string(), 15., number, Mono, 0.);
            self.icon(result_kind(step), 947., y, 27.);
            self.label_fit(973., y + 6., verb, 16., text, Body, 0., 172.);
        }
    }
    /// The base or tool slot of a step. False when its piece is missing.
    fn role_slot(&mut self, w: &World, ui: &Interface, second: bool) -> bool {
        use work::Op;
        let (b, s, inv) = (&ui.bench, &ui.bench.cursor, &w.survival.inv);
        let r = L::role_cell(second as i32);
        if second && !s.needs_tool() {
            self.bevel(r, 4., BARK);
            self.icon(Item::Count, r.x + 35., r.cy(), 35.);
            self.label(r.x + 68., r.cy() + 6., "By hand", 16., MUTED);
            return true;
        }
        let (role, id, other) = if second { (&s.tool, b.b, b.a) } else { (&s.target, b.a, b.b) };
        let obj = inv.find_id(id);
        let mut border = if r.contains(ui.pointer) { CREAM } else if obj.is_some() { MINT } else if b.following { CORAL } else { GOLD };
        if ui.drag.moving && ui.drag.id != 0 {
            let valid = inv.find_id(ui.drag.id).is_some_and(|piece| other != piece.id
                && (!b.following || same_object(w.notebook.job.supply(inv, role, piece.id, 0).as_ref(), Some(&piece))));
            border = if valid { MINT } else { CORAL };
        }
        self.bevel(r, 5., border);
        self.bevel(r.inset(2.), 4., 0x1d3438);
        if obj.is_some() { self.preview(rect(r.x + 7., r.y + 8., 45., 46.), obj.as_ref()); }
        else { self.icon_at(role.kind, r.x + 30., r.cy(), 38., 0.55); }
        let (name, text) = match &obj {
            Some(a) => (specimen_name(a), weight(a.grams)),
            None => (item_name(role.kind).into(), if role.from >= 0 { format!("Step {}", role.from + 1) } else if !b.following { "Model".into() }
                else if role.sharp { "Need sharp edge".into() } else { "Missing".into() }),
        };
        let part = match s.op { _ if !second => "Base", Op::Bind => "Attach", Op::Twist | Op::Weave | Op::String => "Pair", _ => "Tool" };
        self.label_fit(r.x + 58., r.y + 24., &format!("{part} / {name}"), 15., CREAM, Body, 0., 125.);
        self.label_fit(r.x + 58., r.y + 46., &text, 14., border, Body, 0., 124.);
        self.badge(r, if second { "2" } else { "1" }, border);
        obj.is_some()
    }
    fn workbench(&mut self, w: &World, ui: &Interface) {
        use work::Op;
        let (b, s, inv) = (&ui.bench, &ui.bench.cursor, &w.survival.inv);
        let (target, grouped, in_use) = (inv.find_id(b.a), b.grouped(), ui.using_tool || b.show_result);
        let heading = if b.following { if b.guide_title.is_empty() { "Recipe" } else { &b.guide_title } }
            else if b.show_result { "Finished" } else if ui.using_tool { "Equip" } else { "Free work" };
        self.label_fit(489., 163., heading, 23., CREAM, Book, 0., 235.);
        if b.following {
            let job = &w.notebook.job;
            self.label_in(873., 162., &format!("{} / {}", job.done.len() + 1, job.steps.len()), 15., MINT, Mono, 1.);
        } else if !in_use {
            let steps = b.draft.steps.len();
            if steps > 0 { self.label_in(750., 161., &format!("Step {}", steps + !b.already_added() as usize), 14., MINT, Mono, 0.5); }
            self.button(ui, (L::TRY_BUTTON, "Use", target.is_some() && !grouped, false));
        }
        let mut ready = true;
        if let Some(target) = target.as_ref().filter(|_| in_use) {
            self.label(489., 207., &format!("{}   {}", item_name(target.item), weight(target.grams)), 21., GOLD);
            self.label_fit(489., 236., "Trace steps to learn how this piece was made.", 15., MUTED, Body, 0., 384.);
        } else if grouped {
            for (i, part) in b.inputs.iter().enumerate() {
                let obj = inv.find_id(part.id);
                self.slot(ui, L::supply_cell(i as i32), obj.as_ref(), part.kind, if obj.is_some() { SLATE } else { CORAL }, true);
                ready &= obj.is_some();
            }
        } else { for second in [false, true] { ready &= self.role_slot(w, ui, second); } }
        let view = Interface::view_rect(b);
        self.bevel(view, 5., NIGHT);
        for i in 1..12 { self.line(view.x + (i * 32) as f32, view.y + 2., 1., view.h - 4., SLATE, 0.34); }
        for i in 1..(view.h / 32.).ceil() as i32 { self.line(view.x + 2., view.y + (32 * i) as f32, view.w - 4., 1., SLATE, 0.34); }
        if grouped && !b.show_result && (!ready || s.op == Op::Basket) {
            self.icon(result_kind(s), view.cx(), view.cy() - 13., 74.);
            self.label_fit(view.cx(), view.cy() + 50., purpose(s), 15., CREAM, Body, 0.5, 365.);
        } else { self.preview_at(view, b.preview.as_ref(), 0., 0., b.zoom); }
        let aim = !grouped && !b.show_result;
        self.buttons(ui, &[(L::AIM_BUTTON, "Aim", aim, aim && !ui.orbiting && !ui.grip),
            (L::ORBIT_BUTTON, "Turn", true, ui.orbiting || (b.show_result && !ui.grip) || grouped),
            (L::RESET_BUTTON, "Reset", true, false), (L::ZOOM_OUT, "-", true, false), (L::ZOOM_IN, "+", true, false)]);
        let forge = target.as_ref().is_some_and(|a| a.matter.iron != 0) && s.op <= Op::Grind;
        let hint = if forge && !in_use { "Aim on the hot iron. Turn to work another face." }
            else if ui.grip { "Click the preview to set your grip." }
            else if ui.orbiting { "Drag the preview to turn it." }
            else if in_use { &b.detail }
            else if !ready { "Drag a piece to each slot or click one, then its slot." }
            else { purpose(s) };
        self.label_fit(489., 546., hint, 16., CREAM, Body, 0., 384.);
        let detail = match s.op {
            _ if !b.status.is_empty() => b.status.clone(),
            Op::Bind if !in_use && !inv.has(Item::Cord, 1) => "Needs 1 cord. Twist two fibres first.".into(),
            Op::String if !in_use => format!("Cord   {} / 2", inv.count(Item::Cord)),
            Op::Weave if !in_use => format!("Fibre   {} / {}", inv.count(Item::Fibre), s.strands),
            _ => b.detail.clone(),
        };
        self.label_fit(489., 571., &detail, 15., if b.status.is_empty() { MINT } else { GOLD }, Body, 0., 384.);
        if in_use {
            self.buttons(ui, &[(L::MOTION_BUTTON, work::Bench::MODES[b.motion as usize], true, false), (L::EQUIP_BUTTON, "Equip", true, true)]);
        } else {
            ready &= stocked(inv, s);
            let go = if forge { work::forging_verb(s.op).into() } else if s.op == Op::Guide { format!("Make {}", item_name(s.target.kind)) }
                else { work::verb(s.op).to_string() };
            if b.multi_pass() { self.buttons(ui, &[(L::SINGLE_BUTTON, &go, ready, false), (L::REPEAT_BUTTON, "Repeat passes", ready, true)]); }
            else { self.button(ui, (L::APPLY_BUTTON, if ready { &go } else { "Needs materials" }, ready, true)); }
        }
        self.controls(w, ui);
    }
    pub fn panels(&mut self, w: &World, ui: &Interface, message: &str) {
        if ui.hands.reading {
            self.draw_book(w, ui);
            if !message.is_empty() {
                self.note(message, 16., 24., 1000., 34., GOLD, |width| v2(640. - width * 0.5, 44.));
            }
            return;
        }
        self.frame(ui);
        self.grid(w, ui, false);
        if ui.catalog { self.recipes_view(w, ui); } else if ui.working() { self.workbench(w, ui); } else { self.kit(w, ui); }
        if !message.is_empty() {
            // A transient message must leave every tab visible and clickable,
            // including at maximum zoom on a widescreen display.
            let y = max(self.viewport.top_left().y + 2., L::PANEL.y - 30.);
            self.note(message, 16., 24., 1000., 34., GOLD, |width| v2(640. - width * 0.5, y));
        } else if !ui.drag.moving && !ui.mockups() && ui.basket < 0 {
            let id = ui.id_at(w, ui.pointer, false);
            let unpin = !ui.working() && (1..=4).any(|i| L::quick(i).contains(ui.pointer) && w.survival.inv.shortcuts[i as usize - 1] != 0);
            let note = if unpin { Some("Right-click to unpin".into()) }
                else { ui.find(w, id, false).map(|a| format!("{}   {}   {}", specimen_name(&a), weight(a.grams), Interface::tag(id))) };
            if let Some(note) = note {
                self.note(&note, 15., 26., 365., 24., MINT, |width| v2(min(ui.pointer.x + 12., 1150. - width), max(126., ui.pointer.y - 34.)));
            }
        }
        if ui.drag.moving {
            let obj = ui.find(w, ui.drag.id, ui.drag.right);
            let kind = obj.as_ref().map_or(ui.drag.model, |a| a.item);
            let other = if ui.layering || ui.bench.open || ui.storing() { None } else { ui.find(w, ui.id_at(w, ui.pointer, false), false) };
            let name = obj.as_ref().map_or_else(||item_name(kind).into(), |o|specimen_name(o));
            let action = match (&obj, &other) {
                _ if ui.field() && ui.hands.assembled.is_some() && crate::field_ui::MAT.contains(ui.pointer) => "Bind",
                (Some(a), Some(b)) if ui.field() && !Arc::ptr_eq(a, b) => match (a.item, b.item) {
                    (Item::Fibre,Item::Fibre) => "Twist",
                    (Item::Stone,Item::Stone) => "Carve",
                    _ if crate::field_ui::role(a).is_some() && crate::field_ui::role(b).is_some() && crate::field_ui::role(a) != crate::field_ui::role(b) => "Bind",
                    _ => "Move",
                },
                (Some(a), Some(b)) if !Arc::ptr_eq(a, b) => match Interface::pairing(kind, b.item) {
                    work::Op::Guide => item_name(kind),
                    op => work::verb(op),
                },
                _ => &name,
            };
            let p = vmin(ui.pointer, self.viewport.bottom_right() - v2(137., 55.));
            self.bevel(rect(p.x + 8., p.y + 8., 125., 43.), 5., GOLD);
            self.icon(kind, p.x + 31., p.y + 29., 30.);
            self.label_fit(p.x + 52., p.y + 35., action, 15., NIGHT, Body, 0., 73.);
        }
    }
}
