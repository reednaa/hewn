pub use crate::archery::*;
pub use crate::edge_wear::*;
pub use crate::flight::*;
pub use crate::forearm_art::*;
pub use crate::hauling::*;
pub use crate::housing::*;
pub use crate::soil_impact::*;
pub use crate::tool::*;
use crate::world::{Bloomery, Forest, ForestHit, Downwood, Home, Storage, StoneStrike, World, anatomy, forage, gear, shaping, treeparts, work, workshop};
use std::sync::Arc;

pub const BELT: [Item; 5] = [Item::Count, Item::Axe, Item::Pick, Item::Bow, Item::Spade];
pub fn slot_for(item: Item) -> i32 { BELT.iter().position(|&b| b == item).map_or(-1, |i| i as i32) }

#[derive(Clone)]
pub struct Actions {
    pub held: Item, pub motion: Motion, pub grip: V3, pub quarter: i32, pub estimates: bool,
    pub bow: Archery, pub airborne: Airborne, pub haul: Hauling,
    pub remainder: f64, pub swing: f32, pub notice: f32, pub repeating: bool, pub hit: bool,
    pub message: String, pub edge: StoneEdge, pub impact_phase: f32,
    /// Where this player is, as of the last tick.
    pub here: Eye,
    pub previous_eye: Eye, pub impact_eye: Eye, pub cues: Vec<Cue>,
}
impl Default for Actions {
    fn default() -> Actions {
        Actions {
            held: Item::Count, motion: Motion::Standard, grip: V3::ZERO, quarter: 0, estimates: true,
            bow: Default::default(), airborne: Default::default(), haul: Default::default(),
            remainder: 0., swing: 0., notice: 0., repeating: false, hit: false,
            message: String::new(), edge: Default::default(), impact_phase: 0.,
            here: Default::default(), previous_eye: Default::default(), impact_eye: Default::default(), cues: Vec::new(),
        }
    }
}
/// These ray tests can visit a very dense notch. Keep their results
/// separate from text, inventory and tool state, which can change
/// between frames without moving the camera or any solid.
#[derive(Clone)]
pub struct HintTargets { pub body: i32, pub resource: i32, pub tree: i32, pub sight: ForestHit }
impl HintTargets {
    /// -1 is a real query result when there is no target.
    pub const UNTESTED: i32 = -2;
}
impl Default for HintTargets {
    fn default() -> HintTargets { HintTargets { body: Self::UNTESTED, resource: Self::UNTESTED, tree: Self::UNTESTED, sight: Default::default() } }
}
/// A wall, a sheet, a stone or a machine between two points.
pub(crate) fn blocked(w: &World, a: V3, b: V3) -> bool {
    let hit = &mut { V3::ZERO };
    w.trace_housing(a, b, hit) || w.rock_index.trace(&w.props, a, b, hit) || w.trace_machines(a, b, hit)
}

impl Actions {
    pub const PERIOD: f32 = 0.53;
    pub const CONTACT: f32 = 0.55 * Actions::PERIOD;
    pub fn striking(&self) -> bool {
        match self.motion {
            Motion::Standard => matches!(self.held, Item::Axe | Item::Pick),
            how => matches!(how, Motion::Swing | Motion::Thrust | Motion::Scrape),
        }
    }
    pub fn drawing_tool(&self) -> bool { self.motion == Motion::Draw || (self.motion == Motion::Standard && self.held == Item::Bow) }
    /// Tell the player why nothing happened.
    fn refuse(w: &mut World, text: impl Into<String>) -> bool { w.actions.flash(text); false }
    fn tool_engaged(w: &World) -> bool { w.tool.busy() || w.tool.load.volume() != 0 }

    pub fn use_object(w: &mut World, object: &ArtifactRef, how: Motion, hand: V3) -> bool {
        let inv = &w.survival.inv;
        let same = |a: Option<ArtifactRef>| a.is_some_and(|a| Arc::ptr_eq(&a, object));
        if same(inv.hauled()) || !same(inv.find_id(object.id)) || Self::tool_engaged(w) { return false; }
        if how == Motion::Draw && workshop::profile(&object.parts).span <= 0. { return Self::refuse(w, "Fit two spring limbs and a tensioned string"); }
        if how == Motion::Scoop && object.item != Item::Spade {
            let size = shaping::bounds(&object.shape).size();
            if size.x < 0.04 || size.y < 0.04 || size.z < 0.008 { return Self::refuse(w, "Too narrow to carry soil"); }
        }
        Self::equip(w, Item::Count);
        w.survival.inv.prefer(object.id);
        let own = &mut w.actions;
        (own.held, own.grip, own.motion) = (object.item, hand, how);
        if how == Motion::Scoop {
            w.tool.equipped = true;
            w.tool.fit(Some(object));
        } else { own.edge.grasp(object, how, hand, 0); }
        true
    }
    /// Show a message for the usual 2.2 seconds.
    pub fn flash(&mut self, text: impl Into<String>) { self.flash_for(text, 2.2); }
    pub fn flash_for(&mut self, text: impl Into<String>, length: f32) { self.message = text.into(); self.notice = length; }
    pub fn sound(&mut self, cue: Cue) { if self.cues.len() < 16 { self.cues.push(cue); } }
    pub fn release(&mut self) { self.bow.cancel(); self.repeating = false; }
    pub fn clear_swing(&mut self) { self.release(); self.swing = 0.; self.hit = false; }
    pub fn equip(w: &mut World, item: Item) -> bool {
        if slot_for(item) < 0 { return false; }
        if valid_item(item) && !w.survival.inv.has(item, 1) { return Self::refuse(w, format!("Craft a {} first", item_name(item))); }
        if w.tool.busy() { return Self::refuse(w, "Finish the stroke first"); }
        if w.tool.load.volume() != 0 && item != Item::Spade { return Self::refuse(w, "Empty the spade first"); }
        let own = &mut w.actions;
        own.clear_swing();
        (own.held, own.motion, own.quarter) = (item, Motion::Standard, 0);
        own.edge = StoneEdge::default();
        if w.housing.active { w.housing.toggle(); }
        w.meadow.mower.equipped = false;
        w.meadow.mower.powered = false;
        w.tool.equipped = item == Item::Spade;
        w.tool.tipping = false;
        let spade = if w.tool.equipped { w.survival.inv.find(item) } else { None };
        w.tool.fit(spade.as_ref());
        Self::mount(w);
        true
    }
    pub fn unlash(w: &mut World, joint: &ArtifactRef) -> bool {
        let item = joint.item;
        if joint.form == Form::Book || joint.parts.is_empty() || !matches!(item, Item::Assembly | Item::Bow | Item::Axe | Item::Pick | Item::Spade | Item::Pack) { return false; }
        if item == w.actions.held && (w.actions.swing > 0. || Self::tool_engaged(w)) { return Self::refuse(w, "Finish using the tool first"); }
        let mut next = w.survival.inv.clone();
        if !next.take_id(joint.id).is_some_and(|a| Arc::ptr_eq(&a, joint)) || !next.put_stock(&crate::weathering::recovered(joint)) {
            return Self::refuse(w, if item == Item::Pack { "Lighten the pack first" } else { "Make room for the parts" });
        }
        // Keep the recovered inputs first in the same order. A new joint
        // can use this exact pair, or swap a single branch before binding.
        for part in joint.parts.iter().rev() { next.prefer(part.id); }
        w.survival.inv = next;
        if w.actions.held == item { Self::equip(w, Item::Count); }
        w.actions.sound(Cue::Twist);
        w.actions.flash(format!("Recovered {} original parts", joint.parts.len()));
        true
    }
    pub fn craft(w: &mut World, item: Item) -> bool {
        let inv = &mut w.survival.inv;
        let Some((recipe, rest)) = recipe_for(item).and_then(|r| Some((r, inv.craft_cut(item, false)?))) else {
            let why = inv.reason(item, false);
            return Self::refuse(w, why);
        };
        let heap = rest.locate(w);
        rest.lay(w, heap);
        let inv = &w.survival.inv;
        let capacity = inv.capacity() / 1000;
        if let Some(result) = inv.find(item) {
            let step = work::Step { op: work::Op::Guide, target: work::Role::of(item), ..Default::default() };
            w.notebook.log(work::Record { step, out: result.id, ..Default::default() });
        }
        if slot_for(item) > 0 { Self::equip(w, item); }
        w.actions.flash(match item {
            Item::Stone => "Inspect the stone edges".into(),
            Item::Pack => format!("Pack fitted   {capacity} kg capacity"),
            _ => format!("Made {} {}", recipe.yields, item_name(item)),
        });
        w.actions.sound(match item { Item::Stone => Cue::Stone, Item::Cord => Cue::Twist, _ => Cue::Knock });
        true
    }
    pub(crate) fn follow_haul(w: &mut World, e: Eye) {
        let mut haul = w.actions.haul;
        haul.follow(w, e);
        w.actions.haul = haul;
    }
    pub fn set_down(w: &mut World, e: Eye) -> bool {
        let mut haul = w.actions.haul;
        haul.follow(w, e);
        let released = haul.release(w);
        w.actions.haul = haul;
        if !released { return Self::refuse(w, "No room to lower timber here"); }
        w.actions.flash("Timber released");
        w.actions.sound(Cue::Drop);
        true
    }
    /// `chosen` is a specimen id, or zero for the first of its kind.
    pub fn discard(w: &mut World, e: Eye, mut amount: Stack, chosen: u64) -> bool {
        let inv = &w.survival.inv;
        if chosen != 0 && (amount.count != 1 || inv.find_id(chosen).is_none_or(|a| a.item != amount.item)) { return false; }
        if inv.hauled().is_some_and(|a| amount.item == a.item && (chosen == 0 || a.id == chosen)) {
            if !Self::set_down(w, e) { return false; }
            amount.count -= 1;
            if amount.count == 0 { return true; }
        }
        let inv = &w.survival.inv;
        let label = inv.find_id(chosen).or_else(|| inv.find(amount.item)).map_or_else(|| item_name(amount.item).into(), |a| specimen_name(&a));
        let held = w.actions.held;
        if amount.item == held && (w.actions.swing > 0. || Self::tool_engaged(w)) { return Self::refuse(w, "Finish using the tool first"); }
        let p = e.p.xz() + cross(Y, e.right()).xz() * 1.24;
        let q = up(p, w.floor(p));
        if blocked(w, e.p, q + Y * 0.13) { return Self::refuse(w, "Choose open ground"); }
        let s = &mut w.survival;
        let in_hand = held == amount.item && (chosen == 0 || s.inv.find(held).is_some_and(|a| a.id == chosen));
        if !(if chosen != 0 { s.discard_id(q, chosen, V2::ZERO) } else { s.discard(q, amount, V2::ZERO) }) {
            return Self::refuse(w, if amount.item == Item::Pack { "Reduce your load first" } else { "Nothing to drop" });
        }
        if in_hand { Self::equip(w, Item::Count); }
        w.actions.flash(format!("Dropped {} {}", amount.count, label));
        w.actions.sound(Cue::Drop);
        true
    }
    pub fn build_mode(w: &mut World) -> bool {
        let ok = w.housing.active || Self::equip(w, Item::Count);
        if ok { w.housing.toggle(); }
        ok
    }
    pub fn build(w: &mut World, e: Eye, remove: bool) -> bool {
        if !w.housing.active { return false; }
        if w.body.handless() { return Self::refuse(w, "Neither hand can hold anything"); }
        let bench = !remove && w.housing.free_build && w.housing.candidate.member.as_ref().is_some_and(|a|a.form==Form::Bench);
        let ok = if remove { Housing::remove(w, e) } else { Housing::place(w, e) };
        w.actions.flash(w.housing.feedback.clone());
        if ok {
            w.actions.sound(if remove { Cue::Chop } else { Cue::Build });
            if bench { w.housing.toggle(); w.actions.flash("Bench ready   ·   Look at it and press E"); }
            Self::follow_haul(w, e);
            w.update_cover();
        }
        ok
    }
    /// No wall, stone, machine or standing wood between two points.
    pub fn clear(w: &World, a: V3, b: V3) -> bool { !blocked(w, a, b) && !w.forest.index.trace(&w.forest.standing, a, b, &mut { V3::ZERO }) }
    pub fn visible(w: &World, e: Eye, point: V3) -> bool { Self::clear(w, e.p, point + unit(e.p - point) * 0.04) }
    pub fn resource(w: &World, e: Eye) -> i32 {
        let id = w.survival.target(e, w.actions.held);
        if id >= 0 && Self::visible(w, e, w.survival.focus(id)) { id } else { -1 }
    }
    pub fn downed(w: &World, e: Eye) -> ForestHit {
        if w.forest.wood.is_empty() { ForestHit::default() } else { Self::downed_at(w, e, &w.forest.sight(e)) }
    }
    pub fn downed_at(w: &World, e: Eye, hit: &ForestHit) -> ForestHit {
        if hit.body < 0 { return ForestHit::default(); }
        let end = hit.location - e.forward() * 0.018;
        if blocked(w, e.p, end) || w.storage.trace(e.p, end).is_some() || w.survival.trace(e.p, end, &mut { V3::ZERO }) { return ForestHit::default(); }
        *hit
    }
    pub fn tree(w: &World, e: Eye) -> i32 { Self::tree_at(w, e, &w.forest.sight(e)) }
    pub fn tree_at(w: &World, e: Eye, sight: &ForestHit) -> i32 {
        let id = w.forest.target_of(e, sight);
        if id < 0 || blocked(w, e.p, w.forest.trees[id as usize].base + Y * 0.84) { -1 } else { id }
    }
    pub fn embedded(w: &World, e: Eye) -> i32 {
        let id = w.actions.bow.target(e, w.arm.inspecting || w.body.inspect);
        if id < 0 { return -1; }
        let s = &w.actions.bow.shafts[id as usize];
        if s.impact==Impact::Person && w.person(s.patient).is_none(){return -1}
        let reach = unit(s.velocity) * s.object.length;
        // Any exposed part of this shaft can be gripped, including the
        // tail of a long arrow projecting through a woven wall.
        let held = [0.44, 0.72, 0.93, 0.24, 0.08].iter().map(|&t| s.point - reach * t)
            .any(|grip| distance_squared(grip, e.p) < sq(2.43) && Self::visible(w, e, grip));
        if held { id } else { -1 }
    }
    pub fn harvest(w: &mut World, id: i32, e: Eye) -> bool {
        if w.body.handless() { return Self::refuse(w, "Neither hand can hold anything"); }
        let s = &mut w.survival;
        if !s.active(id) { return false; }
        let k = id as usize;
        let selected = s.nodes[k].objects[0].clone();
        let key = selected.item;
        let old = s.inv.count(key);
        if !s.harvest(id, e, w.actions.held) {
            let why = s.hint(id);
            return Self::refuse(w, why);
        }
        let own = &mut w.actions;
        if s.inv.hauled().is_some_and(|a| Arc::ptr_eq(&a, &selected)) {
            own.haul.attach(&selected, &forage::resting_frame(&s.nodes[k], &selected, V2::ZERO), e.p);
            own.flash("Dragging wood   X to release");
        } else { own.flash_for(format!("+ {} {}", s.inv.count(key) - old, specimen_name(&selected)), 1.5); }
        own.sound(Cue::Pickup);
        crate::hollow::open_hollows(w);
        true
    }
    pub fn cast(w: &mut World, e: Eye, chosen: Option<&ArtifactRef>) -> bool {
        let Some(chosen) = chosen else { return Self::refuse(w, "Select a loose object to throw") };
        if w.actions.swing > 0. || w.actions.bow.drawing || Self::tool_engaged(w) || w.survival.inv.hauled().is_some() {
            return Self::refuse(w, "Free your hands first");
        }
        if w.body.active && w.body.grip(1) < 0.1 { return Self::refuse(w, "Right arm cannot throw"); }
        let Some(thrown) = Thrown::launch(w, e, chosen) else { return Self::refuse(w, "Leave room for the whole object") };
        w.actions.airborne.moving.push(thrown);
        if w.actions.held == chosen.item { Self::equip(w, Item::Count); }
        w.actions.sound(Cue::Swish);
        true
    }
    /// Refit the edge if the tool in hand has changed.
    pub fn mount(w: &mut World) {
        let own = &mut w.actions;
        if !own.striking() { return; }
        let Some(tool) = w.survival.inv.find(own.held) else { return };
        if tool.id == own.edge.tool && own.edge.loss == tool.edge_loss() { return; }
        if own.motion == Motion::Standard { own.edge.mount(&tool); } else { own.edge.grasp(&tool, own.motion, own.grip, own.quarter); }
    }
    pub fn turn_face(w: &mut World, delta: i32) -> bool {
        let own = &mut w.actions;
        if !own.striking() || own.swing > 0. { return false; }
        let Some(tool) = w.survival.inv.find(own.held) else { return false };
        if own.motion == Motion::Standard { own.grip = own.edge.grip; own.motion = Motion::Swing; }
        own.quarter = (own.quarter + delta).rem_euclid(4);
        own.edge.grasp(&tool, own.motion, own.grip, own.quarter);
        let profile = &own.edge.profile;
        let side = if profile.edge > 0.45 { "Edge forward" } else if profile.point > 0.34 { "Point forward" } else { "Face forward" };
        own.flash_for(side, 0.75);
        true
    }
    pub fn display_phase(&self) -> f32 {
        let phase = self.swing / Self::PERIOD;
        if self.hit && self.striking() { self.impact_phase * (1. - smooth(0.55, 1., phase)) } else { phase }
    }
    pub fn use_(w: &mut World, e: Eye) -> bool {
        if crate::limbing::Limbing::cancel(w) { return true; }
        if w.housing.active { return Self::build(w, e, false); }
        if w.meadow.mower.equipped {
            w.meadow.mower.powered ^= true;
            return true;
        }
        if w.tool.equipped {
            if w.bed.hit(e.p, e.forward(), 2.65).is_some_and(|p| w.housing.trace(e.p, p).is_some()) {
                return Self::refuse(w, "Clear the floor before digging");
            }
            let heave = if w.body.active { w.body.heave() } else { 1. };
            if heave < 0.1 { return Self::refuse(w, "Arms too weak to dig"); }
            if !w.tool.start(&w.bed, e) {
                let full = w.tool.load.volume() != 0;
                return Self::refuse(w, if full { "Tip out the load first" } else { "Aim down at clear ground in the meadow" });
            }
            // Weak arms cut a shallower slice.
            w.tool.resistance = saturate(w.tool.resistance + 1. - heave);
            w.actions.sound(Cue::Gravel);
            return true;
        }
        if !valid_item(w.actions.held) { return Self::interact(w, e); }
        if !w.survival.inv.has(w.actions.held, 1) { return false; }
        let drawing = w.actions.drawing_tool();
        if w.body.active && (if drawing { w.body.draw() } else { w.body.grip(1) }) <= 0. {
            return Self::refuse(w, if drawing { "Cannot hold the bow and string" } else { "Right hand cannot hold the tool" });
        }
        if w.arm.active && w.arm.limit() <= 0. {
            return Self::refuse(w, if drawing { "Right hand cannot hold the string" } else { "Right hand cannot hold the tool" });
        }
        let (own, inv) = (&mut w.actions, &w.survival.inv);
        if drawing {
            let ok = own.bow.start(inv, own.held);
            if !ok && !inv.has(Item::Arrow, 1) { own.flash("Craft arrows first"); }
            return ok;
        }
        own.repeating = true;
        if own.swing == 0. {
            (own.swing, own.hit, own.previous_eye, own.impact_eye) = (0.0001, false, e, e);
            own.sound(Cue::Swish);
        }
        true
    }
    pub fn release_use(w: &mut World, e: Eye) {
        w.actions.repeating = false;
        if w.actions.drawing_tool() && Archery::fire(w, e, w.actions.held) { w.actions.sound(Cue::Twang); }
    }
    /// Lift a settled group directly out of the debris solver. Its source
    /// can still be present and worn, so this is a disjoint range of atoms,
    /// never ownership of the source record itself.
    pub fn recover_chip(w: &mut World, eye: Eye, quiet: bool) -> bool {
        if w.body.handless() { return !quiet && Self::refuse(w, "Neither hand can hold anything"); }
        let mut pick = w.forest.debris.aimed_slab(eye, Survival::REACH, |p| Self::visible(w, eye, p));
        let mut best = 0.083;
        let fallback = if pick.is_some() { &[][..] } else { w.forest.debris.chips.as_slice() };
        for (i, c) in fallback.iter().enumerate() {
            if !c.settled || !c.mineral || c.atoms.is_empty() { continue; }
            let p = c.pose.point(shaping::bounds(&c.shape).mid());
            let d = p - eye.p;
            let along = dot(d, eye.forward());
            if along <= 0. || along > Survival::REACH { continue; }
            let dist = length(d - eye.forward() * along);
            if dist < best && Self::visible(w, eye, p) { (best, pick) = (dist, Some(i)); }
        }
        let Some(pick) = pick else { return if quiet { false } else { Self::refuse(w, "Aim at a settled stone chip") } };
        let c = &w.forest.debris.chips[pick];
        let id = specimen_id(c.origin, 0x41000000 + c.atoms[0] as u32);
        let mut a = Artifact { id, seed: id as u32, item: Item::Stone, matter: c.matter, mineral_origin: c.origin,
            source_cells: c.atoms.clone(), source_sites: c.source_sites.clone(), cell_seed: c.cell_seed, cell_origin: c.cell_origin, ..Default::default() };
        a.fracture=c.fracture.clone();
        a.set_mass(c.milligrams as i64);
        // World chips are born in the outcrop's pose. Return the skin
        // to its bedding frame before storing a handheld fragment.
        if a.cell_seed == 0 {
            let Some(rock) = w.stone_damage.rocks.iter().find(|r| r.source == c.origin) else { return false };
            if !c.atoms.iter().all(|&id| rock.grid.valid(id)) { return false; }
            let (g, f) = (&rock.grid, &rock.grid.frame);
            let frame = shaping::Frame { origin: g.local(V3::ZERO), x: v3(f.x.x, f.y.x, f.z.x), y: v3(f.x.y, f.y.y, f.z.y), z: v3(f.x.z, f.y.z, f.z.z) };
            for b in &mut a.fracture.bonds {b.point=frame.point(b.point); b.normal=frame.direction(b.normal);}
            shaping::rigid(&mut a.shape, &c.shape, &frame);
            a.cell_seed = g.structure.field.seed;
            a.source_sites = c.atoms.iter().map(|&id| g.site(g.base(id)) * g.pitch).collect();
        } else {
            if a.source_sites.len() != a.source_cells.len() { return false; }
            a.shape = c.shape.clone();
        }
        // Hold it by its length, broad side up, however it broke away.
        if a.passes == 0 && a.form == Form::Raw {
            let turn = shaping::lengthwise(&a.shape);
            let shape = std::mem::take(&mut a.shape);
            shaping::rigid(&mut a.shape, &shape, &turn);
            for b in &mut a.fracture.bonds { b.point = turn.point(b.point); b.normal = turn.direction(b.normal); }
            for p in &mut a.source_sites { *p = turn.point(*p); }
            a.cell_origin = turn.point(a.cell_origin);
        }
        let extent = shaping::bounds(&a.shape);
        if a.cell_seed != 0 { a.cell_origin += extent.mid(); }
        a.fracture.remap(extent.mid());
        for p in &mut a.source_sites { *p -= extent.mid(); }
        shaping::center(&mut a.shape, extent.mid());
        let size = extent.size();
        (a.length, a.diameter) = (size.y, max(size.x, size.z));
        let note = format!("{}   {} mg", specimen_name(&a), a.milligrams());
        let grams = a.grams;
        if !w.survival.inv.put(Arc::new(a)) {
            return Self::refuse(w, &if grams < 1000 { "Make room for the chip".into() } else { format!("Set something down to lift {:.1} kg of stone", grams as f32 * 0.001) });
        }
        w.survival.inv.prefer(id);
        w.forest.debris.chips.remove(pick);
        w.forest.debris.rebuild();
        w.actions.sound(Cue::Pickup);
        w.actions.flash(note);
        true
    }
    /// One stroke, never a held repetition.
    fn strike_once(w: &mut World, e: Eye) -> bool {
        let ok = Self::use_(w, e);
        w.actions.repeating = false;
        ok
    }
    pub fn interact(w: &mut World, e: Eye) -> bool {
        if w.housing.active { return false; }
        if w.body.handless() { return Self::refuse(w, "Neither hand can hold anything"); }
        let empty = !valid_item(w.actions.held);
        if empty && Self::recover_chip(w, e, true) { return true; }
        let shaft = Self::embedded(w, e);
        if shaft >= 0 {
            if !w.actions.bow.recover(shaft, &mut w.survival.inv) { return Self::refuse(w, "Make room for an arrow"); }
            w.actions.flash("Arrow recovered");
            w.actions.sound(Cue::Pickup);
            return true;
        }
        if empty && w.home.aimed(w, e) { return Home::tend(w, e); }
        if w.industry.hearth.tends(w.party.active) || Bloomery::aimed(w, e) {
            return match Bloomery::tend(w, e) { Ok(what) => { w.actions.flash(what); true } Err(why) => Self::refuse(w, why) };
        }
        if w.housing.door_near(e) {
            let ok = w.housing.toggle_door(e);
            w.actions.flash(w.housing.feedback.clone());
            if ok { w.actions.sound(Cue::Door); }
            return ok;
        }
        let body = Self::downed(w, e).body;
        if body >= 0 {
            let mut frame = shaping::Frame::default();
            let identity = w.forest.wood[body as usize].id;
            let ok = w.forest.pick(body, &mut w.survival.inv, Some(&mut frame));
            let own = &mut w.actions;
            if ok {
                if let Some(a) = w.survival.inv.hauled().filter(|a| a.id == identity) { own.haul.attach(&a, &frame, e.p); }
                own.sound(Cue::Pickup);
            }
            own.flash(w.forest.feedback.clone());
            return ok;
        }
        let id = Self::resource(w, e);
        if id >= 0 {
            let fixed = valid_item(w.survival.nodes[id as usize].tool);
            return if fixed && w.actions.striking() { Self::strike_once(w, e) } else { Self::harvest(w, id, e) };
        }
        if Self::tree(w, e) >= 0 {
            return if w.actions.striking() { Self::strike_once(w, e) } else { Self::refuse(w, "Use a stone tool to cut this tree") };
        }
        if w.home.marked() {
            let near = w.home.near(w, e);
            return Self::refuse(w, if near { "N   Deliver supplies at the spindle" } else { "N   Find your spindle" });
        }
        let next = w.survival.guidance(Item::Count);
        Self::refuse(w, next)
    }
    pub fn interpolate(a: Eye, b: Eye, t: f32) -> Eye {
        if t <= 0. { return a; }
        if t >= 1. { return b; }
        let turn = b.yaw - a.yaw;
        Eye { p: blend(a.p, b.p, t), pitch: blend(a.pitch, b.pitch, t), yaw: a.yaw + (turn - TAU * (turn / TAU).round_ties_even()) * t, ..b }
    }
    /// The part of a stroke in which the edge can meet something.
    fn in_contact(&self, start: f32, end: f32) -> bool { self.striking() && end >= 0.28 && start <= 0.55 && end > start }
    pub fn contact_at(w: &World, e: Eye, start: f32, end: f32, from: Option<Eye>) -> WoodImpact {
        let own = &w.actions;
        if !own.in_contact(start, end) { return WoodImpact::default(); }
        let prior = stroke_pose(from.unwrap_or(e), &own.edge, start, 0., 0.);
        sweep_edge(w, &own.edge, &prior, &stroke_pose(e, &own.edge, end, 0., 0.), (end - start) * Self::PERIOD, true)
    }
    /// Whether a blow gives a loose object more than friction takes to hold it.
    pub fn budges(a: &ArtifactRef, hit: &WoodImpact, energy: f32) -> bool {
        let kg = max(0.001, a.milligrams() as f32 * 1.0e-6);
        min(0.7 * energy, sq(1.7 * hit.momentum) / (2. * kg)) > crate::rigid_motion::hold(kg, 0.)
    }
    pub fn loosen(w: &mut World, a: &ArtifactRef, pose: &shaping::Frame, hit: &WoodImpact, energy: f32) {
        let kg = max(0.001, a.milligrams() as f32 * 1.0e-6);
        let speed = min(5.3, (1.4 * max(0., energy) / kg).sqrt());
        let impulse = unit(unit(hit.motion) + Y * 0.61) * speed;
        let mut spin = cross(hit.point - pose.origin, impulse) / max(0.008, sq(a.length) * 0.23);
        if length(spin) > 48. { spin = unit(spin) * 48.; }
        w.housing.toss(a.clone(), *pose, impulse, spin, Mesh::default());
    }
    fn abrade(w: &mut World, load: &EdgeContact, hit: &WoodImpact, resistance: f32, available: f32) -> i32 {
        let mg = load.abrade(&mut w.survival.inv, &mut w.forest.debris, hit, w.actions.held, resistance, available);
        Self::mount(w);
        mg
    }
    pub(crate) fn stone_load(w: &World, load: &EdgeContact, at: &SourceContact, obj: &Artifact) -> (f32, bool, f32) {
        let kg = obj.milligrams() as f32 * 1.0e-6;
        let site = w.bed.at(w.survival.nodes[at.id as usize].p.xz());
        let wet = if site < 0 { 0. } else { w.bed.cells[site as usize].moisture };
        // Resistance of the buried portion to pull-out. A concentrated
        // point can free the whole object before it splits.
        let resistance = kg * 9.81 * (0.31 + obj.diameter) * (0.97 - wet * 0.49);
        let work = if at.embedded { load.normal } else { load.normal * kg / (w.actions.edge.kg + kg) };
        let freed = at.embedded && work > resistance && load.pressure > 1.25e6;
        let fracture_work = if freed { 0. } else { work * 0.087 * saturate(1. - 1.7e7 / max(1., load.pressure)) };
        (work, freed, fracture_work)
    }
    fn strike_loose_stone(w: &mut World, hit: &WoodImpact, load: &EdgeContact, mut at: SourceContact, mut obj: ArtifactRef) {
        let (work, freed, fracture_work) = Self::stone_load(w, load, &at, &obj);
        let (mut spent, mut chipped) = (0., false);
        if let Some(cut) = MineralFracture::cut(&obj, &at.pose, shaping::inverse_point(&at.pose, hit.point), hit.normal, hit.motion, fracture_work, load.driver) {
            obj = cut.remnant.clone();
            if !w.survival.replace(&at, Some(obj.clone())) { return; }
            at.object = Some(obj.clone());
            (spent, chipped) = (cut.spent, cut.milligrams != 0);
            cut.emit(&mut w.forest.debris);
        }
        let worn = Self::abrade(w, load, hit, if at.embedded { 4.6e7 } else { 1.7e7 }, work - spent);
        w.actions.sound(Cue::Stone);
        let s = &mut w.survival;
        if freed && s.inv.put(obj.clone()) {
            s.replace(&at, None);
            let edge = if worn != 0 { "    Edge chipped" } else { "" };
            w.actions.flash_for(format!("Freed {} g of {}{edge}", obj.grams, specimen_name(&obj)), 1.4);
        } else if (freed || !at.embedded && Self::budges(&obj, hit, (work - spent) * 0.25)) && work > 0.018 && s.replace(&at, None) {
            Self::loosen(w, &obj, &at.pose, hit, (work - spent) * 0.25);
            w.actions.flash_for(if freed { "Stone freed   Pack full" } else { "Loose stone struck" }, 1.2);
        } else { w.actions.flash_for(if chipped { "Stone chipped" } else if at.embedded { "Stone still embedded" } else { "Too heavy to shift" }, 1.2); }
    }
    pub fn resource_strike(w: &mut World, mut hit: WoodImpact, load: &EdgeContact) {
        let at = w.survival.contact(hit.source, hit.face);
        let Some(obj) = at.object.clone() else { return };
        hit.face -= at.first;
        if (obj.item != Item::Stone || obj.matter.iron>0 || obj.matter.slag>0 || obj.shape.v.len()>12288)
            && crate::fracture::loose(w,&at,&obj,&hit,load.area) {return}
        if obj.item == Item::Stone { return Self::strike_loose_stone(w, &hit, load, at, obj); }
        if obj.shape.tree_id != 0 && cells::kind(&obj)==cells::Kind::Wood && w.survival.replace(&at, None) {
            let f = &mut w.forest;
            hit.body = f.wood.len() as i32;
            hit.surface = Impact::Tree;
            f.wood.push(Downwood { shape: obj.shape.clone(), pose: at.pose, grams: obj.grams, id: obj.id, record: Some(obj), resting: true, ..Default::default() });
            f.rebuild(true);
            w.actions.edge.load_wood(&mut hit);
            if f.impact(&hit) { w.actions.flash_for(f.feedback.clone(), 1.2); }
            else { f.rebuild(true); }
            w.actions.sound(Cue::Chop);
        } else if load.normal > 0.1 && (at.embedded || Self::budges(&obj, &hit, load.normal * 0.14)) && w.survival.replace(&at, None) {
            Self::loosen(w, &obj, &at.pose, &hit, load.normal * 0.14);
            w.actions.sound(Cue::Knock);
        }
    }
    /// Wear a hand gripped object. False if it came apart.
    fn wear(w: &mut World, impact: &WoodImpact) -> bool {
        let (own, bag) = (&mut w.actions, &mut w.survival.inv);
        let Some(old) = bag.find(own.held) else { return false };
        let energy = impact.energy;
        let mut worn = (*old).clone();
        worn.wear = min(PI, worn.wear + 0.0004 * energy);
        if old.joint_limit > 0. {
            let strain = energy * distance(old.anchor, impact.tool_point) * 1.5;
            worn.joint_load += strain;
            for part in &mut worn.parts { crate::fracture::fray(part, strain / old.joint_limit); }
            if worn.joint_load + energy * 4. > old.joint_limit && bag.exchange(&[old.clone()], &worn.parts) {
                Self::equip(w, Item::Count);
                w.actions.flash("Binding slipped / parts released");
                return false;
            }
        }
        let worn = Arc::new(worn);
        if bag.update_tool(&old, &worn) { own.edge.grasp(&worn, own.motion, own.grip, own.quarter); }
        true
    }
    pub fn strike(w: &mut World, e: Eye, start: f32, end: f32) {
        if !w.actions.in_contact(start, end) || !w.survival.inv.has(w.actions.held, 1) { return; }
        let previous = w.actions.previous_eye;
        let from = stroke_pose(previous, &w.actions.edge, start, 0., 0.);
        let to = stroke_pose(e, &w.actions.edge, end, 0., 0.);
        let impact = Self::sweep(w, &from, &to, (end - start) * Self::PERIOD);
        if !impact.valid() { return; }
        w.actions.impact_phase = blend(start, end, impact.fraction);
        w.actions.impact_eye = Self::interpolate(previous, e, impact.fraction);
        w.actions.hit = true;
        Self::resolve_hit(w, impact);
    }
    pub(crate) fn sweep(w: &mut World, from: &StrikePose, to: &StrikePose, dt: f32) -> WoodImpact {
        // Lend the edge out. Its samples are too many to copy on each tick.
        let edge = std::mem::take(&mut w.actions.edge);
        let mut impact = sweep_edge(w, &edge, from, to, dt, true);
        w.sweep_people(&edge,from,to,dt,true,&mut impact);
        w.sweep_plants(&edge, &from.frame, &to.frame, dt, &mut impact, true);
        if edge.hard && edge.cutting > 0.08 {
            w.meadow.slice(&w.bed, &edge, &from.frame, &to.frame, dt, if impact.valid() { impact.fraction } else { 1. });
        }
        w.actions.edge = edge;
        impact
    }
    pub(crate) fn resolve_hit(w: &mut World, mut impact: WoodImpact) {
        let held = w.actions.held;
        if w.body.active {
            let grip = w.body.grip(1);
            impact.energy *= sq(grip);
            impact.momentum *= grip;
        }
        let own = &mut w.actions;
        w.events.push(serde_json::json!({"event":"strike","surface":format!("{:?}",impact.surface),
            "point":crate::observe::xyz(impact.point),"energy_J":impact.energy,"tool":own.edge.tool}));
        if own.motion != Motion::Standard {
            impact.stone = !own.edge.hard;
            if !Self::wear(w, &impact) { return; }
            impact.energy *= 0.95;
        }
        if impact.surface==Impact::Person {w.injure(&impact);w.actions.sound(Cue::Impact);return}
        let load = EdgeContact::new(&w.actions.edge, &impact, held);
        match impact.surface {
            Impact::Fragment => {crate::fracture::fragment(w,&impact,load.area);return}
            Impact::Source => return Self::resource_strike(w, impact, &load),
            Impact::Rock if impact.material == STONE => {
                let change = w.strike_stone(&StoneStrike { face: impact.face, point: impact.point, motion: impact.motion, energy: impact.energy, area: load.area, driver: load.driver });
                let chip = Self::abrade(w, &load, &impact, change.hardness, load.normal - change.work);
                w.actions.sound(Cue::Stone);
                let loose = change.milligrams as f32 * 0.001;
                let text = if chip != 0 { format!("Stone   {loose:.2} g loose     Edge   {:.2} g chipped", chip as f32 * 0.001) }
                    else if change.changed() { format!("Stone   {loose:.2} g loose     {:.1} mm deep", change.depth * 1000.) }
                    else if w.stone_damage.rocks.iter().any(|r| r.source == change.source && r.propagating()) { "Stone splitting".into() }
                    else if change.work > 0. { "Stone cracked".into() } else { "Glancing blow".into() };
                return w.actions.flash_for(text, 1.3);
            }
            Impact::Machine => {
                let spent = crate::machines::Machines::struck(w, &impact, load.area);
                let hardness = crate::materials::STEEL_BAR.hardness;
                Self::abrade(w, &load, &impact, hardness, load.normal - spent);
                return w.actions.sound(Cue::Stone);
            }
            Impact::Soil => {
                let strike = TimberStrike { point: impact.point, normal: impact.normal, joules: load.normal, impulse: impact.momentum, ..Default::default() };
                let amount = press_soil(&mut w.bed, &strike, load.area, impact.edge.xz() * impact.span);
                if amount != 0 {
                    w.bed.update_meshes();
                    w.actions.flash_for(format!("Soil   {} ml displaced", amount / 1000), 0.85);
                }
                return w.actions.sound(Cue::Gravel);
            }
            _ => {}
        }
        if impact.material == STONE { Self::abrade(w, &load, &impact, 4.1e7, load.normal * 0.085); }
        else { w.actions.edge.load_wood(&mut impact); }
        match impact.surface {
            Impact::House => {
                if Housing::impact(w, &impact) {
                    w.actions.flash_for(w.housing.feedback.clone(), 1.35);
                    w.update_cover();
                }
                w.actions.sound(if impact.material == STONE { Cue::Stone } else { Cue::Chop });
            }
            Impact::Basket => {
                if Storage::impact(w, &impact, |w, obj, pose, energy| Self::loosen(w, &obj, &pose, &impact, energy)) {
                    w.actions.flash_for(w.storage.feedback.clone(), 1.3);
                }
                w.actions.sound(Cue::Knock);
            }
            Impact::Tree if w.forest.impact(&impact) => {
                let d = &w.forest.last;
                w.events.push(serde_json::json!({"event":"wood","tree":d.tree,"body":d.body,"failed_bonds":d.failed,
                    "cells":d.removed,"released":d.released,"work_J":d.energy,"grams":d.grams}));
                let own = &mut w.actions;
                own.sound(Cue::Chop);
                if w.forest.last.released {
                    own.repeating = false;
                    if impact.tree >= 0 && w.forest.trees[impact.tree as usize].falling() { own.sound(Cue::Fall); }
                }
                own.flash_for(w.forest.feedback.clone(), 1.2);
            }
            _ => w.actions.sound(Cue::Knock),
        }
    }
    pub fn hint_body(w: &World, e: Eye, target: &mut HintTargets) -> i32 {
        if target.body == HintTargets::UNTESTED {
            // One contact ray answers all three questions: downed body,
            // standing trunk and distance to the surface of a fresh notch.
            target.sight = w.forest.sight(e);
            target.body = Self::downed_at(w, e, &target.sight).body;
        }
        target.body
    }
    pub fn hint_resource(w: &World, e: Eye, target: &mut HintTargets) -> i32 {
        if target.resource == HintTargets::UNTESTED { target.resource = Self::resource(w, e); }
        target.resource
    }
    pub fn hint(w: &World, e: Eye, cached: Option<&mut HintTargets>) -> String {
        let (own, inv) = (&w.actions, &w.survival.inv);
        let (empty, striking, drawing) = (!valid_item(own.held), own.striking(), own.drawing_tool());
        if let Some(job) = &w.limbing { return job.hint(); }
        if let Some(job) = &w.breaking { return job.hint(); }
        if w.housing.active { return String::new(); }
        if w.meadow.mower.equipped { return "Click   Rotor      J / K   Cut height".into(); }
        if w.tool.equipped && w.tool.load.volume() != 0 { return "Right hold   Pour      Shift   Throw".into(); }
        if let Some(i) = w.forest.debris.aimed_slab(e, Survival::REACH, |p| Self::visible(w, e, p)) {
            let key = if empty { "E" } else { "Shift+E" };
            return format!("{key}   Pick up stone   {:.1} g", w.forest.debris.chips[i].milligrams as f32 * 0.001);
        }
        if Self::embedded(w, e) >= 0 { return "E   Recover arrow".into(); }
        if w.body.active && drawing && w.body.draw() <= 0. { return "Cannot draw the bow".into(); }
        if w.arm.active && drawing && w.arm.limit() <= 0. { return "Right hand cannot hold the string".into(); }
        if empty && w.home.aimed(w, e) {
            if inv.hauled().is_some() { return "N   Deliver timber      X   Release".into(); }
            let act = if stock_count(&w.home.supplies, Item::Cord) != 0 { "E   Take cord" } else if w.home.feed.len() == 8 { "Spindle full" } else { "E   Load flax" };
            let deliver = if w.home.next(&w.housing).finished() { "" } else { "     N   Deliver" };
            return format!("{act}{deliver}     X   Pack up spindle");
        }
        if crate::joinery::station(w, e) { return "E   Use crafting bench".into(); }
        if Bloomery::aimed(w, e) { return format!("{}P   Tend the furnace", if w.industry.hearth.fuel() > 0 { "E   Pump the bellows     " } else { "" }); }
        if w.housing.door_near(e) { return "E   Swing door".into(); }
        if own.bow.drawing { return "Release   Shoot      Right click   Cancel".into(); }
        if let Some(heavy) = inv.hauled() { return format!("Hauling   {} kg     X   Release   B   Build", (heavy.grams + 500) / 1000); }
        let mut local = HintTargets::default();
        let target = cached.unwrap_or(&mut local);
        let index = Self::hint_body(w, e, target);
        if index >= 0 {
            let body = &w.forest.wood[index as usize];
            let timber = treeparts::measure(&body.shape);
            let mass = if body.grams < 1000 { format!("{} g", body.grams) } else { format!("{} kg", timber.mass.round() as i32) };
            if let Some(hold) = crate::limbing::Limbing::offer(w, index, target.sight.face) {
                return format!("E   {} {mass}     Hold E   {hold}     Click   Cut", if timber.mass > 7. || timber.length > 2.2 { "Haul" } else { "Take" });
            }
            if let Some(how) = crate::breaking::Breaking::offer(w, e, &target.sight) { return format!("E   {} {mass}     Hold E   {how}{}", if timber.mass > 7. || timber.length > 2.2 { "Haul" } else { "Take" }, if striking { "     Click   Cut" } else { "" }); }
            return format!("E   {}{mass}{}", if timber.mass > 7. || timber.length > 2.2 { "Haul wood   " } else { "Take wood   " }, if striking { "    Click   Cut here" } else { "" });
        }
        let id = Self::hint_resource(w, e, target);
        if id >= 0 && let Some(hold) = crate::limbing::Limbing::source_offer(w, e, id) {
            return format!("E   {}     Hold E   {hold}     Click   Cut", w.survival.hint(id));
        }
        if index < 0 && let Some(how) = crate::breaking::Breaking::offer(w, e, &target.sight) {
            let take = if id >= 0 { format!("E   {}     ", w.survival.hint(id)) } else { String::new() };
            return format!("{take}Hold E   {how}{}", if striking { "     Click   Strike" } else { "" });
        }
        let gated = id >= 0 && valid_item(w.survival.nodes[id as usize].tool);
        if gated && striking { return format!("Click   {}", w.survival.hint(id)); }
        if target.tree == HintTargets::UNTESTED { target.tree = Self::tree_at(w, e, &target.sight); }
        if target.tree >= 0 && striking {
            return if distance(target.sight.location, e.p) > 1.16 { "Move closer to reach the bark" } else { "Click   Strike here      Work around the notch" }.into();
        }
        if id >= 0 { return format!("{}{}", if gated { "" } else if empty { "Click   " } else { "E   " }, w.survival.hint(id)); }
        if empty && let Some(state) = crate::weathering::aimed(w, e) { return state; }
        if target.tree >= 0 && empty { "Bind a cutting tool" }
        else if w.tool.equipped { "Click   Dig" }
        else if own.motion != Motion::Standard { "Click   Use selected grip" }
        else if drawing { if Archery::projectile(inv).is_some() { "Hold   Draw bow" } else { "Craft arrows in your inventory" } }
        else if striking { "Click   Swing      Crouch to strike low" }
        else { "" }.into()
    }
    pub fn update(w: &mut World, eye: Eye, dt: f64) {
        const STEP: f64 = 1. / 120.;
        const TICK: f32 = STEP as f32;
        Self::mount(w);
        Self::follow_haul(w, eye);
        w.actions.here = eye;
        let start_eye = w.actions.previous_eye;
        let arm_start = if w.body.active { w.body.view } else { w.arm.view };
        let own = &mut w.actions;
        own.notice = max(0., own.notice - dt as f32);
        own.remainder += dt;
        let steps = ((own.remainder + 1.0e-9) / STEP) as i32;
        for substep in 1..=steps {
            let own = &mut w.actions;
            own.remainder -= STEP;
            let fraction = substep as f32 / steps as f32;
            if own.swing > 0. {
                let prev = own.swing / Self::PERIOD;
                own.swing += TICK;
                // Sweep from the last simulated hand pose even on a frame
                // where the player also stepped, crouched or turned.
                let now = Self::interpolate(start_eye, eye, fraction);
                if !own.hit {
                    let next = own.swing / Self::PERIOD;
                    Self::strike(w, now, prev, next);
                }
                let own = &mut w.actions;
                own.previous_eye = now;
                if own.swing >= Self::PERIOD {
                    own.swing = 0.;
                    if own.repeating { own.swing = 0.0001; own.sound(Cue::Swish); }
                    own.hit = false;
                }
            }
            if w.limbing.is_some() { crate::limbing::Limbing::tick(w, eye, TICK); }
            if w.breaking.is_some() { crate::breaking::Breaking::tick(w, eye, TICK); }
            if w.party.active!=crate::party::HOST {
                let view = if w.arm.active || w.body.active { Self::interpolate(arm_start, eye, fraction) } else { eye };
                Archery::animate_player(w, TICK, view);
                continue;
            }
            w.age += 1;
            w.forest.now = w.age;
            crate::nature::advance(w);
            if let Some(effect)=StoneDamage::advance(w) {
                w.stone_effect(&effect);
                w.actions.sound(Cue::Stone);
                w.actions.flash_for(format!("Stone split   {:.1} g loose",effect.milligrams as f32*0.001),1.5);
            }
            w.falling_contact(TICK);
            w.chip_contact(TICK);
            w.machine_contact(TICK);
            Forest::tick(w, TICK);
            w.finish_timber();
            Airborne::step(w, TICK);
            Archery::recheck(w);
            let flying = |w: &World| w.actions.bow.shafts.iter().filter(|s| s.impact == Impact::Flight).count();
            let before = flying(w);
            let view = if w.arm.active || w.body.active { Self::interpolate(arm_start, eye, fraction) } else { eye };
            Archery::step(w, TICK, view);
            if flying(w) < before { w.actions.sound(Cue::Impact); }
            if w.ordnance.pace == 1. { crate::ordnance::Ordnance::step(w, TICK); }
        }
    }
    pub fn retract(w: &World, e: Eye, phase: f32, time: f32) -> f32 {
        // Tuck the head back near an obstruction while carrying the tool.
        // Only the idle portion moves. The active swept pose is unchanged.
        if (0.28..=0.67).contains(&phase) { return 0.; }
        let edge = &w.actions.edge;
        let pose = stroke_pose(e, edge, 0., time, 0.);
        let half = pose.frame.y * (edge.width * 0.52);
        let mut back: f32 = 0.;
        for p in [pose.edge, pose.edge + half, pose.edge - half, pose.frame.point(edge.center * v3(0., 1., 1.))] {
            let d = distance(e.p, p);
            if d <= 0.08 { continue; }
            let mut pull = |q: V3| back = max(back, (d + 0.032 - distance(e.p, q)) / d);
            let mut q = V3::ZERO;
            if w.rock_index.trace(&w.props, e.p, p, &mut q) { pull(q); }
            if w.forest.index.trace(&w.forest.standing, e.p, p, &mut q) { pull(q); }
            if let Some(q) = w.housing.trace(e.p, p) { pull(q); }
        }
        clamp(back, 0., 0.66)
    }
    /// Everything the player holds, throws or wears, appended to `w.moving`.
    pub fn draw(w: &mut World, eye: Eye) {
        let mut mesh = std::mem::take(&mut w.moving);
        w.body.suit(w.build_of(w.party.active));
        w.body.hold = Self::draw_into(w, eye, &mut mesh);
        if w.body.active {
            let mut care = Mesh::default();
            w.body.draw_care(&mut care);
            // Cloth has no inside to show, so it only ends at the plane.
            if let Some(plane) = w.opens(&w.body, w.party.active == 0) { care = crate::slicing::part(&care, plane, false, f32::INFINITY, |_, _, a, b| a / (a - b)).back; }
            mesh.v.append(&mut care.v);
        }
        else {
            for (i, hold) in w.body.hold.iter().enumerate() {
                if let Some(h) = hold { gear::grasp(&mut mesh, w.body.build, eye, h, i == 0); }
            }
        }
        w.moving = mesh;
    }
    /// Draw what is held and in flight. Returns how each hand holds its tool.
    fn draw_into(w: &World, eye: Eye, mesh: &mut Mesh) -> [Option<crate::skin::Hold>; 2] {
        let (own, inv, time) = (&w.actions, &w.survival.inv, w.meadow.clock);
        let (striking, drawing) = (own.striking(), own.drawing_tool());
        if w.party.active==0 {
            for s in &own.bow.shafts{
                if s.impact!=Impact::Person || w.person(s.patient).is_some(){gear::arrow(mesh,&s.object,s.point,unit(s.velocity));}
            }
        }
        if w.arm.active && !striking { gear::forearm(mesh, &w.arm); }
        if let Some(s) = &w.sitter { s.draw(mesh); }
        if let Some(b) = &w.bench { b.draw(w.look, mesh); }
        if w.body.active { anatomy::Figure::new(mesh, &w.body).moving(w.opens(&w.body, w.party.active == 0)); }
        if w.party.active==0 {own.airborne.draw(mesh, w.look);}
        own.haul.draw(mesh, inv, w.look);
        if w.carving.active() {
            return w.carving.draw(mesh, inv, w.carving.view(eye));
        }
        let Some(tool) = inv.find(own.held) else { return [None; 2] };
        if drawing && (!w.body.inspect || own.bow.drawing) && (!w.body.active || w.body.grip(0) > 0.01) {
            let arrow = if own.bow.recoil < 0.42 { Archery::projectile(inv) } else { None };
            gear::bow(mesh, w.body.build, eye, &tool, own.bow.draw, own.bow.recoil, time, arrow.as_ref(), w.arm.active || w.body.active, !w.body.active);
        }
        if striking && w.body.active && w.body.physics.falling {
            // The tool goes down in the hand that held it.
            let mut f = crate::skin::Skin::dropped(&w.body, 1);
            let at = f.origin;
            f.origin -= f.direction(own.edge.grip);
            shaping::rigid(mesh, &tool.shape, &f);
            return [None, Some(crate::skin::Hold { at, along: f.y, palm: f.x, back: f.z })];
        }
        if striking && !w.body.inspect {
            if let Some(p) = w.limbing.as_ref().and_then(|job| job.pose(eye, &own.edge)) {
                shaping::rigid(mesh, &tool.shape, &p.frame);
                return [None, Some(gear::hold(eye, p.hand, p.frame.y, false))];
            }
            let display = if own.hit { Self::interpolate(own.impact_eye, eye, smooth(0.54, 0.84, own.swing / Self::PERIOD)) } else { eye };
            let phase = own.display_phase();
            return [None, Some(gear::stone_tool(mesh, display, &tool, &own.edge, phase, time, Self::retract(w, display, phase, time)))];
        }
        [None; 2]
    }
}
