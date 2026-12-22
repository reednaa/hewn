use hewn::world::*;
use std::collections::HashSet;
use std::sync::Arc;
use Item as I;

fn milligrams(s: &Survival) -> i64 {
    stock_milligrams(s.inv.stock()) + s.inv.hauled().map_or(0, |a| a.milligrams())
        + s.nodes.iter().map(|n| stock_milligrams(&n.objects)).sum::<i64>()
}
fn is(a: &Option<ArtifactRef>, b: &ArtifactRef) -> bool { a.as_ref().is_some_and(|a| Arc::ptr_eq(a, b)) }
fn same(a: &[ArtifactRef], b: &[ArtifactRef]) -> bool { a.len() == b.len() && a.iter().zip(b).all(|(a, b)| Arc::ptr_eq(a, b)) }

/// A rebuild from saved specimens must agree with the incremental render and
/// collision geometry, including spent sources and partly gathered clusters.
fn compare_restore(w: &World, s: &Survival) {
    let mut copy = Survival::default();
    (copy.inv, copy.nodes) = (s.inv.clone(), s.nodes.clone());
    copy.restore(w);
    assert!(copy.inv == s.inv && milligrams(&copy) == milligrams(s));
    assert!(copy.mesh.v.len() == s.mesh.v.len());
    for (a, b) in copy.mesh.v.iter().zip(&s.mesh.v) {
        assert!(a.albedo == b.albedo && a.attrs == b.attrs && a.normal == b.normal);
        assert!(distance(a.pos(), b.pos()) < 0.00001);
    }
    for node in &s.nodes {
        let (p, mut a, mut b) = (node.p, V3::ZERO, V3::ZERO);
        let hit = s.trace(p + Y, p - Y, &mut a);
        assert!(hit == copy.trace(p + Y, p - Y, &mut b));
        if hit { assert!(distance(a, b) < 1.0e-5); }
    }
}

/// Check that every result is made from just the selected inputs and every
/// removed specimen is represented in at least one product's ancestry.
fn craft(inv: &mut Inventory, item: Item, n: i32) {
    let recipe = recipe_for(item).unwrap();
    for _ in 0..n {
        let before = inv.clone();
        let selected = inv.ingredients(item, false);
        assert!(inv.can_craft(item) && inv.reason(item, false).is_empty() && !selected.is_empty() && *inv == before);
        assert!(inv.craft(item, false) && inv.grams() == before.grams());
        let result: Stock = inv.of(item).into_iter().filter(|p| before.find_id(p.id).is_none()).collect();
        for p in &result { assert!(valid_artifact(p) && (!p.parts.is_empty() || !p.ancestors.is_empty())); }
        assert!((recipe.yields == 0 || result.len() as i32 == recipe.yields) && stock_milligrams(&result) == stock_milligrams(&selected));
        assert!(is(&inv.find(item), &result[0]));
        for a in &selected {
            assert!(inv.find_id(a.id).is_none() && !inv.can_put(a));
            assert!(result.iter().any(|p| contains_id(p, a.id)));
        }
        for a in before.stock() {
            if selected.iter().any(|s| Arc::ptr_eq(s, a)) { continue; }
            let now = inv.find_id(a.id);
            assert!(is(&now, a) || (item == I::Stone && now.unwrap().wear > a.wear));
        }
    }
}
fn stack(item: Item, count: i32) -> Stack { Stack { item, count } }

fn transactions(s: &Survival) {
    let mut inv = Inventory::default();
    assert!(inv.grams() == 0 && inv.capacity() == Inventory::HAND_CAPACITY);
    assert!(!inv.put(ArtifactRef::default()));
    for r in &RECIPES {
        assert!(!inv.can_craft(r.item) && !inv.reason(r.item, false).is_empty());
        assert!(!inv.craft(r.item, false) && inv.grams() == 0);
    }
    let stones = &s.nodes[1].objects;
    assert!(inv.put(stones[0].clone()));
    assert!(!inv.put(stones[0].clone()) && !inv.put(Arc::new((*stones[0]).clone())));
    assert!(!inv.put_stock(&[stones[1].clone(), stones[1].clone()]));
    assert!(!inv.can_craft(I::Stone) && !inv.craft(I::Stone, false));
    assert!(!inv.reason(I::Stone, false).is_empty() && inv.put(stones[1].clone()));
    let before = inv.clone();
    let mut out = vec![stones[2].clone()];
    let repeated = [stack(I::Stone, 1), stack(I::Stone, 2)];
    assert!(!inv.has_cost(&repeated) && !inv.extract(&repeated, &mut out));
    assert!(!inv.extract(&[stack(I::Stone, -1)], &mut out) && !inv.extract(&[stack(I::Stone, i32::MAX)], &mut out));
    assert!(!inv.extract(&[stack(I::Count, 1)], &mut out) && inv == before && same(&out, &stones[2..3]));
    assert!(!inv.prefer(0) && inv.prefer(stones[1].id));
    craft(&mut inv, I::Stone, 1);
    assert!(inv.find_id(stones[0].id).unwrap().wear > 0.);
    for chip in inv.of(I::Stone) { if chip.id != stones[0].id { assert!(contains_id(&chip, stones[1].id)); } }
    assert!(!inv.put(stones[1].clone()));

    // A haul has its own identity and is selected before any stored timber.
    let poles: Stock = s.nodes.iter().filter(|n| n.item() == I::Log).map(|n| n.objects[0].clone()).collect();
    assert!(poles.len() >= 19 && inv.put(poles[0].clone()));
    let weight = inv.grams();
    assert!(!inv.haul(poles[0].clone()) && !inv.haul(stones[1].clone()));
    assert!(inv.haul(poles[1].clone()) && !inv.haul(poles[2].clone()) && !inv.put(poles[1].clone()));
    assert!(inv.grams() == weight && is(&inv.find(I::Log), &poles[1]) && inv.count(I::Log) == 2);
    assert!(inv.extract(&[stack(I::Log, 1)], &mut out) && Arc::ptr_eq(out.last().unwrap(), &poles[1]) && inv.hauled().is_none());
    assert!(is(&inv.find(I::Log), &poles[0]) && inv.grams() == weight);
    assert!(inv.haul(poles[2].clone()) && inv.release_haul(&mut out) && Arc::ptr_eq(out.last().unwrap(), &poles[2]) && inv.hauled().is_none());

    // Reordering the actual shoots changes the physical bow and its response.
    let mut pair = Inventory::default();
    let sticks = &s.nodes[0].objects;
    assert!(pair.put_stock(sticks) && pair.put_stock(&s.nodes[2].objects));
    craft(&mut pair, I::Cord, 2);
    let bow = |a: usize, b: usize| {
        let mut bag = pair.clone();
        assert!(bag.prefer(sticks[b].id) && bag.prefer(sticks[a].id));
        let selected = bag.ingredients(I::Bow, false);
        assert!(Arc::ptr_eq(&selected[0], &sticks[a]) && Arc::ptr_eq(&selected[1], &sticks[b]));
        craft(&mut bag, I::Bow, 1);
        let made = bag.find(I::Bow).unwrap();
        assert!(same(&made.parts, &selected));
        made
    };
    let (matched, mixed) = (bow(1, 2), bow(3, 0));
    let (a, b) = (workshop::profile(&matched.parts), workshop::profile(&mixed.parts));
    assert!(matched.id != mixed.id && a.stiffness != b.stiffness && a.span != b.span);
    assert!(a.efficiency > b.efficiency);
}

fn shaft_selection(s: &Survival) {
    let mut crooked = None;
    for node in s.nodes.iter().filter(|n| n.item() == I::Stick) {
        let mut usable = 0;
        for branch in &node.objects {
            if shaft_fit::check(branch).is_some() {
                crooked = Some(branch.clone());
                continue;
            }
            let slivers = shaping::thirds(branch, I::Stick, X, true);
            assert!(slivers.len() == 3 && stock_grams(&slivers) == branch.grams);
            for p in &slivers { assert!(p.length >= 0.97 * branch.length && Arc::ptr_eq(&p.parts[0], branch)); }
            usable += 1;
        }
        assert!(usable > 0);
    }
    let crooked = crooked.unwrap();
    let straight = &s.nodes[0].objects[3];
    let mut bag = Inventory::default();
    assert!(bag.put(crooked.clone()) && bag.put(straight.clone()));
    assert!(bag.put_stock(&s.nodes[1].objects) && bag.put_stock(&s.nodes[2].objects));
    craft(&mut bag, I::Cord, 2);
    craft(&mut bag, I::Stone, 1);
    let before = bag.clone();
    assert!(bag.has_cost(recipe_for(I::Arrow).unwrap().inputs) && !bag.can_craft(I::Arrow));
    assert!(!bag.reason(I::Arrow, false).is_empty() && !bag.craft(I::Arrow, false) && bag == before);
    assert!(bag.prefer(straight.id) && bag.can_craft(I::Arrow));
    craft(&mut bag, I::Arrow, 1);
    for arrow in bag.of(I::Arrow) {
        let shaft = &arrow.parts[0];
        assert!(shaft.length >= 0.97 * straight.length && Arc::ptr_eq(&shaft.parts[0], straight));
    }
    assert!(is(&bag.find(I::Stick), &crooked) && bag.can_craft(I::Axe));
    let (mut root, mut twig) = (straight.shape.clone(), Mesh::default());
    let cut = treeparts::cut_at(&root, 3, 0.82);
    assert!(treeparts::split(&mut root, cut, &mut twig));
    let tip = treeparts::to_artifact(&twig, specimen_id(straight.id, 123)).unwrap();
    let mut small = Inventory::default();
    assert!(small.put(tip) && small.put_stock(&bag.of(I::Stone)) && small.put_stock(&bag.of(I::Cord)));
    assert!(!small.can_craft(I::Axe) && !small.craft(I::Axe, false) && !small.reason(I::Axe, false).is_empty());
}

fn inspect(w: &World, mut s: Survival) {
    assert!(!s.active(-1) && s.inv.grams() == 0 && !s.nodes.is_empty());
    assert!(!s.harvest(-1, w.camera(0.), I::Count));
    for item in Item::ALL {
        let hint = s.guidance(item);
        assert!(!hint.is_empty() && hint.len() <= 42);
    }
    let mut seen = HashSet::new();
    let mut clear_views = 0;
    for i in 0..s.nodes.len() as i32 {
        let n = s.nodes[i as usize].clone();
        assert!(n.count() > 0 && n.p.y > 0.07);
        for a in &n.objects {
            assert!(valid_artifact(a) && seen.insert(a.id));
            assert!(a.item == n.item() && a.parts.is_empty() && a.grams >= 3);
            assert!(a.length > 0. && a.diameter > 0. && a.flex >= 0. && a.flex <= 1.);
            if a.item != I::Stick && a.item != I::Log { continue; }
            assert!(treeparts::valid(&a.shape) && a.shape.tree_id == a.id);
            let f = treeparts::frame(&a.shape);
            assert!(f.grams == a.grams && f.size.length == a.length && f.size.diameter == a.diameter);
            assert!(f.size.branches > 0);
            if a.item == I::Log { assert!(fits_log(HousePart::Roof, a)); }
        }
        let e = s.approach(w, i);
        assert!(s.target(e, n.tool) == i && !s.hint(i).is_empty());
        assert!(forage::clear_sight(w, e.p, s.focus(i)));
        assert!(distance(w.constrain(e.p.xz(), e.p.xz(), 0.), e.p.xz()) < 0.02);
        let views = (0..16).filter(|&k| {
            let p = n.p.xz() + radial(TAU * k as f32 / 16.).xz() * 1.55;
            let mut alternate = Eye::at(up(p, w.floor(p) + 1.58));
            alternate.look_at(s.focus(i));
            distance(w.constrain(p, p, 0.), p) < 0.02 && s.target(alternate, n.tool) == i && forage::clear_sight(w, alternate.p, s.focus(i))
        }).count();
        assert!(views >= 2);
        clear_views += views;
        if !n.solid() { continue; }
        assert!(n.p.x.abs() > 2. + n.radius() || n.p.z < 5.75 - n.radius() || n.p.z > 11. + n.radius());
        if valid_item(n.tool) {
            let rev = s.revision;
            assert!(!s.harvest(i, e, I::Count) && !s.harvest(i, e, n.tool) && s.revision == rev);
        }
    }
    assert!(clear_views > s.nodes.len() * 9);
    let id = s.nearest(w.camera(0.).p, I::Stick, I::Count);
    let mut away = s.approach(w, id);
    let mut far = away;
    away.yaw += PI;
    far.p -= far.forward() * 5.;
    assert!(!s.harvest(id, away, I::Count) && !s.harvest(id, far, I::Count) && s.inv.grams() == 0);
}

fn drops_and_terrain(w: &mut World, mut s: Survival) {
    let rev = s.revision;
    s.update(w);
    assert!(s.revision == rev);
    let cell = w.bed.at(s.nodes[0].p.xz());
    let y = s.nodes[0].p.y;
    assert!(cell >= 0);
    let mut material = Mix::default();
    material.amount[LOAM as usize] = w.bed.cells[cell as usize].units(0.195);
    assert!(w.bed.deposit(cell, &material));
    w.bed.update_meshes();
    s.update(w);
    assert!(s.nodes[0].p.y > y + 0.01 && s.revision > rev);
    let w = &*w;
    let pickup = |s: &mut Survival, id: i32| { let e = s.approach(w, id); assert!(s.harvest(id, e, I::Count)); };
    let total = milligrams(&s);
    for id in 0..3 { pickup(&mut s, id); }
    for (item, n) in [(I::Cord, 4), (I::Stone, 1), (I::Axe, 1), (I::Bow, 1), (I::Arrow, 1)] { craft(&mut s.inv, item, n); }
    let log = s.nearest(w.camera(0.).p, I::Log, I::Count);
    pickup(&mut s, log);
    let q = up(v2(0., 8.), w.ground(0., 8.));
    let cargo = s.inv.stock().clone();
    assert!(!s.discard(q, stack(I::Arrow, 4), V2::ZERO) && !s.discard(v3(f32::NAN, 0., 1.), stack(I::Arrow, 1), V2::ZERO));
    for a in &cargo {
        assert!(s.drop(q, a.clone(), V2::ZERO) < 0);
        assert!(!s.discard_id(q, a.id, v2(0., f32::NAN)) && is(&s.inv.find_id(a.id), a));
        assert!(s.discard_id(q, a.id, v2(3., 4.)) && s.inv.find_id(a.id).is_none());
        s.update(w);
        let id = s.nodes.len() - 1;
        assert!(s.nodes[id].dropped && same(&s.nodes[id].objects, std::slice::from_ref(a)) && s.drop(q, a.clone(), V2::ZERO) < 0);
        assert!(distance(s.nodes[id].axis, v2(0.6, 0.8)) < 0.00001);
        assert!(milligrams(&s) == total);
        if a.item == I::Log {
            let f = forage::resting_frame(&s.nodes[id], a, V2::ZERO);
            let center = f.origin + f.x * a.curve;
            let mut hit = V3::ZERO;
            assert!(s.trace(center + Y, center - Y, &mut hit) && !s.trace(hit, hit, &mut { V3::ZERO }));
        }
        pickup(&mut s, id as i32);
        assert!(is(&s.inv.find_id(a.id), a) && !s.active(id as i32) && milligrams(&s) == total);
        assert!(!s.harvest(id as i32, w.camera(0.), I::Count));
    }
    let arrows = s.inv.of(I::Arrow);
    assert!(s.discard(q, stack(I::Arrow, 3), V2::ZERO) && !s.inv.has(I::Arrow, 1));
    assert!(same(&s.nodes.last().unwrap().objects, &arrows));
    s.update(w);
    compare_restore(w, &s);
    let last = s.nodes.len() as i32 - 1;
    pickup(&mut s, last);
    assert!(same(&s.inv.of(I::Arrow), &arrows) && milligrams(&s) == total);
}

/// Start empty and move only the exact objects found in this world. The house
/// builder has a separate placement test. Here we fund each part in turn.
struct Progress<'a> { w: &'a World, s: Survival, eye: Eye, pickups: i32 }
impl Progress<'_> {
    fn gather(&mut self, id: i32) {
        let (s, k) = (&mut self.s, id as usize);
        assert!(s.active(id));
        if id < 3 { self.eye.look_at(s.focus(id)); } else { self.eye = s.approach(self.w, id); }
        let source = s.nodes[k].objects.clone();
        assert!(s.target(self.eye, I::Count) == id && s.harvest(id, self.eye, I::Count));
        let left = &s.nodes[k].objects;
        let moved = source.len() - left.len();
        assert!(moved > 0 && same(&source[moved..], left));
        for a in &source[..moved] { assert!(is(&s.inv.find_id(a.id), a)); }
        self.pickups += 1;
    }
    fn collect(&mut self, item: Item, count: i32) {
        for _ in 0..self.s.nodes.len() {
            if self.s.inv.has(item, count) { break; }
            self.gather(self.s.nearest(self.eye.p, item, I::Count));
        }
        assert!(self.s.inv.has(item, count));
    }
    fn craft(&mut self, item: Item, n: i32) { craft(&mut self.s.inv, item, n); }
}
fn progression(w: &World, s: Survival) {
    let mass = milligrams(&s);
    let mut run = Progress { w, s, eye: w.camera(0.), pickups: 0 };
    for id in 0..3 {
        run.gather(id);
        assert!(!run.s.active(id) && !run.s.harvest(id, run.eye, I::Count));
    }
    for (item, n) in [(I::Stone, 1), (I::Cord, 4), (I::Axe, 1), (I::Bow, 1), (I::Arrow, 1)] { run.craft(item, n); }
    assert!(run.s.inv.has(I::Axe, 1) && run.s.inv.has(I::Bow, 1) && run.s.inv.count(I::Arrow) == 3);
    run.collect(I::Stick, 6);
    run.collect(I::Stone, 3);
    run.collect(I::Fibre, 18);
    run.craft(I::Cord, 6);
    run.craft(I::Pack, 1);
    assert!(run.s.inv.capacity() == Inventory::PACK_CAPACITY && !run.s.inv.can_craft(I::Pack));
    for (item, n) in [(I::Stone, 2), (I::Pick, 1), (I::Spade, 1)] { run.craft(item, n); }
    assert!(run.s.inv.has(I::Spade, 1) && run.s.inv.has(I::Pick, 1) && run.s.inv.has(I::Pack, 1));
    let outcrop = run.s.nodes.iter().position(|n| n.tool == I::Pick).unwrap();
    let e = run.s.approach(w, outcrop as i32);
    assert!(!run.s.harvest(outcrop as i32, e, I::Axe));
    assert!(!run.s.harvest(outcrop as i32, e, I::Pick));
    run.s.nodes[outcrop].tool = I::Count;
    run.gather(outcrop as i32);
    assert!(milligrams(&run.s) == mass);
    let mut built = Stock::new();
    for part in [HousePart::Deck, HousePart::Door, HousePart::Wall, HousePart::Window, HousePart::Window, HousePart::Roof] {
        let cost = house_cost(part);
        for need in cost.iter().filter(|c| c.item == I::Cord) {
            run.collect(I::Fibre, 2 * need.count);
            run.craft(I::Cord, need.count);
        }
        // Leave long members until last so the hauling slot can take the final beam.
        for need in cost.iter().filter(|c| c.item != I::Log) { run.collect(need.item, need.count); }
        for need in cost.iter().filter(|c| c.item == I::Log) { run.collect(need.item, need.count); }
        let bag = &mut run.s.inv;
        let pack = bag.find(I::Pack).unwrap();
        if bag.grams() - pack.grams > Inventory::HAND_CAPACITY {
            let before = bag.clone();
            assert!(bag.take_id(pack.id).is_none() && *bag == before);
        }
        let first = built.len();
        assert!(bag.extract(cost, &mut built));
        for a in &built[first..] { assert!(house_fits(part, a)); }
        assert!(stock_milligrams(&built) + milligrams(&run.s) == mass);
        compare_restore(w, &run.s);
    }
    let s = &run.s;
    assert!(!s.active(0) && !s.active(1) && !s.active(2));
    println!("  scene {}, {} natural sources, {} harvests, all recipes and six house parts, {} g conserved", w.scene, s.nodes.len(), run.pickups, mass / 1000);
}

fn main() {
    for scene in 0..3 {
        let mut w = Box::new(World::new());
        w.scene = scene;
        w.style = BedStyle::Joined;
        w.build(None).unwrap();
        transactions(&w.survival);
        shaft_selection(&w.survival);
        inspect(&w, w.survival.clone());
        progression(&w, w.survival.clone());
        let s = w.survival.clone();
        drops_and_terrain(&mut w, s);
    }
}
