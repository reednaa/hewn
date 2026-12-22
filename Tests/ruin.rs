use hewn::archive;
use hewn::field_run::FieldRun;
use hewn::world::*;
use std::collections::HashSet;
use std::sync::Arc;

fn total(w: &World) -> i64 {
    let stocks = w.housing.houses.iter().flat_map(|h| &h.plan.stock).chain([&w.housing.loose, w.survival.inv.stock()]).chain(w.survival.nodes.iter().map(|n| &n.objects));
    stocks.map(|s| stock_milligrams(s)).sum::<i64>()
        + w.forest.wood.iter().map(|d| d.grams as i64 * 1000).sum::<i64>()
        + w.forest.debris.chips.iter().map(|c| c.milligrams as i64).sum::<i64>()
        + w.survival.inv.hauled().map_or(0, |a| a.milligrams())
        - w.stone_damage.rocks.iter().map(|r| r.milligrams as i64).sum::<i64>()
}
fn restore(w: &mut World, eye: Eye) {
    let bytes = archive::capture(w, eye, 1.).unwrap();
    let mut copy = World::new();
    copy.scene = w.scene;
    copy.style = w.style;
    copy.build(None).unwrap();
    let (mut at, mut clock) = (eye, 0.);
    archive::resume(&mut copy, &mut at, &mut clock, &bytes).unwrap();
    assert!(clock == 1. && total(&copy) == total(w));
    assert!(bytes == archive::capture(&mut copy, at, clock).unwrap());
    assert!(copy.housing.solids.v == w.housing.solids.v);
}
fn check_assembly(h: &Housing) {
    let mut first = 0;
    let mut ids = HashSet::new();
    let found = |face: i32| h.member_at(face).map(|m| (m.id, m.first));
    for m in &h.members {
        assert!(m.first == first && m.end > first && m.end % 3 == 0);
        assert!(found(first) == Some((m.id, m.first)) && found(m.end - 3) == Some((m.id, m.first)));
        let object = h.houses[m.house as usize].plan.stock[m.slot as usize].iter().find(|a| a.id == m.id).unwrap();
        assert!(ids.insert(m.id));
        if object.item != Item::Cord {
            let placed = &h.solids.v[m.first as usize..m.end as usize];
            assert!(object.shape.v.len() == placed.len());
            for (v, q) in object.shape.v.iter().zip(placed) { assert!(distance(m.pose.point(v.pos()), q.pos()) < 0.00002); }
        }
        first = m.end;
    }
    assert!(first as usize == h.solids.v.len() && h.member_at(first).is_none() && h.member_at(-1).is_none());
    for a in h.houses.iter().flat_map(|h| h.plan.stock.iter().flatten()) { assert!(ids.remove(&a.id)); }
    assert!(ids.is_empty());
}

/// A controlled contact for isolating a particular hinge, thread or stone
/// inside the assembly. The destructive tests below use actual hand swings.
fn contact(h: &Housing, article: &ArtifactRef, energy: f32) -> WoodImpact {
    let m = h.members.iter().find(|m| m.id == article.id).unwrap();
    for i in (m.first..m.end).step_by(3) {
        let v = &h.solids.v[i as usize..];
        let (a, b, c) = (v[0].pos(), v[1].pos(), v[2].pos());
        let n = cross(b - a, c - a);
        if length_squared(n) < 1.0e-15 { continue; }
        let (normal, point) = (unit(n), (a + b + c) / 3.);
        let motion = -normal * (2. * energy / 0.61).sqrt();
        return WoodImpact { surface: Impact::House, face: i, material: v[0].attrs & 255, normal, point, motion,
            momentum: 0.61 * length(motion), energy, contacts: vec![point], ..Default::default() };
    }
    unreachable!()
}
fn strike(r: &mut FieldRun, article: &ArtifactRef, energy: f32) -> bool { let hit = contact(&r.w.housing, article, energy); Housing::impact(r.w, &hit) }
fn plan<'a>(r: &'a FieldRun) -> &'a HousePlan { &r.w.housing.houses[0].plan }

fn repair(r: &mut FieldRun) {
    let before = total(r.w);
    let (gate, flax) = (plan(r).stock[1][4].clone(), plan(r).stock[1][8].clone());
    assert!(flax.item == Item::Fibre);
    r.collect(Item::Fibre, 1, Item::Count).unwrap();
    let replacement = r.w.survival.inv.find(Item::Fibre).unwrap();
    assert!(strike(r, &flax, 2.));
    let is = |a: &ArtifactRef, b: &ArtifactRef| Arc::ptr_eq(a, b);
    assert!(plan(r).lost[1] != 0 && r.w.housing.loose.len() == 1 && is(&r.w.housing.loose[0], &flax));
    assert!(is(&plan(r).stock[1][4], &gate) && plan(r).gate(0) && plan(r).roof);
    check_assembly(&r.w.housing);
    restore(r.w, r.eye);
    assert!(total(r.w) == before);
    r.eye = r.building_view();
    r.w.housing.toggle();
    Housing::update(r.w, r.eye);
    let h = &r.w.housing;
    assert!(h.selected() == HousePart::Door && h.valid && !h.cladding());
    assert!(Housing::place(r.w, r.eye));
    assert!(plan(r).lost[1] == 0 && is(&plan(r).stock[1][8], &replacement) && is(&plan(r).stock[1][4], &gate));
    assert!(r.w.survival.inv.find_id(replacement.id).is_none());
    check_assembly(&r.w.housing);
    for _ in 0..50 {
        if r.w.housing.loose.is_empty() { break; }
        r.wait(0.1);
    }
    assert!(total(r.w) == before);
    assert!(r.w.survival.nodes.iter().flat_map(|n| &n.objects).any(|a| is(a, &flax)));
}

fn hinge(r: &mut FieldRun) {
    let before = total(r.w);
    let (bar, hinge) = (plan(r).stock[1][4].clone(), plan(r).stock[1][6].clone());
    let e = r.building_view();
    assert!(bar.item == Item::Stick && hinge.item == Item::Cord);
    assert!(r.w.housing.toggle_door(e) && plan(r).open[0]);
    check_assembly(&r.w.housing);
    assert!(strike(r, &hinge, 5.));
    let p = plan(r);
    assert!(!p.gate(0) && !p.open[0] && !r.w.housing.door_near(e) && p.roof);
    assert!(p.lost[1] != 0 && p.base_count(1) == 3);
    assert!(r.w.housing.loose.iter().any(|a| Arc::ptr_eq(a, &hinge)));
    assert!(r.w.forest.wood.iter().any(|b| b.record.as_ref().is_some_and(|a| Arc::ptr_eq(a, &bar))));
    assert!(total(r.w) == before);
    check_assembly(&r.w.housing);
    restore(r.w, r.eye);
    r.wait(0.5);
    assert!(total(r.w) == before);
}

fn failure(scene: i32) {
    let mut w = World::new();
    w.scene = scene;
    w.style = BedStyle::Joined;
    w.build(None).unwrap();
    let r = &mut FieldRun::new(&mut w);
    r.first_tools().unwrap();
    r.backpack().unwrap();
    r.house(6).unwrap();
    if scene == 0 { r.cladding().unwrap(); }
    check_assembly(&r.w.housing);
    if scene == 2 { repair(r); }
    if scene == 1 { hinge(r); }
    r.equip(if scene == 1 { Item::Pick } else { Item::Axe }).unwrap();
    let original = total(r.w);
    let (post, roof) = (plan(r).stock[1][0].clone(), plan(r).stock[5][0].clone());
    assert!(!strike(r, &post, 0.));
    assert!(Arc::ptr_eq(&plan(r).stock[1][0], &post) && total(r.w) == original);
    let target = house_art::post(plan(r), 0, 0).at_height(plan(r).level + 1.29);
    let mut swings = 0;
    while plan(r).panels[0] != HousePart::Empty && swings < 24 {
        let before = plan(r).stock[1][0].clone();
        assert!(r.aim_post(&before, target, swings));
        let hit = r.forecast(r.eye);
        assert!(hit.surface == Impact::House && r.w.housing.member_at(hit.face).unwrap().id == before.id);
        r.chop().unwrap();
        assert!(total(r.w) == original);
        swings += 1;
    }
    let p = plan(r);
    assert!(!p.roof && p.stock[1].is_empty() && p.stock[5].is_empty());
    assert!(!r.w.housing.sheltered(p.center) && !r.w.housing.door_near(r.building_view()));
    assert!(!p.stock[2].is_empty() && !p.stock[4].is_empty());
    assert!(r.w.housing.falling.active() > 0 && r.w.forest.active > 0);
    // A released rafter may already have shed a branch during the swing.
    // Require its original body and account for the whole source tree.
    let bodies = |tree: u64| r.w.forest.wood.iter().filter(move |b| b.shape.tree_id == tree);
    let chips = |tree: u64| r.w.forest.debris.chips.iter().filter(move |c| c.origin == tree);
    let mass = |tree: u64| bodies(tree).map(|b| b.grams as i64 * 1000).sum::<i64>() + chips(tree).map(|c| c.milligrams as i64).sum::<i64>();
    let rafter = bodies(roof.shape.tree_id).find(|b| b.id == roof.id).unwrap();
    assert!(rafter.record.as_ref().map_or(rafter.grams < roof.grams, |a| Arc::ptr_eq(a, &roof)));
    assert!(mass(roof.shape.tree_id) == roof.milligrams());
    let tree = post.shape.tree_id;
    assert!(bodies(tree).all(|b| treeparts::valid(&b.shape)));
    let (stem, pieces) = (mass(tree), bodies(tree).count());
    let atoms: usize = chips(tree).map(|c| c.atoms.len()).sum();
    assert!(stem == post.milligrams() && pieces >= 2 && atoms > 0);
    check_assembly(&r.w.housing);
    restore(r.w, r.eye);
    let count = r.w.housing.falling.active();
    r.wait(1.4);
    assert!(total(r.w) == original && r.w.housing.falling.active() < count);
    println!("  scene {scene}, {}, {swings} swings, {pieces} timber sections, {atoms} atoms, {stem} mg accounted for", item_name(r.w.actions.held));
}
fn main() { for scene in 0..3 { failure(scene); } }
