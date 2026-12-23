use hewn::archive;
use hewn::field_run::*;
use std::sync::Arc;

/// Every occupied cell of the original trunk must have one custodian.
/// No extra addresses may appear, even in a chip or during a frame change.
fn account(f: &Forest, tree: usize, input: &WoodGrid, input_mg: i64) {
    let mut found = vec![0u8; input.state.size()];
    let id = f.trees[tree].shape.tree_id;
    let mut mg = 0;
    let mut put = |i: i32| {
        assert!(input.solid(i));
        assert!(std::mem::replace(&mut found[i as usize], 1) == 0);
    };
    for m in std::iter::once(&f.trees[tree].shape).chain(f.wood.iter().map(|b| &b.shape)).filter(|m| m.tree_id == id) {
        mg += treeparts::milligrams(m);
        for g in m.grids.iter().filter(|g| g.uid == input.uid) {
            assert!(g.state.size() == input.state.size());
            (0..g.state.size() as i32).filter(|&i| g.solid(i)).for_each(&mut put);
        }
    }
    for chip in f.debris.chips.iter().filter(|c| c.origin == id) {
        mg += chip.milligrams as i64;
        if chip.uid == input.uid { chip.atoms.iter().copied().for_each(&mut put); }
    }
    assert!(input.state.iter().eq(found));
    // Small chips may have sunk into the soil by now, and only there.
    let sunk = input_mg - mg;
    println!("  {sunk} mg missing from tree {id:x}, {} mg of wood became soil", f.returned[0]);
    assert!((0..=f.returned[0]).contains(&sunk));
}

fn world(scene: i32) -> Box<World> {
    let mut w = Box::new(World::new());
    w.scene = scene;
    w.style = BedStyle::Joined;
    w.build(None).unwrap();
    w
}
fn test(scene: i32) {
    let mut w = world(scene);
    let mut route = FieldRun::new(&mut w);
    route.first_tools().unwrap();
    route.backpack().unwrap();
    route.stone().unwrap();
    route.eye = route.w.camera(0.);
    let tree = route.face_tree(true).unwrap();
    let at = tree as usize;
    let root = &route.w.forest.trees[at].shape;
    let id = root.tree_id;
    let initial = wood::lattice(root, 0);
    let original = treeparts::milligrams(root);
    route.weaken(tree, 0).unwrap();
    account(&route.w.forest, at, &initial, original);
    route.settle(tree).unwrap();
    let index = route.section(tree, 1.07).unwrap();
    account(&route.w.forest, at, &initial, original);
    let body = route.w.forest.wood[index as usize].clone();
    let shape = &body.shape;
    let part = route.take_wood(index).unwrap();
    assert!(fits_log(HousePart::Deck, &part));
    assert!(part.id == body.id && part.grams == body.grams);
    assert!(part.shape.tree_id == id);
    assert!(part.shape.limbs.len() == shape.limbs.len());
    assert!(part.shape.v.len() == shape.v.len());
    let same = |a: Option<&ArtifactRef>| a.is_some_and(|a| Arc::ptr_eq(a, &part));
    assert!(same(route.w.survival.inv.hauled().as_ref()));
    let eye = route.eye;
    assert!(Actions::set_down(route.w, eye));
    account(&route.w.forest, at, &initial, original);
    assert!(same(route.w.forest.wood.last().unwrap().record.as_ref()));
    let last = route.w.forest.wood.len() as i32 - 1;
    assert!(same(Some(&route.take_wood(last).unwrap())));
    route.house(1).unwrap();
    let w = &mut *route.w;
    assert!(w.housing.houses[0].plan.stock[0].iter().any(|a| same(Some(a))));
    assert!(w.survival.inv.find_id(body.id).is_none() && w.survival.inv.hauled().is_none());
    let saved = archive::capture(w, route.eye, 12.).unwrap();
    let mut replay = world(scene);
    let (mut eye, mut time) = (Eye::default(), 0.);
    archive::resume(&mut replay, &mut eye, &mut time, &saved).unwrap();
    assert!(archive::capture(&mut replay, eye, time).unwrap() == saved);
    let retained = &replay.housing.houses[0].plan.stock[0].iter().find(|a| a.id == body.id).unwrap().shape;
    assert!(retained.tree_id == id && !retained.grids.is_empty());
    assert!(retained.grids.len() == shape.grids.len());
    for (a, b) in retained.grids.iter().zip(&shape.grids) {
        assert!(a.uid == b.uid);
        assert!(a.state == b.state);
        assert!(a.bonds == b.bonds);
    }
    assert!(vertex_bytes(&retained.v) == vertex_bytes(&part.shape.v));
    route.eye = route.building_view();
    if !route.w.housing.active { assert!(Actions::build_mode(route.w)); }
    let eye = route.eye;
    assert!(Actions::build(route.w, eye, true) && same(route.w.survival.inv.find_id(body.id).as_ref()));
    println!("Scene {scene}    tree {tree}, {} g with {} limbs retained through two cuts, release, foundation, save and dismantling",
        body.grams, shape.limbs.len());
}
fn main() { for scene in 0..3 { test(scene); } }
