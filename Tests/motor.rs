//! The engine runs on its own laws, and its energy adds up.
use hewn::gas::*;
use hewn::machine::Model;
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
    // One that already runs dies when its air is taken away.
    let mut e = engine(model, Medium::EARTH);
    start(&mut e);
    spin(&mut e, 1.);
    e.surround(Medium::VACUUM);
    spin(&mut e, 1.);
    let fires = e.fires;
    let mut last = e.shaft.speed;
    // Nothing burns, so the wheels only coast, slower every two seconds.
    for _ in 0..20 {
        spin(&mut e, 2.);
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
    let (mut top, mut low) = (0f64, f64::MAX);
    while h.load.height < 0.9 + 2.4 - 0.4 && t < 30. {
        h.clutch = (t / 1.2f64).min(1.);
        h.brake = 0.;
        e.advance(1. / 60., |s, dt| h.step(s, dt));
        top = top.max(h.pull);
        if t > 1.5 { low = low.min(e.shaft.speed); }
        t += 1. / 60.;
    }
    let (work, gain) = (e.ledger.work - before, h.lifted());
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
    println!("Let go, it lands with {:.0} J for the ground", h.work.ground);
    assert!(h.load.height == h.load.rest && h.balance(first).abs() < 2e-3 * work, "{} J missing", h.balance(first));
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
    for _ in 0..240 { e.advance(1. / 60., |s, dt| { let k = s.energy(); drag(s, 24., dt); k - s.energy() }); }
    assert!(e.burst);
}

fn main() {
    let model = Model::load("engine").unwrap();
    let winch = Model::load("winch").unwrap();
    let b = Build::of(&model).unwrap();
    println!("Swept {:.0} ml, compression {:.2}, {:.1} kg slide, {:.2} kg m2 turn, bursts at {:.0} bar", b.swept() * 1e6, b.volume(PI) / b.volume(0.), b.slides, b.turns, b.bursts / 1e5);
    std::thread::scope(|s| {
        s.spawn(|| starts_and_works(&model));
        s.spawn(|| wants_petrol_and_air(&model));
        s.spawn(|| stalls(&model));
        s.spawn(|| lifts(&model, &winch));
        s.spawn(|| keeps_time(&model));
        s.spawn(|| bursts(&model));
    });
    println!("ok");
}
