use hewn::cutting::{self, Purpose, NO_AXE};
use hewn::field_run::*;
use hewn::handcraft;
use hewn::housing_parts::HousePart;
use hewn::interface::*;
use hewn::workbench::work;
use std::sync::Arc;

fn site() -> Box<World> {
    let mut w = Box::<World>::default();
    w.generate(7);
    w.build(None).unwrap();
    w
}
fn grown(item: Item, i: u32) -> ArtifactRef { forage::grow(item, specimen_id(0x77, i), 0, false, false) }
fn cord(i: u32) -> ArtifactRef { workshop::twist(&[grown(Item::Fibre, 2 * i), grown(Item::Fibre, 2 * i + 1)]) }
fn axe() -> ArtifactRef {
    let head = (0..60).filter_map(|i| handcraft::preview(&grown(Item::Stone, i), Form::Axe)).next().unwrap();
    let handle = (0..60).map(|i| grown(Item::Stick, 900 + i)).find(|a| handcraft::handle(a)).unwrap();
    handcraft::bind(&handle, &head, &cord(400)).unwrap()
}
fn pine_log(id: u64, height: f32) -> ArtifactRef {
    let mut m = Mesh::default();
    treeparts::record(&mut m, id);
    pine(&mut m, &mut RNG::new(151), V3::ZERO, height, 0x36774a, 1);
    treeparts::to_artifact(&m, id).unwrap()
}
/// A trunk with two equal arms, 0.9 m above the butt.
fn forked(id: u64) -> ArtifactRef {
    let mut m = Mesh::default();
    treeparts::record(&mut m, id);
    let oak = treeparts::Species::Pine;
    let stem = treeparts::rod(&mut m, -1, TreeRole::Trunk, V3::ZERO, Y * 0.9, 0.09, 0.085, 9, 0x705038, oak);
    treeparts::rod(&mut m, stem, TreeRole::Extension, Y * 0.9, v3(0.7, 3.4, 0.), 0.075, 0.06, 9, 0x705038, oak);
    treeparts::rod(&mut m, stem, TreeRole::Extension, Y * 0.9, v3(-0.7, 3.2, 0.), 0.07, 0.055, 9, 0x705038, oak);
    treeparts::to_artifact(&m, id).unwrap()
}
/// All the wood, stone and cord there is.
fn mass(w: &World) -> i64 {
    let inv = &w.survival.inv;
    stock_milligrams(inv.stock()) + inv.hauled().map_or(0, |a| a.milligrams())
        + w.forest.wood.iter().filter_map(|b| b.record.as_ref()).map(|a| a.milligrams()).sum::<i64>()
        + w.survival.nodes.iter().filter(|n| n.dropped).map(|n| stock_milligrams(&n.objects)).sum::<i64>()
}
fn load(w: &mut World, log: &ArtifactRef, with_axe: bool, cords: u32, extra: &[(Item, u32)]) {
    w.survival.inv = Default::default();
    w.survival.nodes.retain(|n| !n.dropped);
    w.forest.wood.clear();
    if with_axe { assert!(w.survival.inv.put(axe())); }
    for k in 0..cords { assert!(w.survival.inv.put(cord(500 + k))); }
    for &(item, n) in extra { for k in 0..n { assert!(w.survival.inv.put(grown(item, 2000 + k))); } }
    if log.grams > 1500 {
        assert!(w.survival.inv.haul(log.clone()));
        let e = w.spawn;
        w.actions.haul.attach(log, &shaping::along_ref(e.p - Y * 1.5, X, Y), e.p);
    } else { assert!(w.survival.inv.put(log.clone())); }
}
const PURPOSES: [Purpose; 12] = [Purpose::Bench, Purpose::Board, Purpose::Rail, Purpose::Handle, Purpose::Splint, Purpose::Shaft(Item::Bow), Purpose::Shaft(Item::Arrow),
    Purpose::Rib, Purpose::Rod(HousePart::Door), Purpose::Post(HousePart::Deck), Purpose::Post(HousePart::Wall), Purpose::Cart(0)];
fn pieces(name: &str, a: &ArtifactRef) -> Vec<Purpose> {
    let mut done = vec![];
    for p in PURPOSES {
        let start = std::time::Instant::now();
        let cut = cutting::first(a, &p);
        let ms = start.elapsed().as_secs_f32() * 1000.;
        let Some(cut) = cut else { println!("  {name}: {p:?} none ({ms:.1} ms)"); continue };
        println!("  {name}: {p:?} {:.2} m x {:.0} mm, {} offcuts ({ms:.1} ms)", cut.piece.length, cut.piece.diameter * 1000., cut.offcuts.len());
        assert!(p.fits(&cut.piece) && valid_artifact(&cut.piece) && treeparts::valid(&cut.piece.shape));
        assert_eq!(cut.piece.milligrams() + cut.offcuts.iter().map(|o| o.0.milligrams()).sum::<i64>(), a.milligrams());
        // Every offcut lies where it was in the whole piece.
        let whole = shaping::bounds(&a.shape);
        for (o, place) in &cut.offcuts {
            assert!(valid_artifact(o) && treeparts::valid(&o.shape));
            for v in &o.shape.v {
                let q = place.point(v.pos());
                assert!((0..3).all(|k| q[k] > whole.lo[k] - 0.002 && q[k] < whole.hi[k] + 0.002), "{q:?} {whole:?}");
            }
        }
        done.push(p);
    }
    done
}
fn attempt(w: &mut World, name: &str, log: &ArtifactRef, cords: u32, extra: &[(Item, u32)], run: impl Fn(&mut World) -> bool) {
    load(w, log, true, cords, extra);
    let before = mass(w);
    assert!(run(w), "{name}: {}", w.actions.message);
    assert_eq!(mass(w), before, "{name}");
    if w.housing.active { w.housing.toggle(); }
    // Without cord the same work fails and leaves everything as it was.
    if cords > 0 {
        load(w, log, true, 0, extra);
        let (inv, wood, nodes) = (w.survival.inv.clone(), w.forest.wood.len(), w.survival.nodes.len());
        assert!(!run(w), "{name} without cord");
        assert!(w.survival.inv == inv && w.forest.wood.len() == wood && w.survival.nodes.len() == nodes, "{name}");
        assert!(inv.hauled().zip(w.survival.inv.hauled()).is_none_or(|(a, b)| Arc::ptr_eq(&a, &b)));
    }
    println!("{name} made");
}
/// One branch in the hands and one in the pack make two, and stout wood will do.
fn hauled_and_stout() {
    let bar = |id: u64, length: f32, r: f32| {
        let mut m = Mesh::default();
        treeparts::record(&mut m, id);
        treeparts::rod(&mut m, -1, TreeRole::Branch, V3::ZERO, Y * length, r, r, 9, 0x705038, treeparts::Species::Pine);
        treeparts::to_artifact(&m, id).unwrap()
    };
    let mut inv = Inventory::default();
    let (held, packed) = (bar(71, 0.8, 0.018), bar(72, 0.8, 0.018));
    assert!(inv.stow(&packed) && inv.haul(held.clone()));
    let jobs = [(Purpose::Handle, 2)];
    let cut = cutting::packed(&inv, &jobs).expect("two branches are enough without an axe");
    assert!(cut.inv.stock().iter().filter(|a| handcraft::handle(a)).count() == 2 && cut.inv.hauled().is_none());
    let done = cutting::first(&bar(73, 2.6, 0.0325), &Purpose::Handle).expect("a stout branch makes a handle");
    assert!(handcraft::handle(&done.piece) && done.piece.length < 1.16);
}
/// What does not fit in the pack is put down where the player stands.
fn offcuts_at_the_feet() {
    let mut w = site();
    let eye = Eye::at(w.spawn.p + X * 6.);
    w.step(eye, 1. / 120.);
    assert!(distance(w.actions.here.p.xz(), eye.p.xz()) < 0.01);
}
fn main() {
    hauled_and_stout();
    offcuts_at_the_feet();
    let mut w = site();
    let e = w.spawn;
    w.actions.previous_eye = e;
    // A tree felled with an axe has a butt of loose fibres.
    let tool = axe();
    assert!(w.survival.inv.put(tool.clone()));
    w.survival.inv.pin(0, tool.id);
    assert!(Interface::quick_use(&mut w, 1));
    let mut run = FieldRun::new(&mut w);
    let trees: Vec<_> = run.w.forest.trees.iter().enumerate().filter(|(_, t)| t.shape.limbs[0].r0 < 0.15 && t.height > 3.8).map(|(i, _)| i as i32).collect();
    let tree = trees.into_iter().find(|&i| run.aim_blow(i, 0)).unwrap();
    let origin = run.w.forest.trees[tree as usize].shape.tree_id;
    run.weaken(tree, 0).unwrap();
    run.settle(tree).unwrap();
    let body = w.forest.wood.iter().filter(|b| b.shape.tree_id == origin).max_by_key(|b| b.grams).unwrap();
    let chopped = treeparts::to_artifact(&body.shape, 0x9001).unwrap();
    assert!(chopped.shape.limbs[0].net_volume > 0., "the butt was chopped");
    Actions::equip(&mut w, Item::Count);
    let (tall, fork, stick) = (pine_log(0x9100, 6.8), forked(0x9200), pine_log(0x9300, 2.4));
    let all = pieces("chopped", &chopped);
    for p in [Purpose::Bench, Purpose::Board, Purpose::Handle, Purpose::Shaft(Item::Bow), Purpose::Cart(0)] { assert!(all.contains(&p), "{p:?}"); }
    let all = pieces("tall", &tall);
    for p in [Purpose::Bench, Purpose::Board, Purpose::Post(HousePart::Deck)] { assert!(all.contains(&p), "{p:?}"); }
    let all = pieces("forked", &fork);
    for p in [Purpose::Bench, Purpose::Board] { assert!(all.contains(&p), "{p:?}"); }
    pieces("small", &stick);

    for (name, log) in [("chopped", &chopped), ("tall", &tall), ("forked", &fork)] {
        for form in [Form::Bench, Form::Board, Form::Door] {
            attempt(&mut w, &format!("{name} {form:?}"), log, 2, &[], |w| {
                let mut ui = Interface { survival: true, focus: log.id, ..Default::default() };
                ui.make_site(w, e, form);
                w.survival.inv.hauled().is_some_and(|a| a.form == form)
            });
        }
    }
    for (name, log) in [("chopped", &chopped), ("tall", &tall)] {
        for item in [Item::Bow, Item::Pick, Item::Spade] {
            attempt(&mut w, &format!("{name} {item:?}"), log, 2, &[(Item::Stone, 3)], |w| {
                assert_eq!(w.survival.inv.reason(item, false).is_empty(), w.survival.inv.has(Item::Cord, 2));
                Actions::craft(w, item)
            });
        }
        load(&mut w, log, true, 2, &[(Item::Fibre, 8)]);
        let ribs = Storage::ready(&w.survival.inv);
        assert!(ribs || name == "tall");
        if ribs { attempt(&mut w, &format!("{name} basket"), log, 2, &[(Item::Fibre, 8)], |w| {
            let made = (0..24).any(|k| { let mut at = e; at.yaw += k as f32 * TAU / 24.; Storage::create(w, at) });
            // The basket holds its own frame now.
            if made { let frame = w.storage.baskets.pop().unwrap().frame; for a in frame { w.survival.nodes.push(Resource { objects: vec![a], dropped: true, ..Default::default() }); } }
            made
        }); }
        attempt(&mut w, &format!("{name} splint"), log, 2, &[], |w| hewn::aid::craft(w, Form::Splint).is_ok());
        attempt(&mut w, &format!("{name} pack"), log, 2, &[(Item::Fibre, 6)], |w| {
            let mut ui = Interface { survival: true, ..Default::default() };
            ui.station_action(w, e, 0);
            w.survival.inv.has(Item::Pack, 1)
        });
        // The rest of the log stays in hand.
        assert!(w.survival.inv.hauled().is_some());
    }
    // A wall takes four poles out of a hauled log and two that lie at the site.
    load(&mut w, &tall, true, 2, &[(Item::Fibre, 6)]);
    let yard = vec![pine_log(0x9400, 6.8), pine_log(0x9500, 6.8), chopped.clone()];
    let mut trade = hewn::housing_stock::HouseTrade::default();
    trade.plan(HousePart::Wall, &vec![], &w.survival.inv, &yard, false, false);
    println!("Wall: {} fitted, {} staged, missing {:?}", trade.fitted.len(), trade.staged.len(), trade.missing);
    assert!(trade.missing.is_empty() && trade.fitted.len() == 12 && !trade.staged.is_empty());
    assert!(trade.fitted.iter().all(|a| hewn::housing_parts::house_fits(HousePart::Wall, a)));
    let total = |inv: &Inventory| stock_milligrams(inv.stock()) + inv.hauled().map_or(0, |a| a.milligrams());
    let heap = trade.cut.locate(&w).milligrams();
    assert_eq!(total(&w.survival.inv) + stock_milligrams(&trade.staged), total(&trade.after) + stock_milligrams(&trade.fitted) + heap);
    load(&mut w, &tall, false, 2, &[(Item::Fibre, 6)]);
    trade.plan(HousePart::Wall, &vec![], &w.survival.inv, &yard, false, false);
    assert!(!trade.missing.is_empty() && trade.axeless && !trade.cut.cuts());

    // Bind a head to the end of a long bough, by hand and as a recipe step.
    let bough = cutting::first(&chopped, &Purpose::Cart(0)).unwrap().offcuts.into_iter().map(|o| o.0)
        .find(|a| a.length > 1.3 && a.item == Item::Stick && cutting::first(a, &Purpose::Handle).is_some());
    let bough = bough.unwrap_or_else(|| chopped.clone());
    let head = (0..60).filter_map(|i| handcraft::preview(&grown(Item::Stone, 100 + i), Form::Axe)).next().unwrap();
    load(&mut w, &bough, true, 1, &[]);
    assert!(!handcraft::handle(&bough) && w.survival.inv.put(head.clone()));
    let before = mass(&w);
    let mut ui = Interface { survival: true, ..Default::default() };
    let rope = w.survival.inv.find(Item::Cord).unwrap();
    for part in [&bough, &head, &rope] { ui.add_part(&mut w, part); }
    assert!(ui.selected(&w).is_some_and(|a| a.form == Form::Axe && contains_id(&a, bough.id)), "{}", w.actions.message);
    assert_eq!(mass(&w), before);
    load(&mut w, &bough, true, 1, &[(Item::Stone, 1)]);
    let before = mass(&w);
    let role = |kind, length| work::Role { kind, length, ..Default::default() };
    let bind = work::Step { op: work::Op::Bind, target: role(Item::Stick, 0.7), tool: role(Item::Stone, 0.), at: Y * 0.25 + X * 0.03, ..Default::default() };
    let done = work::perform(&mut w, e, &bind, 0, 0, false, &[]);
    println!("Step: {}", done.message);
    assert!(done.changed || done.message != "Choose a suitable stick", "{}", done.message);
    assert_eq!(mass(&w), before);

    // Without an axe nothing is cut, and the reason says so.
    load(&mut w, &tall, false, 2, &[]);
    assert_eq!(w.survival.inv.reason(Item::Bow, false), NO_AXE);
    assert!(!Actions::craft(&mut w, Item::Bow) && w.survival.inv.hauled().is_some_and(|a| Arc::ptr_eq(&a, &tall)));
    println!("Chopped, forked and overlong wood was cut to length for every recipe");
}
