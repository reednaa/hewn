use hewn::actions::Actions;
use hewn::hauling::*;
use hewn::plants::*;
use hewn::voronoi::{outside, Footprint};
use hewn::world::{BedStyle, World};
use std::collections::{BTreeMap, BTreeSet, HashSet};

const DT: f32 = 1. / 120.;
/// Use the same edge material and stroke samples as the first playable axe.
/// The isolated grove below avoids scenery influencing these contact tests.
fn first_axe() -> ArtifactRef {
    let mut w = World::new();
    w.style = BedStyle::Joined;
    w.build(None).unwrap();
    let mut eye = w.camera(0.);
    let s = &mut w.survival;
    for id in 0..3 {
        eye.look_at(s.focus(id));
        assert!(s.harvest(id, eye, Item::Count));
    }
    for key in [Item::Stone, Item::Cord, Item::Axe] { assert!(s.inv.craft(key, false)); }
    s.inv.find(Item::Axe).unwrap()
}

struct Grove { forest: Forest, inv: Inventory, rock_index: ContactIndex, props: Mesh, bed_revision: i32, level: f32 }
impl Grove {
    fn new(seed: u32, height: f32) -> Grove {
        let mut tree = Tree { height, radius: height * 0.031, ..Default::default() };
        treeparts::record(&mut tree.shape, specimen_id(311, seed));
        pine(&mut tree.shape, &mut RNG::new(seed), tree.base, height, 0x5d7845, 2);
        let mut forest = Forest::default();
        forest.trees.push(tree);
        forest.rebuild(false);
        Grove { forest, inv: Inventory::default(), rock_index: ContactIndex::default(), props: Mesh::default(), bed_revision: 0, level: 0. }
    }
    fn pine() -> Grove { Grove::new(478, 5.8) }
    fn view(&self, angle: f32, distance: f32, height: f32, sideways: f32) -> Eye {
        let trunk = &self.forest.trees[0].shape.limbs[0];
        let q = blend(trunk.a, trunk.b, (height - trunk.a.y) / (trunk.b.y - trunk.a.y));
        let mut e = Eye::at(up(q.xz() + radial(angle).xz() * distance, 1.58));
        e.look_at(q);
        e.look_at(q + e.right() * sideways);
        e
    }
}
impl ContactWorld for Grove {
    fn height_at(&self, _: f32, _: f32) -> f32 { self.level }
    fn rocks(&self) -> (&Mesh, &ContactIndex) { (&self.props, &self.rock_index) }
    fn trees(&self) -> (&Mesh, &ContactIndex) { (&self.forest.standing, &self.forest.index) }
}
impl StrokeWorld for Grove {
    fn tree_span(&self, face: i32) -> Option<(i32, i32, i32)> { self.forest.span_of(face).map(|s| (s.first, s.tree, s.body)) }
}
struct Level(f32);
impl TimberWorld for Level { fn ground(&self, _: f32, _: f32) -> f32 { self.0 } }
impl TimberWorld for Grove { fn ground(&self, _: f32, _: f32) -> f32 { self.level } }
impl DebrisWorld for Grove {
    type Still<'a> = Level;
    fn still(&self) -> Level { Level(self.level) }
    fn bed_revision(&self) -> Option<i32> { Some(self.bed_revision) }
}
impl ForestWorld for Grove {
    fn forest(&self) -> &Forest { &self.forest }
    fn forest_mut(&mut self) -> &mut Forest { &mut self.forest }
}
impl HaulWorld for Grove {
    fn inventory(&self) -> &Inventory { &self.inv }
    fn inventory_mut(&mut self) -> &mut Inventory { &mut self.inv }
}

struct Swing(StoneEdge);
impl Swing {
    fn new(tool: &Artifact) -> Swing {
        let mut edge = StoneEdge::default();
        edge.mount(tool);
        assert!(edge.tool == tool.id && !edge.samples.is_empty());
        Swing(edge)
    }
    /// The first contact of a full stroke and the phase at which it began.
    fn strike(&self, w: &Grove, e: Eye) -> (WoodImpact, f32) {
        let mut elapsed = 0.0001;
        while elapsed < Actions::PERIOD {
            let (start, end) = (elapsed / Actions::PERIOD, (elapsed + DT) / Actions::PERIOD);
            elapsed += DT;
            if end < 0.28 || start > 0.55 { continue; }
            let (prior, next) = (stroke_pose(e, &self.0, start, 0., 0.), stroke_pose(e, &self.0, end, 0., 0.));
            let hit = sweep_edge(w, &self.0, &prior, &next, (end - start) * Actions::PERIOD, true);
            if hit.valid() { return (hit, start); }
        }
        Default::default()
    }
}

fn milligrams(f: &Forest) -> i64 {
    let grams = f.trees.iter().map(|t| Downwood::weigh(&t.shape) as i64).sum::<i64>() + f.wood.iter().map(|b| b.grams as i64).sum::<i64>();
    grams * 1000 + f.debris.chips.iter().map(|c| c.milligrams as i64).sum::<i64>()
}

struct Scar { contact: V3, center: V3, energy: f32, cells: usize, addresses: BTreeSet<i32> }
fn bite(swing: &Swing, angle: f32, away: f32, y: f32, sideways: f32) -> Scar {
    let mut w = Grove::pine();
    let initial = treeparts::volume(&w.forest.trees[0].shape.limbs[0]);
    let mass = milligrams(&w.forest);
    let (hit, _) = swing.strike(&w, w.view(angle, away, y, sideways));
    assert!(hit.valid() && hit.tree == 0 && hit.contacts.len() == swing.0.samples.len());
    let f = &mut w.forest;
    assert!(f.impact(&hit) && !f.last.released && f.last.removed > 0);
    let shape = &f.trees[0].shape;
    assert!(treeparts::valid(shape) && shape.limbs[0].net_volume > 0. && shape.grids.len() == 1);
    let grid = &shape.grids[0];
    let mut scar = Scar { contact: hit.point, center: V3::ZERO, energy: hit.energy, cells: f.last.removed as usize, addresses: BTreeSet::new() };
    let (mut mg, mut volume) = (0, 0f64);
    for chip in &f.debris.chips {
        assert!(chip.origin == shape.tree_id && chip.uid == grid.uid && !chip.atoms.is_empty());
        assert!(chip.milligrams > 0 && !chip.settled && !chip.shape.v.is_empty());
        assert!(length(chip.velocity) > 0. && length(chip.omega) > 0.);
        let p = chip.pose.point(kerf::center(&chip.shape));
        assert!(distance(hit.point, p) < 0.32);
        let own: HashSet<i32> = chip.atoms.iter().copied().collect();
        for &cell in &chip.atoms {
            assert!(grid.removed(cell) && scar.addresses.insert(cell));
            // Preserve the 50 mm physical bound as the lattice is refined.
            // Every exposed source cell must also contain an actual vertex
            // of this fragment. Internal sites are surrounded on all sides.
            assert!(distance(p, grid.center(cell)) < 0.05);
            let interior = (0..4).all(|axis| [-1, 1].iter().all(|&sign| own.contains(&grid.adjacent(cell, axis, sign))));
            let site = kerf::detail::unit_cell(grid, cell);
            let foot = Footprint::new(grid.iz(cell));
            assert!(interior || chip.shape.v.iter().any(|v| {
                let q = grid.local(v.pos()) / grid.pitch;
                if outside(site, v3(q.x, site.y + 0.5, q.z)) * grid.pitch > 0.000006 { return false; }
                let bottom = site.y + grid.end_offset(site, &foot, Some(q.xz()));
                let top = site.y + 1. + grid.end_offset(site + Y, &foot, Some(q.xz()));
                max(bottom - q.y, q.y - top) * grid.pitch <= 0.000006
            }));
        }
        scar.center += p * chip.milligrams as f32;
        mg += chip.milligrams;
        volume += kerf::volume(&chip.shape) as f64;
    }
    assert!(mg == f.last.grams * 1000 && mg > 0 && milligrams(f) == mass);
    scar.center /= mg as f32;
    assert!((volume + shape.limbs[0].net_volume as f64 - initial as f64).abs() < 1.0e-5);
    assert!(scar.addresses.len() == scar.cells);
    scar
}

fn placement(swing: &Swing) {
    let front = bite(swing, 0., 0.65, 0.82, 0.);
    let back = bite(swing, PI, 0.65, 0.82, 0.);
    let left = bite(swing, 0., 0.65, 0.82, -0.125);
    let right = bite(swing, 0., 0.65, 0.82, 0.125);
    let high = bite(swing, 0., 0.65, 1.18, 0.);
    let low = bite(swing, 0., 0.65, 0.37, 0.);
    let near = bite(swing, 0., 0.55, 0.82, 0.);
    let graze = bite(swing, 0., 0.65, 0.82, -0.175);
    assert!(front.contact.x > back.contact.x + 0.21 && front.center.x > back.center.x + 0.12);
    assert!(high.center.y > low.center.y + 0.24 && high.addresses != low.addresses);
    assert!(left.addresses != right.addresses && distance(left.center, right.center) > 0.095);
    assert!(near.energy > front.energy && graze.cells < front.cells);

    let mut w = Grove::pine();
    let mass = milligrams(&w.forest);
    let revision = w.forest.revision;
    let mut away = w.view(0., 0.65, 0.82, 0.);
    away.yaw += PI;
    for eye in [away, w.view(0., 2.15, 0.82, 0.)] {
        let (miss, _) = swing.strike(&w, eye);
        assert!(!miss.valid() && !w.forest.impact(&miss) && w.forest.revision == revision);
    }
    let forward = w.view(0., 0.65, 0.82, 0.);
    let (hit, phase) = swing.strike(&w, forward);
    assert!(hit.valid());
    let prior = stroke_pose(forward, &swing.0, phase, 0., 0.);
    let next = stroke_pose(forward, &swing.0, phase + DT / Actions::PERIOD, 0., 0.);
    assert!(!sweep_edge(&w, &swing.0, &next, &prior, DT, true).valid());
    assert!(!sweep_edge(&w, &swing.0, &prior, &next, 5., true).valid());
    assert!(milligrams(&w.forest) == mass && w.forest.debris.chips.is_empty());

    // A shallow sweep which skimmed the intact bark may entirely miss its
    // own trench. Repeating that trajectory must not charge another hit.
    assert!((-32..=32).any(|k| {
        let mut fresh = Grove::pine();
        let eye = fresh.view(0., 0.65, 0.82, 0.01 * k as f32);
        let (first, _) = swing.strike(&fresh, eye);
        if !first.valid() || !fresh.forest.impact(&first) || fresh.forest.last.released { return false; }
        let (second, _) = swing.strike(&fresh, eye);
        if second.valid() { return false; }
        let before = fresh.forest.revision;
        assert!(!fresh.forest.impact(&second) && fresh.forest.revision == before);
        assert!(milligrams(&fresh.forest) == mass);
        true
    }));
}

/// The same branch may now be present as several stationary or moving
/// bodies. Identify the material by source uid and interval, independently
/// of vector reallocation or of the new faces exposed along each break.
fn partition(released: &Mesh, f: &Forest) {
    let mut limbs: BTreeMap<u32, Vec<&TreeLimb>> = BTreeMap::new();
    let mut grids: BTreeMap<u32, Vec<&WoodGrid>> = BTreeMap::new();
    let mut bodies = HashSet::new();
    for body in &f.wood {
        assert!(body.shape.tree_id == released.tree_id && bodies.insert(body.id));
        assert!(treeparts::valid(&body.shape) && body.grams == Downwood::weigh(&body.shape));
        for l in &body.shape.limbs { limbs.entry(l.uid).or_default().push(l); }
        for g in &body.shape.grids { grids.entry(g.uid).or_default().push(g); }
    }
    let mut detached = HashSet::new();
    for chip in f.debris.chips.iter().filter(|c| c.foliage) {
        assert!(chip.origin == released.tree_id && detached.insert(chip.uid));
        let found = released.limbs.iter().find(|l| l.uid == chip.uid).unwrap();
        assert!(found.role == TreeRole::Foliage);
        assert!(chip.shape.v.len() == found.count as usize && chip.milligrams == found.grams as i32 * 1000);
        assert!(!limbs.contains_key(&chip.uid));
    }
    assert!(detached.len() + limbs.len() == released.limbs.len());
    for (k, l) in released.limbs.iter().enumerate().filter(|(_, l)| !detached.contains(&l.uid)) {
        let fragments = limbs.get_mut(&l.uid).unwrap();
        fragments.sort_by(|a, b| a.u0.total_cmp(&b.u0));
        let (mut start, mut grams, mut volume) = (l.u0, 0, 0f64);
        for piece in fragments.iter() {
            assert!(piece.u0 == start && piece.role == l.role);
            start = piece.u1;
            grams += piece.grams;
            volume += treeparts::volume(piece) as f64;
        }
        assert!(start == l.u1 && grams == l.grams);
        assert!((volume - treeparts::volume(l) as f64).abs() < 1.0e-7);
        if fragments.len() == 1 {
            assert!(fragments[0].count == l.count);
            continue;
        }
        let original = wood::lattice(released, k as i32);
        let mut state: Vec<u8> = original.state.iter().collect();
        let regions = &grids[&l.uid];
        assert!(regions.len() == fragments.len());
        for g in regions {
            assert!(g.state.size() == state.len());
            for a in (0..state.len()).filter(|&a| g.solid(a as i32)) { assert!(state[a] == 1); state[a] = 0; }
        }
        assert!(state.iter().all(|&v| v == 0));
    }
}
fn center(f: &Forest) -> V3 { let b = &f.wood[0]; b.motion.center(&b.pose) }

fn felling(swing: &Swing) {
    let (mut fastest, mut slowest) = (100, 0);
    let mut total_chips = 0;
    let mut maximum_change = 0f32;
    for i in 0..14 {
        let mut w = Grove::new(478 + i, 4.3 + 0.145 * i as f32);
        let original = milligrams(&w.forest);
        let mut strokes = 0;
        for n in 0..80 {
            if w.forest.trees[0].falling() { break; }
            let angle = if n / 3 & 1 != 0 { PI } else { 0. } + 0.119 * n as f32;
            let (hit, _) = swing.strike(&w, w.view(angle, 0.67, 0.84, 0.));
            strokes += (hit.valid() && w.forest.impact(&hit)) as i32;
            assert!(milligrams(&w.forest) == original);
        }
        let f = &w.forest;
        assert!(f.trees[0].falling() && f.wood.len() == 1 && f.active == 1);
        let released = f.wood[0].shape.clone();
        let identity = f.wood[0].id;
        assert!(released.tree_id == f.trees[0].shape.tree_id && treeparts::valid(&released));
        assert!(f.wood[0].motion.fitted() && f.wood[0].grams == Downwood::weigh(&released));
        fastest = fastest.min(strokes);
        slowest = slowest.max(strokes);
        let initial = center(f);
        let (mut free, mut rotated, mut contact) = (false, false, false);
        let mut count = 1;
        for _ in 0..1800 {
            if w.forest.active == 0 && w.forest.debris.active() == 0 { break; }
            Forest::tick(&mut w, DT);
            let crown = &w.forest.wood[0];
            free |= crown.bridge.ties.is_empty() && !crown.resting;
            rotated |= length(crown.motion.omega) > 0.06;
            contact |= crown.motion.impact_impulse > 0.;
            assert!(treeparts::finite(crown.pose.origin));
            if w.forest.wood.len() != count {
                partition(&released, &w.forest);
                count = w.forest.wood.len();
            }
        }
        let f = &w.forest;
        partition(&released, f);
        assert!(free && rotated && contact);
        assert!(f.trees[0].cut.felled && !f.trees[0].falling() && f.wood[0].resting && f.wood[0].hinge < 0);
        assert!(f.active == 0 && f.debris.active() == 0 && milligrams(f) == original);
        assert!(initial.y > center(f).y + 0.40);
        for i in 0..w.forest.wood.len() {
            let body = &w.forest.wood[i];
            let gap = body.motion.clearance(&w, &body.pose);
            assert!(gap > -0.0035);
            if gap < 0.0035 { continue; }
            // A torn fork can come to rest on another piece of timber.
            // Require a real upward contact with that sleeping support.
            let (_, on) = Forest::supports(&mut w, i);
            assert!(on.iter().any(|&k| k as usize != i && w.forest.wood[k as usize].resting));
        }
        total_chips += w.forest.debris.chips.len();
        for chip in &w.forest.debris.chips { assert!(chip.settled); }

        // Removing support wakes both the complete crown and the chips.
        let old = center(&w.forest);
        w.level -= 0.32;
        w.bed_revision += 1;
        Forest::tick(&mut w, DT);
        let crown = &w.forest.wood[0];
        assert!(!crown.resting && crown.motion.velocity.y < 0. && w.forest.debris.active() > 0);
        for _ in 0..1200 {
            if w.forest.active == 0 && w.forest.debris.active() == 0 { break; }
            Forest::tick(&mut w, DT);
        }
        let f = &mut w.forest;
        partition(&released, f);
        assert!(f.wood[0].resting && f.debris.active() == 0 && milligrams(f) == original);
        assert!(center(f).y < old.y - 0.15 && f.wood[0].id == identity);

        // Pickup only changes coordinates. Every surface, including the
        // notched cross section, retains its world position and identity.
        let vertices = f.wood[0].shape.v.clone();
        let pose = f.wood[0].pose;
        let mut attachment = shaping::Frame::default();
        assert!(f.pick(0, &mut w.inv, Some(&mut attachment)));
        let beam = w.inv.hauled().unwrap();
        assert!(beam.id == identity && beam.shape.v.len() == vertices.len());
        let mut haul = Hauling::default();
        let mut e = w.view(0., 1.5, 0.8, 0.);
        haul.attach(&beam, &attachment, e.p);
        for (a, b) in vertices.iter().zip(&beam.shape.v) {
            maximum_change = max(maximum_change, distance(pose.point(a.pos()), haul.pose.point(b.pos())));
        }
        e.p.x += 0.17;
        haul.follow(&w, e);
        assert!(haul.release(&mut w) && w.inv.hauled().is_none() && milligrams(&w.forest) == original);
        let last = w.forest.wood.len() as i32 - 1;
        assert!(w.forest.pick(last, &mut w.inv, None) && std::sync::Arc::ptr_eq(&w.inv.hauled().unwrap(), &beam));
    }
    assert!(fastest < slowest && maximum_change < 0.000025);
    println!("  14 pines, {fastest} to {slowest} effective swings, {total_chips} persistent chips, pickup error {maximum_change:.8} m");
}

fn main() {
    let swing = Swing::new(&first_axe());
    placement(&swing);
    felling(&swing);
}
