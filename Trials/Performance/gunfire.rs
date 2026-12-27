//! What a hit costs. The same rifle round strikes a boulder and the wall of a
//! house over and over, and every part of the work it causes is timed.
//! `cargo run --profile checked --example gunfire -- [rounds [rifle | house]]`
use engine::ballistics::{Fragment, Origin};
use hewn::error::{Res, fail};
use hewn::field_run::FieldRun;
use hewn::metal::*;
use hewn::renderer::seconds;
use hewn::session::*;
use objc2::rc::autoreleasepool;
use objc2_metal::MTLCommandBuffer;

/// 7.62 x 39: 7.9 g at 715 m/s.
const BULLET: (f32, f32) = (0.0079, 715.);

fn show(name: &str, mut v: Vec<f64>) {
    if v.is_empty() { return; }
    v.sort_unstable_by(f64::total_cmp);
    let p = |q: usize| v[(v.len() * q - 1) / 100];
    println!("  {name:<34} median {:>8.2}   p95 {:>8.2}   worst {:>8.2} ms", p(50), p(95), p(100));
}
fn time(f: impl FnOnce()) -> f64 { let t = seconds(); f(); (seconds() - t) * 1e3 }
/// Let one round go from `from` straight at `at`.
fn fire(w: &mut World, from: V3, at: V3) {
    let mut shape = Mesh::default();
    shape.rod(-Y * 0.013, Y * 0.013, 0.0039, 0.0039, 6, 0x9a6a3a, STEEL);
    let pose = shaping::along(from, at - from);
    w.ordnance.release(Fragment::new(0, Origin::Preformed, BULLET.0, shape, vec![], pose, unit(at - from) * BULLET.1, V3::ZERO));
}
/// The first part changes when any corner of any stone does, the second when
/// one of a chip does.
fn print(w: &World) -> [u64; 2] {
    use std::hash::{DefaultHasher, Hasher};
    let (mut stone, mut chips) = (DefaultHasher::new(), DefaultHasher::new());
    for r in &w.stone_damage.rocks {
        stone.write(hewn::mesh::vertex_bytes(&r.skin.v));
        for &id in &r.removed { stone.write_i32(id); }
        stone.write_i64(r.released_nanograms);
    }
    for c in &w.forest.debris.chips { chips.write(hewn::mesh::vertex_bytes(&c.shape.v)); }
    [stone.finish(), chips.finish()]
}
/// Render one frame and return milliseconds of processor and graphics time.
fn frame(s: &mut Session, target: &Texture, eye: Eye) -> Res<(f64, f64)> {
    let mut times = (0., 0.);
    autoreleasepool(|_| -> Res {
        let t = seconds();
        let cmd = s.renderer.render(&s.world, eye, s.time, target, None)?;
        times.0 = (seconds() - t) * 1e3;
        cmd.commit();
        finish(&cmd)?;
        times.1 = (cmd.GPUEndTime() - cmd.GPUStartTime()) * 1e3;
        Ok(())
    })?;
    Ok(times)
}
/// The tallest boulder standing free near the start.
fn boulder(w: &World) -> Option<(V3, V3)> {
    let start = w.spawn.p;
    let mut best: Option<(f32, V3, V3)> = None;
    for i in 0..900 {
        let d = radial(i as f32 * 0.21) * (4. + i as f32 * 0.06);
        let from = start + v3(d.x, 0., d.z);
        let from = up(from.xz(), w.floor(from.xz()) + 1.4);
        for k in 0..8 {
            let aim = radial(k as f32 * PI / 4.);
            let mut hit = V3::ZERO;
            if sweep_contact(w, from, from + aim * 9. - Y * 0.5, &mut hit) == Impact::Rock && distance(from, hit) > 2.5 {
                let score = hit.y - w.ground(hit.x, hit.z) - 0.02 * distance(hit, start);
                if best.is_none_or(|b| score > b.0) { best = Some((score, from, hit)); }
            }
        }
    }
    best.map(|b| (b.1, b.2))
}
/// A spot of stone in the open near `at`, seen from `from`.
fn aim(w: &World, from: V3, at: V3, random: &mut RNG) -> Option<V3> {
    (0..400).find_map(|_| {
        let d = at + v3(random.range(-0.5, 0.5), random.range(-0.4, 0.4), random.range(-0.5, 0.5)) - from;
        let mut hit = V3::ZERO;
        (sweep_contact(w, from, from + d * 1.4, &mut hit) == Impact::Rock).then_some(hit)
    })
}
/// Rounds at the wall of a finished house in the third landscape.
fn house(rounds: usize) -> Res {
    let mut s = Session::new(Options::new("--scene 2 --size 2560x1440 --png unused.png".split_whitespace().map(String::from))?)?;
    let target = s.renderer.texture(2560, 1440, hewn::renderer::Renderer::PIXEL, true)?;
    let eye = {
        let mut f = FieldRun::new(&mut s.world);
        f.first_tools()?;
        f.backpack()?;
        f.house(6)?;
        f.building_view()
    };
    s.player = eye;
    for _ in 0..40 { s.world.step(eye, 1. / 120.); frame(&mut s, &target, eye)?; }
    let (mut step, mut cpu, mut gpu) = (vec![], vec![], vec![]);
    for _ in 0..40 { step.push(time(|| s.world.step(eye, 1. / 120.))); let f = frame(&mut s, &target, eye)?; cpu.push(f.0); gpu.push(f.1); }
    println!("Quiet, {} triangles of house", s.world.housing.solids.v.len() / 3);
    show("tick", step); show("frame, processor", cpu); show("frame, graphics", gpu);
    let mut random = RNG::new(5);
    let middle = up(s.world.housing.houses[0].plan.center, eye.p.y - 0.5);
    let (mut anew, mut step, mut cpu, mut gpu, mut hits, mut after) = (vec![], vec![], vec![], vec![], 0, 0);
    for _ in 0..rounds {
        let w = &mut *s.world;
        let Some(mark) = (0..400).find_map(|_| {
            let at = middle + v3(random.range(-1.3, 1.3), random.range(-0.7, 0.9), 0.);
            let mut hit = V3::ZERO;
            (sweep_contact(w, eye.p, eye.p + (at - eye.p) * 1.4, &mut hit) == Impact::House).then_some(hit)
        }) else { break };
        let before = w.housing.revision;
        fire(w, eye.p, eye.p + (mark - eye.p) * 1.2);
        let mut worst = 0f64;
        for _ in 0..3 { worst = worst.max(time(|| w.step(eye, 1. / 120.))); }
        let f = frame(&mut s, &target, eye)?;
        if s.world.housing.revision == before { continue; }
        hits += 1;
        step.push(worst); cpu.push(f.0); gpu.push(f.1);
        for _ in 0..4 {
            let before = s.world.housing.revision;
            s.world.step(eye, 1. / 120.);
            frame(&mut s, &target, eye)?;
            after += (s.world.housing.revision != before) as i32;
        }
        let w = &mut *s.world;
        anew.push(time(|| w.housing.restore_frame()));
        frame(&mut s, &target, eye)?;
    }
    // The shadow of a struck post is drawn again by itself. It has to look as
    // if everything had been drawn anew. No time passes in between.
    s.renderer.refresh();
    frame(&mut s, &target, eye)?;
    let before = s.renderer.read(&target);
    let h = &s.world.housing;
    let toward = unit(eye.p - middle);
    let face = |i: i32| { let v = &h.solids.v[i as usize..]; ((v[0].pos() + v[1].pos() + v[2].pos()) / 3., cross(v[1].pos() - v[0].pos(), v[2].pos() - v[0].pos())) };
    let seen = |p: V3| { let mut hit = V3::ZERO; sweep_contact(&*s.world, eye.p, eye.p + (p - eye.p) * 1.1, &mut hit) == Impact::House && distance(hit, p) < 0.002 };
    let Some(i) = h.members.iter().filter(|m| m.house == 0).flat_map(|m| (m.first..m.end).step_by(3))
        .filter(|&i| h.solids.v[i as usize].attrs & 255 == TIMBER && dot(unit(face(i).1), toward) > 0.6 && seen(face(i).0))
        .max_by(|&a, &b| length(face(a).1).total_cmp(&length(face(b).1))) else { fail!("No timber left to strike") };
    let hit = WoodImpact { surface: Impact::House, face: i, material: TIMBER, normal: unit(face(i).1), point: face(i).0, motion: -toward * BULLET.1,
        momentum: BULLET.0 * BULLET.1, energy: 0.5 * BULLET.0 * BULLET.1 * BULLET.1, contacts: vec![face(i).0],
        span: 0.0079, thickness: 0.0079, edge: Y, blade: unit(cross(toward, Y)), stone: true, ..Default::default() };
    let old = s.world.housing.solids.v.clone();
    if hewn::flight::FreeImpact::transfer(&mut s.world, hit, 4.9e-5, StoneDriver::Shot) <= 0. { fail!("The post was not struck: {}", s.world.housing.feedback); }
    frame(&mut s, &target, eye)?;
    println!("DBG changed {:?} feedback {}", old.len() != s.world.housing.solids.v.len() || hewn::mesh::vertex_bytes(&old) != hewn::mesh::vertex_bytes(&s.world.housing.solids.v), s.world.housing.feedback);
    s.renderer.png(&target, "/private/tmp/claude-501/s/429800292554/scratchpad/house.png")?;
    let patched = s.renderer.read(&target);
    s.renderer.refresh();
    frame(&mut s, &target, eye)?;
    let fresh = s.renderer.read(&target);
    let differ = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(a, b)| a.abs_diff(**b) > 2).count();
    println!("One more round changes {} values of the picture. {} differ from one drawn anew", differ(&before, &patched), differ(&patched, &fresh));
    if differ(&before, &patched) == 0 || differ(&patched, &fresh) > 40 { fail!("The parts drawn again don't match"); }
    println!("{rounds} rifle rounds at a house, {hits} changed it, {after} of the ticks after them did");
    show("tick with the hit", step); show("    (the house, built anew)", anew); show("next frame, processor", cpu); show("next frame, graphics", gpu);
    if let Ok(path) = std::env::var("PICTURE") { frame(&mut s, &target, eye)?; s.renderer.png(&target, &path)?; }
    Ok(())
}
fn main() -> Res {
    let rounds: usize = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(24);
    if std::env::args().nth(2).is_some_and(|a| a == "house") { return house(rounds); }
    let mut s = Session::new(Options::new("--seed 7 --size 2560x1440 --png unused.png".split_whitespace().map(String::from))?)?;
    let target = s.renderer.texture(2560, 1440, hewn::renderer::Renderer::PIXEL, true)?;
    let Some((from, at)) = boulder(&s.world) else { fail!("No boulder in the open") };
    let mut eye = Eye::at(from);
    eye.look_at(at);
    s.player = eye;
    for _ in 0..12 { s.world.step(eye, 1. / 120.); frame(&mut s, &target, eye)?; }
    let (mut step, mut cpu, mut gpu) = (vec![], vec![], vec![]);
    for _ in 0..40 { step.push(time(|| s.world.step(eye, 1. / 120.))); let f = frame(&mut s, &target, eye)?; cpu.push(f.0); gpu.push(f.1); }
    println!("Quiet, {} triangles of stone", s.world.props.v.len() / 3);
    show("tick", step); show("frame, processor", cpu); show("frame, graphics", gpu);
    // Direct blows first, so that every follower of a changed stone can be
    // timed on its own.
    let (mut cut, mut bins, mut grid, mut grass, mut chips, mut whole) = (vec![], vec![], vec![], vec![], vec![], vec![]);
    let mut random = RNG::new(5);
    for _ in 0..if std::env::args().nth(2).is_some_and(|a| a == "rifle") { 0 } else { rounds } {
        let w = &mut *s.world;
        let Some(mark) = aim(w, from, at, &mut random) else { break };
        let hit = StoneStrike { point: mark, motion: unit(mark - from), energy: 2000., area: 4.9e-5, driver: StoneDriver::Shot, ..Default::default() };
        let mut effect = StoneEffect::default();
        cut.push(time(|| effect = StoneDamage::strike(w, &hit)));
        if !effect.changed() { continue; }
        whole.push(time(|| w.stone_effect(&effect)));
        let (mut index, mut contact) = (w.rock_index.clone(), w.stone_contact.clone());
        bins.push(time(|| index.build(&w.props, 0, true)));
        grid.push(time(|| contact.build(&w.props)));
        if index.bins != w.rock_index.bins || !contact.matches(&w.stone_contact) { fail!("The indexes no longer match the stone"); }
        grass.push(time(|| Meadow::rock_changed(w, effect.low, effect.high)));
        let mut debris = std::mem::take(&mut w.forest.debris);
        chips.push(time(|| debris.rock_changed(w, effect.low, effect.high)));
        w.forest.debris = debris;
        w.step(eye, 1. / 120.);
    }
    println!("{} direct blows of 2 kJ, {} took stone away", cut.len(), whole.len());
    println!("fingerprint {:016x?}", print(&s.world));
    show("the cut itself", cut); show("everything that follows", whole);
    show("    (triangle bins, rebuilt whole)", bins); show("    (height grid, rebuilt whole)", grid); show("  grass by the stone", grass); show("  chips by the stone", chips);
    let (mut step, mut cpu, mut gpu, mut hits) = (vec![], vec![], vec![], 0);
    for _ in 0..rounds {
        let Some(mark) = aim(&s.world, from, at, &mut random) else { break };
        let before = s.world.stone_damage.revision;
        fire(&mut s.world, from, from + (mark - from) * 1.2);
        // The round needs a tick or two to get there. The slowest is the hit.
        let mut worst = 0f64;
        for _ in 0..3 { worst = worst.max(time(|| s.world.step(eye, 1. / 120.))); }
        let f = frame(&mut s, &target, eye)?;
        if s.world.stone_damage.revision == before { continue; }
        hits += 1;
        step.push(worst); cpu.push(f.0); gpu.push(f.1);
        for _ in 0..2 { s.world.step(eye, 1. / 120.); frame(&mut s, &target, eye)?; }
    }
    // Marks and their shadows are drawn piece by piece. The picture has to be
    // the one that drawing everything anew gives. No time passes in between,
    // or the wind would move the shadows of the grass.
    s.renderer.refresh();
    frame(&mut s, &target, eye)?;
    let before = s.renderer.read(&target);
    for _ in 0..4 {
        let Some(mark) = aim(&s.world, from, at, &mut random) else { break };
        s.world.strike_stone(&StoneStrike { point: mark, motion: unit(mark - from), energy: 900., area: 4.9e-5, driver: StoneDriver::Pick, ..Default::default() });
    }
    frame(&mut s, &target, eye)?;
    let patched = s.renderer.read(&target);
    s.renderer.refresh();
    frame(&mut s, &target, eye)?;
    let anew = s.renderer.read(&target);
    if let Ok(path) = std::env::var("PICTURE") { s.renderer.png(&target, &path)?; }
    let differ = |a: &[u8], b: &[u8]| a.iter().zip(b).filter(|(a, b)| a.abs_diff(**b) > 2).count();
    println!("Four pick blows change {} values of the picture. {} differ from one drawn anew", differ(&before, &patched), differ(&patched, &anew));
    if differ(&before, &patched) == 0 { fail!("The blows left no mark"); }
    if differ(&patched, &anew) > 40 { fail!("The parts drawn again don't match"); }
    println!("{rounds} rifle rounds at stone, {hits} took some away");
    show("tick with the hit", step); show("next frame, processor", cpu); show("next frame, graphics", gpu);
    println!("Rock released {} mg", s.world.stone_damage.rocks.iter().map(|r| r.milligrams).sum::<i64>());
    Ok(())
}
