use hewn::plants::*;
use hewn::wood_atoms::*;
use shaping::{Frame, along};

#[derive(Clone, Copy, Default)]
struct Ground { slope: V2, level: f32 }
impl TimberWorld for Ground { fn ground(&self, x: f32, z: f32) -> f32 { self.level + self.slope.x * x + self.slope.y * z } }
const AIR: Ground = Ground { slope: V2::ZERO, level: -1000. };

fn step(b: &mut TimberDynamics, w: &impl TimberWorld, pose: &mut Frame, dt: f32, tether: Option<&TimberTether>) -> bool {
    b.step(w, pose, dt, tether, None, &[], &mut ())
}
#[track_caller] fn near(a: f32, b: f32, eps: f32) { assert!(a.is_finite() && (a - b).abs() <= eps, "{a} {b}"); }
#[track_caller] fn near3(a: V3, b: V3, eps: f32) { assert!(treeparts::finite(a) && distance(a, b) <= eps, "{a:?} {b:?}"); }
const EPS: f32 = 0.00005;
fn basis(f: &Frame) {
    near(length(f.x), 1., EPS);
    near(length(f.y), 1., EPS);
    near3(cross(f.x, f.y), f.z, EPS);
}
fn body(m: &Mesh) -> TimberDynamics {
    let mut b = TimberDynamics::default();
    assert!(b.fit(m, 0));
    b
}
fn straight(base: V3, length: f32, radius: f32) -> Mesh {
    let mut m = Mesh::default();
    treeparts::record(&mut m, 457);
    treeparts::rod(&mut m, -1, TreeRole::Trunk, base, base + Y * length, radius, radius, 8, 0x745739, treeparts::Species::Pine);
    m
}
fn inertia() {
    let mut m = straight(v3(12., 1., -7.), 2., 0.10);
    assert!(!TimberDynamics::default().fit(&Mesh::default(), 0));
    let mut b = body(&m);
    let mass = 0.001 * m.limbs[0].grams as f32;
    near3(b.local_center, v3(12., 2., -7.), EPS);
    near(b.mass, mass, EPS);
    // The transverse second moment of a regular octagon differs from a disk.
    let second = 0.01 * (2. + (TAU / 8.).cos()) / 12.;
    let (axial, across) = (mass * (2. * second), mass * (second + 1. / 3.));
    let f = along(v3(2., 0.75, 4.), v3(0.3, 0.7, 0.48));
    near3(b.inertia(&f, f.x), f.x * across, EPS);
    near3(b.inertia(&f, f.y), f.y * axial, EPS);
    near(b.about(&f, b.center(&f) - f.y, f.z), across + mass, EPS);
    let (point, j) = (b.center(&f), v3(0.38, -1.51, 3.25));
    b.impulse(&f, point, j);
    near3(b.velocity, j / mass, EPS);
    near3(b.omega, V3::ZERO, EPS);
    let at = point + f.y * 0.86;
    b.impulse(&f, at, j);
    near3(b.inertia(&f, b.omega), cross(at - point, j), EPS);
    near3(b.velocity_at(&f, at), b.velocity + cross(b.omega, at - point), EPS);

    // Check the face integral independently against the intact taper.
    m.limbs[0].net_volume = treeparts::volume(&m.limbs[0]);
    assert!(b.fit(&m, 0));
    near3(b.inertia(&f, f.y), f.y * axial, EPS);
    near3(b.inertia(&f, f.z), f.z * across, EPS);
    near3(b.local_center, v3(12., 2., -7.), EPS);
    let mut chip = Mesh::default();
    chip.block(v3(2., 4., 6.), v3(0.02, 0.04, 0.03), 0xbd9b62, TIMBER);
    assert!(!b.fit(&chip, 0) && b.fit(&chip, 82));
    near3(b.local_center, v3(2., 4., 6.), EPS);
    near3(b.inertia(&Frame::default(), X), X * (0.082 * (sq(0.04) + sq(0.03)) / 3.), 1.0e-8);
}

/// Remove an actual wedge and compare its volume moment with that of the
/// surviving limb. A fitted body must not regain the displaced material.
fn notch() {
    let mut m = straight(v3(1., 0.25, 4.), 0.82, 0.083);
    let before = body(&m);
    let volume = treeparts::volume(&m.limbs[0]);
    let grid = wood::activate(&mut m, 0);
    let mut removed = vec![];
    for i in 0..grid.state.size() as i32 {
        if !grid.solid(i) { continue; }
        let q = grid.center(i) - before.local_center;
        if q.x > 0.022 + q.y.abs() * 0.48 && grid.erase(i, true) { removed.push(i); }
    }
    assert!(!removed.is_empty());
    let (chips, _) = kerf::bite(&mut m, 0, &removed, None, &[]).unwrap();
    let l = &mut m.limbs[0];
    l.grams = (l.grams as f32 * l.net_volume / volume).round() as u32;
    let l = *l;
    let mut after = body(&m);
    assert!(after.mass < before.mass && after.local_center.x < before.local_center.x);
    let mut moment = (after.local_center - before.local_center) * l.net_volume;
    let mut measured = l.net_volume;
    for chip in &chips {
        let v = kerf::volume(chip);
        moment += (kerf::center(chip) - before.local_center) * v;
        measured += v;
    }
    near(measured, volume, 2.0e-6);
    near3(moment / volume, V3::ZERO, 0.0001);
    let mut pose = Frame { origin: Y, ..Default::default() };
    let terrain = Ground { slope: v2(0.021, 0.072), level: 0. };
    assert!(after.clearance(&terrain, &pose) > 0.4);
    after.impulse(&pose, pose.point(l.b), X * (after.mass * 0.9));
    assert!((0..1200).any(|_| step(&mut after, &terrain, &mut pose, 1. / 120., None)));
    assert!(after.clearance(&terrain, &pose).abs() < 0.0025);
}

/// A fork can lose mass while its neighbour retains an identical cut.
/// Reusing its contact points and moments must agree with a fresh fit.
fn refit() {
    let start = v3(1., 0.8, 4.);
    let mut m = straight(start, 1.5, 0.1);
    treeparts::rod(&mut m, 0, TreeRole::Branch, start + Y, start + Y + X, 0.06, 0.03, 8, 0x735833, treeparts::Species::Pine);
    for limb in &mut m.limbs { limb.net_volume = treeparts::volume(limb); }
    let mut cached = body(&m);
    let f = along(v3(2., 0.75, 4.), v3(0.3, 0.7, 0.48));
    let mut compare = |m: &Mesh| {
        let fresh = body(m);
        assert!(cached.fit(m, 0));
        assert_eq!(cached.mass, fresh.mass);
        assert_eq!(cached.local_center, fresh.local_center);
        for axis in [X, Y, Z] {
            assert_eq!(cached.inertia(&f, axis), fresh.inertia(&f, axis));
            assert_eq!(cached.inverse_inertia(&f, axis), fresh.inverse_inertia(&f, axis));
        }
        assert_eq!(cached.clearance(&Ground::default(), &f), fresh.clearance(&Ground::default(), &f));
    };
    m.limbs[0].grams -= 13;
    compare(&m);
    m.v.last_mut().unwrap().x += 0.015;
    compare(&m);
    m.limbs[1].a.z += 0.028;
    compare(&m);
    m.limbs[0].a.y += 0.12;
    compare(&m);
}

/// One frame may reuse a fibre run across several collision solves.
/// Rebuilding from the grid before each substep must give the same motion,
/// including after the supporting layer has been cut away.
fn stump_contacts() {
    let trunk = straight(V3::ZERO, 1.2, 0.14);
    let mut grid = wood::lattice(&trunk, 0);
    grid.mask(0, 100);
    let top = Y * (100. * grid.pitch);
    let mut batch = body(&straight(top, 0.52, 0.126));
    batch.velocity = v3(0.074, -0.8, 0.019);
    let mut single = batch.clone();
    let (mut a, mut b) = (Frame::default(), Frame::default());
    let h = 1. / 240.;
    for frame in 0..5 {
        if frame == 2 { grid.mask(0, 97); }
        let stump = TimberStump { base: V3::ZERO, top, radius: 0.14, wood: Some(&grid) };
        assert!(!batch.step(&AIR, &mut a, h * 4., None, Some(&stump), &[], &mut ()));
        for _ in 0..4 { assert!(!single.step(&AIR, &mut b, h, None, Some(&stump), &[], &mut ())); }
        if frame == 0 { assert!(batch.velocity.y > -0.8); }
        assert_eq!(a, b);
        assert_eq!(batch.velocity, single.velocity);
        assert_eq!(batch.omega, single.omega);
    }
}

fn hinge() {
    let level = Ground::default();
    for side in [1f32, -1.] {
        let origin = v3(4., 0.72, 2.);
        let mut m = straight(origin, 3., 0.11);
        treeparts::rod(&mut m, 0, TreeRole::Branch, origin + 2. * Y, origin + 2. * Y + side * X * 1.32, 0.137, 0.08, 7, 0x735833, treeparts::Species::Pine);
        let mut b = body(&m);
        let mut f = Frame::default();
        let mut t = TimberTether { local: origin, anchor: origin, axis: -Z, ..Default::default() };
        let arm = b.center(&f) - origin;
        let torque = dot(t.axis, cross(arm, -9.81 * Y * b.mass));
        let (inertia, dt) = (b.about(&f, origin, t.axis), 1. / 240.);
        assert!(torque * side > 0.);
        let (mut trial, mut constrained) = (b.clone(), f);
        t.limit = 0.25 * torque.abs();
        t.stiffness = 100. * torque.abs();
        t.angle = side * 0.01;
        assert!(!step(&mut trial, &level, &mut constrained, dt, Some(&t)));
        near(dot(trial.omega, t.axis), 0.75 * torque / inertia * dt, EPS);
        near3(constrained.point(t.local), t.anchor, EPS);
        assert!(treeparts::finite(trial.reaction) && treeparts::finite(trial.moment));
        t.stiffness = 0.;
        t.angle = 0.;
        assert!(!step(&mut b, &level, &mut f, dt, Some(&t)));
        near(dot(b.omega, t.axis), torque / inertia * dt, EPS);
        near(b.angle_change, 0.5 * torque / inertia * dt * dt, EPS);
        assert!(b.angle_change * side > 0.);
        for _ in 0..600 {
            t.angle += b.angle_change;
            step(&mut b, &level, &mut f, dt, Some(&t));
            near3(f.point(t.local), t.anchor, EPS);
        }
        assert!(t.angle.abs() > 1.);
        assert!(b.clearance(&level, &f) > -0.003);
    }
}

fn flight() {
    let mut r = RNG::new(325);
    let mut tree = Mesh::default();
    treeparts::record(&mut tree, 9);
    pine(&mut tree, &mut r, v3(4., 1., 8.), 5., 0x315127, 2);
    let mut b = body(&tree);
    let mut f = along(v3(2., 7., -3.), v3(-1., 2., -1.));
    let start = b.center(&f);
    b.velocity = v3(2., 0.6, -1.);
    b.omega = v3(0.24, 0.3, -0.4);
    let speed = b.velocity;
    let mut angular = b.inertia(&f, b.omega);
    let mut energy = dot(angular, b.omega);
    for _ in 0..120 { assert!(!step(&mut b, &AIR, &mut f, 1. / 120., None)); }
    basis(&f);
    near3(b.velocity, speed - Y * 9.81, 0.0002);
    near3(b.center(&f), start + speed - Y * 4.905, 0.0005);
    near3(b.inertia(&f, b.omega), angular, 0.001 * length(angular));
    near(dot(b.inertia(&f, b.omega), b.omega), energy, 0.001 * energy);
    // Exercise the angular subdivisions on a deliberately asymmetric body.
    // A light released twig can spin far faster than the trunk it came off.
    b.omega = v3(1220., -714., 638.);
    angular = b.inertia(&f, b.omega);
    energy = dot(angular, b.omega);
    for _ in 0..36 { assert!(!step(&mut b, &AIR, &mut f, 1. / 120., None)); }
    basis(&f);
    near3(b.inertia(&f, b.omega), angular, 0.001 * length(angular));
    near(dot(b.inertia(&f, b.omega), b.omega), energy, 0.001 * energy);
}

fn slender_branches() {
    let mut r = RNG::new(361);
    for trial in 0..48 {
        let mut m = Mesh::default();
        treeparts::record(&mut m, trial + 78);
        let axis = unit(radial(r.f() * TAU) + Y * r.range(-1., 1.));
        let a = v3(4., 3., -2.);
        treeparts::rod(&mut m, -1, TreeRole::Branch, a, a + axis * 3., 0.03, 0.015, 6, 0x7f5b30, treeparts::Species::Pine);
        let mut b = body(&m);
        let mut pose = along(V3::ZERO, unit(radial(r.f() * TAU) + Y * r.range(-1., 1.)));
        b.omega = (radial(r.f() * TAU) + Y * r.range(-1., 1.)) * r.range(12., 19.);
        let angular = b.inertia(&pose, b.omega);
        let energy = dot(b.omega, angular);
        for _ in 0..120 { step(&mut b, &AIR, &mut pose, 1. / 120., None); }
        near3(b.inertia(&pose, b.omega), angular, 0.0005 * length(angular));
        near(dot(b.omega, b.inertia(&pose, b.omega)), energy, 0.0005 * energy);
        basis(&pose);
    }
    // The same swing applied at the tip and at the centre adds at most
    // the available work. This includes the pre-existing motion.
    let m = straight(v3(2., 1., -4.), 0.94, 0.012);
    for arm in [0., 0.45] {
        for speed in [-6., 0., 6.] {
            let mut b = body(&m);
            let pose = along(V3::ZERO, unit(v3(0.3, 0.63, 0.1)));
            b.velocity = X * speed;
            b.omega = Z * speed;
            let kinetic = |b: &TimberDynamics| 0.5 * (b.mass * length_squared(b.velocity) + dot(b.omega, b.inertia(&pose, b.omega)));
            let old = kinetic(&b);
            let point = b.center(&pose) + pose.y * arm;
            let j = b.bounded_impulse(&pose, point, X * 12., 1.25);
            assert!(j.x > 0. && j.x < 12.);
            near(kinetic(&b) - old, 1.25, 0.0003);
            near3(b.bounded_impulse(&pose, point, V3::ZERO, 1.), V3::ZERO, EPS);
            near3(b.bounded_impulse(&pose, point, Z * 0.001, 10.), Z * 0.001, EPS);
        }
    }
}

#[derive(Default)]
struct Quarry { stone_contact: StoneContact, supports: [V2; 1], support_mask: Vec<V2> }
impl TimberWorld for Quarry {
    fn ground(&self, _: f32, _: f32) -> f32 { 0. }
    fn stone_contact(&self) -> Option<&StoneContact> { Some(&self.stone_contact) }
    fn anchor_shift(&self, anchor: u32) -> f32 { support_shift(None, &self.supports, &self.support_mask, anchor) }
}

fn drop(b: &mut TimberDynamics, site: &Quarry, pose: &mut Frame, rock: bool) -> f32 {
    let mut peak = TimberStrike::default();
    let mut asleep = false;
    for _ in 0..900 {
        asleep = step(b, site, pose, 1. / 120., None);
        let (hit, other) = if rock { (&b.stone_hit, &b.soil_hit) } else { (&b.soil_hit, &b.stone_hit) };
        if hit.joules > peak.joules { peak = *hit; }
        assert!(other.limb == -1);
        if asleep { break; }
    }
    assert!(asleep && peak.limb == 0 && peak.joules > 1. && peak.impulse > 1.);
    near3(peak.normal, Y, EPS);
    near(peak.point.y, if rock { 1. } else { 0. }, EPS);
    near(length(peak.local.xz()), 0.081, EPS);
    near(b.clearance(site, pose), 0., 0.0005);
    step(b, site, pose, 0., None);
    assert!(b.soil_hit.limb < 0 && b.stone_hit.limb < 0);
    peak.joules
}
fn rocks() {
    let mut site = Quarry::default();
    let mut mesh = Mesh::default();
    mesh.block(v3(0., 0.5, 0.), v3(1.2, 0.5, 1.2), 0xa07861, STONE | (1 << 16));
    mesh.block(v3(0., 3., 0.), v3(1., 0.2, 1.), 0xa07861, TIMBER);
    mesh.tri(v3(2., 0.4, 0.), v3(4., 0.8, 0.), v3(2., 0.4, 2.), 0xa58675, STONE);
    site.stone_contact.build(&mesh);
    let mut n = V3::ZERO;
    near(wood_support_n(&site, 2.5, 0.5, &mut n), 0.5, EPS);
    near3(n, unit(v3(-0.2, 1., 0.)), EPS);
    near(wood_support(&site, 3.5, 1.), 0., EPS);
    near(wood_support_n(&site, 0., 0., &mut n), 1., EPS);
    near3(n, Y, EPS);
    near(wood_support(&site, 1.205, 0.), 0., EPS);
    assert!(near_stone(&site, v3(1.205, 0.91, 0.), 0.05));
    assert!(!near_stone(&site, v3(0., 2., 0.), 0.45));
    site.supports[0] = v2(-0.023, 0.023);
    near(wood_support(&site, 0., 0.), 0.977, EPS);
    site.support_mask = vec![v2(0., 2.)];
    near(wood_support(&site, 0., 0.), 0., EPS);
    site.support_mask.clear();
    site.supports[0] = V2::ZERO;

    let m = straight(v3(0., -0.69, 0.), 1.38, 0.081);
    let mut b = body(&m);
    let mut pose = along(Y * 2., X);
    let first = drop(&mut b, &site, &mut pose, true);
    site.supports[0] = v2(-0.05, 0.05);
    near(wood_support(&site, 0., 0.), 0., EPS);
    assert!(b.clearance(&site, &pose) > 0.99);
    b.wake();
    let second = drop(&mut b, &site, &mut pose, false);

    // A tethered crown touching stone transmits a load back to the hinge.
    // Its material point remains anchored until the caller severs the ties.
    site.supports[0] = V2::ZERO;
    let mut b = body(&straight(V3::ZERO, 1., 0.042));
    pose = along(Y * 1.25, unit(X + Y * 0.12));
    let mut tether = TimberTether { anchor: pose.origin, axis: -Z, ..Default::default() };
    let mut contact = 0.;
    for _ in 0..300 {
        step(&mut b, &site, &mut pose, 1. / 240., Some(&tether));
        tether.angle += b.angle_change;
        if b.stone_hit.joules > contact {
            contact = b.stone_hit.joules;
            assert!(length(b.reaction) > 0. && b.stone_hit.limb == 0);
        }
        near3(pose.point(tether.local), tether.anchor, EPS);
    }
    assert!(contact > 1. && b.clearance(&site, &pose).abs() < 0.001);
    println!("  timber transferred {first:.2} J to stone, {second:.2} J to soil, tethered strike {contact:.2} J");
}

fn boulder_stress() {
    let mut r = RNG::new(279318);
    let mut site = Quarry::default();
    let (mut worst, mut impacts) = (0f32, 0);
    for i in 0..72 {
        let mut rock = Mesh::default();
        let rise = r.range(0.16, 1.2);
        let (a, c) = (r.range(0.58, 1.35), r.range(0.66, 1.2));
        rock.stone(&mut r, -Y * 0.12 * rise, v3(1., a, c) * rise, 0xbaa580);
        site.stone_contact.build(&rock);
        let mut m = Mesh::default();
        treeparts::record(&mut m, 17466 + i);
        let (length, radius) = (r.range(0.4, 3.2), r.range(0.023, 0.22));
        treeparts::rod(&mut m, -1, TreeRole::Trunk, -Y * (0.5 * length), Y * (0.5 * length), radius, 0.8 * radius, 9, 0x775030, treeparts::Species::Pine);
        let mut body = body(&m);
        let origin = up(r.disk() * (rise * 0.45), 2.4);
        let mut f = along(origin, unit(radial(r.f() * TAU) + Y * r.range(-0.27, 0.27)));
        body.velocity = radial(r.f() * TAU) * r.range(0.04, 0.58);
        let (mut asleep, mut touched) = (false, false);
        for _ in 0..1200 {
            asleep = step(&mut body, &site, &mut f, 1. / 120., None);
            if body.stone_hit.joules > 0.1 {
                touched = true;
                assert!(body.stone_hit.limb == 0 && treeparts::finite(body.stone_hit.point));
            }
            if asleep { break; }
        }
        impacts += touched as i32;
        assert!(asleep);
        // Independent, dense barycentric sampling catches rock tips between
        // bark rings, including the interior of a long polygon side.
        for t in m.v.chunks_exact(3) {
            let a = f.point(t[0].pos());
            let (u, v) = (f.point(t[1].pos()) - a, f.point(t[2].pos()) - a);
            let n = ((u.len().max(v.len()) / 0.025).ceil() as i32).max(1);
            for j in 0..=n {
                for s in 0..=n - j {
                    let q = a + (u * j as f32 + v * s as f32) / n as f32;
                    worst = worst.max(wood_support(&site, q.x, q.z) - q.y);
                }
            }
        }
    }
    assert!(worst < 0.0015 && impacts > 60, "{worst} {impacts}");
    println!("  72 boulder drops, {impacts} direct impacts, {:.3} mm worst face penetration", worst * 1000.);
}

fn drops() {
    let mut r = RNG::new(7616);
    let (mut worst, mut settle) = (0f32, 0f32);
    for i in 0..36 {
        let mut site = Ground { slope: v2(r.range(-0.135, 0.135), r.range(-0.12, 0.12)), level: 0. };
        let (mut stump, mut crown) = (Mesh::default(), Mesh::default());
        treeparts::record(&mut stump, 100 + i);
        let base = v3(2.6, site.ground(2.6, -3.1), -3.1);
        let height = r.range(4., 7.);
        pine(&mut stump, &mut r, base, height, 0x527931, 2);
        let root = stump.limbs[0];
        let cut = treeparts::cut_at(&stump, 0, (base.y + 0.79 - root.a.y) / (root.b.y - root.a.y));
        assert!(treeparts::split(&mut stump, cut, &mut crown));
        let original = crown.v.len();
        let mut body = body(&crown);
        let source = treeparts::frame(&crown);
        near(body.mass, 0.001 * source.grams as f32, 0.0001);
        let mut pose = Frame::default();
        let foot = TimberStump { base, top: cut.p, radius: cut.radius, wood: None };
        let d = unit(up(body.local_center.xz() - cut.p.xz(), 0.));
        let mut tether = TimberTether { local: cut.p, anchor: cut.p, axis: cross(Y, d), ..Default::default() };
        body.impulse(&pose, body.center(&pose) + Y * 0.7, d * (body.mass * 0.34));
        for _ in 0..63 {
            step(&mut body, &site, &mut pose, 1. / 120., Some(&tether));
            tether.angle += body.angle_change;
            near3(pose.point(tether.local), tether.anchor, EPS);
        }
        let (mut landed, mut total, mut frame) = (false, 0., 0);
        while frame < 1440 && !landed {
            landed = body.step(&site, &mut pose, 1. / 120., None, Some(&foot), &[], &mut ());
            total += body.impact_impulse;
            basis(&pose);
            assert!(treeparts::finite(body.velocity) && treeparts::finite(body.omega));
            frame += 1;
        }
        assert!(landed && total > 0. && body.fitted() && crown.v.len() == original);
        near3(body.velocity, V3::ZERO, EPS);
        near3(body.omega, V3::ZERO, EPS);
        let gap = body.clearance(&site, &pose).abs();
        assert!(gap < 0.003);
        worst = worst.max(gap);
        settle = settle.max(frame as f32 / 120.);
        site.level -= 0.14;
        body.wake();
        assert!(body.quiet == 0. && !step(&mut body, &site, &mut pose, 1. / 120., None) && body.velocity.y < 0.);
    }
    println!("  36 gravity-driven falls, maximum gap {:.2} mm, longest free motion {settle:.2} s", worst * 1000.);
}
fn main() {
    inertia();
    notch();
    refit();
    stump_contacts();
    hinge();
    flight();
    slender_branches();
    rocks();
    boulder_stress();
    drops();
}
