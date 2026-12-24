use hewn::archive;
use hewn::blood_art::blood_art;
use hewn::practice::*;
use hewn::walker::Walker;
use anatomy::*;
use std::sync::Arc;

const TICK: f32 = 1. / 120.;

fn choose(label: &str) -> i32 { TARGETS.iter().position(|t| t.label == label).unwrap() as i32 }
fn conserved(b: &Human) {
    let f = &b.fluid;
    let total = circulation().cells.len() as i32;
    let count = |kind: u8| f.state.iter().filter(|&&s| s == kind).count() as i32;
    assert!(f.state.len() as i32 == total);
    assert!(count(Blood::WET) == f.remaining);
    assert!(count(Blood::TRAPPED) == f.inside);
    let mut seen = vec![false; total as usize];
    let mut carried = 0;
    for &id in b.circuit.channels.iter().flat_map(|c| &c.packets) {
        let id = id as usize;
        assert!(id < seen.len() && !seen[id] && f.state[id] == Blood::WET);
        seen[id] = true;
        carried += 1;
    }
    assert!(carried == f.remaining);
    assert!(f.spots.iter().all(|s| s.units > 0));
    let outside = f.drops.len() as i32 + f.spots.iter().map(|s| s.units).sum::<i32>();
    assert!(outside == f.outside() && outside + f.inside + f.prior + f.remaining == total);
    assert!((b.blood - f.remaining as f32 / total as f32).abs() < 1.0e-6);
}
fn puncture() {
    // The renderer must remove the original surface at the channel.
    let mut skin = Mesh::default();
    let (x, y) = (X * 0.07, Y * 0.07);
    skin.quad(-x - y, x - y, x + y, y - x, 0xffddbb, PLASTER);
    let mut surface = ContactIndex::default();
    surface.build(&skin, 0, false);
    let mut hit = V3::ZERO;
    assert!(surface.trace(&skin, Z * 0.01, -Z * 0.01, &mut hit));
    blood_art::puncture(&mut skin, 0, &Default::default(), &BloodOpening { part: CHEST as i32, n: Z, area: 4., weight: 4., ..Default::default() });
    surface.build(&skin, 0, false);
    assert!(!surface.trace(&skin, Z * 0.01, -Z * 0.01, &mut hit));
    assert!(surface.trace(&skin, x * 0.5 + Z * 0.01, x * 0.5 - Z * 0.01, &mut hit));

    // Empty a small supply. Transit and resting drops cannot create
    // additional blood even when another pulse reaches the same wound.
    let chest = CHEST as i32;
    let mut grid = BloodGrid::new(0.01);
    for i in 0..10 { grid.cells.push(BloodCell { p: -Z * (0.01 * i as f32), part: chest, trunk: true }); }
    let mut flow = Blood::default();
    let mut reserve = 1.;
    flow.init(&grid, reserve, 0.);
    flow.open(chest, V3::ZERO, Z, 1.);
    flow.out_due = 20.;
    flow.advance(&grid, 0.01, 1., 1., 0., chest, V3::ZERO, &mut reserve);
    assert!(reserve == 0. && flow.outside() == 10 && flow.escaped() == 0);
    flow.advance(&grid, 0.01, 1., 1., 0., chest, V3::ZERO, &mut reserve);
    assert!(flow.drops.len() == 10 && flow.remaining == 0);
}
fn frames(w: &mut World, e: Eye, count: i32) { for _ in 0..count { w.step(e, 1. / 120.); } }
/// Archery alone, without the rest of the world.
fn bow(w: &mut World, e: Eye, count: i32) { for _ in 0..count { Archery::step(w, TICK, e); } }
fn pump(b: &mut Human, count: i32, pulling: bool) { for _ in 0..count { b.advance(TICK, pulling); } }
fn fresh() -> Box<World> {
    let mut w = Box::new(World::new());
    w.build(None).unwrap();
    w
}
fn reset(w: &mut World, healthy: &Human) {
    let bow = std::mem::take(&mut w.actions.bow);
    for object in bow.shafts.into_iter().map(|s| s.object).chain(bow.outside) { assert!(w.survival.inv.put(object)); }
    w.body = healthy.clone();
    assert!(w.survival.inv.count(Item::Arrow) == 3);
}
fn shoot(w: &mut World, e: Eye, target: i32) {
    w.body.target = target;
    assert!(Archery::incoming(w));
    bow(w, e, 20);
    let b = &w.body;
    assert!(!b.wounds.is_empty() && b.blood <= 1. && b.internal >= 0. && b.internal + b.blood <= 1.001);
}
fn main() {
    puncture();
    let mut world = fresh();
    let w = &mut *world;
    let mode = PLAY_MODES.iter().position(|m| m.human()).unwrap();
    let e = practice_start(w, mode).unwrap();
    let b = &w.body;
    assert!(b.practice && b.inspect && b.active && !w.arm.active && w.survival.inv.count(Item::Arrow) == 3);
    conserved(b);
    assert!(b.fluid.remaining > 1000 && b.fluid.holes.is_empty() && b.physics.segments.is_empty());
    for cell in &circulation().cells { assert!(rounded()[cell.part as usize].at(cell.p) != AIR); }
    let healthy = b.clone();
    let hit = |w: &mut World, label: &str| { reset(w, &healthy); shoot(w, e, choose(label)); };
    for (i, t) in TARGETS.iter().enumerate() {
        reset(w, &healthy);
        shoot(w, e, i as i32);
        let b = &w.body;
        println!("  {:<17} {:<13} {:>3.0}% draw {:>3.0}% pace   pump {:.2} lungs {:.2} leak {:.4}+{:.4}/s {:<26} {}", t.label, MATERIALS[b.last_tissue as usize].name, b.draw() * 100., b.pace() * 100.,
            b.pump(), b.lungs(), b.leak(false), b.leak(true), b.status(), b.cuts.keys().map(|&k| b.plan().name(k)).filter(|n| !n.contains("skin") && !n.contains("fat")).take(9).collect::<Vec<_>>().join(", "));
        // The arrow may pass through the skin of a neighbour on its way.
        // Counting the same wounds in another order comes to the same.
        let mut again = healthy.clone();
        for (&id, &loss) in b.wounds.iter().rev() { again.damage(id, b.plan().at((id >> 24) as usize, Human::site(id)), loss); }
        assert!(again.cuts == b.cuts && again.lost == b.lost, "{}", t.label);
        assert!(b.lost.iter().any(|l| l[SKIN] > 0.));
        assert!(!b.fluid.holes.is_empty() && b.fluid.outside() > 0);
        assert!(b.physics.segments.len() == PARTS);
        conserved(b);
        for k in BRAIN..TISSUES { if MATERIALS[k].name == t.label { assert!(b.lost[t.part][k] > 0.); } }
        for (&id, &loss) in &b.wounds { assert!(loss > 0. && loss <= 1. && b.plan().at((id >> 24) as usize, Human::site(id)) != AIR); }
    }
    reset(w, &healthy);
    let b = &mut w.body;
    let (aorta, returning) = (Circulation::node(CHEST, Circulation::ARTERIAL), Circulation::node(CHEST, Circulation::VENOUS));
    let first_packet = b.circuit.channels[Circulation::LEFT].packets[0];
    pump(b, 15, false);
    let c = &b.circuit.channels;
    assert!(c[aorta].packets.contains(&first_packet));
    assert!(c[Circulation::LEFT].fill() < 1. && c[aorta].pressure > c[aorta].rest);
    pump(b, 1050, false);
    let c = &b.circuit;
    assert!(c.beats > 10 && c.return_flow > 2. && c.output > 2. && c.channels[returning].displacement > 0.);
    assert!(b.blood == 1. && b.fluid.outside() == 0);
    conserved(b);
    let rest = b.circuit.rate;
    b.effort = 1.;
    pump(b, 1, false);
    assert!(b.circuit.rate > rest);
    b.lost[CHEST][HEART] = 100.;
    pump(b, 1200, false);
    assert!(b.circuit.rate == 0. && b.circuit.output < 0.01 && b.circuit.channels[aorta].pressure < 0.6);
    conserved(b);
    hit(w, "Forearm vein");
    assert!(w.body.lost[L_FORE][VEIN] > 0.);
    hit(w, "Right thigh");
    let holes = &w.body.fluid.holes;
    assert!(holes.len() == 2 && w.body.fluid.inside == 0);
    assert!(dot(holes[0].n, holes[1].n) < 0.);
    let struck = &w.body.physics.segments[R_THIGH];
    assert!(length(struck.motion.omega) > 0.001 && length(struck.offset.origin) > 0.00001);
    // Observe the same finite cells in transit, in runoff, in flight and at rest.
    let (mut local, mut film, mut detached) = (false, false, false);
    for _ in 0..160 {
        bow(w, e, 1);
        for d in &w.body.fluid.drops {
            assert!(d.part == R_THIGH as i32);
            local |= d.travel > 0.;
            film |= d.film;
            detached |= d.travel == 0. && !d.film && d.v.y < -0.5;
        }
    }
    let f = &w.body.fluid;
    assert!(local && film && detached && !f.spots.is_empty());
    assert!(f.escaped() > 0 && f.escaped() <= f.outside());
    let (supplied, drained): (Vec<u8>, Vec<u8>) = circulation().cells.iter().zip(&f.state).filter(|(c, _)| c.part == R_THIGH as i32)
        .map(|(_, &s)| s).partition(|&s| s == Blood::WET);
    assert!(!supplied.is_empty() && !drained.is_empty() && drained.len() as i32 <= f.outside());
    let first = f.spots[0].p;
    assert!((first.y - w.ground(first.x, first.z)).abs() < 0.001);
    conserved(&w.body);
    hit(w, "Left lung");
    let b = &mut w.body;
    assert!(b.lungs() < 0.8 && b.lost[CHEST][RIGHT_LUNG] == 0.);
    pump(b, 600, true);
    assert!(b.breath < 0.8 && b.draw() < 0.9 && b.internal > 0.);
    assert!(b.fluid.inside > 0 && b.fluid.outside() > 0);
    conserved(b);
    hit(w, "Heart");
    assert!(w.body.pump() < 0.3 && w.body.draw() == 0. && w.body.pace() == 0.);
    {
        // Restore in mid-fall, with the lodged arrow and leaking chest.
        assert!(w.body.physics.falling);
        let saved = archive::capture(w, e, 1.).unwrap();
        let mut copy = fresh();
        let (mut eye, mut elapsed) = (Eye::default(), 0.);
        archive::resume(&mut copy, &mut eye, &mut elapsed, &saved).unwrap();
        assert!(copy.body.physics.falling && archive::capture(&mut copy, eye, elapsed).unwrap() == saved);
        for _ in 0..300 {
            bow(w, e, 1);
            bow(&mut copy, eye, 1);
            let b = &w.body;
            for part in 0..PARTS {
                let parent = PlayerPhysics::PARENT[part];
                if parent < 0 { continue; }
                let parent = &b.pose[parent as usize];
                let socket = PlayerPhysics::attachment(part);
                let local = b.physics.segments[part].offset.point(socket);
                assert!(distance(b.pose[part].point(socket), parent.point(local)) < 0.025);
                if part == L_CALF || part == R_CALF { assert!(dot(b.pose[part].x, parent.x) > 0.97); }
            }
        }
        assert!(archive::capture(&mut copy, eye, 4.).unwrap() == archive::capture(w, e, 4.).unwrap());
        let hip = w.body.pose[HIPS].origin;
        let height = hip.y - w.ground(hip.x, hip.z);
        assert!(height > 0.04 && height < 0.35);
        let shaft = &w.actions.bow.shafts[0];
        assert!(shaft.impact == Impact::Person);
        assert!(distance(shaft.point, w.body.carried().point(shaft.part as usize, shaft.anchor)) < 0.00001);
        conserved(&w.body);
    }
    hit(w, "Liver");
    assert!(w.body.lost[BELLY][LIVER] > 0. && w.body.leak(true) > w.body.leak(false));
    hit(w, "Left kidney");
    assert!(w.body.lost[BELLY][LEFT_KIDNEY] > 0. && w.body.lost[BELLY][RIGHT_KIDNEY] == 0.);
    hit(w, "Left eye");
    // Behind the eye lies the brain.
    assert!(w.body.sight(0) < 0.2 && w.body.sight(1) == 1. && w.body.lost[HEAD][BRAIN] > 0. && !Actions::use_(w, e));
    shoot(w, e, choose("Right eye"));
    assert!(w.body.vision() < 0.1);
    hit(w, "Right tendon");
    assert!(w.body.grip(0) > 0.99 && w.body.clasp(1) < 0.3 && w.body.draw() < 0.3);
    hit(w, "Left upper arm");
    println!("  Left upper arm leaves {:.2} of the pull, {:.2} of the push and {:.2} of the grasp", w.body.pull(0), w.body.push(0), w.body.clasp(0));
    // The nerve that opens the hand runs along the bone here.
    assert!(w.body.pull(0) < 0.9 && w.body.grip(1) > 0.99 && !Actions::use_(w, e));
    // A half cut triceps still draws, but not all the way.
    reset(w, &healthy);
    for head in ["long head of left triceps brachii", "lateral head of left triceps brachii"] {
        let i = w.body.plan().things.iter().position(|t| t.name == head).unwrap();
        let half = w.body.plan().things[i].area as f64 * 0.08;
        w.body.cuts.insert(i as u16, half);
    }
    assert!(w.body.draw() > 0.2 && w.body.draw() < 0.95);
    assert!(Actions::use_(w, e));
    frames(w, e, 110);
    assert!(w.actions.bow.draw == w.body.draw());
    Actions::release_use(w, e);
    assert!(w.actions.bow.shafts.len() == 1);
    hit(w, "Spine");
    assert!(w.body.pace() == 0. && w.body.grip(1) > 0.99);
    let mut still = e;
    Walker::default().advance(w, &mut still, v2(0., 1.), true, false, 0.1);
    assert!(distance(still.p.xz(), e.p.xz()) == 0.);
    let walked = |w: &mut World| {
        let (mut walker, mut eye) = (Walker::default(), e);
        for _ in 0..10 { walker.advance(w, &mut eye, v2(0., 1.), false, false, 1. / 60.); }
        distance(eye.p.xz(), e.p.xz())
    };
    reset(w, &healthy);
    let stride = walked(w);
    assert!(stride > 0.);
    hit(w, "Left shin");
    println!("  A shin wound leaves {:.2} of the leg, {:.2} of the pace and {:.2} of the stride", w.body.leg(0), w.body.pace(), walked(w) / stride);
    assert!(w.body.leg(0) < 0.6 && w.body.leg(1) > 0.99 && w.body.pace() < 0.8);
    assert!(walked(w) < 0.85 * stride);
    // A leg that cannot carry its owner cannot jump either.
    let sound = w.body.cuts.clone();
    let femur = w.body.plan().things.iter().position(|t| t.name == "left femur").unwrap() as u16;
    w.body.cuts.insert(femur, 1000.);
    let mut limp = Walker::default();
    limp.jump(w);
    assert!(!limp.airborne);
    w.body.cuts = sound;
    // Bone stops an arrow that flesh would let through.
    hit(w, "Left knee");
    let s = &w.actions.bow.shafts[0];
    println!("  Knee: {:?} in {}, {:.2} of the leg, {} openings", s.impact, s.part, w.body.leg(0), w.body.fluid.holes.len());
    assert!(s.impact == Impact::Person && (s.part == L_CALF as i32 || s.part == L_THIGH as i32) && w.body.leg(0) < 0.95);
    let (old, arrow) = (s.point, s.object.clone());
    let mut turn = e;
    turn.yaw += 1.1;
    frames(w, turn, 16);
    let s = &w.actions.bow.shafts[0];
    assert!(distance(old, s.point) > 0.04 && distance(s.point, w.body.carried().point(s.part as usize, s.anchor)) < 0.00001);
    // The skin of a bent knee belongs to the thigh and to the shin, and one
    // arrow may open both.
    assert!((1..=2).contains(&w.body.fluid.holes.len()));
    w.body.inside = true;
    w.body.vascular = true;
    let data = archive::capture(w, turn, 2.).unwrap();
    let mut other = fresh();
    let (mut restored, mut time) = (Eye::default(), 0.);
    archive::resume(&mut other, &mut restored, &mut time, &data).unwrap();
    assert!(archive::capture(&mut other, restored, time).unwrap() == data);
    assert!(other.body.inside && other.body.vascular && other.body.wounds == w.body.wounds && other.body.pace() == w.body.pace());
    frames(&mut other, e, 24);
    frames(w, e, 24);
    assert!(archive::capture(&mut other, e, 3.).unwrap() == archive::capture(w, e, 3.).unwrap());
    assert!(Actions::interact(w, e) && w.survival.inv.find_id(arrow.id).is_some_and(|a| Arc::ptr_eq(&a, &arrow)));
    assert!(w.actions.bow.shafts.is_empty() && w.body.leg(0) < 0.95);
    bow(w, e, 160);
    assert!(!w.body.fluid.spots.is_empty());
    conserved(&w.body);
    let pooled = archive::capture(w, e, 5.).unwrap();
    other = fresh();
    archive::resume(&mut other, &mut restored, &mut time, &pooled).unwrap();
    assert!(archive::capture(&mut other, restored, time).unwrap() == pooled);
    frames(&mut other, e, 15);
    frames(w, e, 15);
    assert!(archive::capture(&mut other, e, 6.).unwrap() == archive::capture(w, e, 6.).unwrap());
    reset(w, &healthy);
    w.body.inspect = false;
    assert!(Actions::use_(w, e));
    frames(w, e, 110);
    assert!(w.actions.bow.draw == 1.);
    Actions::release_use(w, e);
    frames(w, e, 5);
    assert!(w.body.wounds.is_empty());
    reset(w, &healthy);
    let b = &mut w.body;
    let chest = b.pose[CHEST];
    let through = |b: &mut Human, point: V3, energy: f32| b.sweep(point - chest.z * 0.5, point + chest.z * 0.5, 1., 0.002, |_| energy);
    // The arm hangs beside the chest, and nothing hangs beside the arm.
    let arm = through(&mut b.clone(), chest.point(v3(0.199, -0.122, 0.)), 0.);
    let miss = through(b, chest.point(v3(0.29, -0.122, 0.)), 20.);
    println!("  Beside the chest: part {}, beside the arm: {:.1} J", arm.part, miss.initial);
    assert!(arm.part == R_ARM as i32);
    assert!(miss.initial == 0. && b.wounds.is_empty());
    let rib = b.plan().aim[choose("Rib cage") as usize];
    let stop = through(b, chest.point(rib), 8.);
    println!("  A rib stops {:.1} J: bone {:.0}, lung {:.0}", stop.initial - stop.energy, b.lost[CHEST][BONE], b.lost[CHEST][RIGHT_LUNG]);
    assert!(stop.part == CHEST as i32 && b.lost[CHEST][RIGHT_LUNG] == 0. && b.lost[CHEST][BONE] > 0.);
    // The same arms throw, dig, drag and swim.
    reset(w, &healthy);
    assert!(w.body.heave() == 1. && !w.body.handless());
    let named = |b: &Human, n: &str| b.plan().things.iter().position(|t| t.name == n).unwrap() as u16;
    let radial = named(&w.body, "right radial nerve");
    let biceps = named(&w.body, "long head of right biceps brachii");
    w.body.cuts.insert(biceps, 1000.);
    let one = w.body.heave();
    assert!(one < 0.9 && one > 0.3 && w.body.clasp(1) == 1.);
    w.body.cuts.insert(radial, 1000.);
    assert!(w.body.heave() < one && !w.body.handless());
    for n in ["left", "right"] { for k in ["median", "ulnar", "radial"] {
        let id = named(&w.body, &format!("{n} {k} nerve"));
        w.body.cuts.insert(id, 1000.);
    } }
    println!("  A cut biceps leaves {one:.2} of the heave, no arm nerves {:.2}", w.body.heave());
    assert!(w.body.handless() && !Actions::interact(w, e));
    println!("  Impact physics, collapse, blood conservation, runoff, grip, gait, organs, recovery and replay passed.");
}
