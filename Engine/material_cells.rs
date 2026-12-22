pub use crate::artifact::*;

pub mod cells {
    use crate::artifact::*;
    use crate::voronoi::Patch;

    /// A jittered 3D Voronoi diagram. One site per unit box, with reciprocal
    /// links to the six face, twelve edge and eight corner neighbours. A link
    /// exists only where the sites share a positive area of bisector.
    #[derive(Clone, Copy, Debug, Default)]
    pub struct Lattice {
        pub seed: u32,
        /// Integer address of a cropped grid in the parent.
        pub origin: V3,
    }
    impl Lattice {
        pub const AXES: usize = 13;
        pub const STEPS: [V3; Self::AXES] = [
            X, Y, Z, v3(1., 1., 0.), v3(1., -1., 0.), v3(1., 0., 1.), v3(1., 0., -1.), v3(0., 1., 1.), v3(0., 1., -1.),
            v3(1., 1., 1.), v3(1., 1., -1.), v3(1., -1., 1.), v3(1., -1., -1.),
        ];
        pub const fn new(seed: u32) -> Lattice { Lattice { seed, origin: V3::ZERO } }
        #[inline] pub fn key(&self, base: V3, salt: u32) -> u32 {
            let base = base + self.origin;
            hash32((base.x as i32 as u32).wrapping_mul(0x9e3779b9) ^ (base.y as i32 as u32).wrapping_mul(0x52dce729)
                ^ (base.z as i32 as u32).wrapping_mul(0x85ebca6b) ^ salt)
        }
        #[inline] pub fn site(&self, base: V3) -> V3 {
            let h = self.key(base, self.seed);
            // With displacement <= .12, even the worst site in the next
            // box beats a site two boxes away. At an axial distance .88
            // its squared advantage is .52, versus <= .48 across both
            // transverse axes (compare with the nearest transverse box).
            base + 0.5 + (v3((h & 1023) as f32, ((h >> 10) & 1023) as f32, ((h >> 20) & 1023) as f32) - 511.5) * (0.12f32 / 512.)
        }
        pub fn address(&self, p: V3) -> V3 {
            let base = v3(p.x.floor(), p.y.floor(), p.z.floor());
            let mut best = base;
            let mut distance = distance_squared(self.site(base), p);
            for step in Self::STEPS {
                for sign in [-1f32, 1.] {
                    let q = base + step * sign;
                    let d = distance_squared(self.site(q), p);
                    if d < distance { distance = d; best = q; }
                }
            }
            best
        }
    }
    /// Work relative to the site to keep the clipping tolerances
    /// independent of distance from the origin on kilometre-scale grids.
    #[derive(Clone, Copy, Debug)]
    pub struct Cell { pub center: V3, pub d: [V3; 2 * Lattice::AXES] }
    impl Cell {
        pub fn new(grid: &Lattice, base: V3) -> Cell {
            let center = grid.site(base);
            let mut d = [V3::ZERO; 2 * Lattice::AXES];
            for (pair, step) in d.chunks_exact_mut(2).zip(Lattice::STEPS) {
                pair[0] = grid.site(base + step * -1.) - center;
                pair[1] = grid.site(base + step * 1.) - center;
            }
            Cell { center, d }
        }
        pub fn outside(&self, p: V3) -> f32 {
            self.d.iter().fold(f32::NEG_INFINITY, |gap, &v| max(gap, dot(p - self.center - v * 0.5, unit(v))))
        }
        /// Clip by every bisector except number `skip`.
        #[inline] pub fn clip<P: Patch>(&self, polygon: &mut P, skip: Option<usize>) {
            for (i, &d) in self.d.iter().enumerate() {
                if polygon.points().len() < 3 { return; }
                let land = 0.5 * length_squared(d);
                if Some(i) != skip && polygon.points().iter().any(|&p| dot(d, p) > land) { polygon.trim(d, land); }
            }
        }
        fn shift<P: Patch>(polygon: &mut P, by: V3) {
            let source = polygon.clone();
            polygon.clear();
            for &p in source.points() { polygon.push(p + by); }
        }
        #[inline] pub fn exterior<P: Patch>(&self, polygon: &mut P) {
            Self::shift(polygon, -self.center);
            self.clip(polygon, None);
            Self::shift(polygon, self.center);
        }
        /// Always emitted by the lower site, including for the other
        /// side of a bond. The same corners serve both fracture faces.
        /// Returns the in-plane axes.
        #[inline] pub fn panel<P: Patch>(&self, p: &mut P, axis: usize) -> (V3, V3) {
            let i = axis * 2 + 1;
            let (n, o) = (unit(self.d[i]), self.d[i] * 0.5);
            let u = unit(cross(if n.y.abs() < 0.9 { Y } else { X }, n));
            let v = cross(n, u);
            p.push(o - 2. * u - 2. * v);
            p.push(o + 2. * u - 2. * v);
            p.push(o + 2. * u + 2. * v);
            p.push(o - 2. * u + 2. * v);
            self.clip(p, Some(i));
            Self::shift(p, self.center);
            (u, v)
        }
    }

    /// A shared weakness belongs to the pair, regardless of which grain is
    /// loaded first. Veins persist over several grains along the bedding.
    pub fn mineral_bond(field: &Lattice, a: V3, b: V3, bedding: f32) -> f32 {
        let alignment = unit(field.site(a) - field.site(b)).y.abs();
        let mid = (a + b) * 0.5 + field.origin;
        let vein = noise(mid.x * 0.19 + mid.y * 3., mid.z * 0.21, field.seed);
        let h = hash32(field.key(a, field.seed) ^ field.key(b, field.seed));
        (0.71 + 0.34 * vein + 0.3 * (h >> 8) as f32 / 16777216.) * (1. - bedding * sq(alignment))
    }

    #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
    #[repr(i32)]
    pub enum Kind { #[default] Rock, Ore, Wood, Plant, Cord, Charcoal, Slag, Iron, Mixed }
    impl Kind {
        pub fn from_index(i: i32) -> Option<Kind> {
            use Kind::*;
            [Rock, Ore, Wood, Plant, Cord, Charcoal, Slag, Iron, Mixed].get(i as usize).copied()
        }
    }
    pub fn kind(a: &Artifact) -> Kind {
        let m = &a.matter;
        if m.iron != 0 { return Kind::Iron; }
        if m.ore != 0 { return Kind::Ore; }
        if m.carbon != 0 { return Kind::Charcoal; }
        if m.slag != 0 { return Kind::Slag; }
        match a.item {
            Item::Stone => Kind::Rock,
            Item::Log | Item::Stick => Kind::Wood,
            Item::Fibre => Kind::Plant,
            Item::Cord => Kind::Cord,
            _ => Kind::Mixed,
        }
    }
    pub fn seed(a: &Artifact) -> u32 {
        if a.cell_seed != 0 { a.cell_seed } else { hash32(a.seed ^ a.id as u32 ^ (a.id >> 32) as u32) | 1 }
    }

    #[derive(Clone, Copy, Debug)]
    pub struct Crossing { pub height: f32, pub resistance: f32 }
    impl Default for Crossing { fn default() -> Self { Crossing { height: 0., resistance: 1. } } }

    /// The coordinates here are in the parent stock, before a piece was
    /// recentered. Lengths are effective bundle/grain scales in metres.
    #[derive(Clone, Copy, Debug)]
    pub struct Structure {
        pub kind: Kind,
        pub field: Lattice,
        pub origin: V3, pub scale: V3,
        pub split: f32, pub roughness: f32, pub twist: f32, pub bedding: f32, pub pores: f32,
    }
    impl Default for Structure {
        fn default() -> Self {
            Structure { kind: Kind::Rock, field: Lattice::default(), origin: V3::ZERO, scale: V3::splat(0.004),
                split: 1., roughness: 1., twist: 0., bedding: 0., pores: 0. }
        }
    }
    impl Structure {
        pub fn new(a: &Artifact) -> Structure {
            let mass = max(1, a.milligrams()) as f32;
            let mut s = Structure { kind: kind(a), field: Lattice::new(seed(a)), origin: a.cell_origin, ..Default::default() };
            match s.kind {
                Kind::Wood => { s.scale = v3(0.0038, 0.011, 0.0038); s.split = 0.36; }
                Kind::Plant => { s.scale = v3(0.0011, 0.009, 0.0011); s.split = 0.17; }
                Kind::Cord => { s.scale = v3(0.0016, 0.014, 0.0016); s.split = 0.34; s.twist = TAU / 0.046; }
                Kind::Charcoal => { s.scale = V3::splat(0.003); s.split = 0.55; s.pores = 0.48; }
                Kind::Ore => { s.bedding = 0.42; s.pores = 0.25 * a.matter.ore as f32 / mass; }
                Kind::Slag => { s.scale = V3::splat(0.0026); s.pores = 0.36; }
                Kind::Iron => {
                    s.scale = V3::splat(0.002);
                    s.roughness = 0.42 - 0.22 * smooth(500., 1100., a.matter.temperature);
                    s.pores = saturate(a.matter.slag as f32 / mass);
                }
                _ => s.bedding = 0.33,
            }
            s
        }
        #[inline] pub fn local(&self, p: V3) -> V3 {
            let mut p = p + self.origin;
            if self.twist != 0. {
                let angle = -self.twist * p.y;
                p.set_xz(p.xz() * angle.cos() + v2(-p.z, p.x) * angle.sin());
            }
            p / self.scale
        }
        pub fn bond(&self, a: V3, b: V3) -> f32 {
            let field = &self.field;
            let mut strength = if self.bedding != 0. { mineral_bond(field, a, b, self.bedding) } else {
                let n = unit(field.site(b) - field.site(a));
                let h = hash32(field.key(a, field.seed) ^ field.key(b, field.seed));
                (0.68 + 0.64 * ((h >> 8) as f32 / 16777216.)) * blend(self.split, 1., n.y.abs())
            };
            let pore = |q: V3| (field.key(q, field.seed ^ 713) >> 8) as f32 * (1. / 16777216.) < self.pores;
            if self.pores != 0. && (pore(a) || pore(b)) { strength *= 0.38; }
            strength
        }
        /// Trace the guide normal through the containing cell. Take its two
        /// exit faces as possible paths. A cheap bond can divert the crack,
        /// while distance and a grazing angle penalise a long detour.
        pub fn crossing(&self, p: V3, n: V3) -> Crossing {
            let q = self.local(p);
            let base = self.field.address(q);
            let center = self.field.site(base);
            let mut ray = if self.twist != 0. { (self.local(p + n * 0.00005) - self.local(p - n * 0.00005)) / 0.0001 } else { n / self.scale };
            let reach = 1. / length(ray);
            ray *= reach;
            let mut distance = [f32::INFINITY; 2];
            let mut other = [V3::ZERO; 2];
            let mut offset = [V3::ZERO; 2];
            for step in Lattice::STEPS {
                for sign in [-1f32, 1.] {
                    let next = base + step * sign;
                    let delta = self.field.site(next) - center;
                    let slope = dot(ray, delta);
                    if slope.abs() < 1.0e-7 { continue; }
                    let t = dot(center - q + 0.5f32 * delta, delta) / slope.abs();
                    let j = (slope > 0.) as usize;
                    if t < distance[j] { distance[j] = max(0., t); other[j] = next; offset[j] = delta; }
                }
            }
            let mut best = Crossing::default();
            let mut score = f32::INFINITY;
            for j in 0..2 {
                // Without a neighbour ahead the address zero stands in.
                let d = if distance[j] == f32::INFINITY { self.field.site(other[j]) - center } else { offset[j] };
                let cost = self.bond(base, other[j]);
                let alignment = dot(unit(d), ray).abs();
                let value = cost + 0.6 * distance[j] + 0.45 * (1. - alignment);
                if value < score {
                    score = value;
                    best = Crossing { height: distance[j] * reach * if j != 0 { 1. } else { -1. } * self.roughness, resistance: cost };
                }
            }
            best
        }
    }
}
