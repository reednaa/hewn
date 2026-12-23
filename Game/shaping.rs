pub use crate::material_cells::*;

pub mod shaping {
    use super::cells::{self, Structure};
    pub use crate::fracture_patch::shaping::*;
    use crate::material_cells::*;
    use std::collections::VecDeque;
    use std::sync::Arc;

    #[inline(always)] pub fn xyz(v: &Vertex) -> V3 { v.pos() }
    /// A direct-mapped cache uses the high bits to find a likely repeat.
    /// Always compare the actual coordinates before dropping a vertex.
    #[inline] pub fn point_hash(p: V3) -> u32 {
        p.x.to_bits().wrapping_mul(0x9e3779b9).wrapping_add(p.y.to_bits().wrapping_mul(0x52dce729)).wrapping_add(p.z.to_bits().wrapping_mul(0x85ebca6b))
    }
    #[inline] pub fn normal(v: &Vertex) -> V3 {
        unit(v3((v.normal & 255) as f32, ((v.normal >> 8) & 255) as f32, ((v.normal >> 16) & 255) as f32) - 127.5)
    }
    pub use engine::frames::*;
    /// A planar cut repeats a single packed normal across many vertices.
    /// Keep its rotated encoding until the material normal changes.
    #[inline] pub fn rigid_vertices(src: &[Vertex], frame: Frame) -> impl ExactSizeIterator<Item = Vertex> + '_ {
        let mut prior = None;
        let mut encoded = 0;
        src.iter().map(move |v| {
            if prior != Some(v.normal) {
                prior = Some(v.normal);
                encoded = (v.normal & 0xff000000) | Vertex::encode(frame.direction(normal(v)));
            }
            let p = frame.point(v.pos());
            Vertex { x: p.x, y: p.y, z: p.z, albedo: v.albedo, normal: encoded, attrs: v.attrs }
        })
    }
    /// Append a moved range of vertices.
    pub fn rigid_slice(g: &mut Mesh, src: &[Vertex], frame: &Frame) {
        g.v.extend(rigid_vertices(src, *frame));
    }
    #[inline] pub fn rigid(g: &mut Mesh, src: &Mesh, frame: &Frame) { rigid_slice(g, &src.v, frame); }
    pub fn deform(g: &mut Mesh, src: &Mesh, mut mapping: impl FnMut(V3) -> V3) {
        g.v.reserve(src.v.len());
        for v in src.v.chunks_exact(3) {
            let (p, q, s) = (v[0].pos(), v[1].pos(), v[2].pos());
            let (a, b, c) = (mapping(p), mapping(q), mapping(s));
            let first = g.v.len();
            let mut n = face(a, b, c);
            if dot(normal(&v[0]), face(p, q, s)) < 0. { n = -n; }
            g.v.extend_from_slice(&[Vertex::new(a, n, v[0].albedo, v[0].attrs), Vertex::new(b, n, v[1].albedo, v[1].attrs),
                Vertex::new(c, n, v[2].albedo, v[2].attrs)]);
            for (new, old) in g.v[first..].iter_mut().zip(v) { new.normal |= old.normal & 0xff000000; }
        }
    }

    #[derive(Clone, Copy, Debug)]
    pub struct Extents { pub lo: V3, pub hi: V3 }
    impl Default for Extents { #[inline] fn default() -> Self { Extents { lo: V3::splat(f32::INFINITY), hi: V3::splat(f32::NEG_INFINITY) } } }
    impl Extents {
        #[inline(always)] pub fn add(&mut self, p: V3) { self.lo = vmin(self.lo, p); self.hi = vmax(self.hi, p); }
        #[inline(always)] pub fn size(&self) -> V3 { self.hi - self.lo }
        #[inline(always)] pub fn mid(&self) -> V3 { 0.5f32 * (self.lo + self.hi) }
    }
    pub fn bounds(m: &Mesh) -> Extents {
        let mut b = Extents::default();
        for v in &m.v { b.add(v.pos()); }
        b
    }
    pub fn area(m: &Mesh) -> f64 {
        let mut total = 0f64;
        for t in m.v.chunks_exact(3) {
            let p = t[0].pos();
            total += 0.5 * length(cross(t[1].pos() - p, t[2].pos() - p)) as f64;
        }
        total
    }
    pub fn volume_estimate(m: &Mesh) -> f64 {
        // Exact for a closed convex body. For an open or branched source use
        // these tetrahedra as weights, then apportion its measured mass once.
        let mid = bounds(m).mid();
        let mut total = 0f64;
        for t in m.v.chunks_exact(3) {
            let (a, b, c) = (t[0].pos() - mid, t[1].pos() - mid, t[2].pos() - mid);
            total += dot(a, cross(b, c)).abs() as f64 / 6.;
        }
        total
    }
    #[derive(Clone, Copy, Debug)]
    pub struct Scar { pub p: V3, pub q: V3, pub color: C, pub material: u32 }
    #[derive(Clone, Debug, Default)]
    pub struct Split {
        pub axis: V3, pub offset: f32,
        pub left: Mesh, pub right: Mesh,
        pub seams: Vec<Scar>,
        pub surface_left: usize, pub surface_right: usize,
        pub old_area: f64, pub left_area: f64, pub right_area: f64, pub bond_area: f64,
    }
    impl Split { #[inline] pub fn ok(&self) -> bool { self.surface_left > 0 && self.surface_right > 0 } }

    /// A blow can wander out to the skin. A guide holds the rim closer to
    /// the intended line, and a scraping edge constrains the whole path.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    pub enum Method { Strike, Guided, Scrape }
    #[derive(Clone, Copy, Debug)]
    pub struct Section { pub stock: Structure, pub method: Method, pub room: f32 }
    #[derive(Clone, Copy, Default)]
    struct Point { p: V3, cost: f32 }
    impl Section {
        pub fn new(a: &Artifact, m: &Mesh, n: V3, offset: f32, how: Method) -> Section {
            let (mut low, mut high) = (f32::INFINITY, f32::NEG_INFINITY);
            for v in &m.v {
                let d = dot(v.pos(), n) - offset;
                low = min(low, d);
                high = max(high, d);
            }
            Section { stock: Structure::new(a), method: how, room: 0.45 * max(0., min(-low, high)) }
        }
        pub fn sample(&self, p: V3, axis: V3) -> cells::Crossing {
            let mut hit = self.stock.crossing(p, axis);
            hit.height = clamp(hit.height, -self.room, self.room);
            match self.method {
                Method::Scrape => hit.height *= 0.08,
                Method::Guided => hit.height *= 0.62,
                Method::Strike => {}
            }
            hit
        }
        pub fn intersect(&self, a: V3, b: V3, da: f32, db: f32, n: V3) -> V3 {
            if da > 0. { return self.intersect(b, a, db, da, n); }
            let t = -da / (db - da);
            let p = blend(a, b, t);
            if self.method == Method::Guided || t == 0. || t == 1. { return p; }
            // Keep the intersection on this physical edge, even at grazing
            // incidence. Both incident triangles use the same traversal.
            let travel = 0.45 * min(t, 1. - t);
            let shift = self.sample(p, n).height / max(db - da, distance(a, b) * 0.45);
            blend(a, b, t + clamp(shift, -travel, travel))
        }
        #[allow(clippy::too_many_arguments)]
        fn cap(&self, cut: &mut Split, chain: &[V3], center: V3, n: V3, offset: f32, tint: C, attr: u32) {
            let project = |p: V3| p + n * (offset - dot(p, n));
            let scale = self.stock.scale;
            let center = project(center);
            let mut radius = 0f32;
            for &p in chain { radius = max(radius, length((p - center) / scale)); }
            let lift = |p: V3, boundary: bool| {
                let q = project(p);
                let hit = self.sample(q, n);
                Point { p: if boundary { p } else { q + n * hit.height }, cost: hit.resistance }
            };
            let mut emit = |a: Point, mut b: Point, mut c: Point| {
                let mut normal = cross(b.p - a.p, c.p - a.p);
                let twice = length(normal);
                if twice < 1.0e-12 { return; }
                if dot(normal, n) < 0. { std::mem::swap(&mut b, &mut c); normal = -normal; }
                normal /= twice;
                cut.bond_area += twice as f64 * (a.cost + b.cost + c.cost) as f64 / 6.;
                cut.left.tri_n(a.p, b.p, c.p, tint, attr, normal);
                cut.right.tri_n(a.p, c.p, b.p, tint, attr, -normal);
            };
            if self.method == Method::Strike {
                // Sample across the section at bundle spacing. Cap the number
                // of samples along either dimension on very large sections.
                let u = unit(cross(if n.y.abs() < 0.9 { Y } else { X }, n));
                let v = cross(n, u);
                let (du, dv) = (1. / length(u / scale), 1. / length(v / scale));
                let mut patch = FracturePatch::default();
                patch.points.push(V2::ZERO);
                let (mut low, mut high) = (V2::ZERO, V2::ZERO);
                for &p in chain {
                    let q = v2(dot(p - center, u) / du, dot(p - center, v) / dv);
                    patch.points.push(q);
                    low = vmin(low, q);
                    high = vmax(high, q);
                }
                if patch.start() {
                    let mut points = vec![lift(center, false)];
                    points.extend(chain[..patch.points.len() - 1].iter().map(|&p| lift(p, true)));
                    let nx = clamp((high.x - low.x).ceil() as i32, 1, 22);
                    let ny = clamp((high.y - low.y).ceil() as i32, 1, 22);
                    let step = (high - low) / v2(nx as f32, ny as f32);
                    for y in 0..ny {
                        for x in 0..nx {
                            let mut q = low + step * v2(x as f32 + 0.5, y as f32 + 0.5);
                            let p = center + u * (du * q.x) + v * (dv * q.y);
                            let local = self.stock.local(p);
                            let seed = self.stock.field.site(self.stock.field.address(local));
                            let delta = (seed - local) * scale;
                            q += vclamp(v2(dot(delta, u) / du, dot(delta, v) / dv), -0.35f32 * step, 0.35f32 * step);
                            if length_squared(q / step) < 0.12 || !patch.insert(q) { continue; }
                            points.push(lift(center + u * (du * q.x) + v * (dv * q.y), false));
                        }
                    }
                    for f in &patch.faces { emit(points[f[0] as usize], points[f[1] as usize], points[f[2] as usize]); }
                    return;
                }
            }
            // Guided cuts have a fixed edge. Sample inward from each actual
            // rim vertex. A scrape only spans the narrow strip under the edge.
            let rings = if self.method == Method::Scrape { 1 } else { clamp((radius * 0.5).ceil() as i32, 2, 8) as usize };
            let mut prev = [Point::default(); 9];
            let mut cur = prev;
            prev[0] = lift(center, false);
            cur[0] = prev[0];
            for (j, &corner) in chain.iter().enumerate() {
                for k in 1..=rings {
                    cur[k] = if k == rings { lift(corner, true) } else { lift(blend(center, project(corner), k as f32 / rings as f32), false) };
                    if j == 0 { continue; }
                    emit(prev[k - 1], prev[k], cur[k]);
                    if k > 1 { emit(prev[k - 1], cur[k], cur[k - 1]); }
                }
                prev = cur;
            }
        }
    }

    /// Clip actual triangles. Untouched faces keep their vertex records. Each
    /// severed face contributes a segment to the new surfaces on both halves.
    pub fn cleave(original: &Mesh, axis: V3, offset: f32, section: Option<&Section>) -> Split {
        let mut cut = Split { axis, offset, ..Default::default() };
        (cut.left.scars, cut.right.scars) = (original.scars.clone(), original.scars.clone());
        (cut.left.decay, cut.right.decay) = (original.decay, original.decay);
        // The triangle behind each seam and its size locate the section in its stem.
        let (mut grown, mut sources) = (Vec::<f32>::new(), Vec::<&[Vertex]>::new());
        for src in original.v.chunks_exact(3) {
            let p = [src[0].pos(), src[1].pos(), src[2].pos()];
            let d = p.map(|p| dot(p, axis) - offset);
            let above = d.map(|d| d > 0.);
            if above[0] == above[1] && above[1] == above[2] {
                (if above[0] { &mut cut.right } else { &mut cut.left }).v.extend_from_slice(src);
                continue;
            }
            // Both halves receive the very same intersection points.
            let mut hit = [V3::ZERO; 3];
            for j in 0..3 {
                let k = (j + 1) % 3;
                if above[j] != above[k] {
                    hit[j] = match section {
                        Some(s) => s.intersect(p[j], p[k], d[j], d[k], axis),
                        None => blend(p[j], p[k], d[j] / (d[j] - d[k])),
                    };
                }
            }
            let mut seam = [V3::ZERO; 2];
            let tone = normal(&src[0]);
            for which in [false, true] {
                let mut polygon = [V3::ZERO; 5];
                let mut grown = [src[0]; 5];
                let (mut n, mut m) = (0, 0);
                for j in 0..3 {
                    if above[j] == which { polygon[n] = p[j]; grown[n] = src[j]; n += 1; }
                    if above[j] != above[(j + 1) % 3] {
                        polygon[n] = hit[j];
                        let k = (j + 1) % 3;
                        if src[j].grained() { grown[n] = crate::grain::between(&src[j], &src[k], length(hit[j] - p[j]) / distance(p[j], p[k]), hit[j]); }
                        n += 1;
                        seam[m] = hit[j];
                        m += 1;
                    }
                }
                let dst = if which { &mut cut.right } else { &mut cut.left };
                for j in 1..n - 1 {
                    if length_squared(cross(polygon[j] - polygon[0], polygon[j + 1] - polygon[0])) < 1.0e-24 { continue; }
                    if src[0].grained() { dst.v.extend_from_slice(&[grown[0], grown[j], grown[j + 1]]); continue; }
                    dst.tri_n(polygon[0], polygon[j], polygon[j + 1], src[0].albedo, src[0].attrs, tone);
                }
            }
            if distance_squared(seam[0], seam[1]) > 1e-16 {
                cut.seams.push(Scar { p: seam[0], q: seam[1], color: src[0].albedo, material: src[0].attrs });
                grown.push(if src[0].grained() { length(cross(p[1] - p[0], p[2] - p[0])) } else { 0. });
                sources.push(src);
            }
        }
        cut.surface_left = cut.left.v.len();
        cut.surface_right = cut.right.v.len();
        cut.old_area = area(original);
        cut.left_area = area(&cut.left);
        cut.right_area = area(&cut.right);
        // Cap each continuous intersection separately, so independent twigs
        // never acquire a solid sheet between them when both cross the plane.
        let seams = std::mem::take(&mut cut.seams);
        let mut used = vec![false; seams.len()];
        let axis = unit(axis);
        let joined = |a: V3, b: V3| distance_squared(a, b) < 1.0e-12;
        for k in 0..seams.len() {
            if used[k] { continue; }
            used[k] = true;
            let first = seams[k];
            let mut widest = k;
            let mut chain = VecDeque::from([first.p, first.q]);
            // Every seam before k already belongs to a chain.
            while let Some(j) = (k + 1..seams.len()).find(|&j| {
                let s = &seams[j];
                if used[j] { return false; }
                let (front, back) = (chain[0], chain[chain.len() - 1]);
                if joined(back, s.p) { chain.push_back(s.q); }
                else if joined(back, s.q) { chain.push_back(s.p); }
                else if joined(front, s.p) { chain.push_front(s.q); }
                else if joined(front, s.q) { chain.push_front(s.p); }
                else { return false; }
                true
            }) {
                used[j] = true;
                if grown[j] > grown[widest] { widest = j; }
                if joined(chain[chain.len() - 1], chain[0]) { break; }
            }
            if chain.len() < 3 { continue; }
            let chain = &*chain.make_contiguous();
            let mut center = V3::ZERO;
            for &p in chain { center += p; }
            center /= chain.len() as f32;
            let stock = if grown[widest] > 0. { crate::grain::Stock::fit(sources[widest]) } else { None };
            let (left, right) = (cut.left.v.len(), cut.right.v.len());
            let timber = stock.is_some() && first.material & 255 != STONE;
            let inner = if timber { 0xdfae72 } else { mix_color(first.color, if first.material & 255 == STONE { 0xacbace } else { 0xf6c27a }, 0.42) };
            let first = Scar { material: if timber { HANDLE } else { first.material }, ..first };
            if let Some(section) = section {
                section.cap(&mut cut, chain, center, axis, offset, inner, first.material);
            } else { for w in chain.windows(2) {
                let (mut a, mut b) = (w[0], w[1]);
                if dot(cross(a - center, b - center), axis) < 0. { std::mem::swap(&mut a, &mut b); }
                cut.left.tri_n(center, a, b, inner, first.material, axis);
                cut.right.tri_n(center, b, a, inner, first.material, -axis);
            } }
            if let Some(stock) = stock { cut.left.v[left..].iter_mut().chain(&mut cut.right.v[right..]).for_each(|v| stock.mark(v)); }
        }
        cut.seams = seams;
        cut
    }
    pub fn fracture(a: &Artifact, mesh: &Mesh, n: V3, offset: f32, how: Method) -> Split {
        cleave(mesh, n, offset, Some(&Section::new(a, mesh, n, offset, how)))
    }
    pub fn center(m: &mut Mesh, mid: V3) {
        for v in &mut m.v { v.x -= mid.x; v.y -= mid.y; v.z -= mid.z; }
    }
    /// A piece of `original`, still owned by the caller.
    /// A turn that lays the longest axis of a mesh along Y and its thinnest
    /// along Z, from the second moments of its surface.
    pub fn lengthwise(m: &Mesh) -> Frame {
        let (mut mid, mut total) = (V3::ZERO, 0f32);
        // Three corners and the centre carry the exact moment of a triangle.
        let faces: Vec<(V3, f32)> = m.v.chunks_exact(3).flat_map(|t| {
            let (a, b, c) = (t[0].pos(), t[1].pos(), t[2].pos());
            let w = length(cross(b - a, c - a)) / 12.;
            [(a, w), (b, w), (c, w), ((a + b + c) / 3., 9. * w)]
        }).collect();
        for &(p, w) in &faces { mid += p * w; total += w; }
        if total <= 0. { return Frame::default(); }
        mid /= total;
        let mut row = [V3::ZERO; 3];
        for &(p, w) in &faces {
            let d = (p - mid) * (w / total).sqrt();
            row[0] += d * d.x; row[1] += d * d.y; row[2] += d * d.z;
        }
        let apply = |v: V3| v3(dot(row[0], v), dot(row[1], v), dot(row[2], v));
        let trace = row[0].x + row[1].y + row[2].z;
        if trace <= 0. { return Frame::default(); }
        let mut y = unit(v3(0.31, 0.87, 0.38));
        for _ in 0..256 {
            let next = apply(y);
            if length_squared(next) < 1e-24 { break; }
            y = unit(next);
        }
        // The other two axes diagonalize the section across it.
        let u = unit(cross(y, if y.x.abs() < 0.8 { X } else { Z }));
        let v = cross(y, u);
        let angle = 0.5 * (2. * dot(u, apply(v))).atan2(dot(u, apply(u)) - dot(v, apply(v)));
        let z = v * angle.cos() - u * angle.sin();
        // A piece that already lies this way stays as it is.
        let spread = |v: V3| dot(v, apply(v));
        if spread(y) < 1.2 * spread(Y) && spread(z) > 0.8 * spread(Z) { return Frame::default(); }
        let forward = |v: V3| { let a = v3(v.x.abs(), v.y.abs(), v.z.abs()); if (if a.x >= a.y && a.x >= a.z { v.x } else if a.y >= a.z { v.y } else { v.z }) < 0. { -v } else { v } };
        let (y, z) = (forward(y), forward(z));
        let x = unit(cross(y, z));
        // The rows of the turn are the axes found above.
        let z = cross(x, y);
        Frame { origin: V3::ZERO, x: v3(x.x, y.x, z.x), y: v3(x.y, y.y, z.y), z: v3(x.z, y.z, z.z) }
    }
    pub fn fragment(original: &ArtifactRef, mut mesh: Mesh, index: i32, kind: Item, mass: i32) -> Artifact {
        let ext = bounds(&mesh);
        center(&mut mesh, ext.mid());
        Artifact {
            id: specimen_id(original.id, 0xb100u32.wrapping_add(index as u32).wrapping_add(kind as u32 * 16)),
            item: kind, grams: mass,
            seed: hash32(original.seed.wrapping_add(index as u32)),
            parts: vec![original.clone()],
            length: max(0.0001, ext.size().y),
            diameter: if kind == Item::Stick { original.diameter * 0.57 } else { max(ext.size().x, ext.size().z) },
            flex: original.flex, curve: original.curve,
            cell_seed: cells::seed(original), cell_origin: original.cell_origin + ext.mid(),
            shape: mesh,
            ..Default::default()
        }
    }
    pub fn thirds(src: &ArtifactRef, kind: Item, axis: V3, strip: bool) -> Stock {
        if src.shape.v.is_empty() || src.grams < 3 { return Stock::new(); }
        let axis = unit(axis);
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        for v in &src.shape.v {
            let p = dot(axis, v.pos());
            lo = min(lo, p);
            hi = max(hi, p);
        }
        let (mut a, mut b) = (blend(lo, hi, 0.33), blend(lo, hi, 0.67));
        if strip {
            // The cutting guides follow the shaft, avoiding the outer extent
            // of forks. Off-axis growth remains on the side it came from.
            a = max(lo + 0.00001, -src.diameter * SHAFT_CUT_RATIO);
            b = min(hi - 0.00001, src.diameter * SHAFT_CUT_RATIO);
            if a >= b { a = blend(lo, hi, 0.33); b = blend(lo, hi, 0.67); }
        }
        let first = fracture(src, &src.shape, axis, a, Method::Guided);
        if !first.ok() { return Stock::new(); }
        let second = fracture(src, &first.right, axis, b, Method::Guided);
        if !second.ok() { return Stock::new(); }
        let shards = [first.left, second.left, second.right];
        let weights = [0, 1, 2].map(|i| max(1.0e-12, volume_estimate(&shards[i])));
        let mut total = 0f64;
        for w in weights { total += w; }
        let mut result = Stock::new();
        let mut matter = src.matter;
        let mut left = src.grams;
        for (i, shard) in shards.into_iter().enumerate() {
            let part = if i == 2 { left } else { clamp((weights[i] / total * left as f64).round() as i32, 1, left - 2 + i as i32) };
            let mut child = fragment(src, shard, i as i32, kind, part);
            // Preserve the sub-gram remainder exactly through secondary knapping.
            if i == 2 { child.extra_mg = src.extra_mg; }
            child.matter = partition(&mut matter, left as i64 * 1000 + src.extra_mg as i64, child.milligrams());
            result.push(Arc::new(child));
            left -= part;
            total -= weights[i];
        }
        result
    }
}
