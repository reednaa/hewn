//! Small in-hand interactions. The recipe editor keeps its own controls.
use crate::cutting::{first, outfit, serves, work_with, Purpose, NO_AXE};
use crate::handcraft::{self, Carving};
use crate::panel_art::*;
use Face::{Body, Book, Mono};
use PanelLayout as L;
use palette::{CREAM, GOLD, MINT, MUTED, NIGHT, SLATE};
use std::sync::Arc;

#[derive(Clone, Default)]
pub struct Hands {
    pub parts: [u64; 3],
    pub stones: [u64; 2],
    pub shapes: [Option<ArtifactRef>; 5],
    pub assembled: Option<ArtifactRef>,
    pub station: bool,
    /// The work list was opened away from a bench.
    pub ground: bool,
    pub reading: bool,
    pub leaf: usize,
}
pub const MAT: Rect = rect(489., 142., 663., 391.);
const BACK: Rect = rect(489., 589., 123., 48.);
const SWAP: Rect = rect(628., 589., 172., 48.);
const MANUAL: Rect = rect(968., 589., 184., 48.);
pub fn shape_button(i: usize) -> Rect {
    rect(489. + i as f32 * 134., 406., 126., 142.)
}
pub fn station_button(i: usize) -> Rect {
    rect(489. + (i % 2) as f32 * 336., 228. + (i / 2) as f32 * 101., 326., 90.)
}

pub(crate) fn role(a: &Artifact) -> Option<usize> {
    if handcraft::wood(a) {
        Some(0)
    } else if a.item == Item::Stone {
        Some(1)
    } else if a.item == Item::Cord {
        Some(2)
    } else {
        None
    }
}
impl Interface {
    pub fn field(&self) -> bool {
        self.survival && !self.bench.open && !self.projects && !self.storing()
    }
    pub fn read_book(&mut self, w: &mut World) {
        self.inventory(w);
        self.basket = -1;
        if crate::logbook::current(w).is_none() {
            w.actions.flash("Find your logbook or bind one at a bench");
            return;
        }
        self.hands.reading = true;
    }
    pub fn at_bench(&mut self, w: &mut World) {
        self.inventory(w);
        self.hands.station = true;
    }
    /// The same work, wherever the player stands.
    pub fn at_work(&mut self, w: &mut World, e: Eye) {
        self.at_bench(w);
        self.hands.ground = !crate::joinery::nearby(w, e);
    }
    pub fn shapes(&mut self, a: &ArtifactRef, b: &ArtifactRef) {
        self.hands = Hands { stones: [a.id, b.id], shapes: Form::HEADS.map(|form| handcraft::preview(a, form)), ..Default::default() };
    }
    fn finish_handwork(&mut self, w: &mut World, inputs: &[ArtifactRef], output: ArtifactRef) -> bool {
        let mut next = w.survival.inv.clone();
        if !next.exchange(inputs, std::slice::from_ref(&output)) {
            w.actions.flash("Make room for the finished piece");
            return false;
        }
        if !Actions::equip(w, Item::Count) {
            return false;
        }
        w.survival.inv = next;
        let op = if output.item == Item::Cord { work::Op::Twist } else { work::Op::Bind };
        let step = work::Step {
            op,
            target: work::Role::of(inputs[0].item),
            tool: work::Role::of(inputs[1].item),
            at: output.offset,
            angles: output.angles,
            grip: output.grip,
            ..Default::default()
        };
        w.notebook.log(work::Record {
            step,
            a: inputs[0].id,
            b: inputs[1].id,
            out: output.id,
            supplies: inputs[2..].iter().map(|a| a.id).collect(),
        });
        w.actions.sound(Cue::Twist);
        self.hands = Hands::default();
        self.sync(w);
        self.select(w, output.id, false, true);
        if output.item == Item::Assembly {
            w.survival.inv.pin(0, output.id);
            w.actions.flash(format!("{} ready   ·   Press 2 to equip", specimen_name(&output)));
        }
        true
    }
    pub fn pair_in_hand(&mut self, w: &mut World, a: &ArtifactRef, b: &ArtifactRef) -> bool {
        if a.id == b.id {
            return false;
        }
        if a.item == Item::Fibre && b.item == Item::Fibre {
            let inputs = [a.clone(), b.clone()];
            self.finish_handwork(w, &inputs, workshop::twist(&inputs));
        } else if a.item == Item::Stone && b.item == Item::Stone {
            let (hot, cold) = (handcraft::iron(a) && a.matter.temperature >= handcraft::FORGE, handcraft::iron(b) && b.matter.temperature >= handcraft::FORGE);
            let prefer_a = if hot != cold { hot } else { a.passes > 0 || (b.passes == 0 && a.form == Form::Raw && a.grams > b.grams) };
            if prefer_a {
                self.shapes(a, b);
            } else {
                self.shapes(b, a);
            }
        } else if role(a).is_some() && role(b).is_some() && role(a) != role(b) {
            self.hands = Hands::default();
            self.add_part(w, b);
            self.add_part(w, a);
        } else {
            return false;
        }
        true
    }
    pub fn preview_binding(&mut self, w: &World) {
        self.hands.assembled = None;
        if self.hands.parts == [0; 3] {
            return;
        }
        let Some(obj) = self.find(w, self.drag.id, false) else {
            return;
        };
        let Some(k) = role(&obj) else {
            return;
        };
        let mut parts = self.hands.parts;
        parts[k] = obj.id;
        if let [Some(mut handle), Some(head), Some(cord)] = parts.map(|id| self.find(w, id, false)) {
            if !handcraft::handle(&handle) && serves(&w.survival.inv, &handle, &Purpose::Handle) {
                handle = first(&handle, &Purpose::Handle).map_or(handle, |cut| cut.piece);
            }
            self.hands.assembled = handcraft::bind(&handle, &head, &cord).ok();
        }
    }
    pub fn add_part(&mut self, w: &mut World, obj: &ArtifactRef) {
        let Some(k) = role(obj) else {
            w.actions.flash("Use wood, a shaped stone or cord");
            return;
        };
        if k == 0 && !serves(&w.survival.inv, obj, &Purpose::Handle) {
            w.actions.flash(if first(obj, &Purpose::Handle).is_some() { NO_AXE } else { "Use wood 1–7 cm thick, at least 23 cm long" });
            return;
        }
        if k == 1 && !handcraft::head(obj) {
            w.actions.flash("Drop two stones together to carve a head");
            return;
        }
        self.hands.parts[k] = obj.id;
        let [wood, stone, rope] = self.hands.parts.map(|id| self.find(w, id, false));
        if let (Some(wood), Some(stone), Some(rope)) = (wood, stone, rope) {
            if !handcraft::handle(&wood) {
                let Ok(cut) = outfit(&w.survival.inv, &[], &[(Purpose::Handle, 1)], &[], Some(wood.id)) else { return };
                let piece = cut.pieces[0].clone();
                work_with(w, cut, |w| match handcraft::bind(&piece, &stone, &rope) {
                    Ok(out) => self.finish_handwork(w, &[piece, stone, rope], out),
                    Err(why) => {
                        w.actions.flash(why);
                        false
                    }
                });
                return self.sync(w);
            }
            match handcraft::bind(&wood, &stone, &rope) {
                Ok(out) => {
                    self.finish_handwork(w, &[wood, stone, rope], out);
                }
                Err(why) => w.actions.flash(why),
            }
        }
    }
    pub fn hand_action(&mut self, w: &mut World, e: Eye, obj: ArtifactRef) {
        match obj.item {
            Item::Stone => {
                let other = w.survival.inv.of(Item::Stone).into_iter().filter(|b| b.id != obj.id && b.grams >= 8).max_by_key(|a| a.grams);
                if handcraft::head(&obj) {
                    self.add_part(w, &obj);
                } else if let Some(other) = other {
                    self.shapes(&obj, &other);
                } else {
                    w.actions.flash("Gather a second stone to strike with");
                }
            }
            Item::Fibre => {
                if let Some(other) = w.survival.inv.of(Item::Fibre).into_iter().find(|b| b.id != obj.id) {
                    self.pair_in_hand(w, &obj, &other);
                } else {
                    w.actions.flash("Gather one more fibre");
                }
            }
            _ if obj.form == Form::Book => {
                if w.actions.held == Item::Assembly && !Actions::equip(w, Item::Count) {
                    return;
                }
                w.survival.inv.prefer(obj.id);
                self.read_book(w);
            }
            _ if handcraft::wood(&obj) && obj.length >= 1.1 => self.make_site(w, e, Form::Bench),
            _ if role(&obj).is_some() => self.add_part(w, &obj),
            _ => {
                if Self::equip(w, Some(&obj)) {
                    self.close();
                }
            }
        }
    }
    pub fn field_click(&mut self, w: &mut World, e: Eye, p: V2) -> bool {
        if self.hands.reading {
            self.book_click(w, e, p);
            return true;
        }
        if L::BOOK_TAB.contains(p) {
            self.read_book(w);
            return true;
        }
        if L::KIT_TAB.contains(p) {
            self.inventory(w);
            return true;
        }
        if p.y < 128. {
            return true;
        }
        if p.x < 477. {
            return false;
        }
        if self.hands.station {
            if !self.hands.ground && crate::joinery::BIND_BOOK.contains(p) {
                crate::logbook::bind_book(w);
                self.sync(w);
            } else if let Some(i) = (0..8).find(|&i| station_button(i).contains(p)) {
                self.station_action(w, e, i);
            }
            return true;
        }
        if self.hands.stones[0] != 0 {
            let [a, b] = self.hands.stones;
            if let Some(i) = (0..5).find(|&i| shape_button(i).contains(p)) {
                if Carving::start(w, a, b, Form::HEADS[i]) {
                    self.close();
                }
            } else if SWAP.contains(p) {
                if let (Some(a), Some(b)) = (self.find(w, a, false), self.find(w, b, false)) {
                    self.shapes(&b, &a);
                }
            } else if MANUAL.contains(p) {
                if let (Some(a), Some(b)) = (self.find(w, a, false), self.find(w, b, false)) {
                    self.combine(w, b, a);
                }
            } else if BACK.contains(p) {
                self.inventory(w);
            }
            return true;
        }
        if self.hands.parts != [0; 3] {
            if BACK.contains(p) {
                self.inventory(w);
            } else if MAT.contains(p)
                && let Some(a) = self.selected(w)
            {
                self.add_part(w, &a);
            }
            return true;
        }
        if self.selected(w).is_some_and(|a| a.form == Form::Book) && (L::PLACE_BUTTON.contains(p) || L::PUT_BUTTON.contains(p)) {
            return true;
        }
        if L::MAKE_BUTTON.contains(p) {
            if let Some(obj) = self.selected(w) {
                if obj.form != Form::Book && obj.parts.len() > 1 && Self::can_unlash(obj.item) {
                    self.unlash(w);
                } else {
                    self.hand_action(w, e, obj);
                }
            }
            return true;
        }
        if L::PAIR_BUTTON.contains(p)
            || L::TURN_BUTTON.contains(p)
            || L::UNLASH_BUTTON.contains(p)
            || L::THROW_BUTTON.contains(p)
            || L::PREVIOUS_OBJECT.contains(p)
            || L::NEXT_OBJECT.contains(p)
        {
            return true;
        }
        false
    }
}
impl Ink {
    // Work in the source stone's coordinates. Each fracture recentres
    // both halves, so the result need not be concentric with the blank.
    fn outline(&mut self, r: Rect, source: &Artifact, head: &Artifact, turn: f32) {
        let project = crate::inspection::Inspection::orientation(0.06, turn);
        let mut bounds = shaping::Extents::default();
        for v in &source.shape.v {
            bounds.add(project(v.pos()));
        }
        let size = bounds.size();
        let scale = min((r.w - 3.) / size.x, (r.h - 3.) / size.y);
        let offset = head.cell_origin - source.cell_origin;
        let mut points: Vec<_> = head
            .shape
            .v
            .iter()
            .map(|v| {
                let q = project(v.pos() + offset) - bounds.mid();
                v2(r.cx(), r.cy()) + v2(q.x, -q.y) * scale
            })
            .collect();
        points.sort_unstable_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
        points.dedup();
        for _ in 0..2 {
            let mut hull: Vec<V2> = Vec::new();
            for &q in &points {
                while hull.len() >= 2 {
                    let n = hull.len();
                    let a = hull[n - 1] - hull[n - 2];
                    let b = q - hull[n - 1];
                    if a.x * b.y > a.y * b.x {
                        break;
                    }
                    hull.pop();
                }
                hull.push(q);
            }
            for pair in hull.windows(2) {
                let n = (distance(pair[0], pair[1]) / 1.45).ceil() as usize;
                for i in 0..n {
                    let p = blend(pair[0], pair[1], i as f32 / n as f32);
                    self.fill(rect(p.x - 1., p.y - 1., 2., 2.), GOLD, 0.9);
                }
            }
            points.reverse();
        }
    }
    pub fn field_kit(&mut self, w: &World, ui: &Interface) {
        let h = &ui.hands;
        if h.station {
            return self.station_view(w, ui);
        }
        if h.stones[0] != 0 {
            let selected =
                (0..5).find(|&i| shape_button(i).contains(ui.pointer)).or_else(|| h.shapes.iter().position(Option::is_some)).unwrap_or(0);
            let source = ui.find(w, h.stones[0], false);
            let metal = source.as_ref().is_some_and(|a| handcraft::iron(a));
            self.cap(489., 164., if metal { "FORGE A HEAD" } else { "CARVE A HEAD" }, GOLD);
            self.label_in(1150., 164., "Choose a shape to begin", 16., MUTED, Body, 1.);
            let blank = rect(500., 188., 282., 157.);
            self.preview_at(blank, source.as_ref(), 0.06, ui.rotation, 1.);
            self.label(806., 273., "→", 24., GOLD);
            let output = h.shapes[selected].as_ref();
            if let (Some(a), Some(b)) = (&source, output) {
                self.outline(blank, a, b, ui.rotation);
            }
            self.preview_at(rect(854., 188., 282., 157.), output, 0.06, ui.rotation, 1.);
            let summary = match (source, output) {
                (Some(src), Some(a)) if metal => format!("{} g of iron     /     {}", a.grams,
                    if src.matter.temperature >= handcraft::FORGE { "Hot enough to hammer" } else { "Heat it in a bloomery first" }),
                (Some(src), Some(a)) => format!("{} g stone     /     {} g head     /     {} g flakes", src.grams, a.grams, src.grams - a.grams),
                _ if metal => "This shape needs more iron".into(),
                _ => "This shape needs a different stone".into(),
            };
            self.label_in(821., 379., &summary, 17., MINT, Body, 0.5);
            for (i, form) in Form::HEADS.iter().enumerate() {
                let r = shape_button(i);
                let a = h.shapes[i].as_ref();
                let active = a.is_some() && selected == i;
                self.bevel(r, 5., if active { GOLD } else { SLATE });
                self.bevel(r.inset(2.), 4., NIGHT);
                self.preview_at(rect(r.x + 9., r.y + 10., r.w - 18., 85.), a, 0.05, -0.54, 1.);
                if a.is_none() {
                    self.label_in(r.cx(), r.y + 60., "×", 30., SLATE, Body, 0.5);
                }
                self.label_in(
                    r.cx(),
                    r.y + 122.,
                    form.label(),
                    16.,
                    if active {
                        GOLD
                    } else if a.is_some() {
                        CREAM
                    } else {
                        MUTED
                    },
                    Body,
                    0.5,
                );
            }
            self.buttons(ui, &[(BACK, "Cancel", true, false), (SWAP, "Swap stones", true, false), (MANUAL, "Carve by hand", true, false)]);
            return;
        }
        if h.parts != [0; 3] {
            self.cap(489., 164., "BIND A TOOL", GOLD);
            if ui.drag.moving
                && let Some(tool) = h.assembled.as_ref()
            {
                self.preview_at(rect(523., 191., 592., 282.), Some(tool), 0.86, -0.38, 1.);
                self.label_in(820., 514., &format!("Drop to bind   ·   {}   /   {} g", specimen_name(tool), tool.grams), 18., MINT, Body, 0.5);
                self.button(ui, (BACK, "Cancel", true, false));
                return;
            }
            for (i, label) in ["Wood", "Stone head", "Cord"].iter().enumerate() {
                let x = 490. + i as f32 * 224.;
                let obj = ui.find(w, h.parts[i], false);
                let r = rect(x, 248., 212., 194.);
                self.bevel(r, 6., if obj.is_some() { SLATE } else { GOLD });
                self.bevel(r.inset(2.), 5., NIGHT);
                self.preview(rect(x + 16., 265., 180., 128.), obj.as_ref());
                self.label_in(r.cx(), 419., label, 17., if obj.is_some() { MINT } else { GOLD }, Body, 0.5);
            }
            self.label_in(820., 506., "Drop the missing piece here to finish binding.", 18., CREAM, Body, 0.5);
            self.button(ui, (BACK, "Cancel", true, false));
            return;
        }
        let Some(a) = ui.subject_object(w) else {
            self.label_in(820., 337., "Empty hands", 30., CREAM, Book, 0.5);
            self.label_in(820., 383., "Gather wood, loose stones and flax with E.", 17., MINT, Body, 0.5);
            return;
        };
        let whole = ui.lineage.is_empty();
        let handy = whole && w.survival.inv.hauled().is_none_or(|t| !Arc::ptr_eq(&a, &t));
        self.label_in(820., 173., &specimen_name(&a), 28., CREAM, Book, 0.5);
        self.preview_at(rect(500., 201., 640., 202.), Some(&a), 0.46, ui.rotation, 1.);
        self.label_in(820., 437., &dimensions(&a), 16., MUTED, Mono, 0.5);
        let (action, hint) = match a.item {
            _ if a.form == Form::Book => ("Read", "J opens the logbook. Keep it dry and away from the fire."),
            _ if a.parts.len() > 1 && Interface::can_unlash(a.item) => ("Unlash", "Drag to the quick bar to keep this piece handy."),
            Item::Stone if handcraft::head(&a) => ("Bind", "Drop onto wood, then add cord to bind the head."),
            Item::Stone if handcraft::iron(&a) => ("Forge", "Heat it in a bloomery, then drop a hammer stone onto it."),
            Item::Stone => ("Carve", "Drag two stones together to choose a shape."),
            Item::Fibre => ("Twist", "Twist two fibres into one length of cord."),
            Item::Stick | Item::Log if a.length >= 1.1 && a.form == Form::Raw => ("Bench", "N builds a bench from thick wood and two cords."),
            Item::Stick | Item::Log | Item::Cord => ("Bind", "Drag wood, a stone head and cord together in any order."),
            _ => ("Use", "Drag to a quick slot to keep this piece handy."),
        };
        if a.parts.is_empty() {
            self.label_fit(820., 480., hint, 16., MINT, Body, 0.5, 656.);
        } else {
            for (i, part) in a.parts.iter().skip(ui.page).take(6).enumerate() {
                self.preview(L::part_cell(i as i32).inset(6.), Some(part));
            }
        }
        if !whole {
            self.button(ui, (L::PARENT_BUTTON, "Back", true, false));
        }
        if a.parts.len() > 6 {
            self.button(ui, (L::MORE_BUTTON, "More parts", true, false));
        }
        if whole {
            self.button(ui, (L::MAKE_BUTTON, action, true, true));
            if handy && a.form != Form::Book {
                self.button(ui, (L::PUT_BUTTON, "Equip", true, false));
            }
            if !matches!(a.item, Item::Fibre | Item::Cord) && a.form != Form::Book {
                self.button(ui, (L::PLACE_BUTTON, "Place", true, false));
            }
            self.button(ui, (L::DROP_BUTTON, "Drop", true, false));
        }
    }
}
