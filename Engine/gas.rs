//! Gas in a space: what it is made of, how hot and how dense it is, how it
//! streams through an opening and what it gives to the walls.
//!
//! The energy of a gas includes the heat its fuel would give off. Burning only
//! turns one mixture into another, so it cannot make or lose energy.
use crate::medium::Medium;

pub const R: f64 = 8.314462618;
/// Room temperature, at which heating values are measured.
pub const ROOM: f64 = 298.15;

pub const KINDS: usize = 6;
pub const OXYGEN: usize = 0;
/// Nitrogen, with the argon of the air.
pub const NITROGEN: usize = 1;
/// Vapour of petrol, as octane.
pub const FUEL: usize = 2;
pub const CARBONIC: usize = 3;
pub const STEAM: usize = 4;
/// Carbon monoxide, which hot coal makes and which still burns.
pub const MONOXIDE: usize = 5;
/// Kilograms of each kind.
pub type Mix = [f64; KINDS];

/// Molecules store heat by moving, by turning and, once hot, by vibrating.
struct Kind { molar: f64, free: f64, modes: [(f64, f64); 3], bound: f64 }
const KIND: [Kind; KINDS] = [
    Kind { molar: 0.031998, free: 2.5, modes: [(1., 2273.), (0., 1.), (0., 1.)], bound: 0. },
    Kind { molar: 0.028150, free: 2.5, modes: [(1., 3393.), (0., 1.), (0., 1.)], bound: 0. },
    Kind { molar: 0.114232, free: 3.0, modes: [(28.5, 700.), (34.5, 2500.), (0., 1.)], bound: 44.669e6 },
    Kind { molar: 0.044010, free: 2.5, modes: [(2., 960.), (1., 1992.), (1., 3380.)], bound: 0. },
    Kind { molar: 0.018015, free: 3.0, modes: [(1., 2295.), (2., 5330.), (0., 1.)], bound: 0. },
    Kind { molar: 0.028011, free: 2.5, modes: [(1., 3122.), (0., 1.), (0., 1.)], bound: 9.97186e6 },
];
/// Kilograms of oxygen for one of fuel, and what comes of them.
/// C8H18 + 12.5 O2 = 8 CO2 + 9 H2O.
pub const OXYGEN_PER_FUEL: f64 = 12.5 * 0.031998 / 0.114232;
pub const CARBONIC_PER_FUEL: f64 = 8. * 0.044010 / 0.114232;
pub const STEAM_PER_FUEL: f64 = 1. + OXYGEN_PER_FUEL - CARBONIC_PER_FUEL;
/// Heat to turn a kilogram of petrol into vapour.
pub const VAPOUR: f64 = 3.5e5;
/// Share of oxygen in the mass of dry air.
pub const AIR: Mix = [0.2314, 0.7686, 0., 0., 0., 0.];

impl Kind {
    /// Energy of a kilogram and its slope with temperature.
    #[inline] fn energy(&self, t: f64) -> (f64, f64) {
        let (mut u, mut c) = (self.free * t, self.free);
        for &(count, own) in &self.modes {
            if count == 0. { continue; }
            let x = own / t;
            // Frozen out.
            if x > 40. { continue; }
            let e = x.exp();
            u += count * own / (e - 1.);
            c += count * x * x * e / ((e - 1.) * (e - 1.));
        }
        (u * R / self.molar + self.bound, c * R / self.molar)
    }
}
#[inline] pub fn total(m: &Mix) -> f64 { m.iter().sum() }
/// Kilograms in a mole.
#[inline] pub fn molar(kind: usize) -> f64 { KIND[kind].molar }
/// Energy that a mixture carries as it streams, with the work of pushing it
/// along, and its slope with temperature.
pub fn carried(m: &Mix, t: f64) -> (f64, f64) { let ((u, c), r) = (energy(m, t), amount(m)); (u + r * t, c + r) }
/// Pressure times volume over temperature.
#[inline] pub fn amount(m: &Mix) -> f64 { m.iter().zip(&KIND).map(|(m, k)| m * R / k.molar).sum() }
/// Energy of a mixture at a temperature, and its slope.
pub fn energy(m: &Mix, t: f64) -> (f64, f64) {
    m.iter().zip(&KIND).filter(|(m, _)| **m > 0.).fold((0., 0.), |(u, c), (m, k)| { let (e, s) = k.energy(t); (u + m * e, c + m * s) })
}
/// Heat that the fuel of a mixture gives off when it burns and cools again.
pub fn heating(kg: f64) -> f64 {
    let after = [0., 0., 0., CARBONIC_PER_FUEL, STEAM_PER_FUEL, 0.];
    kg * (energy(&[OXYGEN_PER_FUEL, 0., 1., 0., 0., 0.], ROOM).0 - energy(&after, ROOM).0)
}
/// Fuel against what the oxygen can burn. One is an exact match.
pub fn richness(m: &Mix) -> f64 { if m[OXYGEN] <= 0. { f64::INFINITY } else { m[FUEL] * OXYGEN_PER_FUEL / m[OXYGEN] } }
/// Share of the gas that has burned already.
pub fn spent(m: &Mix) -> f64 {
    let all = total(m);
    if all <= 0. { 0. } else { ((m[CARBONIC] + m[STEAM]) * (1. + OXYGEN_PER_FUEL / AIR[OXYGEN]) / (1. + OXYGEN_PER_FUEL) / all).min(1.) }
}

/// Gas at one moment, as an opening sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    pub pressure: f64, pub temperature: f64, pub density: f64,
    /// Ratio of the heat capacities.
    pub gamma: f64,
    /// Energy that a kilogram carries through an opening.
    pub carried: f64,
    /// What a kilogram is made of.
    pub mix: Mix,
}
impl State {
    /// Open air, or whatever else surrounds a machine.
    pub fn of(medium: Medium, temperature: f64) -> State {
        let share = if medium.pressure > 0. { medium.pressure as f64 } else { 0. };
        let r = amount(&AIR);
        let (u, c) = energy(&AIR, temperature);
        State { pressure: share, temperature, density: share / (r * temperature), gamma: 1. + r / c, carried: u + r * temperature, mix: AIR }
    }
}

/// Nothing here gets colder than this. The heat capacities end there.
pub const COLDEST: f64 = 20.;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Space { pub kg: Mix, pub joules: f64, pub volume: f64 }
/// Mass and energy that went through an opening. Positive leaves the first side.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stream { pub kg: f64, pub joules: f64 }
impl std::ops::AddAssign for Stream { fn add_assign(&mut self, o: Stream) { self.kg += o.kg; self.joules += o.joules; } }

impl Space {
    pub fn filled(volume: f64, with: &State) -> Space {
        let kg = with.density * volume;
        Space { kg: with.mix.map(|m| m * kg), joules: (with.carried * kg) - with.pressure * volume, volume }
    }
    pub fn temperature(&self) -> f64 { self.temperature_near(900.) }
    /// Find the temperature that holds this much energy, from a first guess.
    pub fn temperature_near(&self, guess: f64) -> f64 {
        if total(&self.kg) <= 0. { return 0.; }
        let mut t = guess.clamp(60., 6000.);
        for _ in 0..24 {
            let (u, c) = energy(&self.kg, t);
            let step = (self.joules - u) / c;
            // Heat capacity grows with temperature, so this closes in quickly.
            t = (t + step).clamp(COLDEST, 12000.);
            if step.abs() < 1e-7 * t { break; }
        }
        t
    }
    pub fn pressure(&self) -> f64 { amount(&self.kg) * self.temperature() / self.volume }
    pub fn state(&self) -> State { self.state_near(900.) }
    pub fn state_near(&self, guess: f64) -> State {
        let kg = total(&self.kg);
        if kg <= 0. { return State { gamma: 1.4, ..State::default() }; }
        let (t, r) = (self.temperature_near(guess), amount(&self.kg));
        let c = energy(&self.kg, t).1;
        State { pressure: r * t / self.volume, temperature: t, density: kg / self.volume, gamma: 1. + r / c, carried: (self.joules + r * t) / kg, mix: self.kg.map(|m| m / kg) }
    }
    /// Change the size of the space. Returns the work that the gas does.
    pub fn stretch(&mut self, volume: f64) -> f64 {
        let s = self.state();
        // Follow the adiabat, so that a long step does the same work as many short ones.
        let g = s.gamma - 1.;
        let work = if g < 1e-9 || self.volume <= 0. { 0. } else { s.pressure * self.volume / g * (1. - (self.volume / volume).powf(g)) };
        let work = if s.temperature < 2. * COLDEST { work.min(self.joules - energy(&self.kg, COLDEST).0) } else { work };
        self.volume = volume;
        self.joules -= work;
        work
    }
    pub fn add(&mut self, mix: &Mix, kg: f64, joules: f64) {
        for (a, b) in self.kg.iter_mut().zip(mix) { *a += b * kg; }
        self.joules += joules;
    }
    /// Returns the energy that this much gas carries out.
    fn take(&mut self, s: &State, kg: f64) -> f64 {
        for (a, b) in self.kg.iter_mut().zip(&s.mix) { *a = (*a - b * kg).max(0.); }
        // What stays pushes the rest out, until it has no more warmth to give.
        let joules = if s.temperature < 2. * COLDEST { (kg * s.carried).min(self.joules - energy(&self.kg, COLDEST).0) } else { kg * s.carried };
        self.joules -= joules;
        joules
    }
    /// Let a wall that takes `watts` for each kelvin of difference warm or
    /// cool the gas. Thin gas soon reaches the temperature of the wall and
    /// takes no more. Returns the joules that the wall got.
    pub fn soak(&mut self, guess: f64, wall: f64, watts: f64, dt: f64) -> f64 {
        if total(&self.kg) <= 0. || watts <= 0. { return 0.; }
        let t = self.temperature_near(guess);
        // Less heat goes over as the two come closer.
        let after = wall + (t - wall) * (-watts * dt / energy(&self.kg, t).1).exp();
        let heat = energy(&self.kg, t).0 - energy(&self.kg, after).0;
        self.joules -= heat;
        heat
    }
    /// Burn some of the fuel. Returns what really burned.
    pub fn burn(&mut self, fuel: f64) -> f64 {
        let fuel = fuel.min(self.kg[FUEL]).min(self.kg[OXYGEN] / OXYGEN_PER_FUEL).max(0.);
        self.kg[FUEL] -= fuel;
        self.kg[OXYGEN] = (self.kg[OXYGEN] - fuel * OXYGEN_PER_FUEL).max(0.);
        self.kg[CARBONIC] += fuel * CARBONIC_PER_FUEL;
        self.kg[STEAM] += fuel * STEAM_PER_FUEL;
        fuel
    }
}

/// Kilograms a second and square metre that a pressure drives through a hole.
/// Beyond a certain drop the stream reaches the speed of sound and stays there.
pub fn rush(from: &State, to: f64) -> f64 {
    if from.pressure <= to || from.density <= 0. { return 0.; }
    let g = from.gamma;
    let choked = (2. / (g + 1.)).powf(g / (g - 1.));
    let x = (to / from.pressure).max(choked);
    (2. * g / (g - 1.) * from.pressure * from.density * (x.powf(2. / g) - x.powf((g + 1.) / g)).max(0.)).sqrt()
}
/// How fast that stream moves in the hole itself.
pub fn speed(from: &State, to: f64) -> f64 {
    if from.pressure <= to || from.density <= 0. { return 0.; }
    let g = from.gamma;
    let x = (to / from.pressure).max((2. / (g + 1.)).powf(g / (g - 1.)));
    (2. * g / (g - 1.) * from.pressure / from.density * (1. - x.powf((g - 1.) / g))).max(0.).sqrt()
}
/// Mass that would level the pressures of two spaces. A stream never carries
/// more in one step, so it settles and doesn't rock back and forth.
fn level(a: &State, va: f64, b: &State, vb: f64) -> f64 {
    let give = |s: &State, v: f64| if v.is_finite() { s.gamma * (s.carried_heat()) / v } else { 0. };
    let yielding = give(a, va) + if vb.is_finite() { a.gamma * a.carried_heat() / vb } else { 0. };
    if yielding <= 0. { f64::INFINITY } else { (a.pressure - b.pressure) / yielding }
}
impl State {
    /// Pressure times volume of a kilogram.
    fn carried_heat(&self) -> f64 { if self.density > 0. { self.pressure / self.density } else { 0. } }
}
/// The largest share of its gas that a space gives in one go. What stays
/// behind cools as it spreads, so a rush is worked out in sips.
const SIP: f64 = 0.04;
/// Run an exchange that wants to move this much of what is there, in as many
/// steps as it takes.
fn sips(share: f64, dt: f64, mut sip: impl FnMut(f64) -> Stream) -> Stream {
    let n = (share / SIP).ceil().clamp(1., 100.);
    let mut all = Stream::default();
    for _ in 0..n as usize { all += sip(dt / n); }
    all
}
/// Let gas pass between two spaces through an opening of an effective area.
pub fn flow(a: &mut Space, b: &mut Space, area: f64, dt: f64) -> Stream {
    if area <= 0. { return Stream::default(); }
    let share = |x: &State, y: &State, v: f64| if x.density > 0. { rush(x, y.pressure) * area * dt / (x.density * v) } else { 0. };
    let (x, y) = (a.state(), b.state());
    sips(share(&x, &y, a.volume).max(share(&y, &x, b.volume)), dt, |dt| {
        let (x, y) = (a.state(), b.state());
        if x.pressure == y.pressure { return Stream::default(); }
        if x.pressure > y.pressure { pass(a, &x, b, &y, area, dt) } else { let s = pass(b, &y, a, &x, area, dt); Stream { kg: -s.kg, joules: -s.joules } }
    })
}
fn pass(a: &mut Space, x: &State, b: &mut Space, y: &State, area: f64, dt: f64) -> Stream {
    let kg = (rush(x, y.pressure) * area * dt).min(level(x, a.volume, y, b.volume)).min(SIP * total(&a.kg));
    let joules = a.take(x, kg);
    b.add(&x.mix, kg, joules);
    Stream { kg, joules }
}
/// The same between a space and its surroundings, which don't change.
pub fn vent(a: &mut Space, outside: &State, area: f64, dt: f64) -> Stream {
    if area <= 0. { return Stream::default(); }
    let x = a.state();
    let share = if x.density > 0. { rush(&x, outside.pressure) * area * dt / (x.density * a.volume) } else { 0. };
    sips(share, dt, |dt| breath(a, outside, area, dt))
}
fn breath(a: &mut Space, outside: &State, area: f64, dt: f64) -> Stream {
    let x = a.state();
    if x.pressure == outside.pressure { return Stream::default(); }
    if x.pressure > outside.pressure {
        let kg = (rush(&x, outside.pressure) * area * dt).min(level(&x, a.volume, outside, f64::INFINITY)).min(SIP * total(&a.kg));
        return Stream { kg, joules: a.take(&x, kg) };
    }
    let kg = (rush(outside, x.pressure) * area * dt).min(level(outside, f64::INFINITY, &State { pressure: x.pressure, ..*outside }, a.volume));
    a.add(&outside.mix, kg, kg * outside.carried);
    Stream { kg: -kg, joules: -kg * outside.carried }
}

/// Watts from a gas to each square metre of wall and kelvin of difference, by
/// Hohenberg's rule for a closed space whose gas is stirred at `stir` metres a
/// second.
pub fn wall_heat(s: &State, volume: f64, stir: f64) -> f64 {
    if s.pressure <= 0. { return 0.; }
    130. * volume.powf(-0.06) * (s.pressure / 1e5).powf(0.8) * s.temperature.powf(-0.4) * (stir + 1.4).powf(0.8)
}
/// Watts that air takes from a surface it brushes past at `wind` metres a
/// second, for each square metre and kelvin of difference.
pub fn brush(air: &State, wind: f64) -> f64 { (6. + 4. * wind) * (air.density / 1.2).min(1.).powf(0.6) }
/// Watts by which a surface outshines what it sees, for each square metre.
pub fn rays(wall: f64, sees: f64) -> f64 { 0.85 * 5.670e-8 * (wall.powi(4) - sees.powi(4)) }
/// Watts from a hot surface to open air for each square metre, by a draught
/// of `wind` metres a second and by radiation.
pub fn cooling(wall: f64, outside: &State, wind: f64) -> f64 {
    (wall - outside.temperature) * brush(outside, wind) + rays(wall, outside.temperature)
}
