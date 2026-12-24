//! What lies on the ground stays there until something gives it more than its
//! weight and the earth around it hold back.
use hewn::archive;
use hewn::shaping::shaping::Frame;
use hewn::field_run::*;

fn world() -> Box<World> {
    let mut w = Box::new(World::new());
    w.style = BedStyle::Joined;
    w.build(None).unwrap();
    w
}
const SITE: V2 = V2 { x: 0.32, y: 7. };
/// Fill the slope up to a level terrace.
fn terrace(w: &mut World) {
    let mut ids = vec![];
    w.bed.nearby(SITE, 3.4, |id, c| if distance(c.site, SITE) < 3.4 && !c.fixed { ids.push((id, c.elevation())); });
    let top = ids.iter().map(|x| x.1).fold(f32::MIN, f32::max);
    for (id, y) in ids {
        let mut load = Mix::default();
        load.amount[LOAM as usize] = w.bed.cells[id as usize].units(top - y);
        assert!(w.bed.deposit(id, &load));
    }
    w.bed.update_meshes();
    for _ in 0..600 { w.bed.settle(); w.bed.update_meshes(); }
}
fn log(w: &mut World, id: u64, at: V2, up_by: f32, length: f32, radius: f32) -> usize {
    let mut b = Downwood { id, ..Default::default() };
    treeparts::record(&mut b.shape, id);
    treeparts::rod(&mut b.shape, -1, TreeRole::Trunk, -X * length * 0.5, X * length * 0.5, radius, radius * 0.95, 10, 0x725031, treeparts::Species::Pine);
    b.pose.origin = up(at, w.ground(at.x, at.y) + radius + up_by);
    assert!(b.wake());
    w.forest.wood.push(b);
    w.forest.rebuild(true);
    w.forest.wood.len() - 1
}
fn settle(w: &mut World) {
    for _ in 0..6000 {
        if w.forest.active == 0 { return; }
        tick(w);
    }
    for b in w.forest.wood.iter().filter(|b| !b.resting) { println!("  {:x} at {:?} moving {:?} turning {:?}", b.id, b.pose.origin, b.motion.velocity, b.motion.omega); }
    panic!("it never came to rest");
}
fn tick(w: &mut World) {
    Forest::tick(w, 1. / 120.);
    w.bed.settle();
    w.bed.update_meshes();
}
fn pose(w: &World, i: usize) -> [u32; 12] {
    let p = &w.forest.wood[i].pose;
    [p.origin, p.x, p.y, p.z].map(|v| [v.x.to_bits(), v.y.to_bits(), v.z.to_bits()]).concat().try_into().unwrap()
}
/// A chop into the upper side of a log, `along` metres from its middle.
fn chop(w: &World, i: usize, along: f32, energy: f32, momentum: f32) -> WoodImpact {
    let b = &w.forest.wood[i];
    let axis = b.pose.x;
    let side = unit(cross(axis, Y));
    let normal = unit(Y + side * 0.6);
    let r = b.shape.limbs[0].r0;
    WoodImpact { body: i as i32, face: 0, point: b.pose.point(X * along) + normal * r * 0.97, motion: -normal * (2. * energy / momentum), edge: unit(cross(normal, axis)),
        blade: -normal, span: 0.07, thickness: 0.006, energy, momentum, normal, ..Default::default() }
}
fn heavy_log_stays() {
    let mut w = world();
    let i = log(&mut w, 0xa313, SITE, 0.4, 5., 0.25);
    settle(&mut w);
    let (seat, kg, soil) = (pose(&w, i), w.forest.wood[i].grams / 1000, w.forest.wood[i].motion.soil);
    let hack = |w: &mut World, blows: std::ops::Range<i32>| for k in blows {
        let hit = chop(w, i, -1.8 + 0.18 * k as f32, 60., 11.);
        assert!(w.forest.impact(&hit) && w.forest.last.grams > 0, "blow {k} cut nothing");
        for _ in 0..30 { tick(w); assert!(w.forest.wood[i].resting && pose(w, i) == seat, "blow {k} moved a log of {kg} kg"); }
    };
    hack(&mut w, 0..10);
    let eye = w.camera(0.);
    let data = archive::capture(&mut w, eye, 0.).unwrap();
    let mut copy = world();
    let (mut e, mut t) = (Eye::default(), 0.);
    archive::resume(&mut copy, &mut e, &mut t, &data).unwrap();
    for x in [&mut *w, &mut *copy] { hack(x, 10..20); }
    assert!(archive::capture(&mut w, eye, 0.).unwrap() == archive::capture(&mut copy, eye, 0.).unwrap());
    println!("  {kg} kg, held by {soil:.0} N of soil, did not move under twenty blows");

    // A crowd of blows in one tick counts as one. Spread out, each is forgotten.
    let push = |w: &mut World| { let p = w.forest.wood[i].pose.origin; w.forest.wood[i].struck(p, Z * 60., 1.0e6, 1000.) };
    for _ in 0..40 { assert!(!push(&mut w)); tick(&mut w); }
    assert!(pose(&w, i) == seat);
    let n = (0..100).position(|_| push(&mut w)).expect("no blast could move it");
    w.forest.rebuild(false);
    settle(&mut w);
    assert!(n > 0 && pose(&w, i) != seat);
    println!("  {} pushes of 60 kg m/s in one tick moved it", n + 1);
}
fn light_stick_moves() {
    let mut w = world();
    let i = log(&mut w, 0xa314, SITE, 0.1, 1.2, 0.03);
    settle(&mut w);
    let from = w.forest.wood[i].pose.origin;
    let hit = chop(&w, i, 0.3, 60., 11.);
    w.forest.impact(&hit);
    settle(&mut w);
    let moved = distance(from, w.forest.wood[i].pose.origin);
    println!("  a stick of {} g went {:.2} m", w.forest.wood[i].grams, moved);
    assert!(moved > 0.05);
}
fn losing_support_drops_it() {
    let mut w = world();
    terrace(&mut w);
    for (k, z) in [-0.7, 0.7].into_iter().enumerate() {
        log(&mut w, 0xa315 + k as u64, SITE + v2(0., z), 0.01, 1.2, 0.15);
    }
    settle(&mut w);
    let over = log(&mut w, 0xa317, SITE, 0.32, 2.4, 0.12);
    w.forest.wood[over].pose = Frame { origin: w.forest.wood[over].pose.origin, x: Z, y: Y, z: -X };
    w.forest.rebuild(true);
    settle(&mut w);
    let seat = pose(&w, over);
    let high = w.forest.wood[over].pose.origin.y;
    let hit = chop(&w, over, 0.1, 60., 11.);
    assert!(w.forest.impact(&hit));
    settle(&mut w);
    assert!(pose(&w, over) == seat);
    w.forest.wood.drain(over - 2..over);
    w.forest.rebuild(true);
    tick(&mut w);
    settle(&mut w);
    let low = w.forest.wood[over - 2].pose.origin.y;
    println!("  taken off its supports, a log fell {:.2} m", high - low);
    assert!(low < high - 0.1);
}
/// Bank earth up along both sides of a log.
fn soil_holds() {
    let mut w = world();
    terrace(&mut w);
    let i = log(&mut w, 0xa318, SITE, 0., 2., 0.12);
    settle(&mut w);
    let (seat, open) = (pose(&w, i), w.forest.wood[i].motion.soil);
    let place = w.forest.wood[i].pose.origin;
    let mut ids = vec![];
    w.bed.nearby(SITE, 1.4, |id, c| if (c.site.x - place.x).abs() < 1.1 && (0.21..0.4).contains(&(c.site.y - place.z).abs()) { ids.push(id); });
    for id in ids {
        let mut load = Mix::default();
        load.amount[LOAM as usize] = w.bed.cells[id as usize].units(0.14);
        assert!(w.bed.deposit(id, &load));
    }
    w.bed.update_meshes();
    tick(&mut w);
    let banked = w.forest.wood[i].motion.soil;
    println!("  soil holds it with {open:.0} N on open ground and {banked:.0} N banked up");
    assert!(banked > open + 300. && pose(&w, i) == seat);
}
/// Drop logs on a heavy one: a light one meets it as fixed, a heavy one moves it.
fn timber_on_timber() {
    for (radius, drop, moves) in [(0.03, 0.5, false), (0.24, 1.6, true)] {
        let mut w = world();
    terrace(&mut w);
        let base = log(&mut w, 0xa317, SITE, 0.05, 2.5, 0.16);
        settle(&mut w);
        let seat = pose(&w, base);
        for k in 0..if moves { 1 } else { 6 } {
            let i = log(&mut w, 0xa320 + k, SITE + v2(-0.9 + 0.35 * k as f32, 0.06), 0.33 + drop, 1.2, radius);
            w.forest.wood[i].pose = Frame { origin: w.forest.wood[i].pose.origin, x: Z, y: Y, z: -X };
        }
        w.forest.rebuild(true);
        settle(&mut w);
        println!("  logs {:.0} mm thick {} the one below", radius * 2000., if pose(&w, base) == seat { "left" } else { "moved" });
        assert!((pose(&w, base) != seat) == moves);
    }
}
/// Loose articles are rigid bodies too: they push timber, and end on the ground.
fn stones_on_timber() {
    let grown = |i: u32| forage::grow(Item::Stone, specimen_id(0x77, i), 0, false, false);
    for (radius, moves) in [(0.03, true), (0.16, false)] {
        let mut w = world();
        terrace(&mut w);
        let i = log(&mut w, 0xa319, SITE, 0.02, 1.5, radius);
        settle(&mut w);
        let seat = pose(&w, i);
        let stone = (0..60).map(|k| grown(k)).max_by_key(|a| a.milligrams()).unwrap();
        let (id, kg) = (stone.id, stone.milligrams() as f32 * 1.0e-6);
        let at = w.forest.wood[i].pose.origin;
        w.housing.release.toss(stone, Frame { origin: at + Y * (radius + 0.6) + Z * 0.02, ..Default::default() }, V3::ZERO, V3::ZERO, Mesh::default());
        let mut release = std::mem::take(&mut w.housing.release);
        let mut n = 0;
        while !release.falling.is_empty() && n < 2400 { release.advance(&mut w, 1. / 120.); tick(&mut w); n += 1; }
        w.housing.release = release;
        settle(&mut w);
        let node = w.survival.nodes.iter().find(|n| n.objects.iter().any(|a| a.id == id)).expect("the stone is gone");
        println!("  a stone of {kg:.1} kg {} a log {:.0} mm thick, and lay {:.2} m from it after {:.1} s", if pose(&w, i) == seat { "left" } else { "moved" }, radius * 2000., distance(node.p.xz(), at.xz()), n as f32 / 120.);
        assert!((pose(&w, i) != seat) == moves && (moves || (node.p.z - at.z).abs() > radius * 0.8 || (node.p.x - at.x).abs() > 0.75));
    }
}
fn main() {
    stones_on_timber();
    heavy_log_stays();
    light_stick_moves();
    losing_support_drops_it();
    soil_holds();
    timber_on_timber();
}
