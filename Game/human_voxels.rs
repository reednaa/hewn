pub use crate::blood_art::*;
pub mod anatomy {
pub use crate::human_art::anatomy::*;
use super::*;
use crate::shaping::shaping;
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
#[repr(u32)]
pub enum Layer { Clothes, Anatomy, BloodView }
/// What a vessel cell carries. The renderer reads it from the high byte.
#[derive(Clone, Copy)]
#[repr(u32)]
enum Bore { Supply, Return, Bed, LeftPump, RightPump, Pulmonary }
/// One local-space page table per section. A nonzero entry is an offset
/// into the same array, addressing an 8 x 8 x 8 block of two-mm cells.
/// Empty blocks consume one word. Interior tissue is queried procedurally
/// by the collision solver and does not require a dense render volume.
#[derive(Clone, Debug, Default)]
pub struct HumanVoxels { pub lower: V3, pub size: V3, pub data: Vec<u32>, pub occupied: i32 }
/// Preserve the source normal for lighting on small or distant cells.
/// The high byte stores a quantized octahedral normal or a vessel tag.
fn normal(n: V3) -> u32 {
    let a = vabs(n);
    let mut p = n.xy() / max(0.00001, a.x + a.y + a.z);
    if n.z < 0. {
        let fold = |other: f32, own: f32| (1. - other.abs()) * if own < 0. { -1. } else { 1. };
        p = v2(fold(p.y, p.x), fold(p.x, p.y));
    }
    let level = |f: f32| ((f * 7.).round() + 7.) as u32;
    level(p.x) + 15 * level(p.y)
}
impl HumanVoxels {
    pub const PITCH: f32 = Human::PITCH;
    pub const TILE: i32 = 8;
    fn start(&mut self, part: Part, source: &Mesh) {
        let bounds = sections()[part].bounds;
        let (mut lo, mut hi) = (-bounds, bounds);
        for v in &source.v {
            lo = vmin(lo, v.pos());
            hi = vmax(hi, v.pos());
        }
        let page = Self::PITCH * Self::TILE as f32;
        let floor = |f: f32| ((f - Self::PITCH) / page).floor() * page;
        self.lower = v3(floor(lo.x), floor(lo.y), floor(lo.z));
        let span = (hi + Self::PITCH - self.lower) / page;
        self.size = v3(span.x.ceil(), span.y.ceil(), span.z.ceil());
        self.data.clear();
        self.data.resize((self.size.x * self.size.y * self.size.z) as usize, 0);
        self.occupied = 0;
    }
    #[inline] fn write(&mut self, x: i32, y: i32, z: i32, value: u32) {
        let (nx, ny, nz) = (self.size.x as u32, self.size.y as u32, self.size.z as u32);
        let (x, y, z) = (x as u32, y as u32, z as u32);
        if x >= nx * 8 || y >= ny * 8 || z >= nz * 8 { return; }
        let index = ((x >> 3) + nx * ((y >> 3) + ny * (z >> 3))) as usize;
        let mut offset = self.data[index] as usize;
        if offset == 0 {
            offset = self.data.len();
            self.data[index] = offset as u32;
            self.data.resize(offset + 512, 0);
        }
        let cell = &mut self.data[offset + ((x & 7) + 8 * (y & 7) + 64 * (z & 7)) as usize];
        self.occupied += (*cell == 0) as i32;
        *cell = value;
    }
    fn rasterize(&mut self, source: &Mesh) {
        for t in source.v.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|i| (t[i].pos() - self.lower) / Self::PITCH);
            let n = cross(b - a, c - a);
            let m = vabs(n).array();
            let mut z = if m[0] > m[1] { 0 } else { 1 };
            if m[2] > m[z] { z = 2; }
            if m[z] < 1.0e-6 { continue; }
            let (x, y) = ((z + 1) % 3, (z + 2) % 3);
            let value = (t[0].albedo & 0xffffff) | (normal(shaping::normal(&t[0])) << 24);
            let (lo, hi) = (vmin(a, vmin(b, c)).array(), vmax(a, vmax(b, c)).array());
            let (a, b, c, n) = (a.array(), b.array(), c.array(), n.array());
            // Project on the widest plane. Half-cell edge tests include
            // cells touched by seams between differently oriented faces.
            let edge = |p: [f32; 3], q: [f32; 3]| {
                let (u, v) = ((p[y] - q[y]) / n[z], (q[x] - p[x]) / n[z]);
                v3(u, v, -p[x] * u - p[y] * v + 0.501 * (u.abs() + v.abs()))
            };
            let edges = [edge(a, b), edge(b, c), edge(c, a)];
            let dz = 0.5 * (m[x] + m[y]) / m[z];
            for j in lo[y] as i32..=hi[y] as i32 {
                // Solve the three half planes for the covered run of this row.
                let v = j as f32 + 0.5;
                let (mut first, mut last) = (lo[x].floor(), hi[x].floor());
                for e in &edges {
                    let c = e.y * v + e.z;
                    let root = -c / e.x - 0.5;
                    if e.x > 0. { first = first.max(root.ceil()); }
                    else if e.x < 0. { last = last.min(root.floor()); }
                    else if c < 0. { last = -1.; }
                }
                let depth = a[z] - (v - a[y]) * n[y] / n[z];
                for k in first as i32..=last as i32 {
                    let h = depth - (k as f32 + 0.5 - a[x]) * n[x] / n[z];
                    let mut p = [0; 3];
                    p[x] = k;
                    p[y] = j;
                    for d in (h - dz) as i32..=(h + dz) as i32 {
                        p[z] = d;
                        self.write(p[0], p[1], p[2], value);
                    }
                }
            }
        }
    }
    fn vessel(&mut self, a: V3, b: V3, r: f32, bore: Bore, along: f32) {
        let d = b - a;
        let length = length(d);
        if length < 0.00001 { return; }
        let axis = d / length;
        let scale = 1. / sq(r);
        let count = (length / 0.008).ceil() as i32;
        for i in 0..count {
            let (l, h) = (a + d * (i as f32 / count as f32), a + d * ((i + 1) as f32 / count as f32));
            let (low, high) = ((vmin(l, h) - r - self.lower) / Self::PITCH, (vmax(l, h) + r - self.lower) / Self::PITCH);
            for z in low.z as i32..=high.z as i32 { for y in low.y as i32..=high.y as i32 {
                let row = self.lower + v3(0.5, y as f32 + 0.5, z as f32 + 0.5) * Self::PITCH - a;
                // Skip rows that pass the whole axis outside the wall.
                let away = row - axis * dot(row, axis);
                let slope = X - axis * axis.x;
                let nearest = away - slope * (dot(away, slope) / max(1.0e-6, length_squared(slope)));
                if length_squared(nearest) > sq(r * 1.01) { continue; }
                for x in low.x as i32..=high.x as i32 {
                    let p = row + X * (x as f32 * Self::PITCH);
                    let u = clamp(dot(p, axis), 0., length);
                    let depth = length_squared(p - u * axis) * scale;
                    if depth > 1. { continue; }
                    // Axial distance in mm and normalized radial area.
                    self.write(x, y, z, ((240 + bore as u32) << 24) | (((depth * 255.) as u32) << 16) | ((along + u) * 1000.) as u32);
                }
            } }
        }
    }
    fn vessels(&mut self, part: Part, detail: bool) {
        let shape = &sections()[part];
        if detail {
            // Small branching vessels follow the taper. Alternate outward
            // and return branches, with short transverse capillary beds.
            let count = if part <= HIPS { 14 } else if (L_THIGH..=R_CALF).contains(&part) { 10 } else { 6 };
            let (top, base) = (shape.back().y - 0.006, shape.front().y + 0.006);
            let steps = max(3, ((top - base) / 0.035) as i32);
            for i in 0..count {
                let k = i as f32;
                let angle = TAU * k / count as f32;
                let returning = i % 2 != 0;
                let (mut last, mut travelled) = (V3::ZERO, 0.);
                for j in 0..=steps {
                    let t = j as f32 / steps as f32;
                    let r = shape.slice(blend(top, base, if returning { 1. - t } else { t }));
                    let a = angle + 0.09 * (9. * t + 2. * k).sin();
                    let depth = 0.70 + 0.10 * (5. * t + k).sin();
                    let p = v3(r.x * depth * a.cos(), r.y, r.back + r.z * depth * a.sin());
                    if j != 0 {
                        self.vessel(last, p, 0.002, if returning { Bore::Return } else { Bore::Supply }, travelled);
                        travelled += distance(last, p);
                    }
                    if (j + i) % 3 == 0 {
                        let at = v3(p.x * 0.33, r.y, r.back + (p.z - r.back) * 0.33);
                        let (from, to) = if returning { (p, at) } else { (at, p) };
                        self.vessel(from, to, 0.00155, Bore::Bed, 0.);
                    }
                    last = p;
                }
            }
            for t in shape.paths.iter().filter(|t| t.kind == SKIN) { self.vessel(t.a, t.b, 0.002, Bore::Bed, 0.); }
            if part >= L_FOOT {
                for j in -2..=2 {
                    let j = j as f32;
                    self.vessel(v3(j * 0.008, 0.034, 0.074), v3(j * 0.019, -0.014, -0.108), 0.0022, Bore::Bed, 0.);
                }
            }
        }
        for t in shape.paths.iter().filter(|t| t.kind == VESSEL) {
            let (from, to) = if part == NECK || part == HIPS { (t.a, t.b) } else { (t.b, t.a) };
            self.vessel(from, to, t.radius, Bore::Supply, 0.);
        }
        for t in &shape.veins { self.vessel(t.a, t.b, t.radius, Bore::Return, 0.); }
        if part == CHEST {
            for side in [-1f32, 1.] {
                let lung = v3(side * 0.091, 0.001, 0.002);
                self.vessel(v3(-0.016, 0.089, 0.034), v3(side * 0.164, 0.090, -0.008), 0.0055, Bore::Supply, 0.);
                self.vessel(v3(-0.008, -0.006, -0.041), lung, 0.008, Bore::Pulmonary, 0.);
                self.vessel(lung, v3(-0.050, -0.029, -0.040), 0.006, Bore::Supply, 0.);
            }
            self.vessel(v3(-0.044, -0.032, -0.044), v3(-0.016, 0.09, 0.034), 0.009, Bore::Supply, 0.);
            self.vessel(v3(0.018, 0.069, 0.022), v3(-0.014, -0.025, -0.045), 0.008, Bore::Return, 0.);
            if detail {
                self.vessel(v3(-0.025, -0.013, -0.048), v3(-0.050, -0.064, -0.050), 0.028, Bore::LeftPump, 0.);
                self.vessel(v3(-0.007, -0.012, -0.043), v3(-0.019, -0.054, -0.057), 0.024, Bore::RightPump, 0.);
            }
        }
    }
    /// Voxelize one section. `source` is an empty scratch mesh that keeps the polygons.
    pub fn bake(&mut self, body: &Human, part: Part, layer: Layer, grasp: bool, source: &mut Mesh) {
        let mut figure = Figure::new(source, body);
        match layer {
            Layer::Clothes => figure.exterior(part, grasp),
            Layer::Anatomy => figure.anatomy_view(part, &sections()[part]),
            Layer::BloodView => {}
        }
        self.start(part, source);
        self.rasterize(source);
        if layer != Layer::Clothes { self.vessels(part, layer == Layer::BloodView); }
    }
}
}
