use hewn::exhibit::*;
use std::time::Instant;

/// The same action trace as measure.rs. Keep the initial world generation
/// and staging outside the ordinary continuous-frame timing distribution.
fn main() {
    let mut w = Box::new(World::new());
    w.style = BedStyle::Joined;
    w.build(None).unwrap();
    let mut exhibit = Exhibit::default();
    println!("frame,cpu_ms,branches,wood_lost,rock_mg,soil_mm3,flying,timber");
    for i in 0..430 {
        let before = Instant::now();
        exhibit.animate(&mut w, "cutaway", i as f32 / 429., 1. / 60.).unwrap();
        let duration = before.elapsed().as_secs_f64() * 1000.;
        let forest = &w.forest;
        let lost: i64 = w.stone_damage.rocks.iter().map(|r| r.milligrams).sum();
        println!("{i},{duration:.5},{},{},{lost},{},{},{}", forest.landing.branch_breaks, forest.landing.stone_atoms,
            forest.landing.displaced, forest.debris.active(), forest.active);
    }
}
