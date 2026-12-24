use hewn::wood_atoms::*;
use hewn::wood_debris::*;
use std::collections::HashSet;

struct Floor { revision: i32, supports: [V2; 1], stone_contact: StoneContact, level: f32 }
impl Floor { fn new() -> Floor { Floor { revision: 0, supports: [V2::ZERO], stone_contact: StoneContact::default(), level: 0. } } }
impl TimberWorld for Floor {
    fn ground(&self, x: f32, z: f32) -> f32 { self.level + 0.074 * x - 0.039 * z }
    fn stone_contact(&self) -> Option<&StoneContact> { Some(&self.stone_contact) }
    fn anchor_shift(&self, anchor: u32) -> f32 { support_shift(None, &self.supports, &[], anchor) }
}
impl DebrisWorld for Floor {
    type Still<'a> = Still<'a, Floor>;
    fn still(&self) -> Still<'_, Floor> { Still(self) }
    fn bed_revision(&self) -> Option<i32> { Some(self.revision) }
}

fn mass(debris: &WoodDebris) -> i64 { debris.chips.iter().map(|c| c.milligrams as i64).sum() }
fn gap(floor: &Floor, chip: &WoodChip) -> f32 {
    chip.shape.v.iter().map(|v| { let p = chip.pose.point(v.pos()); p.y - wood_support(floor, p.x, p.z) }).fold(f32::INFINITY, f32::min)
}
fn compare(a: &WoodDebris, b: &WoodDebris) {
    assert!(a.chips.len() == b.chips.len() && a.active() == b.active());
    assert!(a.landed.v.len() == b.landed.v.len() && mass(a) == mass(b));
    for (x, y) in a.chips.iter().zip(&b.chips) {
        assert!(x.origin == y.origin && x.uid == y.uid && x.milligrams == y.milligrams && x.atoms == y.atoms);
        assert!(x.settled == y.settled && x.age == y.age);
        assert!(distance(x.pose.origin, y.pose.origin) < 1.0e-6);
        assert!(distance(x.pose.y, y.pose.y) < 1.0e-6);
        assert!(distance(x.omega, y.omega) < 1.0e-6);
    }
}
const DT: f32 = 1. / 120.;
/// Tick until everything has landed or eight seconds have passed.
fn land(debris: &mut WoodDebris, floor: &Floor) { for _ in 0..960 { if debris.active() == 0 { break; } debris.tick(floor, DT); } }

fn on_rock(mut chip: WoodChip) {
    let mut site = Floor::new();
    let mut stones = Mesh::default();
    stones.block(v3(1., 0.3, 2.), v3(1., 0.3, 1.), 0xaf9781, STONE | (1 << 16));
    site.stone_contact.build(&stones);
    let mg = chip.milligrams as i64;
    chip.velocity = V3::ZERO;
    chip.omega = v3(2., 8., -4.);
    chip.pose.origin += Y;
    let mut debris = WoodDebris::default();
    debris.launch(chip);
    land(&mut debris, &site);
    let landed = &debris.chips[0];
    assert!(landed.settled && gap(&site, landed).abs() < 0.00001);
    let p = landed.pose.point(kerf::center(&landed.shape));
    assert!(p.y > 0.60 && p.y < 0.7);
    site.revision += 1;
    site.supports[0] = v2(-0.06, 0.06);
    debris.tick(&site, DT);
    assert!(!debris.chips[0].settled && debris.active() == 1 && debris.landed.v.is_empty());
    land(&mut debris, &site);
    let landed = &debris.chips[0];
    assert!(landed.settled && gap(&site, landed).abs() < 0.00001);
    assert!(landed.pose.point(kerf::center(&landed.shape)).y < 0.2 && mass(&debris) == mg);
}

/// Digging in another tile can still reach the end of a long splinter,
/// or move a rock whose support is outside the fragment's footprint.
fn valley_supports() {
    let mut w = Box::<hewn::world::World>::default();
    w.generate(29);
    std::sync::Arc::get_mut(w.terrain.as_mut().unwrap()).unwrap().elevation.fill(2.);
    w.bed.open(w.base.terrain.as_ref().unwrap().clone());
    let (tip, anchor) = (w.bed.extent.centre(w.bed.extent.key(2, 0)), v2(15., 15.));
    w.props.block(v3(6., 2.2, 5.), v3(0.17, 0.2, 0.15), 0x736452, STONE);
    w.anchor(0, anchor).unwrap();
    w.index_rocks();
    let mut debris = WoodDebris::default();
    for (p, half) in [(up(tip - v2(0.31, 0.), 2.003), 0.31), (v3(6., 2.403, 5.), 0.015)] {
        let mut c = WoodChip { settled: true, milligrams: 200, ..Default::default() };
        c.shape.block(V3::ZERO, v3(half, 0.003, 0.002), 0x986844, TIMBER);
        c.pose.origin = p;
        debris.launch(c);
    }
    debris.tick(&*w, DT);
    let relocate = |bed: &mut Bed, from, to| {
        let (a, b) = (bed.at(from), bed.at(to));
        let c = &mut bed.cells[a as usize];
        let soil = c.extract(c.units(0.09));
        bed.touch(a);
        assert!(bed.deposit(b, &soil));
        bed.update_meshes();
    };
    let revision = debris.revision;
    relocate(&mut w.bed, v2(-10., 12.), v2(-11., 12.));
    debris.tick(&*w, DT);
    assert_eq!(debris.revision, revision);
    relocate(&mut w.bed, anchor, tip);
    // More than one change can occur between flight passes.
    relocate(&mut w.bed, v2(12., 14.), v2(13., 14.));
    w.sync_anchors();
    debris.tick(&*w, DT);
    assert!(debris.chips[0].settled && debris.chips[0].pose.origin.y > 2.07);
    assert!(!debris.chips[1].settled && debris.active() == 1);
}

fn main() {
    valley_supports();
    let mut trunk = Mesh::default();
    treeparts::record(&mut trunk, 109);
    treeparts::rod(&mut trunk, -1, TreeRole::Trunk, v3(1., 0., 2.), v3(1., 2., 2.), 0.17, 0.12, 7, 0x673b24, treeparts::Species::Pine);
    let mut grid = wood::lattice(&trunk, 0);
    let mut atoms = vec![];
    for i in 0..grid.state.size() as i32 {
        if !grid.solid(i) { continue; }
        let p = grid.center(i) - v3(1., 1., 2.);
        if p.x > 0.037 + p.y.abs() * 0.74 && grid.erase(i, true) { atoms.push(i); }
    }
    let uid = grid.uid;
    trunk.grids.push(grid);
    let (pieces, cells) = kerf::bite(&mut trunk, 0, &atoms, None, &[]).unwrap();
    assert!(pieces.len() == cells.len());
    let grid = trunk.grids.iter().find(|g| g.uid == uid).unwrap();
    let mut debris = WoodDebris::default();
    let mut floor = Floor::new();
    let mut r = RNG::new(552);
    let mut vertices = 0;
    let mut ids = HashSet::new();
    let count = pieces.len();
    for (shape, atoms) in pieces.into_iter().zip(cells) {
        for &id in &atoms { assert!(grid.removed(id) && ids.insert(id)); }
        let milligrams = max(1, (kerf::volume(&shape) * 460.0e6).round() as i32);
        let velocity = radial(TAU * r.f()) * r.range(0.45, 2.7) + Y * r.range(0.35, 2.21);
        let omega = radial(TAU * r.f()) * r.range(12., 51.) + Y * r.range(-25., 25.);
        vertices += shape.v.len();
        debris.launch(WoodChip { origin: trunk.tree_id, uid, atoms, shape, milligrams, velocity, omega, ..Default::default() });
    }
    assert!(ids.len() == atoms.len() && debris.active() == count);
    let mg = mass(&debris);
    let mut flying = Mesh::default();
    debris.draw(&mut flying, None);
    assert!(vertices == flying.v.len() && debris.landed.v.is_empty());
    let first = debris.chips[0].clone();
    on_rock(first.clone());
    let body = kerf::center(&first.shape);
    for _ in 0..12 { debris.tick(&floor, DT); }
    let turned = &debris.chips[0];
    let expected = first.pose.point(body) + first.velocity * 0.1 - Y * 0.04905;
    assert!(distance(turned.pose.point(body), expected) < 0.00005);
    assert!(distance(turned.pose.x, first.pose.x) > 0.05);
    assert!(turned.shape.v.len() == first.shape.v.len());

    let mut restored = WoodDebris::default();
    restored.chips = debris.chips.clone();
    restored.rebuild();
    compare(&debris, &restored);
    let mut mixed = false;
    for _ in 0..960 {
        if debris.active() == 0 { break; }
        debris.tick(&floor, DT);
        restored.tick(&floor, DT);
        if !mixed && debris.active() > 0 && !debris.landed.v.is_empty() {
            mixed = true;
            flying.v.clear();
            debris.draw(&mut flying, None);
            assert!(flying.v.len() + debris.landed.v.len() == vertices);
            restored.rebuild();
            compare(&debris, &restored);
        }
    }
    assert!(mixed && debris.active() == 0 && debris.landed.v.len() == vertices);
    assert!(mass(&debris) == mg);
    compare(&debris, &restored);
    let revision = debris.revision;
    for _ in 0..240 { debris.tick(&floor, DT); }
    assert!(debris.revision == revision && debris.active() == 0);
    for chip in &debris.chips {
        assert!(chip.settled && gap(&floor, chip).abs() < 0.00001);
        assert!(distance(cross(chip.pose.x, chip.pose.y), chip.pose.z) < 0.00001);
    }
    // A cut in the ground wakes the same chips. A new support surface
    // pushes them up. There is no lifetime expiry or respawn.
    floor.level -= 0.27;
    floor.revision += 1;
    debris.tick(&floor, DT);
    assert!(debris.active() == debris.chips.len() && debris.landed.v.is_empty());
    land(&mut debris, &floor);
    assert!(debris.active() == 0 && debris.landed.v.len() == vertices);
    floor.level += 0.19;
    floor.revision += 1;
    debris.tick(&floor, DT);
    assert!(debris.active() == 0 && mass(&debris) == mg);
    for chip in &debris.chips { assert!(gap(&floor, chip).abs() < 0.00001); }
    println!("  {} actual cells, {} airborne chips, {mg} mg preserved through two landings and restore", atoms.len(), debris.chips.len());
}
