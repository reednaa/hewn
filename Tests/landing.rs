use hewn::archive;
use hewn::field_run::*;
use std::collections::HashSet;

fn impact(rock: bool, hard: bool) {
    // A single metered drop isolates compression from a preceding axe cut.
    let mut study = Box::new(World::new());
    let w = &mut *study;
    w.style = BedStyle::Joined;
    w.bed.create(&w.base, BedStyle::Joined, None);
    let mut center = v3(0.32, 0., 7.);
    center.y = w.ground(center.x, center.z);
    let mut top = center.y;
    if rock {
        w.props.block(center, X * 0.46 + Y * 0.40 + Z * 0.57, 0x6b6460, STONE);
        w.index_rocks();
        top += 0.40;
        assert!((wood_support(w, center.x, center.z) - top).abs() < 0.00001);
    }
    let mut body = Downwood { id: 0xa313, ..Default::default() };
    treeparts::record(&mut body.shape, 0x855315);
    treeparts::rod(&mut body.shape, -1, TreeRole::Trunk, -X * 0.62, X * 0.62, 0.139, 0.118, 10, 0x725031, treeparts::Species::Pine);
    body.pose.origin = up(center.xz(), top + 0.139 + if hard { 1.35 } else { 0.0001 });
    assert!(body.wake());
    if !hard { body.pose.origin.y += 0.0001 - body.motion.clearance(w, &body.pose); }
    let initial = body.grams as i64;
    let lattice = wood::lattice(&body.shape, 0);
    let occupied = lattice.state.iter().filter(|&s| s == 1).count();
    w.forest.wood.push(body);
    w.forest.rebuild(true);
    let before = w.bed.inventory();
    let (mut touched, mut maximum, mut steps) = (false, 0f32, 0);
    while steps < 1300 && (w.forest.active != 0 || w.forest.debris.active() != 0) {
        Forest::tick(w, 1. / 120.);
        w.bed.settle();
        w.bed.update_meshes();
        let landing = &w.forest.landing;
        let peak = if rock { landing.peak_stone } else { landing.peak_earth };
        touched |= peak > 0.;
        if !touched { assert!(w.forest.debris.chips.is_empty() && landing.displaced == 0); }
        maximum = maximum.max(peak);
        steps += 1;
    }
    assert!(touched && w.bed.inventory() == before && w.bed.conserved(&Mix::default()));
    let f = &w.forest;
    assert!(f.active == 0);
    let (mut mg, mut mineral_mg) = (0i64, 0i64);
    let mut atoms = HashSet::new();
    for b in &f.wood {
        mg += b.grams as i64 * 1000;
        assert!(b.resting && treeparts::valid(&b.shape));
        if rock { assert!(b.motion.clearance(w, &b.pose) > -0.0025); }
        for g in &b.shape.grids {
            for k in (0..g.state.size() as i32).filter(|&k| g.solid(k)) { assert!(lattice.solid(k) && atoms.insert(k)); }
        }
    }
    for c in &f.debris.chips {
        if c.mineral {
            assert!(rock && hard && c.origin == w.stone_damage.rocks[0].source);
            mineral_mg += c.milligrams as i64;
            continue;
        }
        assert!(c.origin == 0x855315 && c.uid == 0 && c.crushed && !c.foliage);
        for &id in &c.atoms { assert!(lattice.solid(id) && atoms.insert(id)); }
        mg += c.milligrams as i64;
    }
    assert!(initial * 1000 == mg);
    if rock && hard { assert!(mineral_mg > 0 && mineral_mg == w.stone_damage.rocks[0].milligrams as i64); }
    else { assert!(mineral_mg == 0); }
    let l = &f.landing;
    if rock && hard {
        assert!(l.stone_atoms > 0 && !f.debris.chips.is_empty());
        assert!(atoms.len() == occupied);
    } else { assert!(l.stone_atoms == 0); }
    if !rock && hard { assert!(l.displaced > 0); }
    println!("  {} on {}, {maximum:.3} J peak, {} atoms fractured, {:.5} L moved, slept in {:.3} s",
        if hard { "Drop" } else { "Lower" }, if rock { "stone" } else { "soil" }, l.stone_atoms, l.displaced as f64 / LITRE as f64, steps as f32 / 120.);
}

fn world() -> Box<World> {
    let mut w = Box::new(World::new());
    w.style = BedStyle::Joined;
    w.build(None).unwrap();
    w
}
fn replay() {
    let mut w = world();
    let mut run = FieldRun::new(&mut w);
    run.first_tools().unwrap();
    // The pine at the foot of this rock outcrop reaches both exposed
    // stone and soil during its fall. Select by position so unrelated
    // changes to the order of generated trees do not move the fixture.
    run.equip(Item::Axe).unwrap();
    let id = run.w.forest.trees.iter().rposition(|t| distance(t.base.xz(), v2(-13.39, 5.24)) < 0.12).unwrap();
    let source = run.w.forest.trees[id].shape.tree_id;
    let weight = Downwood::weigh(&run.w.forest.trees[id].shape) as i64;
    // Start slightly off centre so the tearing hinge directs the crown
    // toward the outcrop. Both rock and soil must still take an impact.
    run.weaken(id as i32, 1).unwrap();
    let eye = run.eye;
    let data = archive::capture(&mut w, eye, 0.).unwrap();
    let mut other = world();
    let (mut view, mut time) = (Eye::default(), 0.);
    archive::resume(&mut other, &mut view, &mut time, &data).unwrap();
    for _ in 0..1500 {
        if w.forest.active == 0 && w.forest.debris.active() == 0 { break; }
        Forest::tick(&mut *w, 1. / 120.);
        // A branch separated by stone impact first appears in this tick.
        // Its foliage must already be constrained before it gets drawn.
        for d in w.forest.wood.iter().filter(|d| d.shape.tree_id == source) {
            let mut visible = Mesh::default();
            d.submit(&mut visible);
            for v in visible.v.iter().filter(|v| v.attrs & 255 == LEAF) { assert!(v.y >= wood_support(&*w, v.x, v.z) - 0.001); }
        }
        Forest::tick(&mut *other, 1. / 120.);
        for w in [&mut w, &mut other] { w.bed.settle(); w.bed.update_meshes(); }
    }
    let f = &w.forest;
    assert!(f.active == 0 && f.trees[id].cut.felled);
    let mut mg = Downwood::weigh(&f.trees[id].shape) as i64 * 1000;
    let (mut branches, mut leaves) = (0, 0);
    for d in f.wood.iter().filter(|d| d.shape.tree_id == source) {
        mg += d.grams as i64 * 1000;
        branches += 1;
        assert!(treeparts::valid(&d.shape));
        assert!(d.motion.clearance(&*w, &d.pose) > -0.003);
    }
    for chip in f.debris.chips.iter().filter(|c| c.origin == source) {
        mg += chip.milligrams as i64;
        leaves += chip.foliage as i32;
    }
    let (atoms, displaced) = (f.landing.stone_atoms, f.landing.displaced);
    assert!(mg == weight * 1000 && atoms > 0 && displaced > 0);
    assert!(w.bed.conserved(&Mix::default()) && other.bed.conserved(&Mix::default()));
    assert!(archive::capture(&mut w, eye, 0.).unwrap() == archive::capture(&mut other, view, 0.).unwrap());
    println!("  Two runs from the same moving crown agree. {branches} pieces, {leaves} detached sprays, {atoms} stone-damaged atoms, {:.4} L soil moved.",
        displaced as f64 / LITRE as f64);
}
fn main() {
    impact(true, false);
    impact(true, true);
    impact(false, true);
    replay();
}
