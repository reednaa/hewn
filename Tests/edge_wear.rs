use hewn::archive;
use hewn::field_run::*;
use std::collections::BTreeSet;
use std::sync::Arc;

fn identical(a: &Mesh, b: &Mesh) -> bool { vertex_bytes(&a.v) == vertex_bytes(&b.v) }
fn joined() -> Box<World> {
    let mut w = Box::new(World::new());
    w.style = BedStyle::Joined;
    w.build(None).unwrap();
    w
}
fn account(w: &World, origin: u64, missing: &[i32]) -> i64 {
    let mut ids = BTreeSet::new();
    let mut mg = 0;
    for chip in w.forest.debris.chips.iter().filter(|c| c.origin == origin) {
        assert!(chip.mineral && chip.milligrams > 0 && !chip.shape.v.is_empty());
        for &id in &chip.atoms { assert!(ids.insert(id)); }
        mg += chip.milligrams as i64;
    }
    assert!(ids.iter().eq(missing));
    mg
}
fn damage() {
    let mut w = joined();
    let mut f = FieldRun::new(&mut w);
    f.first_tools().unwrap();
    f.equip(Item::Axe).unwrap();
    f.eye = f.quarry();
    let axe = |f: &FieldRun| f.w.survival.inv.find(Item::Axe).unwrap();
    let fresh = axe(&f);
    assert!(fresh.edge_loss() == 0);
    let first = f.forecast(f.eye);
    assert!(first.valid() && first.surface == Impact::Rock && first.flake >= 0);
    assert!(distance(first.point, first.tool_pose.point(first.tool_point)) < 1.0e-5);
    let struck = first.flake as usize;
    let flakes = workshop::of(&fresh.parts, Item::Stone);
    let initial = flakes[struck].clone();
    let orig_edge = f.w.actions.edge.clone();
    let away = Eye { pitch: 1.15, ..f.eye };
    assert!(f.forecast(away).surface != Impact::Rock);
    let old_eye = std::mem::replace(&mut f.eye, away);
    f.chop().unwrap();
    assert!(Arc::ptr_eq(&axe(&f), &fresh) && f.w.stone_damage.rocks.is_empty());
    f.eye = old_eye;
    f.chop().unwrap();
    let battered = axe(&f);
    let knocked = workshop::of(&battered.parts, Item::Stone);
    assert!(!Arc::ptr_eq(&battered, &fresh) && battered.id == fresh.id && battered.edge_loss() > 0);
    assert!(knocked[struck].mineral_state.is_some() && knocked[struck].id == initial.id);
    for k in 0..flakes.len() { if k != struck { assert!(Arc::ptr_eq(&knocked[k], &flakes[k])); } }
    assert!(identical(knocked[struck].original(), &initial.shape));
    assert!(!identical(&knocked[struck].shape, &initial.shape));
    let edge = f.w.actions.edge.clone();
    assert!(distance(orig_edge.grip, edge.grip) < 1.0e-6);
    assert!(distance(orig_edge.center, edge.center) < 1.0e-6);
    assert!(edge.cutting < 1. && edge.flat > 0.);
    assert!(f.w.stone_damage.rocks.len() == 1 && f.w.stone_damage.rocks[0].milligrams > 0);
    let next = f.forecast(f.eye);
    assert!(next.surface == Impact::Rock && distance(first.point, next.point) > 0.0001);
    println!("Axe struck a natural boulder at {:.2} J, releasing {} mg of rock and {} mg of edge. Reach changed by {:.2} mm.",
        first.energy, f.w.stone_damage.rocks[0].milligrams, battered.edge_loss(), edge.recession * 1000.);
    for _ in 0..4 { f.chop().unwrap(); }
    let battered = axe(&f);
    let mut loss = 0;
    for c in workshop::of(&battered.parts, Item::Stone) {
        let Some(state) = &c.mineral_state else { continue };
        let weight = account(f.w, c.id, &state.removed);
        assert!(weight == c.edge_loss() as i64);
        loss += weight;
    }
    assert!(loss > 0 && loss + battered.milligrams() as i64 == fresh.milligrams() as i64);
    for rock in &f.w.stone_damage.rocks { assert!(account(f.w, rock.source, &rock.removed) == rock.milligrams); }
    let eye = f.eye;
    let bytes = archive::capture(&mut w, eye, 0.6).unwrap();
    let mut loaded = joined();
    let (mut eye, mut t) = (Eye::default(), 0.);
    archive::resume(&mut loaded, &mut eye, &mut t, &bytes).unwrap();
    assert!(bytes == archive::capture(&mut loaded, eye, t).unwrap());
    assert!(identical(&loaded.props, &w.props));
    let worn = loaded.survival.inv.find(Item::Axe).unwrap();
    assert!(worn.milligrams() == battered.milligrams() && identical(&worn.shape, &battered.shape));
    assert!(loaded.actions.edge.cutting == w.actions.edge.cutting);
    assert!(Actions::unlash(&mut loaded, &worn));
    for a in &worn.parts { assert!(Arc::ptr_eq(&loaded.survival.inv.find_id(a.id).unwrap(), a)); }
    assert!(Actions::craft(&mut loaded, Item::Axe));
    let rebound = loaded.survival.inv.find(Item::Axe).unwrap();
    assert!(rebound.id == worn.id && rebound.parts.len() == worn.parts.len());
    assert!(rebound.parts.iter().zip(&worn.parts).all(|(a, b)| Arc::ptr_eq(a, b)));
    assert!(identical(&rebound.shape, &worn.shape) && rebound.edge_loss() as i64 == loss);
    println!("All tool and rock cell IDs and {loss} mg of detached flint accounted for after save, unlash and rebind.");
}
fn pick() {
    let mut w = joined();
    let mut f = FieldRun::new(&mut w);
    f.first_tools().unwrap();
    f.backpack().unwrap();
    let id = f.face_source(Item::Stone, Item::Pick).unwrap();
    let forecast = f.forecast(f.eye);
    let a = f.w.survival.contact(id, forecast.face).object.unwrap();
    assert!(forecast.surface == Impact::Source && forecast.source == id);
    let close = f.eye;
    f.eye.p -= f.eye.forward() * 1.56;
    let count = f.w.survival.nodes[id as usize].count();
    f.chop().unwrap();
    assert!(f.w.survival.nodes[id as usize].count() == count && f.w.survival.inv.find_id(a.id).is_none());
    f.eye = close;
    f.chop().unwrap();
    assert!(f.w.survival.nodes[id as usize].count() == count - 1);
    assert!(Arc::ptr_eq(&f.w.survival.inv.find_id(a.id).unwrap(), &a));
    let tree = f.face_tree(false).unwrap();
    f.equip(Item::Pick).unwrap();
    assert!(f.aim_blow(tree, 0));
    let h = f.forecast(f.eye);
    assert!(h.tree == tree && h.surface == Impact::Tree);
    f.chop().unwrap();
    let last = &f.w.forest.last;
    assert!(last.tree == tree && last.removed > 0);
    assert!(distance(h.point, last.p) < 0.0001);
    println!("A pick missed from a distance, freed exactly the touched nodule up close, then cut {} cells from a standing pine.", last.removed);
}
fn main() {
    damage();
    pick();
}
