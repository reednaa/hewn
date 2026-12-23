//! A map of the biomes and trees of some seeds, seen from above.
//! `landscape_biomes OUT_PREFIX REVISION SEED...` writes one BMP for each seed.
use hewn::ecology::*;
use hewn::valley::{WorldGenerator, WorldSpec};
use hewn::world::*;
use treeparts::Species;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let prefix = args.first().expect("an output prefix");
    let revision: i32 = args[1].parse().expect("a world revision");
    let scale = if revision >= WorldSpec::WIDE { 1 } else { 4 };
    for seed in args[2..].iter().map(|s| s.parse::<u64>().expect("a seed")) {
        let mut g = WorldGenerator::revised(seed, revision);
        g.generate();
        let e = Ecology::new(&g);
        let n = g.extent().metres * scale;
        let mut image = vec![0u32; (n * n) as usize];
        let mut area = [0usize; Biome::COUNT];
        for z in 0..n / 2 { for x in 0..n / 2 {
            let p = v2(x as f32 + 0.5, z as f32 + 0.5) * (2. / scale as f32) - g.extent().half();
            let s = e.site(p);
            let b = e.biome(p, &s);
            area[b as usize] += 1;
            let c = [0x8fa35a, 0xc3cf8a, 0xb89f63, 0x5d7f6d, 0x7fa58a, 0x4f8f87, 0xb7d36a, 0xb08a9c, 0x9b958c, 0xeadcae][b as usize];
            let light = clamp(1. + 0.9 * (g.height(p + v2(1., -1.)) - g.height(p - v2(1., -1.))) * -0.5, 0.6, 1.3);
            let c = if s.dry < 0. { mix_color(0x3f78a8, 0x1d3f66, -s.dry * 0.4) } else { shade(c, light) };
            for (i, j) in [(0, 0), (1, 0), (0, 1), (1, 1)] { image[((z * 2 + j) * n + x * 2 + i) as usize] = c; }
        } }
        let trees = e.trees();
        for t in &trees {
            let c = match t.species { Species::Oak => 0x4b5d1e, Species::Maple => 0x9c4a1c, Species::Birch => 0xf2f4d0, Species::Pine => 0x2d4a24,
                Species::Fir => 0x12302c, Species::Willow => 0x2f7f5f, _ => 0xff00ff };
            let c = if t.dead { 0x6b5a4a } else { c };
            let (q, r) = ((t.p + g.extent().half()) * scale as f32, max(1.2, t.crown * scale as f32 * 0.8));
            for z in (q.y - r) as i32..=(q.y + r) as i32 { for x in (q.x - r) as i32..=(q.x + r) as i32 {
                if x >= 0 && z >= 0 && x < n && z < n && distance_squared(v2(x as f32, z as f32), q) <= r * r { image[(z * n + x) as usize] = c; }
            } }
        }
        let size = 54 + (n * n * 3) as usize;
        let mut out = Vec::with_capacity(size);
        out.extend_from_slice(b"BM");
        for v in [size as u32, 0, 54, 40, n as u32, (-n) as u32] { out.extend_from_slice(&v.to_le_bytes()); }
        out.extend_from_slice(&[1, 0, 24, 0]);
        for v in [0u32, (n * n * 3) as u32, 2835, 2835, 0, 0] { out.extend_from_slice(&v.to_le_bytes()); }
        for c in image { out.extend_from_slice(&[c as u8, (c >> 8) as u8, (c >> 16) as u8]); }
        std::fs::write(format!("{prefix}-{seed}.bmp"), out).unwrap();
        let shares: Vec<String> = Biome::ALL.iter().filter(|b| area[**b as usize] > 0)
            .map(|b| format!("{} {:.0}%", b.name(), 100. * area[*b as usize] as f32 / (n * n / 4) as f32)).collect();
        println!("{seed} {:?}: {} trees ({} dead). {}", g.region, trees.len(), trees.iter().filter(|t| t.dead).count(), shares.join(", "));
    }
}
