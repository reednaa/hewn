//! Compare the broken surface of repeated blows with the cells that left.
//! Run with and without HEWN_STONE_SURFACE=smooth.
use hewn::stone_damage::*;
use std::time::Instant;

#[derive(Default)]
struct Rock { props: Mesh, debris: WoodDebris, damage: StoneDamage }
impl TimberWorld for Rock {
    fn ground(&self, _: f32, _: f32) -> f32 { -1. }
    fn anchor_shift(&self, _: u32) -> f32 { 0. }
}
impl StoneWorld for Rock {
    fn scene(&self) -> i32 { 17 }
    fn stone_parts(&mut self) -> (&mut StoneDamage, &mut Mesh, &mut WoodDebris) { (&mut self.damage, &mut self.props, &mut self.debris) }
}
/// Zero for a closed surface: the area vectors cancel. In mm².
fn leak(m: &Mesh) -> f32 {
    length(m.v.chunks_exact(3).fold(V3::ZERO, |s, t| s + cross(t[1].pos() - t[0].pos(), t[2].pos() - t[0].pos()) * 0.5)) * 1e6
}
fn main() {
    println!("scene,blow,no_effect,cells,skin_triangles,skin_leak_mm2,worst_chip_leak_mm2,cell_cm3,cavity_cm3,chip_cm3,strike_ms");
    for (name, joules, spread) in [("tap", 20., 0.), ("pit", 48., 0.004), ("field", 48., 0.09)] {
        let mut w = Rock::default();
        if name == "field" { w.props.block(V3::ZERO, v3(0.5, 0.3, 0.5), 0x908678, STONE) } else {
            w.props.stone(&mut RNG { seed: 1947 }, V3::ZERO, v3(0.42, 0.476, 0.446), 0x978485);
        }
        let mut idle = 0;
        let (mut blows, mut indexing) = (vec![], vec![]);
        let mut index = ContactIndex::new();
        let mut contact = StoneContact::default();
        let mut rng = RNG { seed: 5 };
        for i in 1..=40 {
            let from = v3(rng.range(-spread, spread), 1., rng.range(-spread, spread) - 0.001);
            // The highest triangle under the tool, struck along its normal.
            let mut best = (-1, V3::ZERO);
            for (k, t) in w.props.v.chunks_exact(3).enumerate() {
                let [a, b, c] = [0, 1, 2].map(|j| t[j].pos());
                let n = cross(b - a, c - a);
                if n.y.abs() < 1e-12 { continue; }
                let y = a.y - (n.x * (from.x - a.x) + n.z * (from.z - a.z)) / n.y;
                let p = v3(from.x, y, from.z);
                if distance_squared(mineral::closest_point(p, a, b, c), p) < 1e-11 && (best.0 < 0 || y > best.1.y) { best = (k as i32 * 3, p); }
            }
            let start = Instant::now();
            let hit = StoneStrike { face: best.0, point: best.1, motion: -Y, energy: joules, ..Default::default() };
            let e = StoneDamage::strike(&mut w, &hit);
            let ms = start.elapsed().as_secs_f32() * 1e3;
            if e.work <= 0. { idle += 1; } else {
                blows.push(ms);
                let start = Instant::now();
                contact.build(&w.props);
                index.build(&w.props, 0, true);
                indexing.push(start.elapsed().as_secs_f32() * 1e3);
            }
            if ![1, 2, 5, 10, 20, 40].contains(&i) || w.damage.rocks.is_empty() { continue; }
            let r = &w.damage.rocks[0];
            let volume = |m: &Mesh| kerf::volume(m).abs() * 1e6;
            println!("{name},{i},{idle},{},{},{:.4},{:.4},{:.3},{:.3},{:.3},{ms:.2}", r.removed.len(), r.skin.v.len() / 3, leak(&r.skin),
                w.debris.chips.iter().map(|c| leak(&c.shape)).fold(0., f32::max), r.released_nanograms as f32 / r.density * 1e-6,
                volume(&r.original) - volume(&r.skin), w.debris.chips.iter().map(|c| volume(&c.shape)).sum::<f32>());
        }
        let last = indexing.last().copied().unwrap_or(0.);
        for v in [&mut blows, &mut indexing] { v.sort_by(f32::total_cmp); }
        let at = |v: &[f32], q: usize| v[(v.len() - 1) * q / 100];
        println!("TIME {name} strike median {:.1} p90 {:.1} ms, contact index median {:.1} last {last:.1} ms", at(&blows, 50), at(&blows, 90), at(&indexing, 50));
    }
}
