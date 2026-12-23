pub use crate::blueprint::*;
pub use crate::stone_damage::*;

pub mod work {
    use crate::archive::{Archive, check};
    use crate::error::{Error, FastMap, FastSet, Res, fail};
    use crate::fields;
    use crate::contact::ContactTriangle;
    use crate::inventory::*;
    use crate::stone_damage::mineral::closest_point;
    use crate::world::World;
    use std::sync::Arc;
    pub use crate::blueprint::work::*;
    

    #[derive(Clone, Debug, Default)]
    pub struct Joint {
        pub member: Option<ArtifactRef>, pub cord: Option<ArtifactRef>,
        pub pose: Frame,
        pub parent: u64, pub bearing: u64,
        pub rest: V3, pub pin: V3,
        pub capacity: f32, pub load: f32, pub damage: f32,
        pub hinge: bool, pub open: bool,
        pub hydraulic: f32,
    }
    impl Joint {
        #[inline] pub fn article(&self) -> &ArtifactRef { self.member.as_ref().expect("a fitted joint has a member") }
        pub fn damage_after(&self, point: V3, energy: f32) -> f32 {
            let radius = max(0.01, self.article().diameter);
            self.damage + energy * (1. + distance(self.pin, point) / radius) / radius
        }
    }

    pub fn wrap_radius(a: &Artifact, b: &Artifact) -> f32 { max(0.006, 0.5 * (a.diameter + b.diameter)) }
    pub fn strength(cord: &Artifact, radius: f32) -> f32 {
        let turns = cord.length / (TAU * radius);
        if turns < 1.05 { return 0.; }
        (1. - saturate(cord.wear / PI)) * sq(cord.diameter) * 4.6e6 * min(6., turns)
    }
    /// The closest surface point nearer than `limit`, which shrinks to its
    /// squared distance. Triangles whose box is further away are skipped.
    fn nearest_within(m: &Mesh, p: V3, limit: &mut f32) -> Option<V3> {
        let mut at = None;
        for t in m.v.chunks_exact(3) {
            let (a, b, c) = (t[0].pos(), t[1].pos(), t[2].pos());
            let cuboid = vmin(vmax(p, vmin(a, vmin(b, c))), vmax(a, vmax(b, c)));
            if distance_squared(cuboid, p) >= *limit { continue; }
            let q = closest_point(p, a, b, c);
            let d = distance_squared(q, p);
            if d < *limit { *limit = d; at = Some(q); }
        }
        at
    }
    pub fn nearest(a: &Artifact, p: V3) -> V3 { nearest_within(&a.shape, p, &mut { f32::INFINITY }).unwrap_or_default() }
    /// Gap between two surfaces and the middle of its narrowest place, if it
    /// is below `limit`. A cheap broad phase for long sections: samples are
    /// projected onto the actual faces, so branches and uneven surfaces
    /// affect the fit.
    pub fn surface_gap(a: &Artifact, f: &Frame, b: &Artifact, g: &Frame, limit: f32) -> Option<(f32, V3)> {
        let (mut best, mut contact) = (sq(limit), None);
        for (piece, src, other, dst) in [(a, f, b, g), (b, g, a, f)] {
            let v = &piece.shape.v;
            for s in v.iter().step_by((v.len() / 72).max(1)) {
                let p = src.point(s.pos());
                if let Some(q) = nearest_within(&other.shape, inverse_point(dst, p), &mut best) { contact = Some(0.5 * (p + dst.point(q))); }
            }
        }
        contact.map(|c| (best.sqrt(), c))
    }
    pub fn tied(parts: &[ArtifactRef], s: &Step) -> Res<ArtifactRef> {
        let [a, b, tie] = parts else { fail!("Need a cord to bind these pieces") };
        if tie.item != Item::Cord { fail!("Need a cord to bind these pieces"); }
        if parts.iter().any(|p| p.depth() >= 30) { fail!("Dismantle a nested joint first"); }
        let pose = rotation(s.angles, s.at);
        let Some((gap, contact)) = surface_gap(a, &Frame::default(), b, &pose, 0.022) else { fail!("Move the two surfaces together") };
        let radius = wrap_radius(a, b) + gap * 0.5;
        let limit = strength(tie, radius);
        if limit <= 0. { fail!("Cord too short to wrap this joint"); }
        let mut out = workshop::join(Item::Assembly, parts);
        rigid(&mut out.shape, &a.shape, &Frame::default());
        out.mounted(a, Frame::default(), false);
        rigid(&mut out.shape, &b.shape, &pose);
        out.mounted(b, pose, false);
        workshop::binding(&mut out.shape, tie, &along(contact, Y), radius, 0.043);
        out.mounted(tie, along(contact, Y), true);
        (out.anchor, out.offset, out.angles) = (contact, pose.origin, s.angles);
        out.grip = nearest(a, s.grip);
        out.joint_limit = limit * min(material(a).friction, material(b).friction) * 2.;
        out.length = bounds(&out.shape).size().y;
        out.diameter = a.diameter;
        Ok(Arc::new(out))
    }
    /// Two rails hold a variable number of stalks. Reserve enough length
    /// to turn around both rails before using a strand as infill.
    pub fn woven(parts: &[ArtifactRef], s: &Step) -> Res<ArtifactRef> {
        let [a, b, fibres @ ..] = parts else { fail!("Gather {} fibres", s.strands) };
        if fibres.len() != s.strands as usize { fail!("Gather {} fibres", s.strands); }
        if [a, b].iter().any(|rail| material(rail).kind != Substance::Wood) { fail!("Choose two wooden rails"); }
        let (span, height) = (s.at.x.abs(), min(a.length, b.length) * 0.83);
        if span < a.diameter + b.diameter || height < 0.05 { fail!("Space the rails further apart"); }
        let mut panel = workshop::join(Item::Assembly, parts);
        let sign = if s.at.x < 0. { -1. } else { 1. };
        rigid(&mut panel.shape, &a.shape, &Frame::default());
        panel.mounted(a, Frame::default(), false);
        rigid(&mut panel.shape, &b.shape, &rotation(V3::ZERO, X * s.at.x));
        panel.mounted(b, rotation(V3::ZERO, X * s.at.x), false);
        let used = span + PI * 0.5 * (a.diameter + b.diameter);
        let (r0, r1) = (a.diameter * 0.5, b.diameter * 0.5);
        for (i, fibre) in fibres.iter().enumerate() {
            if fibre.item != Item::Fibre || fibre.length < used { fail!("Bring rails closer or select longer fibres"); }
            let y = height * ((i as f32 + 0.5) / fibres.len() as f32 - 0.5);
            let side = if i % 2 == 1 { 1. } else { -1. };
            workshop::flex_mesh(&mut panel.shape, &fibre.shape, 0.018, |p| {
                let u = p.y + 0.5 * span;
                let mut v = v3(u, y + p.x, side * blend(r0, r1, saturate(u / span)) + p.z);
                if u < 0. || u > span {
                    let (past, r, end, way) = if u > span { (u - span, r1, span, 1.) } else { (-u, r0, 0., -1.) };
                    let r = max(0.002, r);
                    let t = min(PI, past / r);
                    v.x = end + way * (r * t.sin() - max(0., past - PI * r));
                    v.z = side * r * t.cos() + p.z;
                }
                v.x *= sign;
                v
            });
            panel.mounted(fibre, along(v3(s.at.x * 0.5, y, 0.), X * sign), true);
            panel.joint_limit += sq(fibre.diameter) * 3.0e5 * (1. - saturate(fibre.wear / PI));
        }
        if panel.joint_limit <= 0. { fail!("Replace damaged fibres"); }
        panel.grip = nearest(a, s.grip);
        panel.anchor = X * s.at.x;
        panel.offset = panel.anchor;
        panel.length = max(a.length, b.length);
        panel.diameter = max(a.diameter, b.diameter);
        Ok(Arc::new(panel))
    }
    pub fn opened(j: &Joint) -> Frame {
        if !j.open { return j.pose; }
        combined(&rotation(Y * (PI * 0.5), j.pin), &Frame { origin: j.pose.origin - j.pin, ..j.pose })
    }

    // Graph identity is independent of geometry revisions. A secondary bearing
    // can disappear during failure propagation without moving a single vertex.
    #[derive(Clone, Debug, Default)]
    struct Paths {
        edges: Vec<(u64, u64, u64)>,
        place: FastMap<u64, usize>,
        components: Vec<Component>,
    }
    #[derive(Clone, Debug, Default)]
    struct Component { indices: Vec<usize>, reactions: Vec<f32> }
    impl Paths {
        fn update(&mut self, nodes: &[Joint]) {
            let edges = nodes.iter().map(|j| (j.article().id, j.parent, j.bearing));
            let reference = crate::scheduler::config().reference;
            if !reference && edges.clone().eq(self.edges.iter().copied()) { return; }
            self.edges.clear();
            self.edges.extend(edges);
            self.place.clear();
            self.place.extend(self.edges.iter().enumerate().map(|(i, e)| (e.0, i)));
            // Union both supporting edges. The members of each component stay
            // in placement order even when two buildings are interleaved.
            let mut roots: Vec<_> = (0..nodes.len()).collect();
            fn root(roots: &mut [usize], mut i: usize) -> usize {
                while roots[i] != i { roots[i] = roots[roots[i]]; i = roots[i]; }
                i
            }
            for (i, &(_, parent, bearing)) in self.edges.iter().enumerate() {
                for id in [parent, bearing] {
                    if let Some(&p) = self.place.get(&id) {
                        let a = root(&mut roots, i);
                        roots[a] = root(&mut roots, p);
                    }
                }
            }
            self.components.clear();
            let mut groups = vec![usize::MAX; nodes.len()];
            for i in 0..nodes.len() {
                let group = &mut groups[if reference { 0 } else { root(&mut roots, i) }];
                if *group == usize::MAX {
                    *group = self.components.len();
                    self.components.push(Component::default());
                }
                let c = &mut self.components[*group];
                self.place.insert(self.edges[i].0, c.indices.len());
                c.indices.push(i);
            }
        }
    }

    #[derive(Clone, Debug)]
    pub struct Structure { pub nodes: Vec<Joint>, pub revision: i32, paths: Paths }
    impl Default for Structure { fn default() -> Self { Structure { nodes: Vec::new(), revision: -1, paths: Paths::default() } } }
    impl Structure {
        pub fn index(&self, id: u64) -> i32 { self.nodes.iter().position(|j| j.article().id == id).map_or(-1, |i| i as i32) }
        pub fn aim(&self, e: Eye) -> i32 {
            let (mut result, mut limit) = (-1, 3.1);
            let ray = e.forward();
            for (i, j) in (0..).zip(&self.nodes) {
                // Move the ray, not thousands of vertices.
                let f = opened(j);
                let (from, dir) = (inverse_point(&f, e.p), inverse_point(&Frame { origin: V3::ZERO, ..f }, ray));
                for t in j.article().shape.v.chunks_exact(3) {
                    if ContactTriangle::new(t[0].pos(), t[1].pos(), t[2].pos(), 0).trace(from, dir, &mut limit) { result = i; }
                }
            }
            result
        }
        /// Height of the lowest corner above the ground. `base` receives it.
        pub fn clearance(&self, w: &World, j: &Joint, base: Option<&mut V3>) -> f32 {
            let (mut low, mut foot) = (f32::INFINITY, None);
            for v in &j.article().shape.v {
                let p = j.pose.point(v.pos());
                let gap = p.y - w.ground(p.x, p.z);
                if gap < low { low = gap; foot = Some(p); }
            }
            if let (Some(base), Some(foot)) = (base, foot) { *base = foot; }
            low
        }
        /// Fit a joint to the ground or to a support. The result is empty,
        /// or explains what is missing.
        pub fn seat(&self, w: &World, j: &mut Joint, bag: &Inventory, tie_only: bool) -> String {
            self.fit(w, j, bag, tie_only).err().map_or(String::new(), |e: Error| e.0)
        }
        fn fit(&self, w: &World, j: &mut Joint, bag: &Inventory, tie_only: bool) -> Res {
            let a = j.article().clone();
            let mut foot = V3::ZERO;
            let low = self.clearance(w, j, Some(&mut foot));
            if low < -0.38 { fail!("Too far below ground"); }
            if !tie_only && !j.hinge && low < 0.16 {
                j.pose.origin.y -= low;
                j.capacity = max(80., 1.4e6 * sq(a.diameter) * crate::world::treeparts::timber(&a.shape).strength);
                j.pin = foot - Y * low;
                return Ok(());
            }
            let mut gap = 0.052;
            let mut parent: Option<&Joint> = None;
            let near: Vec<&Joint> = self.nodes.iter()
                .filter(|n| !n.hinge && distance(n.pose.origin, j.pose.origin) <= a.length + n.article().length + 0.32).collect();
            for &n in &near {
                let Some((d, q)) = surface_gap(n.article(), &n.pose, &a, &j.pose, gap) else { continue };
                gap = d;
                parent = Some(n);
                j.pin = q;
            }
            let Some(parent) = parent else { fail!("Bring it against a support") };
            let Some(cord) = bag.find(Item::Cord).filter(|c| c.id != a.id) else { fail!("Need a separate cord") };
            j.capacity = strength(&cord, wrap_radius(&a, parent.article()) + 0.5 * gap);
            if j.capacity <= 0. { fail!("Select a longer cord"); }
            j.parent = parent.article().id;
            j.cord = Some(cord);
            // A beam bearing directly on a second, lower support can share
            // the load without a second tie. Hinged leaves need a free sweep.
            if !j.hinge {
                let mut span = 0.05;
                for n in near {
                    if std::ptr::eq(n, parent) || n.pose.origin.y > j.pose.origin.y { continue; }
                    let Some((_, q)) = surface_gap(n.article(), &n.pose, &a, &j.pose, 0.009) else { continue };
                    let d = distance(q.xz(), j.pin.xz());
                    if d > span { j.bearing = n.article().id; j.rest = q; span = d; }
                }
            }
            Ok(())
        }
        /// Parents precede their children. Resolve reactions in reverse order,
        /// then walk forwards to dislodge every descendant of a failed joint.
        pub fn unstable(&mut self, w: &World) -> Vec<usize> {
            self.paths.update(&self.nodes);
            let Paths { place, components, .. } = &mut self.paths;
            let nodes = &self.nodes;
            let solve = |_: usize, c: &mut Component| {
                c.reactions.clear();
                c.reactions.extend(c.indices.iter().map(|&i| {
                    let j = &nodes[i];
                    let mass = j.article().milligrams() + j.cord.as_ref().map_or(0, |c| c.milligrams());
                    j.hydraulic + mass as f32 * 9.81e-6
                }));
                for (k, &i) in c.indices.iter().enumerate().rev() {
                    let j = &nodes[i];
                    let Some(&p) = place.get(&j.parent) else { continue };
                    let (centre, mut diameter, mut load, mut support) = (j.pose.origin.xz(), j.article().diameter, c.reactions[k], j.pin.xz());
                    // On an upright panel the two rails resist sag along the
                    // upright edge. A flat cantilever still bears on its thickness.
                    if crate::joinery::panel(j.article().form) {
                        diameter = max(diameter, 0.74 * j.article().length * j.pose.y.y.abs());
                    }
                    if let Some(&second) = place.get(&j.bearing) {
                        let span = j.rest.xz() - support;
                        let share = saturate(dot(centre - support, span) / max(0.0001, length_squared(span)));
                        c.reactions[second] += load * share;
                        load *= 1. - share;
                        support += span * share;
                    }
                    c.reactions[p] += load;
                    c.reactions[k] = load * (1. + distance(centre, support) / max(0.03, diameter));
                }
            };
            if nodes.len() >= 64 { crate::work_ranges::work_each(components, solve); }
            else { for (k,c) in components.iter_mut().enumerate() { solve(k,c); } }
            for c in components {
                for (&i, &load) in c.indices.iter().zip(&c.reactions) {
                    let j = &mut self.nodes[i];
                    j.load = load;
                    if !place.contains_key(&j.bearing) { j.bearing = 0; }
                }
            }
            let mut failed = Vec::new();
            let mut lost = FastSet::default();
            for (i, j) in self.nodes.iter().enumerate() {
                let unsupported = if j.parent != 0 { !self.paths.place.contains_key(&j.parent) || lost.contains(&j.parent) } else {
                    self.clearance(w, j, None) > 0.025 || (w.terrain.is_some() && w.ground(j.pin.x, j.pin.z) < j.pin.y - 0.015)
                };
                if j.load + j.damage > j.capacity || unsupported { failed.push(i); lost.insert(j.article().id); }
            }
            // Re-evaluate the surviving graph after releasing a secondary support.
            for j in &mut self.nodes { if lost.contains(&j.bearing) { j.bearing = 0; } }
            failed
        }
        pub fn archive(&mut self, ar: &mut Archive) -> Res {
            let mut placed = FastSet::default();
            ar.list(&mut self.nodes, 4096, |ar, j| {
                ar.specimen(&mut j.member)?;
                fields!(ar; j.pose, j.parent, j.bearing, j.rest, j.pin, j.capacity, j.load, j.damage, j.hinge, j.open);
                if j.parent != 0 { ar.specimen(&mut j.cord)?; }
                let tied = j.parent == 0 || (placed.contains(&j.parent) && j.cord.as_ref().is_some_and(|c| c.item == Item::Cord));
                check(tied && (j.bearing == 0 || placed.contains(&j.bearing)) && placed.insert(j.article().id)
                    && j.capacity > 0. && j.damage >= 0. && (!j.hinge || j.parent != 0) && (!j.open || j.hinge))
            })?;
            if ar.reading { self.revision = -1; }
            Ok(())
        }
    }
}
