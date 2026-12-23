use crate::boulders::{rock, Rock, Wear, RIVER, WEATHERED};
pub use crate::plants::*;
pub use crate::stone_contact::*;
use crate::bed::Bed;
use crate::error::Res;
use crate::meadow::{Meadow, Stem};
use crate::world::World;

#[allow(clippy::too_many_arguments)]
pub fn tuft(meadow: &mut Meadow, bed: &Bed, r: &mut RNG, p: V3, size: f32, hue: C, count: i32) {
    for stem in tuft_stems(r, p, size, hue, count) { meadow.plant_stem(bed, stem); }
}
pub(crate) fn tuft_stems(r: &mut RNG, p: V3, size: f32, hue: C, count: i32) -> impl Iterator<Item = Stem> + '_ {
    (0..count).map(move |_| {
        let n = radial(TAU * r.f());
        let h = size * r.range(0.5, 1.35);
        let base = p + n * h * 0.17 - Y * 0.033;
        let lean = (Y + n * r.range(0.13, 0.78)) * h;
        let w = cross(Y, n) * h * r.range(0.047, 0.155);
        let bottom = shade(hue, r.range(0.56, 0.86));
        let tip = shade(hue, r.range(0.93, 1.31));
        Stem::shoot(base.xz(), lean.xz(), w.xz() * 0.566, h, mix_color(bottom, tip, 0.69))
    })
}
/// The broad grass around stones has the same root, bend and cut history
/// as the rest of the meadow. Avoid creating stems inside buried boulders.
#[allow(clippy::too_many_arguments)]
fn rosette(meadow: &mut Meadow, bed: &Bed, r: &mut RNG, p: V3, size: f32, hue: C, count: i32) {
    let a = r.f() * TAU;
    for j in 0..count {
        let n = radial(a + 2.4 * j as f32);
        let h = size * r.range(0.57, 1.16);
        let lift = h * r.range(0.25, 1.32);
        let width = cross(Y, n) * h * r.range(0.136, 0.276);
        let c = shade(hue, r.range(0.79, 1.21));
        meadow.plant(bed, (p + n * h * 0.065).xz(), n.xz() * h, width.xz() * 0.67, lift, c);
    }
}
/// `form` 1 is a spike of small blossoms, 2 an open five petalled cup and
/// 0 a flat daisy.
pub fn wildflower(g: &mut Mesh, r: &mut RNG, p: V3, h: f32, hue: C, form: i32) {
    let n = radial(r.f() * TAU);
    let end = p + (Y + n * 0.258) * h;
    let side = cross(n, Y);
    let w = wind(PETAL, h * 1.35);
    let root = p - Y * 0.034;
    for across in [side * 0.01, n * 0.011] {
        g.v.push(Vertex::new(root + across, Y, 0x425338, GRASS));
        g.v.push(Vertex::new(root - across, Y, 0x425338, GRASS));
        g.v.push(Vertex::new(end, Y, 0xaab532, wind(GRASS, h * 1.35)));
    }
    if form == 1 {
        for i in 0..7 {
            let f = i as f32 / 7.;
            let b = blend(p, end, 0.63 + 0.37 * f);
            let q = radial(i as f32 * 2.4);
            let size = h * (0.114 - 0.057 * f);
            g.sprig(b + q * size * 0.23, q * size, Y * size * 1.126, unit(q + Y), mix_color(hue, 0xffecd0, f * 0.55), w);
        }
        return;
    }
    let up = unit(Y + n * 0.72);
    let (k, scale, mid) = if form == 2 { (5, 0.26, 0x532630) } else { (7, 0.23, 0xffb71f) };
    let s = h * scale;
    let b = cross(side, up);
    g.sprig(end + up * 0.12 * s, side * s * 0.43, b * s * 0.43, up, mid, w);
    for i in 0..k {
        let t = TAU * i as f32 / k as f32;
        let v = (t.cos() * b + t.sin() * side) * s;
        let dx = cross(v, up) * if form == 2 { 0.67 } else { 0.42 };
        let peak = end + v + up * s * r.range(0.04, 0.47);
        g.tri_n(end, peak + dx, peak - dx, shade(hue, r.range(0.88, 1.12)), w, unit(up - v * 2.));
    }
}
/// Draws of the shared stream which one `wildflower` consumes.
fn flower_draws(form: i32) -> u32 { match form { 1 => 1, 2 => 11, _ => 15 } }
/// Reserve the old generator's draws so removing the understory does
/// not rearrange subsequent rock outcrops, tree roots or landmarks.
pub fn skip_understory(r: &mut RNG, near: bool) { r.skip(if near { 7 * (41 + 9 * 22) } else { 3 * (41 + 9 * 4) }); }

/// Free radius around a plant of some height beside the rooted trunks.
fn clearance(w: &World, p: V3, height: f32) -> f32 {
    let mut free = 3.;
    for tree in w.forest.trees.iter().filter(|t| distance_squared(t.base.xz(), p.xz()) <= sq(3.5)) {
        let l = &tree.shape.limbs[0];
        let at = |y: f32| saturate((y - l.a.y) / (l.b.y - l.a.y));
        let (lo, hi) = (at(p.y), at(p.y + height));
        let a = blend(l.a, l.b, lo).xz();
        let end = blend(l.a, l.b, hi).xz() - a;
        let t = saturate(dot(p.xz() - a, end) / max(0.00001, length_squared(end)));
        let radius = max(blend(l.r0, l.r1, lo), blend(l.r0, l.r1, hi));
        free = min(free, distance(p.xz(), a + end * t) - radius - 0.05);
    }
    max(0., free)
}
/// Does any face of a plant enter a rock, at rest or at either end of its sway?
fn clipped(w: &World, plant: &[Vertex]) -> bool {
    plant.chunks_exact(3).any(|t| {
        let at = |wind: f32| [0, 1, 2].map(|j| t[j].pos() + v3(0.037, 0., 0.019) * (wind * ((t[j].attrs >> 8) & 255) as f32 / 255.));
        let [a, b, c] = at(0.);
        let (lo, hi) = (vmin(a, vmin(b, c)), vmax(a, vmax(b, c)));
        if !w.stone_contact.may_touch((lo + hi) * 0.5, 0.065 + 0.5 * reduce_max(hi - lo)) { return false; }
        let sways = (t[0].attrs | t[1].attrs | t[2].attrs) & 0xff00 != 0;
        let mut hit = StoneOverlap::default();
        [0., -1.48, 1.48][..if sways { 3 } else { 1 }].iter().any(|&wind| {
            let [a, b, c] = at(wind);
            w.stone_contact.intersect(w, a, b, c, &mut hit);
            hit.gap < 0.0015
        })
    })
}

pub fn garden(w: &mut World) -> Res {
    const WILD: [[C; 5]; 3] = [[0xffeaab, 0xfdb123, 0xf55937, 0xab85f5, 0xfff2cc],
                               [0xffaa29, 0xffca38, 0xcd5125, 0xf78c1c, 0xffe0b1],
                               [0xd5a2f4, 0xffcc43, 0xf16375, 0x9292ff, 0xf8eee7]];
    let mut r = RNG::new(0x73c65f);
    let scene = w.scene as usize;
    let mut plants = vec![];
    let cool = [0x397453, 0x6f6326, 0x216959][scene];
    let warm = [0xd4db52, 0xe6ae3f, 0xbfd560][scene];
    for _ in 0..43200 {
        let x = r.range(-11., 11.);
        let z = r.range(-1., 22.);
        let edge = (x - w.path(z)).abs();
        let growth = smooth(0.65, 1.42, edge + 0.72 * (noise(x * 1.7, z * 1.8, 7) - 0.5));
        if !r.chance(growth) { continue; }
        let h = w.height(x, z);
        if h < 0.37 { continue; }
        let field = fbm(0.4 * x, 0.57 * z);
        let patch = noise(1.45 * x, 1.53 * z, 7);
        let amount = smooth(0.37, 1.12, h + patch * 0.4) * growth * (field * 0.67 + patch * 0.5);
        let p = v3(x, h - 0.019, z);
        let hue = mix_color(cool, warm, field * 0.52 + patch * 0.4 + r.range(-0.24, 0.24));
        if amount > 0.27 && r.chance(0.82) {
            let length = r.range(0.094, 0.364) * amount + 0.07;
            let count = r.pick(3) + 3;
            tuft(&mut w.meadow, &w.bed, &mut r, p, length, hue, count);
            if r.chance(0.034) {
                let size = r.range(0.118, 0.28);
                rosette(&mut w.meadow, &w.bed, &mut r, p, size, mix_color(0x296645, hue, 0.57), 7);
            }
        }
    }
    if !w.study {
        let mut seeds = RNG::new(8243);
        for _ in 0..2180 {
            let x = seeds.range(-3.66, -0.71);
            let z = seeds.range(4.18, 10.75);
            let border = smooth(1.58, 0.49, (x + 2.14).abs() + 0.32 * (z * 2.16).sin()) * smooth(3.76, 2.26, (z - 7.5).abs());
            if !seeds.chance(border) { continue; }
            let h = w.ground(x, z);
            let field = fbm(x * 0.71, z * 0.66);
            let mut c = mix_color(0x2a844c, 0xc0d64f, field + seeds.range(-0.186, 0.225));
            if scene == 1 { c = mix_color(0x987324, 0xf0ab3f, field); }
            let size = seeds.range(0.183, 0.324) * (0.82 + 0.47 * field);
            tuft(&mut w.meadow, &w.bed, &mut seeds, v3(x, h, z), size, c, 5);
        }
    }
    // Failed placements consume the same local random sequence. The
    // positions of every other plant and stone remain deterministic.
    for _ in 0..195 {
        let z = r.range(2.4, 20.);
        let x = w.path(z) + if r.chance(0.5) { -1. } else { 1. } * r.range(1.16, 5.62);
        let width = r.range(0.28, 1.22);
        let kind = r.pick(5);
        let form = match kind { 3 => 1, 2 => 2, _ => 0 };
        for _ in 0..r.pick(16) + 5 {
            let q = v2(x, z) + r.disk() * width;
            if (q.x - w.path(q.y)).abs() < 0.83 || w.clearing(q) { continue; }
            let h = w.height(q.x, q.y);
            if h < 0.51 { continue; }
            let p = up(q, h - 0.015);
            // Keep flowers and loose rock clear of the rooted stem.
            let mut s = r.range(0.19, 0.48) * if kind == 3 { 1.42 } else { 1. };
            s = min(s, 1.55 * clearance(w, p, s * 1.48));
            if s <= 0.109 { r.skip(flower_draws(form)); continue; }
            let start = w.props.v.len();
            wildflower(&mut w.props, &mut r, p, s, WILD[scene][kind as usize], form);
            w.anchor(start, q)?;
            plants.push(start..w.props.v.len());
        }
    }
    for _ in 0..322 {
        let x = r.range(-17., 17.);
        let z = r.range(0.2, 27.);
        let edge = (x - w.path(z)).abs();
        if edge < 2.13 || w.clearing(v2(x, z)) { continue; }
        let h = w.height(x, z);
        if h < 0.42 { continue; }
        let p = v3(x, h, z);
        if r.chance(0.54) {
            r.skip(2);
            skip_understory(&mut r, edge < 6. && z < 17.);
            continue;
        }
        let mut s = r.range(0.24, 1.11);
        let c = if scene == 0 { mix_color(0xb5a589, 0xf9e7c2, r.f()) } else { mix_color(0x65575a, 0xc8b696, r.f()) };
        s = min(s, 0.63 * clearance(w, p, s * 1.45));
        let tall = r.range(0.61, 1.4);
        if s <= 0.11 {
            r.skip(2 + 7 * 7);
            if r.chance(0.68) { r.skip(1 + 4 * 10); }
            continue;
        }
        w.solid(p.xz(), s * 0.72, if s > 0.5 { s * 0.72 } else { 0. });
        if s > 0.5 { w.trunks.last_mut().unwrap().tree = -2; }
        rock(&mut w.props, w.base.revision, [Rock::Sandstone, Rock::Granite, Rock::Slate][w.base.scene as usize % 3], Wear { moss: true, ..WEATHERED }, &mut r, p - Y * 0.23 * s, v3(1., tall, 0.91) * s, c);
        if r.chance(0.68) { rosette(&mut w.meadow, &w.bed, &mut r, p + X * s * 0.9, s * 0.48, 0x80a13f, 10); }
    }
    // Rocks grow later in the same random stream. Test complete plants
    // against their actual faces before compacting any vertex ranges.
    // A blocked stalk takes its connected flowers and leaves with it.
    w.stone_contact.build(&w.props);
    plants.retain(|plant| clipped(w, &w.props.v[plant.clone()]));
    if let Some(first) = plants.first() {
        let mut out = first.start;
        for (i, plant) in plants.iter().enumerate() {
            let next = plants.get(i + 1).map_or(w.props.v.len(), |p| p.start);
            w.props.v.copy_within(plant.end..next, out);
            out += next - plant.end;
        }
        w.props.v.truncate(out);
    }
    Ok(())
}
/// Pick additional plant centres from the same cells that support feet
/// and tools. Use a separate seed stream to keep adjacent growth stable.
pub fn grassland(w: &mut World) {
    if w.study { return; }
    let scene = w.scene as usize;
    let mut r = RNG::new(0x53c5397 + scene as u32 * 97);
    let mut m = std::mem::take(&mut w.meadow);
    let cool = [0x447454, 0x72722e, 0x296954][scene];
    let warm = [0xc5d966, 0xeaaa4f, 0xabca68][scene];
    for _ in 0..51500 {
        let x = r.range(-18.35, 18.35);
        let q = v2(x, r.range(-1.97, 22.27));
        let border = max(q.x.abs() - 10.5, -0.61 - q.y);
        let cell = w.bed.at(q);
        if cell < 0 { continue; }
        let p = w.bed.cells[cell as usize].site;
        let h = w.bed.sample(cell, p);
        if h < 0.42 { continue; }
        let drift = noise(p.x * 0.97, p.y * 1.39, 7);
        let lane = (p.x - w.path(p.y)).abs() + 0.53 * (drift - 0.5);
        if lane < 0.72 { continue; }
        let patch = fbm(0.43 * p.x, 0.49 * p.y);
        let exposure = saturate(1.7 * patch + 0.44 * drift - 0.51);
        let edge = smooth(-0.48, 0.63, border);
        // Low, silver-green clumps in the thinner parts of the central
        // sward. Keep the footpath bare and let the rocky coast show.
        let inner = 0.115 * (1.22 - smooth(0.4, 0.68, patch));
        if !r.chance(blend(inner, 0.28 + 0.57 * exposure, edge) * smooth(0.72, 1.28, lane)) { continue; }
        let size = r.range(0.073, 0.193) * (0.68 + 0.62 * exposure + 0.48 * edge);
        let c = mix_color(cool, warm, saturate(0.67 * drift + 0.33 * patch));
        let count = 3 + r.pick(3);
        tuft(&mut m, &w.bed, &mut r, up(p, h), size, c, count);
    }
    // Do this once, before identities enter the simulation or archives.
    // A root cannot germinate inside a boulder, even a small anchored one.
    m.germinate(|s| {
        let p = v3(s.base.x, s.base.y, s.base.z) + Y * 0.024;
        w.stone_contact.height(w, p.xz(), p.y) <= p.y && !w.forest.trees.iter().any(|t|
            distance_squared(p.xz(), t.base.xz()) < sq(0.91 * t.radius) && (t.base.y - p.y).abs() < t.radius * 1.5 + 0.09)
    });
    w.meadow = m;
}
pub fn stones(w: &mut World) -> Res {
    let mut r = RNG::new(391);
    for _ in 0..2700 {
        let z = r.range(-2., 17.);
        let x = w.path(z) + r.range(-3.8, 3.8);
        let h = w.height(x, z);
        let q = (x - w.path(z)).abs();
        let coverage = noise(x * 1.1, z * 2.21, 7);
        if h > 1.25 && q < 0.8 && !r.chance(0.186) { continue; }
        if coverage < 0.47 { continue; }
        let mut s = r.range(0.024, 0.105) * smooth(0.35, 0.65, coverage);
        if h < 0.625 || q > 1.35 { s *= r.range(1.05, 2.17); }
        if s < 0.025 || w.clearing(v2(x, z)) { continue; }
        let mut c = mix_color(0x725346, 0xe9cc9c, r.f());
        if r.chance(0.19) { c = 0xffebcd; }
        let start = w.props.v.len();
        rock(&mut w.props, w.base.revision, [Rock::Sandstone, Rock::Granite, Rock::Slate][w.base.scene as usize % 3], Wear { sides: 5, ..RIVER }, &mut r, v3(x, h - 0.009, z), v3(1., 0.64, 0.84) * s, c);
        w.anchor(start, v2(x, z))?;
    }
    Ok(())
}
