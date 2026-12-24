//! Smelting, reheating and cooling in the game's own world.
use engine::embers;
use engine::gas;
use engine::medium::Medium;
use hewn::handcraft;
use hewn::heat::{self, Around};
use hewn::human::anatomy::*;
use hewn::industry::Bloomery;
use hewn::world::*;
use std::sync::Arc;

fn site() -> Box<World> {
    let mut w = Box::<World>::default();
    w.generate(7);
    w.build(None).unwrap();
    w
}
fn grown(kind: Item, id: u32) -> ArtifactRef { forage::grow(kind, specimen_id(0x88, id), 0, false, false) }
/// A nodule with this share of ore in it.
fn nodule(id: u32, grams: i64, share: i64) -> ArtifactRef {
    let mut a = (*forage::grow(Item::Stone, specimen_id(0x89, id), 0, true, false)).clone();
    a.set_mass(grams * 1000);
    a.matter.ore = grams * 10 * share;
    Arc::new(a)
}
fn charcoal(id: u64, grams: i64) -> ArtifactRef {
    let mut a = (*Bloomery::lump(id, grams * 1000, 20., false)).clone();
    a.matter = Composition { carbon: grams * 1000, ..Default::default() };
    Arc::new(a)
}
fn built() -> Bloomery {
    let mut b = Bloomery::default();
    for (i, kind) in Bloomery::BILL.into_iter().enumerate() {
        let a = (0..200).map(|k| if kind == Item::Cord { workshop::twist(&[grown(Item::Fibre, 9000 + 2 * k), grown(Item::Fibre, 9001 + 2 * k)]) } else { grown(kind, 1000 * i as u32 + k) })
            .find(|a| Bloomery::accepts(i, a)).unwrap();
        b.parts.push(a);
    }
    b
}
fn calm() -> embers::Place { embers::Place { air: gas::State::of(Medium::EARTH, 293.), wind: 0.5, pull: 9.81, sees: 293. } }
/// Everything that the furnace holds or let go, in milligrams.
fn weight(b: &Bloomery) -> f64 {
    let f = &b.bed;
    stock_milligrams(&b.charge) as f64 + 1e6 * (f.fuel() + f.waiting[1] + f.waiting[2] + f.ore + f.rock + f.iron() + b.gone)
}
fn blown(b: &mut Bloomery, done: impl Fn(&Bloomery) -> bool, limit: f64) -> f64 {
    let mut t = 0.;
    while t < limit && !done(b) { b.burn(&calm(), 1., 1.); t += 1.; }
    t
}

fn smelting() {
    println!("Smelting");
    for (kg, coal) in [(1i64, 1500i64), (2, 2500)] {
        let (mut b, mut bag) = (built(), Inventory::default());
        for i in 0..kg as u32 { let a = nodule(i, 1000, 60); assert!(bag.put(a.clone()) && b.feed(&mut bag, Some(a))); }
        let c = charcoal(5, coal);
        assert!(bag.put(c.clone()) && b.char_wood(&mut bag, Some(c)));
        let all = weight(&b);
        assert!(b.tap(&mut bag).is_err(), "nothing to draw yet");
        let t = blown(&mut b, |b| b.ready(), 3600.);
        let burnt = coal * 1000 - b.fuel();
        println!("  {kg} kg of ore: {:.1} min, {} g of charcoal, at {:.0} C", t / 60., burnt / 1000, b.celsius());
        assert!(b.ready() && (400. ..1100.).contains(&t) && (600_000..1_700_000).contains(&burnt));
        b.tap(&mut bag).unwrap();
        let sum = |f: fn(&Composition) -> i64| bag.stock().iter().map(|a| f(&a.matter)).sum::<i64>();
        let (iron, slag, ore) = (sum(|m| m.iron), sum(|m| m.slag), sum(|m| m.ore));
        println!("  {} g of iron, {} g of slag, {} g of ore left", iron / 1000, slag / 1000, ore / 1000);
        assert!(iron > kg * 370_000 && iron < kg * 420_000 && slag == kg * 400_000 && ore > 0 && bag.stock().iter().all(valid_artifact_ref));
        assert!((weight(&b) + stock_milligrams(bag.stock()) as f64 - all).abs() < 0.01, "matter is kept");
        // The cinder can go in again, and gives up its last ore. The iron can't join it.
        let cinder = bag.stock().iter().find(|a| a.matter.ore > 0).unwrap().clone();
        assert_eq!(specimen_name(&cinder), "Cinder");
        assert!(b.bed.lit && b.feed(&mut bag, Some(cinder)));
        let more = charcoal(6, 2000);
        assert!(bag.put(more.clone()) && b.char_wood(&mut bag, Some(more)));
        blown(&mut b, |b| b.ready(), 3600.);
        b.tap(&mut bag).unwrap();
        assert!(bag.stock().iter().map(|a| a.matter.iron).sum::<i64>() > iron && bag.stock().iter().all(valid_artifact_ref));
    }
}
fn valid_artifact_ref(a: &ArtifactRef) -> bool { valid_artifact(a) }

/// Too little charcoal, stopping half way, and going on.
fn interrupted() {
    println!("Interrupted");
    let (mut b, mut bag) = (built(), Inventory::default());
    let (first, second) = (nodule(1, 800, 60), nodule(2, 800, 60));
    for a in [&first, &second] { assert!(bag.put(a.clone()) && b.feed(&mut bag, Some(a.clone()))); }
    let c = charcoal(5, 300);
    assert!(bag.put(c.clone()) && b.char_wood(&mut bag, Some(c)));
    let all = weight(&b);
    let t = blown(&mut b, |b| b.fuel() == 0, 3600.);
    println!("  300 g of charcoal last {:.1} min and leave {:.0} % iron, {} pieces whole", t / 60., 100. * b.share(), b.charge.len());
    assert!(!b.ready() && !b.bed.lit);
    // Whole pieces come out as they went in. What is in the shaft stays there.
    for a in std::mem::take(&mut b.charge) { assert!(Arc::ptr_eq(&a, &first) || Arc::ptr_eq(&a, &second)); assert!(b.melt() == 0 || !Arc::ptr_eq(&a, &first)); b.charge.push(a); }
    blown(&mut b, |_| false, 1800.);
    let why = b.tap(&mut bag);
    assert!(why.is_err(), "cold slag doesn't run");
    let c = charcoal(6, 3000);
    assert!(bag.put(c.clone()) && b.char_wood(&mut bag, Some(c)));
    // Left alone it glows on, and never smelts.
    blown(&mut b, |b| b.celsius() > 500., 600.);
    let (was, coal) = (b.bed.freed, b.fuel());
    for _ in 0..1200 { b.burn(&calm(), 0., 1.); }
    println!("  alone for 20 min: {:.0} C, {} g of charcoal gone", b.celsius(), (coal - b.fuel()) / 1000);
    assert!(b.bed.lit && b.bed.freed - was < 0.02 && (600. ..900.).contains(&b.celsius()));
    let t = blown(&mut b, |b| b.ready(), 3600.);
    println!("  and ready after another {:.1} min", t / 60.);
    b.tap(&mut bag).unwrap();
    assert!((weight(&b) + stock_milligrams(bag.stock()) as f64 - all - 3e6).abs() < 0.01, "matter is kept");
}

fn cooling() {
    println!("Cooling");
    let open = Around::open();
    let until = |grams: i64, to: f32, around: &Around| {
        let mut a = (*Bloomery::lump(9, grams * 1000, 1150., true)).clone();
        let mut t = 0.;
        while a.matter.temperature > to { heat::cool(&mut a, around, 0.1); t += 0.1; }
        t
    };
    let (small, big) = (until(8, 640., &open), until(1000, 640., &open));
    println!("  from 1150 to 640 C: 8 g take {small:.0} s, 1 kg {big:.0} s");
    // By hand: 0.008 kg x 630 J x 510 C over 5.5 cm2 x 90 kW. Weight grows faster than skin.
    assert!((35. ..80.).contains(&small) && (4. ..7.).contains(&(big / small)));
    let wet = until(1000, 60., &Around { wet: true, ..open });
    println!("  1 kg in water is at 60 C after {wet:.0} s");
    assert!((30. ..90.).contains(&wet) && until(1000, 60., &open) > 20. * wet);
    let nothing = Around { air: gas::State::of(Medium::VACUUM, 293.), ..open };
    assert!(until(1000, 640., &nothing) > big, "only rays leave it where there is no air");
    // The length of a step doesn't matter, and what it gives off is what it had.
    let start = (*Bloomery::lump(9, 400_000, 1150., true)).clone();
    let (mut one, mut many, mut given) = (start.clone(), start.clone(), 0.);
    heat::cool(&mut one, &open, 300.);
    for _ in 0..300 { given += heat::cool(&mut many, &open, 1.); }
    println!("  400 g after 5 min: {:.1} C in one step, {:.1} C in 300, {:.0} kJ given off", one.matter.temperature, many.matter.temperature, given * 1e-3);
    assert!((one.matter.temperature - many.matter.temperature).abs() < 4.);
    heat::cool(&mut one, &open, 1e6);
    assert_eq!((one.matter.temperature, heat::cool(&mut one, &open, 100.)), (heat::MILD, 0.));
    // Under the hammer both sides count.
    let (mut hot, mut hammer) = (start.clone(), (*grown(Item::Stone, 7)).clone());
    heat::hammered(&mut hot, &mut hammer, 4e-4, false);
    println!("  one round of blows takes {:.1} C, and warms the hammer by {:.2} C", 1150. - hot.matter.temperature, hammer.matter.temperature - 20.);
    assert!((5. ..60.).contains(&(1150. - hot.matter.temperature)) && hammer.matter.temperature > 20.);
}

/// Hot things cool wherever they are, and warm what is near them.
fn everywhere() {
    println!("Everywhere");
    let mut w = site();
    let mut e = w.spawn;
    let w = &mut *w;
    let lump = |id: u64, grams: i64| Bloomery::lump(id, grams * 1000, 1100., true);
    assert!(w.survival.inv.put(lump(1, 200)));
    w.survival.nodes.push(Resource { p: e.p + X * 2. - Y * 1.5, objects: vec![lump(2, 200)], dropped: true, ..Default::default() });
    w.industry.cart.p = up(e.p.xz() + v2(0., 1.5), e.p.y - 1.5);
    w.industry.cart.cargo.push(lump(3, 200));
    w.industry.hearth.charge.push(nodule(1, 500, 60));
    Arc::make_mut(&mut w.industry.hearth.charge[0]).matter.temperature = 700.;
    w.housing.toss(lump(4, 200), shaping::along(e.p + Z, Y), V3::ZERO, V3::ZERO, Mesh::default());
    w.body.start(e, false);
    w.join_player(e, 41, "Guest", false).unwrap();
    assert!(w.party.players[0].inv.put(lump(5, 200)));
    Industry::advance(w, e, 2.);
    let last = |a: Option<&ArtifactRef>| a.unwrap().matter.temperature;
    let heats = [last(w.survival.inv.stock().iter().find(|a| a.matter.iron != 0)), last(w.survival.nodes.last().unwrap().objects.first()), last(w.industry.cart.cargo.first()),
        last(w.housing.release.loose.first()), last(w.party.players[0].inv.stock().iter().find(|a| a.matter.iron != 0))];
    println!("  after 2 s: {heats:.0?} C, {} warm places", w.industry.warmth.hot.len());
    assert!(heats.iter().all(|t| (900. ..1095.).contains(t)) && last(w.industry.hearth.charge.first()) < 700. && w.industry.warmth.hot.len() >= 5);
    // Someone who left takes no heat along.
    w.disconnect(0, false);
    Industry::advance(w, e, 1.);
    assert!(last(w.party.players[0].inv.stock().iter().find(|a| a.matter.iron != 0)) < heats[4]);
    // A book beside hot iron chars. A step away it doesn't.
    let near = w.industry.warmth.felt(e.p - Y * 0.56);
    // Walking doesn't leave the heat behind.
    assert!(w.survival.inv.put(hewn::logbook::initial()));
    let book = |w: &World| w.survival.inv.stock().iter().find(|a| a.pages.is_some()).unwrap().pages.as_ref().unwrap().scorched;
    for i in 1..=3 { Industry::advance(w, Eye { p: e.p + X * (1.5 * i as f32), ..e }, 1.); }
    println!("  carried along for 3 s it is {:.1} % charred", 100. * book(w));
    assert!(book(w) > 0.004);
    println!("  a book in the same pack gets {:.1} kW a square metre, one a metre away {:.2}", near * 1e-3, w.industry.warmth.felt(e.p - Y * 0.56 - Z) * 1e-3);
    assert!(heat::scorches(near) > 0. && heat::scorches(w.industry.warmth.felt(e.p + Y * 3.)) == 0.);

    // Bellows are worked in the world, by a person who stands there.
    *w = *site();
    w.body.start(e, false);
    let mut b = built();
    b.p = up(e.p.xz() + e.forward().xz() * 0.9, w.ground(e.p.x + e.forward().x * 0.9, e.p.z + e.forward().z * 0.9));
    b.yaw = e.yaw;
    w.industry.hearth = b;
    e.look_at(w.industry.hearth.p + Y * 0.2);
    assert!(Bloomery::aimed(w, e));
    assert!(Bloomery::tend(w, e).is_err(), "no charcoal");
    w.industry.hearth.bed.waiting[0] = 1.;
    assert!(Actions::interact(w, e) && w.industry.hearth.tends(0), "{}", w.actions.message);
    for _ in 0..60 * 20 { w.step(e, 1. / 20.); }
    println!("  after a minute at the bellows: {}", w.industry.hearth.status());
    assert!(w.industry.hearth.tends(0) && w.industry.hearth.celsius() > 500. && w.clouds.is_empty(), "{}", w.actions.message);
    // Two minutes later the gas is hot enough to catch fire where it meets the air.
    for _ in 0..120 { w.industry.hearth.burn(&calm(), 1., 1.); }
    for _ in 0..25 { w.step(e, 1. / 20.); }
    println!("  two minutes later: {}, a flame of {:.1} kW", w.industry.hearth.status(), w.industry.hearth.fire.flame * 1e-3);
    assert!(w.industry.hearth.tends(0) && !w.clouds.is_empty() && !w.glows.is_empty());
    let mouth = w.industry.hearth.p + Y * 0.31;
    let felt = [0.3, 0.65, 1.5].map(|h| w.industry.warmth.felt(mouth + Y * h) * 1e-3);
    let side = w.industry.warmth.felt(mouth + X) * 1e-3;
    println!("  above the flame {felt:.1?} kW a square metre, a metre beside it {side:.2}");
    assert!(heat::scorches(1e3 * felt[0]) > 0. && felt[0] > felt[1] && felt[1] > felt[2] && heat::scorches(1e3 * side) == 0.);
    let away = Eye { p: e.p - e.forward().xz().extend_flat() * 0.8, ..e };
    w.step(away, 1. / 60.);
    assert!(!w.industry.hearth.tends(0) && w.industry.hearth.bed.lit, "walking away stops the bellows and leaves the fire");
    // A guest can take over, one at a time, until they leave.
    let i = w.join_player(e, 42, "Smith", false).unwrap();
    w.party.players[i].eye = e;
    assert!(w.as_player(i, |w, e| Bloomery::tend(w, *e)).is_ok() && Bloomery::tend(w, e).is_err());
    w.disconnect(i, true);
    assert!(w.industry.hearth.crew.is_none());

    // Saved half way, it goes on as if nothing had happened.
    for i in 0..2 { let a = nodule(20 + i, 500, 60); w.industry.hearth.charge.push(a); }
    for _ in 0..300 { w.industry.hearth.burn(&calm(), 1., 1.1); }
    let bytes = hewn::archive::capture(w, e, 0.).unwrap();
    let mut next = site();
    hewn::archive::resume(&mut next, &mut e, &mut 0., &bytes).unwrap();
    let (a, b) = (&mut w.industry.hearth, &mut next.industry.hearth);
    assert!(a.bed == b.bed && a.gone == b.gone && b.bed.freed > 0.);
    for _ in 0..200 { a.burn(&calm(), 1., 1.1); b.burn(&calm(), 1., 1.1); }
    assert!(a.bed == b.bed && a.fuel() == b.fuel());

    // Iron can be drawn, struck and heated again, and the furnace taken apart.
    let h = &mut w.industry.hearth;
    h.bed = embers::Bed { waiting: [1.5, 0., 0.], ..embers::Bed::cold(293.15) };
    h.charge.clear();
    let mut bag = Inventory::default();
    let bar = Bloomery::lump(77, 400_000, 20., true);
    assert!(bag.put(bar.clone()) && h.feed(&mut bag, Some(bar.clone())));
    let t = blown(h, |h| h.ready(), 1200.);
    println!("  a cold furnace heats 400 g of iron to 850 C in {:.1} min with {} g of charcoal", t / 60., 1500 - h.fuel() / 1000);
    assert!(h.ready() && t < 600.);
    h.tap(&mut bag).unwrap();
    let hot = bag.find_id(bar.id).unwrap();
    assert!(hot.matter.temperature >= 850. && handcraft::preview(&hot, Form::Axe).is_some());
    w.survival.inv = Inventory::default();
    assert_ne!(Industry::act(w, e, false, 5, None), "Recovered the components", "it still burns");
    Industry::act(w, e, false, 6, None);
    let fuel = w.industry.hearth.fuel();
    assert_eq!(Industry::act(w, e, false, 5, None), "Recovered the components");
    let coal = w.survival.inv.stock().iter().find(|a| Bloomery::coal(a)).expect("the charcoal that is left").clone();
    assert!(coal.milligrams() == fuel && specimen_name(&coal) == "Charcoal" && w.industry.hearth.parts.is_empty());
    assert!(w.survival.inv.stock().iter().filter(|a| a.item == Item::Stone).all(|a| a.matter.temperature > 20.));
}

/// In a closed room the fire takes the air away, and heats what is left.
fn sealed() {
    println!("Sealed");
    let mut w = site();
    let w = &mut *w;
    let e = w.spawn;
    w.room = Some(hewn::ordnance::Room::new(e.p - Y * 1.58, v3(1.2, 2.2, 1.2)));
    let mut b = built();
    b.p = e.p - Y * 1.58 + e.forward().xz().extend_flat() * 0.8;
    b.bed.waiting[0] = 3.;
    w.industry.hearth = b;
    let room = |w: &World| { let r = w.room.unwrap(); (r.gas.kg, r.gas.joules, r.air_inside().temperature) };
    let before = room(w);
    let mut seconds = 0;
    let mut warmest = 0f64;
    // Somebody pumps for an hour without needing to breathe, then stops.
    w.industry.hearth.crew = Some((0, e.p));
    let mut hottest = 0f32;
    for _ in 0..3600 { Industry::advance(w, e, 1.); warmest = warmest.max(room(w).2); hottest = hottest.max(w.industry.hearth.celsius()); }
    println!("  the bed reached {hottest:.0} C and choked to {:.0} C", w.industry.hearth.celsius());
    assert!(w.industry.hearth.tends(0) && w.industry.hearth.celsius() < 0.8 * hottest);
    w.industry.hearth.crew = None;
    while seconds < 7200 && w.industry.hearth.bed.lit { Industry::advance(w, e, 1.); seconds += 1; }
    let after = room(w);
    let carbon = |kg: &gas::Mix| 0.012012 * (kg[gas::CARBONIC] / gas::molar(gas::CARBONIC) + kg[gas::MONOXIDE] / gas::molar(gas::MONOXIDE));
    let burnt = 3. - w.industry.hearth.bed.fuel();
    println!("  without bellows it went out after {:.1} min, with {:.1} % of oxygen left, {burnt:.3} kg of charcoal and {warmest:.0} K", seconds as f64 / 60., 100. * after.0[gas::OXYGEN] / after.0.iter().sum::<f64>());
    assert!(!w.industry.hearth.bed.lit && after.0[gas::OXYGEN] < 0.2 * before.0[gas::OXYGEN] && warmest < 420.);
    assert!((carbon(&after.0) - carbon(&before.0) - 0.85 * burnt).abs() < 0.01 * burnt, "every atom of carbon is in the air");
    assert!((after.0.iter().sum::<f64>() - before.0.iter().sum::<f64>() - burnt).abs() < 1e-3);
}
/// Pieces of one lump share where they came from. Everything warm counts once, wherever it is.
fn pieces() {
    println!("Pieces");
    let mut w = site();
    let mut e = w.spawn;
    let w = &mut *w;
    w.body.start(e, false);
    let mut lump = (*Bloomery::lump(1, 300_000, 1000., true)).clone();
    lump.matter.temperature = 1000.;
    let lump = Arc::new(lump);
    for i in 0..3 {
        let mut p = shaping::fragment(&lump, lump.shape.clone(), i, lump.item, 100);
        p.matter = Composition { iron: 100_000, temperature: 1000., ..Default::default() };
        assert!(w.survival.inv.put(Arc::new(p)));
    }
    for _ in 0..5 { Industry::advance(w, e, 1.); }
    let own: Vec<_> = w.survival.inv.stock().iter().filter(|a| a.matter.iron != 0).cloned().collect();
    println!("  three pieces after 5 s: {:.0?} C", own.iter().map(|a| a.matter.temperature).collect::<Vec<_>>());
    assert!(own.len() == 3 && own.iter().all(|a| Arc::ptr_eq(&a.parts[0], &lump) && (900. ..995.).contains(&a.matter.temperature)) && lump.matter.temperature == 1000.);
    let bytes = hewn::archive::capture(w, e, 0.).expect("pieces of one hot lump can be saved");
    let mut next = site();
    hewn::archive::resume(&mut next, &mut e, &mut 0., &bytes).unwrap();
    assert!(next.survival.inv.stock().iter().filter(|a| a.matter.iron != 0).map(|a| a.matter.temperature).eq(own.iter().map(|a| a.matter.temperature)));
    // A hot head cools on its handle, and so does iron that is built in.
    let hot = |id: u64| Bloomery::lump(id, 200_000, 1000., true);
    let tool = Arc::new(workshop::join(Item::Assembly, &[grown(Item::Stick, 3), hot(5)]));
    let (mut a, open) = ((*tool).clone(), Around::open());
    let given = heat::cool(&mut a, &open, 10.);
    assert!(heat::warm(&tool) && given > 0. && a.parts[1].matter.temperature < 990. && tool.parts[1].matter.temperature == 1000.);
    *w = *site();
    let mut j = work::Joint { member: Some(hot(6)), ..Default::default() };
    j.pose.origin = e.p + X;
    w.housing.structure.nodes.push(j);
    // A book in the cart chars beside hot iron, like one in a basket.
    w.industry.cart.p = up(e.p.xz() + v2(0., 1.5), e.p.y - 1.5);
    w.industry.cart.cargo = [hewn::logbook::initial(), hot(7)].into_iter().collect();
    Industry::advance(w, e, 1.);
    let built_in = w.housing.structure.nodes[0].member.as_ref().unwrap().matter.temperature;
    let scorched = w.industry.cart.cargo[0].pages.as_ref().unwrap().scorched;
    println!("  built in: {built_in:.0} C, a book in the cart is {:.1} % charred after a second", 100. * scorched);
    assert!((990. ..998.).contains(&built_in) && w.industry.warmth.hot.len() == 2 && scorched > 0.);
    // Where it is hotter outside, things take heat up, and none of it gets lost.
    let sauna = Around { air: gas::State::of(Medium::EARTH, 393.15), sees: 393.15, ..open };
    let mut a = (*Bloomery::lump(9, 1_000_000, 100., true)).clone();
    let holds = heat::capacity(&a);
    let given = heat::cool(&mut a, &sauna, 1.);
    assert!(a.matter.temperature > 100. && a.matter.temperature < 101. && given < 0.);
    let given = given + heat::cool(&mut a, &sauna, 1e6);
    println!("  1 kg at 100 C in air of 120 C ends at {:.1} C and took {:.1} kJ", a.matter.temperature, -1e-3 * given);
    // Between hot air and cold walls it ends in the middle.
    let mut b = a.clone();
    heat::cool(&mut b, &Around { sees: 293.15, ..sauna }, 1e6);
    println!("  with cold walls around it ends at {:.1} C", b.matter.temperature);
    assert!((50. ..110.).contains(&b.matter.temperature));
    assert!((a.matter.temperature - 120.).abs() < 0.1 && (-given / (20. * holds) - 1.).abs() < 0.03);
}

/// What comes out of a furnace is what was in it, each lump with a name of its own.
fn takings() {
    println!("Takings");
    let mut w = site();
    let e = w.spawn;
    let w = &mut *w;
    w.body.start(e, false);
    let stand = |w: &mut World| { let mut b = built(); b.p = e.p - Y * 1.5 + e.forward().xz().extend_flat() * 0.8; (b.made, b.gone) = (w.industry.hearth.made, w.industry.hearth.gone); w.industry.hearth = b; };
    // Two furnaces of the same stones leave the same charcoal, and still two lumps.
    let mut names = vec![];
    for _ in 0..2 {
        w.survival.inv = Inventory::default();
        stand(w);
        w.industry.hearth.bed.waiting[0] = 1.;
        assert_eq!(Industry::act(w, e, false, 5, None), "Recovered the components");
        names.push(w.survival.inv.stock().iter().find(|a| Bloomery::coal(a)).unwrap().id);
    }
    assert_ne!(names[0], names[1]);
    // The chamber has an end, and a load that is too heavy to carry stays there on the ground.
    w.survival.inv = Inventory::default();
    stand(w);
    w.industry.hearth.bed.waiting[0] = 5.;
    let more = charcoal(8, 2000);
    assert!(w.survival.inv.put(more.clone()) && !w.industry.hearth.char_wood(&mut w.survival.inv, Some(more.clone())));
    assert!(w.survival.inv.find_id(more.id).is_some());
    w.survival.inv = Inventory::default();
    w.industry.hearth.bed.waiting[0] = 6.;
    // Leave room for the parts of the furnace and little else.
    let needs = stock_milligrams(&w.industry.hearth.parts) / 1000 + 1000;
    for k in 0..200 { if w.survival.inv.capacity() as i64 - stock_milligrams(w.survival.inv.stock()) / 1000 < needs + 250 { break; } assert!(w.survival.inv.put(nodule(500 + k, 250, 0)) || k > 0); }
    let (before, said) = (w.housing.release.loose.len(), Industry::act(w, e, false, 5, None));
    let coal = |s: &[ArtifactRef]| s.iter().filter(|a| Bloomery::coal(a)).map(|a| a.milligrams()).sum::<i64>();
    println!("  6 kg of charcoal and the furnace: {said}, {} g of it on the ground", coal(&w.housing.release.loose) / 1000);
    assert!(said == "Recovered the components" && coal(&w.housing.release.loose) + coal(w.survival.inv.stock()) == 6_000_000 && w.housing.release.loose.len() == before + 1);
    // Two grams of charcoal are still charcoal.
    let (mut b, mut bag, crumb) = (built(), Inventory::default(), charcoal(9, 2));
    assert!(bag.put(crumb.clone()) && b.char_wood(&mut bag, Some(crumb)) && b.fuel() == 2000);
    // Hot charcoal and hot cinder keep their heat while they wait.
    let mut hot = (*charcoal(10, 1000)).clone();
    hot.matter.temperature = 800.;
    let hot = Arc::new(hot);
    assert!(bag.put(hot.clone()) && b.char_wood(&mut bag, Some(hot)) && (b.bed.heaped() - heat::ZERO - 800.).abs() < 2.);
    b.p = e.p - Y * 1.5 + e.forward().xz().extend_flat() * 0.8;
    (w.survival.inv, w.industry.hearth) = (Inventory::default(), b);
    assert_eq!(Industry::act(w, e, false, 5, None), "Recovered the components");
    let back = w.survival.inv.stock().iter().find(|a| Bloomery::coal(a)).unwrap().matter.temperature;
    println!("  charcoal of 800 C comes back at {back:.0} C");
    assert!((back - 800.).abs() < 2.);
    // Ore that still waits in the cold doesn't come out hot with the iron.
    let mut bag = Inventory::default();
    let mut b = built();
    b.bed = embers::Bed { kelvin: 1500., wall: 900., coal: 0.8, ore: 0.05, rock: 0.2, freed: 0.4, lit: true, ..embers::Bed::default() };
    b.bed.lay([0.5, 0.6, 0.4], heat::ZERO + heat::MILD as f64);
    let all = weight(&b);
    b.tap(&mut bag).unwrap();
    assert!(b.bed.waiting == [0.5, 0.6, 0.4] && b.melt() > 0 && stock_milligrams(bag.stock()) < 540_000);
    b.bed.lit = false;
    w.survival.inv = bag;
    b.p = e.p - Y * 1.5 + e.forward().xz().extend_flat() * 0.8;
    w.industry.hearth = b;
    assert_eq!(Industry::act(w, e, false, 6, None), "Fire banked");
    let cold = w.survival.inv.stock().iter().find(|a| a.matter.ore == 600_000).expect("the ore that never went in");
    assert!((cold.matter.temperature - heat::MILD).abs() < 0.01 && cold.milligrams() == 1_000_000 && valid_artifact(cold));
    assert!((weight(&w.industry.hearth) + stock_milligrams(w.survival.inv.stock()) as f64 - all).abs() < 0.01, "matter is kept");
    // Cold iron comes out as cold iron.
    let bar = Bloomery::lump(77, 400_000, 20., true);
    w.survival.inv = Inventory::default();
    assert!(w.survival.inv.put(bar.clone()) && w.industry.hearth.feed(&mut w.survival.inv, Some(bar)));
    let said = Industry::act(w, e, false, 4, None);
    assert!(said.contains("too cold"), "{said}");
}

/// Whoever pumps needs two sound hands, and works even while reading.
fn hands() {
    println!("Hands");
    let mut w = site();
    let e = w.spawn;
    let w = &mut *w;
    w.body.start(e, false);
    let mut b = built();
    b.p = e.p - Y * 1.5 + e.forward().xz().extend_flat() * 0.8;
    b.bed.waiting[0] = 2.;
    w.industry.hearth = b;
    w.industry.hearth.crew = Some((0, e.p));
    for _ in 0..30 { w.body.effort = 0.; w.step(e, 1. / 60.); }
    println!("  effort at the bellows behind an open panel: {:.2}", w.body.effort);
    assert!(w.industry.hearth.tends(0) && w.body.effort >= 0.4);
    // An axe in the hand and a bellows don't go together.
    let axe = workshop::handled(Item::Axe, &[grown(Item::Stick, 4), grown(Item::Stone, 4), workshop::twist(&[grown(Item::Fibre, 9100), grown(Item::Fibre, 9101)])]);
    assert!(w.survival.inv.put(axe), "it fits into the pack");
    assert!(Actions::equip(w, Item::Axe), "{}", w.actions.message);
    Industry::advance(w, e, 0.02);
    assert!(w.industry.hearth.crew.is_none(), "an axe in the hand stops it");
    Actions::equip(w, Item::Count);
    w.industry.hearth.crew = Some((0, e.p));
    Industry::advance(w, e, 0.02);
    assert!(w.industry.hearth.tends(0));
    // The left hand goes limp.
    let plan = w.body.plan();
    for part in [L_FORE, L_HAND] {
        let mut cells = vec![];
        plan.each(part, |p, _| cells.push(p));
        for p in cells { let id = Human::address(part, p); let t = plan.at(part, Human::site(id)); if t != AIR { w.body.damage(id, t, 1.); } }
    }
    assert!(w.body.grip(0) < 0.1 && w.body.grip(1) > 0.5 && !w.body.handless());
    Industry::advance(w, e, 0.02);
    assert!(w.industry.hearth.crew.is_none(), "a limp hand lets go");
    let said = Bloomery::tend(w, e);
    println!("  with one hand: {said:?}");
    assert!(said.is_err() && w.industry.hearth.crew.is_none());
}

/// A small closed room, however long a step takes, and one with hardly any air.
fn closet() {
    println!("Closet");
    let mut w = site();
    let e = w.spawn;
    let w = &mut *w;
    let mut r = hewn::ordnance::Room::new(e.p - Y * 1.58, v3(1., 2.2, 1.));
    r.fill(1e-5);
    r.receive(&[0.; gas::KINDS], 60.);
    w.room = Some(r);
    println!("  {:.2} g of air at {:.0} K among cold stones", 1e3 * r.gas.kg.iter().sum::<f64>(), r.air_inside().temperature);
    for k in 0..6 { assert!(w.survival.inv.put(nodule(300 + k, 500, 0))); }
    let iron = Bloomery::lump(1, 200_000, 1000., true);
    assert!(w.survival.inv.put(iron.clone()));
    // Iron in a cold furnace may freeze, and is still iron.
    let (mut b, frost) = (built(), Bloomery::lump(2, 100_000, 20., true));
    b.p = e.p - Y * 1.58 + e.forward().xz().extend_flat() * 0.5;
    (b.bed.kelvin, b.bed.wall) = (240., 240.);
    b.charge.push(frost);
    w.industry.hearth = b;
    let mut coldest = 0f32;
    for _ in 0..200 {
        Industry::advance(w, e, 1.);
        let air = w.room.unwrap().air_inside();
        assert!(w.room.unwrap().gas.joules > 0. && (200. ..1300.).contains(&air.temperature), "{air:?}");
        coldest = coldest.min(w.industry.hearth.charge[0].matter.temperature);
    }
    let now = w.survival.inv.find_id(iron.id).unwrap().matter.temperature;
    println!("  after 200 s the iron has {now:.0} C and the air {:.0} K, and the iron in the furnace was at {coldest:.0} C", w.room.unwrap().air_inside().temperature);
    assert!((100. ..800.).contains(&now) && coldest < -5., "it shines at the walls without any air");
    assert!(valid_artifact(&w.industry.hearth.charge[0]) && w.industry.hearth.tap(&mut Inventory::default()).is_ok());
    // Someone who is away has no part in the heat of a room.
    w.body.start(e, false);
    let i = w.join_player(e, 43, "Away", false).unwrap();
    let bar = Bloomery::lump(3, 1_000_000, 20., true);
    assert!(w.party.players[i].inv.put(bar.clone()));
    w.disconnect(i, false);
    let mut r = hewn::ordnance::Room::new(e.p - Y * 1.58, v3(1., 2.2, 1.));
    r.receive(&[0.; gas::KINDS], 1e6);
    w.room = Some(r);
    for _ in 0..5 { Industry::advance(w, e, 1.); }
    assert!(w.room.unwrap().air_inside().temperature > 320. && w.party.players[i].inv.find_id(bar.id).unwrap().matter.temperature == 20.);
    let run = |dt: f32| {
        let mut w = site();
        let e = w.spawn;
        w.room = Some(hewn::ordnance::Room::new(e.p - Y * 1.58, v3(0.45, 1.9, 0.45)));
        let mut b = built();
        b.p = e.p - Y * 1.58 + e.forward().xz().extend_flat() * 0.3;
        b.bed.waiting[0] = 3.;
        w.industry.hearth = b;
        w.industry.hearth.crew = Some((0, e.p));
        let before: f64 = w.room.unwrap().gas.kg.iter().sum();
        for _ in 0..(300. / dt).round() as i32 { Industry::advance(&mut w, e, dt); }
        let kg = w.room.unwrap().gas.kg;
        let burnt = 3. - w.industry.hearth.bed.fuel();
        println!("  steps of {dt} s: {:.0} g of charcoal, {:.1} g of oxygen left, {:.3} g out of balance", 1e3 * burnt, 1e3 * kg[gas::OXYGEN], 1e3 * (kg.iter().sum::<f64>() - before - burnt));
        assert!((kg.iter().sum::<f64>() - before - burnt).abs() < 1e-6, "nothing burns with air that isn't there");
        burnt
    };
    let (long, short) = (run(300.), run(0.5));
    assert!((long / short - 1.).abs() < 0.05);
}
trait Flat { fn extend_flat(self) -> V3; }
impl Flat for V2 { fn extend_flat(self) -> V3 { v3(self.x, 0., self.y) } }

fn main() {
    let parts: [(&str, fn()); 9] = [("pieces", pieces), ("takings", takings), ("hands", hands), ("closet", closet), ("smelting", smelting), ("interrupted", interrupted), ("cooling", cooling), ("everywhere", everywhere), ("sealed", sealed)];
    let only: Vec<String> = std::env::args().skip(1).collect();
    for (name, run) in parts { if only.is_empty() || only.iter().any(|o| o == name) { run(); } }
    println!("ok");
}
