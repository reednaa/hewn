pub use crate::world::*;
use crate::error::{Error, FastMap, FastSet, Res};
use crate::matter::{LITRE, SUBSTANCES};
use crate::wood_grid::{WoodGrid, WOOD_PITCH};
use std::io::Read;
use std::path::Path;
use std::sync::Arc;

pub const VERSION: i32 = 27;
/// The last version in which nature left every change as it was.
const UNTENDED: i32 = 25;
/// Farther from the middle than the corner of any land.
const REACH: f32 = 1000.;
/// More soil, grass or wood than any world can hand to nature.
const LEDGER: i64 = 1 << 50;
/// The last version whose people had a rounded body without named parts.
const ROUNDED: i32 = 25;
/// The last version without a generator revision. Its worlds are all faceted.
const UNREVISED: i32 = 23;
/// The last version with two bits for the species of wood.
const FOUR_SPECIES: i32 = 24;
pub type Bytes = Vec<u8>;
pub const MAX_SIZE: usize = 192 * 1024 * 1024;
/// Implicit wood columns and layers in one file, at 8 bytes each.
const MAX_COLUMNS: usize = 32 * 1024 * 1024;
pub const GENERATED_MAGIC: i32 = 0x48575631;
const GENERATED_FORMAT: i32 = 1;
const FOREARM: i32 = 0x41524d31;
const BODY: i32 = 0x424f4459;
const BLOOD: i32 = 0x424c4f44;
const PUMP: i32 = 0x50554d50;
#[track_caller]
pub fn check(ok: bool) -> Res {
    if ok { return Ok(()); }
    Err(Error(format!("Damaged or incompatible save at {}", std::panic::Location::caller().line())))
}
/// The seed of a save from a generated valley.
pub fn world_seed(bytes: &[u8]) -> Option<u64> {
    let head = bytes.first_chunk::<16>()?;
    (head[..4] == GENERATED_MAGIC.to_le_bytes()).then(|| u64::from_le_bytes(head[8..].try_into().unwrap()))
}
/// Version of a save and the generator revision its world was grown with,
/// without reading the world itself.
pub fn vintage(bytes: &[u8]) -> Option<(i32, i32)> {
    let start = if world_seed(bytes).is_some() { 20 } else { 4 };
    let word = |at: usize| bytes.get(at..at + 4).map(|b| i32::from_le_bytes(b.try_into().unwrap()));
    let version = word(start)?;
    Some((version, if version > UNREVISED { word(start + 4)? } else { WorldSpec::FACETED }))
}

/// A plain value in the save. Reading replaces it, writing appends it.
pub trait Value { fn archive(&mut self, ar: &mut Archive) -> Res; }
/// `fields!(ar; a.b, c, d)` archives each place in order.
#[macro_export]
macro_rules! fields { ($ar:expr; $($place:expr),* $(,)?) => { $( $crate::archive::Value::archive(&mut $place, $ar)?; )* }; }
pub use crate::fields;

macro_rules! numbers { ($($t:ty: $valid:expr),*) => { $(
    impl Value for $t {
        #[inline] fn archive(&mut self, ar: &mut Archive) -> Res {
            if !ar.reading { ar.out.extend_from_slice(&self.to_le_bytes()); return Ok(()); }
            *self = <$t>::from_le_bytes(ar.take()?);
            let valid: fn($t) -> bool = $valid;
            check(valid(*self))
        }
    }
)* }; }
numbers!(u8: |_| true, u16: |_| true, i32: |_| true, u32: |_| true, i64: |_| true, u64: |_| true,
    f32: |v| v.abs() < 1.0e8, f64: |v| v.abs() < 1.0e8);
/// Archive a value through its number in the save.
fn code<T: Copy>(ar: &mut Archive, value: &mut T, number: u8, parse: impl Fn(u8) -> Option<T>) -> Res {
    let mut n = number;
    fields!(ar; n);
    let Some(v) = parse(n) else { return check(false) };
    *value = v;
    Ok(())
}
impl Value for bool { fn archive(&mut self, ar: &mut Archive) -> Res { let n = *self as u8; code(ar, self, n, |n| (n <= 1).then_some(n == 1)) } }
impl Value for Item { fn archive(&mut self, ar: &mut Archive) -> Res { let n = *self as u8; code(ar, self, n, |n| Item::from_index(n as u32)) } }
impl Value for V2 { fn archive(&mut self, ar: &mut Archive) -> Res { fields!(ar; self.x, self.y); Ok(()) } }
impl Value for V3 { fn archive(&mut self, ar: &mut Archive) -> Res { fields!(ar; self.x, self.y, self.z); Ok(()) } }
impl Value for Eye { fn archive(&mut self, ar: &mut Archive) -> Res { fields!(ar; self.p, self.yaw, self.pitch, self.fov); Ok(()) } }
impl Value for shaping::Frame {
    fn archive(&mut self, ar: &mut Archive) -> Res {
        fields!(ar; self.origin, self.x, self.y, self.z);
        check(length(self.origin) < REACH && unit_length(self.x, 0.002) && unit_length(self.y, 0.002) && distance(cross(self.x, self.y), self.z) < 0.003)
    }
}
impl Value for Mix {
    fn archive(&mut self, ar: &mut Archive) -> Res {
        for amount in &mut self.amount { fields!(ar; *amount); check((0..1_000_000_000_000_000).contains(amount))?; }
        let sites = ar.sites();
        ar.list(&mut self.portions, 1000000, |ar, p| {
            fields!(ar; p.start, p.count, p.source, p.kind);
            check(p.source < sites as u32 && (p.kind as usize) < SUBSTANCES && p.count > 0 && p.start.checked_add(p.count).is_some())
        })?;
        check(self.accounted())
    }
}
fn unit_length(v: V3, tolerance: f32) -> bool { (length(v) - 1.).abs() < tolerance }
fn lens(eye: &Eye) -> bool { eye.fov > 15. && eye.fov < 145. }
fn within(values: &[f32], high: f32) -> bool { values.iter().all(|&f| (0. ..=high).contains(&f)) }
fn positive(values: &[f32]) -> bool { values.iter().all(|&f| f >= 0.) }

/// One schema for both directions. `reading` selects the direction, so a
/// field cannot be written and read in a different order.
#[derive(Default)]
pub struct Archive<'a> {
    pub src: &'a [u8],
    pub out: Bytes,
    pub cursor: usize,
    pub reading: bool,
    pub generated: bool,
    /// Size of the world that the archive describes.
    pub land: Extent,
    /// Whether that world grows in plots.
    plots: bool,
    /// Version of the file being read, when older than this build.
    import: Option<i32>,
    library: FastMap<u64, Option<ArtifactRef>>,
    held: FastSet<u64>,
    parents: FastSet<u64>,
    /// Depth and size of each object's graph of constituents.
    extent: FastMap<u64, (i32, usize)>,
    expanded: usize,
}
impl<'a> Archive<'a> {
    fn old_layout(&self)->bool {self.import.is_some_and(|v|v<22)}
    fn unrevised(&self) -> bool { self.import.is_some_and(|v| v <= UNREVISED) }
    fn rounded(&self) -> bool { self.import.is_some_and(|v| v <= ROUNDED) }
    fn old_fracture(&self)->bool {self.import==Some(18)}
    fn old_flag(&mut self)->Res{
        let mut legacy=false;
        fields!(self;legacy);
        if legacy{return Err(Error::new("This mineral uses a retired grid. The landscape was left unchanged."))}
        Ok(())
    }
    pub fn writer() -> Archive<'a> { Archive::default() }
    pub fn reader(src: &'a [u8]) -> Archive<'a> { Archive { src, reading: true, ..Self::writer() } }
    #[inline] fn take<const N: usize>(&mut self) -> Res<[u8; N]> { Ok(self.bytes(N)?.try_into().unwrap()) }
    #[inline] fn bytes(&mut self, n: usize) -> Res<&'a [u8]> {
        let rest = &self.src[self.cursor..];
        check(n <= rest.len())?;
        self.cursor += n;
        Ok(&rest[..n])
    }
    /// Number of soil addresses in this kind of world.
    fn sites(&self) -> i32 { if self.generated { self.land.sites() } else { Bed::COUNT } }
    pub fn value<T: Value>(&mut self, v: &mut T) -> Res { v.archive(self) }
    #[track_caller]
    pub fn expect(&mut self, reference: i32) -> Res {
        let mut read = reference;
        fields!(self; read);
        check(reference == read)
    }
    fn count(&mut self, len: usize, maximum: usize) -> Res<usize> {
        let mut count = len as u32;
        fields!(self; count);
        check(count as usize <= maximum)?;
        Ok(count as usize)
    }
    pub fn list<T: Default>(&mut self, a: &mut Vec<T>, maximum: usize, mut fields: impl FnMut(&mut Archive<'a>, &mut T) -> Res) -> Res {
        let count = self.count(a.len(), maximum)?;
        if self.reading {
            // Every row takes at least one byte. Refuse a corrupt count before allocating.
            check(count <= self.src.len() - self.cursor)?;
            a.resize_with(count, T::default);
        }
        a.iter_mut().try_for_each(|row| fields(self, row))
    }
    /// Preserve cell order (the first address identifies a fragment).
    /// A nonnegative word starts a run. A negative word appends that
    /// many consecutive addresses, without allocating a temporary list.
    pub(crate) fn addresses(&mut self, ids: &mut Vec<i32>, maximum: usize) -> Res {
        let n = self.count(ids.len(), maximum)?;
        if self.reading {
            ids.clear();
            while ids.len() < n {
                let mut v = 0i32;
                fields!(self; v);
                if v >= 0 { ids.push(v); continue; }
                let start = *ids.last().ok_or_else(|| Error::new("Missing start of cell range"))?;
                let count = v.unsigned_abs() as usize;
                check(count <= n - ids.len() && count <= (i32::MAX - start) as usize)?;
                ids.extend((1..=count as i32).map(|i| start + i));
            }
        } else {
            let mut i = 0;
            while i < n {
                let mut v = ids[i];
                check(v >= 0)?;
                fields!(self; v);
                i += 1;
                let first = i;
                while i < n && ids[i - 1].checked_add(1) == Some(ids[i]) { i += 1; }
                if i > first {
                    let mut count = -((i - first) as i32);
                    fields!(self; count);
                }
            }
        }
        Ok(())
    }
    fn values<T: Default + Value>(&mut self, a: &mut Vec<T>, maximum: usize) -> Res { self.list(a, maximum, |ar, v| v.archive(ar)) }
    pub fn pose(&mut self, p: &mut shaping::Frame) -> Res { p.archive(self) }

    fn guests(&mut self,w:&mut World)->Res {
        fields!(self;w.party.tick,w.party.hitch);
        check(w.party.tick<u64::MAX-10000000)?;
        let n=self.count(w.party.players.len(),64)?;
        if self.reading { w.party.players.resize_with(n,Default::default); }
        let mut ids=FastSet::default();
        for i in 0..n {
            let p=&mut w.party.players[i];
            fields!(self;p.id,p.agent,p.eye,p.book_clock);
            check(p.id!=0 && ids.insert(p.id) && lens(&p.eye) && length(p.eye.p)<REACH && p.eye.pitch.abs()<=1.58)?;
            let mut name=p.name.as_bytes().to_vec();
            self.values(&mut name,32)?;
            if self.reading {
                p.name=String::from_utf8(name).map_err(|_|Error::new("Invalid player name"))?;
                p.ui.survival=true;
                p.ui.bench.book=Some(Arc::new(work::starters()));
            }
            check(!p.name.is_empty() && !p.name.chars().any(char::is_control))?;
            let v=&mut p.walker;
            fields!(self;v.stride,v.step_distance,v.crouch,v.height,v.speed,v.brush_distance,v.airborne,v.right_foot,v.swimming,v.velocity);
            check(length(v.velocity)<200. && v.height.abs()<500. && v.speed.abs()<200.)?;
            w.as_player(i,|w,_|->Res{
                // Older saves do not say which body someone has.
                if self.reading { w.body.build = w.build_of(w.party.active); }
                self.human(&mut w.body)?;
                check(!w.body.practice)?;
                self.physiology(w)?;
                let t=&mut w.tool;
                fields!(self;t.load,t.strokes,t.ticks,t.random.seed,t.target,t.direction,t.remainder,t.resistance,t.progress,t.tilt,t.release,t.primitive,t.equipped);
                check(t.remainder.abs()<0.03 && t.progress>=-1. && t.progress<1.2 && (!t.equipped || t.primitive))?;
                self.equipment(w)?;
                self.pack(w)?;
                self.player_motion(w)?;
                self.notebook(&mut w.notebook)
            })?;
        }
        check(w.party.hitch==0 || ids.contains(&w.party.hitch))
    }
    fn soil(&mut self, w: &mut World) -> Res {
        let (b, tool) = (&mut w.bed, &mut w.tool);
        let before = if self.reading && !self.generated { Some(b.inventory()) } else { None };
        let limit = self.sites();
        let changed: Vec<i32> = if self.reading { Vec::new() } else if self.generated { b.modified.iter().copied().collect() } else {
            (0..Bed::COUNT).filter(|&i| { let c = &b.cells[i as usize]; c.initial != c.top + c.subsoil || c.loose.volume() != 0 }).collect()
        };
        let n = self.count(changed.len(), limit as usize)?;
        let mut id = -1;
        for i in 0..n {
            let mut next = changed.get(i).copied().unwrap_or(0);
            fields!(self; next);
            check(next > id && next < limit)?;
            id = next;
            let slot = if self.generated { b.activate(id) } else { id };
            let c = &mut b.cells[slot as usize];
            let (mut top, mut subsoil) = (c.top, c.subsoil);
            fields!(self; top, subsoil, c.loose);
            if self.reading {
                check(top >= 0 && top <= c.top && subsoil >= 0 && subsoil <= c.subsoil && c.loose.volume() < 500_000_000)?;
                c.top = top;
                c.subsoil = subsoil;
                b.touch(slot);
            }
        }
        if self.import.is_none_or(|v| v > UNTENDED) { for n in &mut b.nature { fields!(self; *n); check((-LEDGER..LEDGER).contains(n))?; } }
        let mut active: Vec<i32> = if self.generated { b.active.iter().map(|&i| b.cells[i as usize].source as i32).collect() } else { b.active.clone() };
        // Activation grows a column, so refuse a repeated source before that.
        let mut seen = FastSet::default();
        self.list(&mut active, limit as usize, |ar, source| { fields!(ar; *source); check((0..limit).contains(source) && seen.insert(*source)) })?;
        if self.reading {
            if self.generated { for i in &mut active { *i = b.activate(*i); } }
            check(b.set_active(active))?;
        }
        fields!(self; tool.load, tool.escaped, tool.strokes, tool.ticks, tool.random.seed, tool.target, tool.direction,
            tool.remainder, tool.resistance, tool.progress, tool.tilt, tool.release, tool.primitive, tool.equipped);
        check(tool.strokes >= 0 && (0..2000000000).contains(&tool.ticks) && tool.remainder.abs() < 0.03 && tool.load.volume() <= tool.capacity
            && tool.progress >= -1. && tool.progress < 1.2 && within(&[tool.tilt], 1.))?;
        self.list(&mut tool.parcels, 10000, |ar, p| {
            fields!(ar; p.p, p.v, p.rotation, p.matter, p.radius, p.age, p.bounces, p.seed);
            check(within(&[p.age], 6.) && p.radius >= 0. && p.radius < 1. && (0..=1).contains(&p.bounces) && p.matter.volume() < LITRE)
        })?;
        let mut carried = tool.inventory();
        for p in &w.party.players {carried+=&p.tool.load;}
        if self.reading {
            b.update_meshes();
            if let Some(before) = before { check((0..SUBSTANCES).all(|k| b.inventory().amount[k] + carried.amount[k] + b.nature[k] == before.amount[k]))?; }
        }
        check(b.conserved(&carried))
    }
    pub fn meadow(&mut self, w: &mut World) -> Res {
        let m = &mut w.meadow;
        self.expect(m.stems.len() as i32)?;
        let before = self.reading.then(|| m.total());
        fields!(self; m.clock, m.remainder, m.random.seed, m.cuts, m.mower.clearance, m.mower.equipped);
        check((0..=1000000).contains(&m.cuts) && m.clock >= 0. && m.remainder.abs() < 0.02 && (0.04..=0.24).contains(&m.mower.clearance))?;
        if self.import.is_none_or(|v| v > UNTENDED) { fields!(self; m.withered); check((-LEDGER..LEDGER).contains(&m.withered))?; }
        for cut in &mut m.retained { fields!(self; *cut); check(within(&[*cut], 1.))?; }
        m.archive(self)?;
        let stems = m.stems.len() as i32;
        for (group, limit) in [(&mut m.airborne, 100000), (&mut m.outside, 1000000), (&mut m.settled, 1000000)] {
            self.list(group, limit, |ar, c| {
                fields!(ar; c.source, c.lo, c.hi, c.p, c.velocity, c.axis, c.spin, c.age);
                c.archive(ar)?;
                check((0..stems).contains(&c.source) && c.lo >= 0. && c.lo <= c.hi && c.hi <= 1.)
            })?;
        }
        check(m.conserved())?;
        if let Some(before) = before {
            m.restored(&w.bed);
            check(m.total() == before)?;
        }
        Ok(())
    }
    pub fn geometry(&mut self, m: &mut Mesh) -> Res {
        let mut count = m.v.len() as u32;
        fields!(self; m.tree_id, count);
        check(count != 0 && count % 3 == 0 && count < 4000000)?;
        let n = size_of::<Vertex>() * count as usize;
        if self.reading {
            m.v.clear();
            m.v.extend(self.bytes(n)?.as_chunks::<24>().0.iter().map(|row| {
                let word = |k: usize| u32::from_le_bytes(row[4 * k..4 * k + 4].try_into().unwrap());
                Vertex { x: f32::from_bits(word(0)), y: f32::from_bits(word(1)), z: f32::from_bits(word(2)), albedo: word(3), normal: word(4), attrs: word(5) }
            }));
            if self.import.is_some_and(|v| v <= FOUR_SPECIES) { m.v.iter_mut().for_each(Vertex::repack); }
            // A NaN fails the comparison as well.
            check(m.v.iter().all(|v| length_squared(v.pos()) < 4.0e6 && v.attrs & 255 <= LOOSE))?;
        } else {
            check(n + self.out.len() < MAX_SIZE)?;
            self.out.extend_from_slice(crate::mesh::vertex_bytes(&m.v));
        }
        self.list(&mut m.limbs, (count as usize / 3).min(65536), |ar, l| {
            let mut role = l.role as u32;
            fields!(ar; l.a, l.b, l.r0, l.r1, l.u0, l.u1, l.attach, l.parent, l.uid, l.first, l.count,
                l.sides, l.grams, l.extra_mg, l.faces, l.quads, l.net_volume, role);
            check(l.grams <= 10000000)?;
            let Some(role) = TreeRole::from_index(role) else { return check(false) };
            l.role = role;
            Ok(())
        })?;
        check(if m.tree_id != 0 { treeparts::valid(m) } else { m.limbs.is_empty() })?;
        let mut uids = FastSet::default();
        let limbs = &m.limbs;
        self.list(&mut m.grids, limbs.len(), |ar, g| {
            ar.grid(g)?;
            check(uids.insert(g.uid) && limbs.iter().any(|l| l.uid == g.uid && l.role != TreeRole::Foliage))
        })?;
        if !self.unrevised() { crate::scars::archive(self, m)?; }
        if self.import.is_none_or(|v| v > FOUR_SPECIES) { fields!(self; m.decay); }
        Ok(())
    }
    /// Preserve the source taper and original addresses after a split.
    /// Recreate the implicit columns before restoring the excised atoms and
    /// individual broken bonds.
    fn grid(&mut self, g: &mut WoodGrid) -> Res {
        fields!(self; g.origin, g.x, g.y, g.z, g.pitch, g.nx, g.ny, g.nz, g.uid, g.grain);
        check(g.nx > 0 && g.nx <= 1025 && g.nz == g.nx && g.ny > 0 && g.ny < 65536 && g.pitch == WOOD_PITCH)?;
        check(unit_length(g.x, 0.003) && unit_length(g.y, 0.003) && distance(cross(g.x, g.y), g.z) < 0.003)?;
        let cells = g.layer() as usize * g.ny as usize;
        check(cells <= i32::MAX as usize)?;
        let (mut length, mut r0, mut r1, mut sides) = (0f32, 0f32, 0f32, 0i32);
        let (mut first, mut last) = (g.state.first, g.state.last);
        let mut changes = Vec::new();
        if !self.reading {
            check(g.state.base.is_some() && g.state.size() == cells && g.bonds.size() == cells)?;
            let t = g.state.profile();
            (length, r0, r1, sides) = (t.length, t.r0, t.r1, t.sides);
            g.changes(|id, bits| changes.push((id, bits)));
        }
        let mut count = changes.len() as u32;
        fields!(self; length, r0, r1, sides, first, last, count);
        check(length > 0. && length < 400. && r0 > 0. && r1 >= 0. && max(r0, r1) < 4. && (3..=16).contains(&sides))?;
        check(0 <= first && first < last && last <= g.ny && count as usize <= cells)?;
        check(g.ny == (length / g.pitch).ceil() as i32 && g.nx == 2 * (max(r0, r1) / g.pitch).ceil() as i32 + 1)?;
        if !self.reading {
            check(self.out.len() + changes.len() * 5 < MAX_SIZE)?;
            for (id, bits) in &mut changes { fields!(self; *id, *bits); }
            return Ok(());
        }
        check(self.cursor + count as usize * 5 <= self.src.len())?;
        // The implicit columns take far more memory than their record.
        self.expanded += g.layer() as usize + 2 * g.ny as usize;
        check(self.expanded <= MAX_COLUMNS)?;
        g.initialize(length, r0, r1, sides);
        g.mask(first, last);
        let mut previous = -1;
        for _ in 0..count {
            let (mut id, mut bits) = (0i32, 0u8);
            fields!(self; id, bits);
            check(id > previous && (id as usize) < cells && g.solid(id) && bits >= 1 && bits <= 17)?;
            previous = id;
            if bits >= 16 { check(g.erase(id, bits == 16))?; } else {
                for axis in (0..4).filter(|axis| bits & (1 << axis) != 0) { check(g.sever(id, axis))?; }
            }
        }
        Ok(())
    }
    /// A reference can occur many times in the history of a split. Exactly
    /// one object definition is written for each identity. Parent references
    /// cannot also occur as independent objects in any live location. `None`
    /// is only valid while reading.
    pub fn specimen(&mut self, entry: &mut Option<ArtifactRef>) -> Res { self.nested(entry, 0) }
    fn nested(&mut self, entry: &mut Option<ArtifactRef>, depth: i32) -> Res {
        let mut id = entry.as_ref().map_or(0, |a| a.id);
        fields!(self; id);
        check(id != 0 && depth < 32)?;
        if depth == 0 { check(self.held.insert(id))?; } else { self.parents.insert(id); }
        if let Some(known) = self.library.get(&id) {
            let Some(known) = known else { return check(false) };
            if self.reading { *entry = Some(known.clone()); return Ok(()); }
            return check(entry.as_ref().is_some_and(|a| Arc::ptr_eq(a, known)));
        }
        self.library.insert(id, None);
        let mut a = if self.reading { Artifact::default() } else { (**entry.as_ref().unwrap()).clone() };
        a.id = id;
        fields!(self; a.item, a.grams, a.seed, a.length, a.diameter, a.flex, a.curve);
        check(valid_item(a.item) && (0..=10000000).contains(&a.grams) && a.length >= 0. && a.length < 100. && a.diameter >= 0. && a.diameter < 50. && within(&[a.flex], 1.))?;
        fields!(self; a.extra_mg);
        let n = a.form as u8;
        code(self, &mut a.form, n, |i| Form::ALL.get(i as usize).copied())?;
        fields!(self; a.passes);
        if a.form == Form::Book {
            check(a.item == Item::Assembly)?;
            let p = a.pages.get_or_insert_with(Box::default);
            fields!(self; p.soaked, p.scorched, p.blood);
            check(within(&[p.soaked,p.scorched,p.blood],1.))?;
            self.list(&mut p.notes, 128, |ar, (pos, text)| {
                fields!(ar; *pos);
                let mut bytes = text.as_bytes().to_vec();
                ar.values(&mut bytes, 320)?;
                *text = String::from_utf8(bytes).map_err(|_| Error("Unreadable page".into()))?;
                check(length(*pos) <= REACH)
            })?;
        }
        check(a.passes < crate::handcraft::PASSES && (a.passes == 0 || (Form::HEADS.contains(&a.form) && a.item == Item::Stone)))?;
        fields!(self; a.cell_seed, a.cell_origin, a.damage_normal);
        check(length(a.cell_origin) < REACH && length(a.damage_normal) < 1.001)?;
        for amount in a.matter.fields_mut() { fields!(self; *amount); }
        fields!(self; a.matter.temperature);
        check(a.matter.valid(a.milligrams()))?;
        let mut name = std::mem::take(&mut a.name).into_bytes();
        self.list(&mut name, 96, |ar, c| { fields!(ar; *c); check(*c != 0) })?;
        a.name = String::from_utf8_lossy(&name).into_owned();
        while a.name.len() > 96 { a.name.pop(); }
        if !self.old_fracture(){crate::fracture::archive_state(&mut a.fracture, self)?;}
        self.list(&mut a.ancestors, 256, |ar, parent| { fields!(ar; *parent); check(*parent != 0 && *parent != id) })?;
        fields!(self; a.mineral_origin);
        self.addresses(&mut a.source_cells, 1000000)?;
        self.source_sites(&mut a.source_sites, a.source_cells.len())?;
        self.parents.extend(&a.ancestors);
        fields!(self; a.wear, a.damage_work, a.grip, a.anchor, a.offset, a.angles, a.joint_limit, a.joint_load);
        check(positive(&[a.wear, a.damage_work, a.joint_limit, a.joint_load]))?;
        let mut cracked = a.mineral_state.is_some();
        fields!(self; cracked);
        if cracked {
            check(a.item == Item::Stone)?;
            let mut h = a.mineral_state.take().map_or_else(MineralState::default, |h| (*h).clone());
            fields!(self; h.initial_mg);
            if self.old_layout(){self.old_flag()?;}
            check(h.initial_mg as i64 >= a.milligrams())?;
            self.geometry(&mut h.original)?;
            let rock = mineral::source(&h.original, h.original.v.len(), 0, a.seed as i32, Some(&a));
            let Some(rock) = rock else { return check(false) };
            check(rock.original.v.len() == h.original.v.len())?;
            let count = rock.count();
            let mut prev = -1;
            self.list(&mut h.removed, 100000, |ar, id| {
                fields!(ar; *id);
                check(*id > prev && (*id as i64) < count)?;
                prev = *id;
                Ok(())
            })?;
            let mut seen = FastSet::default();
            let removed = &h.removed;
            self.list(&mut h.cracks, 100000, |ar, c| {
                fields!(ar; c.atom, c.joules);
                check(c.atom >= 0 && (c.atom as i64) < count && c.joules > 0. && seen.insert(c.atom) && removed.binary_search(&c.atom).is_err())
            })?;
            a.mineral_state = Some(Arc::new(h));
        }
        self.geometry(&mut a.shape)?;
        let mut parts: Vec<_> = a.parts.drain(..).map(Some).collect();
        self.list(&mut parts, 256, |ar, input| ar.nested(input, depth + 1))?;
        a.parts = parts.into_iter().flatten().collect();
        if !self.old_fracture(){
        let mut first = 0;
        self.list(&mut a.mounts, 256, |ar, m| {
            fields!(ar; m.end, m.part, m.pose, m.flexible);
            check(m.end > first && m.end % 3 == 0 && m.end as usize <= a.shape.v.len() && (m.part as usize) < a.parts.len())?;
            first = m.end;
            Ok(())
        })?;
        }
        // Shared constituents make a short file describe a deep or wide graph.
        let (mut deep, mut wide) = (1, 1usize);
        for p in &a.parts {
            let &(d, n) = self.extent.get(&p.id).unwrap_or(&(0, 0));
            (deep, wide) = (deep.max(d + 1), wide.saturating_add(n));
        }
        check(deep <= 256 && wide <= 1_000_000)?;
        self.extent.insert(id, (deep, wide));
        check(valid_artifact(&a))?;
        let mass = a.milligrams();
        check(a.shape.tree_id == 0 || mass == treeparts::milligrams(&a.shape))?;
        check(match a.parts.len() { 0 => true, 1 => a.parts[0].milligrams() >= mass, _ => stock_milligrams(&a.parts) == mass })?;
        check(a.item != Item::Bow || workshop::profile(&a.parts).span > 0.)?;
        check(a.item != Item::Spade || stock_count(&a.parts, Item::Stone) == 2)?;
        if self.reading { *entry = Some(Arc::new(a)); }
        self.library.insert(id, entry.clone());
        Ok(())
    }
    pub fn stock(&mut self, items: &mut Stock, limit: usize) -> Res {
        let count = self.count(items.len(), limit)?;
        if !self.reading { return items.iter().try_for_each(|a| self.specimen(&mut Some(a.clone()))); }
        items.clear();
        for _ in 0..count {
            let mut entry = None;
            self.specimen(&mut entry)?;
            items.extend(entry);
        }
        Ok(())
    }
    /// The displaced foliage of one tree.
    fn leaves(&mut self, leaves: &mut FoliageContact, shape: &Mesh) -> Res {
        if self.reading { check(leaves.fit(shape) && !leaves.points.is_empty())?; }
        for p in &mut leaves.points {
            fields!(self; p.shift, p.velocity);
            check(length(p.shift) < 100. && length(p.velocity) < 500.)?;
        }
        Ok(())
    }
    fn woods(&mut self, w: &mut World) -> Res {
        let f = &mut w.forest;
        self.expect(f.trees.len() as i32)?;
        let i = &mut f.landing;
        fields!(self; f.cuts, f.chips.seed, i.stone_atoms, i.rock_impacts, i.displaced, i.peak_stone, i.peak_earth, i.point,
            i.branch_breaks, i.branch_bonds, i.peak_strain, i.peak_bend, i.break_point);
        check(i.stone_atoms >= 0 && i.rock_impacts >= 0 && i.displaced >= 0 && i.branch_breaks >= 0 && i.branch_bonds >= 0 && positive(&[i.peak_strain, i.peak_bend]))?;
        if self.import.is_none_or(|v| v > UNTENDED) { for n in &mut f.returned { fields!(self; *n); check((0..LEDGER).contains(n))?; } }
        for tree in &mut f.trees {
            let cut = &mut tree.cut;
            fields!(self; cut.removed, cut.direction, cut.pivot, cut.moving, cut.radius, cut.felled, cut.changed);
            check(cut.removed >= 0 && cut.radius >= 0. && cut.radius < 10. && !(cut.moving != 0 && cut.felled))?;
            check(cut.changed || (cut.removed == 0 && cut.moving == 0 && !cut.felled))?;
            if cut.changed {
                let expected = tree.shape.tree_id;
                self.geometry(&mut tree.shape)?;
                check(expected != 0 && tree.shape.tree_id == expected)?;
            }
            fields!(self; tree.stir);
            check(tree.stir >= 0. && tree.stir < 1.)?;
            if tree.stir > 0. { self.leaves(&mut tree.leaves, &tree.shape)?; }
        }
        let mut hinges = FastSet::default();
        if self.reading { f.wood.clear(); }
        let trees = &f.trees;
        self.list(&mut f.wood, 8192, |ar, body| {
            ar.downwood(body)?;
            check(body.hinge >= -1 && body.hinge < trees.len() as i32)?;
            if body.hinge < 0 { return Ok(()); }
            let tree = &trees[body.hinge as usize];
            check(tree.cut.moving == body.id && !body.resting && tree.shape.tree_id == body.shape.tree_id && hinges.insert(body.hinge))
        })?;
        check(f.trees.iter().enumerate().all(|(i, t)| t.falling() == hinges.contains(&(i as i32))))?;
        let natural = f.debris.natural;
        self.expect(natural as i32)?;
        let mut index = 0;
        self.list(&mut f.debris.chips, 500000, |ar, chip| {
            index += 1;
            ar.chip(chip, index <= natural)
        })?;
        check(f.debris.chips.len() >= natural)?;
        if self.reading {
            f.debris.rebuild();
            f.bed_revision = w.bed.revision;
            f.rebuild(true);
        }
        Ok(())
    }
    fn downwood(&mut self, body: &mut Downwood) -> Res {
        let mut carried = body.record.is_some();
        fields!(self; body.id, body.grams, body.hinge, body.resting, carried, body.pose);
        if self.plots { fields!(self; body.home); }
        if carried {
            self.specimen(&mut body.record)?;
            let record = body.record.as_ref().unwrap();
            if self.reading { body.shape = record.shape.clone(); }
            check(record.id == body.id && record.grams == body.grams)?;
        } else {
            check(body.id != 0 && self.held.insert(body.id))?;
            self.geometry(&mut body.shape)?;
        }
        check(body.shape.tree_id != 0 && body.grams > 0 && Downwood::weigh(&body.shape) == body.grams)?;
        let motion = &mut body.motion;
        if self.reading && !body.resting { check(motion.fit(&body.shape, body.grams))?; }
        fields!(self; motion.velocity, motion.omega, motion.quiet);
        if !self.unrevised() {
            fields!(self; motion.rest.center, motion.rest.tip, motion.rest.time);
            check((0. ..1.).contains(&motion.rest.time))?;
        }
        check(motion.quiet >= 0. && length(motion.velocity) < 500. && length(motion.omega) < 10000.)?;
        let branches = &mut motion.branches;
        let mut bent = !branches.bends.is_empty();
        fields!(self; bent);
        if bent {
            if self.reading { check(branches.fit(&body.shape) && !branches.bends.is_empty())?; }
            for b in &mut branches.bends {
                fields!(self; b.angle, b.rate);
                check(length(b.angle) < 4. && length(b.rate) < 10000.)?;
            }
            if self.reading { branches.refresh(); }
        }
        let mut flex = !body.leaves.points.is_empty();
        fields!(self; flex, body.stir);
        check(body.stir >= 0. && body.stir < 1. && (body.stir == 0. || flex))?;
        if flex { self.leaves(&mut body.leaves, &body.shape)?; }
        if body.hinge >= 0 {
            let b = &mut body.bridge;
            fields!(self; b.local, b.anchor, b.axis, b.angle);
            self.list(&mut b.ties, 500000, |ar, t| {
                fields!(ar; t.atom, t.lever, t.failure, t.force);
                check(t.atom >= 0 && t.lever > 0. && t.failure > 0. && t.force > 0.)
            })?;
            check(b.ties.is_empty() || unit_length(b.axis, 0.002))?;
        }
        Ok(())
    }
    fn source_sites(&mut self, sites: &mut Vec<V3>, count: usize) -> Res {
        if self.old_layout() && count!=0{
            return Err(Error::new("This save contains mineral fragments without recoverable grain positions. The original was left unchanged."))
        }
        if self.reading {
            check(count <= (self.src.len() - self.cursor) / 12)?;
            sites.resize(count, V3::ZERO);
        }
        check(sites.len() == count)?;
        for site in sites { fields!(self; *site); }
        Ok(())
    }
    fn chip(&mut self, chip: &mut WoodChip, natural: bool) -> Res {
        if natural {
            // Existing leaves are regenerated from their seed and keep
            // their exact original geometry. Only their motion can change.
            check(chip.foliage && chip.origin != 0 && chip.uid != 0)?;
            self.expect(chip.uid as i32)?;
            fields!(self; chip.settled, chip.age, chip.pose);
            if !chip.settled { fields!(self; chip.velocity, chip.omega); }
            else if self.reading { chip.velocity = V3::ZERO; chip.omega = V3::ZERO; }
            return check(chip.age >= 0.);
        }
        fields!(self; chip.origin, chip.uid, chip.milligrams, chip.velocity, chip.omega, chip.age, chip.settled, chip.foliage, chip.crushed, chip.mineral);
        if !self.old_fracture(){crate::fracture::archive_state(&mut chip.fracture, self)?;}
        if chip.mineral {
            for amount in chip.matter.fields_mut() { fields!(self; *amount); }
            fields!(self; chip.matter.temperature, chip.cell_seed, chip.cell_origin);
            check(length(chip.cell_origin) < REACH)?;
        }
        check(chip.origin != 0 && chip.milligrams > 0 && chip.age >= 0. && chip.matter.valid(chip.milligrams as i64))?;
        self.addresses(&mut chip.atoms, 1000000)?;
        check(!chip.atoms.is_empty())?;
        if chip.mineral && chip.cell_seed != 0 {
            self.source_sites(&mut chip.source_sites, chip.atoms.len())?;
        } else if self.reading {
            chip.source_sites.clear();
        } else {
            check(chip.source_sites.is_empty())?;
        }
        fields!(self; chip.pose);
        if self.import.is_none_or(|v| v > UNTENDED) { fields!(self; chip.buried); check((0. ..1.).contains(&chip.buried))?; }
        self.geometry(&mut chip.shape)
    }
    pub fn minerals(&mut self, w: &mut World) -> Res {
        self.list(&mut w.stone_damage.rocks, 100000, |ar, rock| {
            fields!(ar; rock.face, rock.milligrams);
            if ar.old_layout(){ar.old_flag()?;}
            check(rock.face >= 0 && rock.face % 3 == 0 && rock.milligrams >= 0)?;
            ar.values(&mut rock.grid.pages, mineral::Grid::MAX_PAGES as usize)?;
            ar.addresses(&mut rock.removed, 16000000)?;
            if !ar.old_fracture(){crate::fracture::archive_state(&mut rock.fracture, ar)?;crate::cleavage::archive(ar, &mut rock.front)?;}
            ar.list(&mut rock.wear, 1000000, |ar, h| { fields!(ar; h.atom, h.joules); check(h.atom >= 0 && h.joules >= 0.) })
        })?;
        if self.reading {
            check(StoneDamage::restore(w))?;
            w.index_rocks();
        }
        Ok(())
    }
    /// Damaged cells of a body as ascending addresses.
    fn wounds(&mut self, cells: &std::collections::BTreeMap<i32, f32>, limit: i32, mut damage: impl FnMut(i32, f32) -> Res) -> Res {
        let n = self.count(cells.len(), limit as usize)?;
        if !self.reading {
            for (&id, &loss) in cells { let (mut id, mut loss) = (id, loss); fields!(self; id, loss); }
            return Ok(());
        }
        let mut last = -1;
        for _ in 0..n {
            let (mut id, mut loss) = (0i32, 0f32);
            fields!(self; id, loss);
            check(id > last && loss > 0. && loss <= 1.)?;
            damage(id, loss)?;
            last = id;
        }
        Ok(())
    }
    fn forearm(&mut self, arm: &mut Forearm) -> Res {
        self.expect(FOREARM)?;
        if self.reading { arm.active = true; }
        fields!(self; arm.lane, arm.blood, arm.reach, arm.view, arm.inspecting, arm.turn);
        check((0..Forearm::LANE_COUNT).contains(&arm.lane) && within(&[arm.blood, arm.reach, arm.turn], 1.))?;
        check(length(arm.view.p) < REACH && arm.view.pitch.abs() <= 1.58 && lens(&arm.view))?;
        fields!(self; arm.pose);
        let limit = Forearm::ROWS * Forearm::WIDTH * Forearm::WIDTH;
        let cuts = std::mem::take(&mut arm.cuts);
        self.wounds(&cuts, limit, |id, loss| {
            check(id < limit)?;
            let kind = Forearm::tissue(Forearm::site(id));
            check(kind != Forearm::AIR)?;
            arm.damage(id, kind, loss);
            Ok(())
        })?;
        if !self.reading { arm.cuts = cuts; }
        Ok(())
    }
    fn blood(&mut self, flow: &mut Blood, grid: &BloodGrid, parts: i32, reserve: f32, cavity: f32) -> Res {
        self.expect(BLOOD)?;
        self.expect(1)?;
        let count = grid.cells.len();
        if !self.reading { flow.init(grid, reserve, cavity); }
        if !self.old_layout(){fields!(self; flow.regenerated,flow.absorbed);}
        check((0..=100_000_000).contains(&flow.regenerated) && (0..=100_000_000).contains(&flow.absorbed))?;
        fields!(self; flow.out_due, flow.in_due, flow.beat, flow.prior, flow.serial);
        check(flow.out_due >= 0. && flow.out_due < 50000. && flow.in_due >= 0. && flow.in_due < 1. && flow.beat >= 0. && flow.beat < 1.)?;
        self.list(&mut flow.state, count, |ar, s| { fields!(ar; *s); check(*s <= Blood::TRAPPED) })?;
        check(flow.state.len() == count)?;
        if self.reading {
            let tally = |kind| flow.state.iter().filter(|&&s| s == kind).count() as i32;
            (flow.remaining, flow.inside) = (tally(Blood::WET), tally(Blood::TRAPPED));
        }
        let n = count as f32;
        check((flow.remaining as f32 - reserve * n).abs() < 0.51 && (flow.inside as f32 - cavity * n).abs() < 0.51)?;
        check((0..=count as i32).contains(&flow.prior) && flow.outside() >= 0)?;
        self.list(&mut flow.drops, count, |ar, d| {
            fields!(ar; d.part, d.p, d.v, d.mouth, d.normal, d.travel, d.age, d.jet, d.seed, d.film);
            check((0..parts).contains(&d.part) && d.travel >= 0. && d.travel < 0.2 && d.age >= 0. && within(&[d.jet], 6.))?;
            check(length(d.p) < 1000. && length(d.v) < 200. && length(d.mouth) < 0.5 && unit_length(d.normal, 0.005))
        })?;
        let mut total = flow.drops.len() as i32;
        let budget=count+flow.regenerated as usize;
        self.list(&mut flow.spots, budget.min(4000000), |ar, s| {
            fields!(ar; s.p, s.units);
            check(length(s.p) < 1000. && s.units > 0 && s.units <= budget as i32 - total)?;
            total += s.units;
            Ok(())
        })?;
        check(flow.outside() == total)
    }
    fn circulation(&mut self, body: &mut anatomy::Human) -> Res {
        let (pump, blood) = (&mut body.circuit, &body.fluid);
        pump.init(blood);
        self.expect(PUMP)?;
        self.expect(1)?;
        fields!(self; pump.rate, pump.output, pump.return_flow, pump.beats);
        check(pump.rate >= 0. && pump.rate < 5. && positive(&[pump.output, pump.return_flow]) && pump.beats >= 0)?;
        let mut seen = vec![false; blood.state.len()];
        let mut total = 0;
        for c in &mut pump.channels {
            fields!(self; c.pressure, c.displacement, c.leak, c.internal);
            check(positive(&[c.pressure, c.displacement, c.leak, c.internal]) && c.displacement < 4096.)?;
            self.list(&mut c.packets, (blood.remaining - total) as usize, |ar, id| {
                fields!(ar; *id);
                let k = *id as usize;
                check(k < seen.len() && !seen[k] && blood.state[k] == Blood::WET)?;
                seen[k] = true;
                total += 1;
                Ok(())
            })?;
        }
        check(total == blood.remaining)?;
        for e in &mut pump.edges {
            fields!(self; e.remainder);
            check(e.remainder >= 0. && e.remainder < 1.)?;
        }
        total = 0;
        self.list(&mut pump.trapped, anatomy::PARTS, |ar, p| {
            fields!(ar; p.part, p.at, p.units);
            check((0..anatomy::PARTS as i32).contains(&p.part) && length(p.at) < 0.5 && p.units > 0 && p.units <= blood.inside - total)?;
            total += p.units;
            Ok(())
        })?;
        check(total == blood.inside)
    }
    fn physiology(&mut self, w: &mut World) -> Res {
        if w.arm.active {
            let reserve = w.arm.blood;
            self.blood(&mut w.arm.fluid, Forearm::grid(), 1, reserve, 0.)?;
            if self.reading { w.arm.openings(); }
            return Ok(());
        }
        let b = &mut w.body;
        self.blood(&mut b.fluid, anatomy::circulation(), anatomy::PARTS as i32, b.blood, b.internal)?;
        if self.reading { b.openings(); }
        self.circulation(b)?;
        let mut fitted = !b.physics.segments.is_empty();
        fields!(self; b.vascular, fitted, b.physics.falling);
        check(!b.physics.falling || fitted)?;
        if self.reading && fitted { b.physics.fit(); }
        let reach = if b.physics.falling { 1. } else { 0.051 };
        for part in &mut b.physics.segments {
            let m = &mut part.motion;
            fields!(self; part.offset, m.velocity, m.omega, m.quiet);
            check(length(part.offset.origin) < reach && length(m.omega) < 1000. && length(m.velocity) < 250.)?;
        }
        Ok(())
    }
    fn human(&mut self, body: &mut anatomy::Human) -> Res {
        use crate::world::anatomy::{Human, AIR, PARTS, TARGET_COUNT, TISSUES};
        self.expect(BODY)?;
        self.expect(1)?;
        body.active = true;
        fields!(self; body.practice, body.inspect, body.inside, body.target, body.orbit, body.zoom, body.view, body.stride, body.moving,
            body.crouch, body.reach, body.breath, body.blood, body.internal, body.effort, body.last_part, body.last_tissue, body.priority);
        check((0..TARGET_COUNT).contains(&body.target) && (0.30..=1.4).contains(&body.zoom))?;
        check((-1..PARTS as i32).contains(&body.last_part) && (AIR as i32..TISSUES as i32).contains(&body.last_tissue))?;
        check((-1..=5).contains(&body.priority) && lens(&body.view) && body.blood + body.internal <= 1.001)?;
        check(within(&[body.blood, body.internal, body.breath, body.reach, body.crouch, body.moving, body.effort], 1.))?;
        for frame in &mut body.pose { fields!(self; *frame); }
        if self.reading { body.previous = body.pose; }
        let (rounded, own) = (self.rounded(), body.build);
        if !rounded {
            let mut build = body.build as u8;
            fields!(self; build);
            check(build < 2)?;
            body.build = crate::skin::Build::from_index(build as usize);
        }
        let wounds = std::mem::take(&mut body.wounds);
        self.wounds(&wounds, 4000000, |id, loss| {
            let part = (id >> 24) as usize;
            check(part < PARTS)?;
            let tissue = if rounded { anatomy::rounded()[part].at(Human::site(id)) } else { body.plan().at(part, Human::site(id)) };
            check(tissue != AIR)?;
            if rounded { body.wounds.insert(id, loss); } else { body.damage(id, tissue, loss); }
            Ok(())
        })?;
        if !self.reading { body.wounds = wounds; }
        if self.old_layout(){
            body.become_build(own, |part, p| (anatomy::rounded()[part].at(p), ""));
            return Ok(())
        }
        let c=&mut body.care;
        fields!(self; c.stable,c.healing,c.refill);
        check(positive(&[c.stable,c.healing,c.refill]))?;
        self.list(&mut c.worn,256,|ar,d|{
            let mut part=d.part as u32;
            fields!(ar;part,d.at);
            check(part < PARTS as u32 && length(d.at)<1.)?;
            d.part=part as usize;
            let mut item=(!ar.reading).then(||d.item.clone());
            ar.specimen(&mut item)?;
            d.item=item.unwrap();
            check(matches!(d.item.form,Form::Bandage|Form::Splint))
        })?;
        if rounded { body.become_build(own, |part, p| (anatomy::rounded()[part].at(p), "")); }
        Ok(())
    }
    fn shaft(&mut self, sh: &mut Shaft, body: &anatomy::Human, arm: &Forearm, party:&crate::party::Party) -> Res {
        let mut kind = sh.impact as u8;
        fields!(self; sh.point, sh.velocity, kind, sh.time, sh.drag);
        let mut object = (!self.reading).then(|| sh.object.clone());
        self.specimen(&mut object)?;
        sh.object = object.unwrap();
        check(Archery::can_shoot(&sh.object) && sh.drag > 0. && sh.drag < 0.1 && within(&[sh.time], 8.1))?;
        check(length(sh.point) < 1000. && length(sh.velocity) < 500.)?;
        let last = if body.active { Impact::Person } else if arm.active { Impact::Arm } else { Impact::Basket };
        let Some(impact) = Impact::from_index(kind as u32).filter(|&i| i == Impact::Fragment || i as u8 <= last as u8) else { return check(false) };
        sh.impact = impact;
        let frame = match impact {
            Impact::Person => {
                if !self.old_layout(){fields!(self;sh.patient);}
                let body=if sh.patient==0 {body} else {
                    &party.players.iter().find(|p|p.id==sh.patient).ok_or_else(||Error::new("Missing patient"))?.body
                };
                fields!(self; sh.part, sh.anchor, sh.axis);
                check((0..anatomy::PARTS as i32).contains(&sh.part) && !body.wounds.is_empty())?;
                check(!vabs(sh.anchor).gt(vmax(body.plan().bounds[sh.part as usize], if self.rounded() { anatomy::rounded()[sh.part as usize].bounds } else { V3::ZERO }) + V3::splat(0.008)).any())?;
                let frame = &body.pose[sh.part as usize];
                if self.reading && self.rounded() {
                    // Older sections were rounder. Keep the shaft in this one.
                    let b = body.plan().bounds[sh.part as usize];
                    let inside = vmax(-b, vmin(b, sh.anchor));
                    if inside != sh.anchor { sh.anchor = inside; sh.point = frame.point(inside); }
                }
                frame
            }
            Impact::Arm => {
                fields!(self; sh.anchor, sh.axis);
                check(arm.active && !arm.cuts.is_empty() && sh.anchor.y.abs() < 0.155 && length(sh.anchor.xz()) < 0.066)?;
                &arm.pose
            }
            _ => return Ok(()),
        };
        check(unit_length(sh.axis, 0.002) && distance(sh.point, frame.point(sh.anchor)) < 0.0001 && distance(sh.velocity, frame.direction(sh.axis)) < 0.0001)
    }
    fn equipment(&mut self,w:&mut World)->Res {
        let (a, s) = (&mut w.actions, &mut w.survival);
        let mut cargo = s.inv.stock().clone();
        self.stock(&mut cargo, 4096)?;
        if self.reading { check(s.inv.stock().is_empty() && Inventory::fits(&cargo) && append_stock(&mut s.inv.carried, &cargo))?; }
        let mut object = s.inv.hauled();
        let mut hauling = object.is_some();
        fields!(self; hauling);
        if hauling {
            self.specimen(&mut object)?;
            let object = object.unwrap();
            let h = &mut a.haul;
            fields!(self; h.id, h.last, h.grip, h.pose);
            check(h.id == object.id && h.grip.abs() < object.length)?;
            if self.reading { check(s.inv.haul(object))?; }
        }
        fields!(self; a.quarter, a.estimates); check((0..4).contains(&a.quarter))?;
        fields!(self; a.held, a.bow.shots);
        let how = a.motion as u8;
        code(self, &mut a.motion, how, |n| Motion::from_index(n as u32))?;
        fields!(self; a.grip);
        check((slot_for(a.held) >= 0 || a.motion != Motion::Standard) && (!valid_item(a.held) || s.inv.has(a.held, 1)))?;
        if w.tool.primitive {
            let tool = s.inv.find(a.held);
            check(tool.is_some() && (a.motion == Motion::Scoop || a.held == Item::Spade) && w.tool.equipped)?;
            w.tool.fit(tool.as_ref());
            check(w.tool.load.volume() <= w.tool.capacity)?;
        }
        Ok(())
    }
    fn life(&mut self, w: &mut World) -> Res {
        self.expect(ITEM_COUNT as i32)?;
        self.equipment(w)?;
        let a=&mut w.actions;
        let bow = &mut a.bow;
        self.stock(&mut bow.outside, 4096)?;
        check(bow.outside.iter().all(|obj| Archery::can_shoot(obj)) && (0..=1000000).contains(&bow.shots) && bow.outside.len() as i32 <= bow.shots)?;
        self.list(&mut bow.shafts, 5000, |ar, sh| ar.shaft(sh, &w.body, &w.arm,&w.party))?;
        a.airborne.archive(self)?;
        self.woods(w)?;
        self.resources(&mut w.survival)?;
        let mut plans = w.housing.plans();
        self.list(&mut plans, 100, |ar, p| {
            fields!(ar; p.center, p.level, p.angle, p.roof, p.gable);
            for i in 0..4 {
                fields!(ar; p.ground[i]);
                let part = p.panels[i] as u8;
                code(ar, &mut p.panels[i], part, |n| HousePart::from_index(n as u32).filter(|&p| p as u8 <= HousePart::Roof as u8))?;
                fields!(ar; p.open[i]);
            }
            for group in &mut p.stock { ar.stock(group, 128)?; }
            for mask in &mut p.lost { fields!(ar; *mask); }
            Ok(())
        })?;
        w.housing.structure.archive(self)?;
        if self.reading {
            check(Housing::restore(w, &plans))?;
            w.housing.restore_frame();
        }
        self.notebook(&mut w.notebook)?;
        w.housing.archive(self)?;
        self.list(&mut w.storage.baskets, 512, |ar, b| {
            fields!(ar; b.p, b.yaw);
            ar.stock(&mut b.frame, 128)?;
            ar.stock(&mut b.contents, 4096)
        })?;
        self.unique()?;
        if self.reading {
            check(Storage::restore(w))?;
            Survival::restore_world(w);
            w.update_cover();
        }
        Ok(())
    }
    /// An input that was used up in the history of another object no longer exists.
    fn unique(&self) -> Res { check(self.parents.is_disjoint(&self.held)) }
    fn resources(&mut self, s: &mut Survival) -> Res {
        let mut nodes = std::mem::take(&mut s.nodes);
        let mut k = 0;
        let reach = if self.generated { REACH } else { 200. };
        const MOST: usize = 32768;
        let stones = if self.reading && self.generated && s.finds > 0 { nodes[s.finds..].to_vec() } else { Vec::new() };
        let mut fresh = Vec::new();
        if self.plots {
            s.origin.resize(nodes.len(), -1);
            if self.reading { fresh = std::mem::take(&mut nodes); s.origin.clear(); }
        }
        let mut native = 0;
        let result = self.list(&mut nodes, if self.plots { 8 * MOST } else { MOST }, |ar, r| {
            let mut at = Some(k);
            if ar.plots {
                let mut origin = s.origin.get(k).copied().unwrap_or(-1);
                fields!(ar; origin);
                if ar.reading {
                    check(origin == -1 || origin == native && (native as usize) < fresh.len())?;
                    if origin >= 0 { *r = std::mem::take(&mut fresh[origin as usize]); native += 1; }
                    s.origin.push(origin);
                }
                // A fresh land holds nothing else, so its numbers are places.
                at = if origin < 0 { None } else if ar.reading { Some(origin as usize) } else { at };
            }
            fields!(ar; r.p, r.tool, r.seed, r.dropped, r.axis);
            let mut implicit = false;
            if ar.generated {
                implicit = !ar.reading && at.is_some_and(|k| s.untouched_node(k, r));
                fields!(ar; implicit, r.posed);
                if r.posed {
                    check(r.dropped && !implicit)?;
                    fields!(ar; r.settled);
                }
                if implicit {
                    check(at.is_some_and(|k| s.untouched_node(k, r)))?;
                    for obj in &r.objects { check(ar.held.insert(obj.id))?; }
                }
            }
            k += 1;
            if !implicit { ar.stock(&mut r.objects, 4096)?; }
            check(r.objects.iter().all(|obj| obj.item == r.item()) && matches!(r.tool, Item::Count | Item::Pick))?;
            check(length(r.p) < reach && length(r.axis) < 1.01)
        });
        if self.plots && self.reading && result.is_ok() {
            // All of the land's own finds are named, even the empty places.
            check(native as usize == fresh.len())?;
            s.realign();
        }
        // Entries are never removed, so a stone in the soil or its empty place
        // comes first after the finds. A save without one is from before they
        // existed. It gets them where a new world has them.
        let mut added = Ok(());
        if result.is_ok() && !stones.is_empty() && nodes.get(s.finds).is_none_or(|n| n.dropped) && nodes.len() >= s.finds {
            let room = MOST - nodes.len();
            let stones: Vec<_> = stones.into_iter().take(room).collect();
            added = stones.iter().try_for_each(|n| check(self.held.insert(n.objects[0].id)));
            nodes.splice(s.finds..s.finds, stones);
        }
        // The live world keeps its objects even when a save is refused.
        s.nodes = nodes;
        result.and(added)
    }
    fn step(&mut self, s: &mut work::Step) -> Res {
        let op = s.op as u8;
        code(self, &mut s.op, op, |n| work::Op::from_index(n as u32))?;
        for r in [&mut s.target, &mut s.tool] {
            fields!(self; r.kind, r.length, r.diameter, r.tolerance, r.sharp, r.from);
            fields!(self; r.substance);
        }
        fields!(self; s.at, s.angles, s.grip, s.effort, s.goal, s.side, s.strands);
        check(s.op != work::Op::Include)
    }
    fn notebook(&mut self, note: &mut work::Notebook) -> Res {
        let job = &mut note.job;
        let mut n = 0;
        self.list(&mut job.steps, 1024, |ar, s| { ar.step(s)?; n += 1; check(s.valid(n - 1)) })?;
        self.values(&mut job.done, job.steps.len())?;
        fields!(self; job.target, job.tool, job.site, job.anchored);
        self.list(&mut note.history, 512, |ar, r| {
            ar.step(&mut r.step)?;
            check(r.step.valid(1024))?;
            fields!(ar; r.a, r.b, r.out);
            ar.list(&mut r.supplies, 256, |ar, id| { fields!(ar; *id); check(*id != 0) })
        })
    }
    /// Save transient motion that would otherwise visibly jump in a
    /// restored view. Input latches (mouse buttons and keys) are released.
    fn motion(&mut self, w: &mut World) -> Res {
        if self.reading {
            let mut fresh = Wildlife::default();
            fresh.init(w);
            w.wildlife = fresh;
        }
        let f = &mut w.wildlife;
        fields!(self; f.time, f.remainder, f.r.seed);
        check(f.time >= 0. && f.remainder.abs() < 0.02)?;
        for b in &mut f.bugs {
            fields!(self; b.p, b.v, b.heading, b.wait, b.fade, b.site);
            check((-1..f.sites.len() as i32).contains(&b.site))?;
        }
        self.player_motion(w)
    }
    fn player_motion(&mut self,w:&mut World)->Res {
        let a=&mut w.actions;
        fields!(self; a.remainder, a.swing, a.hit, a.impact_phase, a.bow.recoil);
        check(a.remainder.abs() < 0.02 && within(&[a.swing, a.bow.recoil, a.impact_phase], 1.))?;
        if a.swing > 0. {
            for e in [&mut a.previous_eye, &mut a.impact_eye] {
                fields!(self; *e);
                check(length(e.p) < REACH && e.pitch.abs() < 1.58 && lens(e))?;
            }
        }
        if self.reading {
            Actions::mount(w);
            let bow = &mut w.actions.bow;
            (bow.bed, bow.nodes, bow.trees) = (w.bed.revision, w.survival.revision, w.forest.revision);
            (bow.structure, bow.baskets) = (w.housing.revision, w.storage.revision);
            bow.fragments = w.forest.debris.solid_revision();
        }
        Ok(())
    }
    fn layout(&mut self, p: &mut Pockets, stock: &Stock, hauled: Option<&ArtifactRef>, basket: bool) -> Res {
        self.values(&mut p.slots, 8192)?;
        if self.reading {
            let mut copy = p.clone();
            copy.sync(stock, hauled);
            check(copy.slots == p.slots)?;
        }
        let pack = &mut p.packing;
        if !self.reading {
            check(pack.reconcile(stock, basket))?;
            for row in &mut pack.entries { fields!(self; row.id, row.at, row.turn); }
            return Ok(());
        }
        *pack = PackingLayout::empty_for(stock, basket);
        for _ in stock {
            let (mut id, mut at, mut turn) = (0u64, 0i32, 0i32);
            fields!(self; id, at, turn);
            let Some(a) = stock.iter().find(|a| a.id == id) else { return check(false) };
            check(pack.find(id).is_none() && (0..=3).contains(&turn))?;
            check(if basket { at >= 0 } else { (at == PackingLayout::WORN) == (a.item == Item::Pack) })?;
            let row = PackingEntry { id, at, turn, shape: PackingLayout::project(a, turn), kind: a.item };
            check(pack.fits(&row))?;
            pack.entries.push(row);
        }
        Ok(())
    }
    fn pack(&mut self,w:&mut World)->Res {
        let inv = &mut w.survival.inv;
        if !self.reading {
            inv.arrange();

        }
        self.layout(&mut inv.pockets, &inv.carried, inv.external.as_ref(), false)?;
        let mut seen = FastSet::default();
        for id in &mut inv.shortcuts {
            fields!(self; *id);
            check(*id == 0 || (inv.carried.iter().any(|a| a.id == *id) && seen.insert(*id)))?;
        }
        Ok(())
    }
    fn pockets(&mut self, w: &mut World) -> Res {
        self.expect(0x534c4f54)?;
        self.pack(w)?;
        if !self.reading {for b in &mut w.storage.baskets {b.pockets.sync(&b.contents,None);}}
        w.storage.baskets.iter_mut().try_for_each(|b| self.layout(&mut b.pockets, &b.contents, None, true))
    }
    fn site(&mut self, s: &mut ProjectSite, limit: usize, accepts: fn(usize, &Artifact) -> bool) -> Res {
        fields!(self; s.p, s.yaw);
        check(length(s.p) < 1.0e6)?;
        self.stock(&mut s.parts, limit)?;
        check(s.parts.iter().enumerate().all(|(i, part)| accepts(i, part)))
    }
    fn projects(&mut self, shop: &mut Industry) -> Res {
        self.expect(0x464f5247)?;
        let (h, c) = (&mut shop.hearth, &mut shop.cart);
        self.site(&mut h.site, Bloomery::BILL.len(), Bloomery::accepts)?;
        self.site(&mut c.site, Cart::BILL.len(), Cart::accepts)?;
        fields!(self; shop.cooling, h.fuel, h.exhaust, h.heat, h.air, h.soak, h.elapsed, h.lit, c.hitched, c.spin[0], c.spin[1]);
        check(shop.cooling >= 0. && shop.cooling < 1. && (0..100000000).contains(&h.fuel) && (0..1000000000000).contains(&h.exhaust))?;
        check((20. ..=1310.).contains(&h.heat) && within(&[h.air], 1.) && within(&[h.soak], 3.) && h.elapsed >= 0. && h.elapsed < 0.05)?;
        self.stock(&mut h.charge, 128)?;
        self.stock(&mut c.cargo, 64)?;
        check(h.complete() || (!h.lit && h.fuel == 0 && h.charge.is_empty()))?;
        check(c.complete() || (!c.hitched && c.cargo.is_empty()))?;
        check(stock_milligrams(&c.cargo) <= 1000 * c.limit() as i64)?;
        check(if h.reheating() { h.charge.len() == 1 } else { h.charge.iter().all(|obj| obj.matter.ore > 0) })?;
        self.unique()
    }
    fn homesite(&mut self, home: &mut Home) -> Res {
        let mut marked = home.marked();
        if self.old_layout(){marked=self.cursor+4<self.src.len();}else{fields!(self; marked);}
        if !marked { return Ok(()); }
        self.expect(0x484f4d45)?;
        let p = &mut home.site;
        fields!(self; p.center, p.angle, home.front, home.angle, home.speed, home.turns);
        check((0..4).contains(&home.front) && if self.generated { self.land.inside(p.center, 0.) } else { p.center.x.abs() <= 17.75 && (-1.45..=21.75).contains(&p.center.y) })?;
        check(home.angle >= 0. && home.angle < TAU && home.speed >= 0. && home.speed < 100. && home.turns >= 0.)?;
        self.stock(&mut home.spindle, 7)?;
        self.stock(&mut home.feed, 8)?;
        self.stock(&mut home.supplies, 128)?;
        check(home.spindle.len() == 7 && home.feed.len() % 2 == 0)?;
        check(home.spindle.iter().enumerate().all(|(k, a)| a.item == if k < 3 { Item::Stick } else { Item::Fibre } && Home::frame_piece(a)))?;
        check(home.feed.iter().all(|a| a.item == Item::Fibre && Home::frame_piece(a)))?;
        check(if home.feed.is_empty() { home.turns == 0. } else { home.turns < home.required() })?;
        check(home.supplies.iter().all(|a| house_fits(HousePart::Deck, a)))?;
        self.unique()
    }
    fn water(&mut self, w: &mut World) -> Res {
        let f = &mut w.water;
        let n = f.n() as usize;
        if self.reading { f.banks(&mut w.bed); }
        self.expect(0x464c4f57)?;
        fields!(self; f.remainder, f.initial, f.incoming, f.outgoing);
        check(f.initial >= 0. && f.incoming >= 0. && f.outgoing >= 0. && f.remainder.abs() < WaterSystem::TICK + 0.000001)?;
        // Squares of a wide land where the water still stands as it was grown
        // take one bit each.
        const TILE: usize = 16;
        let side = n.div_ceil(TILE);
        let mut moved = Vec::new();
        if !f.still.is_empty() {
            moved = vec![0u8; (side * side).div_ceil(8)];
            if !self.reading {
                for (i, (c, &d)) in f.cells.iter().zip(&f.still).enumerate() {
                    if c.depth == d as f64 && c.qx == 0. && c.qz == 0. { continue; }
                    let t = i / n / TILE * side + i % n / TILE;
                    moved[t / 8] |= 1 << (t % 8);
                }
                // A sleeper can owe what its neighbours sent, though its own cells stand still.
                for (t, slept) in f.slept.iter().enumerate() { if slept[1] < WaterSystem::NEVER { moved[t / 8] |= 1 << (t % 8); } }
            }
            for m in &mut moved { fields!(self; *m); }
            f.calm.fill(0);
            for (z, row) in f.awake.iter_mut().enumerate() {
                let (mut low, mut high) = (*row as u64, (*row >> 64) as u64);
                fields!(self; low, high);
                *row = low as u128 | (high as u128) << 64;
                check(side == 128 || *row >> side == 0)?;
                for x in 0..side {
                    let slept = &mut f.slept[z * side + x];
                    if *row >> x & 1 != 0 { *slept = [0., WaterSystem::NEVER]; continue; }
                    // Nothing flows through water that was never touched.
                    if moved[(z * side + x) / 8] >> ((z * side + x) % 8) & 1 == 0 { *slept = [0., WaterSystem::NEVER]; continue; }
                    fields!(self; slept[0], slept[1]);
                    check(positive(&*slept))?;
                }
            }
        }
        for (i, c) in f.cells.iter_mut().enumerate() {
            let t = i / n / TILE * side + i % n / TILE;
            if !moved.is_empty() && moved[t / 8] >> (t % 8) & 1 == 0 { continue; }
            fields!(self; c.depth, c.qx, c.qz);
            check(c.depth >= 0. && c.depth < 1000. && max(c.qx.abs(), c.qz.abs()) < 5000.)?;
            check((i % n != n - 1 || c.qx == 0.) && (i < n * (n - 1) || c.qz == 0.))?;
        }
        if self.reading { f.refresh(); }
        check(f.conserved())
    }
    pub fn scene(&mut self, w: &mut World, eye: &mut Eye, clock: &mut f32) -> Res {
        self.generated = w.terrain.is_some();
        self.land = w.bed.extent;
        if let Some(terrain) = &w.terrain {
            self.expect(GENERATED_MAGIC)?;
            self.expect(GENERATED_FORMAT)?;
            let mut seed = terrain.seed;
            fields!(self; seed);
            check(seed == terrain.seed)?;
        }
        self.expect(0x5357424d)?; // SWBM
        let mut version = VERSION;
        fields!(self; version);
        if version != self.import.unwrap_or(VERSION) { return Err(Error(format!("World save version {version} is unsupported. Expected version {VERSION}."))); }
        // The caller grows the world first, with the generators named by `vintage`.
        if !(WorldSpec::FACETED..=WorldSpec::NEWEST).contains(&w.revision) { return Err(Error(format!("This world was grown by a newer version of the game (generator {}).", w.revision))); }
        if self.unrevised() { check(w.revision == WorldSpec::FACETED)?; } else { self.expect(w.revision)?; }
        for reference in [(WOOD_PITCH * 1.0e6).round() as i32, (mineral::PITCH * 1.0e6).round() as i32, w.scene, w.island, w.style as i32, w.study as i32] {
            self.expect(reference)?;
        }
        // A wide land first grows the same plots in the same order.
        self.plots = w.plots.used();
        if self.plots {
            let mut grown = w.plots.grown.clone();
            self.list(&mut grown, w.plots.count(), |ar, k| { fields!(ar; *k); Ok(()) })?;
            if self.reading { crate::plots::Plots::replay(w, &grown)?; }
            let mut naps: Vec<bool> = grown.iter().map(|&k| !w.plots.awake(k as usize)).collect();
            for nap in &mut naps { fields!(self; *nap); }
            if self.reading { crate::plots::Plots::nap(w, &grown, &naps); }
        }
        fields!(self; *eye, *clock);
        check(length(eye.p) < REACH && eye.pitch.abs() <= 1.58 && lens(eye) && *clock >= 0.)?;
        fields!(self; w.arm.active);
        if w.arm.active { self.forearm(&mut w.arm)?; }
        if self.old_layout(){w.body.active=self.src[self.cursor..].starts_with(&BODY.to_le_bytes());}else{fields!(self; w.body.active);}
        if w.body.active {
            check(!w.arm.active)?;
            if self.reading { w.body.build = w.chosen; }
            self.human(&mut w.body)?;
            if self.reading { w.chosen = w.body.build; }
        }
        if w.body.active || w.arm.active { self.physiology(w)?; }
        if !self.old_layout(){self.guests(w)?;}
        self.soil(w)?;
        if self.generated { self.water(w)?; }
        self.minerals(w)?;
        self.meadow(w)?;
        self.life(w)?;
        self.motion(w)?;
        self.pockets(w)?;
        self.projects(&mut w.industry)?;
        self.homesite(&mut w.home)?;
        // Charges, plates and steel fragments, since version 23.
        if self.import.is_none_or(|v| v >= 23) {
            self.expect(0x4f52444e)?;
            crate::ordnance::Ordnance::archive(w, self)?;
        }
        if !self.unrevised() {
            self.expect(0x41474557)?; // WEGA
            fields!(self; w.age);
            check(w.age < 1 << 50)?;
            w.forest.now = w.age;
        }
        self.expect(0x53574245)?;
        check(!self.reading || self.cursor == self.src.len())?;
        Ok(())
    }
}
/// FNV-1a.
pub fn checksum(bytes: &[u8]) -> u32 { bytes.iter().fold(2166136261, |v, &b| (v ^ b as u32).wrapping_mul(16777619)) }
pub fn capture(w: &mut World, mut eye: Eye, mut time: f32) -> Res<Bytes> {
    let mut store = Archive::writer();
    store.scene(w, &mut eye, &mut time)?;
    let mut sum = checksum(&store.out);
    fields!(&mut store; sum);
    check(store.out.len() <= MAX_SIZE)?;
    Ok(store.out)
}
/// Always read into an independently generated world. A bad file cannot
/// partially replace the live world, camera or renderer buffers.
pub fn resume(fresh: &mut World, eye: &mut Eye, time: &mut f32, bytes: &[u8]) -> Res {
    check(bytes.len() >= 8 && bytes.len() <= MAX_SIZE)?;
    let (body, sum) = bytes.split_last_chunk().unwrap();
    check(u32::from_le_bytes(*sum) == checksum(body))?;
    let mut reader = Archive::reader(body);
    reader.import = vintage(bytes).map(|v| v.0).filter(|v| matches!(v, 22..=25));
    reader.scene(fresh, eye, time)
}
/// One-way import into a fresh staged world. Never change an older file
/// in place or infer missing mineral geometry from arbitrary cell addresses.
pub fn import_survival(w:&mut World, eye:&mut Eye,time:&mut f32,bytes:&[u8])->Res {
    let Some((v,_))=vintage(bytes) else{return check(false)};
    if matches!(v,VERSION|22..=25){return resume(w,eye,time,bytes)}
    if !matches!(v,18|19){return Err(Error::new(format!("No survival importer for version {v}")))}
    check(bytes.len()<=MAX_SIZE)?;
    let (body,sum)=bytes.split_last_chunk().unwrap();
    check(u32::from_le_bytes(*sum)==checksum(body))?;
    let mut reader=Archive::reader(body);
    reader.import=Some(v);
    reader.scene(w,eye,time)?;
    check(v>=22 || !w.body.practice && !w.arm.active && !w.meadow.mower.equipped && (!w.tool.equipped || w.tool.primitive))?;
    capture(w,*eye,*time).map(|_|())
}
pub fn load(path: &Path) -> Res<Bytes> {
    let file = std::fs::File::open(path).map_err(|_| Error::new("No save for this landscape"))?;
    let mut data = Bytes::new();
    file.take(MAX_SIZE as u64 + 1).read_to_end(&mut data).map_err(|_| Error::new("Could not read save"))?;
    check(!data.is_empty() && data.len() <= MAX_SIZE)?;
    Ok(data)
}
/// Replace the file only once the new one is complete.
pub fn store(path: &Path, data: &[u8]) -> Res {
    let mut temp = path.as_os_str().to_owned();
    temp.push(".new");
    let write = || {
        if let Some(parent) = path.parent() { std::fs::create_dir_all(parent)?; }
        std::fs::write(&temp, data)?;
        std::fs::rename(&temp, path)
    };
    write().map_err(|_| Error::new("Could not write save"))
}
