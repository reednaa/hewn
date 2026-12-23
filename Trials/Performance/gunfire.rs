//! What a hit costs. The same rifle round strikes a boulder and the wall of a
//! house over and over, and every part of the work it causes is timed.
//! `cargo run --profile checked --example gunfire -- [rounds [rifle]]`
use engine::ballistics::{Fragment, Origin};
use hewn::error::{Res, fail};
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
fn main() -> Res {
    let rounds: usize = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(24);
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
    if differ(&patched, &anew) > 40 { fail!("The parts drawn again don't match"); }
    println!("{rounds} rifle rounds at stone, {hits} took some away");
    show("tick with the hit", step); show("next frame, processor", cpu); show("next frame, graphics", gpu);
    println!("Rock released {} mg", s.world.stone_damage.rocks.iter().map(|r| r.milligrams).sum::<i64>());
    Ok(())
}
