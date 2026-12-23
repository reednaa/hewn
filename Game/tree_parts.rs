pub use crate::artifact::*;

pub mod treeparts {
    use super::*;
    pub use crate::grain::{Grain, Species, Stock, Wood};
    use std::sync::Arc;

    #[derive(Clone, Copy, Debug)]
    pub struct Cut { pub limb: i32, pub along: f32, pub p: V3, pub axis: V3, pub radius: f32 }
    impl Default for Cut { fn default() -> Cut { Cut { limb: -1, along: 0., p: V3::ZERO, axis: V3::ZERO, radius: 0. } } }
    impl Cut {
        pub fn valid(&self) -> bool { self.limb >= 0 && self.along >= 0. && self.along < 1. && self.radius > 0. }
    }
    #[derive(Clone, Copy, Default, Debug)]
    pub struct Measure {
        pub a: V3, pub b: V3,
        pub length: f32, pub diameter: f32, pub volume: f32, pub mass: f32, pub curve: f32,
        pub branches: i32,
        pub trunk: bool,
        pub origin: u64,
    }

    pub fn record(m: &mut Mesh, id: u64) { m.tree_id = id; }

    #[inline] pub fn projection(l: &TreeLimb, p: V3) -> f32 {
        let d = l.b - l.a;
        dot(d, p - l.a) / max(1.0e-14, length_squared(d))
    }
    #[inline(always)] pub fn point(v: &Vertex) -> V3 { v3(v.x, v.y, v.z) }
    #[inline] pub fn finite(v: V3) -> bool { v.x.is_finite() && v.y.is_finite() && v.z.is_finite() }
    /// The low and high halves of an identity, folded into a material seed.
    #[inline(always)] pub fn fold(id: u64) -> u32 { id as u32 ^ (id >> 32) as u32 }

    /// A regular polygon taper has area n*sin(2*pi/n)*r^2/2. Integrate that
    /// actual section along the limb, including a taper that ends at a point.
    pub fn volume(l: &TreeLimb) -> f32 {
        if l.role == TreeRole::Foliage || l.sides < 3 { return 0.; }
        if l.net_volume > 0. { return l.net_volume; }
        let k = l.sides as f32 * (TAU / l.sides as f32).sin() / 6.;
        k * distance(l.a, l.b) * (sq(l.r0) + l.r0 * l.r1 + sq(l.r1))
    }
    /// What a limb is made of, read from its own surface.
    pub fn species(m: &Mesh, l: &TreeLimb) -> Species {
        m.v[l.first as usize..(l.first + l.count) as usize].iter().find_map(|v| v.grain()).map_or(Species::Pine, |g| g.species)
    }
    /// The wood of a limb in its present state.
    pub fn wood(m: &Mesh, l: &TreeLimb) -> Wood { species(m, l).wood().rotted(m.decay) }
    /// The wood of a whole piece. Work at the bench leaves the grain on its
    /// faces, so a dressed pole is still oak and a rotten one still rotten.
    pub fn timber(m: &Mesh) -> Wood {
        m.v.iter().find_map(|v| v.grain()).map_or(Species::Pine, |g| g.species).wood().rotted(m.decay)
    }
    pub fn weight(m: &Mesh, l: &TreeLimb) -> u32 {
        if l.role == TreeRole::Foliage {
            let mut area = 0f32;
            for t in m.v[l.first as usize..(l.first + l.count) as usize].chunks_exact(3) {
                let a = point(&t[0]);
                area += 0.5 * length(cross(point(&t[1]) - a, point(&t[2]) - a));
            }
            return (area * 34.).round() as i64 as u32;
        }
        // Density is seeded once per living tree. Subdivision divides the
        // measured integer mass, so repeated cuts cannot duplicate a gram.
        let sound = species(m, l).wood();
        let heavy = Wood { density: sound.density + (hash32(fold(m.tree_id)) % sound.spread) as f32, ..sound };
        let density = heavy.rotted(m.decay).density;
        max(1, (volume(l) * density * 1000.).round() as i64) as u32
    }

    #[allow(clippy::too_many_arguments)]
    pub fn tag(m: &mut Mesh, parent: i32, role: TreeRole, a: V3, b: V3, r0: f32, r1: f32, sides: u32, first: usize) -> i32 {
        if m.tree_id == 0 { return -1; }
        let mut l = TreeLimb { a, b, r0, r1, sides, role, parent, first: first as u32,
            count: (m.v.len() - first) as u32, uid: m.limbs.last().map_or(0, |l| l.uid + 1), ..Default::default() };
        if parent >= 0 { l.attach = saturate(projection(&m.limbs[parent as usize], a)); }
        l.grams = weight(m, &l);
        // A plant that lost limbs keeps the ids of the others, so an id is no index.
        m.limbs.push(l);
        m.limbs.len() as i32 - 1
    }
    #[allow(clippy::too_many_arguments)]
    pub fn rod(m: &mut Mesh, parent: i32, role: TreeRole, a: V3, b: V3, r0: f32, r1: f32, sides: i32, color: C, species: Species) -> i32 {
        let first = m.v.len();
        m.rod(a, b, r0, r1, sides, color, TIMBER);
        // A leader continues the stem below it, so its bark runs on unbroken.
        let below = m.limbs.get(parent as isize as usize).filter(|l| role != TreeRole::Branch && role != TreeRole::Root && distance_squared(l.b, a) < 1.0e-8)
            .and_then(|l| Stock::of(m, l)).map(|s| (s.local(a).y, s.girth));
        let (along, girth) = below.unwrap_or_else(|| (8. * random2(m.limbs.len() as i32, sides, fold(m.tree_id) ^ a.x.to_bits() ^ a.z.to_bits()), Grain::girth(r0)));
        let stock = Stock::grown(a, b, along, species, girth);
        let lean = (r0 - r1) / distance(a, b);
        let side = if r1 > 0. { 6 } else { 3 };
        for (k, v) in m.v[first..].iter_mut().enumerate() {
            stock.mark(v);
            if r1 == 0. || k % 9 < side { v.face(unit(stock.outward(v.pos()) + stock.y * lean)); }
        }
        tag(m, parent, role, a, b, r0, r1, sides as u32, first)
    }
    pub fn foliage(m: &mut Mesh, parent: i32, attachment: V3, first: usize) {
        tag(m, parent, TreeRole::Foliage, attachment, attachment, 0., 0., 0, first);
    }

    /// Each range is owned exactly once and parents precede children. This is
    /// also a cheap structural check for a loaded or partially processed tree.
    pub fn valid(m: &Mesh) -> bool {
        if m.tree_id == 0 || m.limbs.is_empty() || m.limbs[0].role == TreeRole::Foliage { return false; }
        let mut at = 0usize;
        let mut total = 0u64;
        for (i, l) in m.limbs.iter().enumerate() {
            if l.count == 0 || l.first as usize != at || l.count % 3 != 0 { return false; }
            if if i == 0 { l.parent != -1 } else { l.parent < 0 || l.parent as usize >= i } { return false; }
            if !(l.u0 >= 0. && l.u0 < l.u1 && l.u1 <= 1. && l.attach >= 0. && l.attach <= 1.) { return false; }
            if !finite(l.a) || !finite(l.b) { return false; }
            if l.parent >= 0 && m.limbs[l.parent as usize].role == TreeRole::Foliage { return false; }
            if i > 0 && l.uid <= m.limbs[i - 1].uid { return false; }
            if l.extra_mg >= 1000 || (l.role != TreeRole::Foliage && l.extra_mg != 0) { return false; }
            total += l.milligrams() as u64;
            if total > i32::MAX as u64 * 1000 { return false; }
            if l.role != TreeRole::Foliage {
                if l.sides < 3 || l.sides > 16 || l.grams == 0 || !(l.r0 > 0. && l.r1 >= 0. && l.r0 < 10. && l.r1 < 10.) { return false; }
                let len2 = length_squared(l.b - l.a);
                if !(len2 >= 1.0e-10 && len2 < 1.0e6) { return false; }
                if !(l.net_volume >= 0. && l.net_volume < 1.0e6) { return false; }
                if l.net_volume > 0. {
                    if l.faces != 0 || l.quads != 0 { return false; }
                } else if l.faces == 0 {
                    if l.quads != 0 || l.count != l.sides * if l.r1 > 0. { 9 } else { 3 } { return false; }
                } else {
                    if l.faces != l.sides && l.faces != 2 * l.sides { return false; }
                    if l.faces < 32 && l.quads >> l.faces != 0 { return false; }
                    if 3 * (l.faces + l.quads.count_ones()) > l.count { return false; }
                }
            } else if l.sides != 0 || l.faces != 0 || l.quads != 0 || l.r0 != 0. || l.r1 != 0. || l.net_volume != 0. { return false; }
            at += l.count as usize;
        }
        at == m.v.len()
    }

    pub fn cut_at(m: &Mesh, index: i32, mut along: f32) -> Cut {
        if index < 0 || index as usize >= m.limbs.len() || !along.is_finite() { return Cut::default(); }
        let l = &m.limbs[index as usize];
        if l.role == TreeRole::Foliage { return Cut::default(); }
        let length = distance(l.b, l.a);
        // A lateral branch can come off at its true junction. A terminal
        // cap and a point at the base of an already loose piece are not cuts.
        if (1. - along) * length < 0.012 || along * length < -0.002 { return Cut::default(); }
        if along * length < 0.012 {
            if l.parent < 0 || l.role == TreeRole::Trunk { return Cut::default(); }
            along = 0.;
        } else if l.grams < 2 { return Cut::default(); }
        let radius = blend(l.r0, l.r1, along);
        if radius < 0.001 { return Cut::default(); }
        Cut { limb: index, along, p: blend(l.a, l.b, along), axis: unit(l.b - l.a), radius }
    }

    /// `local_hit` is the point on the original world-space tree before rigid
    /// motion. A known triangle narrows the choice at a crowded fork. Pass -1
    /// for `first_vertex` to consider every limb.
    pub fn locate(m: &Mesh, local_hit: V3, first_vertex: i32) -> Cut {
        let mut hit = Cut::default();
        if !finite(local_hit) { return hit; }
        let mut best = 1.0e9f32;
        for (i, l) in m.limbs.iter().enumerate() {
            if l.role == TreeRole::Foliage { continue; }
            if first_vertex >= 0 && ((first_vertex as u32) < l.first || first_vertex as u32 >= l.first + l.count) { continue; }
            let trial = cut_at(m, i as i32, projection(l, local_hit));
            if !trial.valid() { continue; }
            let radial = distance(trial.p, local_hit);
            if radial > trial.radius + 0.028 { continue; }
            let error = min(radial, (trial.radius - radial).abs() + 0.001);
            if error < best { best = error; hit = trial; }
        }
        hit
    }

    pub mod detail {
        use super::*;
        /// Cut only the hit timber. The same edge point feeds both new triangles
        /// and the exposed end grain. Uncrossed triangle records are never rebuilt.
        pub struct Plane { pub cut: Cut, pub ring: Vec<V3> }
        impl Plane {
            pub fn new(cut: Cut) -> Plane { Plane { cut, ring: vec![] } }
            fn distance(&self, p: V3) -> f32 {
                let d = dot(p - self.cut.p, self.cut.axis);
                // A branch taken off at its base is not cut anywhere. Its ring only
                // has to be found again after the piece was turned and moved.
                if d.abs() < if self.cut.along == 0. { 3.0e-5 } else { 1.5e-6 } { 0. } else { d }
            }
            fn boundary(&mut self, p: V3) {
                if self.ring.iter().any(|&q| length_squared(p - q) < 1.0e-12) { return; }
                self.ring.push(p);
            }
            fn intercept(&mut self, a: &Vertex, b: &Vertex, da: f32, db: f32) -> Vertex {
                // Canonical order makes both windings of a shared edge agree.
                if da > 0. { return self.intercept(b, a, db, da); }
                let t = da / (da - db);
                let mut p = blend(point(a), point(b), t);
                p -= self.cut.axis * dot(p - self.cut.p, self.cut.axis);
                self.boundary(p);
                crate::grain::between(a, b, t, p)
            }
            /// Every original side triangle stays a triangle or a trapezoid
            /// between parallel cuts. Ignore the temporary raster diagonal of a
            /// trapezoid on the next cut, or each new cross section grows forever.
            #[allow(clippy::too_many_arguments)]
            fn polygon(&mut self, v: &[Vertex], count: usize, face: u32, left: &mut Mesh, lo: &mut TreeLimb, right: &mut Mesh, hi: &mut TreeLimb) -> bool {
                let p = [v[0], v[1], v[2], if count == 4 { v[5] } else { v[0] }];
                let mut d = [0f32; 4];
                for k in 0..count {
                    d[k] = self.distance(point(&p[k]));
                    if d[k] == 0. { self.boundary(point(&p[k])); }
                }
                let (mut low, mut high) = ([v[0]; 8], [v[0]; 8]);
                let (mut a, mut b) = (0, 0);
                for k in 0..count {
                    let j = (k + 1) % count;
                    if d[k] <= 0. { low[a] = p[k]; a += 1; }
                    if d[k] >= 0. { high[b] = p[k]; b += 1; }
                    if d[k] * d[j] < 0. {
                        let edge = self.intercept(&p[k], &p[j], d[k], d[j]);
                        low[a] = edge; a += 1;
                        high[b] = edge; b += 1;
                    }
                }
                let fan = |m: &mut Mesh, limb: &mut TreeLimb, pts: &[Vertex]| {
                    let n = pts.len();
                    if !(3..=4).contains(&n) { return false; }
                    if n == 4 { limb.quads |= 1 << face; }
                    for j in 1..n - 1 { m.v.extend_from_slice(&[pts[0], pts[j], pts[j + 1]]); }
                    true
                };
                (self.cut.along == 0. || fan(left, lo, &low[..a])) && fan(right, hi, &high[..b])
            }
            pub fn timber(&mut self, m: &Mesh, l: &TreeLimb, left: &mut Mesh, lo: &mut TreeLimb, right: &mut Mesh, hi: &mut TreeLimb) -> bool {
                // An untouched rod interleaves each pair of sides with an end
                // triangle. After the first cut the end triangles come last.
                let capped = l.faces == 0 && l.r1 > 0.;
                lo.faces = if l.faces != 0 { l.faces } else { l.sides * if capped { 2 } else { 1 } };
                hi.faces = lo.faces;
                lo.quads = 0; hi.quads = 0;
                let mut cursor = l.first as usize;
                for f in 0..lo.faces {
                    let quad = (l.quads >> f) & 1 != 0;
                    if !self.polygon(&m.v[cursor..], if quad { 4 } else { 3 }, f, left, lo, right, hi) { return false; }
                    cursor += if quad { 6 } else { 3 };
                    if capped && f & 1 != 0 { cursor += 3; }
                }
                // Both old ends are outside an interior cut. Carry them intact.
                let mut k = if capped { l.first as usize + 6 } else { cursor };
                while k < (l.first + l.count) as usize {
                    let v = &m.v[k..k + 3];
                    let out = if self.distance(point(&v[0])) < 0. { &mut *left } else { &mut *right };
                    out.v.extend_from_slice(v);
                    k += if capped { 9 } else { 3 };
                }
                let (i, j) = (left.v.len(), right.v.len());
                if !self.grain(left, right) { return false; }
                if let Some(stock) = Stock::of(m, l) { left.v[i..].iter_mut().chain(&mut right.v[j..]).for_each(|v| stock.mark(v)); }
                true
            }
            fn grain(&mut self, left: &mut Mesh, right: &mut Mesh) -> bool {
                if self.ring.len() < 3 { return false; }
                let cut = self.cut;
                let n = cut.axis;
                let x = unit(cross(if n.y.abs() < 0.91 { Y } else { X }, n));
                let y = cross(n, x);
                let mut ring: Vec<(f32, V3)> = self.ring.iter().map(|&p| {
                    let v = p - cut.p;
                    (dot(v, y).atan2(dot(v, x)), p)
                }).collect();
                ring.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.array().partial_cmp(&b.1.array()).expect("finite section")));
                let slice = |m: &mut Mesh, a: V3, b: V3, normal: V3| {
                    let (u, v) = (blend(cut.p, a, 0.815), blend(cut.p, b, 0.815));
                    let (h, k) = (blend(cut.p, a, 0.412), blend(cut.p, b, 0.412));
                    m.tri_n(a, b, v, 0x9d6746, TIMBER, normal);
                    m.tri_n(a, v, u, 0x9d6746, TIMBER, normal);
                    m.tri_n(u, v, k, 0xe5b771, HANDLE, normal);
                    m.tri_n(u, k, h, 0xe5b771, HANDLE, normal);
                    m.tri_n(h, k, cut.p, 0xc48d56, HANDLE, normal);
                };
                for i in 0..ring.len() {
                    let (a, b) = (ring[i].1, ring[(i + 1) % ring.len()].1);
                    if cut.along > 0. { slice(left, a, b, n); }
                    slice(right, b, a, -n);
                }
                true
            }
        }
    }

    /// Only the crossed limb creates new vertices. Children follow their attachment
    /// along that limb, even when their tips or leaves reach back across the plane.
    /// Build both results first so an invalid cut never consumes either mesh.
    /// `sever(source, limb, cut, low, left, high, right)` divides the hit limb.
    pub fn split_with(source: &mut Mesh, request: Cut, distal: &mut Mesh,
        sever: impl FnOnce(&Mesh, &TreeLimb, Cut, &mut Mesh, &mut TreeLimb, &mut Mesh, &mut TreeLimb) -> bool,
        split: Option<&WoodSplit>) -> bool {
        if !distal.v.is_empty() || !distal.limbs.is_empty() || !distal.grids.is_empty() || !valid(source) { return false; }
        let cut = cut_at(source, request.limb, request.along);
        if !request.valid() || !cut.valid() || !finite(request.p) || length_squared(request.p - cut.p) > 1.0e-8 { return false; }
        let picked = cut.limb;
        let t = cut.along;
        let mut grain = None;
        if let Some(split) = split {
            let uid = source.limbs[picked as usize].uid;
            grain = source.grids.iter().rfind(|g| g.uid == uid);
            if grain.is_none_or(|g| split.height.len() as i32 != g.layer()) || t == 0. { return false; }
        }
        let n = source.limbs.len();
        let mut moves = vec![false; n];
        let mut remap = vec![-1i32; n];
        let piece = || Mesh { tree_id: source.tree_id, decay: source.decay, ..Default::default() };
        let (mut low, mut high) = (piece(), piece());
        let mut count = 0usize;
        for i in 0..n {
            let l = &source.limbs[i];
            moves[i] = if l.parent == picked { t == 0. || l.attach > t } else { l.parent >= 0 && moves[l.parent as usize] };
            // A shoot rooted in a protruding fibre follows that fibre even
            // when the reference section would put it on the other piece.
            if let (Some(grain), Some(split), true) = (grain, split, l.parent == picked) {
                let id = grain.at(l.a);
                if grain.solid(id) { moves[i] = grain.iy(id) >= split.height[(id % grain.layer()) as usize]; }
            }
            if moves[i] { count += l.count as usize; }
        }
        low.v.reserve(source.v.len() - count + 256);
        high.v.reserve(count + source.limbs[picked as usize].count as usize + 256);
        let mut sever = Some(sever);
        let mut cut_root = -1;
        for i in 0..n {
            let l = &source.limbs[i];
            if i as i32 == picked {
                let (mut left, mut right) = (*l, *l);
                left.first = low.v.len() as u32;
                right.first = high.v.len() as u32;
                let run = sever.take().expect("a cut crosses one limb");
                if !run(source, l, cut, &mut low, &mut left, &mut high, &mut right) { return false; }
                left.count = low.v.len() as u32 - left.first;
                right.count = high.v.len() as u32 - right.first;
                right.parent = -1;
                right.attach = 0.;
                if t > 0. {
                    left.b = cut.p; right.a = cut.p;
                    left.r1 = cut.radius; right.r0 = cut.radius;
                    left.u1 = blend(l.u0, l.u1, t); right.u0 = left.u1;
                    let fraction = volume(&left) / volume(l);
                    left.grams = clamp((l.grams as f32 * fraction).round() as i64 as u32, 1, l.grams - 1);
                    right.grams = l.grams - left.grams;
                    remap[i] = low.limbs.len() as i32;
                    low.limbs.push(left);
                }
                cut_root = high.limbs.len() as i32;
                high.limbs.push(right);
                continue;
            }
            let out = if moves[i] { &mut high } else { &mut low };
            let mut next = *l;
            if l.parent == picked {
                next.parent = if moves[i] { cut_root } else { remap[picked as usize] };
                next.attach = saturate(if moves[i] { (l.attach - t) / (1. - t) } else { l.attach / t });
            } else if l.parent >= 0 { next.parent = remap[l.parent as usize]; }
            next.first = out.v.len() as u32;
            out.v.extend_from_slice(&source.v[l.first as usize..(l.first + l.count) as usize]);
            remap[i] = out.limbs.len() as i32;
            out.limbs.push(next);
        }
        for g in &source.grids {
            let Ok(i) = source.limbs.binary_search_by_key(&g.uid, |l| l.uid) else { return false };
            if i as i32 != picked || t == 0. {
                if i as i32 == picked || moves[i] { &mut high } else { &mut low }.grids.push(g.clone());
                continue;
            }
            // Keep material coordinates stable in both children. A grid
            // address therefore still identifies the very same atom.
            let row = clamp((g.local(cut.p).y / g.pitch).round() as i32, 0, g.ny);
            let k = row * g.layer();
            if k < 0 || k as usize > g.state.size() || g.bonds.size() != g.state.size() { return false; }
            let (mut bottom, mut top) = (g.clone(), g.clone());
            if let Some(split) = split {
                if split.row != row { return false; }
                split.retain(&mut bottom, false);
                split.retain(&mut top, true);
            } else {
                bottom.mask(0, row);
                top.mask(row, g.ny);
            }
            low.grids.push(bottom);
            high.grids.push(top);
        }
        if !valid(&low) || !valid(&high) { return false; }
        // Both sides remember the cut. The side that kept the branch's
        // parent carries the wound; its own base becomes an open end.
        low.scars = source.scars.clone();
        high.scars = source.scars.clone();
        crate::scars::keep(&mut low);
        crate::scars::keep(&mut high);
        let hit = source.limbs[picked as usize];
        if t > 0. {
            low.scars.extend(crate::scars::mark(source, &hit, cut.p, cut.axis, cut.radius, true));
        } else if let Some(stem) = source.limbs.get(hit.parent as isize as usize) {
            let end = matches!(hit.role, TreeRole::Trunk | TreeRole::Extension);
            low.scars.extend(crate::scars::mark(source, stem, cut.p, cut.axis, cut.radius, end));
        }
        high.scars.extend(crate::scars::mark(source, &hit, cut.p, -cut.axis, cut.radius, true));
        *source = low;
        *distal = high;
        true
    }
    pub fn split(source: &mut Mesh, request: Cut, distal: &mut Mesh) -> bool {
        split_with(source, request, distal, |m, l, c, low, left, high, right| {
            if l.net_volume > 0. {
                // Chopped timber has a surface of its own. Only its own base,
                // where nothing is severed, can be freed without its fibres.
                if c.along > 0. { return false; }
                high.v.extend_from_slice(&m.v[l.first as usize..(l.first + l.count) as usize]);
                return true;
            }
            detail::Plane::new(c).timber(m, l, low, left, high, right)
        }, None)
    }
    /// `split` at the limb found nearest to a surface point.
    pub fn split_at(source: &mut Mesh, local_hit: V3, distal: &mut Mesh) -> bool {
        let cut = locate(source, local_hit, -1);
        split(source, cut, distal)
    }

    pub fn milligrams(m: &Mesh) -> i64 { m.limbs.iter().map(|l| l.milligrams()).sum() }

    #[derive(Clone, Copy, Debug)]
    pub struct Frame { pub size: Measure, pub grams: i32, pub center: V3, pub x: V3, pub y: V3, pub z: V3 }
    impl Default for Frame {
        fn default() -> Frame { Frame { size: Measure::default(), grams: 0, center: V3::ZERO, x: X, y: Y, z: Z } }
    }
    impl Frame {
        #[inline] pub fn rotate(&self, v: V3) -> V3 { v3(dot(v, self.x), dot(v, self.y), dot(v, self.z)) }
        #[inline] pub fn unrotate(&self, v: V3) -> V3 { self.x * v.x + self.y * v.y + self.z * v.z }
        #[inline] pub fn local(&self, p: V3) -> V3 { self.rotate(p - self.center) }
        #[inline] pub fn world(&self, p: V3) -> V3 { self.center + self.unrotate(p) }
    }
    pub fn frame(m: &Mesh) -> Frame {
        let mut result = Frame::default();
        if !valid(m) { return result; }
        let s = &mut result.size;
        let root = &m.limbs[0];
        s.a = root.a;
        s.origin = m.tree_id;
        s.trunk = root.role == TreeRole::Trunk;
        // Follow the growing axis. Side shoots contribute their actual mass,
        // never extra length to a timber or to the back of a bow.
        let mut end = 0i32;
        for (i, l) in m.limbs.iter().enumerate() {
            s.volume += volume(l);
            if l.parent == end && (l.role == TreeRole::Trunk || l.role == TreeRole::Extension) { end = i as i32; }
            if l.parent >= 0 && l.role == TreeRole::Branch { s.branches += 1; }
        }
        s.b = m.limbs[end as usize].b;
        let mg = milligrams(m);
        result.grams = (mg / 1000) as i32;
        s.mass = mg as f32 * 1.0e-6;
        s.length = distance(s.a, s.b);
        if s.length < 1.0e-6 { return Frame::default(); }
        result.y = (s.b - s.a) / s.length;
        let middle = (s.a + s.b) * 0.5;
        result.center = middle;
        let mut bend = V3::ZERO;
        let mut k = end;
        while k >= 0 {
            let l = &m.limbs[k as usize];
            let (a, b) = (dot(l.a - middle, result.y), dot(l.b - middle, result.y));
            if a <= 0. && b >= 0. {
                let u = -a / max(0.000001, b - a);
                s.diameter = 2. * blend(l.r0, l.r1, u);
                bend = blend(l.a, l.b, u) - middle;
                bend -= result.y * dot(bend, result.y);
                break;
            }
            k = l.parent;
        }
        result.x = unit(cross(result.y, if result.y.z.abs() < 0.9 { Z } else { X }));
        if length_squared(bend) > 1.0e-10 {
            let sign = if dot(result.x, bend) < 0. { -1f32 } else { 1. };
            result.x = unit(bend) * sign;
            s.curve = sign * length(bend);
        }
        result.z = unit(cross(result.x, result.y));
        result.x = unit(cross(result.y, result.z));
        result
    }
    pub fn measure(m: &Mesh) -> Measure { frame(m).size }

    /// Put the same complete object into the inventory's right-handed local frame.
    /// Positions only undergo translation and rotation. Range ownership, source
    /// intervals, knots, bark colours, foliage, and all cut surfaces travel with it.
    pub fn to_artifact(m: &Mesh, id: u64) -> Option<ArtifactRef> {
        if id == 0 { return None; }
        let basis = frame(m);
        let s = basis.size;
        if s.length <= 0. || s.diameter <= 0. || basis.grams <= 0 { return None; }
        let mut a = Artifact { id, seed: hash32(fold(m.tree_id) ^ m.limbs[0].uid),
            item: if s.trunk { Item::Log } else { Item::Stick }, ..Default::default() };
        a.set_mass(milligrams(m));
        a.length = s.length;
        a.diameter = s.diameter;
        a.curve = s.curve;
        let slender = s.length / max(0.001, s.diameter);
        let grain = 0.802 + 0.194 * (a.seed & 255) as f32 / 255.;
        a.flex = saturate((slender - 5.) / 25.) * grain / (1. + 0.068 * s.branches as f32);
        a.shape = m.clone();
        for v in &mut a.shape.v {
            let n = v3((v.normal & 255) as f32, ((v.normal >> 8) & 255) as f32, ((v.normal >> 16) & 255) as f32) - 127.5;
            v.set_pos(basis.local(point(v)));
            v.face(unit(basis.rotate(n)));
        }
        for l in &mut a.shape.limbs { l.a = basis.local(l.a); l.b = basis.local(l.b); }
        for g in &mut a.shape.grids {
            g.origin = basis.local(g.origin);
            g.x = basis.rotate(g.x); g.y = basis.rotate(g.y); g.z = basis.rotate(g.z);
        }
        Some(Arc::new(a))
    }
}
