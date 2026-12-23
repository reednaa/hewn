use hewn::foliage_contact::*;
use hewn::plants::*;
use hewn::shaping::shaping::Frame;

const DT: f32 = 1. / 120.;
#[derive(Default)]
struct Slope { stone_contact: StoneContact }
impl TimberWorld for Slope {
    fn ground(&self, x: f32, z: f32) -> f32 { 0.12 * x + 0.04 * z }
    fn stone_contact(&self) -> Option<&StoneContact> { Some(&self.stone_contact) }
}

fn energy(b: &TimberDynamics, f: &Frame) -> f32 { 0.5 * (b.mass * length_squared(b.velocity) + dot(b.omega, b.inertia(f, b.omega))) }
fn display(leaves: &FoliageContact, m: &Mesh, pose: &Frame) -> Mesh {
    let mut g = Mesh::default();
    leaves.submit(&mut g, m, pose, None);
    g
}

fn shoot(radius: f32) -> Mesh {
    let mut shape = Mesh::default();
    treeparts::record(&mut shape, 991);
    let (root, butt) = (v3(0., 0.49, 0.), v3(-0.6, 0.49, 0.));
    let woody = treeparts::rod(&mut shape, -1, TreeRole::Branch, butt, root, 0.034, radius, 6, 0x664422, treeparts::Species::Pine);
    let first = shape.v.len();
    let attrs = wind(LEAF, 0.55);
    let (left, right, tip) = (v3(0.33, 0.22, -0.14), v3(0.33, 0.22, 0.14), v3(0.69, 0.021, 0.01));
    shape.tri(root, left, right, 0x678e22, attrs);
    shape.tri(right, left, tip, 0x788f24, attrs);
    treeparts::foliage(&mut shape, woody, root, first);
    assert!(treeparts::valid(&shape));
    shape
}
fn fitted(m: &Mesh) -> (FoliageContact, TimberDynamics) {
    let (mut leaves, mut body) = (FoliageContact::default(), TimberDynamics::default());
    assert!(leaves.fit(m) && body.fit(m, 0));
    (leaves, body)
}

fn impulse() {
    let w = Slope::default();
    let frame = Frame::default();
    for speed in [0.02, 10.] {
        for radius in [0.0018, 0.023] {
            let m = shoot(radius);
            let rest = m.v.clone();
            let (mut leaves, mut body) = fitted(&m);
            assert!(leaves.points.len() == 4);
            body.velocity = -Y * speed;
            let before = energy(&body, &frame);
            leaves.step(&w, &m, &frame, &mut body, DT, false, None);
            assert!(energy(&body, &frame) <= before + 0.000001);
            println!("  speed {speed:.2} neck {radius:.4} load {:.4}", leaves.overload);
            if radius < 0.002 && speed > 1. { assert!(leaves.torn == 1 && leaves.overload > 1. && length(leaves.tear_impulse) > 0.); }
            else { assert!(leaves.torn < 0 && leaves.overload < 1.); }
            let visible = display(&leaves, &m, &frame);
            let l = m.limbs.last().unwrap();
            let shown = &visible.v[l.first as usize..];
            assert!(visible.v.len() == m.v.len() && l.grams > 0);
            assert!(distance(shown[0].pos(), l.a) < 0.00001);
            assert!(shown[1].pos() == shown[4].pos());
            assert!(shown[2].pos() == shown[3].pos());
            let cut = leaves.portion(&m, 1);
            assert!(cut.v.len() == l.count as usize && cut.limbs.is_empty() && cut.tree_id == 0);
            for (j, c) in cut.v.iter().enumerate() {
                let (v, own) = (&shown[j], &m.v[l.first as usize + j]);
                assert!(v.y >= wood_support(&w, v.x, v.z) - 0.00001);
                assert!(v.pos() == c.pos());
                assert!(v.albedo == own.albedo && v.attrs == LEAF);
                assert!(c.attrs == own.attrs);
            }
            assert!(vertex_bytes(&rest) == vertex_bytes(&m.v));
        }
    }
}

fn airborne() {
    let w = Slope::default();
    let m = shoot(0.015);
    let (mut solver, mut body) = fitted(&m);
    let pose = Frame { origin: Y * 6., x: Z, y: Y, z: -X };
    body.velocity = v3(1., -7., 2.);
    let initial = energy(&body, &pose);
    for _ in 0..10 { solver.step(&w, &m, &pose, &mut body, DT, false, None); }
    assert!(energy(&body, &pose) < initial && solver.torn < 0);
    let bend = length(solver.points.last().unwrap().shift);
    assert!(bend > 0.001);
    let mut restored = FoliageContact::default();
    assert!(restored.fit(&m) && restored.points.len() == solver.points.len());
    restored.points = solver.points.clone();
    (body.velocity, body.omega) = (V3::ZERO, V3::ZERO);
    let mut second = body.clone();
    for _ in 0..120 {
        solver.step(&w, &m, &pose, &mut body, DT, false, None);
        restored.step(&w, &m, &pose, &mut second, DT, false, None);
    }
    assert!(length(solver.points.last().unwrap().shift) < bend * 0.01);
    assert!(vertex_bytes(&display(&solver, &m, &pose).v) == vertex_bytes(&display(&restored, &m, &pose).v));
}

/// The rock lies strictly inside a face. Its peak reaches above the sheet,
/// while all three leaf corners clear it on their original courses.
fn interior() {
    let mut w = Slope::default();
    let m = shoot(0.019);
    let mut rock = Mesh::default();
    rock.block(v3(0.49, 0.26, 0.), v3(0.026, 0.055, 0.028), 0x8899aa, STONE);
    w.stone_contact.build(&rock);
    let (mut solver, mut body) = fitted(&m);
    let pose = Frame { origin: Y * 0.075, ..Default::default() };
    let gap = |display: &Mesh| {
        let mut h = StoneOverlap::default();
        let [a, b, c] = display.v.last_chunk().unwrap();
        w.stone_contact.intersect(&w, a.pos(), b.pos(), c.pos(), &mut h);
        h.gap
    };
    let start = display(&solver, &m, &pose);
    for v in &start.v { assert!(v.y > wood_support(&w, v.x, v.z)); }
    assert!(gap(&start) < -0.03);
    solver.step(&w, &m, &pose, &mut body, DT, true, None);
    assert!(gap(&display(&solver, &m, &pose)) >= -0.0001 && solver.torn < 0);
}

fn crown() {
    let mut rng = RNG::new(93782);
    let mut tree = Mesh::default();
    treeparts::record(&mut tree, 551);
    pine(&mut tree, &mut rng, V3::ZERO, 4.65, 0x779944, 2);
    let mut section = Mesh::default();
    let cut = treeparts::cut_at(&tree, 0, 0.56);
    assert!(treeparts::split(&mut tree, cut, &mut section));
    let w = Slope::default();
    let (mut leaves, mut motion) = fitted(&section);
    let mut pose = Frame { origin: Y * 2.12, x: X, y: Z, z: -Y };
    let saved = section.v.clone();
    let mut settled = false;
    for _ in 0..1200 {
        if settled { break; }
        settled = motion.step(&w, &mut pose, DT, None, None, &[], &mut ());
        leaves.step(&w, &section, &pose, &mut motion, DT, settled, None);
    }
    assert!(settled);
    let draw = display(&leaves, &section, &pose);
    assert!(draw.v.len() == section.v.len() && treeparts::valid(&section));
    assert!(vertex_bytes(&section.v) == vertex_bytes(&saved));
    let mut bent = 0;
    for l in &section.limbs {
        for k in l.first as usize..(l.first + l.count) as usize {
            let now = draw.v[k].pos();
            let previous = pose.point(section.v[k].pos());
            if l.role != TreeRole::Foliage { assert!(distance(now, previous) < 0.00001); continue; }
            assert!(treeparts::finite(now) && now.y >= wood_support(&w, now.x, now.z) - 0.0001);
            assert!(draw.v[k].attrs == LEAF && draw.v[k].albedo == section.v[k].albedo);
            bent += (distance(now, previous) > 0.01) as i32;
        }
    }
    assert!(bent > 0);
    // Another real cut shifts every downstream vertex range. Its previous
    // deformation must follow each surviving shoot through the refit.
    let mut offcut = Mesh::default();
    let cut = treeparts::cut_at(&section, 0, 0.25);
    assert!(treeparts::split(&mut section, cut, &mut offcut));
    assert!(leaves.fit(&offcut));
    let result = display(&leaves, &offcut, &pose);
    assert!(!leaves.points.is_empty());
    let tail = &draw.v[draw.v.len() - offcut.v.len()..];
    for l in offcut.limbs.iter().filter(|l| l.role == TreeRole::Foliage) {
        let range = l.first as usize..(l.first + l.count) as usize;
        assert!(vertex_bytes(&result.v[range.clone()]) == vertex_bytes(&tail[range]));
    }
}

fn main() {
    impulse();
    airborne();
    interior();
    crown();
}
