pub use crate::tree_parts::*;

pub mod botany {
    use super::*;
    use crate::voronoi;

    /// The high byte is unused by RGB. Give a material point coordinates
    /// along and across the vein so it keeps its pigment when it bends,
    /// tears free, or moves into a player-built wall.
    pub fn surface(tint: C, along: f32, side: f32) -> C {
        let s = clamp((side * 6.).round() + 8., 1., 15.) as u32;
        let t = (saturate(along) * 15.).round() as u32;
        (tint & 0xffffff) | (s << 24) | (t << 28)
    }
    /// The high byte of a leaf's normal names what grows on the plate, and one
    /// of sixteen arrangements. Zero is a single plain blade.
    pub fn kind(species: treeparts::Species, seed: u32) -> u32 {
        // There is room for seven. Juniper carries short needles like a fir.
        let shoot = if species == treeparts::Species::Juniper { treeparts::Species::Fir } else { species };
        (shoot as u32 + 1) << 24 | (hash32(seed) & 15) << 27
    }
    #[inline] pub fn tissue(tint: C) -> V2 { v2((tint >> 28) as f32 / 15., (((tint >> 24) & 15) as f32 - 8.) / 6.) }

    /// Vein intervals are addressed from the stalk, including on a previously
    /// torn leaf. Each flank branches away from the midrib at its own slope.
    #[derive(Clone, Copy, Debug)]
    pub struct Veins { pub seed: u32, pub count: i32, pub end: i32 }
    impl Veins {
        pub fn new(l: &TreeLimb) -> Veins {
            let count = clamp((distance(l.a, l.b) / 0.0025).ceil() as i32, 1, 65536);
            Veins { seed: l.uid, count, end: ((l.u1 * count as f32).round() as i32).max(1) }
        }
        pub fn boundary(&self, i: i32) -> f32 {
            let count = self.count as f32;
            if i == 0 || i == self.count { return i as f32 / count; }
            let site = |j: i32| j as f32 + 0.5 + 0.42 * (random2(j, 1, self.seed) - 0.5);
            0.5 * (site(i - 1) + site(i)) / count
        }
        pub fn side_offset(&self, side: f32) -> f32 {
            side.abs() * (0.32 + 0.43 * random2((side > 0.) as i32, 2, self.seed)) / self.count as f32
        }
        pub fn coordinate(&self, l: &TreeLimb, v: &Vertex) -> f32 {
            treeparts::projection(l, v.pos()) - self.side_offset(tissue(v.albedo).y)
        }
        /// Reproject a contact on the moving, folded blade into the original
        /// tissue. Loading and geometry must select exactly the same bond.
        /// `shift(j)` displaces the j-th vertex of the limb.
        pub fn locate(&self, m: &Mesh, l: &TreeLimb, hit: V3, shift: impl Fn(u32) -> V3) -> i32 {
            let (mut best, mut along) = (f32::INFINITY, 0f32);
            for (j, v) in (0..).step_by(3).zip(m.v[l.first as usize..(l.first + l.count) as usize].chunks_exact(3)) {
                let a = v[0].pos() + shift(j);
                let b = v[1].pos() + shift(j + 1) - a;
                let c = v[2].pos() + shift(j + 2) - a;
                let n = cross(b, c);
                let h = dot(n, n);
                if h < 1.0e-18 { continue; }
                let q = hit - a;
                let mut x = saturate(dot(cross(q, c), n) / h);
                let mut y = saturate(dot(cross(b, q), n) / h);
                let sum = max(1., x + y);
                x /= sum;
                y /= sum;
                let d = length_squared(q - b * x - c * y);
                if d >= best { continue; }
                best = d;
                along = self.coordinate(l, &v[0]) * (1. - x - y) + self.coordinate(l, &v[1]) * x + self.coordinate(l, &v[2]) * y;
            }
            self.weakest(along)
        }
        pub fn strength(&self, i: i32) -> f32 { 0.68 + 0.64 * random2(i, 3, self.seed) }
        pub fn weakest(&self, along: f32) -> i32 {
            let k = clamp((along * self.count as f32).floor() as i32, 0, self.end - 1);
            let cost = |i: i32| sq((self.boundary(i) - along) * self.count as f32) + 0.58 * self.strength(i);
            ((k - 1).max(0)..=(k + 1).min(self.end - 1)).min_by(|&a, &b| cost(a).total_cmp(&cost(b))).unwrap_or(k)
        }
    }

    /// Grow a thin plate in material coordinates. The two long sides of its
    /// Voronoi cell fold about the vein. The outer four corners and the two ends
    /// stay shared by all incident triangles as the lamina twists. Each stalk
    /// has its own junction, dry mass, tint and lineage in the growing tree.
    #[allow(clippy::too_many_arguments)]
    pub fn leaf(m: &mut Mesh, parent: i32, joint: V3, base: V3, tip: V3, across: V3, fold: f32, tint: C, seed: u32, species: treeparts::Species) {
        let needle = matches!(species, treeparts::Species::Pine | treeparts::Species::Fir | treeparts::Species::Juniper);
        let start = m.v.len();
        let run = tip - base;
        let mut n = unit(cross(across, run));
        if n.y < 0. { n = -n; }
        let lift = n * fold;
        let cell = voronoi::Footprint::new((seed & 0x7fffffff) as i32);
        let at = cell.rim[5].y;
        let span = cell.rim[2].y - at;
        // Corner position with its coordinates in the tissue.
        let mut v = cell.rim.map(|q| {
            let t = (q.y - at) / span;
            // Fold a thin cell along the rib. Slightly narrower shoulders
            // leave space between adjacent sprays of the same shoot.
            let mut side = (q.x - blend(cell.rim[5].x, cell.rim[2].x, t)) * 2.;
            if needle && t > 0.5 { side *= 0.57; }
            (base + run * t + across * side - lift * (side.abs() + 0.36 * side * t), v2(t, side))
        });
        let (root, end) = ((base, V2::ZERO), (tip, v2(1., 0.)));
        v[5] = root;
        v[2] = end;
        let flex = 0.61 + 0.36 * (seed & 255) as f32 / 255.;
        let reach = max(0.00001, distance(joint, tip));
        let mut emit = |corners: [(V3, V2); 3], light: f32, grown: bool| {
            let mut normal = face(corners[0].0, corners[1].0, corners[2].0);
            if dot(normal, n) < 0. { normal = -normal; }
            normal = unit(normal + n * 0.44 + Y * 0.25);
            let color = shade(tint, light);
            for (p, uv) in corners {
                let t = saturate(length(p - joint) / reach);
                m.v.push(Vertex::new(p, normal, surface(shade(color, 0.76 + 0.42 * t), uv.x, uv.y), wind(LEAF, t * flex)));
                if grown { m.v.last_mut().unwrap().normal |= kind(species, seed); }
            }
        };
        if distance_squared(base, joint) > 0.00001 {
            let edge = (base + across * 0.056, V2::ZERO);
            emit([(joint, V2::ZERO), edge, root], 0.64, false);
            // Carry the root of the plate and the stalk on a shared edge.
            emit([edge, v[4], root], 0.79, false);
        }
        emit([root, v[0], end], 0.97, true);
        emit([v[0], v[1], end], 0.91, true);
        emit([root, end, v[4]], 1.09, true);
        emit([v[4], end, v[3]], 1.035, true);
        treeparts::foliage(m, parent, joint, start);
        if m.tree_id != 0 {
            let l = m.limbs.last_mut().unwrap();
            // Every independent blade must own a positive share, although
            // structural members are weighed in grams.
            l.grams = l.grams.max(1);
            l.b = tip;
        }
    }
}
