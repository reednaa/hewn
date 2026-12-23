//! The living cover of worlds from revision 3. `ecology` says what can grow
//! at a place. This module grows it: trees and bushes in their stands, trunks
//! that fell beside their stumps, shed branches, reeds, brambles and the
//! grasses between them.
use crate::ecology::{Biome, Ecology, Stem as Sprout};
use crate::error::Res;
use crate::growth::{plant, roots};
use crate::hauling::Surroundings;
use crate::understory::{tuft_stems, wildflower};
use crate::valley::{fall, gather, scatter, Area, Site};
use crate::woodland;
use crate::work_ranges::work_each;
use crate::world::*;
use treeparts::Species;

const TREES: u64 = 0x9252be40a672b020;
const BUSHES: u64 = 0x6b05417cc3a1;
const STUMPS: u64 = 0x57a3b9e10d42;
const TRUNKS: u64 = 0xda2a6721d857;

/// Whether a dead tree has come down. The rest stand until something fells them.
pub(crate) fn fallen(t: &Sprout) -> bool { t.dead && t.seed & 7 < 5 && t.height > 2.6 }
/// Rot runs from the first soft spots to wood a hand can crush.
fn rot(t: &Sprout) -> u8 { 30 + (hash32(t.seed ^ 0xd3ca7) % if fallen(t) { 170 } else { 90 }) as u8 }

pub(crate) fn foliage(species: Species, warmth: f32, r: &mut RNG, grove: f32) -> C {
    let turn = smooth(0.42, 0.8, warmth);
    match species {
        Species::Pine => mix_color(0x2f5240, 0x6f8c45, 0.3 * r.f() + 0.6 * grove),
        Species::Fir => mix_color(0x1c4238, 0x47704b, 0.35 * r.f() + 0.5 * grove),
        Species::Juniper => mix_color(0x3f5f50, 0x64805c, r.f()),
        Species::Birch => mix_color(mix_color(0x75a045, 0xa5bd55, r.f()), mix_color(0xe2b53a, 0xf0d45a, r.f()), turn),
        Species::Oak => mix_color(mix_color(0x4c7034, 0x71893c, r.f()), mix_color(0x9a6a2b, 0xc08a35, r.f()), turn * 0.9),
        Species::Maple => mix_color(mix_color(0x50873b, 0x9db548, r.f()), mix_color(0xb6401d, 0xffa53a, r.f()), turn),
        Species::Willow => mix_color(0x7d9a5c, 0xa3b56c, r.f()),
        Species::Hazel => mix_color(mix_color(0x62873a, 0x86a248, r.f()), 0xd0a63c, turn * 0.8),
    }
}
/// The colour that a tree or bush gets when it is grown.
pub(crate) fn tone(g: &WorldGenerator, t: &Sprout, bush: bool) -> C {
    foliage(t.species, g.warmth, &mut RNG::new(t.seed), if bush { 0.5 } else { g.field(t.p * 0.038, 83) })
}
/// Remove everything too thin to outlive the tree.
pub fn bare(m: &mut Mesh, finest: f32) {
    let old = std::mem::take(&mut m.limbs);
    let v = std::mem::take(&mut m.v);
    let mut place = vec![-1; old.len()];
    for (i, l) in old.iter().enumerate() {
        let bearer = if l.parent < 0 { -1 } else { place[l.parent as usize] };
        if l.role == TreeRole::Foliage || (l.parent >= 0 && (bearer < 0 || l.r0 < finest)) { continue; }
        place[i] = m.limbs.len() as i32;
        let first = m.v.len() as u32;
        m.v.extend_from_slice(&v[l.first as usize..(l.first + l.count) as usize]);
        m.limbs.push(TreeLimb { parent: bearer, first, ..*l });
    }
}
fn grow(m: &mut Mesh, species: Species, r: &mut RNG, base: V3, height: f32, tint: C, quality: i32) {
    match species {
        Species::Birch | Species::Oak | Species::Willow => woodland::tree(m, species, r, base, height, tint, quality),
        _ => plant(m, species, r, base, height, tint, quality),
    }
}

/// Height for a new root. A wide land grows while it is lived in, so it goes
/// by the untouched ground.
fn soil(w: &World, g: &WorldGenerator, p: V2) -> f32 { if g.shed.is_some() { g.height(p) } else { w.ground(p.x, p.y) } }

/// Limbs, bark and leaves of one plant. The same record always gives the
/// same wood, so a plant nobody touched can lose it and get it back.
pub(crate) fn wood(g: &WorldGenerator, t: &Sprout, bush: bool, tree: &mut Tree) {
    let mut r = RNG::new(t.seed);
    let m = &mut tree.shape;
    if bush {
        treeparts::record(m, specimen_id(g.seed ^ BUSHES, t.key as u32));
        let tint = foliage(t.species, g.warmth, &mut r, 0.5);
        woodland::bush(m, t.species, &mut r, tree.base, t.height, tint);
        // The stool is small, but nobody walks straight through the stems.
        tree.radius = 0.05 + 0.045 * t.height;
        return;
    }
    let down = fallen(t);
    treeparts::record(m, specimen_id(g.seed ^ if down { STUMPS } else { TREES }, t.key as u32));
    if t.dead { m.decay = rot(t); }
    if down {
        let wide = t.height * 0.026;
        let bark = 0x6a5b49;
        let limb = treeparts::rod(m, -1, TreeRole::Trunk, tree.base - Y * 0.3, tree.base + Y * r.range(0.22, 0.5), wide * 1.15, wide, 9, bark, t.species);
        roots(m, &mut r, limb, tree.base, wide, 4, bark, t.species);
        if m.decay >= woodland::SOFT { woodland::fruit(m, &mut r, Y); }
    } else {
        let tint = foliage(t.species, g.warmth, &mut r, g.field(t.p * 0.038, 83));
        grow(m, t.species, &mut r, tree.base, t.height, tint, if t.height < 2.4 { 0 } else { 1 });
        if t.dead { bare(m, 0.012); }
    }
    tree.radius = m.limbs[0].r0;
}

/// Plant the standing trees, the stumps and the bushes.
pub fn plants(w: &mut World, g: &WorldGenerator, stems: &[Sprout], bushes: &[Sprout]) {
    let first = w.forest.trees.len();
    for t in stems {
        let base = up(t.p, soil(w, g, t.p) - 0.034);
        w.forest.trees.push(Tree { base, height: if fallen(t) { 0.4 } else { t.height }, ..Default::default() });
    }
    for b in bushes {
        let base = up(b.p, soil(w, g, b.p) - 0.02);
        w.forest.trees.push(Tree { base, height: b.height, ..Default::default() });
    }
    work_each(&mut w.forest.trees[first..], |i, tree| match stems.get(i) {
        Some(t) => wood(g, t, false, tree),
        None => wood(g, &bushes[i - stems.len()], true, tree),
    });
    for (i, t) in w.forest.trees.iter().enumerate().skip(first) {
        w.trunks.push(Support { p: t.base.xz(), radius: t.radius, tree: i as i32 });
    }
}
/// Lay the trunks that came down beside their stumps. One that finds no
/// ground to rest on has long since rolled away or rotted.
pub(crate) fn trunks(w: &mut World, area: &Area, stems: &[Sprout]) {
    let g = area.g;
    for t in stems.iter().filter(|t| fallen(t)) {
        let mut r = RNG::new(hash32(t.seed ^ 0xfa11));
        let id = specimen_id(g.seed ^ TRUNKS, t.key as u32);
        let height = clamp(t.height * r.range(0.6, 0.9), 2.4, 6.);
        let turn = r.f() * TAU;
        for k in 0..5 {
            let direction = radial(turn + k as f32 * 1.26);
            let p = t.p + direction.xz() * (height * 0.5 + 0.35);
            // The whole length needs room, not only the middle.
            let free = (0..=6).all(|i| {
                let q = p + direction.xz() * (height * (i as f32 / 6. - 0.5));
                w.bed.extent.inside(q, 0.) && area.free(q) && area.plot.as_ref().map_or(&w.trunks, |n| &n.trunks).iter().all(|s| distance_squared(s.p, t.p) < 0.0001 || distance(s.p, q) > s.radius + 0.3)
            });
            if !free { continue; }
            let mut shape = Mesh { decay: rot(t), ..Default::default() };
            treeparts::record(&mut shape, id);
            grow(&mut shape, t.species, &mut RNG::new(t.seed), -Y * (height * 0.5), height, 0x526743, 1);
            bare(&mut shape, 0.014);
            if fall(w, shape, up(p, g.height(p)), direction, height, true) {
                if let Some(b) = w.forest.wood.last_mut() && b.id == id && b.shape.decay >= woodland::SOFT {
                    let above = v3(b.pose.x.y, b.pose.y.y, b.pose.z.y);
                    if woodland::fruit(&mut b.shape, &mut r, above) { b.grams = Downwood::weigh(&b.shape); }
                }
                break;
            }
        }
    }
}
/// A branch that a living tree dropped. It is the tree's own wood.
fn shed(id: u64, slot: i32, species: Species, decay: u8) -> ArtifactRef {
    let id = specimen_id(id, slot as u32);
    let mut r = RNG::new(hash32(treeparts::fold(id)));
    let mut m = Mesh { decay, ..Default::default() };
    treeparts::record(&mut m, id);
    let (length, wide) = (r.range(0.5, 1.15), r.range(0.0075, 0.0165));
    let bow = r.range(-0.05, 0.05) * length;
    let points = [(Y * (-0.5 * length), wide), (v3(bow, 0., 0.4 * bow), wide * 0.86), (Y * (0.5 * length), wide * 0.62)];
    let bark = match species { Species::Birch => 0xc9c2b4, Species::Oak => 0x6d5d4c, Species::Fir => 0x6a4f42, _ => 0x80634b };
    let limbs = crate::growth::stem(&mut m, -1, TreeRole::Branch, &points, 6, |t| shade(bark, blend(0.85, 1.05, t)), species);
    for i in 0..1 + r.pick(3) {
        let t = r.range(0.3, 0.92);
        let (k, p, rad) = crate::growth::along(&points, t);
        let side = radial(r.f() * TAU);
        let tip = p + (side + Y * r.range(0.6, 1.4)) * r.range(0.05, 0.14);
        treeparts::rod(&mut m, limbs[k], TreeRole::Branch, p, tip, max(0.0025, rad * 0.45), 0.0015, 4, shade(bark, 0.88 + 0.03 * i as f32), species);
    }
    let mut a = treeparts::to_artifact(&m, id).expect("a shed branch is sound timber");
    // The low bits place each piece of a pile beside the others.
    let own = std::sync::Arc::make_mut(&mut a);
    own.seed = own.seed & !31 | (slot & 31) as u32;
    a
}

/// Everything a hand can pick up: shed wood, stone, flax, reeds and brambles.
pub(crate) fn finds(w: &mut World, area: &Area, e: &Ecology) {
    let g = area.g;
    let surroundings = Surroundings::new(w);
    let nodes = gather(area, 82, 4, |Site { mut r, p, h, dry, key }, row| {
        if dry < 0.045 || !area.clear(&w.trunks, p, 0.30) || area.stony(&w.stone_contact, &surroundings, p, h) { return; }
        let s = e.site(p);
        let biome = e.biome(p, &s);
        let stratum = g.stratum(p, h);
        let mineral = stratum > 0.65;
        // Shares of shed wood, driftwood, flax, reed, bramble and stone.
        let shares: [f32; 6] = match biome {
            Biome::Oakwood => [0.17, 0., 0.03, 0., 0.045, 0.02],
            Biome::Birchwood => [0.16, 0., 0.07, 0., 0.025, 0.03],
            Biome::Pinewood => [0.12, 0., 0.03, 0., 0.01, 0.05],
            Biome::Firwood => [0.17, 0., 0.01, 0., 0.02, 0.07],
            Biome::Carr => [0.14, 0.02, 0.06, 0.14, 0.09, 0.02],
            Biome::Marsh => [0., 0.02, 0.01, 0.62, 0., 0.],
            Biome::Meadow => [0.01, 0.01, 0.30, 0.02, 0.01, 0.02],
            Biome::Heath => [0.04, 0., 0.08, 0., 0.02, 0.07],
            Biome::Crag => [0.02, 0., 0.02, 0., 0., 0.24],
            Biome::Shore => [0., 0.09, 0.01, 0.01, 0., 0.10],
        };
        let mut q = r.f();
        let Some(kind) = shares.iter().position(|&part| { let hit = q < part; q -= part; hit }) else { return };
        let mut node = Resource { p: up(p, h), seed: r.seed, ..Default::default() };
        let source = specimen_id(g.seed ^ 0xb385b1263000 ^ ((kind as u64 + 8) << 48), key as u32);
        match kind {
            0 | 1 => {
                let species = if kind == 1 { [Species::Willow, Species::Pine, Species::Birch][r.pick(3) as usize] } else { e.leader(p, biome) };
                // Damp ground softens a branch. The sea dries and salts it.
                let decay = if kind == 1 { 0 } else { (r.f() * (40. + 120. * s.wet)) as u8 };
                for i in 0..1 + r.pick(3) { node.objects.push(shed(source, i, species, decay)); }
            }
            5 => {
                let ore = mineral && r.chance(0.32);
                if ore { node.tool = Item::Pick; }
                for i in 0..1 + r.pick(3) {
                    let id = specimen_id(source, i as u32);
                    let mut a = if ore { forage::grow(Item::Stone, id, i, true, false) } else { forage::loose_stone(id, i, dry < 1.5) };
                    if ore && stratum > 0.87 {
                        let rich = std::sync::Arc::make_mut(&mut a);
                        rich.matter.ore = (rich.milligrams() as f64 * (0.45 + 0.28 * r.f() as f64)).round() as i64;
                        for v in &mut rich.shape.v { v.tint(mix_color(v.albedo, 0xb1562b, 0.59)); }
                    }
                    node.objects.push(a);
                }
            }
            _ => for i in 0..4 + r.pick(5) {
                let id = specimen_id(source, i as u32);
                node.objects.push(match kind { 3 => forage::reed(id, i), 4 => forage::bramble(id, i), _ => forage::grow(Item::Fibre, id, i, false, false) });
            },
        }
        row.push(node);
    });
    w.survival.nodes.extend(nodes);
}

/// Grass, sedge, heather and ferns. They share the roots, bends and cuts of
/// the meadow, so all of them can be trodden on and mown.
pub(crate) fn carpet(w: &mut World, area: &Area, e: &Ecology) {
    let g = area.g;
    let surroundings = Surroundings::new(w);
    let field = gather(area, 415, 6, |Site { mut r, p, h, dry, .. }, row| {
        if dry < 0.06 || h > 30. { return; }
        let (patch, green) = (g.field(p * 0.32, 42), g.field(p * 0.052, 7));
        let s = e.quick(p);
        // Chance of a tuft, its height and its two colours.
        let (share, size, low, high) = match s {
            Biome::Meadow => (0.92, r.range(0.17, 0.44), 0x5f9142, 0xd9d468),
            Biome::Marsh => (0.95, r.range(0.30, 0.68), 0x5d7a3d, 0xb3ad55),
            Biome::Carr => (0.70, r.range(0.15, 0.42), 0x4d7d3d, 0xa4b552),
            Biome::Birchwood => (0.62, r.range(0.10, 0.27), 0x66953f, 0xcdd062),
            Biome::Oakwood => (0.34, r.range(0.09, 0.24), 0x4b7a37, 0x9fae4a),
            Biome::Heath => (0.80, r.range(0.09, 0.20), 0x6b5a48, 0xa3617f),
            Biome::Pinewood => (0.15, r.range(0.08, 0.20), 0x6e7a3c, 0xb79f55),
            Biome::Firwood => (0.13, r.range(0.07, 0.17), 0x3f6a3c, 0x7f9a4d),
            Biome::Crag => (0.13, r.range(0.07, 0.17), 0x748145, 0xb8ae62),
            Biome::Shore => (0.09, r.range(0.14, 0.36), 0x8f9a55, 0xd6cc86),
        };
        if !r.chance(share * (0.38 + 0.8 * patch)) || area.stony(&w.stone_contact, &surroundings, p, h) { return; }
        // Ferns fill the shade in drifts.
        let fern = matches!(s, Biome::Oakwood | Biome::Firwood | Biome::Carr | Biome::Birchwood) && g.field(p * 0.11, 57) > 0.60 && r.chance(0.5);
        if fern {
            let tint = mix_color(0x3f7a34, 0x8aa443, 0.6 * green + 0.3 * r.f());
            let tall = r.range(0.22, 0.46);
            let turn = r.f() * TAU;
            let fronds = 8 + r.pick(4);
            row.extend((0..fronds).map(|k| {
                let n = radial(turn + k as f32 * 2.4 + r.range(-0.3, 0.3));
                let reach = tall * r.range(0.65, 1.15);
                crate::grass_pose::Stem::shoot(p + n.xz() * 0.02, n.xz() * reach, cross(Y, n).xz() * (0.062 * reach), tall * r.range(0.45, 1.05), shade(tint, r.range(0.85, 1.12)))
            }).collect::<Vec<_>>());
            return;
        }
        let c = mix_color(low, high, 0.37 * green + 0.46 * patch);
        let count = 3 + r.pick(3);
        row.extend(tuft_stems(&mut r, up(p, h), size * (0.62 + 0.76 * patch), c, count));
    });
    w.meadow.plant_field(&mut w.bed, field);
}
pub(crate) fn flowers(w: &mut World, area: &Area, e: &Ecology) -> Res {
    let g = area.g;
    scatter(area, 102, 7, |Site { mut r, p, h, dry, .. }| {
        let stony = match &area.plot { Some(_) => area.stony(&w.stone_contact, &Surroundings::new(w), p, h), None => w.stone_contact.height(w, p, h) > h };
        if dry < 0.22 || stony { return Ok(()); }
        let share = match e.quick(p) { Biome::Meadow => 0.62, Biome::Birchwood => 0.24, Biome::Oakwood => 0.10, Biome::Heath => 0.12, Biome::Carr => 0.12, Biome::Crag => 0.03, _ => 0. };
        if !r.chance(share * (0.25 + 1.5 * g.field(p * 0.14, 19))) { return Ok(()); }
        let kind = r.pick(4);
        let petals = [0xffa02b, 0xfff8ca, 0xd88ce7, 0xe55334][kind as usize];
        for _ in 0..3 {
            let q = p + r.disk() * 0.26;
            let first = w.props.v.len();
            let tall = r.range(0.19, 0.42);
            wildflower(&mut w.props, &mut r, up(q, g.height(q)), tall, petals, kind % 3);
            w.anchor(first, q)?;
        }
        Ok(())
    })
}
