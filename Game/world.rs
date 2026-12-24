use crate::boulders::{rock, Rock, WEATHERED};
use crate::growth::plant;
pub use crate::actions::*;
pub use crate::backdrop::*;
pub use crate::headland::*;
pub use crate::home::*;
pub use crate::impact_estimate::*;
pub use crate::industry::*;
pub use crate::mower_mesh::*;
pub use crate::surface_index::*;
pub use crate::tarn::*;
pub use crate::tool_mesh::*;
pub use crate::valley::*;
pub use crate::water::*;
pub use crate::wildlife::*;
pub use crate::windfall::*;

// The complete split namespaces. Code that uses the world globs only this file.
macro_rules! facade { ($($name:ident: $($file:ident)*;)*) => { $(pub mod $name { $(pub use crate::$file::$name::*;)* })* }; }
facade! {
    work: connections;
    anatomy: human human_voxels;
    wood: branch_failure;
    kerf: kerf;
    botany: leaf_geometry leaf_shear;
    forage: forage_site;
    gear: gear forearm_art;
    shaping: shaping;
    mineral: stone_damage;
}
use crate::error::{fail, Res};
use std::cell::{Cell, Ref, RefCell};

#[derive(Clone, Copy, Debug)]
pub struct Support { pub p: V2, pub radius: f32, pub tree: i32 }

/// Dereferences to its `Landscape`. Write `w.base.scene` where another
/// field of the world is already borrowed.
pub struct World {
    pub party:crate::party::Party,
    pub events:crate::observe::Events,
    pub base: Landscape,
    /// Time lived by this world, in ticks of 1/120 s. Wounds and weather date from it.
    pub age: u64,
    pub spawn: Eye,
    pub water: WaterSystem,
    pub land: Mesh,
    pub props: Mesh,
    pub bed: Bed,
    pub tool: Shovel,
    pub meadow: Meadow,
    pub litter: Litter,
    pub forest: Forest,
    pub wildlife: Wildlife,
    pub rock_index: ContactIndex,
    pub stone_contact: StoneContact,
    pub stone_damage: StoneDamage,
    pub survival: Survival,
    pub housing: Housing,
    pub home: Home,
    pub industry: Industry,
    pub storage: Storage,
    pub arm: Forearm,
    /// The staged prototype of the new body.
    pub sitter: Option<Box<crate::limb::Sitter>>,
    /// The staged things that the exhibit "slice" opens.
    pub bench: Option<Box<crate::slice_exhibit::Bench>>,
    pub body: anatomy::Human,
    /// Additional poses in the crowd trial.
    pub figures: Vec<anatomy::Human>,
    /// The body the player chose.
    pub chosen: crate::skin::Build,
    pub actions: Actions,
    pub ordnance: crate::ordnance::Ordnance,
    pub room: Option<crate::ordnance::Room>,
    pub drill: Option<crate::breach::Drill>,
    pub limbing: Option<crate::limbing::Limbing>,
    pub breaking: Option<crate::breaking::Breaking>,
    pub carving: crate::handcraft::Carving,
    pub notebook: work::Notebook,
    pub structure_revision: i32,
    built: RefCell<SurfaceIndex>,
    built_stamp: Cell<Option<i32>>,
    /// Defer structural edits until the solver has released its references
    /// to the moving timber array. A collapsing post may add new bodies.
    pub frame_hit: WoodImpact,
    /// The eye that the last step was drawn for.
    pub seen_from: Eye,
    pub support_mask: Vec<V2>,
    pub anchor_cells: Vec<i32>,
    pub anchor_stone: Vec<bool>,
    pub trunks: Vec<Support>,
    /// The parts of a wide land that have grown so far.
    pub plots: crate::plots::Plots,
    /// Rendering mask is kept apart from the physics supports. Covering
    /// plants with a floor cannot create loose fibre or destroy soil.
    pub support_revision: i32,
    pub covered: Vec<i32>,
    pub aim: AimCache,
    pub rock_revision: i32,
    /// Where rock changed since the water last looked at it.
    pub(crate) rock_changes: Vec<(V2, V2)>,
    /// The first corner of `props` that changed since the water last looked.
    pub(crate) rocks_kept: usize,
    pub moving: Mesh,
    /// Gas to draw this frame, and the light that hot things cast.
    pub clouds: Vec<crate::cloud::Cloud>, pub glows: Vec<crate::cloud::Glow>,
    /// Centre and radius of what moves and is looked at closely. Its shadows
    /// are drawn sharply. Cleared before each published step, like the clouds.
    pub focus: Option<(V3, f32)>,
    /// Where the numbered parts of machines are. See `Vertex::on_part`.
    pub parts: Vec<engine::frames::Frame>,
    /// Opens the picture of whatever can be sliced. Nothing in the world changes.
    pub look: Option<crate::slicing::Look>,
    pub opened: crate::opened::Opened,
    pub machines: crate::machines::Machines,
    /// Ground under stone. Nothing grows there.
    pub paved: Vec<crate::yard::Pavement>,
    /// Words over the picture. While there are any, nothing else is written.
    pub caption: Option<crate::engine_exhibit::Caption>,
    /// Where an exhibit films from, whoever is being watched.
    pub film: Option<Eye>,
    pub(crate) deferred_heads: Option<usize>,
    pub style: BedStyle,
    pub lights: [V3; 6],
    pub sun: V3,
}
impl std::ops::Deref for World { type Target = Landscape; #[inline(always)] fn deref(&self) -> &Landscape { &self.base } }
impl std::ops::DerefMut for World { #[inline(always)] fn deref_mut(&mut self) -> &mut Landscape { &mut self.base } }
impl Default for World { fn default() -> World { World::new() } }
impl ContactWorld for World {
    #[inline] fn height_at(&self, x: f32, z: f32) -> f32 { World::ground(self, x, z) }
    fn soil_ceiling(&self, centre: V2, radius: f32) -> Option<f32> { if let Some(r) = self.room { return Some(r.deck.y); } self.bed.ceiling(centre, radius) }
    fn trace_fragments(&self, from: V3, to: V3, hit: &mut V3) -> bool {
        let mut limit = 1.00001;
        let ray = to - from;
        // Use exactly the slab ranges exposed to the tool and fracture solver.
        self.forest.debris.solid_faces(vmin(from,to), vmax(from,to), &mut |m, first, end, _, _| {
            for t in m.v[first as usize..end as usize].chunks_exact(3) {
                ContactTriangle::new(t[0].pos(),t[1].pos(),t[2].pos(),0).trace(from,ray,&mut limit);
            }
        });
        if limit > 1. { return false; }
        *hit = from + ray * limit;
        true
    }
    #[inline] fn rocks(&self) -> (&Mesh, &ContactIndex) { (&self.props, &self.rock_index) }
    #[inline] fn trees(&self) -> (&Mesh, &ContactIndex) { (&self.forest.standing, &self.forest.index) }
    fn trace_housing(&self, from: V3, to: V3, hit: &mut V3) -> bool {
        // Steel sheet stops arrows, blood and reaching hands like any wall.
        let sheet = self.ordnance.plates.iter().filter_map(|p| p.shell.trace(from, to, 0., f32::INFINITY, f32::INFINITY)).map(|t| t.t).reduce(f32::min).map(|t| blend(from, to, t));
        let wall = self.housing.trace(from, to);
        found(match (sheet, wall) { (Some(a), Some(b)) if distance_squared(from, b) < distance_squared(from, a) => Some(b), (None, b) => b, (a, _) => a }, hit)
    }
    fn trace_sources(&self, from: V3, to: V3, hit: &mut V3) -> bool { self.survival.trace(from, to, hit) }
    fn trace_storage(&self, from: V3, to: V3, hit: &mut V3) -> bool { found(self.storage.trace(from, to), hit) }
    fn trace_machines(&self, from: V3, to: V3, hit: &mut V3) -> bool { found(self.trace_machine(from, to).map(|t| t.1.point), hit) }
}
fn found(point: Option<V3>, hit: &mut V3) -> bool { if let Some(p) = point { *hit = p; } point.is_some() }
impl StrokeWorld for World {
    fn strike_faces(&self, lo: V3, hi: V3, add: &mut dyn FnMut(&Mesh, i32, i32, Impact, i32)) {
        self.forest.debris.solid_faces(lo,hi,add);
        self.structure_index().visit(lo, hi, |first, end| add(&self.housing.solids, first, end, Impact::House, -1));
        self.survival.in_reach(lo, hi, |id, first, end| add(&self.survival.mesh, first, end, Impact::Source, id));
        self.storage.in_reach(lo, hi, |id, first, end| add(&self.storage.mesh, first, end, Impact::Basket, id));
        for (i, m) in self.machines.all.iter().enumerate() { m.body().faces(lo, hi, &mut |m, first, end| add(m, first, end, Impact::Machine, i as i32)); }
    }
    fn tree_span(&self, face: i32) -> Option<(i32, i32, i32)> {
        let s = self.forest.span_of(face).filter(|s| s.first <= face)?;
        Some((s.first, s.tree, s.body))
    }
    fn soil_cell(&self, p: V2) -> Option<i32> { Some(self.bed.at(p)) }
}
impl StoneWorld for World {
    fn scene(&self) -> i32 { self.base.scene }
    fn stone_parts(&mut self) -> (&mut StoneDamage, &mut Mesh, &mut WoodDebris) { (&mut self.stone_damage, &mut self.props, &mut self.forest.debris) }
}
impl forage::FloorWorld for World {
    fn housing_floor(&self, p: V2, ground: f32) -> f32 { self.housing.floor(p, ground) }
}

/// Radius of the walking player.
const PLAYER: f32 = 0.197;
impl World {
    /// Where the clock of a new world starts. Wood that fell before that has
    /// had time to turn grey.
    pub const DAWN: u64 = 60 * Scar::HOUR;
    pub fn new() -> World {
        World {
            party:Default::default(), events:Default::default(), base: Landscape::default(), age: Self::DAWN, spawn: Eye::default(), water: WaterSystem::default(), land: Mesh::default(), props: Mesh::default(),
            bed: Bed::default(), tool: Shovel::default(), meadow: Meadow::default(), litter: Litter::default(), forest: Forest::default(),
            wildlife: Wildlife::default(), rock_index: ContactIndex::new(), stone_contact: StoneContact::default(), stone_damage: StoneDamage::default(),
            survival: Survival::default(), housing: Housing::default(), home: Home::default(), industry: Industry::default(), storage: Storage::default(),
            arm: Forearm::default(), sitter: None, bench: None, body: anatomy::Human::default(), figures: Vec::new(), chosen: Default::default(), actions: Actions::default(), ordnance: Default::default(), room: None, drill: None, notebook: work::Notebook::default(), limbing: None, breaking: None, carving: Default::default(),
            structure_revision: 0, built: RefCell::default(), built_stamp: Cell::new(None), frame_hit: WoodImpact::default(), seen_from: Eye::default(), support_mask: Vec::new(),
            anchor_cells: Vec::new(), anchor_stone: Vec::new(), trunks: Vec::new(), plots: Default::default(), support_revision: -1, covered: Vec::new(), aim: AimCache::default(),
            rock_revision: 0, rock_changes: Vec::new(), rocks_kept: 0, deferred_heads:None, moving: Mesh::default(), clouds: Vec::new(), glows: Vec::new(), focus: None, parts: Vec::new(), look: None, film: None, opened: Default::default(), machines: Default::default(), paved: Vec::new(), caption: None, style: BedStyle::Voronoi, lights: [V3::ZERO; 6], sun: unit(v3(-0.65, 0.89, -0.49)),
        }
    }
    /// The eye of the picture. The view around a body stays inside its room.
    pub fn viewpoint(&self, player: Eye) -> Eye {
        if let Some(e) = self.film { return e; }
        if !self.body.active || !self.body.inspect { return player; }
        let mut e = self.body.camera();
        if let Some(r) = self.room {
            let (lo, hi) = (r.deck - v3(r.size.x, 0., r.size.z) + 0.12, r.deck + r.size - 0.12);
            let aim = e.p + e.forward() * 2.;
            e.p = vmin(vmax(e.p, lo), hi);
            e.look_at(aim);
            e.fov = 62.;
        }
        e
    }
    pub fn water_depth(&self, p: V2) -> f32 { max(0., if self.terrain.is_some() { self.water.height(p) } else { 0. } - self.ground(p.x, p.y)) }
    /// Triangles of the standing structure, refreshed when the housing changed.
    pub fn structure_index(&self) -> Ref<'_, SurfaceIndex> {
        // A nested query while an outer one is borrowed never needs a refit.
        if self.built_stamp.get() != Some(self.housing.revision) {
            self.built.borrow_mut().fit(&self.housing.solids, self.housing.revision);
            self.built_stamp.set(Some(self.housing.revision));
        }
        self.built.borrow()
    }
    /// Marks a face of a machine. The machine's number and the face follow it.
    const ON_MACHINE: i32 = 1 << 30;
    /// `add(point, normal, gap, face)` for the nearest solid face in reach.
    pub fn timber_solids(&self, p: V3, radius: f32, mut add: impl FnMut(V3, V3, f32, i32)) {
        let skin = &self.housing.solids.v;
        if skin.is_empty() && self.machines.all.is_empty() { return; }
        let limit = radius + 0.0015;
        let (lo, hi) = (p - limit, p + limit);
        let (mut best, mut face, mut at) = (sq(limit), -1, V3::ZERO);
        let mut near = |v: &[Vertex], start: i32, code: i32| for (k, t) in v.chunks_exact(3).enumerate() {
            let (a, b, c) = (t[0].pos(), t[1].pos(), t[2].pos());
            if vmin(a, vmin(b, c)).gt(hi).any() || vmax(a, vmax(b, c)).lt(lo).any() { continue; }
            if code == 0 && !matches!(t[0].attrs & 255, STONE | HANDLE | TIMBER | FALLEN) { continue; }
            let q = mineral::closest_point(p, a, b, c);
            let d = distance_squared(p, q);
            if d < best { best = d; face = code | (start + 3 * k as i32); at = q; }
        };
        if !skin.is_empty() { self.structure_index().visit(lo, hi, |start, end| near(&skin[start as usize..end as usize], start, 0)); }
        for (i, m) in self.machines.all.iter().enumerate() { m.body().faces(lo, hi, &mut |m, first, end| near(&m.v[first as usize..end as usize], first, Self::ON_MACHINE | (i as i32) << 24)); }
        if face >= 0 { add(at, if best > 1.0e-12 { unit(p - at) } else { Y }, best.sqrt() - radius, face); }
    }
    pub fn timber_house(&mut self, hit: &TimberStrike, face: i32) {
        let energy = hit.joules * 0.29;
        let machine = face > 0 && face & Self::ON_MACHINE != 0;
        let (source, face) = if machine { (face >> 24 & 63, face & 0xffffff) } else { (-1, face) };
        let material = if machine { STEEL } else { let Some(v) = usize::try_from(face).ok().and_then(|i| self.housing.solids.v.get(i)) else { return }; v.attrs & 255 };
        if hit.joules <= 0.1 || energy <= self.frame_hit.energy { return; }
        let f = &mut self.frame_hit;
        f.surface = if machine { Impact::Machine } else { Impact::House };
        f.source = source;
        f.stone = true;
        f.point = hit.point;
        f.normal = hit.normal;
        f.face = face;
        f.material = material;
        f.energy = energy;
        f.momentum = hit.impulse;
        f.motion = -hit.normal;
        f.contacts = vec![hit.point];
    }
    pub fn finish_timber(&mut self) {
        if !self.frame_hit.valid() { return; }
        let hit = std::mem::take(&mut self.frame_hit);
        if hit.surface == Impact::Machine {
            crate::machines::Machines::struck(self, &hit, 0.002);
            self.actions.sound(Cue::Knock);
        } else if Housing::impact(self, &hit) {
            self.actions.sound(Cue::Knock);
            self.update_cover();
        }
    }
    pub fn anchor_support(&self, anchor: u32) -> V2 {
        let k = (anchor as usize).wrapping_sub(1);
        let Some(&id) = self.anchor_cells.get(k) else { return V2::ZERO };
        let id = id as usize;
        // A small stone loses support as the material beneath it is
        // excavated. It can sink into the cavity or be buried by deposits.
        // The same shift is used for the tool sweep, falling wood and GPU.
        if self.anchor_stone[k] { return v2(self.bed.cells[id].offset(), 0.); }
        self.support_mask.get(id).copied().unwrap_or_else(|| self.bed.supports[id])
    }
    pub fn sync_anchors(&mut self) {
        self.rock_index.shifts.resize(self.anchor_cells.len(), 0.);
        let mut lift = 0f32;
        for k in 0..self.anchor_cells.len() {
            if !self.anchor_stone[k] { continue; }
            let shift = self.bed.cells[self.anchor_cells[k] as usize].offset();
            if self.base.terrain.is_some() && shift != self.rock_index.shifts[k] {
                self.rock_revision += 1;
                let site = self.bed.cells[self.anchor_cells[k] as usize].site;
                if self.plots.used() { self.rock_changes.push((site - Self::BOULDER, site + Self::BOULDER)); }
            }
            self.rock_index.shifts[k] = shift;
            lift = max(lift, shift);
        }
        self.stone_contact.max_lift(lift);
    }
    /// No rock reaches further than this from where it is anchored.
    const BOULDER: f32 = 5.;
    pub fn index_rocks(&mut self) { self.index_rocks_near(V2::splat(f32::NEG_INFINITY), V2::splat(f32::INFINITY)); }
    /// Index all rock again after a change between two corners.
    pub fn index_rocks_near(&mut self, low: V2, high: V2) { self.index_rocks_from(0, low, high); }
    /// The same where the mesh only changed from one corner on.
    pub fn index_rocks_from(&mut self, first: usize, low: V2, high: V2) {
        self.rock_revision += 1;
        if self.plots.used() { self.rock_changes.push((low, high)); }
        self.rocks_kept = self.rocks_kept.min(first);
        self.rock_index.build(&self.props, first as i32, true);
        self.stone_contact.follow(&self.props, first);
        self.sync_anchors();
    }
    pub fn strike_stone(&mut self, hit: &StoneStrike) -> StoneEffect {
        let effect = StoneDamage::strike(self, hit);
        self.stone_effect(&effect);
        effect
    }
    pub fn stone_effect(&mut self,effect:&StoneEffect) {
        if effect.work>0. || effect.changed(){
            self.events.push(serde_json::json!({"event":"stone","source":effect.source,"work_J":effect.work,
                "released_mg":effect.milligrams,"cells":effect.atoms,"fragments":effect.fragments}));
        }
        if effect.changed() {
            self.index_rocks_near(effect.low - 0.1, effect.high + 0.1);
            let mut debris = std::mem::take(&mut self.forest.debris);
            debris.rock_changed(self, effect.low, effect.high);
            self.forest.debris = debris;
            Meadow::rock_changed(self, effect.low, effect.high);
            self.forest.support_revision = -1;
            self.actions.bow.bed = -1;
        }
    }
    pub fn arrow_impact(&mut self, s: &mut Shaft, start: V3, end: V3) { FreeImpact::arrow(self, s, start, end); }
    pub fn timber_contact(&mut self, hit: &TimberStrike, rock: bool) {
        if !rock || hit.joules < 1. { return; }
        let (mut face, mut best) = (-1, sq(0.025f32));
        self.rock_index.nearby(hit.point - 0.026, hit.point + 0.026, |i| {
            if !mineral::usable(&self.props, i, false) { return; }
            let t = &self.props.v[i as usize..i as usize + 3];
            let q = hit.point - Y * stone_offset(self, t[0].anchor());
            let d = distance_squared(q, mineral::closest_point(q, t[0].pos(), t[1].pos(), t[2].pos()));
            if d < best { best = d; face = i; }
        });
        if face >= 0 { self.strike_stone(&StoneStrike { face, point: hit.point, motion: -hit.normal, energy: hit.joules, driver: StoneDriver::Timber, ..Default::default() }); }
    }
    pub fn available(&self, p: V2) -> bool { !self.study && p.x.abs() < 2.05 && p.y > 5.7 && p.y < 11. }
    pub fn clearing(&self, p: V2) -> bool {
        self.available(p) || (!self.study && (p.x + 2.14).abs() < 1.39 && (p.y - 7.45).abs() < 3.574)
    }
    pub fn solid(&mut self, p: V2, radius: f32, collision: f32) {
        if collision > 0. { self.trunks.push(Support { p, radius: collision, tree: -1 }); }
        if self.terrain.is_none() && (p.x < Bed::X0 - radius || p.y < Bed::Z0 - radius || p.x > Bed::X1 + radius || p.y > Bed::Z1 + radius) { return; }
        self.bed.nearby_mut(p, radius, |bed, id| {
            let c = &mut bed.cells[id as usize];
            if distance(c.site, p) < radius { c.fixed = true; }
        });
    }
    /// The mesh that receives a tree: a workable specimen or fixed scenery.
    pub fn tree(&mut self, p: V3, h: f32, lock: f32, radius: f32) -> &mut Mesh {
        self.solid(p.xz(), lock, radius);
        if self.study || p.z < -1.7 || p.z > 22. || p.x.abs() > 18. { return &mut self.props; }
        let index = self.forest.trees.len();
        self.trunks.last_mut().unwrap().tree = index as i32;
        let mut tree = Tree { base: p, height: h, radius, ..Default::default() };
        treeparts::record(&mut tree.shape, specimen_id(0x360000 + self.scene as u64, index as u32));
        self.forest.trees.push(tree);
        &mut self.forest.trees[index].shape
    }
    pub fn update_cover(&mut self) {
        let structure = self.structure_revision != self.housing.footprint_revision;
        if structure {
            self.structure_revision = self.housing.footprint_revision;
            self.covered.clear();
            if !self.housing.houses.is_empty() || !self.paved.is_empty() {
                self.covered.extend((0..self.bed.cells.len() as i32).filter(|&i| {
                    let p = self.bed.cells[i as usize].site;
                    self.housing.occupied(p) || self.paved.iter().any(|f| f.covers(p, 0.02))
                }));
            }
            Survival::restore_world(self);
        }
        // New land adds columns without disturbing any.
        let longer = !self.covered.is_empty() && self.support_mask.len() != self.bed.supports.len();
        if structure || longer || self.support_revision != self.bed.revision {
            self.sync_anchors();
            if self.covered.is_empty() {
                self.support_mask.clear();
            } else {
                if self.bed.terrain.is_some() {
                    let reset = structure || longer || self.support_mask.is_empty();
                    self.support_mask.resize(self.bed.supports.len(), V2::ZERO);
                    self.bed.sync_supports(&mut self.support_mask, if reset { -1 } else { self.support_revision });
                } else {
                    self.support_mask.clear();
                    self.support_mask.extend(self.bed.supports.iter());
                }
                for &i in &self.covered { self.support_mask[i as usize].y = 2.; }
            }
            self.support_revision = self.bed.revision;
        }
    }
    /// A vertex has 16 bits for the number of its anchor.
    pub(crate) const ANCHORS: usize = 65535;
    pub fn anchor(&mut self, start: usize, p: V2) -> Res {
        let id = self.bed.at(p);
        if id < 0 || start == self.props.v.len() { return Ok(()); }
        if self.anchor_cells.len() >= Self::ANCHORS {
            // Stones of a land walked from end to end just stay where they are.
            if self.plots.used() { return Ok(()); }
            fail!("Too many anchored objects");
        }
        self.anchor_cells.push(id);
        self.anchor_stone.push(self.props.v[start].attrs & 255 == STONE);
        let anchor = (self.anchor_cells.len() as u32) << 16;
        let dy = self.bed.native(id, p) - self.height(p.x, p.y);
        for v in &mut self.props.v[start..] {
            *v = v.plain();
            v.attrs |= anchor;
            v.y += dy;
        }
        Ok(())
    }
    /// A capsule rolling past rock sees the same anchored and scarred
    /// triangle skin as a blade. Clip to the body above the step height
    /// before projecting onto the player's plane of motion.
    pub fn slide_rock(&self, mut p: V2, previous: V2, ground_height: f32) -> V2 {
        let (low, high) = (ground_height + 0.416, ground_height + 1.72);
        let (lo, hi) = (up(p - PLAYER, low), up(p + PLAYER, high));
        if !self.stone_contact.may_touch(up(p, low + PLAYER), PLAYER + 0.001) { return p; }
        for _ in 0..2 {
            let mut correction = V2::ZERO;
            let mut deepest = 0.00001f32;
            self.rock_index.nearby(lo, hi, |face| {
                let t = &self.props.v[face as usize..face as usize + 3];
                if t[0].attrs & 255 != STONE { return; }
                let lift = Y * self.rock_index.offset(&t[0]);
                let (mut tri, mut n) = ([V3::ZERO; 8], 3);
                for k in 0..3 { tri[k] = t[k].pos() + lift; }
                if vmax(tri[0], vmax(tri[1], tri[2])).lt(lo).any() || vmin(tri[0], vmin(tri[1], tri[2])).gt(hi).any() { return; }
                for (y, side) in [(low, 1f32), (high, -1.)] {
                    let (mut out, mut count) = ([V3::ZERO; 8], 0);
                    for i in 0..n {
                        let (a, b) = (tri[i], tri[(i + 1) % n]);
                        let (inside, next) = ((a.y - y) * side >= 0., (b.y - y) * side >= 0.);
                        if inside { out[count] = a; count += 1; }
                        if inside != next { out[count] = blend(a, b, (y - a.y) / (b.y - a.y)); count += 1; }
                    }
                    if count == 0 { return; }
                    (tri, n) = (out, count);
                }
                for i in 0..n {
                    let a = tri[i].xz();
                    let d = tri[(i + 1) % n].xz() - a;
                    let q = a + d * saturate(dot(d, p - a) / max(1.0e-12, length_squared(d)));
                    let dist = distance(p, q);
                    if dist < 0.00001 || PLAYER - dist < deepest { continue; }
                    let normal = (p - q) / dist;
                    if dot(p - previous, normal) >= 0. { continue; }
                    deepest = PLAYER - dist;
                    correction = normal * deepest;
                }
            });
            if deepest <= 0.00001 { break; }
            // Do not teleport a player who was already standing in a
            // narrow gap when terrain, deposits or a support changed.
            p += correction * min(1., distance(p, previous) / deepest);
        }
        p
    }
    /// Walk along a sheet of steel, never through it. An opening must fit
    /// the whole person.
    fn slide_steel(&self, p: V2, previous: V2, floor: f32) -> V2 {
        if self.ordnance.plates.is_empty() && self.machines.all.is_empty() { return p; }
        let blocked = |p: V2| {
            let d = p - previous;
            if length_squared(d) < 1e-12 { return None; }
            let ahead = p + normalize(d) * PLAYER;
            let side = v2(-d.y, d.x) / d.len() * (0.8 * PLAYER);
            [0.25, 0.9, 1.55].iter().find_map(|&h| [0., 1., -1.].iter().find_map(|&k| {
                let (a, b) = (previous + side * k, ahead + side * k);
                let (a, b) = (v3(a.x, floor + h, a.y), v3(b.x, floor + h, b.y));
                self.ordnance.plates.iter().find_map(|s| s.shell.trace(a, b, 0.2, f32::INFINITY, f32::INFINITY)).map(|t| t.normal)
                    .or_else(|| self.trace_machine(a, b).map(|t| t.1.normal))
            }))
        };
        let Some(normal) = blocked(p) else { return p };
        let n = normal.xz();
        if length_squared(n) < 1e-6 { return previous; }
        let n = normalize(n);
        let along = previous + (p - previous) - n * dot(p - previous, n);
        if blocked(along).is_some() { previous } else { along }
    }
    pub fn constrain(&self, mut p: V2, previous: V2, lift: f32) -> V2 {
        if let Some(r) = self.room {
            let reach = r.size.xz() - V2::splat(PLAYER + 0.05);
            let q = p - r.deck.xz();
            return self.slide_steel(r.deck.xz() + v2(clamp(q.x, -reach.x, reach.x), clamp(q.y, -reach.y, reach.y)), previous, r.deck.y);
        }
        for obj in self.trunks.iter().filter(|obj| obj.tree != -2) {
            let d = p - obj.p;
            let radius = 0.206 + obj.radius;
            if length_squared(d) < radius * radius { p = obj.p + if length_squared(d) < 1.0e-8 { v2(1., 0.) } else { normalize(d) } * radius; }
        }
        p = if self.terrain.is_some() { self.bed.extent.hold(p) } else { v2(clamp(p.x, -18., 18.), clamp(p.y, -1.7, 22.)) };
        let previous_height = self.floor(previous) + max(0., lift);
        p = self.slide_rock(p, previous, previous_height);
        if !self.forest.wood.is_empty() { p = self.forest.constrain(p, self.floor(p)); }
        p = self.storage.constrain(p, previous);
        if self.home.marked() {
            let (home, d) = (self.home.position(), |q: V2, home: V2| distance_squared(q, home));
            if d(p, home) < sq(0.31) && d(previous, home) > d(p, home) { return previous; }
        }
        for other in self.party.players.iter().filter(|a|a.present()){
            let q=other.body.pose[anatomy::HIPS].origin;
            let d=p-q.xz();
            if (q.y-previous_height).abs()<1.9 && length_squared(d)<sq(2.*PLAYER) && length_squared(d)<distance_squared(previous,q.xz()) {return previous;}
        }
        p = self.housing.constrain(p, previous);
        p = self.slide_steel(p, previous, previous_height);
        if self.floor(p) > previous_height + 0.435 { previous } else { p }
    }
    pub fn floor(&self, p: V2) -> f32 {
        if let Some(room) = self.room { return room.deck.y; }
        self.housing.floor(p, wood_support(self, p.x, p.y)) }
    /// Everything loose or growing that a moving solid passes through.
    fn brush(&mut self, sweep: &mut PlantSweep, solid: Option<&mut WoodImpact>) {
        self.forest.debris.brush(sweep);
        let clock = self.meadow.clock;
        self.forest.brush(sweep, clock, solid);
    }
    /// Speed that remains after the work spent on plants.
    fn slowed(sweep: &PlantSweep) -> f32 { (1. - saturate(sweep.spent / max(0.00001, sweep.energy))).sqrt() }
    /// Plant contact is evaluated only on committed motion. Forecasts stay
    /// read-only and a blocking wall truncates every path on the same tick.
    pub fn sweep_plants(&mut self, edge: &StoneEdge, a: &shaping::Frame, b: &shaping::Frame, dt: f32, solid: &mut WoodImpact, driven: bool) -> f32 {
        let mut sweep = PlantSweep::default();
        sweep.sweep(edge, a, b, dt, if solid.valid() { solid.fraction } else { 1. }, driven);
        if sweep.path.is_empty() { return 1.; }
        self.brush(&mut sweep, Some(solid));
        let sharp = sweep.sharp;
        self.meadow.brush(&self.bed, &mut sweep, sharp);
        if solid.valid() && sweep.spent > 0. {
            let ratio = max(0., 1. - sweep.spent / solid.energy);
            solid.energy *= ratio;
            solid.momentum *= ratio.sqrt();
        }
        Self::slowed(&sweep)
    }
    pub fn shaft_plants(&mut self, shaft: &mut Shaft, from: V3, to: V3) {
        let energy = 0.5 * shaft.object.milligrams() as f32 * 1.0e-6 * length_squared(shaft.velocity);
        let mut sweep = PlantSweep { sharp: true, radius: 0.0015, energy, ..Default::default() };
        sweep.add(from, to, shaft.velocity);
        self.brush(&mut sweep, None);
        self.meadow.brush(&self.bed, &mut sweep, false);
        shaft.velocity *= Self::slowed(&sweep);
    }
    pub fn part_leaves(&mut self, base: V3, height: f32, velocity: V3) {
        let speed = length_squared(velocity);
        let mut sweep = PlantSweep { radius: 0.174, energy: 28. * speed, ..Default::default() };
        // Keep occupied space clear when a walker stops inside a
        // crown. The solver is still dormant outside the leaf bounds.
        sweep.add(base + Y * 0.2, base + Y * height, if speed < 0.0025 { V3::ZERO } else { velocity });
        let clock = self.meadow.clock;
        self.forest.brush(&mut sweep, clock, None);
    }
    pub fn brush_foot(&mut self, at: V3, ahead: V2, pace: f32, drop: f32) {
        let motion = up(ahead * pace, -drop);
        let direction = up(ahead, 0.);
        let mut sweep = PlantSweep { radius: 0.075, energy: 1.9 * length_squared(motion), ..Default::default() };
        sweep.add(at - direction * 0.076, at + direction * 0.088, motion);
        self.brush(&mut sweep, None);
        self.meadow.kick(&mut sweep);
    }
    pub fn step_on_soil(&mut self, p: V2, ahead: V2, pace: f32, landing: f32) {
        if self.room.is_some() || !self.bed.contains(p) { return; }
        let y = self.ground(p.x, p.y);
        if self.floor(p) > y + 0.003 || wood_support(self, p.x, p.y) > y + 0.012 { return; }
        let inv = &self.survival.inv;
        let carried = inv.grams() as f32 * 0.001 + inv.hauled().map_or(0., |log| 0.23 * log.grams as f32 * 0.001);
        let kg = 72. + carried;
        // Two contact patches roll from the heel onto the forefoot.
        // The knees take most of the landing work before the bed yields.
        let speed = 0.17 + 0.074 * pace;
        let energy = kg * (0.5 * sq(speed) + 0.046 * sq(landing));
        let impulse = kg * (speed + 0.24 * landing);
        let mut change = 0;
        for (t, share) in [(-0.066, 0.42), (0.067, 0.58)] {
            let q = p + ahead * t;
            let point = up(q, self.ground(q.x, q.y));
            change += press_soil(&mut self.bed, &TimberStrike { point, normal: Y, local: V3::ZERO, joules: energy * share, impulse: impulse * share, limb: -1 }, 0., V2::ZERO);
        }
        if change != 0 { self.bed.update_meshes(); }
    }
    pub fn step(&mut self, eye: Eye, dt: f64) { self.advance_frame(eye,dt,false,true); }
    pub fn display_vertex_count(&self)->usize {
        self.moving.v.len()+self.deferred_heads.map_or(0, |_| self.meadow.flowers.heads.iter().enumerate()
            .filter(|(i,_)|Blossoms::visible(&self.meadow,&self.support_mask,*i)).map(|(_,h)|h.end-h.first).sum())
    }
    /// Only callers publishing a display snapshot may defer vertex expansion.
    /// Synchronous gameplay and archive tests always receive complete meshes.
    pub fn step_for_display(&mut self, eye:Eye, dt:f64) { self.display_tick(eye,dt,true); }
    /// One of several ticks before a picture. Only the last is published.
    pub fn display_tick(&mut self,eye:Eye,dt:f64,publish:bool) {
        let cfg=crate::scheduler::config();
        let defer=publish && cfg.geometry && !cfg.reference && self.meadow.flowers.points.len()>=16384;
        self.advance_frame(eye,dt,defer,publish);
    }
    fn advance_frame(&mut self, eye: Eye, dt: f64, defer:bool, publish:bool) {
        let _simulation = crate::profile::Phase::Simulation.begin();
        self.seen_from = eye;
        crate::hollow::open_hollows(self);
        if self.body.active { self.body.suit(self.build_of(self.party.active)); }
        for i in 0..self.party.players.len() { let build = self.build_of(self.party.players[i].id); self.party.players[i].body.suit(build); }
        self.guest_steps(dt,publish);
        Bloomery::exert(self);
        crate::plots::Plots::advance(self, eye, dt as f32);
        crate::aid::advance(self,eye,dt as f32);
        crate::handcraft::Carving::advance(self, eye, dt as f32);
        let spade = if self.tool.primitive { self.survival.inv.find(self.actions.held) } else { None };
        if spade.as_ref().is_some_and(|s| s.id != self.tool.implement) { self.tool.fit(spade.as_ref()); }
        {
            let (housing, plates, machines, index, props, forest) = (&self.housing, &self.ordnance.plates, &self.machines, &self.rock_index, &self.props, &self.forest);
            self.tool.advance_behind(&mut self.bed, eye, dt, |a, b| crate::nature::solid(housing, plates, machines, index, props, forest, a, b));
        }
        if self.terrain.is_some() { WaterSystem::advance(self, eye, dt); }
        self.moving.v.clear();
        self.clouds.clear();
        self.glows.clear();
        self.parts.clear();
        self.focus = None;
        Storage::update(self);
        Survival::update_world(self);
        Actions::update(self, eye, dt);
        if self.ordnance.pace != 1. { crate::ordnance::Ordnance::step(self, dt as f32); }
        let mut release = std::mem::take(&mut self.housing.release);
        release.advance(self, dt as f32);
        self.housing.release = release;
        self.finish_timber();
        if !self.housing.structure.nodes.is_empty() && self.housing.structure.revision != self.bed.revision {
            self.housing.structure.revision = self.bed.revision;
            Housing::settle_frame(self);
        }
        crate::machines::Machines::advance(self, dt as f32);
        Home::advance(self, eye, dt);
        Industry::advance(self, eye, dt as f32);
        Meadow::advance(self, eye, dt);
        Housing::update(self, eye);
        self.update_cover();
        let _geometry = crate::profile::Phase::Geometry.begin();
        if publish {self.draw_party();}
        Actions::draw(self, eye);
        // Between two pictures only a swing under way needs the estimate.
        self.aim.owed += dt as f32;
        if publish || self.actions.swing > 0. {
            let owed = std::mem::take(&mut self.aim.owed);
            AimCache::draw(self, eye, owed);
        }
        if dt > 0. { AimCache::prepare(self, eye); }
        // Multiple fixed ticks can precede a single presentation. Only
        // pure vertex expansion can be skipped on those intermediate ticks.
        if publish {
            crate::opened::Opened::follow(self);
            self.forest.draw(&mut self.moving, &self.opened, self.look);
            Home::draw(self);
            self.housing.release.draw(&mut self.moving, self.look);
            crate::ordnance::Ordnance::draw(self);
            crate::machines::Machines::draw(self, eye.p);
        }
        if !self.study { Wildlife::step(self, eye, dt); }
        self.deferred_heads=None;
        if publish {
            if self.housing.active { self.moving.v.extend_from_slice(&self.housing.preview.v); }
            tool_mesh(&mut self.moving, &self.tool, spade.as_ref());
            mower_mesh(&mut self.moving, &self.meadow.mower);
            self.deferred_heads=defer.then_some(self.moving.v.len());
            if !defer { Blossoms::living(&mut self.moving, &self.meadow, &self.bed, &self.support_mask); }
        }
        self.litter.update(&mut self.moving, &self.meadow);
        crate::hollow::open_hollows(self);
    }
    pub fn ground(&self, x: f32, z: f32) -> f32 {
        let p = v2(x, z);
        if let Some(room) = self.room { return room.deck.y; }
        if self.terrain.is_some() { return self.bed.ground(p); }
        let k = self.bed.at(p);
        if k < 0 { self.height(x, z) } else { self.bed.sample(k, p) }
    }
    pub fn grass_camera(&self, f: f32) -> Eye {
        let (x, z) = (-2.12, 11.14 - 5.47 * f);
        Eye::new(v3(x, self.height(x, z) + 1.58, z), 0., -0.842)
    }
    pub fn camera(&self, t: f32) -> Eye {
        if self.terrain.is_some() { return self.spawn; }
        let z = 14. - t * 12.;
        let x = self.path(z);
        let mut e = Eye::at(v3(x, self.height(x, z) + 1.58, z));
        e.look_at(match self.scene { 1 => v3(0.16, 2.14, -5.4), 2 => v3(0.3, 4.1, -18.), _ => v3(-0.6, 2.15, -15.) });
        e
    }
    pub fn build(&mut self, caps: Option<&mut dyn TerrainCaps>) -> Res {
        if self.terrain.is_some() { return valley(self); }
        const S: f32 = 0.25;
        for j in -200..124 {
            for i in -160..160 {
                let (x, z) = (i as f32 * S, j as f32 * S);
                if Layout::inside(v2(x, z)) { continue; }
                let at = |x: f32, z: f32| v3(x, self.base.height(x, z), z);
                let (a, b, c, d) = (at(x, z), at(x, z + S), at(x + S, z + S), at(x + S, z));
                self.land.quad(a, b, c, d, self.base.tint(x, z, (a.y + b.y + c.y + d.y) * 0.25), EARTH);
            }
        }
        self.bed.create(&self.base, self.style, caps);
        skyline(&mut self.props, self.base.scene);
        match self.scene {
            1 => {
                self.sun = unit(v3(-0.344, 0.85, 0.37));
                mill_glen(self)?;
                if !self.study { riverbend(self); }
            }
            2 => {
                self.sun = unit(v3(0.74, 0.539, -0.431));
                tarn(self);
            }
            _ => self.coast(),
        }
        garden(self)?;
        stones(self)?;
        self.forest.rebuild(false);
        self.index_rocks();
        grassland(self);
        Blossoms::grow(self);
        let mut debris = std::mem::take(&mut self.forest.debris);
        debris.ground_litter(self);
        self.forest.debris = debris;
        if !self.study {
            Survival::seed_world(self);
            populate_windfall(self);
            self.forest.rebuild(false);
        }
        self.update_cover();
        Ok(())
    }
    /// The order of the random draws is part of the landscape.
    fn coast(&mut self) {
        let mut r = RNG::new(8743);
        let p = v3(-7., self.height(-7., -28.) - 0.12, -28.);
        if self.study {
            lighthouse(&mut self.props, p);
            cottage(&mut self.props, p + v3(3.05, -0.72, 0.41), 0.19, 0.872, 0xb64632, 0xffdaa5);
            cottage(&mut self.props, p + v3(5.42, -1.79, 1.28), -0.24, 0.62, 0xce5b2f, 0xffdaa5);
        } else {
            match self.island { 1 => sea_arch(&mut self.props), 2 => wind_tree(&mut self.props, p), _ => {} }
            littoral(self);
        }
        let chalk = 0xe6d5af;
        for _ in 0..126 {
            let (s, c) = (r.f() * TAU).sin_cos();
            let d = r.range(0.79, 1.27);
            let (x, z) = (-7. + c * 10. * d, -28. + s * 6. * d);
            let h = self.height(x, z);
            let s = r.range(0.56, 2.55);
            let color = shade(chalk, r.range(0.72, 1.09));
            rock(&mut self.props, Rock::Chalk, WEATHERED, &mut r, v3(x, h - 0.6 * s, z), v3(s, 1.08 * s, 0.92 * s), color);
            if h > 0.22 && r.chance(0.46) { r.skip(2 + 7 * 6 + 9 * 4); }
        }
        for _ in 0..15 {
            let (x, z) = (r.range(-15., -9.), r.range(-31., -26.));
            let y = self.height(x, z);
            if y > 0.51 {
                let h = r.range(1.77, 4.28);
                plant(&mut self.props, treeparts::Species::Pine, &mut r, v3(x, y, z), h, 0x366747, 0);
            }
        }
        r = RNG::new(109383);
        for _ in 0..100 {
            let (x, z) = (r.range(8., 19.), r.range(-14., 1.));
            let h = self.height(x, z);
            if h < -0.64 { continue; }
            let s = r.range(0.39, 2.9);
            let color = shade(chalk, r.range(0.73, 1.08));
            rock(&mut self.props, Rock::Chalk, WEATHERED, &mut r, v3(x, h - s * 0.21, z), v3(s, s * 1.81, 0.92 * s), color);
            if h > 1.2 && r.chance(0.58) {
                let root = v3(x, h + s * 0.83, z);
                let height = r.range(2.3, 4.8);
                let reach = z >= -1.7 && x.abs() <= 18.;
                let source = if reach { self.tree(root, height, height * 0.063, height * 0.038) } else { &mut self.props };
                plant(source, treeparts::Species::Pine, &mut r, root, height, 0x42754d, 0);
            }
        }
        r = RNG::new(932175);
        for _ in 0..152 {
            let (z, x) = (r.range(1.8, 27.), r.range(-25., 25.));
            let off = (x - self.path(z)).abs();
            let y = self.height(x, z);
            if off < 5.7 || y < 1. { continue; }
            let h = r.range(3.3, 8.5);
            let p = v3(x, y - 0.1, z);
            let color = mix_color(0x24634e, 0x8ea33f, r.f() * 0.74);
            plant(self.tree(p, h, h * 0.063, h * 0.038), treeparts::Species::Pine, &mut r, p, h, color, (off < 9. && z < 18.) as i32);
        }
        for (x, z) in [(-5.14, 10.04), (2.42, 11.62), (4.79, 5.21), (-8.54, 4.58), (-3.6, 17.33), (2.7, 16.65)] {
            let base = v3(x, self.height(x, z), z);
            let h = r.range(5.44, 7.83);
            plant(self.tree(base, h, 0.41, 0.254), treeparts::Species::Pine, &mut r, base, h, 0x36774a, 2);
        }
    }
}
