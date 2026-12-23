use hewn::archive::*;
use hewn::wood_grid::WoodGrid;

/// An uncompressed copy with an explicit bond graph and a full-band flood.
/// Damage to the compressed grid and its archive are checked against it.
#[derive(Clone)]
struct Dense { links: Vec<[[i32; 2]; 4]>, stride: i32, state: Vec<u8>, bonds: Vec<u8> }
impl Dense {
    fn new(g: &WoodGrid) -> Dense {
        let links = (0..g.state.size() as i32).map(|id| [0, 1, 2, 3].map(|axis| [-1, 1].map(|sign| g.adjacent(id, axis, sign)))).collect();
        Dense { links, stride: g.layer(), state: g.state.iter().collect(), bonds: g.bonds.iter().collect() }
    }
    fn bonded(&self, id: i32, axis: usize) -> bool { id >= 0 && self.bonds[id as usize] & 1 << axis != 0 }
    fn erase(&mut self, id: i32) {
        assert!(self.state[id as usize] == 1);
        self.state[id as usize] = 2;
        self.bonds[id as usize] = 0;
        for (axis, [before, _]) in self.links[id as usize].into_iter().enumerate() {
            if before >= 0 { self.bonds[before as usize] &= !(1 << axis); }
        }
    }
    fn release(&mut self, removed: &mut Vec<i32>) {
        let rows = self.state.len() as i32 / self.stride;
        let (mut first, mut last) = (removed.iter().min().unwrap() / self.stride, removed.iter().max().unwrap() / self.stride);
        let damaged = |row: i32| self.state[(row * self.stride) as usize..][..self.stride as usize].contains(&2);
        while first > 0 { first -= 1; if !damaged(first) { break; } }
        while last + 1 < rows { last += 1; if !damaged(last) { break; } }
        let (begin, end) = (first * self.stride, (last + 1) * self.stride);
        let mut seen = vec![false; (end - begin) as usize];
        let mut queue: Vec<i32> = (0..self.stride).flat_map(|k| [begin + k, end - k - 1]).collect();
        while let Some(i) = queue.pop() {
            if !(begin..end).contains(&i) || self.state[i as usize] != 1 || std::mem::replace(&mut seen[(i - begin) as usize], true) { continue; }
            for (axis, [before, after]) in self.links[i as usize].into_iter().enumerate() {
                if self.bonded(i, axis) { queue.push(after); }
                if self.bonded(before, axis) { queue.push(before); }
            }
        }
        if !seen.contains(&true) { return; }
        for i in begin..end {
            if self.state[i as usize] == 1 && !seen[(i - begin) as usize] { self.erase(i); removed.push(i); }
        }
    }
    fn check(&self, g: &WoodGrid) {
        assert!(g.state.iter().eq(self.state.iter().copied()) && g.bonds.iter().eq(self.bonds.iter().copied()));
        let mut row = vec![0; self.stride as usize];
        for (j, bonds) in self.bonds.chunks(row.len()).enumerate() {
            g.bonds.layer(j as i32, &mut row);
            assert!(row == bonds);
        }
    }
}
fn replay(m: &mut Mesh) {
    let write = |m: &mut Mesh| { let mut ar = Archive::writer(); ar.geometry(m).unwrap(); ar.out };
    let saved = write(m);
    let mut recovered = Mesh::default();
    let mut read = Archive::reader(&saved);
    read.geometry(&mut recovered).unwrap();
    assert!(read.cursor == saved.len());
    let (a, b) = (&m.grids[0], &recovered.grids[0]);
    assert!(a.state.iter().eq(b.state.iter()) && a.bonds.iter().eq(b.bonds.iter()) && a.uid == b.uid);
    assert!(write(&mut recovered) == saved);
}
fn trial(low: f32, high: f32, sides: i32, seed: u32) -> usize {
    let mut m = Mesh::default();
    treeparts::record(&mut m, seed as u64);
    let base = v3(6.76, 1.51, 11.8);
    treeparts::rod(&mut m, -1, TreeRole::Trunk, base, base + v3(0.19, 0.47, -0.11), low, high, sides, 0x75422a, treeparts::Species::Pine);
    let mut g = wood::activate(&mut m, 0).clone();
    let mut dense = Dense::new(&g);
    dense.check(&g);
    let (pristine, reference) = (g.clone(), dense.clone());
    let mut r = RNG::new(seed);
    let mut rng = |n: i32| ((r.f() * n as f32) as i32).min(n - 1);
    for pass in 0..5 {
        let mut removed = Vec::new();
        let j = g.ny * (2 + pass) / 8;
        let mut knock = |g: &mut WoodGrid, dense: &mut Dense, id: i32| {
            if id >= 0 && g.erase(id, true) { removed.push(id); dense.erase(id); }
        };
        let core = g.cell(g.nx / 2, j, g.nz / 2);
        if pass == 0 { for axis in 0..4 { for sign in [-1, 1] { let id = g.adjacent(core, axis, sign); knock(&mut g, &mut dense, id); } } }
        for n in 0..120 {
            let (k, mut i) = (rng(g.nz), rng((g.nx / 2).max(1)));
            if pass & 1 != 0 { i = g.nx - i - 1; }
            let id = g.cell(i, j + rng(9) - 4, k);
            if id < 0 { continue; }
            if n & 1 != 0 { knock(&mut g, &mut dense, id); continue; }
            let axis = rng(4);
            assert!(g.sever(id, axis) == (dense.bonds[id as usize] & 1 << axis != 0));
            dense.bonds[id as usize] &= !(1 << axis);
        }
        if removed.is_empty() { continue; }
        let mut exact = removed.clone();
        dense.release(&mut exact);
        kerf::release_unsupported(&mut g, &mut removed);
        exact.sort_unstable();
        removed.sort_unstable();
        assert!(exact == removed);
        dense.check(&g);
        if pass == 0 { assert!(g.removed(core)); }
    }
    reference.check(&pristine);
    let mid = g.ny / 2;
    let (mut below, mut above) = (g.clone(), g.clone());
    below.mask(0, mid);
    above.mask(mid, g.ny);
    let count = g.state.size();
    for id in 0..count as i32 {
        let (own, other) = if g.iy(id) < mid { (&below, &above) } else { (&above, &below) };
        assert!(own.state.get(id) == g.state.get(id) && other.state.get(id) == 0);
        if g.iy(id) == mid - 1 { assert!(!below.linked(id, 1)); }
    }
    for grid in [g, below, above] { m.grids[0] = grid; replay(&mut m); }
    count
}
fn main() {
    let mut count = 0;
    for round in 0..4 {
        for sides in [5, 7, 10] {
            for (low, high, seed) in [(0.052, 0.017, 1307), (0.024, 0.051, 1309), (0.047, 0.047, 2001)] {
                count += trial(low, high, sides, (seed + sides + 100 * round) as u32);
            }
        }
    }
    println!("Checked {count} sites in 36 tapered, flared and straight rods, including split masks and archive replay.");
}
