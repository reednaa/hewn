use hewn::archive;
use hewn::exhibit::*;
use hewn::interface::*;
use std::sync::Arc;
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
    ui.bench.book = Some(Arc::new(starters()));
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
    let stick = bag.find(Item::Stick).unwrap();
    assert!(hearth.char_wood(bag, Some(stick)));
    let weight = |w: &World| {
        let h = &w.industry.hearth;
        1e-6 * (stock_milligrams(w.survival.inv.stock()) + stock_milligrams(&h.parts) + stock_milligrams(&h.charge)) as f64
            + h.bed.fuel() + h.bed.waiting[1] + h.bed.waiting[2] + h.bed.ore + h.bed.rock + h.bed.iron() + h.gone
    };
    assert!((weight(w) - 1e-6 * old_mass as f64).abs() < 1e-8);
    // One stick doesn't smelt anything. The rest of the coal is a gift.
    w.industry.hearth.bed.waiting[0] += 2.5;
    let heat = |w: &mut World| {
        for _ in 0..1800 {
            if w.industry.hearth.ready() { break; }
            // Look at the furnace alone, so that this doesn't take a quarter of an hour.
            let place = engine::embers::Place { air: w.air(w.industry.hearth.p), wind: 0.5, pull: 9.81, sees: 293. };
            w.industry.hearth.burn(&place, 1., 1.);
        }
        assert!(w.industry.hearth.ready(), "{}", w.industry.hearth.status());
    };
    heat(w);
    checkpoint(w, eye);
    let (hearth, bag) = (&mut w.industry.hearth, &mut w.survival.inv);
    hearth.tap(bag).unwrap();
    assert!((weight(w) - 2.5 - 1e-6 * old_mass as f64).abs() < 1e-8);
    let bag = &w.survival.inv;
    let mut iron = bag.find(Item::Stone).unwrap();
    // Nine tenths of the ore, which is iron by seven tenths.
    assert!((0.625..0.66).contains(&(iron.matter.iron as f64 / ore.matter.ore as f64)));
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
    Industry::advance(w, eye, 900.);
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
    heat(w);
    let (shop, bag) = (&mut w.industry, &mut w.survival.inv);
    shop.hearth.tap(bag).unwrap();
    let bar = bag.find_id(iron.id).unwrap();
    let hot = bar.matter.temperature;
    assert!(hot >= 850. && shop.cart.complete() && shop.cart.load(bag, Some(bar)));
    Industry::advance(w, eye, 1.);
    let cooled = hot - w.industry.cart.cargo.last().unwrap().matter.temperature;
    assert!(cooled > 0.5 && cooled < 60., "{cooled}");
    w.industry.cart.hitched = true;
    for _ in 0..10 { Cart::shift(w, eye, 0.05); }
    assert!(w.industry.cart.spin.iter().all(|&s| s != 0.));
    checkpoint(w, eye);
}
fn live_estimates() {
    use std::time::{Duration, Instant};
    let mut world = landscape();
    let mut f = FieldRun::new(&mut world);
    f.first_tools().unwrap();
    f.equip(Item::Axe).unwrap();
    f.eye = f.quarry();
    for target in [Impact::Rock, Impact::Tree, Impact::Soil] {
        if target == Impact::Tree {
            f.face_tree(false).unwrap();
        }
        if target == Impact::Soil {
            f.equip(Item::Count).unwrap();
            f.w.tool.equipped = true;
            let z = 3.45;
            let x = f.w.path(z);
            f.eye = Eye::new(v3(x, f.w.height(x, z) + 1.58, z), 0., -1.02);
        }
        let eye = f.eye;
        let w = &mut *f.w;
        let before = archive::capture(w, eye, 1.).unwrap();
        let draw = |w: &mut World, eye| {
            AimCache::draw(w, eye, 1. / 60.);
            w.aim.marks.v.iter().filter(|v| v.attrs == RELEASE_PATCH).count()
        };
        for _ in 0..6 {
            assert_eq!(draw(w, eye), 0);
        }
        assert!(w.aim.marks.v.iter().any(|v| v.attrs == CONTACT_LINE));
        assert!(w.aim.estimate.contact.surface == target);
        assert_eq!(draw(w, eye), 0);
        let mut largest = draw(w, eye);
        let now = Instant::now();
        let mut batches = 0;
        // The worker has a budget of wall-clock time. On a busy computer it can
        // run out before any work is done. Aim again, as a player would.
        let mut idle = 0;
        while w.aim.refining() || largest == 0 {
            assert!(now.elapsed() < Duration::from_secs(5));
            let n = draw(w, eye);
            idle = if w.aim.refining() { 0 } else { idle + 1 };
            if idle > 12 && n == 0 {
                w.aim = AimCache::default();
                idle = 0;
            }
            if n > largest {
                largest = n;
                batches += 1;
            }
            assert!(n <= 3 * 768 && n % 3 == 0);
            assert!(w.aim.marks.v.iter().all(|v| treeparts::finite(v.pos())));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(largest > 0);
        let hit = w.aim.estimate.contact.clone();
        let samples: Vec<_> = w
            .aim
            .marks
            .v
            .chunks_exact(3)
            .filter(|t| t[0].attrs == RELEASE_PATCH)
            .map(|t| {
                let [a, b, c] = [0, 1, 2].map(|k| t[k].pos());
                (a + b + c) / 3. - face(a, b, c) * 0.0007
            })
            .collect();
        let timer = Instant::now();
        for _ in 0..100 {
            assert_eq!(draw(w, eye), largest);
        }
        let cached = timer.elapsed() / 100;
        assert!(before == archive::capture(w, eye, 1.).unwrap());
        assert_eq!(draw(w, Eye { pitch: 1.15, ..eye }), 0);
        // Restart and cancel a live request. A late reply cannot repaint it.
        for _ in 0..8 {
            draw(w, eye);
        }
        w.actions.estimates = false;
        assert_eq!(draw(w, eye), 0);
        assert!(w.aim.marks.v.is_empty());
        w.actions.estimates = true;
        let matched = match target {
            Impact::Rock => {
                f.chop().unwrap();
                let r = &mut f.w.stone_damage.rocks[0];
                samples.iter().filter(|&&p| r.removed.binary_search(&r.grid.at(p)).is_ok()).count()
            }
            Impact::Tree => {
                let tree = &w.forest.trees[hit.tree as usize].shape;
                let uid = tree.limbs[wood::selected_limb(tree, hit.face) as usize].uid;
                f.chop().unwrap();
                let tree = &f.w.forest.trees[hit.tree as usize].shape;
                let g = tree.grids.iter().find(|g| g.uid == uid).unwrap();
                samples.iter().filter(|&&p| g.removed(g.at(p))).count()
            }
            Impact::Soil => {
                assert!(w.tool.start(&w.bed, eye));
                f.wait(0.74);
                let b = &f.w.bed;
                samples.iter().filter(|p| b.cells[b.at(p.xz()) as usize].offset() < 0.).count()
            }
            _ => unreachable!(),
        };
        println!("{target:?} preview, {batches} updates, cached draw {cached:?}, {matched}/{} surface samples removed.", samples.len());
        assert!(matched * 10 >= samples.len() * 9);
    }
}

fn main() {
    live_estimates();
    packing();
    outline();
    industry();
    println!("Physical pack, aimed extraction, bloomery, ironwork, cart and reload passed.");
}
