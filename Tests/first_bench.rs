use hewn::archive;
use hewn::field_run::*;
use hewn::field_ui;
use hewn::handcraft::Carving;
use hewn::interface::*;
use hewn::joinery;
use hewn::logbook;
use std::sync::Arc;

fn site() -> Box<World> {
    let mut w = Box::<World>::default();
    w.generate(7);
    w.build(None).unwrap();
    w
}
fn roundtrip(mut w: Box<World>, mut e: Eye) -> Box<World> {
    let mut t = 0.;
    let bytes = archive::capture(&mut w, e, t).unwrap();
    drop(w);
    let mut next = site();
    archive::resume(&mut next, &mut e, &mut t, &bytes).unwrap();
    assert!(bytes == archive::capture(&mut next, e, t).unwrap());
    next
}
fn center(r: Rect) -> V2 {
    v2(r.cx(), r.cy())
}
fn drag(w: &mut World, ui: &mut Interface, e: Eye, id: u64, to: V2) {
    let pack = &w.survival.inv.pockets.packing;
    let p = center(PanelLayout::pack_cell(pack, pack.first(pack.find(id).unwrap()), false));
    ui.press(w, e, p, false, false, false, false);
    ui.shift(w, to, to - p, false);
    if to == center(field_ui::MAT) {
        assert_eq!(ui.hands.assembled.as_ref().unwrap().form, Form::Axe);
    }
    ui.release(w, e, to, false, false);
}
fn cell(w: &World, id: u64) -> V2 {
    let pack = &w.survival.inv.pockets.packing;
    center(PanelLayout::pack_cell(pack, pack.first(pack.find(id).unwrap()), false))
}

fn materials(w: &mut World, e: Eye, id: u64, cords: usize) {
    for k in 0..cords {
        let fibre = |i| forage::grow(Item::Fibre, specimen_id(id, 2 * k as u32 + i), 0, false, false);
        assert!(w.survival.inv.put(workshop::twist(&[fibre(0), fibre(1)])));
    }
    let mut trunk = Mesh::default();
    treeparts::record(&mut trunk, id);
    pine(&mut trunk, &mut RNG::new(151), V3::ZERO, 6.8, 0x36774a, 1);
    let item = treeparts::to_artifact(&trunk, id).unwrap();
    assert!(w.survival.inv.haul(item.clone()));
    w.actions.haul.attach(&item, &shaping::along_ref(e.p - Y * 1.5, X, Y), e.p);
}
fn bundle(w: &mut World, id: u64, wood: usize, flax: usize, cord: usize) {
    for n in 0..wood {
        assert!(w.survival.inv.put(forage::grow(Item::Stick, specimen_id(id, n as u32 + 200), 1, false, false)));
    }
    let stem = |i| forage::grow(Item::Fibre, specimen_id(id, i as u32), 0, false, false);
    for n in 0..flax {
        assert!(w.survival.inv.put(stem(n)));
    }
    for n in 0..cord {
        let i = flax + 2 * n;
        assert!(w.survival.inv.put(workshop::twist(&[stem(i), stem(i + 1)])));
    }
}
fn main() {
    let mut w = site();
    // The old implicit nodes were regenerated as banded chert. A v17
    // migration must preserve those dimensions even after another save.
    let mut old = archive::Archive::writer();
    old.version = 17;
    let mut eye = w.spawn;
    let mut time = 0.;
    old.scene(&mut w, &mut eye, &mut time).unwrap();
    let sum = archive::checksum(&old.out);
    old.out.extend_from_slice(&sum.to_le_bytes());
    assert!(archive::predates_logbook(&old.out));
    let mut migrated = site();
    archive::resume(&mut migrated, &mut eye, &mut time, &old.out).unwrap();
    let uniform = |w: &World| {
        let node = w.survival.nodes.iter().find(|n| n.item() == Item::Stone && n.tool == Item::Count).unwrap();
        let a = &node.objects[0];
        let expected = forage::grow(Item::Stone, a.id, 0, false, false);
        assert_eq!(a.milligrams(), expected.milligrams());
        assert_eq!(vertex_bytes(&a.shape.v), vertex_bytes(&expected.shape.v));
    };
    uniform(&migrated);
    let migrated = roundtrip(migrated, eye);
    uniform(&migrated);
    drop(migrated);
    drop(old);
    let e = w.spawn;
    let stones: Vec<_> =
        w.survival.nodes.iter().filter(|n| n.item() == Item::Stone && !valid_item(n.tool)).flat_map(|n| &n.objects).map(|a| a.length).collect();
    assert!(stones.iter().any(|&x| x < 0.05) && stones.iter().any(|&x| x > 0.16));
    assert!(w.forest.wood.iter().all(|b| b.shape.limbs.iter().any(|l| l.role == TreeRole::Foliage)));
    assert!(w.survival.inv.put(logbook::initial()));
    logbook::write(&mut w, e, "Workshop by the water");
    let mut gather = |kind, count, low, high| {
        let list: Vec<_> = w
            .survival
            .nodes
            .iter()
            .filter(|n| n.item() == kind && !valid_item(n.tool))
            .flat_map(|n| &n.objects)
            .filter(|a| a.length >= low && a.length <= high)
            .take(count)
            .map(|a| a.id)
            .collect();
        assert_eq!(list.len(), count);
        for &id in &list {
            let node = w.survival.nodes.iter_mut().find(|n| n.objects.iter().any(|a| a.id == id)).unwrap();
            let a = node.objects.remove(node.objects.iter().position(|a| a.id == id).unwrap());
            assert!(w.survival.inv.put(a));
        }
        list
    };
    let ids = gather(Item::Stone, 2, 0.115, 0.15);
    let wood = gather(Item::Stick, 1, 0.62, 0.73)[0];
    gather(Item::Fibre, 8, 0., 2.);
    Survival::restore_world(&mut w);
    let mut ui = Interface::default();
    ui.survival = true;
    ui.show(&mut w, -1);
    let target = cell(&w, ids[0]);
    drag(&mut w, &mut ui, e, ids[1], target);
    let [source, hammer] = ui.hands.stones;
    let original = w.survival.inv.find_id(source).unwrap();
    let expected = ui.hands.shapes[0].clone().unwrap();
    for (i, shape) in ui.hands.shapes.iter().enumerate() {
        let a = shape.as_ref().unwrap();
        assert_eq!(a.form, Form::HEADS[i]);
        assert!(a.milligrams() < original.milligrams());
        assert!(!ui.hands.shapes[..i].iter().flatten().any(|b| b.id == a.id));
    }
    let previews = ui.hands.shapes.clone();
    let before = w.housing.loose.len();
    ui.press(&mut w, e, center(field_ui::shape_button(0)), false, false, false, false);
    assert!(!ui.open && w.carving.active());
    for _ in 0..46 {
        Carving::advance(&mut w, e, 0.05);
    }
    let partial = w.carving.stone;
    assert_eq!(w.carving.passes, 1);
    Carving::stop(&mut w);
    w = roundtrip(w, e);
    assert_eq!(logbook::current(&w).unwrap().pages.as_ref().unwrap().notes.len(), 1);
    assert!(Carving::start(&mut w, partial, hammer, Form::Axe));
    for _ in 0..210 {
        Carving::advance(&mut w, e, 0.05);
    }
    assert!(!w.carving.active());
    let head = w.survival.inv.find_id(expected.id).unwrap();
    assert_eq!(vertex_bytes(&head.shape.v), vertex_bytes(&expected.shape.v));
    assert_eq!(original.milligrams(), head.milligrams() + stock_milligrams(&w.housing.loose[before..]));
    assert_eq!(w.housing.loose.len(), before + 6);
    ui.show(&mut w, -1);
    for _ in 0..4 {
        let f = w.survival.inv.of(Item::Fibre);
        assert!(ui.pair_in_hand(&mut w, &f[0], &f[1]));
    }
    let rope = w.survival.inv.find(Item::Cord).unwrap();
    let handle = w.survival.inv.find_id(wood).unwrap();
    for a in previews.iter().flatten() {
        let tool = hewn::handcraft::bind(&handle, a, &rope).unwrap();
        assert_eq!(tool.item, if a.form == Form::Point { Item::Arrow } else { Item::Assembly });
        assert_eq!(tool.milligrams(), handle.milligrams() + a.milligrams() + rope.milligrams());
    }
    for order in [[0, 1, 2], [0, 2, 1], [1, 2, 0], [1, 0, 2], [2, 0, 1], [2, 1, 0]] {
        let parts = [&rope, &head, &handle];
        assert!(ui.pair_in_hand(&mut w, parts[order[0]], parts[order[1]]));
        ui.add_part(&mut w, parts[order[2]]);
        let tool = ui.selected(&w).unwrap();
        assert_eq!(tool.form, Form::Axe, "{}", w.actions.message);
        assert!(Arc::ptr_eq(&tool.parts[1], &head));
        ui.unlash(&mut w);
    }
    let to = cell(&w, head.id);
    drag(&mut w, &mut ui, e, wood, to);
    drag(&mut w, &mut ui, e, rope.id, center(field_ui::MAT));
    assert!(joinery::axe(&w.survival.inv), "{}", w.actions.message);
    assert!(Interface::quick_use(&mut w, 1));
    assert!(w.actions.striking() && w.actions.edge.hard);
    ui.close();
    eprintln!("Bound axe from {} g stone, {} g head", original.grams, head.grams);
    let mut run = FieldRun::new(&mut w);
    let candidates: Vec<_> =
        run.w.forest.trees.iter().enumerate().filter(|(_, t)| t.shape.limbs[0].r0 < 0.15 && t.height > 3.8).map(|(i, _)| i as i32).collect();
    let tree = candidates.into_iter().find(|&i| run.aim_blow(i, 0)).unwrap();
    let origin = run.w.forest.trees[tree as usize].shape.tree_id;
    run.weaken(tree, 0).unwrap();
    run.settle(tree).unwrap();
    let i = w.forest.wood.iter().position(|b| b.shape.tree_id == origin && treeparts::measure(&b.shape).length > 1.3).unwrap();
    let mut frame = shaping::Frame::default();
    assert!(w.forest.pick(i as i32, &mut w.survival.inv, Some(&mut frame)));
    let trunk = w.survival.inv.hauled().unwrap();
    w.actions.haul.attach(&trunk, &frame, e.p);
    ui.make_site(&mut w, e, Form::Bench);
    assert!(w.housing.active, "{}", w.actions.message);
    let mut aim = e;
    aim.pitch = -0.83;
    Housing::update(&mut w, aim);
    assert!(w.housing.valid, "{}", w.housing.hint);
    assert!(Actions::build(&mut w, aim, false), "{}", w.actions.message);
    assert!(!w.housing.active);
    let bench = w.housing.structure.nodes[0].article();
    assert_eq!(bench.form, Form::Bench);
    eprintln!("Bench extents {:?}", shaping::bounds(&bench.shape).size());
    let dims = shaping::bounds(&bench.shape).size();
    assert!((1.1..1.6).contains(&dims.x) && (0.5..1.05).contains(&dims.y) && dims.z < 0.75);
    assert!(bench.shape.v.iter().all(|v| v.attrs & 255 != LEAF));
    assert!(contains_id(bench, trunk.id));
    assert!(joinery::nearby(&w, e));
    let j = &w.housing.structure.nodes[0];
    let mut view = e;
    view.look_at(j.pose.point(Y * (j.article().length * 0.49)));
    assert!(joinery::station(&w, view));
    if let Some(path) = std::env::var_os("HEWN_BENCH_SAVE") {
        archive::store(std::path::Path::new(&path), &archive::capture(&mut w, view, 0.).unwrap()).unwrap();
    }
    let restored = roundtrip(w, e);
    assert!(joinery::station(&restored, view));
    let mut w = restored;
    materials(&mut w, e, 1112, 1);
    ui.show(&mut w, -1);
    ui.at_bench(&mut w);
    ui.station_action(&mut w, e, 1);
    assert!(w.housing.active, "{}", w.actions.message);
    let panel = w.survival.inv.hauled().unwrap();
    assert_eq!(panel.form, Form::Board);
    let size = shaping::bounds(&panel.shape).size();
    eprintln!("Panel {size:?}, {} g", panel.grams);
    assert!(size.x > 0.16 && size.y > 1.68 && size.z < 0.1);
    w.housing.fit = Fit::Embed;
    aim.yaw += PI * 0.5;
    w.housing.tilt.y = -aim.yaw;
    Housing::update(&mut w, aim);
    assert!(w.housing.valid, "{}", w.housing.hint);
    assert!(Actions::build(&mut w, aim, false), "{}", w.actions.message);
    w.housing.toggle();
    materials(&mut w, e, 1113, 3);
    ui.show(&mut w, -1);
    ui.at_bench(&mut w);
    ui.station_action(&mut w, e, 2);
    assert!(w.housing.active, "{}", w.actions.message);
    let wall = &w.housing.structure.nodes[1];
    let edge = wall.pose.point(X * (size.x * 0.4));
    aim.look_at(edge);
    assert_eq!(w.housing.structure.aim(aim), 1);
    Housing::update(&mut w, aim);
    assert!(w.housing.valid, "{}", w.housing.hint);
    assert!(Actions::build(&mut w, aim, false), "{}", w.actions.message);
    assert!(w.housing.structure.nodes[2].hinge);
    let door = &w.housing.structure.nodes[2];
    aim.look_at(door.pose.point(X * 0.07));
    if let Some(path) = std::env::var_os("HEWN_WALL_SAVE") {
        archive::store(std::path::Path::new(&path), &archive::capture(&mut w, aim, 0.).unwrap()).unwrap();
    }
    assert!(w.housing.toggle_door(aim));
    assert!(w.housing.structure.nodes[2].open);
    w.housing.toggle();
    bundle(&mut w, 151, 2, 6, 2);
    ui.show(&mut w, -1);
    ui.at_bench(&mut w);
    ui.station_action(&mut w, e, 0);
    assert!(w.survival.inv.has(Item::Pack, 1), "{}", w.actions.message);
    assert!(w.survival.inv.capacity() > Inventory::HAND_CAPACITY);
    let mut wet = e;
    wet.p.y = w.ground(e.p.x, e.p.z) + 0.56;
    w.industry.hearth.p = wet.p - Y * 0.96;
    w.industry.hearth.lit = true;
    logbook::weather(&mut w, wet, 1.);
    w.industry.hearth = Default::default();
    let old = logbook::current(&w).unwrap();
    assert!(old.pages.as_ref().unwrap().scorched > 0.);
    bundle(&mut w, 152, 0, 4, 1);
    logbook::bind_book(&mut w);
    let fresh = logbook::current(&w).unwrap();
    assert_ne!(old.id, fresh.id);
    assert_eq!(fresh.wear, 0.);
    assert_eq!(fresh.pages.as_ref().unwrap().notes, old.pages.as_ref().unwrap().notes);
    for (i, kind) in [(3, Form::Wattle), (4, Form::Thatch)] {
        bundle(&mut w, 153 + i as u64, 2, 8, 1);
        ui.show(&mut w, -1);
        ui.at_bench(&mut w);
        ui.station_action(&mut w, e, i);
        assert!(w.housing.active, "{}", w.actions.message);
        let screen = w.survival.inv.hauled().unwrap();
        assert_eq!(screen.form, kind);
        assert_eq!(screen.milligrams(), stock_milligrams(&screen.parts));
        w.housing.toggle();
        assert!(Actions::set_down(&mut w, e));
    }
    let w = roundtrip(w, e);
    assert!(w.housing.structure.nodes[2].open);
    println!("Field carving, resuming, all binding orders, tree felling, bench placement and archive replay passed");
}
