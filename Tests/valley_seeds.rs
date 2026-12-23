use hewn::walker::*;
use std::time::Instant;

fn main() {
    let count: u64 = std::env::args().nth(1).map_or(100, |s| s.parse().expect("a number of seeds"));
    println!("seed,family,x,y,z,distance,steps_m,trees,stems,sites,source,wet_m3,build_ms");
    for i in 0..count {
        let mut w = Box::new(World::default());
        let start = Instant::now();
        w.generate(i);
        w.build(None).unwrap();
        let elapsed = start.elapsed();
        let mut e = w.camera(0.);
        let p = e.p.xz();
        assert!(w.water_depth(p) < 0.02 && w.bed.extent.inside(p, 2.));
        assert!(!w.tool.equipped && w.survival.inv.stock().is_empty());
        let mut walker = Walker::default();
        for _ in 0..70 {
            walker.advance(&mut w, &mut e, v2(0., 1.), false, false, 1. / 60.);
            w.step(e, 1. / 60.);
        }
        let travel = distance(e.p.xz(), p);
        println!("{i},{},{:.3},{:.3},{:.3},{:.2},{travel:.2},{},{},{},{},{:.3},{:.1}", w.terrain.as_ref().unwrap().region as i32,
            p.x, w.spawn.p.y, p.y, length(p), w.forest.trees.len(), w.meadow.stems.len(), w.survival.nodes.len(), w.water.spring,
            w.water.initial, elapsed.as_secs_f64() * 1e3);
        assert!(travel > 2.45 && !walker.swimming && w.water.conserved());
    }
}
