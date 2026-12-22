use hewn::exhibit::*;

/// Replay exactly the simulation frames selected in Film.sh. Camera-only
/// edits and the hold at the end of the mowing pass use the source frame.
fn sample(output: &mut i32, shot: &str, frames: i32, rate: i32, scene: i32) {
    let mut w = Box::new(World::new());
    w.scene = scene;
    w.build(None).unwrap();
    let mut exhibit = Exhibit::default();
    let initial: Vec<V3> = w.forest.debris.chips.iter().map(|c| c.pose.origin).collect();
    let total = w.meadow.total();
    let mut touched = vec![false; w.meadow.stems.len()];
    let mut visited = 0;
    for i in 0..frames {
        let (t, dt) = (i as f32 / (frames - 1) as f32, 1. / rate as f32);
        if shot == "mow" {
            w.meadow.mower.equipped = t < 0.761;
            w.meadow.mower.powered = (0.063..0.735).contains(&t);
            let eye = w.grass_camera(smooth(0.085, 0.708, t));
            w.step(eye, dt as f64);
        } else if Exhibit::has(shot) {
            exhibit.animate(&mut w, shot, t, dt).unwrap();
        } else {
            let eye = w.camera(if shot == "coast" { blend(0., 0.56, t) } else { blend(0.26, 0.87, t) });
            w.step(eye, dt as f64);
        }
        if shot == "mow" && (124..164).contains(&i) { continue; }
        let (m, d) = (&w.meadow, &w.forest.debris);
        let leaves = || d.chips.iter().enumerate().filter(|(_, c)| c.foliage);
        let moved = leaves().filter(|&(k, c)| k < initial.len() && distance(c.pose.origin, initial[k]) > 0.01).count();
        let (loose, mg) = leaves().filter(|(k, _)| *k >= initial.len()).fold((0, 0i64), |(n, mg), (_, c)| (n + 1, mg + c.milligrams as i64));
        let aloft = leaves().filter(|(_, c)| !c.settled).count();
        for r in &m.flex.records { if !std::mem::replace(&mut touched[r.id as usize], true) { visited += 1; } }
        let detached: i64 = [&m.settled, &m.airborne, &m.outside].into_iter().flatten().map(|strip| m.weight(strip)).sum();
        for _ in 0..if shot == "mow" && i == frames - 1 { 45 } else { 1 } {
            println!("{output},{shot},{i},{},{},{visited},{},{},{},{detached},{loose},{aloft},{mg},{},{moved}",
                m.stems.len(), m.flex.records.len(), m.cuts, m.airborne.len(), m.settled.len(), d.natural);
            *output += 1;
        }
    }
    assert!(w.meadow.total() == total && w.meadow.conserved());
}
fn main() {
    println!("frame,chapter,source,stems,bends,loaded,cuts,airborne,settled,loose_ug,leaves,free,loose_mg,litter,moved");
    let mut output = 0;
    for (shot, frames, rate, scene) in [("coast", 92, 30, 0), ("bough", 126, 60, 0), ("meadowwalk", 100, 30, 0), ("grasscut", 96, 60, 0),
        ("mow", 168, 30, 0), ("leafwalk", 126, 45, 1), ("sunset", 86, 30, 2)] { sample(&mut output, shot, frames, rate, scene); }
    assert!(output == 798);
}
