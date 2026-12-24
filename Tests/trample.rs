use hewn::archive::Archive;
use hewn::walker::*;
use hewn::world::shaping::Frame;

/// A level test patch well outside the original garden. Root positions
/// and blade widths are fixed so that grazes and misses are unambiguous.
const SITE: V2 = v2(-11., 8.);
const WIDE: f32 = 0.016;
fn shoot(w: &mut World, x: f32, z: f32, width: f32) -> i32 {
    let m = &mut w.meadow;
    assert!(m.plant(&w.bed, SITE + v2(x, z), V2::ZERO, v2(width, 0.), 0.314, 0x9fbe51));
    m.stems.last_mut().unwrap().bend = 0.;
    m.stems.len() as i32 - 1
}
fn grass(w: &World, id: i32) -> GrassRibbon { w.meadow.ribbon(&w.bed, id) }
fn bent(w: &World, id: i32) -> bool { w.meadow.pose(id).bent() }
fn record(w: &World, id: i32) -> &GrassBend { &w.meadow.flex.records[w.meadow.flex.slot[id as usize] as usize] }
fn rest(w: &mut World, seconds: f64) { w.meadow.advance_bed(&w.bed, Eye::default(), seconds); }
fn live(w: &mut World, seconds: f64) { Meadow::advance(w, Eye::default(), seconds); }
fn length_kept(w: &World, id: i32) {
    let ribbon = grass(w, id);
    for k in 0..3 {
        let before = length(w.meadow.stems[id as usize].segment(k));
        assert!((before - distance(ribbon.p[k], ribbon.p[k + 1])).abs() < 0.000003);
    }
}
fn reload(w: &mut World) {
    let mut before = Archive::writer();
    before.meadow(w).unwrap();
    let m = &mut w.meadow;
    let mass = m.total();
    m.flex.records.clear();
    m.contact = GrassContact::default();
    m.cuts = 0;
    m.airborne.clear();
    m.settled.clear();
    m.outside.clear();
    m.retained.fill(1.);
    Archive::reader(&before.out).meadow(w).unwrap();
    assert!(w.meadow.conserved() && w.meadow.total() == mass);
    let mut after = Archive::writer();
    after.meadow(w).unwrap();
    assert!(before.out == after.out);
}

fn footsteps(w: &mut World) {
    let (heel, toe) = (shoot(w, 0., -0.038, WIDE), shoot(w, 0., 0.11, WIDE));
    let clear = shoot(w, 0.092, 0.01, WIDE);
    let mass = w.meadow.total();
    w.meadow.footprint(&w.bed, SITE, v2(0., 1.), 0.7, 0., 0., 0.);
    assert!(bent(w, heel) && bent(w, toe) && !bent(w, clear));
    assert!(grass(w, toe).p[3].y < 0.012);
    length_kept(w, toe);
    rest(w, 0.6);
    reload(w);
    rest(w, 6.);
    assert!(!bent(w, toe) && !bent(w, heel) && w.meadow.flex.records.is_empty());
    w.meadow.footprint(&w.bed, SITE, v2(0., 1.), 4.1, 3.1, 0., 0.);
    rest(w, 8.);
    let pressed = record(w, heel);
    assert!(pressed.quiet && length(pressed.set[0]) > 0.01);
    let height = grass(w, heel).p[3].y;
    assert!(height > 0.012 && height < 0.305);
    length_kept(w, heel);
    reload(w);
    assert!(w.meadow.cuts == 0 && w.meadow.total() == mass && w.meadow.conserved());
    println!("  Footprints recover after a light step, hard landing leaves {:.1} mm of set", (0.306 - height) * 1000.);
}

fn pole(id: u64, origin: V3, half: f32, radius: f32, sides: i32, color: C) -> Downwood {
    let mut body = Downwood { id, resting: true, ..Default::default() };
    body.pose.origin = origin;
    treeparts::record(&mut body.shape, id);
    treeparts::rod(&mut body.shape, -1, TreeRole::Trunk, v3(-half, 0., 0.), v3(half, 0., 0.), radius, radius, sides, color, treeparts::Species::Pine);
    body
}
/// Two coincident faces press in opposite directions. The last face
/// wins an exact tie, even within a run or across several grid cells.
fn dense_contacts(w: &mut World) {
    fn press(w: &mut World, half: f32, duplicates: usize, velocity: f32) -> Vec<GrassPose> {
        w.meadow = Meadow::default();
        w.forest.wood.clear();
        for x in -10..=10 { for z in -10..=10 { shoot(w, x as f32 * 0.006, z as f32 * 0.006, 0.002); } }
        for (id, count, speed) in [(1, duplicates, -velocity), (2, 1, velocity)] {
            if count == 0 { continue; }
            let mut p = pole(id, up(SITE, 0.126), half, 0.02, 8, 0x73542b);
            p.resting = false;
            p.motion.velocity = X * speed;
            p.grams = 220;
            p.shape.v.clear();
            for _ in 0..count {
                p.shape.quad(v3(-half, 0., -half), v3(-half, 0., half), v3(half, 0., half), v3(half, 0., -half), 0x73542b, TIMBER);
            }
            p.shape.limbs[0].count = p.shape.v.len() as u32;
            w.forest.wood.push(p);
        }
        w.forest.rebuild(false);
        live(w, 1. / 60.);
        assert_eq!(w.meadow.flex.records.len(), w.meadow.stems.len());
        (0..w.meadow.stems.len() as i32).map(|id| w.meadow.pose(id)).collect()
    }
    for half in [0.08, 0.3] {
        let reference = press(w, half, 0, 1.);
        assert_ne!(reference, press(w, half, 0, -1.));
        // 71 duplicates and the winner fill six 24-face runs. Larger
        // meshes also exercise parallel queries and their ordered merge.
        assert_eq!(reference, press(w, half, 71, 1.));
        assert_eq!(reference, press(w, half, 80, 1.));
    }
    w.forest.wood.clear();
    w.forest.rebuild(false);
}
/// Moving trunks visit overlapping bins once and in planting-bin order,
/// even when the bodies are spread across opposite sides of the field.
fn distant_trunks(w: &mut World) {
    w.meadow = Meadow::default();
    let z = 0.4;
    let right = shoot(w, 22., z, WIDE);
    let middle = shoot(w, 11., z, WIDE);
    let left = shoot(w, 0., z, WIDE);
    for (id, x) in [(1, 22.), (2, 0.), (3, 0.1)] {
        let mut body = pole(id, up(SITE + v2(x, z), 0.126), 0.33, 0.035, 8, 0x73542b);
        body.resting = false;
        body.grams = 260;
        w.forest.wood.push(body);
    }
    w.forest.rebuild(false);
    live(w, 1. / 60.);
    assert!(bent(w, left) && !bent(w, middle) && bent(w, right));
    let order: Vec<_> = w.meadow.flex.records.iter().map(|b| b.id).collect();
    assert_eq!(order, [left, right]);
    w.forest.wood.clear();
    w.forest.rebuild(false);
}
/// The narrow ledge of this single spray and the main shaft have different
/// stiffnesses. The space between them must remain entirely untouched.
fn timber(w: &mut World) {
    w.meadow = Meadow::default();
    const ID: u64 = 75301;
    let mut body = pole(ID, up(SITE, 0.097), 0.53, 0.096, 8, 0x87462d);
    let first = body.shape.v.len();
    body.shape.tri(v3(-0.4, 0., 0.), v3(-0.17, 0., 0.44), v3(-0.39, 0., 0.43), 0xcc883b, LEAF);
    treeparts::foliage(&mut body.shape, 0, v3(-0.4, 0., 0.), first);
    body.grams = Downwood::weigh(&body.shape);
    w.forest.wood.push(body);
    w.forest.rebuild(false);
    let (trunk, gap) = (shoot(w, 0.061, 0., 0.007), shoot(w, 0.053, 0.284, WIDE));
    let (spray, near) = (shoot(w, -0.31, 0.33, WIDE), shoot(w, 0.061, 0.124, WIDE));
    let second = shoot(w, 0.061, 1., 0.007);
    let mass = w.meadow.total();
    live(w, 1. / 60.);
    assert!(bent(w, trunk) && bent(w, spray));
    assert!(!bent(w, near) && !bent(w, gap) && !bent(w, second));
    assert!(grass(w, trunk).p[3].y < 0.015);
    assert!(grass(w, spray).p[3].y > grass(w, trunk).p[3].y);
    length_kept(w, trunk);
    reload(w);
    live(w, 3.);
    assert!(record(w, trunk).pin == ID);
    w.forest.wood[0].pose.origin.z += 1.;
    w.forest.rebuild(false);
    live(w, 1. / 60.);
    assert!(bent(w, second) && record(w, trunk).pin == 0);
    live(w, 6.);
    assert!(!bent(w, trunk) && !bent(w, spray));
    assert!(record(w, second).pin == ID);
    // Remove the lower of two overlapping constraints. The blade can
    // rise only until it reaches the upper pole, even across a reload.
    let mut upper = pole(75302, up(SITE + v2(0., 1.), 0.288), 0.44, 0.095, 8, 0x643121);
    upper.grams = Downwood::weigh(&upper.shape);
    w.forest.wood.push(upper);
    w.forest.rebuild(false);
    live(w, 1. / 60.);
    assert!(record(w, second).pin == ID);
    w.forest.wood.remove(0);
    w.forest.rebuild(false);
    live(w, 1. / 60.);
    reload(w);
    live(w, 1. / 60.);
    assert!(record(w, second).pin == 75302);
    let tip = grass(w, second).p[3].y;
    assert!(tip > 0.09 && tip < 0.2);
    w.forest.wood.clear();
    w.forest.rebuild(false);
    live(w, 7.);
    assert!(w.meadow.flex.records.is_empty() && w.meadow.total() == mass && w.meadow.cuts == 0);
    println!("  Trunk, air gap and leaf contacts persist across reload and release on lifting");
}
fn sever(w: &mut World) {
    w.meadow = Meadow::default();
    let (down, upward) = (shoot(w, -0.117, 0.03, WIDE), shoot(w, 0.11, 0.03, WIDE));
    let all = w.meadow.total();
    w.meadow.footprint(&w.bed, SITE + v2(-0.117, 0.03), v2(0., 1.), 0.4, 0., 0., 0.);
    w.meadow.mower.equipped = true;
    w.meadow.mower.powered = true;
    w.meadow.mower.speed = Mower::SPEED;
    let e = Eye { p: up(SITE + v2(0., 1.21), 1.58), ..Default::default() };
    w.meadow.advance_bed(&w.bed, e, 0.13);
    let m = &mut w.meadow;
    assert!(m.cuts == 1 && m.retained[down as usize] == 1. && m.retained[upward as usize] < 0.5);
    m.mower.equipped = false;
    m.mower.powered = false;
    let original = m.ribbon(&w.bed, down);
    m.sever(down, 0.21, original.at(0.21), original.p[3], v3(0.117, 0.532, 0.198));
    let clipping = m.airborne.last().unwrap();
    let piece = ClippedRibbon::new(&m.stems[down as usize], clipping);
    assert!(piece.count == 4 && clipping.source == down && clipping.pose.bent());
    for k in 0..piece.count {
        assert!(distance(piece.p[k], original.at(piece.t[k])) < 0.000005);
        assert!(distance(piece.edge[k], original.width(piece.t[k])) < 0.000005);
    }
    reload(w);
    rest(w, 1.);
    let m = &w.meadow;
    assert!(m.airborne.is_empty() && m.settled.len() == 2 && m.total() == all && m.conserved());
    let c = m.settled.iter().find(|c| c.source == down).unwrap();
    let landed = ClippedRibbon::new(&m.stems[down as usize], c);
    for i in 1..landed.count {
        assert!((distance(landed.p[i], landed.p[i - 1]) - distance(piece.p[i], piece.p[i - 1])).abs() < 0.00001);
    }
    reload(w);
    println!("  Physical mower clears a flattened blade, detachment retains the original three spans");
}
fn walker(w: &mut World) {
    w.meadow = Meadow::default();
    for x in -5..=5 { for z in -26..=4 { shoot(w, x as f32 * 0.035, z as f32 * 0.044, WIDE); } }
    let mass = w.meadow.total();
    let mut walker = Walker::default();
    let mut e = Eye { p: up(SITE, 1.58), ..Default::default() };
    walker.jump(w);
    walker.advance(w, &mut e, V2::ZERO, false, false, 0.32);
    assert!(walker.airborne && w.meadow.flex.records.is_empty());
    walker.advance(w, &mut e, V2::ZERO, false, false, 0.38);
    assert!(!walker.airborne && !w.meadow.flex.records.is_empty());
    let count = w.meadow.flex.records.len();
    walker.advance(w, &mut e, v2(0., 1.), false, false, 0.44);
    let m = &w.meadow;
    assert!(!walker.right_foot && m.flex.records.len() > count);
    assert!(m.conserved() && m.total() == mass);
    println!("  Jump and alternating footfall load {} actual blades", m.flex.records.len());
}
fn tool(w: &mut World) {
    w.meadow = Meadow::default();
    let (first, second) = (shoot(w, 0., -0.035, WIDE) as usize, shoot(w, 0., 0.035, WIDE) as usize);
    let miss = shoot(w, 0.042, -0.035, WIDE) as usize;
    let mass = w.meadow.total();
    let mut edge = StoneEdge::default();
    edge.samples.push(Default::default());
    let middle = grass(w, first as i32).at(0.5).y;
    let from = Frame { origin: up(SITE - v2(0., 0.080), middle), x: Z, y: Y, z: -X };
    let to = Frame { origin: from.origin + Z * 0.16, ..from };
    let m = &mut w.meadow;
    m.slice(&w.bed, &edge, &from, &to, 0.5, 1.);
    assert!(m.cuts == 0);
    m.slice(&w.bed, &edge, &from, &to, 0.01, 0.5);
    assert!(m.cuts == 1 && m.retained[second] == 1. && m.retained[miss] == 1.);
    assert!((m.retained[first] - 0.5).abs() < 0.00005);
    m.slice(&w.bed, &edge, &from, &to, 0.01, 1.);
    assert!(m.cuts == 2 && m.retained[miss] == 1.);
    assert!(m.conserved() && m.total() == mass);
    reload(w);
    println!("  Edge sample stops against an obstruction and leaves the farther shoot intact");
}
fn main() {
    let mut w = Box::new(World::default());
    w.bed.create(&Landscape::default(), BedStyle::Joined, None);
    for c in w.bed.cells.iter_mut() { c.base = 0.; }
    for r in w.bed.rims.iter_mut() { r.y = 0.; }
    footsteps(&mut w);
    dense_contacts(&mut w);
    distant_trunks(&mut w);
    timber(&mut w);
    sever(&mut w);
    walker(&mut w);
    tool(&mut w);
}
