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
    // The hoist lets go of it at once, and nothing stays behind in the air.
    let (at, b) = (w.housing.release.falling.chips[0].pose.origin, w.machines.all[1].body());
    assert!(b.trace(at - b.place.x * 2., at + b.place.x * 2.).is_none_or(|t| t.part != LOAD), "It is still there");
    let start = w.housing.release.falling.chips[0].pose.origin.y;
    for _ in 0..360 { w.step(eye, STEP); }
    let node = w.survival.nodes.iter().flat_map(|n| &n.objects).find(|o| o.milligrams() == kg);
    let y = w.housing.release.falling.chips.first().map(|c| c.pose.origin.y);
    println!("The rope parted at {high:.2} m. The stone fell from {start:.2} to {y:?}, on the ground: {}", node.is_some());
    assert!(node.is_some() || y.is_some_and(|y| y < start - 0.8 * high as f32));
}
/// A blow against one part, hard enough to break it.
fn smash(w: &mut World, i: usize, name: &str) {
    let b = w.machines.all[i].body().clone();
    let part = b.model.parts.iter().position(|p| p.name.contains(name)).unwrap();
    let mut hit = None;
    b.faces(V3::splat(-1e6), V3::splat(1e6), &mut |m, first, end| if hit.is_none() && b.owner(first) == Some(part) {
        let t = &m.v[first as usize..end as usize];
        let n = unit(cross(t[1].pos() - t[0].pos(), t[2].pos() - t[0].pos()));
        hit = Some((first, (t[0].pos() + t[1].pos() + t[2].pos()) / 3., n));
    });
    let (face, point, n) = hit.unwrap();
    Machines::struck(w, &WoodImpact { surface: Impact::Machine, source: i as i32, face, point, normal: n, motion: -n, energy: 4e4, momentum: 1., ..WoodImpact::default() }, 0.001);
    assert!(!w.machines.all[i].body().has(&b.model.parts[part].name), "The {name} held");
}
fn loses_parts() {
    let (mut w, eye) = world();
    run_up(&mut w, eye);
    let (turns, speed) = { let m = engine(&mut w); (m.build.turns, m.shaft.speed) };
    let before = 0.5 * turns * speed * speed;
    smash(&mut w, 0, "flywheel");
    let m = engine(&mut w);
    let (after, taken) = (m.build.turns, before - 0.5 * m.build.turns * m.shaft.speed * m.shaft.speed);
    w.step(eye, STEP);
    let flown: f32 = w.ordnance.swarm.all.iter().map(|f| f.energy()).sum();
    println!("A flywheel took {:.3} of {turns:.3} kg m2 along and {taken:.0} J. Its pieces fly with {flown:.0} J", turns - after);
    assert!(after < 0.7 * turns && !w.ordnance.swarm.all.is_empty());
    // The two halves carry off the turning of the wheel. The blow added a quarter of its own 40 kJ at most.
    assert!(flown > 0.3 * taken as f32 && flown < 1.1 * taken as f32 + 1e4);
    smash(&mut w, 0, "connecting rod");
    let at = |w: &World| { let b = w.machines.all[0].body(); b.pose[b.model.joint("piston").unwrap()].origin.y };
    let (rest, fires) = (at(&w), engine(&mut w).fires);
    for _ in 0..240 { w.step(eye, STEP); }
    assert!(at(&w) == rest && engine(&mut w).fires == fires && engine(&mut w).shaft.speed < speed);
}
fn hangs() {
    let (mut w, eye) = world();
    let h = w.machines.hoist(1).unwrap();
    let (c, place) = (h.cargo.as_ref().unwrap().pose.origin, h.body.place);
    // The stone stands in the way, and so does the rope above it.
    let across = place.direction(X) * 2.;
    let t = w.machines.all[1].body().trace(c - across, c + across).unwrap();
    assert!(t.part == LOAD && distance(t.point, c) < 0.5);
    let high = c + Y * 1.4;
    let t = w.machines.all[1].body().trace(high - across, high + across).unwrap();
    assert!(t.part == ROPE, "Nothing but {} up there", t.part);
    // A blunt push leaves the rope whole. An edge goes through it.
    let mut face = None;
    let b = w.machines.all[1].body().clone();
    b.faces(high - V3::splat(3.), high + V3::splat(3.), &mut |_, first, _| if b.owner(first) == Some(ROPE) { face = Some(first); });
    let blow = |thickness: f32, energy: f32| WoodImpact { surface: Impact::Machine, source: 1, face: face.unwrap(), point: high, normal: t.normal, motion: -t.normal, thickness, energy, momentum: 0.5, ..WoodImpact::default() };
    Machines::struck(&mut w, &blow(0., 12.), 0.001);
    w.step(eye, STEP);
    assert!(w.machines.hoist(1).unwrap().cargo.is_some());
    Machines::struck(&mut w, &blow(0.001, 12.), 0.00001);
    w.step(eye, STEP);
    assert!(w.machines.hoist(1).unwrap().cargo.is_none() && w.housing.release.loose.len() + w.housing.release.falling.chips.len() > 0);
    println!("An edge cuts the rope and the stone comes off");
}
/// Springs give way and carry nothing along that stands still.
fn springs() {
    let mut b = Body::new("engine", engine::frames::Frame { origin: v3(3., 1., -2.), ..Default::default() }).unwrap();
    b.set("intake valve", 0.009);
    b.settle();
    b.settle();
    let i = b.model.parts.iter().position(|p| p.name == "intake spring").unwrap();
    let p = &b.model.parts[i];
    let f = b.pose[p.joint];
    let mut worst = 0f32;
    for v in p.shape.v.iter().step_by(7) { worst = worst.max(length(b.velocity(i, f.point(v.pos()), STEP as f32))); }
    println!("A spring at rest under load moves at {worst:.1e} m/s");
    assert!(length(f.y) < 0.85 && worst < 1e-3);
    // A line at a wire of it ends on that wire.
    let t = p.shape.v.chunks_exact(3).max_by(|a, b| a[0].pos().y.total_cmp(&b[0].pos().y)).unwrap();
    let c = f.point((t[0].pos() + t[1].pos() + t[2].pos()) / 3.);
    let hit = b.trace(c + Y * 0.0005 + X * 0.0001, c - Y * 0.0005 + X * 0.0001);
    assert!(hit.is_none_or(|h| distance(h.point, c) < 0.001));
}
/// Whatever hits a moving part gets its push from that part, and the books of
/// the engine know about both.
fn knocks() {
    let (mut w, eye) = world();
    // At rest a blow sets the wheel turning.
    let b = w.machines.all[0].body().clone();
    let (rim, i) = (b.place.point(v3(0.29, 0.34, 0.20)), b.model.parts.iter().position(|p| p.name.contains("flywheel") && p.centre.z > 0.).unwrap());
    let first = engine(&mut w).balance(0.);
    w.machines.recoil(0, i, rim, Y * -30.);
    let m = engine(&mut w);
    let want = 30. * 0.29 / m.build.turns;
    println!("A blow at the rim turns it at {:.3} rad/s, and by its lever at {want:.3}", m.shaft.speed);
    assert!((m.shaft.speed.abs() / want - 1.).abs() < 0.1 && (m.balance(0.) - first).abs() < 1e-6);
    let way = m.shaft.speed.signum();
    m.nudge(-m.shaft.speed * m.build.turns, false);
    run_up(&mut w, eye);
    // The same blow helps on one side of the wheel and hinders on the other.
    for (side, helps) in [(0.29, true), (-0.29, false)] {
        let speed = engine(&mut w).shaft.speed;
        w.machines.recoil(0, i, b.place.point(v3(side, 0.34, 0.20)), Y * -10. * way as f32);
        assert!((engine(&mut w).shaft.speed > speed) == helps);
    }
    // A stone and a splinter thrown at the running wheel leave its books in order.
    let (first, struck, speed) = { let m = engine(&mut w); (m.balance(0.), m.ledger.struck, m.shaft.speed) };
    let mut t = Thrown::new(dressed_stone(V3::splat(0.07), 3, 77));
    t.pose.origin = b.place.point(v3(0.2, 1.3, 0.20));
    t.velocity = Y * -9.;
    w.actions.airborne.moving.push(t);
    let mut shape = Mesh::default();
    shape.cuboid(V3::ZERO, X * 0.004, Y * 0.004, Z * 0.004, 0xffffff, STEEL);
    let from = b.place.point(v3(-0.2, 1.4, 0.20));
    w.ordnance.release(engine::ballistics::Fragment::new(0, engine::ballistics::Origin::Casing, 0.004, shape, vec![], engine::frames::Frame { origin: from, ..Default::default() }, Y * -300., V3::ZERO));
    let mut most = 0f32;
    for _ in 0..40 {
        w.step(eye, STEP);
        for s in &w.actions.airborne.moving { most = most.max(length(s.velocity)); }
    }
    let m = engine(&mut w);
    println!("A stone and a splinter gave the wheel {:.2} J, {:.1e} J are missing. The stone flew at {most:.1} m/s at most", m.ledger.struck - struck, m.balance(0.) - first);
    assert!(m.ledger.struck != struck && (m.balance(0.) - first).abs() < 1e-3 * m.motion() && (m.shaft.speed - speed).abs() < 3.);
    // The rim runs at some 9 m/s. Nothing leaves it much faster than both together.
    assert!(most < 20.);
}
/// With the clutch in pieces the winch is on its own, and the load comes down.
fn lets_go() {
    let (mut w, eye) = world();
    run_up(&mut w, eye);
    for _ in 0..420 { let h = w.machines.hoist(1).unwrap(); h.winch.clutch = 1.; h.winch.brake = 0.; w.step(eye, STEP); }
    let (high, slipped) = { let l = &w.machines.hoist(1).unwrap().winch; (l.load.height, l.work.slipped) };
    smash(&mut w, 0, "clutch leather");
    for _ in 0..120 { w.step(eye, STEP); }
    let h = &w.machines.hoist(1).unwrap().winch;
    println!("Without its clutch the load sank {:.2} m in a second, at {:.2} m/s", high - h.load.height, -h.load.speed);
    assert!(h.work.slipped == slipped && h.clutch == 1. && h.load.height < high - 0.05);
    assert!(engine(&mut w).shaft.speed > 25.);
}
/// Broken fuel lines and tanks lose their petrol, and only that.
fn runs_dry() {
    let (mut w, eye) = world();
    let petrol = engine(&mut w).petrol;
    smash(&mut w, 0, "carburettor");
    assert!(engine(&mut w).petrol == petrol && w.machines.all[0].body().has("petrol"));
    smash(&mut w, 0, "tank");
    w.step(eye, STEP);
    let kg: f64 = w.ordnance.steel();
    let m = engine(&mut w);
    assert!(m.petrol == 0. && (m.spilled - petrol).abs() < 1e-9 && !w.machines.all[0].body().has("petrol"));
    println!("{:.2} kg of petrol ran out, {kg:.2} kg of metal came off", petrol);
}
/// In a room without any landscape a machine is as solid as anywhere else.
fn indoors() {
    let (mut w, eye) = world();
    let place = w.machines.all[0].body().place;
    w.room = Some(hewn::ordnance::Room::new(place.origin, v3(6., 5., 6.)));
    let (a, z) = (place.point(v3(0., 0., 1.2)), place.point(v3(0., 0., 0.35)));
    assert!(distance(w.constrain(z.xz(), a.xz(), 0.), z.xz()) > 0.02, "A walker goes through it in a room");
    assert!(w.constrain(place.point(v3(0., 0., 1.3)).xz(), a.xz(), 0.) == place.point(v3(0., 0., 1.3)).xz());
    let mut shape = Mesh::default();
    shape.cuboid(V3::ZERO, X * 0.004, Y * 0.004, Z * 0.004, 0xffffff, STEEL);
    let from = place.point(v3(0., 0.55, 1.5));
    w.ordnance.release(engine::ballistics::Fragment::new(0, engine::ballistics::Origin::Casing, 0.004, shape, vec![], engine::frames::Frame { origin: from, ..Default::default() }, place.z * -200., V3::ZERO));
    let mut near = f32::MAX;
    for _ in 0..30 { w.step(eye, STEP); for f in &w.ordnance.swarm.all { near = min(near, dot(f.pose.origin - place.origin, place.z)); } }
    println!("In a room a splinter came to {near:.2} m of the cylinder");
    assert!(near > -0.35, "A splinter went through the engine");
}
/// Arrows and falling timber meet a machine as they meet anything else.
fn meets() {
    let (mut w, eye) = world();
    let place = w.machines.all[0].body().place;
    let stem = |id: u64, length: f32, thick: f32| {
        let mut shape = Mesh::default();
        shape.cuboid(V3::ZERO, X * thick, Y * (0.5 * length), Z * thick, 0x9a7a50, TIMBER);
        let mut a = Artifact { item: Item::Arrow, id, length, diameter: 2. * thick, shape, ..Artifact::default() };
        a.set_mass((4. * thick * thick * length * 600. * 1e6) as i64);
        std::sync::Arc::new(a)
    };
    // One goes at the wooden grip of the handle, one at the iron of the barrel.
    let grip = { let b = w.machines.all[0].body(); let p = b.model.parts.iter().find(|p| p.name == "handle grip").unwrap(); b.pose[p.joint].point((p.low + p.high) * 0.5) };
    let barrel = place.point(v3(0., 0.62, 0.));
    for (id, at, side) in [(501, grip, -place.x), (502, barrel, place.z)] {
        let from = at + side * 0.6;
        w.actions.bow.shafts.push(Shaft::new(from, unit(at - from) * 30., stem(id, 0.6, 0.004)));
    }
    for _ in 0..12 { w.step(eye, STEP); }
    let find = |w: &World, id: u64| w.actions.bow.shafts.iter().find(|s| s.object.id == id).cloned();
    let stuck = find(&w, 501).unwrap();
    assert!(stuck.impact == Impact::Machine && distance(stuck.point, grip) < 0.1, "It is {:?} at {:.2} m", stuck.impact, distance(stuck.point, grip));
    assert!(find(&w, 502).is_none_or(|s| s.impact != Impact::Machine), "An arrow sticks in cast iron");
    // The handle turns, and the arrow goes round with it.
    engine(&mut w).levers.handle = 95.;
    for _ in 0..30 { w.step(eye, STEP); }
    let now = find(&w, 501).unwrap();
    println!("An arrow in the handle went {:.2} m round with it", distance(now.point, stuck.point));
    assert!(now.impact == Impact::Machine && distance(now.point, stuck.point) > 0.05);
    // Machines aren't saved. The arrow is saved as one that falls, and stays put here.
    hewn::archive::capture(&mut w, eye, 0.).unwrap();
    let kept = find(&w, 501).unwrap();
    assert!(kept.impact == Impact::Machine && kept.velocity == now.velocity && kept.point == now.point);
    // The nearest face of a machine is found for timber, and a blow reaches it.
    let p = place.point(v3(0.30, 0.34, 0.24));
    let mut near = None;
    w.timber_solids(p, 0.08, |_, n, gap, face| near = Some((n, gap, face)));
    let (n, gap, face) = near.expect("a flywheel next to the log");
    let strike = TimberStrike { point: p - n * (0.08 + gap), normal: n, joules: 3e5, impulse: 400., ..Default::default() };
    let before = w.machines.all[0].body().present().count();
    w.timber_house(&strike, face);
    w.finish_timber();
    let after = w.machines.all[0].body().present().count();
    println!("A falling trunk broke {} parts", before - after);
    assert!(after < before);
    // Nobody appears inside it.
    let at = place.point(v3(0., 0., 0.05));
    let e = w.spawn_near(Eye { p: at + Y * 1.58, ..eye }, eye, 9).unwrap();
    assert!(distance(e.p.xz(), at.xz()) > 0.3, "Somebody appeared in the engine");
}
/// The burst of a shell takes a machine apart, and nothing of it vanishes.
fn blown() {
    let (mut w, eye) = world();
    let kg = |w: &World| -> f64 { w.machines.all.iter().map(|m| { let b = m.body(); b.present().map(|(i, _)| b.kg(i)).sum::<f64>() }).sum() };
    let (before, at) = (kg(&w), w.machines.all[0].body().place.point(v3(0.8, 0.7, 0.5)));
    let mut shape = Mesh::default();
    shape.cuboid(V3::ZERO, X * 0.03, Y * 0.03, Z * 0.03, 0xffffff, STEEL);
    let mass = 1.7f32;
    let to = w.machines.all[0].body().place.point(v3(0., 0.62, 0.));
    let f = engine::ballistics::Fragment::new(0, engine::ballistics::Origin::Casing, mass, shape, vec![], engine::frames::Frame { origin: at, ..Default::default() }, unit(to - at) * 700., V3::ZERO);
    w.ordnance.release(f);
    for _ in 0..30 { w.step(eye, STEP); }
    let flown: f64 = w.ordnance.steel();
    println!("A splinter at 700 m/s knocked {:.2} kg off, and {:.2} kg lie around", before - kg(&w), flown - mass as f64);
    assert!(kg(&w) < before - 0.05 && ((before - kg(&w)) - (flown - mass as f64)).abs() < 0.03 * before.min(20.), "Parts vanished");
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
    // The load on the hook and its slings open like the rest.
    let (mut w, eye) = world();
    let hang = |w: &mut World| w.machines.hoist(1).unwrap().cargo.as_ref().unwrap().pose;
    let (pose, n) = (hang(&mut w), unit(v3(0.6, 0., 0.8)));
    let before = |w: &World| w.moving.v.iter().filter(|v| distance(v.pos(), pose.origin) < 0.45 && dot(v.pos() - pose.origin, n) > 0.001).count();
    w.step(eye, STEP);
    let whole = before(&w);
    w.look = Some(Look::at(pose.origin, 0.3, n, 0.));
    w.step(eye, STEP);
    println!("{whole} corners of the load before the plane, {} once it is open", before(&w));
    assert!(whole > 100 && before(&w) == 0, "The load stays whole");
}
/// It keeps the rain off, holds loose soil back and stops a reaching hand.
fn shelters() {
    let (mut w, _) = world();
    let b = w.machines.all[0].body().place;
    let (under, a, z) = (b.point(v3(0., 0.01, 0.)), b.point(v3(-0.15, 0.567, 1.)), b.point(v3(-0.15, 0.567, -1.)));
    let shut = |w: &World| (hewn::nature::roofed(w, under), !hewn::actions::Actions::clear(w, a, z), !forage::clear_sight(w, a, z),
        hewn::nature::solid(&w.housing, &w.ordnance.plates, &w.machines, &w.rock_index, &w.props, &w.forest, a, z));
    assert_eq!(shut(&w), (true, true, true, true));
    w.machines = Default::default();
    assert_eq!(shut(&w), (false, false, false, false), "something else stands there");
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
                let pieces = c.shatter(i, &[Plane::through(mid + n * 0.00003, n)]);
                let kg: f64 = pieces.iter().map(|m| m.1).sum();
                assert!(pieces.len() > 1, "{name}: {} stayed in one piece", p.name);
                assert!((kg / b.kg(i) - 1.).abs() < 1e-3 || b.kg(i) < 1e-4, "{name}: {} weighs {:.5} kg and its halves {kg:.5}", p.name, b.kg(i));
            }
        }
        let kg: f64 = b.present().map(|(i, _)| b.kg(i)).sum();
        println!("The {name} has {} parts and weighs {kg:.1} kg", b.model.parts.len());
    }
}
fn main() {
    std::thread::scope(|s| {
        for (name, f) in [("solid", solid as fn()), ("strikes", strikes), ("bursts", bursts), ("drops", drops), ("only looks", only_looks), ("parts", parts_are_solid), ("loses parts", loses_parts), ("hangs", hangs), ("blown", blown), ("meets", meets), ("springs", springs), ("knocks", knocks), ("lets go", lets_go), ("runs dry", runs_dry), ("indoors", indoors), ("shelters", shelters)] {
            std::thread::Builder::new().name(name.into()).stack_size(16 << 20).spawn_scoped(s, f).unwrap();
        }
    });
    println!("ok");
}
