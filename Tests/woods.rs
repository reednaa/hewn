//! Worlds with biomes: what grows in them, what a newcomer finds near the
//! start, and whether they come back from a save unchanged.
use hewn::archive;
use hewn::ecology::{Biome, Ecology};
use hewn::field_run::*;
use hewn::walker::Walker;
use treeparts::Species;

fn world(seed: u64) -> Box<World> {
    let mut w = Box::new(World::new());
    w.revision = WorldSpec::WOODS;
    w.generate(seed);
    w.build(None).unwrap();
    w
}
fn check(seed: u64) {
    let begin = std::time::Instant::now();
    let mut w = world(seed);
    let took = begin.elapsed().as_secs_f32();
    let g = w.terrain.clone().unwrap();
    let e = Ecology::new(&g);
    let mut kinds = [0; 8];
    let mut triangles = 0;
    let mut ids = std::collections::HashSet::new();
    for t in &w.forest.trees {
        assert!(treeparts::valid(&t.shape), "seed {seed}: a tree is not sound timber");
        assert!(ids.insert(t.shape.tree_id), "seed {seed}: two trees share an identity");
        assert!(w.water_depth(t.base.xz()) < 0.05, "seed {seed}: a tree stands in water");
        kinds[treeparts::species(&t.shape, &t.shape.limbs[0]) as usize] += 1;
        triangles += t.shape.v.len() / 3;
    }
    assert!(kinds.iter().filter(|&&n| n > 0).count() >= 5, "seed {seed}: {kinds:?}");
    for b in &w.forest.wood { assert!(treeparts::valid(&b.shape) && ids.insert(b.id)); }
    // A bare-handed newcomer needs sticks, stone and fibre within a short walk.
    let start = w.camera(0.);
    let near = |item: Item, reach: f32| w.survival.nodes.iter().filter(|n| distance(n.p, start.p) < reach && !valid_item(n.tool)).flat_map(|n| &n.objects).filter(|a| a.item == item).count();
    let found = [near(Item::Stick, 45.), near(Item::Stone, 45.), near(Item::Fibre, 45.)];
    let bushes = w.forest.trees.iter().filter(|t| t.shape.limbs.iter().filter(|l| l.parent == 0 && l.role == TreeRole::Branch).count() > 4 && t.height < 3. && distance(t.base, start.p) < 60.).count();
    assert!(found[0] >= 3 && found[0] + 3 * bushes >= 12 && found[1] >= 2 && found[2] >= 4, "seed {seed}: {found:?} finds and {bushes} bushes near the start");
    let mut area = [0; Biome::COUNT];
    for i in 0..3600 { let p = v2((i % 60) as f32, (i / 60) as f32) * 4. - 118.; area[e.quick(p) as usize] += 1; }
    assert!(area.iter().filter(|&&n| n > 60).count() >= 4, "seed {seed}: {area:?}");
    println!("Seed {seed}: {took:.1} s, {} woody plants {kinds:?}, {:.1} M triangles, {} fallen, {} finds, {} stems of grass, near the start {found:?} and {bushes} bushes",
        w.forest.trees.len(), triangles as f32 * 1e-6, w.forest.wood.len(), w.survival.nodes.len(), w.meadow.stems.len());

    // Leave a mark, save it and compare with the world that went on living.
    w.step(start, 1. / 60.);
    let bytes = archive::capture(&mut w, start, 0.).unwrap();
    assert_eq!(archive::vintage(&bytes), Some((archive::VERSION, WorldSpec::WOODS)));
    let mut copy = world(seed);
    let (mut eye, mut time) = (Eye::default(), 0.);
    archive::resume(&mut copy, &mut eye, &mut time, &bytes).unwrap();
    assert!(archive::capture(&mut copy, eye, time).unwrap() == bytes, "seed {seed} changed when saved again");
    for _ in 0..30 { w.step(start, 1. / 60.); copy.step(eye, 1. / 60.); }
    assert!(archive::capture(&mut w, start, 0.).unwrap() == archive::capture(&mut copy, eye, time).unwrap(), "seed {seed} diverged");
    println!("  {:.1} MB saved", bytes.len() as f32 * 1e-6);
}
/// Oak, birch and willow make real tools and timber like the older trees.
fn timber() {
    let mut w = world(7);
    let k = w.forest.trees.iter().position(|t| treeparts::species(&t.shape, &t.shape.limbs[0]) == Species::Birch && t.height > 4. && t.shape.decay == 0).unwrap();
    let before = treeparts::milligrams(&w.forest.trees[k].shape);
    let m = &mut w.forest.trees[k].shape;
    let mut high = Mesh::default();
    let cut = treeparts::cut_at(m, 1, 0.5);
    assert!(treeparts::split(m, cut, &mut high));
    assert_eq!(treeparts::milligrams(m) + treeparts::milligrams(&high), before);
    assert_eq!(treeparts::species(&high, &high.limbs[0]), Species::Birch);
}
/// Growth at the legs slows a walker until it is cut away.
fn thicket() {
    let mut w = world(7);
    let snare = w.survival.nodes.iter().position(|n| !n.dropped && n.objects.iter().filter(|a| a.item == Item::Fibre && a.curve > 0.09 && a.length > 0.6).count() > 2);
    if let Some(k) = snare {
        let p = w.survival.nodes[k].p.xz();
        let before = w.tangle(p);
        w.survival.nodes[k].objects.clear();
        assert!(before > w.tangle(p) + 0.3, "brambles held nobody: {before}");
    }
    let k = w.forest.trees.iter().position(|t| t.height < 3. && w.tangle(t.base.xz()) > 0.4).expect("no bush is in the way");
    let p = w.forest.trees[k].base.xz();
    let walk = |w: &mut World| {
        let mut eye = Eye::at(up(p, w.floor(p) + 1.58));
        let mut walker = Walker::default();
        walker.advance(w, &mut eye, v2(0., 1.), false, false, 0.1);
        length(walker.velocity)
    };
    let slow = walk(&mut w);
    let id = w.forest.trees[k].shape.tree_id;
    w.forest.trees[k].shape = Mesh { tree_id: id, ..Default::default() };
    w.forest.trees[k].leaves = Default::default();
    w.forest.trees[k].stir = 0.;
    let free = walk(&mut w);
    assert!(slow < 0.8 * free, "{slow} m/s through a bush, {free} m/s without it");
    println!("A bush slows a walker from {free:.2} to {slow:.2} m/s");
}
fn main() {
    thicket();
    let seeds: Vec<u64> = std::env::args().skip(1).filter_map(|a| a.parse().ok()).collect();
    let seeds = if seeds.is_empty() { vec![3, 7, 6] } else { seeds };
    for s in seeds { check(s); }
    timber();
}
