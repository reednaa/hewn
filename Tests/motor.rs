//! The engine runs on its own laws, and its energy adds up.
use hewn::gas::*;
use hewn::machine::Model;
use hewn::math::v3;
use hewn::medium::Medium;
use hewn::motor::*;
use hewn::rotation::*;
use hewn::winch::*;
use std::f64::consts::{PI, TAU};

const REST: f64 = TAU + 0.35;
fn engine(m: &Model, medium: Medium) -> Motor { Motor::new(m, medium, REST, 2.).unwrap() }
/// Swing the handle until it fires, then let go.
fn start(e: &mut Motor) -> f64 {
    let mut t = 0.;
    while t < 9.5 {
        e.levers.handle = if e.shaft.speed < 13. { 95. } else { 0. };
        e.advance(1. / 60., |_, _| 0.);
        t += 1. / 60.;
        if e.shaft.speed > 29. { break; }
    }
    e.levers.handle = 0.;
    t
}

/// Work, pressure and burning over whole cycles under a steady load.
fn run(e: &mut Motor, load: f64, cycles: usize, tell: bool) -> (f64, f64, f64) {
    let (mut top, mut at, mut half) = (0f64, 0., 0.);
    let first = (e.shaft.angle, e.ledger, e.petrol);
    let (mut lit, mut tenth, mut ninety) = (0., 0., 0.);
    let (mut time, mut low, mut high) = (0., f64::MAX, 0f64);
    while e.shaft.angle < first.0 + cycles as f64 * 2. * TAU && time < 60. {
        let fires = e.fires;
        e.advance(e.tick, |s, dt| { let k = s.energy(); let w = s.speed; drag(s, if w > 0. { load } else { 0. }, dt); k - s.energy() });
        time += e.tick;
        let (p, a) = (e.gas().pressure, e.phase());
        if p > top { top = p; at = a; }
        if e.fires > fires { lit = a; tenth = 0.; ninety = 0.; }
        let burnt = 1. - e.flame.fresh / e.flame.all.max(1e-12);
        if tenth == 0. && burnt > 0.1 { tenth = a; }
        if ninety == 0. && burnt > 0.9 { ninety = a; half = e.zones().burnt; }
        low = low.min(e.shaft.speed);
        high = high.max(e.shaft.speed);
    }
    let l = &e.ledger;
    let work = l.work - first.1.work;
    let fuel = (first.2 - e.petrol) * heating(1.);
    let turned = e.shaft.angle - first.0;
    if tell {
        let deg = |a: f64| { let d = a.to_degrees(); if d > 360. { d - 720. } else { d } };
        println!("  {:.0} rpm ({:.1} % uneven), peak {:.1} bar at {:.0} deg, spark {:.0}, 10 % {:.0}, 90 % {:.0} deg, burnt gas {:.0} K", turned / time * 60. / TAU, 100. * (high - low) / (turned / time), top / 1e5, deg(at), deg(lit), deg(tenth), deg(ninety), half);
        println!("  {:.0} W of work, {:.0} W of fuel, {:.1} % efficient, throttle {:.2}, walls {:.0} K", work / time, fuel / time, 100. * work / fuel, e.governor.open, e.wall);
    }
    (work / time, work / fuel, turned / time)
}

/// The hoist of the exhibit: a stone of a quarter tonne on two sheaves.
fn hoist(m: &Model, kg: f64) -> Winch {
    let (up, across) = (3.3 - 0.34, 1.25 - 0.525);
    Winch::new(m, Reach { lead: up + across + PI * 0.1, top: 3.3 }, Load { kg, rest: 0.9, height: 0.9, ..Load::default() }, 9.81).unwrap()
}
fn spin(e: &mut Motor, seconds: f64) { let n = (seconds * 60.).round() as usize; for _ in 0..n { e.advance(1. / 60., |_, _| 0.); } }

fn starts_and_works(model: &Model) {
    let mut e = engine(model, Medium::EARTH);
    let first = e.stored();
    let clock = std::time::Instant::now();
    let t = start(&mut e);
    println!("At speed after {t:.1} s and {} flames, {:.0} J by hand", e.fires, e.ledger.handle);
    assert!(t < 9. && e.fires >= 2, "It didn't start");
    let mut last = 0.;
    for load in [0., 12., 20., 25.] {
        println!("Load {load} N m");
        run(&mut e, load, 12, false);
        let (watts, share, speed) = run(&mut e, load, 10, true);
        assert!((speed - 31.4).abs() < 1.6, "The governor lets it run at {speed}");
        assert!(watts >= last && (load == 0. || (0.05..0.28).contains(&share)), "{watts} W at {share}");
        last = watts;
    }
    assert!((600. ..1200.).contains(&last), "It gives {last} W");
    let seconds = e.shaft.angle / 31.4;
    println!("Books: {:.4} J missing of {:.0} J of fuel. {:.0} ms for each second", e.balance(first), e.ledger.fuel, 1e3 * clock.elapsed().as_secs_f64() / seconds);
    assert!(e.balance(first).abs() < 1e-6 * e.ledger.fuel);
    let l = e.ledger;
    assert!(l.burned <= l.fuel + 1. && l.walls > 0. && l.exhaust > l.drawn && l.rubbing > 0.);
    // Without a spark it runs down, however much petrol there is.
    e.levers.spark = false;
    let (from, fires) = (e.shaft.speed, e.fires);
    spin(&mut e, 4.);
    assert!(e.shaft.speed < 0.9 * from, "{} from {from}", e.shaft.speed);
    spin(&mut e, 40.);
    println!("  drawn {:.0}, burned {:.0}, exhaust {:.0}, walls {:.0}, rubbing {:.0}, work {:.0}, by hand {:.0} J", l.drawn, l.burned, l.exhaust, l.walls, l.rubbing, l.work, l.handle);
    println!("Without a spark it stops: {:.2} rad/s", e.shaft.speed);
    assert!(e.shaft.speed.abs() < 0.5 && e.fires == fires);
}
fn wants_petrol_and_air(model: &Model) {
    let mut e = engine(model, Medium::EARTH);
    e.petrol = 0.;
    start(&mut e);
    assert!(e.fires == 0 && e.shaft.speed < 16.);
    let mut e = engine(model, Medium::VACUUM);
    start(&mut e);
    println!("In a vacuum: {} sparks, {} flames, {:.1e} kg in the cylinder", e.sparks, e.fires, e.cylinder.kg.iter().sum::<f64>());
    assert!(e.sparks > 3 && e.fires == 0 && e.cylinder.kg.iter().sum::<f64>() < 1e-7);
    // Nothing is in there that could hold heat. Once the air is back it runs.
    assert!(e.pipe.joules == 0. && e.manifold.joules == 0. && e.cylinder.joules == 0. && e.ledger.walls == 0.);
    e.surround(Medium::EARTH);
    start(&mut e);
    assert!(e.shaft.speed > 25., "With its air back it turns at {:.1} rad/s", e.shaft.speed);
    // One that already runs dies when its air is taken away.
    let mut e = engine(model, Medium::EARTH);
    start(&mut e);
    spin(&mut e, 1.);
    e.surround(Medium::VACUUM);
    spin(&mut e, 1.);
    let fires = e.fires;
    let (mut last, mut left) = (e.shaft.speed, e.ledger.exhaust);
    // Nothing burns, so the wheels only coast, slower every two seconds.
    for _ in 0..20 {
        spin(&mut e, 2.);
        let p = e.pipe.state_near(293.).temperature;
        assert!(e.ledger.exhaust >= left && e.pipe.joules >= 0. && (p == 0. || (200. ..1500.).contains(&p)), "A pipe at {p:.0} K with {:.2e} J", e.pipe.joules);
        left = e.ledger.exhaust;
        assert!(e.shaft.speed < last, "It sped up in a vacuum, from {last:.2} to {:.2}", e.shaft.speed);
        last = e.shaft.speed;
    }
    assert!(e.fires == fires && last < 8., "{} flames, {last:.2} rad/s", e.fires - fires);
}
fn stalls(model: &Model) {
    let mut e = engine(model, Medium::EARTH);
    start(&mut e);
    spin(&mut e, 1.);
    let mut t = 0.;
    while e.shaft.speed > 0.5 && t < 20. { e.advance(1. / 60., |s, dt| { let k = s.energy(); drag(s, 90., dt); k - s.energy() }); t += 1. / 60.; }
    println!("90 N m stalls it in {t:.1} s");
    assert!(t < 15.);
}
fn lifts(model: &Model, winch: &Model) {
    let mut e = engine(model, Medium::EARTH);
    start(&mut e);
    spin(&mut e, 2.);
    let mut h = hoist(winch, 250.);
    println!("Winch: {:.4} of a turn, {:.3} kg m2 at the shaft, rope holds {:.0} N", h.gearing.ratio, h.gearing.turns, h.rope.strength);
    let (first, before) = (h.stored(), e.ledger.work);
    let mut t = 0.;
    let (mut top, mut low, mut worst) = (0f64, f64::MAX, 0f64);
    while h.load.height < 0.9 + 2.4 - 0.4 && t < 30. {
        h.clutch = (t / 1.2f64).min(1.);
        h.brake = 0.;
        // A rope only ever loses energy, in every single step.
        e.advance(1. / 60., |s, dt| { let lost = h.work.rope; let w = h.step(s, dt); worst = worst.min(h.work.rope - lost); w });
        top = top.max(h.pull);
        if t > 1.5 { low = low.min(e.shaft.speed); }
        t += 1. / 60.;
    }
    let (work, gain) = (e.ledger.work - before, h.lifted());
    println!("The rope lost {:.1} J in all, and never less than {worst:.1e} J in a step", h.work.rope);
    assert!(worst > -1e-6 && h.work.rope > 0.);
    println!("Up {:.2} m in {t:.1} s. {work:.0} J from the engine, {gain:.0} J of height, {:.0} J slip, {:.0} gears, {:.0} sheaves, {:.0} rope. Pull up to {top:.0} N, speed not under {low:.1}", h.load.height - h.load.rest, h.work.slipped, h.work.gears, h.work.sheaves, h.work.rope);
    assert!((9. ..18.).contains(&t) && h.balance(first).abs() < 1e-3 * work && gain > 0.6 * work, "{} J missing", h.balance(first));
    assert!((work - h.work.taken).abs() < 1e-6 * work);
    // The brake holds it with the clutch off, and lets it down when released.
    h.clutch = 0.;
    h.brake = 1.;
    let mut rest = Shaft::new(1.);
    for _ in 0..4000 { h.step(&mut rest, TICK); }
    let held = h.shaft.angle;
    // The load still bobs on the rope for a while. The drum doesn't move at all.
    for _ in 0..160000 { h.step(&mut rest, TICK); }
    assert!(h.shaft.angle == held && h.load.speed.abs() < 1e-3, "It creeps {} rad, {} m/s", h.shaft.angle - held, h.load.speed);
    h.brake = 0.;
    for _ in 0..200000 { h.step(&mut rest, TICK); }
    println!("Let go, it lands with {:.0} J for the ground, and {:.2} m of rope stay on the drum", h.work.ground, h.wound());
    assert!(h.wound() >= 0. && h.rope.slack < 12., "{:.1} m of rope on the drum, {:.1} m paid out", h.wound(), h.rope.slack);
    assert!(h.load.height == h.load.rest && h.balance(first).abs() < 2e-3 * work, "{} J missing", h.balance(first));
    // From there it lifts again at once.
    let mut e = engine(model, Medium::EARTH);
    start(&mut e);
    let mut t = 0.;
    while h.load.height < h.load.rest + 0.3 && t < 20. { h.clutch = 1.; e.advance(1. / 60., |s, dt| h.step(s, dt)); t += 1. / 60.; }
    println!("Lifted again after {t:.1} s");
    assert!(t < 12.);
    // Nobody lets the clutch out at the top. The sheave stops the hook, and
    // something has to give.
    let (first, taken) = (h.stored() + h.work.lost() - h.work.taken, h.work.taken);
    while e.shaft.speed > 1. && !h.dropped && t < 60. {
        e.advance(1. / 60., |s, dt| h.step(s, dt));
        assert!(h.load.height <= h.reach.top - h.gearing.sheave + 1e-9, "The hook went through the sheave");
        t += 1. / 60.;
    }
    println!("Against the sheave it pulled with {:.0} N until {} after {t:.1} s", h.pull, if h.dropped { "the rope parted" } else { "the engine stalled" });
    let missing = h.stored() + h.work.lost() - h.work.taken - first;
    assert!(t < 60. && missing.abs() < 2e-3 * (h.work.taken - taken), "{missing} J missing");
    // Too much for the rope: it parts, and the load falls.
    let mut e = engine(model, Medium::EARTH);
    start(&mut e);
    let mut h = hoist(winch, 250.);
    h.rope.strength = 2600.;
    let mut t = 0.;
    while !h.dropped && t < 20. { h.clutch = 1.; h.brake = 0.; e.advance(1. / 60., |s, dt| h.step(s, dt)); t += 1. / 60.; }
    println!("A weak rope parts after {t:.1} s");
    assert!(h.dropped && h.pull == 0.);
    // Far more than it can lift stalls the engine through the clutch.
    let mut e = engine(model, Medium::EARTH);
    start(&mut e);
    let mut h = hoist(winch, 1300.);
    let mut t = 0.;
    while e.shaft.speed > 1. && t < 25. { h.clutch = 1.; h.brake = 0.; e.advance(1. / 60., |s, dt| h.step(s, dt)); t += 1. / 60.; }
    println!("Over a tonne stalls it after {t:.1} s, lifted {:.2} m", h.load.height - h.load.rest);
    assert!(t < 25.);
}
/// A blow sets the load swinging, a tight rope brings it back, and a slack or
/// broken one doesn't.
fn swings(winch: &Model) {
    let mut still = Shaft::new(1.);
    let hung = || { let mut h = hoist(winch, 250.); h.load.height = 1.6; h.shaft.angle += 0.7 / (h.gearing.drum * h.gearing.ratio); h.rope.slack = h.span(); h };
    let mut h = hung();
    // It stops bobbing on the rope first.
    for _ in 0..200000 { h.step(&mut still, TICK); }
    let first = h.balance(0.);
    h.shove(v3(125., 0., 0.));
    let given = h.work.struck;
    let (mut t, mut passes, mut last, mut far, mut high) = (0., vec![], h.load.sway.x, 0f32, h.load.height);
    let low = h.load.height;
    while passes.len() < 5 && t < 30. {
        h.step(&mut still, TICK);
        t += TICK;
        if h.load.sway.x * last < 0. { passes.push(t); }
        if h.load.sway.x != 0. { last = h.load.sway.x; }
        (far, high) = (far.max(h.load.sway.x.abs()), high.max(h.load.height));
    }
    let (period, line) = (passes[4] - passes[2], h.reach.top - low);
    let want = TAU * (line / 9.81).sqrt();
    println!("A blow of {given:.1} J swings the stone {far:.3} m out and {:.1} mm up, once in {period:.3} s. A pendulum takes {want:.3} s", (high - low) * 1e3);
    assert!((given - 0.5 * 125. * 125. / 250.).abs() < 1e-3 && (period / want - 1.).abs() < 0.02);
    // On a circle about the sheave it has to rise as it swings out.
    let rise = line - (line * line - (far * far) as f64).sqrt();
    assert!(((high - low) / rise - 1.).abs() < 0.15, "It rose {:.4} m and not {rise:.4}", high - low);
    assert!((h.balance(0.) - first).abs() < 1e-2 * given, "{} J missing", h.balance(0.) - first);
    // A blow from below throws it up. While the rope is slack nothing pulls it back to the middle.
    h.shove(v3(0., 500., 60.));
    let drift = h.load.drift;
    for _ in 0..1000 { h.step(&mut still, TICK); }
    assert!(h.load.speed > 1. && h.pull == 0. && (h.load.drift.y - drift.y).abs() < 0.02 * drift.y, "{:?} after {drift:?}, pull {}", h.load.drift, h.pull);
    let mut h = hung();
    h.shove(v3(125., 0., 0.));
    h.cut();
    for _ in 0..4000 { h.step(&mut still, TICK); assert!(h.load.drift.x > 0.48 || h.load.height == h.load.rest, "Something pulls on a cut rope"); }
    // Struck on the drum it turns, and the books know.
    let mut h = hung();
    let first = h.balance(0.);
    h.nudge(0.5);
    for _ in 0..4000 { h.step(&mut still, TICK); }
    assert!(h.work.struck > 0. && (h.balance(0.) - first).abs() < 1e-6 * h.stored(), "{} J missing", h.balance(0.) - first);
}
/// The pace of the pictures changes nothing, and neither does a finer step.
fn keeps_time(model: &Model) {
    let run = |parts: usize| { let mut e = engine(model, Medium::EARTH); e.levers.handle = 95.; for _ in 0..240 * parts { e.advance(1. / 60. / parts as f64, |_, _| 0.); if e.shaft.speed > 13. { e.levers.handle = 0.; } } e };
    let (a, b) = (run(1), run(50));
    println!("After 4 s in real time and in slow motion: {:.6} and {:.6} rad", a.shaft.angle, b.shaft.angle);
    assert!((a.shaft.angle - b.shaft.angle).abs() < 0.02 * a.shaft.angle);
    let one = |tick: f64| {
        let mut e = engine(model, Medium::EARTH);
        e.tick = tick;
        start(&mut e);
        // The governor hunts, so a few cycles say little about a step.
        self::run(&mut e, 20., 30, false);
        self::run(&mut e, 20., 90, false)
    };
    let (a, b) = std::thread::scope(|s| { let fine = s.spawn(|| one(0.5 * TICK)); (one(TICK), fine.join().unwrap()) });
    println!("With the usual step {:.1} W at {:.2} %, with half of it {:.1} W at {:.2} %", a.0, 100. * a.1, b.0, 100. * b.1);
    assert!((a.0 / b.0 - 1.).abs() < 0.02 && (a.1 / b.1 - 1.).abs() < 0.04, "{a:?} {b:?}");
}
fn bursts(model: &Model) {
    let mut e = engine(model, Medium::EARTH);
    start(&mut e);
    spin(&mut e, 1.);
    assert!(!e.burst);
    // A barrel worn thin, or a charge squeezed far too hard, gives way.
    e.build.bursts = 1.2 * e.peak;
    spin(&mut e, 1.);
    assert!(!e.burst);
    e.build.bursts = 0.3 * e.peak;
    e.levers.throttle = 1.;
    for _ in 0..240 { if !e.burst { e.advance(1. / 60., |s, dt| { let k = s.energy(); drag(s, 24., dt); k - s.energy() }); } }
    assert!(e.burst);
    // The gas pays for the pieces that fly.
    let (books, gone, hot) = (e.balance(0.), e.cylinder.joules, e.gas());
    let joules = e.burst_open();
    println!("At {:.1} bar it bursts. The pieces get {joules:.0} J of the gas", hot.pressure / 1e5);
    assert!(joules > 5. && joules < gone - e.cylinder.joules && e.gas().temperature < hot.temperature);
    assert!((e.balance(0.) - books).abs() < 1e-6 * gone.abs(), "{} J went missing", e.balance(0.) - books);
}
/// Lost parts take their weight and their job with them.
fn loses(model: &Model) {
    let part = |n: &str| { let mut gone = vec![false; model.parts.len()]; for (p, g) in model.parts.iter().zip(&mut gone) { if p.name.contains(n) { *g = true; } } assert!(gone.contains(&true), "No {n}"); gone };
    let running = || { let mut e = engine(model, Medium::EARTH); start(&mut e); spin(&mut e, 1.); e };
    for (name, fires) in [("connecting rod", false), ("magnets", false), ("tank", false), ("camshaft", false), ("exhaust pipe", true)] {
        let mut e = running();
        let (inertia, speed) = (e.build.turns, e.shaft.speed);
        e.refit(model, &part(name)).unwrap();
        assert!(e.shaft.speed == speed && e.build.turns <= inertia);
        spin(&mut e, 2.);
        let before = e.fires;
        spin(&mut e, 2.);
        println!("Without its {name} it turns at {:.1} rad/s and burned {} times in 2 s", e.shaft.speed, e.fires - before);
        assert!((e.fires > before) == fires && (e.shaft.speed < 0.97 * speed) != fires, "Without its {name}");
    }
    // A blow on the crank or the handle is in the books.
    let mut e = running();
    let (first, motion) = (e.balance(0.), e.motion());
    e.nudge(-20., false);
    e.nudge(0.3, true);
    assert!(e.motion() < motion && e.ledger.struck < 0. && (e.balance(0.) - first).abs() < 1e-9 * motion);
    // Without a carburettor the petrol stays where it is, but for what runs out of the open pipe.
    let mut e = running();
    let petrol = e.petrol;
    e.refit(model, &part("carburettor")).unwrap();
    assert!(e.petrol == petrol);
    spin(&mut e, 10.);
    println!("From the open pipe {:.0} g of {:.0} g of petrol ran out in 10 s", e.spilled * 1e3, petrol * 1e3);
    assert!(e.spilled > 0.01 && e.spilled < 0.2 * petrol && (e.petrol + e.spilled - petrol).abs() < 1e-9);
    e.refit(model, &part("tank")).unwrap();
    assert!(e.petrol == 0. && (e.spilled - petrol).abs() < 1e-9);
    // Without its silencer the exhaust is short, and what was in it is outside.
    let mut e = running();
    let (first, room, pressure) = (e.balance(0.), e.pipe.volume, e.pipe.pressure());
    e.refit(model, &part("silencer")).unwrap();
    println!("Without a silencer the exhaust holds {:.2} of {:.2} litres", e.pipe.volume * 1e3, room * 1e3);
    assert!(e.pipe.volume < 0.4 * room && (e.pipe.pressure() / pressure - 1.).abs() < 1e-9 && (e.balance(0.) - first).abs() < 1e-6);
    let mut e = running();
    let (motion, work, inertia) = (e.motion(), e.ledger.work, e.build.turns);
    e.refit(model, &part("flywheel")).unwrap();
    println!("Without flywheels {:.3} of {inertia:.3} kg m2 turn", e.build.turns);
    assert!(e.build.turns < 0.2 * inertia && (e.ledger.work - work - (motion - e.motion())).abs() < 1e-6 * motion);
}
/// In a closed box an engine uses up the air and stops.
fn suffocates(model: &Model) {
    let mut e = engine(model, Medium::EARTH);
    start(&mut e);
    let mut room = Space::filled(0.12, &State::of(Medium::EARTH, 293.));
    e.give();
    let inside = |e: &Motor| (0..KINDS).map(|k| e.cylinder.kg[k] + e.manifold.kg[k] + e.pipe.kg[k]).sum::<f64>();
    let (kg, petrol) = (total(&room.kg) + inside(&e), e.petrol);
    let (mut t, speed) = (0., e.shaft.speed);
    while e.shaft.speed > 0.4 * speed && t < 240. {
        e.within(room.state(), 9.81);
        e.advance(1. / 30., |s, dt| { let k = s.energy(); drag(s, 8., dt); k - s.energy() });
        let (gas, joules) = e.give();
        for (a, b) in room.kg.iter_mut().zip(&gas) { *a = (*a + b).max(0.); }
        room.joules += joules;
        // The walls of the box keep it from cooking.
        room.soak(293., 293., 60., 1. / 30.);
        t += 1. / 30.;
    }
    let s = room.state();
    println!("In a box of 120 litres it dies after {t:.0} s, with {:.1} % of oxygen left and at {:.2} bar", 100. * s.mix[OXYGEN], s.pressure / 1e5);
    assert!(t < 240. && s.mix[OXYGEN] < 0.16 && s.mix[CARBONIC] > 0.04);
    let now = total(&room.kg) + inside(&e);
    assert!((now - kg - (petrol - e.petrol)).abs() < 1e-6 * kg, "{} kg of gas went missing", now - kg - (petrol - e.petrol));
}

fn main() {
    let model = Model::load("engine").unwrap();
    let winch = Model::load("winch").unwrap();
    let b = Build::of(&model, &[]).unwrap();
    println!("Swept {:.0} ml, compression {:.2}, {:.1} kg slide, {:.2} kg m2 turn, bursts at {:.0} bar", b.swept() * 1e6, b.volume(PI) / b.volume(0.), b.slides, b.turns, b.bursts / 1e5);
    std::thread::scope(|s| {
        s.spawn(|| starts_and_works(&model));
        s.spawn(|| wants_petrol_and_air(&model));
        s.spawn(|| stalls(&model));
        s.spawn(|| lifts(&model, &winch));
        s.spawn(|| swings(&winch));
        s.spawn(|| keeps_time(&model));
        s.spawn(|| bursts(&model));
        s.spawn(|| loses(&model));
        s.spawn(|| suffocates(&model));
    });
    println!("ok");
}
