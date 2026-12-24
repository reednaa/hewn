pub use crate::mesh::*;
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Hash)]
#[repr(u8)]
pub enum Item { Stick, Log, Stone, Assembly, Fibre, Cord, Bow, Arrow, Axe, Pick, Spade, Pack, #[default] Count }
impl Item {
    pub const ALL: [Item; ITEM_COUNT] = [Item::Stick, Item::Log, Item::Stone, Item::Assembly, Item::Fibre, Item::Cord,
        Item::Bow, Item::Arrow, Item::Axe, Item::Pick, Item::Spade, Item::Pack];
    /// Any value from `Stick` to `Count`.
    #[inline] pub fn from_index(i: u32) -> Option<Item> {
        if i as usize == ITEM_COUNT { Some(Item::Count) } else { Self::ALL.get(i as usize).copied() }
    }
}
pub const ITEM_COUNT: usize = Item::Count as usize;
/// The shaft guides are measured either side of the original branch axis.
pub const SHAFT_CUT_RATIO: f32 = 0.147;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Stack { pub item: Item, pub count: i32 }
impl Stack { #[inline] pub const fn new(item: Item, count: i32) -> Stack { Stack { item, count } } }
pub type Cost = Vec<Stack>;

pub const ITEM_NAMES: [&str; ITEM_COUNT] = ["Stick", "Log", "Stone", "Assembly", "Fibre", "Cord", "Bow", "Arrow", "Axe", "Pick", "Spade", "Pack"];
#[inline] pub const fn valid_item(item: Item) -> bool { (item as usize) < ITEM_COUNT }
#[inline] pub const fn item_name(item: Item) -> &'static str { if valid_item(item) { ITEM_NAMES[item as usize] } else { "Hands" } }
pub fn item_label(item: Item, count: i32) -> String {
    let mut name = item_name(item).to_string();
    if count != 1 && item != Item::Fibre && item != Item::Cord && valid_item(item) { name.push('s'); }
    name
}

/// Never null. An absent object is `Option<ArtifactRef>`.
pub type ArtifactRef = Arc<Artifact>;
pub type Stock = Vec<ArtifactRef>;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Crack { pub atom: i32, pub joules: f32 }
/// Keep a flake's original geometry in its own coordinates. Reworking the
/// edge changes only the exposed atoms. Disassembling a tool returns this
/// same flake with its lost atoms and any partially cracked bonds.
#[derive(Clone, Debug, Default)]
pub struct MineralState {
    pub original: Mesh,
    pub initial_mg: i32,
    pub removed: Vec<i32>,
    pub cracks: Vec<Crack>,
}

/// Material fractions are measured in milligrams, independent of the name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Composition { pub ore: i64, pub iron: i64, pub carbon: i64, pub slag: i64, pub temperature: f32 }
impl Default for Composition {
    fn default() -> Self { Composition { ore: 0, iron: 0, carbon: 0, slag: 0, temperature: 20. } }
}
impl Composition {
    pub fn valid(&self, mass: i64) -> bool {
        for n in self.fields() { if n < 0 || n > mass { return false; } }
        self.ore.saturating_add(self.iron).saturating_add(self.carbon).saturating_add(self.slag) <= mass
            && self.temperature >= -273.15 && self.temperature <= 2500.
    }
    /// Ore, iron, carbon and slag in archive order.
    #[inline] pub fn fields(&self) -> [i64; 4] { [self.ore, self.iron, self.carbon, self.slag] }
    #[inline] pub fn fields_mut(&mut self) -> [&mut i64; 4] { [&mut self.ore, &mut self.iron, &mut self.carbon, &mut self.slag] }
}

/// The shape produced by a completed operation, independent of player names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Form { #[default] Raw, Axe, Knife, Pick, Hammer, Point, Bench, Board, Door, Wattle, Thatch, Book, Bandage, Splint }
impl Form {
    pub const ALL: [Self; 14] = [Self::Raw, Self::Axe, Self::Knife, Self::Pick, Self::Hammer, Self::Point,
        Self::Bench, Self::Board, Self::Door, Self::Wattle, Self::Thatch, Self::Book, Self::Bandage, Self::Splint];
    pub const HEADS: [Self; 5] = [Self::Axe, Self::Knife, Self::Pick, Self::Hammer, Self::Point];
    pub fn label(self) -> &'static str {
        ["Raw", "Axe", "Knife", "Pick", "Hammer", "Arrowhead", "Crafting bench", "Board", "Door", "Wattle", "Thatch", "Logbook", "Bandage", "Splint"][self as usize]
    }
}

/// Artifact references are immutable snapshots. The origin is at the midpoint. +Y follows
/// the length, +X points right and +Z points toward the viewer. Curve is the
/// signed midpoint displacement in metres. Flex ranges from 0 (stiff) to 1.
#[derive(Clone, Debug, Default)]
pub struct Artifact {
    pub fracture: crate::fracture::FractureState,
    pub form: Form,
    pub pages: Option<Box<crate::logbook::Pages>>,
    /// Number of completed strikes on an unfinished stone.
    pub passes: u8,
    pub matter: Composition,
    pub name: String,
    pub id: u64,
    pub item: Item,
    pub grams: i32,
    pub seed: u32,
    /// Locate recentered fragments in their original material field.
    pub cell_seed: u32,
    pub cell_origin: V3, pub damage_normal: V3,
    pub length: f32, pub diameter: f32, pub flex: f32, pub curve: f32,
    pub shape: Mesh,
    pub parts: Stock,
    /// Consecutive ranges of the assembled surface and their original
    /// component poses. Flexible mounts describe a locally straight strand.
    pub mounts: Vec<crate::fracture::Mount>,
    pub extra_mg: i32,
    pub mineral_state: Option<Arc<MineralState>>,
    /// Provenance is independent from the objects owned by a joint.
    pub ancestors: Vec<u64>,
    pub mineral_origin: u64,
    pub source_cells: Vec<i32>,
    /// Original grain centres, in the same local frame as the skin.
    pub source_sites: Vec<V3>,
    pub wear: f32, pub damage_work: f32,
    pub grip: V3, pub anchor: V3, pub offset: V3, pub angles: V3,
    pub joint_limit: f32, pub joint_load: f32,
}
impl Artifact {
    pub fn depth(&self) -> i32 { self.parts.iter().map(|p| p.depth() + 1).max().unwrap_or(0) }
    #[inline] pub fn milligrams(&self) -> i64 { self.grams as i64 * 1000 + self.extra_mg as i64 }
    #[inline] pub fn set_mass(&mut self, value: i64) { self.grams = (value / 1000) as i32; self.extra_mg = (value % 1000) as i32; }
    #[inline] pub fn original(&self) -> &Mesh { self.mineral_state.as_ref().map_or(&self.shape, |s| &s.original) }
    pub fn edge_loss(&self) -> i32 {
        if let Some(s) = &self.mineral_state { return (s.initial_mg as i64 - self.milligrams()) as i32; }
        self.parts.iter().filter(|p| p.item == Item::Stone || p.item == Item::Assembly).map(|p| p.edge_loss()).sum()
    }
}

/// Split each constituent in sequence from the unassigned mass. Rounding the
/// cumulative share keeps both products bounded by their own measured weights.
pub fn partition(left: &mut Composition, mut mass: i64, mut take: i64) -> Composition {
    let mut part = Composition { temperature: left.temperature, ..Default::default() };
    for (from, to) in left.fields_mut().into_iter().zip(part.fields_mut()) {
        let amount = *from;
        let share = if mass != 0 { (take as f64 * amount as f64 / mass as f64).round() as i64 } else { 0 };
        *to = share;
        *from -= share;
        mass -= amount;
        take -= share;
    }
    part
}
pub fn specimen_name(a: &Artifact) -> String {
    if !a.name.is_empty() { return a.name.clone(); }
    if a.form != Form::Raw {
        if a.passes != 0 { return format!("Unfinished {}", a.form.label().to_lowercase()); }
        if Form::HEADS.contains(&a.form) && a.item == Item::Stone {
            return if a.form == Form::Point { "Arrowhead".into() } else { format!("{} head", a.form.label()) };
        }
        return a.form.label().into();
    }
    if a.matter.iron != 0 { return if a.matter.temperature >= 640. { "Hot iron" } else { "Iron" }.into(); }
    if a.matter.ore != 0 { return if a.matter.slag != 0 { "Cinder" } else { "Iron ore" }.into(); }
    if a.matter.carbon != 0 { return "Charcoal".into(); }
    if a.matter.slag != 0 { return "Slag".into(); }
    if a.item == Item::Assembly && a.parts.len() > 1 && a.parts[1].item == Item::Stone {
        return if a.parts[1].matter.iron != 0 { "Mounted iron" } else { "Mounted stone" }.into();
    }
    if matches!(a.item, Item::Stick | Item::Log) { return "Wood".into(); }
    item_name(a.item).into()
}

/// Deterministic child identities. The same split of the same parent after a
/// reload gets the same identity. The seed for a surface is separate.
#[inline] pub const fn specimen_id(origin: u64, split: u32) -> u64 {
    let mut x = origin.wrapping_add(0x9e3779b97f4a7c15u64.wrapping_mul(split as u64 + 1));
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^= x >> 31;
    if x != 0 { x } else { 1 }
}

pub fn valid_artifact(a: &Artifact) -> bool {
    a.id != 0 && valid_item(a.item) && a.matter.valid(a.milligrams()) && a.grams >= 0 && a.milligrams() > 0
        && a.extra_mg >= 0 && a.extra_mg < 1000 && !a.shape.v.is_empty() && a.shape.v.len() % 3 == 0
        && a.length.is_finite() && a.length >= 0. && a.diameter.is_finite() && a.diameter >= 0.
        && a.curve.is_finite() && a.flex.is_finite()
        && a.source_sites.len() == a.source_cells.len()
}
pub fn stock_milligrams(objects: &[ArtifactRef]) -> i64 {
    let mut total = 0i64;
    for a in objects {
        if a.grams < 0 || a.milligrams() <= 0 || a.extra_mg < 0 || a.extra_mg >= 1000 { return i64::MAX; }
        match total.checked_add(a.milligrams()) { Some(t) => total = t, None => return i64::MAX }
    }
    total
}
pub fn stock_grams(objects: &[ArtifactRef]) -> i32 { (stock_milligrams(objects) / 1000).min(i32::MAX as i64) as i32 }
pub fn stock_count(objects: &[ArtifactRef], item: Item) -> i32 { objects.iter().filter(|a| a.item == item).count() as i32 }
pub fn stock_cost(objects: &[ArtifactRef]) -> Cost {
    let mut counts = [0; ITEM_COUNT];
    for a in objects { if valid_item(a.item) { counts[a.item as usize] += 1; } }
    Item::ALL.iter().zip(counts).filter(|c| c.1 != 0).map(|(&item, count)| Stack { item, count }).collect()
}
pub fn contains_id(a: &Artifact, id: u64) -> bool {
    a.id == id || a.ancestors.contains(&id) || a.parts.iter().any(|p| contains_id(p, id))
}
pub fn overlaps(a: &Artifact, b: &Artifact) -> bool { contains_id(a, b.id) || contains_id(b, a.id) }

/// Refuse duplicate identities and direct re-use of a constituent alongside
/// its assembly. Siblings cut from the same original have their own identities.
pub fn append_stock(destination: &mut Stock, added: &[ArtifactRef]) -> bool {
    for (i, a) in added.iter().enumerate() {
        if !valid_artifact(a) || destination.iter().chain(&added[..i]).any(|b| overlaps(a, b)) { return false; }
    }
    destination.extend_from_slice(added);
    true
}

/// Extract in recipe order, keeping the current preference order for each
/// ingredient. Returns the selection and the remainder, or nothing if any
/// requirement is unmet.
pub fn split_stock(source: &[ArtifactRef], cost: &[Stack]) -> Option<(Stock, Stock)> {
    let mut selected = Stock::new();
    let mut used = vec![false; source.len()];
    for s in cost {
        if !valid_item(s.item) || s.count < 0 || s.count as usize > source.len() { return None; }
        let mut count = s.count;
        for (a, used) in source.iter().zip(&mut used) {
            if count == 0 { break; }
            if *used || a.item != s.item { continue; }
            *used = true;
            selected.push(a.clone());
            count -= 1;
        }
        if count != 0 { return None; }
    }
    let rest = source.iter().zip(&used).filter(|u| !u.1).map(|u| u.0.clone()).collect();
    Some((selected, rest))
}
