use hewn::bed::*;
use hewn::contact::*;
use hewn::shaping::*;
use hewn::stone_contact::*;
use hewn::vertex_runs::*;
use hewn::wood_grid::*;
use std::sync::Arc;

/// The scalar search starts at the containing cell, then visits neighbours
/// in row order. Points on bisectors must select the same cell on both paths.
fn scalar_site(bed: &Bed, p: V2) -> i32 {
    if !Bed::inside(p) { return -1; }
    let x = (((p.x - Bed::X0) * Bed::PER_METRE as f32) as i32).min(Bed::COLS - 1);
    let z = (((p.y - Bed::Z0) * Bed::PER_METRE as f32) as i32).min(Bed::ROWS - 1);
    let mut best = Bed::index(x, z);
    let mut closest = length_squared(bed.sites[best as usize] - p);
    for r in 1..=2 {
        for j in z - r..=z + r {
            for i in x - r..=x + r {
                let id = Bed::index(i, j);
                if id < 0 { continue; }
                let d = length_squared(bed.sites[id as usize] - p);
                if d < closest { closest = d; best = id; }
            }
        }
        if closest < Bed::PITCH * Bed::PITCH { break; }
    }
    best
}

fn terrain() {
    let mut bed = Bed { style: BedStyle::Joined, ..Default::default() };
    bed.sites = (0..Bed::COUNT).map(|id| bed.centre(id % Bed::COLS, id / Bed::COLS)).collect();
    let check = |p: V2| assert!(bed.at(p) == scalar_site(&bed, p));
    let mut random = RNG::new(87);
    for j in 0..Bed::ROWS {
        for i in 0..Bed::COLS {
            let site = |i, j| bed.sites[Bed::index(i, j) as usize];
            check(Bed::corner(i, j));
            check(site(i, j));
            let (x, y) = (random.f(), random.f());
            check(Bed::corner(i, j) + v2(x, y) * Bed::PITCH);
            if i + 1 < Bed::COLS { check(0.5 * (site(i, j) + site(i + 1, j))); }
            if j + 1 < Bed::ROWS { check(0.5 * (site(i, j) + site(i, j + 1))); }
        }
    }
    check(v2(Bed::X0 - 1., Bed::Z0));
    check(v2(Bed::X1, Bed::Z1));
    let inward = |x: f32| if x > 0. { x.next_down() } else { x.next_up() };
    check(v2(inward(Bed::X1), inward(Bed::Z1)));
}

fn layers() {
    for taper in [false, true] {
        for links in [false, true] {
            let (r0, r1) = if taper { (0.043, 0.012) } else { (0.012, 0.043) };
            let profile = Arc::new(WoodProfile::new(0.121, r0, r1, 11, 27, 31, 29, 0.004));
            let mut field = WoodField::new(profile, links);
            let check = |f: &WoodField| {
                let mut out = vec![255u8; f.stride as usize + 1];
                for j in -1..=f.rows.len() as i32 {
                    f.layer(j, &mut out);
                    assert!(out[f.stride as usize] == 255);
                    for c in 0..f.stride { assert!(out[c as usize] == f.at_row(j, c)); }
                }
            };
            check(&field);
            for j in (0..31).step_by(2) {
                for c in [0, 127, 128, 411, field.stride - 1] { field.set(j * field.stride + c, if links { 15 } else { 1 }); }
            }
            let snapshot = field.clone();
            field.set(8 * field.stride + 128, 0);
            field.mask(3, 25);
            check(&snapshot);
            check(&field);
        }
    }
}

struct Surface;
impl TimberWorld for Surface {
    fn ground(&self, _: f32, _: f32) -> f32 { -0.2 }
    fn anchor_shift(&self, id: u32) -> f32 { if id == 1 { 0.03 } else { -0.01 } }
}
fn stone() {
    let world = Surface;
    let (mut all, mut dense) = (Mesh::default(), StoneContact::default());
    // Keep the reference meshes below the subdivision threshold. Splitting
    // one broad cell into ordered batches preserves contact tie breaking.
    let mut random = RNG::new(37);
    let reference: [StoneContact; 6] = std::array::from_fn(|_| {
        let mut batch = Mesh::default();
        for i in 0..96u32 {
            let p = v3(random.range(0.002, 0.307), random.range(0., 0.05), random.range(0.002, 0.307));
            let size = if i % 12 != 0 { 0.008 } else { 0.024 };
            batch.tri(p, p + Z * size + Y * 0.003, p + X * size - Y * 0.001, 0, STONE | ((i % 3) << 16));
        }
        all.v.extend_from_slice(&batch.v);
        let mut contact = StoneContact::default();
        contact.max_lift(0.03);
        contact.build(&batch);
        contact
    });
    dense.max_lift(0.03);
    dense.build(&all);
    let mut hits = 0;
    for n in 0..6000 {
        let x = if n % 5 != 0 { random.range(-0.01, 0.33) } else { (n % 16) as f32 / 48. };
        let a = v3(x, random.range(-0.01, 0.09), random.range(0., 0.33));
        let side = [0.004, 0.018, 0.075][n % 3];
        let (b, c) = (a + X * side + Y * 0.001, a + Z * side - Y * 0.002);
        let (mut actual, mut expected) = (StoneOverlap::default(), StoneOverlap::default());
        dense.intersect(&world, a, b, c, &mut actual);
        let (mut normal, mut target, mut h) = (Y, Y, -0.2);
        for contact in &reference {
            contact.intersect(&world, a, b, c, &mut expected);
            h = contact.height_n(&world, a.xz(), h, &mut target);
        }
        assert!(dense.height_n(&world, a.xz(), -0.2, &mut normal) == h && normal == target);
        assert!(actual.gap == expected.gap && actual.point == expected.point);
        assert!(actual.normal == expected.normal);
        hits += (expected.gap < 0.0015) as i32;
    }
    assert!(hits > 500);
}

fn traces() {
    let (mut index, mut mesh, mut rng) = (ContactIndex::default(), Mesh::default(), RNG::new(619));
    let append = |mesh: &mut Mesh, rng: &mut RNG, count: u32| for i in 0..count {
        let p = v3(rng.range(0.02, 0.92), rng.range(0., 1.), rng.range(0.02, 0.92));
        let anchor = if i % 64 < 48 { 1 } else { i % 3 };
        mesh.tri(p, p + Z * 0.08, p + X * 0.08, 0, STONE | (anchor << 16));
    };
    append(&mut mesh, &mut rng, 509);
    index.build(&mesh, 0, true);
    for pass in 0..4 {
        index.shifts = vec![0.15 * pass as f32, -0.2 * pass as f32];
        // Erase a partial run, then exercise a short and a longer suffix.
        if pass > 0 {
            let keep = if pass == 1 { 237 } else { 23 };
            mesh.v.truncate(keep * 3);
            append(&mut mesh, &mut rng, if pass == 2 { 4 } else { 315 });
            index.build(&mesh, keep as i32 * 3, true);
        }
        let mut hits = 0;
        for _ in 0..1500 {
            let a = v3(rng.f(), rng.range(0.2, 1.7), rng.f());
            let b = a + v3(rng.range(-0.15, 0.15), -rng.range(0.1, 1.2), rng.range(-0.15, 0.15));
            let (mut expected, mut actual, mut limit) = (-1, -1, 1.00001);
            for (k, t) in mesh.v.chunks_exact(3).enumerate() {
                let mut p = t[0].pos();
                let (v, w) = (t[1].pos() - p, t[2].pos() - p);
                p.y += index.offset(&t[0]);
                let tri = ContactTriangle { p, v, w, normal: cross(v, w), face: 3 * k as i32 };
                if tri.trace(a, b - a, &mut limit) { expected = tri.face; }
            }
            let mut point = V3::ZERO;
            let hit = index.trace_face(&mesh, a, b, &mut point, &mut actual);
            assert!(hit == (limit <= 1.));
            if hit {
                hits += 1;
                assert!(actual == expected && point == a + (b - a) * limit);
            }
        }
        assert!(hits > 5);
    }
}

fn poses() {
    let (mut source, mut actual) = (Mesh::default(), Mesh::default());
    source.rod(V3::ZERO, Y, 0.1, 0.03, 23, 0x483921, TIMBER);
    actual.tri(V3::ZERO, X, Z, 0, GRASS);
    let mut expected = actual.clone();
    let size = |i: usize| if i % 7 != 0 { source.v.len() - i % 3 } else { 0 };
    let pose = |i: usize| shaping::along(X * i as f32, Y + Z * (0.01 * i as f32));
    append_runs(&mut actual, 161, size, |i, out| shaping::rigid_vertices(out, &source.v[..size(i)], &pose(i)));
    for i in 0..161 {
        let frame = pose(i);
        for v in &source.v[..size(i)] {
            expected.v.push(Vertex::new(frame.point(v.pos()), frame.direction(shaping::normal(v)), v.albedo, v.attrs));
        }
    }
    assert!(vertex_bytes(&actual.v) == vertex_bytes(&expected.v));
}

fn main() {
    terrain();
    layers();
    stone();
    traces();
    poses();
    println!("Terrain, grain layers, dense stone contacts, indexed rays and rigid poses match scalar references.");
}
