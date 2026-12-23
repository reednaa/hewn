pub use crate::leaf_geometry::*;
pub use crate::plant_sweep::*;
pub use crate::timber_dynamics::*;
use shaping::Frame;

/// A point is a shared material vertex within one shoot. Anchors, edge
/// lengths, mass fractions and triangle indices derive from the specimen.
/// Only the elastic displacement and its rate belong in a save file.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct FoliagePoint { pub shift: V3, pub velocity: V3 }

#[derive(Clone, Copy, Debug)]
struct Node { rest: V3, length: f32, frequency: f32, flex: f32, mass: f32 }
/// Ends within the spray, and the part of a correction that each end takes.
#[derive(Clone, Copy, Debug)]
struct Edge { a: u32, b: u32, length: f32, share: V2 }
#[derive(Clone, Copy, Debug)]
struct Face { at: [i32; 3], normal: V3, area: f32 }
#[derive(Clone, Copy, Debug)]
struct Spray { uid: u32, limb: i32, first: usize, end: usize, edge: usize, last_edge: usize, face: usize, last_face: usize, radius: f32, area: f32, neck: f32 }
#[derive(Clone, Copy, Default, Debug)]
struct Work { velocity: V3, force: V3, before: V3, at: V3 }
/// What one solved spray does to the limb that carries it.
#[derive(Clone, Copy, Default, Debug)]
struct Reaction { lift: f32, demand: f32, impulse: V3, at: V3, total: V3 }
/// The motion shared by every spray of a body during one step.
struct Course<'a, W: ?Sized> { world: &'a W, body: &'a Frame, motion: &'a TimberDynamics, dt: f32, settled: bool, breeze: Option<f32> }

#[derive(Clone, Copy, Debug)]
pub struct FoliageTouch { pub limb: i32, pub pose: Frame, pub hit: SweepHit, pub flight: V3, pub spin: V3, pub tear: bool, pub bond: i32 }

/// A clipped edge creates new material points. Interpolate their
/// motion on the old triangles, then bind those values to the new mesh.
#[derive(Clone, Default, Debug)]
pub struct FoliageSeam { pub uid: u32, pub values: Vec<FoliagePoint> }

#[derive(Clone, Debug)]
pub struct FoliageContact {
    pub points: Vec<FoliagePoint>,
    pub torn: i32,
    pub overload: f32, pub joint_lift: f32,
    pub tear_point: V3, pub tear_impulse: V3,
    source: u64,
    nodes: Vec<Node>,
    edges: Vec<Edge>,
    faces: Vec<Face>,
    sprays: Vec<Spray>,
}
impl Default for FoliageContact {
    fn default() -> Self {
        FoliageContact { points: vec![], torn: -1, overload: 0., joint_lift: 0., tear_point: V3::ZERO, tear_impulse: V3::ZERO,
            source: 0, nodes: vec![], edges: vec![], faces: vec![], sprays: vec![] }
    }
}

/// Some handled poles also record the fracture caps on a fork
/// as a dependent range. They are wood, not flexible tissue.
#[inline] fn flexible(m: &Mesh, l: &TreeLimb) -> bool { l.role == TreeRole::Foliage && m.v[l.first as usize].attrs & 255 == LEAF }
#[inline] fn skin<'a>(m: &'a Mesh, l: &TreeLimb) -> &'a [Vertex] { &m.v[l.first as usize..(l.first + l.count) as usize] }
#[inline] fn flex(v: &Vertex) -> f32 { ((v.attrs >> 8) & 255) as f32 / 255. }
fn load(moment: V3, impulse: V3, duration: f32, neck: f32) -> f32 {
    // Peak bending stress M/Z and shear F/A at the actual junction.
    let area = PI * sq(neck);
    (length(moment) / (duration * 0.25 * area * neck) / 27.0e6).hypot(length(impulse) / (duration * area) / 3.6e6)
}

impl FoliageContact {
    #[inline(always)] fn posed(&self, i: i32) -> V3 { self.nodes[i as usize].rest + self.points[i as usize].shift }
    #[inline] fn faces_of(&self, s: &Spray) -> &[Face] { &self.faces[s.face..s.last_face] }
    fn spray(&self, uid: u32) -> Option<&Spray> { self.sprays.binary_search_by_key(&uid, |s| s.uid).ok().map(|i| &self.sprays[i]) }
    /// The solved spray of this shoot, if it still describes the same skin.
    fn bound(&self, l: &TreeLimb) -> Option<&Spray> {
        self.spray(l.uid).filter(|s| s.end <= self.points.len() && 3 * (s.last_face - s.face) == l.count as usize)
    }
    /// Preserve each original triangle and its shading, including folded
    /// cards with a hand-authored normal. Apply only the bend to that normal.
    fn apply(&self, out: &mut Mesh, m: &Mesh, l: &TreeLimb, rendering: bool, s: &Spray, frame: &Frame) {
        for (f, t) in self.faces_of(s).iter().zip(skin(m, l).chunks_exact(3)) {
            let p = f.at.map(|i| self.posed(i));
            let n = face(p[0], p[1], p[2]);
            let twist = cross(f.normal, n);
            let denom = 1. + dot(f.normal, n);
            let mut packed = (t[0].normal, None);
            for (v, p) in t.iter().zip(p) {
                if packed.1.is_none() || v.normal != packed.0 {
                    let mut normal = shaping::normal(v);
                    if denom > 0.0001 { normal += cross(twist, normal) + cross(twist, cross(twist, normal)) / denom; }
                    else { normal = -normal; }
                    packed = (v.normal, Some((v.normal & 0xff000000) | Vertex::encode(frame.direction(unit(normal)))));
                }
                let q = frame.point(p);
                // Wind is already resolved in material space.
                let attrs = if rendering && !v.grained() { v.attrs & !0xff00 } else { v.attrs };
                out.v.push(Vertex { x: q.x, y: q.y, z: q.z, normal: packed.1.unwrap(), attrs, ..*v });
            }
        }
    }
    /// Successive projections allow folding at edges. A reinforced central
    /// vein resists stretch, but the blade can buckle under compression.
    /// `x` holds the bent nodes of the spray.
    fn constrain(edges: &[Edge], nodes: &[Node], x: &mut [V3], root: V3) {
        for e in edges {
            let (a, b) = (e.a as usize, e.b as usize);
            let d = x[b] - x[a];
            let square = length_squared(d);
            if square < 1.0e-12 { continue; }
            let change = 1. - e.length / square.sqrt();
            let push = d * (change * if change > 0. { 0.87 } else { 0.63 });
            x[a] += push * e.share.x;
            x[b] -= push * e.share.y;
        }
        for (n, x) in nodes.iter().zip(x) {
            let reach = n.length;
            if reach == 0. { *x = n.rest; continue; }
            let d = *x - root;
            let square = length_squared(d);
            if square > sq(reach * 1.016) { *x = root + d * (reach * 1.016 / square.sqrt()); }
            else if square < sq(reach * 0.8) && square > 1.0e-12 { *x += d * ((reach * 0.8 / square.sqrt() - 1.) * 0.62); }
        }
    }
    /// Rebinding after a broken branch retains deflection of surviving
    /// sprays by tree and shoot identity. Their offsets in the mesh can move.
    pub fn fit(&mut self, m: &Mesh) -> bool {
        let mut next = FoliageContact { source: m.tree_id, ..Default::default() };
        for (k, l) in m.limbs.iter().enumerate() {
            if l.role != TreeRole::Foliage { continue; }
            if l.parent < 0 || l.parent >= k as i32 || l.count == 0 || l.count % 3 != 0 || l.first as usize + l.count as usize > m.v.len() { return false; }
            if !flexible(m, l) { continue; }
            let mut s = Spray { uid: l.uid, limb: k as i32, first: next.nodes.len(), end: 0, edge: next.edges.len(), last_edge: 0,
                face: next.faces.len(), last_face: 0, radius: 0., area: 0., neck: 0. };
            for t in skin(m, l).chunks_exact(3) {
                let at = [0, 1, 2].map(|j| {
                    let p = t[j].pos();
                    if let Some(i) = next.nodes[s.first..].iter().position(|n| n.rest == p) { return (s.first + i) as i32; }
                    let (d, flex) = (distance(l.a, p), flex(&t[j]));
                    s.radius = max(s.radius, d);
                    next.nodes.push(Node { rest: p, length: d, frequency: 31. + 17. * (1. - flex) + 1.9 / (0.074 + d), flex, mass: 0. });
                    next.nodes.len() as i32 - 1
                });
                let [a, b, c] = at.map(|i| next.nodes[i as usize].rest);
                let normal = cross(b - a, c - a);
                let area = 0.5 * length(normal);
                next.faces.push(Face { at, normal: unit(normal), area });
                s.area += area;
                for i in at { next.nodes[i as usize].mass += area / 3.; }
                for (a, b) in [(at[0], at[1]), (at[1], at[2]), (at[2], at[0])] {
                    let (a, b) = (min(a, b) as usize, max(a, b) as usize);
                    let ends = ((a - s.first) as u32, (b - s.first) as u32);
                    if a == b || next.edges[s.edge..].iter().any(|e| (e.a, e.b) == ends) { continue; }
                    let (p, q) = (next.nodes[a], next.nodes[b]);
                    let share = v2(p.length, q.length) / max(0.000001, p.length + q.length);
                    next.edges.push(Edge { a: ends.0, b: ends.1, length: distance(p.rest, q.rest), share });
                }
            }
            (s.end, s.last_face, s.last_edge) = (next.nodes.len(), next.faces.len(), next.edges.len());
            let parent = &m.limbs[l.parent as usize];
            let neck = blend(parent.r0, parent.r1, l.attach);
            // A terminal spray bears through the narrower of its woody
            // attachment and the bundle of fibres supplying its own area.
            s.neck = max(0.0015, min(0.645 * neck, 0.0067 * s.area.sqrt()));
            let density = l.kilograms() / max(1.0e-12, s.area);
            for n in &mut next.nodes[s.first..s.end] { n.mass *= density; }
            next.points.resize(s.end, FoliagePoint::default());
            if m.tree_id == self.source && let Some(old) = self.spray(s.uid)
                && old.end - old.first == s.end - s.first && old.end <= self.points.len() {
                next.points[s.first..].copy_from_slice(&self.points[old.first..old.end]);
            }
            next.sprays.push(s);
        }
        *self = next;
        true
    }

    /// Standing tips use the same wind function as the Metal vertex pass.
    /// On contact the solver takes over in exactly that pose.
    pub fn sway(p: V3, flex: f32, t: f32) -> V3 {
        let w = (p.x * 0.84 + p.z * 0.37 + t * 1.51).sin() + 0.48 * (p.z * 1.6 + t * 2.39 + p.y).sin();
        v3(0.037, 0., 0.019) * (flex * w)
    }
    pub fn open(&mut self, m: &Mesh, pose: &Frame, branches: &BranchStrain, clock: f32) {
        if !self.points.is_empty() || !self.fit(m) { return; }
        for s in &self.sprays {
            let f = branches.frame(pose, s.limb);
            for (n, p) in self.nodes[s.first..s.end].iter().zip(&mut self.points[s.first..s.end]) {
                if n.length == 0. { continue; }
                let q = f.point(n.rest);
                let (now, next) = (Self::sway(q, n.flex, clock), Self::sway(q, n.flex, clock + 0.001));
                *p = FoliagePoint { shift: BranchStrain::local(&f, now), velocity: BranchStrain::local(&f, (next - now) / 0.001f32) };
            }
        }
    }
    /// A collision can affect several separate leaves. Take all measurements
    /// before changing any range, and cut each original junction at most once.
    pub fn probe(&self, m: &Mesh, pose: &Frame, branches: &BranchStrain, sweep: &PlantSweep, clock: f32) -> Vec<FoliageTouch> {
        let mut result = vec![];
        let mut note = |limb: i32, pose: Frame, hit: SweepHit| if hit.valid() {
            result.push(FoliageTouch { limb, pose, hit, flight: V3::ZERO, spin: V3::ZERO, tear: false, bond: -1 });
        };
        if self.sprays.is_empty() {
            for (j, l) in m.limbs.iter().enumerate().filter(|(_, l)| flexible(m, l)) {
                let f = branches.frame(pose, j as i32);
                let mut hit = SweepHit::default();
                for t in skin(m, l).chunks_exact(3) {
                    let [a, b, c] = [0, 1, 2].map(|k| { let p = f.point(t[k].pos()); p + Self::sway(p, flex(&t[k]), clock) });
                    sweep.triangle(a, b, c, &mut hit);
                }
                note(j as i32, f, hit);
            }
        }
        for s in &self.sprays {
            let f = branches.frame(pose, s.limb);
            let root = f.point(m.limbs[s.limb as usize].a);
            let span = s.radius * 1.21 + 0.063;
            if !sweep.near(root - span, root + span) { continue; }
            let mut hit = SweepHit::default();
            for t in self.faces_of(s) {
                let [a, b, c] = t.at.map(|i| f.point(self.posed(i)));
                sweep.triangle(a, b, c, &mut hit);
            }
            note(s.limb, f, hit);
        }
        result
    }
    pub fn respond(&mut self, m: &Mesh, sweep: &mut PlantSweep, contact: &mut FoliageTouch) {
        let l = &m.limbs[contact.limb as usize];
        let Ok(at) = self.sprays.binary_search_by_key(&contact.limb, |s| s.limb) else { return };
        if l.milligrams() == 0 { return; }
        let s = self.sprays[at];
        let (hit, f) = (contact.hit, &contact.pose);
        let q = BranchStrain::local(f, hit.point - f.origin);
        let speed = BranchStrain::local(f, hit.velocity);
        let push = BranchStrain::local(f, hit.push);
        let kg = l.kilograms();
        let v = length(speed);
        let lever = max(0.005, distance(q, l.a));
        let reach = max(0.013, 0.22 * s.radius + sweep.radius);
        let (mut momentum, mut moment) = (V3::ZERO, V3::ZERO);
        for (n, p) in self.nodes[s.first..s.end].iter().zip(&mut self.points[s.first..s.end]) {
            if n.length == 0. { continue; }
            let at = n.rest + p.shift;
            let factor = min(1., n.length / lever) / (1. + distance_squared(q, at) / sq(reach));
            let change = (speed - p.velocity) * factor;
            let impulse = change * n.mass;
            momentum += impulse;
            moment += cross(at - l.a, impulse);
            let mut delta = push * factor;
            if length_squared(delta) > sq(0.69 * n.length) { delta = unit(delta) * (0.69 * n.length); }
            p.shift += delta;
            p.velocity += change;
        }
        // An edge of zero radius transfers momentum without displacing
        // the sheet at the instant of fracture. Preserve its swept pose.
        if hit.pressure > 0. {
            let (nodes, points) = (&self.nodes[s.first..s.end], &mut self.points[s.first..s.end]);
            let mut bent: Vec<V3> = nodes.iter().zip(&*points).map(|(n, p)| n.rest + p.shift).collect();
            Self::constrain(&self.edges[s.edge..s.last_edge], nodes, &mut bent, l.a);
            for ((x, n), p) in bent.iter().zip(nodes).zip(points) { p.shift = *x - n.rest; }
        }
        let duration = if sweep.sharp { 0.003 } else { 0.029 + 0.18 * s.radius / max(0.5, v) };
        let demand = load(moment, momentum, duration, s.neck);
        // An edge concentrates work at the loaded vein. A broad shoulder
        // bends the plate and loads the stalk over a much longer interval.
        let available = max(0., sweep.energy - sweep.spent);
        let veins = botany::Veins::new(l);
        contact.bond = if sweep.sharp {
            veins.locate(m, l, q, |j| self.points[self.faces[s.face + j as usize / 3].at[j as usize % 3] as usize].shift)
        } else { 0 };
        let sever = PI * sq(s.neck) * (if sweep.sharp { 380. } else { 1020. }) * veins.strength(contact.bond);
        let work = min(0.5 * kg * v * v, available);
        contact.tear = (demand > 1. || (sweep.sharp && v > 1.8)) && work > sever;
        if contact.tear {
            let launch = min(0.28 * v, 4.8).min(((work - sever) / kg).sqrt());
            contact.flight = unit(hit.velocity) * launch;
            contact.spin = cross(hit.point - f.point(l.a), contact.flight) / max(0.0001, sq(s.radius));
            sweep.spent += sever + sq(launch) * kg;
            sweep.torn += 1;
        } else {
            sweep.spent += min(work, 0.5 * length_squared(momentum) / kg);
            sweep.bent += 1;
        }
    }
    /// Visit every leaf triangle in its present pose. `test(limb, root, radius)`
    /// may reject a whole solved spray first.
    pub fn triangles(&self, m: &Mesh, pose: &Frame, branches: &BranchStrain,
                     mut test: impl FnMut(i32, V3, f32) -> bool, mut visit: impl FnMut(i32, V3, V3, V3)) {
        for (i, l) in m.limbs.iter().enumerate().filter(|(_, l)| flexible(m, l)) {
            let i = i as i32;
            let f = branches.frame(pose, i);
            if let Some(s) = self.spray(l.uid) {
                if !test(i, f.point(l.a), s.radius * 1.1) { continue; }
                for t in self.faces_of(s) { let [a, b, c] = t.at.map(|k| f.point(self.posed(k))); visit(i, a, b, c); }
            } else {
                for t in skin(m, l).chunks_exact(3) { visit(i, f.point(t[0].pos()), f.point(t[1].pos()), f.point(t[2].pos())); }
            }
        }
    }
    pub(crate) fn vertex_count(&self, m:&Mesh, branches:&BranchStrain) -> usize {
        if m.limbs.is_empty() || (self.sprays.is_empty() && branches.bends.is_empty()) { return m.v.len(); }
        m.limbs.iter().map(|l| l.count as usize).sum()
    }
    pub fn submit(&self, g: &mut Mesh, m: &Mesh, pose: &Frame, branches: Option<&BranchStrain>) {
        if m.limbs.is_empty() || (self.sprays.is_empty() && branches.is_none_or(|b| b.bends.is_empty())) {
            shaping::rigid(g, m, pose);
            return;
        }
        for (i, l) in m.limbs.iter().enumerate() {
            let fibre = branches.map_or(*pose, |b| b.frame(pose, i as i32));
            match self.bound(l).filter(|_| l.role == TreeRole::Foliage) {
                Some(s) => self.apply(g, m, l, true, s, &fibre),
                None => shaping::rigid_slice(g, skin(m, l), &fibre),
            }
        }
    }
    pub fn capture(&self, uid: u32) -> FoliageSeam {
        let values = self.spray(uid).map_or(vec![], |s| self.faces_of(s).iter().flat_map(|f| f.at).map(|i| self.points[i as usize]).collect());
        FoliageSeam { uid, values }
    }
    pub fn restore(&mut self, state: &FoliageSeam) {
        let Some(&s) = self.spray(state.uid) else { return };
        if state.values.len() != 3 * (s.last_face - s.face) { return; }
        for (f, v) in self.faces[s.face..s.last_face].iter().zip(state.values.chunks_exact(3)) {
            for (i, v) in f.at.iter().zip(v) { self.points[*i as usize] = *v; }
        }
    }
    /// One leaf in its present bend, in the material frame.
    pub fn portion(&self, m: &Mesh, limb: i32) -> Mesh {
        let mut part = Mesh::default();
        let Some(l) = m.limbs.get(limb as usize) else { return part };
        if l.role != TreeRole::Foliage || l.first as usize + l.count as usize > m.v.len() { return part; }
        match self.bound(l) {
            Some(s) => self.apply(&mut part, m, l, false, s, &Frame::default()),
            None => part.v.extend_from_slice(skin(m, l)),
        }
        part
    }
    /// `breeze` is the wind clock of a standing plant. A loose body has none.
    #[allow(clippy::too_many_arguments)]
    pub fn step<W: TimberWorld + ?Sized>(&mut self, world: &W, m: &Mesh, body: &Frame, motion: &mut TimberDynamics,
                                                dt: f32, settled: bool, breeze: Option<f32>) {
        let _leaves = crate::profile::Phase::Leaves.begin();
        self.torn = -1;
        (self.overload, self.joint_lift) = (0., 0.);
        (self.tear_point, self.tear_impulse) = (V3::ZERO, V3::ZERO);
        if self.sprays.is_empty() || !(dt > 0.) || !dt.is_finite() || self.nodes.len() != self.points.len() { return; }
        // Each spray meets the wood as the sprays before it left it. Solving
        // them all against one motion would brake a fast crown too hard.
        thread_local! {
            static SCRATCH: std::cell::RefCell<(Vec<Work>,Vec<V3>)> = const { std::cell::RefCell::new((vec![],vec![])) };
        }
        let (mut work, mut bent) = SCRATCH.take();
        // Drag and impact can remove kinetic energy from the moving trunk.
        // Once a support is quiet, static friction takes the remaining load.
        let loose = breeze.is_none() && !settled && motion.fitted();
        for s in &self.sprays {
            let Some(l) = m.limbs.get(s.limb as usize).filter(|l| l.uid == s.uid) else { continue };
            let course = Course { world, body, motion: &*motion, dt: min(dt, 0.05), settled, breeze };
            let r = course.solve(l, s, &self.nodes[s.first..s.end], &self.edges[s.edge..s.last_edge], &self.faces[s.face..s.last_face],
                &mut self.points[s.first..s.end], &mut work, &mut bent);
            self.joint_lift = max(self.joint_lift, r.lift);
            if r.demand > self.overload {
                (self.overload, self.tear_point, self.tear_impulse) = (r.demand, r.at, r.impulse);
                if r.demand > 1. { self.torn = s.limb; }
            }
            if loose && motion.quiet == 0. && length_squared(r.total) > 1.0e-15 { motion.resist_branch(body, s.limb, r.at, r.total); }
        }
        SCRATCH.set((work,bent));
    }
}
impl<W: TimberWorld + ?Sized> Course<'_, W> {
    #[allow(clippy::too_many_arguments)]
    fn solve(&self, l: &TreeLimb, s: &Spray, nodes: &[Node], edges: &[Edge], faces: &[Face], points: &mut [FoliagePoint],
             work: &mut Vec<Work>, bent: &mut Vec<V3>) -> Reaction {
        let &Course { world, body, motion, dt, settled, breeze } = self;
        let local = BranchStrain::local;
        let pose = motion.branches.frame(body, s.limb);
        let up = local(&pose, Y);
        let root = pose.point(l.a);
        let radius = s.radius * 1.08;
        let rock = near_stone(world, root, radius);
        let ground = world.ground(root.x, root.z);
        let mut result = Reaction::default();
        // A coherent patch shares the fitted pressure normals. Any changed
        // vertex restores the deformed triangles before integrating forces.
        use crate::adaptive::{level,Level};
        let touching = rock || root.y - ground < radius * 1.85 + 0.025;
        let coherent = !crate::scheduler::config().reference && !touching
            && points.iter().all(|p| p.shift==V3::ZERO);
        let detail = level(false,false,(!touching).then_some(root.y-ground),
            if coherent { 0. } else { radius.max(0.001) });

        // At a junction the woody and leaf solvers share one material
        // point. A small ridge between two bark rings can touch that
        // point directly. Correct the parent body, leaving the bond intact.
        if breeze.is_none() && (rock || root.y < ground) {
            result.lift = (if rock { wood_support(world, root.x, root.z) } else { ground }) - root.y;
        }
        // The same maximum slope envelope as woody contact, applied
        // per vertex. Always recheck the settled pose on exact soil.
        let close = |q: V3| settled || q.y <= ground + 0.031 + 1.48 * distance(q.xz(), root.xz()) || (rock && near_stone(world, q, 0.003));
        // The parent limb moves the whole spray as one rigid frame.
        let drift = local(&pose, motion.branch_velocity(body, s.limb, root));
        let spin = local(&pose, motion.omega + body.direction(motion.branches.axis_rate(s.limb)));
        let index = |f: &Face| f.at.map(|i| i as usize - s.first);
        bent.clear();
        bent.extend(nodes.iter().zip(&*points).map(|(n, p)| n.rest + p.shift));
        work.clear();
        work.extend(points.iter().zip(&*bent).map(|(p, &x)| Work { before: p.shift, velocity: drift + cross(spin, x - l.a) + p.velocity, ..Default::default() }));
        // Quadratic pressure integrated over the deformed triangle normals.
        // Overlapping sprays share the available projected area.
        let shielding = 0.5 * 1.225 * 0.61 * min(0.65, 1.2 * sq(radius) / max(0.0001, s.area)) / 3.;
        let mut air = V3::ZERO;
        for f in faces {
            let at = index(f);
            let n = if detail==Level::Aggregate { f.normal } else {
                let [a,b,c]=at.map(|i|bent[i]);
                unit(cross(b-a,c-a))
            };
            let speed = dot(n, work[at[0]].velocity + work[at[1]].velocity + work[at[2]].velocity) * (1. / 3.);
            let force = n * (-speed * speed.abs() * f.area * shielding);
            for i in at { work[i].force += force; }
            air += force;
        }
        air *= 3.;
        // Implicit spring-damper integration. Shorter veins meet more
        // resistance and a flexible tip responds to less pressure.
        for (((n, p), w), x) in nodes.iter().zip(&mut *points).zip(&*work).zip(&mut *bent) {
            if n.length == 0. { *x = n.rest; continue; }
            let rate = n.frequency * dt;
            let mut push = w.force * (dt / max(1.0e-7, n.mass));
            let (strength, bound) = (length_squared(push), length_squared(w.velocity));
            if strength > bound { push *= (bound / strength).sqrt(); }
            let target = breeze.map_or(V3::ZERO, |t| local(&pose, FoliageContact::sway(pose.point(n.rest), n.flex, t)));
            let velocity = (p.velocity + push - (p.shift - target) * (n.frequency * rate)) / (1. + 1.23 * rate + sq(rate));
            *x = n.rest + p.shift + velocity * dt;
        }
        FoliageContact::constrain(edges, nodes, bent, l.a);

        let (mut impulse, mut moment, mut center) = (V3::ZERO, V3::ZERO, V3::ZERO);
        let mut total = 0f32;
        if touching {
            for ((n, w), x) in nodes.iter().zip(&*work).zip(&mut *bent) {
                if n.length == 0. { continue; }
                let q = pose.point(*x);
                if !close(q) { continue; }
                let mut normal = Y;
                let lift = wood_support_n(world, q.x, q.z, &mut normal) + 0.002 - q.y;
                if lift <= 0. { continue; }
                // Transfer the encountered part of the spray's momentum
                // through the joint. The material point can slide along
                // the surface but loses normal speed against the facet.
                let velocity = pose.direction(w.velocity);
                let along = dot(velocity, normal);
                let inward = max(0., -along);
                let slip = velocity - normal * along;
                let friction = slip * min(0.73, 0.54 * inward / max(0.0001, length(slip)));
                *x += up * lift - local(&pose, friction) * dt;
                let impact = (normal * inward - friction) * n.mass;
                let j = length(impact);
                impulse += impact;
                moment += cross(q - root, impact);
                center += q * j;
                total += j;
            }
            if total > 0. { FoliageContact::constrain(edges, nodes, bent, l.a); }
            // A stone can pass between the corners of a broad leaf. Test
            // the clipped triangle itself against the visible rock faces.
            for (w, &x) in work.iter_mut().zip(&*bent) { w.at = pose.point(x); }
            if rock && let Some(stones) = world.stone_contact() {
                for f in faces {
                    let mut hit = StoneOverlap::default();
                    let at = index(f);
                    let [a, b, c] = at.map(|i| work[i].at);
                    stones.intersect(world, a, b, c, &mut hit);
                    if hit.normal.y <= 0. || hit.gap >= 0. { continue; }
                    let lift = 0.001 - hit.gap / hit.normal.y;
                    for i in at.into_iter().filter(|&i| nodes[i].length != 0.) {
                        work[i].at.y += lift;
                        bent[i] += up * lift;
                    }
                }
            }
            if total > 0. {
                for ((n, w), x) in nodes.iter().zip(&*work).zip(&mut *bent) {
                    let q = w.at;
                    if n.length == 0. || !close(q) { continue; }
                    let lift = wood_support(world, q.x, q.z) + 0.002 - q.y;
                    if lift > 0. { *x += up * lift; }
                }
            }
        }
        for (((n, p), w), &x) in nodes.iter().zip(points).zip(&*work).zip(&*bent) {
            p.shift = x - n.rest;
            let v = (p.shift - w.before) / dt;
            let speed = length(v);
            p.velocity = if settled { V3::ZERO } else if speed > 27. { v * (27. / speed) } else { v };
        }
        if total > 0. && l.milligrams() > 0 {
            // Flexible tissue arrests the incident momentum over a finite
            // crush distance, avoiding frame-rate-dependent failure peaks.
            let incoming = total / max(0.0001, l.kilograms());
            result.demand = load(moment, impulse, dt + 0.029 * s.radius / max(1., incoming), s.neck);
        }
        result.impulse = impulse;
        result.at = if total > 0. { center / total } else { root };
        result.total = pose.direction(air) * dt + impulse;
        result
    }
}
