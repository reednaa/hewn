pub use crate::gear::*;
pub use crate::tool::*;
use crate::shaping::shaping;

pub fn tool_mesh(g: &mut Mesh, tool: &Shovel, implement: Option<&ArtifactRef>) {
    if tool.equipped {
        let pose = tool.pose;
        let (right, forward, up) = (pose.right, pose.ahead(), pose.normal());
        let point = |x: f32, s: f32, y: f32| blend(pose.heel, pose.tip, s) + right * x + up * y;
        let blade = |x: f32, s: f32| {
            let w = tool.width * 0.5 * (0.817 + 0.183 * s);
            let f = s * (1. - 0.121 * sq(x)) + 0.066 * sq(x) * (1. - s);
            let mut h = 0.048 * sq(x) * (1.22 - 0.63 * s) + 0.023 * sq(1. - s);
            h += 0.016 * sq(1. - s) * (-sq(x * 4.)).exp();
            point(x * w, f, h)
        };
        if tool.primitive {
            if let Some(implement) = implement {
                let frame = shaping::along_ref(pose.tip - forward * tool.tip_offset, forward, right);
                shaping::rigid(g, &implement.shape, &frame);
            }
        } else {
            const SLICES: i32 = 14;
            const BANDS: i32 = 8;
            const EDGE: C = 0xe0ede6;
            for i in 0..SLICES {
                let l = i as f32 * (2. / SLICES as f32) - 1.;
                let r = l + 2. / SLICES as f32;
                for j in 0..BANDS {
                    let (s, t) = (j as f32 / BANDS as f32, (j + 1) as f32 / BANDS as f32);
                    let (a, b, c, d) = (blade(l, s), blade(r, s), blade(r, t), blade(l, t));
                    let tint = mix_color(0x5a6a78, 0xabb7b3, s * 0.47 + 0.25 * random2(i, j, 1));
                    g.quad(a, b, c, d, tint, STEEL);
                    g.quad(d - up * 0.007, c - up * 0.007, b - up * 0.007, a - up * 0.007, 0x52555c, STEEL);
                    if i == 0 || i == SLICES - 1 {
                        let (e, f) = if i == 0 { (a, d) } else { (b, c) };
                        g.rod(e, f, 0.006, 0.005, 5, EDGE, STEEL);
                    }
                    if j == BANDS - 1 {
                        let (a0, b0) = (blade(l, 0.93), blade(r, 0.93));
                        g.quad(a0 + up * 0.001, b0 + up * 0.001, c + up * 0.001, d + up * 0.001, EDGE, STEEL);
                        g.quad(d, c, c - up * 0.007, d - up * 0.007, EDGE, STEEL);
                    }
                    if j == 0 { g.quad(b, a, a - up * 0.007, b - up * 0.007, EDGE, STEEL); }
                }
            }
            // Riveted socket, ferrule and a hardwood shaft.
            let mount = point(0., 0.181, 0.025);
            let shaft = unit(-forward + up * 0.253 + right * 0.12);
            let along = |d: f32| mount + shaft * d;
            g.rod(mount, along(0.237), 0.044, 0.029, 12, 0x526372, STEEL);
            g.rod(along(0.192), along(1.522), 0.027, 0.023, 12, 0xb96529, HANDLE);
            for f in [0.191f32, 0.222, 0.246] { g.rod(along(f), along(f + 0.018), 0.032, 0.032, 12, 0xe2ad58, STEEL); }
            for s in [-0.071f32, 0.071] {
                let b = point(s, 0.139, 0.024);
                g.rod(b - up * 0.012, b + up * 0.01, 0.011, 0.009, 6, 0xd4e0dc, STEEL);
            }
            for j in 0..13 {
                let f = 0.414 + j as f32 * 0.0127;
                g.rod(along(f), along(f + 0.013), 0.03, 0.0285, 10, if j % 3 != 0 { 0x673320 } else { 0x84472d }, HANDLE);
            }
        }
        let amount = tool.load.volume();
        if amount != 0 {
            // A deterministic packing on the blade shrinks with the remaining load.
            let mut r = RNG::new(28391);
            let filled = amount as f32 / tool.capacity as f32;
            let tint = tool.load.tint();
            for _ in 0..136 {
                let q = r.disk();
                let h = max(0., 1. - length_squared(q));
                let s = (0.44 + q.y * 0.424) * (1. - tool.tilt * 0.293) + tool.tilt * 0.278;
                let x = q.x * (0.85 - 0.43 * tool.tilt) - tool.tilt * 0.47;
                let radius = min(1., tool.width / 0.35) * r.range(0.016, 0.051) * min(1., filled * 2.2).sqrt();
                let base = if tool.primitive { point(x * tool.width * 0.5, s, 0.027 + h * 0.042 * filled) }
                    else { blade(x, s) + up * (h * 0.088 * filled + 0.004) };
                if h < 0.62 - filled { continue; }
                let color = shade(tint, r.range(0.66, 1.23));
                g.stone_as(&mut r, base, v3(1.03, 0.91, 1.37) * radius, color, 5, 0.27, LOOSE);
            }
        }
    }
    for p in &tool.parcels {
        let mut r = RNG::new(p.seed);
        let color = shade(p.matter.tint(), r.range(0.79, 1.23));
        g.stone_as(&mut r, p.p, v3(1.21, 0.96, 1.17) * p.radius, color, 5, 0.22, LOOSE);
    }
}
