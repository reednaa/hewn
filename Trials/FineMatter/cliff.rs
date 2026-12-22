use hewn::archive::*;
use std::collections::BTreeSet;

fn check(w: &mut World) -> usize {
    let mut ids = BTreeSet::new();
    let mut mg = 0;
    let r = &mut w.stone_damage.rocks[0];
    assert!(r.grid.paged() && !r.grid.pages.is_empty());
    for chip in w.forest.debris.chips.iter().filter(|c| c.mineral) {
        assert!(chip.origin == r.source);
        mg += chip.milligrams as i64;
        for &id in &chip.atoms {
            let center = r.grid.center(id);
            assert!(r.grid.valid(id) && r.grid.at(center) == id && ids.insert(id));
        }
    }
    assert!(mg == r.milligrams && mg + r.remaining() == r.original_milligrams);
    assert!(ids.iter().eq(&r.removed));
    ids.len()
}
/// Work a cliff that has more cells than a 32 bit address can hold.
fn main() {
    let mut w = Box::new(World::new());
    w.style = BedStyle::Joined;
    w.build(None).unwrap();
    let mut largest = StoneRock::default();
    let mut known = BTreeSet::new();
    let count = w.props.v.len();
    for face in (0..count).step_by(3) {
        let v = w.props.v[face];
        let p = v.pos();
        if known.contains(&(face as i32)) || !mineral::usable(&w.props, face as i32, false) || p.x.abs() > 18.5 || !(-2.5..=23.).contains(&p.z)
            || !stone_offset(&*w, v.attrs >> 16).is_finite() { continue; }
        let Some(r) = mineral::source(&w.props, count, face as i32, w.scene, false, None) else { continue };
        known.extend(r.faces.iter().map(|f| f.face));
        if r.count() > largest.count() { largest = r; }
    }
    assert!(largest.count() > i32::MAX as i64);
    println!("Cove rock has {} addressable sites.", largest.count());
    let shift = stone_offset(&*w, largest.anchor);
    let pick = |k: usize| {
        let f = &largest.faces[k];
        let [a, b, c] = [0, 1, 2].map(|i| largest.original.v[k * 3 + i].pos());
        let n = face(a, b, c) * if f.reverse { -1. } else { 1. };
        StoneStrike { face: f.face, point: (a + b + c) * (1. / 3.) + Y * shift, motion: -n, energy: 32., area: 0., driver: StoneDriver::Pick }
    };
    for k in [3, 9, 22, 28] {
        let hit = StoneDamage::strike(&mut *w, &pick(k));
        println!("Face {k} released {} sites and {} mg in {} chips.", hit.atoms, hit.milligrams, hit.fragments);
        assert!(hit.changed());
        check(&mut w);
    }
    let grid = &w.stone_damage.rocks[0].grid;
    let pages = grid.pages.clone();
    assert!(pages.len() >= 4);
    let mut invalid = mineral::Grid::default();
    (invalid.nx, invalid.ny, invalid.nz) = (grid.nx, grid.ny, grid.nz);
    assert!(!invalid.restore(vec![pages[0], pages[0]]));
    let outside = mineral::Grid::tile(grid.nx + 16, 0, 0);
    let save = |w: &mut World| { let mut ar = Archive::writer(); ar.minerals(w).unwrap(); ar.out };
    let saved = save(&mut w);
    let mut two = Box::new(World::new());
    two.style = w.style;
    two.build(None).unwrap();
    // Test the actual loader with invalid tile coordinates and an alias.
    let bytes: Vec<u8> = pages.iter().flat_map(|p| p.to_le_bytes()).collect();
    let at = saved.windows(bytes.len()).position(|s| s == bytes).expect("the tiles are in the save");
    for bad in [pages[1], 1 << 63, outside] {
        let mut corrupted = saved.clone();
        corrupted[at..at + 8].copy_from_slice(&bad.to_le_bytes());
        assert!(Archive::reader(&corrupted).minerals(&mut two).is_err());
        two.stone_damage = StoneDamage::default();
    }
    Archive::reader(&saved).minerals(&mut two).unwrap();
    assert!(two.stone_damage.rocks[0].grid.pages == pages);
    assert!(save(&mut two) == saved);
    let same = |a: &World, b: &World| {
        assert!(vertex_bytes(&a.props.v) == vertex_bytes(&b.props.v) && a.stone_damage.rocks[0].removed == b.stone_damage.rocks[0].removed);
    };
    same(&w, &two);
    let hit = pick(34);
    let (a, b) = (StoneDamage::strike(&mut *w, &hit), StoneDamage::strike(&mut *two, &hit));
    assert!(a.changed() && a.milligrams == b.milligrams && a.atoms == b.atoms);
    same(&w, &two);
    let atoms = check(&mut w);
    println!("Verified {atoms} excised sites across {} tiles, matching geometry and next strike after save.", w.stone_damage.rocks[0].grid.pages.len());
}
