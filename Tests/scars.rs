//! What wood remembers of the branches it lost.
use hewn::grain::Stock;
use hewn::scars;
use hewn::walker::*;
use hewn::{growth, archive::Archive};

fn tree(seed: u32, species: treeparts::Species) -> Mesh {
    let mut m = Mesh { tree_id: 77, ..Default::default() };
    growth::plant(&mut m, hewn::world_generator::WorldSpec::REVISION, species, &mut RNG::new(seed), V3::ZERO, 6.8, 0x36774a, 2);
    m
}
fn bough(m: &Mesh) -> usize {
    m.limbs.iter().position(|l| l.role == TreeRole::Branch && l.r0 > 0.012 && m.limbs[l.parent as usize].role == TreeRole::Trunk).unwrap()
}
/// Where a scar is now, in the frame of the mesh that carries it.
fn place(m: &Mesh, s: &Scar) -> V3 {
    let l = m.limbs.iter().find(|l| l.uid == s.limb).expect("a scar stays with its limb");
    Stock::of(m, l).unwrap().point(s.p)
}

fn one_cut_one_scar() {
    for species in [treeparts::Species::Pine, treeparts::Species::Maple, treeparts::Species::Fir] {
        let whole = tree(5, species);
        let mass = treeparts::milligrams(&whole);
        for along in [0., 0.3] {
            let mut m = whole.clone();
            let j = bough(&m);
            let l = m.limbs[j];
            let mut branch = Mesh::default();
            let cut = treeparts::cut_at(&m, j as i32, along);
            assert!(treeparts::split(&mut m, cut, &mut branch));
            assert_eq!((m.scars.len(), branch.scars.len()), (1, 1), "{species:?}");
            assert_eq!(m.scars[0].end, along > 0.);
            assert!(branch.scars[0].end);
            assert_eq!(treeparts::milligrams(&m) + treeparts::milligrams(&branch), mass);
            let at = place(&m, &m.scars[0]);
            if along > 0. { assert!(distance(at, cut.p) < 0.01); } else {
                // A flush wound lies on the bark, on the branch's own side.
                let stem = &m.limbs[l.parent as usize];
                let t = saturate(treeparts::projection(stem, at));
                let out = at - blend(stem.a, stem.b, t);
                let radius = blend(stem.r0, stem.r1, t);
                assert!((length(out) - radius).abs() < 0.02 && dot(out, l.b - l.a) > 0., "{} {radius}", length(out));
            }
            // It is drawn, close to where it is.
            let mut drawn = Mesh::default();
            scars::dress(&m, 1, &mut drawn, |_, p| p, |_, n| n);
            assert!(!drawn.v.is_empty() && drawn.v.iter().all(|v| v.attrs & 255 == WOUND));
        }
    }
}

fn stays_in_place() {
    let mut m = tree(9, treeparts::Species::Pine);
    let j = bough(&m);
    let cut = treeparts::cut_at(&m, j as i32, 0.);
    assert!(treeparts::split(&mut m, cut, &mut Mesh::default()));
    scars::settle(&mut m, 40, true);
    let (scar, before) = (m.scars[0], place(&m, &m.scars[0]));
    // Fell the tree below the wound. Only the log has it.
    let trunk = m.limbs.iter().position(|l| l.uid == scar.limb).unwrap();
    let below = saturate(treeparts::projection(&m.limbs[trunk], before)) * 0.5;
    let (mut log, request) = (Mesh::default(), treeparts::cut_at(&m, trunk as i32, below));
    assert!(treeparts::split(&mut m, request, &mut log));
    assert!(m.scars.iter().all(|s| s.end) && log.scars.iter().filter(|s| !s.end).count() == 1);
    assert!(distance(place(&log, log.scars.iter().find(|s| !s.end).unwrap()), before) < 0.004);
    // Carry it. The scar follows the wood into the inventory's frame.
    scars::settle(&mut log, 90, false);
    let f = treeparts::frame(&log);
    let a = treeparts::to_artifact(&log, 12).unwrap();
    let side = a.shape.scars.iter().find(|s| !s.end).unwrap();
    assert!(distance(place(&a.shape, side), f.local(before)) < 0.006);
    assert_eq!((side.born, side.died), (40, 90));
    // Save it.
    let mut writer = Archive::writer();
    writer.geometry(&mut log).unwrap();
    let mut loaded = Mesh::default();
    Archive::reader(&writer.out).geometry(&mut loaded).unwrap();
    assert_eq!(loaded.scars, log.scars);
    // Rip it through the wound. Both halves keep the mark.
    let halves = shaping::cleave(&a.shape, X, 0., None);
    assert!(halves.left.scars.len() == a.shape.scars.len() && halves.right.scars.len() == a.shape.scars.len());
}

fn healing() {
    let hour = Scar::HOUR;
    let mut s = Scar { radius: 0.02, born: 10, ..Default::default() };
    assert_eq!(s.healed(10), 0.);
    assert!(s.healed(10 + 3 * hour) > 0.1 && s.healed(10 + 3 * hour) < 0.9);
    assert_eq!(s.healed(10 + 12 * hour), 1.);
    let wide = Scar { radius: 0.06, ..s };
    assert!(wide.healed(10 + 5 * hour) < s.healed(10 + 5 * hour), "a wide wound takes longer");
    s.died = 10 + 2 * hour;
    assert_eq!(s.healed(10 + 90 * hour), s.healed(s.died), "felled wood never closes a wound");
}

fn committed_only() {
    let mut w = Box::new(World::new());
    w.build(None).unwrap();
    let none = |w: &World| w.forest.trees.iter().all(|t| t.shape.scars.is_empty()) && w.forest.wood.iter().all(|p| p.shape.scars.is_empty());
    assert!(none(&w), "windfall must not wound a tree");
    w.forest.now = 500;
    let (i, j) = w.forest.trees.iter().enumerate().find_map(|(i, t)| t.shape.limbs.iter()
        .position(|l| l.role == TreeRole::Branch && l.r0 > 0.012 && l.r0 < 0.03 && l.parent >= 0).map(|j| (i, j))).unwrap();
    let l = w.forest.trees[i].shape.limbs[j];
    let span = w.forest.spans[i].first;
    let mut hit = WoodImpact { surface: Impact::Tree, tree: i as i32, face: span + l.first as i32, energy: 900., momentum: 20., ..Default::default() };
    hit.point = blend(l.a, l.b, 0.3);
    hit.motion = -Y;
    hit.normal = Y;
    // The preview works on its own copy, however often it runs.
    for _ in 0..8 { w.forest.prepare(&hit); }
    assert!(none(&w), "a preview must not wound a tree");
    for _ in 0..40 {
        if !w.forest.trees[i].shape.scars.is_empty() { break; }
        w.forest.impact(&hit);
        let t = &w.forest.trees[i].shape;
        let Some(k) = t.limbs.iter().position(|m| m.uid == l.uid) else { break };
        hit.face = w.forest.spans[i].first + t.limbs[k].first as i32;
    }
    let scars = &w.forest.trees[i].shape.scars;
    assert_eq!(scars.len(), 1);
    assert_eq!((scars[0].born, scars[0].died), (500, 0));
    let fallen = w.forest.wood.iter().find(|p| !p.shape.scars.is_empty()).unwrap();
    assert_eq!((fallen.shape.scars[0].born, fallen.shape.scars[0].died), (500, 500));
}

fn main() {
    one_cut_one_scar();
    stays_in_place();
    healing();
    committed_only();
    println!("Every committed cut leaves one scar, and it stays with the wood");
}
