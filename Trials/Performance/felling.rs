//! What it costs to fell one large tree in a valley: `felling [seed] [thickest]`.
//! `felling 7 0.3 235..290` stops before tick 235 for a profiler.
//! Every tick of the fall is timed on its own, until the trunk lies still.
use hewn::field_run::*;
use hewn::handcraft;
use hewn::interface::Interface;
use std::time::Instant;

fn main() {
    let mut args = std::env::args().skip(1);
    let seed = args.next().map_or(7, |s| s.parse().unwrap());
    let thickest: f32 = args.next().map_or(0.3, |s| s.parse().unwrap());
    let mut w = Box::new(World::new());
    w.generate(seed);
    w.build(None).unwrap();
    let grown = |item, i| forage::grow(item, specimen_id(0x77, i), 0, false, false);
    let head = (0..60).filter_map(|i| handcraft::preview(&grown(Item::Stone, i), Form::Axe)).next().unwrap();
    let handle = (0..60).map(|i| grown(Item::Stick, 900 + i)).find(|a| handcraft::handle(a)).unwrap();
    let axe = handcraft::bind(&handle, &head, &workshop::twist(&[grown(Item::Fibre, 0), grown(Item::Fibre, 1)])).unwrap();
    assert!(w.survival.inv.put(axe.clone()));
    w.survival.inv.pin(0, axe.id);
    assert!(Interface::quick_use(&mut w, 1));
    let mut run = FieldRun::new(&mut w);
    let mut trees: Vec<_> = (0..).zip(&run.w.forest.trees).filter(|(_, t)| t.shape.limbs.first().is_some_and(|l| l.r0 <= thickest)).map(|(i, t)| (i, t.shape.limbs[0].r0)).collect();
    trees.sort_by(|a, b| b.1.total_cmp(&a.1));
    let (tree, radius) = trees.into_iter().take(80).find(|&(i, _)| run.aim_blow(i, 0)).expect("a tree in reach");
    let shape = &run.w.forest.trees[tree as usize].shape;
    println!("Tree {tree}: {:.2} m thick, {} limbs, {} vertices", 2. * radius, shape.limbs.len(), shape.v.len());
    let id = shape.tree_id;
    let start = Instant::now();
    run.weaken(tree, 0).unwrap();
    println!("Chopped in {:.1} s", start.elapsed().as_secs_f32());
    let eye = run.eye;
    let window = args.next().map(|a| a.split_once("..").map(|(a, b)| (a.parse::<usize>().unwrap(), b.parse::<usize>().unwrap())).expect("from..to"));
    // The game shows every second tick at 60 pictures a second.
    let mut ticks = vec![];
    let mut still = 0;
    while ticks.len() < 1800 && still < 60 {
        if let Some((from, to)) = window {
            // Wait here for a profiler, and leave again after the window.
            if ticks.len() == from { std::process::Command::new("kill").args(["-STOP", &std::process::id().to_string()]).status().unwrap(); }
            if ticks.len() == to { return; }
        }
        let start = Instant::now();
        w.display_tick(eye, 1. / 120., ticks.len() % 2 == 1);
        ticks.push(start.elapsed().as_secs_f32() * 1000.);
        let moving = w.forest.wood.iter().any(|b| b.shape.tree_id == id && b.moving()) || w.forest.trees[tree as usize].falling();
        still = if moving { 0 } else { still + 1 };
    }
    let fallen: Vec<_> = w.forest.wood.iter().filter(|b| b.shape.tree_id == id).collect();
    println!("{} pieces, {} scars, {} vertices of cut marks", fallen.len(), fallen.iter().map(|b| b.shape.scars.len()).sum::<usize>(), w.forest.wounds.v.len());
    let mut hash = std::hash::DefaultHasher::new();
    std::hash::Hasher::write(&mut hash, &hewn::archive::capture(&mut w, eye, 0.).unwrap());
    std::hash::Hasher::write(&mut hash, hewn::mesh::vertex_bytes(&w.forest.wounds.v));
    std::hash::Hasher::write(&mut hash, hewn::mesh::vertex_bytes(&w.forest.debris.landed.v));
    println!("World {:016x}", std::hash::Hasher::finish(&hash));
    let total: f32 = ticks.iter().sum();
    let n = ticks.len();
    let mut worst: Vec<_> = (0..n).collect();
    worst.sort_by(|&a, &b| ticks[b].total_cmp(&ticks[a]));
    println!("Longest ticks at {:?}", worst[..12].iter().map(|&i| (i, ticks[i].round())).collect::<Vec<_>>());
    let mut frames: Vec<f32> = ticks.chunks(2).map(|t| t.iter().sum()).collect();
    frames.sort_by(f32::total_cmp);
    println!("{} of {} pictures over 16.7 ms, longest {:.1}", frames.iter().filter(|&&t| t > 16.7).count(), frames.len(), frames[frames.len() - 1]);
    println!("{} ticks over 8.33 ms", ticks.iter().filter(|&&t| t > 8.33).count());
    ticks.sort_by(f32::total_cmp);
    let at = |q: f32| ticks[((n - 1) as f32 * q) as usize];
    println!("{n} ticks in {total:.0} ms ({:.2} s of play)", n as f32 / 120.);
    println!("mean {:.2} ms, median {:.2}, 95% {:.2}, 99% {:.2}, longest {:.2}. A tick has 8.33 ms.", total / n as f32, at(0.5), at(0.95), at(0.99), ticks[n - 1]);
}
