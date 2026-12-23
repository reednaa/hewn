pub use crate::blood_art::*;
pub mod anatomy {
pub use crate::human::anatomy::*;
use super::*;
use crate::blood_art::blood_art;
use crate::shaping::shaping;

const FLESH: C = 0xc67e55;
const LIGHT: C = 0xe5a078;
const HAIR: C = 0x41271f;
const BEARD: C = 0x64392a;
const CLOTH: C = 0x40736a;
const EDGE: C = 0x26514f;
const LINEN: C = 0xc9b68c;
const LEATHER: C = 0x6f3927;
const DARK: C = 0x422d26;
const GOLD: C = 0xe0a24a;
const IRON: C = 0x4a5051;
const BOOT: C = 0x50392d;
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
    fn strip(&mut self, a: Ring, b: Ring, color: C) { self.strip_n(a, b, color, 14); }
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
    fn band(&mut self, y: f32, h: f32, x: f32, z: f32, color: C) { self.strip_n(ring(y, x, z, 0.), ring(y + h, x, z, 0.), color, 16); }
    fn head(&mut self) {
        // Cheek planes, lashes and a braided crown.
        self.oval_n(v3(0., 0.054, 0.012), v3(0.090, 0.072, 0.100), HAIR, 14);
        self.oval(v3(0., 0.009, 0.069), v3(0.078, 0.096, 0.052), HAIR);
        self.oval(v3(0., 0.106, 0.086), v3(0.045, 0.046, 0.052), BEARD);
        self.rod(v3(0., 0.085, 0.078), v3(0., 0.098, 0.085), 0.040, 0.038, GOLD);
        for s in [-1f32, 1.] {
            self.oval_n(v3(s * 0.081, -0.019, 0.002), v3(0.015, 0.028, 0.016), FLESH, 8);
            self.rod(v3(s * 0.068, 0.051, -0.037), v3(s * 0.079, -0.041, -0.023), 0.024, 0.010, HAIR);
            self.rod(v3(s * 0.074, -0.028, -0.027), v3(s * 0.047, -0.090, -0.053), 0.011, 0.026, BEARD);
            self.rod(v3(s * 0.053, -0.086, -0.056), v3(0., -0.105, -0.069), 0.023, 0.031, BEARD);
            self.rod(v3(s * 0.063, 0.013, -0.065), v3(s * 0.012, 0.010, -0.100), 0.006, 0.007, HAIR);
            self.rod(v3(0., -0.051, -0.094), v3(s * 0.034, -0.062, -0.084), 0.008, 0.009, BEARD);
            let open = self.body.sight((s > 0.) as usize) > 0.15 && self.body.alert() > 0.;
            let eye = v3(s * 0.032, -0.002, -0.089);
            self.oval_n(eye, v3(0.017, if open { 0.0078 } else { 0.002 }, 0.008), if open { 0xffedce } else { BEARD }, 8);
            if open { self.oval_n(eye - Z * 0.007, v3(0.0058, 0.006, 0.003), 0x142728, 8); }
        }
        for i in -3..=3i32 {
            let k = i as f32;
            let x = k * 0.022;
            self.rod(v3(x, 0.040 + 0.003 * k, -0.076 + 0.003 * k * k), v3(x + 0.017, 0.088, -0.036), 0.019, 0.023, if i % 2 != 0 { 0x4e2f24 } else { HAIR });
        }
        self.rod(v3(0., 0.003, -0.092), v3(0., -0.037, -0.104), 0.009, 0.014, LIGHT);
        self.rod(v3(-0.018, -0.069, -0.092), v3(0.018, -0.069, -0.092), 0.003, 0.003, DARK);
    }
    fn clothes(&mut self, part: Part, grasp: bool) {
        // Left and right limbs alternate from the left arm on.
        let side = if part % 2 == R_ARM % 2 { 1f32 } else { -1. };
        match part {
            CHEST => {
                // Leather baldric over a fitted sea-green tunic.
                let mut prior = V3::ZERO;
                for i in 0..=12 {
                    let u = i as f32 / 12.;
                    let y = 0.116 - u * 0.279;
                    let r = sections()[CHEST].slice(y);
                    let x = blend(-0.117, 0.103, u);
                    let p = v3(x, y, -r.z * (1. - sq(x / r.x)).sqrt() - 0.008);
                    if i != 0 {
                        self.rod(prior, p, 0.018, 0.018, LEATHER);
                        let seam = v3(0.010, 0., -0.014);
                        self.rod_n(prior + seam, p + seam, 0.0018, 0.0018, GOLD, 5);
                    }
                    if i == 4 { self.oval(p - Z * 0.021, v3(0.021, 0.021, 0.007), GOLD); }
                    prior = p;
                }
                for s in [-1f32, 1.] {
                    self.oval(v3(s * 0.170, 0.097, 0.), v3(0.078, 0.061, 0.081), EDGE);
                    self.oval(v3(s * 0.155, 0.122, 0.), v3(0.077, 0.038, 0.083), CLOTH);
                    self.rod(v3(s * 0.016, 0.10, -0.098), v3(s * 0.154, 0.14, -0.066), 0.013, 0.020, EDGE);
                }
                self.strip(ring(0.059, 0.074, 0.043, -0.081), ring(0.134, 0.130, 0.076, -0.031), 0xa34526);
                self.strip(ring(0.105, 0.126, 0.085, -0.025), ring(0.153, 0.099, 0.084, -0.013), 0xd26832);
            }
            NECK => {
                self.strip(ring(-0.047, 0.105, 0.095, 0.), ring(0.001, 0.073, 0.074, 0.), 0xc75229);
                self.band(-0.024, 0.012, 0.093, 0.088, 0xf09946);
            }
            BELLY => {
                self.rod(v3(0.079, 0.117, -0.081), v3(0.120, -0.063, -0.042), 0.018, 0.019, LEATHER);
                self.strip(ring(-0.13, 0.175, 0.122, 0.), ring(-0.040, 0.145, 0.11, 0.), EDGE);
                self.band(-0.070, 0.062, 0.153, 0.113, DARK);
                self.band(-0.061, 0.044, 0.155, 0.114, LEATHER);
                self.cuboid(v3(0., -0.04, -0.115), v3(0.033, 0.026, 0.007), GOLD);
                self.cuboid(v3(0., -0.04, -0.123), v3(0.023, 0.015, 0.004), DARK);
                self.cuboid(v3(0., -0.04, -0.128), v3(0.016, 0.003, 0.002), GOLD);
                for s in [-1f32, 1.] { self.cuboid(v3(s * 0.070, -0.042, -0.103), v3(0.009, 0.037, 0.007), DARK); }
            }
            HIPS => {
                self.strip(ring(-0.088, 0.187, 0.128, 0.), ring(0.101, 0.162, 0.12, 0.), EDGE);
                self.band(-0.09, 0.010, 0.187, 0.129, 0xb48a4d);
                self.cuboid(v3(0.141, 0.042, -0.074), v3(0.043, 0.047, 0.038), LEATHER);
                self.cuboid(v3(0.141, 0.068, -0.111), v3(0.045, 0.023, 0.008), 0x945232);
                self.oval_n(v3(0.141, 0.051, -0.122), v3(0.008, 0.009, 0.004), GOLD, 8);
            }
            L_ARM | R_ARM => {
                self.band(-0.145, 0.037, 0.059, 0.060, EDGE);
                self.band(-0.12, 0.009, 0.06, 0.061, LINEN);
            }
            L_FORE | R_FORE => {
                self.strip(ring(-0.112, 0.042, 0.042, 0.), ring(0.051, 0.059, 0.063, 0.), LEATHER);
                for (y, r) in [(-0.114f32, 0.048f32), (0.036, 0.064)] {
                    self.band(y, 0.022, r, r, DARK);
                    self.band(y + 0.007, 0.006, r + 0.001, r + 0.001, GOLD);
                }
                for k in 0..3 {
                    let y = k as f32 * 0.035;
                    self.rod(v3(side * -0.022, -0.077 + y, -0.042), v3(side * 0.024, -0.056 + y, -0.051), 0.003, 0.003, LINEN);
                }
            }
            L_HAND | R_HAND => for t in sections()[part].paths.iter().filter(|t| t.kind == SKIN) {
                if grasp && t.radius < 0.012 {
                    let knuckle = blend(t.a, t.b, 0.35);
                    let mid = knuckle + v3(0., -0.009, 0.028);
                    let tip = mid + v3(0., 0.019, 0.010);
                    self.rod(t.a, knuckle, 0.011, 0.010, FLESH);
                    self.rod(knuckle, mid, 0.011, 0.010, LIGHT);
                    self.rod(mid, tip, 0.010, 0.008, FLESH);
                    self.oval_n(mid, v3(0.010, 0.010, 0.010), LIGHT, 6);
                } else {
                    self.rod(t.a, t.b, t.radius, t.radius * 0.78, LIGHT);
                    self.oval_n(t.b, v3(0.008, 0.009, 0.008), FLESH, 6);
                }
            },
            L_THIGH | R_THIGH => {
                self.band(-0.106, 0.029, 0.075, 0.087, DARK);
                self.cuboid(v3(side * 0.071, -0.090, 0.), v3(0.008, 0.017, 0.021), GOLD);
            }
            L_CALF | R_CALF => {
                self.oval(v3(0., 0.194, -0.037), v3(0.061, 0.065, 0.04), IRON);
                self.strip(ring(-0.201, 0.047, 0.055, 0.), ring(0.106, 0.074, 0.080, 0.), BOOT);
                self.strip(ring(0.055, 0.079, 0.085, 0.), ring(0.114, 0.078, 0.083, 0.), LEATHER);
                self.band(0.091, 0.010, 0.080, 0.086, 0xc48949);
                for k in 0..3 {
                    let k = k as f32;
                    let r = 0.056 + k * 0.005;
                    self.band(-0.151 + 0.051 * k, 0.016, r, r + 0.008, DARK);
                }
            }
            L_FOOT | R_FOOT => {
                self.band(-0.049, 0.021, 0.057, 0.139, DARK);
                self.oval_n(v3(0., -0.014, -0.080), v3(0.055, 0.038, 0.064), LEATHER, 12);
            }
            _ => {}
        }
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
    /// Static templates use the local axes. Metal supplies the moving pose.
    pub fn exterior(&mut self, part: Part, grasp: bool) {
        let shape = &sections()[part];
        let color = match part { ..=NECK => FLESH, ..=R_ARM => CLOTH, ..=R_HAND => FLESH, ..=R_CALF => 0x42414a, _ => BOOT };
        let (front, back) = (shape.front(), shape.back());
        self.strip_n(ring(front.y, 0., 0., front.back), front, color, 16);
        for pair in shape.rings.windows(2) { self.strip_n(pair[0], pair[1], color, 16); }
        self.strip_n(back, ring(back.y, 0., 0., back.back), color, 16);
        if part == HEAD { self.head(); } else { self.clothes(part, grasp); }
        for h in self.body.fluid.holes.iter().filter(|h| h.part == part as i32) { blood_art::puncture(self.mesh, 0, &self.f, h); }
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
