//! A machine is part of the world. It blocks, strikes, breaks and drops what
//! it carries, and looking inside changes nothing.
use hewn::engine_exhibit::EngineExhibit;
use hewn::exhibit::*;
use hewn::machines::*;
use hewn::motor::Motor;
use hewn::slicing::{Look, Plane, volume};

const STEP: f64 = 1. / 120.;
fn world() -> (Box<World>, Eye) {
    let mut w = Box::new(World::new());
    w.style = BedStyle::Joined;
    w.build(None).unwrap();
    let mut eye = w.camera(0.);
    let _ = EngineExhibit::new(&mut w).unwrap();
    // Somebody stands by, well out of reach.
    let at = w.machines.all[0].body().place.point(v3(0.2, 0., 3.2));
    eye.p = up(at.xz(), w.floor(at.xz()) + 1.58);
    w.body.start(eye, false);
    (w, eye)
}
fn engine(w: &mut World) -> &mut Motor { &mut w.machines.engine(0).unwrap().motor }
/// Start it by hand and let it settle.
fn run_up(w: &mut World, eye: Eye) {
    for i in 0..720 {
        let m = engine(w);
        m.levers.handle = if i < 400 && m.shaft.speed < 13. { 95. } else { 0. };
        w.step(eye, STEP);
        if engine(w).shaft.speed > 29. { break; }
    }
    assert!(engine(w).shaft.speed > 29., "It doesn't run");
    engine(w).levers.handle = 0.;
}
fn solid() {
    let (mut w, eye) = world();
    let b = w.machines.all[0].body().clone();
    // A line through the flywheel meets it, and so does the general query.
    let (from, to) = (b.place.point(v3(-0.15, 0.567, 1.)), b.place.point(v3(-0.15, 0.567, -1.)));
    let touch = b.trace(from, to).expect("a flywheel in the way");
    let mut hit = V3::ZERO;
    assert_eq!(sweep_contact(&*w, from, to, &mut hit), Impact::Machine);
    assert!(distance(hit, touch.point) < 1e-3 && b.model.parts[touch.part].name.contains("flywheel"), "{}", b.model.parts[touch.part].name);
    // Nobody walks through it.
    let (a, z) = (b.place.point(v3(0., 0., 1.2)), b.place.point(v3(0., 0., 0.35)));
    let stopped = w.constrain(z.xz(), a.xz(), w.floor(a.xz()));
    assert!(distance(stopped, z.xz()) > 0.02, "The engine lets a walker in");
    // A stone thrown at the crankcase bounces off it.
    let stone = dressed_stone(V3::splat(0.07), 3, 77);
    let mut t = Thrown::new(stone);
    let start = b.place.point(v3(1.6, 0.45, 0.));
    t.pose.origin = start;
    t.velocity = b.place.direction(v3(-9., 1., 0.));
    w.actions.airborne.moving.push(t);
    let mut nearest = f32::MAX;
    for _ in 0..90 { w.step(eye, STEP); for s in &w.actions.airborne.moving { nearest = min(nearest, dot(s.pose.origin - b.place.origin, b.place.x)); } }
    println!("A thrown stone came to {nearest:.2} m of the crankshaft");
    assert!(nearest > 0.05 && nearest < 0.6);
}
fn strikes() {
    let (mut w, eye) = world();
    run_up(&mut w, eye);
    // Lean an arm into the spinning wheel.
    let b = w.machines.all[0].body().clone();
    let rim = b.place.point(v3(0., 0.34 + 0.30, 0.20));
    let mut close = eye;
    close.p += rim - w.body.pose[anatomy::L_FORE].origin;
    w.body.place(close, V3::ZERO, V3::ZERO, 0.);
    let speed = engine(&mut w).shaft.speed;
    assert!(w.body.wounds.is_empty());
    for _ in 0..12 { w.machine_contact(STEP as f32); }
    println!("The wheel hurt {} cells of the arm and slowed from {speed:.3} to {:.3} rad/s", w.body.wounds.len(), engine(&mut w).shaft.speed);
    assert!(!w.body.wounds.is_empty() && engine(&mut w).shaft.speed < speed);
}
fn bursts() {
    let (mut w, eye) = world();
    run_up(&mut w, eye);
    let kg = |w: &World| -> f64 { let b = w.machines.all[0].body(); b.present().filter(|(_, p)| p.name == "barrel" || p.name == "liner").map(|(i, _)| b.kg(i)).sum() };
    let before = kg(&w);
    // A flaw in the casting. The next strong flame finds it.
    engine(&mut w).build.bursts = 4e5;
    for _ in 0..240 { w.step(eye, STEP); if engine(&mut w).burst { break; } }
    for _ in 0..2 { w.step(eye, STEP); }
    let flown: f64 = w.ordnance.swarm.all.iter().map(|f| f.mass as f64).sum();
    println!("The cylinder burst into {} pieces of {flown:.2} kg, from {before:.2} kg", w.ordnance.swarm.all.len());
    assert!(engine(&mut w).burst && w.ordnance.swarm.all.len() >= 8 && kg(&w) == 0. && (flown - before).abs() < 0.02 * before);
    // What is left coasts: nothing burns, and each second it turns slower.
    let burned = engine(&mut w).ledger.burned;
    let mut last = engine(&mut w).shaft.speed;
    for _ in 0..12 {
        for _ in 0..120 { w.step(eye, STEP); }
        let m = engine(&mut w);
        assert!(m.ledger.burned == burned && m.shaft.speed < last, "It runs without a cylinder, from {last:.2} to {:.2} rad/s", m.shaft.speed);
        last = m.shaft.speed;
    }
    println!("Without its cylinder it coasted down to {last:.1} rad/s in 12 s");
}
fn drops() {
    let (mut w, eye) = world();
    run_up(&mut w, eye);
    for _ in 0..360 { let h = w.machines.hoist(1).unwrap(); h.winch.clutch = 1.; h.winch.brake = 0.; w.step(eye, STEP); }
    let h = w.machines.hoist(1).unwrap();
    let high = h.winch.load.height - h.winch.load.rest;
    assert!(high > 0.3, "It rose {high}");
    let kg = h.cargo.as_ref().unwrap().object.milligrams();
    h.winch.rope.strength = 100.;
    w.step(eye, STEP);
    assert!(w.machines.hoist(1).unwrap().cargo.is_none() && w.housing.release.loose.len() == 1);
    let start = w.housing.release.falling.chips[0].pose.origin.y;
    for _ in 0..360 { w.step(eye, STEP); }
    let node = w.survival.nodes.iter().flat_map(|n| &n.objects).find(|o| o.milligrams() == kg);
    let y = w.housing.release.falling.chips.first().map(|c| c.pose.origin.y);
    println!("The rope parted at {high:.2} m. The stone fell from {start:.2} to {y:?}, on the ground: {}", node.is_some());
    assert!(node.is_some() || y.is_some_and(|y| y < start - 0.8 * high as f32));
}
fn only_looks() {
    let run = |look: bool| {
        let (mut w, eye) = world();
        let b = w.machines.all[0].body().place;
        for i in 0..240 {
            if look { w.look = Some(Look::at(b.point(Y * 0.7), 0.25, b.z, 0.3 - 0.001 * i as f32)); }
            engine(&mut w).levers.handle = if i < 200 { 95. } else { 0. };
            w.step(eye, STEP);
        }
        let shown = w.moving.v.len();
        let m = engine(&mut w);
        (m.shaft.angle.to_bits(), m.shaft.speed.to_bits(), m.cylinder.joules.to_bits(), m.petrol.to_bits(), shown)
    };
    let (a, b) = (run(false), run(true));
    println!("{} faces shown closed, {} open", a.4 / 3, b.4 / 3);
    assert!((a.0, a.1, a.2, a.3) == (b.0, b.1, b.2, b.3) && a.4 != b.4);
}
fn parts_are_solid() {
    for name in ["engine", "winch"] {
        let b = Body::new(name, engine::frames::Frame::default()).unwrap();
        for (i, p) in b.present() {
            let v = volume(&p.shape);
            assert!(p.drawn || v > 0., "{name}: {} has no volume", p.name);
            // Halves of any part add up to the part.
            if p.whole || p.drawn { continue; }
            let mid = (p.low + p.high) * 0.5;
            for n in [Z, unit(v3(0.3, 0.9, 0.2))] {
                let mut c = b.clone();
                let pieces = c.shatter(i, &[Plane::through(mid + n * 0.00013, n)]);
                let kg: f64 = pieces.iter().map(|m| m.1).sum();
                assert!((kg / b.kg(i) - 1.).abs() < 1e-3 || b.kg(i) < 1e-4, "{name}: {} weighs {:.5} kg and its halves {kg:.5}", p.name, b.kg(i));
            }
        }
        let kg: f64 = b.present().map(|(i, _)| b.kg(i)).sum();
        println!("The {name} has {} parts and weighs {kg:.1} kg", b.model.parts.len());
    }
}
fn main() {
    std::thread::scope(|s| {
        for (name, f) in [("solid", solid as fn()), ("strikes", strikes), ("bursts", bursts), ("drops", drops), ("only looks", only_looks), ("parts", parts_are_solid)] {
            std::thread::Builder::new().name(name.into()).stack_size(16 << 20).spawn_scoped(s, f).unwrap();
        }
    });
    println!("ok");
}
