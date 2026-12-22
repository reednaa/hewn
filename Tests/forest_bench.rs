use hewn::contact::ContactIndex;
use hewn::world::{BedStyle, World};
use std::time::Instant;

fn main() {
    for scene in 0..3 {
        let mut w = World::new();
        w.scene = scene;
        w.style = BedStyle::Joined;
        w.build(None).unwrap();
        let f = &mut w.forest;
        let (roots, initial) = (f.trees.len(), f.standing.v.len());
        let source = f.wood.last().unwrap().clone();
        const TRIALS: usize = 90;
        let (mut worst, mut elapsed) = (0f64, 0f64);
        for j in 0..TRIALS {
            let spare = (j % 2 != 0).then(|| source.clone());
            let t = Instant::now();
            match spare { Some(body) => f.wood.push(body), None => { f.wood.pop(); } }
            f.rebuild(false);
            let micro = t.elapsed().as_secs_f64() * 1e6;
            elapsed += micro;
            worst = worst.max(micro);
            assert!(f.spans.len() == roots + f.wood.len());
            assert!(f.standing.v.len() == initial - if j % 2 != 0 { 0 } else { source.shape.v.len() });
        }
        let mut full = ContactIndex::default();
        full.build(&f.standing, 0, false);
        assert!(full.bins == f.index.bins);
        println!("Scene {scene}   {roots} trees   {initial} vertices   {TRIALS} removals/replacements   mean {:.2} us   max {worst:.2} us",
            elapsed / TRIALS as f64);
    }
}
