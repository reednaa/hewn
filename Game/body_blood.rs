pub use crate::forearm::*;
pub mod anatomy {
pub use crate::anatomy::anatomy::*;
use super::*;
use std::sync::LazyLock;

/// Keep the original packet IDs for saves and the initial regional volumes.
/// HumanVoxels renders at the tissue pitch. After initialization, the circuit
/// tracks each packet's current location independently of this seed layout.
pub fn circulation() -> &'static BloodGrid {
    static LAYOUT: LazyLock<BloodGrid> = LazyLock::new(|| {
        let mut make = BloodGridBuilder::new(0.011);
        let pitch = make.grid.pitch;
        for (part, s) in sections().iter().enumerate() {
            let k = part as i32;
            let inside = |p: V3| ![AIR, SKIN, BONE, SPINAL].contains(&s.at(p));
            for t in s.paths.iter().filter(|t| t.kind == VESSEL) {
                make.branch(k, t.a, t.b, true, inside);
                for side in [-1f32, 1.] { make.branch(k, t.a + X * (side * 0.009), t.b + X * (side * 0.009), false, inside); }
            }
            for o in s.organs.iter().filter(|o| [HEART, LIVER, LEFT_LUNG, RIGHT_LUNG].contains(&o.kind)) {
                let n = (o.radii.y / pitch).ceil() as i32;
                for j in -n..=n { for i in -7..=7 { for l in -7..=7 {
                    let d = v3(i as f32, j as f32, l as f32) * pitch;
                    if length_squared(d / o.radii) > 0.90 { continue; }
                    if o.kind != HEART && hash32(((j + 13) * 900 + (i + 7) * 21 + (l + 7)) as u32) % 10 != 0 { continue; }
                    make.add(k, o.center + d, o.kind == HEART, inside);
                } } }
            }
            // Split into longitudinal branches with smaller transverse
            // connections. Sample the actual tapered cross section.
            let count = if part <= HIPS { 14 } else if (L_THIGH..=R_CALF).contains(&part) { 10 } else { 6 };
            let layers = ((s.back().y - s.front().y) / pitch) as i32;
            for i in 0..count {
                let mut last = V3::ZERO;
                for j in 1..=layers {
                    let r = s.slice(s.front().y + j as f32 * pitch);
                    let t = TAU * i as f32 / count as f32 + 0.13 * (j as f32 * 0.23 + (i * 2) as f32).sin();
                    let width = if i % 3 == 0 { 0.51f32 } else { 0.77 };
                    let p = v3(r.x * width * t.cos(), r.y, r.back + r.z * width * t.sin());
                    if j > 1 { make.branch(k, last, p, false, inside); }
                    if (j + 3 * i) % 7 == 0 { make.branch(k, p, v3(p.x * 0.18, r.y - pitch, r.back), false, inside); }
                    last = p;
                }
            }
            match part {
                L_HAND | R_HAND => for t in s.paths.iter().filter(|t| t.kind == SKIN) { make.branch(k, t.a, t.b, false, |p| s.at(p) != AIR); },
                CHEST => for x in [-1f32, 1.] { make.branch(k, v3(-0.016, 0.098, 0.032), v3(x * 0.170, 0.094, 0.), true, inside); },
                L_FOOT | R_FOOT => for i in -2..=2 {
                    let i = i as f32;
                    make.branch(k, v3(i * 0.008, 0.034, 0.074), v3(i * 0.019, -0.014, -0.115), false, inside);
                },
                _ => {}
            }
        }
        make.grid
    });
    &LAYOUT
}

/// Outward normal to the moving elliptical envelope, including end caps.
pub fn skin_normal(part: Part, p: V3) -> V3 {
    let s = &sections()[part];
    if (p.y - s.front().y).abs() < 0.003 { return -Y; }
    if (p.y - s.back().y).abs() < 0.003 { return Y; }
    let r = s.slice(p.y);
    let normal = v3(p.x / sq(r.x), 0., (p.z - r.back) / sq(r.z));
    if length_squared(normal) > 1.0e-7 { unit(normal) } else { -Z }
}
}
