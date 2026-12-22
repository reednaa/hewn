pub use crate::mesh::*;

pub fn lighthouse(g: &mut Mesh, ground: V3) {
    const RED: C = 0xd34632;
    const CAP: C = 0x953734;
    const IVORY: C = 0xffefd0;
    const IRON: C = 0x263746;
    const LIGHT: C = 0xffd56c;
    for (h, to, a, b, color, m) in [
        (-1.2, 0.35, 1.9, 1.64, 0x766351, STONE),
        (0.35, 0.64, 1.6, 1.53, IVORY, PLASTER),
        (0.64, 2.34, 1.53, 1.395, RED, PLASTER),
        (2.34, 4.52, 1.395, 1.23, IVORY, PLASTER),
        (4.52, 5.82, 1.23, 1.126, RED, PLASTER),
        (5.82, 7.43, 1.126, 1.0, IVORY, PLASTER),
        (7.43, 7.74, 1.05, 1.44, IVORY, PLASTER),
        (7.74, 7.93, 1.45, 1.45, IRON, METAL),
        (7.93, 8.22, 0.89, 0.89, RED, PLASTER),
        (8.22, 9.41, 0.8, 0.8, LIGHT, LAMP),
        (9.41, 9.55, 1.04, 1.04, IRON, METAL),
        (9.55, 10.23, 1.17, 0.21, CAP, METAL),
        (10.23, 10.54, 0.18, 0.12, IRON, METAL),
        (10.54, 11.28, 0.04, 0.02, IRON, METAL),
    ] { g.rod(ground + Y * h, ground + Y * to, a, b, 16, color, m); }
    for i in 0..16 {
        let n = radial(TAU * i as f32 / 16.);
        let (a, b) = (ground + n * 1.41, ground + radial(TAU * (i + 1) as f32 / 16.) * 1.41);
        g.rod(a + Y * 7.91, a + Y * 8.64, 0.034, 0.034, 4, IRON, METAL);
        g.rod(a + Y * 8.64, b + Y * 8.64, 0.035, 0.035, 4, IRON, METAL);
        if i % 2 == 0 { g.rod(ground + n * 0.807 + Y * 8.2, ground + n * 0.807 + Y * 9.53, 0.045, 0.045, 5, IRON, METAL); }
    }
    for i in 0..4 {
        let n = radial(0.8 + PI * 0.5 * i as f32);
        for h in [3.37, 6.63] {
            let a = ground + n * (1.596 - 0.078 * h) + Y * h;
            g.cuboid(a, cross(Y, n) * 0.17, Y * 0.352, n * 0.079, IRON, METAL);
            g.cuboid(a - Y * 0.39, cross(Y, n) * 0.23, Y * 0.059, n * 0.139, IVORY, PLASTER);
        }
    }
    g.block(ground + Y * 1.23 + Z * 1.46, v3(0.405, 0.854, 0.12), IRON, TIMBER);
}
/// Usual colours are roof 0xb64632 and wall 0xffdaa5.
pub fn cottage(g: &mut Mesh, ground: V3, angle: f32, scale: f32, roof: C, wall: C) {
    let (x, y, z) = (radial(angle) * scale, Y * scale, radial(angle + PI * 0.5) * scale);
    let p = |a: f32, b: f32, c: f32| ground + x * a + y * b + z * c;
    const SHADOW: C = 0x413837;
    const BEAM: C = 0x674432;
    const GLASS: C = 0x405261;
    const CREAM: C = 0xf8e5c1;
    g.cuboid(p(0., 0.05, 0.), x * 2., y * 0.58, z * 1.42, 0x77675a, STONE);
    g.cuboid(p(0., 1.23, 0.), x * 1.93, y * 1.05, z * 1.35, wall, PLASTER);
    for s in [-1f32, 1.] {
        let r = (z * s * 1.7 - y * 1.34) * 0.5;
        let n = unit(cross(r, x * s)) * scale;
        g.cuboid(p(0., 2.79, 0.85 * s), x * 2.19, n * 0.11, r * s, roof, PLASTER);
        g.cuboid(p(0., 2.06, 1.59 * s), x * 2.13, y * 0.097, z * 0.082, BEAM, TIMBER);
        let a = p(1.93 * s, 2.25, 0.);
        g.tri_n(a + z * 1.35, a - z * 1.35, a + y * 1.2, wall, PLASTER, x * s / scale);
        for k in [-1f32, 1.] {
            let b = p(1.25 * k, 1.32, 1.357 * s);
            g.cuboid(b, x * 0.37, y * 0.45, z * 0.033, SHADOW, TIMBER);
            g.cuboid(b + z * (s * 0.04), x * 0.31, y * 0.38, z * 0.036, GLASS, PLASTER);
            g.cuboid(b + z * (s * 0.08), x * 0.035, y * 0.45, z * 0.04, CREAM, TIMBER);
            g.cuboid(b + z * (s * 0.08), x * 0.32, y * 0.03, z * 0.04, CREAM, TIMBER);
            g.cuboid(b - y * 0.46, x * 0.46, y * 0.06, z * 0.15, BEAM, TIMBER);
            g.cuboid(p(1.93 * k, 1.25, 1.35 * s), x * 0.06, y * 0.99, z * 0.07, BEAM, TIMBER);
        }
    }
    g.cuboid(p(0.07, 1., 1.36), x * 0.39, y * 0.78, z * 0.06, 0x396966, TIMBER);
    g.cuboid(p(-1.19, 3.26, -0.54), x * 0.22, y * 0.85, z * 0.246, 0xad6752, STONE);
    g.cuboid(p(-1.19, 4.11, -0.54), x * 0.27, y * 0.097, z * 0.288, SHADOW, STONE);
    g.rod(p(-2.24, 3.5, 0.), p(2.24, 3.5, 0.), 0.14 * scale, 0.14 * scale, 6, shade(roof, 0.8), PLASTER);
}
