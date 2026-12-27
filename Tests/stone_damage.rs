use hewn::stone_damage::*;
use std::collections::BTreeSet;

fn same(a: &Mesh, b: &Mesh) -> bool { vertex_bytes(&a.v) == vertex_bytes(&b.v) }

struct Outcrop {
    props: Mesh,
    debris: WoodDebris,
    supports: Vec<V2>,
    damage: StoneDamage,
    contact: StoneContact,
    index: ContactIndex,
    a: V3, b: V3,
    /// Blows that the indexes followed face by face.
    followed: i32,
}
impl TimberWorld for Outcrop {
    fn ground(&self, _: f32, _: f32) -> f32 { -0.56 }
    fn anchor_shift(&self, anchor: u32) -> f32 { support_shift(Some(&[1]), &self.supports, &[], anchor) }
}
impl StoneWorld for Outcrop {
    fn scene(&self) -> i32 { 17 }
    fn stone_parts(&mut self) -> (&mut StoneDamage, &mut Mesh, &mut WoodDebris) { (&mut self.damage, &mut self.props, &mut self.debris) }
}
impl Outcrop {
    fn new() -> Outcrop {
        let mut w = Outcrop { props: Mesh::default(), debris: WoodDebris::default(), supports: vec![V2::ZERO, v2(0.273, 0.)], damage: StoneDamage::default(),
            contact: StoneContact::default(), index: ContactIndex::new(), a: v3(-1.142, 0.523, 1.749), b: v3(1.177, 0.309, 1.627), followed: 0 };
        let mut rng = RNG { seed: 1947 };
        w.props.stone(&mut rng, w.a, v3(0.42, 0.476, 0.446), 0x978485);
        let second = w.props.v.len();
        w.props.stone(&mut rng, w.b, v3(0.329, 0.386, 0.325), 0x88776c);
        for v in &mut w.props.v[second..] { v.attrs |= 1 << 16; }
        w.index_rocks();
        w
    }
    fn index_rocks(&mut self) {
        self.damage.swapped();
        self.contact.build(&self.props);
        self.index.build(&self.props, 0, true);
        self.index.shifts = vec![stone_offset(self, 1)];
    }
    fn aim_with(&self, target: V3, outward: V3, joules: f32, driver: StoneDriver) -> StoneStrike {
        let mut hit = StoneStrike { motion: -unit(outward), energy: joules, driver, ..Default::default() };
        assert!(self.index.trace_face(&self.props, target - hit.motion * 1.25, target, &mut hit.point, &mut hit.face));
        hit
    }
    fn aim(&self, target: V3, outward: V3, joules: f32) -> StoneStrike { self.aim_with(target, outward, joules, StoneDriver::Pick) }
    fn strike(&mut self, hit: &StoneStrike) -> StoneEffect {
        let result = StoneDamage::strike(self, hit);
        if result.changed() {
            // The indexes follow the replaced faces alone. They have to end
            // up as if they had read the whole mesh.
            // Only a huge blow replaces so many that they are read anew.
            let Some(swaps) = self.damage.swapped() else { self.index_rocks(); return result };
            assert!(!swaps.is_empty());
            self.followed += 1;
            self.index.patch(&self.props, &swaps, true);
            self.contact.patch(&self.props, &swaps);
            let (index, contact) = (self.index.clone(), self.contact.clone());
            self.index_rocks();
            assert!(index.bins == self.index.bins && format!("{:?}", index.bounds) == format!("{:?}", self.index.bounds), "Face bins differ from a full build");
            assert!(contact.matches(&self.contact), "Height grid differs from a full build");
            // Carry on with the patched ones, so that patches pile up.
            (self.index.bins, self.index.bounds, self.contact) = (index.bins, index.bounds, contact);
        }
        result
    }
    fn check(&self) {
        for r in &self.damage.rocks {
            let mut seen = BTreeSet::new();
            let (mut mg, mut volume) = (0i64, 0f64);
            for chip in self.debris.chips.iter().filter(|c| c.origin == r.source) {
                assert!(chip.mineral && !chip.foliage && chip.milligrams > 0);
                assert!(!chip.atoms.is_empty() && !chip.shape.v.is_empty());
                for &id in &chip.atoms { assert!(seen.insert(id)); }
                for v in &chip.shape.v { assert!(v.attrs == STONE); }
                assert!(treeparts::finite(kerf::center(&chip.shape)));
                mg += chip.milligrams as i64;
                volume += kerf::volume(&chip.shape) as f64;
            }
            assert!(mg == r.milligrams && mg + r.remaining() == r.original_milligrams);
            assert!(seen.iter().eq(&r.removed));
            for v in &r.skin.v { assert!(v.attrs >> 16 == r.anchor); }
            let gap = kerf::volume(&r.original) as f64 - kerf::volume(&r.skin) as f64 - volume;
            if gap.abs()>2e-6 { println!("raw {} skin {} detached {volume} expected {} mg {mg}",kerf::volume(&r.original),kerf::volume(&r.skin),mg as f32*1e-6/r.density); }
            let cells = mg as f64 * 1e-6 / r.density as f64;
            let smooth = std::env::var("HEWN_STONE_SURFACE").is_ok_and(|v| v == "smooth");
            if smooth { println!("cells {:.3} cavity {:.3} chips {:.3} cm3", cells * 1e6, (gap + volume) * 1e6, volume * 1e6); }
            let slack = if smooth { 0.12 * cells + 2e-6 } else { 0. };
            assert!(gap.abs() < 2.0e-6 + slack, "volume gap {gap}");
            assert!((volume * r.density as f64 * 1.0e6 - mg as f64).abs() < 1.5 + mg as f64 * 0.00045 + slack * r.density as f64 * 1e6);
        }
    }
}

/// Integrate a whole small non-spherical rock, including all partial atoms.
fn shape() {
    let mut m = Mesh::default();
    m.stone(&mut RNG { seed: 353 }, v3(2., 0.14, -0.93), v3(0.018, 0.024, 0.019), 0xc49f74);
    let mut rock = mineral::source(&m, m.v.len(), 6, 0, None).unwrap();
    assert!(rock.face == 0 && same(&rock.original, &m));
    let mut total = 0;
    let (mut oblique, mut large) = (false, false);
    for id in 0..rock.count() as i32 {
        let base = rock.grid.base(id);
        let atom = mineral::measure(&rock, base).atom;
        total += mineral::nanograms(&rock, &atom);
        if atom.fill == 0. { continue; }
        large |= atom.fill > 1.01;
        for side in (1..mineral::SIDES).step_by(2) {
            let next = rock.grid.neighbor(id, side);
            if next < 0 { continue; }
            assert!(rock.grid.neighbor(next, side - 1) == id);
            if side >= 7 && atom.links[side] > 0.003 {
                let n = rock.grid.normal(base, side);
                oblique |= n.y.abs() > 0.08 && n.y.abs() < 0.92;
            }
            let other = mineral::measure(&rock, rock.grid.base(next)).atom;
            assert!((atom.links[side] - other.links[side - 1]).abs() < 1.0e-5);
        }
    }
    assert!(large && oblique);
    let error = (total + 500000) / 1000000 - rock.original_milligrams;
    assert!(error.abs() <= 1, "mass differs by {error} mg");
    let mut sheet = Mesh::default();
    sheet.tri(V3::ZERO, X, Z, 0xaca3a5, STONE);
    assert!(mineral::source(&sheet, 3, 0, 0, None).is_none());
}

fn loading() {
    let mut w = Outcrop::new();
    let start = w.props.clone();
    let mut hit = w.aim(w.a, Y, 0.06);
    assert!(w.strike(&hit).work == 0.);
    let k = hit.face as usize;
    let [p, q, s] = [0, 1, 2].map(|j| w.props.v[k + j].pos());
    hit.motion = unit(q - p);
    hit.energy = 400.;
    assert!(!w.strike(&hit).changed());
    hit.motion = -face(p, q, s);
    hit.area = 0.05;
    assert!(!w.strike(&hit).changed() && same(&start, &w.props) && w.damage.rocks.is_empty());

    // A repeated strike just above local yield accumulates work in
    // the touched material. It cannot damage another part of the rock.
    let mut base = mineral::source(&w.props, w.props.v.len(), hit.face, w.scene(), None).unwrap();
    hit.area = 0.000035;
    hit.energy = base.hardness * 0.45 * 0.0038 * hit.area + 0.019;
    let first = w.strike(&hit);
    assert!(first.work > 0. && !first.changed() && same(&start, &w.props));
    assert!(w.damage.rocks.len() == 1 && w.damage.rocks[0].wear.len() == 1);
    assert!(w.damage.rocks[0].wear[0].atom == base.grid.at(hit.point));
    let mut blows = 1;
    while w.damage.revision == 0 && blows < 200 { w.strike(&hit); blows += 1; }
    assert!(blows > 1 && w.damage.revision == 1 && !w.debris.chips.is_empty());
    w.check();
}

fn directions() {
    for n in [Y, -Y, X, -X, Z, -Z, unit(v3(-0.42, 0.79, 0.32))] {
        let mut w = Outcrop::new();
        let h = w.aim(w.a, n, 63.);
        let before = w.props.clone();
        let result = w.strike(&h);
        assert!(result.changed() && result.milligrams > 0 && result.fragments > 0 && result.depth > 0.);
        assert!(result.work <= h.energy && dot(result.normal, n) > 0.05);
        // The second, anchored boulder is byte-identical.
        let at = w.damage.rocks[0].original.v.len();
        assert!(vertex_bytes(&before.v[at..]) == vertex_bytes(&w.props.v[at..before.v.len()]));
        assert!(dot(w.aim(w.a, n, 0.).point - h.point, n) < -0.00001);
        w.check();
    }
}

fn material() {
    let [pick, axe, wood] = [StoneDriver::Pick, StoneDriver::Axe, StoneDriver::Timber].map(|driver| {
        let mut w = Outcrop::new();
        let hit = w.aim_with(w.a, Y, 35., driver);
        let result = w.strike(&hit);
        w.check();
        result.milligrams
    });
    assert!(pick > axe && axe > wood);
    // A rifle bullet at 200 m, 7.95 g at 539 m/s, against the dish that was
    // measured in sandstone: 40 mm across and 5 mm deep, so 2 to 3 cm3.
    let mut taken = vec![];
    for (rock, n) in [(0, Y), (0, X), (0, -Z), (1, Y), (1, X), (1, Z)] {
        let mut w = Outcrop::new();
        let at = if rock == 0 { w.a } else { w.b + Y * stone_offset(&w, 1) };
        let mut hit = StoneStrike { area: 4.9e-5, ..w.aim_with(at, n, 0.5 * 0.00795 * 539. * 539., StoneDriver::Shot) };
        let [p, q, s] = [0, 1, 2].map(|j| w.props.v[hit.face as usize + j].pos());
        hit.motion = -face(p, q, s);
        let result = w.strike(&hit);
        w.check();
        let r = &w.damage.rocks[0];
        assert!(r.source == result.source && !r.propagating(), "One bullet splits no boulder");
        let shape: Vec<V3> = r.removed.iter().map(|&id| r.grid.center(id) + Y * stone_offset(&w, r.anchor) - hit.point).collect();
        let wide = shape.iter().map(|&d| length(d - hit.motion * dot(d, hit.motion))).fold(0., max);
        taken.push((result.milligrams as f32 * 1e-3 / r.density * 1e3, 2000. * wide + 4., 1000. * result.depth, r.hardness * 1e-6));
    }
    for (volume, wide, deep, hard) in &taken {
        println!("  a bullet took {volume:.1} cm3, {wide:.0} mm across and {deep:.0} mm deep, from stone of {hard:.0} MPa");
        assert!((0.8..6.).contains(volume) && (20. ..70.).contains(wide) && (3. ..16.).contains(deep));
    }
}
/// Scenery that comes later belongs to no rock, whatever the rocks gained.
fn additions() {
    let mut w = Outcrop::new();
    let hit = |w: &Outcrop, n: V3| w.aim_with(w.a, n, 2000., StoneDriver::Shot);
    for n in [Y, X] { let h = hit(&w, n); assert!(w.strike(&h).changed()); }
    let mut wall = Mesh::default();
    wall.stone(&mut RNG { seed: 5 }, v3(3., 0.4, 1.), V3::splat(0.3), 0x909090);
    w.props.v.extend_from_slice(&wall.v);
    w.damage.make_room(&mut w.props);
    w.index_rocks();
    let there = |w: &Outcrop| w.props.v.windows(wall.v.len()).any(|v| vertex_bytes(v) == vertex_bytes(&wall.v));
    assert!(there(&w));
    for n in [-X, unit(X + Y), unit(Y - X)] { let h = hit(&w, n); assert!(w.strike(&h).changed() && there(&w), "A blow took faces that are not its own"); }
    let h = w.aim_with(v3(3., 0.4, 1.), Y, 2000., StoneDriver::Shot);
    assert!(w.strike(&h).changed() && w.damage.rocks.len() == 2, "New stone can be struck like any other");
    w.check();
}
/// Marks all around a boulder don't loosen what lies between them.
fn surrounded() {
    let mut w = Outcrop::new();
    let mut struck = 0;
    for i in 0..40 {
        // Evenly over the sphere, but for what the ground hides.
        let y = 1. - 1.5 * (i as f32 + 0.5) / 40.;
        let n = radial(i as f32 * 2.399963) * (1. - y * y).sqrt() + Y * y;
        let hit = w.aim_with(w.a, n, 2000., StoneDriver::Shot);
        struck += w.strike(&hit).changed() as i32;
    }
    w.check();
    let r = &w.damage.rocks[0];
    println!("  {struck} rounds from all sides took {:.2} of {:.0} kg", r.milligrams as f32 * 1e-6, r.original_milligrams as f32 * 1e-6);
    assert!(w.damage.rocks.len() == 1 && struck > 30 && r.milligrams < 40 * 30000 && r.remaining() * 50 > 49 * r.original_milligrams);
}

fn replay() {
    let mut w = Outcrop::new();
    let site = w.a + X * 0.023;
    let top = w.contact.height(&w, site.xz(), -1.);
    let mut first = w.aim_with(site, Y, 195., StoneDriver::Timber);
    first.face = -1;
    assert!(w.strike(&first).changed() && w.contact.height(&w, site.xz(), -1.) < top);
    for i in 0..5 {
        let b = w.b + Y * stone_offset(&w, 1);
        let mut h = w.aim(b, if i % 2 == 1 { X } else { Y }, 48.);
        assert!(w.props.v[h.face as usize].attrs >> 16 == 1);
        // Reorient the pick to the newly exposed facet. A fixed
        // trajectory can glance off the side of the growing recess.
        let [p, q, s] = [0, 1, 2].map(|j| w.props.v[h.face as usize + j].pos());
        h.motion = -face(p, q, s);
        assert!(w.strike(&h).changed());
        assert!(w.debris.chips.last().unwrap().pose.origin.y == stone_offset(&w, 1));
        w.supports[1].x -= 0.012;
        w.index_rocks();
        let h = w.aim(site, Y, 39.);
        assert!(w.strike(&h).changed());
    }
    w.check();
    let mut other = Outcrop::new();
    other.supports = w.supports.clone();
    other.damage.rocks = w.damage.rocks.iter().map(|r| {
        let mut saved = StoneRock::default();
        (saved.face, saved.milligrams, saved.removed, saved.wear) = (r.face, r.milligrams, r.removed.clone(), r.wear.clone());
        saved
    }).collect();
    assert!(StoneDamage::restore(&mut other));
    other.index_rocks();
    assert!(same(&other.props, &w.props));
    let hit = w.aim(site, Y, 46.);
    let (a, b) = (w.strike(&hit), other.strike(&hit));
    assert!(a.changed() && a.milligrams == b.milligrams && a.fragments == b.fragments);
    assert!(same(&other.props, &w.props));
    let (left, right) = (w.debris.chips.last().unwrap(), other.debris.chips.last().unwrap());
    assert!(left.origin == right.origin && left.atoms == right.atoms && same(&left.shape, &right.shape));
    w.check();
    let count: usize = w.damage.rocks.iter().map(|r| r.removed.len()).sum();
    println!("Stone passed {count} retained atom addresses in {} mineral fragments, including an anchored and a fixed boulder.", w.debris.chips.len());
}

/// A large sea-cliff rock spans more sites than fit in a signed chip ID.
/// Crossing a tile boundary must still reach the same physical neighbour.
fn wide_grid() {
    use mineral::Grid;
    let mut m = Mesh::default();
    m.block(V3::ZERO, v3(3.3, 4.2, 3.2), 0x736960, STONE);
    let mut rock = mineral::source(&m, m.v.len(), 0, 0, None).unwrap();
    let blank = rock.grid.clone();
    assert!(rock.grid.paged() && rock.count() > i32::MAX as i64);
    let g = &mut rock.grid;
    let mut known = BTreeSet::new();
    for x in [0, 15, 16, g.nx - 1] { for y in [0, 15, 16, g.ny - 1] { for z in [0, 15, 16, g.nz - 1] {
        let p = v3(x as f32, y as f32, z as f32);
        let id = g.cell(p);
        assert!(g.valid(id) && known.insert(id));
        assert!(g.base(id) == p && g.at(g.center(id)) == id);
        if x == 15 { assert!(g.neighbor(id, 1) == g.cell(p + X)); }
        if z == 16 { assert!(g.neighbor(id, 4) == g.cell(p - Z)); }
    } } }
    let mut copy = blank.clone();
    assert!(copy.restore(g.pages.clone()));
    for &id in &known { assert!(copy.at(g.center(id)) == id); }
    assert!(!blank.valid(0) && !copy.valid(-1) && !copy.valid(i32::MAX));
    for pages in [vec![g.pages[0]; 2], vec![Grid::tile(g.nx + 16, 0, 0)], vec![1 << 63]] { assert!(!blank.clone().restore(pages)); }
}

fn scored_section() {
    let mut w = Outcrop::new();
    w.props = Mesh::default();
    w.props.block(V3::ZERO, v3(0.18, 0.13, 0.18), 0x908678, STONE);
    w.index_rocks();
    let hammer = |w: &Outcrop, e| StoneStrike { area: 0.00072, ..w.aim_with(V3::ZERO, Y, e, StoneDriver::Axe) };
    assert!(!w.strike(&hammer(&w, 45.)).changed());
    for i in 0..40 {
        let a = TAU * i as f32 / 40.;
        let target = radial(a) * 0.053;
        let h = w.aim(target, Y, 32.);
        w.strike(&h);
    }
    w.check();
    let before = w.damage.rocks[0].removed.len();
    let glancing = StoneStrike { motion: unit(X - Y * 0.02), ..hammer(&w, 45.) };
    assert_eq!(w.strike(&glancing).work, 0.);
    let tap = w.strike(&hammer(&w, 1.));
    assert!(tap.work > 0. && !tap.changed() && !w.damage.rocks[0].fracture.bonds.is_empty() && StoneDamage::advance(&mut w).is_none());
    let result = w.strike(&hammer(&w, 45.));
    println!("scored {before} removed, tap {} J, finishing blow {} J", tap.work, result.work);
    let mut split = None;
    for _ in 0..500 {
        split = StoneDamage::advance(&mut w);
        if split.is_some() {
            break;
        }
    }
    let split = split.expect("a scored rock must split under a broad blow");
    println!("coherent release of {} cells in {} fragments, {} mg", split.atoms, split.fragments, split.milligrams);
    assert!(split.fragments == 1 && split.atoms > 1000);
    assert_eq!(w.damage.rocks[0].removed.len(), before + split.atoms as usize);
    w.check();
}
fn irregular_section() {
    let mut w = Outcrop::new();
    w.props = Mesh::default();
    w.props.block(V3::ZERO, v3(0.21, 0.14, 0.21), 0x907f72, STONE);
    w.index_rocks();
    let hammer = |w: &Outcrop| StoneStrike { area: 0.001, ..w.aim_with(X * 0.012, Y, 35., StoneDriver::Axe) };
    for i in 0..72 {
        if i == 15 {
            w.strike(&hammer(&w));
            assert!(!w.damage.rocks[0].propagating(), "One short groove must leave the section supported");
        }
        let angle = i as f32 * TAU / 72.;
        let p = radial(angle) * v3(0.125, 0., 0.094) * (1. + 0.09 * (angle * 3.).cos());
        w.strike(&w.aim(p, Y, 32.));
    }
    let mut hits = 0;
    while !w.damage.rocks[0].propagating() && hits < 8 {
        let res = w.strike(&hammer(&w));
        assert!(res.work <= 35.);
        hits += 1;
    }
    assert!(w.damage.rocks[0].propagating());
    let mut ticks = 0;
    let effect = loop {
        ticks += 1;
        if let Some(change) = StoneDamage::advance(&mut w) {
            break change;
        }
        assert!(w.damage.rocks[0].propagating() && ticks < 500, "stopped at tick {ticks} after {hits} blows");
    };
    assert!(effect.atoms > 3500 && ticks > 10 && hits > 1);
    println!("Irregular section released {} mg after {hits} swings and {ticks} ticks", effect.milligrams);
    w.check();
}
/// Whatever is severed, the largest piece stays the rock. Small stones are
/// cut to pieces at random, and the search has to agree with a walk over all
/// the cells that are left.
fn largest_stays(size: V3) {
    let mut m = Mesh::default();
    m.stone(&mut RNG { seed: 353 }, V3::ZERO, size, 0x978485);
    let mut blank = mineral::source(&m, m.v.len(), 6, 0, None).unwrap();
    let count = blank.count() as i32;
    let mut links = vec![vec![]; count as usize];
    for id in 0..count {
        let atom = mineral::measure(&blank, blank.grid.base(id)).atom;
        for side in 0..mineral::SIDES {
            let next = blank.grid.neighbor(id, side);
            if atom.links[side] > 1e-7 && next >= 0 { links[id as usize].push(next); }
        }
    }
    let real: Vec<i32> = (0..count).filter(|&id| !links[id as usize].is_empty()).collect();
    let (mut splits, mut close, mut random) = (0, 0, RNG { seed: 77 });
    for _ in 0..3000 {
        // A crooked cut, and holes here and there.
        let d = unit(v3(random.range(-1., 1.), random.range(-1., 1.), random.range(-1., 1.)));
        let (at, wide, holes) = (random.range(-0.6, 0.6) * size.x, random.range(0.3, 1.3) * blank.grid.pitch, random.range(0., 0.4));
        let gone: BTreeSet<i32> = real.iter().copied().filter(|&id| (dot(blank.grid.center(id), d) - at).abs() < wide || random.f() < holes).collect();
        if gone.is_empty() || gone.len() == real.len() { continue; }
        let mut seen = gone.clone();
        let mut parts: Vec<Vec<i32>> = vec![];
        // Only pieces beside a hole can have been severed by it.
        for &start in gone.iter().flat_map(|&id| &links[id as usize]) {
            if !seen.insert(start) { continue; }
            let (mut part, mut at) = (vec![start], 0);
            while at < part.len() {
                for &next in &links[part[at] as usize] { if seen.insert(next) { part.push(next); } }
                at += 1;
            }
            parts.push(part);
        }
        let mut r = blank.clone();
        r.removed = gone.iter().copied().collect();
        let mut cut = mineral::Fracture::new(&mut r, mineral::Fracture::aim(V3::ZERO, d, -d, StoneDriver::Pick));
        cut.release_around(&gone.iter().copied().collect::<Vec<_>>());
        let loose: BTreeSet<i32> = cut.freed.iter().copied().collect();
        let mut sizes: Vec<usize> = parts.iter().map(|p| p.len()).collect();
        let kept: Vec<usize> = parts.iter().filter(|p| !p.iter().any(|id| loose.contains(id))).map(|p| p.len()).collect();
        sizes.sort_unstable();
        assert!(parts.is_empty() || kept == [*sizes.last().unwrap()], "{kept:?} of {sizes:?} stayed");
        assert_eq!(loose.len() + kept.iter().sum::<usize>(), sizes.iter().sum::<usize>(), "a piece was torn");
        splits += (parts.len() > 1) as i32;
        close += (sizes.len() > 1 && sizes[sizes.len() - 1] < 2 * sizes[sizes.len() - 2]) as i32;
    }
    println!("{splits} severed stones of {} cells kept their largest piece, {close} after a close call", real.len());
    assert!(splits > 1000 && close > 200);
}
/// A long crack can take the last hold of something beside it.
fn orphans() {
    let mut w = Outcrop::new();
    let hit = w.aim(w.a, Y, 14.);
    w.strike(&hit);
    let before = w.damage.rocks[0].milligrams;
    // Take away the shell around a lump under the surface, as a crack would.
    let r = &mut w.damage.rocks[0];
    let middle = r.grid.at(w.a + Y * 0.2);
    let mut ball: Vec<i32> = vec![];
    for x in -7..=7 { for y in -7..=7 { for z in -7..=7 {
        let id = r.grid.at(w.a + Y * 0.2 + v3(x as f32, y as f32, z as f32) * r.grid.pitch * 0.5);
        if id >= 0 && !ball.contains(&id) { ball.push(id); }
    } } }
    let center = r.grid.center(middle);
    let far = |r: &StoneRock, id: i32| length(r.grid.center(id) - center) / r.grid.pitch;
    let shell: Vec<i32> = ball.iter().copied().filter(|&id| far(r, id) > 1.4).collect();
    let lump: BTreeSet<i32> = ball.iter().copied().filter(|&id| far(r, id) <= 1.4).collect();
    let lost: i64 = shell.iter().map(|&id| mineral::nanograms(r, &mineral::measure(r, r.grid.base(id)).atom)).sum();
    r.removed.extend_from_slice(&shell);
    r.removed.sort_unstable();
    r.released_nanograms += lost;
    let mut rock = r.clone();
    let (out, chips) = StoneDamage::orphans(&mut rock, &w, &shell, Y, 0.).expect("the lump has to come loose");
    assert_eq!(chips.iter().flat_map(|c| c.atoms.iter().copied()).collect::<BTreeSet<_>>(), lump);
    assert!(out.atoms as usize == lump.len() && rock.milligrams > before && lump.iter().all(|id| rock.removed.binary_search(id).is_ok()));
    assert!(StoneDamage::orphans(&mut rock, &w, &shell, Y, 0.).is_none(), "nothing else was held by it");
}
/// Several blows may land before anyone follows them.
fn many_at_once() {
    let mut w = Outcrop::new();
    let mut random = RNG { seed: 9 };
    for round in 0..6 {
        // The faces renumber under the later ones. They have to search.
        let blows: Vec<StoneStrike> = (0..if round == 5 { 60 } else { 1 + round }).map(|_| {
            let d = unit(v3(random.range(-1., 1.), random.range(0.1, 1.), random.range(-1., 1.)));
            StoneStrike { face: -1, ..w.aim(w.a, d, 60.) }
        }).collect();
        for hit in &blows { StoneDamage::strike(&mut w, hit); }
        match w.damage.swapped() {
            Some(swaps) => {
                w.index.patch(&w.props, &swaps, true);
                w.contact.patch(&w.props, &swaps);
                let mut anew = StoneContact::default();
                anew.build(&w.props);
                assert!(anew.matches(&w.contact), "Height grid differs after {} blows at once", round + 1);
            }
            None => w.index_rocks(),
        }
    }
    // A mesh that grows and shrinks again in between.
    let long = w.props.clone();
    w.props.v.truncate(long.v.len() - 300);
    let swaps: Vec<_> = (0..100).map(|k| { let i = long.v.len() - 300 + 3 * k; hewn::contact::Swap { face: (i + 900) as i32, old: [long.v[0]; 3] } }).collect();
    let mut grid = StoneContact::default();
    grid.build(&w.props);
    grid.patch(&w.props, &swaps);
    let mut anew = StoneContact::default();
    anew.build(&w.props);
    assert!(anew.matches(&grid), "Faces that are gone again left something behind");
}
fn main() {
    largest_stays(v3(0.018, 0.007, 0.014));
    largest_stays(v3(0.008, 0.005, 0.007));
    orphans();
    many_at_once();
    surrounded();
    additions();
    irregular_section();
    scored_section();
    wide_grid();
    shape();
    loading();
    directions();
    material();
    replay();
}
