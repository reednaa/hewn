//! A steel plate without graphics: exact division, conserved mass and
//! momentum, energy accounts, breach and repeatability.
use engine::blast::*;
use engine::math::*;
use engine::medium::Medium;
use engine::shell::*;
use std::time::Instant;

pub fn plate(size: f32, thickness: f32, seed: u32) -> Shell {
    let chart = Chart::Plane { origin: v3(-0.5 * size, 0., 0.), u: X, v: Y };
    Shell::new(ShellMaterial::STEEL, chart, V2::splat(size), thickness, 0.08, seed, false, true)
}
/// A charge at `at`, in a vacuum.
fn burst(at: V3, kg: f32) -> (impl Fn(V3, V3) -> V3, f32) {
    let b = Blast { at, charge: Charge::composition_b(kg), medium: Medium::VACUUM };
    (move |p, n| b.load(p, n), b.duration(at.z.abs()))
}
struct Run { shell: Shell, pieces: Vec<ShellPiece>, ms: f64, loaded: f64, mass: f64 }
fn hit(size: f32, thickness: f32, kg: f32, off: f32, seed: u32, pitch: Option<f32>) -> Run {
    let mut shell = plate(size, thickness, seed);
    if let Some(p) = pitch {
        let chart = shell.chart;
        shell = Shell::new(ShellMaterial::STEEL, chart, V2::splat(size), thickness, p, seed, false, true);
    }
    shell.pace = PACE.get();
    let mass = shell.mass();
    let start = Instant::now();
    let (load, time) = burst(v3(0., 0.5 * size, -off), kg);
    let loaded = shell.strike(load, time);
    let mut pieces = vec![];
    shell.advance(0.003, &mut pieces);
    Run { shell, pieces, ms: start.elapsed().as_secs_f64() * 1e3, loaded, mass }
}
fn describe(name: &str, r: &Run) {
    let flown: f32 = r.pieces.iter().map(|p| p.mass).sum();
    let mut speeds: Vec<f32> = r.pieces.iter().map(|p| length(p.v)).collect();
    speeds.sort_by(f32::total_cmp);
    let l = &r.shell.ledger;
    let total = l.plastic + l.released + l.regrouped + l.flown + r.shell.kinetic() + r.shell.stored();
    println!("{name}: {:5} cells {:5} ticks {:6.0} ms | {:3} pieces ({} flakes) {:6.3} kg, speed {:4.0}/{:4.0}, last {:4.0} us | {:.0} J in, {:.2}% astray", r.shell.cells.len(), r.shell.ticks(), r.ms,
        r.pieces.len(), r.pieces.iter().filter(|p| p.spalled).count(), flown, speeds.get(speeds.len() / 2).unwrap_or(&0.), speeds.last().unwrap_or(&0.),
        r.pieces.iter().map(|p| p.time).fold(0., f32::max) * 1e6, r.loaded, 100. * (total / r.loaded - 1.));
}
fn sweep() {
    for off in [0.035, 0.05, 0.07, 0.15] { for t in [0.003, 0.006, 0.012, 0.025] { for kg in [0.05, 0.2, 0.5, 1.] {
        describe(&format!("off {off:.3} t {:2.0} mm {kg:4.2} kg", t * 1e3), &hit(3., t, kg, off, 5, None));
    } } }
}
fn quick() {
    for pace in [4.5e-7, 9e-7, 1.4e-6, 2e-6] { for (off, t, kg) in [(0.05, 0.006, 0.5), (0.07, 0.006, 0.5), (0.05, 0.012, 1.), (0.035, 0.025, 1.)] { for seed in [5, 6, 7] {
        PACE.set(pace);
        describe(&format!("pace {pace:e} off {off:.3} t {:2.0} mm {kg:4.2} kg", t * 1e3), &hit(3., t, kg, off, seed, None));
    } } }
}
thread_local! { static PACE: std::cell::Cell<f32> = const { std::cell::Cell::new(4.5e-7) }; }
fn main() {
    if std::env::args().any(|a| a == "quick") { return quick(); }
    if std::env::args().any(|a| a == "sweep") { return sweep(); }
    // Division is exact.
    let mut s = plate(1., 0.006, 5);
    let (area, mass) = (s.area(), s.mass());
    assert!((area - 1.).abs() < 1e-5, "area {area}");
    for (i, c) in s.cells.iter_mut().enumerate() { if i % 7 == 0 { c.grain = 0.005; } }
    let before = s.count();
    s.refine();
    println!("{} cells became {}, area {:.8} to {:.8}, mass {:.8} to {:.8}", before, s.count(), area, s.area(), mass, s.mass());
    assert!((s.area() - area).abs() < 2e-6 && (s.mass() - mass).abs() < 1e-5 * mass);

    // Thicker steel holds and a larger charge breaks more, on average.
    let mean = |t: f32, kg: f32| -> (f64, f64) {
        let n = 3;
        let mut sum = (0., 0.);
        for seed in 5..5 + n {
            let r = hit(3., t, kg, 0.05, seed, None);
            check(&r);
            sum.0 += r.pieces.iter().map(|p| p.mass as f64).sum::<f64>() / n as f64;
            sum.1 += r.shell.ledger.flown / n as f64;
        }
        println!("{:2.0} mm, {kg:.2} kg: {:.3} kg thrown with {:.0} J", t * 1e3, sum.0, sum.1);
        sum
    };
    let (a, b, c) = (mean(0.006, 0.05), mean(0.006, 0.5), mean(0.006, 1.));
    let (d, e) = (mean(0.012, 0.5), mean(0.025, 0.5));
    assert!(a.0 == 0. && b.1 > 1e4 && c.1 > 1.5 * b.1, "charge");
    assert!(d.1 < 0.5 * b.1 && e.1 < 0.5 * d.1, "thickness");

    // A close charge throws flakes off the far face of thick steel.
    let r = hit(3., 0.025, 1., 0.035, 5, None);
    check(&r);
    describe("flakes", &r);
    assert!(r.pieces.iter().filter(|p| p.spalled).count() > 5 && r.pieces.iter().filter(|p| p.spalled).all(|p| p.v.z > 0.));

    // The size of the first cells may change where it tears, not how much.
    let energy: Vec<f64> = [0.06, 0.08, 0.11].iter().map(|&p| (0..3).map(|s| {
        let r = hit(3., 0.006, 0.5, 0.05, 5 + s, Some(p));
        check(&r);
        r.shell.ledger.flown / 3.
    }).sum()).collect();
    println!("thrown from cells of 60, 80 and 110 mm: {energy:.0?} J");
    assert!(energy.iter().all(|e| (e / energy[1] - 1.).abs() < 0.35));

    // Same start, same end. Stored in between, still the same.
    let again = |store: bool| {
        let mut r = hit(3., 0.006, 0.5, 0.07, 9, None);
        r.shell.advance(0.01, &mut r.pieces);
        assert!(!r.shell.awake);
        if store {
            let data = r.shell.pack();
            println!("a holed plate of {} cells and {} joints takes {} kB", r.shell.cells.len(), r.shell.joints.len(), data.len() / 1000);
            assert!(Shell::unpack(plate(3., 0.006, 9), &data[..data.len() - 4]).is_none());
            r.shell = Shell::unpack(plate(3., 0.006, 9), &data).expect("restores");
            assert!(r.shell.pack() == data);
        }
        // The second round goes off beside the hole.
        let (load, time) = burst(v3(0.35, 1.5, -0.06), 0.4);
        r.shell.strike(load, time);
        let first = r.pieces.len();
        r.shell.advance(0.003, &mut r.pieces);
        assert!(r.pieces.len() > first, "the second hole");
        (r.pieces.iter().map(|p| (p.mass.to_bits(), p.v.x.to_bits(), p.centre.z.to_bits())).collect::<Vec<_>>(), r.shell.pack())
    };
    assert!(again(false) == again(true) && again(false) == again(false));

    // A free plate keeps the momentum of the load.
    let chart = Chart::Plane { origin: v3(-0.4, -0.4, 0.), u: X, v: Y };
    let mut s = Shell::new(ShellMaterial::STEEL, chart, V2::splat(0.8), 0.006, 0.08, 3, false, false);
    let (load, time) = burst(v3(0.05, 0., -0.05), 0.3);
    s.strike(load, time);
    let sum = |s: &Shell, out: &[ShellPiece]| s.cells.iter().filter(|c| !c.gone).fold(V3::ZERO, |a, c| a + c.v * c.mass) + out.iter().fold(V3::ZERO, |a, p| a + p.v * p.mass);
    let (before, mut out) = (sum(&s, &[]), vec![]);
    for _ in 0..4 { s.advance(1e-4, &mut out); }
    println!("momentum {before:?} became {:?} in {} pieces", sum(&s, &out), out.len());
    assert!(distance(before, sum(&s, &out)) < 2e-3 * length(before));

    // A tight budget costs detail, never mass or a way out.
    let mut s = plate(3., 0.006, 5);
    s.budget = 1600;
    let mass = s.mass();
    let (load, time) = burst(v3(0., 1.5, -0.05), 0.5);
    let loaded = s.strike(load, time);
    let mut pieces = vec![];
    s.advance(0.003, &mut pieces);
    assert!(s.cells.len() <= 1600 + 400);
    let r = Run { shell: s, pieces, ms: 0., loaded, mass };
    check(&r);
    describe("tight budget", &r);
    assert!(!r.pieces.is_empty());
}
fn check(r: &Run) {
    let flown: f64 = r.pieces.iter().map(|p| p.mass as f64).sum();
    assert!((r.shell.mass() + flown - r.mass).abs() < 1e-4 * r.mass, "mass");
    let l = &r.shell.ledger;
    let total = l.plastic + l.released + l.regrouped + l.flown + r.shell.kinetic() + r.shell.stored();
    assert!((total / r.loaded - 1.).abs() < 0.015, "energy {total} of {}", r.loaded);
}
