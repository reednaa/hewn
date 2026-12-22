use hewn::world::*;
use std::time::Instant;

fn report(label: &str, mut samples: Vec<f64>) {
    samples.sort_unstable_by(f64::total_cmp);
    let n = samples.len();
    let mean = samples.iter().sum::<f64>() / n as f64;
    println!("{label:<21} {mean:6.3}  {:6.3}  {:6.3}  {:6.3}  {:6.3}", samples[n / 2], samples[n * 95 / 100], samples[n * 99 / 100], samples[n - 1]);
}
fn ms(start: Instant) -> f64 { start.elapsed().as_secs_f64() * 1000. }
fn main() {
    println!("60 Hz input, 120 Hz physics. CPU milliseconds including mesh generation.");
    println!("case                   mean   median  p95     p99     max");
    let (mut dig, mut grass, mut harvest, mut idle, mut flight, mut clip) = (vec![], vec![], vec![], vec![], vec![], vec![]);
    for iteration in 0..4 {
        let mut w = Box::new(World::new());
        w.build(None).unwrap();
        let original = w.bed.inventory();
        let blades = w.meadow.total();
        for frame in 0..120 {
            let start = Instant::now();
            let e = w.camera(frame as f32 / 120.);
            w.step(e, 1. / 60.);
            idle.push(ms(start));
        }
        for frame in 0..360 {
            let z = 3.45;
            let x = w.path(z);
            let e = Eye::new(v3(x, w.height(x, z) + 1.58, z), if frame >= 148 { 0.54 } else { 0. }, -1.02);
            if frame == 15 { assert!(w.tool.start(&w.bed, e)); }
            w.tool.tipping = (168..258).contains(&frame);
            let start = Instant::now();
            w.step(e, 1. / 60.);
            if (27..87).contains(&frame) { dig.push(ms(start)); }
            if (169..270).contains(&frame) { flight.push(ms(start)); }
        }
        let (bed, carried) = (w.bed.inventory(), w.tool.inventory());
        assert!((0..SUBSTANCES).all(|k| original.amount[k] == bed.amount[k] + carried.amount[k]));
        w.tool.equipped = false;
        w.meadow.mower.equipped = true;
        w.meadow.mower.powered = true;
        for frame in 0..300 {
            let e = w.grass_camera(frame as f32 / 300.);
            let start = Instant::now();
            w.meadow.advance_bed(&w.bed, e, 1. / 60.);
            harvest.push(ms(start));
            let middle = Instant::now();
            w.moving.v.clear();
            mower_mesh(&mut w.moving, &w.meadow.mower);
            w.litter.update(&mut w.moving, &w.meadow);
            clip.push(ms(middle));
            grass.push(ms(start));
        }
        let m = &w.meadow;
        assert!(blades == m.total());
        if iteration == 0 {
            println!("Trace {} blades, {} cuts, {} clippings on ground, {:.4} g harvested", m.stems.len(), m.cuts, m.settled.len(), (m.total() - m.standing()) as f64 * 1.0e-6);
        }
    }
    for (label, samples) in [("idle walk", idle), ("shovel", dig), ("pour and settle", flight), ("mower total", grass), ("  cutter + flight", harvest), ("  geometry", clip)] {
        report(label, samples);
    }
}
