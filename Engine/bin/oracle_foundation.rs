//! Compare with oracle/foundation.cpp built with -ffp-contract=off.
use hewn::{landscape::*, mesh::*, tessellation::*, voronoi};
struct H(u64);
impl H {
    fn u(&mut self, b: u32) { self.0 = (self.0 ^ b as u64).wrapping_mul(1099511628211); }
    fn i(&mut self, b: i32) { self.u(b as u32) }
    fn f(&mut self, f: f32) { self.u(f.to_bits()) }
    fn mesh(&mut self, m: &Mesh) { for v in &m.v { self.f(v.x); self.f(v.y); self.f(v.z); self.u(v.albedo); self.u(v.normal); self.u(v.attrs); } }
    fn done(&mut self, n: &str) { println!("{n} {:016x}", self.0); self.0 = 1469598103934665603; }
    fn grid(&mut self, q: &WoodGrid) {
        let mut l = vec![0u8; q.layer() as usize];
        for j in 0..q.ny {
            q.state.layer(j, &mut l); for &v in &l { self.i(v as i32); }
            q.bonds.layer(j, &mut l); for &v in &l { self.i(v as i32); }
        }
        q.changes(|i, v| { self.i(i); self.i(v as i32); });
    }
}
fn main() {
    let mut h = H(1469598103934665603);
    for seed in [7u64, 12, 99, 123456789012345, 3, 4, 5] {
        let mut g = WorldGenerator::new(seed); g.generate();
        for &e in &g.elevation { h.f(e); }
        let mut r = RNG::new(9);
        for _ in 0..20000 {
            let p = v2(r.range(-130., 130.), r.range(-130., 130.)); let y = g.height(p);
            h.f(y); h.u(g.tint(p, y)); h.f(g.moisture(p, y)); h.f(g.stratum(p, y)); h.i(WorldSpec::site_at(p));
        }
        h.done("generator");
    }
    for scene in 0..3 {
        let l = Landscape { scene, ..Default::default() }; let mut r = RNG::new(9);
        for _ in 0..50000 { let x = r.range(-30., 30.); let z = r.range(-30., 30.); let y = l.height(x, z); h.f(y); h.u(l.tint(x, z, y)); }
        h.done("landscape");
    }
    let mut m = Mesh::default(); let mut r = RNG::new(5);
    for _ in 0..500 {
        m.stone(&mut r, v3(1., 2., 3.), v3(0.5, 0.3, 0.4), 0x778899);
        let b = v3(r.f(), r.f(), 1.);
        m.rod_at(V3::ZERO, b, 0.2, r.f() * 0.1, 7, 0x123456, 2, 0.3);
        m.cuboid(V3::splat(1.), X, Y, Z, 3, 4);
    }
    h.mesh(&m); h.done("mesh");
    let l = Layout::default();
    for j in (0..640).step_by(3) { for i in (0..800).step_by(3) { for e in l.make(i, j, None).rim() { h.f(e.p.x); h.f(e.p.y); h.i(e.other); } } }
    h.done("layout");
    for big in [false, true] {
        let n = if big { 40 } else { 12 };
        let mut g = WoodGrid { nx: n, nz: n, ny: 90, grain: 771, ..Default::default() };
        g.initialize(0.36, if big { 0.07 } else { 0.02 }, if big { 0.05 } else { 0.022 }, 8);
        h.grid(&g); h.done("profile");
        let mut r = RNG::new(4);
        for i in 0..3000 {
            let id = r.pick(g.layer() * g.ny);
            let hit = if i % 3 != 0 { g.erase(id, true) } else { g.sever(id, i % 4) };
            h.i(hit as i32);
            h.f(g.offset(voronoi::site(v3(g.ix(id) as f32, g.iy(id) as f32, g.iz(id) as f32))));
            let p = v3(r.range(0., g.nx as f32), r.range(0., g.ny as f32), r.range(0., g.nz as f32));
            h.i(g.address(p));
        }
        h.grid(&g); h.done("erase");
        let s = WoodSplit { row: 45, first: 30, last: 60, height: (0..g.layer()).map(|_| 35 + r.pick(20)).collect() };
        for c in 0..g.layer() { s.faces(&g, c, |a, b, c, d| { h.i(a); h.i(b); h.i(c); h.i(d as i32); }); }
        h.done("faces");
        let (mut top, mut low) = (g.clone(), g.clone());
        s.retain(&mut top, true); s.retain(&mut low, false);
        h.grid(&top); h.grid(&low); h.i(top.shaft().0); h.i(low.shaft().1); h.done("split");
    }
}
