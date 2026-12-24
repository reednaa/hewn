pub use crate::material_cells::*;

pub mod shaping {
    use super::cells::{self, Structure};
    pub use crate::fracture_patch::shaping::*;
    use crate::material_cells::*;
    use crate::cover;
    use crate::slicing::{self, Flat, Gap, Outline, Parted, Plane};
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
        // Exact for a closed body. For an open or branched source use these
        // tetrahedra as weights, then apportion its measured mass once.
        let mid = bounds(m).mid();
        let (mut total, mut net, mut lean, mut skin) = (0f64, 0f64, V3::ZERO, 0f32);
        for t in m.v.chunks_exact(3) {
            let (a, b, c) = (t[0].pos() - mid, t[1].pos() - mid, t[2].pos() - mid);
            let part = dot(a, cross(b, c)) as f64 / 6.;
            total += part.abs();
            net += part;
            let n = cross(b - a, c - a);
            lean += n;
            skin += length(n);
        }
        // The faces of a closed body look every way in equal measure. Then what
        // they subtract is a hollow or a notch, unless rounding made it.
        if net > 0. && net < 0.999 * total && length(lean) < 1e-4 * skin { net } else { total }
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
    impl Split {
        #[inline] pub fn ok(&self) -> bool { self.surface_left > 0 && self.surface_right > 0 }
        /// A broken bond shows the same face on both halves.
        fn join(&mut self, [a, b, c]: [Point; 3], n: V3, tint: C, attr: u32) {
            let normal = cross(b.p - a.p, c.p - a.p);
            let twice = length(normal);
            let normal = if twice < 1.0e-12 { n } else { normal / twice };
            self.bond_area += twice as f64 * (a.cost + b.cost + c.cost) as f64 / 6.;
            self.left.tri_n(a.p, b.p, c.p, tint, attr, normal);
            self.right.tri_n(a.p, c.p, b.p, tint, attr, -normal);
        }
    }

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
        /// How far along an edge of the skin the crack crosses it, from the end
        /// behind the plane.
        fn share(&self, a: V3, b: V3, da: f32, db: f32, n: V3) -> f32 {
            let t = -da / (db - da);
            if self.method == Method::Guided || t == 0. || t == 1. { return t; }
            // Keep the intersection on this physical edge, even at grazing
            // incidence. Both incident triangles use the same traversal.
            let travel = 0.45 * min(t, 1. - t);
            let shift = self.sample(blend(a, b, t), n).height / max(db - da, distance(a, b) * 0.45);
            t + clamp(shift, -travel, travel)
        }
        fn lift(&self, p: V3, boundary: bool, n: V3, offset: f32) -> Point {
            let q = p + n * (offset - dot(p, n));
            let hit = self.sample(q, n);
            Point { p: if boundary { p } else { q + n * hit.height }, cost: hit.resistance }
        }
        /// Any other section: hollow, forked or bent. Its outline stays whole.
        fn cover(&self, cut: &mut Split, outline: &Outline, mut at: Vec<cover::P2>, piece: &[Vec<u32>], flat: &Flat, tint: C, attr: u32) {
            let (n, offset) = (cut.axis, cut.offset);
            let (mut low, mut high) = (v2(f32::INFINITY, f32::INFINITY), v2(f32::NEG_INFINITY, f32::NEG_INFINITY));
            for &i in &piece[0] { let p = at[i as usize]; let p = v2(p[0] as f32, p[1] as f32); low = vmin(low, p); high = vmax(high, p); }
            let size = high - low;
            // As fine as the grain, but never finer than such a section needs.
            let most = match self.method { Method::Scrape => 0., Method::Guided => 14., Method::Strike => 22. };
            let step = max(reduce_min(self.stock.scale), (size.x * size.y).sqrt() / most);
            let mut faces = Vec::new();
            cover::cover(&mut at, piece, step as f64, &mut faces);
            let rim = outline.points.len();
            let points: Vec<Point> = at.iter().enumerate().map(|(i, &q)| self.lift(if i < rim { outline.points[i] } else { flat.place(q) }, i < rim, n, offset)).collect();
            for f in faces { cut.join(f.map(|i| points[i as usize]), n, tint, attr); }
        }
        #[allow(clippy::too_many_arguments)]
        fn cap(&self, cut: &mut Split, chain: &[V3], turned: bool, center: V3, n: V3, offset: f32, tint: C, attr: u32) {
            let project = |p: V3| p + n * (offset - dot(p, n));
            let scale = self.stock.scale;
            let center = project(center);
            let mut radius = 0f32;
            for &p in chain { radius = max(radius, length((p - center) / scale)); }
            let lift = |p: V3, boundary: bool| self.lift(p, boundary, n, offset);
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
                    for f in &patch.faces { cut.join(f.map(|i| points[i as usize]), n, tint, attr); }
                    return;
                }
            }
            // Guided cuts have a fixed edge. Sample inward from each actual
            // rim vertex. A scrape only spans the narrow strip under the edge.
            let rings = if self.method == Method::Scrape { 1 } else { clamp((radius * 0.5).ceil() as i32, 2, 8) as usize };
            let mut emit = |a, b, c| cut.join(if turned { [a, c, b] } else { [a, b, c] }, n, tint, attr);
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

    /// A skin in the game may lack the faces that another part hides.
    pub fn missing(v: &Vertex) -> Gap { if matches!(v.attrs & 255, LEAF | FALLEN | PETAL) { Gap::Sheet } else { Gap::Straight } }
    /// Part a mesh along a plane and cover both halves with what was inside.
    /// Untouched faces keep their vertex records. A plain section is covered
    /// from its middle. One that is hollow, forked or bent is filled only where
    /// there was matter. A skin that misses a face is closed straight across.
    pub fn cleave(original: &Mesh, axis: V3, offset: f32, section: Option<&Section>) -> Split {
        let plane = Plane { n: axis, d: offset };
        let Parted { back, front, mut outline } = slicing::part(original, plane, true, f32::INFINITY, |p, q, a, b| match section {
            Some(s) => s.share(p, q, a, b, axis),
            None => a / (a - b),
        });
        let mut cut = Split { axis: unit(axis), offset, surface_left: back.v.len(), surface_right: front.v.len(), left: back, right: front, ..Default::default() };
        let faces = outline.faces.clone();
        let source = |e: u32| &original.v[faces[e as usize] as usize * 3..][..3];
        // A seam runs from the first side of its face that the cut crosses.
        let forward: Vec<bool> = (0..outline.edges.len() as u32).map(|e| plane.above(source(e)[0].pos()) > 0.).collect();
        cut.seams = outline.edges.iter().enumerate().filter_map(|(i, e)| {
            let ([p, q], v) = (e.map(|k| outline.points[k as usize]), &source(i as u32)[0]);
            let (p, q) = if forward[i] { (p, q) } else { (q, p) };
            (distance_squared(p, q) > 1e-16).then_some(Scar { p, q, color: v.albedo, material: v.attrs })
        }).collect();
        cut.old_area = area(original);
        cut.left_area = area(&cut.left);
        cut.right_area = area(&cut.right);
        let flat = Flat::new(plane);
        let _ = outline.close(&flat, |face| missing(&original.v[face as usize * 3]));
        let Ok((at, pieces)) = outline.rings(&flat) else { return cut };
        for piece in pieces {
            let ring = &piece[0];
            let real = |e: u32| (e as usize) < forward.len();
            // Start where the first seam of the ring leads both ways.
            let n = ring.len();
            let Some(k) = (0..n).min_by_key(|&k| ring[k]).filter(|&k| real(ring[k])) else { continue };
            let grown = |e: u32| if real(e) && source(e)[0].grained() { let t = source(e); length(cross(t[1].pos() - t[0].pos(), t[2].pos() - t[0].pos())) } else { 0. };
            let turned = !forward[ring[k] as usize];
            let (mut low, mut high, mut widest) = (k, k, ring[k]);
            while (high + n - low) % n + 1 < n {
                let (before, after) = ((low + n - 1) % n, (high + 1) % n);
                let e = if ring[after] < ring[before] || (after == before && !turned) { high = after; ring[after] } else { low = before; ring[before] };
                if grown(e) > grown(widest) { widest = e; }
            }
            let mut chain: Vec<V3> = (0..=n).map(|j| outline.points[outline.edges[ring[(low + j) % n] as usize][0] as usize]).collect();
            if turned { chain.reverse(); }
            let first = &source(ring[k])[0];
            let stock = if grown(widest) > 0. { crate::grain::Stock::fit(source(widest)) } else { None };
            let timber = stock.is_some() && first.attrs & 255 != STONE;
            let inner = if timber { 0xdfae72 } else if first.attrs & 255 == STONE { crate::boulders::Rock::broken(first.albedo) } else { mix_color(first.albedo, 0xf6c27a, 0.42) };
            let material = if timber { HANDLE } else { first.attrs };
            let mut center = V3::ZERO;
            for &p in &chain { center += p; }
            center /= chain.len() as f32;
            // Whether every part of the rim is in plain sight of the middle.
            let way = if turned { -cut.axis } else { cut.axis };
            let plain = piece.len() == 1 && chain.windows(2).all(|w| dot(cross(w[0] - center, w[1] - center), way) > -1e-12);
            let (left, right) = (cut.left.v.len(), cut.right.v.len());
            match section {
                Some(section) if plain => { let axis = cut.axis; section.cap(&mut cut, &chain, turned, center, axis, offset, inner, material) }
                Some(section) => section.cover(&mut cut, &outline, at.clone(), &cover::points(&outline.edges, &piece), &flat, inner, material),
                None => {
                    let mut faces = Vec::new();
                    if plain { for w in chain.windows(2) { faces.push(if turned { [center, w[1], w[0]] } else { [center, w[0], w[1]] }); } }
                    else {
                        let mut found = Vec::new();
                        cover::clip(&at, &cover::points(&outline.edges, &piece), &mut found);
                        faces.extend(found.iter().map(|t| t.map(|i| outline.points[i as usize])));
                    }
                    for [a, b, c] in faces {
                        cut.left.tri_n(a, b, c, inner, material, cut.axis);
                        cut.right.tri_n(a, c, b, inner, material, -cut.axis);
                    }
                }
            }
            if let Some(stock) = stock { cut.left.v[left..].iter_mut().chain(&mut cut.right.v[right..]).for_each(|v| stock.mark(v)); }
        }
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
