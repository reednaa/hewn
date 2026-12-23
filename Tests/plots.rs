//! A kilometre of land that grows around the people in it. Walking, digging
//! and saving must not depend on which land has grown.
use hewn::archive;
use hewn::field_run::*;
use hewn::plots::{REACH, SIDE};
use hewn::valley::WorldSpec;
use std::time::Instant;

fn world(seed: u64) -> Box<World> {
    let mut w = Box::new(World::new());
    w.revision = WorldSpec::WIDE;
    w.generate(seed);
    w.build(None).unwrap();
    w
}
fn survey(w: &World, note: &str) {
    println!("{note}: {} of {} plots, {} trees, {} triangles of wood, {} of rock, {} anchors, {} stems, {} finds, {} down",
        w.plots.grown.len(), w.plots.count(), w.forest.trees.len(), w.forest.standing.v.len() / 3, w.props.v.len() / 3,
        w.anchor_cells.len(), w.meadow.stems.len(), w.survival.nodes.len(), w.forest.wood.len());
}
fn walk(w: &mut World, from: Eye, metres: f32) -> Eye {
    let mut eye = from;
    let mut times = Vec::new();
    let steps = (metres / 0.05) as i32;
    // Towards the middle, so the walk stays on the map.
    let way = unit(up(v2(0.01, 0.) - from.p.xz(), 0.)).xz();
    for _ in 0..steps {
        let p = eye.p.xz() + way * 0.05;
        eye.p = up(p, w.ground(p.x, p.y) + 1.58);
        let t = Instant::now();
        w.step(eye, 1. / 60.);
        times.push((t.elapsed().as_secs_f64() * 1000., w.plots.grown.len()));
    }
    let (mut still, mut growing) = (Vec::new(), Vec::new());
    for (k, t) in times.iter().enumerate() { if k > 0 && times[k - 1].1 != t.1 { growing.push(t.0) } else { still.push(t.0) } }
    for (name, list) in [("steps", &mut still), ("growing steps", &mut growing)] {
        list.sort_by(f64::total_cmp);
        if let Some(last) = list.last() { println!("walked {metres} m: {} {name}, median {:.1} ms, 99% {:.1}, slowest {last:.1}", list.len(), list[list.len() / 2], list[list.len() * 99 / 100]); }
    }
    eye
}
fn main() {
    if let Some(metres) = std::env::args().nth(1).and_then(|a| a.parse::<f32>().ok()) {
        let mut w = world(7);
        let mut eye = w.spawn;
        for _ in 0..(metres / 100.) as i32 { eye = walk(&mut w, eye, 100.); survey(&w, "so far"); }
        return;
    }
    for seed in [7u64, 12] {
        let t = Instant::now();
        let mut w = world(seed);
        println!("seed {seed}: grown in {:.1} s from {:?}", t.elapsed().as_secs_f64(), w.spawn.p);
        survey(&w, "start");
        let eye = w.spawn;
        let bytes = archive::capture(&mut w, eye, 0.).unwrap();
        println!("a new save holds {:.2} MB", bytes.len() as f64 / 1e6);
        let eye = walk(&mut w, eye, 60.);
        survey(&w, "after the walk");
        let reach = REACH - 2. * SIDE as f32;
        for k in 0..16 { assert!(w.plots.is_grown(eye.p.xz() + radial(k as f32 * TAU / 16.).xz() * reach), "bare land beside the walker"); }
        assert!(w.water.conserved());
        // Barriers that were renewed in places equal those of a full count.
        hewn::water::WaterSystem::barriers(&mut w);
        let local = w.water.all.listing();
        w.index_rocks();
        hewn::water::WaterSystem::barriers(&mut w);
        assert!(local.len() > 50 && local == w.water.all.listing(), "the water sees other rocks after a full count");
        let bytes = archive::capture(&mut w, eye, 1.).unwrap();
        let mut back = world(seed);
        let (mut e, mut time) = (Eye::default(), 0.);
        archive::resume(&mut back, &mut e, &mut time, &bytes).unwrap();
        assert!(back.plots.grown == w.plots.grown && back.survival.nodes.len() == w.survival.nodes.len());
        let again = archive::capture(&mut back, e, time).unwrap();
        let first = again.iter().zip(&bytes).position(|(a, b)| a != b);
        let differ = again.iter().zip(&bytes).filter(|(a, b)| a != b).count();
        assert!(again == bytes, "the save changed when it was loaded: {} and {} bytes, {differ} differ, first at {first:?}", bytes.len(), again.len());
        println!("seed {seed}: reload matches, {:.2} MB", bytes.len() as f64 / 1e6);
    }
}
