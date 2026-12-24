//! Wood rots where it is damp, whoever put it there. The same law takes a shed
//! branch in the litter within a day and leaves a dressed oak post on a stone
//! footing sound for weeks: thickness, bark, contact with the ground, species
//! and wetness make the whole difference.
use crate::world::work::strength;
use crate::woodland;
use crate::nature::{self, Exposure, SPELL, damp, exposure};
use crate::world::treeparts::{self, Species};
use crate::world::*;
use std::sync::Arc;

/// Hours for one centimetre of bare pine in the open to rot through.
const CENTIMETRE: f32 = 7.;
/// Rot at which a piece no longer holds together.
pub const DUST: u8 = 255;

/// How a piece meets the ground.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Contact { /** Its whole length in the litter. */ Lying, /** One end in the soil. */ Foot, Clear }

/// Seconds until sound wood falls apart in this place.
pub fn life(species: Species, radius: f32, bark: bool, contact: Contact, open: Exposure) -> f32 {
    let kind = match species { Species::Oak => 2.6, Species::Juniper => 2., Species::Birch | Species::Willow => 0.85, _ => 1. };
    let air = 0.04 + open.wet * match contact { Contact::Lying => 1.5, Contact::Foot => 0.62, Contact::Clear => 0.32 };
    // Wood kept under water gets no air. It lasts longer than wood in wet soil.
    let air = if open.drowned { 0.35 } else { air };
    3600. * CENTIMETRE * kind * (radius / 0.01).clamp(0.3, 40.).powf(0.62) * if bark { 0.62 } else { 1. } / air * 1.6
}
/// How many of the 255 grades of rot this visit adds.
fn grades(life: f32, key: u64, age: u64) -> u8 {
    let due = 255. * SPELL / life;
    let draw = crate::nature::chance(key, age, 5);
    (due.floor() + (draw < due.fract()) as i32 as f32) as u8
}
fn species(m: &Mesh) -> Species { m.v.iter().find_map(|v| v.grain()).map_or(Species::Pine, |g| g.species) }
fn grained(m: &Mesh) -> bool { m.v.iter().any(|v| v.grained()) }

/// The weather on a fitted member. Its own top must not count as a roof.
fn around(w: &World, j: &work::Joint) -> Exposure {
    let mut bounds = shaping::Extents::default();
    for v in &j.article().shape.v { bounds.add(j.pose.point(v.pos())); }
    if !bounds.hi.y.is_finite() { bounds.add(j.pose.origin); }
    let p = bounds.mid();
    let open = exposure(w, up(p.xz(), bounds.hi.y), damp(w, p.xz()));
    let foot = up(p.xz(), bounds.lo.y);
    if w.terrain.is_some() && w.water.height(p.xz()) > max(foot.y, w.ground(p.x, p.z)) + 0.02 { Exposure { wet: 1., ..open } } else { open }
}
/// The fitted member that somebody looks at, and its condition.
pub fn aimed(w: &World, e: Eye) -> Option<String> {
    let hit = w.housing.trace(e.p, e.p + e.forward() * 2.6)?;
    let mut face = -1;
    w.structure_index().visit(hit - 0.0005, hit + 0.0005, |first, end| {
        for (k, t) in w.housing.solids.v[first as usize..end as usize].chunks_exact(3).enumerate() {
            let q = mineral::closest_point(hit, t[0].pos(), t[1].pos(), t[2].pos());
            if distance_squared(q, hit) < sq(0.0005) { face = first + 3 * k as i32; }
        }
    });
    let id = w.housing.member_at(face)?.id;
    let j = w.housing.structure.nodes.iter().find(|j| j.article().id == id)?;
    Some(format!("{}   {}", item_name(j.article().item), condition(w, j)?))
}
/// What has become of a fitted member, for the prompt that points at it.
pub fn condition(w: &World, j: &work::Joint) -> Option<String> {
    let a = j.article();
    if !grained(&a.shape) { return None; }
    let state = match a.shape.decay { 0..=12 => "sound", 13..=60 => "weathered", 61..=130 => "soft", _ => "rotten" };
    let open = around(w, j);
    let cause = if open.drowned { ", standing in water" } else if j.parent == 0 { ", damp at the foot" } else if open.roofed { ", dry" } else { ", open to the rain" };
    Some(format!("{state}{cause}"))
}

pub(crate) fn wood(w: &mut World, batch: u64) {
    lying(w, batch);
    fitted(w, batch);
    dropped(w, batch);
}
/// Rot a piece by `n` grades. Returns whether moss and fungi came up on it.
fn soften(m: &mut Mesh, n: u8, id: u64, pose: &shaping::Frame) -> bool {
    m.decay = m.decay.saturating_add(n);
    m.decay >= woodland::SOFT && woodland::fruit(m, &mut RNG::new(id as u32), overhead(pose))
}
/// Straight up, as seen from a piece that lies in this pose.
pub(crate) fn overhead(pose: &shaping::Frame) -> V3 { v3(pose.x.y, pose.y.y, pose.z.y) }
fn turn(id: u64, batch: u64) -> bool { (id ^ id >> 17) % 16 == batch }

/// Trunks and branches on the ground.
fn lying(w: &mut World, batch: u64) {
    let mut wood = std::mem::take(&mut w.forest.wood);
    let (mut gone, mut softer, mut shown) = (false, false, false);
    let age = w.age;
    wood.retain_mut(|b| {
        if !b.resting || b.hinge >= 0 || b.record.is_some() && b.shape.limbs.is_empty() || !turn(b.id, batch) { return true; }
        let radius = b.shape.limbs.iter().filter(|l| l.role != TreeRole::Foliage).map(|l| l.r0).fold(0., f32::max);
        // Wood cut from a tree has its shape in the coordinates of the map.
        let p = b.shape.limbs.first().map_or(b.pose.origin, |l| b.pose.point((l.a + l.b) * 0.5));
        let n = grades(life(species(&b.shape), radius, true, Contact::Lying, exposure(w, p, damp(w, p.xz()))), b.id, age);
        if n == 0 { return true; }
        softer = true;
        if soften(&mut b.shape, n, b.id, &b.pose) { b.regrown(); shown = true; }
        // The next bend measures the weaker section afresh.
        for bend in &mut b.motion.branches.bends { bend.limits.clear(); bend.layout = None; }
        if let Some(a) = &mut b.record { Arc::make_mut(a).shape.decay = b.shape.decay; }
        if b.shape.decay < DUST { return true; }
        w.forest.returned[0] += treeparts::milligrams(&b.shape);
        gone = true;
        false
    });
    w.forest.wood = wood;
    // A stump softens too, but its roots keep it in place.
    let mut struck = false;
    let mut grown = Vec::new();
    for k in 0..w.forest.trees.len() {
        let t = &w.forest.trees[k];
        if !turn(t.shape.tree_id, batch) { continue; }
        if sprouts(w, k) {
            if nature::chance(t.shape.tree_id, age, 9) < SPELL / BUD && sprout(w, k) { grown.push(k..k + 1); }
            continue;
        }
        if !t.cut.felled || t.shape.decay == DUST { continue; }
        let p = t.base;
        let wet = 0.25 + 0.75 * damp(w, p.xz());
        let radius = t.shape.limbs.first().map_or(0.05, |l| l.r0);
        let n = grades(life(species(&t.shape), radius, true, Contact::Lying, Exposure { wet, roofed: false, drowned: false, flow: 0. }), t.shape.tree_id, age);
        if n == 0 { continue; }
        let t = &mut w.forest.trees[k];
        struck = true;
        let id = t.shape.tree_id;
        if soften(&mut t.shape, n, id, &shaping::Frame::default()) {
            if !t.leaves.points.is_empty() { t.leaves.fit(&t.shape); }
            grown.push(k..k + 1);
        }
    }
    // A blow that was worked out on the harder wood no longer holds.
    if struck || softer { w.forest.windup = None; }
    if !grown.is_empty() { w.forest.windup = None; w.forest.rebuild_trees(&grown); }
    if gone || shown { w.forest.rebuild(false); }
}
/// Seconds between two steps in the growth of a cut plant.
const BUD: f32 = 240.;
/// Hazel and willow live on in the ground. One that lost wood grows it again.
fn sprouts(w: &World, k: usize) -> bool {
    let t = &w.forest.trees[k];
    // Under water it drowns, and rots like any other.
    let drowned = w.terrain.is_some() && w.water.height(t.base.xz()) > w.ground(t.base.x, t.base.z) + 0.3;
    !drowned && t.cut.changed && !t.falling() && t.shape.decay < 13 && matches!(t.shape.limbs.first().map(|l| (l.role, treeparts::species(&t.shape, l))), Some((TreeRole::Trunk, Species::Hazel | Species::Willow)))
}
/// Lengthen the shortest shoot, or start another. The shoots are wood like
/// any other: they can be broken off, and then grow once more.
fn sprout(w: &mut World, k: usize) -> bool {
    const MOST: usize = 7;
    const TALL: f32 = 1.3;
    let t = &w.forest.trees[k];
    let limbs = &t.shape.limbs;
    let wood = |l: &TreeLimb| l.role == TreeRole::Branch;
    let stems = limbs.iter().filter(|l| wood(l) && l.parent == 0).count();
    let mut r = RNG::new(hash32(t.shape.tree_id as u32 ^ w.age as u32));
    // A trunk that stands has a crown of its own.
    if !t.cut.felled && t.height > 3. { return false; }
    let shortest = (0..limbs.len()).filter(|&i| wood(&limbs[i]) && limbs[i].r0 <= woodland::SHOOT && limbs[i].net_volume == 0.
        && !limbs.iter().any(|c| wood(c) && c.parent == i as i32)).filter_map(|i| {
        // Only what grew straight from the stool goes on growing.
        let (mut at, mut length) = (i, 0.);
        loop {
            let l = &limbs[at];
            // A stem that grew with the plant goes on in an extension.
            if l.r0 > woodland::SHOOT || !wood(l) || limbs.iter().any(|c| c.role == TreeRole::Extension && c.parent == at as i32) { return None; }
            length += distance(l.a, l.b);
            if l.parent == 0 { break; }
            at = l.parent as usize;
        }
        (length < TALL).then_some((length, i))
    }).min_by(|a, b| a.0.total_cmp(&b.0));
    let species = treeparts::species(&t.shape, &limbs[0]);
    let tint = crate::undergrowth::foliage(species, w.terrain.as_ref().map_or(0.5, |g| g.warmth), &mut r, 0.5);
    let (parent, a, along, foot) = if stems < MOST && (shortest.is_none() || r.chance(0.3)) {
        let foot = &limbs[0];
        let top = if t.cut.felled { t.cut.pivot.y - 0.05 } else { foot.b.y };
        let y = clamp(top, min(foot.a.y, foot.b.y), max(foot.a.y, foot.b.y));
        let along = saturate((y - foot.a.y) / (foot.b.y - foot.a.y));
        let out = radial(r.f() * TAU);
        (0, blend(foot.a, foot.b, along) + out * (blend(foot.r0, foot.r1, along) * 0.9), Y + out * 0.7, woodland::SHOOT)
    } else if let Some((_, i)) = shortest {
        let l = &limbs[i];
        (i as i32, l.b, unit(l.b - l.a), l.r1)
    } else { return false };
    let t = &mut w.forest.trees[k];
    woodland::sprout(&mut t.shape, species, &mut r, parent, a, along, foot, tint);
    if !t.leaves.points.is_empty() { t.leaves.fit(&t.shape); }
    true
}

/// Members and lashings of everything that was built.
fn fitted(w: &mut World, batch: u64) {
    let mut nodes = std::mem::take(&mut w.housing.structure.nodes);
    let (mut weaker, mut shown) = (false, false);
    for j in &mut nodes {
        let id = j.article().id;
        if !turn(id, batch) { continue; }
        let open = around(w, j);
        let a = j.article();
        let radius = 0.5 * a.diameter;
        if grained(&a.shape) && a.shape.decay < DUST {
            let n = grades(life(species(&a.shape), radius, !a.shape.limbs.is_empty(), if j.parent == 0 { Contact::Foot } else { Contact::Clear }, open), id, w.age);
            if n > 0 {
                let before = treeparts::timber(&a.shape).strength;
                let pose = j.pose;
                let a = Arc::make_mut(j.member.as_mut().unwrap());
                shown |= soften(&mut a.shape, n, id, &pose);
                // A lashed member fails at its cord, one on the ground by itself.
                if j.cord.is_none() { j.capacity *= treeparts::timber(&a.shape).strength / before; }
                weaker = true;
            }
        }
        if let Some(cord) = &mut j.cord {
            let n = grades(life(Species::Pine, 0.004, false, Contact::Clear, open), cord.id, w.age);
            if n > 0 && cord.wear < 3. {
                let (diameter, before) = (0.02, strength(cord, 0.02).max(1.0e-6));
                let c = Arc::make_mut(cord);
                c.wear = min(3., c.wear + n as f32 * (3. / 255.));
                let after = strength(c, diameter);
                if after > 0. { j.capacity *= after / before; }
                weaker = true;
            }
        }
    }
    w.housing.structure.nodes = nodes;
    if shown { w.housing.rebuild(); }
    // Most members only soften a little. Move nothing until one gives way.
    if weaker {
        let mut frame = std::mem::take(&mut w.housing.structure);
        let failed = !frame.unstable(w).is_empty();
        w.housing.structure = frame;
        if failed { Housing::settle_frame(w); }
    }
    // The pieces of a framed house age by the same law.
    let mut mossy = false;
    for i in 0..w.housing.houses.len() {
        for slot in 0..6 {
            let plan = &w.housing.houses[i].plan;
            if plan.stock[slot].iter().all(|a| !turn(a.id, batch) || !grained(&a.shape)) { continue; }
            let p = up(plan.center, plan.level + if slot == 5 { HousePlan::EAVE + 1. } else if slot == 0 { 0. } else { 1. });
            let mut open = exposure(w, p, damp(w, p.xz()));
            // Walls and roof take the rain that the floor is spared.
            if slot != 0 { open.wet = 0.25 + 0.75 * damp(w, p.xz()); }
            let age = w.age;
            let Housing { houses, members, .. } = &mut w.housing;
            for a in &mut houses[i].plan.stock[slot] {
                if !turn(a.id, batch) || !grained(&a.shape) || a.shape.decay >= DUST - 1 { continue; }
                let n = grades(life(species(&a.shape), 0.5 * a.diameter, !a.shape.limbs.is_empty(), Contact::Clear, open), a.id, age);
                if n == 0 { continue; }
                // Roof boughs are laid by their outline, which must not change.
                let pose = members.iter().find(|m| m.id == a.id).map(|m| m.pose).filter(|_| slot != 5 && a.item == Item::Log);
                let (id, a) = (a.id, Arc::make_mut(a));
                let n = min(n, DUST - 1 - a.shape.decay);
                match pose {
                    Some(pose) => mossy |= soften(&mut a.shape, n, id, &pose),
                    None => a.shape.decay += n,
                }
            }
        }
    }
    if mossy { w.housing.rebuild(); }
}

/// Wooden things that somebody left on the ground. Untouched woodland is in
/// balance: as much falls there as rots away, so its finds stay as they are.
fn dropped(w: &mut World, batch: u64) {
    let mut nodes = std::mem::take(&mut w.survival.nodes);
    let mut changed = Vec::new();
    for (k, n) in nodes.iter_mut().enumerate() {
        if !n.dropped || k as u64 % 16 != batch || n.objects.is_empty() { continue; }
        let open = exposure(w, n.p, damp(w, n.p.xz()));
        let age = w.age;
        let count = n.objects.len();
        // The slope that the item is drawn with is only a cache, which a reload
        // refreshes. What stays on the wood is worked out from the ground itself.
        let d = 0.48 * n.objects[0].length;
        let rise = |x: f32, z: f32| w.ground(n.p.x + x, n.p.z + z) - w.ground(n.p.x - x, n.p.z - z);
        let slope = vclamp(v2(rise(d, 0.), rise(0., d)) * (0.5 / d), V2::splat(-1.), V2::splat(1.));
        let poses: Vec<_> = n.objects.iter().map(|a| crate::world::forage::resting_frame(n, a, slope)).collect();
        let (mut poses, mut shown) = (poses.into_iter(), false);
        n.objects.retain_mut(|a| {
            let pose = poses.next().unwrap();
            let fibre = matches!(a.item, Item::Fibre | Item::Cord);
            if !fibre && !grained(&a.shape) { return true; }
            let kind = if fibre { Species::Pine } else { species(&a.shape) };
            let add = grades(life(kind, if fibre { 0.004 } else { 0.5 * a.diameter }, !a.shape.limbs.is_empty(), Contact::Lying, open), a.id, age);
            if add == 0 { return true; }
            let rot = a.shape.decay.saturating_add(add);
            // A tool or a panel falls apart no further than its softest wood.
            let whole = !fibre && !matches!(a.item, Item::Stick | Item::Log);
            if rot < DUST || whole {
                let add = min(rot, DUST - 1) - min(a.shape.decay, DUST - 1);
                let id = a.id;
                shown |= soften(&mut Arc::make_mut(a).shape, add, id, &pose);
                return true;
            }
            w.forest.returned[0] += a.milligrams();
            false
        });
        if n.objects.len() != count || shown { changed.push(k); }
    }
    w.survival.nodes = nodes;
    for k in changed { w.survival.redraw(k); }
}

/// Pieces recovered from a weathered object are as soft as the object was.
pub(crate) fn recovered(whole: &Artifact) -> Stock {
    let rot = whole.shape.decay;
    whole.parts.iter().map(|p| {
        if p.shape.decay >= rot || !grained(&p.shape) { return p.clone(); }
        let mut p = p.clone();
        Arc::make_mut(&mut p).shape.decay = rot;
        p
    }).collect()
}
