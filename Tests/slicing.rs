//! Closed solids cut along planes: halves that close, volumes that add up,
//! hollows that stay hollow, cut faces that show what lies inside, and speed.
use engine::grain::{Species, Stock};
use engine::math::*;
use engine::mesh::*;
use engine::slicing::*;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::time::Instant;

const GREY: C = 0x808890;
const PLAIN: Fill = Fill { color: 0xc03020, attrs: STEEL };

type Point = [u32; 3];
fn key(p: V3) -> Point { [(p.x + 0.).to_bits(), (p.y + 0.).to_bits(), (p.z + 0.).to_bits()] }
/// Edges that don't have as many partners running the other way.
fn gaps(m: &Mesh) -> usize {
    let mut n: HashMap<(Point, Point), i32> = HashMap::new();
    for t in m.v.chunks_exact(3) { for k in 0..3 {
        let (a, b) = (key(t[k].pos()), key(t[(k + 1) % 3].pos()));
        if a != b { *n.entry(if a < b { (a, b) } else { (b, a) }).or_default() += if a < b { 1 } else { -1 }; }
    } }
    n.values().filter(|&&n| n != 0).count()
}
fn area(v: &[Vertex]) -> f64 { v.chunks_exact(3).map(|t| 0.5 * length(cross(t[1].pos() - t[0].pos(), t[2].pos() - t[0].pos())) as f64).sum() }

/// A closed skin over a grid that runs round in one or both directions.
fn round(us: usize, vs: usize, closed: bool, at: impl Fn(usize, usize) -> V3) -> Mesh {
    let mut m = Mesh::default();
    let grid: Vec<V3> = (0..us).flat_map(|i| (0..vs).map(move |j| (i, j))).map(|(i, j)| at(i, j)).collect();
    let p = |i: usize, j: usize| grid[i % us * vs + j % vs];
    for i in 0..us { for j in 0..if closed { vs } else { vs - 1 } {
        for t in [[p(i, j), p(i + 1, j), p(i + 1, j + 1)], [p(i, j), p(i + 1, j + 1), p(i, j + 1)]] { if t[0] != t[1] && t[1] != t[2] && t[2] != t[0] { m.tri(t[0], t[1], t[2], GREY, METAL); } }
    } }
    m
}
fn sphere(o: V3, r: f32, n: usize) -> Mesh {
    round(2 * n, n + 1, false, |i, j| {
        let (a, b) = (TAU * i as f32 / (2 * n) as f32, PI * j as f32 / n as f32);
        if j == 0 { o + Y * r } else if j == n { o - Y * r } else { o + (radial(a) * b.sin() + Y * b.cos()) * r }
    })
}
fn torus(r: f32, w: f32, us: usize, vs: usize) -> Mesh {
    round(us, vs, true, |i, j| { let (a, b) = (TAU * i as f32 / us as f32, -TAU * j as f32 / vs as f32); radial(a) * (r + w * b.cos()) + Y * (w * b.sin()) })
}
/// A pipe along Y. Its wall is one shell with an inside and an outside.
fn pipe(inner: f32, outer: f32, half: f32, n: usize) -> Mesh {
    round(n, 4, true, |i, j| radial(TAU * i as f32 / n as f32) * [outer, outer, inner, inner][j] + Y * [half, -half, -half, half][j])
}
/// A flat outline drawn out along Z. The triangles say how its ends are filled.
fn drawn(outline: &[V2], ends: &[[usize; 3]], half: f32) -> Mesh {
    let mut m = Mesh::default();
    let p = |i: usize, z: f32| v3(outline[i % outline.len()].x, outline[i % outline.len()].y, z);
    for i in 0..outline.len() { m.quad(p(i, -half), p(i + 1, -half), p(i + 1, half), p(i, half), GREY, METAL); }
    for t in ends { m.tri(p(t[0], half), p(t[1], half), p(t[2], half), GREY, METAL); m.tri(p(t[0], -half), p(t[2], -half), p(t[1], -half), GREY, METAL); }
    m
}
/// A U with one arm thicker than the other.
fn bracket() -> Mesh {
    let o = [v2(-1., -1.), v2(1., -1.), v2(1., 1.), v2(0.4, 1.), v2(0.4, -0.5), v2(-0.7, -0.5), v2(-0.7, 1.), v2(-1., 1.)];
    drawn(&o, &[[0, 1, 4], [1, 2, 3], [1, 3, 4], [0, 4, 5], [0, 5, 7], [5, 6, 7]], 0.6)
}
fn star(points: usize) -> Mesh {
    let mut o: Vec<V2> = (0..2 * points).map(|i| { let a = PI * i as f32 / points as f32; v2(a.cos(), a.sin()) * if i % 2 == 0 { 1. } else { 0.42 } }).collect();
    let n = o.len();
    o.rotate_left(1);
    let mut ends: Vec<[usize; 3]> = (0..points).map(|i| [2 * i, 2 * i + 1, (2 * i + 2) % n]).collect();
    ends.extend((1..points - 1).map(|i| [0, 2 * i, 2 * i + 2]));
    drawn(&o, &ends, 0.5)
}
fn block(o: V3, r: V3) -> Mesh {
    let mut m = drawn(&[v2(-r.x, -r.y), v2(r.x, -r.y), v2(r.x, r.y), v2(-r.x, r.y)], &[[0, 1, 2], [0, 2, 3]], r.z);
    for v in &mut m.v { v.set_pos(v.pos() + o); }
    m
}
fn flipped(mut m: Mesh) -> Mesh { for t in m.v.chunks_exact_mut(3) { t.swap(1, 2); for v in t { let n = v.normal_vector(); v.face(-n); } } m }
fn both(mut a: Mesh, b: Mesh) -> Mesh { a.v.extend(b.v); a }

/// Slice, then hold the halves to everything a cut promises.
fn check(name: &str, m: &Mesh, plane: Plane, inside: &dyn Inside) -> Halves {
    let h = slice(m, plane, inside).unwrap_or_else(|f| panic!("{name}: {f:?} at {plane:?}"));
    let whole = volume(m);
    let (a, b) = (volume(&h.back), volume(&h.front));
    assert!(gaps(&h.back) == 0 && gaps(&h.front) == 0, "{name}: {} and {} gaps at {plane:?}", gaps(&h.back), gaps(&h.front));
    assert!((a + b - whole).abs() < 1e-5 * whole.abs(), "{name}: {a} + {b} is not {whole}, {plane:?}");
    let size = m.v.iter().fold(0f32, |s, v| max(s, length(v.pos())));
    for (half, skin, sign) in [(&h.back, h.back_skin, 1.), (&h.front, h.front_skin, -1.)] {
        assert!(half.v.len() % 3 == 0 && half.v.iter().all(|v| sign * plane.above(v.pos()) <= 2e-6 * size), "{name}: something crosses {plane:?}");
        let cap = &half.v[skin..];
        assert!(cap.iter().all(|v| plane.above(v.pos()).abs() < 2e-6 * size && dot(v.normal_vector(), plane.n) * sign > 0.98));
        // Faces run the way their normals point, except for slivers.
        let wrong: f64 = cap.chunks_exact(3).map(|t| dot(cross(t[1].pos() - t[0].pos(), t[2].pos() - t[0].pos()), plane.n) as f64 * sign as f64).filter(|&a| a < 0.).sum();
        assert!(wrong > -1e-5 * (size * size) as f64, "{name}: faces overlap by {wrong}, {plane:?}");
        assert!((area(cap) - h.area).abs() < 1e-5 * (size * size) as f64, "{name}: covers {} of {}", area(cap), h.area);
    }
    let again = behind(m, plane, inside).unwrap();
    assert!(vertex_bytes(&again.v) == vertex_bytes(&h.back.v));
    h
}
fn near(a: f64, b: f64) -> bool { (a - b).abs() < 1e-5 * b.abs().max(1.) }

fn shapes() -> Vec<(&'static str, Mesh)> {
    let mut shells = both(sphere(V3::ZERO, 1., 16), flipped(sphere(v3(0.05, 0., 0.), 0.7, 12)));
    shells = both(shells, both(sphere(v3(0.05, 0.02, 0.), 0.5, 11), flipped(sphere(v3(0.05, 0.02, 0.), 0.2, 9))));
    // Two bars through one another, as a frame made of rods is.
    let bars = both(block(V3::ZERO, v3(1., 0.2, 0.2)), block(v3(0.1, 0., 0.), v3(0.2, 1., 0.15)));
    vec![("box", block(V3::ZERO, v3(1., 0.7, 0.5))), ("sphere", sphere(V3::ZERO, 1., 24)), ("pipe", pipe(0.6, 0.8, 1., 40)), ("bracket", bracket()), ("star", star(7)),
        ("torus", torus(0.7, 0.25, 48, 20)), ("nested shells", shells), ("crossed bars", bars)]
}
fn known() {
    let m = block(V3::ZERO, v3(1., 0.7, 0.5));
    assert!(near(volume(&m), 2.8));
    let h = check("box", &m, Plane::through(X * 0.3, X), &PLAIN);
    assert!(near(h.area, 1.4) && near(volume(&h.front), 0.7 * 1.4) && h.back.v[h.back_skin..].iter().all(|v| v.albedo == PLAIN.color && v.attrs == PLAIN.attrs));
    // Corners, edges and whole faces that lie in the plane.
    let corner = check("box corner", &m, Plane::through(v3(1., 0.7, 0.5), unit(v3(1., 1., 1.))), &PLAIN);
    assert!(corner.front.v.is_empty() && vertex_bytes(&corner.back.v) == vertex_bytes(&m.v));
    let edge = check("box edges", &m, Plane::through(v3(1., 0.7, 0.), v3(0.7, -1., 0.)), &PLAIN);
    assert!(near(volume(&edge.back), 1.4) && near(edge.area, 2. * (1f64 + 0.49).sqrt()));
    for (n, d) in [(X, 1.), (Y, 0.7), (Z, 0.5)] {
        let far = check("box face", &m, Plane { n, d }, &PLAIN);
        assert!(far.front.v.is_empty() && far.area == 0. && vertex_bytes(&far.back.v) == vertex_bytes(&m.v));
        let close = check("box face", &m, Plane { n, d: -d }, &PLAIN);
        assert!(close.back.v.is_empty() && close.area == 0. && vertex_bytes(&close.front.v) == vertex_bytes(&m.v));
    }
    // A ledge in the plane belongs to whatever it is a face of.
    let b = bracket();
    let floor = check("bracket floor", &b, Plane::through(Y * -0.5, Y), &PLAIN);
    assert!(near(floor.area, 0.9 * 1.2) && near(volume(&floor.back), 2. * 0.5 * 1.2));
    let roof = check("bracket upside down", &b, Plane::through(Y * -0.5, -Y), &PLAIN);
    assert!(near(roof.area, floor.area) && near(volume(&roof.front), volume(&floor.back)));
    let arms = check("bracket arms", &b, Plane::through(Y * 0.2, Y), &PLAIN);
    assert!(near(arms.area, 0.9 * 1.2));
    let across = check("bracket across", &b, Plane::through(Z * 0.1, Z), &PLAIN);
    assert!(near(across.area, 2. * 0.5 + 0.9 * 1.5));
    let s = star(7);
    let across = check("star", &s, Plane::through(Z * 0.1, Z), &PLAIN);
    assert!(near(across.area, volume(&s)));
    // A pipe stays hollow, cut across and lengthwise.
    let p = pipe(0.6, 0.8, 1., 64);
    let ring = 0.5 * 64. * (TAU as f64 / 64.).sin() * (0.8f64 * 0.8 - 0.6 * 0.6);
    assert!(near(volume(&p), 2. * ring));
    let across = check("pipe across", &p, Plane::through(Y * 0.25, Y), &PLAIN);
    assert!(near(across.area, ring) && across.back.v[across.back_skin..].iter().all(|v| length(v.pos().xz()) > 0.598));
    let along = check("pipe lengthwise", &p, Plane::through(V3::ZERO, X), &PLAIN);
    assert!(near(along.area, 2. * 2. * 0.2) && along.back.v[along.back_skin..].iter().all(|v| v.z.abs() > 0.5999));
    let edge = check("pipe wall", &p, Plane::through(X * 0.7, X), &PLAIN);
    assert!((edge.area - 4. * (0.64f64 - 0.49).sqrt()).abs() < 0.01);
    // One plane makes two rings of a ring.
    let t = torus(0.7, 0.25, 64, 32);
    let flat = check("torus flat", &t, Plane::through(V3::ZERO, Y), &PLAIN);
    let disc = 0.5 * 64. * (TAU as f64 / 64.).sin();
    assert!(near(flat.area, disc * (0.95f64 * 0.95 - 0.45 * 0.45)) && near(volume(&flat.back), volume(&flat.front)));
    let two = check("torus in two", &t, Plane::through(V3::ZERO, X), &PLAIN);
    let small = 0.5 * 32. * (TAU as f64 / 32.).sin() * 0.0625;
    assert!(near(two.area, 2. * small), "{} {}", two.area, 2. * small);
    // Four shells: ball, hollow, smaller ball, hollow.
    let n = &shapes()[6].1;
    let h = check("nested shells", n, Plane::through(V3::ZERO, Z), &PLAIN);
    assert!((h.area / (PI as f64 * (1. - 0.49 + 0.25 - 0.04)) - 1.).abs() < 0.03, "{}", h.area);
    // Half the faces of an engine block are wound inwards. It is closed all the same.
    let mut odd = Mesh::default();
    odd.block(V3::ZERO, v3(1., 0.7, 0.5), GREY, METAL);
    odd.block(V3::ZERO, v3(0.5, 0.4, 0.3), GREY, METAL);
    let h = slice(&odd, Plane::through(X * 0.3, X), &PLAIN).unwrap();
    assert!(near(h.area, 1.4 - 0.48) && near(area(&h.back.v[h.back_skin..]), h.area) && near(area(&h.front.v[h.front_skin..]), h.area));
    println!("Known solids: volumes and faces as computed by hand, corners, edges and faces in the plane included");
}
fn random(seed: u32, trials: usize) {
    let mut r = RNG::new(seed);
    let mut worst = 0f64;
    let (mut cuts, mut missed) = (0, 0);
    for (name, m) in shapes() {
        let points: Vec<V3> = m.v.iter().map(|v| v.pos()).collect();
        let whole = volume(&m);
        for trial in 0..trials {
            let some = |r: &mut RNG| points[r.pick(points.len() as i32) as usize];
            let n = unit(v3(r.range(-1., 1.), r.range(-1., 1.), r.range(-1., 1.)));
            let plane = match trial % 4 {
                // Through one, two or three of its own corners.
                0 => Plane::through(some(&mut r), n),
                1 => { let (a, b) = (some(&mut r), some(&mut r)); Plane::through(a, cross(b - a, n)) }
                2 => { let (a, b, c) = (some(&mut r), some(&mut r), some(&mut r)); Plane::through(a, cross(b - a, c - a)) }
                _ => Plane::through(n * r.range(-0.9, 0.9), n),
            };
            if length(plane.n) < 0.5 { missed += 1; continue; }
            let h = check(name, &m, plane, &PLAIN);
            worst = worst.max((volume(&h.back) + volume(&h.front) - whole).abs() / whole);
            cuts += 1;
            // Cut the halves again and again, also along the face just made.
            let mut left = vec![h.back, h.front];
            for turn in 0..if trial % 5 == 0 { 3 } else { 0 } {
                let n = unit(v3(r.range(-1., 1.), r.range(-1., 1.), r.range(-1., 1.)));
                let cut = if turn == 1 { plane } else { Plane::through(points[r.pick(points.len() as i32) as usize] * 0.7, n) };
                left = left.into_iter().filter(|m| !m.v.is_empty() && volume(m) > 1e-3 * whole).flat_map(|m| { cuts += 1; let h = check(name, &m, cut, &PLAIN); [h.back, h.front] }).collect();
            }
        }
    }
    println!("Random planes: {cuts} cuts, {missed} without a direction, volume off by {worst:.1e} at most");
}
fn refused() {
    let mut m = sphere(V3::ZERO, 1., 12);
    let lost = m.v.chunks_exact(3).position(|t| t.iter().any(|v| v.y > 0.2) && t.iter().any(|v| v.y < 0.2)).unwrap_or(0);
    let t = m.v.chunks_exact(3).map(|t| (t.iter().fold(9f32, |a, v| min(a, v.y)), t.iter().fold(-9f32, |a, v| max(a, v.y)))).nth(lost).unwrap();
    m.v.drain(lost * 3..lost * 3 + 3);
    let y = 0.5 * (t.0 + t.1);
    assert_eq!(slice(&m, Plane::through(Y * y, Y), &PLAIN).err(), Some(Flaw::Open { gaps: 1 }));
    assert_eq!(behind(&m, Plane::through(Y * y, Y), &PLAIN).err(), Some(Flaw::Open { gaps: 1 }));
    // The same skin is fine wherever the plane passes the hole by.
    assert!(slice(&m, Plane::through(Y * -0.6, Y), &PLAIN).is_ok());
    let mut rods = Mesh::default();
    for i in 0..3 { rods.rod(v3(i as f32, 0., 0.), v3(i as f32, 1., 0.), 0.3, 0.2, 9, GREY, TIMBER); }
    assert_eq!(slice(&rods, Plane::through(Z * 0.01, Z), &PLAIN).err(), Some(Flaw::Open { gaps: 3 }));
    assert!(slice(&rods, Plane::through(Y * 0.4, Y), &PLAIN).is_ok());
    assert!(slice(&Mesh::default(), Plane::through(V3::ZERO, X), &PLAIN).is_ok_and(|h| h.back.v.is_empty() && h.front.v.is_empty()));
    println!("Open skins refused, with their gaps counted");
}

/// Matter whose skin may have gaps, closed straight across.
struct Torn;
impl Inside for Torn {
    fn fill(&self, _: V3) -> Option<Fill> { Some(PLAIN) }
    fn gap(&self, _: &[Vertex]) -> Gap { Gap::Straight }
}
/// Skins with cracks, turned faces and open ends still show a whole section.
fn mended() {
    let mut r = RNG::new(3);
    let ball = sphere(V3::ZERO, 1., 24);
    let whole = slice(&ball, Plane::through(X * 0.1, X), &PLAIN).unwrap().area;
    let (mut worst, mut open) = (0f64, 0);
    for turned in [0., 0.3] { for _ in 0..40 {
        let mut m = ball.clone();
        for t in m.v.chunks_exact_mut(3) {
            for v in t.iter_mut() { let p = v.pos() + v3(r.f() - 0.5, r.f() - 0.5, r.f() - 0.5) * 0.002; v.set_pos(p); }
            if r.chance(turned) { t.swap(0, 1); }
        }
        let h = slice(&m, Plane::through(X * 0.1, X), &Torn).unwrap();
        open += slice(&m, Plane::through(X * 0.1, X), &PLAIN).is_err() as i32;
        worst = worst.max((h.area / whole - 1.).abs());
    } }
    // A straight stem of open lengths, cut along its middle.
    let mut stem = Mesh::default();
    for i in 0..5 { let y = i as f32; stem.rod(Y * y, Y * (y + 1.), 0.30 - 0.01 * y, 0.29 - 0.01 * y, 24, GREY, TIMBER); }
    let along = slice(&stem, Plane::through(Z * 0.001, Z), &Torn).unwrap().area;
    println!("Torn skins: {open} of 80 refused when closed ones are asked for, area off by {:.3}% at most when mended, a stem shows {along:.3} of 2.750", worst * 100.);
    assert!(open == 80 && worst < 0.001 && (along - 2.75).abs() < 0.03);
}

/// Layers with a round hole through them, sampled finely.
struct Layers { step: f32, asked: RefCell<Vec<V3>>, marked: Cell<usize> }
impl Layers { fn solid(p: V3) -> bool { length(v2(p.x - 0.3, p.z)) > 0.15 } }
impl Inside for Layers {
    fn fill(&self, p: V3) -> Option<Fill> {
        self.asked.borrow_mut().push(p);
        Layers::solid(p).then(|| Fill { color: hex((p + 1.) * 100.), attrs: STEEL })
    }
    fn detail(&self) -> f32 { self.step }
    fn mark(&self, _: &mut Vertex) { self.marked.set(self.marked.get() + 1); }
}
fn fine() {
    for step in [0.1f32, 0.03] { for (name, m) in shapes() {
        let plane = Plane::through(Y * 0.13, unit(v3(0.12, 1., 0.2)));
        let coarse = check(name, &m, plane, &PLAIN);
        let same = Same { step };
        let h = check(name, &m, plane, &same);
        assert!(near(h.area, coarse.area), "{name}: {} against {}", h.area, coarse.area);
        let cap = &h.back.v[h.back_skin..];
        let sides: Vec<f32> = cap.chunks_exact(3).flat_map(|t| (0..3).map(|k| distance(t[k].pos(), t[(k + 1) % 3].pos()))).collect();
        let (long, mean) = (sides.iter().copied().fold(0., f32::max), sides.iter().sum::<f32>() / sides.len() as f32);
        assert!(long < 1.52 * step, "{name}: a side of {long} at {step}");
        assert!(sides.len() < 60 || mean > 0.45 * step, "{name}: {mean} on average at {step}");
            let mut shape: Vec<f32> = cap.chunks_exact(3).map(|t| {
            let (a, b, c) = (t[0].pos(), t[1].pos(), t[2].pos());
            2. * 3f32.sqrt() * length(cross(b - a, c - a)) / (distance_squared(a, b) + distance_squared(b, c) + distance_squared(c, a))
        }).collect();
        shape.sort_by(f32::total_cmp);
        println!("  {name} at {step}: {:5} faces, sides {mean:.3} on average and {long:.3} at most, evenness {:.2} in the median, {:.2} at the fifth percentile", shape.len(), shape[shape.len() / 2], shape[shape.len() / 20]);
        assert!(shape[shape.len() / 2] > 0.75);
        for v in cap { let k = Same::color(v.pos()); assert!((0..3).all(|i| (v.albedo >> (8 * i) & 255).abs_diff(k >> (8 * i) & 255) <= 1)); }
    } }
    // A hole in the matter is a hole in the face, with an even border.
    let m = block(V3::ZERO, v3(1., 0.7, 0.5));
    let inside = Layers { step: 0.03, asked: RefCell::default(), marked: Cell::new(0) };
    let h = slice(&m, Plane::through(Y * 0.1, Y), &inside).unwrap();
    let hole = PI as f64 * 0.15 * 0.15;
    assert!((h.area - (2. - hole)).abs() < 0.03 * hole, "{} for {}", h.area, 2. - hole);
    let border = h.back.v[h.back_skin..].iter().map(|v| length(v2(v.x - 0.3, v.z))).fold(9f32, min);
    assert!((border - 0.15).abs() < 5e-5);
    let asked = inside.asked.borrow();
    assert!(asked.iter().all(|p| (p.y - 0.1).abs() < 1e-6 && p.x.abs() <= 1. && p.z.abs() <= 0.5));
    let cells: std::collections::HashSet<(i32, i32)> = asked.iter().map(|p| ((p.x / 0.05).floor() as i32, (p.z / 0.05).floor() as i32)).collect();
    println!("Fine faces: {} places asked over {} of 800 cells, {} vertices marked, hole of {:.4} for {hole:.4}", asked.len(), cells.len(), inside.marked.get(), 2. - h.area);
    assert!(cells.len() >= 800);
}
/// Rings of two materials about an axis, each with its own colour.
struct Rings { step: f32 }
impl Inside for Rings {
    fn fill(&self, p: V3) -> Option<Fill> { Some(if length(p.xz()) < 0.4 { Fill { color: 0xffffff, attrs: STEEL } } else { Fill { color: 0, attrs: STONE } }) }
    fn detail(&self) -> f32 { self.step }
}
/// Several materials in one face, and several bodies in one cut.
fn fitted() {
    let ball = sphere(V3::ZERO, 1., 40);
    let h = check("rings", &ball, Plane::through(V3::ZERO, Y), &Rings { step: 0.05 });
    let cap = &h.back.v[h.back_skin..];
    assert!(cap.chunks_exact(3).all(|t| t[0].attrs == t[1].attrs && t[1].attrs == t[2].attrs), "a face shows one material");
    assert!(cap.iter().all(|v| v.albedo == if v.attrs == STEEL { 0xffffff } else { 0 }), "no colour runs over the border");
    let core: Vec<Vertex> = cap.iter().copied().filter(|v| v.attrs == STEEL).collect();
    assert!((area(&core) / (PI as f64 * 0.16) - 1.).abs() < 0.005, "{}", area(&core));
    // A pin through a ball, a block that reaches out of it and one outside.
    let (pin, bar, far) = (block(V3::ZERO, v3(0.1, 1.5, 0.1)), block(v3(1., 0., 0.), v3(0.4, 0.2, 0.2)), block(v3(3., 0., 0.), v3(0.4, 0.2, 0.2)));
    let bodies = [&pin, &bar, &far, &ball].map(|skin| Body { skin, inside: &PLAIN });
    let whole = slice(&ball, Plane::through(V3::ZERO, Y), &PLAIN).unwrap().area;
    let cut = slice_all(&bodies, Plane::through(V3::ZERO, Y)).unwrap();
    let reach = cut[1].back.v[cut[1].back_skin..].iter().filter(|v| length(v.pos()) < 0.999).count();
    let shared = whole - cut[3].area - 0.04;
    println!("Fitted: a ball of {whole:.4} shows {:.4} beside a pin of {:.4} and a bar of {:.4}, {shared:.4} of it inside", cut[3].area, cut[0].area, cut[1].area);
    assert!(near(cut[0].area, 0.04) && near(cut[1].area, 0.32) && near(cut[2].area, 0.32) && reach > 0);
    assert!(shared > 0.14 && shared < 0.16);
    let cap = &cut[3].back.v[cut[3].back_skin..];
    assert!(near(area(cap), cut[3].area) && cap.iter().all(|v| max(v.x.abs(), v.z.abs()) > 0.0999));
    // Two bodies with the very same outline.
    let slant = Plane::through(V3::ZERO, unit(v3(1., 2., 3.)));
    let twins = slice_all(&[Body { skin: &ball, inside: &PLAIN }; 2], slant).unwrap();
    assert!(twins[0].area == slice(&ball, slant, &PLAIN).unwrap().area && twins[1].area <= twins[0].area);
}
struct Patched(Gap);
impl Inside for Patched {
    fn fill(&self, _: V3) -> Option<Fill> { Some(PLAIN) }
    fn gap(&self, _: &[Vertex]) -> Gap { self.0 }
}
fn patched() {
    let mut rod = Mesh::default();
    rod.rod(V3::ZERO, Y, 0.3, 0.3, 12, GREY, TIMBER);
    let plane = Plane::through(V3::ZERO, Z);
    assert_eq!(slice(&rod, plane, &Patched(Gap::Flaw)).err(), Some(Flaw::Open { gaps: 1 }));
    let h = slice(&rod, plane, &Patched(Gap::Straight)).unwrap();
    assert!(near(h.area, 0.6) && slice(&rod, plane, &Patched(Gap::Sheet)).unwrap().area == 0.);
}
struct Same { step: f32 }
impl Same { fn color(p: V3) -> C { hex((p + 1.) * 100.) } }
impl Inside for Same {
    fn fill(&self, p: V3) -> Option<Fill> { Some(Fill { color: Self::color(p), attrs: STEEL }) }
    fn detail(&self) -> f32 { self.step }
}
/// New points on the skin carry everything between the ends of their edge.
fn carried() {
    let mut m = Mesh::default();
    m.rod(V3::ZERO, Y * 2., 0.3, 0.3, 12, 0x76503c, TIMBER);
    let s = Stock::grown(V3::ZERO, Y * 2., 1., Species::Oak, 4);
    for v in &mut m.v { s.mark(v); }
    let h = slice(&m, Plane::through(Y * 0.77, Y), &PLAIN).unwrap();
    for v in &h.back.v[..h.back_skin] {
        let g = v.grain().expect("bark keeps its place in the stem");
        assert!(distance(g.p, s.local(v.pos())) < 0.0045 && g.species == Species::Oak && v.attrs & 255 == TIMBER);
    }
    let mut ball = sphere(V3::ZERO, 1., 16);
    for v in &mut ball.v { let p = v.pos(); v.face(unit(p)); v.tint(hex((p + 1.) * 120.)); }
    let kept: std::collections::HashSet<[u8; 24]> = ball.v.iter().map(|v| vertex_bytes(std::slice::from_ref(v)).try_into().unwrap()).collect();
    let plane = Plane::through(Y * 0.31, unit(v3(0.2, 1., 0.1)));
    let h = slice(&ball, plane, &PLAIN).unwrap();
    let mut new = 0;
    for (m, skin) in [(&h.back, h.back_skin), (&h.front, h.front_skin)] { for v in &m.v[..skin] {
        if kept.contains::<[u8; 24]>(vertex_bytes(std::slice::from_ref(v)).try_into().unwrap()) { continue; }
        new += 1;
        assert!(plane.above(v.pos()).abs() < 1e-6 && dot(v.normal_vector(), unit(v.pos())) > 0.99);
        assert!(distance(rgb(v.albedo), (v.pos() + 1.) * 120.) < 3.);
    } }
    println!("Skin: {new} new corners with the grain, normal and colour of their place, the rest bit for bit");
}
fn speed() {
    // 150,000 faces in forty shells, as the parts of a machine are.
    let mut m = Mesh::default();
    for i in 0..40 { m.v.extend(torus(0.3 + 0.01 * i as f32, 0.004, 75, 25).v.iter().map(|v| { let mut v = *v; v.y += 0.02 * i as f32; v })); }
    let one = torus(0.7, 0.25, 387, 194);
    // The worst outline: thousands of teeth in one ring, with holes.
    let mut teeth = star(2000);
    for i in 0..60 { teeth.v.extend(flipped(block({ let a = i as f32 * 0.7; v3(a.cos(), a.sin(), 0.) * (0.05 + 0.005 * i as f32) }, v3(0.01, 0.01, 0.4))).v); }
    let slant = Plane::through(V3::ZERO, unit(v3(1., 0.1, 0.05)));
    for (name, m, plane) in [("forty shells", &m, slant), ("one shell", &one, slant), ("4000 teeth and 60 holes", &teeth, Plane::through(Z * 0.1, Z))] {
        let best = |f: &dyn Fn()| (0..12).map(|_| { let t = Instant::now(); f(); t.elapsed().as_secs_f64() * 1e3 }).fold(f64::MAX, f64::min);
        let (a, b) = (best(&|| { std::hint::black_box(slice(m, plane, &PLAIN).unwrap()); }), best(&|| { std::hint::black_box(behind(m, plane, &PLAIN).unwrap()); }));
        let v = best(&|| { std::hint::black_box(volume(m)); });
        let fine = Same { step: if name.starts_with('4') { 0.02 } else { 0.004 } };
        let h = slice(m, plane, &fine).unwrap();
        let f = best(&|| { std::hint::black_box(behind(m, plane, &fine).unwrap()); });
        println!("{name}, {} faces: slice {a:.2} ms, behind {b:.2} ms, volume {v:.2} ms, behind with {} fine faces {f:.2} ms", m.v.len() / 3, (h.back.v.len() - h.back_skin) / 3);
        assert!(a < 40. && b < 30., "far slower than expected");
    }
}
fn main() {
    // A longer search, by hand.
    if std::env::args().any(|a| a == "search") { for seed in 0..40 { random(seed, 600); } return; }
    known();
    carried();
    refused();
    mended();
    fitted();
    patched();
    fine();
    random(71, 260);
    speed();
}
