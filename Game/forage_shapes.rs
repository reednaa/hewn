pub use crate::shaping::*;
pub use crate::tree_parts::*;

pub mod forage {
use super::*;

/// A loose spray still belongs to the twig where it grew. Alternating leaf
/// angles leave gaps in a single bough and overlap in a woven windbreak.
#[allow(clippy::too_many_arguments)]
fn spray(m: &mut Mesh, parent: i32, root: V3, tip: V3, side: f32, spread: f32, tint: C, r: &mut RNG) {
    for j in 0..7 {
        let front = if j & 1 != 0 { -1f32 } else { 1. };
        let extent = r.range(0.77, 1.22) * spread;
        let q = blend(root, tip, 0.12 + 0.14 * j as f32);
        let d = v3(side * r.range(0.084, 0.19), front * r.range(0.109, 0.215), r.range(0.033, 0.128)) * extent;
        let v = unit(v3(d.y, -d.x, r.range(-0.065, 0.065))) * extent * r.range(0.048, 0.084);
        let edge = q + d;
        let mid = q + d * 0.46;
        let peak = mid + Z * 0.029 * extent;
        let first = m.v.len();
        let c = shade(tint, r.range(0.83, 1.19));
        m.tri(q, mid - v, peak, c, LEAF);
        m.tri(peak, mid - v, edge, shade(c, 1.09), LEAF);
        m.tri(q, peak, mid + v, shade(c, 0.79), LEAF);
        m.tri(peak, edge, mid + v, shade(c, 0.91), LEAF);
        treeparts::foliage(m, parent, q, first);
    }
}

/// These routines run at world creation only. The result, including every
/// vertex and every limb, travels with the material for its entire lifetime.
pub fn wood(a: &mut Artifact, r: &mut RNG, starter: bool, slot: i32) {
    let pole = a.item == Item::Log;
    let shoot = !pole && slot == if starter { 3 } else { 0 };
    let mut length = if pole { r.range(2.62, 3.78) } else { r.range(0.554, 0.904) };
    let mut diameter = if pole { r.range(0.065, 0.078) } else { r.range(0.022, 0.044) };
    let mut bend = if pole { r.range(-0.098, 0.098) } else { r.range(-0.014, 0.014) };
    if !pole && starter {
        // A stout handle, a pair of supple shoots, and a slim straight stem.
        // Their geometry, grain and measurements still vary with the plant.
        let base = match slot { 0 => 0.041, 3 => 0.025, _ => 0.033 };
        diameter = base * r.range(0.944, 1.056);
        length = match slot { 0 => 0.594, 3 => 0.746, _ => 0.686 } * r.range(0.957, 1.043);
        if !shoot { bend *= 0.56; }
    } else if shoot { diameter = r.range(0.022, 0.032); }
    if shoot { bend *= 0.19; }
    let m = &mut a.shape;
    treeparts::record(m, a.id);
    let sections = if pole { 8 } else { 4 };
    let taper = r.range(0.12, 0.264);
    let radius = |t: f32| diameter * 0.5 * (1. + taper * (1. - 2. * t));
    let center = |t: f32| v3(bend * (PI * t).sin(), length * (t - 0.5), bend * 0.31 * (TAU * t).sin());
    let bark = if pole { mix_color(0x6e3821, 0x99522c, r.f()) } else { mix_color(0x844221, 0xbf783e, r.f()) };
    for i in 0..sections {
        let (u, v) = (i as f32 / sections as f32, (i + 1) as f32 / sections as f32);
        let role = if pole { TreeRole::Trunk } else if i != 0 { TreeRole::Extension } else { TreeRole::Branch };
        treeparts::rod(m, i - 1, role, center(u), center(v), radius(u), radius(v), if pole { 8 } else { 6 }, shade(bark, r.range(0.88, 1.15)), treeparts::Species::Hazel);
    }
    // Colour at both fractures and several remaining bark fibres.
    for side in [0, 1] {
        let parent = if side != 0 { sections - 1 } else { 0 };
        let p = center(side as f32);
        let l = &m.limbs[parent as usize];
        let d = unit(l.b - l.a) * if side != 0 { 1f32 } else { -1. };
        let rad = radius(side as f32);
        let first = m.v.len();
        m.rod(p - d * 0.003, p + d * 0.003, rad, rad * 0.94, 7, 0xefbd72, HANDLE);
        if pole {
            m.rod(p + d * 0.002, p + d * 0.005, rad * 0.67, rad * 0.61, 6, 0xca713c, HANDLE);
            m.rod(p + d * 0.004, p + d * 0.007, rad * 0.46, rad * 0.41, 6, 0xffc46d, HANDLE);
        }
        treeparts::foliage(m, parent, p, first);
    }
    let shoots = if pole { r.pick(4) + 9 } else { r.pick(2) + 1 };
    let mut leaves = RNG::new(hash32(a.seed ^ 0x193baa31));
    let spread = leaves.range(0.79, 1.55);
    let tint = mix_color(0x6f8538, 0xd88b33, leaves.f());
    for i in 0..shoots {
        let t = (i as f32 + r.range(0.29, 0.79)) / shoots as f32;
        let parent = min(sections - 1, (t * sections as f32) as i32);
        let limb = m.limbs[parent as usize];
        let p = blend(limb.a, limb.b, t * sections as f32 - parent as f32);
        let side = if i & 1 != 0 { 1f32 } else { -1. };
        let mut span = if pole { r.range(0.127, 0.328) } else { r.range(0.043, 0.119) };
        if shoot { span *= 0.26; }
        let rise = if shoot { r.range(0.011, 0.033) } else { r.range(0.05, 0.142) };
        let tip = p + v3(side * span, rise, span * r.range(0.23, 0.977));
        let rad = radius(t) * r.range(0.195, 0.407);
        let branch = treeparts::rod(m, parent, TreeRole::Branch, p, tip, rad, rad * 0.41, 5, shade(bark, 0.85), treeparts::Species::Hazel);
        if pole {
            let fork = tip + v3(side * span * 0.264, 0.11, span * 0.39);
            treeparts::rod(m, branch, TreeRole::Branch, tip, fork, rad * 0.41, 0.001, 4, shade(bark, 0.73), treeparts::Species::Hazel);
            let branch_tint = mix_color(tint, 0xbba53d, leaves.range(0.03, 0.45));
            spray(m, branch, p, tip, side, spread, branch_tint, &mut leaves);
        }
    }
    // Dry, partly weathered wood has a lower bulk density than a living stem.
    // Measure each tapered segment and retain its grams in the cut topology.
    let density = r.range(218., 271.);
    for limb in &mut m.limbs {
        if pole && limb.role != TreeRole::Foliage {
            limb.grams = max(1, (treeparts::volume(limb) * density * 1000.).round() as i64) as u32;
        }
        a.grams += limb.grams as i32;
    }
    let measure = treeparts::measure(m);
    a.length = measure.length;
    a.diameter = measure.diameter;
    a.curve = measure.curve;
    a.flex = saturate((length / diameter - 5.) / 24.) * r.range(0.73, 0.98);
}

pub fn chert(a: &mut Artifact, r: &mut RNG, embedded: bool) {
    let length = r.range(0.097, 0.134) * if embedded { 1.25 } else { 1. };
    let radius = length * r.range(0.287, 0.367);
    let (mut foot, mut dark, mut band, mut top) = ([V3::ZERO; 7], [V3::ZERO; 7], [V3::ZERO; 7], [V3::ZERO; 7]);
    let tilt = radial(r.f() * TAU);
    let peak = (Y * 0.5 + tilt * 0.08) * length;
    let tint = mix_color(0x344052, 0x627c96, r.f());
    for k in 0..7 {
        let angle = (k as f32 + r.range(-0.13, 0.13)) * TAU / 7.;
        let mut d = radial(angle) * r.range(0.91, 1.09);
        d.z *= 0.79;
        let cut = (-0.11 + 0.148 * dot(d, tilt)) * length;
        foot[k] = d * (radius * 0.59) - Y * length * 0.378;
        dark[k] = d * radius + Y * cut;
        band[k] = d * (radius * 0.976) + Y * (cut + length * r.range(0.116, 0.173));
        top[k] = d * (radius * r.range(0.63, 0.817)) + Y * (length * 0.367 + cut * 0.19);
    }
    let g = &mut a.shape;
    for k in 0..7 {
        let l = (k + 1) % 7;
        g.quad(foot[k], dark[k], dark[l], foot[l], shade(tint, 0.69), STONE);
        g.quad(dark[k], band[k], band[l], dark[l], 0xfde6ba, STONE);
        g.quad(band[k], top[k], top[l], band[l], tint, STONE);
        g.tri(peak, top[l], top[k], shade(tint, if k & 1 != 0 { 1.28 } else { 1.07 }), STONE);
        g.tri(-Y * length * 0.5, foot[k], foot[l], tint, STONE);
    }
    let size = shaping::bounds(g).size();
    a.length = size.y;
    a.diameter = max(size.x, size.z);
    a.grams = (shaping::volume_estimate(g) * r.range(2420., 2610.) as f64 * 1000.).round() as i32;
}

/// Start from the saved stone's own seed. Valley sites and cluster ranks
/// stay stable even when a particular cobble is much larger than its neighbours.
pub fn loose_stone(id: u64, slot: i32, water: bool) -> ArtifactRef { cobble(id, slot, water, None) }
/// A field stone set in the soil, `size` metres long. The river or the frost
/// has rounded it, so it shows its rock rather than a broken face.
pub fn field_stone(id: u64, size: f32, rock: u32) -> ArtifactRef {
    let mut stone = cobble(id, 0, true, Some(size));
    let a = std::sync::Arc::make_mut(&mut stone);
    let old: Vec<(V3, V3)> = a.shape.v.iter().map(|v| (v.pos(), v.normal_vector())).collect();
    for v in &mut a.shape.v {
        let p = v.pos();
        let n = old.iter().filter(|o| distance_squared(o.0, p) < 1.0e-9).fold(V3::ZERO, |n, o| n + o.1);
        v.normal = Vertex::encode(unit(n));
        v.albedo = v.albedo & 0xffffff | (rock + 1) << 24;
    }
    stone
}
fn cobble(id: u64, slot: i32, water: bool, size: Option<f32>) -> ArtifactRef {
    let mut stone = grow(Item::Stone, id, slot, false, false);
    let a = std::sync::Arc::make_mut(&mut stone);
    let mut r = RNG::new(hash32(a.seed ^ 0x16b59ac3));
    let length = match r.pick(100) {
        0..=17 => r.range(0.014, 0.056),
        18..=39 => r.range(0.056, 0.093),
        40..=86 => r.range(0.093, 0.152),
        87..=97 => r.range(0.152, 0.204),
        _ => r.range(0.204, 0.32),
    };
    let scale = size.unwrap_or(length) / a.length;
    let wide = r.range(0.74, 1.24);
    let flat = if water { r.range(0.54, 0.92) } else { r.range(0.69, 1.14) };
    let shear = r.range(-0.15, 0.15);
    let tint = [0x454950, 0x857567, 0x56606a, 0x888982, 0x434850, 0x927762][r.pick(6) as usize];
    let vein = if r.chance(0.26) { 0.52 } else { 0.06 };
    for t in a.shape.v.chunks_exact_mut(3) {
        for v in t.iter_mut() {
            let rounding = if water { 1. + 1.28 * sq(v.y / a.length) } else { 1. };
            v.x = (v.x * wide * rounding + shear * v.y) * scale;
            v.z *= flat * scale * rounding;
            v.y *= scale;
            v.albedo = mix_color(tint, v.albedo, if v.albedo == 0xfde6ba { vein } else { 0.32 });
        }
        let n = unit(cross(t[1].pos() - t[0].pos(), t[2].pos() - t[0].pos()));
        for v in t { v.normal = Vertex::encode(n); }
    }
    let size = shaping::bounds(&a.shape).size();
    a.length = size.y;
    a.diameter = max(size.x, size.z);
    a.set_mass((shaping::volume_estimate(&a.shape) * 2.53e9).round() as i64);
    stone
}

pub fn flax(a: &mut Artifact, r: &mut RNG) {
    let h = r.range(0.564, 0.912);
    let radius = r.range(0.006, 0.0084);
    a.diameter = 2. * radius;
    a.length = h;
    a.flex = r.range(0.76, 0.974);
    a.curve = r.range(-0.012, 0.012);
    let curve = a.curve;
    let m = &mut a.shape;
    let stem = |t: f32| v3(curve * (PI * t).sin(), h * (t - 0.5), 0.);
    let straw = if r.chance(0.59) { 0xffcd57 } else { 0xeaad39 };
    for i in 0..4 {
        let i = i as f32;
        m.rod(stem(i * 0.25), stem((i + 1.) * 0.25), radius * (1. - 0.086 * i), radius * (0.914 - 0.086 * i), 4, straw, GRASS);
    }
    for j in 0..5 {
        let d = radial(j as f32 * 2.021);
        let base = stem(0.062 + 0.13 * j as f32);
        let tip = base + (d + Y * 1.46) * r.range(0.077, 0.127);
        let w = cross(Y, d) * 0.021;
        let mid = blend(base, tip, 0.388) + Y * 0.041;
        let hue = if j & 1 != 0 { 0x99b450 } else { 0x71a260 };
        m.tri_n(base, mid + w, mid - w, hue, GRASS, unit(Y - d));
        m.tri_n(tip, mid - w, mid + w, hue, GRASS, unit(Y + d));
    }
    let b = stem(1.);
    if a.seed % 4 != 3 {
        let n = unit(Y + X * 0.313);
        let tangent = cross(n, Z);
        for j in 0..5 {
            let angle = j as f32 * TAU / 5.;
            let tip = tangent * angle.cos() + Z * angle.sin();
            let w = cross(tip, n) * 0.035;
            let edge = b + tip * 0.061 + n * 0.009;
            let peak = edge + tip * 0.021 + n * 0.013;
            m.tri_n(b, edge + w, peak, if j & 1 != 0 { 0x68cafe } else { 0x4897ff }, PETAL, n);
            m.tri_n(b, peak, edge - w, if j & 1 != 0 { 0xacebff } else { 0x83d7ff }, PETAL, n);
        }
        m.sprig(b + n * 0.011, Z * 0.022, tangent * 0.022, n, 0xffea67, PETAL);
    } else { m.rod(b, b + Y * 0.076, 0.021, 0.005, 5, 0xffce65, GRASS); }
    // Hollow stalk plus attached leaves and blossom.
    a.grams = max(3, ((PI * radius * radius * h) as f64 * 154000. + shaping::area(m) * 24.).round() as i32);
}

/// A tall hollow cane from the edge of still water. Longer than flax, and stiff.
pub fn reed(id: u64, slot: i32) -> ArtifactRef {
    cane(id, slot, |a, r| {
        let (h, radius) = (r.range(1.05, 1.62), r.range(0.0042, 0.0062));
        (a.length, a.diameter, a.flex, a.curve) = (h, 2. * radius, r.range(0.55, 0.75), r.range(-0.03, 0.03));
        let curve = a.curve;
        let stem = |t: f32| v3(curve * (PI * t).sin(), h * (t - 0.5), 0.);
        let straw = mix_color(0xb7a455, 0x7f9348, r.f());
        for i in 0..4 { let i = i as f32; a.shape.rod(stem(i * 0.25), stem((i + 1.) * 0.25), radius * (1. - 0.1 * i), radius * (0.9 - 0.1 * i), 4, straw, GRASS); }
        for j in 0..4 {
            let d = radial(j as f32 * 2.4 + r.f());
            let base = stem(0.15 + 0.17 * j as f32);
            let (mid, tip) = (base + (d * 0.5 + Y) * 0.17, base + (d + Y * 0.9) * r.range(0.24, 0.36));
            let w = cross(Y, d) * 0.009;
            let hue = shade(straw, r.range(0.8, 1.05));
            a.shape.tri_n(base, mid + w, mid - w, hue, GRASS, unit(Y - d));
            a.shape.tri_n(tip, mid - w, mid + w, hue, GRASS, unit(Y + d));
        }
        // Half of them are cattails. The others carry a loose plume.
        let top = stem(1.);
        if a.seed & 32 != 0 { a.shape.rod(top - Y * 0.17, top - Y * 0.03, 0.013, 0.012, 6, 0x6b4025, GRASS); }
        else { a.shape.rod(top - Y * 0.05, top + Y * 0.12, 0.012, 0.002, 4, 0xa98a63, GRASS); }
        radius
    })
}
/// A thorny shoot that arches back to the ground. Its bark is strong fibre.
pub fn bramble(id: u64, slot: i32) -> ArtifactRef {
    cane(id, slot, |a, r| {
        let (h, radius) = (r.range(0.75, 1.25), r.range(0.0034, 0.0052));
        (a.length, a.diameter, a.flex, a.curve) = (h, 2. * radius, r.range(0.8, 0.95), r.range(0.10, 0.22));
        let curve = a.curve;
        let stem = |t: f32| v3(curve * (PI * t).sin(), h * (t - 0.5), 0.);
        let bark = mix_color(0x6e3b35, 0x5d6a34, r.f());
        for i in 0..5 { let i = i as f32; a.shape.rod(stem(i * 0.2), stem((i + 1.) * 0.2), radius * (1. - 0.13 * i), radius * (0.87 - 0.13 * i), 4, bark, GRASS); }
        for j in 0..7 {
            let d = unit(radial(j as f32 * 2.4 + r.f()) + Y * 0.35);
            let base = stem(0.12 + 0.12 * j as f32);
            let tip = base + d * r.range(0.07, 0.11);
            let w = unit(cross(d, Y)) * 0.026;
            let mid = blend(base, tip, 0.45);
            let hue = mix_color(0x3f6b33, 0x7d8a3b, r.f());
            a.shape.tri_n(base, mid + w, mid - w, hue, GRASS, unit(Y - d * 0.4));
            a.shape.tri_n(tip, mid - w, mid + w, hue, GRASS, unit(Y + d * 0.4));
        }
        radius
    })
}
fn cane(id: u64, slot: i32, shape: impl FnOnce(&mut Artifact, &mut RNG) -> f32) -> ArtifactRef {
    let seed = (hash32(id as u32 ^ (id >> 32) as u32) & !31) | (slot & 31) as u32;
    let mut a = Artifact { id, item: Item::Fibre, seed, ..Default::default() };
    let radius = shape(&mut a, &mut RNG::new(seed));
    a.grams = max(3, ((PI * radius * radius * a.length) as f64 * 210000. + shaping::area(&a.shape) * 24.).round() as i32);
    ArtifactRef::new(a)
}

/// Grow a stick, log, stone or fibre specimen. No other item grows.
pub fn grow(item: Item, id: u64, slot: i32, embedded: bool, starter: bool) -> ArtifactRef {
    let seed = (hash32(id as u32 ^ (id >> 32) as u32) & !31) | (slot & 31) as u32;
    let mut a = Artifact { id, item, seed, ..Default::default() };
    let mut r = RNG::new(seed);
    match item {
        Item::Log | Item::Stick => wood(&mut a, &mut r, starter, slot),
        Item::Stone => chert(&mut a, &mut r, embedded),
        Item::Fibre => flax(&mut a, &mut r),
        _ => unreachable!("only raw materials grow"),
    }
    ArtifactRef::new(a)
}
}
