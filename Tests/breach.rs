//! The Hull Breach scene without a window, then fragments in a landscape.
use hewn::archive;
use hewn::breach::*;
use hewn::ordnance::*;
use hewn::world::*;
use engine::ballistics::*;
use engine::frames::Frame;
use std::time::Instant;

const TICK: f64 = 1. / 120.;
struct Outcome { wounds: usize, joules: f64, blood: f32, tally: Vec<(Origin, usize, f32)>, worst: f64, digest: u64 }
fn run(drill: Drill, print: bool) -> (World, Outcome) {
    let mut w = World::default();
    let eye = drill.stage(&mut w);
    let mut d = w.drill.unwrap();
    d.fire(&mut w);
    let steel = w.ordnance.steel();
    let mut worst = 0f64;
    for i in 0..300 {
        let t = Instant::now();
        advance_scene(&mut w, eye);
        worst = worst.max(t.elapsed().as_secs_f64() * 1e3);
        if i % 60 == 0 { let now = w.ordnance.steel(); assert!((now - steel).abs() < 2e-4 * steel, "steel {steel} became {now} at tick {i}"); }
    }
    let o = &w.ordnance;
    let joules: f64 = o.wounds.iter().map(|w| w.joules as f64).sum();
    let a = &o.audit;
    assert!(a.plates + a.casings + a.loose <= a.released * 1.001, "{a:?}");
    assert!(joules <= a.plates + a.casings + a.released, "{a:?}");
    let digest = o.swarm.all.iter().fold(0xcbf29ce484222325u64, |h, f| [f.pose.origin.x, f.pose.origin.y, f.v.z, f.mass].iter().fold(h, |h, x| (h ^ x.to_bits() as u64).wrapping_mul(0x100000001b3)));
    let r = Outcome { wounds: o.wounds.len(), joules, blood: w.body.blood, tally: o.tally(0), worst, digest };
    if print {
        println!("{:4.1} mm {:.2} kg {:5.1} cm {:8}: {:4} pieces, {:3} lodged, wounds {:3} {:6.0} J {:?}, air {:.0} %, longest tick {:.0} ms", drill.thickness * 1e3, drill.charge, drill.distance * 100., if drill.grenade { "grenade" } else { "rocket" },
            o.swarm.all.len(), o.swarm.all.iter().filter(|f| matches!(f.state, State::Lodged { .. })).count(), r.wounds, r.joules, r.tally, w.room.unwrap().air * 100., r.worst);
    }
    (w, r)
}
fn advance_scene(w: &mut World, _: Eye) { Ordnance::step(w, TICK as f32); }

fn main() {
    if std::env::args().any(|a| a == "pace") { return paced(); }
    if let Some(root) = std::env::var_os("HEWN_V22_SAVES") { return imports(root.as_ref()); }
    chips();
    laws();
    outdoors();
    slowly();
    paced();
    let base = Drill::default();
    // Trend over seeds: thicker steel and smaller charges hurt less.
    let mean = |d: Drill| -> f64 { (0..4).map(|s| run(Drill { seed: 5 + s, ..d }, s == 0).1.joules).sum::<f64>() / 4. };
    let thin = mean(base);
    let thick = mean(Drill { thickness: 0.012, ..base });
    let heavy = mean(Drill { thickness: 0.025, ..base });
    let small = mean(Drill { charge: 0.1, ..base });
    println!("joules in the person: 6 mm {thin:.0}, 12 mm {thick:.0}, 25 mm {heavy:.0}, 0.1 kg {small:.0}");
    assert!(thin > 0. && heavy < thin && small < thin);
    run(Drill { grenade: true, ..base }, true);
    run(Drill { grenade: true, balls: true, distance: 0.3, thickness: 0.003, ..base }, true);

    // The same launch, the same wounds.
    let (_, a) = run(base, false);
    let (mut w, b) = run(base, false);
    assert!(a.digest == b.digest && a.wounds == b.wounds && a.blood == b.blood);

    // A piece at 2,000 m/s never skips a person or a plate.
    for i in 0..200 {
        let mut w = World::default();
        Drill { thickness: 0.003, ..base }.stage(&mut w);
        let start = v3(0.03 * ((i % 5) as f32 - 2.), 61.2 + 0.002 * i as f32 % 0.1, HULL - 0.011 * i as f32 - 0.05);
        let mut shape = Mesh::default();
        shape.block(V3::ZERO, V3::splat(0.006), 0, STEEL);
        w.ordnance.swarm.all.push(Fragment::new(900, Origin::Casing, 0.0136, shape, vec![], Frame { origin: start, ..Default::default() }, v3(0., 0., 2000.), V3::ZERO));
        Ordnance::step(&mut w, TICK as f32);
        assert!(!w.ordnance.plates[0].shell.holes.is_empty(), "shot {i} skipped the hull");
        assert!(w.ordnance.wounds.iter().any(|w| w.fragment == 900), "shot {i} skipped the person");
    }

    // A save holds all of it.
    let steel = w.ordnance.steel();
    let mut fresh = World::default();
    let mut ar = archive::Archive::writer();
    Ordnance::archive(&mut w, &mut ar).unwrap();
    let bytes = std::mem::take(&mut ar.out);
    let mut reader = archive::Archive::reader(&bytes);
    Ordnance::archive(&mut fresh, &mut reader).unwrap();
    assert!(reader.cursor == bytes.len() && (fresh.ordnance.steel() - steel).abs() < 1e-9);
    let mut again = archive::Archive::writer();
    Ordnance::archive(&mut fresh, &mut again).unwrap();
    println!("the scene after a breach takes {} kB in a save", bytes.len() / 1000);
    assert!(again.out == bytes);
}

/// A grenade on open ground, two people in view and one behind a plate.
fn outdoors() {
    let mut w = World::default();
    w.build(None).unwrap();
    let eye = w.camera(0.);
    w.body.start(eye, false);
    let id = 41;
    let k = w.join_player(eye, id, "Guest", false).unwrap();
    let guest = w.party.players[k].eye.p;
    let middle = blend(eye.p, guest, 0.5);
    let away = unit(cross(Y, guest - eye.p));
    let ground = w.ground(middle.x, middle.z);
    let at = v3(middle.x, ground + 0.9, middle.z) + away * 1.6;
    let before = w.ordnance.steel();
    let m = Munition::grenade(0.18, at, Y * 1., 0.12, 300, 3);
    let revision = w.bed.revision;
    Ordnance::launch(&mut w, m);
    let steel = w.ordnance.steel();
    assert!(before == 0. && steel > 0.1);
    let start = Instant::now();
    let mut worst = 0f64;
    for _ in 0..240 { let t = Instant::now(); Ordnance::step(&mut w, TICK as f32); worst = worst.max(t.elapsed().as_secs_f64() * 1e3); }
    let o = &w.ordnance;
    println!("on the ground: {} pieces, {} in flight, host {:?}, guest {:?}, soil revision {} to {}, {:.0} ms in all, longest tick {:.0} ms", o.swarm.all.len(), o.swarm.flying(), o.tally(0), o.tally(id), revision, w.bed.revision, start.elapsed().as_secs_f64() * 1e3, worst);
    assert!(!o.tally(0).is_empty() && !o.tally(id).is_empty(), "both players are in reach");
    assert!((o.steel() - steel).abs() < 1e-3 * steel);
    let hurt = |shielded: bool| {
        let mut w = World::default();
        w.build(None).unwrap();
        let eye = w.camera(0.);
        w.body.start(eye, false);
        let f = eye.forward();
        if shielded {
            let u = eye.right();
            w.ordnance.plates.push(Plate::new(engine::shell::Shell::new(engine::shell::ShellMaterial::STEEL, engine::shell::Chart::Plane { origin: eye.p + f * 0.8 - u * 1.5 - Y * 1.6, u, v: Y }, v2(3., 3.), 0.025, 0.2, 1, false, true), 0x808080));
        }
        Ordnance::launch(&mut w, Munition::grenade(0.18, eye.p + f * 2. - Y * 0.4, V3::ZERO, 0.02, 300, 3));
        for _ in 0..60 { Ordnance::step(&mut w, TICK as f32); }
        w.ordnance.wounds.iter().map(|w| w.joules).sum::<f32>()
    };
    let (open, behind) = (hurt(false), hurt(true));
    println!("a grenade at two metres: {open:.0} J in the open, {behind:.0} J behind 25 mm of steel");
    assert!(open > 20. && behind < 0.2 * open);
}
/// Slow motion follows the steel step by step, to the same hole.
fn slowly() {
    let run = |pace: f32| {
        let mut w = World::default();
        Drill::default().stage(&mut w);
        let mut d = w.drill.unwrap();
        d.fire(&mut w);
        while w.ordnance.last_burst < 0. { if w.ordnance.munitions[0].pose.origin.z > HULL - 1.2 { w.ordnance.pace = pace; } let h = TICK as f32 * w.ordnance.pace; Ordnance::step(&mut w, h); }
        let begin = w.ordnance.clock;
        let mut seen = vec![];
        while w.ordnance.clock < begin + 0.012 { let h = TICK as f32 * w.ordnance.pace; Ordnance::step(&mut w, h); let mut m = Mesh::default(); w.ordnance.plates[0].shell.draw(&mut m, 0, STEEL); seen.push(m.v.iter().fold(0u64, |h, v| h.rotate_left(5) ^ v.z.to_bits() as u64)); }
        w.ordnance.settle();
        seen.dedup();
        (w.ordnance.plates[0].shell.count(), w.ordnance.plates[0].shell.area(), seen.len(), w.ordnance.tally(0))
    };
    let (normal, slow) = (run(1.), run(0.01));
    println!("normal {normal:?}\nslow   {slow:?}");
    assert!(normal.0 == slow.0 && (normal.1 - slow.1).abs() < 1e-6 && slow.2 > 8);
}
/// Saves written by the last release before this format.
fn imports(root: &std::path::Path) {
    let mut files: Vec<_> = std::fs::read_dir(root).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "hewn")).collect();
    files.sort();
    assert!(!files.is_empty());
    for path in files {
        let bytes = archive::load(&path).unwrap();
        let fresh = || {
            let mut w = Box::new(World::new());
            w.revision = archive::vintage(&bytes).unwrap().1;
            if let Some(seed) = archive::world_seed(&bytes) { w.generate(seed); }
            w.build(None).unwrap();
            w
        };
        let (mut w, mut eye, mut time) = (fresh(), Eye::default(), 0.);
        archive::import_survival(&mut w, &mut eye, &mut time, &bytes).unwrap_or_else(|e| panic!("{}: {}", path.display(), e.0));
        let chips = w.forest.debris.chips.len();
        let next = archive::capture(&mut w, eye, time).unwrap();
        // The new file names the revision of its world after the version, and every
        // shape now lists its scars. An old world has none, so only counts differ.
        let head = if archive::world_seed(&bytes).is_some() { 24 } else { 8 };
        // The new file names the revision of its world after the version.
        let (old, new) = (&bytes[head..bytes.len() - 8], &next[head + 4..]);
        let (mut at, mut shapes) = (0, 0);
        for (i, byte) in old.iter().enumerate() {
            while new[at] != *byte {
                assert_eq!(new[at..at + 4], [0; 4], "{}: byte {i}", path.display());
                (at, shapes) = (at + 4, shapes + 1);
            }
            at += 1;
        }
        println!("{}: {} bytes, {} chips, {} shapes without scars", path.file_name().unwrap().to_string_lossy(), bytes.len(), chips, shapes);
        assert!(shapes > 0);
        let mut w = fresh();
        archive::resume(&mut w, &mut eye, &mut time, &next).unwrap();
        for _ in 0..30 { w.step(eye, TICK); }
    }
}
/// The hitch a player sees. Ticks come at their real pace, so the burst has
/// the flight time of the munition to be worked out.
fn paced() {
    for (name, drill) in [("rocket", Drill::default()), ("rocket, 12 mm", Drill { thickness: 0.012, ..Drill::default() }), ("grenade with balls", Drill { grenade: true, balls: true, ..Drill::default() })] {
        let mut w = World::default();
        drill.stage(&mut w);
        let mut d = w.drill.unwrap();
        d.fire(&mut w);
        let begin = Instant::now();
        let mut ticks = vec![];
        for i in 0..312 {
            let due = begin + std::time::Duration::from_secs_f64(i as f64 * TICK);
            std::thread::sleep(due.saturating_duration_since(Instant::now()));
            let t = Instant::now();
            Ordnance::step(&mut w, TICK as f32);
            ticks.push(t.elapsed().as_secs_f64() * 1e3);
            if std::env::var_os("HEWN_TICKS").is_some() && ticks[i] > 5. { println!("  tick {i}: {:.1} ms, {} pieces", ticks[i], w.ordnance.swarm.all.len()); }
        }
        assert!(w.ordnance.last_burst > 0.);
        ticks.sort_by(|a, b| b.total_cmp(a));
        println!("{name} at real pace: longest ticks {:.1}, {:.1}, {:.1}, {:.1} ms, median {:.3} ms", ticks[0], ticks[1], ticks[2], ticks[3], ticks[156]);
    }
}
/// A splinter of wood at speed hurts whoever it meets, host or guest.
fn chips() {
    let mut w = Box::new(World::new());
    w.build(None).unwrap();
    let eye = hewn::practice::practice_start(&mut w, 1).unwrap();
    w.body.start(eye, false);
    let k = w.join_player(eye, 7, "Guest", false).unwrap();
    let mut f = hewn::field_run::FieldRun::new(&mut w);
    f.eye = eye;
    f.chop().unwrap();
    let heavy = (0..w.forest.debris.chips.len()).filter(|&i| !w.forest.debris.chips[i].foliage).max_by_key(|&i| w.forest.debris.chips[i].milligrams).unwrap();
    for guest in [false, true] {
        let chest = if guest { w.party.players[k].body.pose[anatomy::CHEST].origin } else { w.body.pose[anatomy::CHEST].origin };
        let from = chest + X * 0.6;
        let c = &mut w.forest.debris.chips[heavy];
        c.pose.origin += from - c.pose.point(shaping::bounds(&c.shape).mid());
        c.velocity = X * -90.;
        c.settled = false;
        c.age = 0.;
        w.forest.debris.rebuild();
        for _ in 0..6 { w.step(eye, TICK); }
        let body = if guest { &w.party.players[k].body } else { &w.body };
        println!("a {} mg chip at 90 m/s, {}: {} wounds", w.forest.debris.chips[heavy].milligrams, if guest { "guest" } else { "host" }, body.wounds.len());
        assert!(!body.wounds.is_empty());
    }
}
fn state(w: &World) -> u64 {
    w.ordnance.swarm.all.iter().fold(w.ordnance.wounds.len() as u64, |h, f| [f.pose.origin.x, f.pose.origin.y, f.v.z, f.mass].iter().fold(h, |h, x| (h ^ x.to_bits() as u64).wrapping_mul(0x100000001b3)))
}
fn sheet(origin: V3, u: V3) -> Plate {
    Plate::new(engine::shell::Shell::new(engine::shell::ShellMaterial::STEEL, engine::shell::Chart::Plane { origin, u, v: Y }, v2(3., 3.), 0.006, 0.2, 1, false, true), 0x808080)
}
fn laws() {
    // Through a wooden post, a fast fragment still meets the person behind it.
    let mut w = Box::new(World::new());
    w.build(None).unwrap();
    let eye = hewn::practice::practice_start(&mut w, 4).unwrap();
    w.body.start(eye, false);
    w.step(eye, TICK);
    let chest = w.body.pose[anatomy::CHEST].origin;
    let post = hewn::field_run::FieldRun::new(&mut w).forecast(eye).point;
    let d = unit(chest - post);
    let mut shape = Mesh::default();
    shape.block(V3::ZERO, V3::splat(0.006), 0, STEEL);
    let mut f = Fragment::new(900, Origin::Casing, 0.010, shape, vec![], Frame { origin: post - d * 0.6, ..Default::default() }, d * 2000., V3::ZERO);
    f.presented = 1e-4;
    w.ordnance.swarm.all.push(f);
    Ordnance::step(&mut w, TICK as f32);
    assert!(w.ordnance.wounds.iter().any(|w| w.fragment == 900 && w.speed < 1999.), "{:?} post {post:?} chest {chest:?} {:?}", w.ordnance.wounds, w.ordnance.swarm.all.iter().map(|f| (f.pose.origin, f.v, f.state, f.contacts)).collect::<Vec<_>>());
    println!("a fragment left the post at {:.0} m/s and hit the person", w.ordnance.wounds[0].speed);

    // Steel in a valley stops sight lines, arrows and people.
    let mut w = Box::new(World::new());
    w.build(None).unwrap();
    let eye = w.camera(0.);
    let f = unit(v3(eye.forward().x, 0., eye.forward().z));
    let foot = eye.p - Y * 1.58;
    let mut walk = eye.p.xz();
    let free = w.constrain(walk + f.xz() * 0.1, walk, 0.);
    assert!(distance(free, walk) > 0.05);
    w.ordnance.plates.push(sheet(foot + f * 0.8 - eye.right() * 1.5 - Y * 0.5, eye.right()));
    let mut hit = V3::ZERO;
    assert_ne!(sweep_contact(&*w, eye.p, eye.p + f * 1.5, &mut hit), Impact::Flight);
    assert!((dot(hit - eye.p, f) - 0.8).abs() < 0.01);
    for _ in 0..200 { walk = w.constrain(walk + f.xz() * 0.01, walk, 0.); }
    assert!(dot(walk - eye.p.xz(), f.xz()) < 0.8, "walked through steel");

    // A second rocket goes through the hole of the first. Steel is conserved.
    let mut w = World::default();
    let drill = Drill { charge: 0.8, ..Drill::default() };
    let eye = drill.stage(&mut w);
    let steel = w.ordnance.steel();
    let mut added = 0.;
    for _ in 0..2 {
        let mut d = w.drill.unwrap();
        d.fire(&mut w);
        added += w.ordnance.munitions.iter().map(|m| (m.mass() - m.charge) as f64).sum::<f64>();
        while !w.ordnance.munitions.is_empty() { w.step(eye, TICK); }
        for _ in 0..120 { w.step(eye, TICK); }
        let a = &w.ordnance.audit;
        assert!((w.ordnance.steel() - steel - added).abs() < 2e-4 * steel && a.plates + a.casings + a.loose <= a.released * 1.001, "{a:?}");
    }
    // Whoever collapses lies on the deck.
    for _ in 0..480 { w.step(eye, TICK); }
    let low = w.body.pose.iter().map(|p| p.origin.y).fold(f32::INFINITY, f32::min);
    println!("after two rockets: {:?}, falling {}, lowest section {:.2} m above the deck, {:.0} J given to loose steel", w.ordnance.tally(0), w.body.physics.falling, low - DECK.y, w.ordnance.audit.loose);
    assert!(low > DECK.y - 0.1);
    // Without air nobody keeps their breath.
    let mut w = World::default();
    let eye = Drill::default().stage(&mut w);
    for _ in 0..360 { w.step(eye, TICK); }
    let before = w.body.breath;
    w.room.as_mut().unwrap().air = 0.02;
    for _ in 0..600 { w.step(eye, TICK); }
    println!("breath {before:.2} in air, {:.2} after five seconds without", w.body.breath);
    assert!(before > 0.95 && w.body.breath < 0.4);

    // Saving in the middle of a burst changes nothing for the game in progress.
    let run = |save: bool| {
        let mut w = World::default();
        Drill::default().stage(&mut w);
        let mut d = w.drill.unwrap();
        d.fire(&mut w);
        while w.ordnance.last_burst < 0. { w.ordnance.pace = 0.01; Ordnance::step(&mut w, TICK as f32 * 0.1); }
        for i in 0..400 {
            if save && i == 3 {
                let mut ar = archive::Archive::writer();
                Ordnance::archive(&mut w, &mut ar).unwrap();
                let bytes = std::mem::take(&mut ar.out);
                let mut back = World::default();
                Ordnance::archive(&mut back, &mut archive::Archive::reader(&bytes)).unwrap();
                assert!((back.ordnance.steel() - w.ordnance.steel()).abs() < 1e-4 && back.ordnance.pace == w.ordnance.pace && back.ordnance.last_burst == w.ordnance.last_burst);
            }
            Ordnance::step(&mut w, TICK as f32 * 0.02);
        }
        state(&w)
    };
    assert_eq!(run(false), run(true));
    println!("saving during a burst leaves the game in progress as it was");
}
