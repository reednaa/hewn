//! A look opens whatever stands in the world, whole objects at a time, and the
//! world never notices.
use hewn::archive;
use engine::frames::Frame;
use hewn::opened::*;
use hewn::shaping;
use hewn::slicing::{Look, Plane};
use hewn::world::*;

const STEP: f64 = 1. / 120.;
fn world() -> (Box<World>, Eye) {
    let mut w = Box::new(World::new());
    w.style = BedStyle::Joined;
    w.build(None).unwrap();
    let eye = w.camera(0.);
    w.step(eye, STEP);
    (w, eye)
}
/// Volume of what a look leaves behind a plane.
fn left(w: &mut World, at: V3, reach: f32, n: V3, ahead: f32) -> f64 {
    w.look = Some(Look { plane: Plane::through(at + n * ahead, n), at, reach });
    Opened::follow(w);
    // Leaves have no inside. Seen from a point on the cut, cut faces and the
    // foot that a tree lacks in the soil count for nothing or the same.
    let solid = |t: &&[Vertex]| !matches!(t[0].attrs & 255, LEAF | FALLEN | PETAL | WOUND);
    w.opened.mesh.v.chunks_exact(3).filter(solid).map(|t| {
        let [a, b, c] = [0, 1, 2].map(|k| t[k].pos() - at);
        dot(a, cross(b, c)) as f64 / 6.
    }).sum()
}
fn adds_up(w: &mut World, at: V3, reach: f32, source: Source, name: &str) {
    let whole = left(w, at, reach, X, 60.);
    let open = w.opened.count(source);
    assert!(open > 0 && whole > 0., "No {name} within reach");
    for n in [X, Z, unit(v3(0.4, 0.8, -0.3))] {
        let (a, b) = (left(w, at, reach, n, 0.), left(w, at, reach, -n, 0.));
        println!("{name}: {whole:.5} m³ in {open} parts, {a:.5} behind and {b:.5} before the cut");
        assert!((a + b - whole).abs() < 2e-3 * whole, "The halves of the {name} don't add up");
        assert!(a > 0.02 * whole && b > 0.02 * whole);
    }
    // Everything closes again.
    w.look = None;
    Opened::follow(w);
    assert!(w.opened.mesh.v.is_empty() && w.opened.count(source) == 0);
}
fn solids() {
    let (mut w, _) = world();
    let tree = w.forest.trees.iter().filter(|t| t.base.y > 0.5).max_by(|a, b| a.radius.total_cmp(&b.radius)).unwrap();
    let at = tree.base + Y * 1.3;
    adds_up(&mut w, at, 0.1, Source::Wood, "standing tree");
    // The first rock beside the path.
    let (mut p, mut found) = (V3::ZERO, false);
    for k in 0..400 {
        let q = w.camera(k as f32 / 400.).p;
        let to = q + radial(k as f32 * 2.4) * 5. - Y * 1.45;
        if w.rock_index.trace(&w.props, q, to, &mut p) { p += unit(to - q) * 0.12; found = true; break; }
    }
    assert!(found, "No rock along the path");
    adds_up(&mut w, p, 0.05, Source::Props, "rock");
}
/// What moves is cut in its own frame, so its inside goes with it.
fn on_the_move() {
    let (w, _) = world();
    let tree = w.forest.trees.iter().max_by(|a, b| a.radius.total_cmp(&b.radius)).unwrap();
    let middle = tree.base + Y * 1.3;
    let solid = |t: &&[Vertex]| !matches!(t[0].attrs & 255, LEAF | FALLEN | PETAL | WOUND);
    let turns = [Frame { origin: V3::ZERO, x: X, y: Y, z: Z }, Frame::new(v3(3., 9., -2.), Z, unit(v3(-0.6, 0.8, 0.)), unit(v3(-0.8, -0.6, 0.)))];
    let cut = |turn: &Frame, n: V3, ahead: f32| {
        let (at, n) = (turn.point(middle), turn.direction(n));
        let mut m = Mesh::default();
        moving(Some(Look { plane: Plane::through(at + n * ahead, n), at, reach: 0.1 }), &mut m, turn, 5, |g| shaping::shaping::rigid(g, &tree.shape, turn));
        let volume: f64 = m.v.chunks_exact(3).filter(solid).map(|t| {
            let [a, b, c] = [0, 1, 2].map(|k| t[k].pos() - at);
            dot(a, cross(b, c)) as f64 / 6.
        }).sum();
        (volume, m)
    };
    let whole = cut(&turns[0], X, 60.).0;
    for n in [X, unit(v3(0.4, 0.8, -0.3))] {
        let [(a, still), (b, turned)] = [cut(&turns[0], n, 0.), cut(&turns[1], n, 0.)];
        let rest = cut(&turns[1], -n, 0.).0;
        println!("moving tree: {whole:.5} m³, {a:.5} behind the cut, {b:.5} after a turn, {rest:.5} before it");
        assert!(a > 0.02 * whole && (a - b).abs() < 2e-3 * whole && (b + rest - whole).abs() < 2e-3 * whole);
        // The rings on the cut face are the same ones.
        let shades = |m: &Mesh| { let mut c: Vec<u32> = m.v.iter().filter(|v| v.attrs & 255 != LEAF).map(|v| v.albedo).collect(); c.sort_unstable(); c };
        let (p, q) = (shades(&still), shades(&turned));
        let same = p.iter().filter(|c| q.binary_search(c).is_ok()).count();
        assert!(p.len().abs_diff(q.len()) * 50 < p.len() && same * 100 > 95 * p.len(), "{same} of {} shades stay", p.len());
    }
}
/// A look at something in the air opens that, and not what lies behind it.
fn in_the_air() {
    let (mut w, mut eye) = world();
    let stone = hewn::forage_shapes::forage::grow(hewn::inventory::Item::Stone, 77, 0, false, false);
    eye.pitch = 0.3;
    let mut t = hewn::flight::Thrown::new(stone.clone());
    t.pose.origin = eye.p + eye.forward() * 2.;
    let (at, volume) = (t.pose.origin, engine::slicing::volume(&stone.shape));
    w.actions.airborne.moving.push(t);
    let look = Opened::ahead(&w, eye, 0.02, 0.05, 0.).unwrap();
    assert!(distance(look.at, at) < stone.length, "The look went past the stone");
    let mut m = Mesh::default();
    object(Some(look), &mut m, &stone, &w.actions.airborne.moving[0].pose);
    let left = engine::slicing::volume(&m);
    println!("a stone of {:.1} cm³ in flight shows {:.1} cm³ behind the plane", volume * 1e6, left * 1e6);
    assert!(left > 0.1 * volume && left < 0.98 * volume);
}
/// Fixed buffers leave out exactly what is drawn opened.
fn nothing_twice() {
    let (mut w, eye) = world();
    let at = w.forest.trees[0].base + Y * 1.3;
    let marks = |w: &World| [w.opened.stamp(Source::Wood, 5), w.opened.stamp(Source::Props, 5)];
    let before = marks(&w);
    assert!(before == [5, 5]);
    w.look = Some(Look::at(at, 0.1, Z, 0.));
    w.step(eye, STEP);
    let hidden: Vec<_> = w.forest.spans.iter().filter(|s| w.opened.hides(Source::Wood, s.first)).collect();
    assert!(hidden.len() == w.opened.count(Source::Wood) && !hidden.is_empty() && marks(&w)[0] != 5);
    let gone: i32 = hidden.iter().map(|s| s.end - s.first).sum();
    let rest = w.opened.rest(Source::Wood, &w.forest.standing);
    let flat = |m: &Mesh| m.v.chunks_exact(3).filter(|t| t[0].pos() == t[1].pos() && t[1].pos() == t[2].pos()).count() as i32;
    assert!(rest.v.len() == w.forest.standing.v.len() && flat(&rest) == flat(&w.forest.standing) + gone / 3);
    // A plane that moves cuts anew but chooses the same tree.
    let (mark, revision) = (marks(&w), w.opened.revision);
    w.look = Some(Look { plane: Plane::through(at + Z * 0.03, Z), ..w.look.unwrap() });
    w.step(eye, STEP);
    assert!(marks(&w) == mark && w.opened.revision != revision);
    // One that rests costs nothing.
    let revision = w.opened.revision;
    w.step(eye, STEP);
    assert!(w.opened.revision == revision);
}
fn only_looks() {
    let run = |look: bool| {
        let (mut w, eye) = world();
        let at = w.forest.trees[0].base + Y * 1.3;
        for i in 0..90 {
            if look { w.look = Some(Look::at(at, 2.5, Z, 0.4 - 0.008 * i as f32)); }
            w.step(eye, STEP);
        }
        let open = w.opened.count(Source::Wood) + w.opened.count(Source::Props);
        (archive::capture(&mut w, eye, 0.).unwrap(), open)
    };
    let (closed, open) = (run(false), run(true));
    println!("{} solids opened, {} bytes of the world the same", open.1, closed.0.len());
    assert!(closed.1 == 0 && open.1 > 0 && closed.0 == open.0, "Looking changed the world");
}
fn main() {
    solids();
    on_the_move();
    in_the_air();
    nothing_twice();
    only_looks();
}
