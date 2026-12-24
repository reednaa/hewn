//! A flame that spreads through a mixture of gas from a spark. It lives on
//! fuel and oxygen, slows down in spent gas, and goes out when either ends.
use crate::gas::*;
use crate::math::{v3, V3};
use std::f64::consts::PI;

/// Speed at which a smooth flame eats into still gas, in metres a second.
/// Petrol, after Metghalchi, Keck and Rhodes. Zero where it cannot burn.
pub fn flame_speed(mix: &Mix, temperature: f64, pressure: f64) -> f64 {
    let rich = richness(mix);
    if !(0.55..=2.0).contains(&rich) || pressure < 2000. { return 0.; }
    let base = 0.305 - 0.549 * (rich - 1.21).powi(2);
    let (warm, dense) = (2.18 - 0.8 * (rich - 1.), -0.16 + 0.22 * (rich - 1.));
    let spent = (1. - 2.06 * spent(mix).powf(0.77)).max(0.);
    (base * (temperature / 298.).powf(warm) * (pressure / 101325.).powf(dense) * spent).max(0.)
}

/// A space that a flame can fill. Gives the volume and the surface of a ball
/// of radius `r` about `c`, as far as they lie inside.
pub trait Chamber { fn ball(&self, c: V3, r: f64) -> (f64, f64); }
/// A round chamber about the Y axis.
#[derive(Clone, Copy, Debug, Default)]
pub struct Drum { pub radius: f64, pub low: f64, pub high: f64 }
impl Chamber for Drum {
    fn ball(&self, c: V3, r: f64) -> (f64, f64) {
        const STEPS: usize = 24;
        let (cy, off) = (c.y as f64, ((c.x * c.x + c.z * c.z) as f64).sqrt());
        let (low, high) = (self.low.max(cy - r), self.high.min(cy + r));
        if high <= low || r <= 0. { return (0., 0.); }
        let (mut volume, mut arc) = (0., 0.);
        for i in 0..STEPS {
            // Finer steps at both ends, where the ball curves away.
            let ease = |k: usize| 0.5 - 0.5 * (PI * k as f64 / STEPS as f64).cos();
            let (a, b) = (low + (high - low) * ease(i), low + (high - low) * ease(i + 1));
            let y = 0.5 * (a + b) - cy;
            let (area, angle) = overlap((r * r - y * y).max(0.).sqrt(), self.radius, off);
            volume += area * (b - a);
            // A band of a ball has the same area as that band of the drum around it.
            arc += angle * (b - a);
        }
        (volume, arc * r)
    }
}
/// Area that a circle shares with a drum's circle whose middle is `off` away,
/// and the angle of its own edge that lies inside.
fn overlap(r: f64, wall: f64, off: f64) -> (f64, f64) {
    if r + off <= wall { return (PI * r * r, 2. * PI); }
    if off + wall <= r { return (PI * wall * wall, 0.); }
    if off >= r + wall { return (0., 0.); }
    let a = ((off * off + r * r - wall * wall) / (2. * off * r)).clamp(-1., 1.).acos();
    let b = ((off * off + wall * wall - r * r) / (2. * off * wall)).clamp(-1., 1.).acos();
    (r * r * (a - 0.5 * (2. * a).sin()) + wall * wall * (b - 0.5 * (2. * b).sin()), 2. * a)
}

/// One flame front, from the spark until everything it can reach has burned.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flame {
    pub lit: bool,
    pub at: V3,
    pub radius: f64,
    /// Kilograms still ahead of the front, and all that there was.
    pub fresh: f64, pub all: f64,
    /// The fresh gas when it was lit. It heats up as the burnt gas squeezes it.
    start: State,
    /// Heat given off so far, in joules.
    pub heat: f64,
}
/// The two sides of the front.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Zones { pub fresh: f64, pub burnt: f64, pub share: f64 }
impl Flame {
    /// Try to light the gas at one place. A spark needs a mixture that burns.
    pub fn spark(gas: &Space, at: V3) -> Option<Flame> {
        let s = gas.state();
        if flame_speed(&s.mix, s.temperature, s.pressure) <= 0.02 { return None; }
        let all = total(&gas.kg);
        Some(Flame { lit: true, at, radius: 0.001, fresh: all, all, start: s, heat: 0. })
    }
    /// Temperatures ahead of the front and behind it, at one pressure.
    pub fn zones(&self, gas: &Space) -> Zones {
        let s = gas.state();
        if !self.lit || self.all <= 0. { return Zones { fresh: s.temperature, burnt: s.temperature, share: 0. }; }
        let share = 1. - (self.fresh / self.all).clamp(0., 1.);
        let g = self.start.gamma;
        let fresh = (self.start.temperature * (s.pressure / self.start.pressure).powf((g - 1.) / g)).min(s.temperature);
        let burnt = if share > 1e-4 { ((s.temperature - (1. - share) * fresh) / share).min(3200.).max(s.temperature) } else { 2400. };
        Zones { fresh, burnt, share }
    }
    /// Let the front advance. `stir` is the speed of the whirls that wrinkle
    /// it. Returns the fuel that burned, in kilograms.
    pub fn advance(&mut self, gas: &mut Space, room: &impl Chamber, stir: f64, dt: f64) -> f64 {
        if !self.lit { return 0.; }
        let s = gas.state();
        // Gas that has come in or leaked away since the last step.
        let now = total(&gas.kg);
        if self.all > 0. { self.fresh *= now / self.all; }
        self.all = now;
        let z = self.zones(gas);
        let fuel = gas.kg[FUEL];
        if fuel <= 1e-12 || gas.kg[OXYGEN] <= 1e-10 || self.fresh <= 1e-9 { self.lit = false; return 0.; }
        // The mixture ahead is what was there at the spark.
        let own = flame_speed(&self.start.mix, z.fresh, s.pressure);
        if own <= 0. { self.lit = false; return 0.; }
        // Volume behind the front, and from it how far the front has come.
        let behind = (gas.volume * (1. - (1. - z.share) * z.fresh / s.temperature)).clamp(0., gas.volume);
        let (mut low, mut high) = (0., 4.);
        let mut r = self.radius.max(1e-4);
        for _ in 0..40 {
            let (v, a) = room.ball(self.at, r);
            if v < behind { low = r; } else { high = r; }
            let next = if a > 1e-12 { r + (behind - v) / a } else { f64::NAN };
            let next = if next > low && next < high { next } else { 0.5 * (low + high) };
            if (next - r).abs() < 1e-6 { r = next; break; }
            r = next;
        }
        self.radius = r.max(0.001);
        let front = room.ball(self.at, self.radius).1.max(1e-6);
        // Whirls larger than the ball carry it along and wrinkle it less.
        let wrinkle = 1. - (-self.radius / 0.012).exp();
        let density = s.pressure * total(&gas.kg) / (amount(&gas.kg) * z.fresh);
        let eaten = (density * front * (own + 1.6 * stir * wrinkle) * dt).min(self.fresh);
        // Each part of the charge burns with the oxygen it holds itself. What a
        // rich one has too much stays behind the front.
        let able = fuel.min(gas.kg[OXYGEN] / OXYGEN_PER_FUEL);
        let burned = gas.burn(able * eaten / self.fresh);
        self.fresh -= eaten;
        self.heat += heating(burned);
        burned
    }
}

/// A flame drawn or felt from outside: where its middle is and how far it reaches.
pub fn reach(f: &Flame) -> Option<(V3, f32)> { f.lit.then(|| (v3(f.at.x, f.at.y, f.at.z), f.radius as f32)) }
