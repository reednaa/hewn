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
    let (id, eye) = sunk.iter().filter(|&&i| w.survival.nodes[i].flush() && w.survival.nodes[i].objects[0].length > 0.1).map(|&i| (i as i32, w.survival.approach(&w, i as i32)))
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
    // Taking it left a hollow with a low rim, of the same soil.
    hewn::hollow::open_hollows(&mut w);
    let place = w.survival.nodes[id as usize].p.xz();
    let (mut down, mut up_, mut sum) = (0f32, 0f32, 0i64);
    w.bed.nearby(place, 0.4, |_, c| {
        down = down.min(c.offset());
        up_ = up_.max(c.offset());
        sum += c.volume() - c.initial;
    });
    assert!(down < 0. && up_ > 0. && up_ < -down, "the hollow is {down} m deep with a rim of {up_} m");
    assert_eq!(sum, 0, "soil went missing");
    assert!(w.bed.conserved(&Mix::default()));
    // Every other way of taking one leaves the same mark, but only once, and
    // a stone lying on the ground leaves none.
    let soil = |w: &World| -> Vec<i64> { let mut v = Vec::new(); w.bed.nearby(place, 3., |_, c| v.push(c.volume())); v };
    let before = soil(&w);
    hewn::hollow::open_hollows(&mut w);
    assert!(soil(&w) == before);
    let on_top = w.survival.contact(laid as i32, first_face(&w, laid));
    assert!(w.survival.replace(&on_top, None));
    hewn::hollow::open_hollows(&mut w);
    assert!(soil(&w) == before, "a stone on the ground left a hole");
    let buried = |i: usize| -height(&w, i).0;
    let third = sunk.iter().copied().filter(|&i| i as i32 != id && w.bed.contains(w.survival.nodes[i].p.xz())).max_by(|&a, &b| buried(a).total_cmp(&buried(b))).unwrap();
    let under = buried(third);
    let site = w.survival.nodes[third].p.xz();
    let at = w.survival.contact(third as i32, first_face(&w, third));
    assert!(w.survival.replace(&at, None));
    // A save made at once already holds the hollow, and the next ticks go the
    // same way whether or not one was made.
    let (mut saved, mut unsaved) = (world(7), world(7));
    for v in [&mut saved, &mut unsaved] {
        let at = v.survival.contact(third as i32, first_face(v, third));
        assert!(v.survival.replace(&at, None));
    }
    archive::capture(&mut saved, eye, 0.).unwrap();
    for v in [&mut saved, &mut unsaved] { for _ in 0..30 { v.step(eye, 1. / 120.); } }
    assert!(archive::capture(&mut saved, eye, 0.).unwrap() == archive::capture(&mut unsaved, eye, 0.).unwrap());
    // Picking one up by hand opens its place at once, before anybody walks on.
    let mut hand = world(7);
    let place = hand.survival.nodes[id as usize].p.xz();
    assert!(hewn::actions::Actions::harvest(&mut hand, id, eye));
    let mut low = 0f32;
    hand.bed.nearby(place, 0.2, |_, c| low = low.min(c.offset()));
    assert!(low < 0.);
    // Every grain is still there after many of them.
    let mut many = world(560137);
    let all: Vec<usize> = (0..many.survival.nodes.len()).filter(|&i| many.survival.nodes[i].sunk() && many.survival.nodes[i].objects[0].length > 0.1).take(400).collect();
    for &i in &all { let at = many.survival.contact(i as i32, first_face(&many, i)); assert!(many.survival.replace(&at, None)); }
    hewn::hollow::open_hollows(&mut many);
    assert!(all.len() > 100 && many.bed.conserved(&Mix::default()));
    let bytes = archive::capture(&mut w, eye, 0.).unwrap();
    let mut copy = world(7);
    archive::resume(&mut copy, &mut Eye::default(), &mut 0., &bytes).unwrap();
    let depth = |w: &World| { let mut d = 0f32; w.bed.nearby(site, 0.3, |_, c| d = d.min(c.offset())); d };
    assert!(depth(&w) < -0.2 * under && depth(&w) == depth(&copy), "{} and {} under a stone {under} deep", depth(&w), depth(&copy));
    assert!(w.bed.conserved(&Mix::default()));
    println!("Hollows: {:.1} cm with a rim of {:.1} cm, and {:.1} cm from a stone {:.1} cm deep", -down * 100., up_ * 100., -depth(&w) * 100., under * 100.);
    assert!(w.survival.drop(up(p, w.ground(p.x, p.y)), object.clone(), V2::ZERO) >= 0);
    let laid = w.survival.nodes.len() - 1;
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
    println!("{} stones in the soil, one taken, laid down and saved. Finds per world: {counts:?}", sunk.len());
}
