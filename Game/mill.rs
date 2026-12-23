use crate::boulders::{rock, Rock, RIVER};
use crate::growth::plant;
pub use crate::buildings::*;
pub use crate::plants::*;
use crate::error::Res;
use crate::wood_debris::WoodChip;
use crate::world::World;

pub fn maple(g: &mut Mesh, r: &mut RNG, p: V3, h: f32, leaves: C, detail: i32) {
    use treeparts::{rod, Species};
    let width = h * r.range(0.022, 0.046);
    let lean = radial(r.f() * TAU) * r.range(0.013, 0.127) * h;
    let (a, b, c) = (p - Y * 0.36, p + Y * h * 0.39 + lean * 0.42, p + Y * h * 0.67 + lean);
    let bark = shade(0x644037, r.range(0.65, 1.07));
    let lower = rod(g, -1, TreeRole::Trunk, a, b, width * 1.24, width * 0.74, 7, bark, Species::Maple);
    let upper = rod(g, lower, TreeRole::Trunk, b, c, width * 0.77, width * 0.54, 6, bark, Species::Maple);
    if detail > 0 {
        let collar = p + Y * min(0.30, width * 1.4);
        for i in 0..5 {
            let n = radial(i as f32 * 1.26 + r.f() * 0.37);
            rod(g, lower, TreeRole::Root, collar, p + (n * 3. - Y * 0.88) * width, width * 0.94, 0.045, 5, bark, Species::Maple);
            let fork = p + Y * h * r.range(0.24, 0.54) + lean * 0.42;
            rod(g, if fork.y < b.y { lower } else { upper }, TreeRole::Branch, fork, fork + (n + Y) * width * 2.28, 0.103, 0.027, 5, bark, Species::Maple);
        }
    }
    let angle = r.f() * TAU;
    let (shoots, sprays) = [(5, 3), (9, 13), (13, 42)][detail as usize];
    for j in 0..shoots {
        let f = j as f32 / shoots as f32;
        let d = radial(angle + j as f32 * 2.4);
        let ori = blend(b, c, f);
        let elbow = ori + (d * r.range(0.09, 0.25) + Y * r.range(0.04, 0.19)) * h;
        let q = elbow + (d * r.range(0.04, 0.15) + Y * r.range(0.06, 0.18)) * h;
        let rad = h * r.range(0.11, 0.23);
        let tint = shade(leaves, r.range(0.79, 1.26));
        let (limb, end);
        if detail > 0 {
            limb = rod(g, upper, TreeRole::Branch, ori, elbow, width * 0.55, width * 0.26, 5, bark, Species::Maple);
            end = rod(g, limb, TreeRole::Extension, elbow, q, width * 0.28, 0.027, 5, bark, Species::Maple);
        } else {
            limb = rod(g, upper, TreeRole::Branch, ori, q, width * 0.52, 0., 3, bark, Species::Maple);
            end = limb;
        }
        let size = v3(rad, rad * r.range(0.76, 1.28), rad);
        crown(g, r, q, size, tint, sprays, 6, V3::ZERO, end, q);
        if detail > 1 {
            for i in 0..5 {
                let arm = radial(i as f32 * 2.41 + angle);
                let tip = q + arm * rad * 0.78 + Y * rad * r.range(-0.59, 0.7);
                let twig = rod(g, limb, TreeRole::Branch, elbow, tip, width * 0.24, 0.019, 4, bark, Species::Maple);
                let tint = shade(tint, r.range(0.72, 1.17));
                crown(g, r, tip, v3(0.64, 0.54, 0.59) * rad, tint, 26, 5, V3::ZERO, twig, tip);
            }
        }
    }
}
fn wheel_house(g: &mut Mesh, r: &mut RNG) {
    const WOOD: C = 0x6a3425;
    const BRIGHT: C = 0xab5827;
    const OAK: C = 0x76341e;
    const CREAM: C = 0xffcc81;
    const ROOF: C = 0x6c3840;
    const IRON: C = 0x36303a;
    let p = v3(3.74, 0.27, -5.67);
    g.block(p + Y * 0.19, v3(3.44, 0.68, 2.29), 0x867364, STONE);
    g.block(p + Y * 2.63, v3(3.29, 1.97, 2.24), CREAM, PLASTER);
    for h in [0.79, 2.56, 4.51] { g.block(p + Y * h, v3(3.42, 0.108, 2.39), WOOD, TIMBER); }
    for i in -3..=3 {
        g.block(p + Y * 2.6 + X * (i as f32 * 1.076) + Z * 2.29, v3(0.105, 1.97, 0.116), WOOD, TIMBER);
        if i == 3 { continue; }
        let b = p + Y * 3.47 + X * ((i as f32 + 0.5) * 1.076) + Z * 2.29;
        g.block(b, v3(0.37, 0.52, 0.124), WOOD, TIMBER);
        g.block(b + Z * 0.118, v3(0.286, 0.436, 0.034), 0xfeae42, LAMP);
        g.block(b + Z * 0.16, v3(0.035, 0.469, 0.057), WOOD, TIMBER);
        g.block(b + Z * 0.16, v3(0.303, 0.034, 0.057), WOOD, TIMBER);
        g.block(b - Y * 0.52, v3(0.457, 0.071, 0.23), WOOD, TIMBER);
    }
    g.block(p + Y * 1.59 + X * 1.13 + Z * 2.38, v3(0.765, 0.92, 0.06), OAK, TIMBER);
    for i in 0..7 {
        g.block(p + Y * 1.59 + X * (0.51 + i as f32 * 0.217) + Z * 2.46, v3(0.096, 0.85, 0.05), shade(BRIGHT, r.range(0.78, 1.09)), TIMBER);
    }
    for k in [-1f32, 1.] {
        let side = Z * k;
        let slope = side * 1.44 - Y * 1.19;
        let n = unit(side * 1.19 + Y * 1.44);
        let center = p + Y * 5.51 + side * 1.44;
        g.cuboid(center, X * 3.75, n * 0.16, slope * k, ROOF, PLASTER);
        for j in 0..10 {
            let strip = center + slope * (-0.9 + 0.2 * j as f32) + n * 0.165;
            g.cuboid(strip, X * 3.78, n * 0.041, slope * 0.102 * k, shade(ROOF, r.range(0.98, 1.31)), PLASTER);
        }
        let apex = p + Y * 6.69 + X * 3.29 * k;
        g.tri_n(apex, apex - Y * 2.24 + Z * 2.42, apex - Y * 2.24 - Z * 2.42, CREAM, PLASTER, X * k);
        g.block(p + Y * 4.31 + side * 2.74, v3(3.86, 0.1, 0.11), WOOD, TIMBER);
        g.block(p + Y * 2.6 + X * 3.29 * k, v3(0.11, 1.97, 2.31), WOOD, TIMBER);
    }
    g.block(p + Y * 6.7, v3(3.93, 0.14, 0.134), WOOD, TIMBER);
    g.block(p + Y * 6.46 + X * 2.14 - Z * 0.52, v3(0.39, 1.57, 0.418), 0x804031, STONE);
    g.block(p + Y * 7.99 + X * 2.14 - Z * 0.52, v3(0.46, 0.14, 0.503), WOOD, STONE);
    let center = v3(1.35, 1.64, -2.49);
    g.rod(center - Z * 1.35, center + Z * 0.91, 0.222, 0.222, 10, IRON, METAL);
    for k in 0..18 {
        let (s, c) = (k as f32 * TAU / 18.).sin_cos();
        let (q, t) = (v3(c, s, 0.), v3(-s, c, 0.));
        for s in [-1f32, 1.] {
            let b = center + Z * 0.49 * s;
            g.cuboid(b + q * 1.775, q * 0.124, t * 0.323, Z * 0.09, BRIGHT, WHEEL);
            g.cuboid(b + q * 1.59, q * 0.08, t * 0.297, Z * 0.09, WOOD, WHEEL);
            if k % 2 == 0 { g.cuboid(b + q * 0.917, q * 0.86, t * 0.082, Z * 0.07, OAK, WHEEL); }
        }
        g.cuboid(center + q * 1.77, q * 0.196, t * 0.058, Z * 0.618, shade(OAK, r.range(0.8, 1.22)), WHEEL);
        g.rod(center + q * 1.756 + Z * 0.594, center + q * 1.756 + Z * 0.65, 0.056, 0.056, 5, IRON, WHEEL);
    }
    g.rod(center + Z * 0.42, center + Z * 0.74, 0.38, 0.38, 10, WOOD, WHEEL);
}
pub fn mill_glen(w: &mut World) -> Res {
    let revision = w.base.revision;
    let r = &mut RNG::new(73293);
    let study = w.base.study;
    if study {
        wheel_house(&mut w.props, r);
        let ground = v3(-5.6, w.height(-5.6, -11.5) - 0.21, -11.5);
        cottage(&mut w.props, ground, -0.27, 1.33, 0x673c3b, 0xe09d58);
    }
    for _ in 0..475 {
        let (x, z) = (r.range(-32., 32.), r.range(-39., 27.));
        if (x - w.path(z)).abs() < 5.84 && z > -9. { continue; }
        if x > -12. && x < 10.6 && z < 4. && z > -14. { continue; }
        let y = w.height(x, z);
        if y < 0.41 { continue; }
        let detail = (x.abs() < 11. && z > -16. && z < 18.) as i32;
        let base = v3(x, y, z);
        let evergreen = r.chance(0.31);
        let h = if evergreen { r.range(6.3, 12.) } else { r.range(5.59, 10.17) };
        let tree = w.tree(base, h, 0.43, 0.27);
        if evergreen { plant(tree, revision, treeparts::Species::Pine, r, base, h, 0x245354, detail); }
        else {
            let hue = [0x904029, 0xcd4421, 0xff782e, 0xf09723, 0xfdb42e, 0xc54d28][r.pick(6) as usize];
            plant(tree, revision, treeparts::Species::Maple, r, base, h, hue, detail);
        }
    }
    for pos in [v2(-3.81, 10.55), v2(2.82, 12.35), v2(5.38, 3.41), v2(-6.85, 4.21), v2(-8.78, -6.23), v2(7.75, -4.19), v2(-3.47, 17.5)] {
        if w.clearing(pos) { continue; }
        let base = up(pos, w.height(pos.x, pos.y));
        let h = r.range(6.76, 9.62);
        plant(w.tree(base, h, 0.434, 0.288), revision, treeparts::Species::Maple, r, base, h, if pos.x < 0. { 0xee9e25 } else { 0xe14b21 }, 2);
    }
    for _ in 0..335 {
        let x = r.range(-22., 22.);
        let side = if r.chance(0.5) { 1. } else { -1. };
        let z = w.brook(x) + side * r.range(1.48, 4.43);
        if x > -0.82 && x < 6.7 && z < 0. { continue; }
        if (x - w.path(z)).abs() < 1.39 && z > 0. { continue; }
        let h = w.height(x, z);
        let rad = r.range(0.16, 0.82);
        let tint = mix_color(0x614b46, 0x9e7854, r.f());
        rock(&mut w.props, revision, Rock::Granite, RIVER, r, v3(x, h, z), v3(rad, 0.92 * rad, 0.85 * rad), tint);
    }
    for j in 0..8 {
        let j = j as f32;
        let size = v3(r.range(0.43, 0.86), 0.42, 0.525);
        rock(&mut w.props, revision, Rock::Granite, RIVER, r, v3(-2.21 - 0.26 * j, -0.268, 1.41 - 0.817 * j), size, 0x917358);
    }
    for i in 0..3760 {
        let z = r.range(1., 19.);
        let x = w.path(z) + r.range(-4., 4.);
        let h = w.height(x, z);
        if h < 0.08 { continue; }
        let s = r.range(0.026, 0.09);
        let u = radial(r.f() * TAU) * s;
        let v = cross(u, Y) * 0.6;
        let c = mix_color(0xb83916, 0xffb70d, r.f());
        if study {
            let start = w.props.v.len();
            w.props.sprig(v3(x, h + 0.032, z), u, v, Y, c, FALLEN);
            w.anchor(start, v2(x, z))?;
            continue;
        }
        // Last season's growth is already detached. Give each curled
        // leaf a stable address in that cohort and its own material mass.
        let mut leaf = WoodChip { origin: specimen_id(0x5ea501, 1), uid: i as u32 + 1, foliage: true, settled: true, ..Default::default() };
        leaf.pose.origin = v3(x, h, z);
        botany::leaf(&mut leaf.shape, -1, -u * 1.29, -u, u, v, s * (0.081 + 0.129 * random2(i, 31, 1)), c, r.seed, treeparts::Species::Maple);
        let area: f32 = leaf.shape.v.chunks_exact(3).map(|t| 0.5 * length(cross(t[1].pos() - t[0].pos(), t[2].pos() - t[0].pos()))).sum();
        leaf.atoms = (0..leaf.shape.v.len() as i32 / 3).collect();
        leaf.milligrams = ((34000. * area).round() as i32).max(1);
        for v in &mut leaf.shape.v { v.attrs = FALLEN; }
        w.forest.debris.chips.push(leaf);
    }
    Ok(())
}
