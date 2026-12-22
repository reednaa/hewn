use hewn::actions::Actions;
use hewn::archive;
use hewn::housing_parts::fits_brush;
use hewn::world::*;
use std::collections::HashSet;
use std::sync::Arc;

fn approach(w: &World, i: usize) -> Eye {
    let body = &w.forest.wood[i];
    let stem = &body.shape.limbs[0];
    let grip = body.pose.point(blend(stem.a, stem.b, 0.38));
    (0..24).find_map(|j| {
        let p = grip.xz() + radial(j as f32 * TAU / 24.).xz() * 1.06;
        if distance(w.constrain(p, p, 0.), p) > 0.015 { return None; }
        let mut eye = Eye::at(up(p, w.floor(p) + 1.58));
        eye.look_at(grip);
        (Actions::downed(w, eye).body == i as i32).then_some(eye)
    }).expect("Fallen bough has no clear approach")
}

fn world(scene: i32) -> Box<World> {
    let mut w = Box::new(World::new());
    w.scene = scene;
    w.style = BedStyle::Joined;
    w.build(None).unwrap();
    w
}
fn round_trip(w: &mut World, eye: Eye, id: u64) {
    let data = archive::capture(w, eye, 0.13).unwrap();
    let mut restored = world(w.scene);
    let (mut loaded, mut time) = (Eye::default(), 0.);
    archive::resume(&mut restored, &mut loaded, &mut time, &data).unwrap();
    assert!(restored.forest.wood.len() == w.forest.wood.len());
    let held = restored.survival.inv.find_id(id).unwrap();
    assert!(fits_brush(&held) && treeparts::valid(&held.shape));
    assert!(archive::capture(&mut restored, loaded, time).unwrap() == data);
}

fn survey(scene: i32) {
    let mut w = world(scene);
    let count = w.forest.wood.len();
    assert!((30..=34).contains(&count) && w.survival.inv.grams() == 0);
    let mut ids = HashSet::new();
    for (i, body) in w.forest.wood.iter().enumerate() {
        assert!(body.resting && body.hinge < 0 && ids.insert(body.id));
        assert!(body.grams <= w.survival.inv.capacity() && treeparts::valid(&body.shape));
        assert!(body.clearance(&*w, &body.pose, false).abs() < 0.0001);
        let mut height = f32::INFINITY;
        for v in &body.shape.v {
            let p = body.pose.point(v.pos());
            assert!(!w.clearing(p.xz()) && (p.x - w.path(p.z)).abs() > 3.25);
            if v.attrs & 255 == LEAF { height = min(height, p.y - w.ground(p.x, p.z)); }
        }
        assert!((-0.10..=0.045).contains(&height));
        approach(&w, i);
    }
    let mut gathered = 0;
    while let Some(body) = w.forest.wood.last() {
        let (id, shape) = (body.id, body.shape.clone());
        let f = treeparts::frame(&shape);
        let eye = approach(&w, w.forest.wood.len() - 1);
        assert!(w.actions.held == Item::Count && Actions::interact(&mut w, eye));
        let held = w.survival.inv.find_id(id).unwrap();
        assert!(held.grams == f.grams && fits_brush(&held));
        assert!(held.shape.tree_id == shape.tree_id && held.shape.v.len() == shape.v.len());
        for (a, b) in shape.v.iter().zip(&held.shape.v) {
            assert!(a.albedo == b.albedo && a.attrs == b.attrs);
            assert!(distance(a.pos(), f.world(b.pos())) < 0.00001);
        }
        if gathered == 0 { round_trip(&mut w, eye, id); }
        assert!(Arc::ptr_eq(&w.survival.inv.take_id(id).unwrap(), &held));
        gathered += 1;
    }
    assert!(gathered == ids.len());
    println!("Scene {scene} passed {gathered} empty-handed pickups and a full windfall save round trip.");
}

fn main() { for scene in 0..3 { survey(scene); } }
