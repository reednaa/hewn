use hewn::contact::*;
use hewn::forage_shapes as forage;
use hewn::material_work::*;
use hewn::plants::*;
use hewn::wood_atoms::*;
use treeparts as tp;

fn check_chips(m: &Mesh, grid: &WoodGrid, removed: &[i32], chips: &[Mesh], addresses: &kerf::Chunks) {
    assert!(!removed.is_empty() && chips.len() == addresses.len());
    let section = kerf::Section::new(&m.limbs[0], grid);
    let mut all = vec![];
    for (chip, atoms) in chips.iter().zip(addresses) {
        assert!(!chip.v.is_empty() && !atoms.is_empty());
        // Each fragment grows along shared faces. Its dimensions are
        // determined by the original grain and the actual cut.
        for (k, &next) in atoms.iter().enumerate().skip(1) {
            assert!(atoms[..k].iter().any(|&earlier| (0..4).any(|axis| [-1, 1].iter().any(|&sign| grid.adjacent(earlier, axis, sign) == next))));
        }
        let mut expected = 0f64;
        for &id in atoms {
            assert!(grid.removed(id));
            all.push(id);
            expected += section.volume(id) as f64;
        }
        assert!(tp::finite(kerf::center(chip)));
        // A sliver at the bark can be orders of magnitude smaller than
        // one complete cell. Allow a few micrometres of position error.
        assert!((kerf::volume(chip) as f64 - expected).abs() < 3.0e-9 + expected * 0.001);
        let (mut balance, mut total) = (V3::ZERO, 0.);
        for t in chip.v.chunks_exact(3) {
            let area = cross(t[1].pos() - t[0].pos(), t[2].pos() - t[0].pos());
            total += length(area);
            balance += area;
        }
        assert!(total > 0. && length(balance) < 0.001 * total + 0.0000003);
    }
    let mut original = removed.to_vec();
    original.sort_unstable();
    all.sort_unstable();
    assert!(original == all && all.windows(2).all(|p| p[0] != p[1]));
}

fn notch(m: &mut Mesh, row: i32, side: i32, depth: f32) {
    let l = m.limbs[0];
    let g = &mut m.grids[0];
    let mut removed = vec![];
    {
        let s = kerf::Section::new(&l, g);
        let u = (row as f32 - s.a.y) / (s.b.y - s.a.y);
        let mut radius = blend(s.r0, s.r1, u);
        // The negative side of an odd-sided trunk is a flat face. Measure
        // depth from that face so a fine pitch still reaches real wood.
        if side < 0 && l.sides & 1 != 0 { radius *= (PI / l.sides as f32).cos(); }
        for j in row - 4..row + 4 {
            for k in 0..g.nz {
                for i in 0..g.nx {
                    let id = g.cell(i, j, k);
                    if !g.solid(id) { continue; }
                    let d = radius - (side * (i - g.nx / 2)) as f32;
                    if d + (j as f32 + 0.5 - row as f32).abs() * 1.7 < depth && s.volume(id) > 1.0e-11 { removed.push(id); }
                }
            }
        }
    }
    for &id in &removed { assert!(g.erase(id, true)); }
    kerf::release_unsupported(g, &mut removed);
    let before = tp::volume(&l);
    let (chips, addresses) = kerf::bite(m, 0, &removed, None, &[]).unwrap();
    assert!(tp::valid(m) && m.limbs[0].net_volume > 0.);
    let g = &m.grids[0];
    check_chips(m, g, &removed, &chips, &addresses);
    let s = kerf::Section::new(&l, g);
    let lost: f64 = removed.iter().map(|&id| s.volume(id) as f64).sum();
    assert!(((before - tp::volume(&m.limbs[0])) as f64 - lost).abs() < 1.0e-7);
}

fn separate(m: &mut Mesh, row: i32, high: &mut Mesh) {
    let l = m.limbs[0];
    let old = m.grids[0].clone();
    let height = row as f32 * old.pitch - old.local(l.a).y;
    let cut = tp::cut_at(m, 0, height / distance(l.a, l.b));
    let before = tp::frame(m);
    assert!(kerf::separate(m, cut, high, None));
    let (a, b) = (tp::frame(m), tp::frame(high));
    assert!(before.grams == a.grams + b.grams);
    assert!((before.size.volume - a.size.volume - b.size.volume).abs() < 0.000001);
    assert!(m.grids.len() == 1 && high.grids.len() == 1);
    let (low, top) = (&m.grids[0], &high.grids[0]);
    for id in 0..old.state.size() as i32 {
        let below = old.iy(id) < row;
        assert!(low.state.get(id) == if below { old.state.get(id) } else { 0 });
        assert!(top.state.get(id) == if below { 0 } else { old.state.get(id) });
        if old.iy(id) == row - 1 { assert!(!low.linked(id, 1) && !top.linked(id, 1)); }
    }
}

fn taper() {
    let mut m = Mesh::default();
    tp::record(&mut m, 1001);
    let p = v3(11.47, 1.3, 16.28);
    let q = p + v3(0.04, 1.45, -0.076);
    tp::rod(&mut m, -1, TreeRole::Trunk, p, q, 0.156, 0.114, 7, 0x84633e, tp::Species::Pine);
    tp::rod(&mut m, 0, TreeRole::Branch, blend(p, q, 0.88), q + Z * 0.52, 0.028, 0.013, 5, 0x735231, tp::Species::Pine);
    let untouched = m.v[m.limbs[1].first as usize..].to_vec();
    wood::activate(&mut m, 0);
    {
        let g = &m.grids[0];
        let s = kerf::Section::new(&m.limbs[0], g);
        let (mut sum, mut area, mut center) = (0f64, 0f64, V3::ZERO);
        for id in (0..g.state.size() as i32).filter(|&id| g.solid(id)) {
            sum += s.volume(id) as f64;
            if g.iy(id) != 23 { continue; }
            let patch = s.bond(id);
            center += (patch.center - p) * patch.area;
            area += patch.area as f64;
        }
        let u = 24. * g.pitch / distance(p, q);
        let radius = blend(0.156f32, 0.114, u);
        assert!((sum - tp::volume(&m.limbs[0]) as f64).abs() < 0.0000005);
        assert!((area - 3.5 * ((TAU / 7.).sin() * sq(radius)) as f64).abs() < 0.000001);
        assert!(distance(p + center / area as f32, blend(p, q, u)) < 0.00003);
    }
    notch(&mut m, 24, 1, 5.);
    notch(&mut m, 24, 1, 9.);
    notch(&mut m, 61, -1, 6.);
    let mut top = Mesh::default();
    separate(&mut m, 24, &mut top);
    assert!(top.limbs.len() == 2);
    let first = top.limbs[1].first as usize;
    assert!(vertex_bytes(&top.v[first..first + untouched.len()]) == vertex_bytes(&untouched));
    let f = tp::frame(&top);
    let held = tp::to_artifact(&top, 1002).unwrap();
    assert!(held.shape.grids.len() == 1);
    assert!(distance(f.world(held.shape.grids[0].center(237)), top.grids[0].center(237)) < 0.00001);
    let (mut resumed, mut end) = (held.shape.clone(), Mesh::default());
    notch(&mut resumed, 61, -1, 9.);
    separate(&mut resumed, 61, &mut end);
}

fn splinter() {
    let mut m = Mesh::default();
    tp::record(&mut m, 1010);
    tp::rod(&mut m, -1, TreeRole::Branch, V3::ZERO, Y * 0.71, 0.073, 0.064, 5, 0x734532, tp::Species::Pine);
    let g = wood::activate(&mut m, 0);
    let center = g.cell(g.nx / 2, 16, g.nz / 2);
    let mut removed = vec![];
    for i in 0..4 {
        for sign in [-1, 1] {
            let id = g.adjacent(center, i, sign);
            assert!(g.erase(id, true));
            removed.push(id);
        }
    }
    assert!(g.solid(center) && kerf::release_unsupported(g, &mut removed) == 1);
    assert!(g.removed(center) && *removed.last().unwrap() == center);
    assert!(kerf::release_unsupported(g, &mut removed) == 0);
}

/// A strip of wood with a pre-existing break and a line of direct edge
/// contacts. The old break cannot weld itself back into a flying chip.
fn grain() {
    let mut m = Mesh::default();
    tp::record(&mut m, 1124);
    tp::rod(&mut m, -1, TreeRole::Trunk, V3::ZERO, Y * 0.72, 0.118, 0.106, 7, 0x723f25, tp::Species::Pine);
    let g = wood::activate(&mut m, 0);
    let (mut removed, mut contacts) = (vec![], vec![]);
    for k in -3..=3 {
        for i in 0..3 {
            for j in 12..24 {
                let id = g.cell(g.nx / 2 + i, j, g.nz / 2 + k);
                assert!(g.solid(id));
                if j == 17 { assert!(g.sever(id, 1)); }
                if j == 14 && i == 0 { contacts.push(g.center(id)); }
                removed.push(id);
            }
        }
    }
    let prior = g.bonds.clone();
    for &id in &removed { assert!(g.erase(id, true)); }
    let mut replay = m.clone();
    let (chips, addresses) = kerf::bite(&mut m, 0, &removed, Some(&prior), &contacts).unwrap();
    let g = &m.grids[0];
    check_chips(&m, g, &removed, &chips, &addresses);
    let (mut dust, mut along, mut lateral, mut across_pairs, mut along_pairs) = (0, 0, 0, 0, 0);
    for part in &addresses {
        for &id in part {
            assert!((g.iy(id) < 18) == (g.iy(part[0]) < 18));
            for &point in &contacts { if g.at(point) == id { assert!(part.len() == 1); dust += 1; } }
            for axis in 0..3 {
                let next = id + g.step(axis);
                if prior.get(id) & (1 << axis) == 0 || !g.removed(next) { continue; }
                let joined = part.contains(&next) as usize;
                if axis == 1 { along_pairs += 1; along += joined; } else { across_pairs += 1; lateral += joined; }
            }
        }
    }
    assert!(dust == contacts.len() && along > removed.len() / 2);
    assert!(along * across_pairs > 2 * lateral * along_pairs);
    let (_, other) = kerf::bite(&mut replay, 0, &removed, Some(&prior), &contacts).unwrap();
    assert!(addresses == other);
}

/// Load a single reference section without an axe notch. All relief on
/// the two new surfaces must come from the material and the advancing tear.
fn tear(seed: u64) -> Vec<i32> {
    let (mut m, mut top) = (Mesh::default(), Mesh::default());
    tp::record(&mut m, seed);
    tp::rod(&mut m, -1, TreeRole::Trunk, V3::ZERO, Y * 0.8, 0.08, 0.066, 9, 0x885322, tp::Species::Pine);
    let original = wood::activate(&mut m, 0).clone();
    let (mass, volume) = (tp::milligrams(&m), tp::volume(&m.limbs[0]) as f64);
    let row = original.ny / 2;
    let hit = WoodImpact { motion: X, momentum: 100., ..Default::default() };
    let mut result = wood::Result { limb: 0, low: row, high: row - 1, ..Default::default() };
    result.separated = wood::solve(&mut m, 0, &mut result, -Y * 9.81, &hit, true);
    let g = &m.grids[0];
    let path = &result.split;
    assert!(result.separated && path.row == row && path.first < row && path.last > row);
    assert!((path.last - path.first) as f32 * g.pitch > 0.012);
    let (mut side, mut ends) = (0, 0);
    let below = |i: i32| g.iy(i) < path.height[(i % g.layer()) as usize];
    for id in (0..g.state.size() as i32).filter(|&id| g.solid(id)) {
        for axis in (0..4).filter(|&axis| original.linked(id, axis)) {
            let crosses = below(id) != below(g.adjacent(id, axis, 1));
            assert!(g.linked(id, axis) != crosses);
            if crosses { if axis == 1 { ends += 1; } else { side += 1; } }
        }
    }
    assert!(side > 0 && ends > 0 && side + ends == result.failed);
    assert!(wood::detach(&mut m, &result, &mut top));
    assert!(tp::valid(&m) && tp::valid(&top) && tp::milligrams(&m) + tp::milligrams(&top) == mass);
    let (low, high) = (&m.grids[0], &top.grids[0]);
    let solid = kerf::Section::new(&m.limbs[0], low);
    let mut measured = 0f64;
    for i in 0..original.state.size() as i32 {
        assert!(low.solid(i) as i32 + high.solid(i) as i32 == original.solid(i) as i32);
        if low.solid(i) { measured += solid.volume(i) as f64; }
    }
    assert!((measured - tp::volume(&m.limbs[0]) as f64).abs() < 1.0e-7);
    assert!((volume - measured - tp::volume(&top.limbs[0]) as f64).abs() < 1.0e-7);
    // A fresh tear has two copies of each triangle with opposite winding.
    let scars = |m: &Mesh| -> Vec<[V3; 3]> {
        m.v.chunks_exact(3).filter(|t| t[0].attrs & 255 == HANDLE).map(|t| [t[0].pos(), t[1].pos(), t[2].pos()]).collect()
    };
    let (a, b) = (scars(&m), scars(&top));
    assert!(a.len() == b.len());
    let mut uneven = 0;
    for (p, q) in a.iter().zip(&b) {
        for j in 0..3 {
            assert!(p[j] == q[(3 - j) % 3]);
            let y = low.local(p[j]).y / low.pitch;
            uneven += ((y - y.round()).abs() > 0.01) as i32;
        }
    }
    assert!(uneven > 0);
    // Recut the actual protruding fibres after changing material frames.
    let held = tp::to_artifact(&top, seed + 100).unwrap();
    notch(&mut held.shape.clone(), row, 1, 6.);
    result.split.height
}

#[derive(Default)]
struct Probe { standing: Mesh, index: ContactIndex, props: Mesh, rock_index: ContactIndex }
impl ContactWorld for Probe {
    fn height_at(&self, _: f32, _: f32) -> f32 { f32::NEG_INFINITY }
    fn rocks(&self) -> (&Mesh, &ContactIndex) { (&self.props, &self.rock_index) }
    fn trees(&self) -> (&Mesh, &ContactIndex) { (&self.standing, &self.index) }
}
impl StrokeWorld for Probe {
    fn tree_span(&self, face: i32) -> Option<(i32, i32, i32)> { (face < self.standing.v.len() as i32).then_some((0, 0, -1)) }
}

/// A real bound stone edge must intersect the same surfaces that are drawn.
fn actual_stroke() {
    let mut w = Probe::default();
    let mut rng = RNG::new(42);
    tp::record(&mut w.standing, 224);
    pine(&mut w.standing, &mut rng, V3::ZERO, 5.9, 0x217654, 2);
    let mut get = |i: Item| { let id = rng.seed; rng.seed += 1; forage::forage::grow(i, id as u64, 0, false, true) };
    let (stone, mut hammer) = (get(Item::Stone), get(Item::Stone));
    let flint = work::knap(&stone, &mut hammer);
    let cord = fabricate(Item::Cord, &[get(Item::Fibre), get(Item::Fibre)]);
    let axe = fabricate(Item::Axe, &[get(Item::Stick), flint[0].clone(), flint[1].clone(), cord[0].clone()]).remove(0);
    let mut edge = StoneEdge::default();
    edge.mount(&axe);
    let mut e = Eye::at(v3(0., 1.58, 0.83));
    e.look_at(Y * 1.09);
    let mut atoms = 0;
    for _ in 0..3 {
        w.index.build(&w.standing, 0, false);
        for j in 18..=41 {
            let pose = |j: i32| stroke_pose(e, &edge, j as f32 / 64., 0., 0.);
            let hit = sweep_edge(&w, &edge, &pose(j - 1), &pose(j), 1. / 120., true);
            if !hit.valid() { continue; }
            let m = &mut w.standing;
            let before = tp::frame(m).grams;
            let result = wood::fracture(m, &hit, -Y * 9.81, true);
            assert!(result.limb == 0 && before == tp::frame(m).grams + result.grams);
            check_chips(m, &m.grids[0], &result.removed, &result.fragments, &result.addresses);
            atoms += result.removed.len();
            assert!(!result.separated);
            break;
        }
    }
    assert!(atoms > 0);
    println!("Kerf checks passed with {atoms} atoms released by a crafted stone edge.");
}

/// Compare the page and support fast paths against individual material
/// addresses. Odd depths exercise the stagger across successive layers.
fn split_layers() {
    let mut random = RNG::new(92841);
    for trial in 0..16 {
        let mut g = WoodGrid { nx: 27, nz: 29, ny: 15, ..Default::default() };
        let (r0, r1) = if trial & 1 != 0 { (0.051, 0.031) } else { (0.031, 0.051) };
        g.initialize(g.ny as f32 * g.pitch, r0, r1, 9);
        g.mask(1, 14);
        let layer = g.layer();
        let mut removed = vec![];
        for j in 2..=12 {
            for c in 0..layer {
                let id = j * layer + c;
                if !g.solid(id) || (trial & 2 != 0 && (c % g.nx - g.nx / 2).abs() > 6) { continue; }
                if c == layer / 2 || random.chance(0.24) { g.erase(id, true); removed.push(id); }
                else { for axis in 0..4 { if random.chance(0.37) { g.sever(id, axis); } } }
            }
        }
        let cut = WoodSplit { row: 8, first: 5, last: 11, height: (0..layer).map(|_| 5 + random.pick(7)).collect() };
        for top in [true, false] {
            let (mut a, mut b) = (g.clone(), g.clone());
            cut.retain(&mut a, top);
            b.mask(if top { cut.first } else { 0 }, if top { g.ny } else { cut.last });
            for c in 0..layer {
                let h = cut.height[c as usize];
                for j in if top { cut.first..h } else { h..cut.last } { b.erase(j * layer + c, false); }
            }
            assert!(a.state == b.state && a.bonds == b.bonds && a.shaft() == b.shaft());
        }
        let mut seen = vec![false; g.state.size()];
        let mut pending: Vec<i32> = vec![];
        let mut visit = |id: i32, pending: &mut Vec<i32>| if g.solid(id) && !std::mem::replace(&mut seen[id as usize], true) { pending.push(id); };
        for j in [1, 13] { for c in 0..layer { visit(j * layer + c, &mut pending); } }
        while let Some(id) = pending.pop() {
            for d in 0..4 {
                let prior = g.adjacent(id, d, -1);
                if g.linked(id, d) { visit(g.adjacent(id, d, 1), &mut pending); }
                if g.linked(prior, d) { visit(prior, &mut pending); }
            }
        }
        let mut expected = removed.clone();
        expected.extend((0..seen.len() as i32).filter(|&i| g.solid(i) && !seen[i as usize]));
        kerf::release_unsupported(&mut g, &mut removed);
        assert!(removed == expected);
    }
}

fn main() {
    split_layers();
    let heights = tear(1123);
    assert!(heights == tear(1123) && heights != tear(1124));
    taper();
    splinter();
    grain();
    actual_stroke();
}
