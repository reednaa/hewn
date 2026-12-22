use crate::world::*;
use crate::plants::*;

pub fn tuft(world: &mut World, p: V3, size: f32, hue: C, count: i32, r: &mut RNG) {
    for _ in 0..count {
        let n = radial(TAU*r.f());
        let h: f32 = size*r.range(0.5, 1.35);
        let base = p+n*h*0.17-Y*0.033;
        let top = base+(Y+n*r.range(0.13, 0.78))*h;
        let w = cross(Y, n)*h*r.range(0.047, 0.155);
        let normal = unit(n*0.5+Y);
        let bottom: C = shade(hue, r.range(0.56, 0.86)); let tip: C = shade(hue, r.range(0.93, 1.31));
        if world.meadow.plant(&world.bed, base.xz(), top.xz()-base.xz(), w.xz()*0.566, h, mix_color(bottom, tip, 0.69)) { continue; }
        world.props.v.push(Vertex::new(base+w, normal, bottom, GRASS));
        world.props.v.push(Vertex::new(base-w, normal, bottom, GRASS));
        world.props.v.push(Vertex::new(top, normal, tip, wind(GRASS, h*2.)));
    }
}
pub fn rosette(g: &mut Mesh, p: V3, size: f32, hue: C, count: i32, r: &mut RNG) {
    let a: f32 = r.f()*TAU;
    for j in 0..count {
        let n = radial(a+2.4*j as f32);
        let h: f32 = size*r.range(0.57, 1.16);
        let base = p-Y*0.032;
        let tip = base+Y*h*r.range(0.25, 1.32)+n*h;
        let w = cross(Y, n)*h*r.range(0.136, 0.276);
        let ridge = blend(base, tip, 0.55)+Y*h*0.22;
        let l = ridge+w-Y*h*0.07; let b = ridge-w-Y*h*0.07;
        let c: C = shade(hue, r.range(0.79, 1.21));
        let normal = unit(Y-n*0.3);
        g.tri_n(base, b, ridge, c, GRASS, normal);
        g.tri_n(ridge, b, tip, c, GRASS, normal);
        g.tri_n(base, ridge, l, shade(c, 0.79), GRASS, normal);
        g.tri_n(l, ridge, tip, shade(c, 0.88), GRASS, normal);
    }
}
pub fn wildflower(g: &mut Mesh, p: V3, h: f32, hue: C, form: i32, r: &mut RNG) {
    let n = radial(r.f()*TAU);
    let end = p+(Y+n*0.258)*h;
    let side = cross(n, Y);
    let w = wind(PETAL, h*1.35);
    g.v.push(Vertex::new(p-Y*0.034+side*0.01, Y, 0x425338, GRASS));
    g.v.push(Vertex::new(p-Y*0.034-side*0.01, Y, 0x425338, GRASS));
    g.v.push(Vertex::new(end, Y, 0xaab532, wind(GRASS, h*1.35)));
    g.v.push(Vertex::new(p-Y*0.034+n*0.011, Y, 0x425338, GRASS));
    g.v.push(Vertex::new(p-Y*0.034-n*0.011, Y, 0x425338, GRASS));
    g.v.push(Vertex::new(end, Y, 0xaab532, wind(GRASS, h*1.35)));
    if form == 1 {
        for i in 0..7 {
            let f: f32 = i as f32/7.;
            let b = blend(p, end, 0.63+0.37*f);
            let q = radial(i as f32*2.4);
            let size: f32 = h*(0.114-0.057*f);
            let c: C = mix_color(hue, 0xffecd0, f*0.55);
            g.sprig(b+q*size*0.23, q*size, Y*size*1.126, unit(q+Y), c, w);
        }
    } else {
        let up = unit(Y+n*0.72);
        let s: f32 = h*(if form == 2 { 0.26 } else { 0.23 });
        let b = cross(side, up);
        let mid: C = if form == 2 { 0x532630 } else { 0xffb71f };
        g.sprig(end+up*0.12*s as f32, side*s*0.43, b*s*0.43, up, mid, w);
        let k: i32 = if form == 2 { 5 } else { 7 };
        for i in 0..k {
            let t: f32 = TAU*i as f32/k as f32;
            let v = (t.cos()*b+t.sin()*side)*s;
            let dx = cross(v, up)*(if form == 2 { 0.67 } else { 0.42 });
            let peak = end+v+up*s*r.range(0.04, 0.47);
            g.tri_n(end, peak+dx, peak-dx, shade(hue, r.range(0.88, 1.12)), w, unit(up-v*2.));
        }
    }
}
pub fn scrub(g: &mut Mesh, p: V3, size: f32, hue: C, quality: i32, r: &mut RNG) {
    for i in 0..(if quality != 0 { 7 } else { 3 }) {
        let dir = radial(i as f32*2.4);
        let b = p+dir*size*r.range(0.2, 0.82)+Y*size*r.range(0.17, 0.63);
        let s: f32 = r.range(0.42, 0.87)*size;
        crown(g, b, v3(s, 0.85*s as f32, s), shade(hue, r.range(0.82, 1.23)), if quality != 0 { 22 } else { 4 }, 5, r);
    }
}
pub fn garden(w: &mut World) {
    let r = &mut RNG::new(0x73c65f);
    let scene: i32 = w.scene;
    const WILD: [[C; 5]; 3] = [[0xffeaab, 0xfdb123, 0xf55937, 0xab85f5, 0xfff2cc],
                            [0xffaa29, 0xffca38, 0xcd5125, 0xf78c1c, 0xffe0b1],
                            [0xd5a2f4, 0xffcc43, 0xf16375, 0x9292ff, 0xf8eee7]];
    for _ in 0..43200 {
        let x: f32 = r.range(-11., 11.); let z: f32 = r.range(-1., 22.);
        let edge: f32 = (x-w.path(z)).abs();
        let growth: f32 = smooth(0.65, 1.42, edge+0.72*(noise(x*1.7, z*1.8, 7)-0.5));
        if !r.chance(growth) { continue; }
        let h: f32 = w.height(x, z);
        if h < 0.37 { continue; }
        let field: f32 = fbm(0.4*x, 0.57*z);
        let patch: f32 = noise(1.45*x, 1.53*z, 7);
        let scale: f32 = smooth(0.37, 1.12, h+patch*0.4)*growth;
        let amount: f32 = scale*(field*0.67+patch*0.5);
        let p = v3(x, h-0.019, z);
        let cool: C = if scene == 0 { 0x397453 } else if scene == 1 { 0x6f6326 } else { 0x216959 };
        let warm: C = if scene == 0 { 0xd4db52 } else if scene == 1 { 0xe6ae3f } else { 0xbfd560 };
        let hue: C = mix_color(cool, warm, field*0.52+patch*0.4+r.range(-0.24, 0.24));
        if amount > 0.27 && r.chance(0.82) {
            let length: f32 = r.range(0.094, 0.364)*amount+0.07;
            let start = w.props.v.len();
            tuft(w, p, length, hue, r.pick(3)+3, r);
            if r.chance(0.034) { rosette(&mut w.props, p, r.range(0.118, 0.28), mix_color(0x296645, hue, 0.57), 7, r); }
            w.anchor(start, p.xz());
        }
    }
    if !w.study {
        let seeds = &mut RNG::new(8243);
        for _ in 0..2180 {
            let x: f32 = seeds.range(-3.66, -0.71); let z: f32 = seeds.range(4.18, 10.75);
            let border: f32 = smooth(1.58, 0.49, (x+2.14).abs()+0.32*(z*2.16).sin())*smooth(3.76, 2.26, (z-7.5).abs());
            if !seeds.chance(border) { continue; }
            let h: f32 = w.ground(x, z);
            let field: f32 = fbm(x*0.71, z*0.66);
            let mut c: C = mix_color(0x2a844c, 0xc0d64f, field+seeds.range(-0.186, 0.225));
            if scene == 1 { c=mix_color(0x987324, 0xf0ab3f, field); }
            tuft(w, v3(x, h, z), seeds.range(0.183, 0.324)*(0.82+0.47*field), c, 5, seeds);
        }
    }
    for _ in 0..195 {
        let z: f32 = r.range(2.4, 20.); let x: f32 = w.path(z)+(if r.chance(0.5) { -1. } else { 1. })*r.range(1.16, 5.62);
        let width: f32 = r.range(0.28, 1.22);
        let form: i32 = r.pick(5);
        for _ in 0..r.pick(16)+5 {
            let q = v2(x, z)+r.disk()*width;
            if (q.x-w.path(q.y)).abs() < 0.83 || w.clearing(q) { continue; }
            let h: f32 = w.height(q.x, q.y);
            if h < 0.51 { continue; }
            let p = up(q, h-0.015);
            let s: f32 = r.range(0.19, 0.48)*(if form == 3 { 1.42 } else { 1. });
            let start = w.props.v.len();
            wildflower(&mut w.props, p, s, WILD[scene as usize][form as usize], if form == 3 { 1 } else if form == 2 { 2 } else { 0 }, r);
            w.anchor(start, p.xz());
        }
    }
    for _ in 0..322 {
        let x: f32 = r.range(-17., 17.); let z: f32 = r.range(0.2, 27.);
        let edge: f32 = (x-w.path(z)).abs();
        if edge < 2.13 || w.clearing(v2(x, z)) { continue; }
        let h: f32 = w.height(x, z);
        if h < 0.42 { continue; }
        let p = v3(x, h, z);
        if r.chance(0.54) {
            let c: C = if scene == 1 { mix_color(0x7b3d2c, 0xe99527, r.f()) } else { mix_color(0x246654, 0xb5bf3a, r.f()*0.93) };
            w.solid(p.xz(), 0.25);
            scrub(&mut w.props, p, r.range(0.33, 1.05), c, (edge < 6. && z < 17.) as i32, r);
        } else {
            let s: f32 = r.range(0.24, 1.11);
            let c: C = if scene == 0 { mix_color(0xb5a589, 0xf9e7c2, r.f()) } else { mix_color(0x65575a, 0xc8b696, r.f()) };
            w.solid(p.xz(), s*0.72);
            w.props.stone(p-Y*0.23*s as f32, v3(1., r.range(0.61, 1.4), 0.91)*s, c, 7, 0.12, STONE, r);
            if r.chance(0.68) { rosette(&mut w.props, p+X*s*0.9, s*0.48, 0x80a13f, 10, r); }
        }
    }
}
pub fn stones(w: &mut World) {
    let r = &mut RNG::new(391);
    for _ in 0..2700 {
        let z: f32 = r.range(-2., 17.); let x: f32 = w.path(z)+r.range(-3.8, 3.8);
        let h: f32 = w.height(x, z);
        let q: f32 = (x-w.path(z)).abs();
        let coverage: f32 = noise(x*1.1, z*2.21, 7);
        if h > 1.25 && q < 0.8 && !r.chance(0.186) { continue; }
        if coverage < 0.47 { continue; }
        let mut s: f32 = r.range(0.024, 0.105)*smooth(0.35, 0.65, coverage);
        if h < 0.625 || q > 1.35 { s *= r.range(1.05, 2.17); }
        if s < 0.025 || w.clearing(v2(x, z)) { continue; }
        let p = v3(x, h-0.009, z);
        let mut c: C = mix_color(0x725346, 0xe9cc9c, r.f());
        if r.chance(0.19) { c=0xffebcd; }
        let start = w.props.v.len();
        w.props.stone(p, v3(1., 0.64, 0.84)*s, c, 5, 0.12, STONE, r);
        w.anchor(start, p.xz());
    }
}
