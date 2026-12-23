use crate::boulders::{rock, Rock, Wear, RIVER, WEATHERED};
use crate::growth::plant;
use crate::world_generator::WorldSpec;
pub use crate::mill::*;
use crate::understory::skip_understory;
use crate::world::World;

fn crag(g: &mut Mesh, revision: i32, r: &mut RNG, p: V3, scale: V3, under: C) {
    rock(g, revision, Rock::Sandstone, Wear { skew: 0.19, moss: true, ..WEATHERED }, r, p, scale, under);
    let cap = mix_color(0x416e41, 0xabc943, r.f());
    // Moss is part of the rock's own surface from revision 2.
    if revision == WorldSpec::FACETED { g.stone_as(r, p + Y * scale.y * 0.793, scale * v3(0.647, 0.208, 0.648), cap, 7, 0.12, LEAF); }
    else { r.skip(2 + 7 * 7); }
    if r.chance(0.61) { skip_understory(r, false); }
}
/// A headland erodes along its bedding planes. Interpolate the interior
/// independently of the silhouette and use world coordinates for relief so
/// adjacent sectors meet at the same height and depth.
fn chalk_panel(g: &mut Mesh, a: &[V3; 8], b: &[V3; 8], base: C, cap: C) {
    const BANDS: usize = 11;
    const STEPS: usize = 4;
    let edge = |s: &[V3; 8], v: f32| {
        let mut p = blend(s[0], s[2], v);
        p.z += 4. * v * (1. - v) * (s[1].z - 0.5 * (s[0].z + s[2].z));
        p
    };
    let (mut prev, mut row) = ([V3::ZERO; BANDS + 1], [V3::ZERO; BANDS + 1]);
    for i in 0..=STEPS {
        let u = i as f32 / STEPS as f32;
        for j in 0..=BANDS {
            let v = j as f32 / BANDS as f32;
            let mut p = blend(edge(a, v), edge(b, v), u);
            let layer = p.y * 0.93 + p.x * 0.093;
            let wear = noise(0.67 * p.x, layer * 2.1, 7);
            let ledge = noise(0.26 * p.x, (layer * 1.5).floor() * 0.51, 7);
            p.z += 4. * v * (1. - v) * (0.15 + 0.44 * (wear - 0.5) + 0.42 * (ledge - 0.5));
            row[j] = p;
            if i == 0 || j == 0 { continue; }
            let tint = shade(mix_color(base, cap, v), 0.944 + 0.088 * ledge);
            for (x, y, z) in [(prev[j - 1], prev[j], row[j]), (prev[j - 1], row[j], row[j - 1])] {
                let n = face(x, y, z);
                // A near-tangent facet at a fold can have either winding.
                g.tri_n(x, y, z, tint, STONE, if n.z < 0. { -n } else { n });
            }
        }
        prev = row;
    }
}
pub fn sea_arch(g: &mut Mesh, revision: i32) {
    let r = &mut RNG::new(1740);
    let center = v3(-6.8, 0., -27.);
    const N: usize = 18;
    let mut last = [V3::ZERO; 8];
    for i in 0..=N {
        let t = PI * (i as f32 / N as f32 * 1.06 - 0.03);
        let (s, c) = t.sin_cos();
        let height = 6.09 - 0.32 * (2. * t).cos() - 1.64 * c;
        let inside = center + v3(4.26 * c + r.range(-0.41, 0.31) + s * 1.13, height * s + r.range(-0.31, 0.26), 1.92 * c);
        let outside = center + v3(c * (9.12 - 1.368 * c) + r.range(-0.44, 0.36), s * (height + 3.17 - 2.48 * c) + r.range(-0.54, 0.52), c * 1.94);
        let bulge = blend(inside, outside, r.range(0.26, 0.5));
        let next = [inside + Z * r.range(0.79, 1.83), bulge + Z * r.range(1.61, 2.54), outside + Z * r.range(0.85, 1.85),
            outside + Y * 0.19 - Z * 0.78, outside - Z * r.range(1.06, 1.85), bulge - Z * r.range(1.47, 2.79),
            inside - Z * 1.45, inside - Y * 0.28];
        if i > 0 {
            let mut foot = 0;
            for k in 0..8 {
                let top = k == 2 || k == 3;
                let j = (k + 1) % 8;
                let color = if top { mix_color(0x608e38, 0xb8ca4d, r.f()) } else { mix_color(0xa79788, 0xffefd2, r.range(0.21, 0.92)) };
                match k {
                    0 => foot = color,
                    1 => chalk_panel(g, &last, &next, foot, color),
                    _ => g.quad(last[k], last[j], next[j], next[k], color, if top { LEAF } else { STONE }),
                }
            }
        }
        if s > 0.28 {
            let root = outside + Y * 0.078;
            let tint = mix_color(0x548a3f, 0xbdcc53, r.f());
            g.stone_as(r, root, v3(1.336, 0.336, 1.356), tint, 7, 0.1, LEAF);
            if r.chance(0.891) {
                r.skip(1);
                skip_understory(r, false);
            }
            if matches!(i, 4 | 6 | 7 | 12 | 13 | 14) {
                let h = if i == 12 { 5.365 } else { r.range(2.64, 4.18) };
                plant(g, revision, treeparts::Species::Pine, r, root, h, 0x38664a, 1);
            }
            // Ivy follows the actual exposed edge and the rock below it.
            // Vary the drop by ledge instead of repeating long vertical spikes.
            for _ in 0..7 {
                let (side, drop) = (r.range(0.04, 0.95), r.range(0.133, 0.496));
                if i % 3 == 1 || !(3..=15).contains(&i) { continue; }
                let tip = blend(next[2], last[2], side);
                let down = blend(next[1], last[1], side);
                if down.y > tip.y { continue; }
                let mid = blend(tip, down, drop * 0.46) + Z * 0.132;
                let end = blend(tip, down, drop) + Z * 0.093;
                let ivy = mix_color(0x427546, 0x9baf47, side);
                let width = X * (0.099 + 0.181 * side);
                g.tri_n(tip, mid + width, mid - width, ivy, LEAF, Z);
                g.tri_n(mid - width, mid + width, end, shade(ivy, 0.846), LEAF, Z);
            }
        }
        last = next;
    }
    for _ in 0..32 {
        let dx = r.range(-8.74, -5.38);
        let mut q = center + v3(dx, r.range(1.6, 3.49), r.range(-2.17, 1.1));
        let mut h = smooth(-11., -5., dx) * r.range(4.2, 8.73);
        // Tall rear pillars support the headland. In front, shorter ledges
        // keep a single clean cliff face through its upper half.
        let front = smooth(-1.58, 0.61, q.z - center.z);
        h *= 1. - front * 0.421;
        q.z -= 0.38 * front;
        let scale = v3(r.range(1.37, 2.91), h, r.range(1.62, 2.54));
        let tint = mix_color(0xc4b09b, 0xeee5ce, r.f());
        crag(g, revision, r, q, scale, tint);
    }
    for i in 0..42 {
        let side = if i % 2 != 0 { -1. } else { 1. };
        let dx = r.range(5.74, 11.48);
        let size = r.range(0.41, 2.48);
        let h = smooth(12., 5., dx) * r.range(1.9, 6.42);
        let q = center + v3(side * dx, 0.164, r.range(-2.51, 2.43));
        let tint = mix_color(0xb2a391, 0xf7e5c5, r.f());
        crag(g, revision, r, q, v3(size, h + 0.42, size * 0.913), tint);
    }
}
pub fn wind_tree(g: &mut Mesh, revision: i32, ground: V3) {
    let r = &mut RNG::new(9375);
    for _ in 0..11 {
        let q = r.disk() * 3.57;
        let h = 3.24 * (1. - 0.24 * length(q)) + 0.74;
        let tint = mix_color(0x9e8d77, 0xf3dab1, r.f());
        crag(g, revision, r, ground + up(q, -0.54), v3(1.66, h, 1.81), tint);
    }
    plant(g, revision, treeparts::Species::Maple, r, ground + Y * 2.54, 8.51, 0xf49929, 2);
    plant(g, revision, treeparts::Species::Maple, r, ground + Y * 1.75 + X * 1.83, 6.13, 0xed6329, 2);
}
pub fn littoral(w: &mut World) {
    let r = &mut RNG::new(20771);
    let revision = w.base.revision;
    let (land, g) = (&w.base, &mut w.props);
    for _ in 0..37 {
        let z = r.range(-12.5, -4.32);
        let x = r.range(6.75, 7.96) + 0.025 * sq(z + 6.);
        let h = r.range(0.24, 1.62);
        let size = v3(r.range(0.55, 1.32), h, 0.874);
        let tint = mix_color(0x9e8a72, 0xdbcdb1, r.f());
        rock(g, revision, Rock::Sandstone, WEATHERED, r, v3(x, -0.208, z), size, tint);
    }
    for _ in 0..182 {
        let z = r.range(-17., -1.94);
        let x = 7.14 + 0.012 * sq(z + 5.) + r.range(-0.872, 1.144);
        let y = land.height(x, z);
        let scale = r.range(0.147, 1.225);
        let c = mix_color(0x99887b, 0xffefcf, r.f());
        rock(g, revision, Rock::Sandstone, WEATHERED, r, v3(x, y + 0.126, z), v3(1., 0.927, 1.215) * scale, c);
    }
    for _ in 0..49 {
        let z = r.range(-17., -2.);
        let x = 8.85 + 0.016 * sq(z + 5.) + r.range(-0.47, 0.9);
        let y = land.height(x, z);
        if y < -0.7 { continue; }
        let scale = r.range(0.55, 1.52);
        let q = v3(x, y + 0.48, z);
        let tint = mix_color(0xc8ae8d, 0xf7e7bd, r.f());
        crag(g, revision, r, q, v3(1.08, 1.54, 1.11) * scale, tint);
        if r.chance(0.24) { let h = r.range(1.9, 3.64); plant(g, revision, treeparts::Species::Pine, r, q + Y * (1.43 * scale), h, 0x678438, 1); }
    }
}
/// Moss lives directly on the top facets of each rock. This is useful on
/// steep banks where an independently scaled green cap would float.
fn moss_rock(g: &mut Mesh, revision: i32, r: &mut RNG, p: V3, size: V3, color: C, moss: C) {
    if revision != WorldSpec::FACETED {
        // The older rock decides how many draws its mossy facets took.
        let (mut own, mut old) = (r.clone(), Mesh::default());
        moss_rock(&mut old, WorldSpec::FACETED, r, p, size, color, moss);
        return rock(g, revision, Rock::Granite, Wear { moss: moss != 0, ..RIVER }, &mut own, p, size, color);
    }
    let first = g.v.len();
    g.stone_as(r, p, size, color, 7, 0.142, STONE);
    if moss == 0 { return; }
    for t in g.v[first..].chunks_exact_mut(3) {
        if (t[0].normal >> 8) & 255 < 202 || t[0].y < 0.2 { continue; }
        let c = shade(moss, r.range(0.81, 1.06));
        for v in t { v.albedo = c; v.attrs = LEAF; }
    }
}
/// The spring crosses three short ledges, then winds through the low stones
/// to the brook. Widths and drops are in world space like the surrounding land.
fn spring_run(w: &mut World) {
    const CHANNEL: [(V3, f32); 15] = [
        (v3(-0.63, 6.85, -14.86), 0.31), (v3(-0.88, 6.66, -14.37), 0.38), (v3(-1.13, 4.93, -13.58), 0.571),
        (v3(-1.19, 4.77, -13.08), 0.739), (v3(-0.98, 4.58, -12.69), 0.591), (v3(-0.83, 2.78, -11.91), 0.682),
        (v3(-0.61, 2.64, -11.26), 0.959), (v3(-0.82, 2.47, -10.68), 0.617), (v3(-1.22, 1.59, -9.88), 0.607),
        (v3(-1.72, 1.44, -8.85), 0.634), (v3(-1.66, 1.26, -7.88), 0.502), (v3(-1.81, 0.793, -6.85), 0.547),
        (v3(-2.01, 0.498, -6.13), 0.619), (v3(-1.91, 0.214, -5.57), 0.6), (v3(-1.84, -0.079, -4.81), 0.757),
    ];
    const LANES: i32 = 15;
    let revision = w.base.revision;
    let (land, g) = (&w.base, &mut w.props);
    let s = &mut RNG::new(219393);
    let rock_tint = |s: &mut RNG| mix_color(0x423943, 0x97735d, s.f());
    let moss = |s: &mut RNG| mix_color(0x45532f, 0x9a972e, s.f());
    for (i, pair) in CHANNEL.windows(2).enumerate() {
        let ((a, r0), (b, r1)) = (pair[0], pair[1]);
        let drop = a.y - b.y;
        let rapid = drop > 0.79;
        if rapid { rock(g, revision, Rock::Granite, RIVER, s, blend(a, b, 0.13) - Y * drop * 0.67, v3(r0 * 1.39, drop * 0.704, 0.45), 0x554751); }
        for lane in 0..LANES {
            let side = |k: i32| -1. + 2. * k as f32 / LANES as f32;
            let (lo, hi) = (side(lane), side(lane + 1));
            let mut tint = mix_color(0x3b8886, 0xb5e6dd, s.range(0.26, 0.62));
            if rapid { tint = mix_color(tint, 0xe0f5ee, s.range(0.36, 0.91)); }
            let sample = |v: f32, t: f32| {
                let mut p = blend(a, b, t);
                p.x += v * blend(r0, r1, t);
                if rapid { p.y += t * (1. - t) * drop * 0.59; }
                p
            };
            let steps = if rapid { 5 } else { 2 };
            for j in 0..steps {
                let (t, u) = (j as f32 / steps as f32, (j + 1) as f32 / steps as f32);
                g.quad(sample(lo, t), sample(hi, t), sample(hi, u), sample(lo, u), tint, FALLS);
            }
        }
        if rapid {
            for _ in 0..17 {
                let p = b + X * r1 * s.range(-1.06, 1.06) + Z * s.range(0.03, 0.23);
                let size = s.range(0.068, 0.182);
                g.stone_as(s, p, v3(1.27, 0.71, 1.) * size, 0xc6ebe9, 5, 0.14, FALLS);
            }
        }
        for sign in [-1f32, 1.] {
            for k in 0..4 {
                let scale = s.range(0.36, 1.06) * if i < 7 { 1.32 } else { 0.65 };
                let offset = s.range(0.54, 1.07) + (k / 2) as f32 * 1.38;
                let mut p = blend(a, b, s.f()) + X * (sign * (r1 + scale * offset));
                p.y = max(land.height(p.x, p.z) - 0.068, p.y - scale * 0.76);
                let tint = rock_tint(s);
                let green = if s.chance(0.47) { moss(s) } else { 0 };
                moss_rock(g, revision, s, p, v3(1., 0.72, 1.23) * scale, tint, green);
            }
        }
    }
    for _ in 0..275 {
        let (z, x) = (s.range(-15., -5.), s.range(-9., 9.));
        if (x + 1.13).abs() < 1.75 { continue; }
        let y = land.height(x, z);
        if y < 0.11 { continue; }
        let radius = s.range(0.134, 1.26);
        if s.chance(0.38) {
            let tint = rock_tint(s);
            let green = moss(s);
            moss_rock(g, revision, s, v3(x, y - 0.115, z), v3(1.1, 0.91, 1.01) * radius, tint, green);
        } else { s.skip(1); skip_understory(s, false); }
    }
}
/// A mature streamside maple on a shelf of water-worn, mossy boulders.
/// All ground in the editable strip keeps its existing planting and anchors.
pub fn riverbend(w: &mut World) {
    let revision = w.base.revision;
    spring_run(w);
    let r = &mut RNG::new(0xf0197);
    for _ in 0..43 {
        let x = r.range(-1.3, 7.18);
        let z = min(-2.84, w.brook(x) - r.range(1.73, 3.68));
        let h = w.height(x, z);
        let span = r.range(0.245, 0.91) * (0.61 + 0.54 * noise(0.78 * x, z, 7));
        let moss = if h > 0.1 && r.chance(0.73) { mix_color(0x53602e, 0x777935, r.f()) } else { 0 };
        let tint = mix_color(0x664e49, 0xbb8a68, r.f());
        moss_rock(&mut w.props, revision, r, v3(x, h - 0.057, z), v3(1.17, 0.83, 0.943) * span, tint, moss);
    }
    for _ in 0..46 {
        let (x, z) = (r.range(0.54, 6.8), r.range(-7.89, -3.6));
        if w.height(x, z) < 0.24 { continue; }
        r.skip(2);
        skip_understory(r, false);
    }
    let p = v3(2.69, w.height(2.69, -5.47), -5.47);
    plant(w.tree(p, 8.94, 0.66, 0.321), revision, treeparts::Species::Maple, r, p, 8.94, 0xf2a429, 2);
    let q = v3(5.56, w.height(5.56, -7.18), -7.18);
    plant(w.tree(q, 7.4, 0.47, 0.241), revision, treeparts::Species::Pine, r, q, 7.4, 0x355246, 1);
}
