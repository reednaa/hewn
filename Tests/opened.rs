//! A look opens whatever stands in the world, whole objects at a time, and the
//! world never notices.
use hewn::archive;
use hewn::opened::*;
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
    let solid = |t: &&[Vertex]| !matches!(t[0].attrs & 255, LEAF | FALLEN | PETAL);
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
    assert!(rest.v.len() as i32 == w.forest.standing.v.len() as i32 - gone);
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
    nothing_twice();
    only_looks();
}
