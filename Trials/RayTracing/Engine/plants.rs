use crate::mesh::*;
// Low branches have darker cores. Outer leaf sprays catch the sky.
pub fn crown(g: &mut Mesh, p: V3, rad: V3, color: C, sprays: i32, detail: i32, r: &mut RNG) {
    g.stone(p, rad*0.86, shade(color, 0.89), detail, 0.1, wind(LEAF, 0.36), r);
    for _ in 0..sprays {
        let a: f32 = r.f()*TAU;
        let n = radial(a);
        let h: f32 = r.range(-0.55, 1.);
        let dir = n*(1.-h*h).sqrt()+Y*h;
        let b = p+dir*rad*r.range(0.69, 1.1);
        let s: f32 = r.range(0.14, 0.33);
        let u = cross(n, Y)*s*rad;
        let v = (Y*r.range(0.36, 1.04)+n*r.range(-1., 1.))*s*rad;
        let normal = unit(dir+Y*r.range(0.15, 0.7));
        let tint: C = shade(color, r.range(0.76, 1.18)+h*0.22);
        g.sprig(b, u, v, normal, tint, wind(LEAF, r.range(0.38, 0.96)));
    }
}
pub fn pine(g: &mut Mesh, base: V3, h: f32, c: C, quality: i32, r: &mut RNG) {
    let dir = radial(r.range(0., 1.45));
    let bark: C = shade(0x76503c, r.range(0.72, 1.1));
    let width: f32 = h*r.range(0.025, 0.039);
    let elbow = base+Y*h*0.48+dir*(0.05*h);
    let peak = base+Y*h+dir*(0.18*h);
    g.rod(base-Y*width*1.8, elbow, width*1.32, width*0.81, 7, bark, TIMBER);
    g.rod(elbow, peak, width*0.88, width*0.05, 6, bark, TIMBER);
    if quality > 1 {
        for i in 0..6 {
            let n = radial(i as f32*1.05+r.range(-0.25, 0.25));
            g.rod(base+Y*width*1.3, base+(n*r.range(2., 4.)-Y*0.8)*width, width*0.84, 0.01, 5, bark, TIMBER);
        }
    }
    let angle: f32 = r.f()*TAU;
    let count: i32 = if quality == 0 { 6 } else if quality == 1 { 10 } else { 16 };
    for i in 0..count {
        let f: f32 = i as f32/count as f32;
        let n = radial(angle+i as f32*2.4);
        let a = blend(elbow, peak, f*0.9-0.12);
        let len: f32 = h*(1.-0.46*f)*r.range(0.15, 0.29);
        let b = a+n*len+Y*(h*r.range(0.02, 0.076));
        let sprout = blend(a, b, 0.66);
        let bud = b+Y*h*0.037;
        if quality != 0 {
            g.rod(a, sprout, width*(0.42-0.19*f), width*0.207, 5, bark, TIMBER);
            g.rod(sprout, bud, width*0.223, width*0.04, 4, bark, TIMBER);
        }
        let size: f32 = r.range(0.095, 0.164)*h*(1.-0.29*f);
        let leaf: C = shade(c, r.range(0.82, 1.06)*(0.78+f*0.41));
        crown(g, bud, v3(size, size*r.range(0.46, 0.81), size), leaf, if quality == 2 { 36 } else if quality == 1 { 12 } else { 1 }, 6, r);
        if quality > 1 {
            for j in 0..3 {
                let pos = sprout+radial(angle+(2*j) as f32+f)*size*0.68+Y*0.032*h;
                let scale = v3(0.78, 0.43, 0.75)*size;
                crown(g, pos, scale, shade(leaf, r.range(0.87, 1.11)), 12, 5, r);
            }
        }
    }
    crown(g, peak, v3(0.138, 0.102, 0.142)*h, shade(c, 1.19), if quality != 0 { 32 } else { 4 }, 6, r);
}
