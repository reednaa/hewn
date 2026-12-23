//! The fitted bodies: what lies where, and what each cut takes away.
use hewn::body_plan::{Act, Plan};
use hewn::human::anatomy::*;
use hewn::human_voxels::anatomy::{HumanVoxels, Layer};
use hewn::math::*;
use hewn::skin::Build;

fn person(build: Build) -> Human { Human { active: true, build, ..Default::default() } }
/// Cut through a named structure, across the section it lies in.
fn sever(b: &mut Human, part: Part, name: &str, height: f32) -> usize {
    let plan = b.plan();
    let mut cells = Vec::new();
    plan.each(part, |p, piece| if plan.name(piece).contains(name) && (p.y - height).abs() < 0.005 { cells.push(p); });
    for &p in &cells {
        let id = Human::address(part, p);
        let t = plan.at(part, Human::site(id));
        if t != AIR && plan.name(plan.what(part, Human::site(id))).contains(name) { b.damage(id, t, 1.); }
    }
    cells.len()
}
fn main() {
    let clock = std::time::Instant::now();
    hewn::skin::ready().unwrap();
    println!("  Skins read in {:.0} ms", clock.elapsed().as_secs_f32() * 1000.);
    let clock = std::time::Instant::now();
    hewn::body_plan::ready().unwrap();
    println!("  Bodies read in {:.0} ms", clock.elapsed().as_secs_f32() * 1000.);
    for build in [Build::Man, Build::Woman] {
        let plan = Plan::of(build);
        println!("\n  {build:?}, {} structures", plan.things.len() - 1);
        for (t, at) in TARGETS.iter().zip(&plan.aim) {
            let hit = plan.what(t.part, *at);
            assert!(plan.name(hit).contains(t.seek), "{}: {}", t.label, plan.name(hit));
        }
        for p in 0..PARTS {
            assert!(!plan.bounds[p].gt(V3::splat(0.256)).any(), "{} is too large to address: {:?}", NAMES[p], plan.bounds[p]);
            let (_, f, n) = plan.skin(p, v3(plan.half[p].x * 3., 0., 0.)).unwrap();
            assert!(f > 1. && n.x > 0., "{}", NAMES[p]);
            println!("    {:<14} half size {:.0} x {:.0} x {:.0} mm   artery {:.0}   vein {:.0} cells", NAMES[p], plan.half[p].x * 1000., plan.half[p].y * 1000., plan.half[p].z * 1000., plan.bore[p][0], plan.bore[p][1]);
        }
        for name in ["right median nerve", "right radial nerve", "right sciatic nerve", "right femoral nerve", "right brachialis", "right soleus", "right humerus", "right femur", "right calcaneal tendon"] {
            let t = plan.things.iter().find(|t| t.name == name).unwrap();
            println!("    {name:<24} {:>5} cells across   {:.1} ml", t.area.round(), t.cells as f32 * 0.008);
        }
        // Every ability answers to its own muscles and nerves, on its own side.
        let show = |label: &str, b: &Human| println!("    {label:<22} pull {:.2} push {:.2} clasp {:.2} grip {:.2} draw {:.2} leg {:.2}   {}", b.pull(1), b.push(1), b.clasp(1), b.grip(1), b.draw(), b.leg(1), b.status());
        let cut = |part: Part, name: &str, y: f32| { let mut b = person(build); assert!(sever(&mut b, part, name, y) > 0, "{name}"); show(name, &b); b };
        let whole = person(build);
        assert!(whole.grip(0) == 1. && whole.leg(0) == 1. && whole.draw() == 1. && whole.status() == "Uninjured");
        let b = cut(R_ARM, "right biceps brachii", -0.02);
        assert!(b.pull(1) < 0.75 && b.push(1) == 1. && b.clasp(1) == 1. && b.grip(0) == 1.);
        let b = cut(R_ARM, "right triceps brachii", -0.02);
        assert!(b.push(1) < 0.3 && b.pull(1) == 1. && b.clasp(1) == 1.);
        assert!(b.draw() == 1., "the string is pulled, not pushed");
        let b = cut(L_ARM, "left triceps brachii", -0.02);
        assert!(b.draw() < 0.3, "the bow is pushed away");
        let b = cut(R_ARM, "right radial nerve", -0.02);
        assert!(b.push(1) == 0. && b.strength(1, Act::Open) == 0. && b.strength(1, Act::Close) == 1.);
        let b = cut(R_FORE, "right median nerve", 0.);
        assert!(b.strength(1, Act::Close) == 0.5 && b.pull(1) < 1. && b.strength(1, Act::Pull) == 1.);
        let b = cut(R_FORE, "right radius", 0.);
        assert!(b.clasp(1) < 0.5 && b.leg(1) == 1.);
        let b = cut(R_THIGH, "right femur", 0.);
        assert!(b.leg(1) == 0. && b.leg(0) == 1.);
        let b = cut(R_THIGH, "right sciatic nerve", 0.05);
        assert!(b.strength(1, Act::Spring) == 0. && b.strength(1, Act::Knee) == 1. && b.leg(1) < 0.3);
        let b = cut(R_CALF, "calcaneal tendon", -0.15);
        assert!(b.strength(1, Act::Spring) < 0.5 && b.leg(1) < 0.8 && b.leg(1) > 0.2);
        // The surface of every section, for the view inside.
        let clock = std::time::Instant::now();
        for layer in [Layer::Muscles, Layer::Deep, Layer::BloodView] {
            let mut cells = 0;
            for p in 0..PARTS { let mut v = HumanVoxels::default(); v.bake(&whole, p, layer); assert!(v.occupied > 0, "{layer:?} {}", NAMES[p]); cells += v.occupied; }
            println!("    {layer:?}: {cells} cells");
        }
        println!("    All layers built in {:.0} ms", clock.elapsed().as_secs_f32() * 1000.);
        // Another body takes the wounds along.
        let mut b = cut(R_ARM, "right biceps brachii", -0.02);
        let (n, before) = (b.wounds.len(), b.pull(1));
        b.suit(if build == Build::Man { Build::Woman } else { Build::Man });
        println!("    {n} wounds became {} and pull {before:.2} became {:.2}", b.wounds.len(), b.pull(1));
        assert!(b.wounds.len() > n * 9 / 10 && b.pull(1) < 0.95);
        assert!(b.wounds.keys().all(|&id| b.plan().at((id >> 24) as usize, Human::site(id)) != AIR));
    }
}
