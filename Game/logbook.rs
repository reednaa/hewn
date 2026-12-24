//! A book is a carried specimen. Personal observations travel with the copy.
//! The shared design library and learned hand operations remain available.
use crate::panel_art::*;
use crate::world::workshop;
use Face::{Body, Book, Mono};
use std::sync::Arc;

#[derive(Clone, Default, Debug)]
pub struct Pages {
    pub notes: Vec<(V2, String)>,
    pub soaked: f32,
    pub scorched: f32,
    pub blood: f32,
}
pub const WRITE: Rect = rect(723., 512., 181., 42.);
const REPAIR: Rect = rect(935., 512., 181., 42.);
const PREV: Rect = rect(165., 567., 168., 47.);
const NEXT: Rect = rect(946., 567., 168., 47.);
const NAMES: [&str; 6] = ["Field notes", "Hand tools", "Building", "Designs", "Map", "Journal"];
const INK: C = 0x3c3025;
const RED: C = 0x904328;

pub fn current(w: &World) -> Option<ArtifactRef> {
    w.survival.inv.stock().iter().find(|a| a.form == Form::Book).cloned()
}
fn cover(a: &mut Artifact) {
    let wear = saturate(a.wear);
    let leather = mix_color(0x773b20, 0x35251e, wear);
    let m = &mut a.shape;
    m.v.clear();
    for s in [-1., 1.] {
        m.block(Z * (s * 0.015), v3(0.061, 0.084 - 0.009 * wear, 0.003), leather, HANDLE);
    }
    m.block(-X * 0.059, v3(0.006, 0.084, 0.018), 0x45291a, HANDLE);
    for i in -3..=3 {
        let y = i as f32 * 0.022;
        m.block(Y * y, v3(0.057 - 0.016 * wear * (i as f32).sin().abs(), 0.011, 0.012), mix_color(0xedd499, 0x856d50, wear), HANDLE);
    }
    m.block(Z * 0.019, v3(0.061, 0.007, 0.002), 0xc78d43, HANDLE);
}
pub fn initial() -> ArtifactRef {
    let mut a = Artifact {
        item: Item::Assembly,
        id: specimen_id(0x6865776e, 226),
        grams: 187,
        length: 0.168,
        diameter: 0.122,
        form: Form::Book,
        pages: Some(Box::default()),
        ..Default::default()
    };
    cover(&mut a);
    Arc::new(a)
}
pub fn write(w: &mut World, eye: Eye, text: &str) {
    let line: String = text.trim().chars().filter(|c| !c.is_control()).take(80).collect();
    if line.is_empty() {
        return;
    }
    let Some(old) = current(w) else { return };
    let mut copy = old.clone();
    let pages = Arc::make_mut(&mut copy).pages.as_mut().unwrap();
    if pages.notes.len() >= 128 {
        w.actions.flash("No more blank pages");
        return;
    }
    pages.notes.push((eye.p.xz(), line));
    w.survival.inv.update_tool(&old, &copy);
}
pub fn bind_book(w: &mut World) {
    let old = current(w);
    let mut parts = w.survival.inv.of(Item::Fibre);
    parts.truncate(4);
    if parts.len() < 4 || !w.survival.inv.has(Item::Cord, 1) {
        w.actions.flash("Gather four fibres and twist one cord to bind a book");
        return;
    }
    parts.push(w.survival.inv.find(Item::Cord).unwrap());
    let mut a = workshop::join(Item::Assembly, &parts);
    a.length = 0.168;
    a.diameter = 0.122;
    a.form = Form::Book;
    a.pages =
        Some(Box::new(Pages { notes: old.and_then(|a| a.pages.as_ref().map(|p| p.notes.clone())).unwrap_or_default(), ..Default::default() }));
    cover(&mut a);
    let id = a.id;
    if w.survival.inv.exchange(&parts, &[Arc::new(a)]) {
        if w.actions.held == Item::Assembly {
            Actions::equip(w, Item::Count);
        }
        w.survival.inv.prefer(id);
        w.actions.flash("A fresh logbook   ·   J to open");
    } else {
        w.actions.flash("Make room for a book");
    }
}

/// What heat, water and blood do to books in `dt` seconds. It runs once a second,
/// right after the heat was measured.
pub fn weather(w: &mut World, e: Eye, dt: f32) {
    if dt <= 0. {
        return;
    }
    let damage = |a: &ArtifactRef, p: V3, carried: bool| {
        let depth = w.water_depth(p.xz());
        let wet = depth > 0.01 && depth + w.ground(p.x, p.z) > p.y;
        let scorch = crate::heat::scorches(w.industry.warmth.felt(p));
        let hot = scorch > 0.;
        let blood = carried && w.body.active && !w.body.fluid.drops.is_empty();
        let rate = if hot {
            scorch
        } else if wet {
            0.009
        } else if blood {
            0.002
        } else {
            0.000015
        } * dt;
        if a.wear >= 1. {
            return None;
        }
        let mut next = a.clone();
        let b = Arc::make_mut(&mut next);
        b.wear = saturate(b.wear + rate);
        let pages = b.pages.as_mut()?;
        if hot {
            pages.scorched = saturate(pages.scorched + rate);
        }
        if wet {
            pages.soaked = saturate(pages.soaked + rate);
        }
        if blood {
            pages.blood = saturate(pages.blood + rate);
        }
        cover(b);
        Some(next)
    };
    let carried: Vec<_> = w
        .survival
        .inv
        .stock()
        .iter()
        .filter(|a| a.form == Form::Book)
        .filter_map(|a| damage(a, e.p - Y * 0.56, true).map(|b| (a.clone(), b)))
        .collect();
    let mut loose = vec![];
    for (id, node) in w.survival.nodes.iter().enumerate().filter(|(_, n)| n.dropped && w.party.active==0) {
        for (part, a) in node.objects.iter().enumerate() {
            if a.form == Form::Book
                && let Some(next) = damage(a, node.p + Y * 0.025, false)
            {
                loose.push((SourceContact { id: id as i32, part: part as i32, object: Some(a.clone()), ..Default::default() }, next));
            }
        }
    }
    let mut stored = vec![];
    for (i, basket) in w.storage.baskets.iter().enumerate().filter(|_| w.party.active == 0) {
        for (k, a) in basket.contents.iter().enumerate().filter(|(_, a)| a.form == Form::Book) {
            if let Some(next) = damage(a, basket.p + Y * 0.15, false) { stored.push((i, k, next)); }
        }
    }
    let mut hauled = vec![];
    if w.party.active == 0 {
        let at = w.industry.cart.p + Y * 0.15;
        for (k, a) in w.industry.cart.cargo.iter().enumerate().filter(|(_, a)| a.form == Form::Book) {
            if let Some(next) = damage(a, at, false) { hauled.push((k, next)); }
        }
    }
    for (k, new) in hauled { w.industry.cart.cargo[k] = new; }
    for (i, k, new) in stored { w.storage.baskets[i].contents[k] = new; }
    for (old, new) in carried {
        w.survival.inv.update_tool(&old, &new);
    }
    for (hit, new) in loose {
        w.survival.replace(&hit, Some(new));
    }
}
impl Interface {
    pub fn turn_leaf(&mut self, w: &World, dir: i32) {
        let notes = current(w).and_then(|a| a.pages.as_ref().map(|p| p.notes.len())).unwrap_or(0);
        let last = 5 + notes.saturating_sub(1) / 6;
        self.hands.leaf = self.hands.leaf.saturating_add_signed(dir as isize).min(last);
    }
    pub fn book_click(&mut self, w: &mut World, e: Eye, p: V2) {
        if PREV.contains(p) {
            self.turn_leaf(w, -1);
        } else if NEXT.contains(p) {
            self.turn_leaf(w, 1);
        } else if let Some(i) = (0..6).find(|&i| chapter(i).contains(p)) {
            self.hands.leaf = i;
        } else if REPAIR.contains(p) {
            if crate::joinery::nearby(w, e) {
                bind_book(w);
                self.sync(w);
            } else {
                w.actions.flash("Stand at your bench with four fibres and one cord");
            }
        } else if WRITE.contains(p) && self.hands.leaf == 3 {
            if crate::joinery::nearby(w, e) {
                self.library(w);
            } else {
                w.actions.flash("Use the crafting bench to edit designs");
            }
        }
    }
}
fn chapter(i: usize) -> Rect {
    rect(199., 209. + i as f32 * 49., 353., 44.)
}
impl Ink {
    pub fn draw_book(&mut self, w: &World, ui: &Interface) {
        let book = current(w);
        let wear = book.as_ref().map_or(0., |a| a.wear);
        let pages = book.as_ref().and_then(|a| a.pages.as_deref());
        let page = ui.hands.leaf;
        self.fill(rect(-5000., -5000., 10000., 10000.), 0x0e1619, 0.57);
        self.bevel(rect(119., 82., 1042., 560.), 17., 0x321e18);
        self.bevel(rect(125., 85., 1030., 547.), 12., 0x78422b);
        for x in [143., 645.] {
            self.bevel(rect(x, 107., 491., 511.), 9., 0x996c43);
            self.bevel(rect(x, 101., 491., 510.), 9., 0xc59d65);
            self.bevel(rect(x, 96., 491., 508.), 9., mix_color(0xf1dfb6, 0xc1a076, wear));
            self.line(x + 40., 187., 403., 1., RED, 0.64);
            for i in 0..15 {
                self.line(x + 40., 221. + i as f32 * 22., 403., 1., 0x976b39, 0.11);
            }
        }
        for i in 0..8 {
            self.line(615., 134. + i as f32 * 60., 47., 4., 0x51301c, 0.7);
            self.line(615., 134. + i as f32 * 60., 47., 2., 0xe7bc80, 1.);
        }
        self.label_in(190., 161., "Field log", 34., INK, Book, 0.);
        self.label_in(691., 161., NAMES[page.min(5)], 31., INK, Book, 0.);
        for (i, title) in NAMES.iter().enumerate() {
            let r = chapter(i);
            let active = page.min(5) == i;
            if active || r.contains(ui.pointer) {
                self.bevel_at(r, 4., RED, 0.13);
            }
            self.label_in(r.x + 9., r.y + 29., &format!("0{}", i + 1), 15., RED, Mono, 0.);
            self.label_in(r.x + 60., r.y + 30., title, 22., if active { RED } else { INK }, Book, 0.);
        }
        self.label(195., 545., &format!("Binding   {}%     ·     Scroll to turn", (100. - 100. * wear).round()), 15., RED);
        let line = |g: &mut Ink, n: usize, t: &str| g.label_fit(691., 224. + n as f32 * 33., t, 18., INK, Body, 0., 406.);
        match page {
            0 => {
                line(self, 0, "Follow shallow water to find loose stone.");
                line(self, 1, "Blue flax yields fibre. Look under trees for wood.");
                line(self, 3, "In my pockets");
                for (i, k) in [Item::Stone, Item::Stick, Item::Fibre, Item::Cord].into_iter().enumerate() {
                    let n = w.survival.inv.count(k) + if k == Item::Stick { w.survival.inv.count(Item::Log) } else { 0 };
                    self.icon(k, 717., 344. + i as f32 * 40., 33.);
                    self.label(
                        752.,
                        349. + i as f32 * 40.,
                        &format!("{n}   {}", if k == Item::Stick { "Wood" } else { item_name(k) }),
                        17.,
                        INK,
                    );
                }
            }
            1 => {
                for (i, t) in [
                    "Find two stones and a length of wood.",
                    "Drag the stones together. Choose Axe.",
                    "Space pauses the work. Pair them to resume.",
                    "",
                    "Twist two fibres into cord.",
                    "Drop the head onto wood and add cord.",
                    "Press 2 to take up your axe.",
                ]
                .iter()
                .enumerate()
                {
                    line(self, i, t);
                }
                for (i, k) in [Item::Stone, Item::Stick, Item::Cord, Item::Axe].into_iter().enumerate() {
                    self.icon(k, 741. + 93. * i as f32, 493., 55.);
                }
            }
            2 => {
                for (i, t) in [
                    "Fell a tree. Haul the wood with E.",
                    "Press P for boards, doors and woven walls.",
                    "Two cords and N make a bench. It saves wood.",
                    "Aim down at dry ground and click to set it.",
                    "",
                    "B builds freely. F cycles placement modes.",
                    "Embed posts. Join wood with cord.",
                    "Aim at an edge to extend a wall.",
                    "Allow one extra cord per join. E opens doors.",
                    "Hold Option to place without assistance.",
                ]
                .iter()
                .enumerate()
                {
                    line(self, i, t);
                }
            }
            3 => {
                line(self, 0, "Saved designs");
                if let Some(library) = &ui.bench.book {
                    let entries: Vec<_> = library.entries.values().filter(|d| !d.id.starts_with("field.")).collect();
                    if entries.is_empty() {
                        line(self, 2, "Sketch your first design at the bench.");
                    }
                    for (i, d) in entries.iter().take(7).enumerate() {
                        line(self, 1 + i, &d.name);
                    }
                }
            }
            4 => {
                line(self, 0, "Notes and workshops   ·   north up");
                let scale = if w.terrain.is_some() { 1.06 } else { 3.2 };
                let map = |p: V2| v2(889., 377.) + p * scale;
                self.fill(rect(757., 245., 264., 264.), 0x816642, 0.16);
                for y in 0..60 {
                    for x in 0..60 {
                        let q = v2(759.2 + x as f32 * 4.4, 247.2 + y as f32 * 4.4);
                        let p = (q - v2(889., 377.)) / scale;
                        if w.terrain.as_ref().map_or_else(|| w.bed.contains(p) && w.water_depth(p) > 0.04, |g| g.level(p) > g.height(p) + 0.04) {
                            self.fill(rect(q.x - 2.2, q.y - 2.2, 4.4, 4.4), 0x386677, 0.5);
                        }
                    }
                }
                for i in 0..9 {
                    self.line(757., 245. + 33. * i as f32, 264., 1., INK, 0.2);
                    self.line(757. + 33. * i as f32, 245., 1., 264., INK, 0.2);
                }
                let me = map(w.body.view.p.xz());
                self.bevel(rect(me.x - 6., me.y - 6., 12., 12.), 3., 0xf3e5c6);
                self.bevel(rect(me.x - 4., me.y - 4., 8., 8.), 2., 0x154853);
                for j in w.housing.structure.nodes.iter().filter(|j| j.article().form == Form::Bench) {
                    let q = map(j.pose.origin.xz());
                    self.fill(rect(q.x - 5., q.y - 5., 10., 10.), RED, 1.);
                }
                if let Some(pages) = pages {
                    for (p, _) in &pages.notes {
                        let q = map(*p);
                        self.fill(rect(q.x - 2., q.y - 2., 4., 4.), INK, 1.);
                    }
                }
            }
            _ => {
                if let Some(pages) = pages {
                    if pages.notes.is_empty() {
                        line(self, 0, "Each entry marks its location on the map.");
                    }
                    for (i, (p, text)) in pages.notes.iter().rev().skip((page - 5) * 6).take(6).enumerate() {
                        self.label_fit(691., 220. + i as f32 * 48., text, 18., INK, Book, 0., 406.);
                        self.label_in(691., 237. + i as f32 * 48., &format!("{} m  /  {} m", p.x.round(), p.y.round()), 12., RED, Mono, 0.);
                    }
                }
            }
        }
        if let Some(p) = pages {
            for (t, c, x) in [(p.soaked, 0x6e6146, 363.), (p.blood, 0x7b261b, 786.), (p.scorched, 0x372219, 1061.)] {
                for i in 0..(35. * t).ceil() as i32 {
                    let r = 4. + i as f32;
                    self.bevel_at(rect(x + r.sin() * 25., 298. + r.cos() * 70., r * 1.65, r), 4., c, 0.21);
                }
            }
        }
        for i in 0..(wear * 40.) as i32 {
            let h = 6. + (i as f32 * 3.24).cos().abs() * 17.;
            self.bevel_at(rect(1129. - h, 119. + (i * 29 % 423) as f32, h + 8., 9.), 2., 0x603623, 0.78);
        }
        if page == 3 || page >= 5 {
            self.bevel(WRITE, 4., RED);
            self.label_in(WRITE.cx(), 539., if page == 3 { "Design at bench" } else { "Write a note" }, 16., 0xffebbc, Body, 0.5);
        }
        self.label_in(REPAIR.cx(), 539., "Copy at bench", 16., RED, Body, 0.5);
        self.label_in(PREV.cx(), 589., "‹   Previous", 17., INK, Book, 0.5);
        self.label_in(NEXT.cx(), 589., "Next   ›", 17., INK, Book, 0.5);
        self.button(ui, (PanelLayout::CLOSE_BUTTON, "Close", true, false));
    }
}
