use crate::world::*;
pub fn fir(g: &mut Mesh, base: V3, h: f32, tint: C, quality: i32, r: &mut RNG) {
    g.rod(base-Y*0.24, base+Y*h, 0.038*h, 0.007*h, 5, 0x543937, TIMBER);
    let layers: i32 = if quality != 0 { 11 } else { 6 };
    let spread: f32 = r.range(0.144, 0.227)*h;
    for j in 0..layers {
        let f: f32 = j as f32/layers as f32;
        let angle: f32 = r.f()*TAU;
        let radius: f32 = (1.-f*0.84)*spread*r.range(0.82, 1.09);
        let n: i32 = if quality != 0 { 14 } else { 8 };
        let stem = base+Y*(0.24+0.715*f)*h;
        let peak = stem+Y*radius*1.463;
        let color: C = shade(tint, 0.72+0.58*f);
        for k in 0..n {
            let a = radial(angle+TAU*k as f32/n as f32);
            let b = radial(angle+TAU*(k as f32+0.5)/n as f32);
            let c = radial(angle+TAU*(k+1) as f32/n as f32);
            let l = stem+a*radius*0.66; let d = stem+c*radius*0.66; let tip = stem+(b-Y*0.36)*radius*r.range(0.82, 1.1);
            g.tri(l, peak, tip, color, LEAF);
            g.tri(tip, peak, d, shade(color, 0.86), LEAF);
            if quality != 0 {
                g.sprig(tip, cross(Y, b)*radius*0.185, (Y-b)*radius*0.26, unit(b+Y), color, wind(LEAF, 0.39));
            }
        }
    }
}
pub fn cascade(g: &mut Mesh, ledge: V3, width: f32, r: &mut RNG) {
    for i in 0..36 {
        let f: f32 = (i as f32-17.5)/36.;
        let w: f32 = width*r.range(0.013, 0.037);
        let d: f32 = r.range(0.19, 0.71);
        if (f-0.24).abs() < 0.032 { continue; }
        let color: C = mix_color(0x83dcee, 0xeefaff, r.f());
        let top = ledge+X*f*width+Z*d+Y*r.range(-0.15, 0.21);
        let mut last = top;
        g.quad(top-X*w, top+X*w, top+X*w-Z*1.81, top-X*w-Z*1.81, color, FALLS);
        for j in 1..=10 {
            let t: f32 = j as f32*0.1;
            let next = top+Z*(d+1.37)*t-Y*(ledge.y+0.08)*t*t;
            g.quad(last-X*w, last+X*w, next+X*w, next-X*w, color, FALLS);
            last = next;
        }
    }
    for _ in 0..96 {
        let q = r.disk()*width*0.57;
        let center = up(q, 0.08)+v3(ledge.x, 0., ledge.z+2.13);
        let rad: f32 = r.range(0.18, 0.73);
        g.stone(center, v3(1., 0.59, 0.82)*rad, 0xd6edf8, 6, 0.1, FALLS, r);
    }
}
pub fn lantern(g: &mut Mesh, p: V3) {
    let metal: C = 0x44353b;
    g.rod(p-Y*0.19, p+Y*0.16, 0.236, 0.224, 7, 0x88736a, STONE);
    g.rod(p+Y*0.15, p+Y*0.87, 0.106, 0.079, 7, 0x633c32, TIMBER);
    g.block(p+Y*0.87, v3(0.211, 0.065, 0.211), metal, METAL);
    g.block(p+Y*1.079, v3(0.155, 0.176, 0.155), 0xffab37, LAMP);
    g.rod_at(p+Y*1.244, p+Y*1.492, 0.383, 0.061, 4, metal, METAL, PI*0.25);
    for i in 0..4 { g.block(p+Y*1.08+radial(PI*0.25+i as f32*PI*0.5)*0.219, v3(0.026, 0.183, 0.026), metal, METAL); }
}
pub fn tarn(w: &mut World) {
    let r = &mut RNG::new(0xa246ebf);
    for _ in 0..219 {
        let z: f32 = r.range(-47., -3.); let x: f32 = r.range(-27., 27.);
        let h: f32 = w.height(x, z);
        if h < 0.12 { continue; }
        if x > -13.74 && x < -3.1 && z < -11. && z > -26. { continue; }
        let radius: f32 = r.range(0.93, 3.6);
        let p = v3(x, h-0.59*radius, z);
        let c: C = mix_color(0x414062, 0xb28386, r.f()*0.83);
        w.props.stone(p, v3(radius, radius*r.range(1.28, 2.23), 0.92*radius), c, 7, 0.12, STONE, r);
        if r.chance(0.77) { fir(&mut w.props, p+Y*radius*1.0, r.range(1.84, 5.82), 0x27524e, 0, r); }
    }
    for i in 0..22 {
        let x: f32 = -15.+i as f32*0.671;
        let y: f32 = 9.25-0.32*(x+8.73).abs()+r.range(-1.2, 0.38);
        let z: f32 = -21.-0.49*(x+8.).abs();
        let p = v3(x, 3.4, z);
        w.props.stone(p, v3(1.66, y-3.38, 1.9), mix_color(0x514769, 0x786479, r.f()), 7, 0.12, STONE, r);
        fir(&mut w.props, v3(x, y-0.55, z), r.range(1.61, 4.25), 0x365655, 0, r);
    }
    cascade(&mut w.props, v3(-8.17, 8.61, -19.83), 4.83, r);
    for _ in 0..160 {
        let x: f32 = r.range(-25., 25.); let z: f32 = r.range(0., 27.);
        if (x-w.path(z)).abs() < 5.4 { continue; }
        let p = v3(x, w.height(x, z), z);
        if p.y < 0.27 { continue; }
        w.solid(p.xz(), 0.42);
        fir(&mut w.props, p, r.range(3.43, 9.37), mix_color(0x244854, 0x259084, r.f()), (x.abs() < 10.) as i32, r);
    }
    for q in [v2(4.18, 10.76), v2(-5.37, 11.24), v2(9.35, 4.31), v2(-7., 5.81)] {
        w.solid(q, 0.412);
        let ground = up(q, w.height(q.x, q.y));
        maple(&mut w.props, ground, r.range(5.71, 7.94), 0xff87a2, 2, r);
    }
    for _ in 0..140 {
        let q = r.disk()*3.+v2(-3.46, -2.28);
        if w.height(q.x, q.y) > -0.05 { continue; }
        let p = up(q, 0.021+r.f()*0.02);
        let rad: f32 = r.range(0.08, 0.27);
        let c: C = mix_color(0x107064, 0x67903f, r.f());
        w.props.rod(p, p+Y*0.01, rad, rad, 9, c, LEAF);
        if r.chance(0.197) { for j in 0..10 {
            let n = radial(j as f32*2.4);
            w.props.sprig(p+n*0.058+Y*0.062, cross(Y, n)*0.032, (n+Y)*0.071, unit(Y-n), 0xffcce7, BLOOM);
        } }
    }
    if w.study { for i in 0..6 {
        let z: f32 = 3.+1.83*i as f32;
        let x: f32 = w.path(z)+(if i%2 != 0 { 1.72 } else { -1.74 });
        let p = v3(x, w.height(x, z), z);
        w.solid(p.xz(), 0.223);
        lantern(&mut w.props, p);
        w.lights[i] = p+Y*1.09;
    } }
}
