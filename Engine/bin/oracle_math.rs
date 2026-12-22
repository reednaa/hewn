//! Compare with oracle/math.cpp built with -ffp-contract=off.
use hewn::math::*;
struct H(u64);
impl H {
    fn f(&mut self, f: f32) { self.0 = (self.0 ^ f.to_bits() as u64).wrapping_mul(1099511628211); }
    fn v(&mut self, v: V3) { self.f(v.x); self.f(v.y); self.f(v.z); }
    fn w(&mut self, v: V2) { self.f(v.x); self.f(v.y); }
}
fn main() {
    let mut r = RNG::new(17);
    for (k, n) in ["unit", "cross", "noise", "color", "trig", "norm", "minmax", "eye", "pow", "disk"].iter().enumerate() {
        let mut h = H(1469598103934665603);
        for i in 0..200000u32 {
            let a = v3(r.range(-9., 9.), r.range(-9., 9.), r.range(-9., 9.));
            let b = v3(r.range(-3., 3.), r.range(-30., 30.), r.range(-0.1, 0.1));
            match k {
                0 => h.v(unit(a)),
                1 => { h.v(cross(a, b)); h.v(face(a, b, a + b * 0.3)); }
                2 => h.f(fbm(a.x, b.y)),
                3 => h.f(mix_color(hash32(i), hash32(i + 9), a.x) as f32),
                4 => { h.f(a.x.sin()); h.f(a.y.cos()); h.f(b.x.exp()); h.f(a.x.atan2(a.y)); h.f((b.x / 3.).asin()); h.f(a.z.tan()); h.f((b.x / 3.).acos()); }
                5 => { h.w(normalize(a.xz())); h.f(length(a)); h.f(distance(a, b)); h.f(dot(a, b)); }
                6 => { h.v(vmin(a, b)); h.v(vmax(a, b)); h.f(reduce_min(a)); h.v(vclamp(a, b - 1., b + 1.)); }
                7 => { let mut e = Eye::new(a, b.x, b.z); h.v(e.forward()); h.v(e.top()); e.look_at(b); h.f(e.yaw); h.f(e.pitch); }
                8 => { h.f(a.x.abs().powf(b.x)); h.f(a.x.abs().ln()); h.f(a.y.round()); h.f(a.x % b.x); h.f(a.x.hypot(b.x)); h.f(a.x.cbrt()); h.f(a.x.tanh()); }
                _ => { let d = r.disk(); h.w(d); }
            }
        }
        println!("{n} {:016x}", h.0);
    }
}
