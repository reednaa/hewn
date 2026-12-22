use hewn::archive;
use hewn::field_run::*;
use hewn::industry::remainder;
#[path = "../Trials/Landscape/expedition.rs"]
mod expedition;

fn valley() -> Box<World> {
    let mut w = Box::new(World::new());
    w.generate(7);
    w.build(None).unwrap();
    w
}
fn main() {
    // Travel is exercised by Expedition. Stage the cut separately next
    // to a distant page edge so this test isolates contact and replay.
    let mut w = valley();
    assert!(expedition::Expedition::new(&mut w).axe());
    let mut route = FieldRun::new(&mut w);
    route.equip(Item::Axe).unwrap();
    let candidates: Vec<i32> = (0..).zip(&route.w.forest.trees).filter(|(_, t)| {
        let p = t.base;
        length(p.xz()) >= 38. && t.shape.limbs[0].r0 <= 0.145 && p.y <= 24. && min(remainder(p.x, 10.).abs(), remainder(p.z, 10.).abs()) <= 0.8
    }).map(|(i, _)| i).collect();
    let id = candidates.into_iter().find(|&i| route.aim_blow(i, 0)).unwrap();
    let t = &route.w.forest.trees[id as usize];
    eprintln!("Tree {id} at {:.2} {:.2}, radius {:.3}", t.base.x, t.base.z, t.shape.limbs[0].r0);
    route.weaken(id, 0).unwrap();
    assert!(route.w.forest.trees[id as usize].falling());
    let bytes = archive::capture(route.w, route.eye, 33.).unwrap();
    let mut copy = valley();
    let (mut e, mut time) = (route.eye, 0.);
    archive::resume(&mut copy, &mut e, &mut time, &bytes).unwrap();
    assert!(archive::capture(&mut copy, e, time).unwrap() == bytes);
    let uuid = route.w.forest.trees[id as usize].cut.moving;
    let center = |w: &World| w.forest.wood.iter().find(|b| b.id == uuid).expect("Missing released timber").pose.origin;
    for _ in 0..40 {
        route.w.step(route.eye, 1. / 60.);
        copy.step(e, 1. / 60.);
        assert!(distance(center(route.w), center(&copy)) < 0.0002);
    }
    assert!(route.w.water.conserved() && copy.water.conserved());
    println!("A natural axe, distant tree, saved hinge, resumed motion and water passed.");
}
