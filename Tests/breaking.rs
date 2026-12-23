//! Wood broken by hand. Bushes, boughs, logs and loose sticks share one rule.
use hewn::breaking::Breaking;
use hewn::field_run::*;
use hewn::forest::Tree;
use hewn::woodland;
use treeparts::Species;
use wood::bending::{self, Grip};

/// A level place in a generated valley with one plant on it.
fn plot(grow: impl FnOnce(&mut Mesh, &mut RNG, V3)) -> (Box<World>, V3) {
    let mut w = Box::new(World::new());
    w.generate(7);
    w.build(None).unwrap();
    let start = w.camera(0.);
    let q = start.p + v3(start.forward().x, 0., start.forward().z) * 1.3;
    let base = v3(q.x, w.ground(q.x, q.z), q.z);
    w.forest.trees.clear();
    let mut t = Tree { base, height: 2., radius: 0.02, ..Default::default() };
    treeparts::record(&mut t.shape, 0x5ca1e);
    grow(&mut t.shape, &mut RNG::new(5), base);
    w.forest.trees.push(t);
    w.forest.wood.clear();
    w.forest.rebuild(true);
    (w, base)
}
fn mass(w: &World) -> i64 {
    w.forest.trees.iter().map(|t| treeparts::milligrams(&t.shape)).sum::<i64>() + w.forest.wood.iter().map(|b| treeparts::milligrams(&b.shape)).sum::<i64>()
}
/// Hold E for two and a half seconds. Returns the last message.
fn pull(w: &mut World, eye: Eye) -> String {
    assert!(Breaking::press(w, eye), "nothing to hold");
    for _ in 0..180 {
        w.step(eye, 1. / 60.);
        Actions::update(w, eye, 1. / 60.);
        if w.breaking.is_none() { break; }
    }
    assert!(w.breaking.is_none());
    w.actions.message.clone()
}
/// Look at the middle of a limb from standing height, a step away.
fn facing(w: &World, p: V3) -> Eye {
    for k in 0..16 {
        let from = p + radial(k as f32 * TAU / 16.) * 0.9;
        let mut eye = Eye::at(v3(from.x, w.ground(from.x, from.z) + 1.5, from.z));
        eye.look_at(p);
        if Breaking::offered(w, eye) { return eye; }
    }
    panic!("no free view of the limb");
}
fn bush() {
    let (mut w, _) = plot(|m, r, p| woodland::bush(m, Species::Hazel, r, p, 2.2, 0x6b8f3e));
    let (before, carried) = (mass(&w), w.survival.inv.count(Item::Stick));
    let mut taken = 0;
    for _ in 0..3 {
        let shape = &w.forest.trees[0].shape;
        let l = shape.limbs.iter().find(|l| l.role == TreeRole::Branch && l.parent == 0 && distance(l.a, l.b) > 0.6).unwrap();
        let p = blend(l.a, l.b, 0.75);
        let eye = facing(&w, p);
        let said = pull(&mut w, eye);
        assert_eq!(said, "Broke off a stick");
        taken += 1;
    }
    assert_eq!(w.survival.inv.count(Item::Stick), carried + taken);
    let held: i64 = w.survival.inv.stock().iter().filter(|a| a.shape.tree_id == 0x5ca1e).map(|a| a.milligrams()).sum();
    assert!(held > 0 && mass(&w) + held == before, "{} + {held} != {before}", mass(&w));
    assert!(treeparts::valid(&w.forest.trees[0].shape) && w.forest.trees[0].cut.changed);
    println!("Hazel gave {taken} sticks, {:.0} g", held as f32 * 0.001);
}
fn oak_holds() {
    let (mut w, base) = plot(|m, _, p| {
        let trunk = treeparts::rod(m, -1, TreeRole::Trunk, p - Y * 0.3, p + Y * 2.2, 0.15, 0.13, 12, 0x5a4d40, Species::Oak);
        treeparts::rod(m, trunk, TreeRole::Branch, p + Y * 1.2, p + Y * 1.4 + X * 1.2, 0.045, 0.035, 8, 0x6a5746, Species::Oak);
    });
    let before = w.forest.trees[0].shape.v.clone();
    let mut eye = Eye::at(base + v3(0.7, 1.5, -0.9));
    eye.look_at(base + v3(0.6, 1.3, 0.));
    assert!(!Breaking::press(&mut w, eye), "a thick oak bough is offered to the hands");
    assert!(w.forest.trees[0].shape.v == before && !w.forest.trees[0].cut.changed);
}
/// A log or a stick on the ground has no fork to bend about. Both hands hold it.
fn loose_wood() {
    let (mut w, base) = plot(|m, r, p| woodland::bush(m, Species::Juniper, r, p + X * 5., 1.2, 0x4d6b55));
    let mut body = Downwood { id: 0x71c4, ..Default::default() };
    treeparts::record(&mut body.shape, 0x71c4);
    treeparts::rod(&mut body.shape, -1, TreeRole::Trunk, -X * 0.7, X * 0.7, 0.011, 0.010, 8, 0x8a6446, Species::Birch);
    body.pose.origin = base + Y * 0.03;
    body.grams = Downwood::weigh(&body.shape);
    body.resting = true;
    w.forest.wood.clear();
    w.forest.wood.push(body);
    w.forest.rebuild(true);
    let before = mass(&w);
    let eye = facing(&w, base + Y * 0.03);
    assert_eq!(pull(&mut w, eye), "Snapped in two");
    assert_eq!(w.forest.wood.len(), 2);
    assert_eq!(mass(&w), before);
}
/// A birch pole lying in front of the player, as a handled object.
fn pole(w: &mut World, base: V3, r: f32) -> ArtifactRef {
    let mut m = Mesh::default();
    treeparts::record(&mut m, 0x9b1d);
    treeparts::rod(&mut m, -1, TreeRole::Trunk, -Y * 0.55, Y * 0.55, r, r * 0.95, 8, 0x8a6446, Species::Birch);
    let a = treeparts::to_artifact(&m, 0x9b1d).unwrap();
    assert!(w.survival.inv.put(a.clone()) && w.survival.discard_id(base, a.id, v2(1., 0.)));
    w.step(Eye::at(base + Y * 1.5), 1. / 60.);
    a
}
fn view(w: &World) -> Eye {
    let k = w.survival.nodes.iter().position(|n| n.objects.iter().any(|a| a.id == 0x9b1d)).unwrap() as i32;
    facing(w, w.survival.focus(k))
}
/// A stick from the pack, dropped and broken by a guest. A second pair of hands
/// finds nothing once it is gone.
fn dropped_stick() {
    let (mut w, base) = plot(|m, r, p| woodland::bush(m, Species::Juniper, r, p + X * 5., 1.2, 0x4d6b55));
    let a = pole(&mut w, base, 0.010);
    let eye = view(&w);
    assert!(Breaking::press(&mut w, eye));
    let k = w.survival.nodes.iter().position(|n| n.objects.iter().any(|b| b.id == a.id)).unwrap();
    let objects = std::mem::take(&mut w.survival.nodes[k].objects);
    for _ in 0..90 { Actions::update(&mut w, eye, 1. / 60.); }
    assert!(w.breaking.is_none() && w.forest.wood.is_empty(), "a stick that was taken away was broken");
    w.survival.nodes[k].objects = objects;

    w.body.start(eye, false);
    w.party.start = Some(eye);
    w.party.hosting = true;
    let guest = w.join_player(eye, 77, "Guest", false).unwrap();
    w.as_player(guest, |w, e| { *e = eye; assert!(Breaking::press(w, eye)); });
    for _ in 0..180 { w.as_player(guest, |w, _| Actions::update(w, eye, 1. / 60.)); }
    assert!(w.breaking.is_none());
    w.as_player(guest, |w, _| assert_eq!(w.actions.message, "Snapped in two"));
    assert_eq!(w.forest.wood.len(), 2);
    assert_eq!(w.forest.wood.iter().map(|b| treeparts::milligrams(&b.shape)).sum::<i64>(), a.milligrams());
    assert!(w.survival.nodes[k].objects.is_empty());
}
/// A pull without enough stored energy leaves a crack. The object keeps its
/// name, and the crack makes the next pull easier.
fn crack() {
    let (mut w, base) = plot(|m, r, p| woodland::bush(m, Species::Juniper, r, p + X * 5., 1.2, 0x4d6b55));
    let mut m = Mesh::default();
    treeparts::record(&mut m, 0x9b1d);
    treeparts::rod(&mut m, -1, TreeRole::Trunk, -Y * 0.55, Y * 0.55, 0.02, 0.02, 8, 0x8a6446, Species::Birch);
    let record = treeparts::to_artifact(&m, 0x9b1d).unwrap();
    w.forest.wood.push(Downwood { shape: record.shape.clone(), pose: hewn::shaping::shaping::Frame { origin: base + Y, ..Default::default() }, grams: record.grams, id: record.id, record: Some(record.clone()), resting: true, ..Default::default() });
    let strain = |m: &Mesh, moment| bending::strain(&mut m.clone(), &Grip { limb: 0, hold: 0.4, push: 0.72, moment: X * moment, energy: 0. }).unwrap().demand;
    let sound = strain(&record.shape, 20.);
    let moment = 20. * (1.15 / sound).sqrt();
    let cracked = (1..40).any(|k| match w.forest.snap(None, Some(0), &Grip { limb: 0, hold: 0.4, push: 0.72, moment: X * moment, energy: 0.01 * k as f32 }) {
        Snap::Held => false,
        Snap::Cracked => true,
        Snap::Broken(_) => panic!("broke without the energy to part"),
    });
    assert!(cracked);
    let b = &w.forest.wood[0];
    let kept = b.record.as_ref().unwrap();
    assert!(kept.id == record.id && kept.seed == record.seed && kept.grams == record.grams && !kept.shape.grids.is_empty());
    assert!(strain(&b.shape, 20.) > sound * 1.02, "a crack did not weaken the pole");
}
/// A slat that was split and scraped at the bench has no limbs left. It breaks
/// by its own section, and a post of the same wood does not.
fn dressed_stick() {
    for (half, parts) in [(0.008, true), (0.024, false)] {
        let (mut w, base) = plot(|m, r, p| woodland::bush(m, Species::Juniper, r, p + X * 5., 1.2, 0x4d6b55));
        let mut m = Mesh::default();
        treeparts::record(&mut m, 0x9b1d);
        treeparts::rod(&mut m, -1, TreeRole::Trunk, -Y * 0.4, Y * 0.4, half, half, 8, 0x8a6446, Species::Birch);
        let mut a = (*treeparts::to_artifact(&m, 0x9b1d).unwrap()).clone();
        a.shape.tree_id = 0;
        a.shape.limbs.clear();
        let a = std::sync::Arc::new(a);
        assert!(w.survival.inv.put(a.clone()) && w.survival.discard_id(base, a.id, v2(1., 0.)));
        w.step(Eye::at(base + Y * 1.5), 1. / 60.);
        let k = w.survival.nodes.iter().position(|n| n.objects.iter().any(|b| b.id == a.id)).unwrap() as i32;
        let p = w.survival.focus(k);
        if !parts {
            for j in 0..16 {
                let from = p + radial(j as f32 * TAU / 16.) * 0.9;
                let mut eye = Eye::at(v3(from.x, w.ground(from.x, from.z) + 1.5, from.z));
                eye.look_at(p);
                assert!(!Breaking::offered(&w, eye), "a post was offered to bare hands");
            }
            continue;
        }
        let eye = facing(&w, p);
        assert_eq!(pull(&mut w, eye), "Snapped in two");
        assert!(w.survival.nodes[k as usize].objects.is_empty());
        for _ in 0..240 { w.step(eye, 1. / 60.); }
        let made = |b: &ArtifactRef| b.id != a.id && b.ancestors.contains(&a.id);
        let halves: Vec<i64> = w.survival.nodes.iter().flat_map(|n| &n.objects).filter(|b| made(b)).map(|b| b.milligrams()).collect();
        assert!(halves.len() == 2 && halves.iter().sum::<i64>() == a.milligrams(), "{halves:?} of {}", a.milligrams());
    }
}
/// Species and rot still count once a branch has become a bow limb.
fn worked_wood() {
    let piece = |species, decay| {
        let mut m = Mesh { decay, ..Default::default() };
        treeparts::record(&mut m, 0x31);
        treeparts::rod(&mut m, -1, TreeRole::Branch, V3::ZERO, Y * 0.7, 0.016, 0.015, 8, 0x8a6446, species);
        hewn::assembly::workshop::branch_strength(&treeparts::to_artifact(&m, 0x31).unwrap())
    };
    let [pine, oak, willow, rotten] = [(Species::Pine, 0), (Species::Oak, 0), (Species::Willow, 0), (Species::Oak, 200)].map(|(s, d)| piece(s, d));
    assert!(willow < pine && pine < oak && rotten < oak * 0.5, "{willow} {pine} {oak} {rotten}");
}
/// The thickest rod that a full pull parts, by species and rot.
fn limits() {
    let limit = |species, decay| {
        let part = |r: f32| (0..8).filter(|&k| {
            let mut m = Mesh { tree_id: 900 + k, decay, ..Default::default() };
            treeparts::rod(&mut m, -1, TreeRole::Trunk, V3::ZERO, Y, r, r, 8, 0x8a6446, species);
            let m0 = 115. * 0.32;
            bending::strain(&mut m, &Grip { limb: 0, hold: 0.3, push: 0.62, moment: X * m0, energy: m0 * 0.35 }).unwrap().demand > 1.
        }).count() >= 4;
        (4..60).map(|k| k as f32 * 0.0005).take_while(|&r| part(r)).last().unwrap() * 2000.
    };
    let table = [Species::Pine, Species::Birch, Species::Oak, Species::Willow].map(|s| limit(s, 0));
    let rotten = limit(Species::Oak, 200);
    println!("Breaks by hand: pine {:.0} mm, birch {:.0}, oak {:.0}, willow {:.0}, rotten oak {rotten:.0}", table[0], table[1], table[2], table[3]);
    assert!(table.iter().all(|d| (16.0..40.0).contains(d)));
    assert!(table[2] < table[1] && table[1] < table[0] && table[0] <= table[3] && rotten > table[2] * 1.3);
}
fn main() {
    limits();
    bush();
    oak_holds();
    loose_wood();
    dropped_stick();
    dressed_stick();
    crack();
    worked_wood();
}
