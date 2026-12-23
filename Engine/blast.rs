//! A bursting charge. Its products carry momentum outwards on their own and
//! drive a shock if there is any air. Both reach only surfaces in view.
use crate::math::*;
use crate::medium::Medium;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Charge {
    /// Kilograms of explosive and joules released by each of them.
    pub mass: f32,
    pub heat: f32,
    /// Gurney's velocity, metres per second.
    pub gurney: f32,
    /// Metres per second of the detonation front.
    pub front: f32,
}
impl Charge {
    pub const fn composition_b(mass: f32) -> Charge { Charge { mass, heat: 5.2e6, gurney: 2700., front: 7900. } }
    pub fn energy(&self) -> f64 { self.mass as f64 * self.heat as f64 }
    /// Radius of the unexpanded filling.
    pub fn radius(&self) -> f32 { (self.mass / (1650. * 4.18879)).cbrt() }
    /// Speed given to a casing of `metal` kilograms that surrounds it.
    /// `shape` is 0.5 for a tube and 0.6 for a ball.
    pub fn casing_speed(&self, metal: f32, shape: f32) -> f32 {
        if self.mass <= 0. { 0. } else { self.gurney / (metal / self.mass + shape).sqrt() }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Blast { pub at: V3, pub charge: Charge, pub medium: Medium }
impl Blast {
    fn reach(&self, r: f32) -> f32 { max(r, self.charge.radius()) }
    /// Newton seconds per square metre on a surface that faces the burst.
    pub fn products(&self, r: f32) -> f32 {
        let r = self.reach(r);
        // Products thin out against the air they push aside. They have mixed
        // with it after sweeping up about their own mass a few times over.
        let swept = 4.18879 * r * r * r * self.medium.density / max(self.charge.mass, 1e-6);
        2. * self.charge.mass * self.charge.gurney / (4. * PI * r * r) / (1. + 0.3 * swept)
    }
    /// Peak overpressure of the shock in air, in pascals. Sadovsky's fit for
    /// scaled distances beyond the fireball, scaled to the ambient pressure.
    pub fn overpressure(&self, r: f32) -> f32 {
        if self.medium.density <= 0. { return 0.; }
        let w = self.charge.mass.cbrt();
        let z = max(self.reach(r) / max(w, 1e-6), 0.35);
        (0.085 / z + 0.3 / (z * z) + 0.8 / (z * z * z)) * 1e6 * self.medium.pressure / 101325.
    }
    /// Impulse of the reflected shock, newton seconds per square metre.
    pub fn shock(&self, r: f32) -> f32 {
        if self.medium.density <= 0. || self.charge.mass <= 0. { return 0.; }
        let w = self.charge.mass.cbrt();
        let r = max(self.reach(r), 0.35 * w);
        2. * 200. * w * w / r * self.medium.thickness().sqrt()
    }
    /// Directed impulse on a surface at `p` with either of its faces along `n`.
    pub fn load(&self, p: V3, n: V3) -> V3 {
        let d = p - self.at;
        let r = length(d);
        let c = dot(d, n) / max(r, 1e-6);
        n * ((self.products(r) * c * c + self.shock(r) * c.abs()) * c.signum())
    }
    /// How long the pressure lasts on a surface that close. The front of the
    /// products spreads out over any gap.
    pub fn duration(&self, r: f32) -> f32 { 2. * max(self.charge.radius(), r) / self.charge.front }
}
