use hewn::archive;
use hewn::field_run::FieldRun;
use hewn::world::*;
use std::sync::Arc;

/// Milligrams of a specimen and its loose fragments, and the owners of the specimen.
fn total(w: &World, id: u64) -> (i64, i32) {
    let whole = w.survival.inv.stock().iter().chain(w.actions.airborne.moving.iter().map(|a| &a.object)).chain(&w.housing.loose)
        .chain(w.survival.nodes.iter().flat_map(|n| &n.objects)).filter(|a| a.id == id).map(|a| a.milligrams());
    let timber = w.forest.wood.iter().filter(|b| b.id == id).map(|b| b.grams as i64 * 1000);
    let (mass, appearances) = whole.chain(timber).fold((0, 0), |(mass, n), mg| (mass + mg, n + 1));
    let loose: i64 = w.forest.debris.chips.iter().filter(|d| d.origin == id).map(|d| d.milligrams as i64).sum();
    (mass + loose, appearances)
}
fn build() -> Box<World> {
    let mut w = Box::new(World::new());
    w.style = BedStyle::Joined;
    w.build(None).unwrap();
    w
}
fn main() {
    let mut world = build();
    let mut f = FieldRun::new(&mut world);
    f.first_tools().unwrap();
    f.collect(Item::Stone, 2, Item::Count).unwrap();
    f.equip(Item::Count).unwrap();
    let a = f.w.survival.inv.find(Item::Stone).unwrap();
    let mut e = f.quarry();
    e.p -= e.forward() * 0.5;
    f.eye = e;
    let w = &mut *f.w;
    assert!(Actions::cast(w, e, Some(&a)));
    assert!(w.survival.inv.find_id(a.id).is_none() && !Actions::cast(w, e, Some(&a)));
    assert!(w.actions.airborne.moving.len() == 1);
    w.step(e, 1. / 120.);
    let save = archive::capture(w, e, 1.).unwrap();
    let mut restored = build();
    let mut t = 0.;
    archive::resume(&mut restored, &mut e, &mut t, &save).unwrap();
    assert!(save == archive::capture(&mut restored, e, t).unwrap());
    for _ in 0..360 {
        for p in [&mut *w, &mut *restored] {
            p.step(e, 1. / 120.);
            assert!(total(p, a.id) == (a.milligrams(), 1));
        }
    }
    assert!(w.actions.airborne.moving.is_empty() && w.housing.loose.is_empty());
    assert!(!w.stone_damage.rocks.is_empty());
    let boulder = w.stone_damage.rocks[0].milligrams;
    let stone: i64 = w.forest.debris.chips.iter().filter(|d| d.origin == a.id).map(|d| d.milligrams as i64).sum();
    println!("Thrown mineral strike. Boulder released {boulder} mg and projectile released {stone} mg.");
    assert!(boulder > 0 && stone > 0);
    assert!(boulder == restored.stone_damage.rocks[0].milligrams);
    assert!(w.stone_damage.rocks[0].removed == restored.stone_damage.rocks[0].removed);
    assert!(w.bed.conserved(&Mix::default()) && restored.bed.conserved(&Mix::default()));
    assert!(archive::capture(w, e, 4.).unwrap() == archive::capture(&mut restored, e, 4.).unwrap());

    let id = f.face_tree(false).unwrap() as usize;
    let before = f.w.forest.trees[id].cut.removed;
    let b = f.w.survival.inv.find(Item::Stone).unwrap();
    assert!(!Arc::ptr_eq(&b, &a));
    f.equip(Item::Count).unwrap();
    let site = FieldRun::cut_site(&f.w.forest.trees[id]);
    let mut aim = f.eye;
    aim.p -= aim.forward() * 0.8;
    aim.look_at(site - aim.right() * 0.034);
    assert!(Actions::cast(f.w, aim, Some(&b)));
    f.wait(2.);
    let after = f.w.forest.trees[id].cut.removed;
    println!("The second stone knocked out {} wood cells.", after - before);
    assert!(after > before);
}
