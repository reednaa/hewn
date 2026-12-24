//! Charcoal that glows in a shaft, the gas that it makes and what this gas does
//! to ore.
//!
//! Air burns the coal to carbon dioxide where it enters. Hot coal above turns
//! that gas into monoxide, which costs heat, and monoxide takes the oxygen out
//! of iron ore. The energy of the gas and of the solids includes what they
//! would give off, so a fire only moves energy and cannot make or lose any.
//!
//! The gas stays for less than a tenth of a second. A step sees it pass.
use crate::gas::*;

/// Share of charcoal that is carbon. The rest is moisture, tar and ash.
pub const CARBON: f64 = 0.85;
/// A kilogram of charcoal lumps fills this much space, in cubic metres.
pub const LOOSE: f64 = 1. / 230.;
/// Kilograms in a mole of carbon, and of hematite, Fe2O3.
const COAL: f64 = 0.012012;
const HEMATITE: f64 = 0.159687;
/// Share of iron in hematite. The rest is oxygen.
pub const METAL: f64 = 0.111690 / HEMATITE;
/// Joules that warm a glowing kilogram by a degree. All of them take more than
/// at room temperature.
const HEATS: Heats = Heats { coal: 1600., ore: 900., iron: 650. };
struct Heats { coal: f64, ore: f64, iron: f64 }
/// Stefan and Boltzmann's constant of radiation.
pub const RADIANT: f64 = 5.670e-8;

/// The bed is one body here, although its foot is hotter and its top colder.
/// What follows was fitted to a model of 22 layers with streaming gas, for a
/// shaft of about a hand's height and width: how much hotter than the mean the
/// foot is, and how hot the top is that one sees.
const FOOT: f64 = 1.25;
const TOP: f64 = 0.38;
/// Share of its extra heat with which the gas leaves, for a stream in kilograms
/// a second and square metre. A strong blast has less time to warm the top.
fn leaves(stream: f64) -> f64 { let x = stream * stream; 0.54 + 0.28 * x / (x + 0.13 * 0.13) }
/// How far the gas gets with its reactions on its way at the best, in transfer
/// units, from the same model.
const TRANSFER: f64 = 1.7;
/// Ore goes down with the coal once the bed glows brightly, and a shaft
/// carries about its own weight of coal in ore.
pub const TAKES: f64 = 1000.;
const BURDEN: f64 = 1.;
/// Charcoal keeps glowing above this temperature.
const GLOWS: f64 = 620.;
/// An empty shaft still has its warm ground, in joules a degree.
pub const GROUND: f64 = 400.;
/// Seconds in which a heap of hot lumps beside the shaft loses most of its heat.
const HEAP: f64 = 300.;

/// A round shaft of clay with a pipe for air near its foot, in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shaft {
    /// Inner radius at the foot and at the mouth.
    pub foot: f64, pub mouth: f64,
    pub height: f64,
    /// Thickness of the clay, its density, heat capacity and conduction.
    pub wall: f64, pub density: f64, pub capacity: f64, pub conduction: f64,
    /// Radius of the air pipe.
    pub pipe: f64,
    /// Size of the lumps of coal, and of the grains of ore.
    pub lump: f64, pub grain: f64,
}
/// What is around it: the air, its wind in metres a second, gravity, and the
/// kelvin of what it shines on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place { pub air: State, pub wind: f64, pub pull: f64, pub sees: f64 }

use std::f64::consts::PI;
impl Shaft {
    pub fn volume(&self) -> f64 { PI / 3. * self.height * (self.foot * self.foot + self.foot * self.mouth + self.mouth * self.mouth) }
    /// Kilograms of coal that fill it.
    pub fn holds(&self) -> f64 { self.volume() / LOOSE }
    fn middle(&self) -> f64 { 0.5 * (self.foot + self.mouth) }
    /// Kilograms of clay.
    pub fn clay(&self) -> f64 { 2. * PI * (self.middle() + 0.5 * self.wall) * self.wall * self.height * self.density }
    /// Air that rises through the glowing bed by itself, in kilograms a second.
    /// Hot gas is light, and the lumps and the pipe hold it back.
    pub fn draught(&self, bed: f64, place: &Place) -> f64 {
        let (cold, dense) = (place.air.temperature, place.air.density);
        if bed <= cold || dense <= 0. { return 0.; }
        let hot = bed / cold;
        let lift = dense * place.pull * self.height * (1. - 1. / hot);
        // Ergun's rule for a stream through a bed of lumps.
        let (gaps, area) = (0.45f64, PI * self.middle().powi(2));
        let thick = 1.8e-5 * hot.powf(0.7);
        let slow = 150. * thick * (1. - gaps).powi(2) / (gaps.powi(3) * self.lump * self.lump) * self.height * hot / area;
        let fast = 1.75 * dense / hot * (1. - gaps) / (gaps.powi(3) * self.lump) * self.height * (hot / area).powi(2);
        let pipe = 0.5 * dense / (0.6 * PI * self.pipe * self.pipe).powi(2);
        let c = fast + pipe;
        dense * ((slow * slow + 4. * c * lift).sqrt() - slow) / (2. * c)
    }
}

/// What burns and what is smelted, in kilograms and kelvin.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bed {
    pub kelvin: f64,
    /// Temperature of the clay.
    pub wall: f64,
    pub coal: f64,
    /// Coal, ore and rock that wait beside the shaft until there is room for
    /// them, and the joules by which they are warmer than a room.
    pub waiting: [f64; 3], pub spare: f64,
    /// Ore in the shaft that still has its oxygen, and the rock that came with it.
    pub ore: f64, pub rock: f64,
    /// Ore that has become iron.
    pub freed: f64,
    pub lit: bool,
}
/// What went in and out during a step, in kilograms and joules.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Breath {
    /// Air that came in and coal that is gone.
    pub air: f64, pub coal: f64,
    /// Oxygen that left the ore.
    pub oxygen: f64,
    /// Gas that left through the mouth, how hot it is, and the energy it carries.
    pub gas: Mix, pub kelvin: f64, pub carried: f64,
    /// Energy that came with the air and with cold ore.
    pub brought: f64,
    /// Heat through the clay and from the heap to the outside, how much of it
    /// shines away instead of warming the air, and radiation from the mouth.
    pub skin: f64, pub shine: f64, pub mouth: f64,
}
impl std::ops::AddAssign for Breath {
    fn add_assign(&mut self, o: Breath) {
        self.air += o.air; self.coal += o.coal; self.oxygen += o.oxygen; self.carried += o.carried;
        self.brought += o.brought; self.skin += o.skin; self.shine += o.shine; self.mouth += o.mouth;
        for (a, b) in self.gas.iter_mut().zip(o.gas) { *a += b; }
        self.kelvin = o.kelvin;
    }
}

fn one(kind: usize) -> f64 { let mut m = [0.; KINDS]; m[kind] = 1.; carried(&m, ROOM).0 * molar(kind) }
/// Energy of a kilogram of carbon and of iron at room temperature, against
/// carbon dioxide and hematite. From their heats of burning, 393.5 kJ for a
/// mole of carbon and 824.2 kJ for two of iron.
fn stored() -> (f64, f64) {
    let (oxygen, carbonic) = (one(OXYGEN), one(CARBONIC));
    ((393_510. + carbonic - oxygen) / COAL, (824_200. - 1.5 * oxygen) / (METAL * HEMATITE))
}
/// Share of the carbon dioxide that hot coal turns into monoxide on the way,
/// for `inert` and `oxygen` in moles a second.
fn turned(coal: f64, foot: f64, inert: f64, oxygen: f64) -> f64 {
    let stream = inert + 1.5 * oxygen;
    if stream <= 0. || coal <= 0. { return 0.; }
    let speed = CARBON * coal / COAL * 1.8e5 * (-23_262. / foot).exp() / stream;
    if speed <= 0. { return 0.; }
    1. - (-1. / (1. / TRANSFER + 1. / speed)).exp()
}
/// How fast ore gives its oxygen to the gas, as a share a second. `monoxide`
/// and `carbonic` are shares of the gas. Small grains are done much sooner.
pub fn reduction(grain: f64, kelvin: f64, monoxide: f64, carbonic: f64) -> f64 {
    let balance = (2289. / kelvin - 2.706).exp();
    8.4e-4 * (0.011 / grain).powf(1.5) * (-7818. * (1. / kelvin - 1. / 1223.)).exp() * (monoxide - carbonic / balance).max(0.)
}

impl Bed {
    pub fn cold(kelvin: f64) -> Bed { Bed { kelvin, wall: kelvin, ..Bed::default() } }
    pub fn iron(&self) -> f64 { METAL * self.freed }
    /// The hottest place, in front of the air pipe.
    pub fn foot(&self, outside: f64) -> f64 { outside + FOOT * (self.kelvin - outside) }
    /// Joules that warm all of it by a degree.
    pub fn capacity(&self) -> f64 { GROUND + HEATS.coal * self.coal + HEATS.ore * (self.ore + self.rock) + HEATS.iron * self.iron() }
    /// Warmth and what the coal and the iron would still give off, without
    /// what waits.
    pub fn energy(&self, shaft: &Shaft) -> f64 {
        let (coal, iron) = stored();
        self.capacity() * (self.kelvin - ROOM) + coal * CARBON * self.coal + iron * self.iron()
            + shaft.clay() * shaft.capacity * (self.wall - ROOM)
    }
    /// Joules that warm everything that waits by a degree.
    pub fn heap(&self) -> f64 { HEATS.coal * self.waiting[0] + HEATS.ore * (self.waiting[1] + self.waiting[2]) }
    /// Lay kilograms of coal, ore and rock beside the shaft, as hot as they are.
    pub fn lay(&mut self, kg: [f64; 3], kelvin: f64) {
        for (w, kg) in self.waiting.iter_mut().zip(kg) { *w += kg; }
        self.spare += (HEATS.coal * kg[0] + HEATS.ore * (kg[1] + kg[2])) * (kelvin - ROOM);
    }
    /// Take back the ore and rock that waits, as hot as the heap is.
    pub fn lift(&mut self) -> f64 {
        let kelvin = self.heaped();
        self.spare -= self.along(0., self.waiting[1] + self.waiting[2]);
        (self.waiting[1], self.waiting[2]) = (0., 0.);
        kelvin
    }
    /// How hot the heap is.
    pub fn heaped(&self) -> f64 { let all = self.heap(); if all > 0. { ROOM + self.spare / all } else { ROOM } }
    /// How hot the heap and the bed without its ground are once they mix.
    pub fn mixed(&self) -> f64 {
        let own = self.capacity() - GROUND;
        let all = own + self.heap();
        if all > 0. { ROOM + (own * (self.kelvin - ROOM) + self.spare) / all } else { ROOM }
    }
    /// Spare heat that goes along with some of the coal and some of the ore and
    /// rock that waits.
    fn along(&self, coal: f64, solid: f64) -> f64 {
        let all = self.heap();
        if all > 0. { self.spare * ((HEATS.coal * coal + HEATS.ore * solid) / all).min(1.) } else { 0. }
    }
    /// Coal in the shaft and beside it.
    pub fn fuel(&self) -> f64 { self.waiting[0] + self.coal }
    /// Share of all its ore that has become iron.
    pub fn share(&self) -> f64 { let all = self.waiting[1] + self.ore + self.freed; if all > 0. { self.freed / all } else { 0. } }
    /// Let something that lies in the embers take heat from them. Returns how
    /// hot it is afterwards.
    pub fn warm(&mut self, kelvin: f64, capacity: f64, area: f64, dt: f64) -> f64 {
        let own = self.capacity();
        // Lumps touch it here and there, and glow at it from everywhere.
        let watts = (150. + 4. * 0.8 * RADIANT * (0.5 * (self.kelvin + kelvin)).powi(3)) * area;
        let both = own * capacity / (own + capacity);
        let heat = (self.kelvin - kelvin) * both * (1. - (-watts * dt / both).exp());
        self.kelvin -= heat / own;
        kelvin + heat / capacity
    }

    /// Let the fire burn for a moment, with `blast` cubic metres of air a second
    /// from a bellows, or with the draught of the shaft if there is none.
    pub fn breathe(&mut self, shaft: &Shaft, place: &Place, blast: f64, dt: f64) -> Breath {
        let (outside, air) = (place.air.temperature, &place.air);
        let mut out = Breath::default();
        let (mut held, chemical) = (self.energy(shaft), stored().0 * CARBON);
        // What waits becomes as warm as the air, and takes from it if it was colder.
        let shed = (self.spare - self.heap() * (outside - ROOM)) * (1. - (-dt / HEAP).exp());
        self.spare -= shed;
        out.skin = shed;
        out.brought += shed;
        // Lay fresh coal on top as the rest burns down.
        let fresh = (shaft.holds() - self.coal).max(0.).min(self.waiting[0]);
        let warm = self.along(fresh, 0.);
        self.spare -= warm;
        out.brought += warm;
        self.waiting[0] -= fresh;
        self.coal += fresh;
        out.brought += fresh * chemical;
        let inside = self.coal;
        if inside <= 0. { self.lit = false; }
        let stream = if !self.lit { 0. } else if blast > 0. { blast * air.density } else { shaft.draught(self.kelvin, place) };
        let oxygen = stream * air.mix[OXYGEN] / molar(OXYGEN);
        // No air, no fire. Embers that nobody blows on go out as they cool.
        if oxygen <= 0. || (blast <= 0. && self.foot(outside) < GLOWS) { self.lit = false; }
        else {
            let inert = stream * amount(&air.mix) / R - oxygen;
            let share = turned(inside, self.foot(outside), inert, oxygen);
            // Moles in this step. What the coal can't burn passes through.
            let left = CARBON * self.coal / COAL;
            let burnt = (oxygen * dt).min(left / (1. + share));
            let mut carbon = burnt * (1. + share);
            let (mut monoxide, mut carbonic) = (2. * share * burnt, (1. - share) * burnt);
            let all = inert * dt + (oxygen * dt - burnt) + monoxide + carbonic;
            let rate = reduction(shaft.grain, self.kelvin, monoxide / all, carbonic / all);
            // Three moles of monoxide free two of iron.
            let taken = (3. * self.ore * (1. - (-rate * dt).exp()) / HEMATITE).min(0.9 * monoxide);
            // The coal around turns the gas back as before.
            let back = (share * taken).min(left - carbon).max(0.);
            carbon += back;
            monoxide += 2. * back - taken;
            carbonic += taken - back;
            let ore = taken * HEMATITE / 3.;
            self.ore -= ore;
            self.freed += ore;
            out.oxygen = (1. - METAL) * ore;
            out.coal = (carbon * COAL / CARBON).min(self.coal);
            self.coal -= out.coal;
            out.air = stream * dt;
            out.gas = air.mix.map(|m| m * out.air);
            out.gas[OXYGEN] = (out.gas[OXYGEN] - burnt * molar(OXYGEN)).max(0.);
            out.gas[MONOXIDE] += monoxide * molar(MONOXIDE);
            out.gas[CARBONIC] += carbonic * molar(CARBONIC);
            out.gas[STEAM] += (1. - CARBON) * out.coal;
            out.brought += out.air * air.carried;
        }
        // Coal sinks as it burns, and ore follows it down.
        let waits = self.waiting[1] + self.waiting[2];
        if waits > 0. && self.lit && self.kelvin > TAKES {
            let raw = self.ore * (1. + self.rock / (self.ore + self.freed).max(1e-12));
            let goes = ((BURDEN * inside - raw).max(0.) / waits).min(1.);
            let (ore, rock) = (goes * self.waiting[1], goes * self.waiting[2]);
            let warm = self.along(0., ore + rock);
            self.spare -= warm;
            out.brought += warm;
            self.waiting[1] -= ore;
            self.waiting[2] -= rock;
            self.ore += ore;
            self.rock += rock;
        }
        held += out.brought - shed;
        self.settle(shaft, place, held, dt, &mut out);
        out
    }
    /// Find the temperatures of the bed and of its wall at the end of a step,
    /// at which the heat that left makes up for the energy they lost.
    fn settle(&mut self, shaft: &Shaft, place: &Place, held: f64, dt: f64, out: &mut Breath) {
        let outside = place.air.temperature;
        let (inner, outer) = (2. * PI * shaft.middle() * shaft.height, 2. * PI * (shaft.middle() + shaft.wall) * shaft.height);
        let half = 0.5 * shaft.wall / (shaft.conduction * 2. * PI * (shaft.middle() + 0.5 * shaft.wall) * shaft.height);
        let through = 1. / (1. / ((150. + 1.6 * RADIANT * self.kelvin.powi(3)) * inner) + half);
        let clay = shaft.clay() * shaft.capacity;
        // The skin is as hot as it must be to give off what comes through.
        let shed = |wall: f64| {
            let mut skin = 0.5 * (wall + outside);
            let slope = |s: f64| outer * (brush(&place.air, place.wind) + 4. * 0.85 * RADIANT * s.powi(3));
            let lost = |s: f64| (s - outside) * brush(&place.air, place.wind) + rays(s, place.sees);
            for _ in 0..6 { skin = (skin - ((skin - wall) / half + outer * lost(skin)) / (1. / half + slope(skin))).max(1.); }
            ((wall - skin) / half, 1. / (half + 1. / slope(skin).max(1e-9)), skin)
        };
        let glow = 0.8 * RADIANT * PI * shaft.mouth * shaft.mouth;
        let mouth = |bed: f64| { let t = (outside + TOP * (bed - outside)).max(1.); (glow * (t.powi(4) - place.sees.powi(4)), 4. * TOP * glow * t.powi(3)) };
        let part = leaves(out.air / dt / (PI * shaft.middle().powi(2)));
        let leaving = |bed: f64| (outside + part * (bed - outside)).max(COLDEST);
        let (own, before) = (self.capacity(), self.wall);
        let still = { let cold = Bed { kelvin: ROOM, wall: ROOM, ..*self }; cold.energy(shaft) };
        let (mut bed, mut wall) = (self.kelvin, self.wall);
        for _ in 0..12 {
            let (gas, lost, top) = (carried(&out.gas, leaving(bed)), shed(wall), mouth(bed));
            let f = still + own * (bed - ROOM) + clay * (wall - ROOM) + gas.0 + dt * (lost.0 + top.0) - held;
            let g = clay * (wall - before) - dt * ((bed - wall) * through - lost.0);
            let (fb, fw) = (own + part * gas.1 + dt * top.1, clay + dt * lost.1);
            let (gb, gw) = (-dt * through, clay + dt * (through + lost.1));
            let det = fb * gw - fw * gb;
            let (a, b) = ((f * gw - g * fw) / det, (g * fb - f * gb) / det);
            bed = (bed - a).max(1.);
            wall = (wall - b).max(1.);
            if a.abs() + b.abs() < 1e-9 * bed { break; }
        }
        (self.kelvin, self.wall) = (bed, wall);
        out.kelvin = leaving(bed);
        out.carried = carried(&out.gas, out.kelvin).0;
        let (watts, _, skin) = shed(wall);
        out.skin += dt * watts;
        out.shine = dt * outer * rays(skin, place.sees);
        out.mouth = dt * mouth(bed).0;
    }
}
/// Burn the monoxide of a hot stream with air from around the mouth. The oxygen
/// for it can count below nothing here, as it was never part of the stream. The
/// energy stays the same, so the same joules now belong to a hotter gas.
/// Returns the joules set free.
pub fn afterburn(gas: &mut Mix) -> f64 {
    let kg = std::mem::take(&mut gas[MONOXIDE]);
    let moles = kg / molar(MONOXIDE);
    gas[CARBONIC] += moles * molar(CARBONIC);
    gas[OXYGEN] -= 0.5 * moles * molar(OXYGEN);
    flame(kg)
}
/// Monoxide catches fire by itself above this temperature.
pub const KINDLES: f64 = 880.;
/// Joules that a mass of monoxide gives off when it burns in air.
pub fn flame(kg: f64) -> f64 { kg * (one(MONOXIDE) + 0.5 * one(OXYGEN) - one(CARBONIC)) / molar(MONOXIDE) }
