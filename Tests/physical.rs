use hewn::archive;
use hewn::exhibit::*;
use hewn::interface::*;
use std::{cell::RefCell, rc::Rc, sync::Arc};
use hewn::workbench::work::*;

fn landscape() -> Box<World> {
    let mut p = Box::new(World::new());
    p.style = BedStyle::Joined;
    p.build(None).unwrap();
    p
}
fn checkpoint(w: &mut World, mut eye: Eye) {
    let bytes = archive::capture(w, eye, 1.).unwrap();
    let mut copy = landscape();
    let mut time = 0.;
    archive::resume(&mut copy, &mut eye, &mut time, &bytes).unwrap();
    assert!(archive::capture(&mut copy, eye, time).unwrap() == bytes);
}
fn packing() {
    let mut piece = Artifact { id: 123, item: Item::Assembly, grams: 200, ..Default::default() };
    piece.shape.block(V3::ZERO, v3(0.02, 0.32, 0.02), 0x654321, TIMBER);
    piece.shape.block(Y * 0.28, v3(0.21, 0.044, 0.034), 0x888888, STONE);
    let piece = Arc::new(piece);
    let mut bag = Inventory::default();
    assert!(bag.put(piece.clone()));
    let layout = &mut bag.pockets.packing;
    let first = layout.find(piece.id).unwrap().clone();
    assert!(first.shape.cells.len() < (first.shape.w * first.shape.h) as usize);
    assert!(layout.rotate(&piece) && layout.find(piece.id).unwrap().shape.w == first.shape.h);
    assert!(!layout.shift(&piece, layout.rows * layout.cols - 1, 0));
    let mut stack = PackingLayout::default();
    let fibre = |id| Arc::new(Artifact { id, item: Item::Fibre, diameter: 0.01, length: 0.8, ..(*piece).clone() });
    for i in 1..=34 { assert!(stack.shift(&fibre(i), 0, 0)); }
    assert!(stack.occupied(0, 0) == 238 && stack.top(0) == 34);
    assert!(!stack.shift(&fibre(35), 0, 0) && stack.occupied(0, 0) == 238);
    assert!(stack.shift(&fibre(35), 2, 1));
}
fn outline() {
    let mut w = Box::new(World::new());
    // The entire first surface is narrower than the tool's contact patch.
    for width in [0.004, 0.10] {
        w.props = Mesh::default();
        w.props.block(-Y * 0.01, v3(width, 0.01, width), 0x888888, STONE);
        let World { rock_index, props, .. } = &mut *w;
        rock_index.build(props, 0, false);
        let mut aim = ImpactEstimate::default();
        aim.contact.surface = Impact::Rock;
        aim.contact.face = 0;
        aim.contact.energy = 2.;
        aim.contact.normal = Y;
        aim.contact.point = V3::ZERO;
        aim.along = X;
        aim.across = Z;
        aim.major = 0.02;
        aim.minor = 0.01;
        aim.spread = 0.025;
        aim.project(&*w);
        let mut ink = Mesh::default();
        aim.draw(&mut ink);
        assert!(ink.v.iter().all(|v| v.x.abs() < width + 0.002 && v.z.abs() < width + 0.002));
        let count = |line| ink.v.iter().filter(|v| v.attrs == line).count();
        let (solid, dashed) = (count(CONTACT_LINE), count(DAMAGE_LINE));
        assert!(solid > 0);
        assert!(if width > 0.05 { dashed > 0 && dashed < solid } else { dashed == 0 });
    }
}
fn extract_ore(w: &mut World, mount: &ArtifactRef) -> ArtifactRef {
    assert!(Interface::equip(w, Some(mount)));
    assert!(Actions::turn_face(w, 1) && w.actions.quarter == 1);
    for _ in 0..4 {
        for id in 0..w.survival.nodes.len() as i32 {
            let n = &w.survival.nodes[id as usize];
            if !w.survival.active(id) || !valid_item(n.tool) || n.objects[0].matter.ore == 0 { continue; }
            let at = n.p.xz();
            for i in 0..16 {
                let p = at + radial(i as f32 * PI / 8.).xz() * 0.62;
                let mut eye = Eye::at(up(p, w.floor(p) + 1.13));
                eye.look_at(w.survival.focus(id));
                let hit = ImpactEstimate::predict(w, eye, false).contact;
                if hit.surface != Impact::Source || hit.source != id { continue; }
                let obj = w.survival.contact(id, hit.face).object;
                let load = EdgeContact::new(&w.actions.edge, &hit, w.actions.held);
                let Some(obj) = obj.filter(|o| load.normal >= o.grams as f32 * 0.006 && load.pressure > 1.5e6) else { continue };
                let before = archive::capture(w, eye, 1.).unwrap();
                let mut lines = Mesh::default();
                ImpactEstimate::predict(w, eye, true).draw(&mut lines);
                assert!(!lines.v.is_empty() && lines.v[0].attrs == CONTACT_LINE);
                assert!(archive::capture(w, eye, 1.).unwrap() == before);
                assert!(Actions::use_(w, eye));
                Actions::release_use(w, eye);
                for _ in 0..68 { w.step(eye, 1. / 120.); }
                if let Some(piece) = w.survival.inv.find_id(obj.id) {
                    assert!(piece.matter.ore == obj.matter.ore);
                    assert!(Actions::equip(w, Item::Count));
                    return piece;
                }
            }
        }
        assert!(Actions::turn_face(w, 1));
    }
    panic!("No reachable ore contact")
}
fn industry() {
    let mut world = landscape();
    let mut route = FieldRun::new(&mut world);
    route.start().unwrap();
    let mut eye = route.building_view();
    let mut ui = Interface::default();
    ui.bench.book = Some(Rc::new(RefCell::new(starters())));
    {
        let w = &mut *route.w;
        ui.show(w, -1);
        let stones = w.survival.inv.of(Item::Stone);
        ui.combine(w, stones.last().unwrap().clone(), stones[0].clone());
        assert!(ui.bench.cursor.op == Op::Strike && ui.bench.b == stones.last().unwrap().id);
        ui.apply(w, eye, false);
        let edge = w.survival.inv.find_id(ui.bench.a).unwrap();
        assert!(!Arc::ptr_eq(&edge, &stones[0]));
        let fibres = w.survival.inv.of(Item::Fibre);
        ui.combine(w, fibres[1].clone(), fibres[0].clone());
        ui.apply(w, eye, false);
        assert!(w.survival.inv.has(Item::Cord, 1));
        let handle = w.survival.inv.find(Item::Stick).unwrap();
        ui.combine(w, handle, edge.clone());
        ui.apply(w, eye, false);
        let mount = w.survival.inv.find_id(ui.bench.a).unwrap();
        assert!(mount.item == Item::Assembly && Arc::ptr_eq(&mount.parts[1], &edge));
        ui.close();
    }
    let mount = route.w.survival.inv.find_id(ui.bench.a).unwrap();
    let ore = extract_ore(route.w, &mount);
    checkpoint(route.w, eye);
    route.collect(Item::Stone, 5, Item::Count).unwrap();
    route.craft(Item::Cord, 1).unwrap();
    let old_mass = stock_milligrams(route.w.survival.inv.stock());
    let fit = |w: &mut World, eye: Eye, wagon: bool, obj: &ArtifactRef| {
        let message = Industry::act(w, eye, wagon, 0, Some(obj.clone()));
        assert!(w.survival.inv.find_id(obj.id).is_none(), "{message}");
    };
    let w = &mut *route.w;
    for kind in Bloomery::BILL {
        let hearth = &w.industry.hearth;
        let part = w.survival.inv.of(kind).into_iter().find(|a| a.matter.ore == 0 && Bloomery::accepts(hearth.parts.len(), a)).unwrap();
        fit(w, eye, false, &part);
    }
    let (hearth, bag) = (&mut w.industry.hearth, &mut w.survival.inv);
    assert!(hearth.complete());
    assert!(hearth.feed(bag, Some(ore.clone())));
    assert!(!hearth.pump());
    let stick = bag.find(Item::Stick).unwrap();
    assert!(hearth.char_wood(bag, Some(stick)));
    let heat = |hearth: &mut Bloomery| {
        for _ in 0..30 { if hearth.ready() { break; } assert!(hearth.pump()); }
        assert!(hearth.ready());
    };
    heat(hearth);
    checkpoint(w, eye);
    let (hearth, bag) = (&mut w.industry.hearth, &mut w.survival.inv);
    assert!(hearth.tap(bag));
    assert!(old_mass == stock_milligrams(bag.stock()) + stock_milligrams(&hearth.parts) + hearth.fuel + hearth.exhaust);
    let mut iron = bag.find(Item::Stone).unwrap();
    assert!(iron.matter.iron == ore.matter.ore * 63 / 100);
    let stone = bag.of(Item::Stone).into_iter().filter(|a| a.matter.slag == 0 && a.matter.iron == 0).max_by_key(|a| a.grams).unwrap();
    let volume = shaping::volume_estimate(&iron.shape);
    for op in [Op::Strike, Op::Split, Op::Scrape, Op::Grind] {
        let step = Step { op, at: Z * 0.45, effort: 32., ..Default::default() };
        let action = perform(w, eye, &step, iron.id, stone.id, false, &[]);
        assert!(action.complete && action.id != iron.id, "Forging {} failed {}", forging_verb(op), action.message);
        let result = w.survival.inv.find_id(action.id).unwrap();
        assert!(result.matter.temperature < iron.matter.temperature && result.milligrams() == iron.milligrams());
        assert!((shaping::volume_estimate(&result.shape) / volume - 1.).abs() < 0.001);
        iron = result;
    }
    let plan = w.notebook.learn(iron.id);
    assert!(plan.len() == 4 && !plan[0].target.fits(&stone));
    checkpoint(w, eye);
    Industry::advance(w, eye, 100.);
    let cold = w.survival.inv.find_id(iron.id).unwrap();
    assert!(!shape(&cold, Some(&stone), &Step { op: Op::Strike, ..Default::default() }).ok());
    route.collect(Item::Stick, 4, Item::Count).unwrap();
    route.collect(Item::Fibre, 4, Item::Count).unwrap();
    route.craft(Item::Cord, 2).unwrap();
    eye.yaw = PI * 0.5;
    let w = &mut *route.w;
    for kind in Cart::BILL {
        let part = w.survival.inv.find(kind).unwrap();
        fit(w, eye, true, &part);
    }
    let (shop, bag) = (&mut w.industry, &mut w.survival.inv);
    let cold = bag.find_id(iron.id).unwrap();
    assert!(shop.hearth.feed(bag, Some(cold)));
    heat(&mut shop.hearth);
    assert!(shop.hearth.tap(bag));
    let bar = bag.find_id(iron.id).unwrap();
    let hot = bar.matter.temperature;
    assert!(hot >= 850. && shop.cart.complete() && shop.cart.load(bag, Some(bar)));
    Industry::advance(w, eye, 1.);
    assert!(w.industry.cart.cargo.last().unwrap().matter.temperature == hot - 8.);
    w.industry.cart.hitched = true;
    for _ in 0..10 { Cart::shift(w, eye, 0.05); }
    assert!(w.industry.cart.spin.iter().all(|&s| s != 0.));
    checkpoint(w, eye);
}
fn main() {
    packing();
    outline();
    industry();
    println!("Physical pack, aimed extraction, bloomery, ironwork, cart and reload passed.");
}
