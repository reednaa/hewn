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
    // Hits find a raised arm where it is seen.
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
