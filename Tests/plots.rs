//! A kilometre of land that grows around the people in it. Walking, digging
//! and saving must not depend on which land has grown.
use hewn::archive;
use hewn::field_run::*;
use hewn::plots::{REACH, SIDE};
use hewn::stone_damage::{StoneDriver, StoneStrike};
use hewn::valley::WorldSpec;
use engine::ballistics::{Fragment, Origin};
use engine::frames::Frame;
use std::time::Instant;

fn world(seed: u64) -> Box<World> {
    let mut w = Box::new(World::new());
    w.revision = WorldSpec::WIDE;
    w.generate(seed);
    w.build(None).unwrap();
    w
}
fn survey(w: &World, note: &str) {
    println!("{note}: {} of {} plots, {} trees, {} triangles of wood, {} of rock, {} anchors, {} stems, {} finds, {} down",
        w.plots.grown.len(), w.plots.count(), w.forest.trees.len(), w.forest.standing.v.len() / 3, w.props.v.len() / 3,
        w.anchor_cells.len(), w.meadow.stems.len(), w.survival.nodes.len(), w.forest.wood.len());
}
fn walk(w: &mut World, from: Eye, metres: f32) -> Eye {
    let mut eye = from;
    let mut times = Vec::new();
    let steps = (metres / 0.05) as i32;
    // Towards the middle, so the walk stays on the map.
    let way = unit(up(v2(0.01, 0.) - from.p.xz(), 0.)).xz();
    for _ in 0..steps {
        let p = eye.p.xz() + way * 0.05;
        eye.p = up(p, w.ground(p.x, p.y) + 1.58);
        let t = Instant::now();
        w.step(eye, 1. / 60.);
        times.push((t.elapsed().as_secs_f64() * 1000., w.plots.grown.len()));
    }
    let (mut still, mut growing) = (Vec::new(), Vec::new());
    for (k, t) in times.iter().enumerate() { if k > 0 && times[k - 1].1 != t.1 { growing.push(t.0) } else { still.push(t.0) } }
    for (name, list) in [("steps", &mut still), ("growing steps", &mut growing)] {
        list.sort_by(f64::total_cmp);
        if let Some(last) = list.last() { println!("walked {metres} m: {} {name}, median {:.1} ms, 99% {:.1}, slowest {last:.1}", list.len(), list[list.len() / 2], list[list.len() * 99 / 100]); }
    }
    eye
}
/// Stand by a river, flood it, leave, and let it fall asleep.
fn river(seed: u64) {
    let mut w = world(seed);
    let shed = w.terrain.as_ref().unwrap().shed.clone().unwrap();
    let course = &shed.rivers.iter().max_by_key(|r| r.course.len()).unwrap().course;
    let r = course[course.len() / 2];
    let flowing = |w: &World| { let i = w.water.id(r.p) as usize; let c = &w.water.cells[i]; (c.depth, length(v3(c.qx, 0., c.qz))) };
    let full = flowing(&w).0;
    let eye = Eye::at(up(r.p, r.level + 1.6));
    let away = Eye::at(up(-r.p, 30.));
    let run = |w: &mut World, eye: Eye, seconds: i32, note: &str| {
        for _ in 0..seconds * 30 { hewn::water::WaterSystem::advance(w, eye, 1. / 30.); }
        let (depth, q) = flowing(w);
        println!("river {seed} {note}: depth {depth:.2} of {full:.2} m, {q:.3} m2/s, {} tiles awake", w.water.waking().unwrap());
        assert!(w.water.conserved(), "water was lost");
        depth
    };
    for k in 1..=4 { run(&mut w, eye, 60, &format!("after {k} min")); }
    let depth = run(&mut w, eye, 60, "after 5 min");
    if std::env::var_os("HEWN_COURSE").is_some() {
        for (k, c) in course.iter().enumerate().step_by(2) {
            if w.water.id(c.p) < 0 { continue; }
            let i = w.water.id(c.p) as usize;
            let cell = &w.water.cells[i];
            println!("{k:3} at {:6.1} {:6.1} level {:6.2} bed {:6.2} head {:6.2} flow {:.2} half {:.1} deep {:.2} q {:.2} away {:.0}", c.p.x, c.p.y, c.level, cell.bed, w.water.head(i as i32), c.flow, c.half, c.deep, length(v3(cell.qx, 0., cell.qz)), distance(c.p, r.p));
        }
    }
    assert!(depth > 0.4 * full, "the river ran dry");
    // A flood that nobody watches still runs its course.
    let (i, n) = (w.water.id(r.p), w.water.n());
    for z in 0..12 { for x in 0..12 { w.water.pour(i + z * n + x, 1.); } }
    run(&mut w, away, 2, "flooded, 2 s");
    let calm = run(&mut w, away, 240, "flooded, 4 min later");
    assert!((calm - depth).abs() < 0.35, "the flood froze on its way");
}
fn reload(w: &mut World, seed: u64, eye: Eye) -> Box<World> {
    let bytes = archive::capture(w, eye, 1.).unwrap();
    let mut back = world(seed);
    let (mut e, mut time) = (Eye::default(), 0.);
    archive::resume(&mut back, &mut e, &mut time, &bytes).unwrap();
    assert!(archive::capture(&mut back, e, time).unwrap() == bytes, "the save changed when it was loaded");
    assert!((0..w.plots.count()).all(|k| w.plots.awake(k) == back.plots.awake(k)), "other plots sleep after loading");
    back
}
fn stand(w: &mut World, p: V2, ticks: i32) -> Eye {
    let eye = Eye::at(up(p, w.ground(p.x, p.y) + 1.58));
    for _ in 0..ticks { w.step(eye, 1. / 60.); }
    eye
}
fn skin(t: &Tree) -> Vec<u8> { t.shape.v.iter().flat_map(|v| [v.x.to_bits(), v.y.to_bits(), v.z.to_bits(), v.normal, v.albedo, v.attrs]).flat_map(u32::to_ne_bytes).collect() }
/// Every face of the index belongs to the tree that it says, and a fresh
/// index of the same mesh holds the same faces.
fn tidy(w: &World) {
    let f = &w.forest;
    let mut fresh = f.index.clone();
    fresh.build(&f.standing, 0, false);
    assert!(fresh.bins == f.index.bins, "the index lost count of the trees");
    let mut fresh = w.rock_index.clone();
    fresh.build(&w.props, 0, true);
    assert!(fresh.bins == w.rock_index.bins, "the index lost count of the rocks");
    let mut fresh = w.stone_contact.clone();
    fresh.build(&w.props);
    for t in w.props.v.chunks_exact(3).step_by(7) {
        let p = (t[0].pos() + t[1].pos() + t[2].pos()) / 3.;
        assert!(fresh.height(w, p.xz(), p.y - 0.5) == w.stone_contact.height(w, p.xz(), p.y - 0.5), "rock at {p:?} holds nothing up");
    }
    for (i, t) in f.trees.iter().enumerate() {
        let s = &f.spans[i];
        assert!((s.end - s.first) as usize == t.shape.v.len() && f.standing.v[s.first as usize..s.end as usize].iter().zip(&t.shape.v).all(|(a, b)| a.pos() == b.pos()), "tree {i} stands elsewhere");
        if s.first < s.end { assert!(f.span_of(s.first).unwrap().tree == i as i32 && f.span_of(s.end - 1).unwrap().tree == i as i32); }
    }
}
/// How long the trees around the start take to fall, on a land of some size.
fn falls(revision: i32, seed: u64, ring: f32) {
    let grow = |at: Option<V2>| { let mut w = Box::new(World::new()); w.revision = revision; w.generate(seed); w.build(None).unwrap(); if let Some(p) = at { w.spawn = stand(&mut w, p, 700); } w };
    let big = |t: &Tree| t.height > 7. && (0.07..0.2).contains(&t.radius) && t.shape.decay == 0 && !t.shape.limbs.is_empty() && treeparts::species(&t.shape, &t.shape.limbs[0]) == treeparts::Species::Birch;
    let at = (0..12).map(|k| radial(k as f32 * TAU / 12.).xz() * ring).find(|&p| {
        let w = grow(Some(p));
        w.water.height(p) < w.ground(p.x, p.y) && w.forest.trees.iter().filter(|t| big(t) && distance(t.base.xz(), p) < 45.).count() >= 4
    });
    if at.is_none() { println!("no big birches {ring} m out"); return; }
    let mut valley = Box::new(World::new());
    valley.build(None).unwrap();
    FieldRun::new(&mut valley).first_tools().unwrap();
    let w = grow(at);
    let start = w.spawn;
    let mut near: Vec<usize> = (0..w.forest.trees.len()).filter(|&i| big(&w.forest.trees[i])).collect();
    near.sort_by(|&a, &b| distance(w.forest.trees[a].base, start.p).total_cmp(&distance(w.forest.trees[b].base, start.p)));
    for &i in near.iter().take(4) {
        let mut w = grow(at);
        let mut run = FieldRun::new(&mut w);
        run.eye = start;
        run.w.survival.inv = valley.survival.inv.clone();
        run.equip(Item::Axe).unwrap();
        if let Err(e) = run.weaken(i as i32, 0) { println!("tree {i}: not cut, {}", e.0); continue; }
        let mut log = String::new();
        let mut end = None;
        for k in 0..1500 {
            w.step(start, 1. / 60.);
            let t = &w.forest.trees[i];
            if !t.falling() { end = Some(k); break; }
            if k % 300 == 299 && let Some(b) = w.forest.wood.iter().find(|b| b.hinge == i as i32) {
                let c = b.motion.center(&b.pose) - t.base;
                log += &format!(" [{:.2} {:.2} {:.2} v {:.2} w {:.2}]", c.x, c.y, c.z, length(b.motion.velocity), length(b.motion.omega));
            }
        }
        // Branches that broke off should lie still soon after.
        log += " | moving";
        for _ in 0..5 {
            for _ in 0..600 { w.step(start, 1. / 60.); }
            log += &format!(" {}", w.forest.wood.iter().filter(|b| !b.resting).count());
        }
        log += &format!(" of {}", w.forest.wood.len());
        let t = &w.forest.trees[i];
        println!("revision {revision} tree {i} {:?} {:.1} m, {:.0} m from the middle: settled {end:?}{log}", treeparts::species(&t.shape, &t.shape.limbs[0]), t.height, length(t.base));
    }
}
/// Fell a tree, leave, let the land fall asleep, and come back.
fn absence() {
    let mut w = world(7);
    let start = w.spawn;
    let mut run = FieldRun::new(&mut w);
    run.eye = start;
    // The materials for an axe, as if gathered on the way here.
    let mut valley = Box::new(World::new());
    valley.build(None).unwrap();
    FieldRun::new(&mut valley).first_tools().unwrap();
    run.w.survival.inv = valley.survival.inv.clone();
    run.equip(Item::Axe).unwrap();
    let mut near: Vec<i32> = (0..run.w.forest.trees.len() as i32).filter(|&i| {
        let t = &run.w.forest.trees[i as usize];
        t.height > 3. && (0.07..0.16).contains(&t.radius) && t.shape.decay == 0 && distance(t.base, start.p) < 45.
    }).collect();
    near.sort_by(|&a, &b| distance(run.w.forest.trees[a as usize].base, start.p).total_cmp(&distance(run.w.forest.trees[b as usize].base, start.p)));
    let felled = *near.iter().take(8).find(|&&i| run.weaken(i, 0).is_ok()).expect("a tree to fell");
    // Save while it falls.
    assert!(w.forest.trees[felled as usize].falling());
    let mut w = reload(&mut w, 7, start);
    tidy(&w);
    for _ in 0..1200 { w.step(start, 1. / 60.); if !w.forest.trees[felled as usize].falling() { break; } }
    assert!(w.forest.trees[felled as usize].cut.felled, "the tree still hangs");
    let before: Vec<Vec<u8>> = w.forest.trees.iter().map(skin).collect();
    let settled = w.plots.grown.len();
    let far = Eye::at(up(-start.p.xz() * 0.6, 0.)).p.xz();
    let far = if distance(far, start.p.xz()) > 200. { far } else { start.p.xz() + unit(up(v2(0.01, 0.) - start.p.xz(), 0.)).xz() * 260. };
    stand(&mut w, far, 2400);
    println!("away: {} plots grown, {} asleep, the first trees keep {} vertices of {}", w.plots.grown.len(), w.plots.sleeping(), w.forest.trees[..before.len()].iter().map(|t| t.shape.v.len()).sum::<usize>(), before.iter().map(|b| b.len() / 24).sum::<usize>());
    assert!(w.plots.sleeping() * 2 > settled, "{} of {settled} plots fell asleep", w.plots.sleeping());
    assert!(!w.forest.trees[felled as usize].shape.v.is_empty(), "the stump was forgotten");
    tidy(&w);
    let there = Eye::at(up(far, w.ground(far.x, far.y) + 1.58));
    let mut w = reload(&mut w, 7, there);
    stand(&mut w, start.p.xz(), 2400);
    tidy(&w);
    let mut checked = 0;
    for (i, old) in before.iter().enumerate() {
        if distance(w.forest.trees[i].base.xz(), start.p.xz()) > 55. { continue; }
        assert!(skin(&w.forest.trees[i]) == *old, "tree {i} came back changed");
        checked += 1;
    }
    println!("back: {checked} trees as they were");
}
/// Two people at opposite ends, plants cut in land that grew bit by bit.
fn apart() {
    let mut w = world(12);
    let host = w.spawn;
    w.body.active = true;
    let i = w.join_player(host, 77, "Far", false).unwrap();
    let far = clamp_land(-host.p.xz());
    w.party.players[i].online = true;
    for _ in 0..1500 {
        w.party.players[i].eye = Eye::at(up(far, w.ground(far.x, far.y) + 1.58));
        w.step(host, 1. / 60.);
    }
    println!("two people {:.0} m apart: {} plots", distance(far, host.p.xz()), w.plots.grown.len());
    assert!(w.plots.is_grown(far) && w.plots.is_grown(host.p.xz()), "somebody stands on bare land");
    // Cut every fifth stem of what grew since the start.
    let heads: Vec<i32> = w.meadow.flowers.heads.iter().map(|h| h.stem).collect();
    let cut: Vec<i32> = heads.iter().rev().step_by(5).copied().chain((0..w.meadow.stems.len() as i32).rev().step_by(997)).collect();
    for &id in &cut {
        let p = w.meadow.stems[id as usize].base.xyz();
        w.meadow.sever(id, 0.3, p, p + Y * 0.2, V3::ZERO);
    }
    let places: Vec<V3> = cut.iter().map(|&id| w.meadow.stems[id as usize].base.xyz()).collect();
    let back = reload(&mut w, 12, host);
    for (&id, &p) in cut.iter().zip(&places) {
        let q = back.meadow.stems[id as usize].base.xyz();
        assert!(distance(p, q) < 0.0001 && back.meadow.retained[id as usize] < 0.31, "stem {id} moved from {p:?} to {q:?}");
    }
    assert!(back.meadow.flowers.heads.iter().map(|h| h.stem).eq(heads), "the flowers changed their numbers");
    println!("{} cut plants kept their places", cut.len());
}
fn clamp_land(p: V2) -> V2 { v2(clamp(p.x, -400., 400.), clamp(p.y, -400., 400.)) }
/// A yard laid beside broken rock, over land that has not grown yet. Nothing
/// comes up through it, and it lasts while the land grows on.
fn laid() {
    let mut w = world(7);
    let start = w.spawn;
    let faces: Vec<usize> = (0..w.props.v.len() / 3).filter(|&i| w.props.v[3 * i].attrs & 255 == STONE).step_by(97).take(60).collect();
    for i in faces {
        let t = &w.props.v[3 * i..3 * i + 3];
        let (a, b, c) = (t[0].pos(), t[1].pos(), t[2].pos());
        let n = unit(cross(b - a, c - a));
        w.strike_stone(&StoneStrike { face: 3 * i as i32, point: (a + b + c) / 3., motion: -n, energy: 140., area: 0.0018, driver: StoneDriver::Pick, ..Default::default() });
        if w.stone_damage.rocks.len() > 1 { break; }
    }
    assert!(!w.stone_damage.rocks.is_empty(), "no rock took the blow");
    // Where a twin of this land grows trees far from here.
    let (away, bare) = (start.p.xz() * -1. + v2(37., 11.), |w: &World, p: V2| !w.plots.is_grown(p));
    let mut twin = world(7);
    let first = twin.forest.trees.len();
    stand(&mut twin, away, 240);
    let p = twin.forest.trees[first..].iter().map(|t| t.base.xz()).find(|&p| bare(&w, p)).expect("a tree on new land");
    let top = (0..25).map(|k| w.ground(p.x + (k % 5) as f32 - 2., p.y + (k / 5) as f32 - 2.)).fold(f32::MIN, f32::max);
    let at = Frame { origin: up(p, top + 0.03), ..Default::default() };
    w.pave(&at, V2::splat(-2.), V2::splat(2.), (4, 4), 5);
    w.gallows(&at, v2(-1.5, 1.5), 0., 2.4, 6);
    let yard = w.paved[0];
    let corners = |w: &World| { let mut all: Vec<_> = w.props.v.iter().map(|v| v.pos()).filter(|q| yard.covers(q.xz(), 0.1)).map(|q| [q.x, q.y, q.z].map(f32::to_bits)).collect(); all.sort_unstable(); all };
    let before = corners(&w);
    // The same moment drawn twice is the same land.
    let grown = w.plots.grown.len();
    w.age -= w.age % 12;
    let eye = Eye::at(up(away, w.ground(away.x, away.y) + 1.58));
    w.step(eye, 0.);
    assert_eq!(w.plots.grown.len(), grown, "looking twice grew land");
    stand(&mut w, away, 240);
    assert!(!bare(&w, p) && w.plots.grown.len() > grown);
    assert!(before.len() > 500 && corners(&w) == before, "the yard changed while the land grew");
    let through = |w: &World| (w.forest.trees.iter().filter(|t| yard.covers(t.base.xz(), 0.)).count(), w.survival.nodes.iter().filter(|n| yard.covers(n.p.xz(), 0.)).count());
    println!("on the yard: {:?} trees and finds, without it {:?}", through(&w), through(&twin));
    assert!(through(&w) == (0, 0) && through(&twin).0 > 0);
    tidy(&w);
    // A piece of metal that comes loose in a corner of the land stays there.
    let corner = V2::splat(-460.);
    let mut chip = Mesh::default();
    chip.cuboid(V3::ZERO, X * 0.01, Y * 0.01, Z * 0.01, 0, 0);
    w.ordnance.release(Fragment::new(0, Origin::Casing, 0.03, chip, vec![], Frame { origin: up(corner, w.ground(corner.x, corner.y) + 3.), ..Default::default() }, V3::ZERO, V3::ZERO));
    for _ in 0..30 { w.step(eye, 1. / 60.); }
    assert_eq!(w.ordnance.swarm.all.len(), 1, "a piece was cleared away inside the land");
    assert!(archive::capture(&mut w, eye, 1.).is_err(), "a save that could not load again");
}
fn main() {
    if std::env::var_os("HEWN_FALL").is_some() { for ring in [60., 420.] { falls(WorldSpec::WIDE, 7, ring); } return; }
    if let Some(seed) = std::env::args().nth(2).and_then(|a| a.parse().ok()) { return river(seed); }
    if let Some(metres) = std::env::args().nth(1).and_then(|a| a.parse::<f32>().ok()) {
        let mut w = world(7);
        let mut eye = w.spawn;
        for _ in 0..(metres / 100.) as i32 { eye = walk(&mut w, eye, 100.); survey(&w, "so far"); }
        return;
    }
    std::thread::scope(|s| for (name, f) in [("absence", absence as fn()), ("apart", apart), ("laid", laid), ("river", || river(7))] {
        std::thread::Builder::new().name(name.into()).stack_size(16 << 20).spawn_scoped(s, f).unwrap();
    });
    for seed in [7u64, 12] {
        let t = Instant::now();
        let mut w = world(seed);
        println!("seed {seed}: grown in {:.1} s from {:?}", t.elapsed().as_secs_f64(), w.spawn.p);
        survey(&w, "start");
        let eye = w.spawn;
        let bytes = archive::capture(&mut w, eye, 0.).unwrap();
        println!("a new save holds {:.2} MB", bytes.len() as f64 / 1e6);
        let eye = walk(&mut w, eye, 60.);
        survey(&w, "after the walk");
        let reach = REACH - 2. * SIDE as f32;
        for k in 0..16 { assert!(w.plots.is_grown(eye.p.xz() + radial(k as f32 * TAU / 16.).xz() * reach), "bare land beside the walker"); }
        assert!(w.water.conserved());
        // Barriers that were renewed in places equal those of a full count.
        hewn::water::WaterSystem::barriers(&mut w);
        let local = w.water.all.listing();
        w.index_rocks();
        hewn::water::WaterSystem::barriers(&mut w);
        assert!(local.len() > 50 && local == w.water.all.listing(), "the water sees other rocks after a full count");
        let bytes = archive::capture(&mut w, eye, 1.).unwrap();
        let mut back = world(seed);
        let (mut e, mut time) = (Eye::default(), 0.);
        archive::resume(&mut back, &mut e, &mut time, &bytes).unwrap();
        assert!(back.plots.grown == w.plots.grown && back.survival.nodes.len() == w.survival.nodes.len());
        let again = archive::capture(&mut back, e, time).unwrap();
        let first = again.iter().zip(&bytes).position(|(a, b)| a != b);
        let differ = again.iter().zip(&bytes).filter(|(a, b)| a != b).count();
        assert!(again == bytes, "the save changed when it was loaded: {} and {} bytes, {differ} differ, first at {first:?}", bytes.len(), again.len());
        println!("seed {seed}: reload matches, {:.2} MB", bytes.len() as f64 / 1e6);
    }
}
