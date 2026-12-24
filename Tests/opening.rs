//! Holes in a closed skin, checked against the volumes that they should have.
use engine::frames::Frame;
use engine::math::*;
use engine::mesh::{Mesh, Vertex};
use engine::opening::{self, Matter, Opened, Zone};
use engine::slicing::{self, Fill, Plane};
use std::collections::BTreeMap;
use std::time::Instant;

const GRID: f32 = 0.002;
/// Balls and tubes that are gone, each a line with a radius.
struct Holes(Vec<(V3, V3, f32)>);
impl Holes {
    fn deep(&self, p: V3) -> f32 {
        self.0.iter().map(|&(a, b, r)| { let d = b - a; let u = saturate(dot(p - a, d) / max(1e-12, length_squared(d))); r - distance(p, a + d * u) }).fold(f32::NEG_INFINITY, max)
    }
}
impl Matter for Holes {
    fn gone(&self, p: V3) -> f32 { self.deep(p) }
    fn wall(&self, p: V3, into: V3) -> Fill {
        // The matter that is left lies where the hole gets shallower.
        assert!(self.deep(p + into * 0.001) < self.deep(p - into * 0.001));
        Fill { color: 0xa04030, attrs: 7 }
    }
}
/// A ball with points shared between its faces.
fn ball(radius: f32, rows: u32) -> (Vec<V3>, Vec<[u32; 3]>) {
    let (n, m) = (2 * rows, rows);
    let mut p = vec![Y * radius];
    for i in 1..m { for j in 0..n { let (a, b) = (PI * i as f32 / m as f32, TAU * j as f32 / n as f32); p.push(v3(a.sin() * b.cos(), a.cos(), a.sin() * b.sin()) * radius); } }
    p.push(-Y * radius);
    let at = |i: u32, j: u32| 1 + (i - 1) * n + j % n;
    let mut t = Vec::new();
    for j in 0..n {
        t.push([0, at(1, j + 1), at(1, j)]);
        for i in 1..m - 1 { t.push([at(i, j), at(i, j + 1), at(i + 1, j + 1)]); t.push([at(i, j), at(i + 1, j + 1), at(i + 1, j)]); }
        t.push([at(m - 1, j), at(m - 1, j + 1), p.len() as u32 - 1]);
    }
    (p, t)
}
fn soup(points: &[V3], tris: &[[u32; 3]]) -> Mesh {
    let mut m = Mesh::default();
    for t in tris { let [a, b, c] = t.map(|i| points[i as usize]); for p in [a, b, c] { m.v.push(Vertex::new(p, face(a, b, c), 0xffffff, 1)); } }
    m
}
/// Every edge must be used once each way.
fn closed(s: &Opened) -> bool {
    let mut n: BTreeMap<(u32, u32), i32> = BTreeMap::new();
    for t in &s.tris { for i in 0..3 { let (a, b) = (t[i], t[(i + 1) % 3]); *n.entry((a.min(b), a.max(b))).or_insert(0) += if a < b { 1 } else { -1 }; } }
    n.values().all(|&n| n == 0)
}
/// The same with a single worker, which has nobody to share with.
fn alone() {
    if std::env::var_os("HEWN_WORKERS").is_some() { return; }
    let run = std::process::Command::new(std::env::current_exe().unwrap()).env("HEWN_WORKERS", "1").output().unwrap();
    assert!(run.status.success(), "One worker fails: {}", String::from_utf8_lossy(&run.stderr));
}
fn main() {
    alone();
    let radius = 0.05;
    let (points, tris) = ball(radius, 24);
    let whole = slicing::volume(&soup(&points, &tris));
    // Volume of the part of a small ball inside a large one, both on one axis.
    let lens = |r: f64, d: f64| { let big = radius as f64; std::f64::consts::PI * (big + r - d).powi(2) * (d * d + 2. * d * (r + big) - 3. * (r - big).powi(2)) / (12. * d) };
    let ball_of = |r: f64| 4. / 3. * std::f64::consts::PI * r.powi(3);
    let side = unit(v3(0.8, 0.3, 0.5));
    let cases: Vec<(&str, Holes, f64, usize)> = vec![
        ("nothing", Holes(vec![]), 0., 0),
        ("a bite", Holes(vec![(side * radius, side * radius, 0.014)]), lens(0.014, radius as f64), 1),
        ("two bites", Holes(vec![(side * radius, side * radius, 0.014), (-side * radius, -side * radius, 0.010)]), lens(0.014, radius as f64) + lens(0.010, radius as f64), 2),
        ("a bore right through", Holes(vec![(-side * 0.07, side * 0.07, 0.008)]), ball_of(radius as f64) - ball_of(((radius as f64).powi(2) - 0.008f64.powi(2)).sqrt()), 2),
        ("a bubble", Holes(vec![(side * 0.01, side * 0.01, 0.015)]), ball_of(0.015), 0),
    ];
    for (name, holes, gone, rings) in cases {
        // Matter comes in cells of two millimetres.
        let mut cells = Vec::new();
        for x in -30..30 { for y in -30..30 { for z in -30..30 {
            let p = (v3(x as f32, y as f32, z as f32) + 0.5) * GRID;
            if length(p) < radius + GRID && holes.deep(p) > -GRID { cells.push(p); }
        } } }
        let start = Instant::now();
        let zone = Zone::new(GRID, cells.iter().map(|&p| (p, true)));
        let s = opening::open(&points, &tris, &holes, &zone, &cells);
        let took = start.elapsed().as_secs_f64() * 1000.;
        let mesh = soup(&s.points, &s.tris);
        let lost = whole - slicing::volume(&mesh);
        println!("{name}: {} faces, {} of them wall, {} torn edges, {:.3} ml gone of {:.3} ml, {took:.1} ms", s.tris.len(), s.tris.len() - s.inner, s.seam.len(), lost * 1e6, gone * 1e6);
        assert!(closed(&s) && s.loose == 0, "{name} is not closed");
        assert!((lost - gone).abs() < 0.04 * gone + 1e-9, "{name}: {lost} is gone, not {gone}");
        assert_eq!((s.points.len(), s.points.len() - s.first), (s.origins.len(), s.wall.len()));
        assert_eq!(s.rim.is_empty(), rings == 0);
        // Every point knows where it came from.
        let (mut off, mut far) = (0f32, 0f32);
        for (i, (&p, o)) in s.points.iter().zip(&s.origins).enumerate() {
            assert!((o.share.iter().sum::<f32>() - 1.).abs() < 1e-5 && o.share.iter().all(|&s| s >= -1e-6));
            let from = o.mean(|k| points[k as usize]);
            if i < s.first { off = max(off, distance(p, from)); continue; }
            let best = tris.iter().map(|t| distance(p, opening::nearest(p, points[t[0] as usize], points[t[1] as usize], points[t[2] as usize]).0)).fold(f32::INFINITY, min);
            far = max(far, (distance(p, from) - best).abs());
        }
        println!("  skin points lie within {off:.1e} m of what they came from, wall points name the nearest place within {far:.1e} m");
        assert!(off < 1e-7 && far < 1e-7);
        // A skin that is only moved takes its hole along unchanged.
        let turn = Frame::new(v3(0.3, -0.2, 0.1), unit(v3(0.6, 0.8, 0.)), unit(v3(-0.8, 0.6, 0.)), Z);
        let now: Vec<V3> = points.iter().map(|&p| turn.point(p)).collect();
        let drift = s.follow(&points, &now).iter().zip(&s.points).map(|(&a, &b)| distance(a, turn.point(b))).fold(0., max);
        assert!(drift < 2e-6, "{name} drifts by {drift}");
        // And the plane that opens anything opens this too.
        let halves = slicing::slice(&mesh, Plane { n: v3(side.y, side.z, side.x), d: 0.003 }, &Fill { color: 0, attrs: 1 }).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let sum = slicing::volume(&halves.back) + slicing::volume(&halves.front);
        assert!((sum + lost - whole).abs() < 1e-5 * whole);
    }
}
