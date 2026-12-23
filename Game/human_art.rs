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
    fn rod(&mut self, a: V3, b: V3, r: f32, end: f32, color: C) { self.rod_n(a, b, r, end, color, 8); }
    fn rod_n(&mut self, a: V3, b: V3, r: f32, end: f32, color: C, sides: i32) {
        self.mesh.rod_at(self.f.point(a), self.f.point(b), r, end, sides, color, LOOSE, 0.14);
    }
    fn cuboid(&mut self, p: V3, r: V3, color: C) {
        let f = &self.f;
        self.mesh.cuboid(f.point(p), f.x * r.x, f.y * r.y, f.z * r.z, color, LOOSE);
    }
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
    pub fn anatomy_view(&mut self, part: Part, shape: &Section) {
        let damage = &self.body.lost[part];
        let tint = |t: Tissue| mix_color(MATERIALS[t].color, 0x7d1228, saturate(damage[t] as f32 / 34.));
        for t in shape.paths.iter().filter(|t| t.kind != VESSEL) {
            if t.kind == SKIN { self.rod_n(t.a, t.b, 0.005, 0.004, tint(BONE), 6); }
            else { self.rod_n(t.a, t.b, t.radius, t.radius, tint(t.kind), if t.kind == BONE { 8 } else { 6 }); }
        }
        for organ in &shape.organs {
            if part == HEAD && organ.kind == BONE { continue; }
            if organ.kind != BOWEL { self.oval_n(organ.center, organ.radii, tint(organ.kind), 14); continue; }
            // Fold the intestinal volume into loops within its envelope.
            for i in 0..5 {
                let k = i as f32;
                let y = -0.084 + 0.020 * k;
                let (width, z) = (0.089 - 0.008 * sq(k - 2.), -0.026 + 0.005 * k.sin());
                let color = shade(tint(BOWEL), 0.9 + 0.06 * k);
                self.rod(v3(-width, y, z), v3(width, y + 0.007, z), 0.016, 0.015, color);
                let side = if i % 2 != 0 { -1. } else { 1. };
                self.oval(v3(side * width, y + 0.011, z), v3(0.019, 0.019, 0.017), color);
            }
            for i in 0..17 {
                let t = PI * i as f32 / 16.;
                self.oval_n(v3(0.092 * t.cos(), 0.067 * t.sin() - 0.061, -0.046), v3(0.016, 0.017, 0.017), 0xbd6652, 8);
            }
        }
        if part == HEAD {
            let bone = tint(BONE);
            for x in [-0.032f32, 0.032] {
                for j in 0..10 {
                    let t = TAU * j as f32 / 10.;
                    self.oval_n(v3(x + 0.021 * t.cos(), 0.020 * t.sin(), -0.076), v3(0.006, 0.007, 0.006), bone, 6);
                }
                self.rod(v3(x * 1.85, -0.014, -0.043), v3(x * 1.65, -0.074, -0.040), 0.011, 0.012, bone);
                self.rod(v3(x * 1.65, -0.074, -0.040), v3(0., -0.084, -0.071), 0.012, 0.012, bone);
                self.rod(v3(x * 1.85, -0.014, -0.043), v3(0., -0.043, -0.080), 0.013, 0.016, bone);
                for j in 0..4 {
                    let j = j as f32;
                    self.cuboid(v3(x * 0.225 * (j + 0.5), -0.063, -0.081 + 0.002 * j), v3(0.003, 0.008, 0.005), 0xfff2ce);
                }
                for j in 0..6 {
                    let angle = (j as f32 - 2.5) * 0.42;
                    self.oval_n(v3(x, 0.044 + 0.038 * angle.cos(), 0.013 + 0.060 * angle.sin()), v3(0.029, 0.018, 0.018),
                        shade(tint(BRAIN), 0.94 + 0.045 * (j % 2) as f32), 8);
                }
                self.oval(v3(x, 0., -0.090), v3(0.008, 0.008, 0.004), 0x183238);
                self.rod(v3(x, 0., -0.076), v3(0., 0.012, -0.006), 0.004, 0.006, tint(NERVE));
            }
        }
        if part == CHEST {
            for s in [-1f32, 1.] {
                self.rod(v3(0., 0.043, -0.007), v3(s * 0.078, 0.011, -0.055), 0.010, 0.007, tint(THROAT));
                self.oval(v3(s * 0.111, 0.044, 0.066), v3(0.057, 0.072, 0.013), tint(BONE));
            }
            for i in 0..10 {
                let a = i as f32 * PI / 9.;
                self.oval_n(v3(-0.036 + 0.025 * a.cos(), 0.012 + 0.022 * a.sin(), -0.061), v3(0.008, 0.009, 0.008), tint(HEART), 7);
            }
        }
        if part == CHEST || part == BELLY || part == NECK {
            let spine = &shape.paths[0];
            let mut y = spine.a.y;
            while y < spine.b.y {
                self.oval_n(v3(0., y, spine.a.z - 0.007), v3(0.024, 0.012, 0.022), tint(BONE), 8);
                y += 0.028;
            }
        }
        if part == HIPS { for x in [-0.088f32, 0.088] { self.oval(v3(x, -0.06, 0.), v3(0.037, 0.04, 0.040), tint(BONE)); } }
        if (L_ARM..=R_FORE).contains(&part) || (L_THIGH..=R_CALF).contains(&part) {
            let (a, b) = (shape.front(), shape.back());
            let r = if part >= L_THIGH { 0.034 } else { 0.022 };
            for y in [a.y + 0.017, b.y - 0.016] { self.oval_n(v3(0., y, 0.), v3(r, r, r), tint(BONE), 8); }
            // Leave the central half exposed so the supporting bones
            // and the routes of the nerves are visible from the front.
            let side = if part % 2 == R_ARM % 2 { 1f32 } else { -1. };
            let (y, height) = ((a.y + b.y) * 0.5, b.y - a.y);
            let girth = shape.slice(y);
            for i in 0..3 {
                let z = girth.z * (i - 1) as f32 * 0.39;
                for dir in [-1f32, 1.] {
                    self.rod(v3(side * girth.x * 0.66, y + dir * height * 0.29, z), v3(0., if dir > 0. { b.y - 0.011 } else { a.y + 0.012 }, 0.),
                        0.009, 0.004, tint(TENDON));
                }
                self.oval_n(v3(side * girth.x * 0.70, y, z), v3(girth.x * 0.27, height * 0.38, girth.z * 0.24), shade(tint(MUSCLE), 0.90 + 0.12 * i as f32), 8);
            }
        }
    }
    pub fn moving(&mut self) {
        let body = self.body;
        let cutaway = body.inspect && body.inside;
        if cutaway {
            if !body.vascular {
                for &id in body.wounds.keys() {
                    self.f = body.pose[(id >> 24) as usize];
                    let p = Human::site(id);
                    self.rod_n(p - Y * 0.002, p + Y * 0.002, 0.003, 0.003, 0x79212a, 5);
                }
            }
            for pool in &body.circuit.trapped {
                self.f = body.pose[pool.part as usize];
                let r = 0.0054 * (pool.units as f32).cbrt();
                self.oval(pool.at, v3(r, r * 0.7, r), 0x680d26);
            }
        }
        blood_art::outside(self.mesh, &body.fluid, |i| body.pose[i as usize], cutaway);
    }
}
}
