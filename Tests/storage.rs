use hewn::world::*;
use std::sync::Arc;

fn mass(w: &World) -> i32 {
    let s = &w.survival;
    s.inv.grams() + s.inv.hauled().map_or(0, |a| a.grams)
        + s.nodes.iter().map(|n| stock_grams(&n.objects)).sum::<i32>()
        + w.storage.baskets.iter().map(|b| b.grams() + stock_grams(&b.frame)).sum::<i32>()
        + w.housing.houses.iter().flat_map(|h| &h.plan.stock).map(|s| stock_grams(s)).sum::<i32>()
}
fn same(a: &[ArtifactRef], b: &[ArtifactRef]) -> bool { a.len() == b.len() && a.iter().zip(b).all(|(a, b)| Arc::ptr_eq(a, b)) }
fn holds(inv: &Inventory, a: &ArtifactRef) -> bool { inv.find_id(a.id).is_some_and(|b| Arc::ptr_eq(a, &b)) }
fn here(w: &World, target: V2) -> Eye {
    let p = target + v2(0., 1.47);
    Eye::new(up(p, w.floor(p) + 1.58), 0., -0.65)
}
fn harvest(w: &mut World, id: i32) -> bool { let e = w.survival.approach(w, id); w.survival.harvest(id, e, Item::Count) }
fn gather(w: &mut World, item: Item, count: i32) {
    while !w.survival.inv.has(item, count) {
        let id = w.survival.nearest(w.camera(0.).p, item, Item::Count);
        assert!(w.survival.active(id) && harvest(w, id));
    }
}
fn craft(w: &mut World, item: Item) { assert!(w.survival.inv.craft(item, false)); }
fn materials(w: &mut World, n: i32) {
    gather(w, Item::Stick, 4 * n);
    gather(w, Item::Fibre, 12 * n);
    for _ in 0..2 * n { craft(w, Item::Cord); }
}
fn shift(w: &mut World, id: i32, item: Item, n: i32) -> bool { w.storage.shift(id, &mut w.survival.inv, item, n, 0) }

/// Fire at an actual rib. A ray through a gap in the weave may miss.
fn compare_restore(w: &World) {
    let original = &w.storage;
    let mut copy = Storage::default();
    assert!(copy.restore_from(w, original.baskets.clone()));
    let v = &original.mesh.v;
    assert!(!v.is_empty() && v.len() == copy.mesh.v.len() && v.len() % 3 == 0);
    for (a, b) in copy.mesh.v.iter().zip(v) {
        assert!(a.albedo == b.albedo && a.attrs == b.attrs && a.normal == b.normal);
        assert!(distance(a.pos(), b.pos()) < 0.00001);
    }
    let area = |t: &&[Vertex]| length(cross(t[1].pos() - t[0].pos(), t[2].pos() - t[0].pos()));
    let t = v.chunks_exact(3).max_by(|a, b| area(a).total_cmp(&area(b))).unwrap();
    let (p, q, r) = (t[0].pos(), t[1].pos(), t[2].pos());
    let (center, n) = ((p + q + r) / 3., unit(cross(q - p, r - p)) * 0.02);
    assert!(area(&t) > 0.);
    let x = original.trace(center + n, center - n).unwrap();
    let y = copy.trace(center + n, center - n).unwrap();
    assert!(distance(x, y) < 1.0e-5 && copy.trace(center, center).is_none());
    assert!(sweep_contact(w, center + n, center - n, &mut { V3::ZERO }) == Impact::Basket);
}

fn progression(w: &mut World) {
    let site = here(w, v2(0., 8.));
    let total = mass(w);
    assert!(w.survival.inv.grams() == 0 && w.storage.baskets.is_empty());
    assert!(!Storage::create(w, site) && !w.storage.feedback.is_empty());
    assert!(w.storage.baskets.is_empty() && w.storage.revision == 0);
    for id in 0..3 { assert!(harvest(w, id)); }
    materials(w, 1);
    let mut before = w.survival.inv.clone();
    let mut expected = Stock::new();
    assert!(before.extract(Storage::cost(), &mut expected));
    assert!(Storage::create(w, site) && mass(w) == total);
    let id = Storage::target(w, site);
    assert!(id == 0 && w.storage.valid(id) && w.storage.nearest(site.p) == id);
    assert!(w.storage.aimed(Storage::approach(w, id)) == id);
    let at = w.storage.baskets[0].p;
    assert!(w.storage.baskets[0].is_empty() && same(&w.storage.baskets[0].frame, &expected) && w.survival.inv == before);
    assert!((at.y - w.floor(at.xz())).abs() < 0.001);
    let revision = w.storage.revision;
    let frame_vertices = w.storage.mesh.v.len();
    Storage::update(w);
    assert!(w.storage.revision == revision);
    let mut far = site;
    far.p.z += 5.;
    assert!(w.storage.aimed(far) == -1 && !Storage::dismantle(w, far));
    let mut away = site;
    away.yaw += PI;
    assert!(w.storage.aimed(away) == -1);
    assert!(distance(w.storage.constrain(at.xz(), site.p.xz()), at.xz()) > Basket::RADIUS);
    compare_restore(w);

    let stones = w.survival.inv.of(Item::Stone);
    assert!(w.survival.inv.prefer(stones[2].id));
    assert!(w.storage.transfer_limit(id, &w.survival.inv, Item::Stone, true) == 3);
    assert!(shift(w, id, Item::Stone, 2));
    assert!(same(&w.storage.baskets[0].contents, &[stones[2].clone(), stones[0].clone()]));
    assert!(w.storage.mesh.v.len() == frame_vertices + stones[2].shape.v.len() + stones[0].shape.v.len());
    assert!(!Storage::dismantle(w, site) && mass(w) == total);
    assert!(!w.storage.prefer(id, stones[1].id) && w.storage.prefer(id, stones[0].id));
    let first = |w: &World| w.storage.baskets[0].find(Item::Stone).unwrap().id;
    assert!(first(w) == stones[0].id);
    compare_restore(w);
    assert!(shift(w, id, Item::Stone, -1) && holds(&w.survival.inv, &stones[0]));
    assert!(first(w) == stones[2].id && shift(w, id, Item::Stone, -1));
    assert!(w.storage.mesh.v.len() == frame_vertices && w.storage.baskets[0].is_empty());
    assert!(Storage::dismantle(w, site) && mass(w) == total);
    for a in expected.iter().chain(&stones) { assert!(holds(&w.survival.inv, a)); }
    assert!(w.storage.mesh.v.is_empty() && w.storage.baskets.is_empty() && w.storage.aimed(site) < 0);
}

fn transfers(w: &mut World) {
    let eye = here(w, v2(0., 8.));
    let total = mass(w);
    assert!(Storage::create(w, eye));
    let failed = |w: &mut World, id: i32, key: Item, n: i32, chosen: u64| {
        let (before, cargo, rev) = (w.survival.inv.clone(), w.storage.baskets[0].contents.clone(), w.storage.revision);
        assert!(!w.storage.shift(id, &mut w.survival.inv, key, n, chosen));
        assert!(w.survival.inv == before && same(&w.storage.baskets[0].contents, &cargo) && w.storage.revision == rev && !w.storage.feedback.is_empty());
        assert!(mass(w) == total);
    };
    for (id, key, n) in [(-1, Item::Log, 1), (1, Item::Log, 1), (0, Item::Count, 1), (0, Item::Log, i32::MIN), (0, Item::Log, i32::MAX), (0, Item::Log, 0), (0, Item::Log, -1)] {
        failed(w, id, key, n, 0);
    }
    gather(w, Item::Log, 1);
    failed(w, 0, Item::Log, 1, 0);
    assert!(w.storage.transfer_limit(0, &w.survival.inv, Item::Log, true) == 0);
    let pole = w.survival.inv.find(Item::Log).unwrap();
    let ground = up(v2(0., 10.), w.ground(0., 10.));
    assert!(w.survival.discard_id(ground, pole.id, V2::ZERO));
    Survival::update_world(w);
    gather(w, Item::Stick, 2);
    gather(w, Item::Fibre, 4);
    for item in [Item::Cord, Item::Cord, Item::Stone, Item::Pick] { craft(w, item); }

    // Fill the basket only with real chert collected in this landscape.
    // Stones near the limit differ in weight, so test the exact next one.
    let mut deposits = 0;
    loop {
        let limit = w.storage.transfer_limit(0, &w.survival.inv, Item::Stone, true);
        if limit > 0 {
            assert!(shift(w, 0, Item::Stone, limit) && mass(w) == total);
            deposits += limit;
        }
        if w.survival.inv.has(Item::Stone, 1) { break; }
        let id = w.survival.nearest(eye.p, Item::Stone, Item::Pick);
        assert!(w.survival.active(id));
        if valid_item(w.survival.nodes[id as usize].tool) { let e = w.survival.approach(w, id); assert!(!w.survival.harvest(id, e, Item::Pick)); }
        // Isolate transfer capacity from the impact simulation tested in Field.
        w.survival.nodes[id as usize].tool = Item::Count;
        assert!(harvest(w, id));
    }
    let b = &w.storage.baskets[0];
    let stone = w.survival.inv.find(Item::Stone).unwrap();
    assert!(b.count(Item::Stone) == deposits && b.grams() <= Storage::CAPACITY);
    assert!(stone.grams > Storage::CAPACITY - b.grams());
    failed(w, 0, Item::Stone, 1, 0);
    failed(w, 0, Item::Stone, 1, stone.id);
    let can_take = w.storage.transfer_limit(0, &w.survival.inv, Item::Stone, false);
    assert!(can_take < w.storage.baskets[0].count(Item::Stone));
    failed(w, 0, Item::Stone, -can_take - 1, 0);
    compare_restore(w);
    let original = w.storage.baskets.clone();
    let mut copy = Storage::default();
    assert!(copy.restore_from(w, original.clone()));
    // A missing article cannot be expressed in a stock, so it needs no case.
    let breaks: [&dyn Fn(&mut Vec<Basket>); 6] = [
        &|bad| { bad[0].frame.pop(); },
        &|bad| bad[0].contents[0] = bad[0].contents[1].clone(),
        &|bad| bad[0].contents[0] = bad[0].frame[0].clone(),
        &|bad| bad.push(bad[0].clone()),
        &|bad| bad[0].p.x = f32::NAN,
        &|bad| bad[0].contents = vec![pole.clone()],
    ];
    for change in breaks {
        let mut bad = original.clone();
        change(&mut bad);
        let rev = copy.revision;
        assert!(!copy.restore_from(w, bad) && copy.revision == rev);
        assert!(same(&copy.baskets[0].contents, &original[0].contents) && same(&copy.baskets[0].frame, &original[0].frame));
    }
    println!("  scene {}, {deposits} individual cherts weighing {} g, next {} g refused", w.scene, original[0].grams(), stone.grams);
}

fn multiple(w: &mut World) {
    let total = mass(w);
    let (left, right) = (here(w, v2(-0.64, 8.)), here(w, v2(0.71, 8.)));
    materials(w, 2);
    gather(w, Item::Stone, 3);
    let before = w.survival.inv.clone();
    assert!(Storage::create(w, left));
    let after = w.survival.inv.clone();
    assert!(!Storage::create(w, left) && w.survival.inv == after);
    assert!(Storage::create(w, right));
    assert!(Storage::target(w, left) == 0 && Storage::target(w, right) == 1);
    assert!(shift(w, 1, Item::Stone, 2) && shift(w, 0, Item::Stone, 1));
    compare_restore(w);
    assert!(shift(w, 0, Item::Stone, -1));
    compare_restore(w);
    assert!(Storage::dismantle(w, left));
    assert!(!w.storage.valid(1) && Storage::target(w, right) == 0 && w.storage.baskets[0].count(Item::Stone) == 2);
    assert!(!Storage::dismantle(w, right));
    assert!(shift(w, 0, Item::Stone, -2) && Storage::dismantle(w, right));
    assert!(mass(w) == total && w.storage.mesh.v.is_empty());
    for a in before.stock() { assert!(holds(&w.survival.inv, a)); }
}

fn ground_and_floor(w: &mut World) {
    let total = mass(w);
    gather(w, Item::Fibre, 10);
    for item in [Item::Cord, Item::Cord, Item::Pack] { craft(w, item); }
    materials(w, 1);
    gather(w, Item::Stone, 5);
    gather(w, Item::Log, 2);
    let builder = Eye::new(v3(0., w.ground(0., 11.5) + 1.58, 11.5), 0., -0.36);
    w.housing.toggle();
    assert!(Housing::place(w, builder));
    let plan = w.housing.houses[0].plan.clone();
    let edge = here(w, plan.center + v2(HousePlan::RADIUS - 0.02, 0.));
    let before = w.survival.inv.clone();
    assert!(!Storage::create(w, edge) && w.survival.inv == before);
    let center = here(w, plan.center);
    assert!(Storage::create(w, center));
    let b = w.storage.baskets[0].p;
    assert!((b.y - w.floor(b.xz())).abs() < 0.001 && Storage::target(w, center) == 0);
    let q = plan.world(-0.78, 0., 0);
    let at = up(q, w.ground(q.x, q.y));
    assert!(w.survival.discard(at, Stack::new(Item::Stone, 1), V2::ZERO));
    w.update_cover();
    let dropped = |w: &World| w.survival.nodes.last().unwrap().p.y;
    assert!((dropped(w) - w.floor(q)).abs() < 0.001);
    let rev = w.storage.revision;
    assert!(Housing::remove(w, builder));
    w.update_cover();
    Storage::update(w);
    assert!((dropped(w) - w.ground(q.x, q.y)).abs() < 0.001);
    let b = w.storage.baskets[0].p;
    assert!((b.y - w.ground(b.x, b.z)).abs() < 0.001);
    let k = w.bed.at(b.xz());
    assert!(k >= 0);
    let mut load = Mix::default();
    load.amount[LOAM as usize] = w.bed.cells[k as usize].units(0.168);
    assert!(w.bed.deposit(k, &load));
    w.bed.update_meshes();
    Storage::update(w);
    assert!(w.storage.baskets[0].p.y > b.y + 0.01 && w.storage.revision > rev);
    assert!(mass(w) == total);
    compare_restore(w);
}

fn main() {
    for i in 0..3 {
        let mut world = World::new();
        let w = &mut world;
        w.scene = i;
        w.style = BedStyle::Joined;
        w.build(None).unwrap();
        progression(w);
        transfers(w);
        w.storage = Default::default();
        Survival::seed_world(w);
        multiple(w);
        ground_and_floor(w);
    }
}
