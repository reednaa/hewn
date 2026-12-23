//! Trees as they grow in the wild. Wood is a set of tapered rods and every
//! shoot is a thin plate, so cutting, bending, weight and saves treat them
//! like any other limb. The shaders draw bark, needles and leaves on them.
//!
//! Each generator replaces an older one in worlds of revision 2. It takes one
//! private stream and then skips exactly the draws the older one used, so the
//! next tree, rock or landmark stays where every seed has always put it.
pub use crate::plants::*;
use crate::mill::maple;
use crate::tarn::fir;
use crate::world_generator::WorldSpec;
use treeparts::Species;

const PINE: C = 0x76503c;
const PINE_UPPER: C = 0xa5673c;
const MAPLE: C = 0x644037;
const FIR: C = 0x543937;

/// Draws of the older generator from the shared stream.
fn draws(species: Species, quality: i32) -> u32 {
    let crown = |sprays: u32, detail: u32| 2 + 7 * detail + 9 * sprays;
    let q = quality as usize;
    match species {
        Species::Maple => {
            let (shoots, sprays) = [(5, 3), (9, 13), (13, 42)][q];
            5 + if q > 0 { 10 } else { 0 } + shoots * (7 + crown(sprays, 6) + if q > 1 { 5 * (2 + crown(26, 5)) } else { 0 })
        }
        Species::Fir => if q > 0 { 1 + 11 * 16 } else { 1 + 6 * 10 },
        _ => 4 + if q > 1 { 12 } else { 0 }
            + [6, 10, 16][q] * (5 + crown([1, 12, 36][q], 6) + if q > 1 { 3 * (1 + crown(12, 5)) } else { 0 })
            + crown(if q > 0 { 32 } else { 4 }, 6),
    }
}
/// Grow one tree with the generators of the given revision. `quality` is 0
/// for scenery, 1 for a tree in the field and 2 for one beside the path.
#[allow(clippy::too_many_arguments)]
pub fn plant(g: &mut Mesh, revision: i32, species: Species, r: &mut RNG, base: V3, h: f32, tint: C, quality: i32) {
    if revision == WorldSpec::FACETED {
        return match species { Species::Maple => maple, Species::Fir => fir, _ => pine }(g, r, base, h, tint, quality);
    }
    let own = &mut RNG::new(hash32(r.seed ^ 0x51c3a7e9));
    r.skip(draws(species, quality));
    match species {
        Species::Maple => broadleaf(g, own, base, h, tint, quality),
        Species::Fir => spire(g, own, base, h, tint, quality),
        _ => conifer(g, own, base, h, tint, quality),
    }
}

/// A stem follows `points`, each with its radius. Returns the limb of every piece.
#[allow(clippy::too_many_arguments)]
pub(crate) fn stem(g: &mut Mesh, mut parent: i32, role: TreeRole, points: &[(V3, f32)], sides: i32, bark: impl Fn(f32) -> C, species: Species) -> Vec<i32> {
    let n = points.len() - 1;
    let start = g.v.len();
    let limbs: Vec<i32> = (0..n).map(|i| {
        let ((a, r0), (b, r1)) = (points[i], points[i + 1]);
        let role = if i > 0 && role == TreeRole::Branch { TreeRole::Extension } else { role };
        parent = treeparts::rod(g, parent, role, a, b, r0, r1, sides, bark(i as f32 / n as f32), species);
        parent
    }).collect();
    mitre(g, start, points, sides);
    limbs
}
/// Pieces of a curved stem meet in one mitred ring, so no cap or gap
/// shows at a bend. Only the drawn faces move; the limbs stay as they are.
fn mitre(g: &mut Mesh, start: usize, points: &[(V3, f32)], sides: i32) {
    let first = unit(points[1].0 - points[0].0);
    let guide = if first.y.abs() < 0.93 { Y } else { Z };
    let ring = |k: usize| {
        let along = |i: usize| unit(points[i + 1].0 - points[i].0);
        let axis = if k == 0 { along(0) } else if k + 1 == points.len() { along(k - 1) } else { unit(along(k - 1) + along(k)) };
        let x = unit(cross(axis, guide));
        let z = cross(x, axis);
        move |i: i32| { let t = TAU * (i % sides) as f32 / sides as f32; points[k].0 + (x * t.cos() + z * t.sin()) * points[k].1 }
    };
    // Scenery keeps no limbs, so find each piece by its place in the mesh.
    let count = sides as usize * 9;
    if g.v.len() - start != count * (points.len() - 1) { return; }
    for k in 0..points.len() - 1 {
        let l = TreeLimb { a: points[k].0, b: points[k + 1].0, first: (start + k * count) as u32, count: count as u32, ..Default::default() };
        let Some(stock) = treeparts::Stock::of(g, &l) else { continue };
        let (low, high) = (ring(k), ring(k + 1));
        let lean = (points[k].1 - points[k + 1].1) / distance(points[k].0, points[k + 1].0);
        for i in 0..sides {
            let corners = [low(i), high(i), low(i + 1), low(i + 1), high(i), high(i + 1), l.b, high(i + 1), high(i)];
            for (j, p) in corners.into_iter().enumerate() {
                let v = &mut g.v[start + k * count + i as usize * 9 + j];
                v.set_pos(p);
                stock.mark(v);
                if j < 6 { v.face(unit(stock.outward(p) + stock.y * lean)); }
            }
        }
    }
}
pub(crate) fn along(points: &[(V3, f32)], t: f32) -> (usize, V3, f32) {
    let x = saturate(t) * (points.len() - 1) as f32;
    let i = (x as usize).min(points.len() - 2);
    let f = x - i as f32;
    (i, blend(points[i].0, points[i + 1].0, f), blend(points[i].1, points[i + 1].1, f))
}
/// A point on the trunk at a fraction of the tree's height.
pub(crate) fn at_height(points: &[(V3, f32)], y: f32) -> (usize, V3, f32) {
    let i = (1..points.len() - 1).find(|&i| points[i].0.y > y).unwrap_or(points.len() - 1) - 1;
    let f = saturate((y - points[i].0.y) / (points[i + 1].0.y - points[i].0.y));
    (i, blend(points[i].0, points[i + 1].0, f), blend(points[i].1, points[i + 1].1, f))
}
pub(crate) struct Shoot { pub species: Species, pub length: f32, pub width: f32, pub tint: C }
/// One plate of needles or leaves, lit as a part of the crown around `heart`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn plate(g: &mut Mesh, r: &mut RNG, parent: i32, joint: V3, dir: V3, face: V3, s: &Shoot, light: f32, heart: V3) {
    let first = g.v.len();
    let length = s.length * r.range(0.84, 1.16);
    let across = unit(cross(dir, face)) * (s.width * r.range(0.88, 1.14));
    let tip = joint + dir * length;
    r.skip(1);
    botany::leaf(g, parent, joint, joint, tip, across, s.width * r.range(0.16, 0.42), shade(s.tint, light * r.range(0.9, 1.1)), r.seed, s.species);
    for v in &mut g.v[first..] {
        let n = v.normal_vector() * 0.55 + unit(v.pos() - heart) * 0.75 + Y * 0.22;
        v.face(unit(n));
    }
}
/// Plates splayed about the end of a twig.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tuft(g: &mut Mesh, r: &mut RNG, parent: i32, joint: V3, dir: V3, count: i32, spread: f32, s: &Shoot, light: f32, heart: V3) {
    let dir = unit(dir);
    let u = unit(cross(dir, if dir.y.abs() < 0.9 { Y } else { X }));
    let v = cross(u, dir);
    let turn = r.f() * TAU;
    for k in 0..count {
        let a = turn + k as f32 * 2.39996;
        let side = u * a.cos() + v * a.sin();
        let open = if k == 0 { 0.12 } else { spread * r.range(0.72, 1.2) };
        let d = unit(dir * open.cos() + side * open.sin());
        plate(g, r, parent, joint, d, unit(cross(cross(d, side), d) + Y * 0.5), s, light, heart);
    }
}
pub(crate) fn roots(g: &mut Mesh, r: &mut RNG, trunk: i32, base: V3, width: f32, count: i32, bark: C, species: Species) {
    // Even the lowest felling cut must leave all roots on the stump.
    let collar = base + Y * min(0.30, width * 1.15);
    for i in 0..count {
        let n = radial((i as f32 + r.range(-0.3, 0.3)) * TAU / count as f32);
        treeparts::rod(g, trunk, TreeRole::Root, collar, base + (n * r.range(2.3, 4.1) - Y * r.range(0.7, 1.1)) * width, width * r.range(0.74, 0.9), 0.012, 7, bark, species);
    }
}

/// An open pine: a bare lower stem, whorls of boughs and clustered tufts.
fn conifer(g: &mut Mesh, r: &mut RNG, base: V3, h: f32, tint: C, quality: i32) {
    let q = quality as usize;
    let width = h * r.range(0.0195, 0.0285);
    let (lean, bow) = (radial(r.f() * TAU) * r.range(0.01, 0.055) * h, radial(r.f() * TAU) * r.range(0.004, 0.024) * h);
    let tone = r.range(0.84, 1.12);
    let heights: &[f32] = [&[0., 0.5, 1.][..], &[0., 0.32, 0.62, 0.85, 1.], &[0., 0.31, 0.47, 0.62, 0.77, 0.9, 1.]][q];
    let points: Vec<_> = heights.iter().map(|&t| {
        let p = base + Y * (h * t) + lean * t * t + bow * (PI * 1.7 * t).sin();
        (if t == 0. { base - Y * (width * 2.7) } else { p }, width * (1.16 - 0.6 * t - 0.5 * t * t * t))
    }).collect();
    let bark = |t: f32| shade(mix_color(PINE, PINE_UPPER, smooth(0.2, 0.62, t)), tone);
    let trunk = stem(g, -1, TreeRole::Trunk, &points, [6, 9, 13][q], bark, Species::Pine);
    if q > 0 { roots(g, r, trunk[0], base, width, [0, 4, 6][q], bark(0.), Species::Pine); }
    let small = min(1., h / 4.6);
    let shoot = |c: C| { let (length, width) = [(0.86, 0.30), (0.56, 0.185), (0.335, 0.105)][q]; Shoot { species: Species::Pine, length: length * small, width: width * small, tint: c } };
    // Shaded lower boughs have died back to a few bare snags.
    for _ in 0..[0, 2, 5][q] {
        let (i, p, rad) = at_height(&points, base.y + h * r.range(0.315, 0.46));
        let d = unit(radial(r.f() * TAU) + Y * r.range(-0.1, 0.35));
        treeparts::rod(g, trunk[i], TreeRole::Branch, p, p + d * (rad + h * r.range(0.018, 0.075)), rad * r.range(0.13, 0.24), 0.004, 5, shade(0x6e6259, tone), Species::Pine);
    }
    let first = r.range(0.37, 0.50);
    let whorls = [4, 6, 9][q];
    let angle = r.f() * TAU;
    for w in 0..whorls {
        let u = w as f32 / whorls as f32;
        let count = if q == 2 { 3 + r.pick(2) } else { 3 };
        for k in 0..count {
            let t = first + (0.965 - first) * (u + r.range(-0.03, 0.05)).max(0.);
            let (i, a, rad) = at_height(&points, base.y + h * t);
            let n = radial(angle + w as f32 * 1.13 + (k as f32 + r.range(-0.2, 0.2)) * TAU / count as f32);
            let side = cross(Y, n);
            let len = h * (0.245 * (1. - u).powf(0.8) + 0.055) * r.range(0.74, 1.16);
            let lift = blend(-0.04, 0.92, u) + r.range(-0.1, 0.12);
            let wide = min(0.46 * rad, 0.010 + len * 0.0165);
            let elbow = a + (n + Y * lift * 0.7 + side * r.range(-0.12, 0.12)) * (len * 0.5);
            let end = elbow + unit(n + Y * (lift + 0.34) + side * r.range(-0.34, 0.34)) * (len * 0.5);
            let bough = if q == 2 {
                // Snow and light have bent every bough a little differently.
                let near = blend(a, elbow, 0.62) + (side * r.range(-0.07, 0.07) - Y * r.range(0.01, 0.06)) * len;
                let far = blend(elbow, end, 0.42) + (side * r.range(-0.08, 0.08) - Y * r.range(-0.02, 0.05)) * len;
                vec![(a, wide), (near, wide * 0.72), (far, wide * 0.42), (end, wide * 0.17)]
            } else if q > 0 { vec![(a, wide), (elbow, wide * 0.62), (end, wide * 0.17)] } else { vec![(a, wide), (end, wide * 0.2)] };
            let limbs = stem(g, trunk[i], TreeRole::Branch, &bough, [3, 5, 6][q], |_| shade(mix_color(PINE_UPPER, 0x74604f, 0.72), tone), Species::Pine);
            let heart = v3(a.x, a.y - 0.25 * len, a.z);
            let hue = shade(mix_color(tint, 0x93a357, r.range(0., 0.22)), blend(0.80, 1.12, u) * r.range(0.9, 1.08));
            let s = shoot(hue);
            let last = *limbs.last().unwrap();
            tuft(g, r, last, end, end - elbow, [3, 5, 7][q], 0.72, &s, 1.12, heart);
            for j in 0..[1, 3, 7][q] {
                let f = blend(0.30, 0.92, (j as f32 + r.f()) / [1, 3, 7][q] as f32);
                let (m, p, rad) = along(&bough, f);
                let sign = if j & 1 != 0 { 1. } else { -1. };
                let d = unit(n * 0.62 + side * (sign * r.range(0.55, 1.05)) + Y * r.range(0.14, 0.62));
                let reach = len * r.range(0.16, 0.30) * (1.25 - 0.55 * f);
                if q == 2 {
                    let tip = p + d * reach;
                    let twig = treeparts::rod(g, limbs[m], TreeRole::Branch, p, tip, max(0.0045, rad * 0.5), 0.0035, 4, shade(0x7d6250, tone), Species::Pine);
                    tuft(g, r, twig, tip, d + Y * 0.22, 6, 0.78, &s, blend(0.80, 1.06, f), heart);
                } else {
                    tuft(g, r, limbs[m], p, d + Y * 0.2, [3, 4][q], 0.62, &s, blend(0.80, 1.06, f), heart);
                }
            }
        }
    }
    let (top, below) = (points[points.len() - 1].0, points[points.len() - 2].0);
    let s = shoot(shade(tint, 1.14));
    tuft(g, r, *trunk.last().unwrap(), top, top - below, [4, 6, 9][q], 0.62, &s, 1.1, below);
}

/// A forking maple with a rounded crown and leaves on its outer twigs.
fn broadleaf(g: &mut Mesh, r: &mut RNG, base: V3, h: f32, tint: C, quality: i32) {
    let q = quality as usize;
    let width = h * r.range(0.021, 0.034);
    let (lean, bow) = (radial(r.f() * TAU) * r.range(0.01, 0.075) * h, radial(r.f() * TAU) * r.range(0.004, 0.028) * h);
    let tone = r.range(0.82, 1.1);
    let heights: &[f32] = [&[0., 0.42, 0.8][..], &[0., 0.32, 0.56, 0.84], &[0., 0.31, 0.45, 0.6, 0.74, 0.88]][q];
    let points: Vec<_> = heights.iter().map(|&t| {
        let p = base + Y * (h * t) + lean * t * t + bow * (PI * 2. * t).sin();
        (if t == 0. { base - Y * 0.32 } else { p }, width * (1.18 - 1.18 * t))
    }).collect();
    let bark = |t: f32| shade(mix_color(MAPLE, 0x705045, t), tone);
    let trunk = stem(g, -1, TreeRole::Trunk, &points, [6, 9, 13][q], bark, Species::Maple);
    if q > 0 { roots(g, r, trunk[0], base, width, [0, 4, 6][q], bark(0.), Species::Maple); }
    let small = min(1., h / 5.2);
    let (long, broad) = [(1.02, 0.43), (0.62, 0.265), (0.44, 0.185)][q];
    let hue = |r: &mut RNG| Shoot { species: Species::Maple, length: long * small, width: broad * small, tint: shade(tint, r.range(0.84, 1.16)) };
    let heart = base + Y * (h * 0.60) + lean * 0.5;
    let reach = v3(0.31, 0.37, 0.31) * h * r.range(0.9, 1.1);
    let angle = r.f() * TAU;
    let boughs = [6, 9, 12][q];
    for j in 0..boughs {
        let f = (j as f32 + 0.5 * r.f()) / boughs as f32;
        let (i, a, rad) = at_height(&points, base.y + h * blend(0.315, heights[heights.len() - 1] * 0.96, f));
        // Aim each limb at its own part of the crown's surface.
        let up = blend(-0.12, 0.93, f.powf(0.85));
        let n = radial(angle + j as f32 * 2.39996 + r.range(-0.2, 0.2));
        let target = heart + (n * (1. - up * up).max(0.05).sqrt() + Y * up) * reach * r.range(0.70, 0.86);
        let run = target - a;
        let elbow = a + run * 0.46 + (n * 0.35 - Y * 0.1) * length_of(run, 0.16);
        let wide = min(0.62 * rad, 0.012 + 0.030 * length(run));
        let bough = if q > 0 { vec![(a, wide), (elbow, wide * 0.66), (target, wide * 0.24)] } else { vec![(a, wide), (target, wide * 0.25)] };
        let limbs = stem(g, trunk[i], TreeRole::Branch, &bough, [3, 5, 7][q], |t| shade(mix_color(MAPLE, 0x7d5c4e, 0.4 + 0.4 * t), tone), Species::Maple);
        let last = *limbs.last().unwrap();
        let s = hue(r);
        tuft(g, r, last, target, target - elbow, [4, 6, 8][q], 1.05, &s, 1.04, heart);
        let twigs = [2, 4, 7][q];
        for k in 0..twigs {
            let f = blend(0.30, 0.96, (k as f32 + r.f()) / twigs as f32);
            let (m, p, rad) = along(&bough, f);
            let around = radial(r.f() * TAU);
            let out = unit(p - heart);
            let d = unit(around * 0.85 + out * 0.8 + Y * r.range(-0.15, 0.7));
            let tip = p + d * (h * r.range(0.065, 0.135));
            let s = hue(r);
            let deep = saturate(length((tip - heart) / reach));
            let light = blend(0.70, 1.1, deep) * blend(0.9, 1.08, saturate(0.5 + 0.5 * (tip.y - heart.y) / reach.y));
            if q == 2 {
                let twig = treeparts::rod(g, limbs[m], TreeRole::Branch, p, tip, max(0.005, rad * 0.46), 0.0035, 5, shade(0x7d5c4e, tone), Species::Maple);
                tuft(g, r, twig, tip, d, 7, 1.12, &s, light, heart);
                tuft(g, r, twig, blend(p, tip, 0.52), d + around * 0.5, 4, 1.2, &s, light * 0.92, heart);
            } else {
                let twig = if q == 1 { treeparts::rod(g, limbs[m], TreeRole::Branch, p, tip, max(0.006, rad * 0.46), 0.004, 4, shade(0x7d5c4e, tone), Species::Maple) } else { limbs[m] };
                tuft(g, r, twig, if q == 1 { tip } else { p }, d, [4, 6][q], 1.12, &s, light, heart);
            }
        }
    }
}
fn length_of(v: V3, k: f32) -> f32 { length(v) * k }

/// A narrow fir. Flat sprays hang in layers down to the ground.
fn spire(g: &mut Mesh, r: &mut RNG, base: V3, h: f32, tint: C, quality: i32) {
    let q = (quality as usize).min(2);
    let width = h * r.range(0.0165, 0.0235);
    let lean = radial(r.f() * TAU) * r.range(0., 0.02) * h;
    let tone = r.range(0.88, 1.12);
    let heights: &[f32] = [&[0., 0.5, 1.][..], &[0., 0.32, 0.65, 1.], &[0., 0.31, 0.55, 0.78, 1.]][q];
    let points: Vec<_> = heights.iter().map(|&t| {
        (if t == 0. { base - Y * 0.24 } else { base + Y * (h * t) + lean * t * t }, width * (1.12 - 1.07 * t))
    }).collect();
    let trunk = stem(g, -1, TreeRole::Trunk, &points, [6, 9, 12][q], |_| shade(FIR, tone), Species::Fir);
    if q > 0 { roots(g, r, trunk[0], base, width, [0, 4, 5][q], shade(FIR, tone), Species::Fir); }
    let spread = r.range(0.165, 0.235) * h;
    let small = min(1., h / 4.4);
    let (layers, count, pairs) = [(10, 5, 1), (15, 6, 3), (19, 7, 4)][q];
    for j in 0..layers {
        let f = (j as f32 + r.range(-0.2, 0.2)).max(0.) / layers as f32;
        let turn = r.f() * TAU;
        let radius = spread * ((1. - f).powf(0.86) + 0.05);
        for k in 0..count {
            let (i, a, rad) = at_height(&points, base.y + h * (0.13 + 0.85 * f + r.range(-0.012, 0.012)));
            let n = radial(turn + (k as f32 + r.range(-0.18, 0.18)) * TAU / count as f32);
            let side = cross(Y, n);
            let len = radius * r.range(0.8, 1.15);
            // The bough sags under its own weight and lifts at the tip.
            let sag = blend(0.42, -0.30, f);
            let elbow = a + (n - Y * sag) * (len * 0.55);
            let end = elbow + (n - Y * (sag * 0.55 - 0.05)) * (len * 0.45);
            let wide = min(0.42 * rad, 0.006 + 0.014 * len);
            let bough = if q > 0 { vec![(a, wide), (elbow, wide * 0.6), (end, wide * 0.18)] } else { vec![(a, wide), (end, wide * 0.2)] };
            let limbs = stem(g, trunk[i], TreeRole::Branch, &bough, [3, 4, 5][q], |_| shade(0x604a43, tone), Species::Fir);
            let hue = shade(mix_color(tint, 0x6f9a86, r.range(0., 0.18)), blend(0.76, 1.14, f) * r.range(0.92, 1.08));
            let heart = v3(a.x, a.y - 0.6 * radius, a.z);
            let reach = max(len * [0.92, 0.52, 0.40][q], 0.17 * small);
            let s = Shoot { species: Species::Fir, length: reach, width: reach * [0.50, 0.38, 0.33][q], tint: hue };
            let last = *limbs.last().unwrap();
            plate(g, r, last, blend(elbow, end, 0.7), unit(end - elbow), Y + n * 0.2, &s, 1.13, heart);
            for v in 0..pairs {
                let t = (v as f32 + 0.62) / pairs as f32 * 0.93;
                let (m, p, _) = along(&bough, t);
                for sign in [-1., 1.] {
                    let d = unit(n * 0.72 + side * (sign * r.range(0.62, 0.86)) - Y * (sag * 0.7 + 0.16));
                    let taper = Shoot { length: s.length * (1.18 - 0.42 * t), width: s.width * (1.12 - 0.3 * t), ..s };
                    plate(g, r, limbs[m], p, d, Y + side * (sign * 0.25), &taper, blend(0.74, 1.08, t), heart);
                }
            }
        }
    }
    let (top, below) = (points[points.len() - 1].0, points[points.len() - 2].0);
    let s = Shoot { species: Species::Fir, length: 0.26 * small, width: 0.055 * small, tint: shade(tint, 1.15) };
    tuft(g, r, *trunk.last().unwrap(), top - Y * (0.12 * small), top - below, 4, 0.34, &s, 1.1, below);
}

#[cfg(test)]
mod checks {
    use super::*;
    #[test]
    fn later_scenery_keeps_its_place() {
        for species in [Species::Pine, Species::Maple, Species::Fir] {
            for quality in 0..if species == Species::Fir { 2 } else { 3 } {
                let [old, new] = [WorldSpec::FACETED, WorldSpec::REVISION].map(|revision| {
                    let mut r = RNG::new(901 + quality as u32);
                    let mut m = Mesh { tree_id: 77, ..Default::default() };
                    plant(&mut m, revision, species, &mut r, V3::ZERO, 6.4, 0x36774a, quality);
                    assert!(treeparts::valid(&m), "{species:?} {quality}");
                    println!("{species:?} {quality}: {} triangles, {} limbs, {:.0} kg", m.v.len() / 3, m.limbs.len(), treeparts::milligrams(&m) as f64 * 1e-6);
                    r.seed
                });
                assert_eq!(old, new, "{species:?} {quality}");
            }
        }
    }
}
