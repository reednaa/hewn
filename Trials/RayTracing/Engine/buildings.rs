use crate::mesh::*;

pub fn lighthouse(g: &mut Mesh, ground: V3) {
    let red: C = 0xd34632; let cap: C = 0x953734; let ivory: C = 0xffefd0; let iron: C = 0x263746; let light: C = 0xffd56c;
    let mut shaft = |h: f32, to: f32, a: f32, b: f32, color: C, m: u32| {
        g.rod(ground+Y*h, ground+Y*to, a, b, 16, color, m);
    };
    shaft(-1.2, 0.35, 1.9, 1.64, 0x766351, STONE);
    shaft(0.35, 0.64, 1.6, 1.53, ivory, PLASTER);
    shaft(0.64, 2.34, 1.53, 1.395, red, PLASTER);
    shaft(2.34, 4.52, 1.395, 1.23, ivory, PLASTER);
    shaft(4.52, 5.82, 1.23, 1.126, red, PLASTER);
    shaft(5.82, 7.43, 1.126, 1.0, ivory, PLASTER);
    shaft(7.43, 7.74, 1.05, 1.44, ivory, PLASTER);
    shaft(7.74, 7.93, 1.45, 1.45, iron, METAL);
    shaft(7.93, 8.22, 0.89, 0.89, red, PLASTER);
    shaft(8.22, 9.41, 0.8, 0.8, light, LAMP);
    shaft(9.41, 9.55, 1.04, 1.04, iron, METAL);
    shaft(9.55, 10.23, 1.17, 0.21, cap, METAL);
    shaft(10.23, 10.54, 0.18, 0.12, iron, METAL);
    shaft(10.54, 11.28, 0.04, 0.02, iron, METAL);
    for i in 0..16 {
        let n = radial(TAU*i as f32/16.); let a = ground+n*1.41; let b = ground+radial(TAU*(i+1) as f32/16.)*1.41;
        g.rod(a+Y*7.91, a+Y*8.64, 0.034, 0.034, 4, iron, METAL);
        g.rod(a+Y*8.64, b+Y*8.64, 0.035, 0.035, 4, iron, METAL);
        if i%2 == 0 { g.rod(ground+n*0.807+Y*8.2, ground+n*0.807+Y*9.53, 0.045, 0.045, 5, iron, METAL); }
    }
    for i in 0..4 {
        let n = radial(0.8+PI*0.5*i as f32);
        for h in [3.37, 6.63] {
            let a = ground+n*(1.596-0.078*h)+Y*h;
            g.cuboid(a, cross(Y, n)*0.17, Y*0.352, n*0.079, iron, METAL);
            g.cuboid(a-Y*0.39, cross(Y, n)*0.23, Y*0.059, n*0.139, ivory, PLASTER);
        }
    }
    g.block(ground+Y*1.23+Z*1.46, v3(0.405, 0.854, 0.12), iron, TIMBER);
}
pub fn cottage(g: &mut Mesh, ground: V3, angle: f32, scale: f32, roof: C, wall: C) {
    let x = radial(angle)*scale; let y = Y*scale; let z = radial(angle+PI*0.5)*scale;
    let p = |a: f32, b: f32, c: f32| ground+x*a+y*b+z*c;
    let shadow: C = 0x413837; let beam: C = 0x674432; let glass: C = 0x405261; let cream: C = 0xf8e5c1;
    g.cuboid(p(0., 0.05, 0.), x*2., y*0.58, z*1.42, 0x77675a, STONE);
    g.cuboid(p(0., 1.23, 0.), x*1.93, y*1.05, z*1.35, wall, PLASTER);
    for s in [-1, 1] {
        let r = (z*s as f32*1.7-y*1.34)*0.5;
        let n = unit(cross(r, x*s as f32))*scale;
        g.cuboid(p(0., 2.79, 0.85*s as f32), x*2.19, n*0.11, r*s as f32, roof, PLASTER);
        g.cuboid(p(0., 2.06, 1.59*s as f32), x*2.13, y*0.097, z*0.082, beam, TIMBER);
        let a = p(1.93*s as f32, 2.25, 0.);
        g.tri_n(a+z*1.35, a-z*1.35, a+y*1.2, wall, PLASTER, x*s as f32/scale);
        for k in [-1, 1] {
            let b = p(1.25*k as f32, 1.32, 1.357*s as f32);
            g.cuboid(b, x*0.37, y*0.45, z*0.033, shadow, TIMBER);
            g.cuboid(b+z*(s as f32*0.04), x*0.31, y*0.38, z*0.036, glass, PLASTER);
            g.cuboid(b+z*(s as f32*0.08), x*0.035, y*0.45, z*0.04, cream, TIMBER);
            g.cuboid(b+z*(s as f32*0.08), x*0.32, y*0.03, z*0.04, cream, TIMBER);
            g.cuboid(b-y*0.46, x*0.46, y*0.06, z*0.15, beam, TIMBER);
            g.cuboid(p(1.93*k as f32, 1.25, 1.35*s as f32), x*0.06, y*0.99, z*0.07, beam, TIMBER);
        }
    }
    g.cuboid(p(0.07, 1., 1.36), x*0.39, y*0.78, z*0.06, 0x396966, TIMBER);
    g.cuboid(p(-1.19, 3.26, -0.54), x*0.22, y*0.85, z*0.246, 0xad6752, STONE);
    g.cuboid(p(-1.19, 4.11, -0.54), x*0.27, y*0.097, z*0.288, shadow, STONE);
    let radius = (0.14f64*scale as f64) as f32;
    g.rod(p(-2.24, 3.5, 0.), p(2.24, 3.5, 0.), radius, radius, 6, shade(roof, 0.8), PLASTER);
}
