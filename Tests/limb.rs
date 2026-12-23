use hewn::limb::*;
use hewn::math::*;

fn posed(shoulder: f32, elbow: f32, wrist: f32, fist: f32) -> [f32; JOINTS] {
    let mut p = [0.; JOINTS];
    (p[SHOULDER], p[ELBOW], p[WRIST]) = (shoulder, elbow, wrist);
    for d in 0..5 { for k in 0..3 { p[3 + 3 * d + k] = fist * if d == 0 { [0.35, 0.5, 0.6][k] } else { [1.25, 1.5, 0.9][k] }; } }
    p
}
fn poses() -> [(&'static str, [f32; JOINTS]); 5] {
    [("rest", posed(0., 0., 0., 0.)), ("elbow 60", posed(0., 1.05, 0., 0.)), ("elbow 115", posed(0.3, 2.0, 0., 0.)),
        ("half fist", posed(0., 0.6, 0.3, 0.5)), ("fist", posed(0.5, 1.4, -0.3, 0.9))]
}
/// The drawn skin and the tissue behind it, compared where nothing touches.
fn agreement(plan: &Plan, name: &str) {
    let intact = Surface::build(plan, &Arm::default());
    for (label, pose) in poses() {
        let at = intact.posed(plan, &pose);
        let mut n = vec![V3::ZERO; at.len()];
        for t in &intact.tris {
            let [a, b, c] = t.map(|i| i as usize);
            let f = cross(at[b] - at[a], at[c] - at[a]);
            for i in [a, b, c] { n[i] += f; }
        }
        let (mut arm, mut inside, mut outside, mut worst) = (0, 0, 0, 0f32);
        for (i, &rest) in plan.skin.iter().enumerate().step_by(3) {
            if rest.x < 0.225 || rest.y < 0.6 { continue; } // The feet stand as wide as the arm.
            arm += 1;
            let n = unit(n[i]);
            if plan.probe(at[i] - n * 0.002, &pose).is_none() { inside += 1; worst = max(worst, 0.002); }
            if plan.probe(at[i] + n * 0.002, &pose).is_some() { outside += 1; }
        }
        let (a, b) = (inside as f32 / arm as f32, outside as f32 / arm as f32);
        println!("  {name} {label}: {arm} points, 2 mm under the skin empty {:.2}%, 2 mm above it solid {:.2}%", a * 100., b * 100.);
        // Folded flesh truly touches itself, so a bent arm may meet its own
        // other side. A hole under the skin has no such excuse.
        assert!(a < 0.01 && b < if label == "rest" { 0.01 } else { 0.09 }, "{name} {label}");
    }
}
/// A cell carried forward by the bend must be the cell a hit finds there.
fn there_and_back(plan: &Plan) {
    let biceps = plan.find("long head of right biceps brachii").unwrap();
    let deep = plan.find("right flexor digitorum profundus").unwrap();
    for (label, pose) in poses() {
        for part in [biceps, deep] {
            let (mut n, mut same) = (0, 0);
            for id in plan.cells(part).step_by(41) {
                n += 1;
                same += (plan.probe(plan.bend(plan.site(id), &pose), &pose) == Some(Found::Cell(id))) as i32;
            }
            println!("  {label}, {}: {same} of {n} cells found again", plan.parts[part].name);
            assert!(same as f32 > 0.93 * n as f32);
        }
        // Every finger bone follows its own finger.
        for digit in DIGITS {
            for row in ["proximal", "middle", "distal"] {
                let name = format!("{row} phalanx of right {digit}{}", if digit == "thumb" { "" } else { " finger" });
                let Some(part) = plan.find(&name) else { assert!(digit == "thumb" && row == "middle", "{name} is missing"); continue };
                let cells: Vec<u32> = plan.cells(part).filter(|&c| plan.kind(c) == BONE).collect();
                let d = DIGITS.iter().position(|&d| d == digit).unwrap();
                let k = match row { "proximal" => (digit == "thumb") as usize, "middle" => 1, _ => 2 };
                // Rigid bones may press into each other in a tight fist. Then the
                // point belongs to the neighbour, but it is never lost.
                let (mut same, mut pressed) = (0, 0);
                for &c in &cells {
                    match plan.probe(plan.carry(c, &pose), &pose) {
                        Some(Found::Cell(f)) if f == c => same += 1,
                        Some(Found::Cell(f)) if plan.kind(f) == BONE => pressed += 1,
                        _ => {}
                    }
                }
                if pressed > 0 { println!("  {label}, {name}: {pressed} of {} cells press into a neighbour", cells.len()); }
                assert!(!cells.is_empty() && same + pressed == cells.len() && same as f32 >= 0.85 * cells.len() as f32, "{label} {name}: {same} and {pressed} of {}", cells.len());
                // Bone and the flesh midway along it stay together.
                let mid = cells.iter().fold(V3::ZERO, |a, &c| a + plan.site(c)) / cells.len() as f32;
                let near = *cells.iter().min_by(|&&a, &&b| distance(plan.site(a), mid).total_cmp(&distance(plan.site(b), mid))).unwrap();
                let apart = distance(plan.carry(near, &pose), plan.bend(plan.site(near), &pose));
                assert!(apart < 0.004, "{label} {name} (joint {}) lies {:.1} mm from its flesh", 3 + 3 * d + k, apart * 1000.);
            }
        }
    }
}
fn center(plan: &Plan, name: &str, near: V3) -> V3 {
    let part = plan.find(name).unwrap_or_else(|| panic!("{name} is missing"));
    let p = plan.cells(part).map(|c| plan.site(c)).min_by(|&a, &b| distance_squared(a, near).total_cmp(&distance_squared(b, near))).unwrap();
    // Aim for the middle of the structure there.
    let around: Vec<V3> = plan.cells(part).map(|c| plan.site(c)).filter(|&q| distance_squared(p, q) < sq(0.010)).collect();
    around.iter().fold(V3::ZERO, |a, &b| a + b) / around.len() as f32
}
fn cut(plan: &Plan, arm: &mut Arm, at: V3, from: V3, across: V3, width: f32, energy: f32) -> Path {
    let pose = arm.pose(plan);
    let p = plan.bend(at, &pose);
    let from = unit(from);
    arm.strike(plan, p + from * 0.09, p - from * 0.06, across, width, 0.004, energy, Cause::Blade)
}
fn consequences(plan: &Plan) {
    let (e, w) = (plan.joints[ELBOW].at, plan.joints[WRIST].at);
    let down = unit(w - e);
    // Through the biceps: a weaker lift, untouched fingers.
    let mid = blend(plan.joints[SHOULDER].at, e, 0.62);
    let belly = center(plan, "long head of right biceps brachii", mid - Z * 0.03);
    // The lightest blow that costs a fifth of the lift. A slighter arm gives
    // way sooner, and a heavier blow would go on into the nerve.
    let (energy, mut a, p) = (4..30).map(|n| {
        let mut a = Arm::default();
        let p = cut(plan, &mut a, belly, -Z, X, 0.028, 6. * n as f32);
        (6. * n as f32, a, p)
    }).find(|(_, a, _)| a.lift(plan) < 0.8).expect("No blow weakens the arm");
    println!("  biceps cut at {energy} J: {} cells, met {:?}, lift {:.2}, grip {:.2}, leak {:.2} ml/s", p.opened, p.met, a.lift(plan), a.grip(plan), a.leak(plan));
    assert!(a.lift(plan) > 0.5 && a.grip(plan) > 0.98);
    // Struck twice in one place, the second blow finds nothing left to cut.
    let before = a.missing();
    let q = cut(plan, &mut a, belly, -Z, X, 0.028, energy * 0.3);
    assert!(a.missing() == before + q.opened);
    assert!(q.opened < p.opened / 2, "The same cells were charged twice");
    let paid: f32 = a.wounds[1].cells.iter().map(|&c| WORK[plan.kind(c) as usize]).sum();
    assert!((energy * 0.3 - q.energy - paid).abs() < 0.01, "The second blow paid {:.2} J for {paid:.2} J of tissue", energy * 0.3 - q.energy);
    // Across the palm side of the wrist: the fingers fail, the elbow does not.
    let mut b = Arm::default();
    let tunnel = center(plan, "right flexor digitorum superficialis", w - down * 0.035);
    let p = cut(plan, &mut b, tunnel, -X, cross(-X, down), 0.032, 60.);
    println!("  wrist cut: {} cells, met {:?}, lift {:.2}, grip {:.2}, leak {:.2} ml/s", p.opened, p.met, b.lift(plan), b.grip(plan), b.leak(plan));
    assert!(b.grip(plan) < 0.5 && b.lift(plan) > 0.9);
    // One finger's tendon leaves the others alone.
    let mut c = Arm::default();
    let joint = plan.joints[3 + 3 * 1].at;
    let next = plan.joints[4 + 3 * 1].at;
    let tendon = center(plan, "right flexor digitorum profundus", blend(joint, next, 0.6));
    let p = cut(plan, &mut c, tendon, tendon - blend(joint, next, 0.6), plan.joints[3 + 3 * 1].axis, 0.009, 14.);
    let each: Vec<f32> = (0..5).map(|d| c.close(plan, d)).collect();
    println!("  index finger cut: {} cells, closing {each:.2?}", p.opened);
    assert!(each[1] < 0.6 && each[2] > 0.95 && each[4] > 0.95);
    // A weak edge stops in the skin and the fat under it.
    let mut d = Arm::default();
    let p = cut(plan, &mut d, blend(e, w, 0.4), -X, down, 0.02, 1.);
    println!("  graze: {} cells, met {:?}, {:.1} mm", p.opened, p.met, d.wounds[0].depth * 1000.);
    assert!(d.lift(plan) == 1. && d.wounds[0].depth < 0.012 && !p.met.contains(&MUSCLE));
}
/// Skin and wound are one closed surface. An open edge is one that only a
/// single face uses. Whole skin may have some, at the eyes for example, but a
/// wound must add none, wherever it lies. Closed at rest is closed in every
/// pose, because the faces share their points.
fn closed(plan: &Plan) {
    let open = |s: &Surface| {
        let mut n: std::collections::BTreeMap<(u32, u32), i32> = Default::default();
        for t in &s.tris { for i in 0..3 { let (a, b) = (t[i], t[(i + 1) % 3]); *n.entry((a.min(b), a.max(b))).or_insert(0) += 1; } }
        n.into_iter().filter(|e| e.1 == 1).map(|e| [e.0.0, e.0.1]).collect::<Vec<_>>()
    };
    let whole = open(&Surface::build(plan, &Arm::default())).len();
    let j = |i: usize| plan.joints[i].at;
    let sites = [("forearm", blend(j(ELBOW), j(WRIST), 0.35), Y, 0.022, 90.), ("elbow", j(ELBOW), Y, 0.022, 90.), ("wrist", j(WRIST), Z, 0.018, 40.),
        ("knuckle", j(3 + 3), X, 0.007, 8.), ("finger joint", j(4 + 3), X, 0.006, 5.), ("upper arm", blend(j(SHOULDER), j(ELBOW), 0.6), Y, 0.03, 120.)];
    for (name, at, across, wide, energy) in sites {
        for bent in [0., 0.8] {
            let mut a = Arm::default();
            a.wish = posed(0.2 * bent, 1.6 * bent, 0.2 * bent, bent);
            let pose = a.pose(plan);
            let p = plan.bend(at, &pose);
            // Come from whichever side is open to the air.
            let from = [-X, X, Z, -Z].into_iter().min_by_key(|&d| (0..90).filter(|&i| plan.probe(p + d * (0.001 * i as f32), &pose).is_some()).count()).unwrap();
            let across = if dot(across, from).abs() > 0.9 { Y } else { across };
            let hit = a.strike(plan, p + from * 0.09, p - from * 0.06, across, wide, 0.004, energy, Cause::Blade);
            for healed in [0., 600., 1500.] {
                if healed > 0. { a.dress(); a.advance(plan, healed); }
                let s = Surface::build(plan, &a);
                let edges = open(&s);
                println!("  {name}, bent {bent}, after {healed} s: {} cells open, {} seam edges, {} new open edges, {} loose rings", a.missing(), s.seam.len(), edges.len() as i32 - whole as i32, s.loose);
                assert!(hit.opened > 0 && edges.len() == whole && s.loose == 0);
                // Points that welding joined stay together when the arm moves.
                let at = s.posed(plan, &posed(0.3, 2.0, 0.3, 0.9));
                let long = s.tris[s.inner..].iter().flat_map(|t| (0..3).map(|i| distance(at[t[i] as usize], at[t[(i + 1) % 3] as usize]))).fold(0., max);
                assert!(long < 0.012, "A face of the wound stretched to {:.1} mm", long * 1000.);
            }
        }
    }
}
fn a_life(plan: &Plan) {
    let e = plan.joints[ELBOW].at;
    let hurt = || {
        let mut a = Arm::default();
        a.wish = posed(0.2, 1.2, 0., 0.6);
        let at = blend(e, plan.joints[WRIST].at, 0.45);
        cut(plan, &mut a, at, -X, unit(plan.joints[WRIST].at - e), 0.028, 120.);
        a
    };
    let run = |a: &mut Arm, seconds: i32| for _ in 0..seconds { a.advance(plan, 1.); };
    let (mut cared, mut left) = (hurt(), hurt());
    let start = cared.grip(plan);
    println!("  fresh: grip {:.2}, lift {:.2}, leak {:.2} ml/s, {:.0} mm deep", start, cared.lift(plan), cared.leak(plan), cared.wounds[0].depth * 1000.);
    let before = cared.leak(plan);
    // Blood grows back within the hour, so compare the loss while it is fresh.
    let (mut held, mut ignored) = (cared.clone(), left.clone());
    held.dress();
    for a in [&mut held, &mut ignored] { run(a, 120); }
    println!("  2 minutes: dressed {:.0} ml left, neglected {:.0} ml left", held.blood, ignored.blood);
    assert!(held.blood > ignored.blood);
    cared.dress();
    assert!(cared.leak(plan) < 0.3 * before);
    // Saved half way, both halves must live the same life.
    run(&mut cared, 600);
    let mut again = Arm::restore(plan, &cared.save(plan)).unwrap();
    assert!(again == cared && again.missing() > 0);
    for a in [&mut cared, &mut again] { run(a, 600); }
    assert!(again == cared);
    run(&mut left, 1200);
    println!("  20 minutes: dressed {:.0}% healed, {:.0} ml left; neglected {:.0}% healed, {:.0} ml left", cared.wounds[0].progress * 100., cared.blood, left.wounds[0].progress * 100., left.blood);
    assert!(cared.wounds[0].progress > left.wounds[0].progress);
    for a in [&mut cared, &mut left] { run(a, 9000); }
    // Even the neglected arm works again, and both still show what happened.
    for a in [&cared, &left] {
        assert!(a.missing() == 0 && a.grip(plan) == 1. && a.lift(plan) == 1. && a.leak(plan) == 0. && a.wounds.len() == 1 && a.wounds[0].closed.is_some());
    }
    assert!(Arm::restore(plan, &cared.save(plan)).unwrap() == cared);
    let mut bad = cared.save(plan);
    bad.pop();
    assert!(Arm::restore(plan, &bad).is_err());
}
/// The same two minutes, lived in frames or slept through.
fn any_pace(plan: &Plan) {
    let at = blend(plan.joints[ELBOW].at, plan.joints[WRIST].at, 0.45);
    let mut start = Arm::default();
    cut(plan, &mut start, at, -X, Y, 0.02, 40.);
    let ends: Vec<Arm> = [(1, 240.), (240, 1.), (14400, 1. / 60.)].iter().map(|&(n, dt)| { let mut a = start.clone(); for _ in 0..n { a.advance(plan, dt); } a }).collect();
    for a in &ends { println!("  four minutes: {:.3} ml, healed {:.5}", a.blood, a.wounds[0].progress); }
    for a in &ends[1..] { assert!((a.blood - ends[0].blood).abs() < 0.5 && (a.wounds[0].progress - ends[0].wounds[0].progress).abs() < 1e-3); }
    // The smallest nick still costs blood at sixty frames a second.
    let mut nick = Arm::default();
    cut(plan, &mut nick, at, -X, Y, 0.004, 1.);
    nick.advance(plan, 1. / 60.);
    assert!(nick.leak(plan) < 0.0146 && nick.blood < Arm::BLOOD);
    // Two cuts across one artery cannot spill more than the artery holds.
    let artery = (1..plan.parts.len()).filter(|&p| plan.parts[p].kind == ARTERY).max_by_key(|&p| plan.cells(p).count()).unwrap();
    let cells: Vec<V3> = plan.cells(artery).map(|c| plan.site(c)).collect();
    let mut a = Arm::default();
    let mut leaks = Vec::new();
    for near in [cells[cells.len() / 3], cells[cells.len() / 3] + Y * 0.03] {
        let p = *cells.iter().min_by(|&&a, &&b| distance(a, near).total_cmp(&distance(b, near))).unwrap();
        cut(plan, &mut a, p, -X, Z, 0.02, 400.);
        leaks.push(a.leak(plan));
    }
    println!("  {} cut once {:.2} ml/s, twice {:.2} ml/s, strength {:.2}", plan.parts[artery].name, leaks[0], leaks[1], a.strength(plan, artery, None));
    assert!(leaks[1] < 1.5 * leaks[0]);
}
/// A fast blade that stops within a millimetre still arrives, and an arm keeps
/// a readable record however often it is hurt.
fn many(plan: &Plan) {
    let mut a = Arm::default();
    let (e, w) = (plan.joints[ELBOW].at, plan.joints[WRIST].at);
    let ids: Vec<u32> = (0..plan.parts.len()).flat_map(|p| plan.cells(p).step_by(23).collect::<Vec<_>>()).filter(|&c| plan.kind(c) == MUSCLE).collect();
    assert!(ids.len() > 300);
    // One old, healed wound, then more fresh ones than the record can hold.
    let heal = plan.site(ids[0]);
    a.strike(plan, heal, heal + unit(w - e) * 0.0005, X, 0.0011, 0.002, 1., Cause::Blade);
    a.advance(plan, 2400.);
    assert!(a.wounds[0].closed.is_some() && a.missing() == 0);
    let mut struck = 0;
    for &c in ids.iter() {
        if struck == WOUNDS + 40 { break; }
        let p = plan.site(c) + v3(a.wounds.len() as f32 % 7. - 3., a.wounds.len() as f32 % 5. - 2., a.wounds.len() as f32 % 3. - 1.) * 0.002;
        struck += (a.strike(plan, p, p + unit(w - e) * 0.0005, X, 0.0011, 0.002, 1., Cause::Arrow).opened > 0) as usize;
    }
    println!("  {} wounds kept, {} cells open", a.wounds.len(), a.missing());
    // The healed one made room first. After that the newest ran together, and
    // no open cell was lost.
    assert!(struck == WOUNDS + 40 && a.wounds.len() == WOUNDS && a.wounds.iter().all(|w| w.closed.is_none()));
    assert!(a.wounds.iter().map(|w| w.cells.len()).sum::<usize>() == a.missing());
    assert!(Arm::restore(plan, &a.save(plan)).unwrap() == a);
    a.advance(plan, 1.);
}
fn hostile(plan: &Plan, bytes: &[u8], other: &Plan) {
    let mut a = Arm::default();
    cut(plan, &mut a, blend(plan.joints[ELBOW].at, plan.joints[WRIST].at, 0.45), -X, Y, 0.02, 40.);
    a.advance(plan, 300.);
    assert!(Arm::restore(plan, &a.save(plan)).unwrap() == a);
    assert!(Arm::restore(other, &a.save(plan)).is_err(), "Wounds moved to another body");
    let broken: [fn(&mut Wound); 6] = [|w| w.healed = w.cells.len() as u32, |w| w.closed = Some(w.born), |w| w.progress = 2., |w| w.clot = f64::NAN,
        |w| { let c = w.cells[0]; w.cells.push(c); }, |w| w.born = 1e9];
    for (i, f) in broken.iter().enumerate() {
        let mut b = a.clone();
        f(&mut b.wounds[0]);
        assert!(Arm::restore(plan, &b.save(plan)).is_err(), "Damage {i} was accepted");
    }
    // Whatever a damaged save says, it is refused or it lives.
    let good = a.save(plan);
    let (mut seed, mut kept) = (7u32, 0);
    for _ in 0..400 {
        let mut b = good.clone();
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let at = 13 + (seed >> 8) as usize % (b.len().min(260) - 13);
        b[at] ^= 1 << (seed & 7);
        if let Ok(mut x) = Arm::restore(plan, &b) { kept += 1; x.advance(plan, 30.); }
    }
    println!("  400 damaged saves: {kept} harmless, the rest refused");
    // The body file: an unnamed vessel, no cell size, an endless grid.
    let mut at = 12 + JOINTS * 24 + 60;
    let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let n = word(at);
    at += 4;
    for _ in 0..n { at += 2 + bytes[at + 1] as usize; }
    let edit = |at: usize, v: &[u8]| { let mut b = bytes.to_vec(); b[at..at + v.len()].copy_from_slice(v); Plan::read(&b).is_err() };
    assert!(edit(at + 12, &0f32.to_le_bytes()) && edit(at + 12, &1e-20f32.to_le_bytes()));
    assert!(edit(at + 16, &[0, 4, 0, 0, 0, 4, 0, 0, 0, 4, 0, 0]));
    let runs = word(at + 28) as usize;
    let first = at + 32 + runs * 2;
    let vessel = (0..runs).map(|i| first + 2 * i).find(|&i| matches!(bytes[i], ARTERY | VEIN)).unwrap();
    assert!(edit(vessel + 1, &[0]));
    assert!(Plan::read(&bytes[..bytes.len() - 1]).is_err());
}
fn main() {
    let begin = std::time::Instant::now();
    let files = ["male", "female"].map(|who| std::fs::read(format!("Assets/Body/{who}-arm.body")).unwrap());
    let plans = files.each_ref().map(|f| Plan::read(f).unwrap());
    for (i, who) in ["male", "female"].into_iter().enumerate() {
        let plan = &plans[i];
        println!("{who}: {} structures", plan.parts.len() - 1);
        agreement(plan, who);
        there_and_back(plan);
        consequences(plan);
        closed(plan);
        a_life(plan);
        any_pace(plan);
        many(plan);
        hostile(plan, &files[i], &plans[1 - i]);
        println!("  {:.1} s", begin.elapsed().as_secs_f32());
    }
}
