use crate::world::*;
pub fn maple(g: &mut Mesh, p: V3, h: f32, leaves: C, detail: i32, r: &mut RNG) {
    let width: f32 = h*r.range(0.022, 0.046);
    let lean = radial(r.f()*TAU)*r.range(0.013, 0.127)*h;
    let a = p-Y*0.36; let b = p+Y*h*0.39+lean*0.42; let c = p+Y*h*0.67+lean;
    let bark: C = shade(0x644037, r.range(0.65, 1.07));
    g.rod(a, b, width*1.24, width*0.74, 7, bark, TIMBER);
    g.rod(b, c, width*0.77, width*0.54, 6, bark, TIMBER);
    if detail > 0 {
        for i in 0..5 {
            let n = radial(i as f32*1.26+r.f()*0.37);
            g.rod(p+Y*width*1.4, p+(n*3.-Y*0.88)*width, width*0.94, 0.045, 5, bark, TIMBER);
            let fork = p+Y*h*r.range(0.24, 0.54)+lean*0.42;
            g.rod(fork, fork+(n+Y)*width*2.28, 0.103, 0.027, 5, bark, TIMBER);
        }
    }
    let angle: f32 = r.f()*TAU;
    let shoots: i32 = if detail == 0 { 5 } else if detail == 1 { 9 } else { 13 };
    for j in 0..shoots {
        let f: f32 = j as f32/shoots as f32;
        let d = radial(angle+j as f32*2.4);
        let ori = blend(b, c, f);
        let elbow = ori+(d*r.range(0.09, 0.25)+Y*r.range(0.04, 0.19))*h;
        let q = elbow+(d*r.range(0.04, 0.15)+Y*r.range(0.06, 0.18))*h;
        let rad: f32 = h*r.range(0.11, 0.23);
        let shade_leaf: C = shade(leaves, r.range(0.79, 1.26));
        if detail > 0 {
            g.rod(ori, elbow, width*0.55, width*0.26, 5, bark, TIMBER);
            g.rod(elbow, q, width*0.28, 0.027, 5, bark, TIMBER);
        }
        crown(g, q, v3(rad, rad*r.range(0.76, 1.28), rad), shade_leaf, if detail == 0 { 3 } else if detail == 1 { 13 } else { 42 }, 6, r);
        if detail > 1 { for i in 0..5 {
            let arm = radial(i as f32*2.41+angle);
            let tip = q+arm*rad*0.78+Y*rad*r.range(-0.59, 0.7);
            g.rod(elbow, tip, width*0.24, 0.019, 4, bark, TIMBER);
            crown(g, tip, v3(0.64, 0.54, 0.59)*rad, shade(shade_leaf, r.range(0.72, 1.17)), 26, 5, r);
        } }
    }
}
pub fn wheel_house(g: &mut Mesh, r: &mut RNG) {
    let wood: C = 0x6a3425; let bright: C = 0xab5827; let oak: C = 0x76341e; let cream: C = 0xffcc81; let roof: C = 0x6c3840; let iron: C = 0x36303a;
    let p = v3(3.74, 0.27, -5.67);
    g.block(p+Y*0.19, v3(3.44, 0.68, 2.29), 0x867364, STONE);
    g.block(p+Y*2.63, v3(3.29, 1.97, 2.24), cream, PLASTER);
    for h in [0.79, 2.56, 4.51] { g.block(p+Y*h, v3(3.42, 0.108, 2.39), wood, TIMBER); }
    for i in -3..=3 {
        g.block(p+Y*2.6+X*(i as f32*1.076)+Z*2.29, v3(0.105, 1.97, 0.116), wood, TIMBER);
        if i == 3 { continue; }
        let b = p+Y*3.47+X*((i as f32+0.5)*1.076)+Z*2.29;
        g.block(b, v3(0.37, 0.52, 0.124), wood, TIMBER);
        g.block(b+Z*0.118, v3(0.286, 0.436, 0.034), 0xfeae42, LAMP);
        g.block(b+Z*0.16, v3(0.035, 0.469, 0.057), wood, TIMBER);
        g.block(b+Z*0.16, v3(0.303, 0.034, 0.057), wood, TIMBER);
        g.block(b-Y*0.52, v3(0.457, 0.071, 0.23), wood, TIMBER);
    }
    g.block(p+Y*1.59+X*1.13+Z*2.38, v3(0.765, 0.92, 0.06), oak, TIMBER);
    for i in 0..7 { g.block(p+Y*1.59+X*(0.51+i as f32*0.217)+Z*2.46, v3(0.096, 0.85, 0.05), shade(bright, r.range(0.78, 1.09)), TIMBER); }
    for k in [-1, 1] {
        let side = Z*k as f32;
        let slope = side*1.44-Y*1.19;
        let n = unit(side*1.19+Y*1.44);
        let center = p+Y*5.51+side*1.44;
        g.cuboid(center, X*3.75, n*0.16, slope*k as f32, roof, PLASTER);
        for j in 0..10 {
            let strip = center+slope*(-0.9+0.2*j as f32)+n*0.165;
            g.cuboid(strip, X*3.78, n*0.041, slope*0.102*k as f32, shade(roof, r.range(0.98, 1.31)), PLASTER);
        }
        let apex = p+Y*6.69+X*3.29*k as f32;
        g.tri_n(apex, apex-Y*2.24+Z*2.42, apex-Y*2.24-Z*2.42, cream, PLASTER, X*k as f32);
        g.block(p+Y*4.31+side*2.74, v3(3.86, 0.1, 0.11), wood, TIMBER);
        g.block(p+Y*2.6+X*3.29*k as f32, v3(0.11, 1.97, 2.31), wood, TIMBER);
    }
    g.block(p+Y*6.7, v3(3.93, 0.14, 0.134), wood, TIMBER);
    g.block(p+Y*6.46+X*2.14-Z*0.52, v3(0.39, 1.57, 0.418), 0x804031, STONE);
    g.block(p+Y*7.99+X*2.14-Z*0.52, v3(0.46, 0.14, 0.503), wood, STONE);
    let center = v3(1.35, 1.64, -2.49);
    g.rod(center-Z*1.35, center+Z*0.91, 0.222, 0.222, 10, iron, METAL);
    for k in 0..18 {
        let a: f32 = k as f32*TAU/18.;
        let q = v3(a.cos(), a.sin(), 0.); let t = v3(-a.sin(), a.cos(), 0.);
        for s in [-1, 1] {
            let b = center+Z*0.49*s as f32;
            g.cuboid(b+q*1.775, q*0.124, t*0.323, Z*0.09, bright, WHEEL);
            g.cuboid(b+q*1.59, q*0.08, t*0.297, Z*0.09, wood, WHEEL);
            if k%2 == 0 { g.cuboid(b+q*0.917, q*0.86, t*0.082, Z*0.07, oak, WHEEL); }
        }
        g.cuboid(center+q*1.77, q*0.196, t*0.058, Z*0.618, shade(oak, r.range(0.8, 1.22)), WHEEL);
        g.rod(center+q*1.756+Z*0.594, center+q*1.756+Z*0.65, 0.056, 0.056, 5, iron, WHEEL);
    }
    g.rod(center+Z*0.42, center+Z*0.74, 0.38, 0.38, 10, wood, WHEEL);
}
pub fn mill_glen(w: &mut World) {
    let r = &mut RNG::new(73293);
    if w.study {
    wheel_house(&mut w.props, r);
    let ground = v3(-5.6, w.height(-5.6, -11.5)-0.21, -11.5);
    cottage(&mut w.props, ground, -0.27, 1.33, 0x673c3b, 0xe09d58);
    }
    for _ in 0..475 {
        let x: f32 = r.range(-32., 32.); let z: f32 = r.range(-39., 27.);
        if (x-w.path(z)).abs() < 5.84 && z > -9. { continue; }
        if x > -12. && x < 10.6 && z < 4. && z > -14. { continue; }
        let y: f32 = w.height(x, z);
        if y < 0.41 { continue; }
        let detail = (x.abs() < 11. && z > -16. && z < 18.) as i32;
        w.solid(v2(x, z), 0.43);
        const HUES: [C; 6] = [0x904029, 0xcd4421, 0xff782e, 0xf09723, 0xfdb42e, 0xc54d28];
        if r.chance(0.31) { pine(&mut w.props, v3(x, y, z), r.range(6.3, 12.), 0x245354, detail, r); }
        else { maple(&mut w.props, v3(x, y, z), r.range(5.59, 10.17), HUES[r.pick(6) as usize], detail, r); }
    }
    for pos in [v2(-3.81, 10.55), v2(2.82, 12.35), v2(5.38, 3.41), v2(-6.85, 4.21),
            v2(-8.78, -6.23), v2(7.75, -4.19), v2(-3.47, 17.5)] {
        if w.clearing(pos) { continue; }
        let hue: C = if pos.x < 0. { 0xee9e25 } else { 0xe14b21 };
        w.solid(pos, 0.434);
        let ground = up(pos, w.height(pos.x, pos.y));
        maple(&mut w.props, ground, r.range(6.76, 9.62), hue, 2, r);
    }
    for _ in 0..335 {
        let x: f32 = r.range(-22., 22.);
        let z: f32 = w.brook(x)+(if r.chance(0.5) { 1. } else { -1. })*r.range(1.48, 4.43);
        if x > -0.82 && x < 6.7 && z < 0. { continue; }
        if (x-w.path(z)).abs() < 1.39 && z > 0. { continue; }
        let h: f32 = w.height(x, z); let rad: f32 = r.range(0.16, 0.82);
        w.props.stone(v3(x, h, z), v3(rad, 0.92*rad, 0.85*rad), mix_color(0x614b46, 0x9e7854, r.f()), 7, 0.12, STONE, r);
    }
    for j in 0..8 {
        let p = v3(-2.21-0.26*j as f32, -0.268, 1.41-0.817*j as f32);
        w.props.stone(p, v3(r.range(0.43, 0.86), 0.42, 0.525), 0x917358, 7, 0.12, STONE, r);
    }
    for _ in 0..3760 {
        let z: f32 = r.range(1., 19.); let x: f32 = w.path(z)+r.range(-4., 4.);
        let h: f32 = w.height(x, z);
        if h < 0.08 { continue; }
        let s: f32 = r.range(0.026, 0.09);
        let u = radial(r.f()*TAU)*s;
        let v = cross(u, Y)*0.6;
        let c: C = mix_color(0xb83916, 0xffb70d, r.f());
        let start = w.props.v.len();
        w.props.sprig(v3(x, h+0.032, z), u, v, Y, c, FALLEN);
        w.anchor(start, v2(x, z));
    }
}
