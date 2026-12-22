use crate::tool::*;
pub fn tool_mesh(g: &mut Mesh, tool: &Shovel) {
    if tool.equipped {
        let pose = tool.pose;
        let right = pose.right; let forward = pose.ahead(); let up = pose.normal();
        let point = |x: f32, s: f32, y: f32| blend(pose.heel, pose.tip, s)+right*x+up*y;
        let blade = |x: f32, s: f32| {
            let w: f32 = Shovel::WIDTH*0.5*(0.817+0.183*s as f32);
            let f: f32 = s*(1.-0.121*sq(x))+0.066*sq(x)*(1.-s);
            let mut h: f32 = 0.048*sq(x)*(1.22-0.63*s as f32)+0.023*sq(1.-s);
            h += 0.016*sq(1.-s)*(-sq(x*4.)).exp();
            point(x*w, f, h)
        };
        let slices: i32 = 14; let bands: i32 = 8;
        let edge: C = 0xe0ede6;
        for i in 0..slices {
            let l: f32 = i as f32*(2./slices as f32)-1.; let r: f32 = l+2./slices as f32;
            for j in 0..bands {
                let s: f32 = j as f32/bands as f32; let t: f32 = (j+1) as f32/bands as f32;
                let a = blade(l, s); let b = blade(r, s); let c = blade(r, t); let d = blade(l, t);
                let tint: C = mix_color(0x5a6a78, 0xabb7b3, s*0.47+0.25*random2(i, j, 1));
                g.quad(a, b, c, d, tint, STEEL);
                g.quad(d-up*0.007, c-up*0.007, b-up*0.007, a-up*0.007, 0x52555c, STEEL);
                if i == 0 || i == slices-1 {
                    let e = if i == 0 { a } else { b }; let f = if i == 0 { d } else { c };
                    g.rod(e, f, 0.006, 0.005, 5, edge, STEEL);
                }
                if j == bands-1 {
                    let a0 = blade(l, 0.93); let b0 = blade(r, 0.93);
                    g.quad(a0+up*0.001, b0+up*0.001, c+up*0.001, d+up*0.001, edge, STEEL);
                    g.quad(d, c, c-up*0.007, d-up*0.007, edge, STEEL);
                }
                if j == 0 { g.quad(b, a, a-up*0.007, b-up*0.007, edge, STEEL); }
            }
        }
        // Riveted socket, ferrule and a hardwood shaft.
        let mount = point(0., 0.181, 0.025);
        let shaft = unit(-forward+up*0.253+right*0.12);
        let along = |d: f32| mount+shaft*d;
        g.rod(mount, along(0.237), 0.044, 0.029, 12, 0x526372, STEEL);
        g.rod(along(0.192), along(1.522), 0.027, 0.023, 12, 0xb96529, HANDLE);
        for f in [0.191, 0.222, 0.246] {
            g.rod(along(f), along(f+0.018), 0.032, 0.032, 12, 0xe2ad58, STEEL);
        }
        for s in [-0.071, 0.071] {
            let b = point(s, 0.139, 0.024);
            g.rod(b-up*0.012, b+up*0.01, 0.011, 0.009, 6, 0xd4e0dc, STEEL);
        }
        for j in 0..13 {
            let f: f32 = 0.414+j as f32*0.0127;
            g.rod(along(f), along(f+0.013), 0.03, 0.0285, 10, if j%3 != 0 { 0x673320 } else { 0x84472d }, HANDLE);
        }
        let amount = tool.load.volume();
        if amount != 0 {
            // A deterministic packing on the blade shrinks with the remaining load.
            let r = &mut RNG::new(28391);
            let filled: f32 = amount as f32/Shovel::CAPACITY as f32;
            let tint: C = tool.load.tint();
            for _ in 0..136 {
                let q = r.disk();
                let h: f32 = max(0., 1.-length_squared(q));
                let s: f32 = (0.44+q.y*0.424)*(1.-tool.tilt*0.293)+tool.tilt*0.278;
                let x: f32 = q.x*(0.85-0.43*tool.tilt)-tool.tilt*0.47;
                let radius: f32 = r.range(0.016, 0.051)*(min(1., filled*2.2)).sqrt();
                let base = blade(x, s)+up*(h*0.088*filled+0.004);
                if h < (0.62-filled) { continue; }
                g.stone(base, v3(1.03, 0.91, 1.37)*radius, shade(tint, r.range(0.66, 1.23)), 5, 0.27, LOOSE, r);
            }
        }
    }
    for p in &tool.parcels {
        let r = &mut RNG::new(p.seed);
        let color: C = shade(p.matter.tint(), r.range(0.79, 1.23));
        g.stone(p.p, v3(1.21, 0.96, 1.17)*p.radius, color, 5, 0.22, LOOSE, r);
    }
}
