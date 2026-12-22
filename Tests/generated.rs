use hewn::archive;
use hewn::housing_stock::with_bag;
use hewn::walker::*;
use std::sync::Arc;

type S = WorldSpec;
type F = WaterSystem;

fn joins() {
    let mut world = WorldGenerator::new(17);
    world.generate();
    let mut b = Bed::default();
    b.open(Arc::new(world));
    for x in [-1600, -161, -1, 0, 159, 1918] {
        for z in [-1602, -161, -1, 0, 159, 1918] {
            let site = S::key(x, z);
            let p = S::centre(site);
            let h = b.ground(p);
            let k = b.at(p);
            assert!(b.cells[k as usize].source == site as u32 && (b.sample(k, p) - h).abs() < 1.0e-5);
            b.connect(k);
            let rims = b.rims.of(&b.cells[k as usize]);
            for i in 0..6 {
                let (a, d) = (&rims[i], &rims[(i + 1) % 6]);
                let other = Bed::adjacent(site, i as i32);
                assert!(b.cells[d.other as usize].source == other as u32);
                let q = (a.p + d.p) * 0.5;
                assert!(S::site_at(blend(q, p, 0.05)) == site);
                assert!(S::site_at(blend(q, S::centre(other), 0.05)) == other);
            }
        }
    }
}
/// Dig `depth` out of one cell and deposit all of it on another.
fn relocate(b: &mut Bed, from: i32, to: i32, depth: f32) {
    let c = &mut b.cells[from as usize];
    let soil = c.extract(c.units(depth));
    b.touch(from);
    assert!(b.deposit(to, &soil));
}
fn diversion() {
    // A pond against a dry, level bank. Lower the saddle across x=0 by
    // moving those exact columns into a berm, then watch the empty side fill.
    let mut g = WorldGenerator::new(29);
    g.generate();
    g.elevation.fill(2.);
    let g = Arc::new(g);
    let mut b = Bed::default();
    b.open(g.clone());
    let mut f = F::default();
    f.create(&g);
    f.boundary.fill(false);
    f.spring = -1;
    f.cells.fill(WaterCell { bed: 2., ..Default::default() });
    let i = F::id(v2(-0.25, 0.25)) as usize;
    f.cells[i] = WaterCell { depth: 0.34, bed: 1.56, ..Default::default() };
    f.cells[i + 2] = WaterCell { bed: 1.54, ..Default::default() };
    f.initial = f.volume();
    f.refresh();
    for _ in 0..30 { f.solve(0.016); }
    assert!(f.cells[i + 2].depth == 0.);
    for z in 0..8 {
        for x in 0..8 {
            let (a, d) = (b.activate(S::key(x, z)), b.activate(S::key(x, z - 8)));
            relocate(&mut b, a, d, 0.37);
        }
    }
    f.banks(&mut b);
    for _ in 0..60 { f.solve(0.016); }
    assert!(b.conserved(&Mix::default()) && f.conserved() && f.cells[i + 2].depth > 0.015);
    print!("Edited channel delivered {:.3} m downstream. ", f.cells[i + 2].depth);
}
/// Run a coupled step with `f` in place of the world's own water.
fn coupled(w: &mut World, f: &mut F, run: impl FnOnce(&mut World)) {
    std::mem::swap(&mut w.water, f);
    run(w);
    std::mem::swap(&mut w.water, f);
}
fn physical_water(w: &mut World) {
    let mut f = F::default();
    f.create(w.terrain.as_ref().unwrap());
    f.spring = -1;
    f.incoming = 0.;
    f.outgoing = 0.;
    f.cells.fill(WaterCell { bed: 3., ..Default::default() });
    f.boundary.fill(false);
    // Four cells on each side of a watertight spillway.
    for j in 0..8 {
        let c = &mut f.cells[F::id(v2(j as f32 * 0.5 - 1.75, 0.25)) as usize];
        c.bed = 0.;
        c.depth = if j < 4 { 0.9 } else { 0. };
    }
    f.initial = f.volume();
    f.refresh();
    let open = f.all.clone();
    let wall = |f: &mut F, z0: f32, z1: f32, index: i32| {
        let (a, b, c, d) = (v3(0., -0.02, z0), v3(0., 1., z0), v3(0., 1., z1), v3(0., -0.02, z1));
        f.all.slice([a, b, c], index);
        f.all.slice([c, d, a], index);
    };
    let left = F::id(v2(-0.25, 0.25)) as usize;
    let right = left + 1;
    wall(&mut f, 0., 0.5, 0);
    assert!(f.all.opening(left * 2, 0., 0.8) == 0.);
    for _ in 0..40 { f.solve(0.016); }
    assert!(f.cells[right].depth < 1.0e-6 && f.conserved());
    f.all = open.clone();
    wall(&mut f, 0., 0.125, 0);
    wall(&mut f, 0.25, 0.5, 1);
    assert!((f.all.opening(left * 2, 0., 0.8) - 0.25).abs() < 1.0e-5);
    for _ in 0..25 { f.solve(0.016); }
    assert!(f.cells[right].depth > 0.01 && f.conserved());
    print!("Gap depth {:.3} m. ", f.cells[right].depth);
    // Load a real post with a head difference across its submerged faces.
    let member = forage::grow(Item::Stick, 2392842, 0, false, false);
    let p = w.spawn.p.xz();
    let pin = up(p, w.ground(p.x, p.y));
    let pose = shaping::Frame { origin: pin + 0.2 * Y, ..Default::default() };
    w.housing.structure.nodes.push(work::Joint { member: Some(member.clone()), capacity: 1.0e6, pin, pose, ..Default::default() });
    w.housing.restore_frame();
    coupled(w, &mut f, F::loads);
    let node = &mut w.housing.structure.nodes[0];
    assert!(node.hydraulic > 0.);
    print!("Hydraulic demand {:.1} N. ", node.hydraulic);
    node.capacity = 10.;
    coupled(w, &mut f, F::loads);
    assert!(w.housing.structure.nodes.is_empty() && Arc::ptr_eq(w.forest.wood.last().unwrap().record.as_ref().unwrap(), &member));
    // A limited donor stays nonnegative under sustained high discharge.
    f.all = open;
    for _ in 0..160 { f.solve(0.016); }
    assert!(f.conserved() && f.cells[right + 3].depth > 0.1);
    assert!(f.cells.iter().all(|c| c.depth >= 0.));
    // Real loose wood takes an impulse at its submerged limbs.
    w.forest.wood.last_mut().unwrap().pose.origin = v3(-0.25, 0.3, 0.25);
    f.cells[left - 1].qx = 0.15;
    f.cells[left].qx = 0.15;
    let before = w.forest.wood.last().unwrap().motion.velocity;
    coupled(w, &mut f, |w| F::float_wood(w, 0.01));
    let after = w.forest.wood.last().unwrap().motion.velocity;
    assert!(after.y > before.y && after.x > before.x);
    let mut person = Walker::default();
    let mut eye = w.spawn;
    let floor = w.floor(p);
    let c = &mut w.water.cells[F::id(p) as usize];
    c.depth = 2.3;
    c.bed = floor;
    c.qx = 1.4;
    person.advance(w, &mut eye, V2::ZERO, false, false, 1. / 60.);
    assert!(person.swimming && person.velocity.x > 0.01);
    println!("Failure, wood and swimming passed.");
}
fn saved() {
    let mut world = Box::new(World::new());
    let w = &mut *world;
    w.generate(7);
    w.build(None).unwrap();
    let mut eye = w.spawn;
    assert!(w.forest.trees.iter().filter(|t| length(t.base.xz()) >= 80.).any(|t| {
        let at = t.base + Y * 0.41;
        w.forest.index.trace(&w.forest.standing, at - X * 1.5, at + X * 1.5, &mut { V3::ZERO })
    }));
    assert!(w.survival.inv.stock().is_empty() && w.survival.inv.hauled().is_none());
    assert!(w.water_depth(eye.p.xz()) == 0.);
    // A placement test fixture uses an actual specimen from this world.
    let site = w.survival.nearest(eye.p, Item::Stick, Item::Count) as usize;
    let piece = w.survival.nodes[site].objects.pop().unwrap();
    assert!(w.survival.inv.put(piece.clone()));
    w.housing.toggle();
    w.housing.free_build = true;
    w.housing.fit = Fit::Embed;
    eye.pitch = -0.78;
    Housing::update(w, eye);
    assert!(w.housing.valid && Arc::ptr_eq(w.housing.candidate.article(), &piece), "Preview failed: {}", w.housing.hint);
    let install = |w: &mut World, eye: Eye| {
        let joint = w.housing.candidate.clone();
        with_bag(w, |w, bag| Housing::install(w, eye, joint, bag))
    };
    assert!(install(w, eye));
    assert!(w.survival.inv.find_id(piece.id).is_none() && Arc::ptr_eq(w.housing.structure.nodes[0].article(), &piece));
    w.bed.update_meshes();
    assert!(!w.bed.modified.is_empty() && w.bed.conserved(&Mix::default()));
    // A cross-page excavation well past the old playable rectangle.
    let (from, to) = (v2(-70.02, -60.03), v2(-69.96, -59.98));
    let (a, d) = (w.bed.at(from), w.bed.at(to));
    relocate(&mut w.bed, a, d, 0.11);
    w.bed.update_meshes();
    assert!(w.bed.conserved(&Mix::default()));
    w.water.banks(&mut w.bed);
    let mut clock = 0.;
    let bytes = archive::capture(w, eye, clock).unwrap();
    let seed = archive::world_seed(&bytes).unwrap();
    assert!(seed == 7);
    let mut restored = Box::new(World::new());
    restored.generate(seed);
    restored.build(None).unwrap();
    // Reverse activation order before applying the same global addresses.
    restored.bed.at(to);
    restored.bed.at(from);
    archive::resume(&mut restored, &mut eye, &mut clock, &bytes).unwrap();
    assert!(restored.housing.structure.nodes[0].article().id == piece.id);
    let replay = archive::capture(&mut restored, eye, clock).unwrap();
    assert!(bytes == replay, "changed offset {} of {} vs {}", bytes.iter().zip(&replay).take_while(|(a, b)| a == b).count(), bytes.len(), replay.len());
    print!("Save {} bytes. ", bytes.len());
    eye.look_at(w.housing.structure.nodes[0].pose.origin);
    assert!(Housing::remove(w, eye) && w.survival.inv.find_id(piece.id).is_some_and(|a| Arc::ptr_eq(&a, &piece)));
    w.housing.fit = Fit::Rest;
    w.housing.assist = false;
    eye.pitch = -0.24;
    Housing::update(w, eye);
    assert!(w.housing.valid && install(w, eye));
    assert!(Arc::ptr_eq(w.forest.wood.last().unwrap().record.as_ref().unwrap(), &piece));
    physical_water(w);
}
fn main() {
    joins();
    diversion();
    saved();
    println!("Generated valley checks passed");
}
