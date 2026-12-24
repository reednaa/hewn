//! Play the early game with the hands of a player and report what it costs.
//! The run can see where things are. Every blow, pickup, carving pass and
//! fitted panel goes through the same calls as the keyboard.
use hewn::field_run::*;
use hewn::handcraft::{self, Carving};
use hewn::interface::Interface;
use hewn::{industry::Bloomery, joinery};

fn world(seed: u64) -> Box<World> {
    let mut w = Box::new(World::new());
    w.generate(seed);
    w.build(None).unwrap();
    w
}
fn flax(w: &mut World, id: u64, cords: u32) {
    for k in 0..cords {
        let f = |i: u32| forage::grow(Item::Fibre, specimen_id(id, 2 * k + i), 0, false, false);
        assert!(w.survival.inv.put(workshop::twist(&[f(0), f(1)])), "room for cord");
    }
}
fn survey(w: &World) {
    let near = |p: V3| distance(p.xz(), w.spawn.p.xz());
    let mut loose: Vec<(f32, i32)> = vec![];
    let (mut ore, mut iron) = (vec![], 0i64);
    for n in &w.survival.nodes {
        for a in &n.objects {
            if a.item != Item::Stone { continue; }
            if a.matter.ore > 0 { ore.push(near(n.p)); iron += a.matter.ore * 63 / 100; }
            else if !valid_item(n.tool) { loose.push((near(n.p), a.grams)); }
        }
    }
    ore.sort_by(f32::total_cmp);
    let count = |g: i32, r: f32| loose.iter().filter(|s| s.1 >= g && s.0 < r).count();
    println!("  loose stones within 40 m: {} over 100 g, {} over 1 kg, {} over 3 kg", count(100, 40.), count(1000, 40.), count(3000, 40.));
    println!("  ore nodules: {} in the valley, nearest {:?} m, {:.1} kg of iron in all", ore.len(),
        ore.iter().take(3).map(|d| d.round()).collect::<Vec<_>>(), iron as f32 * 1e-6);
}
/// The best tool a player could carve from stones lying within `reach` metres.
fn make_tool(w: &mut World, form: Form, reach: f32, limit: i32) -> Option<ArtifactRef> {
    let at = w.spawn.p.xz();
    let stone = w.survival.nodes.iter().filter(|n| !valid_item(n.tool) && distance(n.p.xz(), at) < reach).flat_map(|n| &n.objects)
        .filter(|a| a.item == Item::Stone && a.grams <= limit && handcraft::preview(a, form).is_some()).max_by_key(|a| a.grams)?.clone();
    let head = handcraft::preview(&stone, form)?;
    arm(w, &head)
}
fn arm(w: &mut World, head: &ArtifactRef) -> Option<ArtifactRef> {
    let handle = (0..40u32).map(|i| forage::grow(Item::Stick, specimen_id(head.id, 900 + i), 0, false, false))
        .filter(|a| handcraft::handle(a)).max_by(|a, b| a.diameter.total_cmp(&b.diameter))?;
    let f = |i: u32| forage::grow(Item::Fibre, specimen_id(head.id, 990 + i), 0, false, false);
    let tool = match handcraft::bind(&handle, head, &workshop::twist(&[f(0), f(1)])) {
        Ok(t) => t,
        Err(why) => { println!("  cannot bind a {} g head: {why}", head.grams); return None; }
    };
    if !w.survival.inv.put(tool.clone()) { println!("  no room for a {} g tool", tool.grams); return None; }
    w.survival.inv.prefer(tool.id);
    Interface::equip(w, Some(&tool)).then_some(tool)
}
/// Distance from a point on a rock to where its face turns away.
fn setback(w: &World, h: &WoodImpact) -> f32 {
    let f = shaping::along(h.point, h.normal);
    for step in 1..16 {
        let r = step as f32 * 0.012;
        for k in 0..16 {
            let q = f.point(radial(TAU * k as f32 / 16.) * r);
            if !w.rock_index.trace(&w.props, q + h.normal * 0.03, q - h.normal * (0.03 + 0.5 * r), &mut { V3::ZERO }) { return r; }
        }
    }
    0.2
}
/// Stand by a boulder and look for a square blow about `back` from an edge.
fn aim(run: &FieldRun, back: std::ops::Range<f32>, skip: usize) -> Option<Eye> {
    let w = &*run.w;
    let mut found: Vec<(f32, Eye)> = vec![];
    let mut sites: Vec<V3> = w.props.v.iter().step_by(48).filter(|v| v.attrs & 255 == STONE).map(|v| v.pos()).collect();
    sites.sort_by(|a, b| distance(*a, w.spawn.p).total_cmp(&distance(*b, w.spawn.p)));
    for q in sites.into_iter().skip(skip * 40).take(240) {
        if q.y < w.ground(q.x, q.z) + 0.12 { continue; }
        for k in 0..12 {
            let p = q.xz() + radial(k as f32 * TAU / 12.).xz() * 0.95;
            if distance(w.constrain(p, p, 0.), p) > 0.02 { continue; }
            for height in [1.58, 1.13] {
                let mut e = Eye::at(up(p, w.floor(p) + height));
                e.look_at(q);
                let h = run.forecast(e);
                if h.surface != Impact::Rock || h.material != STONE { continue; }
                let load = h.energy * sq(dot(unit(h.motion), h.normal));
                if load < 12. || !back.contains(&setback(w, &h)) { continue; }
                found.push((load, e));
            }
        }
        if found.len() > 12 { break; }
    }
    found.into_iter().max_by(|a, b| a.0.total_cmp(&b.0)).map(|f| f.1)
}
/// Swing at one place. Returns the largest piece on the ground.
fn chip(w: &mut World, name: &str, back: std::ops::Range<f32>, blows: i32) -> Option<ArtifactRef> {
    let mut run = FieldRun::new(w);
    let Some(eye) = aim(&run, back.clone(), 0) else { println!("  {name}: no reachable face {back:?} m from an edge"); return None };
    run.eye = eye;
    let h = run.forecast(eye);
    let load = EdgeContact::new(&run.w.actions.edge, &h, run.w.actions.held);
    println!("  {name}: {:.0} J at {:.1} m/s, {:.0} J square, {:.0} mm² contact, {:.0} mm from the edge", h.energy, length(h.motion), load.normal,
        load.area * 1e6, setback(run.w, &h) * 1000.);
    let mut best = 0;
    for blow in 1..=blows {
        if !valid_item(run.w.actions.held) { println!("    blow {blow}: the tool came apart"); break; }
        let old: i64 = run.w.stone_damage.rocks.iter().map(|r| r.milligrams).sum();
        if run.chop().is_err() { println!("    blow {blow}: {}", run.w.actions.message); break; }
        let mut waited = 0;
        while run.w.stone_damage.rocks.iter().any(|r| r.propagating()) && waited < 40 { run.wait(0.25); waited += 1; }
        let gone = run.w.stone_damage.rocks.iter().map(|r| r.milligrams).sum::<i64>() - old;
        let largest = run.w.forest.debris.chips.iter().filter(|c| c.mineral).map(|c| c.milligrams).max().unwrap_or(0);
        if largest > best || blow == blows { println!("    blow {blow}: {:.1} g loose, largest piece {:.1} g, split took {:.2} s", gone as f32 * 1e-3, largest as f32 * 1e-3, waited as f32 * 0.25); }
        best = max(best, largest);
        if best > 400_000 { break; }
    }
    run.wait(3.);
    let c = run.w.forest.debris.chips.iter().filter(|c| c.mineral && c.settled).max_by_key(|c| c.milligrams)?;
    if c.milligrams < 20_000 { return None; }
    let q = c.pose.point(shaping::bounds(&c.shape).mid());
    let mg = c.milligrams;
    Actions::equip(run.w, Item::Count);
    // Lay the tool down if both do not fit in the hands.
    let tool = run.w.survival.inv.find(Item::Assembly).filter(|t| mg as i64 / 1000 + t.grams as i64 > 7900);
    if let Some(t) = &tool { println!("    laid the {} g tool down to lift {} g", t.grams, mg / 1000); run.w.survival.inv.take_id(t.id); }
    for k in 0..24 {
        let p = q.xz() + radial(k as f32 * TAU / 24.).xz() * 0.9;
        let mut e = Eye::at(up(p, run.w.floor(p) + 1.4));
        e.look_at(q);
        if Actions::recover_chip(run.w, e, true) {
            let a = run.w.survival.inv.stock().iter().find(|a| a.milligrams() == mg as i64)?.clone();
            println!("    picked up {} g, {:.0} x {:.0} mm, {} triangles", a.grams, a.length * 1000., a.diameter * 1000., a.shape.v.len() / 3);
            return Some(a);
        }
    }
    println!("    could not pick it up: {}", run.w.actions.message);
    None
}
fn carve(w: &mut World, blank: &ArtifactRef, form: Form) -> Option<ArtifactRef> {
    if handcraft::preview(blank, form).is_none() { println!("  the slab is refused as a {}", form.label()); return None; }
    let hammer = w.survival.nodes.iter().flat_map(|n| &n.objects).find(|a| a.item == Item::Stone && (200..900).contains(&a.grams))?.clone();
    if !w.survival.inv.put(hammer.clone()) { println!("  no room for a hammerstone"); return None; }
    let eye = w.spawn;
    if !Carving::start(w, blank.id, hammer.id, form) { println!("  {}", w.actions.message); return None; }
    let mut t = 0;
    while w.carving.active() && t < 400 { Carving::advance(w, eye, 0.05); t += 1; }
    w.survival.inv.take_id(hammer.id);
    let head = w.survival.inv.stock().iter().find(|a| a.form == form && a.item == Item::Stone)?.clone();
    let size = shaping::bounds(&head.shape).size();
    println!("  carved a {} g {} head, {:.0} x {:.0} x {:.0} mm, in {:.0} s", head.grams, form.label(), size.x * 1000., size.y * 1000., size.z * 1000., t as f32 * 0.05);
    Some(head)
}
fn stone(seed: u64, dig: bool) {
    let mut w = world(seed);
    survey(&w);
    let w = &mut *w;
    if dig {
        for (form, name) in [(Form::Axe, "axe"), (Form::Pick, "pick")] {
            if make_tool(w, form, 40., 3000).is_none() { println!("  no {name} blank within 40 m"); continue; }
            chip(w, name, 0.02..0.09, 8);
            w.survival.inv = Default::default();
        }
        return;
    }
    let Some(tool) = make_tool(w, Form::Hammer, 40., 3500) else { println!("  no hammer blank within 40 m"); return };
    println!("  hammer of {} g", tool.grams);
    let slab = chip(w, "hammer, thick flake", 0.08..0.13, 14);
    w.survival.inv.take_id(tool.id);
    let Some(slab) = slab else { println!("  RESULT: no large slab"); return };
    let clock = std::time::Instant::now();
    let shapes = Form::HEADS.map(|f| handcraft::preview(&slab, f).is_some());
    println!("  carving menu: {shapes:?} in {:.0} ms", clock.elapsed().as_secs_f32() * 1000.);
    let Some(head) = carve(w, &slab, Form::Pick) else { return };
    println!("  head has {} triangles", head.shape.v.len() / 3);
    w.survival.inv = Default::default();
    if let Some(pick) = arm(w, &head) {
        println!("  RESULT: {} g pick, {:.0} mm head, binding holds {:.0} J", pick.grams, longest(&head) * 1000., pick.joint_limit);
        chip(w, "large pick", 0.03..0.10, 12);
    }
}
fn house(seed: u64) {
    let mut w = world(seed);
    let w = &mut *w;
    let e = w.spawn;
    make_tool(w, Form::Axe, 60., 3000).expect("axe");
    let mut run = FieldRun::new(w);
    let mut felled = vec![];
    let ids: Vec<_> = (0..run.w.forest.trees.len() as i32).filter(|&i| { let t = &run.w.forest.trees[i as usize]; (0.06..0.15).contains(&t.shape.limbs[0].r0) && t.height > 3.6 }).collect();
    for i in ids {
        if felled.len() == 2 { break; }
        if !run.aim_blow(i, 0) { continue; }
        let mut blows = 0;
        while blows < 60 && !run.w.forest.trees[i as usize].falling() && !run.w.forest.trees[i as usize].cut.felled {
            if !run.aim_blow(i, blows) || run.chop().is_err() { break; }
            blows += 1;
        }
        let t = &run.w.forest.trees[i as usize];
        if !(t.falling() || t.cut.felled) { println!("  tree {i}: still standing after {blows} blows, {}", run.w.actions.message); continue; }
        println!("  tree {i}: {:.0} cm at the foot, {:.1} m tall, {blows} blows", t.shape.limbs[0].r0 * 200., t.height);
        let _ = run.settle(i);
        felled.push(run.w.forest.trees[i as usize].shape.tree_id);
    }
    for id in felled {
        let Some(k) = w.forest.wood.iter().position(|b| b.shape.tree_id == id && treeparts::measure(&b.shape).length > 2.) else { continue };
        let mut lengths = 0;
        let mut k = Some(k);
        while let Some(i) = k {
            let mut frame = shaping::Frame::default();
            if !w.forest.pick(i as i32, &mut w.survival.inv, Some(&mut frame)) { println!("  {}", w.forest.feedback); break; }
            let log = w.survival.inv.hauled().unwrap();
            w.actions.haul.attach(&log, &frame, e.p);
            flax(w, id ^ lengths as u64, 2);
            let mut ui = Interface { survival: true, focus: log.id, ..Default::default() };
            let form = if lengths == 0 { Form::Door } else { Form::Board };
            ui.make_site(w, e, form);
            let Some(panel) = w.survival.inv.hauled().filter(|a| a.form == form) else { println!("    {}: {}", form.label(), w.actions.message); break };
            let size = shaping::bounds(&panel.shape).size();
            println!("    {} from a {:.1} m, {:.0} cm log: {:.2} m wide, {:.2} m tall, {} kg of {} kg", form.label(), log.length, log.diameter * 100., size.x, size.y, panel.grams / 1000, log.grams / 1000);
            lengths += 1;
            if w.housing.active { w.housing.toggle(); }
            w.survival.inv.release_haul(&mut Stock::new());
            while w.survival.inv.take_id(w.survival.inv.find(Item::Cord).map_or(0, |c| c.id)).is_some() {}
            k = w.forest.wood.iter().position(|b| b.shape.tree_id == id && b.shape.limbs.first().is_some_and(|l| l.role == TreeRole::Trunk) && treeparts::measure(&b.shape).length > 1.7);
            if lengths > 4 { break; }
        }
    }
    let _ = joinery::axe(&w.survival.inv);
}
fn iron() {
    let id = 0x19;
    let ore = |i: u32| {
        let mut a = forage::grow(Item::Stone, specimen_id(id, i), 0, true, false);
        let m = std::sync::Arc::make_mut(&mut a);
        m.matter.ore = m.milligrams() * 6 / 10;
        a
    };
    for n in [1u32, 2, 4] {
        let mut bag = Inventory::default();
        let mut b = Bloomery::default();
        for i in 0..5 { let a = if i < 3 { forage::grow(Item::Stone, specimen_id(id, 50 + i), 0, false, false) } else { forage::grow(Item::Stick, specimen_id(id, 60 + i), 0, false, false) }; b.parts.push(a); }
        let mut sticks = 0;
        let mut minutes = 0.;
        let place = engine::embers::Place { air: engine::gas::State::of(engine::medium::Medium::EARTH, 293.), wind: 0.5, pull: 9.81, sees: 293. };
        for i in 0..n { let a = ore(i); assert!(bag.put(a.clone())); assert!(b.feed(&mut bag, Some(a))); }
        // A full shaft smelts much faster than one that is fed stick by stick.
        while !b.ready() && minutes < 60. {
            while b.fuel() < 1_000_000 { let s = forage::grow(Item::Stick, specimen_id(id, 1000 + sticks), 1, false, false); assert!(bag.put(s.clone())); b.char_wood(&mut bag, Some(s)); sticks += 1; }
            b.burn(&place, 1., 1.); minutes += 1. / 60.;
        }
        let ok = b.tap(&mut bag).is_ok();
        let lump = bag.stock().iter().find(|a| a.matter.iron > 0).cloned();
        println!("  {n} nodules: {sticks} sticks, {minutes:.1} min at the bellows, tapped {ok}, {} g of iron", lump.as_ref().map_or(0, |a| a.grams));
        if let Some(a) = &lump && n == 2 { forge(a); }
        if let Some(a) = lump { for form in Form::HEADS { print!("    {}: {}", form.label(), if handcraft::preview(&a, form).is_some() { "yes" } else { "no" }); } println!(); }
    }
}
/// Hammer hot iron into a pick and try it on the same rock as a stone one.
fn forge(iron: &ArtifactRef) {
    let mut w = world(7);
    let w = &mut *w;
    if !w.survival.inv.put(iron.clone()) { return; }
    let Some(head) = carve(w, iron, Form::Pick) else { return };
    println!("    iron before {} mg, after {} mg, at {:.0} °C", iron.milligrams(), head.milligrams(), head.matter.temperature);
    let mut cold = (*head).clone();
    cold.matter.temperature = 20.;
    w.survival.inv = Default::default();
    if arm(w, &std::sync::Arc::new(cold)).is_some() { chip(w, "iron pick", 0.03..0.09, 8); }
}
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let stage = args.first().map_or("stone", |s| s.as_str());
    let seed = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(7);
    let began = std::time::Instant::now();
    println!("{stage}, seed {seed}");
    match stage { "stone" => stone(seed, false), "dig" => stone(seed, true), "house" => house(seed), _ => iron() }
    println!("  ({:.1} s)", began.elapsed().as_secs_f32());
}
fn longest(a: &Artifact) -> f32 { let s = shaping::bounds(&a.shape).size(); s.x.max(s.y).max(s.z) }
