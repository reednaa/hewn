pub use crate::blood_art::*;
pub mod anatomy {
pub use crate::human::anatomy::*;
use super::*;
use crate::blood_art::blood_art;
use crate::shaping::shaping;

#[inline] const fn ring(y: f32, x: f32, z: f32, back: f32) -> Ring { Ring { y, x, z, back } }

/// Build both views in the same section frames as the collision solver.
pub struct Figure<'a> { pub mesh: &'a mut Mesh, pub body: &'a Human, pub f: shaping::Frame }
impl<'a> Figure<'a> {
    pub fn new(mesh: &'a mut Mesh, body: &'a Human) -> Figure<'a> { Figure { mesh, body, f: Default::default() } }
    fn strip_n(&mut self, a: Ring, b: Ring, color: C, n: i32) {
        let f = self.f;
        let (mut l, mut h) = (V3::ZERO, V3::ZERO);
        for i in 0..=n {
            let (sin, cos) = (TAU * (i % n) as f32 / n as f32).sin_cos();
            let at = |r: Ring| f.point(v3(r.x * cos, r.y, r.z * sin + r.back));
            let (next, top) = (at(a), at(b));
            if i > 0 { self.mesh.quad(l, h, top, next, color, LOOSE); }
            (l, h) = (next, top);
        }
    }
    fn oval(&mut self, c: V3, r: V3, color: C) { self.oval_n(c, r, color, 10); }
    fn oval_n(&mut self, c: V3, r: V3, color: C, n: i32) {
        let save = self.f;
        self.f.origin = save.point(c);
        let mut last = ring(-r.y, 0., 0., 0.);
        for i in 1..=6 {
            let t = PI * (i as f32 / 6. - 0.5);
            let k = if i == 6 { 0. } else { t.cos() };
            let next = ring(r.y * t.sin(), k * r.x, k * r.z, 0.);
            self.strip_n(last, next, color, n);
            last = next;
        }
        self.f = save;
    }
    /// `plane` opens the picture of the body, and takes away what it bleeds in
    /// front of it.
    pub fn moving(&mut self, plane: Option<crate::slicing::Plane>) {
        let body = self.body;
        let (cutaway, flesh) = (body.inspect && body.inside, body.carried());
        if cutaway {
            for pool in &body.circuit.trapped {
                self.f = flesh.frame(pool.part as usize, pool.at);
                let r = 0.0054 * (pool.units as f32).cbrt();
                self.oval(pool.at, v3(r, r * 0.7, r), 0x680d26);
            }
        }
        blood_art::outside(self.mesh, &body.fluid, |i, p| flesh.frame(i as usize, p), cutaway, plane);
    }
}
}
