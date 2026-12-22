use hewn::field_run::*;
use std::collections::HashSet;
use std::sync::Arc;

fn same(a: &Option<ArtifactRef>, b: &ArtifactRef) -> bool { a.as_ref().is_some_and(|a| Arc::ptr_eq(a, b)) }
fn all_same(a: &[ArtifactRef], b: &[ArtifactRef]) -> bool { a.len() == b.len() && a.iter().zip(b).all(|(a, b)| Arc::ptr_eq(a, b)) }

fn bow_and_arrow(route: &mut FieldRun) {
    let original = route.w.survival.inv.find(Item::Bow).unwrap();
    assert!(original.parts.len() == 4);
    assert!(Actions::unlash(route.w, &original) && route.w.survival.inv.find_id(original.id).is_none());
    for part in &original.parts { assert!(same(&route.w.survival.inv.find_id(part.id), part)); }
    route.craft(Item::Bow, 1).unwrap();
    let bow = route.w.survival.inv.find(Item::Bow).unwrap();
    assert!(all_same(&bow.parts, &original.parts) && bow.grams == original.grams);
    let shaft = route.w.survival.inv.find(Item::Arrow).unwrap();
    assert!(shaft.grams > 0 && !shaft.parts.is_empty());
    route.equip(Item::Bow).unwrap();
    let mut e = route.building_view();
    e.pitch = -0.972;
    route.eye = e;
    assert!(Actions::use_(route.w, e));
    route.wait(0.86);
    assert!(route.w.actions.bow.draw == 1. && route.w.survival.inv.has(Item::Arrow, 3));
    route.w.actions.release();
    assert!(!route.w.actions.bow.drawing && route.w.survival.inv.count(Item::Arrow) == 3);
    assert!(Actions::use_(route.w, e));
    route.wait(0.34);
    Actions::release_use(route.w, e);
    assert!(route.w.actions.bow.shots == 1 && route.w.survival.inv.count(Item::Arrow) == 2);
    route.wait(0.46);
    let w = &mut *route.w;
    assert!(w.actions.bow.shafts.len() == 1);
    let hit = w.actions.bow.shafts[0].clone();
    assert!(hit.impact == Impact::Soil && Arc::ptr_eq(&hit.object, &shaft) && w.survival.inv.find_id(shaft.id).is_none());
    assert!((hit.point.y - w.ground(hit.point.x, hit.point.z)).abs() < 0.012);
    e.look_at(hit.point);
    assert!(Actions::embedded(w, e) == 0);
    assert!(Actions::interact(w, e) && w.survival.inv.count(Item::Arrow) == 3);
    assert!(w.actions.bow.shafts.is_empty() && same(&w.survival.inv.find_id(shaft.id), &shaft));
}
fn harvest_tree(route: &mut FieldRun) {
    route.eye = route.w.camera(0.);
    let id = route.face_tree(false).unwrap();
    let i = id as usize;
    let tree = &route.w.forest.trees[i];
    let original = tree.shape.tree_id;
    let total = treeparts::milligrams(&tree.shape);
    // A transverse stroke can leave part of a leaf attached. Its uid
    // is shared by those portions. Its individual sites must be disjoint.
    let sites = |l: &TreeLimb| { let uid = l.uid; (0..if l.role == TreeRole::Foliage { botany::LeafShear::end(l) } else { 0 }).map(move |j| (uid, j)) };
    let mut tissue: HashSet<(u32, i32)> = tree.shape.limbs.iter().flat_map(sites).collect();
    let ids: Vec<u32> = tree.shape.limbs.iter().map(|l| l.uid).collect();
    let (count, mass, start) = (route.w.survival.nodes.len(), route.w.survival.inv.grams(), route.w.forest.wood.len());
    let estimate = route.forecast(route.eye);
    assert!(estimate.valid() && estimate.tree == id);
    route.chop().unwrap();
    let f = &route.w.forest;
    let tree = &f.trees[i];
    assert!(tree.cut.changed && tree.cut.removed > 0 && !tree.falling());
    assert!(distance(f.last.p, estimate.point) < 1.0e-5);
    assert!(!f.debris.chips.is_empty() && f.debris.active() > 0);
    route.weaken(id, 0).unwrap();
    assert!(route.w.forest.trees[i].falling());
    route.settle(id).unwrap();
    let w = &*route.w;
    let f = &w.forest;
    let tree = &f.trees[i];
    assert!(f.wood.len() > start && tree.cut.felled);
    let crown = &f.wood[start];
    assert!(crown.resting && crown.shape.tree_id == original);
    let mut timber = 0;
    let mut found = HashSet::new();
    let mut standing = |l: &TreeLimb| {
        found.insert(l.uid);
        for site in sites(l) { assert!(tissue.remove(&site)); }
    };
    tree.shape.limbs.iter().for_each(&mut standing);
    for body in f.wood.iter().filter(|b| b.shape.tree_id == original) {
        timber += treeparts::milligrams(&body.shape);
        assert!(treeparts::valid(&body.shape));
        body.shape.limbs.iter().for_each(&mut standing);
    }
    assert!(w.survival.nodes.len() == count && w.survival.inv.grams() == mass);
    let (mut chips, mut removed) = (0i64, 0i32);
    for chip in f.debris.chips.iter().filter(|c| c.origin == original) {
        chips += chip.milligrams as i64;
        if chip.foliage {
            found.insert(chip.uid);
            for &atom in &chip.atoms { assert!(tissue.remove(&(chip.uid, atom))); }
        } else { removed += chip.atoms.len() as i32; }
    }
    assert!(ids.iter().all(|id| found.contains(id)));
    assert!(removed == tree.cut.removed + f.landing.stone_atoms && removed > 0);
    assert!(tissue.is_empty());
    assert!(total == treeparts::milligrams(&tree.shape) + timber + chips);
    assert!(w.bed.conserved(&Mix::default()));
    println!("  {removed} wood atoms released in {} fragments, {:.3} kg accounted for", f.debris.chips.len(), total as f64 * 1.0e-6);
}
fn shoot(route: &mut FieldRun, e: &mut Eye, target: V3, seconds: f32) -> Shaft {
    let inv = &route.w.survival.inv;
    let draw = saturate((seconds * 60.).ceil() * 1.37 / 60.);
    let arrow = inv.find(Item::Arrow).unwrap();
    let profile = workshop::profile(&inv.find(Item::Bow).unwrap().parts);
    // Splitting the shaft and point changes both mass and drag.
    // Aim at the fitted rail using the same flight step as Archery.
    let speed = profile.speed(&arrow, draw);
    let drag = clamp(0.0038 * sq(arrow.diameter / 0.020) * 110. / arrow.grams as f32, 0.0006, 0.026);
    let reach = distance(e.p.xz(), target.xz());
    e.look_at(target);
    for _ in 0..4 {
        let dir = v2(e.pitch.cos(), e.pitch.sin());
        let (mut p, mut v) = (dir * 0.64, dir * speed);
        for _ in 0..120 {
            if p.x >= reach { break; }
            v.y -= 9.81 / 120.;
            v *= 1. - drag * length(v) / 120.;
            p += v * min(1. / 120., (reach - p.x) / v.x);
        }
        e.pitch += (target.y - e.p.y - p.y).atan2(reach);
    }
    e.yaw -= (profile.drift + clamp(arrow.curve * 0.23, -0.012, 0.012)) / e.pitch.cos();
    route.eye = *e;
    assert!(Actions::use_(route.w, *e));
    route.wait(seconds);
    Actions::release_use(route.w, *e);
    route.wait(0.6);
    assert!(route.w.actions.bow.shafts.len() == 1);
    let lodged = route.w.actions.bow.shafts[0].clone();
    assert!(Arc::ptr_eq(&lodged.object, &arrow) && lodged.impact == Impact::House && route.w.survival.inv.find_id(arrow.id).is_none());
    lodged
}
fn main() {
    use Item::*;
    for scene in 0..3 {
        let mut w = World::new();
        w.scene = scene;
        w.style = BedStyle::Joined;
        w.build(None).unwrap();
        assert!(w.housing.houses.is_empty() && w.survival.inv.grams() == 0);
        assert!(w.actions.held == Count && !Actions::equip(&mut w, Bow) && !Actions::equip(&mut w, Axe));
        assert!(!w.tool.equipped && !w.meadow.mower.equipped);
        let mut route = FieldRun::new(&mut w);
        route.first_tools().unwrap();
        bow_and_arrow(&mut route);
        route.backpack().unwrap();
        route.stone().unwrap();
        for item in [Pack, Pick, Spade] { assert!(route.w.survival.inv.has(item, 1)); }
        route.house(6).unwrap();
        route.cladding().unwrap();
        let plan = |r: &FieldRun| r.w.housing.houses[0].plan.clone();
        let p = plan(&route);
        for slot in 1..=5 { assert!(p.courses(slot) == Housing::max_courses(p.part_at(slot))); }
        let mut e = route.building_view();
        assert!(!route.w.housing.active && route.w.housing.door_near(e) && route.w.housing.sheltered(p.center));

        // Undo one lashing from the gate and rebind its two particular
        // branches through the ordinary build controls.
        let frame = p.stock[1].clone();
        e.look_at(route.w.housing.gate_target());
        assert!(Actions::build_mode(route.w) && Actions::build(route.w, e, true));
        let p = plan(&route);
        assert!(p.courses(1) == 0 && frame.len() == p.stock[1].len() + 3);
        for part in frame.iter().rev().take(3) {
            let inv = &mut route.w.survival.inv;
            assert!(same(&inv.find_id(part.id), part) && inv.prefer(part.id));
        }
        assert!(Actions::build(route.w, e, false) && all_same(&frame, &plan(&route).stock[1]));
        assert!(route.w.housing.active && Actions::build_mode(route.w) && !route.w.housing.active);

        route.collect(Stick, 4, Count).unwrap();
        route.collect(Fibre, 12, Count).unwrap();
        route.craft(Cord, 2).unwrap();
        route.equip(Bow).unwrap();
        // The light gate rails can be knocked out of their lashings
        // at full draw. Use less force to leave a rail to catch the point.
        let target = route.w.housing.gate_target();
        let gate = shoot(&mut route, &mut e, target, 0.215);
        assert!(plan(&route).local(gate.point.xz(), 0).y > 0.8);
        e.look_at(gate.point);
        assert!(Actions::interact(route.w, e) && same(&route.w.survival.inv.find_id(gate.object.id), &gate.object));
        assert!(!plan(&route).open[0] && Actions::interact(route.w, e) && plan(&route).open[0]);
        assert!(route.w.housing.trace(e.p, gate.point - Z * 0.33).is_none());
        // Centre the shot on the upper rear rail. Its own curve and the
        // two post seats determine the target, including on uneven ground.
        let p = plan(&route);
        let rail = house_art::piece(&p.stock[3], Log, 3);
        let seat = |k: i32| {
            let upright = house_art::post(&p, 2, k);
            let x = if k != 0 { 1. } else { -1. } * house_art::POST_OFFSET;
            let y = house_art::site(&p, x, HousePlan::RADIUS, 2, 1.445).y;
            upright.at_height(y) - Z * (0.75 * upright.radius() + 0.315 * rail.diameter)
        };
        let beam = house_art::span_pose(rail, seat(0), seat(1), -Z + Y * 0.18);
        let rear = shoot(&mut route, &mut e, beam.at(0.), 0.82);
        let p = plan(&route);
        assert!(p.local(rear.point.xz(), 2).y > 0.43);
        let mut at = e.p.xz();
        for _ in 0..70 { at = route.w.constrain(at - v2(0., 0.05), at, 0.); }
        assert!(distance(at, p.center) < 0.002);
        let mut inside = Eye::at(up(at, route.w.floor(at) + 1.58));
        inside.look_at(rear.point);
        // Find the exposed shaft through the actual boughs. Move only to
        // reachable points inside the frame and keep the normal reach test.
        for step in 0..16 {
            if Actions::embedded(route.w, inside) >= 0 { break; }
            let next = route.w.constrain(at + radial(step as f32 * PI / 8.).xz() * 0.42, at, 0.);
            inside.p = up(next, route.w.floor(next) + if step % 2 != 0 { 1.13 } else { 1.58 });
            inside.look_at(rear.point - unit(rear.velocity) * (0.47 * rear.object.length));
        }
        assert!(Actions::interact(route.w, inside) && same(&route.w.survival.inv.find_id(rear.object.id), &rear.object));
        assert!(route.w.survival.inv.count(Arrow) == 3 && route.w.actions.bow.shafts.is_empty());

        // Weave inside the doorway, put the recovered arrow away and take
        // it back. A loaded basket cannot be dismantled.
        route.equip(Count).unwrap();
        let step = p.world(0., 1.47, 0);
        let w = &mut *route.w;
        let mut entry = Eye::new(up(step, w.floor(step) + 1.58), 0., -0.65);
        // A torn gate panel can leave loose fibre directly in the
        // centre. Aim beside it while staying inside the same room.
        for yaw in [0., -0.25, 0.25] {
            entry.yaw = yaw;
            entry.pitch = if yaw == 0. { -0.65 } else { -0.45 };
            if Storage::create(w, entry) { break; }
        }
        assert!(w.storage.baskets.len() == 1);
        let ribs = w.storage.baskets[0].frame.clone();
        assert!(p.contains(w.storage.baskets[0].p.xz(), 0.));
        entry.look_at(w.storage.focus(0));
        assert!(Storage::target(w, entry) == 0 && w.survival.inv.prefer(rear.object.id));
        assert!(w.storage.shift(0, &mut w.survival.inv, Arrow, 1, 0) && same(&w.storage.baskets[0].find(Arrow).cloned(), &rear.object));
        assert!(!Storage::dismantle(w, entry) && w.survival.inv.find_id(rear.object.id).is_none());
        assert!(w.storage.shift(0, &mut w.survival.inv, Arrow, -1, 0) && same(&w.survival.inv.find_id(rear.object.id), &rear.object));
        assert!(Storage::dismantle(w, entry) && w.storage.baskets.is_empty());
        for piece in &ribs { assert!(same(&w.survival.inv.find_id(piece.id), piece)); }
        assert!(Actions::interact(w, e) && !w.housing.houses[0].plan.open[0]);
        // An arrow can pull flax out of the panel even if it catches
        // in the rail. Closing a damaged gate cannot repair that gap.
        let lost = w.housing.houses[0].plan.lost[1];
        if lost != 0 {
            assert!(lost & !(7 << 8) == 0 && !w.housing.sheltered(p.center));
            route.collect(Fibre, lost.count_ones() as i32, Count).unwrap();
            e.look_at(route.w.housing.gate_target());
            assert!(Actions::build_mode(route.w) && Actions::build(route.w, e, false) && plan(&route).lost[1] == 0);
        }
        assert!(route.w.housing.sheltered(p.center));
        println!("Scene {scene}   {} gathering stops, {:.2} kg carried, 3 shots, laced shelter, gate and basket",
            route.visits, route.w.survival.inv.grams() as f32 * 0.001);
        route.eye = route.w.camera(0.08);
        harvest_tree(&mut route);
    }
}
