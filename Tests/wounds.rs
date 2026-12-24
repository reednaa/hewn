//! Bodies that are open: skin torn by real wounds, and people opened by a
//! plane. The skin stays one surface, the wound lies where the arrow went, and
//! looking inside changes nothing.
use hewn::frame_upload::FrameUpload;
use hewn::human::anatomy::*;
use hewn::human_draw::HumanDraw;
use hewn::math::*;
use hewn::mesh::Vertex;
use hewn::metal::MTLCreateSystemDefaultDevice;
use hewn::open_body::{self, Flesh, Wounded};
use hewn::skin::{Build, Hold, Level};
use hewn::slicing::{Look, Plane};
use hewn::world::{Archery, Eye, World};
use hewn::{archive, practice};
use std::collections::HashMap;
use std::time::Instant;

const POSES: [(&str, f32, f32); 3] = [("standing", 0., 0.), ("walking", 1., 0.), ("crouched", 0., 0.45)];
fn person(build: Build, moving: f32, crouch: f32) -> Human {
    let mut b = Human { active: true, build, ..Default::default() };
    pose(&mut b, moving, crouch);
    b
}
fn pose(b: &mut Human, moving: f32, crouch: f32) {
    (b.moving, b.crouch, b.stride) = (moving, crouch, 0.9);
    b.place(Eye { p: v3(0., 1.58 - crouch, 0.), ..Default::default() }, V3::ZERO, V3::ZERO, 0.);
    b.previous = b.pose;
    b.hold[1] = (crouch > 0.).then_some(Hold { at: v3(0.16, 1.05, -0.48), along: Y, palm: -X, back: Z });
}
/// Edges without a partner that runs the other way, by place.
fn gaps(v: &[Vertex]) -> usize {
    let mut n: HashMap<[[u32; 3]; 2], i32> = HashMap::new();
    let key = |p: V3| [(p.x + 0.).to_bits(), (p.y + 0.).to_bits(), (p.z + 0.).to_bits()];
    for t in v.chunks_exact(3) { for k in 0..3 {
        let (a, b) = (key(t[k].pos()), key(t[(k + 1) % 3].pos()));
        if a != b { *n.entry(if a < b { [a, b] } else { [b, a] }).or_default() += if a < b { 1 } else { -1 }; }
    } }
    n.values().filter(|&&n| n != 0).count()
}
/// What a skin holds in the resting model.
fn volume(l: &Level) -> f64 {
    let at = |i: u32| l.points[i as usize].at().array().map(|v| v as f64);
    l.index.chunks_exact(3).map(|t| { let [a, b, c] = [at(t[0]), at(t[1]), at(t[2])]; (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2]) + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6. }).sum()
}
fn ms(t: Instant) -> f64 { t.elapsed().as_secs_f64() * 1000. }
fn bits(v: &[Vertex]) -> Vec<[u32; 6]> { v.iter().map(|v| [v.x.to_bits(), v.y.to_bits(), v.z.to_bits(), v.normal, v.albedo, v.attrs]).collect() }
fn tear(b: &Human) -> Wounded { open_body::open(b.build, &open_body::gone(b)) }
/// An arrow as archery sends it: a 25 g shaft at 45 m/s, 6 mm between its
/// edges. Returns where it was aimed and the way it flew.
fn arrow(b: &mut Human, target: &str) -> (V3, V3) {
    let i = TARGETS.iter().position(|t| t.label == target).unwrap();
    b.target = i as i32;
    let (at, way) = (b.mark(), b.carried().direction(TARGETS[i].part, Z) * if TARGETS[i].behind { -1. } else { 1. });
    let pass = b.sweep(at - way * 0.4, at + way * 0.6, 1., 0.003, |_| 25.);
    assert!(pass.initial > 0., "the arrow missed the {target}");
    b.openings();
    (at, way)
}
/// A torn skin is closed in every pose, keeps the points it had, and has its
/// hole where the arrow went in.
fn torn() {
    for build in [Build::Man, Build::Woman] {
        let _ = Flesh::new(&person(build, 0., 0.));
        let base = &build.skin().levels[0];
        for target in ["Left thigh", "Left upper arm", "Right shin", "Heart", "Skull", "Left palm"] {
            for (k, (stance, moving, crouch)) in POSES.into_iter().enumerate() {
                let mut b = person(build, moving, crouch);
                let (at, way) = arrow(&mut b, target);
                let t = Instant::now();
                let w = tear(&b);
                let took = ms(t);
                assert!(w.torn && w.loose == 0, "{target}: {} faces could not be cut", w.loose);
                assert!(w.level.points[..base.points.len()] == base.points[..], "a wound moved the skin elsewhere");
                let mesh = open_body::posed(&b, Some(&w));
                let inner = w.level.index.iter().zip(&mesh.v).filter(|(i, _)| **i as usize >= w.first).map(|(_, v)| v.pos());
                let mut off: Vec<f32> = inner.map(|p| length(p - at - way * dot(p - at, way)) * 1000.).collect();
                off.sort_by(f32::total_cmp);
                // Where limbs bend, flesh gives way and takes its wound along.
                let (half, worst) = (off[off.len() / 2], off[off.len() - 1]);
                assert!(half < 12. && (k > 0 || worst < 16.), "{stance}, {target}: the wall is {half:.1} mm from the arrow's path, {worst:.1} at worst");
                for (other, moving, crouch) in POSES {
                    pose(&mut b, moving, crouch);
                    assert_eq!(gaps(&open_body::posed(&b, Some(&w)).v), 0, "{stance}, then {other}: the skin around the {target} has gaps");
                }
                if k == 0 {
                    let lost = (volume(base) - volume(&w.level)) * 1e6;
                    let cells = open_body::gone(&b).len() as f64 * 0.008;
                    println!("{build:?}, {target}: {cells:.2} ml of cells gone, a hole of {lost:.2} ml within {worst:.1} mm of the path, opened in {took:.1} ms");
                    assert!((0.5..2.2).contains(&(lost / cells)), "the hole is not as large as the wound");
                }
            }
        }
    }
    // Any path through any part, with several wounds in one body.
    let (whole, mut seed) = (person(Build::Man, 0., 0.), 7u32);
    let mut r = move || { seed = hash32(seed); (seed >> 8) as f32 / 16777216. };
    let (mut many, mut n) = (whole.clone(), 0);
    let t = Instant::now();
    for k in 0..40 {
        let mut b = whole.clone();
        let part = (r() * PARTS as f32) as usize % PARTS;
        let at = b.carried().point(part, v3(r() - 0.5, r() - 0.5, r() - 0.5) * 0.08);
        let (way, edge) = (unit(v3(r() - 0.5, r() - 0.5, r() - 0.5)), 0.001 + 0.006 * r());
        let through = |b: &mut Human| b.sweep(at - way * 0.6, at + way * 0.6, 1., edge, |_| 25.).initial > 0.;
        if !through(&mut b) { continue; }
        n += 1;
        if n <= 12 { through(&mut many); }
        let w = tear(&b);
        assert!(w.loose == 0 && gaps(&open_body::posed(&b, Some(&w)).v) == 0, "wound {k} in the {} left a gap", NAMES[part]);
    }
    let w = tear(&many);
    assert!(w.loose == 0 && gaps(&open_body::posed(&many, Some(&w)).v) == 0, "twelve wounds left a gap");
    println!("{n} random wounds and a body with twelve are closed, {:.0} ms", ms(t));
}
/// The structure on a cut face at a place, by its sheen.
struct Cut<'a> { faces: Vec<&'a [Vertex]>, bins: HashMap<[i32; 2], Vec<usize>>, x: V3, y: V3 }
impl Cut<'_> {
    const BIN: f32 = 0.004;
    fn new(v: &[Vertex], plane: Plane) -> Cut<'_> {
        let x = unit(cross(if plane.n.y.abs() < 0.9 { Y } else { X }, plane.n));
        let mut c = Cut { faces: v.chunks_exact(3).filter(|t| t.iter().all(|v| v.normal == Vertex::encode(plane.n) && plane.above(v.pos()).abs() < 1e-5)).collect(), bins: HashMap::new(), x, y: cross(plane.n, x) };
        for i in 0..c.faces.len() {
            let q = [0, 1, 2].map(|k| c.flat(c.faces[i][k].pos()) / Self::BIN);
            let (lo, hi) = (vmin(vmin(q[0], q[1]), q[2]), vmax(vmax(q[0], q[1]), q[2]));
            for a in lo.x.floor() as i32..=hi.x.floor() as i32 { for b in lo.y.floor() as i32..=hi.y.floor() as i32 { c.bins.entry([a, b]).or_default().push(i); } }
        }
        c
    }
    fn flat(&self, p: V3) -> V2 { v2(dot(p, self.x), dot(p, self.y)) }
    fn tissue(&self, p: V3) -> Option<Tissue> {
        let q = self.flat(p);
        let cross = |a: V2, b: V2| a.x * b.y - a.y * b.x;
        self.bins.get(&[(q.x / Self::BIN).floor() as i32, (q.y / Self::BIN).floor() as i32])?.iter().find(|&&i| {
            let t = [0, 1, 2].map(|k| self.flat(self.faces[i][k].pos()));
            (0..3).all(|k| cross(t[(k + 1) % 3] - t[k], q - t[k]) >= 0.)
        }).map(|&i| (((self.faces[i][0].attrs >> 8) - 60) / 4) as Tissue)
    }
}
/// A plane leaves a closed body whose face shows what the plan holds there.
fn opened() {
    for build in [Build::Man, Build::Woman] {
        for (stance, moving, crouch) in POSES {
            let b = person(build, moving, crouch);
            let (flesh, plan) = (b.carried(), b.plan());
            let thigh = flesh.frame(L_THIGH, V3::ZERO);
            for (cut, plane) in [("the middle", Plane::through(flesh.point(CHEST, X * 0.003), X)), ("a thigh", Plane::through(b.carried().point(L_THIGH, plan.aim[18]), thigh.x)),
                ("the front", Plane::through(flesh.point(CHEST, V3::ZERO), Z)), ("the hips", Plane::through(flesh.point(HIPS, V3::ZERO), Y))] {
                let t = Instant::now();
                let left = open_body::behind(&b, plane).unwrap();
                let took = ms(t);
                assert_eq!(gaps(&left.v), 0, "{stance}, cut through {cut}: the body is not closed");
                assert!(left.v.iter().all(|v| plane.above(v.pos()) < 1e-5));
                // Every cell of bone in the plane with only bone around it, moved
                // there by its own section. The neck bends, and so does the
                // whole trunk of someone who crouches. No single section says
                // where the bones are there.
                let face = Cut::new(&left.v, plane);
                let (mut bone, mut right) = (0, 0);
                for part in (0..PARTS).filter(|&p| p != NECK && (crouch == 0. || p == HEAD || p > HIPS)) {
                    let near = |p: V3| plan.at(part, p) == BONE;
                    plan.each(part, |p, piece| {
                        if plan.things[piece as usize].tissue != BONE || part == HEAD && plan.model(part, p).y < 1.5 { return; }
                        let at = flesh.point(part, p);
                        if plane.above(at).abs() > 0.0005 || [X, -X, Y, -Y, Z, -Z].iter().any(|&d| !near(p + d * 2. * Human::PITCH)) { return; }
                        bone += 1;
                        right += (face.tissue(at) == Some(BONE)) as u32;
                    });
                }
                println!("{build:?}, {stance}, cut through {cut}: {} faces in {took:.0} ms, bone where the plan has it at {right} of {bone} places", left.v.len() / 3);
                assert!((bone > 10 || cut == "the hips") && right as f32 >= if crouch > 0. { 0.9 } else { 0.96 } * bone as f32, "the cut face hides bone");
            }
        }
    }
    // What a wound took is empty in the cut face too.
    let mut b = person(Build::Man, 0., 0.);
    let (at, way) = arrow(&mut b, "Left thigh");
    let plane = Plane::through(at, cross(Y, way));
    let left = open_body::behind(&b, plane).unwrap();
    assert_eq!(gaps(&left.v), 0);
    let (face, flesh) = (Cut::new(&left.v, plane), b.carried());
    let gone: Vec<V3> = open_body::gone(&b).into_iter().map(|id| flesh.point((id >> 24) as usize, Human::site(id))).filter(|&p| plane.above(p).abs() < 0.001).collect();
    let empty = gone.iter().filter(|&&p| face.tissue(p).is_none()).count();
    println!("{empty} of {} lost cells in the plane are empty", gone.len());
    assert!(gone.len() > 20 && empty * 10 > gone.len() * 9);
}
fn world() -> Box<World> {
    let mut w = Box::new(World::new());
    w.build(None).unwrap();
    w
}
/// People without wounds share one skin. Looking inside changes no world, and
/// a wound is the same after a save.
fn unchanged() {
    for build in [Build::Man, Build::Woman] {
        let (none, base) = (open_body::open(build, &[]), &build.skin().levels[0]);
        assert!(!none.torn && none.level.points == base.points && none.level.index == base.index && none.level.tint == base.tint, "no wound changes the skin");
    }
    let mut w = world();
    let mode = practice::PLAY_MODES.iter().position(|m| m.human()).unwrap();
    let eye = practice::practice_start(&mut w, mode).unwrap();
    w.body.target = TARGETS.iter().position(|t| t.label == "Left thigh").unwrap() as i32;
    assert!(Archery::incoming(&mut w));
    for _ in 0..40 { w.step(eye, 1. / 60.); }
    let shaft = &w.actions.bow.shafts[0];
    let place = w.body.carried().point(shaft.part as usize, shaft.anchor);
    assert!(!open_body::gone(&w.body).is_empty() && distance(shaft.point, place) < 1e-5, "the arrow is not in the flesh it cut");

    let saved = archive::capture(&mut w, eye, 1.).unwrap();
    let again = || {
        let (mut w, mut eye, mut time) = (world(), eye, 0.);
        archive::resume(&mut w, &mut eye, &mut time, &saved).unwrap();
        w
    };
    let mut copy = again();
    assert_eq!(open_body::gone(&w.body), open_body::gone(&copy.body));
    let look = |b: &Human| bits(&open_body::posed(b, Some(&tear(b))).v);
    assert!(look(&w.body) == look(&copy.body), "a wound looks different after a save");
    println!("a wound of {} cells looks the same after a save", open_body::gone(&w.body).len());

    // Two worlds go on from the save. One is looked into, the other not.
    let mut w = again();
    let plane = Plane::through(w.body.carried().point(L_THIGH, V3::ZERO), X);
    let device = MTLCreateSystemDefaultDevice().expect("Metal device unavailable");
    let (mut draw, mut upload) = (HumanDraw { wait: true, ..Default::default() }, FrameUpload::default());
    let stand = |b: Human, x: f32| { let mut b = b; b.place(Eye { p: eye.p + X * x, ..eye }, V3::ZERO, V3::ZERO, 0.); b };
    w.figures = vec![stand(person(Build::Man, 0., 0.), 1.), stand(person(Build::Man, 1., 0.), 2.), stand(person(Build::Woman, 0., 0.), 3.)];
    copy.figures = w.figures.clone();
    for step in 0..20 {
        w.look = (step > 0).then_some(Look { plane, at: w.body.carried().point(L_THIGH, V3::ZERO), reach: 6. });
        w.step(eye, 1. / 60.);
        copy.step(eye, 1. / 60.);
        draw.prepare(&device, &w, &mut upload, eye.p, None).unwrap();
        if step == 0 {
            // The one with a wound comes first, then two men and a woman.
            assert!(draw.worn.len() == 4 && draw.faces.is_empty());
            let near = Build::Man.skin().levels.len();
            assert!(draw.worn[0].model != draw.models[0], "a wound does not show");
            assert!(draw.worn[1].model == draw.models[0] && draw.worn[2].model == draw.models[0] && draw.worn[3].model == draw.models[near], "someone unhurt has a skin of their own");
            assert!(draw.worn[1].coat == draw.worn[2].coat);
            let base = &Build::Man.skin().levels[0];
            // SAFETY: nothing else uses the buffers.
            unsafe {
                assert!(draw.models[0].points.slice::<hewn::skin::Point>(base.points.len()) == &base.points[..]);
                assert!(draw.models[0].index.slice::<u32>(base.index.len()) == &base.index[..]);
            }
        } else { assert!(!draw.faces.is_empty() && draw.worn.len() < 4, "nobody was opened"); }
    }
    // Live play makes a torn skin beside the frames, and the old one stays on
    // until then.
    let (mut live, mut frames, mut slowest, start) = (HumanDraw::default(), 0, 0f64, Instant::now());
    w.look = None;
    loop {
        let t = Instant::now();
        live.prepare(&device, &w, &mut upload, eye.p, None).unwrap();
        frames += 1;
        assert_eq!(live.worn.len(), 4);
        if live.worn[0].model != live.models[0] { break; }
        if frames > 1 { slowest = slowest.max(ms(t)); }
        assert!(ms(start) < 20000., "the wound never opened");
        std::thread::sleep(std::time::Duration::from_millis(4));
    }
    println!("in live play the wound is open after {frames} frames and {:.0} ms, none of which took more than {slowest:.1} ms", ms(start));
    let sums = [&mut w, &mut copy].map(|w| { let d = archive::capture(w, eye, 1.).unwrap(); (d.len(), archive::checksum(&d)) });
    println!("a world of {} bytes has checksum {:08x} looked into and {:08x} not", sums[0].0, sums[0].1, sums[1].1);
    assert_eq!(sums[0], sums[1]);

    // What heals while the person is far away doesn't come back up close, even
    // for the frames in which the new skin is made.
    let (hurt, old) = (w.body.wounds.clone(), live.worn[0].model.clone());
    live.prepare(&device, &w, &mut upload, eye.p + X * 40., None).unwrap();
    for loss in w.body.wounds.values_mut().step_by(2) { *loss = loss.min(0.6); }
    let left = open_body::gone(&w.body).len();
    assert!(left > 0 && left < open_body::gone(&{ let mut b = w.body.clone(); b.wounds = hurt.clone(); b }).len());
    live.prepare(&device, &w, &mut upload, eye.p, None).unwrap();
    assert!(live.worn[0].model != old, "a wound that healed far away came back");
    w.body.wounds = hurt;

    // Skin that has healed closes in the picture too, though what lies beneath
    // is still weak.
    for loss in w.body.wounds.values_mut() { *loss = loss.min(0.6); }
    live.prepare(&device, &w, &mut upload, eye.p, None).unwrap();
    assert!(!w.body.wounds.is_empty() && live.worn[0].model == live.models[0], "a healed wound stays open");

    // An arm that holds something is in the same place after a save.
    let chest = w.body.pose[CHEST];
    w.body.hold[1] = Some(Hold { at: chest.point(v3(0.16, 0.05, -0.42)), along: Y, palm: -chest.x, back: chest.z });
    w.body.lift = 0.4;
    let saved = archive::capture(&mut w, eye, 1.).unwrap();
    let (mut back, mut at, mut time) = (world(), eye, 0.);
    archive::resume(&mut back, &mut at, &mut time, &saved).unwrap();
    for part in 0..PARTS {
        let [a, b] = [&w.body, &back.body].map(|b| b.carried().point(part, v3(0.01, 0.02, 0.)));
        assert!(a == b, "part {part} moved by {} in a save", distance(a, b));
    }
}
fn main() {
    hewn::skin::ready().unwrap();
    hewn::body_plan::ready().unwrap();
    torn();
    opened();
    unchanged();
}
