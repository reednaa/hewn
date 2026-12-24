pub use crate::blood::*;
pub mod blood_art {
    use super::*;
    use crate::shaping::shaping;

    /// Subtract an eight-sided channel from just the struck section, including
    /// clothes on that section. Clip straddling faces and retain their original
    /// normal and material. The bore walls run back into the severed tissue.
    pub fn puncture(mesh: &mut Mesh, first: usize, frame: &shaping::Frame, hole: &BloodOpening) {
        let (p, n) = (frame.point(hole.p), frame.direction(hole.n));
        let u = unit(cross(n, if n.y.abs() < 0.9 { Y } else { X }));
        let v = cross(n, u);
        let radius = clamp(0.0028 + 0.0017 * hole.area.sqrt(), 0.004, 0.013);
        let mut plane = [n; 10];
        plane[1] = -n;
        let mut limit = [0.048f32; 10];
        limit[1] = 0.011;
        for i in 0..8 {
            let t = TAU * i as f32 / 8.;
            plane[i + 2] = u * t.cos() + v * t.sin();
            limit[i + 2] = radius * (0.88 + 0.20 * Blood::random(i as u32 + 51));
        }
        let mut out = Mesh::default();
        let mut front = 0f32;
        let mut i = first;
        while i + 2 < mesh.v.len() {
            let src = [mesh.v[i], mesh.v[i + 1], mesh.v[i + 2]];
            i += 3;
            let (mut a, mut b, mut c) = ([V3::ZERO; 16], [V3::ZERO; 16], [V3::ZERO; 16]);
            for (a, v) in a.iter_mut().zip(&src) { *a = v.pos(); }
            let (lo, hi) = (vmin(a[0], vmin(a[1], a[2])), vmax(a[0], vmax(a[1], a[2])));
            if distance_squared(p, vclamp(p, lo, hi)) > sq(0.053) { continue; }
            if (0..10).any(|j| a[..3].iter().all(|&q| dot(q - p, plane[j]) > limit[j])) { continue; }
            let mut count = 3;
            let prior = out.v.len();
            let normal = shaping::normal(&src[0]);
            for j in 0..10 {
                if count < 3 { break; }
                let (mut inner, mut keep) = (0, 0);
                for e in 0..count {
                    let (x, y) = (a[e], a[(e + 1) % count]);
                    let (d, g) = (dot(x - p, plane[j]) - limit[j], dot(y - p, plane[j]) - limit[j]);
                    if d > 0. { b[keep] = x; keep += 1; } else { c[inner] = x; inner += 1; }
                    if (d > 0.) != (g > 0.) {
                        let hit = blend(x, y, d / (d - g));
                        b[keep] = hit; keep += 1;
                        c[inner] = hit; inner += 1;
                    }
                }
                for k in 1..keep.saturating_sub(1) { out.tri_n(b[0], b[k], b[k + 1], src[0].albedo, src[0].attrs, normal); }
                count = inner;
                a[..count].copy_from_slice(&c[..count]);
            }
            if count < 3 { out.v.truncate(prior); continue; }
            for q in &a[..count] { front = max(front, dot(*q - p, n)); }
            i -= 3;
            let last = mesh.v.len() - 3;
            mesh.v.copy_within(last.., i);
            mesh.v.truncate(last);
        }
        mesh.v.extend_from_slice(&out.v);
        // A ragged lip around a recessed cavity, open to the blood channel.
        let edge = |i: i32| {
            let a = TAU * ((i % 8) as f32 + 0.5) / 8.;
            u * a.cos() + v * a.sin()
        };
        let (top, base) = (p + n * (front + 0.001), p - n * 0.009);
        for j in 0..8 {
            let (a, b) = (edge(j) * radius, edge(j + 1) * radius);
            mesh.quad(top + a * 0.82, top + b * 0.82, top + b * 1.42 - n * 0.002, top + a * 1.42 - n * 0.002, 0xb21722, LOOSE);
            mesh.quad(base + a * 0.64, base + b * 0.64, top + b * 0.85, top + a * 0.85, 0x6b0815, LOOSE);
            mesh.tri(base, base + a * 0.64, base + b * 0.64, 0x390812, LOOSE);
        }
    }
    pub fn outside(mesh: &mut Mesh, flow: &Blood, frame: impl Fn(i32, V3) -> shaping::Frame, cutaway: bool, plane: Option<crate::slicing::Plane>) {
        for d in &flow.drops {
            if d.travel > 0. {
                if cutaway {
                    let f = frame(d.part, d.p);
                    mesh.cuboid(f.point(d.p), f.x * 0.0055, f.y * 0.0055, f.z * 0.0055, 0xff3428, LOOSE);
                }
                continue;
            }
            if plane.is_some_and(|p| p.above(d.p) > 0.) { continue; }
            // Elongate the voxel along its velocity, keeping the cross section
            // narrower in the faster part of the jet.
            let speed = length(d.v);
            let f = shaping::along_ref(d.p, if speed > 0.001 { d.v } else { Y }, X);
            let size = if d.film { 0.0074 } else { 0.0049 + 0.0029 * Blood::random(d.seed) };
            let stretch = 1. + min(1.65, speed * 0.44);
            let r = size / stretch.sqrt();
            let tint = mix_color(0x940920, 0xff2424, Blood::random(d.seed.wrapping_add(632)));
            mesh.cuboid(d.p, f.x * r, f.y * (size * stretch), f.z * r, tint, LOOSE);
        }
        for s in &flow.spots {
            let area = 0.0105 + 0.0038 * (min(s.units, 12) as f32).sqrt();
            let depth = 0.0013 + 0.00045 * min(7, s.units) as f32;
            let axis = radial(16. * s.p.x + 11. * s.p.z);
            let tint = mix_color(0xd0111c, 0x610819, saturate(0.17 * s.units as f32));
            mesh.cuboid(s.p + Y * depth, axis * area, Y * (depth + 0.0015), cross(axis, Y) * (area * 0.89), tint, LOOSE);
        }
    }
}
