//! What the land does to every change, given time. Ground creeps, slumps and
//! grows over, grass stands up again and what was cut from it withers, chips
//! sink into the soil and wood rots where it is damp.
//!
//! Nothing here knows what a player made. A hole stays open for as long as
//! something solid holds its walls and a roof keeps the weather out.
use crate::matter::{LITTER, LOAM, SUBSTANCES, Units};
use crate::world::*;

/// Ticks between two visits to the same place. Work is spread over the batches.
pub const PERIOD: u64 = 64 * 120;
const BATCHES: u64 = 16;
const STRIDE: u64 = PERIOD / BATCHES;
/// Seconds of weather in one visit.
pub const SPELL: f32 = PERIOD as f32 / 120.;

/// Every rate at which nature works, for open and fairly damp ground.
mod pace {
    /// Creep of loose loam down its own slope, in square metres per second.
    pub const CREEP: f32 = 9.0e-6;
    /// Seconds for a shallow print to rebound by about two thirds.
    pub const REBOUND: f32 = 210.;
    /// Silt and litter gathering in a hollow, in metres per second.
    pub const SILT: f32 = 0.009 / 3600.;
    /// Seconds before turf closes over bare soil.
    pub const TURF: f32 = 1500.;
    /// Seconds for a bent blade to lose two thirds of its crease.
    pub const STAND: f32 = 130.;
    /// Seconds before a loose clipping or torn leaf has withered.
    pub const WITHER: f32 = 600.;
    /// Seconds for a cut blade to grow back completely.
    pub const GROW: f32 = 5400.;
    /// Seconds for rain to take two thirds of a spot of blood.
    pub const WASH: f32 = 200.;
    /// Seconds for a chip of one gram to sink out of sight.
    pub const SINK: f32 = 1500.;
}

/// Moisture of the soil at a place.
pub(crate) fn damp(w: &World, p: V2) -> f32 {
    if let Some(g) = &w.terrain { let h = g.height(p); return g.moisture_at(p, h, h - g.level(p)); }
    w.bed.cells.get(w.bed.at(p) as usize).map_or(0.5, |c| c.moisture)
}
/// Shelter and moisture at one place, from what stands there now.
#[derive(Clone, Copy, Debug)]
pub struct Exposure { pub wet: f32, pub roofed: bool, pub drowned: bool, pub flow: f32 }

/// Whether anything solid covers a point from the rain.
pub fn roofed(w: &World, p: V3) -> bool {
    let (from, to) = (p + Y * 0.04, p + Y * 9.);
    crate::actions::blocked(w, from, to)
}
pub fn exposure(w: &World, p: V3, moisture: f32) -> Exposure {
    let depth = w.water.height(p.xz()) - p.y;
    let drowned = w.terrain.is_some() && depth > 0.;
    let roofed = !drowned && roofed(w, p);
    Exposure { wet: if drowned { 1. } else if roofed { 0.18 * moisture } else { 0.25 + 0.75 * moisture }, roofed, drowned,
        flow: if drowned { length(w.water.current(p.xz())) } else { 0. } }
}
/// Whether a wall, sheet, machine, rock or timber between two columns holds the higher
/// one back. Soil that would slide and soil that creeps ask the same question.
pub fn solid(housing: &Housing, plates: &[crate::ordnance::Plate], machines: &crate::machines::Machines, index: &ContactIndex, rocks: &Mesh, forest: &Forest, high: V3, low: V3) -> bool {
    let y = 0.5 * (high.y + low.y);
    let (a, b) = (v3(high.x, y, high.z), v3(low.x, y, low.z));
    let hit = &mut { V3::ZERO };
    housing.trace(a, b).is_some() || plates.iter().any(|p| p.shell.trace(a, b, 0., f32::INFINITY, f32::INFINITY).is_some())
        || machines.trace(a, b).is_some() || index.trace(rocks, a, b, hit) || forest.index.trace(&forest.standing, a, b, hit)
}
fn held(w: &World, high: V3, low: V3) -> bool { solid(&w.housing, &w.ordnance.plates, &w.machines, &w.rock_index, &w.props, &w.forest, high, low) }
/// A fixed draw for one thing in one visit, so a reloaded world goes on alike.
pub(crate) fn chance(key: u64, age: u64, kind: i32) -> f32 {
    random2((key ^ key >> 32) as i32, (age / PERIOD) as i32 ^ kind << 24, 0x6e617475)
}
/// Chance that something with this expected life ends within one visit.
fn within(life: f32) -> f32 { 1. - (-SPELL / max(1., life)).exp() }

pub fn advance(w: &mut World) {
    if w.study || !w.age.is_multiple_of(STRIDE / 4) { return; }
    let batch = w.age / STRIDE % BATCHES;
    match w.age / (STRIDE / 4) % 4 {
        0 => ground(w, batch),
        1 => { grass(w, batch); blood(w, batch); }
        2 => chips(w, batch),
        _ => crate::weathering::wood(w, batch),
    }
}
/// Let time pass over the land alone, for a study of its slow changes.
pub fn elapse(w: &mut World, hours: f32) {
    for _ in 0..(hours * 3600. * 120. / (STRIDE / 4) as f32) as u64 {
        w.age = (w.age / (STRIDE / 4) + 1) * (STRIDE / 4);
        w.forest.now = w.age;
        advance(w);
        if w.terrain.is_some() { w.water.banks(&mut w.bed); }
        for _ in 0..8 {
            let (housing, plates, machines, index, props, forest) = (&w.housing, &w.ordnance.plates, &w.machines, &w.rock_index, &w.props, &w.forest);
            w.bed.settle_behind(|a, b| solid(housing, plates, machines, index, props, forest, a, b));
        }
    }
    w.bed.update_meshes();
}
/// A tile of ground is visited as a whole, so its picture changes once.
fn turn(bed: &Bed, source: i32, batch: u64) -> bool { hash32(bed.tile_of(source) as u32) as u64 % BATCHES == batch }

fn ground(w: &mut World, batch: u64) {
    let sources: Vec<i32> = w.bed.modified.iter().copied().filter(|&s| turn(&w.bed, s, batch)).collect();
    if sources.is_empty() { return; }
    struct Flow { from: i32, to: i32, amount: Units }
    let mut flows = Vec::new();
    let mut fates = Vec::with_capacity(sources.len());
    // Read the whole tile first. The result cannot depend on visiting order.
    for &source in &sources {
        let id = w.bed.disturbed(source);
        let c = &w.bed.cells[id as usize];
        if c.fixed { continue; }
        let off = c.offset();
        let here = up(c.site, c.elevation());
        let open = exposure(w, here, c.moisture);
        for r in w.bed.rims.of(c) {
            if r.other < 0 { continue; }
            let o = &w.bed.cells[r.other as usize];
            let diff = off - o.offset();
            // Every pair is handled once, by the disturbed side. Between two
            // disturbed columns the higher one gives.
            if diff.abs() < 0.0035 || o.fixed || diff < 0. && w.bed.is_disturbed(r.other) { continue; }
            let (high, low, from, to) = if diff > 0. { (c, o, id, r.other) } else { (o, c, r.other, id) };
            // Loose sand runs. Clay and packed gravel hardly move, and roots hold turf.
            let grip = [1.5, 1., 0.4, 0.3, 1.1][high.cover() as usize] * if high.loose.volume() != 0 { 1. } else { 0.6 };
            let soaked = 0.3 + open.wet + 2.5 * saturate((open.wet - 0.75) * 4.);
            if held(w, up(high.site, high.elevation()), up(low.site, low.elevation())) { continue; }
            let share = min(0.2, pace::CREEP * grip * soaked * (1. + 4. * min(open.flow, 2.)) * SPELL * 0.577 / high.area);
            let amount = high.units(diff.abs() * share);
            if amount > 0 { flows.push(Flow { from, to, amount }); }
        }
        fates.push((id, open));
    }
    for f in flows {
        let load = w.bed.cells[f.from as usize].extract(f.amount);
        if load.volume() == 0 { continue; }
        w.bed.touch(f.from);
        w.bed.deposit(f.to, &load);
    }
    let mut healed = crate::error::FastSet::default();
    for (id, open) in fates {
        let bed = &mut w.bed;
        let c = &mut bed.cells[id as usize];
        // Once soil has come to rest nobody can tell where a grain came from.
        c.loose.portions.clear();
        let off = c.offset();
        let near = saturate(1.6 - off.abs() / 0.016);
        let mut change = -off * (1. - (-SPELL * near * (0.3 + open.wet) / pace::REBOUND).exp());
        if !open.roofed { change -= off.signum() * min(off.abs(), pace::SILT * (0.4 + open.wet + 3. * open.flow) * SPELL); }
        let amount = c.units(change);
        if amount > 0 {
            // Shallow marks spring back. Litter and silt gather in a real hollow.
            // In a wood it is mostly leaves that the wind lets fall.
            let kind = if c.strewn != 0 { LITTER } else if near > 0. { c.skin } else { LOAM } as usize;
            c.loose.amount[kind] += amount;
            bed.nature[kind] -= amount;
            bed.touch(id);
        } else if amount < 0 {
            let gone = c.loose.take(-amount);
            for k in 0..SUBSTANCES { bed.nature[k] += gone.amount[k]; }
            if gone.volume() != 0 { bed.touch(id); }
        }
        let c = &bed.cells[id as usize];
        let bare = c.metres(c.loose.volume());
        if c.offset().abs() < 0.0015 && !open.drowned && !open.roofed
            && chance(c.source as u64, w.age, 1) < within(60. + pace::TURF * saturate(bare / 0.03)) {
            healed.insert(c.source);
            bed.heal(id);
        }
    }
    if !healed.is_empty() {
        // The healed layers are whole again. Loose soil from there loses its label.
        let forget = |m: &mut Mix| m.portions.retain(|p| !healed.contains(&p.source));
        let ids: Vec<i32> = w.bed.modified.iter().map(|&s| w.bed.disturbed(s)).collect();
        for id in ids { forget(&mut w.bed.cells[id as usize].loose); }
        forget(&mut w.tool.load);
        forget(&mut w.tool.escaped);
        w.tool.parcels.iter_mut().for_each(|p| forget(&mut p.matter));
        w.party.players.iter_mut().for_each(|p| { forget(&mut p.tool.load); forget(&mut p.tool.escaped); p.tool.parcels.iter_mut().for_each(|q| forget(&mut q.matter)); });
    }
    w.bed.update_meshes();
}

fn grass(w: &mut World, batch: u64) {
    let mut meadow = std::mem::take(&mut w.meadow);
    meadow.tend(w, batch, w.age);
    w.meadow = meadow;
}
impl Meadow {
    /// Creases ease, clippings wither and cut stems grow from the root.
    fn tend(&mut self, w: &World, batch: u64, age: u64) {
        let ease = (-SPELL / pace::STAND).exp();
        let mut changed = false;
        for b in &mut self.flex.records {
            if b.id as u64 % BATCHES != batch || b.pin != 0 || b.hold > 0. { continue; }
            if b.set.iter().all(|s| length_squared(*s) < 1.0e-5) { continue; }
            for s in &mut b.set { *s = *s * ease; if length_squared(*s) < 0.0009 { *s = V2::ZERO; } }
            b.quiet = false;
            changed = true;
        }
        if changed { self.flex.revision += 1; }
        // A clipping withers in place and joins the litter.
        let mut gone = 0;
        for outside in [false, true] {
            let list = std::mem::take(if outside { &mut self.outside } else { &mut self.settled });
            let mut kept = Vec::with_capacity(list.len());
            for c in list {
                let key = (c.source as u64) << 32 | c.lo.to_bits() as u64;
                if c.source as u64 % BATCHES != batch || chance(key, age, 2) >= within(pace::WITHER) { kept.push(c); continue; }
                gone += self.weight(&c);
                self.cuts -= 1;
            }
            *(if outside { &mut self.outside } else { &mut self.settled }) = kept;
        }
        if gone != 0 { self.withered += gone; self.landing_revision += 1; self.revision += 1; }
        // A blade can only lengthen once nothing of its old tip is left.
        let cut: Vec<usize> = (batch as usize..self.stems.len()).step_by(BATCHES as usize).filter(|&i| self.retained[i] < 1.).collect();
        if cut.is_empty() { return; }
        let loose: crate::error::FastSet<i32> = self.airborne.iter().chain(&self.settled).chain(&self.outside).map(|c| c.source).collect();
        let mut grown = Vec::new();
        for i in cut {
            let s = &self.stems[i];
            // The root needs its own soil. A buried or dug out one waits.
            if loose.contains(&(i as i32)) || w.bed.cells.get(s.cell as usize).is_some_and(|c| c.offset().abs() > 0.004 || c.uprooted() > 0.004) { continue; }
            let before = self.retained[i];
            let next = min(1., before + SPELL / pace::GROW);
            let next = if next > 0.98 { 1. } else { max(before, s.interface_at(next)) };
            // An interface may lie a few visits away. Take it with that chance.
            let next = if next > before { next } else {
                let step = min(1., before + 1.5 / s.cells() as f32);
                if chance(i as u64, age, 3) < SPELL / pace::GROW * s.cells() as f32 { if step > 0.98 { 1. } else { s.interface_at(step) } } else { before }
            };
            if next <= before { continue; }
            let head = if next == 1. { self.flowers.find(i as i32).map_or(0, |h| h.micrograms) } else { 0 };
            self.withered -= s.micrograms(next) - s.micrograms(before) + head;
            self.retained[i] = next;
            grown.push(s.base.xyz().xz());
        }
        if grown.is_empty() { return; }
        self.revision += 1;
        self.grown += 1;
        self.contact.revisit(&grown);
    }
}

fn chips(w: &mut World, batch: u64) {
    let mut debris = std::mem::take(&mut w.forest.debris);
    let mut absorbed = [0i64; 2];
    let natural = debris.natural;
    debris.weather(|at, c| {
        // Leaves that were here first are the litter itself. A stone large
        // enough to work never dissolves, and neither does ore or metal.
        let lasting = c.mineral && (c.milligrams > 40_000 || c.matter.ore > 0 || c.matter.iron > 0);
        if at < natural || !c.settled || lasting || (c.origin ^ c.uid as u64 ^ c.cell_seed as u64) % BATCHES != batch { return None; }
        // The mesh of a chip can lie far from the origin of its pose.
        let mut bounds = shaping::Extents::default();
        for v in &c.shape.v { bounds.add(c.pose.point(v.pos())); }
        let p = v3(bounds.mid().x, bounds.lo.y + c.buried, bounds.mid().z);
        let open = exposure(w, p, damp(w, p.xz()));
        let grams = max(0.001, c.milligrams as f32 * 0.001);
        let life = pace::SINK * if c.mineral { 2.2 } else if c.foliage { 0.4 } else { 1. } * clamp(grams.powf(0.3), 0.4, 3.) / (0.15 + open.wet);
        let t = min(1., SPELL / life);
        // Grey first, then lower and lower in the litter. Nothing pops.
        for v in &mut c.shape.v { v.albedo = v.albedo & 0xff00_0000 | mix_color(v.albedo & 0xff_ffff, 0x5a4a38, 1.6 * t) & 0xff_ffff; }
        let drop = (0.004 + bounds.size().y) * t;
        c.pose.origin.y -= drop;
        c.buried = min(0.9, c.buried + drop);
        if c.buried < bounds.size().y && !(c.foliage && chance(c.origin ^ c.uid as u64, w.age, 4) < within(life)) { return Some(true); }
        absorbed[c.mineral as usize] += c.milligrams as i64;
        Some(false)
    });
    for (sum, n) in w.forest.returned.iter_mut().zip(absorbed) { *sum += n; }
    w.forest.debris = debris;
}

/// Rain and soil take blood. Under a roof it stays far longer.
fn blood(w: &mut World, batch: u64) {
    let mut fluid = std::mem::take(&mut w.body.fluid);
    wash(w, &mut fluid, batch);
    w.body.fluid = fluid;
    for i in 0..w.party.players.len() {
        let mut fluid = std::mem::take(&mut w.party.players[i].body.fluid);
        wash(w, &mut fluid, batch);
        w.party.players[i].body.fluid = fluid;
    }
}
fn wash(w: &World, flow: &mut crate::blood::Blood, batch: u64) {
    let mut taken = 0;
    flow.spots.retain_mut(|s| {
        let key = (s.p.x.to_bits() as u64) << 32 | s.p.z.to_bits() as u64;
        if hash32(key as u32 ^ (key >> 32) as u32) as u64 % BATCHES != batch { return true; }
        let open = exposure(w, s.p, 0.5);
        let share = within(pace::WASH / (0.1 + open.wet)) * s.units as f32;
        let n = min(s.units, share as i32 + (chance(key, w.age, 6) < share.fract()) as i32);
        s.units -= n;
        taken += n;
        s.units > 0
    });
    flow.absorbed += taken;
    flow.dirty |= taken != 0;
}
