use hewn::forest::*;
use shaping::Frame;
use wood::bending;

#[derive(Default)]
struct Rig { forest: Forest, stone_contact: StoneContact, bed: i32, housing: i32, roof: f32, impact: f32, breaks: i32 }
impl TimberWorld for Rig {
    fn ground(&self, _: f32, _: f32) -> f32 { 0. }
    fn stone_contact(&self) -> Option<&StoneContact> { Some(&self.stone_contact) }
    fn timber_solids(&self, p: V3, radius: f32, add: &mut dyn FnMut(V3, V3, f32, i32)) {
        if self.roof != 0. && p.y > self.roof && p.y - self.roof < radius { add(v3(p.x, self.roof, p.z), Y, p.y - self.roof - radius, 17); }
    }
}
impl DebrisWorld for Rig {
    type Still<'a> = Still<'a, Rig>;
    fn still(&self) -> Still<'_, Rig> { Still(self) }
    fn bed_revision(&self) -> Option<i32> { Some(self.bed) }
}
impl ForestWorld for Rig {
    fn forest(&self) -> &Forest { &self.forest }
    fn forest_mut(&mut self) -> &mut Forest { &mut self.forest }
    fn housing_revision(&self) -> i32 { self.housing }
    fn timber_house(&mut self, hit: &TimberStrike, face: i32) {
        assert!(face == 17 && (hit.point.y - self.roof).abs() < 1.0e-4);
        self.impact = self.impact.max(hit.joules);
    }
    fn branch_break(&mut self, _: &Downwood, point: V3) {
        assert!(length(point).is_finite());
        self.breaks += 1;
    }
}
impl Rig {
    fn tick(&mut self) { Forest::tick(self, 1. / 120.); }
    fn settle(&mut self) -> i32 {
        let mut n = 0;
        while n < 1800 && (self.forest.active != 0 || self.forest.debris.active() != 0) { self.tick(); n += 1; }
        assert!(self.forest.active == 0 && self.forest.debris.active() == 0);
        n
    }
}
fn forked(radius: f32) -> Mesh {
    let mut m = Mesh::default();
    treeparts::record(&mut m, 0x855315);
    treeparts::rod(&mut m, -1, TreeRole::Trunk, -Z * 0.68, Z * 0.68, 0.12, 0.12, 10, 0x725031, treeparts::Species::Pine);
    treeparts::rod(&mut m, 0, TreeRole::Branch, V3::ZERO, X * 0.85 - Y * 0.48, radius, radius, 8, 0x78502e, treeparts::Species::Pine);
    m
}
fn refit_limits() {
    let mut m = forked(0.022);
    wood::activate(&mut m, 1);
    let mut modes = BranchStrain::default();
    let inspect = |m: &mut Mesh, strain: &mut BranchStrain| {
        assert!(strain.fit(m));
        let b = &mut strain.bends[0];
        b.peak = Z * 0.11;
        b.capacity = 0.93;
        let (mut worst, mut peak) = (bending::Site::default(), 0.);
        bending::inspect(m, b, &mut worst, &mut peak);
        worst
    };
    inspect(&mut m, &mut modes);
    let row = m.grids[0].ny / 2;
    let at = row as usize;
    let limits = &modes.bends[0].limits;
    assert!(limits[at - 5].bending > 0. && limits[at].bending > 0.);
    let intact = limits[at - 5].bending;
    let g = &mut m.grids[0];
    let middle = g.cell(g.nx / 2, row, g.nz / 2);
    assert!(g.erase(middle, false));
    assert!(modes.fit(&m));
    let next = &modes.bends[0].limits;
    assert!(next[at - 5].bending == intact && next[at].bending == 0. && next[at + 1].bending == 0.);
    let reused = inspect(&mut m, &mut modes);
    let fresh = inspect(&mut m, &mut BranchStrain::default());
    assert!(reused.limb == fresh.limb && reused.row == fresh.row && reused.demand == fresh.demand);
    m.grids[0].mask(0, row);
    assert!(modes.fit(&m) && modes.bends[0].limits.is_empty());
}
fn dropped(radius: f32, height: f32, rock: bool, breaks: bool) {
    let mut rig = Rig::default();
    if rock {
        let mut rock = Mesh::default();
        rock.block(v3(0., 0.2, 7.), v3(3., 0.2, 3.), 0x776655, STONE);
        rig.stone_contact.build(&rock);
    }
    let mut p = Downwood { id: 0x855315, shape: forked(radius), ..Default::default() };
    p.pose.origin = v3(0., 1., 7.);
    let g = wood::lattice(&p.shape, 1);
    assert!(p.wake());
    p.pose.origin.y += height - p.motion.clearance(&rig, &p.pose);
    let mass = p.grams;
    rig.forest.wood.push(p);
    rig.forest.rebuild(true);
    let ticks = rig.settle();
    let result = rig.forest.landing;
    println!("  {:.0} mm branch, {height:.3} m onto {}, peak {:.4} rad, {} bonds, {} breaks in {:.3} s",
        2000. * radius, if rock { "stone" } else { "soil" }, result.peak_bend, result.branch_bonds, result.branch_breaks, ticks as f32 / 120.);
    assert!(result.peak_bend > 0. && result.peak_strain > 0.);
    assert!((result.branch_breaks > 0) == breaks && result.branch_breaks == rig.breaks);
    assert!(!breaks || result.branch_bonds > 0);
    let mut mg = 0;
    let mut assigned = vec![0; g.state.size()];
    for piece in &rig.forest.wood {
        mg += piece.grams * 1000;
        assert!(piece.resting && treeparts::valid(&piece.shape));
        assert!(piece.shape.tree_id == 0x855315 && piece.motion.clearance(&rig, &piece.pose) > -0.001);
        for grid in piece.shape.grids.iter().filter(|h| h.uid == g.uid) {
            for id in (0..grid.state.size() as i32).filter(|&id| grid.solid(id)) {
                assert!(g.solid(id));
                assigned[id as usize] += 1;
            }
        }
    }
    for c in &rig.forest.debris.chips {
        assert!(c.origin == 0x855315);
        mg += c.milligrams;
        if c.uid == g.uid { for &id in &c.atoms { assert!(g.solid(id)); assigned[id as usize] += 1; } }
    }
    if breaks { for (id, &n) in assigned.iter().enumerate() { assert!(n == g.solid(id as i32) as i32); } }
    assert!(mg == mass * 1000);
}
fn through_fork() {
    let mut m = forked(0.019);
    let root = m.limbs[1].b;
    let tip = root + X * 0.28 + Z * 0.24;
    treeparts::rod(&mut m, 1, TreeRole::Extension, root, tip, 0.013, 0.01, 7, 0x78502e, treeparts::Species::Pine);
    let mut modes = BranchStrain::default();
    assert!(modes.fit(&m));
    assert!(modes.bends.len() == 2 && modes.bends[1].parent == 0);
    let h = 1. / 240.;
    modes.advance(h);
    modes.impulse(2, tip, Y * 0.025);
    modes.finish(h);
    assert!(length(modes.bends[0].angle) > 0. && length(modes.bends[1].angle) > 0.);
    let at = |modes: &BranchStrain, limb, p| modes.frame(&Frame::default(), limb).point(p);
    assert!(distance(at(&modes, 1, root), at(&modes, 2, root)) < 1.0e-6);
    let initial = distance(at(&modes, 2, tip), tip);
    for _ in 0..240 { modes.advance(h); modes.finish(h); }
    assert!(initial > 0. && distance(at(&modes, 2, tip), tip) < initial * 0.001);
}
fn tear_and_rollback() {
    let mut m = forked(0.022);
    let before = wood::activate(&mut m, 1).clone();
    let mut modes = BranchStrain::default();
    assert!(modes.fit(&m));
    modes.bends[0].peak = Z * 0.35;
    let failure = bending::solve(&mut m, &mut modes, &mut 0., &mut 0.);
    let cut = &failure.cut;
    assert!(cut.separated && cut.split.last > cut.split.first);
    let (mut axial, mut side) = (0, 0);
    m.grids[0].changes(|_, bits| {
        axial += (bits & 2 != 0) as i32;
        side += (bits & 13).count_ones() as i32;
    });
    assert!(axial > 0 && side > 0 && cut.failed == axial + side);
    failure.rollback(&mut m);
    assert!(m.grids[0].state == before.state && m.grids[0].bonds == before.bonds);

    // An impact that exhausts its work leaves a partial crack.
    let hit = WoodImpact { stone: true, motion: X, momentum: 100., energy: 0.012, ..Default::default() };
    let low = before.ny / 2;
    let mut partial = wood::Result { low, high: low - 1, ..Default::default() };
    assert!(!wood::solve(&mut m, 1, &mut partial, -Y * 9.81, &hit, false));
    assert!(partial.failed > 0 && partial.energy > 0. && partial.energy <= hit.energy);
    assert!(m.grids[0].state == before.state && m.grids[0].bonds != before.bonds);
}
fn log(id: u64, axis: V3, radius: f32, h: f32) -> Downwood {
    let mut body = Downwood { id, ..Default::default() };
    body.pose.origin = Y * h;
    treeparts::record(&mut body.shape, id);
    treeparts::rod(&mut body.shape, -1, TreeRole::Trunk, -axis, axis, radius, radius, 12, 0x725031, treeparts::Species::Pine);
    assert!(body.wake());
    body
}
/// Two crossed logs must exchange exactly the same impulses when other
/// falling trees activate the per-body bounds in the neighbor search.
fn crowded_logs() {
    let (mut pair, mut crowd) = (Rig::default(), Rig::default());
    let mut upper = log(12, X, 0.074, 1.7);
    upper.motion.velocity = -Y * 4.;
    pair.forest.wood = vec![upper, log(13, Z, 0.09, 1.1)];
    crowd.forest.wood = pair.forest.wood.clone();
    for i in 0..4 {
        let mut other = log(14 + i, Z, 0.09, 3.);
        other.pose.origin.x = 4. + 3. * i as f32;
        crowd.forest.wood.push(other);
    }
    pair.forest.rebuild(true);
    crowd.forest.rebuild(true);
    let mut hit = false;
    for _ in 0..70 {
        pair.tick();
        crowd.tick();
        for (a, b) in pair.forest.wood.iter().zip(&crowd.forest.wood) {
            assert_eq!(a.pose, b.pose);
            assert_eq!(a.motion.velocity, b.motion.velocity);
            assert_eq!(a.motion.omega, b.motion.omega);
            hit |= a.motion.timber_hit.joules > 0.;
        }
    }
    assert!(hit);
}
fn crossed_logs() {
    let mut w = Rig::default();
    let mut base = log(72, Z, 0.14, 0.15);
    base.pose.origin.y -= base.motion.clearance(&w, &base.pose);
    base.resting = true;
    w.forest.wood = vec![base, log(73, X, 0.10, 1.85)];
    w.forest.rebuild(true);
    let (mut energy, mut velocity) = (0f32, 0f32);
    for _ in 0..900 {
        if w.forest.active == 0 { break; }
        w.tick();
        energy = energy.max(w.forest.wood[1].motion.timber_hit.joules);
        velocity = velocity.max(length(w.forest.wood[0].motion.velocity));
    }
    let f = &w.forest;
    let spacing = f.wood[1].pose.origin.y - f.wood[0].pose.origin.y;
    println!("  Crossed logs, {energy:.2} J peak, {velocity:.3} m/s transfer, {spacing:.4} m spacing, {} active", f.active);
    assert!(energy > 1. && velocity > 0.1 && f.active == 0);
    assert!((spacing - 0.24).abs() < 0.002);
    w.forest.wood.remove(0);
    w.forest.rebuild(true);
    w.tick();
    assert!(w.forest.active != 0 && w.forest.wood[0].motion.velocity.y < 0.);
    w.settle();
    assert!((w.forest.wood[0].pose.origin.y - 0.10).abs() < 0.004);
}
fn roof() {
    let mut w = Rig { roof: 1.25, ..Default::default() };
    let mut p = log(22, X, 0.025, 1.72);
    p.motion.velocity = -Y * 20.;
    w.forest.wood.push(p);
    w.forest.rebuild(true);
    w.settle();
    assert!(w.impact > 10.);
    let above = w.forest.wood[0].pose.origin.y - w.roof;
    assert!((above - 0.025).abs() < 0.002);
    println!("  Swept roof contact, {:.2} J peak, {:.2} mm centre height above roof", w.impact, 1000. * above);
    w.bed += 1;
    w.tick();
    assert!(w.forest.active == 0);
    w.roof = 0.;
    w.housing += 1;
    w.tick();
    assert!(w.forest.active != 0 && w.forest.wood[0].motion.velocity.y < 0.);
    w.settle();
    assert!(w.forest.wood[0].pose.origin.y < 0.03);
}
/// A thin roof twig cannot keep accelerating after it outruns its
/// striker. Include the spin speed at the actual point of contact.
fn strike_limit() {
    let mut d = log(92, X * 0.081, 0.003, 1.);
    let (m, pose) = (&mut d.motion, &d.pose);
    let point = m.center(pose) + Z * 0.003;
    let first = m.receive_strike(pose, point, Y * 1.3, 0.82, 2.);
    assert!(first.y > 0.);
    let speed = m.velocity_at(pose, point).y;
    assert!((2. ..=2.211).contains(&speed));
    assert!(length(m.receive_strike(pose, point, Y * 1.3, 0.82, 2.)) == 0.);
}
fn rooted() {
    let mut w = Rig::default();
    let mut tree = Tree { height: 3., radius: 0.17, ..Default::default() };
    treeparts::record(&mut tree.shape, 104);
    treeparts::rod(&mut tree.shape, -1, TreeRole::Trunk, V3::ZERO, Y * 3., 0.17, 0.13, 9, 0x735334, treeparts::Species::Pine);
    w.forest.trees.push(tree);
    let mut moving = log(105, Z * 0.42, 0.03, 1.4);
    moving.pose.origin.x = -1.;
    moving.motion.velocity = X * 5.;
    w.forest.wood.push(moving);
    w.forest.rebuild(true);
    let mut impact = 0f32;
    for _ in 0..150 {
        if w.forest.active == 0 { break; }
        w.tick();
        let moving = &w.forest.wood[0];
        impact = impact.max(moving.motion.timber_hit.joules);
        assert!(moving.pose.origin.x < -0.15);
    }
    assert!(impact > 1.);
    w.settle();
}
fn main() {
    refit_limits();
    tear_and_rollback();
    strike_limit();
    rooted();
    through_fork();
    for rock in [false, true] {
        dropped(0.010, 1.35, rock, true);
        dropped(0.030, 1.35, rock, false);
        dropped(0.010, 0.001, rock, false);
    }
    crowded_logs();
    crossed_logs();
    roof();
}
