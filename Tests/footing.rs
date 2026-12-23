//! Landing on soil redraws the whole tile around it. Ground which did not
//! move must keep its material and colour.
use hewn::field_run::*;
use hewn::page_manager::PageManager;
use hewn::walker::Walker;
use std::collections::HashMap;

fn main() {
    for seed in [7, 11] {
        let mut w = Box::new(World::new());
        w.generate(seed);
        w.build(None).unwrap();
        let mut eye = w.camera(0.);
        let mut walker = Walker::default();
        for i in 0..240 {
            if i % 80 == 20 { walker.jump(&w); }
            walker.advance(&mut w, &mut eye, V2::ZERO, false, false, 1. / 60.);
            w.step(eye, 1. / 60.);
        }
        let g = w.terrain.clone().unwrap();
        let page = PageManager::index(w.bed.extent, eye.p.xz());
        let key = |t: &[Vertex]| [t[0], t[1], t[2]].map(|v| (v.x.to_bits(), v.y.to_bits(), v.z.to_bits()));
        let (mut still, mut moved) = (0, 0);
        for k in 0..PageManager::PANELS {
            let (mut before, mut after) = (Mesh::default(), Mesh::default());
            PageManager::panel(&mut before, &g, page, k, None);
            PageManager::panel(&mut after, &g, page, k, Some(&w.bed));
            let old: HashMap<_, _> = before.v.chunks_exact(3).map(|t| (key(t), t[0])).collect();
            for t in after.v.chunks_exact(3) {
                let Some(v) = old.get(&key(t)) else { moved += 1; continue };
                still += 1;
                assert_eq!((v.attrs, v.albedo), (t[0].attrs, t[0].albedo), "seed {seed}, tile {k}, {:?}", v.pos());
            }
        }
        assert!(moved > 0, "the jump left no print");
        assert!(still > 100 * moved, "only {still} facets kept their place");
        assert!((0..w.bed.cells.len()).any(|i| w.bed.cells[i].offset() < -0.001), "no column was pressed down");
        println!("Seed {seed}: {moved} facets pressed, {still} others unchanged");
    }
}
