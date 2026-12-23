//! Stones in the soil are objects. They sit partly buried, can be taken and
//! put down again, follow the ground when it is dug, and are saved.
use hewn::archive;
use hewn::field_run::*;

fn world(seed: u64) -> Box<World> {
    let mut w = Box::new(World::new());
    w.generate(seed);
    w.build(None).unwrap();
    w
}
fn height(w: &World, id: usize) -> (f32, f32) {
    let n = &w.survival.nodes[id];
    let frame = w.survival.contact(id as i32, first_face(w, id)).pose;
    // Measured from the ground under each corner, since many lie on slopes.
    let above = |v: &Vertex| { let p = frame.point(v.pos()); p.y - w.ground(p.x, p.z) };
    let v = &n.objects[0].shape.v;
    (v.iter().map(above).fold(f32::INFINITY, f32::min), v.iter().map(above).fold(f32::NEG_INFINITY, f32::max))
}
fn first_face(w: &World, id: usize) -> i32 {
    let p = w.survival.focus(id as i32);
    let mut face = -1;
    w.survival.in_reach(p - V3::splat(0.4), p + V3::splat(0.4), |n, first, _| if n == id as i32 { face = first; });
    assert!(face >= 0);
    face
}
fn set(n: &Resource) -> bool { n.objects.first().is_some_and(|a| a.shape.v[0].albedo >> 24 != 0) && !n.dropped }
/// A world saved before there were stones in the soil gets them once, in the
/// places a new world has them, however much was laid down in it.
fn earlier_saves() {
    let fresh = world(7);
    let first = fresh.survival.nodes.iter().position(set).unwrap();
    let ids = |w: &World| -> Vec<u64> { w.survival.nodes.iter().filter(|n| set(n)).map(|n| n.objects[0].id).collect() };
    let stones = ids(&fresh);
    for drops in [0, 3, stones.len() + 5] {
        let mut old = world(7);
        old.survival.nodes.truncate(first);
        for k in 0..drops {
            let mut n = fresh.survival.nodes[first + k % stones.len()].clone();
            std::sync::Arc::make_mut(&mut n.objects[0]).id = specimen_id(0xd409, k as u32);
            n.dropped = true;
            old.survival.nodes.push(n);
        }
        Survival::restore_world(&mut old);
        let eye = old.spawn;
        let mut bytes = archive::capture(&mut old, eye, 0.).unwrap();
        let before = bytes.len();
        for _ in 0..2 {
            let mut w = world(7);
            archive::resume(&mut w, &mut Eye::default(), &mut 0., &bytes).unwrap();
            assert!(ids(&w) == stones, "{drops} drops");
            let laid = &w.survival.nodes[first + stones.len()..];
            assert!(laid.len() == drops && laid.iter().enumerate().all(|(k, n)| n.dropped && n.objects[0].id == specimen_id(0xd409, k as u32)));
            bytes = archive::capture(&mut w, eye, 0.).unwrap();
            // The stones still follow from the seed and take almost no space.
            assert!(bytes.len() < before + 64 * stones.len(), "{} to {}", before, bytes.len());
        }
    }
    let Ok(path) = std::env::var("HEWN_STONELESS_SAVE") else { return };
    let old = std::fs::read(path).unwrap();
    let mut w = world(archive::world_seed(&old).unwrap());
    let stones = ids(&w);
    archive::resume(&mut w, &mut Eye::default(), &mut 0., &old).unwrap();
    assert!(ids(&w) == stones);
    println!("A real save from before has its {} stones", stones.len());
}
fn main() {
    // Room is left for everything a player may drop.
    let counts: Vec<usize> = std::thread::scope(|s| {
        let work: Vec<_> = [11, 749, 560137].map(|seed| s.spawn(move || {
            let mut w = world(seed);
            let eye = w.spawn;
            archive::capture(&mut w, eye, 0.).unwrap();
            w.survival.nodes.len()
        })).into_iter().collect();
        work.into_iter().map(|t| t.join().unwrap()).collect()
    });
    assert!(counts.iter().all(|&n| n < 9000), "{counts:?}");

    let mut w = world(7);
    let sunk: Vec<usize> = (0..w.survival.nodes.len()).filter(|&i| w.survival.nodes[i].sunk() && w.survival.nodes[i].objects[0].shape.v[0].albedo >> 24 != 0).collect();
    assert!(sunk.len() > 1000);
    for &i in sunk.iter().step_by(40) {
        let (low, high) = height(&w, i);
        assert!(low < -0.001 && high > 0.001, "stone {i} spans {low} to {high}");
    }
    // Take one, and put it down on the ground.
    let (id, eye) = sunk.iter().filter(|&&i| w.survival.nodes[i].flush()).map(|&i| (i as i32, w.survival.approach(&w, i as i32)))
        .find(|&(i, e)| w.survival.target(e, Item::Count) == i).expect("no stone in reach");
    let object = w.survival.nodes[id as usize].objects[0].clone();
    assert!(w.survival.harvest(id, eye, Item::Count));
    assert!(!w.survival.active(id) && w.survival.inv.stock().iter().any(|a| a.id == object.id));
    let p = eye.p.xz();
    assert!(w.survival.discard_id(up(p, w.ground(p.x, p.y)), object.id, V2::ZERO));
    let laid = w.survival.nodes.len() - 1;
    assert!(!w.survival.nodes[laid].sunk());
    let (low, _) = height(&w, laid);
    // It is seated on the mean slope of ground which is a little uneven.
    assert!(low.abs() < 0.02, "a stone put down lies {low} m from the ground");
    // Dig under another. It goes down with the soil.
    let other = sunk.iter().copied().find(|&i| i as i32 != id && w.bed.contains(w.survival.nodes[i].p.xz())).unwrap();
    let before = w.survival.nodes[other].p;
    let cell = w.bed.at(before.xz());
    let amount = w.bed.cells[cell as usize].units(0.05);
    let soil = w.bed.cells[cell as usize].extract(amount);
    w.bed.touch(cell);
    let heap = w.bed.at(before.xz() + v2(1., 0.));
    assert!(w.bed.deposit(heap, &soil));
    w.step(eye, 1. / 60.);
    Survival::update_world(&mut w);
    assert!(w.survival.nodes[other].p.y < before.y - 0.01, "the stone hangs over the hole");
    // All of it survives a save.
    let bytes = archive::capture(&mut w, eye, 0.).unwrap();
    let mut copy = world(7);
    archive::resume(&mut copy, &mut Eye::default(), &mut 0., &bytes).unwrap();
    assert!(!copy.survival.active(id) && copy.survival.nodes[laid].objects[0].id == object.id);
    assert!((copy.survival.nodes[other].p.y - w.survival.nodes[other].p.y).abs() < 0.0001);
    assert!(archive::capture(&mut copy, eye, 0.).unwrap() == bytes);
    // A refused save leaves the running world whole.
    let whole = w.survival.nodes.len();
    let twin = w.survival.nodes[laid].clone();
    w.survival.nodes.push(twin);
    assert!(archive::capture(&mut w, eye, 0.).is_err());
    assert_eq!(w.survival.nodes.len(), whole + 1);
    w.survival.nodes.pop();
    earlier_saves();
    println!("{} stones in the soil, one taken, laid down and saved. Finds per world: {counts:?}", sunk.len());
}
