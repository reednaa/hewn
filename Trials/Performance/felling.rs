//! What it costs to fell one large tree in a valley: `felling [seed] [thickest]`.
//! Every tick of the fall is timed on its own, until the trunk lies still.
use hewn::field_run::*;
use hewn::handcraft;
use hewn::interface::Interface;
use hewn::world::*;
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
    let mut ticks = vec![];
    let mut still = 0;
    while ticks.len() < 1800 && still < 60 {
        let start = Instant::now();
        w.step(eye, 1. / 120.);
        ticks.push(start.elapsed().as_secs_f32() * 1000.);
        let moving = w.forest.wood.iter().any(|b| b.shape.tree_id == id && b.moving()) || w.forest.trees[tree as usize].falling();
        still = if moving { 0 } else { still + 1 };
    }
    let fallen: Vec<_> = w.forest.wood.iter().filter(|b| b.shape.tree_id == id).collect();
    println!("{} pieces, {} scars, {} vertices of cut marks", fallen.len(), fallen.iter().map(|b| b.shape.scars.len()).sum::<usize>(), w.forest.wounds.v.len());
    let total: f32 = ticks.iter().sum();
    let n = ticks.len();
    ticks.sort_by(f32::total_cmp);
    let at = |q: f32| ticks[((n - 1) as f32 * q) as usize];
    println!("{n} ticks in {total:.0} ms ({:.2} s of play)", n as f32 / 120.);
    println!("mean {:.2} ms, median {:.2}, 95% {:.2}, 99% {:.2}, longest {:.2}. A tick has 8.33 ms.", total / n as f32, at(0.5), at(0.95), at(0.99), ticks[n - 1]);
}
