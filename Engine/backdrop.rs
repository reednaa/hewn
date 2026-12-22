pub use crate::mesh::*;

/// Several overlapping ridgelines. The gaps on the seaward side are intentional.
pub fn skyline(g: &mut Mesh, scene: i32) {
    for ridge in 0..3 {
        let distance = (161 - 47 * ridge) as f32;
        let steps = 384;
        let rf = ridge as f32;
        let mut r = RNG::new((301 + ridge * 104) as u32);
        let (mut last, mut first) = ([V3::ZERO; 6], [V3::ZERO; 6]);
        for i in 0..=steps {
            let v = radial(i as f32 * TAU / steps as f32);
            let (x, z) = (v.x, v.z);
            let scale = match scene { 0 => 0.28, 1 => 0.43, _ => 0.68 };
            let mut h = distance * scale * (0.16 + 1.41 * fbm(x * 5. + 26. * rf, z * 6.3 + 7.));
            let notch = gauss(x + 0.09, z + 1., 0.33, 0.49);
            h *= match scene {
                0 => (1. - notch * 0.85) * (0.6 + 0.5 * smooth(-0.8, 0.9, z)) * smooth(-0.08, 0.86, x.abs() + 0.6 * z + 0.55 - 0.18 * rf),
                1 => 1. - notch * 0.56,
                _ => 0.68 - 0.576 * gauss(x - 0.26, z + 1., 0.228, 0.45),
            };
            h *= [1., 0.8, 0.47][ridge as usize];
            // Broad summits determine the composition. Finer ridges add
            // ravines, secondary peaks and a dark tree line near the coast.
            let folds = noise(x * 22. + rf * 11., z * 22., 383);
            let rim = noise(x * 74., z * 74., (ridge + 319) as u32);
            let crags = 0.82 + 0.27 * folds + 0.12 * rim;
            h *= if scene == 0 { crags } else { blend(1., crags, 0.6) };
            if scene == 0 && ridge == 0 { h += distance * 0.057 * gauss(x + 0.615, z + 0.791, 0.158, 0.164); }
            if scene == 0 && ridge == 1 { h *= 1.16; }
            h -= 2.;
            let mut next = [V3::ZERO; 6];
            let d = distance * (0.85 + 0.25 * noise(x * 10., z * 10., ridge as u32));
            let shoulder = (folds - 0.5) * distance * 0.052;
            for j in 0..=5 {
                let b = j as f32 * 0.2;
                let mut p = v * (d * (0.72 + 0.28 * b) + r.range(-1.2, 1.2)) + Y * (-4. + (h + 4.) * b);
                p += v3(v.z, 0., -v.x) * shoulder * (1. - b);
                if i == 0 { first[j] = p; }
                if i == steps { p = first[j]; }
                next[j] = p;
                if i == 0 || j == 0 { continue; }
                let mut c = [0x65789a, 0x426e80, 0x386968][ridge as usize];
                if scene == 2 && p.y > distance * 0.29 { c = mix_color(c, 0xf8f2ed, smooth(distance * 0.29, distance * 0.35, p.y)); }
                if scene == 0 {
                    let stone = [0x93a6c0, 0x586d8c, 0x265069][ridge as usize];
                    c = shade(mix_color(c, stone, smooth(0.29, 0.99, b + 0.116 * (rim - 0.5))), 0.91 + 0.17 * folds);
                }
                g.quad(last[j - 1], next[j - 1], next[j], last[j], c, HIGHLAND);
            }
            last = next;
        }
    }
}
