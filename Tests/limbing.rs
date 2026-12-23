use hewn::shaping::shaping::Frame;
use hewn::{field_run::FieldRun, limbing::Limbing, walker::*};

fn setup(w: &mut World) -> (usize, Eye) {
    let mut f = FieldRun::new(w);
    f.first_tools().unwrap();
    f.equip(Item::Axe).unwrap();
    let mut shape = Mesh::default();
    treeparts::record(&mut shape, 0x75a29);
    treeparts::rod(&mut shape, -1, TreeRole::Trunk, -X * 1.5, X * 1.5, 0.135, 0.135, 10, 0x713220, treeparts::Species::Pine);
    for (x, r) in [(-0.85, 0.017), (0., 0.03), (0.85, 0.065)] {
        treeparts::rod(&mut shape, 0, TreeRole::Branch, X * x, X * x + Y * 0.57 + Z * 0.18, r, r * 0.65, 8, 0x713220, treeparts::Species::Pine);
    }
    treeparts::rod(
        &mut shape,
        1,
        TreeRole::Extension,
        -X * 0.85 + Y * 0.57 + Z * 0.18,
        -X * 0.78 + Y * 0.8 + Z * 0.25,
        0.01,
        0.007,
        6,
        0x713220, treeparts::Species::Pine);
    let p = v2(0., 11.5);
    let mut body = Downwood { id: 0x75a29, shape, ..Default::default() };
    body.pose.origin = up(p, w.floor(p) + 0.135);
    assert!(body.wake());
    body.resting = true;
    let index = w.forest.wood.len();
    let mut eye = Eye::at(body.pose.origin - X * 0.85 + Z * 0.79 + Y * 1.445);
    eye.look_at(body.pose.origin - X * 0.85 + Z * 0.18 + Y * 0.48);
    w.forest.wood.push(body);
    w.forest.rebuild(false);
    (index, eye)
}

fn run(w: &mut World, walker: &mut Walker, eye: &mut Eye, interrupt: bool) -> usize {
    let mut strikes = 0;
    w.actions.cues.clear();
    for frame in 0..60 * 60 {
        walker.advance(w, eye, V2::ZERO, false, false, 1. / 60.);
        Actions::update(w, *eye, 1. / 60.);
        if frame == 25 {
            assert!(!w.limbing.as_ref().unwrap().pending());
            Limbing::release(w);
        }
        if w.actions.cues.contains(&Cue::Chop) {
            assert!(walker.crouch > 0.39);
            strikes += 1;
            if interrupt && !w.forest.last.released {
                assert!(w.forest.last.failed > 0 || w.forest.last.removed > 0);
                assert!(Actions::use_(w, *eye));
                assert!(w.limbing.is_none() && w.actions.swing == 0.);
                return strikes;
            }
        }
        w.actions.cues.clear();
        if w.limbing.is_none() {
            break;
        }
    }
    assert!(w.limbing.is_none(), "limbing did not terminate");
    assert!(!interrupt, "missed the partial cut");
    strikes
}

fn settled(w: &mut World, eye: Eye) {
    for _ in 0..360 {
        Actions::update(w, eye, 1. / 60.);
    }
}

fn branch_and_stem() {
    let mut w = Box::new(World::new());
    w.build(None).unwrap();
    let (i, mut eye) = setup(&mut w);
    let mut walker = Walker::default();
    assert!(Actions::equip(&mut w, Item::Count));
    assert!(!Limbing::press(&mut w, eye));
    assert!(Actions::equip(&mut w, Item::Axe));
    assert!(Actions::hint(&w, eye, None).contains("Remove branch"));
    assert!(Limbing::press(&mut w, eye));
    AimCache::draw(&mut w, eye, 0.);
    assert!(w.aim.marks.v.iter().any(|v| v.attrs & 255 == RELEASE_PATCH));
    assert!(w.aim.marks.v.iter().any(|v| v.attrs & 255 == CONTACT_LINE));
    assert!(Limbing::cancel(&mut w));
    assert!(w.forest.wood[i].shape.grids.is_empty());
    assert!(Limbing::press(&mut w, eye));
    let start = w.forest.wood.len();
    assert_eq!(run(&mut w, &mut walker, &mut eye, false), 1);
    let b = &w.forest.wood[i];
    assert!(b.shape.limbs[1].u1 < 0.4);
    assert!(b.shape.limbs[2..].iter().all(|l| l.u1 == 1.));
    assert!(w.forest.wood[start..].iter().any(|b| b.shape.limbs[0].uid == 1));
    settled(&mut w, eye);
    let origin = eye.p;
    eye.look_at(w.forest.wood[i].pose.point(-X * 0.5));
    assert!(Actions::hint(&w, eye, None).contains("Limb tree"));
    assert!(Limbing::press(&mut w, eye));
    assert!(run(&mut w, &mut walker, &mut eye, true) >= 2);
    let partial = w.forest.wood[i].grams;
    let check = &w.forest.wood[i].shape;
    assert!(check.limbs[2].u1 < 0.4 && check.limbs[3].u1 == 1.);
    assert!(check.grids.iter().any(|g| g.uid == 3));
    assert!(distance(eye.p.xz(), origin.xz()) > 0.75);
    settled(&mut w, eye);
    assert_eq!(w.forest.wood[i].grams, partial);
    eye.look_at(w.forest.wood[i].pose.point(X * 0.42));
    assert!(Limbing::press(&mut w, eye));
    assert!(run(&mut w, &mut walker, &mut eye, false) > 0);
    settled(&mut w, eye);
    let trunk = &w.forest.wood[i];
    assert!(trunk.shape.limbs[0].u1 == 1. && trunk.shape.limbs.iter().skip(1).all(|l| l.u1 < 0.4));
    assert!(trunk.grams < partial);
    eye.look_at(trunk.pose.point(X * 0.42));
    assert!(!Limbing::press(&mut w, eye), "short stubs should not prompt another job");
    let branch = w.forest.wood[start].id;
    assert!(w.forest.pick(start as i32, &mut w.survival.inv, None));
    assert!(w.survival.inv.find_id(branch).is_some());
}

fn loose_wood(tap: bool) {
    use hewn::handcraft;
    let mut w = Box::new(World::new());
    w.build(None).unwrap();
    let stock = |item, n: u64| forage::grow(item, 0x53636f72650000 + n, 0, false, true);
    let handle = stock(Item::Stick, 1);
    let rope = workshop::twist(&[stock(Item::Fibre, 2), stock(Item::Fibre, 3)]);
    let tool = (4..24).find_map(|i| handcraft::bind(&handle, &handcraft::preview(&stock(Item::Stone, i), Form::Axe)?, &rope).ok()).unwrap();
    assert!(w.survival.inv.put(tool.clone()));
    assert!(Actions::use_object(&mut w, &tool, Motion::Swing, work::nearest(&tool, tool.grip)));
    let (id, log) = w.survival.nodes.iter().enumerate().find(|(_, n)| n.item() == Item::Log).unwrap();
    let wood = log.objects[0].id;
    let mut eye = w.survival.approach(&w, id as i32);
    eye.look_at(w.survival.focus(id as i32));
    let start = w.forest.wood.len();
    assert!(Limbing::press(&mut w, eye));
    if tap {
        Actions::update(&mut w, eye, 0.1);
        Limbing::release(&mut w);
        assert!(w.limbing.is_none() && w.survival.inv.find_id(wood).is_some());
        assert_eq!(w.forest.wood.len(), start);
        return;
    }
    Actions::update(&mut w, eye, 0.42);
    Walker::default().advance(&mut w, &mut eye, v2(0., 1.), false, false, 1. / 60.);
    assert!(w.limbing.is_none());
    assert_eq!(w.survival.nodes[id].objects[0].id, wood);
    assert_eq!(w.forest.wood.len(), start);
    assert!(Limbing::press(&mut w, eye));
    let hits = run(&mut w, &mut Walker::default(), &mut eye, false);
    assert!(hits >= 2 && w.survival.nodes[id].objects.is_empty());
    assert!(w.survival.inv.find_id(tool.id).unwrap().wear > tool.wear);
    assert!(w.forest.wood.len() > start + 1);
    assert!(w.forest.wood[start].shape.limbs.iter().filter(|l| l.role == TreeRole::Trunk).all(|l| l.u1 == 1.));
    assert_eq!(w.actions.message, "Limbing complete");
    // Reload a real source after promotion into downwood. All the offcuts
    // must survive, and the original inventory node must stay empty.
    let count = w.forest.wood.len();
    let snapshot = hewn::archive::capture(&mut w, eye, 15.).unwrap();
    let mut fresh = Box::new(World::new());
    fresh.build(None).unwrap();
    hewn::archive::resume(&mut fresh, &mut eye, &mut 0., &snapshot).unwrap();
    assert_eq!(fresh.forest.wood.len(), count);
    assert!(fresh.survival.nodes[id].objects.is_empty() && fresh.limbing.is_none());
}
// In the cove the last junction of this pine is behind a low obstacle.
// The player can reach over it with the axe even when unable to step closer.
fn felled_pine() {
    let mut w = Box::new(World::new());
    w.build(None).unwrap();
    let mut f = FieldRun::new(&mut w);
    f.first_tools().unwrap();
    // Loose poles can pin a bough under the stem. Clear them away first.
    for n in &mut f.w.survival.nodes { if n.item() == Item::Log { n.objects.clear(); } }
    Survival::restore_world(f.w);
    let tree = f.fell(true).unwrap();
    let mut eye = f.eye;
    for _ in 0..480 {
        Actions::update(&mut w, eye, 1. / 60.);
    }
    let source = w.forest.trees[tree as usize].shape.tree_id;
    let (index, b) =
        w.forest.wood.iter().enumerate().find(|(_, b)| b.shape.tree_id == source && b.shape.limbs[0].role == TreeRole::Trunk).unwrap();
    let stem = b.shape.limbs[0];
    let aim = b.pose.point(blend(stem.a, stem.b, 0.55));
    let side = unit(cross(Y, b.pose.direction(stem.b - stem.a)));
    let p = aim.xz() + side.xz() * 0.88;
    eye = Eye::at(up(p, w.floor(p) + 1.58));
    eye.look_at(aim);
    let limbs = |m: &Mesh| {
        m.limbs
            .iter()
            .filter(|l| {
                l.role == TreeRole::Branch
                    && l.parent >= 0
                    && m.limbs[l.parent as usize].role == TreeRole::Trunk
                    && distance(l.a, l.b) > 0.25
            })
            .count()
    };
    let before = limbs(&b.shape);
    w.body.start(eye, false);
    assert!(before >= 3 && Limbing::press(&mut w, eye));
    assert!(run(&mut w, &mut Walker::default(), &mut eye, false) >= before);
    assert_eq!(limbs(&w.forest.wood[index].shape), 0);
    // The boughs brush the shins on their way down. That is no injury.
    assert!(w.body.wounds.is_empty() && w.body.blood == 1., "{} wounds from limbing", w.body.wounds.len());
    assert_eq!(w.actions.message, "Limbing complete");
}
/// Throw a round of pine sideways at the chest. Returns the wounds, and the
/// most energy the wood ever had as a share of what it started with.
fn thrown(length: f32, radius: f32, speed: f32, forked: bool) -> (usize, f32) {
    let mut w = Box::new(World::new());
    w.build(None).unwrap();
    let eye = w.camera(0.);
    w.body.start(eye, false);
    let mut shape = Mesh::default();
    treeparts::record(&mut shape, 0x75a30);
    // Meet the body near one end, where a light piece spins up most easily.
    treeparts::rod(&mut shape, -1, TreeRole::Trunk, -X * (length * 0.1), X * (length * 0.9), radius, radius, 10, 0x713220, treeparts::Species::Pine);
    // A shoot at the near end reaches the chest before the stem does.
    if forked { treeparts::rod(&mut shape, 0, TreeRole::Branch, V3::ZERO, Z * 0.2, 0.005, 0.004, 6, 0x713220, treeparts::Species::Pine); }
    let ahead = unit(v3(eye.forward().x, 0., eye.forward().z));
    let mut body = Downwood { id: 0x75a30, shape, ..Default::default() };
    body.pose = Frame { origin: w.body.pose[anatomy::CHEST].origin + ahead * (0.25 + radius + if forked { 0.2 } else { 0. }), x: eye.right(), y: Y, z: cross(eye.right(), Y) };
    assert!(body.wake());
    body.motion.velocity = -ahead * speed;
    // Kinetic and potential, so that falling is not a gain.
    let energy = |b: &Downwood| {
        let m = &b.motion;
        0.5 * (m.mass * length_squared(m.velocity) + dot(m.omega, m.inertia(&b.pose, m.omega)) + m.branches.kinetic_twice()) + m.mass * 9.81 * m.center(&b.pose).y
    };
    let (first, thrown) = (energy(&body), 0.5 * body.motion.mass * speed * speed);
    w.forest.wood.push(body);
    w.forest.rebuild(false);
    let mut most = 0f32;
    for _ in 0..24 {
        w.step(eye, 1. / 120.);
        let b = w.forest.wood.iter().find(|b| b.id == 0x75a30).unwrap();
        most = most.max(1. + (energy(b) - first) / thrown);
    }
    // A section only gains a body of its own once something pushes it.
    assert!(!w.body.physics.segments.is_empty(), "the wood never met the body");
    (w.body.wounds.len(), most)
}
/// Bark is blunt. A twig bounces off without gaining energy, while a heavy
/// trunk still breaks whoever stands under it.
fn blows() {
    let (twig, share) = thrown(0.5, 0.008, 6., false);
    assert!(twig == 0 && share < 1.02, "{twig} wounds, twig kept {share} of its energy");
    let (fork, share) = thrown(0.5, 0.008, 6., true);
    assert!(fork == 0 && share < 1.02, "{fork} wounds, forked twig kept {share} of its energy");
    let (trunk, _) = thrown(3., 0.12, 14., false);
    assert!(trunk > 0, "a falling trunk must still injure");
    println!("  A twig at 6 m/s leaves {twig} wounds and never holds more than {:.0}% of its energy. A trunk at 14 m/s leaves {trunk}.", share * 100.);
}
/// Someone runs at `pace` towards a heavy trunk that comes at `speed`.
/// `gap` lies between the chest and the middle of the trunk at first.
/// Returns the wounds and whether the two met.
fn meeting_at(gap: f32, pace: f32, speed: f32) -> (usize, bool) {
    let mut w = Box::new(World::new());
    w.build(None).unwrap();
    let mut eye = w.camera(0.);
    let ahead = unit(v3(eye.forward().x, 0., eye.forward().z));
    eye.p -= ahead * (pace * 0.35);
    w.body.start(eye, false);
    let mut stride = |w: &mut World| { eye.p += ahead * (pace / 120.); w.step(eye, 1. / 120.); };
    for _ in 0..42 { stride(&mut w); }
    assert!(distance(w.body.drift, ahead * pace) < 0.1, "{:?}", w.body.drift);
    let mut shape = Mesh::default();
    treeparts::record(&mut shape, 0x75a31);
    treeparts::rod(&mut shape, -1, TreeRole::Trunk, -X * 1.5, X * 1.5, 0.12, 0.12, 10, 0x713220, treeparts::Species::Pine);
    let x = cross(ahead, Y);
    let mut body = Downwood { id: 0x75a31, shape, ..Default::default() };
    body.pose = Frame { origin: w.body.pose[anatomy::CHEST].origin + ahead * gap, x, y: Y, z: cross(x, Y) };
    assert!(body.wake());
    body.motion.velocity = -ahead * speed;
    w.forest.wood.push(body);
    w.forest.rebuild(false);
    for _ in 0..24 { stride(&mut w); }
    (w.body.wounds.len(), !w.body.physics.segments.is_empty())
}
fn meeting(pace: f32, speed: f32) -> (usize, bool) { meeting_at(0.4, pace, speed) }
/// Only the closing speed counts, whoever does the moving.
fn closing() {
    // The same trunk, met standing and by someone running with it.
    let (standing, fleeing) = (meeting(0., 10.), meeting(-4., 10.));
    assert!(standing.0 > 0 && fleeing == (0, true), "{standing:?} standing, {fleeing:?} running away");
    // A slower one, met standing and by someone running into it.
    let (standing, charging) = (meeting(0., 6.), meeting(4., 6.));
    assert!(standing == (0, true) && charging.0 > 0, "{standing:?} standing, {charging:?} running into it");
    // Already touching, so that only the matching speeds prevent a blow.
    assert!(meeting_at(0.2, 0., 4.).1 && !meeting_at(0.2, -4., 4.).1, "wood that keeps pace with a runner strikes no blow");
    assert_eq!(meeting(4., 0.2), (0, true), "slow wood pushes back at a runner without a wound");
    println!("  A trunk at 6 m/s bruises someone standing and leaves {} wounds on someone running into it.", charging.0);
}
fn main() {
    blows();
    closing();
    felled_pine();
    branch_and_stem();
    loose_wood(true);
    loose_wood(false);
    println!("Limbing checked branch selection, trunk traversal, interrupted cuts, pickup, hand-bound axe and loose wood.");
}
