use hewn::archive::{self, Archive};
use hewn::exhibit::*;
use hewn::interface::*;
use hewn::workbench::work;
use std::{cell::RefCell, rc::Rc, sync::Arc};
use PanelLayout as L;

fn start() -> Box<World> {
    let mut world = Box::new(World::new());
    world.style = BedStyle::Joined;
    world.build(None).unwrap();
    world
}
fn middle(r: Rect) -> V2 { v2(r.cx(), r.cy()) }
/// Clicks and drags through the same calls as the window.
struct Pointer { e: Eye, ui: Interface }
impl Pointer {
    fn new(w: &mut World, e: Eye, storage: i32) -> Pointer {
        let mut ui = Interface::default();
        ui.bench.book = Some(Rc::new(RefCell::new(work::starters())));
        ui.show(w, storage);
        Pointer { e, ui }
    }
    fn room(&self, w: &World, a: &ArtifactRef, right: bool, turn: i32) -> Rect {
        let pack = &self.ui.layout(w, right).packing;
        for turn in (turn..turn + 4).map(|t| t % 4) {
            let mut e = PackingEntry { id: a.id, at: 0, turn, shape: PackingLayout::project(a, turn), kind: a.item };
            for at in (0..pack.cols * pack.rows).rev() {
                e.at = at;
                if pack.fits(&e) && pack.top(pack.first(&e)) == 0 { return L::pack_cell(pack, pack.first(&e), right); }
            }
        }
        panic!("No space for {} turn {turn} in {}x{}, {} entries", item_name(a.item), pack.cols, pack.rows, pack.entries.len());
    }
    fn find(&mut self, w: &mut World, id: u64, right: bool) -> Rect {
        if !self.ui.bench.open {
            let pack = &self.ui.layout(w, right).packing;
            let at = pack.first(pack.find(id).expect("packed piece"));
            let (r, count) = (L::pack_cell(pack, at, right), pack.entries.len());
            let top = |ui: &Interface, w: &World| ui.layout(w, right).packing.top(at);
            if top(&self.ui, w) != id {
                self.click(w, r);
                for _ in 0..count {
                    if top(&self.ui, w) == id { break; }
                    self.click(w, L::pack_option(1, right));
                }
            }
            assert_eq!(top(&self.ui, w), id);
            return r;
        }
        let slot = self.ui.layout(w, right).locate(id);
        assert!(slot >= 0);
        *if right { &mut self.ui.storage_page } else { &mut self.ui.pack_page } = slot / Pockets::PAGE_SIZE;
        L::cell(slot % Pockets::PAGE_SIZE, right)
    }
    fn click(&mut self, w: &mut World, r: Rect) -> PanelAction {
        let p = middle(r);
        let response = self.ui.press(w, self.e, p, false, false, false, false);
        self.ui.release(w, self.e, p, false, false);
        response
    }
    fn click_piece(&mut self, w: &mut World, id: u64) { let r = self.find(w, id, false); self.click(w, r); }
    fn drag(&mut self, w: &mut World, from: Rect, to: Rect) {
        let (p, q) = (middle(from), middle(to));
        self.ui.press(w, self.e, p, false, false, false, false);
        self.ui.shift(w, q, q - p, false);
        assert!(self.ui.drag.moving);
        self.ui.release(w, self.e, q, false, false);
        assert_eq!(self.ui.gesture, Gesture::None);
    }
    fn drag_piece(&mut self, w: &mut World, id: u64, to: Rect) { let from = self.find(w, id, false); self.drag(w, from, to); }
    fn recipe(&mut self, w: &mut World, key: &str) {
        self.click(w, L::BOOK_TAB);
        let key = format!("field.{key}@1");
        let pos = self.ui.bench.visible.iter().position(|k| *k == key).expect("guide") as i32;
        while pos < self.ui.bench.first() { self.click(w, L::PREVIOUS_LIST); }
        while pos >= self.ui.bench.first() + work::Bench::ROWS { self.click(w, L::NEXT_LIST); }
        self.click(w, L::recipe_cell(pos - self.ui.bench.first()));
        self.click(w, L::FOLLOW_BUTTON);
        assert!(self.ui.working() && self.ui.bench.following && self.ui.bench.key == key);
    }
}
fn is(a: &Option<ArtifactRef>, b: &ArtifactRef) -> bool { a.as_ref().is_some_and(|a| Arc::ptr_eq(a, b)) }

fn pack() {
    let mut scene = start();
    let mut field = FieldRun::new(&mut scene);
    field.start().unwrap();
    let e = field.building_view();
    let w = &mut *scene;
    let before = w.survival.inv.clone();
    let mut p = Pointer::new(w, e, -1);
    let first = w.survival.inv.of(Item::Stone).first().unwrap().clone();
    let end = p.room(w, &first, false, 0);
    p.drag_piece(w, first.id, end);
    assert_eq!(p.ui.id_at(w, middle(end), false), first.id);
    p.click(w, L::pack_option(0, false));
    assert_eq!(w.survival.inv.pockets.packing.find(first.id).unwrap().turn, 1);
    p.drag_piece(w, first.id, rect(0., 0., 5., 5.));
    assert!(w.survival.inv == before);
    let at = middle(p.find(w, first.id, false));
    p.ui.press(w, e, at, false, false, false, false);
    p.ui.cancel(); p.ui.release(w, e, middle(L::DROP_BUTTON), false, false);
    assert!(w.survival.inv == before);
    let stone = w.survival.inv.of(Item::Stone).last().unwrap().clone();
    p.drag_piece(w, stone.id, L::quick(3));
    assert!(is(&Interface::shortcut(&w.survival.inv, 3), &stone) && w.survival.inv == before);
    p.click(w, L::quick(3));
    assert!(!p.ui.open && w.actions.held == Item::Stone && is(&w.survival.inv.find(Item::Stone), &stone));
    p.ui.show(w, -1);
    let sticks = w.survival.inv.of(Item::Stick);
    let last = sticks.last().unwrap();
    p.drag_piece(w, last.id, L::PLACE_BUTTON);
    assert!(!p.ui.open && w.housing.free_build);
    let inv = w.survival.inv.clone();
    Housing::free_preview(w, e, &inv);
    assert!(is(&w.housing.candidate.member, last));
    p.ui.show(w, -1);
    let target = &sticks[1];
    p.drag_piece(w, target.id, L::DROP_BUTTON);
    let inv = &w.survival.inv;
    assert!(inv.find_id(target.id).is_none() && inv.find_id(sticks[0].id).is_some() && !w.housing.active);
    assert!(w.survival.nodes.iter().any(|node| node.objects.iter().any(|a| Arc::ptr_eq(a, target))));
}
fn workbench() {
    let mut scene = start();
    let mut field = FieldRun::new(&mut scene);
    field.start().unwrap();
    let e = field.building_view();
    let w = &mut *scene;
    let before = w.survival.inv.clone();
    let mut p = Pointer::new(w, e, -1);
    p.click(w, L::NEW_BUTTON);
    let (rock, hammer) = (p.ui.bench.a, p.ui.bench.b);
    assert!(rock != 0 && hammer != 0 && rock != hammer);
    let wood = w.survival.inv.of(Item::Stick);
    let (first, stick) = (wood[0].id, wood.last().unwrap().id);
    p.drag_piece(w, stick, L::role_cell(0));
    assert!(p.ui.bench.a == stick && p.ui.bench.b == hammer);
    p.click_piece(w, first);
    p.click(w, L::role_cell(0));
    assert_eq!(p.ui.bench.a, first);
    p.drag_piece(w, hammer, L::role_cell(0));
    assert!(p.ui.bench.a == first && w.survival.inv == before);
    p.click(w, L::ADJUST_BUTTON);
    p.click(w, L::plus(0)); assert_eq!(p.ui.bench.cursor.effort, 25.);
    p.click(w, L::ADJUST_BUTTON);
    p.click(w, L::MODEL_BUTTON);
    p.drag(w, L::cell(Item::Stone as i32, false), L::role_cell(0));
    assert_eq!(p.ui.bench.a, 0);
    p.click(w, L::APPLY_BUTTON); assert!(w.survival.inv == before);
    p.click(w, L::ADD_BUTTON); assert!(p.ui.bench.draft.steps.len() == 1 && p.ui.bench.proposal().steps.len() == 1);
    p.click(w, L::operation_cell(work::Op::Bind as i32));
    p.drag(w, L::cell(Item::Stick as i32, false), L::role_cell(0));
    p.click(w, L::ADJUST_BUTTON); p.click(w, L::LINK_TOOL_BUTTON);
    let b = &p.ui.bench;
    assert!(b.cursor.tool.from == 0 && b.cursor.target.kind == Item::Stick && b.proposal().steps.len() == 2);
    assert_eq!(p.click(w, L::SAVE_BUTTON), PanelAction::Save);
    p.click(w, L::UNDO_BUTTON); assert!(p.ui.bench.draft.steps.is_empty());
    p.recipe(w, "Stone");
    let base = p.ui.bench.a;
    p.drag_piece(w, stick, L::role_cell(0));
    assert!(p.ui.bench.a == base && p.ui.bench.cursor.target.kind == Item::Stone);
    p.click(w, L::APPLY_BUTTON);
    assert!(p.ui.bench.show_result && w.survival.inv.find_id(base).is_none());
    assert!(work::measure(&w.survival.inv.find_id(p.ui.bench.a).unwrap()).sharp());
    p.click(w, L::NEXT_RECIPE);
    assert!(p.ui.bench.following && p.ui.bench.cursor.op == work::Op::Scrape);
    let blank = w.survival.inv.find_id(p.ui.bench.a).unwrap();
    p.click(w, L::REPEAT_BUTTON);
    assert!(p.ui.bench.show_result);
    assert!(work::measure(&w.survival.inv.find_id(p.ui.bench.a).unwrap()).tip < work::measure(&blank).tip);
    assert_eq!(p.click(w, L::SAVE_BUTTON), PanelAction::Save);
    assert!(p.ui.bench.draft.steps.len() == 12 && w.survival.inv.pockets.pages() > 1);
    assert_eq!(stock_milligrams(&w.survival.inv.stock()), stock_milligrams(&before.stock()));
    p.ui.pack_page = 0; p.click(w, L::work_pager(true)); assert_eq!(p.ui.pack_page, 1);
}
fn group() {
    let mut scene = start();
    let mut f = FieldRun::new(&mut scene);
    f.start().unwrap(); f.craft(Item::Stone, 1).unwrap(); f.craft(Item::Cord, 1).unwrap();
    let e = f.eye;
    let w = &mut *scene;
    let mut p = Pointer::new(w, e, -1);
    p.recipe(w, "hatchet");
    let branch = w.survival.inv.of(Item::Stick).last().unwrap().clone();
    let stone = w.survival.inv.of(Item::Stone).last().unwrap().clone();
    p.drag_piece(w, branch.id, L::role_cell(0));
    p.drag_piece(w, stone.id, L::role_cell(1));
    let selected = [branch.clone(), stone.clone(), w.survival.inv.find(Item::Cord).unwrap()];
    assert!(p.ui.bench.a == branch.id && p.ui.bench.b == stone.id);
    p.click(w, L::APPLY_BUTTON);
    assert!(p.ui.bench.show_result);
    let joint = w.survival.inv.find_id(p.ui.bench.a).unwrap();
    assert!(joint.item == Item::Assembly && joint.parts.len() == 3 && joint.parts.iter().zip(&selected).all(|(a, b)| Arc::ptr_eq(a, b)));
    p.click(w, L::RETURN_BUTTON);
    assert!(is(&p.ui.selected(w), &w.survival.inv.find(Item::Assembly).unwrap()) && !p.ui.bench.open);
    p.click(w, L::UNLASH_BUTTON);
    assert!(!w.survival.inv.has(Item::Assembly, 1) && is(&w.survival.inv.find_id(branch.id), &branch));
}
fn basket() {
    let mut scene = start();
    let w = &mut *scene;
    let mut eye = Exhibit::default().animate(w, "store", 0., 1. / 60.).unwrap();
    let mut p = Pointer::new(w, eye, 0);
    let total = |w: &World| stock_milligrams(&w.survival.inv.stock()) + stock_milligrams(&w.storage.baskets[0].contents);
    let mass = total(w);
    let stone = w.storage.baskets[0].of(Item::Stone).last().unwrap().clone();
    let stick = w.survival.inv.of(Item::Stick).last().unwrap().clone();
    let old = w.storage.baskets[0].contents.clone();
    let onto = p.find(w, stone.id, true);
    p.drag_piece(w, stick.id, onto);
    assert!(old.iter().map(|a| a.id).eq(w.storage.baskets[0].contents.iter().map(|a| a.id)) && is(&w.survival.inv.find_id(stick.id), &stick));
    let turn = w.survival.inv.pockets.packing.find(stick.id).unwrap().turn;
    let into = p.room(w, &stick, true, turn);
    p.drag_piece(w, stick.id, into);
    assert!(p.ui.id_at(w, middle(into), true) == stick.id && w.survival.inv.find_id(stick.id).is_none(), "transfer failed {}", w.actions.message);
    let back = p.room(w, &stone, false, 0);
    let from = p.find(w, stone.id, true);
    p.drag(w, from, back);
    assert!(p.ui.id_at(w, middle(back), false) == stone.id && is(&w.survival.inv.find_id(stone.id), &stone));
    assert_eq!(w.storage.baskets[0].count(Item::Stone), 1);
    let turn = w.storage.baskets[0].pockets.packing.find(stick.id).unwrap().turn;
    let shift = p.room(w, &stick, true, turn);
    let from = p.find(w, stick.id, true);
    p.drag(w, from, shift);
    assert!(p.ui.id_at(w, middle(shift), true) == stick.id && mass == total(w));
    w.survival.inv.pin(2, stone.id);
    let bytes = archive::capture(w, eye, 1.).unwrap();
    let mut restored = start();
    let mut clock = 0.;
    archive::resume(&mut restored, &mut eye, &mut clock, &bytes).unwrap();
    let (cargo, inv) = (&restored.survival.inv, &w.survival.inv);
    assert!(cargo.pockets.slots == inv.pockets.slots && cargo.shortcuts == inv.shortcuts);
    assert!(restored.storage.baskets[0].pockets.slots == w.storage.baskets[0].pockets.slots);
    assert!(archive::capture(&mut restored, eye, clock).unwrap() == bytes);
    // Earlier v12 archives ended directly with the end marker and checksum.
    let mut legacy = Archive::writer();
    legacy.version = 13;
    legacy.scene(w, &mut eye, &mut clock).unwrap();
    let mut bytes = std::mem::take(&mut legacy.out);
    let extra = 4 + 4 + 8 * w.survival.inv.pockets.slots.len() + 4 * 8 + 4 + 8 * w.storage.baskets[0].pockets.slots.len();
    let end = bytes.len() - 4;
    bytes.drain(end - extra..end);
    let sum = archive::checksum(&bytes);
    bytes.extend_from_slice(&sum.to_le_bytes());
    let mut restored = start();
    archive::resume(&mut restored, &mut eye, &mut clock, &bytes).unwrap();
    p.ui.show(&mut restored, -1);
    assert!(restored.survival.inv == w.survival.inv && restored.survival.inv.pockets.locate(stone.id) >= 0);
}
fn main() {
    pack(); workbench(); group(); basket();
    println!("Pack, belt, workshop, guided work, storage, placement and v12 layouts passed.");
}
