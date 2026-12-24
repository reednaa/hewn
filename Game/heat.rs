//! Heat of loose things. Whatever is hotter than its surroundings gives heat
//! to the air, to what it shines on, to water and to what touches it, wherever
//! it lies and whoever owns it. Small things cool much sooner than big ones.
use crate::materials::{self, Substance};
use crate::ordnance::Room;
use crate::world::*;
use engine::gas;
use std::sync::Arc;

/// Degrees of everything that nobody has heated.
pub const MILD: f32 = 20.;
/// Degrees that nothing can go below or above.
const COLDEST: f32 = -273.15;
pub const HOTTEST: f32 = 2500.;
/// Kelvin at nought degrees.
pub const ZERO: f64 = 273.15;
/// Watts that a square metre gives to water for each degree, from boiling at
/// red heat to a plain warm surface. Water is as warm as everything else here.
const QUENCH: f64 = 2000.;
/// Watts through a square metre for each degree where a rough lump lies on
/// stone. It touches with about a third of its skin.
const REST: f64 = 1000.;
/// Seconds that a hammer touches the metal in one round of taps, and seconds
/// that the round takes.
const TOUCH: f64 = 0.02;
pub const BEAT: f64 = 1.48;

/// What surrounds a thing.
/// `sees` is how hot the things are that it shines on, in kelvin.
#[derive(Clone, Copy)]
pub struct Around { pub air: gas::State, pub wind: f64, pub wet: bool, pub sees: f64 }
impl Around {
    /// Still air outdoors.
    pub fn open() -> Around { Around { air: gas::State::of(crate::medium::Medium::EARTH, ZERO + MILD as f64), wind: 0.3, wet: false, sees: ZERO + MILD as f64 } }
    /// Kelvin at which nothing flows any more, between the air and what it sees.
    fn still(&self) -> f64 {
        if self.wet { return ZERO + MILD as f64; }
        let (mut low, mut high) = (self.air.temperature.min(self.sees), self.air.temperature.max(self.sees));
        for _ in 0..40 { if high - low < 1e-6 { break; } let t = 0.5 * (low + high); if self.takes(t) > 0. { high = t; } else { low = t; } }
        0.5 * (low + high)
    }
    /// Watts that leave a square metre at `kelvin`.
    fn takes(&self, kelvin: f64) -> f64 {
        if self.wet { QUENCH * (kelvin - ZERO - MILD as f64) } else { (kelvin - self.air.temperature) * gas::brush(&self.air, self.wind) + self.shines(kelvin) }
    }
    /// The part of them that doesn't warm the air.
    fn shines(&self, kelvin: f64) -> f64 { if self.wet { 0. } else { gas::rays(kelvin, self.sees) } }
}
/// A place that shines with this many watts.
#[derive(Clone, Copy, Debug)]
pub struct Radiator { pub at: V3, pub watts: f64 }
/// Hot gas that rises from an opening of this radius with this many watts.
#[derive(Clone, Copy, Debug)]
pub struct Plume { pub at: V3, pub radius: f64, pub watts: f64 }
/// Everything that is hot enough to feel from a distance.
#[derive(Clone, Debug, Default)]
pub struct Warmth { pub hot: Vec<Radiator>, pub plumes: Vec<Plume> }
impl Warmth {
    /// Watts that reach a square metre at a place.
    pub fn felt(&self, p: V3) -> f64 {
        // Nothing comes closer to a lump than its own size.
        let shine: f64 = self.hot.iter().map(|h| h.watts / (4. * std::f64::consts::PI * (distance_squared(h.at, p) as f64).max(0.12 * 0.12))).sum();
        shine + self.plumes.iter().map(|f| {
            // Heskestad's rule for the middle of a column of hot gas. It widens as it rises.
            let (up, side) = ((p.y - f.at.y) as f64, distance(p.xz(), f.at.xz()) as f64);
            if up < 0. { return 0.; }
            let kw = 1e-3 * f.watts;
            let source = 0.083 * kw.powf(0.4) - 2.04 * f.radius;
            let degrees = (25. * kw.powf(2. / 3.) * (up - source).max(0.05).powf(-5. / 3.)).min(1000.);
            30. * degrees * (-(side / (f.radius + 0.12 * up)).powi(2)).exp()
        }).sum::<f64>()
    }
}
/// Share a second by which paper chars. It bears some heat for a long time.
pub fn scorches(watts: f64) -> f32 { (0.042 * ((watts - 3000.) / 9000.).clamp(0., 3.)) as f32 }

fn base(a: &Artifact) -> &'static Substance {
    match a.item {
        Item::Stone => &materials::ROCK,
        Item::Fibre => &materials::PLANT,
        Item::Cord => &materials::CORD,
        _ => &materials::WOOD,
    }
}
fn made(a: &Artifact) -> &'static Substance {
    match cells::kind(a) {
        cells::Kind::Iron => &materials::IRON,
        cells::Kind::Ore => &materials::ORE,
        cells::Kind::Charcoal => &materials::CHARCOAL,
        cells::Kind::Slag => &materials::SLAG,
        _ => base(a),
    }
}
/// Joules that warm it by a degree. Everything takes more when it glows.
pub fn capacity(a: &Artifact) -> f64 {
    let m = &a.matter;
    let plain = a.milligrams() - m.fields().iter().sum::<i64>();
    let parts = [(m.ore, &materials::ORE), (m.iron, &materials::IRON), (m.carbon, &materials::CHARCOAL), (m.slag, &materials::SLAG), (plain, base(a))];
    let cold: f64 = parts.iter().map(|(mg, s)| *mg as f64 * 1e-6 * s.capacity as f64).sum();
    cold * (1. + 0.4 * ((m.temperature - MILD) as f64 / 700.).clamp(0., 1.))
}
/// Is it nothing but its parts? A piece has one: what it was cut from. That is
/// history, shared with the other pieces, and never changes.
fn joined(a: &Artifact) -> bool { a.parts.len() > 1 && cells::kind(a) == cells::Kind::Mixed }
/// Does any of it differ from this temperature? A hot head on a cool handle does.
fn differs(a: &Artifact, celsius: f32) -> bool {
    if joined(a) { a.parts.iter().any(|p| differs(p, celsius)) } else { (a.matter.temperature - celsius).abs() >= 0.5 }
}
pub fn warm(a: &Artifact) -> bool { differs(a, MILD) }
/// Let it reach for the temperature around it for `dt` seconds. Returns the
/// joules it gave off, which count below nothing where it is hotter outside.
pub fn cool(a: &mut Artifact, around: &Around, dt: f64) -> f64 { trade(a, around, dt, None) }
/// The same in a closed room, whose air gets what doesn't shine on the walls.
fn trade(a: &mut Artifact, around: &Around, dt: f64, mut room: Option<&mut Room>) -> f64 {
    let still = around.still();
    let calm = (still - ZERO) as f32;
    if !differs(a, calm) { return 0.; }
    if joined(a) { return a.parts.iter_mut().map(|p| if differs(p, calm) { trade(Arc::make_mut(p), around, dt, room.as_deref_mut()) } else { 0. }).sum(); }
    let area = shaping::area(&a.shape);
    let (mut left, mut given, mut shone) = (dt, 0., 0.);
    while left > 0. {
        let (t, c) = (a.matter.temperature as f64 + ZERO, capacity(a));
        let over = t - still;
        // Close enough. Nobody can tell the difference by hand.
        if over.abs() < 0.5 { given += c * over; a.matter.temperature = if (calm - MILD).abs() < 0.5 { MILD } else { calm.clamp(COLDEST, HOTTEST) }; break; }
        let rate = |over: f64| area * around.takes(still + over) / (c * over);
        let first = rate(over);
        if first <= 0. { break; }
        // It slows down as it goes. Half way through a step is the best guess for all of it.
        let step = left.min(0.1 / first);
        let middle = over * (-0.5 * first * step).exp();
        let lost = over * (1. - (-rate(middle) * step).exp());
        a.matter.temperature = ((t - lost - ZERO) as f32).clamp(COLDEST, HOTTEST);
        given += c * lost;
        shone += area * around.shines(still + middle) * step;
        left -= step;
    }
    if let Some(room) = room {
        // The air never gets hotter or colder than what heats or cools it.
        let (air, c) = (given - shone, capacity(a));
        let fits = room.admits(a.matter.temperature as f64 + ZERO);
        let gets = if air * fits <= 0. { 0. } else { air.signum() * air.abs().min(fits.abs()) };
        a.matter.temperature = (a.matter.temperature + ((air - gets) / c) as f32).clamp(COLDEST, HOTTEST);
        given -= air - gets;
        room.receive(&[0.; gas::KINDS], gets);
    }
    given
}
/// One round of taps with a hammer on hot metal that lies on a cold stone. The
/// hammer takes up what flows into it through `patch` square metres. If the
/// world stands still meanwhile, the time in the open air has to count too.
pub fn hammered(a: &mut Artifact, hammer: &mut Artifact, patch: f64, still: bool) {
    let soaks = |a: &Artifact| { let s = made(a); (s.conduction as f64 * s.capacity as f64 * s.density as f64).sqrt() };
    let (x, y) = (soaks(a), soaks(hammer));
    let (own, other) = (capacity(a), capacity(hammer));
    let over = (a.matter.temperature - hammer.matter.temperature) as f64;
    // Two bodies that touch briefly, each too thick to warm through.
    let joules = (2. * patch * over * x * y / (x + y) * (TOUCH / std::f64::consts::PI).sqrt()).clamp(0., (over * own * other / (own + other)).max(0.));
    a.matter.temperature -= (joules / own) as f32;
    hammer.matter.temperature += (joules / other) as f32;
    let under = REST * shaping::area(&a.shape) / 3.;
    a.matter.temperature = MILD + (a.matter.temperature - MILD) * (-under * BEAT / own).exp() as f32;
    if still { cool(a, &Around::open(), BEAT); }
}

impl World {
    pub fn around(&self, p: V3) -> Around {
        let depth = if self.room.is_some() { 0. } else { self.water_depth(p.xz()) };
        Around { air: self.air(p), sees: self.sees(p), wind: length(self.draught(p)) as f64, wet: depth > 0.01 && depth + self.ground(p.x, p.z) > p.y }
    }
}

struct Cooler { dt: f64, room: Option<Room>, hot: Vec<Radiator>, absent: bool }
impl Cooler {
    fn one(&mut self, w: &World, a: &mut ArtifactRef, p: V3, v: V3) {
        // Looking up the air costs more than a glance at a thing in the open.
        if (w.room.is_none() || self.absent) && !warm(a) { return; }
        // Whoever is away is nowhere near this air.
        let mut around = if self.absent { Around::open() } else { w.around(p) };
        let room = self.room.as_mut().filter(|r| !self.absent && r.holds(p));
        // Others may have warmed it already.
        if let Some(room) = &room { around.air = room.air_inside(); }
        if !differs(a, (around.still() - ZERO) as f32) { return; }
        if v != V3::ZERO && !self.absent { around.wind = length(w.draught(p) - v) as f64; }
        let joules = trade(Arc::make_mut(a), &around, self.dt, room);
        // Water swallows the glow, and little is felt of anything mild.
        if !self.absent && !around.wet && joules > 5. * self.dt { self.hot.push(Radiator { at: p, watts: joules / self.dt }); }
    }
    fn all(&mut self, w: &World, stock: &mut Stock, p: V3) { for a in stock { self.one(w, a, p, V3::ZERO); } }
    fn bag(&mut self, w: &World, inv: &mut Inventory, e: Eye) {
        let p = e.p - Y * 0.56;
        self.all(w, &mut inv.carried, p);
        if let Some(a) = &mut inv.external { self.one(w, a, p, V3::ZERO); }
    }
}
/// Cool everything loose in the world for `dt` seconds. Returns what shines.
pub fn settle(w: &mut World, eye: Eye, dt: f64) -> Vec<Radiator> {
    let mut c = Cooler { dt, room: w.room, hot: vec![], absent: false };
    // Look at the world and change one holder at a time.
    macro_rules! each { ($place:expr, |$held:ident| $run:expr) => { { let mut $held = std::mem::take(&mut $place); $run; $place = $held; } }; }
    each!(w.survival.inv, |bag| c.bag(w, &mut bag, eye));
    each!(w.party.players, |people| for p in &mut people {
        // Things cool for somebody who is away as well, but nobody feels it.
        c.absent = !p.present();
        c.bag(w, &mut p.inv, p.eye);
        c.absent = false;
    });
    each!(w.survival.nodes, |nodes| for n in nodes.iter_mut().filter(|n| n.dropped) { c.all(w, &mut n.objects, n.p + Y * 0.025); });
    each!(w.storage.baskets, |baskets| for b in &mut baskets { c.all(w, &mut b.contents, b.p + Y * 0.15); });
    each!(w.actions.airborne.moving, |flying| for b in &mut flying { let (p, v) = (b.pose.point(b.center), b.velocity); c.one(w, &mut b.object, p, v); });
    each!(w.actions.bow.shafts, |shafts| for s in &mut shafts { let (p, v) = (s.point, s.velocity); c.one(w, &mut s.object, p, v); });
    each!(w.housing.release, |fallen| for (a, b) in fallen.loose.iter_mut().zip(&fallen.falling) { c.one(w, a, b.body.pose.origin, b.body.motion.velocity); });
    each!(w.housing.structure.nodes, |nodes| for j in &mut nodes { let p = j.pose.origin; for a in j.member.iter_mut().chain(&mut j.cord) { c.one(w, a, p, V3::ZERO); } });
    each!(w.housing.houses, |houses| for h in &mut houses { let p = up(h.plan.center, w.ground(h.plan.center.x, h.plan.center.y) + 0.5); for stock in &mut h.plan.stock { c.all(w, stock, p); } });
    each!(w.home.supplies, |stock| if !stock.is_empty() { c.all(w, &mut stock, w.home.base(w) + Y * 0.1); });
    let (hearth, cart) = (w.industry.hearth.p, w.industry.cart.p);
    each!(w.industry.cart.cargo, |stock| c.all(w, &mut stock, cart + Y * 0.15));
    each!(w.industry.cart.site.parts, |stock| c.all(w, &mut stock, cart + Y * 0.05));
    each!(w.industry.hearth.site.parts, |stock| c.all(w, &mut stock, hearth + Y * 0.05));
    // Iron in the embers takes its heat from them.
    if !w.industry.hearth.reheating() { each!(w.industry.hearth.charge, |stock| c.all(w, &mut stock, hearth + Y * 0.1)); }
    each!(w.forest.debris.chips, |chips| for k in &mut chips { flake(w, k, dt, &mut c.room); });
    w.room = c.room;
    c.hot
}
/// A chip has no record of its own.
fn flake(w: &World, k: &mut WoodChip, dt: f64, room: &mut Option<Room>) {
    if (k.matter.temperature - MILD).abs() < 0.5 || k.milligrams <= 0 { return; }
    let mut a = Artifact { item: if k.mineral { Item::Stone } else { Item::Stick }, matter: k.matter, shape: k.shape.clone(), ..Default::default() };
    a.set_mass(k.milligrams as i64);
    let p = k.pose.origin;
    trade(&mut a, &w.around(p), dt, room.as_mut().filter(|r| r.holds(p)));
    k.matter.temperature = a.matter.temperature;
}
