pub use crate::connections::*;
pub use crate::storage::*;
use crate::actions::Actions;
use crate::breaking::Breaking;
use crate::cloud::{Cloud, Form, Glow};
use crate::heat;
use crate::materials::{CHARCOAL, DAUB, ORE, SLAG};
use crate::world::{Cue, World};
use engine::embers::{self, Bed, Place, Shaft};
use engine::gas;
use std::ops::{Deref, DerefMut};
use std::sync::Arc;

unsafe extern "C" { fn remainderf(x: f32, y: f32) -> f32; }
/// IEEE remainder, in -y/2 to y/2.
#[inline] pub fn remainder(x: f32, y: f32) -> f32 {
    // SAFETY: a pure function of its two arguments.
    unsafe { remainderf(x, y) }
}
fn same(a: &Option<ArtifactRef>, b: &Option<ArtifactRef>) -> bool {
    match (a, b) { (Some(a), Some(b)) => Arc::ptr_eq(a, b), (None, None) => true, _ => false }
}

/// A work site owns the components installed there, including incomplete builds.
/// Its origin is fixed by the first piece. Loose cargo is separate from the frame.
#[derive(Clone, Default)]
pub struct ProjectSite { pub p: V3, pub yaw: f32, pub parts: Stock }
impl ProjectSite {
    pub fn near(&self, eye: Eye) -> bool { distance(eye.p, self.p + Y * 0.32) < 2.85 }
    pub fn distance(&self, eye: Eye) -> f32 { distance(eye.p.xz(), self.p.xz()) }
    /// Where a new frame would stand, clear of the `other` project.
    fn seat(w: &World, eye: Eye, other: &ProjectSite) -> Option<(V3, f32)> {
        let at = Storage::site(eye);
        if !w.bed.contains(at) || (!other.parts.is_empty() && distance(at, other.p.xz()) < 1.1) { return None; }
        let q = up(at, w.ground(at.x, at.y));
        if !forage::clear_sight(w, eye.p, q + Y * 0.25) || w.water_depth(at) > 0.01 || (w.floor(at) - q.y).abs() > 0.1 { return None; }
        if w.storage.baskets.iter().any(|b| distance(at, b.p.xz()) < 0.8) { return None; }
        for k in 0..8 {
            let v = at + radial(k as f32 * PI / 4.).xz() * 0.32;
            if (w.ground(v.x, v.y) - q.y).abs() > 0.14 { return None; }
        }
        Some((q, eye.yaw))
    }
    pub fn reclaim(&mut self, bag: &mut Inventory) -> bool {
        if self.parts.is_empty() || !bag.put_stock(&self.parts) { return false; }
        self.parts.clear();
        true
    }
}

/// A clay shaft around burning charcoal, with a bellows. `embers.rs` holds the
/// laws of the fire. What waits in `charge` is still whole: ore goes in piece
/// by piece, broken small, as the coal below it burns away. Iron that lies
/// there is one piece to reheat, and takes its heat from the embers.
#[derive(Clone)]
pub struct Bloomery {
    pub site: ProjectSite,
    pub charge: Stock,
    pub bed: Bed,
    /// Kilograms that left as gas, beyond the air that came in.
    pub gone: f64,
    /// How many lumps have come out of the furnaces of this land. Each gets a name of its own.
    pub made: u32,
    pub elapsed: f64,
    /// Who works the bellows, and where their eyes were as they began.
    pub crew: Option<(u64, V3)>,
    /// How far the bellows are through a stroke.
    pub stroke: f32,
    pub fire: Fire,
}
/// Watts that the furnace gives off just now.
#[derive(Clone, Copy, Debug, Default)]
pub struct Fire {
    /// From monoxide that burns above the mouth, and in the hot gas itself.
    pub flame: f64, pub gas: f64,
    /// Radiation from the mouth, and heat through the clay.
    pub mouth: f64, pub skin: f64,
}
/// The shaft that `draw` shows. Ore is broken to the size of lentils.
pub const SHAFT: Shaft = Shaft { foot: 0.093, mouth: 0.063, height: 0.22, wall: 0.04, density: DAUB.density as f64, capacity: DAUB.capacity as f64,
    conduction: DAUB.conduction as f64, pipe: 0.0125, lump: 0.025, grain: 0.0015 };
/// Cubic metres of air in a stroke of the bellows, and strokes in a second.
const STROKE: f64 = 0.0055;
const PACE: f32 = 1.25;
/// Height of the mouth above the ground.
const MOUTH: f32 = 0.31;
impl Deref for Bloomery { type Target = ProjectSite; fn deref(&self) -> &ProjectSite { &self.site } }
impl DerefMut for Bloomery { fn deref_mut(&mut self) -> &mut ProjectSite { &mut self.site } }
impl Default for Bloomery {
    fn default() -> Self {
        Bloomery { site: ProjectSite::default(), charge: Stock::new(), bed: Bed::cold(heat::ZERO + heat::MILD as f64), gone: 0., made: 0, elapsed: 0., crew: None, stroke: 0., fire: Fire::default() }
    }
}
fn mg(kg: f64) -> i64 { (kg * 1e6).round() as i64 }
impl Bloomery {
    pub const BILL: [Item; 5] = [Item::Stone, Item::Stone, Item::Stone, Item::Stick, Item::Cord];
    const STEP: f64 = 0.25;
    /// With less of their strength than this nobody can lift the board.
    const WEAK: f32 = 0.1;
    /// Share of the ore that is worth waiting for. The rest takes ever longer.
    pub const DONE: f64 = 0.9;
    pub fn complete(&self) -> bool { self.parts.len() == Self::BILL.len() }
    pub fn accepts(i: usize, a: &Artifact) -> bool {
        i < Self::BILL.len() && a.item == Self::BILL[i] && a.milligrams() >= 1000
            && (a.item != Item::Stone || (a.grams >= 100 && a.matter.iron == 0 && a.matter.slag == 0 && a.matter.carbon == 0))
    }
    /// Charcoal in milligrams, in the shaft and beside it.
    pub fn fuel(&self) -> i64 { mg(self.bed.fuel()) }
    /// Milligrams of ore, rock and iron that are no longer pieces of their own.
    pub fn melt(&self) -> i64 { let b = &self.bed; mg(b.waiting[1] + b.waiting[2] + b.ore + b.rock + b.iron()) }
    pub fn celsius(&self) -> f32 { (self.bed.kelvin - heat::ZERO) as f32 }
    pub fn reheating(&self) -> bool { self.charge.first().is_some_and(|a| a.matter.iron != 0) }
    /// Slag has to run off the iron. It does so first where the air comes in.
    pub fn runs(&self) -> bool { self.bed.foot(heat::ZERO + heat::MILD as f64) >= SLAG.limit as f64 }
    /// Share of all its ore that is iron by now.
    pub fn share(&self) -> f64 {
        let whole = self.charge.iter().map(|a| a.matter.ore as f64 * 1e-6).sum::<f64>();
        let all = whole + self.bed.waiting[1] + self.bed.ore + self.bed.freed;
        if all > 0. { self.bed.freed / all } else { 0. }
    }
    pub fn ready(&self) -> bool {
        if self.reheating() { self.charge[0].matter.temperature >= 850. } else { self.share() >= Self::DONE && self.runs() }
    }
    pub fn feed(&mut self, bag: &mut Inventory, obj: Option<ArtifactRef>) -> bool {
        let hauled = same(&obj, &bag.hauled());
        let Some(obj) = obj else { return false };
        if self.charge.len() >= 128 || self.reheating() || hauled { return false; }
        if obj.matter.iron != 0 {
            if !self.charge.is_empty() { return false; }
        } else if obj.matter.ore == 0 || stock_milligrams(&self.charge) + self.melt() + obj.milligrams() > 8000000 { return false; }
        let Some(input) = bag.take_id(obj.id) else { return false };
        self.charge.push(input);
        true
    }
    /// A quarter of the wood stays as charcoal. Finished charcoal goes in as it is.
    pub fn char_wood(&mut self, bag: &mut Inventory, obj: Option<ArtifactRef>) -> bool {
        let hauled = same(&obj, &bag.hauled());
        let Some(obj) = obj else { return false };
        let coal = Self::coal(&obj);
        if !(coal || crate::handcraft::wood(&obj)) || hauled { return false; }
        let kept = if coal { obj.milligrams() } else { obj.milligrams() / 4 };
        if kept < 1000 || self.fuel() + kept > 6000000 { return false; }
        let Some(wood) = bag.take_id(obj.id) else { return false };
        self.bed.lay([kept as f64 * 1e-6, 0., 0.], wood.matter.temperature as f64 + heat::ZERO);
        self.gone += (wood.milligrams() - kept) as f64 * 1e-6;
        true
    }
    pub fn coal(a: &Artifact) -> bool { a.matter.carbon != 0 && a.matter.carbon == a.milligrams() }
    /// Let it burn, with this share of full strength on the bellows. Returns
    /// the gas that came out less the air that went in, and the joules that the
    /// air gained with it. What it shines on gets the rest.
    pub fn burn(&mut self, place: &Place, work: f64, dt: f64) -> (gas::Mix, f64) {
        let (mut net, mut joules) = ([0.; gas::KINDS], 0.);
        let outside = place.air.temperature;
        let even = |t: f64| (t - outside).abs() < 0.5;
        if !self.bed.lit && work <= 0. && even(self.bed.kelvin) && even(self.bed.wall) && even(self.bed.heaped()) && !self.charge.iter().any(|a| heat::warm(a)) {
            (self.elapsed, self.fire) = (0., Fire::default());
            return (net, joules);
        }
        self.elapsed += dt;
        while self.elapsed >= Self::STEP {
            self.elapsed -= Self::STEP;
            if work > 0. && self.bed.fuel() > 0. { self.bed.lit = true; }
            // Break the next piece of ore once the last one has gone in.
            if self.bed.lit && self.bed.kelvin > embers::TAKES && self.bed.waiting[1] + self.bed.waiting[2] < 1e-9 && !self.charge.is_empty() && !self.reheating() {
                let a = self.charge.remove(0);
                let ore = a.matter.ore as f64 * 1e-6;
                self.bed.lay([0., ore, a.milligrams() as f64 * 1e-6 - ore], a.matter.temperature as f64 + heat::ZERO);
            }
            let mut b = self.bed.breathe(&SHAFT, place, work * STROKE * PACE as f64, Self::STEP);
            self.gone += gas::total(&b.gas) - b.air;
            let sensible = b.carried - gas::carried(&b.gas, outside).0;
            let flame = if b.kelvin > embers::KINDLES && place.air.mix[gas::OXYGEN] > 0.05 { embers::afterburn(&mut b.gas) } else { 0. };
            self.fire = Fire { flame, gas: sensible, mouth: b.mouth, skin: b.skin };
            for w in [&mut self.fire.flame, &mut self.fire.gas, &mut self.fire.mouth, &mut self.fire.skin] { *w /= Self::STEP; }
            for (k, n) in net.iter_mut().enumerate() { *n += b.gas[k] - b.air * place.air.mix[k]; }
            joules += b.carried - b.air * place.air.carried + b.skin - b.shine;
            if self.reheating() {
                let iron = Arc::make_mut(&mut self.charge[0]);
                let (area, takes) = (shaping::area(&iron.shape), heat::capacity(iron));
                iron.matter.temperature = (self.bed.warm(iron.matter.temperature as f64 + heat::ZERO, takes, area, Self::STEP) - heat::ZERO).min(heat::HOTTEST as f64) as f32;
            }
        }
        (net, joules)
    }
    pub fn lump(source: u64, mg: i64, temp: f32, iron: bool) -> ArtifactRef {
        Self::piece(source, mg, if iron { Composition { iron: mg, ..Composition::default() } } else { Composition { slag: mg, ..Composition::default() } }, temp)
    }
    /// A rough lump of iron, slag or charcoal.
    fn piece(source: u64, mg: i64, matter: Composition, temp: f32) -> ArtifactRef {
        let (iron, coal) = (matter.iron != 0, matter.carbon != 0);
        let mut a = Artifact::default();
        a.id = specimen_id(source, if iron { 0xb100 } else if coal { 0xc0a1 } else { 0x51a9 });
        a.seed = a.id as u32;
        a.item = Item::Stone;
        a.set_mass(mg);
        a.matter = Composition { temperature: temp, ..matter };
        let mut rng = RNG::new(a.seed);
        let color = if iron { 0x889099 } else if coal { CHARCOAL.color } else if matter.slag == 0 { ORE.color } else { 0x413c3b };
        a.shape.stone_as(&mut rng, V3::ZERO, v3(0.88, 1.25, 1.), color, 12, 0.06, if iron { STEEL } else { STONE });
        let density = if iron { 7850. } else if coal { CHARCOAL.density as f64 } else { 3100. };
        let scale = ((mg as f64 * 1.0e-6 / (density * shaping::volume_estimate(&a.shape))) as f32).cbrt();
        for v in &mut a.shape.v { v.x *= scale; v.y *= scale; v.z *= scale; }
        let area = shaping::bounds(&a.shape);
        shaping::center(&mut a.shape, area.mid());
        a.length = area.size().y;
        a.diameter = max(area.size().x, area.size().z);
        Arc::new(a)
    }
    fn degrees(kelvin: f64) -> f32 { min(heat::HOTTEST, (kelvin - heat::ZERO) as f32) }
    /// A name that no other lump has.
    fn name(&mut self) -> u64 { self.made += 1; specimen_id(specimen_id(0xb1005e12, self.made), self.parts.first().map_or(0, |a| a.id as u32)) }
    /// Take the iron out, or the piece that was heated. What the ore left
    /// behind comes with it. Ore that hasn't gone in yet stays.
    pub fn tap(&mut self, bag: &mut Inventory) -> Result<&'static str, &'static str> {
        const HOT: &str = "Iron ready   ·   Drop a hammer stone onto it to forge a head";
        if self.reheating() {
            let a = self.charge[0].clone();
            if !bag.put(a.clone()) { return Err("Make room for the iron"); }
            bag.prefer(a.id);
            self.charge.clear();
            return Ok(if a.matter.temperature >= crate::handcraft::FORGE { HOT } else { "Took the iron out   ·   It is too cold to forge" });
        }
        let b = &self.bed;
        let (iron, ore, rock) = (mg(b.iron()), mg(b.ore), mg(b.rock));
        if iron + ore + rock == 0 { return Err("There is no iron yet"); }
        if !self.runs() { return Err("The slag is stiff   ·   Blow the fire above 950 °C"); }
        let temp = Self::degrees(self.bed.kelvin);
        let source = self.name();
        let mut result = Stock::new();
        if iron > 0 { result.push(Self::lump(source, iron, temp, true)); }
        if ore + rock > 0 { result.push(Self::piece(source, ore + rock, Composition { ore, slag: rock, ..Composition::default() }, temp)); }
        if !bag.put_stock(&result) { return Err("Make room for the iron and the slag"); }
        bag.prefer(result[0].id);
        let b = &mut self.bed;
        // Less than a milligram gets lost as dust.
        self.gone += b.iron() + b.ore + b.rock - (iron + ore + rock) as f64 * 1e-6;
        (b.freed, b.ore, b.rock) = (0., 0., 0.);
        Ok(if iron > 0 { HOT } else { "Only cinder came out" })
    }
    /// Take back what hasn't gone into the shaft. A piece that was already
    /// broken for it comes back as one lump of ore.
    fn unload(&mut self, bag: &mut Inventory) -> bool {
        let [_, ore, rock] = self.bed.waiting.map(mg);
        let mut all = self.charge.clone();
        if ore > 0 {
            let source = self.name();
            all.push(Self::piece(source, ore + rock, Composition { ore, ..Composition::default() }, Self::degrees(self.bed.heaped())));
        }
        if !bag.put_stock(&all) { return false; }
        if ore > 0 {
            self.gone += self.bed.waiting[1] + self.bed.waiting[2] - (ore + rock) as f64 * 1e-6;
            self.bed.lift();
        }
        self.charge.clear();
        true
    }
    /// Take the furnace apart. Its stones have lain under hot clay and share its
    /// warmth. The ground gets the rubble and what heat is left in it. Unburnt
    /// charcoal is kept: a lump that doesn't fit into the pack is returned.
    fn dismantle(&mut self, bag: &mut Inventory) -> Result<Option<ArtifactRef>, &'static str> {
        if self.bed.lit || !self.charge.is_empty() || self.melt() > 0 { return Err("Bank the fire and empty the chamber first"); }
        let mut all = self.parts.clone();
        let mild = heat::ZERO + heat::MILD as f64;
        let clay = SHAFT.clay() * SHAFT.capacity;
        let stones = || self.parts.iter().filter(|a| a.item == Item::Stone);
        let shared = (clay * (self.bed.wall - mild) + stones().map(|a| heat::capacity(a) * (a.matter.temperature - heat::MILD) as f64).sum::<f64>()) / (clay + stones().map(|a| heat::capacity(a)).sum::<f64>());
        for a in all.iter_mut().filter(|a| a.item == Item::Stone) { Arc::make_mut(a).matter.temperature = min(heat::HOTTEST, heat::MILD + shared as f32); }
        // Embers from the shaft lie among coal from beside it.
        let (fuel, temp) = (self.fuel(), Self::degrees(self.bed.mixed()));
        let coal = (fuel >= 1000).then(|| {
            let source = self.name();
            Self::piece(source, fuel, Composition { carbon: fuel, ..Composition::default() }, temp)
        });
        let mut both = all.clone();
        both.extend(coal.clone());
        let spare = if bag.put_stock(&both) { None } else if bag.put_stock(&all) { coal.clone() } else { return Err("Make room for the components"); };
        let kept = if coal.is_some() { fuel as f64 * 1e-6 } else { 0. };
        *self = Bloomery { gone: self.gone + self.bed.fuel() - kept, made: self.made, ..Bloomery::default() };
        Ok(spare)
    }
    /// Is what a save holds possible?
    pub(crate) fn sound(&self) -> bool {
        let b = &self.bed;
        let kg = [b.waiting[0], b.waiting[1], b.waiting[2], b.coal, b.ore, b.rock, b.freed];
        kg.iter().all(|m| (0. ..50.).contains(m)) && [b.kelvin, b.wall].iter().all(|t| (1. ..4000.).contains(t)) && b.spare.abs() < 1e9 && (-1. ..1e6).contains(&self.gone)
            && (0. ..Self::STEP).contains(&self.elapsed) && (self.complete() || (!b.lit && self.charge.is_empty() && kg.iter().sum::<f64>() == 0.))
            && if self.reheating() { self.charge.len() == 1 } else { self.charge.iter().all(|a| a.matter.ore > 0) }
    }

    /// Does somebody look at the furnace or its bellows from close by?
    pub fn aimed(w: &World, e: Eye) -> bool {
        let h = &w.industry.hearth;
        if !h.complete() || distance(e.p.xz(), h.p.xz()) > 2.2 { return false; }
        let f = h.frame();
        [(h.p + Y * 0.2, 0.15), (h.p + Y * 0.08, 0.15), (f.point(v3(0., 0.14, 0.38)), 0.16)].iter().any(|&(q, r)| {
            let along = dot(q - e.p, e.forward());
            along > 0. && distance(e.p + e.forward() * along, q) < r
        }) && forage::clear_sight(w, e.p, h.p + Y * 0.36)
    }
    fn frame(&self) -> shaping::Frame { crate::material_work::work::rotation(-Y * self.yaw, self.p) }
    pub fn tends(&self, id: u64) -> bool { self.crew.is_some_and(|c| c.0 == id) }
    /// Begin to work the bellows, or stop. It goes on until the person walks
    /// away, needs the hands for something else or runs out of charcoal.
    pub fn tend(w: &mut World, e: Eye) -> Result<&'static str, &'static str> {
        let id = w.party.active;
        if w.industry.hearth.tends(id) { w.industry.hearth.crew = None; return Ok("You let the bellows rest"); }
        if w.industry.hearth.crew.is_some() { return Err("Somebody else works the bellows"); }
        if w.industry.hearth.fuel() == 0 { return Err("Char some wood first   ·   P"); }
        if !Actions::equip(w, Item::Count) || !Breaking::ready(w) { return Err("Free both hands first"); }
        if crate::breaking::vigour(w) < Self::WEAK { return Err("The bellows need two sound hands"); }
        w.industry.hearth.crew = Some((id, e.p));
        Ok("Pumping   ·   E or walk away to stop")
    }
    /// Pumping is hard work, whatever else one looks at meanwhile.
    pub(crate) fn exert(w: &mut World) { if w.industry.hearth.tends(w.party.active) { w.body.effort = max(w.body.effort, 0.4); } }
    /// Move the bellows. Returns the share of a healthy person's strength behind them.
    fn pumped(w: &mut World, eye: Eye, dt: f32) -> f64 {
        let Some((id, stand)) = w.industry.hearth.crew else { return 0. };
        let turn = |w: &mut World, e: Eye| {
            let able = w.actions.held == Item::Count && Breaking::ready(w) && w.limbing.is_none() && w.breaking.is_none() && !w.body.physics.falling && crate::breaking::vigour(w) >= Self::WEAK && distance(e.p.xz(), stand.xz()) < 0.35;
            let h = &mut w.industry.hearth;
            if !able || h.fuel() == 0 || !h.complete() {
                h.crew = None;
                w.actions.flash(if able { "The charcoal has burnt away" } else { "You let the bellows rest" });
                return 0.;
            }
            let work = crate::breaking::vigour(w);
            let h = &mut w.industry.hearth;
            h.stroke += PACE * work * dt;
            if h.stroke >= 1. { h.stroke = h.stroke.fract(); w.actions.sound(Cue::Swish); }
            work as f64
        };
        if id == w.party.active { return turn(w, eye); }
        match w.party.players.iter().position(|p| p.id == id && p.present()) {
            Some(i) => w.as_player(i, |w, e| turn(w, *e)),
            None => { w.industry.hearth.crew = None; 0. }
        }
    }
    fn advance(w: &mut World, eye: Eye, dt: f32) {
        if dt <= 0. || !w.industry.hearth.complete() { return; }
        let work = Self::pumped(w, eye, dt);
        let at = w.industry.hearth.p + Y * 0.2;
        let was = w.industry.hearth.ready();
        let mut left = dt as f64;
        while left > 0. {
            // In a closed room it has only the air that is still there.
            let step = left.min(Self::STEP);
            left -= step;
            let place = Place { air: w.air(at), sees: w.sees(at), wind: length(w.draught(at)) as f64, pull: -w.medium(at).gravity.y as f64 };
            let (net, joules) = w.industry.hearth.burn(&place, work, step);
            if joules != 0. && let Some(room) = &mut w.room && room.holds(at) { room.receive(&net, joules); }
        }
        let h = &w.industry.hearth;
        let tell = if h.ready() && !was { h.crew } else { None };
        if let Some((id, _)) = tell {
            let own = if id == w.party.active { Some(&mut w.actions) } else { w.party.players.iter_mut().find(|p| p.id == id).map(|p| &mut p.actions) };
            if let Some(own) = own { own.flash_for("The iron is ready to draw   ·   P", 5.); }
        }
    }
    /// What the person at the bellows sees of it.
    pub fn status(&self) -> String {
        let load = if self.reheating() { format!("iron at {:.0} °C", self.charge[0].matter.temperature) }
            else if self.share() > 0. { format!("{:.0} % of the ore is iron", 100. * self.share()) }
            else if self.melt() > 0 || !self.charge.is_empty() { "the ore is heating up".into() } else { "no ore".into() };
        format!("{:.0} °C   ·   {load}   ·   {} g charcoal     /     E to stop", self.celsius(), self.fuel() / 1000)
    }
    pub fn progress(&self) -> f32 {
        if self.reheating() { saturate(self.charge[0].matter.temperature / 850.) } else { saturate((self.share() / Self::DONE) as f32) }
    }
    /// What others feel of its heat.
    fn shine(&self, warmth: &mut heat::Warmth) {
        let f = &self.fire;
        // A small flame of monoxide gives off a fifth of its heat as light and warmth, and clay about half.
        let watts = f.mouth + 0.2 * f.flame + 0.5 * f.skin;
        if watts > 5. { warmth.hot.push(heat::Radiator { at: self.p + Y * 0.36, watts }); }
        let hot = f.gas + 0.8 * f.flame;
        if hot > 5. { warmth.plumes.push(heat::Plume { at: self.p + Y * MOUTH, radius: SHAFT.mouth, watts: hot }); }
    }
    pub fn draw(&self, m: &mut Mesh) {
        if self.parts.is_empty() { return; }
        let p = self.p;
        let f = self.frame();
        for (i, a) in self.parts.iter().take(3).enumerate() {
            let r = clamp(a.diameter * 0.5, 0.041, 0.10);
            shaping::rigid(m, &a.shape, &shaping::along(p + radial(TAU * i as f32 / 3.) * 0.073 + Y * r, Y));
        }
        let (foot, mouth) = ((SHAFT.foot + SHAFT.wall) as f32, (SHAFT.mouth + SHAFT.wall) as f32);
        if self.parts.len() >= 4 {
            m.rod(f.point(v3(0., 0.08, 0.044)), f.point(v3(0., 0.06, 0.40)), 0.026, 0.034, 9, 0x795036, TIMBER);
            m.rod(p + Y * (MOUTH - SHAFT.height as f32), p + Y * MOUTH, foot, mouth, 16, DAUB.color, STONE);
        }
        if self.complete() {
            for h in [0.125f32, 0.165, 0.225] {
                let r = blend(foot, mouth, (h - MOUTH + SHAFT.height as f32) / SHAFT.height as f32) + 0.009;
                m.rod(p + Y * h, p + Y * (h + 0.011), r, r - 0.001, 16, 0xcfaa7a, HANDLE);
            }
            // The top of the coals, which are darker than those below.
            let top = (heat::ZERO + 20. + 0.38 * (self.bed.kelvin - heat::ZERO - 20.)).max(300.) as f32;
            let hole = SHAFT.mouth as f32;
            m.rod(p + Y * (MOUTH - 0.004), p + Y * (MOUTH + 0.002), hole, hole, 14, mix_color(0x241c17, 0xff7331, smooth(700., 1100., top)), worked(0.9, 0., (top - 700.) / 1500.));
            // Leather between two boards. It holds a stroke of air.
            let open = 0.035 + 0.115 * if self.crew.is_some() { 0.5 + 0.5 * (TAU * self.stroke).cos() } else { 0.25 };
            let (y, z) = (0.03, 0.42);
            m.rod(f.point(v3(0., y, z)), f.point(v3(0., y + 0.012, z)), 0.136, 0.136, 14, 0x795036, TIMBER);
            for i in 0..4 {
                let at = |k: f32| f.point(v3(0., y + 0.012 + open * k / 4., z));
                m.rod(at(i as f32), at(i as f32 + 0.5), 0.112, 0.130, 14, 0x653921, TIMBER);
                m.rod(at(i as f32 + 0.5), at(i as f32 + 1.), 0.130, 0.112, 14, 0x5a321d, TIMBER);
            }
            m.rod(f.point(v3(0., y + 0.012 + open, z)), f.point(v3(0., y + 0.024 + open, z)), 0.136, 0.136, 14, 0x86593b, TIMBER);
            m.rod(f.point(v3(0., y + 0.024 + open, z)), f.point(v3(0., y + 0.054 + open, z)), 0.016, 0.02, 8, 0xcb9562, HANDLE);
        }
    }
    /// A furnace some minutes into a smelt, with somebody at the bellows, for a picture.
    pub(crate) fn staged(w: &mut World) -> Eye {
        let raw = |kind: Item, k: u32| forage::grow(kind, specimen_id(0xf1e, k), 0, false, false);
        let grown = |i: usize, k: u32| if Self::BILL[i] == Item::Cord { crate::world::workshop::twist(&[raw(Item::Fibre, 9000 + 2 * k), raw(Item::Fibre, 9001 + 2 * k)]) } else { raw(Self::BILL[i], 1000 * i as u32 + k) };
        let mut h = Bloomery::default();
        for i in 0..Self::BILL.len() { h.site.parts.extend((0..200).map(|k| grown(i, k)).find(|a| Self::accepts(i, a))); }
        let from = w.camera(0.);
        let at = from.p.xz() + from.forward().xz() * 1.7;
        h.site.p = up(at, w.ground(at.x, at.y));
        h.site.yaw = from.yaw + 0.9;
        (h.bed.waiting, h.bed.lit) = ([2.5, 0.6, 0.4], true);
        let mut e = Eye::new(up(h.site.p.xz() - from.forward().xz() * 1.35, h.site.p.y + 1.15), from.yaw, 0.);
        e.look_at(h.site.p + Y * 0.33);
        let place = Place { air: w.air(h.site.p), sees: w.sees(h.site.p), wind: 0.5, pull: -w.medium(h.site.p).gravity.y as f64 };
        h.burn(&place, 1., 300.);
        h.crew = Some((w.party.active, e.p));
        w.industry.hearth = h;
        e
    }
    /// The flame over the mouth, as high as its power makes it.
    fn flare(w: &mut World) {
        let h = &w.industry.hearth;
        let kw = 1e-3 * h.fire.flame as f32;
        if kw < 0.3 { return; }
        // Heskestad's rule for the height of a flame.
        let (hole, tall) = (SHAFT.mouth as f32, max(0.06, 0.235 * kw.powf(0.4) - 2.04 * SHAFT.mouth as f32));
        let blow = w.draught(h.p + Y * 0.5) * 0.03;
        let at = h.p + Y * (MOUTH + 0.42 * tall) + blow;
        // Monoxide burns blue. Potash from the coal turns the tongues above it violet and yellow.
        for (rise, high, wide, light, seed) in [(0.20, 0.34, 1.05, v4(1.8, 3.4, 10., 0.), 5.), (0.36, 0.52, 0.80, v4(6.5, 3.2, 2.2, 0.), 5.)] {
            let mut c = Cloud::new(Form::Ball, h.p + Y * (MOUTH + rise * tall) + blow * rise, X * (hole * wide), Y * (high * tall) + blow, Z * (hole * wide));
            (c.x.w, c.y.w, c.z.w) = (0.95, 0.7, 11.);
            c.drift = v4(0., -1.3 * w.meadow.clock, 0., seed);
            c.glow = light;
            c.body = v4(0.4, 0.4, 0.5, 0.15);
            w.clouds.push(c);
        }
        w.glows.push(Glow { at, radius: hole, color: v3(1., 0.55, 0.32) * (0.003 * kw), toward: V3::ZERO });
    }
}

/// The cart has two rails and two rotating wooden rollers. Each axle advances
/// by the distance of its own contact, with radius measured on the fitted part.
#[derive(Clone, Default)]
pub struct Cart { pub site: ProjectSite, pub cargo: Stock, pub hitched: bool, pub spin: [f32; 2] }
impl Deref for Cart { type Target = ProjectSite; fn deref(&self) -> &ProjectSite { &self.site } }
impl DerefMut for Cart { fn deref_mut(&mut self) -> &mut ProjectSite { &mut self.site } }
impl Cart {
    pub const BILL: [Item; 6] = [Item::Stick, Item::Stick, Item::Stick, Item::Stick, Item::Cord, Item::Cord];
    pub fn accepts(i: usize, a: &Artifact) -> bool {
        i < Self::BILL.len() && a.item == Self::BILL[i] && if i >= 4 { a.length >= 0.25 } else { a.length > 0.38 && a.diameter >= 0.012 }
    }
    pub fn complete(&self) -> bool { self.parts.len() == Self::BILL.len() }
    pub fn radius(&self, axle: usize) -> f32 { max(0.006, self.parts[2 + axle].diameter * 0.5) }
    pub fn width(&self) -> f32 { min(self.parts[2].length, self.parts[3].length) * 0.60 }
    pub fn span(&self) -> f32 { min(self.parts[0].length, self.parts[1].length) * 0.66 }
    pub fn limit(&self) -> i32 {
        if !self.complete() { return 0; }
        let tension = min(crate::connections::work::strength(&self.parts[4], self.radius(0)), crate::connections::work::strength(&self.parts[5], self.radius(1)));
        min(45000., 1000. * tension / 9.81) as i32
    }
    pub fn load(&mut self, bag: &mut Inventory, obj: Option<ArtifactRef>) -> bool {
        let hauled = same(&obj, &bag.hauled());
        let Some(obj) = obj else { return false };
        if hauled || stock_milligrams(&self.cargo) + obj.milligrams() > 1000 * self.limit() as i64 || self.cargo.len() >= 64 { return false; }
        let Some(removed) = bag.take_id(obj.id) else { return false };
        self.cargo.push(removed);
        true
    }
    /// Follow the player while hitched.
    pub fn shift(w: &mut World, eye: Eye, dt: f32) {
        let cart = &w.industry.cart;
        if !cart.hitched || !cart.complete() || dt <= 0. { return; }
        let p = cart.p;
        let d = eye.p.xz() - p.xz();
        let len = length(d);
        if len > 3. { w.industry.cart.hitched = false; return; }
        if len < 1.12 { return; }
        let q = p.xz() + d / len * min(len - 1.12, dt * 4.);
        let next = up(q, w.floor(q));
        if !w.bed.contains(q) || (next.y - p.y).abs() > 0.115 || distance(w.constrain(q, p.xz(), 0.), q) > 0.025 { return; }
        let angle = d.x.atan2(-d.y);
        let mut spin = cart.spin;
        for (i, spin) in spin.iter_mut().enumerate() {
            let offset = (i as f32 - 0.5) * cart.span();
            let old = crate::material_work::work::rotation(-Y * cart.yaw, p).point(Z * offset);
            let now = crate::material_work::work::rotation(-Y * angle, next).point(Z * offset);
            *spin = remainder(*spin - distance(old, now) / cart.radius(i), TAU);
        }
        let cart = &mut w.industry.cart;
        cart.spin = spin;
        cart.p = next;
        cart.yaw = angle;
    }
    pub fn draw(&self, m: &mut Mesh) {
        let parts = &self.parts;
        if parts.is_empty() { return; }
        let f = crate::material_work::work::rotation(-Y * self.yaw, self.p);
        let spacing = if parts.len() >= 4 { self.width() } else { 0.30 };
        let deck = if parts.len() >= 4 { 2. * max(self.radius(0), self.radius(1)) + 0.02 } else { 0.062 };
        for (i, part) in parts.iter().take(2).enumerate() {
            let g = shaping::along(v3((i as f32 - 0.5) * spacing, deck, 0.), Z);
            shaping::rigid(m, &part.shape, &shaping::combined(&f, &g));
        }
        for i in 0..min(2, parts.len().saturating_sub(2)) {
            // The span needs both rails, which always precede the rollers.
            let pin = v3(0., self.radius(i), (i as f32 - 0.5) * self.span());
            let g = shaping::along_ref(pin, X, self.spin[i].cos() * Y + self.spin[i].sin() * Z);
            shaping::rigid(m, &parts[i + 2].shape, &shaping::combined(&f, &g));
            if i + 4 < parts.len() {
                for s in [-1f32, 1.] {
                    let at = f.point(v3(s * spacing * 0.5, deck, pin.z));
                    m.rod(at - Y * 0.012, at + Y * 0.012, 0.033, 0.032, 7, 0xcb9562, HANDLE);
                }
            }
        }
        let mut h = deck + 0.025;
        for a in &self.cargo {
            let area = shaping::bounds(&a.shape);
            let g = shaping::along(Y * (h + area.size().z * 0.5), Z);
            shaping::rigid(m, &a.shape, &shaping::combined(&f, &g));
            h += area.size().z;
        }
    }
}

#[derive(Clone, Default)]
pub struct Industry {
    pub hearth: Bloomery, pub cart: Cart, pub cooling: f32,
    /// What gives off heat, as of the last second.
    pub warmth: heat::Warmth,
}
impl Industry {
    pub fn advance(w: &mut World, eye: Eye, dt: f32) {
        Bloomery::advance(w, eye, dt);
        let hitch=w.party.hitch;
        let driver=if hitch==0 {Some(eye)} else {w.party.players.iter().find(|p|p.id==hitch && p.present()).map(|p|p.eye)};
        if let Some(e)=driver {Cart::shift(w,e,dt);}
        if dt > 0. {
            if let Some(room) = &mut w.room { room.temper(dt as f64); }
            w.industry.cooling += dt;
            if w.industry.cooling >= 1. {
                let seconds = w.industry.cooling.floor();
                w.industry.cooling -= seconds;
                let mut warmth = heat::Warmth { hot: heat::settle(w, eye, seconds as f64), plumes: vec![] };
                w.industry.hearth.shine(&mut warmth);
                w.industry.warmth = warmth;
                crate::logbook::weather(w, eye, seconds);
                for i in 0..w.party.players.len() { if w.party.players[i].present() { w.as_player(i, |w, e| crate::logbook::weather(w, *e, seconds)); } }
            }
        }
        w.industry.cart.draw(&mut w.moving);
        w.industry.hearth.draw(&mut w.moving);
        Bloomery::flare(w);
    }
    pub fn act(w: &mut World, eye: Eye, wagon: bool, action: i32, obj: Option<ArtifactRef>) -> String {
        let site = if wagon { &w.industry.cart.site } else { &w.industry.hearth.site };
        if !site.parts.is_empty() && !site.near(eye) { return "Move closer to the site".into(); }
        if w.actions.swing > 0. || w.tool.busy() || w.tool.load.volume() != 0 { return "Finish the current motion first".into(); }
        if obj.is_some() && same(&w.survival.inv.find(w.actions.held), &obj) { Actions::equip(w, Item::Count); }
        if action == 0 {
            let (hearth, cart) = (&w.industry.hearth, &w.industry.cart);
            let i = if wagon { cart.parts.len() } else { hearth.parts.len() };
            let suitable = |a: &ArtifactRef| if wagon { Cart::accepts(i, a) } else { Bloomery::accepts(i, a) };
            if let Some(a) = obj.as_ref().filter(|a| !suitable(a)) {
                use crate::cutting::{outfit, work_with, Purpose};
                match outfit(&w.survival.inv, &[], &[(if wagon { Purpose::Cart(i) } else { Purpose::Furnace(i) }, 1)], &[], Some(a.id)) {
                    Ok(cut) => {
                        let (piece, mut said) = (cut.pieces[0].clone(), String::new());
                        work_with(w, cut, |w| {
                            said = Self::act(w, eye, wagon, 0, Some(piece));
                            i < if wagon { w.industry.cart.parts.len() } else { w.industry.hearth.parts.len() }
                        });
                        return said;
                    }
                    Err(why) if !why.is_empty() => return why.into(),
                    Err(_) => {}
                }
            }
            let part = match &obj {
                Some(a) if !same(&obj, &w.survival.inv.hauled()) && suitable(a) => a.id,
                _ => return "Select a suitable piece for the highlighted step".into(),
            };
            if i == 0 {
                let other = if wagon { &hearth.site } else { &cart.site };
                let Some((p, yaw)) = ProjectSite::seat(w, eye, other) else { return "Face clear, level ground within reach".into() };
                let site = if wagon { &mut w.industry.cart.site } else { &mut w.industry.hearth.site };
                site.p = p;
                site.yaw = yaw;
            }
            let Some(part) = w.survival.inv.take_id(part) else { return "Set the piece down first".into() };
            let name = specimen_name(&part);
            let site = if wagon { &mut w.industry.cart.site } else { &mut w.industry.hearth.site };
            site.parts.push(part);
            return format!("Fitted {name}");
        }
        if !wagon && action == 3 && w.industry.hearth.complete() { return Bloomery::tend(w, eye).unwrap_or_else(|why| why).into(); }
        let inv = &mut w.survival.inv;
        let (hearth, cart) = (&mut w.industry.hearth, &mut w.industry.cart);
        if action == 5 {
            if wagon && (!cart.cargo.is_empty() || cart.hitched) { return "Unload and unhitch first".into(); }
            if !wagon {
                let at = hearth.p + Y * 0.15;
                let spare = match hearth.dismantle(inv) { Ok(left) => left, Err(why) => return why.into() };
                if let Some(coal) = spare { w.housing.toss(coal, shaping::along(at, Y), V3::ZERO, V3::ZERO, Mesh::default()); }
            }
            else if !cart.site.reclaim(inv) { return "Make room for the components".into(); }
            else { *cart = Cart::default(); }
            return "Recovered the components".into();
        }
        let either = |ok: bool, yes: &str, no: &str| if ok { yes.to_string() } else { no.to_string() };
        if wagon && cart.complete() {
            if action == 1 {
                if cart.hitched && w.party.hitch!=w.party.active {return "Already being pulled".into();}
                cart.hitched = !cart.hitched;
                w.party.hitch=if cart.hitched {w.party.active}else{0}; return either(cart.hitched, "Walk to pull the cart", "Cart parked"); }
            if action == 2 { return either(cart.load(inv, obj), "Stowed on cart", "Choose a lighter load"); }
            if action == 3 && cart.cargo.last().is_some_and(|a| inv.put(a.clone())) { cart.cargo.pop(); return "Unloaded".into(); }
            return "Check your carrying space".into();
        }
        if !wagon && hearth.complete() {
            match action {
                1 => return either(hearth.char_wood(inv, obj), "Charcoal added", "Select wood to char   ·   The furnace takes 6 kg of charcoal"),
                2 => return either(hearth.feed(inv, obj), "Loaded", "Select ore or one iron piece"),
                4 => return hearth.tap(inv).unwrap_or_else(|why| why).into(),
                6 => {
                    // Without air the coals die down. They keep what is among them.
                    hearth.bed.lit = false;
                    hearth.crew = None;
                    return either(hearth.unload(inv), "Fire banked", "Make space to unload");
                }
                _ => {}
            }
        }
        "Finish fitting the frame".into()
    }
}
