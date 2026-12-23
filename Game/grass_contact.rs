pub use crate::artifact::*;
pub use crate::grass_bend::*;
use crate::archive::{check, fields, Archive};
use crate::error::Res;
use crate::forest::Downwood;
use crate::meadow::Meadow;
use crate::tree_parts::TreeRole;
use crate::work_ranges::work_each;
use crate::world::World;

/// A visible triangle. The dense fracture mesh contains far more faces
/// than blades nearby. Build the basis only for actual candidates.
#[derive(Clone, Copy, Debug)]
struct Triangle { a: V3, b: V3, c: V3, velocity: V3, mass: f32, leaf: bool }
impl Triangle {
    #[inline] fn bounds(&self) -> (V3, V3) { (vmin(self.a, vmin(self.b, self.c)), vmax(self.a, vmax(self.b, self.c))) }
    #[inline] fn basis(&self) -> Face {
        let (u, v) = (self.b - self.a, self.c - self.a);
        let n = cross(u, v);
        let area2 = length_squared(n);
        Face { p: self.a, normal: unit(n), u: cross(v, n) / area2, v: cross(n, u) / area2 }
    }
}

#[derive(Clone, Copy, Debug)]
struct Face { p: V3, normal: V3, u: V3, v: V3 }
impl Face {
    /// Test the two tapered edges and midrib together. All three share
    /// the same plane and barycentric basis. Returns the fraction of the
    /// span with the side of the ribbon that touches: -1, 0 or 1.
    #[inline] fn hit(&self, a: V3, b: V3, left: V3, right: V3) -> Option<(f32, f32)> {
        let (a, b) = (a - self.p, b - self.p);
        let (da, db) = (dot(a, self.normal), dot(b, self.normal));
        let (wa, wb) = (dot(left, self.normal), dot(right, self.normal));
        if (da > wa.abs() && db > wb.abs()) || (da < -wa.abs() && db < -wb.abs()) { return None; }
        const S: V3 = v3(0., -1., 1.);
        let start = da + S * wa;
        let denominator = start - db - S * wb;
        let crossing = vabs(denominator).gt(1.0e-10);
        let t = start / crossing.select(denominator, V3::splat(1.));
        let within = crossing.and(t.ge(0.)).and(t.le(1.));
        if !within.any() { return None; }
        let coord = |axis: V3| {
            let from = dot(a, axis) + S * dot(left, axis);
            let to = dot(b, axis) + S * dot(right, axis);
            from + (to - from) * t
        };
        let (x, y) = (coord(self.u), coord(self.v));
        let t = within.and(x.ge(0.)).and(y.ge(0.)).and((x + y).le(1.)).select(t, V3::splat(2.));
        let first = reduce_min(t);
        (first <= 1.).then(|| (first, if t.x == first { 0. } else if t.y == first { -1. } else { 1. }))
    }
}
#[derive(Clone, Copy, Debug)]
struct Cell { first: u32, low: f32, high: f32 }
#[derive(Clone, Copy, Debug, PartialEq)]
struct Region { x0: i32, x1: i32, z0: i32, z1: i32 }
impl Region {
    fn bins(self, width: i32) -> impl Iterator<Item = usize> {
        (self.z0..=self.z1).flat_map(move |j| (self.x0..=self.x1).map(move |i| (i + j * width) as usize))
    }
}
#[derive(Clone, Copy, Debug)]
struct Run { low: V3, high: V3, first: u32, end: u32, region: Region }
#[derive(Clone, Copy, Debug)]
struct Touch { point: V3, normal: V3, velocity: V3, leaf: bool, mass: f32 }

/// Keep a small grid around the current body. The grid only rejects misses.
/// Each contact is an intersection with material from a visible face.
#[derive(Clone, Default, Debug)]
struct Surface {
    faces: Vec<Triangle>, runs: Vec<Run>, cells: Vec<Cell>, slots: Vec<u32>, trees: Vec<(V2, V2)>,
    low: V3, high: V3, width: i32, height: i32, scale: f32, mass: f32,
}
impl Surface {
    fn clear(&mut self, mass: f32) {
        self.faces.clear();
        self.trees.clear();
        self.low = V3::splat(f32::INFINITY);
        self.high = -self.low;
        self.mass = mass;
    }
    fn add(&mut self, a: V3, b: V3, c: V3, velocity: V3, leaf: bool) {
        let tri = Triangle { a, b, c, velocity, mass: self.mass, leaf };
        let (low, high) = tri.bounds();
        self.low = vmin(self.low, low);
        self.high = vmax(self.high, high);
        if length_squared(cross(b - a, c - a)) < 1.0e-22 { return; }
        self.faces.push(tri);
    }
    fn skin(&mut self, vertices: &[Vertex], velocity: V3, place: impl Fn(V3) -> V3) {
        for t in vertices.chunks_exact(3) { self.add(place(t[0].pos()), place(t[1].pos()), place(t[2].pos()), velocity, t[0].attrs & 255 == LEAF); }
    }
    /// Parts of a fallen tree which are near enough to the soil to reach a blade.
    fn timber(&mut self, body: &Downwood, bed: &Bed, reach: f32) {
        let (low, high, first) = (self.low, self.high, self.faces.len());
        self.low = V3::splat(f32::INFINITY);
        self.high = -self.low;
        self.mass = body.grams as f32 * 0.001;
        let shape = &body.shape;
        let clearance = |p: V3| bed.probe(p.xz()).map(|soil| p.y - soil);
        for (i, l) in shape.limbs.iter().enumerate() {
            if l.role == TreeRole::Foliage { continue; }
            let pose = body.motion.branches.frame(&body.pose, i as i32);
            let (a, b) = (pose.point(l.a), pose.point(l.b));
            let margin = max(l.r0, l.r1) + 0.5 * distance(a, b);
            if clearance((a + b) * 0.5).is_some_and(|gap| gap > margin * 1.83 + reach) { continue; }
            let velocity = body.velocity_at(i as i32, (l.a + l.b) * 0.5);
            for t in shape.v[l.first as usize..(l.first + l.count) as usize].chunks_exact(3) {
                self.add(pose.point(t[0].pos()), pose.point(t[1].pos()), pose.point(t[2].pos()), velocity, false);
            }
        }
        let mut moving = (-1, V3::ZERO);
        body.leaves.triangles(shape, &body.pose, &body.motion.branches,
            |_, root, radius| clearance(root).is_none_or(|gap| gap < reach + radius * 1.83),
            |limb, a, b, c| {
                if moving.0 != limb { moving = (limb, body.velocity_at(limb, shape.limbs[limb as usize].a)); }
                self.add(a, b, c, moving.1, true);
            });
        if self.faces.len() != first { self.trees.push((self.low.xz(), self.high.xz())); }
        self.low = vmin(low, self.low);
        self.high = vmax(high, self.high);
    }
    fn x(&self, at: f32) -> i32 { clamp(((at - self.low.x) * self.scale) as i32, 0, self.width - 1) }
    fn z(&self, at: f32) -> i32 { clamp(((at - self.low.z) * self.scale) as i32, 0, self.height - 1) }
    fn region(&self, low: V3, high: V3) -> Region {
        Region { x0: self.x(low.x), x1: self.x(high.x), z0: self.z(low.z), z1: self.z(high.z) }
    }
    /// Thousands of tiny fracture faces can share a single bin. A run
    /// has exactly the same bin membership as each of its faces, so a
    /// blade can reject the entire span without changing contact order.
    fn group(&mut self) {
        self.runs.clear();
        const BLOCK: usize = 24;
        for (index, chunk) in self.faces.chunks(BLOCK).enumerate() {
            let first = (index * BLOCK) as u32;
            let (mut low, mut high) = chunk[0].bounds();
            for f in &chunk[1..] {
                let (lo, hi) = f.bounds();
                low = vmin(low, lo);
                high = vmax(high, hi);
            }
            let region = self.region(low, high);
            if region.x0 == region.x1 && region.z0 == region.z1 {
                self.runs.push(Run { low, high, first, end: first + chunk.len() as u32, region });
                continue;
            }
            for (k, f) in chunk.iter().enumerate() {
                let (low, high) = f.bounds();
                let region = self.region(low, high);
                if let Some(r) = self.runs.last_mut().filter(|r| r.region == region && r.end - r.first < BLOCK as u32) {
                    r.low = vmin(r.low, low);
                    r.high = vmax(r.high, high);
                    r.end += 1;
                } else {
                    let first = first + k as u32;
                    self.runs.push(Run { low, high, first, end: first + 1, region });
                }
            }
        }
    }
    fn grid(&mut self) {
        let span = self.high - self.low;
        self.scale = min(5., 100. / (0.1 + max(span.x, span.z)));
        self.width = 1 + (span.x * self.scale) as i32;
        self.height = 1 + (span.z * self.scale) as i32;
        self.group();
        let mut cells = std::mem::take(&mut self.cells);
        cells.clear();
        cells.resize((self.width * self.height) as usize + 1, Cell { first: 0, low: f32::INFINITY, high: f32::NEG_INFINITY });
        for f in &self.runs { for i in f.region.bins(self.width) {
            let c = &mut cells[i];
            c.first += 1;
            c.low = min(c.low, f.low.y);
            c.high = max(c.high, f.high.y);
        } }
        let mut end = 0;
        for c in &mut cells { end += c.first; c.first = end; }
        self.slots.clear();
        self.slots.resize(end as usize, 0);
        for (k, f) in self.runs.iter().enumerate() { for i in f.region.bins(self.width) {
            cells[i].first -= 1;
            self.slots[cells[i].first as usize] = k as u32;
        } }
        self.cells = cells;
    }
    /// The contact nearest to the root. `seen` holds the last query per run.
    fn scan(&self, r: &GrassRibbon, retained: f32, query: i32, seen: &mut [i32]) -> Option<Touch> {
        let n = ((retained * 3.).ceil() as usize).min(3);
        let (mut p, mut w) = (r.p, r.edge);
        p[n] = r.at(retained);
        w[n] = r.width(retained);
        let (mut spans, mut lo, mut hi) = ([(V3::ZERO, V3::ZERO); 3], p[0] - vabs(w[0]), p[0] + vabs(w[0]));
        for k in 0..n {
            let (a, b) = (vabs(w[k]), vabs(w[k + 1]));
            spans[k] = (vmin(p[k] - a, p[k + 1] - b), vmax(p[k] + a, p[k + 1] + b));
            lo = vmin(lo, spans[k].0);
            hi = vmax(hi, spans[k].1);
        }
        if lo.gt(self.high).any() || hi.lt(self.low).any() { return None; }
        let mut found: Option<Touch> = None;
        let mut first = 2f32;
        for i in self.region(lo, hi).bins(self.width) {
            let (bin, end) = (&self.cells[i], self.cells[i + 1].first);
            if lo.y > bin.high || hi.y < bin.low { continue; }
            for &index in &self.slots[bin.first as usize..end as usize] {
                if std::mem::replace(&mut seen[index as usize], query) == query { continue; }
                let run = &self.runs[index as usize];
                if lo.gt(run.high).any() || hi.lt(run.low).any() { continue; }
                // Slots are filled back to front. Keep that same order
                // within a run when two faces touch at the same height.
                for tri in self.faces[run.first as usize..run.end as usize].iter().rev() {
                    let (low, high) = tri.bounds();
                    if lo.gt(high).any() || hi.lt(low).any() { continue; }
                    let face = tri.basis();
                    for k in 0..n {
                        if k as f32 > first * 3. { break; }
                        if spans[k].0.gt(high).any() || spans[k].1.lt(low).any() { continue; }
                        // A narrow twig may cross an edge without touching the
                        // centre of the ribbon. All samples retain their original
                        // height on this same tapered material interval.
                        let Some((t, side)) = face.hit(p[k], p[k + 1], w[k], w[k + 1]) else { continue };
                        let material = (k as f32 + t * min(1., retained * 3. - k as f32)) / 3.;
                        if material < first {
                            first = material;
                            found = Some(Touch { point: blend(p[k] + w[k] * side, p[k + 1] + w[k + 1] * side, t),
                                normal: if face.normal.y > 0. { -face.normal } else { face.normal },
                                velocity: tri.velocity, leaf: tri.leaf, mass: tri.mass });
                        }
                    }
                }
            }
        }
        found
    }
}

/// A settled body is indexed on entry or when moved. Store its identity
/// alongside the pinned blades, so recovery begins on lift even after
/// a save/load boundary. Moving bodies are sampled at every update.
#[derive(Clone, Copy, Default, Debug)]
pub struct GrassLoad { pub id: u64, origin: V3, axis: V3, size: u32, across: V3, lo: V2, hi: V2, revisit: bool }
impl GrassLoad {
    fn new(id: u64, origin: V3, axis: V3, across: V3, size: usize) -> GrassLoad {
        GrassLoad { id, origin, axis, size: size as u32, across, ..Default::default() }
    }
    fn same(&self, b: &GrassLoad) -> bool {
        self.id == b.id && self.size == b.size && self.origin == b.origin && self.axis == b.axis && self.across == b.across
    }
}
#[derive(Clone, Default, Debug)]
struct Lane { seen: Vec<i32>, bends: Vec<GrassBend>, changed: i32 }
/// Pose of the pole being dragged by the player.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Drag { id: u64, origin: V3, axis: V3, across: V3 }

/// Presses the meadow under everything that lies on it or falls through it.
#[derive(Clone, Default, Debug)]
pub struct GrassContact {
    surface: Surface,
    bins: Vec<usize>,
    work: Vec<i32>,
    lanes: Vec<Lane>,
    pub fixed: Vec<GrassLoad>,
    next: Vec<GrassLoad>,
    /// Forest and resource revisions of the last pass.
    seen: Option<(i32, i32)>,
    drag: Drag,
}
impl GrassContact {
    pub fn archive(&mut self, ar: &mut Archive) -> Res {
        fields!(ar; self.drag.id, self.drag.origin, self.drag.axis, self.drag.across);
        ar.list(&mut self.fixed, 8192, |ar, l| {
            fields!(ar; l.id, l.origin, l.axis, l.size, l.across, l.lo, l.hi, l.revisit);
            check(l.id != 0 && l.size > 0 && l.size % 3 == 0 && l.lo.le(l.hi).all())
        })?;
        if ar.reading { self.seen = None; }
        Ok(())
    }
    /// Bend every blade which the collected surface touches.
    fn apply(&mut self, m: &mut Meadow, bed: &Bed, owner: u64) {
        let GrassContact { surface, work, lanes, next, .. } = self;
        if surface.faces.is_empty() { return; }
        let (low, high) = (surface.low, surface.high);
        if owner != 0 {
            let load = next.last_mut().unwrap();
            load.lo = low.xz() - m.max_lean;
            load.hi = high.xz() + m.max_lean;
        }
        work.clear();
        m.visit_trees(low.xz(), high.xz(), &surface.trees, &mut self.bins, |root| {
            let s = &m.stems[root.id as usize];
            if s.base.y + bed.supports[s.cell as usize].x + root.bound * m.retained[root.id as usize] >= low.y { work.push(root.id); }
        });
        if work.is_empty() { return; }
        surface.grid();
        let jobs = if work.len() >= 384 && surface.faces.len() >= 128 { work.len().div_ceil(256).min(8) } else { 1 };
        if lanes.len() < jobs { lanes.resize_with(jobs, Lane::default); }
        // Workers only read the material geometry. The ordered commit
        // below preserves source order and byte-identical save files.
        let (surface, work, field) = (&*surface, &*work, &*m);
        work_each(&mut lanes[..jobs], |lane, out| {
            out.seen.clear();
            out.seen.resize(surface.runs.len(), -1);
            out.bends.clear();
            out.changed = 0;
            for &id in &work[work.len() * lane / jobs..work.len() * (lane + 1) / jobs] {
                let stem = &field.stems[id as usize];
                let rise = bed.supports[stem.cell as usize].x;
                let pose = field.pose(id);
                let mut scan = |pose, query| surface.scan(&GrassRibbon::new(stem, pose, field.clock, rise), field.retained[id as usize], query, &mut out.seen);
                let mut contact = scan(pose, id * 2);
                // A trapped blade tries to return to its free curve.
                // When that curve hits the settled trunk, keep it pinned.
                if owner != 0 && pose.bent() && contact.is_none() { contact = scan(GrassPose::default(), id * 2 + 1); }
                let Some(contact) = contact else { continue };
                let prior = field.flex.slot[id as usize];
                let mut bend = if prior >= 0 { field.flex.records[prior as usize] } else { GrassBend { id, ..Default::default() } };
                let speed = length(contact.velocity);
                let press = GrassPress {
                    direction: grass_unit(contact.velocity.xz() * 0.31 + contact.normal.xz(), grass_unit(stem.shape.xy(), v2(1., 0.))),
                    gap: max(0.005, (contact.point.y - stem.base.y - rise) * 0.84 - 0.006),
                    strength: if contact.leaf { clamp(0.39 + 0.039 * speed, 0.39, 0.81) } else { 1. },
                    severity: if contact.leaf { 0. } else { saturate(0.018 * contact.mass + 0.17 * speed) },
                    duration: 0.052,
                    owner,
                };
                out.changed += GrassBends::deform(&mut bend, bed, stem, press) as i32;
                out.bends.push(bend);
            }
        });
        for lane in &lanes[..jobs] {
            for bend in &lane.bends { *m.flex.touch(bend.id) = *bend; }
            m.flex.revision += lane.changed;
        }
    }
    /// Record a resting body. True if its contacts must be solved again.
    fn insert(&mut self, m: &mut Meadow, mut current: GrassLoad) -> bool {
        let old = self.fixed.iter().find(|l| l.id == current.id);
        let unchanged = old.filter(|old| old.same(&current));
        if let Some(old) = unchanged {
            current.lo = old.lo;
            current.hi = old.hi;
        } else if old.is_some() {
            // A carried trunk keeps its identity as it moves. Free the
            // old footprint before seating the new one, including on load.
            m.flex.release(|id| id != current.id);
        }
        self.next.push(current);
        unchanged.is_none_or(|old| old.revisit)
    }
    /// Blades grew at these places. A body resting there has to bend them.
    pub(crate) fn revisit(&mut self, grown: &[V2]) {
        let mut any = false;
        for l in &mut self.fixed {
            if !grown.iter().any(|&p| p.ge(l.lo - 0.1).all() && p.le(l.hi + 0.1).all()) { continue; }
            l.revisit = true;
            any = true;
        }
        if any { self.seen = None; }
    }
    pub fn update(m: &mut Meadow, w: &World, dt: f32) {
        if m.stems.is_empty() || !(dt > 0.) { return; }
        let mut contact = std::mem::take(&mut m.contact);
        contact.pass(m, w, dt);
        m.contact = contact;
    }
    fn pass(&mut self, m: &mut Meadow, w: &World, dt: f32) {
        let forest = &w.forest;
        let haul = &w.actions.haul;
        let drag = Drag { id: haul.id, origin: haul.pose.origin, axis: haul.pose.y, across: haul.pose.x };
        let seen = Some((forest.revision, w.survival.revision));
        if forest.active == 0 && self.seen == seen && self.drag == drag { return; }
        self.seen = seen;
        self.next.clear();
        // A broken crown can contain dozens of independently moving
        // branches. Resolve them in a shared surface grid so a given
        // plant is sampled once and carries its lowest physical contact.
        self.surface.clear(0.);
        for body in forest.wood.iter().filter(|b| b.moving()) { self.surface.timber(body, &w.bed, m.max_lean); }
        self.apply(m, &w.bed, 0);
        for body in forest.wood.iter().filter(|b| !b.moving()) {
            if !self.insert(m, GrassLoad::new(body.id, body.pose.origin, body.pose.y, body.pose.x, body.shape.v.len())) { continue; }
            self.surface.clear(0.);
            self.surface.timber(body, &w.bed, m.max_lean);
            self.apply(m, &w.bed, body.id);
        }
        // Resources are drawn in node order. Use their actual transformed
        // vertices so the cast shadow, slope and foot of each pole agree.
        let mesh = &w.survival.mesh.v;
        let mut start = 0;
        for object in w.survival.nodes.iter().flat_map(|n| &n.objects) {
            let first = start;
            start += object.shape.v.len();
            if object.item != Item::Log || start > mesh.len() || first == start { continue; }
            let skin = &mesh[first..start];
            if !self.insert(m, GrassLoad::new(object.id, skin[0].pos(), skin[skin.len() - 1].pos(), skin[1].pos(), skin.len())) { continue; }
            self.surface.clear(object.grams as f32 * 0.001);
            self.surface.skin(skin, V3::ZERO, |p| p);
            self.apply(m, &w.bed, object.id);
        }
        if let Some(log) = w.survival.inv.hauled().filter(|log| drag.id != 0 && log.id == drag.id)
            && self.insert(m, GrassLoad::new(drag.id, drag.origin, drag.axis, drag.across, log.shape.v.len())) {
            let velocity = if self.drag.id == drag.id { (drag.origin - self.drag.origin) / max(0.001, dt) } else { V3::ZERO };
            self.surface.clear(log.grams as f32 * 0.001);
            self.surface.skin(&log.shape.v, velocity, |p| haul.pose.point(p));
            self.apply(m, &w.bed, drag.id);
        }
        self.drag = drag;
        for old in &self.fixed {
            let now = self.next.iter().find(|x| x.id == old.id);
            if now.is_some_and(|x| old.same(x)) { continue; }
            if now.is_none() { m.flex.release(|id| id != old.id); }
            // A lower support can mask a second trunk. Only re-probe
            // neighboring objects when that first load is lifted.
            for rest in self.next.iter_mut().filter(|r| r.id != old.id && r.lo.le(old.hi).all() && r.hi.ge(old.lo).all()) {
                rest.revisit = true;
                self.seen = None;
            }
        }
        std::mem::swap(&mut self.fixed, &mut self.next);
    }
}
