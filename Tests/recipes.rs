use hewn::material_cells::cells;
use hewn::recipe_files::{Item, files};
use files::*;

fn role(kind: Item) -> Role { Role { kind, ..Default::default() } }
fn include(key: &str) -> Step { Step { op: Op::Include, include: key.into(), ..Default::default() } }
fn design(id: &str, name: &str, description: &str, steps: Vec<Step>) -> Design {
    Design { id: id.into(), name: name.into(), description: description.into(), author: "Ash".into(), collection: "Home".into(), steps, ..Default::default() }
}
fn main() {
    let mut b = starters();
    let hatchet = "field.hatchet@1";
    let tower = design("tower", "Tower", "Uses a hatchet", vec![include(hatchet)]);
    b.entries.insert(tower.key(), tower.clone());
    let portable = b.subset(&[tower.key()].into()).unwrap();
    assert!(portable.entries.len() == 2);
    let copy = |book: &Book| decode(&encode(book).unwrap()).unwrap();
    let mut forge = portable.clone();
    let iron = 1 + cells::Kind::Iron as i32;
    forge.entries.get_mut(hatchet).unwrap().steps[0].tool.substance = iron;
    assert!(copy(&forge).plan(&tower.key()).unwrap()[0].tool.substance == iron);
    let data = encode(&portable).unwrap();
    let mut incoming = decode(&data).unwrap();
    assert!(encode(&incoming).unwrap() == data);
    let merge = |a: &Book, b: &Book| merged(a.clone(), b).unwrap();
    assert!(merge(&b, &incoming).entries.len() == b.entries.len());
    let text = String::from_utf8(data.clone()).unwrap();
    assert!(text.contains("hewnrecipes") && text.contains("Hewn"));
    let old = text.replace("hewnrecipes", "subwrecipes").replace("Hewn", "Subw");
    let imported = decode(old.as_bytes()).unwrap();
    assert!(encode(&imported).unwrap() == data);
    assert!(merge(&b, &imported).entries.len() == b.entries.len());
    incoming.entries.get_mut(hatchet).unwrap().name = "Heavy axe".into();
    let both = merge(&b, &incoming);
    assert!(both.entries.len() == b.entries.len() + 2);
    assert!(merge(&both, &incoming).entries.len() == both.entries.len());
    assert!(both.entries[hatchet].name == b.entries[hatchet].name);
    let mut full_name = portable.clone();
    full_name.entries.get_mut(hatchet).unwrap().name = "X".repeat(160);
    let conflict = merge(&b, &full_name);
    assert!(copy(&conflict).entries.len() == conflict.entries.len());
    full_name.entries.get_mut(hatchet).unwrap().name.push('X');
    assert!(encode(&full_name).is_err());
    // Nested guides have their own step numbering. A caller can use the
    // last result of an inclusion, even after a colliding child was forked.
    let stake = "field.stake@1";
    let plant = Step { op: Op::Place, target: Role { from: 1, ..role(Item::Stick) }, ..Default::default() };
    let fence = design("fence", "Fence", "Plant a shaped stake", vec![Step { op: Op::Strike, ..Default::default() }, include(stake), plant]);
    b.entries.insert(fence.key(), fence.clone());
    let mut parts = b.subset(&[fence.key()].into()).unwrap();
    parts.entries.get_mut(stake).unwrap().steps.last_mut().unwrap().effort = 15.;
    let shared = merge(&b, &copy(&parts));
    let (variant, _) = shared.entries.iter().find(|(_, d)| d.parent == fence.key()).unwrap();
    let plan = shared.plan(variant).unwrap();
    assert!(plan.len() == 14 && plan[2].target.from == 1 && plan[13].target.from == 12);
    assert!(plan[12].effort == 15. && shared.plan(&fence.key()).unwrap()[12].effort == 18.);
    parts.entries.get_mut(&fence.key()).unwrap().steps[2].target.from = 2;
    assert!(parts.validate().is_err());
    assert!(decode(&vec![0; FILE_LIMIT + 1]).is_err());
    incoming.entries.remove(hatchet);
    assert!(merged(b.clone(), &incoming).is_err());
    incoming.entries.get_mut(&tower.key()).unwrap().steps[0].include = tower.key();
    assert!(incoming.validate().is_err());
    assert!(decode(b"{}").is_err());
    assert!(decode(text.replace("Bind", "Run").as_bytes()).is_err());
    println!("Portable designs, conflict remapping, dependencies and invalid inputs passed.");
}
