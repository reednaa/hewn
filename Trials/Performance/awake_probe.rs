//! Which loose bodies stay awake after a valley opens, and for how long.
use hewn::field_run::*;
fn main() {
    let mut w = Box::new(World::new());
    w.generate(std::env::args().nth(1).map_or(7, |s| s.parse().unwrap()));
    w.build(None).unwrap();
    let eye = w.camera(0.);
    let mut last = w.forest.revision;
    for i in 0..60 * 12 {
        w.step(eye, 1. / 60.);
        if i % 30 == 0 {
            let moving: Vec<_> = w.forest.wood.iter().filter(|d| d.moving()).collect();
            println!("t {:.1} awake {} active {} revisions {} stirring trees {}", i as f32 / 60., moving.len(), w.forest.active, w.forest.revision - last, w.forest.trees.iter().filter(|t| t.stir > 0.).count());
            last = w.forest.revision;
            for d in moving.iter().take(3) { let c = d.motion.center(&d.pose); println!("   {} g limbs {} at {:.2?} ground {:.2} v {:.3} role {:?} hits {}", d.grams, d.shape.limbs.len(), c, w.ground(c.x, c.z), length(d.motion.velocity), d.shape.limbs[0].role, d.motion.strikes.len()); }
        }
    }
}
