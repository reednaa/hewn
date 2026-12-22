use hewn::world::*;
use HousePart as P;
use Item as I;
use std::sync::Arc;

// Start with no supplies. Camera cuts shorten the walks between objects,
// while harvesting, fitting, retrieval and disassembly use game operations.
fn site(scene: i32) -> World {
    let mut w = World::new();
    w.scene = scene;
    w.style = BedStyle::Joined;
    w.build(None).unwrap();
    if w.forest.wood.is_empty() { populate_windfall(&mut w); w.forest.rebuild(false); }
    assert!(w.survival.inv.grams() == 0 && w.survival.inv.hauled().is_none() && w.housing.houses.is_empty());
    w
}
/// Raise the soil by a plane, without changing what it is made of.
fn skew(w: &mut World, tilt: f32, bias: f32) {
    for c in w.bed.cells.iter_mut() { c.base += tilt * c.site.x + bias; }
    for r in w.bed.rims.iter_mut() { r.y += tilt * r.p.x + bias; }
}
fn eye_at(w: &World, p: V2) -> Eye { Eye::new(up(p, w.ground(p.x, p.y) + 1.58), 0., -0.36) }
fn builder(w: &World) -> Eye { eye_at(w, v2(0., 11.5)) }
fn facing(w: &World, plan: &HousePlan, side: i32) -> Eye {
    let mut e = eye_at(w, plan.world(0., 3.11, side));
    let p = plan.world(0., HousePlan::RADIUS, side);
    e.look_at(up(p, plan.grade(p) + 1.05));
    e
}
fn plan(w: &World) -> &HousePlan { &w.housing.houses[0].plan }
fn same(a: &[ArtifactRef], b: &[ArtifactRef]) -> bool { a.len() == b.len() && a.iter().zip(b).all(|(a, b)| Arc::ptr_eq(a, b)) }
fn holds(w: &World, a: &ArtifactRef) -> bool { w.survival.inv.find_id(a.id).is_some_and(|b| Arc::ptr_eq(a, &b)) }
fn craft(w: &mut World, item: I) { assert!(w.survival.inv.craft(item, false)); }
fn gather(w: &mut World, item: I, count: i32) {
    while w.survival.inv.count(item) < count {
        if item == I::Cord {
            gather(w, I::Fibre, 2);
            craft(w, I::Cord);
            continue;
        }
        let id = w.survival.nearest(w.camera(0.).p, item, I::Count);
        assert!(id >= 0);
        let e = w.survival.approach(w, id);
        assert!(w.survival.target(e, I::Count) == id && w.survival.harvest(id, e, I::Count));
    }
}
fn prepare(w: &mut World) {
    gather(w, I::Stick, 3);
    gather(w, I::Stone, 5);
    gather(w, I::Fibre, 12);
    craft(w, I::Stone);
    gather(w, I::Cord, 3);
    craft(w, I::Axe);
    craft(w, I::Pack);
}
fn supply(w: &mut World, part: P) {
    for req in house_cost(part) { if req.item == I::Cord { gather(w, req.item, req.count); } }
    for req in house_cost(part) { gather(w, req.item, req.count); }
}
fn branch(w: &mut World) -> ArtifactRef {
    for i in 0..w.forest.wood.len() {
        let d = &w.forest.wood[i];
        let Some(l) = d.shape.limbs.first().filter(|l| l.role == TreeRole::Branch) else { continue };
        let (id, grip) = (d.id, d.pose.point(blend(l.a, l.b, 0.32)));
        for k in 0..18 {
            let q = grip.xz() + radial(k as f32 * TAU / 18.).xz() * 0.96;
            let mut e = eye_at(w, q);
            e.look_at(grip);
            if w.forest.sight(e).body != i as i32 || distance(w.constrain(q, q, 0.), q) > 0.025 { continue; }
            assert!(w.forest.pick(i as i32, &mut w.survival.inv, None));
            let a = w.survival.inv.find_id(id).unwrap();
            assert!(Housing::fits_brush(&a));
            return a;
        }
    }
    panic!("No reachable bough");
}
/// Empty the bag between disassembly steps by setting the same objects
/// down as ground pickups, so a whole shelter never has to fit in a pack.
fn lay_down(w: &mut World, stock: &Stock) {
    for (j, a) in stock.iter().enumerate() {
        if w.survival.inv.find_id(a.id).is_some() {
            let q = v2(-0.64 + 0.13 * (j % 10) as f32, 14. + 0.12 * (w.survival.nodes.len() % 13) as f32);
            let at = up(q, w.ground(q.x, q.y));
            assert!(w.survival.discard_id(at, a.id, V2::ZERO));
            assert!(Arc::ptr_eq(&w.survival.nodes.last().unwrap().objects[0], a));
        } else { assert!(w.forest.wood.iter().filter(|b| b.record.as_ref().is_some_and(|r| Arc::ptr_eq(r, a))).count() == 1); }
    }
}
fn blocked(w: &mut World, e: Eye, remove: bool) {
    let before = w.survival.inv.clone();
    let state = |w: &World| (w.housing.revision, w.housing.solids.v.len(), w.housing.houses.len());
    let old = state(w);
    let ok = if remove { Housing::remove(w, e) } else { Housing::place(w, e) };
    assert!(!ok && !w.housing.feedback.is_empty() && before == w.survival.inv && old == state(w));
}

fn siting(w: &mut World) {
    let mut e = builder(w);
    w.housing.toggle();
    blocked(w, e, false);
    assert!(w.housing.selected() == P::Deck && w.housing.supply_needed().len() == 2 && w.housing.feedback.contains("Need"));
    prepare(w);
    supply(w, P::Deck);
    for (tilt, bias) in [(0., -5.), (1.2, 0.)] {
        let (cells, rims) = (w.bed.cells.iter().map(|c| c.base).collect::<Vec<_>>(), w.bed.rims.iter().map(|r| r.y).collect::<Vec<_>>());
        skew(w, tilt, bias);
        blocked(w, e, false);
        for (c, old) in w.bed.cells.iter_mut().zip(cells) { c.base = old; }
        for (r, y) in w.bed.rims.iter_mut().zip(rims) { r.y = y; }
    }
    let edge = eye_at(w, v2(17.9, 12.));
    blocked(w, edge, false);
    w.trunks.push(Support { p: v2(1.64, 8.), radius: 0.32, tree: -1 });
    blocked(w, e, false);
    w.housing.cycle();
    Housing::update(w, e);
    let found = w.housing.proposed().center;
    assert!(w.housing.valid && distance(found, v2(0., 8.)) > 0.5);
    e.pitch += 0.025;
    Housing::update(w, e);
    assert!(distance_squared(found, w.housing.proposed().center) < 0.00001);
    w.trunks.pop();
    w.housing.toggle();
    w.housing.toggle();
    w.housing.rotate();
    e = builder(w);
    Housing::update(w, e);
    assert!((w.housing.proposed().angle - PI / 12.).abs() < 0.0001);
    w.housing.toggle();
    assert!(w.housing.preview.v.is_empty() && w.housing.solids.v.is_empty());
}

/// Reconstruct a rigidly placed article from the output triangles. Every
/// colour, material, edge and distance back to the first vertex must agree.
fn rigid(output: &Mesh, start: usize, a: &Artifact) {
    let src = &a.shape.v;
    assert!(!src.is_empty() && start + src.len() <= output.v.len());
    let out = &output.v[start..];
    for (i, v) in src.iter().enumerate() {
        assert!(out[i].attrs == v.attrs && out[i].albedo == v.albedo);
        for k in [0, i - i % 3 + (i + 1) % 3] {
            assert!((distance(v.pos(), src[k].pos()) - distance(out[i].pos(), out[k].pos())).abs() < 0.00004);
        }
    }
}
fn rigid_deck(w: &World) {
    let floor = &plan(w).stock[0];
    let mut start = 0;
    for kind in [I::Stone, I::Log] {
        for a in floor.iter().filter(|a| a.item == kind) {
            rigid(&w.housing.solids, start, a);
            start += a.shape.v.len();
        }
    }
    assert!(start == w.housing.solids.v.len());
}

fn assemble(w: &mut World) {
    let e = builder(w);
    w.housing.toggle();
    for (slot, part) in [P::Deck, P::Door, P::Window, P::Wall, P::Window, P::Roof].into_iter().enumerate() {
        Housing::update(w, e);
        assert!(w.housing.selected() == part);
        supply(w, part);
        Housing::update(w, e);
        let h = &w.housing;
        assert!(h.valid && !h.preview.v.is_empty() && h.supply_needed().is_empty());
        let selected = h.proposed().stock[slot].clone();
        for a in &selected { assert!(holds(w, a)); }
        let before = stock_milligrams(w.survival.inv.stock());
        assert!(Housing::place(w, e) && w.housing.houses.len() == 1);
        assert!(same(&plan(w).stock[slot], &selected));
        assert!(before - stock_milligrams(w.survival.inv.stock()) == stock_milligrams(&selected));
        for a in &selected { assert!(w.survival.inv.find_id(a.id).is_none()); }
        if slot == 0 { rigid_deck(w); }
        w.update_cover();
    }
    let (h, p) = (&w.housing, plan(w));
    assert!(p.complete() && !h.active && h.preview.v.is_empty());
    assert!(distance_squared(p.center, v2(0., 8.)) < 0.00001 && p.panels[0] == P::Door);
    assert!((p.ground[0] - p.ground[2]).abs() > 0.05);
    for i in 0..4 { assert!((p.grade(p.post(i)) - p.ground[i as usize]).abs() < 0.001); }
    assert!(h.fits_basket(p.center, 0.38) && !h.fits_basket(p.world(0., 1., 0), 0.38));
    assert!(h.occupied(p.center) && h.floor(p.center, w.ground(0., 8.)) == p.level);
}

fn walk(w: &mut World, side: i32) {
    let p = plan(w).clone();
    let s = side as usize;
    let e = facing(w, &p, side);
    let (normal, q) = (up(p.front(side), 0.) * 0.18, w.housing.gate_target_of(0, side));
    let outside = p.world(0., 2.05, side);
    let shut = |w: &World| w.housing.trace(q + normal, q - normal).is_some();
    assert!(w.housing.sheltered(p.center) && w.housing.door_near(e));
    assert!(shut(w));
    assert!(p.local(w.housing.constrain(p.center, outside), side).y > 0.9);
    let revision = w.housing.footprint_revision;
    assert!(w.housing.toggle_door(e) && !w.housing.sheltered(p.center));
    assert!(!shut(w));
    let mut at = outside;
    for _ in 0..50 { at = w.housing.constrain(at - p.front(side) * 0.041, at); }
    assert!(distance(at, p.center) < 0.001 && w.housing.occupied(at), "scene {} side {side} blocked at {at:?}", w.scene);
    let leaving = |w: &World, from: V2| {
        let mut e = eye_at(w, from);
        e.look_at(up(p.world(0., HousePlan::RADIUS, side), e.p.y));
        e
    };
    let in_swing = leaving(w, p.world(0., 0.86, side));
    assert!(!w.housing.toggle_door(in_swing) && plan(w).open[s]);
    let inside = leaving(w, at);
    assert!(w.housing.toggle_door(inside) && w.housing.sheltered(p.center));
    assert!(same(&plan(w).stock[s + 1], &p.stock[s + 1]) && w.housing.footprint_revision == revision);
    assert!(shut(w));
    assert!(w.housing.trace(q, q).is_none());
}

fn refit(w: &mut World) {
    let e = builder(w);
    let previous = plan(w).stock[2].clone();
    w.housing.toggle();
    w.housing.rotate();
    Housing::update(w, e);
    assert!(w.housing.selected() == P::Window && w.housing.selected_side() == 1);
    for _ in 0..3 { w.housing.cycle(); }
    Housing::update(w, e);
    assert!(w.housing.selected() == P::Door && w.housing.selected_side() == 1);
    gather(w, I::Cord, 1);
    gather(w, I::Stick, 1);
    assert!(Housing::place(w, e) && plan(w).panels[1] == P::Door);
    for a in previous.iter().filter(|a| a.item == I::Log) { assert!(plan(w).stock[2].iter().any(|b| Arc::ptr_eq(a, b))); }
    walk(w, 1);
    w.housing.toggle();
    w.housing.rotate();
    Housing::update(w, e);
    w.housing.cycle();
    assert!(Housing::place(w, e) && plan(w).panels[1] == P::Window);
}

fn canopy(h: &Housing) -> i32 {
    (0..441).filter(|k| h.cover(v2((k / 21 - 10) as f32 * 0.11, 8. + (k % 21 - 10) as f32 * 0.11)).is_finite()).count() as i32
}

fn infill(w: &mut World) {
    let e = builder(w);
    let bare = canopy(&w.housing);
    for slot in 1..=5 {
        for k in 0..Housing::max_courses(plan(w).part_at(slot)) {
            gather(w, I::Cord, 1);
            let cord = w.survival.inv.find(I::Cord).unwrap();
            let pieces = [branch(w), branch(w), cord];
            if slot == 1 {
                w.housing.toggle();
                Housing::update(w, e);
                assert!(w.housing.cladding() && Housing::place(w, e));
                w.housing.toggle();
            } else { assert!(Housing::clad(w, e, slot)); }
            let stock = &plan(w).stock[slot as usize];
            assert!(same(&stock[stock.len() - 3..], &pieces));
            assert!(plan(w).courses(slot) == k + 1);
        }
        assert!(!Housing::clad(w, e, slot));
    }
    let covered = canopy(&w.housing);
    assert!(covered > bare && covered > 310);
    println!("  scene {}, {} triangles, cover {:.1} -> {:.1} percent", w.scene, w.housing.solids.v.len() / 3, bare as f32 * 100. / 441., covered as f32 * 100. / 441.);
    walk(w, 0);
    let p = plan(w);
    for side in [1, 3] {
        let clear = (-4..=4).flat_map(|j| (0..8).map(move |k| (j, k))).filter(|&(j, k)| {
            let q = p.world(j as f32 * 0.088, 1.186, side);
            let (at, d) = (up(q, p.grade(q) + 1.18 + k as f32 * 0.085), up(p.front(side), 0.) * 0.964);
            w.housing.trace(at - d, at + d).is_none()
        }).count();
        assert!(clear > 0);
    }
}

fn persistence(w: &mut World) {
    let saved = w.housing.plans();
    let data = w.housing.solids.v.clone();
    assert!(Housing::restore(w, &saved));
    assert!(w.housing.solids.v == data);
    let breaks: [&dyn Fn(&mut HousePlan); 3] = [&|p| { p.stock[5].pop(); }, &|p| p.stock[2][0] = p.stock[1][0].clone(), &|p| p.open[1] = true];
    for change in breaks {
        let mut malformed = saved.clone();
        change(&mut malformed[0]);
        assert!(!Housing::restore(w, &malformed));
    }
    assert!(!Housing::restore(w, &[saved[0].clone(), saved[0].clone()]));
    assert!(w.housing.sheltered(v2(0., 8.)) && (0..6).all(|i| same(&plan(w).stock[i], &saved[0].stock[i])));
}

fn reclaim(w: &mut World) {
    let center = plan(w).center;
    let mut roof = eye_at(w, center);
    roof.look_at(roof.p + Y);
    let harvest = |w: &mut World, slot: i32| {
        let p = plan(w);
        let e = match slot { 0 => builder(w), 5 => roof, _ => facing(w, p, slot - 1) };
        let group = &p.stock[slot as usize];
        let returned = group[if p.courses(slot) != 0 { group.len() - 3 } else { 0 }..].to_vec();
        assert!(Housing::remove(w, e));
        lay_down(w, &returned);
    };
    w.housing.toggle();
    for slot in 1..=5 { while plan(w).courses(slot) != 0 { harvest(w, slot); } }
    harvest(w, 2);
    let front = facing(w, plan(w), 0);
    blocked(w, front, true);
    harvest(w, 5);
    for slot in [1, 3, 4] { harvest(w, slot); }
    let inside = eye_at(w, center);
    blocked(w, inside, true);
    harvest(w, 0);
    assert!(w.housing.houses.is_empty() && w.housing.solids.v.is_empty() && !w.housing.occupied(center));
    w.housing.toggle();
}

fn multiple(w: &mut World) {
    let e = builder(w);
    supply(w, P::Deck);
    w.housing.toggle();
    assert!(Housing::place(w, e));
    supply(w, P::Deck);
    let other = (2..=18).flat_map(|z| (-14..=14).map(move |x| v2(x as f32, z as f32 + 3.5))).find_map(|at| {
        let other = eye_at(w, at);
        Housing::update(w, other);
        (w.housing.selected() == P::Deck && w.housing.valid).then_some(other)
    }).expect("room for a second house");
    assert!(Housing::place(w, other) && w.housing.houses.len() == 2);
    let plans = w.housing.plans();
    assert!(!plans[0].footprint(0.).overlaps(&plans[1].footprint(0.)));
    assert!(Housing::restore(w, &plans));
    w.housing.toggle();
    assert!(Housing::remove(w, e) && w.housing.houses.len() == 1);
    assert!(w.housing.occupied(plans[1].center) && !w.housing.occupied(plans[0].center));
    assert!(Housing::remove(w, other) && w.housing.houses.is_empty());
}

/// Use two intentionally staged poles. Neither hand-carry capacity nor
/// removal of unrelated debris can stand in for the actual material.
fn staging(w: &mut World) {
    let e = builder(w);
    let lift = |w: &mut World| {
        gather(w, I::Log, 1);
        let object = w.survival.inv.find(I::Log).unwrap();
        if w.survival.inv.hauled().is_none() {
            let next = w.survival.inv.take_id(object.id).unwrap();
            assert!(w.survival.inv.haul(next));
        }
        assert!(Arc::ptr_eq(&w.survival.inv.hauled().unwrap(), &object));
        object
    };
    let mut staged = Stock::new();
    for s in [-1f32, 1.] {
        let object = lift(w);
        let mut carry = Hauling::default();
        let from = eye_at(w, v2(3.18 * s - 0.39, 8.75 + 0.5 * object.length));
        carry.follow(w, from);
        assert!(carry.release(w) && w.survival.inv.hauled().is_none());
        assert!(Arc::ptr_eq(w.forest.wood.last().unwrap().record.as_ref().unwrap(), &object));
        staged.push(object);
    }
    let bodies = w.forest.wood.len();
    w.housing.toggle();
    blocked(w, e, false);
    assert!(w.forest.wood.len() == bodies);
    gather(w, I::Stone, 4);
    Housing::update(w, e);
    assert!(w.housing.valid && w.housing.cost.contains("2 staged"));
    assert!(Housing::place(w, e) && w.forest.wood.len() + 2 == bodies);
    let stock = plan(w).stock[0].clone();
    assert!(same(&stock[..2], &staged));
    rigid_deck(w);
    // Occupy the haul slot and part of the bare-hand allowance. At least
    // one returned pole must land as a resting body alongside the site.
    let carried = lift(w);
    gather(w, I::Log, 2);
    assert!(Housing::remove(w, e) && w.housing.houses.is_empty() && Arc::ptr_eq(&w.survival.inv.hauled().unwrap(), &carried));
    assert!(w.forest.wood.len() + 2 > bodies);
    for a in &stock {
        let mut seen = holds(w, a) as i32;
        for body in w.forest.wood.iter().filter(|b| b.record.as_ref().is_some_and(|r| Arc::ptr_eq(r, a))) {
            assert!(body.grams == a.grams && body.id == a.id && body.resting);
            assert!(body.clearance(w, &body.pose, false).abs() < 0.001);
            seen += 1;
        }
        assert!(seen == 1);
    }
    assert!(stock.len() == 6);
}

fn main() {
    for scene in 0..3 {
        let w = &mut site(scene);
        siting(w);
        let fixed = |w: &World| w.bed.cells.iter().filter(|c| c.fixed).count();
        let before = fixed(w);
        assemble(w);
        walk(w, 0);
        refit(w);
        infill(w);
        persistence(w);
        reclaim(w);
        assert!(before == fixed(w));
    }
    let more = &mut site(0);
    prepare(more);
    multiple(more);
    staging(&mut site(0));
}
