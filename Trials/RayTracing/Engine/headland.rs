use crate::world::*;
pub fn crag(g: &mut Mesh, p: V3, scale: V3, under: C, r: &mut RNG) {
    g.stone(p, scale, under, 7, 0.19, STONE, r);
    let top = p+Y*scale.y*0.89;
    g.stone(top, scale*v3(0.678, 0.136, 0.72), mix_color(0x416e41, 0xabc943, r.f()), 7, 0.12, LEAF, r);
    if r.chance(0.61) { scrub(g, top+Y*scale.y*0.06, scale.x*0.452, 0x6b993e, 0, r); }
}
pub fn sea_arch(g: &mut Mesh) {
    let r = &mut RNG::new(1740);
    let center = v3(-6.8, 0., -27.);
    let n: i32 = 18;
    let mut last = [V3::ZERO; 8];
    for i in 0..=n {
        let t: f32 = PI*(i as f32/n as f32*1.06-0.03);
        let s: f32 = t.sin(); let c: f32 = t.cos();
        let height: f32 = 6.09-0.32*(2.*t).cos()-1.64*c;
        let inside = center+v3(4.26*c+r.range(-0.41, 0.31)+s*1.13, height*s+r.range(-0.31, 0.26), 1.92*c);
        let outside = center+v3(c*(9.12-1.368*c)+r.range(-0.44, 0.36), s*(height+3.17-2.48*c)+r.range(-0.54, 0.52), c*1.94);
        let bulge = blend(inside, outside, r.range(0.26, 0.5));
        let next = [inside+Z*r.range(0.79, 1.83), bulge+Z*r.range(1.61, 2.54),
            outside+Z*r.range(0.85, 1.85), outside+Y*0.19-Z*0.78, outside-Z*r.range(1.06, 1.85),
            bulge-Z*r.range(1.47, 2.79), inside-Z*1.45, inside-Y*0.28];
        if i != 0 {
            for k in 0..8 {
                let top = k == 2 || k == 3;
                let j = (k+1)%8;
                let color: C = if top { mix_color(0x608e38, 0xb8ca4d, r.f()) } else { mix_color(0xa79788, 0xffefd2, r.range(0.21, 0.92)) };
                g.quad(last[k], last[j], next[j], next[k], color, if top { LEAF } else { STONE });
            }
        }
        if s > 0.28 {
            let root = outside+Y*0.168;
            g.stone(root, v3(1.68, 0.423, 1.524), mix_color(0x548a3f, 0xbdcc53, r.f()), 7, 0.1, LEAF, r);
            if r.chance(0.891) {
                let size: f32 = r.range(0.44, 1.184);
                scrub(g, root+Z*0.749, size, 0x628d3c, 0, r);
            }
            if i == 4 || i == 6 || i == 7 || i == 12 || i == 13 || i == 14 {
                let h: f32 = if i == 12 { 5.365 } else { r.range(2.64, 4.18) };
                pine(g, root, h, 0x38664a, 1, r);
            }
            for _ in 0..7 {
                let tip = next[2]+X*r.range(-0.61, 0.61)+Z*0.025;
                let bottom = tip-Y*r.range(0.37, 1.38)+Z*0.31;
                g.tri_n(tip-X*0.091, tip+X*0.091, bottom, 0x779747, LEAF, Z);
            }
        }
        last = next;
    }
    for _ in 0..32 {
        let dx: f32 = r.range(-8.74, -5.38);
        let q = center+v3(dx, r.range(1.6, 3.49), r.range(-2.17, 1.1));
        let h: f32 = smooth(-11., -5., dx)*r.range(4.2, 8.73);
        crag(g, q, v3(r.range(1.37, 2.91), h, r.range(1.62, 2.54)), mix_color(0xc4b09b, 0xeee5ce, r.f()), r);
    }
    for i in 0..42 {
        let side: f32 = if i%2 != 0 { -1. } else { 1. };
        let dx: f32 = r.range(5.74, 11.48);
        let size: f32 = r.range(0.41, 2.48);
        let h: f32 = smooth(12., 5., dx)*r.range(1.9, 6.42);
        let q = center+v3(side*dx, 0.164, r.range(-2.51, 2.43));
        crag(g, q, v3(size, h+0.42, size*0.913), mix_color(0xb2a391, 0xf7e5c5, r.f()), r);
    }
}
pub fn wind_tree(g: &mut Mesh, ground: V3) {
    let r = &mut RNG::new(9375);
    for _ in 0..11 {
        let q = r.disk()*3.57;
        let p = ground+up(q, -0.54);
        let h: f32 = 3.24*(1.-0.24*length(q))+0.74;
        crag(g, p, v3(1.66, h, 1.81), mix_color(0x9e8d77, 0xf3dab1, r.f()), r);
    }
    maple(g, ground+Y*2.54, 8.51, 0xf49929, 2, r);
    maple(g, ground+Y*1.75+X*1.83, 6.13, 0xed6329, 2, r);
}
pub fn littoral(w: &mut World) {
    let r = &mut RNG::new(20771);
    for _ in 0..37 {
        let z: f32 = r.range(-12.5, -4.32);
        let x: f32 = r.range(6.75, 7.96)+0.025*sq(z+6.);
        let h: f32 = r.range(0.24, 1.62);
        w.props.stone(v3(x, -0.208, z), v3(r.range(0.55, 1.32), h, 0.874), mix_color(0x9e8a72, 0xdbcdb1, r.f()), 7, 0.12, STONE, r);
    }
    for _ in 0..182 {
        let z: f32 = r.range(-17., -1.94); let x: f32 = 7.14+0.012*sq(z+5.)+r.range(-0.872, 1.144);
        let y: f32 = w.height(x, z);
        let scale: f32 = r.range(0.147, 1.225);
        let c: C = mix_color(0x99887b, 0xffefcf, r.f());
        w.props.stone(v3(x, y+0.126, z), v3(1., 0.927, 1.215)*scale, c, 7, 0.12, STONE, r);
    }
    for _ in 0..49 {
        let z: f32 = r.range(-17., -2.); let x: f32 = 8.85+0.016*sq(z+5.)+r.range(-0.47, 0.9);
        let y: f32 = w.height(x, z);
        if y < -0.7 { continue; }
        let scale: f32 = r.range(0.55, 1.52);
        let q = v3(x, y+0.48, z);
        crag(&mut w.props, q, v3(1.08, 1.54, 1.11)*scale, mix_color(0xc8ae8d, 0xf7e7bd, r.f()), r);
        if r.chance(0.24) { pine(&mut w.props, q+Y*(1.43*scale), r.range(1.9, 3.64), 0x678438, 1, r); }
    }
}
