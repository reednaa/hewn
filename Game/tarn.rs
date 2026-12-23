use crate::boulders::{rock, Rock, WEATHERED};
use crate::growth::plant;
pub use crate::understory::*;
use crate::world::World;

pub fn fir(g: &mut Mesh, r: &mut RNG, base: V3, h: f32, tint: C, quality: i32) {
    use treeparts::{rod, Species};
    let trunk = rod(g, -1, TreeRole::Trunk, base - Y * 0.24, base + Y * h, 0.038 * h, 0.007 * h, 5, 0x543937, Species::Fir);
    let (layers, n, pairs) = if quality > 0 { (11, 14, 3) } else { (6, 8, 2) };
    let spread = r.range(0.144, 0.227) * h;
    for j in 0..layers {
        let f = j as f32 / layers as f32;
        let angle = r.f() * TAU;
        let radius = (1. - f * 0.84) * spread * r.range(0.82, 1.09);
        let stem = base + Y * (0.24 + 0.715 * f) * h;
        let color = shade(tint, 0.72 + 0.58 * f);
        for k in 0..n {
            let b = radial(angle + TAU * (k as f32 + 0.5) / n as f32);
            let tip = stem + (b - Y * 0.36) * radius * r.range(0.82, 1.1);
            // Within reach each spray grows on a tapered wooden bough.
            let bough = if g.tree_id != 0 { rod(g, trunk, TreeRole::Branch, stem, tip, 0.036 * radius, 0.006 * radius, 4, 0x543937, Species::Fir) } else { -1 };
            // Stacked, drooping pinnae grow directly from the woody axis.
            let side = cross(Y, b);
            for v in 0..pairs {
                let t = (v as f32 + 0.39) / pairs as f32;
                let base = blend(stem, tip, t);
                for sign in [-1i32, 1] {
                    let s = sign as f32;
                    let end = base + radius * (b * (0.44 - 0.081 * t) + side * (s * (0.216 - 0.084 * t)) - Y * (0.076 + 0.094 * t));
                    let across = (side * 0.118 - b * (s * 0.041)) * radius;
                    botany::leaf(g, bough, base, base, end, across, radius * 0.028, shade(color, 0.73 + 0.39 * t + 0.065 * s),
                        hash32(r.seed.wrapping_add((v * 2 + sign) as u32)), Species::Fir);
                }
            }
        }
    }
}
fn cascade(g: &mut Mesh, r: &mut RNG, ledge: V3, width: f32) {
    for i in 0..36 {
        let f = (i as f32 - 17.5) / 36.;
        let w = X * (width * r.range(0.013, 0.037));
        let d = r.range(0.19, 0.71);
        if (f - 0.24).abs() < 0.032 { continue; }
        let color = mix_color(0x83dcee, 0xeefaff, r.f());
        let top = ledge + X * f * width + Z * d + Y * r.range(-0.15, 0.21);
        let mut last = top;
        g.quad(top - w, top + w, top + w - Z * 1.81, top - w - Z * 1.81, color, FALLS);
        for j in 1..=10 {
            let t = j as f32 * 0.1;
            let next = top + Z * (d + 1.37) * t - Y * (ledge.y + 0.08) * t * t;
            g.quad(last - w, last + w, next + w, next - w, color, FALLS);
            last = next;
        }
    }
    for _ in 0..96 {
        let q = r.disk() * width * 0.57;
        let center = up(q, 0.08) + v3(ledge.x, 0., ledge.z + 2.13);
        let rad = r.range(0.18, 0.73);
        g.stone_as(r, center, v3(1., 0.59, 0.82) * rad, 0xd6edf8, 6, 0.1, FALLS);
    }
}
fn lantern(g: &mut Mesh, p: V3) {
    const IRON: C = 0x44353b;
    g.rod(p - Y * 0.19, p + Y * 0.16, 0.236, 0.224, 7, 0x88736a, STONE);
    g.rod(p + Y * 0.15, p + Y * 0.87, 0.106, 0.079, 7, 0x633c32, TIMBER);
    g.block(p + Y * 0.87, v3(0.211, 0.065, 0.211), IRON, METAL);
    g.block(p + Y * 1.079, v3(0.155, 0.176, 0.155), 0xffab37, LAMP);
    g.rod_at(p + Y * 1.244, p + Y * 1.492, 0.383, 0.061, 4, IRON, METAL, PI * 0.25);
    for i in 0..4 { g.block(p + Y * 1.08 + radial(PI * 0.25 + i as f32 * PI * 0.5) * 0.219, v3(0.026, 0.183, 0.026), IRON, METAL); }
}
/// The alpine scene: crags with firs, the waterfall, the near forest and water lilies.
pub fn tarn(w: &mut World) {
    let revision = w.base.revision;
    let mut rng = RNG::new(0xa246ebf);
    let r = &mut rng;
    for _ in 0..219 {
        let z = r.range(-47., -3.);
        let x = r.range(-27., 27.);
        let h = w.height(x, z);
        if h < 0.12 || (x > -13.74 && x < -3.1 && z < -11. && z > -26.) { continue; }
        let radius = r.range(0.93, 3.6);
        let p = v3(x, h - 0.59 * radius, z);
        let c = mix_color(0x414062, 0xb28386, r.f() * 0.83);
        let size = v3(radius, radius * r.range(1.28, 2.23), 0.92 * radius);
        rock(&mut w.props, revision, Rock::Slate, WEATHERED, r, p, size, c);
        if r.chance(0.77) { let h = r.range(1.84, 5.82); plant(&mut w.props, revision, treeparts::Species::Fir, r, p + Y * radius, h, 0x27524e, 0); }
    }
    for i in 0..22 {
        let x = -15. + i as f32 * 0.671;
        let y = 9.25 - 0.32 * (x + 8.73).abs() + r.range(-1.2, 0.38);
        let z = -21. - 0.49 * (x + 8.).abs();
        let c = mix_color(0x514769, 0x786479, r.f());
        rock(&mut w.props, revision, Rock::Slate, WEATHERED, r, v3(x, 3.4, z), v3(1.66, y - 3.38, 1.9), c);
        let h = r.range(1.61, 4.25);
        plant(&mut w.props, revision, treeparts::Species::Fir, r, v3(x, y - 0.55, z), h, 0x365655, 0);
    }
    cascade(&mut w.props, r, v3(-8.17, 8.61, -19.83), 4.83);
    for _ in 0..160 {
        let x = r.range(-25., 25.);
        let z = r.range(0., 27.);
        if (x - w.path(z)).abs() < 5.4 { continue; }
        let p = v3(x, w.height(x, z), z);
        if p.y < 0.27 { continue; }
        let h = r.range(3.43, 9.37);
        let c = mix_color(0x244854, 0x259084, r.f());
        plant(w.tree(p, h, 0.42, 0.247), revision, treeparts::Species::Fir, r, p, h, c, (x.abs() < 10.) as i32);
    }
    for (x, z) in [(4.18, 10.76), (-5.37, 11.24), (9.35, 4.31), (-7., 5.81)] {
        let base = v3(x, w.height(x, z), z);
        let h = r.range(5.71, 7.94);
        plant(w.tree(base, h, 0.412, 0.3), revision, treeparts::Species::Maple, r, base, h, 0xff87a2, 2);
    }
    for _ in 0..140 {
        let q = r.disk() * 3. + v2(-3.46, -2.28);
        if w.height(q.x, q.y) > -0.05 { continue; }
        let p = up(q, 0.021 + r.f() * 0.02);
        let rad = r.range(0.08, 0.27);
        let c = mix_color(0x107064, 0x67903f, r.f());
        w.props.rod(p, p + Y * 0.01, rad, rad, 9, c, LEAF);
        if !r.chance(0.197) { continue; }
        for j in 0..10 {
            let n = radial(j as f32 * 2.4);
            w.props.sprig(p + n * 0.058 + Y * 0.062, cross(Y, n) * 0.032, (n + Y) * 0.071, unit(Y - n), 0xffcce7, BLOOM);
        }
    }
    if w.study {
        for i in 0..6 {
            let z = 3. + 1.83 * i as f32;
            let x = w.path(z) + if i % 2 != 0 { 1.72 } else { -1.74 };
            let p = v3(x, w.height(x, z), z);
            w.solid(p.xz(), 0.223, 0.097);
            lantern(&mut w.props, p);
            w.lights[i] = p + Y * 1.09;
        }
    }
}
