use hewn::archive;
use hewn::leaf_shear::botany::{self, LeafShear};
use hewn::practice::*;
use hewn::world::shaping;

fn area(m: &Mesh) -> f64 {
    m.v.chunks_exact(3).map(|t| 0.5 * length(cross(t[1].pos() - t[0].pos(), t[2].pos() - t[0].pos())) as f64).sum()
}
fn sweep(p: V3, dir: V3, speed: f32, sharp: bool, radius: f32) -> PlantSweep {
    let mut s = PlantSweep { radius, sharp, energy: sq(speed) * 0.18, ..Default::default() };
    s.add(p - dir * 0.035, p + dir * 0.035, dir * speed);
    s
}

fn incision() {
    let mut f = Forest::default();
    f.trees.push(Tree { height: 1., radius: 0.06, ..Default::default() });
    let m = &mut f.trees[0].shape;
    treeparts::record(m, 987654321);
    treeparts::rod(m, -1, TreeRole::Trunk, V3::ZERO, Y, 0.07, 0.04, 6, 0x875432, treeparts::Species::Pine);
    // The blade below sits before another physical face in the same
    // mesh. A clipping must preserve the identity of that later face.
    botany::leaf(m, 0, Y, Y + Z * 0.035, Y + Z * 0.29, X * 0.06, 0.012, 0x629b43, 82, treeparts::Species::Maple);
    treeparts::rod(m, 0, TreeRole::Branch, Y * 0.83, Y * 0.91 + X * 0.48, 0.032, 0.015, 5, 0x774031, treeparts::Species::Pine);
    f.rebuild(false);
    let m = &f.trees[0].shape;
    assert!(treeparts::valid(m));
    let original = m.limbs[1].clone();
    let total = treeparts::milligrams(m);
    let base = area(m);
    let mut hard = WoodImpact { face: m.limbs[2].first as i32, energy: 1., tree: 0, ..Default::default() };
    let mut count = LeafShear::sites(&original);
    let mut strike = |f: &mut Forest, z: f32| {
        let tree = &f.trees[0];
        let mut active = FoliageContact::default();
        active.open(&tree.shape, &Default::default(), &Default::default(), 0.);
        let leaf = if tree.stir != 0. { &tree.leaves } else { &active }.portion(&tree.shape, 1);
        // Aim within the folded plate, off the shared edge.
        let mut stroke = sweep(Y + Z * z + X * 0.008, Y, 10., true, 0.);
        f.brush(&mut stroke, 0., Some(&mut hard));
        let tree = &f.trees[0];
        let m = &tree.shape;
        assert!(stroke.torn == 1 && tree.stir > 0.);
        assert!(m.limbs.len() == 3 && treeparts::valid(m));
        assert!(hard.face == m.limbs[2].first as i32);
        assert!(m.limbs[1].uid == original.uid);
        let chip = f.debris.chips.last().unwrap();
        assert!(chip.foliage && chip.origin == m.tree_id && chip.uid == original.uid);
        assert!(chip.milligrams > 0 && (chip.milligrams as i64) < original.milligrams() as i64);
        assert!(*chip.atoms.last().unwrap() == count - 1);
        assert!(chip.atoms[0] == LeafShear::end(&m.limbs[1]));
        count = chip.atoms[0];
        let after = tree.leaves.portion(m, 1);
        assert!(area(&after) > 0. && area(&chip.shape) > 0.);
        assert!((area(&after) + area(&chip.shape) - area(&leaf)).abs() < area(&leaf) * 0.0001);
    };
    strike(&mut f, 0.213);
    let mut missed = sweep(Y + Z * 0.246, Y, 10., true, 0.);
    f.brush(&mut missed, 0., None);
    assert!(missed.torn == 0 && missed.bent == 0);
    strike(&mut f, 0.116);
    let m = &f.trees[0].shape;
    let mg = treeparts::milligrams(m) as i64 + f.debris.chips.iter().map(|c| c.milligrams as i64).sum::<i64>();
    assert!(mg == total as i64 && area(m) < base);
    let artifact = treeparts::to_artifact(m, 99881).unwrap();
    assert!(artifact.milligrams() as i64 == treeparts::milligrams(m) as i64);
    let mut touch = sweep(Y + Z * 0.08, Y, 0.49, false, 0.041);
    f.brush(&mut touch, 0., None);
    assert!(touch.bent == 1 && touch.torn == 0);
    assert!(f.trees[0].leaves.points.iter().any(|p| length(p.shift) > 0.003));
    println!("  Two incisions left {count} of {} tissue cells attached. Total {mg} mg, including both original tips.", LeafShear::sites(&original));
}

fn loose_grass(bed: &Bed) {
    let mut m = Meadow::default();
    assert!(m.plant(bed, v2(0., 8.), v2(0.068, 0.049), v2(0.016, 0.), 0.41, 0x83bc26));
    let mass = m.total();
    let s = m.stems[0];
    let live = m.ribbon(bed, 0);
    let start = s.interface_at(0.16);
    m.sever(0, start, live.at(start), live.at(1.), X);
    let cut = m.airborne.remove(0);
    m.airborne.clear();
    m.settled.push(cut);
    let mut flat = Cutting { axis: X, transverse: Z, velocity: Y * -3., ..cut };
    let mut slim = Cutting { transverse: Y, ..flat };
    m.drift(&mut flat, V3::ZERO, 1. / 120.);
    m.drift(&mut slim, V3::ZERO, 1. / 120.);
    assert!(flat.velocity.y > slim.velocity.y && flat.velocity.y < 0. && slim.velocity.y > -3.);
    m.drift(&mut flat, Z, 1. / 120.);
    assert!(flat.velocity.z > 0. && flat.velocity.z < 1.);
    // Give the initial cutting a different orientation from its root.
    let axis = unit(v3(0.63, 0.16, 0.87));
    m.settled[0] = Cutting { velocity: V3::ZERO, axis, transverse: grass_across(axis, Y), ..cut };
    let before = ClippedRibbon::new(&s, &m.settled[0]);
    let strike = |m: &mut Meadow, r: &ClippedRibbon, k: usize, speed: f32| {
        let (a, b, c) = (r.p[k] - r.edge[k], r.p[k] + r.edge[k], r.p[k + 1] - r.edge[k + 1]);
        let mut cut = sweep((a + b + c) / 3., face(a, b, c), speed, true, 0.);
        m.kick(&mut cut);
        assert!(cut.torn == 1 && cut.spent > 0. && cut.spent <= cut.energy);
        assert!(m.total() == mass && m.conserved() && m.retained[0] == start);
    };
    strike(&mut m, &before, 1, 9.);
    assert!(m.airborne.len() == 2 && m.settled.is_empty());
    let (base, top) = (ClippedRibbon::new(&s, &m.airborne[0]), ClippedRibbon::new(&s, &m.airborne[1]));
    assert!(m.airborne[0].hi == m.airborne[1].lo);
    assert!(distance(base.p[0], before.p[0]) < 0.00001);
    assert!(distance(top.p[top.count - 1], before.p[before.count - 1]) < 0.00001);
    assert!(distance(top.p[0], base.p[base.count - 1]) < 0.00001);
    assert!(distance(top.edge[0], base.edge[base.count - 1]) < 0.00001);
    m.airborne[1].age = 0.01;
    strike(&mut m, &top, top.count - 2, 14.);
    assert!(m.airborne.len() == 3 && m.cuts == 3);
    println!("  One loose strip cut at rest and again in flight, {mass} micrograms accounted for.");
}

fn wood_mass(f: &Forest) -> i64 {
    f.trees.iter().map(|t| treeparts::milligrams(&t.shape) as i64).sum::<i64>()
        + f.wood.iter().map(|t| treeparts::milligrams(&t.shape) as i64).sum::<i64>()
        + f.debris.chips.iter().map(|c| c.milligrams as i64).sum::<i64>()
}
fn interaction() {
    let mut w = Box::new(World::default());
    assert!(w.style == BedStyle::Voronoi);
    w.build(None).unwrap();
    loose_grass(&w.bed);
    let mut border = 0;
    for stem in &w.meadow.stems {
        if stem.base.x.abs() > 12. { border += 1; }
        assert!(w.bed.at(stem.base.xyz().xz()) == stem.cell);
    }
    assert!(border > 10000 && w.meadow.flowers.heads.len() > 500);
    let grams = w.meadow.total();
    let id = w.meadow.flowers.heads[0].stem;
    let h = *w.meadow.flowers.find(id).unwrap();
    let shape = Blossoms::frame(&w.meadow.ribbon(&w.bed, id));
    let [a, b, c] = [0, 1, 2].map(|k| shape.point(w.meadow.flowers.points[h.first + k].p));
    let mut stroke = sweep((a + b + c) / 3., face(a, b, c), 9., true, 0.);
    w.meadow.brush(&w.bed, &mut stroke, true);
    let m = &w.meadow;
    assert!(m.retained[id as usize] < 1. && m.conserved() && m.total() == grams);
    let clip = m.airborne.iter().find(|c| c.source == id).unwrap();
    assert!(clip.hi == 1. && m.weight(clip) >= h.micrograms);
    let mut projection = Mesh::default();
    clipping_strip(&mut projection, m, clip);
    assert!(projection.v.len() >= h.end - h.first && distance(projection.v[0].pos(), a) < 0.0001);
    let p = v2(-5.392250, 11.228230);
    let floor = w.floor(p);
    let mut run = FieldRun::new(&mut w);
    run.first_tools().unwrap();
    run.equip(Item::Axe).unwrap();
    run.eye = Eye::new(up(p, floor + 1.58), -0.097360, 0.393724);
    let before = wood_mass(&run.w.forest);
    run.chop().unwrap();
    let at = run.eye;
    let f = &w.forest;
    assert!(!f.debris.chips.is_empty() && wood_mass(f) == before);
    assert!(f.trees.iter().any(|t| t.stir > 0.));
    assert!(f.trees.iter().all(|t| treeparts::valid(&t.shape)));
    let data = archive::capture(&mut w, at, 1.).unwrap();
    let mut fresh = Box::new(World::default());
    fresh.build(None).unwrap();
    let (mut eye, mut time) = (Eye::default(), 0.);
    archive::resume(&mut fresh, &mut eye, &mut time, &data).unwrap();
    assert!(archive::capture(&mut fresh, eye, time).unwrap() == data);
    for _ in 0..120 {
        w.step(eye, 1. / 60.);
        fresh.step(eye, 1. / 60.);
    }
    assert!(archive::capture(&mut fresh, eye, time).unwrap() == archive::capture(&mut w, eye, time).unwrap());
    assert!(wood_mass(&w.forest) == before && w.meadow.total() == grams && w.meadow.conserved());
    assert!(w.forest.trees.iter().all(|t| t.stir == 0. && t.leaves.points.is_empty()));
    println!("  {} stems, {} flowers, {border} margin blades. Crown and clippings replayed identically.",
        w.meadow.stems.len(), w.meadow.flowers.heads.len());
}

fn litter() {
    let mut w = Box::new(World::default());
    w.scene = 1;
    w.build(None).unwrap();
    let mut d = std::mem::take(&mut w.forest.debris);
    assert!(d.natural > 2000 && d.natural == d.chips.len());
    let k = d.natural / 2;
    let leaf = &d.chips[k];
    assert!(leaf.settled && leaf.foliage);
    let (before, uid) = (leaf.pose, leaf.uid);
    let mut foot = sweep(before.point(shaping::bounds(&leaf.shape).mid()), X, 2.8, false, 0.065);
    d.brush(&mut foot);
    assert!(!d.chips[k].settled && d.active() > 0 && foot.spent > 0.);
    for _ in 0..600 {
        if d.active() == 0 { break; }
        d.tick(&*w, 1. / 120.);
    }
    let leaf = &d.chips[k];
    let travel = distance(leaf.pose.origin, before.origin);
    assert!(leaf.uid == uid && leaf.settled && travel > 0.005);
    println!("  {} distinct autumn leaves. Kicked leaf {uid} travelled {travel:.2} m.", d.natural);
}
fn main() {
    incision();
    interaction();
    litter();
}
