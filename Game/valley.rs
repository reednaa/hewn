use crate::boulders::{rock, Rock, RIVER, WEATHERED};
use crate::ecology::{Biome, Ecology};
use crate::growth::plant;
use crate::undergrowth;
pub use crate::world_generator::*;
use crate::error::{fail, Res};
use crate::hauling::Surroundings;
use crate::work_ranges::work_each;
use crate::world::*;

pub struct SpawnResolver;
impl SpawnResolver {
    fn safe(w: &World, p: V2) -> bool {
        if !w.bed.extent.inside(p, 2.) { return false; }
        let h = w.ground(p.x, p.y);
        if h < w.terrain.as_ref().map_or(0., |g| g.level(p)) + 0.16 || w.water_depth(p) > 0.02 { return false; }
        let level = |d: V2| (w.ground(p.x + d.x, p.y + d.y) - h).abs() <= 0.155;
        [v2(0.31, 0.), v2(-0.31, 0.), v2(0., 0.31), v2(0., -0.31)].into_iter().all(level)
            && distance(w.constrain(p, p, 0.), p) <= 0.01
            && w.trunks.iter().all(|t| distance_squared(t.p, p) >= sq(0.63 + t.radius))
            && w.stone_contact.height(w, p, h) <= h + 0.04
    }
    /// The best view over a three metre walk that starts at a point.
    fn consider(w: &World, p: V2) -> Option<(f32, Eye)> {
        if !Self::safe(w, p) { return None; }
        let feet = up(p, w.ground(p.x, p.y));
        let solids = [(&w.rock_index, &w.props), (&w.forest.index, &w.forest.standing)];
        if solids.iter().any(|(index, mesh)| index.trace(mesh, feet, feet + Y * 1.95, &mut { V3::ZERO })) { return None; }
        let mut best: Option<(f32, Eye)> = None;
        for k in 0..12 {
            let e = Eye::new(feet + Y * 1.58, k as f32 * TAU / 12., -0.125);
            let ahead = e.forward().xz();
            let walk = (1..=12).all(|j| {
                let (last, q) = (p + ahead * ((j - 1) as f32 * 0.25), p + ahead * (j as f32 * 0.25));
                Self::safe(w, q) && distance(w.constrain(q, last, 0.), q) <= 0.01
            });
            if !walk { continue; }
            // Nor with growth around the legs on the way out.
            if w.base.revision >= WorldSpec::WOODS && (0..=12).any(|j| w.tangle(p + ahead * (j as f32 * 0.25)) > 0.05) { continue; }
            // Do not wake up inside a bush or behind a bough.
            if w.base.revision >= WorldSpec::WOODS && [-0.35, 0., 0.35].iter().any(|turn| {
                let to = e.p + Eye::new(e.p, e.yaw + turn, -0.05).forward() * 2.4;
                solids.iter().any(|(index, mesh)| index.trace(mesh, e.p, to, &mut { V3::ZERO }))
            }) { continue; }
            let mut score = 0.;
            for j in -1..=1 {
                let view = Eye::new(e.p, e.yaw + j as f32 * 0.46, -0.035).forward();
                let mut tip = e.p + view * 57.;
                for (index, mesh) in solids { let mut hit = V3::ZERO; if index.trace(mesh, e.p, tip, &mut hit) { tip = hit; } }
                let range = distance(tip, e.p);
                let hill = (0..).map(|i| 3. + 2. * i as f32).take_while(|&d| d < range)
                    .find(|&d| { let q = e.p + view * d; w.ground(q.x, q.z) > q.y });
                score += hill.unwrap_or(range).sqrt() * if j != 0 { 1. } else { 1.5 };
            }
            if best.is_none_or(|b| score > b.0) { best = Some((score, e)); }
        }
        best
    }
    /// The tests are read-only. Spawn choice cannot create a clearing or
    /// change any plant, deposit or neighbouring specimen.
    pub fn find(w: &World) -> Res<Eye> { Self::near(w, V2::ZERO, 115) }
    pub fn near(w: &World, centre: V2, reach: i32) -> Res<Eye> {
        for ring in 0..reach {
            let mut best: Option<(f32, Eye)> = None;
            let mut offer = |x: i32, z: i32| if let Some(c) = Self::consider(w, centre + v2(x as f32, z as f32)) {
                if best.is_none_or(|b| c.0 > b.0) { best = Some(c); }
            };
            for i in -ring..=ring {
                offer(i, ring);
                if ring > 0 { offer(i, -ring); }
                if i > -ring && i < ring { offer(ring, i); offer(-ring, i); }
            }
            if let Some((_, eye)) = best { return Ok(eye); }
        }
        fail!("No walkable land found for this seed")
    }
}

/// The land that is being grown: a whole small world, or one plot of a wide
/// one together with what its neighbours will hold. A plot therefore grows
/// the same whichever of them exist already.
pub(crate) struct Area<'a> { pub g: &'a WorldGenerator, pub plot: Option<crate::plots::Near> }
impl std::ops::Deref for Area<'_> { type Target = WorldGenerator; fn deref(&self) -> &WorldGenerator { self.g } }
impl<'a> Area<'a> {
    pub fn whole(g: &'a WorldGenerator) -> Self { Area { g, plot: None } }
    /// Whether a place is this far from every trunk.
    pub fn clear(&self, trunks: &[Support], p: V2, margin: f32) -> bool {
        clear(self.plot.as_ref().map_or(trunks, |n| &n.trunks), p, margin)
    }
    /// Whether a fallen trunk can lie over a place.
    pub fn free(&self, p: V2) -> bool { self.plot.as_ref().is_none_or(|n| n.rocks.iter().all(|&(q, size)| distance(p, q) > size + 0.2)) }
    /// Whether rock lies over the ground at a place.
    pub fn stony(&self, stone: &StoneContact, surroundings: &Surroundings, p: V2, h: f32) -> bool {
        match &self.plot {
            Some(n) => n.rocks.iter().any(|&(q, size)| distance_squared(p, q) < sq(size)),
            None => stone.height(surroundings, p, h) > h + 0.01,
        }
    }
}
/// One candidate of a jittered grid over the valley. `dry` is its height
/// above the water level.
pub(crate) struct Site { pub r: RNG, pub p: V2, pub h: f32, pub dry: f32, pub key: i32 }
/// Independent per-site streams make a plant's shape independent of
/// streaming order and of the number of other plants that succeeded.
fn site(g: &WorldGenerator, n: i32, stream: u32, key: i32) -> Site {
    let mut r = RNG::new(hash32(stream ^ key as u32));
    let jitter = v2(r.range(0.12, 0.88), r.range(0.12, 0.88));
    let p = (v2((key % n) as f32, (key / n) as f32) + jitter) * ((g.extent().metres - 2) as f32 / n as f32) - (g.extent().half() - 1.);
    let h = g.height(p);
    Site { r, p, h, dry: h - g.level(p), key }
}
/// Rows of a grid and the places in each. `n` is the count along 240 m.
fn rows(area: &Area, n: i32) -> (i32, std::ops::Range<i32>, std::ops::Range<i32>) {
    let Some(near) = &area.plot else { return (n, 0..n, 0..n) };
    let across = area.extent().metres - 2;
    let n = (n as f32 * across as f32 / 238.).round() as i32;
    let at = |v: f32| ((v + across as f32 * 0.5) * n as f32 / across as f32).floor() as i32;
    let range = |lo: f32| (at(lo) - 1).max(0)..(at(lo + crate::plots::SIDE as f32) + 2).min(n);
    (n, range(near.low.y), range(near.low.x))
}
fn within(area: &Area, p: V2) -> bool { area.plot.as_ref().is_none_or(|n| n.holds(p)) }
pub(crate) fn scatter(area: &Area, n: i32, kind: u32, mut visit: impl FnMut(Site) -> Res) -> Res {
    let stream = area.stream(kind);
    let (n, down, across) = rows(area, n);
    for z in down { for x in across.clone() {
        let s = site(area, n, stream, z * n + x);
        if within(area, s.p) { visit(s)?; }
    } }
    Ok(())
}
/// Rows can grow independently once rocks have been placed. Merge them in
/// scatter order so resource and blade IDs are stable across worker counts.
pub(crate) fn gather<T: Send>(area: &Area, n: i32, kind: u32, visit: impl Fn(Site, &mut Vec<T>) + Sync) -> Vec<T> {
    let stream = area.stream(kind);
    let (n, down, across) = rows(area, n);
    let mut out: Vec<_> = down.clone().map(|_| Vec::new()).collect();
    work_each(&mut out, |i, row| {
        for x in across.clone() {
            let s = site(area, n, stream, (down.start + i as i32) * n + x);
            if within(area, s.p) { visit(s, row); }
        }
    });
    let mut all = Vec::with_capacity(out.iter().map(Vec::len).sum());
    for mut row in out { all.append(&mut row); }
    all
}
pub(crate) fn clear(trunks: &[Support], p: V2, margin: f32) -> bool { trunks.iter().all(|t| distance_squared(p, t.p) >= sq(margin + t.radius)) }

/// Grow a complete generated world.
pub fn valley(w: &mut World) -> Res {
    let Some(terrain) = w.base.terrain.clone() else { fail!("The valley has no terrain") };
    let g = &*terrain;
    let revision = w.base.revision;
    w.bed.open(terrain.clone());
    w.meadow.expand(&w.bed);
    w.housing.extent = w.bed.extent;
    w.storage.extent = w.bed.extent;
    w.housing.expanded = true;
    w.storage.expanded = true;
    w.sun = unit(v3(-0.61, 0.49 + 0.41 * g.rain, 0.42 - 0.26 * g.warmth));
    // Extend the same field beyond the study area, so a ridge has the same
    // profile from both directions. This outer band is visual scenery.
    let (half, step) = (g.extent().metres / 2, if g.shed.is_some() { 10 } else { 4 });
    let reach = half + 240;
    let row = |z: i32| -> Vec<V3> {
        (-reach / step..=reach / step).map(|i| { let p = v2((i * step) as f32, z as f32); up(p, g.height(p)) }).collect()
    };
    let reach = reach / step * step;
    let mut near = row(-reach);
    for z in (-reach..reach).step_by(step as usize) {
        let far = row(z + step);
        for (i, x) in (-reach..reach).step_by(step as usize).enumerate() {
            if (-half..half).contains(&x) && (-half..half).contains(&z) { continue; }
            let a = near[i];
            w.land.quad(a, far[i], far[i + 1], near[i + 1], g.tint(a.xz(), a.y), HIGHLAND);
        }
        near = far;
    }
    if g.shed.is_some() { return crate::plots::Plots::open(w, g); }
    let area = &Area::whole(g);
    let woods = (revision >= WorldSpec::WOODS).then(|| Ecology::new(g));
    let stems = woods.as_ref().map_or(Vec::new(), Ecology::trees);
    if let Some(e) = &woods { undergrowth::plants(w, g, &stems, &e.bushes(&stems)); }
    // Assign tree IDs in scatter order, then grow the independent crowns.
    let first_tree = w.forest.trees.len();
    let mut crowns = Vec::new();
    if woods.is_none() { scatter(area, 48, 2, |Site { mut r, p, h, dry, key }| {
        let f = g.forest(p);
        if dry < 0.31 || h > 32. || !r.chance(0.013 + smooth(0.51, 0.87, f) * 0.47) { return Ok(()); }
        let tall = r.range(3.1, 8.6);
        let radius = tall * 0.036;
        let base = up(p, w.ground(p.x, p.y) - 0.034);
        w.trunks.push(Support { p, radius, tree: w.forest.trees.len() as i32 });
        w.forest.trees.push(Tree { base, height: tall, radius, ..Default::default() });
        let m = &mut w.forest.trees.last_mut().unwrap().shape;
        treeparts::record(m, specimen_id(g.seed ^ 0x9252be40a672b020, key as u32));
        let broad = r.f() < 0.16 + 0.6 * g.warmth && h < 15.;
        let grove = g.field(p * 0.038, 83);
        let detail = if grove > 0.74 && f > 0.72 { 2 } else { 1 };
        let tint = if broad {
            let c = if g.warmth > 0.57 { mix_color(0xb6401d, 0xffce40, r.f()) } else { mix_color(0x50873b, 0xe1cf50, r.f()) };
            mix_color(c, 0xfad779, 0.28 * grove)
        } else {
            mix_color(0x194844, 0x87a349, 0.33 * r.f() + 0.67 * grove)
        };
        crowns.push((r, broad, tint, detail));
        Ok(())
    })?; }
    if woods.is_none() { work_each(&mut w.forest.trees[first_tree..], |i, tree| {
        let (mut r, broad, tint, detail) = crowns[i];
        // Firs take over from pines on the high slopes.
        let species = if broad { treeparts::Species::Maple } else if revision != WorldSpec::FACETED && tree.base.y > 13.5 { treeparts::Species::Fir } else { treeparts::Species::Pine };
        plant(&mut tree.shape, revision, species, &mut r, tree.base, tree.height, tint, detail);
    }); }
    let stones = w.props.v.len();
    rocks(w, area, woods.as_ref())?;
    let mut rocks: Vec<_> = w.props.v[stones..].chunks_mut(2048).collect();
    if revision == WorldSpec::FACETED { work_each(&mut rocks, |_, block| World::tint_stones(block, |p| w.bed.ground(p))); }
    w.forest.rebuild(false);
    w.index_rocks();
    let surroundings = Surroundings::new(w);
    let nodes = if woods.is_some() { Vec::new() } else { gather(area, 59, 4, |Site { mut r, p, h, dry, key }, row| {
        if dry < 0.045 || !clear(&w.trunks, p, 0.41) || w.stone_contact.height(&surroundings, p, h) > h + 0.01 { return; }
        let (wet, f) = (g.moisture_at(p, h, dry), g.forest(p));
        let stratum = g.stratum(p, h);
        let mineral = stratum > 0.65;
        let q = r.f();
        let item = if q < 0.29 && f > 0.50 { Item::Stick }
            else if q < 0.58 && wet > 0.16 && f < 0.79 { Item::Fibre }
            else if q > 0.79 && (mineral || dry < 1.5 || h > 8.) { Item::Stone }
            else { return };
        let mut node = Resource { p: up(p, h), seed: r.seed, ..Default::default() };
        let ore = item == Item::Stone && mineral && r.chance(0.32);
        if ore { node.tool = Item::Pick; }
        let source = specimen_id(g.seed ^ 0xb385b1263000 ^ ((item as u64) << 48), key as u32);
        let n = if item == Item::Fibre { 4 + r.pick(5) } else { 1 + r.pick(3) };
        for i in 0..n {
            let id = specimen_id(source, i as u32);
            let mut a = if item == Item::Stone && !ore { forage::loose_stone(id, i, dry < 1.5) }
                else { forage::grow(item, id, i, ore, false) };
            if ore && stratum > 0.87 {
                let rich = std::sync::Arc::make_mut(&mut a);
                rich.matter.ore = (rich.milligrams() as f64 * (0.45 + 0.28 * r.f() as f64)).round() as i64;
                for v in &mut rich.shape.v { v.tint(mix_color(v.albedo, 0xb1562b, 0.59)); }
            }
            node.objects.push(a);
        }
        row.push(node);
    }) };
    w.survival.nodes.extend(nodes);
    if let Some(e) = &woods {
        undergrowth::finds(w, area, e);
        undergrowth::trunks(w, area, &stems);
    }
    // Stormfall keeps its crown. A bare building pole should come from a cut.
    if woods.is_none() { scatter(area, 23, 8, |Site { mut r, p, h, dry, key }| {
        if dry < 0.15 || h > 22. || g.forest(p) < 0.58 || !r.chance(0.23) || !clear(&w.trunks, p, 1.85) { return Ok(()); }
        let id = specimen_id(g.seed ^ 0xda2a6721d857, key as u32);
        let direction = radial(r.f() * TAU);
        let mut shape = Mesh::default();
        treeparts::record(&mut shape, id);
        let height = r.range(2.6, 4.3);
        plant(&mut shape, revision, treeparts::Species::Pine, &mut r, -Y * (height * 0.5), height, 0x526743, 1);
        fall(w, shape, up(p, h), direction, height, revision > WorldSpec::FACETED);
        Ok(())
    })?; }
    w.forest.now = w.age;
    if !w.forest.wood.is_empty() { w.forest.rebuild(false); }
    w.survival.remember();
    Survival::restore_world(w);
    if let Some(e) = &woods {
        undergrowth::carpet(w, area, e);
        undergrowth::flowers(w, area, e)?;
        return finish(w, g, revision);
    }
    let surroundings = Surroundings::new(w);
    let field = gather(area, 415, 6, |Site { mut r, p, h, dry, .. }, row| {
        if dry < 0.125 || h > 23. { return; }
        let (patch, green) = (g.field(p * 0.32, 42), g.field(p * 0.052, 7));
        if !r.chance(0.24 + 0.74 * patch) || w.stone_contact.height(&surroundings, p, h) > h + 0.01 { return; }
        let c = mix_color(if g.region == Region::Heath { 0x997535 } else { 0x478348 }, 0xdedd64, 0.37 * green + 0.46 * patch);
        let size = r.range(0.092, 0.33) * (0.56 + patch);
        let count = 3 + r.pick(4);
        row.extend(tuft_stems(&mut r, up(p, h), size, c, count));
    });
    w.meadow.plant_field(&mut w.bed, field);
    scatter(area, 102, 7, |Site { mut r, p, h, dry, .. }| {
        if dry < 0.22 || h > 17. || g.field(p * 0.14, 19) < 0.70 || w.stone_contact.height(w, p, h) > h { return Ok(()); }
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
    })?;
    finish(w, g, revision)
}
/// The size of the rocks at a place, if there are any.
fn quarry(g: &WorldGenerator, woods: Option<&Ecology>, r: &mut RNG, p: V2, h: f32) -> Option<f32> {
    let strata = smooth(0.53, 1., g.stratum(p, h));
    // Outcrops follow their bed of rock. Deep soil hides it.
    let (share, scale) = match woods.map(|e| e.quick(p)) {
        None => (0.12 + 0.5 * strata, if h > 10. { 2.9 } else { 1. }),
        Some(Biome::Crag) => (0.34 + 0.5 * strata, 2.6),
        Some(Biome::Firwood) => (0.14 + 0.34 * strata, 1.8),
        Some(Biome::Heath | Biome::Pinewood) => (0.06 + 0.34 * strata, 1.5),
        Some(Biome::Shore) => (0.16, 0.9),
        Some(Biome::Marsh | Biome::Meadow) => (0.012, 0.8),
        Some(_) => (0.04 + 0.22 * strata, 1.1),
    };
    if !r.chance(share) { return None; }
    let size = r.range(0.18, 0.8) * scale;
    Some(size)
}
/// Where rock covers the ground near a plot, for things that need soil.
pub(crate) fn boulders(area: &Area, e: &Ecology) -> Vec<(V2, f32)> {
    let mut out = Vec::new();
    let _ = scatter(area, 65, 3, |Site { mut r, p, h, .. }| {
        if let Some(size) = quarry(area, Some(e), &mut r, p, h) && area.clear(&[], p, size) { out.push((p, size * 1.25)); }
        Ok(())
    });
    out
}
pub(crate) fn rocks(w: &mut World, area: &Area, woods: Option<&Ecology>) -> Res {
    let g = area.g;
    let revision = w.base.revision;
    scatter(area, 65, 3, |Site { mut r, p, h, dry, .. }| {
        let Some(size) = quarry(g, woods, &mut r, p, h) else { return Ok(()) };
        if !area.clear(&w.trunks, p, size) { return Ok(()); }
        let base = up(p, h - 0.28 * size);
        let c = mix_color(0x6d7173, 0xf2d8ad, r.f());
        // The bedrock changes over hundreds of metres. Beds high in the
        // section are harder than those by the river.
        let kind = match (g.region, g.field(p * 0.011, 131) + 0.012 * h) {
            (Region::Highlands | Region::Overlook, f) if f > 0.42 => Rock::Slate,
            (Region::Estuary | Region::Islands, f) if f > 0.47 => Rock::Chalk,
            (_, f) if f > 0.5 => Rock::Sandstone,
            _ => Rock::Granite,
        };
        for _ in 0..1 + r.pick(4) {
            let a = size * r.range(0.54, 1.09);
            let q = base + up(r.disk() * size * 0.68, 0.);
            let first = w.props.v.len();
            let radius = v3(a, a * r.range(0.55, 1.59), a * 0.84);
            let tint = shade(c, r.range(0.83, 1.08));
            rock(&mut w.props, revision, kind, if dry < 1.5 { RIVER } else { WEATHERED }, &mut r, q, radius, tint);
            w.place_anchor(first, q.xz())?;
        }
        Ok(())
    })
}
fn finish(w: &mut World, g: &WorldGenerator, revision: i32) -> Res {
    Blossoms::grow(w);
    if revision > WorldSpec::FACETED { bury_stones(w, g); }
    w.update_cover();
    w.water.create(g);
    WaterSystem::barriers(w);
    w.spawn = SpawnResolver::find(w)?;
    Ok(())
}
/// Stones set in the soil: many in a gravel bed by the water, fewer in the
/// gravel of the hills and a stray one in earth. They come after every other
/// find, so the finds of an earlier save keep their places in the list.
pub(crate) fn buried(w: &World, area: &Area) -> Vec<Resource> {
    let g = area.g;
    let surroundings = Surroundings::new(w);
    let (trunks, stone, extent) = (&w.trunks, &w.stone_contact, w.bed.extent);
    let origin = specimen_id(g.seed ^ 0x51ab5c0e7f21, 91);
    gather(area, 300, 91, |Site { mut r, p, h, dry, key }, row| {
        if dry < -0.35 || h > 26. { return; }
        let shore = 1. - smooth(0.4, 1.6, dry);
        let bed = g.skin(p, h, h - dry) == crate::matter::GRAVEL;
        let share = if bed { blend(0.11, 0.85, shore) } else { blend(0.006, 0.05, shore) };
        if !r.chance(share) { return; }
        // The river leaves its stones in drifts.
        let count = if bed && shore > 0.5 { 1 + r.pick(4) } else { 1 };
        for i in 0..count {
            let q = if i == 0 { p } else { p + r.disk() * 0.36 };
            let h = g.height(q);
            let size = 0.04 + 0.11 * sq(r.f()) * if bed { 1. } else { 0.7 };
            let (seed, rock) = (hash32(r.seed ^ i as u32), r.pick(2) as u32);
            if !extent.inside(q, 0.5) || !area.clear(trunks, q, 0.12) || area.stony(stone, &surroundings, q, h) { continue; }
            let id = specimen_id(specimen_id(origin, key as u32), i as u32);
            row.push(Resource { p: up(q, h), seed, objects: vec![forage::field_stone(id, size, rock)], ..Default::default() });
        }
    })
}
fn bury_stones(w: &mut World, g: &WorldGenerator) {
    let mut nodes = buried(w, &Area::whole(g));
    // A valley of gravel keeps an even share of them, so that a save has room
    // for everything a player may add.
    const MOST: usize = 4500;
    if nodes.len() > MOST {
        let rank = |n: &Resource| n.objects[0].id;
        let mut ranks: Vec<u64> = nodes.iter().map(rank).collect();
        let last = *ranks.select_nth_unstable(MOST - 1).1;
        nodes.retain(|n| rank(n) <= last);
    }
    w.survival.finds = w.survival.nodes.len();
    w.survival.nodes.extend(nodes);
    w.survival.remember();
    Survival::restore_world(w);
}
/// Lay a fallen crown on the ground around `p`. Reports whether it found a rest.
/// `at` carries the generated height, which its saved world was grown with.
pub(crate) fn fall(w: &mut World, mut shape: Mesh, at: V3, direction: V3, height: f32, laid: bool) -> bool {
    let id = shape.tree_id;
    let (p, h) = (at.xz(), at.y);
    let mut pose = shaping::along_ref(up(p, h), direction, Y);
    if laid {
        // Lie along the slope rather than across it.
        let end = direction * (height * 0.5);
        let (a, b) = (p - end.xz(), p + end.xz());
        if !w.bed.extent.inside(a, 0.) || !w.bed.extent.inside(b, 0.) { return false; }
        let (a, b) = (up(a, w.ground(a.x, a.y)), up(b, w.ground(b.x, b.y)));
        pose = lay(w, &shape, a, b);
        crush(w, &mut shape, &pose);
    }
    let mut lift = f32::NEG_INFINITY;
    for v in &shape.v {
        let q = pose.point(v.pos());
        if !w.bed.extent.inside(q.xz(), 0.) { return false; }
        let floor = w.ground(q.x, q.z);
        if (floor - h).abs() > 0.34 || w.stone_contact.height(w, q.xz(), floor) > floor + 0.015 { return false; }
        if v.attrs & 255 != LEAF { lift = max(lift, floor - q.y); }
    }
    if !lift.is_finite() { return false; }
    pose.origin.y += lift;
    let mut body = Downwood { id, grams: Downwood::weigh(&shape), shape, pose, ..Default::default() };
    body.resting = !body.wake();
    if laid {
        for _ in 0..4 { Forest::settle_leaves(w, &mut body, 1. / 120., true); }
        // Both halves of the stem have found ground, so it has long been at rest.
        let gap = under(w, &body.shape, &body.pose);
        body.resting = gap.iter().all(|g| g.0 < 0.03);
    }
    w.forest.wood.push(body);
    true
}
/// The space under the bark of each half of a stem, and how far along it is.
fn under(w: &World, shape: &Mesh, pose: &shaping::Frame) -> [(f32, f32); 2] {
    let mut gap = [(f32::INFINITY, 0.); 2];
    for l in shape.limbs.iter().filter(|l| l.role == TreeRole::Trunk) {
        for v in &shape.v[l.first as usize..(l.first + l.count) as usize] {
            let q = pose.point(v.pos());
            let space = q.y - w.ground(q.x, q.z);
            let half = &mut gap[(v.y > 0.) as usize];
            if space < half.0 { *half = (space, v.y); }
        }
    }
    gap
}
/// Lay a stem along the slope with both halves of its bark on the ground.
fn lay(w: &World, shape: &Mesh, mut a: V3, mut b: V3) -> shaping::Frame {
    let along = |a: V3, b: V3| shaping::along_ref((a + b) * 0.5, b - a, Y);
    for _ in 0..5 {
        let [(g0, y0), (g1, y1)] = under(w, shape, &along(a, b));
        let half = length(b - a) * 0.5;
        let (low, tilt) = if y1 - y0 > 0.3 { (g0, (g1 - g0) / (y1 - y0)) } else { (min(g0, g1), 0.) };
        a.y -= low + tilt * (-half - y0);
        b.y -= low + tilt * (half - y0);
    }
    along(a, b)
}
/// The boughs and roots under a stem broke off when it came down, long ago.
fn crush(w: &World, shape: &mut Mesh, pose: &shaping::Frame) {
    for j in (1..shape.limbs.len()).rev() {
        // Each cut also takes the limbs beyond it off the stem.
        let Some(&l) = shape.limbs.get(j) else { continue };
        if !matches!(l.role, TreeRole::Branch | TreeRole::Root) || shape.limbs[l.parent as usize].role != TreeRole::Trunk { continue; }
        let mut beyond = vec![false; shape.limbs.len()];
        let mut below = false;
        for (i, m) in shape.limbs.iter().enumerate().skip(j) {
            beyond[i] = i == j || (m.parent >= 0 && beyond[m.parent as usize]);
            if !beyond[i] || m.role == TreeRole::Foliage { continue; }
            below |= shape.v[m.first as usize..(m.first + m.count) as usize].iter().any(|v| {
                let q = pose.point(v.pos());
                q.y < w.ground(q.x, q.z)
            });
        }
        if !below { continue; }
        let cut = treeparts::cut_at(shape, j as i32, 0.);
        treeparts::split(shape, cut, &mut Mesh::default());
    }
    for s in &mut shape.scars { (s.torn, s.born, s.died) = (true, 1, 1); }
}
