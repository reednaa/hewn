use hewn::grass_pose::*;
use hewn::kerf::kerf::detail::Polygon;
use hewn::voronoi::*;

fn area(q: &[V3]) -> f32 {
    let mut vector = V3::ZERO;
    for t in q[1..].windows(2) { vector += cross(t[0] - q[0], t[1] - q[0]); }
    length(vector) * 0.5
}
/// Visit every candidate row in increasing order, including exact ties.
fn reference(p: V3) -> V3 {
    let k = p.z.floor() as i32;
    let (mut best, mut at) = (f32::INFINITY, v3(0., p.y.floor(), 0.));
    for j in k - 1..=k + 1 {
        let x = p.x - stagger(j);
        let i = x.floor() as i32;
        let d = sq(p.z - (j as f32 + 0.5)) + sq(x - (i as f32 + 0.5));
        if d < best { best = d; at = v3(i as f32, p.y.floor(), j as f32); }
    }
    at
}
fn main() {
    let mut r = RNG { seed: 97344 };
    let mut checked = 0;
    for z in -360..=360 {
        let a = v3((z % 33) as f32, -3., z as f32);
        let footprint = Footprint::new(z);
        let mut cap = Polygon::default();
        footprint.panel(&mut cap, a, 1, 1);
        assert!(cap.points().len() == 6 && area(cap.points()) == 1.);
        for &q in cap.points() {
            for x in [q.x.next_down(), q.x, q.x.next_up()] {
                for z in [q.z.next_down(), q.z, q.z.next_up()] {
                    let p = v3(x, q.y, z);
                    assert_eq!(address(p), reference(p));
                }
            }
        }
        for axis in 0..4 { for sign in [1, -1] {
            let b = adjacent(a, axis, sign);
            assert!(adjacent(b, axis, -sign) == a);
            let (mut left, mut right) = (Polygon::default(), Polygon::default());
            footprint.panel(&mut left, a, axis, sign);
            Footprint::new(b.z as i32).panel(&mut right, b, axis, -sign);
            let (left, right) = (left.points(), right.points());
            assert!(left.len() == right.len());
            assert!(dot(face(left[0], left[1], left[2]), normal(a, axis, sign)) > 0.99999);
            for &p in left {
                assert!((distance(p, site(a)) - distance(p, site(b))).abs() < 1.0e-6);
                assert!(right.iter().filter(|&&q| q == p).count() == 1);
            }
            checked += 1;
        } }
    }
    for _ in 0..20000 {
        let q = v3(r.range(-46., 46.), r.range(-9., 3.), r.range(-54., 33.));
        let base = address(q);
        assert_eq!(base, reference(q));
        assert!(outside(base, q) < 0.00001);
        assert!(address(site(base)) == base);
        let d = distance_squared(q, site(base));
        for z in -2..=2 { for x in -2..=2 { assert!(d <= distance_squared(q, site(base + X * x as f32 + Z * z as f32)) + 0.00001); } }
    }
    // Partition sloping skin in one search bin, including negative rows.
    for z in -34..=34 {
        let origin = v3(3., 1., z as f32);
        let (x, v) = (X + 0.21 * Y, Z + 0.64 * Y);
        let quad = Polygon::of(&[origin, origin + x, origin + x + v, origin + v]);
        let mut total = 0.;
        partition(&quad, 3, 1, z, unit(cross(x, v)), |i, j, k, piece| {
            total += area(piece.points());
            for &p in piece.points() { assert!(outside(v3(i as f32, j as f32, k as f32), p) < 0.00002); }
        });
        assert!((total - area(quad.points())).abs() < 0.00002);
    }
    for id in 0..200 {
        let blade = Stem { base: v4(2., 0., -1., r.range(0.03, 0.72)), shape: v4(0.24, -0.18, 0.008, 0.004), color: 0, cell: id, bend: 0., phase: 0. };
        let n = blade.cells();
        let mut last = 0.;
        for k in 0..n {
            let a = blade.site(k, n);
            let mid = blade.interface_at(a);
            assert!(mid > a && a > last);
            if k + 1 < n { assert!(mid == 0.5 * (a + blade.site(k + 1, n))); }
            assert!(blade.interface_at(mid) == mid);
            last = mid;
        }
        assert!(last == 1. && blade.interface_at(0.5) == 0.5);
    }
    println!("  {checked} reciprocal faces, 20000 nearest-site queries, sloped skin and grass partitions verified.");
}
