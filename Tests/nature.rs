//! Hours of weather over the same hole, bare and protected, and over grass,
//! chips and posts. Nothing may appear or vanish outside nature's account.
use hewn::archive;
use hewn::field_run::*;
use hewn::nature::elapse;
use hewn::weathering::{Contact, life};
use std::sync::Arc;
use treeparts::Species;

fn world() -> Box<World> {
    let mut w = Box::new(World::new());
    w.generate(7);
    w.build(None).unwrap();
    w
}
/// Level, dry and open ground.
fn plot(w: &World, skip: usize) -> V2 {
    let g = w.terrain.as_ref().unwrap();
    let mut left = skip;
    for i in 0..40000 {
        let p = v2((i % 200) as f32, (i / 200) as f32) - 100.;
        let h = g.height(p);
        let even = (0..8).all(|k| (g.height(p + radial(k as f32 * TAU / 8.).xz() * 1.5) - h).abs() < 0.22);
        let clear = w.forest.trees.iter().all(|t| distance(t.base.xz(), p) > 4.) && h - g.level(p) > 1.5
            && !w.rock_index.trace(&w.props, up(p, h + 3.), up(p, h - 0.5), &mut { V3::ZERO });
        if !even || !clear { continue; }
        if left == 0 { return p; }
        left -= 25.min(left);
    }
    panic!("no open ground");
}
/// Dig a round hole and carry the soil away.
fn dig(w: &mut World, at: V2, radius: f32, depth: f32) -> Mix {
    let mut load = Mix::default();
    w.bed.nearby_mut(at, radius, |bed, id| {
        let c = &mut bed.cells[id as usize];
        if distance(c.site, at) > radius || c.fixed { return; }
        load += &c.extract(c.units(depth));
        bed.touch(id);
    });
    w.bed.update_meshes();
    load
}
fn depth(w: &World, at: V2) -> f32 { let mut d = 0f32; w.bed.nearby(at, 0.2, |_, c| d = min(d, c.offset())); -d }
/// A slab of split wood, standing in for whatever a player would build.
fn slab(id: u64, half: V3) -> ArtifactRef {
    let mut a = Artifact { item: Item::Stick, id, grams: 4000, length: 2. * half.y, diameter: 0.08, form: Form::Board, ..Default::default() };
    a.shape.block(V3::ZERO, half, 0x8a6a48, TIMBER);
    Arc::new(a)
}
fn fit(w: &mut World, a: ArtifactRef, pose: shaping::Frame) {
    let pin = pose.origin;
    w.housing.structure.nodes.push(work::Joint { member: Some(a), capacity: 1.0e6, pin, pose, parent: 1, ..Default::default() });
    w.housing.restore_frame();
}
fn flat(p: V3) -> shaping::Frame { shaping::Frame { origin: p, ..Default::default() } }

fn holes() {
    let mut worlds: Vec<(&str, Box<World>, Mix)> = ["bare", "lined", "roofed"].into_iter().map(|name| {
        let mut w = world();
        let at = plot(&w, 0);
        let load = dig(&mut w, at, 0.5, 0.45);
        let y = w.terrain.as_ref().unwrap().height(at);
        if name == "roofed" { fit(&mut w, slab(901, v3(1.6, 0.02, 1.6)), flat(up(at, y + 1.2))); }
        if name == "lined" {
            for k in 0..12 {
                let turn = k as f32 * TAU / 12.;
                let n = radial(turn);
                let pose = shaping::Frame { origin: up(at, y - 0.15) + n * 0.5, x: v3(-n.z, 0., n.x), y: Y, z: cross(v3(-n.z, 0., n.x), Y) };
                fit(&mut w, slab(910 + k, v3(0.16, 0.42, 0.012)), pose);
            }
        }
        (name, w, load)
    }).collect();
    let mut table = Vec::new();
    for (name, w, load) in &mut worlds {
        let at = plot(w, 0);
        let mut row = vec![depth(w, at)];
        for _ in 0..5 {
            elapse(w, 1.);
            assert!(w.bed.conserved(load), "{name}: soil is unaccounted for");
            row.push(depth(w, at));
        }
        println!("Hole {name:>6}: {} cm, {} disturbed columns", row.iter().map(|d| format!("{:.0}", d * 100.)).collect::<Vec<_>>().join(" "), w.bed.modified.len());
        table.push(row);
    }
    let [bare, lined, roofed] = [&table[0], &table[1], &table[2]];
    assert!(bare[1] < 0.42 && bare[5] < 0.2, "an open hole must become a dip");
    assert!(lined[5] > bare[5] + 0.1, "a lining holds the wall");
    assert!(roofed[5] > bare[5] + 0.05, "a roof keeps the walls dry");
}
fn prints() {
    let mut w = world();
    let at = plot(&w, 0);
    for k in 0..6 { w.step_on_soil(at + X.xz() * (0.4 * k as f32), v2(1., 0.), 1.4, 2.); }
    let before = w.bed.modified.len();
    assert!(before > 0);
    let deep = (0..w.bed.cells.len()).map(|i| w.bed.cells[i].offset().abs()).fold(0., f32::max);
    elapse(&mut w, 0.15);
    let shallow = (0..w.bed.cells.len()).map(|i| w.bed.cells[i].offset().abs()).fold(0., f32::max);
    elapse(&mut w, 1.5);
    println!("Footprints: {:.1} mm, {:.1} mm after 9 minutes, {before} columns, then {}", deep * 1000., shallow * 1000., w.bed.modified.len());
    assert!(shallow < 0.5 * deep && w.bed.modified.is_empty() && w.bed.conserved(&Mix::default()));
}
fn cut_grass() {
    let mut w = world();
    let total = w.meadow.total();
    let ids: Vec<i32> = (0..w.meadow.stems.len() as i32).step_by(97).take(800).collect();
    for &i in &ids {
        let s = w.meadow.stems[i as usize];
        let at = s.interface_at(0.3);
        w.meadow.sever(i, at, s.base.xyz(), s.base.xyz() + Y * 0.1, V3::ZERO);
    }
    let fallen = std::mem::take(&mut w.meadow.airborne);
    w.meadow.settled.extend(fallen);
    let mut history = Vec::new();
    for _ in 0..8 {
        elapse(&mut w, 0.5);
        assert!(w.meadow.conserved() && w.meadow.total() == total, "grass is unaccounted for");
        history.push((w.meadow.settled.len(), ids.iter().filter(|&&i| w.meadow.retained[i as usize] == 1.).count()));
    }
    println!("Cut grass, clippings and whole blades each half hour: {history:?}");
    assert!(history[1].0 < 80 && history[7].1 == 800 && w.meadow.withered == 0);
}
fn rot() {
    let open = hewn::nature::Exposure { wet: 0.6, roofed: false, drowned: false, flow: 0. };
    let dry = hewn::nature::Exposure { wet: 0.1, roofed: true, ..open };
    let hours = |s, r, bark, damp, at| life(s, r, bark, damp, at) / 3600.;
    let table = [("twig in the litter", hours(Species::Pine, 0.006, true, Contact::Lying, open)), ("shed branch", hours(Species::Pine, 0.03, true, Contact::Lying, open)),
        ("pine post in the ground", hours(Species::Pine, 0.05, false, Contact::Foot, open)), ("pine beam in the open", hours(Species::Pine, 0.05, false, Contact::Clear, open)),
        ("oak beam in the open", hours(Species::Oak, 0.05, false, Contact::Clear, open)), ("pine beam under a roof", hours(Species::Pine, 0.05, false, Contact::Clear, dry))];
    for (name, h) in table { println!("  {name}: {h:.0} h until it falls apart, {:.0} h until it is a quarter weaker", h * 0.28); }
    assert!(table.windows(2).all(|p| p[0].1 < p[1].1));
}
/// Under the trees the first thing dug up is a light, soft layer of leaves.
fn forest_floor() {
    let grow = || { let mut w = Box::new(World::new()); w.revision = WorldSpec::WOODS; w.generate(7); w.build(None).unwrap(); w };
    let mut w = grow();
    let mut deep = Vec::new();
    for i in 0..10000 {
        let p = (v2((i % 100) as f32, (i / 100) as f32) - 50.) * 2.;
        let id = w.bed.at(p);
        if w.bed.cells[id as usize].litter > 0 && !w.bed.is_disturbed_at(p) { deep.push(id); }
        if deep.len() == 60 { break; }
    }
    assert!(deep.len() == 60, "the woods have no floor");
    let mut carried = Mix::default();
    for &id in &deep {
        let c = &mut w.bed.cells[id as usize];
        let soft = c.bearing().pressure;
        let (litter, before) = (c.litter, c.volume());
        assert!(c.cover() == LITTER);
        let leaves = c.extract(litter);
        assert!(leaves.amount[LITTER as usize] == litter && leaves.volume() == litter && leaves.kg() < 0.2 * litter as f64 * 1e-9 * DENSITY[LOAM as usize]);
        assert!(c.cover() == LOAM && c.bearing().pressure > 1.8 * soft && c.uprooted() == 0. && c.volume() == before - litter);
        carried += leaves;
        carried += c.extract(litter / 2);
        w.bed.touch(id);
    }
    w.tool.capacity = max(w.tool.capacity, carried.volume());
    w.tool.load = carried;
    assert!(w.bed.conserved(&w.tool.inventory()), "the floor of the wood is unaccounted for");
    let eye = w.spawn;
    let bytes = archive::capture(&mut w, eye, 0.).unwrap();
    let mut copy = grow();
    copy.tool.capacity = w.tool.capacity;
    let (mut e, mut t) = (Eye::default(), 0.);
    archive::resume(&mut copy, &mut e, &mut t, &bytes).unwrap();
    assert!(archive::capture(&mut copy, e, t).unwrap() == bytes);
    let gone = |w: &World| deep.iter().filter(|&&id| w.bed.cells[id as usize].offset() < -0.004).count();
    let before = gone(&w);
    elapse(&mut w, 6.);
    println!("  {before} bare places in the woods, {} after six hours", gone(&w));
    assert!(before == 60 && gone(&w) < 20 && w.bed.conserved(&w.tool.inventory()));
    // It is leaves again, not loam at the old height.
    let soft = deep.iter().filter(|&&id| { let c = &w.bed.cells[id as usize]; c.cover() == LITTER && c.bearing().pressure < 20000. }).count();
    assert!(soft > 40, "only {soft} of 60 places have their litter back");
}
/// Every log that goes soft shows it, whoever put it there. Its fungi weigh
/// nothing extra, and a reload on the way changes nothing.
fn fungi() {
    let mut w = world();
    let at = plot(&w, 0);
    let log = |id: u64, r: f32| {
        let mut m = Mesh { decay: hewn::woodland::SOFT - 1, ..Default::default() };
        treeparts::record(&mut m, id);
        let stem = treeparts::rod(&mut m, -1, TreeRole::Trunk, -Y * 0.5, Y * 0.5, r, r * 0.9, 8, 0x8a6446, Species::Pine);
        treeparts::rod(&mut m, stem, TreeRole::Branch, Y * 0.2, Y * 0.4 + X * 0.6, r * 0.8, r * 0.6, 8, 0x8a6446, Species::Pine);
        treeparts::to_artifact(&m, id).unwrap()
    };
    // Shed by a tree, put down after a haul, and dropped from the pack.
    for (k, id) in [(0, 9001u64), (1, 9002)] {
        let a = log(id, 0.06);
        let p = at + v2(k as f32 * 2., 0.);
        let pose = shaping::Frame { origin: up(p, w.ground(p.x, p.y) + 0.06), x: Y, y: X, z: -Z };
        let mut b = Downwood { shape: a.shape.clone(), pose, grams: a.grams, id, record: (k == 1).then(|| a.clone()), ..Default::default() };
        assert!(b.wake());
        // One bough is still under strain.
        b.motion.branches.bends[0].angle = Z * 0.1;
        b.motion.branches.refresh();
        b.resting = true;
        w.forest.wood.push(b);
    }
    let spot = at + v2(0., 2.);
    let spot = up(spot, w.ground(spot.x, spot.y));
    assert!(w.survival.drop(spot, log(9003, 0.05), v2(1., 0.)) >= 0);
    fn shapes(w: &World) -> Vec<&Mesh> {
        w.forest.wood.iter().filter(|b| b.id > 9000 && b.id < 9003).map(|b| &b.shape)
            .chain(w.survival.nodes.iter().flat_map(|n| &n.objects).filter(|a| a.id == 9003).map(|a| &a.shape)).collect()
    }
    let shelves = |w: &World| shapes(w).iter().map(|m| m.limbs.iter().filter(|l| l.role == TreeRole::Foliage).count()).collect::<Vec<_>>();
    let mass = |w: &World| shapes(w).iter().map(|m| treeparts::milligrams(m)).collect::<Vec<_>>();
    let before = mass(&w);
    assert!(shelves(&w) == [0, 0, 0]);
    let eye = w.spawn;
    // One step seats the dropped log on the ground.
    w.step(eye, 1. / 60.);
    let bytes = archive::capture(&mut w, eye, 0.).unwrap();
    let mut copy = world();
    let (mut e, mut t) = (Eye::default(), 0.);
    archive::resume(&mut copy, &mut e, &mut t, &bytes).unwrap();
    for x in [&mut w, &mut copy] { elapse(x, 1.5); }
    println!("Shelves on a shed, a hauled and a dropped log: {:?}", shelves(&w));
    assert!(shelves(&w).iter().all(|n| *n > 3) && mass(&w) == before, "{before:?} became {:?}", mass(&w));
    for b in w.forest.wood.iter().filter(|b| b.id > 9000 && b.id < 9003) {
        assert!(b.grams == Downwood::weigh(&b.shape) && b.motion.branches.owner.len() == b.shape.limbs.len());
        assert!((b.motion.branches.bends[0].angle - Z * 0.1) == V3::ZERO, "the bough sprang back");
    }
    let (one, two) = (archive::capture(&mut w, eye, 0.).unwrap(), archive::capture(&mut copy, e, t).unwrap());
    assert!(one == two, "a reload changed {} of {} bytes", one.iter().zip(&two).filter(|(a, b)| a != b).count(), one.len());
    // Saved as they are and woken up, all three worlds go on alike.
    let mut third = world();
    archive::resume(&mut third, &mut e, &mut t, &one).unwrap();
    let falls: Vec<_> = [&mut w, &mut copy, &mut third].into_iter().map(|x| {
        let mut from = Vec::new();
        for b in x.forest.wood.iter_mut().filter(|b| b.id > 9000 && b.id < 9003) { b.pose.origin.y += 0.3; from.push(b.pose.origin.y); assert!(b.wake()); }
        x.forest.active += 2;
        for _ in 0..60 { x.step(eye, 1. / 60.); }
        for (b, y) in x.forest.wood.iter().filter(|b| b.id > 9000 && b.id < 9003).zip(from) { assert!(b.pose.origin.y < y - 0.1, "a log hangs in the air"); }
        archive::capture(x, eye, 0.).unwrap()
    }).collect();
    assert!(falls[0] == falls[1], "a reload before the fungi changed the fall of a log");
    assert!(falls[0] == falls[2], "a reload after the fungi changed the fall of a log");
}
/// A hazel cut to its stool grows back, shoot by shoot, and a dead one never does.
fn coppice() {
    let mut w = Box::new(World::new());
    w.revision = WorldSpec::WOODS;
    w.generate(7);
    w.build(None).unwrap();
    let hazel: Vec<usize> = (0..w.forest.trees.len()).filter(|&k| { let t = &w.forest.trees[k]; t.height < 3. && t.shape.decay == 0 && treeparts::species(&t.shape, &t.shape.limbs[0]) == Species::Hazel }).take(2).collect();
    for &k in &hazel {
        let t = &mut w.forest.trees[k];
        let stool = t.shape.limbs[0];
        t.shape.v.truncate(stool.count as usize);
        t.shape.limbs.truncate(1);
        t.shape.grids.clear();
        t.shape.scars.clear();
        (t.cut.changed, t.leaves, t.stir) = (true, Default::default(), 0.);
    }
    // Limbs lost from the middle leave gaps in the ids.
    w.forest.trees[hazel[0]].shape.limbs[0].uid = 40;
    w.forest.trees[hazel[1]].shape.decay = 200;
    w.forest.rebuild(true);
    let wood = |w: &World, k: usize| w.forest.trees[k].shape.limbs.iter().filter(|l| l.role == TreeRole::Branch).count();
    elapse(&mut w, 1.);
    let first = wood(&w, hazel[0]);
    elapse(&mut w, 6.);
    let t = &w.forest.trees[hazel[0]];
    assert!(treeparts::valid(&t.shape), "the shoots are not sound timber");
    let top = t.shape.limbs.iter().map(|l| l.b.y).fold(0., f32::max) - t.base.y;
    println!("  a cut hazel has {first} pieces of new wood after an hour, {} after seven, {top:.2} m high", wood(&w, hazel[0]));
    assert!(first > 2 && wood(&w, hazel[0]) > first && (0.6..2.).contains(&top) && t.shape.decay == 0);
    assert_eq!(wood(&w, hazel[1]), 0, "rotten wood came back to life");
    let eye = w.spawn;
    let bytes = archive::capture(&mut w, eye, 0.).unwrap();
    let mut copy = Box::new(World::new());
    copy.revision = WorldSpec::WOODS;
    copy.generate(7);
    copy.build(None).unwrap();
    let (mut e, mut time) = (Eye::default(), 0.);
    archive::resume(&mut copy, &mut e, &mut time, &bytes).unwrap();
    assert!(archive::capture(&mut copy, e, time).unwrap() == bytes);
}
/// Thousands of chips sink into the ground and none of their mass is lost.
fn chips() {
    let mut w = world();
    let at = plot(&w, 0);
    let mut r = RNG::new(5);
    for k in 0..3000u32 {
        let p = at + r.disk() * 2.;
        let mineral = k % 3 == 0;
        let mut c = WoodChip { origin: 77 + k as u64, uid: k + 1, atoms: vec![k as i32], milligrams: if k == 0 { 90_000 } else { 200 + (k % 50) as i32 * 40 }, settled: true, mineral, ..Default::default() };
        c.shape.block(V3::ZERO, v3(0.006, 0.002, 0.004), 0xd8b070, if mineral { STONE } else { TIMBER });
        c.pose.origin = up(p, w.ground(p.x, p.y) + 0.002);
        w.forest.debris.chips.push(c);
    }
    w.forest.debris.rebuild();
    let sum = |w: &World| w.forest.debris.chips.iter().map(|c| c.milligrams as i64).sum::<i64>() + w.forest.returned.iter().sum::<i64>();
    let (natural, total) = (w.forest.debris.natural, sum(&w));
    let mut left = Vec::new();
    for _ in 0..8 { elapse(&mut w, 0.5); left.push(w.forest.debris.chips.len() - natural); assert!(sum(&w) == total, "chips are unaccounted for"); }
    println!("3000 chips, left each half hour: {left:?}");
    assert!(left[0] > 500 && left[7] < 60);
    assert!(w.forest.debris.chips.iter().any(|c| c.milligrams == 90_000), "a workable stone must stay");
}
/// Exposed posts weaken and fall under a load that they carried when new.
fn posts() {
    let mut w = world();
    let at = plot(&w, 0);
    let mut stand = |k: u64, species: Species, roof: bool| {
        let p = at + v2(k as f32 * 3. - 3., 0.);
        let mut shape = Mesh { tree_id: 5000 + k, ..Default::default() };
        treeparts::rod(&mut shape, -1, TreeRole::Trunk, -Y * 0.7, Y * 0.7, 0.05, 0.05, 8, 0x8a6a48, species);
        let a = Arc::new(Artifact { item: Item::Stick, id: 700 + k, grams: 5000, length: 1.4, diameter: 0.1, shape, ..Default::default() });
        let y = w.ground(p.x, p.y);
        w.housing.structure.nodes.push(work::Joint { member: Some(a), capacity: 1.0e4, pin: up(p, y), pose: flat(up(p, y + 0.7)), ..Default::default() });
        if roof {
            fit(&mut w, slab(800 + k, v3(1., 0.02, 1.)), flat(up(p, y + 1.6)));
            w.housing.structure.nodes.last_mut().unwrap().parent = 700 + k;
        }
    };
    stand(0, Species::Pine, false);
    stand(1, Species::Oak, false);
    stand(2, Species::Pine, true);
    let strength = |w: &World, id: u64| w.housing.structure.nodes.iter().find(|j| j.article().id == id).map_or(0., |j| j.capacity / 1.0e4);
    for _ in 0..30 { elapse(&mut w, 1.); }
    let [pine, oak, dry] = [700, 701, 702].map(|id| strength(&w, id));
    println!("Strength after 30 hours: pine {pine:.2}, oak {oak:.2}, pine under a roof {dry:.2}");
    assert!(pine < oak && oak < 1. && pine + 0.1 < dry && pine > 0.3);
}
/// Stopping halfway makes no difference.
fn reload() {
    let mut w = world();
    let at = plot(&w, 0);
    let load = dig(&mut w, at, 0.4, 0.3);
    w.bed.impact(at + 1.2, 0.3, load);
    w.bed.update_meshes();
    elapse(&mut w, 0.4);
    let eye = w.camera(0.);
    let bytes = archive::capture(&mut w, eye, 0.).unwrap();
    let mut copy = world();
    let (mut e, mut t) = (Eye::default(), 0.);
    archive::resume(&mut copy, &mut e, &mut t, &bytes).unwrap();
    for x in [&mut w, &mut copy] { elapse(x, 0.6); }
    assert!(archive::capture(&mut w, eye, 0.).unwrap() == archive::capture(&mut copy, e, t).unwrap(), "a reload changed the weather");
    // Soil thrown out of the world outlives the hole it came from.
    let far = plot(&w, 50);
    let lost = dig(&mut w, far, 0.15, 0.01);
    w.tool.escaped += &lost;
    elapse(&mut w, 2.5);
    assert!(archive::capture(&mut w, eye, 0.).is_ok(), "escaped soil blocked the save");
    let carried = w.tool.inventory();
    assert!(w.bed.conserved(&carried));
    // A copied clod is still caught, with every ledger in use.
    let id = *w.bed.modified.iter().next().unwrap();
    let id = w.bed.addresses.find(id).unwrap();
    w.bed.cells[id as usize].loose.amount[1] += 50;
    assert!(!w.bed.conserved(&carried));
}
/// The valley of the first saves lives by the same laws.
fn classic() {
    let mut w = Box::new(World::new());
    w.build(None).unwrap();
    let at = v2(1.4, 6.);
    let load = dig(&mut w, at, 0.4, 0.3);
    w.tool.escaped += &load;
    let before = depth(&w, at);
    elapse(&mut w, 3.);
    println!("Classic hole: {:.0} cm, {:.0} cm after 3 hours", before * 100., depth(&w, at) * 100.);
    assert!(depth(&w, at) < 0.7 * before && w.bed.conserved(&w.tool.inventory()));
}
/// An existing save, named on the command line, ages and saves again.
fn earlier(path: &str) {
    let bytes = archive::load(path.as_ref()).unwrap();
    let revision = archive::grown_by(&bytes).unwrap();
    let mut w = Box::new(World::new());
    w.revision = revision;
    w.generate(archive::world_seed(&bytes).unwrap());
    w.build(None).unwrap();
    let (mut e, mut t) = (Eye::default(), 0.);
    archive::resume(&mut w, &mut e, &mut t, &bytes).unwrap();
    println!("Generator {revision}: {:.1} MB, {} chips, {} disturbed columns, {} joints", bytes.len() as f32 * 1e-6, w.forest.debris.chips.len() - w.forest.debris.natural, w.bed.modified.len(), w.housing.structure.nodes.len());
    let (mut worst, mut sum, mut n) = (0f64, 0., 0);
    for _ in 0..5 {
        for _ in 0..240 {
            let begin = std::time::Instant::now();
            w.age = (w.age / 120 + 1) * 120;
            w.forest.now = w.age;
            hewn::nature::advance(&mut w);
            let ms = begin.elapsed().as_secs_f64() * 1e3;
            worst = worst.max(ms); sum += ms; n += 1;
        }
        elapse(&mut w, 0.9);
        let bytes = archive::capture(&mut w, e, t).unwrap();
        println!("  {:.1} MB, {} chips, {} columns, {} joints; a pass takes {:.2} ms, at worst {worst:.1}", bytes.len() as f32 * 1e-6, w.forest.debris.chips.len() - w.forest.debris.natural, w.bed.modified.len(), w.housing.structure.nodes.len(), sum / n as f64);
        worst = 0.;
    }
}
fn main() {
    if let Some(path) = std::env::args().nth(1) { return earlier(&path); }
    let begin = std::time::Instant::now();
    rot();
    std::thread::scope(|s| {
        let jobs: [fn(); 10] = [fungi, forest_floor, holes, prints, cut_grass, chips, posts, reload, classic, coppice];
        let threads: Vec<_> = jobs.into_iter().map(|j| s.spawn(j)).collect();
        for t in threads { t.join().unwrap(); }
    });
    println!("{:.1} s", begin.elapsed().as_secs_f32());
}
