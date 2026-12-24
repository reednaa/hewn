//! Rocks. Each is one closed, welded solid cut from
//! its bed by a few joint planes and then worn, so it still mines, rests and
//! weighs like any other stone. Its rock type travels in the high byte of the
//! colour, which stone leaves unused. Its surface is plain, in one tint.
use crate::mesh::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u32)]
pub enum Rock { Granite, Sandstone, Chalk, Slate }
impl Rock {
    pub const ALL: [Rock; 4] = [Rock::Granite, Rock::Sandstone, Rock::Chalk, Rock::Slate];
    pub const FRESH: C = 1 << 27;
    pub fn tag(self) -> C { (self as u32 + 1) << 24 }
    /// The one colour of a piece of this rock, from the colour of the land.
    pub fn tint(self, land: C) -> C {
        let c = rgb(land);
        let grey = blend(V3::splat(dot(c, v3(0.3, 0.59, 0.11))), c, 0.42);
        hex(match self {
            Rock::Granite => grey * v3(0.94, 0.917, 0.893),
            Rock::Sandstone => grey * v3(0.99, 0.90, 0.80),
            Rock::Chalk => blend(grey, v3(0.86, 0.845, 0.80), 0.5) * 0.965,
            Rock::Slate => blend(grey, v3(0.39, 0.43, 0.475), 0.45),
        }) | self.tag()
    }
    /// A newly broken face of the same rock. It is paler than the old skin.
    #[inline] pub fn broken(from: C) -> C {
        if from & Self::FRESH != 0 { return from; }
        let kind = from & 7 << 24;
        mix_color(from, 0xc8c9ce, 0.36) | kind | if kind != 0 { Self::FRESH } else { 0 }
    }
    /// A broken face with this share of ore in it.
    #[inline] pub fn ore(face: C, grade: f32) -> C { mix_color(face, 0xb45128, grade) | face & 0xff << 24 }
    /// Old skin over ore, in the colour that `oreVein` gives it on bedrock.
    #[inline] pub fn stained(skin: C, grade: f32) -> C { mix_color(skin, 0x804529, 0.7 * grade) | skin & 0xff << 24 }
}
/// How the outline came about.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Wear { pub sides: i32, pub skew: f32, pub water: bool }
pub const WEATHERED: Wear = Wear { sides: 7, skew: 0.12, water: false };
pub const RIVER: Wear = Wear { sides: 7, skew: 0.12, water: true };

/// Takes the extent and as many random draws as `Mesh::stone_as`.
#[allow(clippy::too_many_arguments)]
pub fn rock(g: &mut Mesh, kind: Rock, wear: Wear, r: &mut RNG, base: V3, radius: V3, color: C) {
    let own = &mut RNG::new(hash32(r.seed ^ 0x3d91f7b5));
    r.skip(2 + 7 * wear.sides as u32);
    solid(g, own, kind, wear, base, radius, color);
}
fn solid(g: &mut Mesh, r: &mut RNG, kind: Rock, wear: Wear, base: V3, radius: V3, color: C) {
    // Joints run in two or three steep sets, and the bed caps the top.
    let mut planes: Vec<(V3, f32)> = Vec::with_capacity(20);
    let dip = radial(r.f() * TAU) * r.range(0.04, 0.24);
    let bed = unit(Y + dip);
    planes.push((bed, r.range(0.84, 0.97)));
    planes.push((-bed, r.range(0.80, 0.95)));
    let strike = r.f() * TAU;
    let sets = if kind == Rock::Slate { 2 } else { 3 };
    for k in 0..sets {
        for s in [0., PI] {
            let n = radial(strike + s + k as f32 * PI / sets as f32 + r.range(-0.22, 0.22)) + Y * r.range(-0.22, 0.34);
            planes.push((unit(n), r.range(0.80, 1.02)));
        }
    }
    for _ in 0..5 + r.pick(4) {
        let n = radial(r.f() * TAU) + Y * r.range(0.25, 1.4);
        planes.push((unit(n), r.range(0.86, 1.06)));
    }
    let size = length(radius) * 0.577;
    let n = if size < 0.09 { 2 } else if size < 0.32 { 3 } else if size < 0.7 { 4 } else { 5 };
    let sharp = if wear.water { r.range(3.6, 5.5) } else { match kind { Rock::Chalk => 11., Rock::Sandstone => 13., _ => 19. } };
    let salt = (r.seed >> 9) as i32 & 0xffff;
    let place = |v: V3| -> (V3, V3) {
        let (mut sum, mut slope) = (0f32, V3::ZERO);
        for &(n, d) in &planes {
            let x = dot(v, n) / d;
            if x <= 0. { continue; }
            let w = x.powf(sharp - 1.);
            sum += w * x;
            slope += n * (w / d);
        }
        let mut t = sum.powf(-1. / sharp);
        let rough = if wear.water { 0.03 } else { 0.075 };
        let at = v * (t * 2.3);
        t *= 1. + rough * (noise(at.x + at.y * 0.63, at.z - at.y * 0.81, salt as u32 & 255) - 0.5);
        (v * min(t, 1.08), slope)
    };
    // Each face of an octahedron becomes a grid of n * n triangles. Corners
    // on a shared edge come from the same integers, so they weld exactly.
    let corner = |s: V3, i: i32, j: i32| {
        let v = v3(i as f32 * s.x, (n - i - j) as f32 * s.y, j as f32 * s.z);
        let (p, slope) = place(unit(v));
        (base + p * radius, unit(slope / radius))
    };
    let tone = kind.tint(color);
    for octant in 0..8 {
        let s = v3(if octant & 1 != 0 { -1. } else { 1. }, if octant & 2 != 0 { -1. } else { 1. }, if octant & 4 != 0 { -1. } else { 1. });
        let turned = s.x * s.y * s.z < 0.;
        let mut emit = |a: (V3, V3), b: (V3, V3), c: (V3, V3)| {
            let (b, c) = if turned { (c, b) } else { (b, c) };
            for (p, n) in [a, c, b] { g.v.push(Vertex::new(p, n, tone, STONE)); }
        };
        for i in 0..n {
            for j in 0..n - i {
                let (a, b, c) = (corner(s, i, j), corner(s, i + 1, j), corner(s, i, j + 1));
                emit(a, b, c);
                if i + j + 1 < n { emit(b, corner(s, i + 1, j + 1), c); }
            }
        }
    }
}

#[cfg(test)]
mod checks {
    use super::*;
    use crate::stone_damage::mineral;
    #[test]
    fn rocks_are_closed_and_keep_the_stream() {
        for (i, kind) in [Rock::Granite, Rock::Sandstone, Rock::Chalk, Rock::Slate].into_iter().enumerate() {
            for k in 0..24 {
                let seed = 100 * i as u32 + k;
                let radius = v3(1., 0.8, 1.2) * (0.03 + 0.09 * k as f32);
                let (mut m, mut plain) = (Mesh::default(), Mesh::default());
                let (mut a, mut b) = (RNG::new(seed), RNG::new(seed));
                let wear = Wear { water: k % 3 == 0, ..WEATHERED };
                rock(&mut m, kind, wear, &mut a, v3(3., 1., -4.), radius, 0x908678);
                plain.stone_as(&mut b, v3(3., 1., -4.), radius, 0x908678, wear.sides, wear.skew, STONE);
                assert_eq!(a.seed, b.seed);
                assert!(m.v.len() / 3 <= 256, "the strike preview reads one rock at a time");
                let solid = mineral::source(&m, m.v.len(), 0, 0, None).expect("closed rock");
                assert_eq!(solid.original.v.len(), m.v.len());
                assert!(solid.faces.iter().all(|f| !f.reverse));
                for t in m.v.chunks_exact(3) {
                    let n = face(t[0].pos(), t[1].pos(), t[2].pos());
                    assert!(dot(n, (t[0].pos() + t[1].pos() + t[2].pos()) / 3. - v3(3., 1., -4.)) > 0., "{kind:?} {k}");
                }
            }
        }
    }
}
