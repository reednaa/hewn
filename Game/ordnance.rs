//! Charges, casings, plates and every steel fragment, in any landscape.
//! A burst shares one budget of energy between its casing, the plates it
//! faces, people and the ground. Nothing here is scripted: a wound comes from
//! a piece that crossed the body, or from pressure on skin in view.
use crate::archive::{Archive, check};
use crate::error::{Res, fail};
use crate::fields;
use crate::world::*;
use engine::ballistics::*;
use engine::blast::*;
use engine::frames::Frame;
use engine::gas::{self, Space};
use engine::medium::Medium;
use engine::shell::*;
use std::thread::JoinHandle;

/// A pressurised box with a deck, in the space above the landscape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    /// Middle of the deck, and half the width, the height and half the depth.
    pub deck: V3,
    pub size: V3,
    /// The air inside.
    pub gas: Space,
    /// The same air, as whatever moves through it feels it.
    inside: Medium,
}
impl Room {
    /// Kelvin of its walls, and of the air while nothing leaks.
    const WALL: f64 = 288.15;
    pub fn new(deck: V3, size: V3) -> Room { let mut r = Room { deck, size, gas: Space::default(), inside: Medium::VACUUM }; r.fill(1.); r }
    /// Fill it with a share of ordinary air.
    pub fn fill(&mut self, share: f32) {
        let air = gas::State::of(Medium { pressure: Medium::EARTH.pressure * share, ..Medium::EARTH }, Self::WALL);
        self.gas = Space::filled(4. * self.size.x as f64 * self.size.y as f64 * self.size.z as f64, &air);
        self.settle();
    }
    fn settle(&mut self) {
        let s = self.gas.state_near(Self::WALL);
        self.inside = Medium { density: s.density as f32, pressure: s.pressure as f32, ..Medium::EARTH };
    }
    /// Pressure inside, against that of ordinary air.
    pub fn air(&self) -> f32 { self.inside.pressure / Medium::EARTH.pressure }
    /// Let air out into space through an open area.
    fn leak(&mut self, open: f64, dt: f64) {
        // A torn edge narrows the stream.
        gas::vent(&mut self.gas, &gas::State::of(Medium::VACUUM, 3.), 0.8 * open, dt);
        self.settle();
    }
    /// The walls warm air that has grown cold, and cool air that something heats.
    pub(crate) fn temper(&mut self, dt: f64) {
        if (self.gas.state_near(Self::WALL).temperature - Self::WALL).abs() < 0.01 { return; }
        let (x, y, z) = (self.size.x as f64, self.size.y as f64, self.size.z as f64);
        let watts = gas::brush(&self.gas.state_near(Self::WALL), 0.5) * (8. * x * z + 4. * y * (x + z));
        self.gas.soak(Self::WALL, Self::WALL, watts, dt);
        self.settle();
    }
    /// Gas and heat from something that runs inside. What it breathed in counts against it.
    pub fn receive(&mut self, kg: &gas::Mix, joules: f64) {
        for (a, b) in self.gas.kg.iter_mut().zip(kg) { *a = (*a + b).max(0.); }
        self.gas.joules += joules;
        self.settle();
    }
    /// Joules that its air takes, or gives, until it is this hot.
    pub(crate) fn admits(&self, kelvin: f64) -> f64 {
        let s = self.air_inside();
        if s.temperature <= 0. || s.pressure <= 0. { return 0.; }
        s.pressure * self.gas.volume / (s.temperature * (s.gamma - 1.)) * (kelvin - s.temperature)
    }
    /// The gas inside as an opening would see it.
    pub fn air_inside(&self) -> gas::State { self.gas.state_near(Self::WALL) }
    pub fn over(&self, p: V2, margin: f32) -> bool { (p.x - self.deck.x).abs() <= self.size.x - margin && (p.y - self.deck.z).abs() <= self.size.z - margin }
    pub fn holds(&self, p: V3) -> bool { self.over(p.xz(), 0.) && p.y >= self.deck.y && p.y <= self.deck.y + self.size.y }
}

pub struct Plate {
    pub shell: Shell,
    /// World time at which the clock of the shell read zero.
    began: f64,
    pub color: C,
    skin: Mesh,
    drawn: Option<u32>,
}
impl Plate {
    pub fn new(shell: Shell, color: C) -> Plate { Plate { shell, began: 0., color, skin: Mesh::default(), drawn: None } }
    pub fn trace(&self, a: V3, b: V3) -> Option<V3> {
        let ray = b - a;
        let t = self.skin.v.chunks_exact(3).filter_map(|t| {
            let (p, u, v) = (t[0].pos(), t[1].pos() - t[0].pos(), t[2].pos() - t[0].pos());
            let (h, s) = (cross(ray, v), a - p);
            let d = dot(u, h);
            if d.abs() < 1e-12 { return None; }
            let (q, x) = (cross(s, u), dot(s, h) / d);
            let (y, t) = (dot(ray, q) / d, dot(v, q) / d);
            (x >= 0. && y >= 0. && x + y <= 1. && (0. ..=1.).contains(&t)).then_some(t)
        }).min_by(f32::total_cmp)?;
        Some(a + ray * t)
    }
    fn refresh(&mut self) {
        if !self.shell.awake && self.drawn == Some(self.shell.revision) { return; }
        self.skin.v.clear();
        self.shell.draw(&mut self.skin, self.color, STEEL);
        self.drawn = Some(self.shell.revision);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind { Rocket, Grenade }
#[derive(Clone, Copy, Debug)]
pub struct Munition {
    pub kind: Kind,
    pub charge: f32,
    /// A thin steel wall, and steel balls pressed into the filling.
    pub radius: f32, pub length: f32, pub wall: f32, pub balls: u32,
    pub pose: Frame,
    pub v: V3, pub w: V3,
    /// Seconds left. A rocket has none and bursts at `standoff` instead.
    pub fuse: f32,
    pub standoff: f32,
    pub seed: u32,
    /// Set at launch.
    id: u64,
}
impl Munition {
    pub fn rocket(charge: f32, p: V3, v: V3, standoff: f32, seed: u32) -> Munition {
        let radius = 0.036 * (charge / 0.5).cbrt();
        // The case grows with its filling.
        let length = max(0.06, charge / (1650. * PI * sq(radius)));
        Munition { kind: Kind::Rocket, charge, radius, length, wall: 0.0018, balls: 0, pose: shaping::along(p, unit(v)), v, w: V3::ZERO, fuse: f32::INFINITY, standoff: max(standoff, 0.5 * length + 0.004), seed, id: 0 }
    }
    pub fn grenade(charge: f32, p: V3, v: V3, fuse: f32, balls: u32, seed: u32) -> Munition {
        let radius = 0.029 * (charge / 0.18).cbrt();
        let length = max(0.03, charge / (1650. * PI * sq(radius)));
        Munition { kind: Kind::Grenade, charge, radius, length, wall: 0.003, balls, pose: Frame { origin: p, ..Default::default() }, v, w: v3(2.1, 0.4, 1.3), fuse, standoff: 0., seed, id: 0 }
    }
    pub fn casing(&self) -> Shell {
        let chart = Chart::Tube { origin: -Y * (0.5 * self.length), axis: Y, side: X, radius: self.radius };
        Shell::new(ShellMaterial::CASING, chart, v2(TAU * self.radius, self.length), self.wall, 0.012, self.seed, true, false)
    }
    const BALL: f32 = 0.0021;
    fn ball_mass() -> f32 { 7850. * 4.18879 * Self::BALL * Self::BALL * Self::BALL }
    pub fn mass(&self) -> f32 { self.charge + 7850. * TAU * self.radius * self.length * self.wall + self.balls as f32 * Self::ball_mass() }
    fn speeds(&self) -> (f32, f32) {
        let metal = self.mass() - self.charge;
        let charge = Charge::composition_b(self.charge);
        let speed = charge.casing_speed(metal, 0.5);
        // What the casing took is missing from the blast.
        let share = 0.5 * metal * sq(speed) / charge.energy() as f32;
        (speed, self.charge * max(0.2, 1. - share))
    }
    pub fn blast(&self, at: V3, medium: Medium) -> Blast { Blast { at, charge: Charge::composition_b(self.speeds().1), medium } }
}

/// One wound channel or a patch of skin that took a blast.
#[derive(Clone, Copy, Debug)]
pub struct Wound { pub patient: u64, pub part: u32, pub tissue: u32, pub joules: f32, pub cause: Origin, pub fragment: u64, pub speed: f32, pub source: V3 }

#[derive(Clone, Copy, Debug, Default)]
pub struct Audit {
    /// Joules released, given to plates, given to casings and left in people.
    pub released: f64, pub plates: f64, pub casings: f64, pub people: f64, pub scenery: f64, pub loose: f64,
    /// Kilograms of explosive that turned into gas, and of steel swept up long after.
    pub burnt: f64, pub cleared: f64,
}

struct Solved { casing: Vec<ShellPiece>, plates: Vec<(usize, u32, Vec<bool>, Shell, Vec<ShellPiece>, f64, f32)> }
/// Work begun when a munition is launched, for the moment it bursts.
struct Forecast { at: V3, id: u64, density: f32, work: JoinHandle<Solved> }

pub struct Ordnance {
    pub clock: f64,
    next: u64,
    pub swarm: Swarm,
    pub plates: Vec<Plate>,
    pub munitions: Vec<Munition>,
    pending: Vec<(f64, Fragment)>,
    pub wounds: Vec<Wound>,
    flashes: Vec<(V3, f32, f64)>,
    pub audit: Audit,
    pub last_burst: f64,
    /// 1 at the pace of the world. The rest of the world slows along with it.
    pub pace: f32,
    forecast: Option<Forecast>,
}
impl Default for Ordnance {
    fn default() -> Ordnance {
        Ordnance { clock: 0., next: 1, swarm: Swarm::default(), plates: vec![], munitions: vec![], pending: vec![], wounds: vec![], flashes: vec![],
            audit: Audit::default(), last_burst: f64::NEG_INFINITY, pace: 1., forecast: None }
    }
}

/// Pieces of a casing, moving with the munition, relative to its middle.
fn shatter(m: &Munition, alone: bool) -> Vec<ShellPiece> {
    let mut shell = m.casing();
    let (speed, _) = m.speeds();
    let areal = 7850. * m.wall;
    shell.strike(|_, n| n * (areal * speed), 6e-6);
    let mut out = vec![];
    shell.finish(alone, &mut out);
    out
}
/// Load a plate and follow it until it rests.
fn break_plate(shell: &mut Shell, blast: &Blast, open: &[bool], alone: bool) -> (Vec<ShellPiece>, f64, f32) {
    let from = shell.time;
    let energy = load_plate(shell, blast, open);
    let mut out = vec![];
    shell.finish(alone, &mut out);
    (out, energy, from)
}
/// `open` tells which cells the burst can see. A smaller cell made on the way
/// follows the one it came from.
fn load_plate(shell: &mut Shell, blast: &Blast, open: &[bool]) -> f64 {
    let near = shell.cells.iter().map(|c| distance(c.p, blast.at)).fold(f32::INFINITY, f32::min);
    if open.iter().all(|&o| o) { return shell.strike(|p, n| blast.load(p, n), blast.duration(near)); }
    let sites: Vec<V3> = shell.cells.iter().map(|c| c.p).collect();
    let seen = |p: V3| (0..sites.len()).min_by(|&a, &b| distance_squared(sites[a], p).total_cmp(&distance_squared(sites[b], p))).is_some_and(|i| open[i]);
    shell.strike(|p, n| if seen(p) { blast.load(p, n) } else { V3::ZERO }, blast.duration(near))
}
/// Which cells of a plate have a clear line to the burst. Empty if none has.
fn exposed(w: &World, plates: &[Plate], k: usize, at: V3) -> Vec<bool> {
    let s = &plates[k].shell;
    if !s.cells.iter().any(|c| !c.gone && distance(c.p, at) < 6.) { return vec![]; }
    let covers: Vec<(&Shell, V3, V3)> = plates.iter().enumerate().filter(|&(i, _)| i != k).filter_map(|(_, p)| match p.shell.chart {
        Chart::Plane { origin, u, v } => Some((&p.shell, origin, cross(u, v))),
        _ => None,
    }).collect();
    let open: Vec<bool> = s.cells.iter().map(|c| {
        if c.gone || distance(c.p, at) >= 6. { return false; }
        let limit = blend(at, c.p, 0.995);
        // Both ends well on one side of a sheet need no closer look.
        if covers.iter().any(|&(p, origin, n)| {
            let (a, b) = (dot(at - origin, n), dot(limit - origin, n));
            !(a * b > 0. && min(a.abs(), b.abs()) > 0.05) && p.trace(at, limit, 0., f32::INFINITY, f32::INFINITY).is_some()
        }) { return false; }
        !w.barred(at, limit, &mut V3::ZERO.clone())
    }).collect();
    if open.contains(&true) { open } else { vec![] }
}
/// Exact face under a small moving point.
fn face(w: &World, from: V3, d: V3, kg: f32, speed: f32) -> WoodImpact {
    let tip = StoneEdge { samples: vec![V3::ZERO], flakes: vec![-1], kg, ..Default::default() };
    let at = |origin: V3| StrikePose { frame: Frame { origin, ..Default::default() }, ..Default::default() };
    let mut hit = sweep_edge(w, &tip, &at(from - d * 0.01), &at(from + d * 0.02), 0.03 / speed, false);
    hit.motion = d * speed;
    hit.momentum = kg * speed;
    hit.energy = 0.5 * kg * sq(speed);
    hit
}

impl World {
    /// What a machine at a point breathes.
    pub fn air(&self, p: V3) -> gas::State {
        match self.room { Some(r) if r.holds(p) => r.air_inside(), _ => gas::State::of(self.medium(p), 293.) }
    }
    /// How hot the things are on which something shines there, in kelvin.
    pub fn sees(&self, p: V3) -> f64 { if self.room.is_some_and(|r| r.holds(p)) { Room::WALL } else { 293. } }
    /// Gravity, air and carrier at a point. Valleys keep ordinary air.
    pub fn medium(&self, p: V3) -> Medium {
        match self.room {
            Some(r) if r.holds(p) => r.inside,
            Some(_) => Medium::VACUUM,
            None => Medium::EARTH,
        }
    }
}

#[derive(Clone, Copy)]
enum Target { Scenery, Plate(usize, Touch), Person(u64) }
struct Field<'a> { w: &'a mut World, plates: &'a mut Vec<Plate>, next: &'a mut u64, wounds: &'a mut Vec<Wound>, audit: &'a mut Audit, born: Vec<Fragment>, start: f64, scars: u32 }
impl Field<'_> {
    fn name(&mut self) -> u64 { *self.next += 1; *self.next - 1 }
    fn bounce(f: &mut Fragment, n: V3, back: f32, along: f32) {
        let push = dot(f.v, n);
        f.v = (f.v - n * push) * along + n * (push.abs() * back);
        // Friction at an off-centre contact turns part of the motion into spin.
        f.w = f.w * 0.5 + cross(n, f.v) * (0.4 / max(f.radius, 0.002));
        let limit = 2.0e4;
        f.w = f.w * min(1., limit / max(1., length(f.w)));
        f.pose.origin += n * 4e-4;
    }
    fn plate(&mut self, f: &mut Fragment, k: usize, touch: Touch) -> Outcome {
        let (speed, energy) = (length(f.v), f.energy());
        let d = f.v / max(speed, 1e-6);
        let cos = max(0.05, dot(d, touch.normal).abs());
        let shell = &mut self.plates[k].shell;
        let (path, flow) = (touch.thickness / cos, shell.material.flow);
        // Pushing a plug through costs five times the flow stress over its volume.
        let need = 5. * flow * f.presented * path;
        if energy <= need {
            if cos > 0.5 && speed < 12. && length_squared(self.w.medium(f.pose.origin).gravity) > 0. && touch.normal.y > 0.7 { return Outcome::Rest; }
            // The dent takes the normal part.
            Self::bounce(f, touch.normal, if speed > 60. { 0.12 } else { 0.3 }, 0.7);
            return self.crack(f, energy, touch.normal);
        }
        let radius = (f.presented / PI).sqrt();
        // Metal that an earlier piece took away can't leave twice.
        let plug = shell.bore(touch.rest, radius);
        let after = (2. * (energy - need) / (f.mass + plug)).sqrt();
        f.v = d * after;
        f.pose.origin += d * (0.5 * path + 4e-4);
        if plug < 1e-6 { return self.crack(f, need * 0.5, touch.normal); }
        let mut disc = Mesh::default();
        let frame = shaping::along(V3::ZERO, d);
        disc.rod(frame.y * (-0.5 * shell.plan.thickness), frame.y * (0.5 * shell.plan.thickness), radius, radius, 7, 0xa9adb0, STEEL);
        let mut p = Fragment::new(self.name(), Origin::Flake, plug, disc, vec![], Frame { origin: f.pose.origin, ..Default::default() }, d * after, cross(d, X) * 900.);
        p.source = f.pose.origin;
        // The plug leaves at a slight angle to the piece behind it.
        let side = unit(cross(d, if d.y.abs() < 0.9 { Y } else { X }));
        let push = side * (0.06 * after * (random2(p.id as i32, 5, 77) - 0.5));
        p.v += push;
        f.v -= push * (plug / f.mass);
        self.born.push(p);
        self.crack(f, need * 0.5, touch.normal)
    }
    /// Spend part of a blow on tearing the piece itself.
    fn crack(&mut self, f: &mut Fragment, joules: f32, n: V3) -> Outcome {
        let section = f.mass / (7850. * max(f.radius, 1e-3));
        let need = section * 1.4e6;
        if f.grains.len() > 1 && joules > need {
            let axis = unit(cross(n, f.pose.z + X * 0.01));
            let id = self.name();
            if let Some((a, b)) = f.split(axis, min(need, 0.5 * f.energy()), id) { *f = a; self.born.push(b); }
        }
        Outcome::Continue
    }
    fn person(&mut self, f: &mut Fragment, id: u64) -> Outcome {
        let speed = length(f.v);
        let d = f.v / max(speed, 1e-6);
        let (energy, edge, mass, start) = (f.energy(), f.edge, f.mass, f.pose.origin);
        // The channel ends where something solid stands behind the skin.
        let mut far = start + d * 0.9;
        let mut wall = V3::ZERO;
        if self.w.barred(start, far, &mut wall) { far = wall; }
        for p in self.plates.iter() { if let Some(t) = p.shell.trace(start, far, 0., f32::INFINITY, f32::INFINITY) { far = blend(start, far, t.t); } }
        let Some(body) = self.w.person_mut(id) else { return Outcome::Continue };
        let pass = body.sweep(start - d * 0.004, far, 1., edge, |_| energy);
        body.transfer(&pass, f.v, mass);
        let spent = pass.initial - pass.energy;
        if spent > 0. {
            self.audit.people += spent as f64;
            for (part, &joules) in pass.spent.iter().enumerate() {
                if joules > 0. {
                    let tissue = pass.tissue[part];
                    self.wounds.push(Wound { patient: id, part: part as u32, tissue: tissue as u32, joules, cause: f.origin, fragment: f.id, speed, source: f.source });
                }
            }
        }
        if pass.part >= 0 {
            let frame = body.carried().frame(pass.part as usize, pass.anchor);
            let local = |v: V3| v3(dot(v, frame.x), dot(v, frame.y), dot(v, frame.z));
            let at = Frame { origin: pass.anchor, x: local(f.pose.x), y: local(f.pose.y), z: local(f.pose.z) };
            return Outcome::Lodge { owner: id, part: pass.part as u32, at };
        }
        if pass.initial > 0. { f.v *= (pass.energy / pass.initial).sqrt(); }
        // Clear of the severed cells at the point of entry.
        f.pose.origin += d * 0.002;
        Outcome::Continue
    }
    fn scenery(&mut self, f: &mut Fragment, c: &Contact<Target>) -> Outcome {
        let speed = length(f.v);
        let mut hit = face(self.w, c.point, f.v / max(speed, 1e-6), f.mass, max(speed, 0.1));
        let part = if hit.valid() && hit.surface == Impact::Machine { self.w.machines.part(&hit) } else { None };
        let Some(part) = part else { return self.meet(f, c, hit) };
        // A part that moves is met at the speed between the two, and gets
        // back exactly the push that slows the fragment.
        let (drift, machine, normal) = (self.w.machines.drift(&hit), hit.source as usize, hit.normal);
        let (mass, closing, born) = (f.mass, f.v - drift, self.born.len());
        if dot(closing, normal) >= 0. { f.pose.origin = c.point + normal * 0.002; return Outcome::Continue; }
        f.v = closing;
        (hit.motion, hit.energy, hit.momentum) = (unit(closing), f.energy(), 0.);
        let out = self.meet(f, c, hit);
        let left = if matches!(out, Outcome::Rest) { V3::ZERO } else { f.v };
        self.w.machines.recoil(machine, part, c.point, (closing - left) * mass);
        for f in self.born[born..].iter_mut().chain([f]) { f.v += drift; }
        out
    }
    fn meet(&mut self, f: &mut Fragment, c: &Contact<Target>, hit: WoodImpact) -> Outcome {
        let speed = length(f.v);
        let d = f.v / max(speed, 1e-6);
        let energy = f.energy();
        if !hit.valid() {
            // Soil has no face of its own at a steep edge.
            return if energy < 0.02 * f.mass * 1e3 || speed < 40. { Outcome::Rest } else { f.pose.origin = c.point + c.normal * 0.002; Self::bounce(f, c.normal, 0.05, 0.3); Outcome::Continue };
        }
        let (surface, material, n) = (hit.surface, hit.material, hit.normal);
        // Wood and plaster resist with a crushing stress over the path. Look
        // back from ever further ahead for the first way out, so that whatever
        // stands behind it is met in its own turn. The mark comes after that.
        let resist = if surface == Impact::Machine { crate::machines::resistance(self.w, &hit) } else { 6.0e7 };
        let depth = energy / (f.presented * resist);
        let mut back = V3::ZERO;
        let (mut through, mut ahead) = (false, 0.004);
        while material != STONE && surface != Impact::Soil && !through && ahead < min(depth, 4.) {
            ahead = min(ahead + 0.012, depth);
            through = sweep_contact(self.w, c.point + d * ahead, c.point + d * 0.001, &mut back) != Impact::Flight;
        }
        let mut spent = 0.;
        // Small splinters leave marks too fine to carve.
        if energy > 25. && self.scars < 40 {
            self.scars += 1;
            spent = FreeImpact::transfer(self.w, hit, f.presented, true);
            self.audit.scenery += spent as f64;
        }
        f.pose.origin = c.point;
        match surface {
            Impact::Soil => Outcome::Rest,
            Impact::Rock | Impact::Fragment | Impact::Source if material == STONE => {
                if speed < 3. { return Outcome::Rest; }
                f.v *= (max(0., energy - spent) / energy).sqrt();
                Self::bounce(f, n, 0.22, 0.6);
                self.crack(f, 0.5 * energy * sq(dot(d, n)), n)
            }
            Impact::Machine if !through => {
                if speed < 3. && n.y > 0.7 { return Outcome::Rest; }
                f.v *= (max(0., energy - spent) / energy).sqrt();
                Self::bounce(f, n, 0.25, 0.7);
                self.crack(f, 0.5 * energy * sq(dot(d, n)), n)
            }
            _ => {
                if !through || depth < f.edge { if speed < 25. && depth < f.edge { Self::bounce(f, n, 0.2, 0.5); return if speed < 1.5 { Outcome::Rest } else { Outcome::Continue }; } return Outcome::Rest; }
                // Breaking a part of a machine takes its toll as well.
                let toll = if surface == Impact::Machine { spent / energy } else { 0. };
                f.v *= (1. - saturate(max(distance(back, c.point) / depth, toll))).sqrt();
                f.pose.origin = back + d * 0.002;
                Outcome::Continue
            }
        }
    }
}
impl engine::ballistics::Arena for Field<'_> {
    type Target = Target;
    fn medium(&self, p: V3) -> Medium { self.w.medium(p) }
    fn first(&mut self, f: &Fragment, from: V3, to: V3, begin: f32, end: f32) -> Option<Contact<Target>> {
        let d = to - from;
        let len = length(d);
        if len < 1e-7 { return None; }
        let ray = d / len;
        let mut best: Option<Contact<Target>> = None;
        let mut end_at = to;
        let mut point = V3::ZERO;
        if self.w.barred(from, to, &mut point) {
            best = Some(Contact { t: distance(point, from) / len, point, normal: -ray, target: Target::Scenery });
            end_at = point;
        }
        for (k, p) in self.plates.iter().enumerate() {
            let zero = (self.start - p.began) as f32;
            if let Some(touch) = p.shell.trace(from, to, f.edge, zero + begin, zero + end) && best.is_none_or(|b| touch.t < b.t) {
                best = Some(Contact { t: touch.t, point: from + d * touch.t, normal: touch.normal, target: Target::Plate(k, touch) });
                end_at = from + d * touch.t;
            }
        }
        if 0.5 * f.mass * length_squared(f.v) > 0.05 {
            let reach = distance(from, end_at);
            let mut found = None;
            self.w.each_body(|id, body| {
                let near = clamp(dot(body.pose[anatomy::HIPS].origin - from, ray), 0., reach);
                if distance_squared(from + ray * near, body.pose[anatomy::HIPS].origin) > sq(1.5) { return; }
                let mut t = 1.;
                body.sweep(from, end_at, 1., f.edge, |u| { t = u; 0. });
                if t < 1. && found.is_none_or(|(old, _)| t < old) { found = Some((t, id)); }
            });
            if let Some((t, id)) = found {
                let point = from + ray * (t * reach);
                best = Some(Contact { t: t * reach / len, point, normal: -ray, target: Target::Person(id) });
            }
        }
        best
    }
    fn strike(&mut self, f: &mut Fragment, c: &Contact<Target>, _: f32) -> Outcome {
        match c.target {
            Target::Plate(k, touch) => self.plate(f, k, touch),
            Target::Person(id) => self.person(f, id),
            Target::Scenery => self.scenery(f, c),
        }
    }
    fn born(&mut self) -> Vec<Fragment> { std::mem::take(&mut self.born) }
}

impl Ordnance {
    /// Let a piece fly from now on.
    pub fn release(&mut self, f: Fragment) {
        self.pending.push((self.clock, Fragment { id: self.next, ..f }));
        self.next += 1;
    }
    /// Put it back after a step that worked with it outside of the world.
    /// Pieces that came loose from something else meanwhile join the others.
    fn restore(mut self, w: &mut World) {
        for (_, f) in std::mem::take(&mut w.ordnance.pending) { self.release(f); }
        w.ordnance = self;
    }
    const TICK: f32 = 1. / 120.;
    const MOST: usize = 4000;
    const REACH: f32 = 600.;
    pub fn quiet(&self) -> bool {
        self.munitions.is_empty() && self.pending.is_empty() && self.plates.iter().all(|p| !p.shell.awake) && self.swarm.flying() == 0
    }
    /// Steel in plates, casings and loose pieces, in kilograms.
    pub fn steel(&self) -> f64 {
        self.plates.iter().map(|p| p.shell.mass()).sum::<f64>() + self.swarm.all.iter().chain(self.pending.iter().map(|p| &p.1)).map(|f| f.mass as f64).sum::<f64>()
            + self.munitions.iter().map(|m| (m.mass() - m.charge) as f64).sum::<f64>() + self.audit.cleared
    }
    /// Release a munition. Its burst is worked out while it flies.
    pub fn launch(w: &mut World, mut m: Munition) {
        m.id = w.ordnance.next;
        w.ordnance.next += 1;
        let at = Self::foresee(w, m);
        w.ordnance.munitions.push(m);
        let Some(at) = at else { return };
        let medium = w.medium(at);
        let blast = m.blast(at, medium);
        let o = &w.ordnance;
        let near: Vec<_> = (0..o.plates.len()).filter(|&k| o.plates[k].shell.asleep()).filter_map(|k| {
            let open = exposed(w, &o.plates, k, at);
            (!open.is_empty()).then(|| (k, o.plates[k].shell.revision, open, o.plates[k].shell.clone()))
        }).collect();
        let work = std::thread::Builder::new().name("burst".into()).spawn(move || Solved {
            casing: shatter(&m, true),
            plates: near.into_iter().map(|(k, revision, open, mut s)| { let (p, e, from) = break_plate(&mut s, &blast, &open, true); (k, revision, open, s, p, e, from) }).collect(),
        });
        if let Ok(work) = work { w.ordnance.forecast = Some(Forecast { at, id: m.id, density: medium.density, work }); }
    }
    /// Where it bursts if nothing else moves.
    fn foresee(w: &World, mut m: Munition) -> Option<V3> { (0..600).find_map(|_| Self::fly(w, &mut m, Self::TICK)).map(|b| b.0) }
    fn blocked(w: &World, from: V3, to: V3) -> Option<(f32, V3)> {
        let mut point = V3::ZERO;
        let mut best = None;
        if w.barred(from, to, &mut point) {
            let d = unit(to - from);
            let hit = face(w, point, d, 1., 10.);
            let n = if hit.valid() { hit.normal } else { Y };
            best = Some((distance(from, point) / max(1e-6, distance(from, to)), if dot(n, d) > 0. { -n } else { n }));
        }
        for p in &w.ordnance.plates { if let Some(t) = p.shell.trace(from, to, 0., f32::INFINITY, f32::INFINITY) && best.is_none_or(|b| t.t < b.0) { best = Some((t.t, t.normal)); } }
        best
    }
    /// Move one step. Returns the place of the burst, and when in the step.
    fn fly(w: &World, m: &mut Munition, dt: f32) -> Option<(V3, f32)> {
        let medium = w.medium(m.pose.origin);
        m.v += medium.gravity * dt * if m.kind == Kind::Rocket { 0.05 } else { 1. };
        let from = m.pose.origin;
        let time = min(dt, m.fuse);
        let speed = length(m.v);
        let d = m.v / max(speed, 1e-6);
        let ahead = from + m.v * time + if m.kind == Kind::Rocket { d * m.standoff } else { V3::ZERO };
        if let Some((t, n)) = Self::blocked(w, from, ahead) {
            let hit = blend(from, ahead, t);
            if m.kind == Kind::Rocket {
                let run = max(0., distance(from, hit) - m.standoff);
                return Some((from + d * run, min(time, run / max(speed, 1e-3))));
            }
            m.pose.origin = hit + n * 0.004;
            let push = dot(m.v, n);
            m.v = (m.v - n * push) * 0.6 + n * (push.abs() * 0.3);
        } else { m.pose.origin = from + m.v * time; }
        m.fuse -= dt;
        (m.fuse <= 0.).then_some((m.pose.origin, time))
    }
    pub fn step(w: &mut World, dt: f32) {
        if dt <= 0. || (w.ordnance.munitions.is_empty() && w.ordnance.pending.is_empty() && w.ordnance.swarm.all.is_empty() && w.ordnance.plates.is_empty()) { return; }
        let start = w.ordnance.clock;
        w.ordnance.clock += dt as f64;
        let mut flying = std::mem::take(&mut w.ordnance.munitions);
        let mut burst = vec![];
        flying.retain_mut(|m| match Self::fly(w, m, dt) { Some((at, t)) => { burst.push((*m, at, t)); false } None => true });
        w.ordnance.munitions = flying;
        burst.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.0.id.cmp(&b.0.id)));
        for (m, at, t) in burst { Self::burst(w, m, at, start + t as f64); }
        let mut o = std::mem::take(&mut w.ordnance);
        let end = o.clock;
        for p in o.plates.iter_mut().filter(|p| p.shell.awake) {
            let mut out = vec![];
            p.shell.advance(dt, &mut out);
            for piece in out { let f = piece.fragment(o.next, if piece.spalled { Origin::Flake } else { Origin::Hull }, 0xb9b2a6, STEEL); o.next += 1; o.pending.push((p.began + piece.time as f64, f)); }
        }
        let mut late = vec![];
        o.pending.retain_mut(|(t, f)| if *t <= end { late.push((*t, std::mem::replace(f, Fragment::new(0, Origin::Chip, 0., Mesh::default(), vec![], Frame::default(), V3::ZERO, V3::ZERO)))); false } else { true });
        late.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.id.cmp(&b.1.id)));
        let late = late.into_iter().map(|(t, f)| (f, clamp((end - t) as f32, 0., dt))).collect();
        let before = o.wounds.len();
        {
            let Ordnance { swarm, plates, next, wounds, audit, .. } = &mut o;
            let mut field = Field { w, plates, next, wounds, audit, born: vec![], start, scars: 0 };
            swarm.advance(&mut field, dt, late);
        }
        if o.wounds.len() > before { w.actions.sound(Cue::Impact); }
        // Air leaves through whatever is open.
        if let Some(room) = &mut w.room {
            let open: f64 = o.plates.iter().map(|p| (p.shell.plan.size.x * p.shell.plan.size.y) as f64 - p.shell.area() + p.shell.holes.iter().map(|h| h.area as f64).sum::<f64>()).sum();
            if open > 1e-5 { room.leak(open, dt as f64); }
        }
        // What has left for good no longer touches anything here.
        let middle = w.room.map_or(V3::ZERO, |r| r.deck);
        // A wide land reaches farther than that itself, into its corners.
        let reach = if w.room.is_some() { Self::REACH } else { max(Self::REACH, 1.6 * w.bed.extent.half()) };
        let cleared = &mut o.audit.cleared;
        o.swarm.all.retain(|f| { let gone = f.flying() && distance_squared(f.pose.origin, middle) > sq(reach); if gone { *cleared += f.mass as f64; } !gone });
        // Forget the oldest pieces at rest, never one that still moves.
        if o.swarm.all.len() > Self::MOST {
            let mut extra = o.swarm.all.len() - Self::MOST;
            let cleared = &mut o.audit.cleared;
            o.swarm.all.retain(|f| { let drop = extra > 0 && !f.flying(); if drop { extra -= 1; *cleared += f.mass as f64; } !drop });
        }
        let now = o.clock;
        o.flashes.retain(|f| now - f.2 < 0.35);
        o.restore(w);
    }
    fn burst(w: &mut World, m: Munition, mut at: V3, start: f64) {
        let mut o = std::mem::take(&mut w.ordnance);
        let mut solved = None;
        if let Some(f) = o.forecast.take_if(|f| f.id == m.id) && distance(f.at, at) < 0.001 && w.medium(at).density == f.density {
            at = f.at;
            // In slow motion the plate is followed step by step instead.
            if o.pace == 1. { solved = f.work.join().ok(); }
        }
        let medium = w.medium(at);
        let blast = m.blast(at, medium);
        let (casing, plates) = solved.map_or((None, vec![]), |s| (Some(s.casing), s.plates));
        o.audit.released += Charge::composition_b(m.charge).energy();
        o.audit.burnt += m.charge as f64;
        o.last_burst = start;
        o.flashes.push((at, m.charge.cbrt(), start));
        let mut open: Vec<Vec<bool>> = (0..o.plates.len()).map(|k| exposed(w, &o.plates, k, at)).collect();
        let pushes = Self::loose(w, &o, &blast);
        // People first. Whatever stood between them and the burst still did.
        Self::press_people(w, &mut o, &blast);
        for (k, revision, seen, shell, pieces, energy, from) in plates {
            let p = &mut o.plates[k];
            if open[k] != seen || p.shell.revision != revision || p.shell.awake { continue; }
            p.shell = shell;
            p.began = start - from as f64;
            o.audit.plates += energy;
            for piece in pieces { let f = piece.fragment(o.next, if piece.spalled { Origin::Flake } else { Origin::Hull }, 0xb9b2a6, STEEL); o.next += 1; o.pending.push((p.began + piece.time as f64, f)); }
            open[k].clear();
        }
        for (k, open) in open.iter().enumerate().filter(|(_, o)| !o.is_empty()) {
            let p = &mut o.plates[k];
            p.began = start - p.shell.time as f64;
            o.audit.plates += load_plate(&mut p.shell, &blast, open);
            if o.pace != 1. { continue; }
            let mut out = vec![];
            p.shell.finish(false, &mut out);
            for piece in out { let f = piece.fragment(o.next, if piece.spalled { Origin::Flake } else { Origin::Hull }, 0xb9b2a6, STEEL); o.next += 1; o.pending.push((p.began + piece.time as f64, f)); }
        }
        for mut piece in casing.unwrap_or_else(|| shatter(&m, false)) {
            piece.centre = m.pose.point(piece.centre) - m.pose.origin + at;
            piece.v = m.pose.direction(piece.v);
            o.audit.casings += 0.5 * piece.mass as f64 * length_squared(piece.v) as f64;
            piece.v += m.v;
            piece.w = m.pose.direction(piece.w);
            let mut f = piece.fragment(o.next, Origin::Casing, 0x6d6257, STEEL);
            // The shape was built in the frame of the munition.
            let offset = f.pose.origin;
            f.shape.v.clear();
            let mut local = piece.clone();
            local.centre = V3::ZERO;
            for c in &mut local.cells { c.p = m.pose.point(c.p) - m.pose.origin + at - offset; c.turn = Turn { x: m.pose.direction(c.turn.x), y: m.pose.direction(c.turn.y), z: m.pose.direction(c.turn.z) }; }
            let shape = local.fragment(f.id, Origin::Casing, 0x6d6257, STEEL);
            (f.shape, f.grains) = (shape.shape, shape.grains);
            (f.presented, f.edge, f.radius) = (shape.presented, shape.edge, shape.radius);
            f.source = at;
            o.next += 1;
            o.pending.push((start + piece.time as f64, f));
        }
        let speed = m.speeds().0;
        for i in 0..m.balls {
            let d = sphere(i, m.balls, m.seed);
            let mut shape = Mesh::default();
            shape.rod(-Y * Munition::BALL * 0.8, Y * Munition::BALL * 0.8, Munition::BALL, Munition::BALL, 6, 0xc9ccd0, STEEL);
            let mut f = Fragment::new(o.next, Origin::Preformed, Munition::ball_mass(), shape, vec![], Frame { origin: at + d * m.radius, ..Default::default() }, d * (0.8 * speed) + m.v, V3::ZERO);
            f.source = at;
            o.audit.casings += 0.5 * (f.mass * sq(0.8 * speed)) as f64;
            o.next += 1;
            o.pending.push((start, f));
        }
        Self::press_scenery(w, &mut o, &blast);
        for (i, push) in pushes {
            let f = &mut o.swarm.all[i];
            let before = f.energy();
            f.v += push;
            o.audit.loose += (f.energy() - before) as f64;
            f.state = State::Flying;
        }
        w.actions.sound(Cue::Fall);
        o.restore(w);
    }
    /// Loose steel in view is swept along. No piece takes more than its share
    /// of the sphere from the charge.
    fn loose(w: &World, o: &Ordnance, blast: &Blast) -> Vec<(usize, V3)> {
        o.swarm.all.iter().enumerate().filter_map(|(i, f)| {
            let r = distance(f.pose.origin, blast.at);
            if r > 5. || matches!(f.state, State::Lodged { .. }) { return None; }
            let share = min(1., f.presented / max(1e-9, 4. * PI * r * r));
            let limit = (2. * share * blast.charge.energy() as f32 / f.mass).sqrt();
            let push = min((blast.products(r) + blast.shock(r)) * f.presented / f.mass, limit);
            let d = unit(f.pose.origin - blast.at);
            (push > 0.5 && r > 1e-4 && !Self::covered(w, o, blast.at, blend(blast.at, f.pose.origin, 1. - min(0.5, 0.01 / r)))).then_some((i, d * push))
        }).collect()
    }
    fn covered(w: &World, o: &Ordnance, from: V3, to: V3) -> bool {
        let mut p = V3::ZERO;
        w.barred(from, to, &mut p) || o.plates.iter().any(|p| p.shell.trace(from, to, 0., f32::INFINITY, f32::INFINITY).is_some())
    }
    /// Pressure on every section of a body in view of the burst.
    fn press_people(w: &mut World, o: &mut Ordnance, blast: &Blast) {
        let mut open = vec![];
        let mut points = vec![];
        w.each_body(|id, b| { let flesh = b.carried(); for part in 0..anatomy::PARTS { points.push((id, part, flesh.point(part, V3::ZERO))); } });
        for (id, part, p) in points { if distance(p, blast.at) < 20. && !Self::covered(w, o, blast.at, p) { open.push((id, part, p)); } }
        for (id, part, p) in open {
            let r = distance(p, blast.at);
            let impulse = blast.products(r) + blast.shock(r);
            if impulse < 15. { continue; }
            let d = (p - blast.at) / max(r, 1e-5);
            let Some(body) = w.person_mut(id) else { continue };
            let bounds = body.plan().half[part];
            let area = 4. * bounds.x * max(bounds.y, bounds.z) * 0.7;
            let push = impulse * area;
            // Tissue behind the skin moves as one layer of about 60 kg/m2.
            let density = sq(impulse) / 120.;
            let mut spent = 0.;
            if density > 400. {
                let across = unit(cross(d, if d.y.abs() < 0.9 { Y } else { X }));
                let up = cross(across, d);
                let reach = length(bounds);
                let n = (reach / 0.02).ceil() as i32;
                for i in -n..=n { for j in -n..=n {
                    let at = p + (across * i as f32 + up * j as f32) * 0.02;
                    let pass = body.sweep(at - d * reach, at + d * (0.4 * reach), 1., 0.006, |_| density * 0.0004);
                    spent += pass.initial - pass.energy;
                } }
                if spent > 0. { o.wounds.push(Wound { patient: id, part: part as u32, tissue: anatomy::SKIN as u32, joules: spent, cause: Origin::Blast, fragment: 0, speed: 0., source: blast.at }); }
            }
            o.audit.people += spent as f64;
            let pose = body.pose[part];
            let kg = crate::player_physics::anatomy::GRAMS[part] as f32 * 1e-3;
            body.physics.impact(part, &pose, V3::ZERO, d * push, 0.5 * sq(push) / kg, push / kg);
        }
    }
    fn press_scenery(w: &mut World, o: &mut Ordnance, blast: &Blast) {
        if w.room.is_some() && w.machines.all.is_empty() { return; }
        const RAYS: u32 = 72;
        let budget = 0.5 * blast.charge.mass * sq(blast.charge.gurney) / RAYS as f32;
        for i in 0..RAYS {
            let d = sphere(i, RAYS, 3);
            let mut point = V3::ZERO;
            let reach = 9. * blast.charge.mass.cbrt();
            if !w.barred(blast.at, blast.at + d * reach, &mut point) || o.plates.iter().any(|p| p.shell.trace(blast.at, point, 0., f32::INFINITY, f32::INFINITY).is_some()) { continue; }
            let r = max(distance(point, blast.at), blast.charge.radius());
            let clear = Blast { medium: Medium::VACUUM, ..*blast };
            let energy = budget * blast.products(r) / clear.products(r) * min(1., sq(0.6 / r));
            if energy < 5. { continue; }
            let kg = 2. * energy / sq(blast.charge.gurney);
            let mut hit = face(w, point, d, kg, blast.charge.gurney);
            if !hit.valid() { continue; }
            hit.energy = energy;
            o.audit.scenery += FreeImpact::transfer(w, hit, 4. * PI * r * r / RAYS as f32, false) as f64;
        }
    }
    pub fn draw(w: &mut World) {
        let mut o = std::mem::take(&mut w.ordnance);
        let mesh = &mut w.moving;
        for p in &mut o.plates {
            p.refresh();
            let half = w.look.filter(|l| p.skin.v.chunks_exact(3).any(|t| l.meets(t)))
                .and_then(|l| crate::slicing::behind(&p.skin, l.plane, &crate::insides::Interior::from_skin(&p.skin.v[0], 0x9e1)).ok());
            mesh.v.extend_from_slice(&half.as_ref().unwrap_or(&p.skin).v);
        }
        for m in &o.munitions {
            let (a, b) = (m.pose.point(-Y * 0.5 * m.length), m.pose.point(Y * 0.5 * m.length));
            mesh.rod(a, b, m.radius, m.radius, 12, 0x4b5540, STEEL);
            if m.kind == Kind::Rocket {
                mesh.rod(b, b + m.pose.y * 0.07, m.radius, 0.006, 12, 0xa3452f, STEEL);
                mesh.rod(a - m.pose.y * 0.16, a, 0.010, 0.020, 8, 0xffc36a, LAMP);
            }
        }
        for f in &o.swarm.all {
            let pose = match f.state {
                State::Lodged { owner, part, at } => match if w.party.active == owner { Some(&w.body) } else { w.party.players.iter().find(|p| p.id == owner).map(|p| &p.body) } {
                    Some(b) => shaping::combined(&b.carried().frame(part as usize, at.origin), &at),
                    None => continue,
                },
                _ => f.pose,
            };
            let first = mesh.v.len();
            shaping::rigid(mesh, &f.shape, &pose);
            // Freshly torn steel glows for a moment.
            if f.flying() && f.age < 0.25 { for v in &mut mesh.v[first..] { v.albedo = mix_color(0xffa04a, v.albedo, saturate(f.age * 4.)); } }
        }
        for &(p, size, t) in &o.flashes {
            let age = (o.clock - t) as f32;
            if age > 0.018 { continue; }
            // Streaks of hot gas. A solid ball would pass through the hull.
            let r = size * (0.10 + 16. * age);
            for i in 0..90 {
                let d = sphere(i, 90, 11);
                let mut end = p + d * (r * (0.5 + 0.5 * random2(i as i32, 3, 9)));
                for plate in &o.plates { if let Some(hit) = plate.shell.trace(p, end, 0., f32::INFINITY, f32::INFINITY) { end = blend(p, end, hit.t); } }
                mesh.rod(p, end, 0.012 * size, 0.002, 4, if i % 3 == 0 { 0xfff3c8 } else { 0xffb04d }, LAMP);
            }
        }
        o.restore(w);
    }
    /// What injured a person, by cause: number of pieces and joules.
    pub fn tally(&self, patient: u64) -> Vec<(Origin, usize, f32)> {
        let mut out: Vec<(Origin, usize, f32)> = vec![];
        let mut seen = crate::error::FastSet::default();
        for w in self.wounds.iter().filter(|w| w.patient == patient) {
            match out.iter_mut().find(|o| o.0 == w.cause) { Some(o) => { o.1 += seen.insert(w.fragment) as usize; o.2 += w.joules; } None => { seen.insert(w.fragment); out.push((w.cause, 1, w.joules)) } }
        }
        out.sort_by_key(|o| o.0);
        out
    }
    /// Let every plate come to rest, so that all of it can be stored.
    pub fn settle(&mut self) {
        for p in &mut self.plates {
            let mut out = vec![];
            p.shell.finish(false, &mut out);
            for piece in out { let f = piece.fragment(self.next, if piece.spalled { Origin::Flake } else { Origin::Hull }, 0xb9b2a6, STEEL); self.next += 1; self.pending.push((p.began + piece.time as f64, f)); }
        }
    }
}
/// Evenly spread directions.
fn sphere(i: u32, n: u32, seed: u32) -> V3 {
    let y = 1. - 2. * (i as f32 + 0.5) / n as f32;
    let a = i as f32 * 2.3999631 + seed as f32;
    let r = (1. - y * y).sqrt();
    v3(r * a.cos(), y, r * a.sin())
}

impl Ordnance {
    /// Everything that isn't a drawing or a forecast.
    pub fn archive(w: &mut World, ar: &mut Archive) -> Res {
        // Plates still ringing are stored as they will come to rest. The game
        // in progress carries on from where it was.
        let live = (!ar.reading && w.ordnance.plates.iter().any(|p| p.shell.awake)).then(|| w.ordnance.fork());
        if live.is_some() { w.ordnance.settle(); }
        let done = Self::write(w, ar);
        if let Some(o) = live { let forecast = w.ordnance.forecast.take(); w.ordnance = Ordnance { forecast, ..o }; }
        done
    }
    fn fork(&self) -> Ordnance {
        Ordnance { clock: self.clock, next: self.next, swarm: self.swarm.clone(), munitions: self.munitions.clone(), pending: self.pending.clone(), wounds: self.wounds.clone(),
            plates: self.plates.iter().map(|p| Plate { shell: p.shell.clone(), began: p.began, color: p.color, skin: Mesh::default(), drawn: None }).collect(),
            flashes: self.flashes.clone(), audit: self.audit, last_burst: self.last_burst, pace: self.pace, forecast: None }
    }
    fn write(w: &mut World, ar: &mut Archive) -> Res {
        let mut room = w.room.is_some();
        fields!(ar; room);
        if room {
            let mut r = w.room.unwrap_or(Room::new(V3::ZERO, V3::splat(1.)));
            fields!(ar; r.deck, r.size, r.gas.volume, r.gas.joules);
            for kg in &mut r.gas.kg { fields!(ar; *kg); }
            check(length(r.deck) < 1000. && r.size.gt(V3::splat(0.2)).all() && length(r.size) < 100. && r.gas.volume > 0. && r.gas.joules >= 0. && r.gas.kg.iter().all(|kg| (0. ..1e6).contains(kg)))?;
            r.settle();
            w.room = Some(r);
        }
        crate::breach::archive(w, ar)?;
        let o = &mut w.ordnance;
        fields!(ar; o.clock, o.next, o.pace);
        check(o.clock >= 0. && o.next > 0 && o.pace > 0. && o.pace <= 1.)?;
        let a = &mut o.audit;
        // Joules soon pass what an ordinary field of a save may hold.
        for x in [&mut o.last_burst, &mut a.released, &mut a.plates, &mut a.casings, &mut a.people, &mut a.scenery, &mut a.loose, &mut a.burnt, &mut a.cleared] {
            let mut bits = x.to_bits();
            fields!(ar; bits);
            *x = f64::from_bits(bits);
            check(!x.is_nan())?;
        }
        let mut n = o.plates.len() as u32;
        fields!(ar; n);
        check(n <= 256)?;
        for k in 0..n as usize {
            // Only flat plates outlive a tick. Casings burst within one.
            let (mut origin, mut u, mut v, mut plan, mut seed, mut color, mut began, mut data) = (V3::ZERO, X, Y, (V2::ZERO, 0f32, 0f32), 0u32, 0u32, 0f64, vec![]);
            if !ar.reading {
                let p = &o.plates[k];
                let Chart::Plane { origin: a, u: b, v: c } = p.shell.chart else { fail!("Only flat plates can be saved") };
                (origin, u, v) = (a, b, c);
                plan = (p.shell.plan.size, p.shell.plan.thickness, p.shell.plan.pitch);
                (seed, color, began, data) = (p.shell.seed, p.color, p.began, p.shell.pack());
            }
            fields!(ar; origin, u, v, plan.0, plan.1, plan.2, seed, color, began);
            check(length(origin) < 1000. && (length(u) - 1.).abs() < 1e-3 && (length(v) - 1.).abs() < 1e-3 && dot(u, v).abs() < 1e-3)?;
            check(plan.0.x > 0. && plan.0.y > 0. && plan.1 > 1e-4 && plan.1 < 1. && plan.2 > 1e-3 && plan.0.x * plan.0.y / (plan.2 * plan.2) < 1.0e5)?;
            ar.list(&mut data, 64 << 20, |ar, b| ar.value(b))?;
            if ar.reading {
                let fresh = Shell::new(ShellMaterial::STEEL, Chart::Plane { origin, u, v }, plan.0, plan.1, plan.2, seed, false, true);
                let Some(shell) = Shell::unpack(fresh, &data) else { fail!("Damaged plate") };
                let mut plate = Plate::new(shell, color);
                plate.began = began;
                o.plates.push(plate);
            }
        }
        let mut wait: Vec<Late> = if ar.reading { vec![] } else { o.pending.iter().map(|p| Late(p.0, Saved(p.1.clone()))).collect() };
        ar.list(&mut wait, 100000, |ar, p| { fields!(ar; p.0); check(p.0 >= 0.)?; p.1.archive(ar) })?;
        if ar.reading { o.pending = wait.into_iter().map(|p| (p.0, p.1.0)).collect(); }
        ar.list(&mut o.munitions, 256, |ar, m| {
            let mut rocket = m.kind == Kind::Rocket;
            let mut fuse = if m.fuse.is_finite() { m.fuse } else { -1. };
            fields!(ar; rocket, m.charge, m.radius, m.length, m.wall, m.balls, m.pose, m.v, m.w, fuse, m.standoff, m.seed, m.id);
            m.kind = if rocket { Kind::Rocket } else { Kind::Grenade };
            m.fuse = if fuse < 0. { f32::INFINITY } else { fuse };
            check(m.charge > 0. && m.charge < 1000. && m.radius > 0. && m.length > 0. && m.wall > 0. && m.balls <= 10000 && length(m.v) < 1.0e4 && (rocket || fuse >= 0.))
        })?;
        let mut all: Vec<Saved> = if ar.reading { vec![] } else { o.swarm.all.iter().cloned().map(Saved).collect() };
        ar.list(&mut all, 100000, |ar, f| f.archive(ar))?;
        if ar.reading { o.swarm.all = all.into_iter().map(|f| f.0).collect(); }
        ar.list(&mut o.wounds, 1000000, |ar, x| {
            let mut cause = x.cause as u8;
            fields!(ar; x.patient, x.part, x.tissue, x.joules, cause, x.fragment, x.speed, x.source);
            let Some(origin) = cause_of(cause) else { return check(false) };
            x.cause = origin;
            check((x.part as usize) < anatomy::PARTS && (x.tissue as usize) < anatomy::TISSUES && x.joules >= 0.)
        })
    }
}
fn cause_of(i: u8) -> Option<Origin> { use Origin::*; [Blast, Hull, Flake, Casing, Preformed, Chip].get(i as usize).copied() }
impl Default for Wound { fn default() -> Wound { Wound { patient: 0, part: 0, tissue: 0, joules: 0., cause: Origin::Blast, fragment: 0, speed: 0., source: V3::ZERO } } }
impl Default for Munition { fn default() -> Munition { Munition::grenade(0.1, V3::ZERO, V3::ZERO, 1., 0, 0) } }
struct Saved(Fragment);
#[derive(Default)]
struct Late(f64, Saved);
impl Default for Saved { fn default() -> Saved { Saved(Fragment::new(0, Origin::Chip, 1., Mesh::default(), vec![], Frame::default(), V3::ZERO, V3::ZERO)) } }
impl Saved {
    fn archive(&mut self, ar: &mut Archive) -> Res {
        let f = &mut self.0;
        let (mut cause, mut state) = (f.origin as u8, match f.state { State::Flying => 0u8, State::Settled => 1, State::Lodged { .. } => 2 });
        fields!(ar; f.id, cause, f.source, f.mass, f.radius, f.presented, f.edge, f.v, f.w, f.age, f.contacts, state);
        for p in [&mut f.pose.origin, &mut f.pose.x, &mut f.pose.y, &mut f.pose.z] { fields!(ar; *p); }
        let Some(origin) = cause_of(cause) else { return check(false) };
        f.origin = origin;
        check(f.mass > 0. && f.radius >= 0. && f.presented > 0. && f.edge > 0. && length(f.v) < 2.0e4 && length(f.pose.origin) < 1.0e7)?;
        if state == 2 {
            let (mut owner, mut part, mut at) = match f.state { State::Lodged { owner, part, at } => (owner, part, at), _ => (0, 0, Frame::default()) };
            fields!(ar; owner, part, at);
            check((part as usize) < anatomy::PARTS)?;
            f.state = State::Lodged { owner, part, at };
        } else { f.state = match state { 0 => State::Flying, 1 => State::Settled, _ => return check(false) }; }
        ar.list(&mut f.shape.v, 200000, |ar, v| { fields!(ar; v.x, v.y, v.z, v.albedo, v.normal, v.attrs); Ok(()) })?;
        let limit = f.shape.v.len() as u32;
        ar.list(&mut f.grains, 24000, |ar, g| { fields!(ar; g.end, g.mass, g.centre); check(g.end <= limit && g.mass > 0.) })?;
        check(f.shape.v.len() % 3 == 0 && f.grains.windows(2).all(|g| g[0].end <= g[1].end))
    }
}
