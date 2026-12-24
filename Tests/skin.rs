//! The skins people wear: that the files load, and that a posed body keeps
//! its joints together, its limbs their length, and its hands on their tools.
use hewn::human::anatomy::{self, Human};
use hewn::math::*;
use hewn::skin::{Bone, Build, Hold, Skin, BONES};

fn person(build: Build, moving: f32, crouch: f32) -> Human {
    let mut b = Human { active: true, build, moving, crouch, stride: 0.9, ..Default::default() };
    b.place(hewn::world::Eye { p: v3(0., 1.58 - crouch, 0.), ..Default::default() }, V3::ZERO, V3::ZERO, 0.);
    b
}
fn main() {
    hewn::skin::ready().expect("skins load");
    for build in [Build::Man, Build::Woman] {
        let skin = build.skin();
        for (moving, crouch) in [(0., 0.), (1., 0.), (0., 0.45), (0.6, 0.2)] {
            let mut b = person(build, moving, crouch);
            for held in [false, true] {
                let at = v3(0.16, 1.35, -0.48);
                b.hold[1] = held.then_some(Hold { at, along: Y, palm: -X, back: Z });
                let pose = skin.pose(&b);
                for f in &pose {
                    assert!([f.origin, f.x, f.y, f.z].iter().all(|v| v.x.is_finite() && v.y.is_finite() && v.z.is_finite()), "a bone has no place");
                    assert!((length(f.x) - 1.).abs() < 0.01 && (length(f.y) - 1.).abs() < 0.01 && dot(f.x, f.y).abs() < 0.01, "a bone is skewed");
                    assert!(dot(cross(f.x, f.y), f.z) > 0.99, "a bone is mirrored");
                }
                let gap = skin.gaps(&pose);
                assert!(gap < 0.003, "{build:?} moving {moving} crouch {crouch} held {held}: a joint opens by {gap}");
                if held {
                    let miss = skin.reach(&pose, 1, at);
                    assert!(miss < 0.055, "{build:?}: the hand is {miss} m from its tool");
                }
                let bones: [Bone; BONES] = std::array::from_fn(|i| Bone::new(&pose[i]));
                let (lo, hi) = skin.extent(&bones);
                let floor = lo.y;
                assert!(floor.abs() < 0.13, "{build:?} crouch {crouch}: soles at {floor}");
                assert!(hi.y < 1.8 && hi.x - lo.x < 1.3, "{build:?}: the skin is torn, {lo:?} to {hi:?}");
            }
        }
        // A wound colours the skin near it and nothing else.
        let mut b = person(build, 0., 0.);
        let clean = skin.paint(0, &b);
        b.fluid.holes.push(hewn::blood::BloodOpening { part: anatomy::CHEST as i32, p: v3(0.03, 0., -0.12), n: -Z, area: 4., ..Default::default() });
        let marked = skin.paint(0, &b).iter().zip(&clean).filter(|(a, b)| a != b).count();
        assert!((3..2500).contains(&marked), "{marked} vertices marked");
        println!("{build:?}: poses, grips and wounds hold");
    }
    // An arm without a body stays in one piece, wherever in the world it is.
    for build in [Build::Man, Build::Woman] { for left in [false, true] {
        let side = if left { -1f32 } else { 1. };
        let mut eye = hewn::world::Eye { p: v3(31., 4., -47.), ..Default::default() };
        eye.look_at(eye.p + v3(0.6, -0.3, 0.7));
        let at = eye.p + eye.forward() * 0.45 + eye.right() * (0.16 * side) - eye.top() * 0.25;
        let mut arm = hewn::mesh::Mesh::default();
        hewn::gear::gear::grasp(&mut arm, build, eye, &hewn::gear::gear::hold(eye, at, unit(v3(0.2, 1., 0.1)), left), left);
        let longest = arm.v.chunks_exact(3).flat_map(|t| [distance(t[0].pos(), t[1].pos()), distance(t[1].pos(), t[2].pos()), distance(t[2].pos(), t[0].pos())]).fold(0., max);
        let far = arm.v.iter().map(|v| distance(v.pos(), eye.p)).fold(0., max);
        println!("{build:?}: an arm of {} faces, longest edge {:.1} mm, {far:.2} m from the eye", arm.v.len() / 3, longest * 1000.);
        assert!(arm.v.len() > 3000 && longest < 0.06 && far < 1.1, "an arm is stretched");
    } }
    // Every way of pointing a tool gives each hand a sound grip.
    let eye = hewn::world::Eye { p: v3(0., 1.58, 0.), ..Default::default() };
    for i in 0..400 {
        let (a, t) = (i as f32 * 0.7, -1. + i as f32 / 200.);
        let r = (1. - t * t).max(0.).sqrt();
        for along in [v3(r * a.cos(), t, r * a.sin()), eye.forward(), eye.right(), -eye.right(), Y] {
            for left in [false, true] {
                let h = hewn::gear::gear::hold(eye, v3(0.1, 1.4, -0.5), unit(along), left);
                assert!((length(h.palm) - 1.).abs() < 0.01 && (length(h.back) - 1.).abs() < 0.01, "no grip along {along:?}");
                assert!(dot(h.palm, h.back).abs() < 0.01, "a twisted grip along {along:?}");
            }
        }
    }
    // Hits find every limb where it is seen. Fingers bend, and their section
    // does not, so hands are left out.
    for build in [Build::Man, Build::Woman] { for (moving, crouch) in [(0., 0.), (1., 0.), (0., 0.45)] {
        let (mut b, skin) = (person(build, moving, crouch), build.skin());
        b.previous = b.pose;
        let (m, plan) = (skin.pose(&b), b.plan());
        let bones: [Bone; BONES] = std::array::from_fn(|i| Bone::new(&m[i]));
        let (mut off, mut met) = (0, 0);
        for p in skin.levels[1].points.iter().step_by(5) {
            let inside = |i: usize| !vabs(plan.local(i, p.at())).gt(plan.bounds[i]).any();
            if !(anatomy::L_ARM..=anatomy::R_FORE).chain(anatomy::L_THIGH..=anatomy::R_CALF).any(inside) || (anatomy::HEAD..=anatomy::HIPS).chain(anatomy::L_HAND..=anatomy::R_HAND).any(inside) { continue; }
            let f = Bone::mix(&bones, p);
            let (at, out) = (f.point(p.at()), f.turn(p.normal()));
            let mut t = 1.;
            b.clone().sweep(at + out * 0.03, at - out * 0.05, 1., 0.001, |u| { t = u; 0. });
            met += 1;
            off += ((t * 0.08 - 0.03).abs() > 0.008) as u32;
        }
        println!("{build:?}, moving {moving}, crouch {crouch}: {off} of {met} shots at arms and legs meet the skin more than 8 mm from where it is seen");
        assert!(met > 200 && off * 10 < met, "hits do not find the skin that is seen");
    } }
    let mut b = person(Build::Man, 0., 0.);
    let (rest, at) = (b.pose[anatomy::R_HAND].origin, v3(0.16, 1.35, -0.48));
    b.hold[1] = Some(Hold { at, along: Y, palm: -X, back: Z });
    Build::Man.skin().raise(&mut b);
    assert!(distance(b.pose[anatomy::R_HAND].origin, at) < 0.09 && distance(rest, at) > 0.3, "the hand takes hits elsewhere");
    println!("raised arms take hits where they are");
    // A damaged file is refused, never trusted.
    let good = std::fs::read("Assets/Body/man.skin").unwrap();
    for cut in [0, 3, 11, 900, good.len() / 2, good.len() - 1] { assert!(Skin::read(&good[..cut]).is_err()); }
    println!("damaged files are refused");
}
