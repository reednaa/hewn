pub use crate::meadow::*;

pub fn mower_mesh(g: &mut Mesh, mower: &Mower) {
    if !mower.equipped { return; }
    let pose = &mower.pose;
    let (x, z) = (pose.right, -pose.front);
    let y = cross(z, x);
    let p = |a: f32, b: f32, c: f32| pose.center + a * x + b * y + c * z;
    const TYRE: C = 0x292a32;
    const IRON: C = 0x435059;
    const RED: C = 0xd44c25;
    const CREAM: C = 0xf4db96;
    const BRASS: C = 0xdd9a3f;
    let r = pose.rotor();
    let q = cross(r, y);
    g.cuboid(p(0., 0., 0.), r * Mower::RADIUS, y * 0.008, q * 0.037, 0x76838c, STEEL);
    g.rod(p(0., -0.018, 0.), p(0., 0.126, 0.), 0.028, 0.028, 8, IRON, METAL);
    g.rod(p(0., 0.041, 0.), p(0., 0.085, 0.), 0.397, 0.392, 24, 0x662719, METAL);
    g.rod(p(0., 0.084, 0.), p(0., 0.145, 0.), 0.393, 0.332, 24, RED, METAL);
    let mut slab = |at: V3, w: f32, h: f32, d: f32, color: C, m: u32| g.cuboid(at, x * w, y * h, z * d, color, m);
    slab(p(0., 0.135, 0.), 0.325, 0.041, 0.254, RED, METAL);
    slab(p(0., 0.209, -0.015), 0.216, 0.052, 0.157, IRON, METAL);
    for k in 0..5 { slab(p(0., 0.184 + 0.018 * k as f32, -0.015), 0.232, 0.006, 0.174, if k == 4 { CREAM } else { TYRE }, METAL); }
    slab(p(0., 0.177, 0.226), 0.178, 0.024, 0.052, RED, METAL);
    let (light, m) = if mower.powered { (0x71ff94, LAMP) } else { (0x484a40, METAL) };
    slab(p(0., 0.202, 0.222), 0.117, 0.006, 0.032, light, m);
    g.rod(p(0., 0.266, -0.024), p(0., 0.334, -0.024), 0.159, 0.145, 14, TYRE, METAL);
    g.rod(p(0., 0.332, -0.024), p(0., 0.34, -0.024), 0.079, 0.073, 12, BRASS, METAL);
    for k in 0..13 {
        let (s, c) = (TAU * k as f32 / 13.).sin_cos();
        let d = x * c + z * s;
        g.cuboid(p(0., 0.337, -0.024) + d * 0.113, d * 0.023, y * 0.005, cross(d, y) * 0.009, IRON, METAL);
    }
    let back = unit(v3(z.x, 0., z.z));
    let side = cross(Y, back);
    let grip = pose.center + back * 1.17 + Y * 0.717;
    for k in [-1f32, 1.] {
        for l in [-1f32, 1.] {
            let a = p(0., 0.119 - mower.clearance, l * 0.296);
            let b = a + x * (k * 0.397);
            g.rod(a, b, 0.021, 0.021, 6, TYRE, METAL);
            for (half, r, sides, color) in [(0.052, 0.127, 14, TYRE), (0.061, 0.081, 12, CREAM), (0.069, 0.037, 8, IRON)] {
                g.rod(b - x * half, b + x * half, r, r, sides, color, METAL);
            }
            for i in 0..13 {
                let (s, c) = (TAU * i as f32 / 13.).sin_cos();
                let u = y * c + z * s;
                g.cuboid(b + u * 0.125, x * 0.053, u * 0.005, cross(x, u) * 0.016, 0x393842, METAL);
            }
            g.rod(p(k * 0.29, 0.126, l * 0.148), b, 0.034, 0.03, 6, RED, METAL);
        }
        let (a, c) = (p(k * 0.24, 0.128, 0.207), grip + side * (k * 0.295));
        let b = blend(a, c, 0.81);
        g.rod(a, b, 0.022, 0.022, 7, 0xabb7b6, STEEL);
        g.rod(b, c, 0.026, 0.027, 7, TYRE, METAL);
        g.rod(a, blend(a, c, 0.24), 0.033, 0.026, 7, IRON, METAL);
    }
    g.rod(grip - side * 0.292, grip + side * 0.292, 0.031, 0.031, 9, TYRE, METAL);
    g.cuboid(grip + Y * 0.011, side * 0.096, Y * 0.036, back * 0.055, RED, METAL);
}
pub fn clipping_strip(g: &mut Mesh, meadow: &Meadow, c: &Cutting) {
    let source = &meadow.stems[c.source as usize];
    let ribbon = ClippedRibbon::new(source, c);
    if let Some(head) = meadow.flowers.carried(c) { meadow.flowers.draw(g, head, &Blossoms::clipped_frame(&ribbon)); }
    let tint = |t: f32| hex(rgb(source.color) * blend(v3(0.549, 0.608, 0.685), v3(1.19, 1.18, 1.057), t));
    let mut normal = Y;
    for (i, (p, start, end)) in ribbon.facets().enumerate() {
        if i % 2 == 0 {
            normal = face(p[0], p[2], p[1]);
            if normal.y < 0. { normal = -normal; }
        } else if start == 1. { break; }
        // The first two corners of a facet lie at `start`, the third at `end`.
        let (a, b) = (tint(start), tint(end));
        for (q, color) in p.into_iter().zip([a, a, b]) { g.v.push(Vertex::new(q, normal, color, GRASS)); }
    }
}
/// Settled strips are append only between ground edits. Keep them out of
/// the transient mesh and upload only the tail that landed this frame.
#[derive(Clone, Default, Debug)]
pub struct Litter { pub revision: i32, pub rendered: usize, pub mesh: Mesh }
impl Litter {
    pub fn update(&mut self, moving: &mut Mesh, meadow: &Meadow) {
        if self.revision != meadow.landing_revision || self.rendered > meadow.settled.len() {
            self.revision = meadow.landing_revision;
            self.rendered = 0;
            self.mesh.v.clear();
        }
        for c in &meadow.settled[self.rendered..] { clipping_strip(&mut self.mesh, meadow, c); }
        self.rendered = meadow.settled.len();
        for c in &meadow.airborne { clipping_strip(moving, meadow, c); }
    }
}
