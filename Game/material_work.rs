pub use crate::shaping::*;

pub mod work {
    use crate::error::FastMap;
    use crate::materials;
    use crate::shaping::cells;
    pub use crate::shaping::shaping::*;
    use crate::shaping::*;
    use std::sync::Arc;

    pub type Substance = cells::Kind;
    #[derive(Clone, Copy, Debug)]
    pub struct Material { pub kind: Substance, pub density: f32, pub hardness: f32, pub fracture_energy: f32, pub friction: f32, pub modulus: f32 }
    pub fn material(a: &Artifact) -> Material {
        let kind = cells::kind(a);
        let make = |s: &materials::Substance| Material { kind, density: s.density, hardness: s.hardness, fracture_energy: s.fracture_energy, friction: s.friction, modulus: s.modulus };
        match kind {
            Substance::Iron => {
                let hot = smooth(500., 1100., a.matter.temperature);
                let carbon = saturate(100. * a.matter.carbon as f32 / max(1, a.milligrams()) as f32);
                let m = make(&materials::IRON);
                Material { hardness: m.hardness * (1. - 0.8 * hot) * (1. + 0.45 * carbon), fracture_energy: m.fracture_energy * (1. + 0.45 * hot - 0.35 * carbon), modulus: m.modulus * (1. - 0.5 * hot), ..m }
            }
            Substance::Rock => make(&materials::ROCK),
            Substance::Ore => make(&materials::ORE),
            Substance::Slag => make(&materials::SLAG),
            Substance::Charcoal => make(&materials::CHARCOAL),
            Substance::Wood => {
                let (wood, pine) = (crate::world::treeparts::timber(&a.shape), crate::world::treeparts::Species::Pine.wood());
                let m = make(&materials::WOOD);
                Material { density: m.density * wood.density / pine.density, hardness: m.hardness * wood.strength, fracture_energy: m.fracture_energy * wood.strength, modulus: m.modulus * wood.modulus / pine.modulus, ..m }
            }
            Substance::Plant => make(&materials::PLANT),
            Substance::Cord => make(&materials::CORD),
            Substance::Mixed => Material { kind, density: 0., hardness: 0., fracture_energy: 0., friction: 0.5, modulus: 0. },
        }
    }
    #[derive(Clone, Copy, Debug)]
    pub struct Measure {
        pub center: V3, pub size: V3, pub edge: V3, pub point: V3,
        pub wedge: f32, pub span: f32, pub tip: f32, pub inertia: f32, pub stiffness: f32,
    }
    impl Default for Measure {
        fn default() -> Self {
            Measure { center: V3::ZERO, size: V3::ZERO, edge: V3::ZERO, point: V3::ZERO, wedge: PI, span: 0., tip: 0., inertia: 0., stiffness: 0. }
        }
    }
    impl Measure { pub fn sharp(&self) -> bool { self.wedge < 1.95 && self.span > 0.003 } }
    pub fn measure(a: &Artifact) -> Measure {
        let mut m = Measure::default();
        let cuboid = bounds(&a.shape);
        m.size = cuboid.size();
        let mut total = 0f64;
        let key = |p: V3| {
            let r = |f: f32| (f as f64 * 1e5).round() as i32;
            (r(p.x), r(p.y), r(p.z))
        };
        let mut edges: FastMap<_, V3> = FastMap::default();
        let stone = a.item == Item::Stone;
        if stone { edges.reserve(a.shape.v.len() / 2); }
        let top = cuboid.hi.y - min(0.004, m.size.y * 0.06);
        let mut tip = Extents::default();
        for t in a.shape.v.chunks_exact(3) {
            let v = [t[0].pos(), t[1].pos(), t[2].pos()];
            let mut n = cross(v[1] - v[0], v[2] - v[0]);
            let w = length(n);
            if w < 1.0e-11 { continue; }
            n /= w;
            total += w as f64;
            m.center += (v[0] + v[1] + v[2]) * (w / 3.);
            let keys = if stone { v.map(key) } else { Default::default() };
            for j in 0..3 {
                let (p, q) = (v[j], v[(j + 1) % 3]);
                if p.y >= top { tip.add(p); }
                if (p.y >= top) != (q.y >= top) { tip.add(blend(p, q, (top - p.y) / (q.y - p.y))); }
                if !stone { continue; }
                let (mut u, mut t) = (keys[j], keys[(j + 1) % 3]);
                if u > t { std::mem::swap(&mut u, &mut t); }
                use std::collections::hash_map::Entry::*;
                let other = match edges.entry((u, t)) {
                    Vacant(e) => { e.insert(n); continue; }
                    Occupied(e) => *e.get(),
                };
                let span = distance(p, q);
                let wedge = clamp(-dot(n, other), -1., 1.).acos();
                if span > 0.003 && wedge > 0.04 && wedge < m.wedge {
                    m.edge = 0.5f32 * (p + q);
                    m.wedge = wedge;
                    m.span = span;
                }
            }
        }
        if total != 0. { m.center /= total as f32; }
        if tip.lo.x <= tip.hi.x { m.tip = 0.5 * length(tip.size().xz()); m.point = tip.mid(); }
        m.wedge = min(PI, m.wedge + a.wear);
        m.inertia = a.milligrams() as f32 * 1.0e-6 * (length_squared(m.size) / 12. + length_squared(m.center - a.grip));
        m.stiffness = material(a).modulus * PI * sq(sq(a.diameter)) * 0.046875 / max(0.01, a.length).powf(3.);
        m
    }
    pub fn rotation(angles: V3, origin: V3) -> Frame {
        let trig = [0, 1, 2].map(|k| (angles[k].cos(), angles[k].sin()));
        let turn = |mut d: V3| {
            for (axis, (c, s)) in [X, Y, Z].into_iter().zip(trig) {
                d = d * c + cross(axis, d) * s + axis * dot(axis, d) * (1. - c);
            }
            d
        };
        Frame { origin, x: turn(X), y: turn(Y), z: turn(Z) }
    }
    pub fn divide(src: &ArtifactRef, cut: Split) -> Stock {
        if !cut.ok() || src.ancestors.len() >= 256 { return Stock::new(); }
        let (a, b) = (volume_estimate(&cut.left), volume_estimate(&cut.right));
        if a <= 1.0e-13 || b <= 1.0e-13 { return Stock::new(); }
        let mass = src.milligrams();
        let first = (mass as f64 * (a / (a + b))).round() as i64;
        if first <= 0 || first >= mass { return Stock::new(); }
        let mut left = src.matter;
        if src.source_sites.len() != src.source_cells.len() { return Stock::new(); }
        let side = |point| (dot(point, cut.axis) > cut.offset) as usize;
        [cut.left, cut.right].into_iter().enumerate().map(|(k, mesh)| {
            let mut p = fragment(src, mesh, k as i32, src.item, 1);
            p.set_mass(if k != 0 { mass - first } else { first });
            p.matter = if k != 0 { left } else { partition(&mut left, mass, first) };
            descend(&mut p, src);
            let size = bounds(&p.shape).size();
            p.diameter = max(size.x, size.z);
            let shift = p.cell_origin - src.cell_origin;
            p.fracture.bonds = src.fracture.bonds.iter().copied().filter(|b| side(b.point) == k).collect();
            p.fracture.remap(shift);
            for (&id, &point) in src.source_cells.iter().zip(&src.source_sites) {
                if side(point) == k {
                    p.source_cells.push(id);
                    p.source_sites.push(point - shift);
                }
            }
            p.wear = src.wear * 0.4;
            Arc::new(p)
        }).collect()
    }
    /// A broken piece replaces its source and remembers the lineage.
    fn descend(p: &mut Artifact, src: &Artifact) {
        p.parts.clear();
        p.ancestors.reserve(src.ancestors.len() + 1);
        p.ancestors.extend_from_slice(&src.ancestors);
        p.ancestors.push(src.id);
        p.mineral_origin = src.mineral_origin;
    }
    /// A macroscopic fracture propagates across a section if the blow can
    /// pay for its new surfaces. A weaker blow stores work at the contact.
    #[derive(Clone, Debug, Default)]
    pub struct Result { pub pieces: Stock, pub tool: Option<ArtifactRef>, pub why: String, pub spent: f32 }
    impl Result {
        /// `bool(result)`.
        #[inline] pub fn ok(&self) -> bool { !self.pieces.is_empty() }
        fn refuse(why: &str) -> Result { Result { why: why.into(), ..Default::default() } }
    }
    pub fn resistance(a: &Artifact, cut: &Split) -> f32 { cut.bond_area as f32 * material(a).fracture_energy }
    pub fn prior_work(a: &Artifact, mark: V3, n: V3) -> f32 {
        if distance(a.anchor, mark) >= 0.002 { return 0.; }
        if length_squared(a.damage_normal) > 0. && dot(a.damage_normal, n).abs() < 0.98 { return 0.; }
        a.damage_work
    }
    pub fn separate(src: Option<&ArtifactRef>, tool: Option<&ArtifactRef>, normal: V3, offset: f32, joules: f32, shaving: bool) -> Result {
        let (Some(src), Some(tool)) = (src, tool) else { return Result::refuse("Select a separate striking tool") };
        if overlaps(src, tool) || joules <= 0. || length_squared(normal) < 0.5 { return Result::refuse("Select a separate striking tool"); }
        let mat = material(src);
        if mat.kind == Substance::Mixed || material(tool).hardness <= 0. { return Result::refuse("Select a solid working piece"); }
        let normal = unit(normal);
        let cut = fracture(src, &src.shape, normal, offset, if shaving { Method::Scrape } else { Method::Strike });
        if !cut.ok() { return Result::refuse("Missed the surface"); }
        let cost = resistance(src, &cut);
        if cost <= 0. { return Result::refuse("No connected section"); }
        let mut efficiency = min(1., material(tool).hardness / mat.hardness);
        if shaving {
            let edge = measure(tool);
            if !edge.sharp() { return Result::refuse("Find a sharper exposed edge"); }
            efficiency *= 1. - edge.wedge / PI;
        }
        let available = joules * efficiency;
        let plane = normal * offset;
        let prior = prior_work(src, plane, normal);
        let mut r = Result { spent: min(max(0., cost - prior), available), ..Default::default() };
        if available + prior < cost {
            let mut cracked = (**src).clone();
            cracked.damage_work = prior + available;
            cracked.anchor = plane;
            cracked.damage_normal = normal;
            r.pieces = vec![Arc::new(cracked)];
            r.why = "Partial cut / repeat at the same place".into();
        } else {
            r.pieces = divide(src, cut);
            if r.pieces.is_empty() { r.why = "Too fine to separate".into(); return r; }
            if shaving && r.pieces[0].milligrams() < r.pieces[1].milligrams() { r.pieces.swap(0, 1); }
        }
        let mut worn = (**tool).clone();
        worn.wear = min(PI, worn.wear + r.spent * 0.001 / max(0.01, efficiency));
        r.tool = Some(Arc::new(worn));
        r
    }
    /// `knap_at` with guides at one and two thirds.
    pub fn knap(src: &ArtifactRef, hammer: &mut ArtifactRef) -> Stock { knap_at(src, hammer, &[0.33, 0.67]) }
    /// Keep the reference frame fixed across a series of guided blows.
    /// The guide fixes the rim of each section. Work spent on each actual cross section
    /// determines how many of them sever, including an incomplete last cut.
    pub fn knap_at(src: &ArtifactRef, hammer: &mut ArtifactRef, guides: &[f32]) -> Stock {
        if overlaps(src, hammer) || src.ancestors.len() >= 256 { return Stock::new(); }
        let axis = unit(v3(0.93, 0.14, 0.24));
        let (mut lo, mut hi) = (f32::INFINITY, f32::NEG_INFINITY);
        for v in &src.shape.v {
            let d = dot(v.pos(), axis);
            lo = min(lo, d);
            hi = max(hi, d);
        }
        let mut rest = src.shape.clone();
        let mut freed: Vec<Mesh> = Vec::new();
        let mut wear = hammer.wear;
        let mut partial = 0f32;
        let mut mark = V3::ZERO;
        for &fraction in guides {
            let offset = blend(lo, hi, fraction);
            let cut = fracture(src, &rest, axis, offset, Method::Guided);
            if !cut.ok() { break; }
            let cost = resistance(src, &cut);
            if cost <= 0. { break; }
            let mut energy = min(24., hammer.milligrams() as f32 * 0.000078);
            mark = axis * offset;
            let prior = prior_work(src, mark, axis);
            wear = min(PI, wear + 0.001 * min(max(0., cost - prior), energy));
            energy += prior;
            if energy < cost { partial = energy; break; }
            freed.push(cut.left);
            rest = cut.right;
        }
        *hammer = Arc::new(Artifact { wear, ..(**hammer).clone() });
        if freed.is_empty() {
            return vec![Arc::new(Artifact { damage_work: partial, anchor: mark, damage_normal: axis, ..(**src).clone() })];
        }
        freed.push(rest);
        let mut total = 0f64;
        let weights: Vec<f64> = freed.iter().map(|m| { let w = max(1.0e-12, volume_estimate(m)); total += w; w }).collect();
        let mut pieces = Stock::new();
        let mut remaining = src.milligrams();
        let mut left = src.matter;
        if remaining < freed.len() as i64 { return pieces; }
        // Retain the precision of the original weighing for whole field stock.
        let unit = if src.ancestors.is_empty() && src.grams >= 100 && src.extra_mg == 0 { 1000 } else { 1 };
        let count = freed.len();
        for (k, mesh) in freed.into_iter().enumerate() {
            let later = (count - k - 1) as i64;
            let mass = if later != 0 {
                unit * clamp((weights[k] / total * (remaining / unit) as f64).round() as i64, 1, remaining / unit - later)
            } else { remaining };
            let mid = bounds(&mesh).mid();
            let mut p = fragment(src, mesh, k as i32, Item::Stone, 1);
            p.set_mass(mass);
            p.matter = partition(&mut left, remaining, mass);
            descend(&mut p, src);
            if later == 0 && partial > 0. {
                p.damage_work = partial;
                p.damage_normal = axis;
                p.anchor = mark - axis * dot(axis, mid);
            }
            remaining -= mass;
            total -= weights[k];
            pieces.push(Arc::new(p));
        }
        pieces
    }
}
