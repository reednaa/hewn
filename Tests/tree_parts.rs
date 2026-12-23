use hewn::artifact::*;
use hewn::mill::*;
use hewn::tarn::*;
use std::collections::HashMap;
use treeparts as tp;

#[track_caller] fn close(a: V3, b: V3) { assert!(distance(a, b) < 0.00001); }

/// The surface of every unstruck limb must be present exactly once, on
/// the side its attachment belongs to. Tips can hang back past the cut.
fn ownership(tree: &Mesh, hit: tp::Cut, low: &Mesh, high: &Mesh) {
    assert!(tp::valid(low) && tp::valid(high));
    assert!(low.tree_id == tree.tree_id && high.tree_id == tree.tree_id);
    let (a, b, whole) = (tp::frame(low), tp::frame(high), tp::frame(tree));
    assert!(a.grams + b.grams == whole.grams);
    assert!((a.size.volume + b.size.volume - whole.size.volume).abs() < 0.00001);
    let mut counts = vec![0; tree.limbs.len()];
    for (piece, is_high) in [(low, false), (high, true)] {
        for l in &piece.limbs {
            let original = &tree.limbs[l.uid as usize];
            counts[l.uid as usize] += 1;
            let faces = &piece.v[l.first as usize..(l.first + l.count) as usize];
            if l.uid as i32 != hit.limb {
                let mut ancestor = l.uid as i32;
                while ancestor >= 0 && tree.limbs[ancestor as usize].parent != hit.limb { ancestor = tree.limbs[ancestor as usize].parent; }
                let follows = ancestor >= 0 && (hit.along == 0. || tree.limbs[ancestor as usize].attach > hit.along);
                assert!(follows == is_high);
                assert!(l.count == original.count && l.grams == original.grams);
                assert!(vertex_bytes(&tree.v[original.first as usize..(original.first + l.count) as usize]) == vertex_bytes(faces));
                continue;
            }
            // Integrate only triangles on the new end. Its winding must face
            // outward and its area must match the original polygonal taper.
            let mut area = 0.;
            for t in faces.chunks_exact(3) {
                let (p, q, r) = (t[0].pos(), t[1].pos(), t[2].pos());
                let n = cross(q - p, r - p);
                assert!(length_squared(n) > 1.0e-26);
                if [p, q, r].iter().any(|&x| dot(x - hit.p, hit.axis).abs() >= 0.000012) { continue; }
                assert!(dot(n, hit.axis) * if is_high { -1. } else { 1. } > 0.);
                area += 0.5 * length(n);
            }
            let expected = 0.5 * l.sides as f32 * (TAU / l.sides as f32).sin() * sq(hit.radius);
            assert!((area - expected).abs() < 0.002 * expected);
        }
    }
    for (i, &n) in counts.iter().enumerate() { assert!(n == 1 + (i as i32 == hit.limb && hit.along > 0.) as i32); }
}

fn species() -> i32 {
    let mut checked = 0;
    for k in 0..8 {
        let mut tree = Mesh::default();
        tp::record(&mut tree, specimen_id(0x360000, k as u32));
        let mut r = RNG::new(807 + k as u32);
        let base = v3(13.43, 2.015, 9.67);
        match k {
            0..3 => pine(&mut tree, &mut r, base, 7.42, 0x36774a, k),
            3..6 => maple(&mut tree, &mut r, base, 9.23, 0xff87a2, k - 3),
            _ => fir(&mut tree, &mut r, base, 5.36, 0x244854, k - 6),
        }
        assert!(tp::valid(&tree));
        let lower = &tree.limbs[0];
        let minimum = (base.y + 0.36 - lower.a.y) / (lower.b.y - lower.a.y);
        let (mut stump, mut body) = (tree.clone(), Mesh::default());
        assert!(tp::split(&mut stump, tp::cut_at(&tree, 0, minimum), &mut body));
        assert!(body.limbs.iter().all(|l| l.role != TreeRole::Root));
        for (i, l) in tree.limbs.iter().enumerate() {
            assert!(!tp::locate(&tree, l.b, l.first as i32).valid());
            for t in [0.52, 0.] {
                let cut = tp::cut_at(&tree, i as i32, t);
                if !cut.valid() {
                    assert!(l.role == TreeRole::Foliage || l.role == TreeRole::Trunk || l.grams < 2);
                    continue;
                }
                assert!(tp::locate(&tree, cut.p, l.first as i32).limb == i as i32);
                let (mut low, mut high) = (tree.clone(), Mesh::default());
                assert!(tp::split(&mut low, cut, &mut high));
                ownership(&tree, cut, &low, &high);
                checked += 1;
            }
        }
    }
    checked
}

/// A severed branch has a real bend and a leaf spray growing back past
/// the trunk cut. Repose all original vertices through its inventory frame.
fn branch() {
    let mut tree = Mesh::default();
    tp::record(&mut tree, 41);
    let p = v3(1.4, 2.2, 3.4);
    let (elbow, q) = (p + X * 0.12 + Z * 0.56, p + Z * 1.12);
    let trunk = tp::rod(&mut tree, -1, TreeRole::Trunk, p - Y, p + Y, 0.13, 0.09, 7, 0x654332, tp::Species::Pine);
    let bough = tp::rod(&mut tree, trunk, TreeRole::Branch, p, elbow, 0.036, 0.026, 5, 0x927335, tp::Species::Pine);
    let shoot = tp::rod(&mut tree, bough, TreeRole::Extension, elbow, q, 0.026, 0.012, 5, 0x957135, tp::Species::Pine);
    let first = tree.v.len();
    tree.sprig(q, Y * 0.32, X * 0.13, Z, 0x338c25, wind(LEAF, 0.68));
    tp::foliage(&mut tree, shoot, q, first);
    let (mut low, mut high, mut stick) = (tree.clone(), Mesh::default(), Mesh::default());
    let cut = tp::cut_at(&tree, 0, 0.43);
    assert!(tp::split(&mut low, cut, &mut high));
    ownership(&tree, cut, &low, &high);
    assert!(low.limbs.len() == 1 && high.limbs.len() == 4);
    let cut = tp::cut_at(&high, 1, 0.);
    assert!(tp::split(&mut high, cut, &mut stick));
    let a = tp::to_artifact(&stick, 57).unwrap();
    let f = tp::frame(&stick);
    assert!(valid_artifact(&a) && a.id == 57 && a.item == Item::Stick);
    assert!(a.shape.tree_id == tree.tree_id && a.shape.limbs.len() == 3);
    assert!(a.grams == f.grams && a.shape.v.len() == stick.v.len());
    assert!((a.length - 1.12).abs() < 0.00001 && (a.curve.abs() - 0.12).abs() < 0.00001);
    assert!((a.diameter - 0.052).abs() < 0.00001);
    close(a.shape.limbs[0].a, -Y * 0.56);
    close(a.shape.limbs[1].b, Y * 0.56);
    for (v, local) in stick.v.iter().zip(&a.shape.v) {
        close(f.world(local.pos()), v.pos());
        assert!(local.attrs == v.attrs && local.albedo == v.albedo);
    }
    let (mut rested, mut tip) = (a.shape.clone(), Mesh::default());
    let cut = tp::cut_at(&rested, 1, 0.45);
    assert!(tp::split(&mut rested, cut, &mut tip));
    assert!(tp::frame(&rested).grams + tp::frame(&tip).grams == a.grams);
}

fn watertight(m: &Mesh) {
    let mut edges = HashMap::new();
    for t in m.v.chunks_exact(3) {
        for j in 0..3 {
            // Adding zero gives both signs of zero one key.
            let key = |v: &Vertex| [v.x, v.y, v.z].map(|x| (x + 0.).to_bits());
            let (p, q) = (key(&t[j]), key(&t[(j + 1) % 3]));
            assert!(p != q);
            *edges.entry((p.min(q), p.max(q))).or_insert(0) += 1;
        }
    }
    assert!(edges.values().all(|&n| n == 2));
}

fn repeated() {
    let mut m = Mesh::default();
    tp::record(&mut m, 1702);
    tp::rod(&mut m, -1, TreeRole::Trunk, v3(9., 2., 3.), v3(10., 8., 4.), 0.21, 0.053, 7, 0x796643, tp::Species::Pine);
    for i in 0..114 {
        let hit = tp::cut_at(&m, 0, 1. / (115 - i) as f32);
        let before = m.limbs[0];
        let mut end = Mesh::default();
        assert!(tp::split(&mut m, hit, &mut end));
        let (a, b) = (&m.limbs[0], &end.limbs[0]);
        assert!(a.grams + b.grams == before.grams && a.u0 == before.u0 && b.u1 == before.u1 && a.u1 == b.u0);
        assert!(a.count <= 3 * 168 && b.count <= 3 * 168);
        if i > 0 { watertight(&m); }
        watertight(&end);
        m = end;
    }
    let hit = tp::cut_at(&m, 0, 0.5);
    // The two halves of a cut can no longer be the same mesh. That is
    // a compile error rather than a refusal here.
    let mut other = m.clone();
    assert!(!tp::split(&mut m, hit, &mut other));
    assert!(!tp::cut_at(&m, 0, 1.).valid());
    assert!(!tp::cut_at(&m, 0, f32::NAN).valid());
    assert!(vertex_bytes(&m.v) == vertex_bytes(&other.v));
    other.limbs[0].faces = 33;
    assert!(!tp::valid(&other));
    other = m.clone();
    other.limbs[0].parent = 0;
    assert!(!tp::valid(&other));
    other = m;
    other.limbs[0].count += 3;
    assert!(!tp::valid(&other));
}

fn main() {
    let n = species();
    branch();
    repeated();
    println!("Trees passed {n} individual cuts, branch pose and 114 successive sealed cuts.");
}
