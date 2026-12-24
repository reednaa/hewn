use hewn::archive;
use hewn::world::*;

fn landscape(scene: i32) -> Box<World> {
    let mut w = Box::new(World::new());
    w.scene = scene;
    w.build(None).unwrap();
    w
}
fn gather(w: &mut World, id: i32) {
    assert!(id >= 0);
    let mut e = w.survival.approach(w, id);
    let clear = |w: &World, e: Eye| !w.housing.door_near(e) && !w.home.aimed(w, e) && Storage::target(w, e) < 0 && Actions::downed(w, e).body < 0
        && Actions::resource(w, e) == id && distance(w.constrain(e.p.xz(), e.p.xz(), 0.), e.p.xz()) < 0.02;
    let focus = w.survival.focus(id);
    for k in 0..48 {
        if clear(w, e) { break; }
        let p = focus.xz() + radial(k as f32 * TAU / 16.).xz() * (1.38 - 0.52 * (k / 16) as f32);
        e = Eye::at(up(p, w.floor(p) + 1.58));
        e.look_at(focus);
    }
    let node = &w.survival.nodes[id as usize];
    assert!(clear(w, e), "scene {} {} {id} at {:.2} {:.2}, gate {}, timber {}, selected {}, stage {}", w.scene, item_name(node.item()), node.p.x, node.p.z,
        w.housing.door_near(e), Actions::downed(w, e).body, Actions::resource(w, e), house_name(w.home.next(&w.housing).part));
    let old = node.count();
    assert!(Actions::interact(w, e));
    assert!(w.survival.nodes[id as usize].count() < old);
}
fn mass(w: &World) -> i64 {
    let (inv, home) = (&w.survival.inv, &w.home);
    [inv.stock(), &home.spindle, &home.supplies, &home.feed].into_iter()
        .chain(w.survival.nodes.iter().map(|n| &n.objects))
        .chain(w.housing.houses.iter().flat_map(|h| &h.plan.stock))
        .map(|s| stock_milligrams(s)).sum::<i64>() + inv.hauled().map_or(0, |a| a.milligrams())
}
fn copy(w: &mut World, eye: Eye) -> Box<World> {
    let data = archive::capture(w, eye, 3.).unwrap();
    let mut restored = landscape(w.scene);
    let (mut at, mut t) = (eye, 0.);
    archive::resume(&mut restored, &mut at, &mut t, &data).unwrap();
    assert!(archive::capture(&mut restored, at, t).unwrap() == data);
    restored
}
/// Take cord for another project before fitting the first part. A partial
/// delivery and unfinished work on the spindle must both survive loading.
fn interrupt(original: &mut World, builder: Eye) {
    let mut trial = copy(original, builder);
    gather(&mut trial, 1);
    assert!(Home::work(&mut trial, builder));
    assert!(stock_count(&trial.home.supplies, Item::Stone) == 3);
    assert!(trial.housing.houses.is_empty());
    let w = &mut *copy(&mut trial, builder);
    assert!(w.home.turns == original.home.turns && stock_count(&w.home.supplies, Item::Stone) == 3);
    Home::advance(w, builder, 100.);
    assert!(stock_count(&w.home.supplies, Item::Cord) == 2);
    assert!(Actions::interact(w, builder));
    assert!(w.survival.inv.count(Item::Cord) == 2 && stock_count(&w.home.supplies, Item::Cord) == 0);
    assert!(Home::pack_up(w, builder) && mass(w) == mass(original));
}
/// Seconds until the first cord, and cords per hour while the feed stays full.
fn pace(w: &mut World, far: Eye) -> (f32, f32) {
    let stems = w.home.feed.clone();
    let (mut first, mut made) = (0., 0);
    for tick in 1..=36000 {
        if w.home.feed.len() < 4 { let more = stems.clone(); w.home.feed.extend(more.into_iter().take(2)); }
        Home::advance(w, far, 0.1);
        w.meadow.clock += 0.1;
        made += w.home.supplies.len();
        w.home.supplies.clear();
        if made == 1 && first == 0. { first = tick as f32 * 0.1; }
    }
    (first, made as f32)
}
fn play(scene: i32) {
    let mut first = landscape(scene);
    let w = &mut *first;
    let mut at = w.camera(0.);
    let total = mass(w);
    assert!(!Home::work(w, at) && !w.housing.active && !w.home.marked());
    for _ in 0..2 {
        // Whatever else the opening view happens to rest on, these come first.
        let id = w.home.guide(w, at, Some(-1)).node;
        assert!(id == 0 || id == 2);
        at.look_at(w.survival.focus(id));
        assert!(Actions::use_(w, at));
    }
    assert!(Home::work(w, at) && w.housing.valid);
    assert!(Actions::build_mode(w) && !w.home.marked() && mass(w) == total);
    assert!(Home::work(w, at) && w.housing.valid);
    assert!(Actions::use_(w, at) && w.home.marked() && !w.housing.active);
    assert!(w.home.spindle.len() == 7 && w.home.feed.len() == 4 && mass(w) == total);
    let spindle = w.home.position();
    let q = w.home.site.world(0., 3.45, w.home.front);
    let mut builder = Eye::at(up(q, w.floor(q) + 1.58));
    builder.look_at(w.home.base(w) + Y * 0.48);
    assert!(w.home.near(w, builder));
    let (stem, other) = (w.home.feed[0].id, w.home.feed[1].id);
    let mut far = builder;
    far.p.x += 10.;
    assert!(!Home::work(w, far));
    // From rest the wheel waits for a gust that can twist the flax.
    for _ in 0..24 { if w.home.turns == 0. { w.step(far, 0.25); } }
    assert!(w.home.turns > 0. && w.home.feed.len() == 4);
    let progress = w.home.turns;
    w.step(builder, 0.);
    assert!(w.home.turns == progress);
    if scene == 0 { interrupt(w, builder); }
    let (first, hourly) = pace(&mut copy(w, builder), far);
    println!("Scene {scene}   first cord after {first:.1} s, then {hourly:.0} an hour");
    // The wheel has to get going first, but not so slowly that nobody waits for it.
    assert!(first > 0. && first < 20. && (300. ..500.).contains(&hourly));
    let mut second = copy(w, builder);
    let w = &mut *second;
    assert!(w.home.position() == spindle && w.home.turns == progress);
    let (mut stops, mut trips, mut saw_cord, mut saw_roof) = (0, 0, false, false);
    for _ in 0..150 {
        let guide = w.home.guide(w, builder, None);
        if guide.stage.finished() { break; }
        if guide.node >= 0 { gather(w, guide.node); stops += 1; }
        else if !guide.waiting {
            assert!(Home::work(w, builder), "scene {scene} part {} missing {}, {}", house_name(guide.stage.part), item_name(guide.want), w.actions.message);
            trips += 1;
        }
        // Skip the walks but let gusts and the loaded spindle keep working.
        Home::advance(w, far, 2.);
        w.meadow.clock += 2.;
        if !saw_cord && let Some(cord) = w.home.supplies.iter().find(|a| a.item == Item::Cord) {
            assert!(cord.parts.len() == 2 && cord.parts[0].id == stem && cord.parts[1].id == other);
            saw_cord = true;
        }
        assert!(total == mass(w) && w.survival.inv.capacity() == Inventory::HAND_CAPACITY);
        saw_roof |= w.housing.houses.first().is_some_and(|h| h.plan.roof && h.plan.panel_count() == 2);
    }
    assert!(saw_cord && saw_roof && w.home.next(&w.housing).finished());
    let (site, front) = (w.home.site.clone(), w.home.front);
    assert!(w.housing.houses.len() == 1 && w.housing.sheltered(site.center));
    builder.look_at(w.housing.gate_target_of(0, front));
    assert!(Actions::interact(w, builder) && !w.housing.sheltered(site.center));
    let mut step = site.world(0., 2.05, front);
    for _ in 0..50 { step = w.constrain(step - site.front(front) * 0.041, step, 0.); }
    assert!(distance(step, site.center) < 0.01);
    let mut inside = Eye::at(up(step, w.floor(step) + 1.58));
    inside.look_at(w.housing.gate_target_of(0, front));
    assert!(Actions::interact(w, inside) && w.housing.sheltered(step));
    assert!(w.home.feed.is_empty() && w.home.supplies.is_empty());
    let flax = w.survival.nearest(builder.p, Item::Fibre, Item::Count);
    gather(w, flax);
    builder.look_at(w.home.base(w) + Y * 0.48);
    assert!(Actions::interact(w, builder) && w.home.feed.len() >= 2);
    let n = w.home.feed.len() / 2;
    Home::advance(w, far, 100.);
    assert!(w.home.feed.is_empty() && w.home.supplies.len() == n);
    assert!(Home::work(w, builder) && w.survival.inv.count(Item::Cord) == n as i32 && w.home.supplies.is_empty());
    assert!(total == mass(w));
    let end = &mut *copy(w, builder);
    builder.look_at(end.home.base(end) + Y * 0.48);
    assert!(Home::pack_up(end, builder) && !end.home.marked() && mass(end) == total);
    assert!(end.housing.houses[0].plan.complete());
    println!("Scene {scene}   {} gathers, {trips} deliveries, home and spindle, {:.2} kg conserved", stops + 2, total as f64 / 1.0e6);
}
fn main() { for scene in 0..3 { play(scene); } }
