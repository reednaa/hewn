use crate::mesh::*;

/// Several overlapping ridgelines. The gaps on the seaward side are intentional.
pub fn skyline(g: &mut Mesh, scene: i32) {
    for ridge in 0..3 {
        let distance = (161 - 47 * ridge) as f32;
        let steps = 256;
        let r = &mut RNG::new((301 + ridge * 104) as u32);
        let mut last = [V3::ZERO; 6];
        for i in 0..=steps {
            let a = i as f32 * TAU / steps as f32;
            let v = radial(a);
            let (x, z) = (v.x, v.z);
            let scale = match scene { 0 => 0.28, 1 => 0.43, _ => 0.68 };
            let mut h = distance * scale * (0.16 + 1.41 * fbm(x * 5. + (26 * ridge) as f32, z * 6.3 + 7.));
            let notch = gauss(x + 0.09, z + 1., 0.33, 0.49);
            if scene == 0 {
                // The notch is evaluated in double precision.
                h = (h as f64 * ((1. - (notch * 0.85) as f64) * (0.6 + 0.5 * smooth(-0.8, 0.9, z)) as f64
                    * smooth(-0.08, 0.86, x.abs() + 0.6 * z + 0.55 - 0.18 * ridge as f32) as f64)) as f32;
            }
            if scene == 1 { h *= 1. - notch * 0.56; }
            if scene == 2 { h *= 0.68 - 0.576 * gauss(x - 0.26, z + 1., 0.228, 0.45); }
            if ridge == 1 { h *= 0.8; }
            if ridge == 2 { h *= 0.47; }
            h -= 2.;
            let mut next = [V3::ZERO; 6];
            let d = distance * (0.85 + 0.25 * noise(x * 10., z * 10., ridge as u32));
            for j in 0..=5usize {
                let b = j as f32 * 0.2;
                let mut p = v * (d * (0.72 + 0.28 * b) + r.range(-1.2, 1.2)) + Y * (-4. + (h + 4.) * b);
                if i == steps { p = v3(d * (0.72 + 0.28 * b), -4. + (h + 4.) * b, 0.); }
                next[j] = p;
                if i == 0 || j == 0 { continue; }
                let mut c = match ridge { 0 => 0x65789a, 1 => 0x426e80, _ => 0x386968 };
                if scene == 2 && p.y > distance * 0.29 {
                    c = mix_color(c, 0xf8f2ed, smooth(distance * 0.29, distance * 0.35, p.y));
                }
                g.quad(last[j - 1], next[j - 1], next[j], last[j], c, HIGHLAND);
            }
            last = next;
        }
    }
}
