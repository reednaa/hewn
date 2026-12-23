pub use crate::leaf_geometry::*;

/// Each canopy consists of separate leaves, with air between them. A
/// branch carries its actual attachments when it breaks or enters a roof.
/// The crown has a private stream so changing leaf density cannot move the
/// next tree or alter this tree's woody growth.
#[allow(clippy::too_many_arguments)]
pub fn crown(g: &mut Mesh, growth: &mut RNG, p: V3, rad: V3, color: C, sprays: i32, detail: i32, out: V3, parent: i32, joint: V3) {
    let mut r = RNG::new(hash32(growth.seed ^ 0x28647a6));
    growth.skip((2 + 7 * detail + 9 * sprays) as u32);
    let pine = length_squared(out) > 0.01;
    let count = match sprays { ..=4 => 11, ..=13 => 18, ..=27 => 24, _ => 32 };
    let turn = r.f() * TAU;
    let size = length(rad) * 0.57735;
    for i in 0..count {
        let angle = turn + 2.3999632 * i as f32 + r.range(-0.24, 0.24);
        let n = radial(angle);
        let h = blend(if pine { -0.66 } else { -0.74 }, if pine { 0.64 } else { 1. }, (i as f32 + r.f()) / count as f32);
        let mut dir = n * (1. - h * h).sqrt() + Y * h;
        if pine { dir += out * 0.235 - Y * 0.12; }
        let end = p + dir * rad * r.range(0.78, 1.22);
        let side = unit(cross(n, Y) + Y * r.range(-0.64, 0.64));
        let mut width = size * if pine { r.range(0.064, 0.145) } else { r.range(0.132, 0.247) };
        let mut span = if pine { r.range(0.59, 0.89) } else { r.range(0.43, 0.71) };
        if sprays <= 4 { width *= 1.42; span *= 1.17; }
        let mut attach = joint;
        if pine && g.tree_id != 0 && parent >= 0 {
            let limb = &g.limbs[parent as usize];
            if matches!(limb.role, TreeRole::Branch | TreeRole::Extension) {
                let reach = min(0.49, 0.64 * size / max(0.04, distance(limb.a, limb.b)));
                attach = blend(joint, limb.a, reach * random2(i, 73, r.seed));
            }
        }
        let start = blend(attach, end, 1. - min(0.96, span)) + Y * (size * r.range(0.032, 0.16));
        let brightness = r.range(0.82, 1.18) + 0.206 * h;
        let curl = width * r.range(0.21, 0.57);
        botany::leaf(g, parent, attach, start, end, side * width, curl, shade(color, brightness), r.seed, if pine { treeparts::Species::Pine } else { treeparts::Species::Maple });
    }
}
pub fn pine(g: &mut Mesh, r: &mut RNG, base: V3, h: f32, c: C, quality: i32) {
    use treeparts::{rod, Species};
    let dir = radial(r.range(0., 1.45));
    let bark = shade(0x76503c, r.range(0.72, 1.1));
    let width = h * r.range(0.025, 0.039);
    let elbow = base + Y * h * 0.48 + dir * (0.035 * h);
    let peak = base + Y * h + dir * (0.121 * h);
    let lower = rod(g, -1, TreeRole::Trunk, base - Y * width * 2.7, elbow, width * 1.32, width * 0.81, 7, bark, Species::Pine);
    let upper = rod(g, lower, TreeRole::Trunk, elbow, peak, width * 0.88, width * 0.05, 6, bark, Species::Pine);
    if quality > 1 {
        // Even the lowest reachable felling cut must leave all roots
        // attached to the stump. Establish that junction while growing.
        let collar = base + Y * min(0.30, width * 1.3);
        for i in 0..6 {
            let n = radial(i as f32 * 1.05 + r.range(-0.25, 0.25));
            rod(g, lower, TreeRole::Root, collar, base + (n * r.range(2., 4.) - Y * 0.8) * width, width * 0.84, 0.01, 5, bark, Species::Pine);
        }
    }
    let angle = r.f() * TAU;
    let count = [6, 10, 16][quality as usize];
    for i in 0..count {
        let f = i as f32 / count as f32;
        let n = radial(angle + i as f32 * 2.4);
        let a = blend(elbow, peak, f * 0.9 - 0.12);
        let len = h * (1. - 0.51 * f) * r.range(0.151, 0.257);
        let b = a + n * len + Y * (h * r.range(0.015, 0.061));
        let sprout = blend(a, b, 0.53);
        let bud = blend(a, b, 0.89) + Y * h * 0.028;
        let trunk = if a.y < elbow.y { lower } else { upper };
        let (limb, end);
        if quality > 0 {
            limb = rod(g, trunk, TreeRole::Branch, a, sprout, width * (0.42 - 0.19 * f), width * 0.207, 5, bark, Species::Pine);
            end = rod(g, limb, TreeRole::Extension, sprout, bud, width * 0.223, width * 0.04, 4, bark, Species::Pine);
        } else {
            limb = rod(g, trunk, TreeRole::Branch, a, bud, width * 0.51, 0., 3, bark, Species::Pine);
            end = limb;
        }
        let size = r.range(0.09, 0.151) * h * (1. - 0.31 * f);
        let leaf = shade(c, r.range(0.82, 1.06) * (0.78 + f * 0.41));
        let rad = v3(size, size * r.range(0.54, 0.92), size);
        crown(g, r, bud, rad, leaf, [1, 12, 36][quality as usize], 6, n, end, bud);
        if quality > 1 {
            for j in 0..3 {
                let pos = sprout + radial(angle + (2 * j) as f32 + f) * size * 0.57 + Y * 0.024 * h;
                let tint = shade(leaf, r.range(0.87, 1.11));
                crown(g, r, pos, v3(0.745, 0.48, 0.73) * size, tint, 12, 5, n, limb, sprout);
            }
        }
    }
    crown(g, r, peak, v3(0.114, 0.123, 0.114) * h, shade(c, 1.19), if quality > 0 { 32 } else { 4 }, 6, dir, upper, peak);
}
