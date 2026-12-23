//! One cancellable, disposable computation per settled strike. The renderer
//! only ever reads the latest complete batch of surface marks.
use crate::error::FastMap;
use crate::shaping::shaping::Frame;
use crate::voronoi::Footprint;
use crate::world::*;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

const DWELL: f32 = 0.12;
const SLICE: Duration = Duration::from_micros(220);
const REST: Duration = Duration::from_millis(14);
const TOTAL: Duration = Duration::from_millis(8);
const MAX_SLICES: usize = 32;
const MAX_CELLS: usize = 512;
const MAX_TRIANGLES: usize = 768;
const MAX_RIM: usize = 96;
const MAX_STONE_VERTICES: usize = 1536;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Forecast {
    pub paths: usize,
    pub remaining: f32,
    pub spent: f32,
    pub depth: f32,
    pub release: bool,
}
type Mail = Mutex<Option<(Vec<Vertex>, usize, usize, u64, Option<Forecast>)>>;
type Task = Box<dyn FnOnce(&mut Progress) + Send>;

#[derive(Default, Debug)]
pub(crate) struct Preview {
    mail: Option<Arc<Mail>>,
    dwell: f32,
    attempted: bool,
    ink: Vec<Vertex>,
    dirty: bool,
    pub(crate) forecast: Option<Forecast>,
    pub(crate) metrics: (usize, usize, u64),
    pub(crate) cancelled: usize,
}

impl Preview {
    pub fn clear(&mut self) {
        // Dropping the only strong reference also cancels a running job.
        if self.mail.is_some() {
            self.cancelled += 1;
        }
        self.forecast = None;
        self.metrics = Default::default();
        self.mail = None;
        self.dwell = 0.;
        self.attempted = false;
        self.dirty = !self.ink.is_empty();
        self.ink.clear();
    }
    pub fn advance(&mut self, w: &World, estimate: &ImpactEstimate, dt: f32) {
        if !estimate.contact.valid() || w.actions.hit {
            self.clear();
            return;
        }
        if !self.attempted && w.actions.swing == 0. {
            self.dwell += dt.clamp(0., 0.05);
            if self.dwell < DWELL {
                return;
            }
            self.attempted = true;
            let job = if w.tool.equipped { scoop(w, estimate) } else { snapshot(w, &estimate.contact) };
            let Some(job) = job else { return };
            let mail = Arc::new(Mail::default());
            let out = Arc::downgrade(&mail);
            if crate::scheduler::try_background(move || {
                if out.strong_count() == 0 {
                    return;
                }
                let mut progress = Progress::new(out);
                job(&mut progress);
                progress.publish();
            })
            .is_some()
            {
                self.mail = Some(mail);
            } else {
                self.attempted = false;
            }
        }
        if let Some(mail) = &self.mail {
            // The job owns the only Weak. Check completion before taking
            // the slot, so even its very last update cannot race this poll.
            let finished = Arc::weak_count(mail) == 0;
            let Ok(mut slot) = mail.try_lock() else { return };
            if let Some((ink, cells, slices, us, forecast)) = slot.take() {
                self.forecast = forecast;
                self.metrics = (cells, slices, us);
                self.ink = ink;
                self.dirty = true;
            }
            drop(slot);
            if finished {
                self.mail = None;
            }
        }
    }
    pub fn pending(&self) -> bool {
        self.mail.is_some()
    }
    pub fn changed(&self) -> bool {
        self.dirty
    }
    pub fn draw(&mut self, m: &mut Mesh) -> bool {
        self.dirty = false;
        m.v.extend_from_slice(&self.ink);
        !self.ink.is_empty()
    }
}

type Corner = [i32; 3];
fn corner(p: V3) -> Corner {
    [p.x, p.y, p.z].map(|x| (x * 10000.).round() as i32)
}

/// Processor time used by this thread. Time in which the system ran
/// something else is not work and does not count against a budget.
fn worked() -> Duration {
    unsafe extern "C" { fn clock_gettime_nsec_np(clock: u32) -> u64; }
    const THREAD: u32 = 16;
    // SAFETY: Takes a plain clock number and has no other effect.
    Duration::from_nanos(unsafe { clock_gettime_nsec_np(THREAD) })
}
/// Only the old exterior of released cells is visible. Cancel shared edges
/// in material space so the dashed boundary follows the predicted cut.
struct Progress {
    mail: Weak<Mail>,
    forecast: Option<Forecast>,
    patch: Mesh,
    rim: FastMap<(Corner, Corner), (V3, V3)>,
    sent: usize,
    triangles: usize,
    start: Instant,
    began: Duration,
    spent: Duration,
    cells: usize,
    slices: usize,
}
impl Progress {
    fn new(mail: Weak<Mail>) -> Self {
        Self {
            mail,
            forecast: None,
            patch: Mesh::default(),
            rim: FastMap::default(),
            sent: 0,
            triangles: 0,
            start: Instant::now(),
            began: worked(),
            spent: Duration::ZERO,
            cells: 0,
            slices: 0,
        }
    }
    fn triangle(&mut self, p: [V3; 3], normal: V3) {
        self.mark(p, normal, true);
    }
    fn mark(&mut self, p: [V3; 3], normal: V3, released: bool) {
        if self.triangles >= MAX_TRIANGLES {
            return;
        }
        let [a, b, c] = p;
        if length_squared(cross(b - a, c - a)) < 1e-18 {
            return;
        }
        let offset = normal * 0.00065;
        self.triangles += 1;
        if released {
            self.patch.tri_n(a + offset, b + offset, c + offset, 0xffffff, RELEASE_PATCH, normal);
        }
        for (u, v) in [(a, b), (b, c), (c, a)] {
            let (x, y) = (corner(u), corner(v));
            if x == y {
                continue;
            }
            let key = if x < y { (x, y) } else { (y, x) };
            if self.rim.remove(&key).is_none() {
                self.rim.insert(key, (u + offset, v + offset));
            }
        }
    }
    fn publish(&mut self) {
        if self.sent == self.triangles {
            return;
        }
        let Some(mail) = self.mail.upgrade() else { return };
        let mut view = Mesh { v: self.patch.v.clone(), ..Default::default() };
        for &(a, b) in self.rim.values().filter(|(a, b)| distance_squared(*a, *b) > 0.00065f32.powi(2)).take(MAX_RIM) {
            view.rod(a, blend(a, b, 0.65), 0.00055, 0.00055, 3, 0xffffff, DAMAGE_LINE);
        }
        if let Ok(mut slot) = mail.lock() {
            self.sent = self.triangles;
            *slot = Some((view.v, self.cells, self.slices + 1, (self.spent + self.used()).as_micros() as u64, self.forecast));
        }
    }
    fn used(&self) -> Duration {
        worked().saturating_sub(self.began)
    }
    /// Cooperative wall-clock slices, a budget of real work, and independent topology/output caps.
    /// Never sleep on the simulation thread. Late slices earn no extra credit.
    fn checkpoint(&mut self, cell: bool) -> bool {
        self.cells += cell as usize;
        if self.cells >= MAX_CELLS || self.triangles >= MAX_TRIANGLES || self.mail.strong_count() == 0 {
            return false;
        }
        if self.spent >= TOTAL {
            return false;
        }
        if self.start.elapsed() < SLICE && !(cell && self.cells.is_multiple_of(24)) {
            return true;
        }
        self.next_slice()
    }
    fn next_slice(&mut self) -> bool {
        self.publish();
        self.spent += self.used();
        self.slices += 1;
        if self.spent >= TOTAL || self.slices >= MAX_SLICES {
            return false;
        }
        std::thread::sleep(REST);
        self.start = Instant::now();
        self.began = worked();
        self.mail.strong_count() > 0
    }
}

/// A whole, freed piece keeps its fitted pose. Start at the struck face
/// so even a large assembly shows useful information in the first slice.
fn release(obj: ArtifactRef, pose: Frame, first: usize) -> Task {
    Box::new(move |out| {
        let n = obj.shape.v.len() / 3;
        for i in 0..n.min(MAX_CELLS) {
            let start = ((first / 3 + i) % n) * 3;
            let p = [0, 1, 2].map(|k| pose.point(obj.shape.v[start + k].pos()));
            out.triangle(p, face(p[0], p[1], p[2]));
            if !out.checkpoint(true) {
                break;
            }
        }
    })
}

fn snapshot(w: &World, hit: &WoodImpact) -> Option<Task> {
    if hit.contacts.len() > 4096 {
        return None;
    }
    let a = &w.actions;
    let mut h = hit.clone();
    if w.body.active {
        let grip = w.body.grip(1);
        h.energy *= sq(grip);
        h.momentum *= grip;
    }
    if a.motion != Motion::Standard {
        h.stone = !a.edge.hard;
        h.energy *= 0.95;
    }
    let load = EdgeContact::new(&a.edge, &h, a.held);
    match h.surface {
        Impact::Rock if h.material == STONE => return rock(w, &h, load),
        Impact::Fragment => {
            let debris = &w.forest.debris;
            let index = h.source as usize;
            let c = debris.chips.get(index)?;
            if w.stone_damage.rocks.len() > 1024 || c.fracture.bonds.len() > 1024 {
                return None;
            }
            let r = w.stone_damage.rocks.iter().find(|r| r.source == c.origin)?;
            let slab = crate::fracture::Slab::new(c, r, debris.slab_center(index)?, &h, load.area)?;
            let pose = c.pose;
            let stride = (c.shape.v.len() / 3).div_ceil(MAX_CELLS - crate::fracture::SLAB_SAMPLES).max(1);
            let surface: Vec<_> = c.shape.v.chunks_exact(3).step_by(stride).map(|t| [0, 1, 2].map(|i| t[i].pos())).collect();
            return Some(Box::new(move |out| {
                let Some((_, res)) = slab.solve() else { return };
                out.cells += crate::fracture::SLAB_SAMPLES;
                if !res.failed {
                    return;
                }
                for tri in surface {
                    let [a, b, c] = tri.map(|p| pose.point(p));
                    out.triangle([a, b, c], face(a, b, c));
                    if !out.checkpoint(true) {
                        break;
                    }
                }
            }));
        }
        Impact::Source => {
            let at = w.survival.contact(h.source, h.face);
            let obj = at.object.as_ref()?;
            if (obj.item != Item::Stone || obj.matter.iron > 0 || obj.matter.slag > 0)
                && (obj.shape.tree_id == 0 || cells::kind(obj) != cells::Kind::Wood)
                && (!obj.mounts.is_empty() || cells::kind(obj) != cells::Kind::Mixed)
            {
                h.face -= at.first;
                if obj.shape.v.len() > MAX_STONE_VERTICES {
                    return None;
                }
                let (obj, pose) = (obj.clone(), at.pose);
                return Some(Box::new(move |out| {
                    if let Some(response) = crate::fracture::strike(&obj, pose, &h, load.area)
                        && response.pieces.len() > 1
                        && out.checkpoint(false)
                    {
                        for (piece, pose) in response.pieces {
                            release(piece, pose, 0)(out);
                            if !out.checkpoint(false) {
                                break;
                            }
                        }
                    }
                }));
            }
            if obj.item == Item::Stone {
                let (work, freed, joules) = Actions::stone_load(w, &load, &at, obj);
                let (obj, pose) = (obj.clone(), at.pose);
                // Prioritise the local chip when a strike can both fracture
                // and toss a loose stone. Otherwise show what will move.
                if freed || joules <= 0.00001 || (obj.matter.iron != 0 && obj.matter.temperature >= 640.) {
                    return (freed || (!at.embedded && work > 0.018)).then(|| release(obj, pose, (h.face - at.first) as usize));
                }
                let local = h.local(&pose);
                let aim = mineral::Fracture::aim(local.point, local.normal, unit(local.motion), load.driver);
                return Some(Box::new(move |out| {
                    let state = obj.mineral_state.as_deref();
                    let m = state.map_or(&obj.shape, |s| &s.original);
                    if m.v.len() > MAX_STONE_VERTICES {
                        return;
                    }
                    let Some(mut r) = mineral::source(m, m.v.len(), 0, obj.seed as i32, Some(&obj)) else {
                        return;
                    };
                    if r.original.v.len() != m.v.len() || r.count() > 2000000 {
                        return;
                    }
                    if let Some(s) = state {
                        if s.removed.len() > 16384 || s.cracks.len() > 1024 {
                            return;
                        }
                        r.removed.clone_from(&s.removed);
                        r.wear.clone_from(&s.cracks);
                    }
                    mineral_cut(out, r, aim, pose, joules);
                }));
            }
            if obj.shape.tree_id == 0 {
                return (load.normal > 0.1).then(|| release(obj.clone(), at.pose, (h.face - at.first) as usize));
            }
            a.edge.load_wood(&mut h);
            h.face -= at.first;
            return timber(&obj.shape, h, at.pose);
        }
        _ => {}
    }
    if h.material != STONE {
        a.edge.load_wood(&mut h);
    }
    match h.surface {
        Impact::Tree if h.tree >= 0 => {
            let t = w.forest.trees.get(h.tree as usize)?;
            if t.falling() {
                return None;
            }
            timber(&t.shape, h, Frame::default())
        }
        Impact::Tree => {
            let b = w.forest.wood.get(h.body as usize)?;
            if !b.resting {
                return None;
            }
            let limb = wood::selected_limb(&b.shape, h.face);
            if limb < 0 {
                return None;
            }
            timber(&b.shape, h, b.motion.branches.frame(&b.pose, limb))
        }
        Impact::House => {
            let member = w.housing.member_at(h.face)?;
            if member.house < 0 {
                let joint = w.housing.structure.nodes.get(member.slot as usize)?;
                if joint.article().milligrams() > 0 && joint.article().shape.v.len() <= MAX_STONE_VERTICES {
                    let joint = joint.clone();
                    h.face -= member.first;
                    return Some(Box::new(move |out| {
                        let mut energy = h.energy;
                        if let Some((_, response)) = crate::fracture::fitted(&joint, &h) {
                            energy = (energy - response.spent).max(0.);
                            if response.pieces.len() > 1 {
                                for (piece, pose) in response.pieces {
                                    if !out.checkpoint(false) {
                                        break;
                                    }
                                    release(piece, pose, 0)(out)
                                }
                                return;
                            }
                        }
                        if joint.load + joint.damage_after(h.point, energy) > joint.capacity {
                            release(joint.article().clone(), work::opened(&joint), h.face as usize)(out);
                        }
                    }));
                }
                let damage = joint.damage_after(h.point, h.energy);
                return (joint.load + damage > joint.capacity)
                    .then(|| release(joint.article().clone(), member.pose, (h.face - member.first) as usize));
            }
            let house = w.housing.houses.get(member.house as usize)?;
            let article = house.plan.stock.get(member.slot as usize)?.iter().find(|a| a.id == member.id)?;
            h.face -= member.first;
            timber(&article.shape, h, member.pose)
        }
        _ => None,
    }
}

fn rock(w: &World, h: &WoodImpact, load: EdgeContact) -> Option<Task> {
    let k = h.face as usize;
    let v = w.props.v.get(k..k + 3)?;
    let offset = Y * stone_offset(w, v[0].attrs >> 16);
    let pose = Frame { origin: offset, ..Frame::default() };
    let (a, b, c) = (v[0].pos(), v[1].pos(), v[2].pos());
    let p = h.point - offset;
    let strike = StoneStrike { face: h.face, point: h.point, motion: h.motion, energy: h.energy, area: load.area, driver: load.driver };
    let (aim, normal, pressure, share) = strike.contact(p, mineral::closest_point(p, a, b, c), face(a, b, c))?;
    if w.stone_damage.rocks.len() > 1024 {
        return None;
    }
    if let Some(r) = w.stone_damage.rocks.iter().find(|r| r.owns(h.face)) {
        // Exclude visual meshes, old cavity geometry and unrelated rocks.
        if r.front.is_some() || r.fracture.bonds.len() > 1024 {
            return None;
        }
        if r.faces.len() > MAX_STONE_VERTICES / 3 || r.grid.pages.len() > 128 {
            return None;
        }
        let local = r.removed.len() <= 16384 && r.wear.len() <= 1024;
        let r = r.preview_copy(local);
        return Some(Box::new(move |out| {
            if section(out, &r, aim, normal, load.area, pose) {
                return;
            }
            if !local {
                return;
            }
            let energy = StoneStrike::work(normal, pressure, share, r.hardness);
            mineral_cut(out, r, aim, pose, energy);
        }));
    }
    let mut first = k;
    let mut end = k + 3;
    let vertices = &w.props.v;
    while first >= 3 && k - first < MAX_STONE_VERTICES / 2 && vertices[first - 3].attrs == v[0].attrs {
        first -= 3;
    }
    while end + 3 <= vertices.len() && end - k < MAX_STONE_VERTICES / 2 && vertices[end].attrs == v[0].attrs {
        end += 3;
    }
    let m = Mesh { v: vertices[first..end].to_vec(), ..Default::default() };
    let scene = w.base.scene;
    Some(Box::new(move |out| {
        let Some(r) = mineral::source_at(&m, m.v.len(), (k - first) as i32, scene, None, first) else { return };
        if section(out, &r, aim, normal, load.area, pose) {
            return;
        }
        let energy = StoneStrike::work(normal, pressure, share, r.hardness);
        mineral_cut(out, r, aim, pose, energy);
    }))
}
/// Outline a large section which this blow would open or extend. True if
/// the blow works on such a section, even if time ran out while drawing.
fn section(out: &mut Progress, r: &StoneRock, aim: mineral::Aim, normal: f32, area: f32, pose: Frame) -> bool {
    let Some(est) = crate::cleavage::estimate(r, aim, normal, area, || out.checkpoint(false)) else { return false };
    if est.work <= 0. && !est.result.failed {
        return false;
    }
    let s = est.section;
    use crate::cleavage::N;
    let center = pose.point(s.center);
    out.forecast = Some(Forecast {
        paths: est.result.paths,
        remaining: est.result.remaining,
        spent: est.work,
        depth: s.depth.iter().sum::<f32>() / N as f32,
        release: est.result.failed,
    });
    let mut rim = [V3::ZERO; N];
    for (i, p) in rim.iter_mut().enumerate() {
        *p = pose.point(surface(r, s.edge(i), s.normal, s.depth[i]));
        if !out.checkpoint(false) {
            return true;
        }
    }
    let sector = |i: usize| [center, rim[i], rim[(i + 1) % N]];
    for i in 0..N {
        out.mark(sector(i), s.normal, false)
    }
    if est.result.failed && out.next_slice() {
        // Leave the full outline while the fill catches up.
        for i in 0..N {
            let [a, b, c] = sector(i);
            let d = s.normal * 0.00065;
            out.patch.tri_n(a + d, b + d, c + d, 0xffffff, RELEASE_PATCH, s.normal);
            out.triangles += 1;
            if !out.checkpoint(true) || ((i + 1) % 8 == 0 && i + 1 < N && !out.next_slice()) {
                return true;
            }
        }
    }
    true
}
/// Follow a change of facet across the scored patch. Test only the
/// bounded source hull, in lattice units, and reject the far side.
fn surface(r: &StoneRock, p: V3, n: V3, depth: f32) -> V3 {
    let g = &r.grid;
    let q = g.local(p) / g.pitch;
    let ray = g.local(g.frame.origin + n);
    let mut best = 0.;
    let mut limit = (depth + g.pitch) / g.pitch;
    for f in &r.faces {
        let normal = cross(f.b - f.a, f.c - f.a);
        let divisor = dot(ray, normal);
        if divisor.abs() < 1e-6 {
            continue;
        }
        let t = dot(f.a - q, normal) / divisor;
        if t.abs() >= limit {
            continue;
        }
        let hit = q + ray * t;
        if distance_squared(hit, mineral::closest_point(hit, f.a, f.b, f.c)) < 1e-5 {
            limit = t.abs();
            best = t
        }
    }
    p + n * (best * g.pitch)
}
fn mineral_cut(out: &mut Progress, mut r: StoneRock, aim: mineral::Aim, pose: Frame, energy: f32) {
    if energy <= 0.00001 || !out.checkpoint(false) {
        return;
    }
    let mut cut = mineral::Fracture::new(&mut r, aim);
    cut.walk::<true>(energy, |r, id, grain, released| {
        let g = &r.grid;
        let base = g.base(id);
        let mut paint = |t: [V3; 3]| {
            let p = t.map(|q| pose.point(g.world(q * g.pitch)));
            // The final grain may only crack. Outline that extension of the
            // fracture without painting it as material that will be removed.
            out.mark(p, face(p[0], p[1], p[2]), released);
        };
        mineral::exterior(r, base, |_, a, b, c| paint([a, b, c]));
        for side in 0..mineral::SIDES {
            if r.removed.binary_search(&g.find(g.step(base, side))).is_ok() {
                for &t in grain.side(side) {
                    paint(t);
                }
            }
        }
        out.checkpoint(true)
    });
}

fn timber(source: &Mesh, h: WoodImpact, pose: Frame) -> Option<Task> {
    use crate::kerf::kerf::detail::{Polygon, local, unit_cell};
    let mut limb = *source.limbs.get(wood::selected_limb(source, h.face) as usize)?;
    if limb.grams < 3
        || distance(limb.a, limb.b) < 0.034
        || limb.count > 24576
        || limb.r0.max(limb.r1) > 0.48
        || distance(limb.a, limb.b) > 32.
        || source.grids.len() > 1024
    {
        return None;
    }
    let range = limb.first as usize..(limb.first + limb.count) as usize;
    let old = source.grids.iter().find(|g| g.uid == limb.uid);
    if old.is_some_and(|g| g.ny > 8192 || g.nx > 256 || g.nz > 256) {
        return None;
    }
    let existing = old.cloned();
    limb.first = 0;
    let m = Mesh { tree_id: source.tree_id, decay: source.decay, limbs: vec![limb], v: source.v.get(range)?.to_vec(), ..Default::default() };
    Some(Box::new(move |out| {
        let h = h.local(&pose);
        let Some(grid) = existing.or_else(|| wood::try_lattice(&m, 0, || out.checkpoint(false))) else { return };
        if !out.checkpoint(false) {
            return;
        }
        // Keep only nearby bark and old notch triangles. Transform once into
        // grain coordinates, then clip them against each affected fibre.
        let mut surfaces = Vec::new();
        let center = grid.local(h.point) / grid.pitch;
        let radius = 0.2 / grid.pitch;
        for (i, t) in m.v.chunks_exact(3).enumerate() {
            if i.is_multiple_of(128) && !out.checkpoint(false) {
                return;
            }
            let p = [0, 1, 2].map(|k| local(&grid, t[k].pos()));
            let lo = vmin(p[0], vmin(p[1], p[2]));
            let hi = vmax(p[0], vmax(p[1], p[2]));
            if lo.gt(center + radius).any() || hi.lt(center - radius).any() {
                continue;
            }
            let owner = if t[0].attrs & 255 == HANDLE {
                Some(grid.address((p[0] + p[1] + p[2]) / 3. - 0.003 * face(p[0], p[1], p[2])))
            } else {
                None
            };
            surfaces.push((lo, hi, p, owner));
        }
        wood::cut_cells(&m, 0, &grid, &h, &mut wood::Result::default(), |cell| {
            let Some(id) = cell else { return out.checkpoint(false) };
            let base = unit_cell(&grid, id);
            let foot = Footprint::new(base.z as i32);
            for &(lo, hi, p, owner) in &surfaces {
                if lo.gt(base + 1.5).any() || hi.lt(base - 0.5).any() {
                    continue;
                }
                let mut poly = Polygon::of(&p);
                if let Some(k) = owner {
                    if k != id {
                        continue;
                    }
                } else {
                    poly.trim(-Y, -base.y);
                    poly.trim(Y, base.y + 1.);
                    foot.clip(&mut poly, base);
                }
                let points = poly.points();
                for j in 2..points.len() {
                    let q = [0, j - 1, j].map(|k| pose.point(grid.world(points[k] * grid.pitch)));
                    out.triangle(q, face(q[0], q[1], q[2]));
                }
            }
            out.checkpoint(true)
        });
    }))
}

/// Existing columns include excavations and fixed footings. Untouched
/// valley columns stay implicit until the blade actually enters the bed.
fn scoop(w: &World, estimate: &ImpactEstimate) -> Option<Task> {
    struct Cap {
        site: V2,
        area: f32,
        height: f32,
        left: Units,
        rim: Vec<V3>,
        painted: bool,
    }
    let mut blade =
        Shovel { width: w.tool.width, length: w.tool.length, capacity: w.tool.capacity, primitive: w.tool.primitive, ..Default::default() };
    let target = estimate.contact.point;
    let bed = &w.bed;
    blade.aim(target, estimate.along, bed.cells.get(estimate.contact.face as usize)?);
    let terrain = bed.terrain.clone();
    let (x0, x1, z0, z1) = bed.window(target.xz(), 0.42);
    let mut patch = vec![];
    for z in z0..=z1 {
        for x in x0..=x1 {
            let key = if terrain.is_some() { bed.extent.key(x, z) } else { Bed::index(x, z) };
            let slot = if terrain.is_some() { bed.addresses.find(key) } else { Some(key) };
            let site = slot.map_or_else(|| bed.extent.centre(key), |k| bed.cells[k as usize].site);
            let d = site - target.xz();
            if dot(d, estimate.along.xz()).abs() > blade.width * 0.5 + 0.055 || dot(d, blade.direction.xz()).abs() > 0.315 {
                continue;
            }
            let cap = if let Some(k) = slot {
                let c = &bed.cells[k as usize];
                if c.fixed {
                    continue;
                }
                let rim = bed.rims.of(c).iter().map(|r| up(r.p, bed.rim_height(c, r))).collect();
                Cap { site, area: c.area, height: c.elevation(), left: c.volume(), rim, painted: false }
            } else {
                Cap { site, area: sq(Bed::PITCH), height: 0., left: Units::MAX, rim: vec![], painted: false }
            };
            patch.push((key, cap));
        }
    }
    let land = bed.extent;
    Some(Box::new(move |out| {
        if let Some(t) = &terrain {
            for (_, c) in &mut patch {
                if c.rim.is_empty() {
                    c.height = t.height(c.site);
                }
                if !out.checkpoint(false) {
                    return;
                }
            }
        }
        let mut room = blade.capacity;
        for tick in 1..=100 {
            let f = (tick as f32 * Shovel::TICK - Shovel::REACH_TIME) / Shovel::SWEEP_TIME;
            if f < 0. {
                continue;
            }
            if f > 1. || room == 0 {
                break;
            }
            blade.pose = blade.cut(f);
            for (key, c) in &mut patch {
                let Some(depth) = blade.bite(c.site, c.height) else {
                    continue;
                };
                let take = (((depth * c.area) as f64 * CUBIC_METRE).round() as Units).min(room).min(c.left);
                if take == 0 {
                    continue;
                }
                if !c.painted {
                    if c.rim.is_empty()
                        && let Some(t) = &terrain
                    {
                        let base = v2(land.x(*key) as f32, land.z(*key) as f32);
                        for r in Footprint::new(land.z(*key)).rim {
                            let p = (base + r) * Bed::PITCH;
                            c.rim.push(up(p, t.height(p)));
                        }
                    }
                    for i in 0..c.rim.len() {
                        out.triangle([up(c.site, c.height), c.rim[i], c.rim[(i + 1) % c.rim.len()]], Y);
                    }
                    c.painted = true;
                }
                room -= take;
                c.left -= take;
                c.height -= (take as f64 / (CUBIC_METRE * c.area as f64)) as f32;
                if !out.checkpoint(true) {
                    return;
                }
            }
            if !out.checkpoint(false) {
                return;
            }
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_and_cancellable() {
        let mail = Arc::new(Mail::default());
        let mut p = Progress::new(Arc::downgrade(&mail));
        p.cells = MAX_CELLS - 1;
        assert!(!p.checkpoint(true));
        p.cells = 0;
        p.spent = TOTAL;
        assert!(!p.checkpoint(false));
        p.spent = Duration::ZERO;
        p.slices = MAX_SLICES - 1;
        p.start = Instant::now() - SLICE;
        assert!(!p.checkpoint(false));
        // Being held up by the system does not use up the budget.
        p.slices = 0;
        p.start = Instant::now() - TOTAL * 4;
        p.began = worked();
        assert!(p.checkpoint(false) && p.spent < TOTAL / 2);
        for _ in 0..MAX_TRIANGLES + 1 {
            p.triangle([V3::ZERO, X, Z], Y);
        }
        assert_eq!(p.patch.v.len(), MAX_TRIANGLES * 3);
        let mut pending = Progress::new(Arc::downgrade(&mail));
        drop(mail);
        assert!(!pending.checkpoint(false));
    }

    #[test]
    fn a_fitted_piece_only_lights_up_if_the_joint_would_fail() {
        let mut w = Box::new(World::new());
        let mut post = Artifact { id: 23, item: Item::Stick, diameter: 0.1, ..Default::default() };
        post.shape.block(V3::ZERO, v3(0.05, 0.5, 0.05), 0x604226, TIMBER);
        w.housing.structure.nodes.push(work::Joint { member: Some(Arc::new(post)), capacity: 100., load: 20., ..Default::default() });
        w.housing.restore_frame();
        let h = WoodImpact { surface: Impact::House, face: 0, normal: Z, motion: -Z, energy: 2., ..Default::default() };
        assert!(snapshot(&w, &h).is_none());
        let h = WoodImpact { point: Y * 0.48, ..h };
        let mail = Arc::new(Mail::default());
        let mut p = Progress::new(Arc::downgrade(&mail));
        snapshot(&w, &h).unwrap()(&mut p);
        assert_eq!(p.patch.v.len(), 36);
        assert_eq!(w.housing.structure.nodes[0].damage, 0.);
    }
}
