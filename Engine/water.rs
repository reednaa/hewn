pub use crate::bed::*;
use crate::contact::ContactIndex;
use crate::mesh::TreeRole;
use crate::world::World;

#[derive(Clone, Copy, Default, Debug)]
pub struct WaterCell { pub depth: f64, pub bed: f32, pub qx: f32, pub qz: f32 }
/// A solid interval across one of the lanes of a face.
#[derive(Clone, Copy, Debug)]
struct Gate { lane: u32, bottom: f32, top: f32, member: i32 }
#[derive(Clone, Debug)]
struct Barrier { face: usize, gates: Vec<Gate> }
/// The obstructed faces. `slot` holds one more than the index of a barrier.
#[derive(Clone, Default, Debug)]
struct Barriers { slot: Vec<u32>, faces: Vec<Barrier> }
impl Barriers {
    /// A face sees a union of intervals. Separate sticks leave separate
    /// openings below and above them, even when they occupy one water cell.
    fn insert(&mut self, face: usize, mut g: Gate) {
        if self.slot[face] == 0 {
            self.faces.push(Barrier { face, gates: Vec::new() });
            self.slot[face] = self.faces.len() as u32;
        }
        let gates = &mut self.faces[self.slot[face] as usize - 1].gates;
        gates.retain(|o| {
            if o.lane != g.lane || o.member != g.member || o.top < g.bottom || o.bottom > g.top { return true; }
            g.bottom = min(g.bottom, o.bottom);
            g.top = max(g.top, o.top);
            false
        });
        let at = gates.partition_point(|o| (o.lane, o.bottom) < (g.lane, g.bottom));
        gates.insert(at, g);
    }
    /// Slice a solid triangle along each sub-face centreline. The projection
    /// spans only the actual cross-section, including diagonal members.
    fn slice(&mut self, tri: [V3; 3], member: i32) {
        const N: i32 = WaterSystem::N;
        const LANES: i32 = WaterSystem::LANES;
        let grid = |x: f32| (x + WorldSpec::HALF as f32) / WaterSystem::PITCH;
        for axis in 0..2 {
            let (u, v) = if axis == 1 { (2, 0) } else { (0, 2) };
            let (low, high) = (tri[0][v].min(tri[1][v]).min(tri[2][v]), tri[0][v].max(tri[1][v]).max(tri[2][v]));
            let lo = ((grid(low) * LANES as f32) as i32).max(0);
            let hi = ((grid(high) * LANES as f32) as i32).min(N * LANES - 1);
            for j in lo..=hi {
                let at = (j as f32 + 0.5) * WaterSystem::PITCH / LANES as f32 - WorldSpec::HALF as f32;
                let mut cuts = [V3::ZERO; 3];
                let mut used = 0;
                for (p, q) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] {
                    if (p[v] <= at) == (q[v] <= at) { continue; }
                    cuts[used] = blend(p, q, (at - p[v]) / (q[v] - p[v]));
                    used += 1;
                }
                if used != 2 { continue; }
                let (p, q) = if cuts[0][u] > cuts[1][u] { (cuts[1], cuts[0]) } else { (cuts[0], cuts[1]) };
                let (x, y) = (grid(p[u]) - 0.5, grid(q[u]) - 0.5);
                for k in (x.floor() as i32).max(0)..=(y.floor() as i32).min(N - 2) {
                    let (mut h, mut l) = (p.y, q.y);
                    if y > x + 0.00001 {
                        h = blend(p.y, q.y, saturate((k as f32 - x) / (y - x)));
                        l = blend(p.y, q.y, saturate(((k + 1) as f32 - x) / (y - x)));
                    }
                    if (h - l).abs() <= 0.00001 { continue; }
                    let id = if axis == 1 { j / LANES + N * k } else { k + N * (j / LANES) };
                    self.insert((2 * id + axis) as usize, Gate { lane: (j % LANES) as u32, bottom: min(h, l), top: max(h, l), member });
                }
            }
        }
    }
    /// Unobstructed share of a face between two levels.
    #[inline] fn opening(&self, face: usize, bottom: f32, top: f32) -> f32 {
        let slot = self.slot[face];
        if slot == 0 || top <= bottom { return 1.; }
        let (mut cut, mut lane, mut last) = (0., u32::MAX, bottom);
        for g in &self.faces[slot as usize - 1].gates {
            if g.lane != lane { lane = g.lane; last = bottom; }
            let next = min(g.top, top);
            cut += max(0., next - max(g.bottom, last));
            last = max(last, next);
        }
        saturate(1. - cut / ((top - bottom) * WaterSystem::LANES as f32))
    }
}

/// Water is conserved as volume on a fixed horizontal control mesh. One
/// signed discharge per shared edge, so neighbouring pages never both own it.
/// Fine soil volumes alter the hydraulic grade. Solid intersections subdivide
/// each flow path across its width and over its submerged height.
#[derive(Clone, Debug)]
pub struct WaterSystem {
    pub cells: Vec<WaterCell>,
    outflow: Vec<f32>,
    /// Cells which are or were wet, in the order the front reached them.
    pub route: Vec<i32>,
    boundary: Vec<bool>,
    wet: Vec<u8>,
    rock: Barriers, all: Barriers,
    inspected: Vec<bool>, projected: Vec<bool>,
    mapped: usize,
    structure: Option<i32>, stone: Option<i32>,
    pub remainder: f64, pub initial: f64, pub incoming: f64, pub outgoing: f64,
    pub supply: f32,
    pub spring: i32, pub revision: i32,
    /// Level and depth of each cell for the renderer.
    pub surface: Vec<V2>,
}
impl Default for WaterSystem {
    fn default() -> Self {
        WaterSystem { cells: Vec::new(), outflow: Vec::new(), route: Vec::new(), boundary: Vec::new(), wet: Vec::new(),
            rock: Barriers::default(), all: Barriers::default(), inspected: Vec::new(), projected: Vec::new(), mapped: 0,
            structure: None, stone: None, remainder: 0., initial: 0., incoming: 0., outgoing: 0., supply: 0., spring: -1, revision: 0,
            surface: Vec::new() }
    }
}
impl WaterSystem {
    pub const N: i32 = WorldSpec::EXTENT * 2;
    pub const COUNT: i32 = Self::N * Self::N;
    pub const LANES: i32 = 8;
    pub const PITCH: f32 = 0.5;
    pub const AREA: f32 = Self::PITCH * Self::PITCH;
    pub const TICK: f64 = 1. / 30.;
    #[inline] pub fn position(id: i32) -> V2 {
        v2((id % Self::N) as f32 + 0.5, (id / Self::N) as f32 + 0.5) * Self::PITCH - WorldSpec::HALF as f32
    }
    #[inline] pub fn id(p: V2) -> i32 {
        if !WorldSpec::inside(p, 0.) { return -1; }
        let q = (p + WorldSpec::HALF as f32) / Self::PITCH;
        (q.x as i32).min(Self::N - 1) + Self::N * (q.y as i32).min(Self::N - 1)
    }
    #[inline] pub fn head(&self, i: i32) -> f32 { let c = &self.cells[i as usize]; c.bed + c.depth as f32 }
    /// Level of the water at a point, far below ground where it is dry.
    pub fn height(&self, p: V2) -> f32 {
        let i = Self::id(p);
        if i >= 0 && self.cells.get(i as usize).is_some_and(|c| c.depth > 0.00001) { self.head(i) } else { -1000. }
    }
    pub fn current(&self, p: V2) -> V2 {
        let i = Self::id(p);
        if i < 0 || self.cells.get(i as usize).is_none_or(|c| c.depth < 0.002) { return V2::ZERO; }
        let c = &self.cells[i as usize];
        let west = if i % Self::N > 0 { self.cells[i as usize - 1].qx } else { 0. };
        let north = if i >= Self::N { self.cells[(i - Self::N) as usize].qz } else { 0. };
        let v = v2(c.qx + west, c.qz + north) * (0.5 / max(0.03, c.depth as f32));
        v * (4. / max(4., length(v)))
    }
    pub fn volume(&self) -> f64 { self.cells.iter().map(|c| c.depth).sum::<f64>() * Self::AREA as f64 }
    pub fn conserved(&self) -> bool {
        (self.volume() + self.outgoing - self.incoming - self.initial).abs() < 0.000001 * max(1., self.initial)
    }
    pub fn create(&mut self, g: &WorldGenerator) {
        let count = Self::COUNT as usize;
        self.cells = vec![WaterCell::default(); count];
        self.boundary = vec![false; count];
        self.wet = vec![0; count];
        self.surface = vec![V2::ZERO; count];
        self.outflow = vec![0.; count];
        self.all.slot = vec![0; count * 2];
        let (mut high, mut upstream, mut source) = (f32::NEG_INFINITY, f32::NEG_INFINITY, -1);
        for i in 0..Self::COUNT {
            let p = Self::position(i);
            let bed = g.height(p);
            let h = g.level(p);
            let depth = max(0., h - bed);
            self.cells[i as usize] = WaterCell { depth: depth as f64, bed, qx: 0., qz: 0. };
            let (x, z) = (i % Self::N, i / Self::N);
            if g.flow > 0. && h > 0. && depth > 0.2 && h > upstream { source = i; upstream = h; }
            if x != 0 && z != 0 && x != Self::N - 1 && z != Self::N - 1 { continue; }
            if h == 0. && bed < 0. { self.boundary[i as usize] = true; }
            let q = g.basin(p);
            let score = q.y - q.x.abs();
            if g.flow > 0. && h > 0. && depth > 0.25 && score > high { self.spring = i; high = score; }
        }
        if self.spring < 0 { self.spring = source; }
        self.initial = self.volume();
        self.supply = g.flow;
        self.refresh();
    }
    fn activate(&mut self, i: i32) {
        if self.wet[i as usize] != 0 { return; }
        self.wet[i as usize] = 1;
        self.route.push(i);
    }
    #[inline] fn show(&mut self, i: i32) { self.surface[i as usize] = v2(self.head(i), self.cells[i as usize].depth as f32); }
    /// Derive the active front after the cells were replaced.
    pub fn refresh(&mut self) {
        self.mapped = 0;
        self.route.clear();
        self.wet.fill(0);
        for i in 0..Self::COUNT {
            let c = &self.cells[i as usize];
            if c.depth > 0. || c.qx != 0. || c.qz != 0. || self.boundary[i as usize] || self.spring == i { self.activate(i); }
            self.show(i);
        }
        self.revision += 1;
    }
    pub fn barriers(w: &mut World) {
        let World { water, rock_index: grid, props, housing, rock_revision, .. } = w;
        if water.stone != Some(*rock_revision) {
            water.stone = Some(*rock_revision);
            water.structure = None;
            water.mapped = 0;
            water.rock = Barriers { slot: vec![0; 2 * Self::COUNT as usize], faces: Vec::new() };
            water.inspected.clear();
            water.inspected.resize(grid.bins.len(), false);
            water.projected.clear();
            water.projected.resize(props.v.len() / 3, false);
        }
        // A face reaches half a metre ahead. Project each rock triangle
        // once when the advancing front first comes within that distance.
        for &i in &water.route[water.mapped..] {
            let (lo, hi) = (Self::position(i) - Self::PITCH, Self::position(i) + Self::PITCH);
            for z in ContactIndex::cell(lo.y)..=ContactIndex::cell(hi.y) { for x in ContactIndex::cell(lo.x)..=ContactIndex::cell(hi.x) {
                let slot = (z * ContactIndex::N + x) as usize;
                if std::mem::replace(&mut water.inspected[slot], true) { continue; }
                for &k in &grid.bins[slot] {
                    let k = k as usize;
                    if props.v[k].attrs & 255 != STONE || std::mem::replace(&mut water.projected[k / 3], true) { continue; }
                    water.structure = None;
                    let shift = Y * grid.offset(&props.v[k]);
                    water.rock.slice([0, 1, 2].map(|j| props.v[k + j].pos() + shift), -1);
                }
            } }
        }
        water.mapped = water.route.len();
        if water.structure == Some(housing.revision) { return; }
        water.structure = Some(housing.revision);
        water.all.clone_from(&water.rock);
        for m in &housing.members {
            let member = if m.house < 0 { m.slot } else { -1 };
            for t in housing.solids.v[m.first as usize..m.end as usize].chunks_exact(3).filter(|t| t[0].attrs & 255 != LEAF) {
                water.all.slice([t[0].pos(), t[1].pos(), t[2].pos()], member);
            }
        }
    }
    /// Pressure and drag of the water on standing timber.
    fn loads(w: &mut World) {
        let World { water, housing, .. } = w;
        let nodes = &mut housing.structure.nodes;
        if nodes.is_empty() { return; }
        for j in nodes.iter_mut() { j.hydraulic = 0.; }
        const WIDTH: f32 = WaterSystem::PITCH / WaterSystem::LANES as f32;
        let mut loaded = false;
        for barrier in &water.all.faces {
            let i = (barrier.face / 2) as i32;
            let across = barrier.face % 2 == 1;
            let b = i + if across { Self::N } else { 1 };
            let (near, far) = (&water.cells[i as usize], &water.cells[b as usize]);
            if near.depth + far.depth < 0.00001 { continue; }
            let (hi, hb) = (water.head(i), water.head(b));
            for g in &barrier.gates {
                let Some(j) = nodes.get_mut(g.member as usize) else { continue };
                let bottom = max(g.bottom, max(near.bed, far.bed));
                if bottom >= g.top { continue; }
                let force = |level: f32| 4905. * (sq(max(0., level - bottom)) - sq(max(0., level - g.top))) * WIDTH;
                let q = if across { near.qz } else { near.qx };
                let depth = max(0.035, if q > 0. { near } else { far }.depth as f32);
                let wet = clamp(max(hi, hb) - bottom, 0., g.top - bottom);
                let load = (force(hi) - force(hb)).abs() + 500. * sq(q / depth) * wet * WIDTH;
                let at = up(Self::position(i), 0.5 * (g.top + bottom));
                j.hydraulic += load * (1. + distance(at, j.pin) / max(0.055, j.article().diameter));
                loaded |= load > 0.;
            }
        }
        if loaded { crate::housing::Housing::settle_frame(w); }
    }
    fn solve(&mut self, dt: f32) {
        const N: i32 = WaterSystem::N;
        const COUNT: i32 = WaterSystem::COUNT;
        const PITCH: f32 = WaterSystem::PITCH;
        let area = Self::AREA as f64;
        let WaterSystem { cells, outflow, route, boundary, wet, all, surface, .. } = self;
        if self.spring >= 0 {
            let add = self.supply as f64 * dt as f64;
            self.incoming += add;
            cells[self.spring as usize].depth += add / area;
        }
        let size = route.len();
        for &i in route.iter() {
            let i = i as usize;
            outflow[i] = 0.;
            if boundary[i] {
                let c = &mut cells[i];
                let change = max(0., -c.bed) as f64 - c.depth;
                if change > 0. { self.incoming += change * area; } else { self.outgoing -= change * area; }
                c.depth += change;
            }
        }
        // Local inertial flux with a donor limit. Each edge is visited once
        // whether the positive or negative side is dry.
        let mut edge = |i: i32, b: i32, axis: usize, route: &mut Vec<i32>, wet: &mut [u8]| {
            let (ci, cb) = (cells[i as usize], cells[b as usize]);
            let mut q = if axis == 0 { ci.qx } else { ci.qz };
            let (hi, hb) = (ci.bed + ci.depth as f32, cb.bed + cb.depth as f32);
            let (top, bed) = (max(hi, hb), max(ci.bed, cb.bed));
            let h = top - bed;
            if h <= 0.00001 || (q == 0. && (hi - hb).abs() < 0.000003) { q = 0.; }
            else {
                let flux = (q + dt * 9.81 * h * (hi - hb) / PITCH) / (1. + dt * (0.34 + 0.085 * q.abs() / max(0.001, h * h)));
                let limit = h * min(4., (9.81 * h).sqrt());
                q = clamp(flux, -limit, limit) * all.opening(i as usize * 2 + axis, bed, top);
            }
            let c = &mut cells[i as usize];
            if axis == 0 { c.qx = q; } else { c.qz = q; }
            if q == 0. { return; }
            // Delay marking new recipients as processed until every face
            // of the current frontier has been evaluated.
            for j in [i, b] {
                if wet[j as usize] == 0 { wet[j as usize] = 2; route.push(j); outflow[j as usize] = 0.; }
            }
            outflow[if q > 0. { i } else { b } as usize] += q.abs() * dt / PITCH;
        };
        for a in 0..size {
            let i = route[a];
            let x = i % N;
            if x != N - 1 { edge(i, i + 1, 0, route, wet); }
            if i < COUNT - N { edge(i, i + N, 1, route, wet); }
            if x != 0 && wet[i as usize - 1] != 1 { edge(i - 1, i, 0, route, wet); }
            if i >= N && wet[(i - N) as usize] != 1 { edge(i - N, i, 1, route, wet); }
        }
        for &i in &route[size..] { wet[i as usize] = 1; }
        // Turn the outflow of each cell into the share it can supply.
        for &i in route.iter() {
            let (out, depth) = (&mut outflow[i as usize], cells[i as usize].depth);
            *out = if *out as f64 > depth { (depth / *out as f64) as f32 * 0.999999 } else { 1. };
        }
        for &i in route.iter() {
            let i = i as usize;
            for axis in 0..2 {
                let b = i + if axis == 0 { 1 } else { N as usize };
                let mut q = if axis == 0 { cells[i].qx } else { cells[i].qz };
                if q == 0. { continue; }
                q *= outflow[if q > 0. { i } else { b }];
                if axis == 0 { cells[i].qx = q; } else { cells[i].qz = q; }
                let depth = q as f64 * dt as f64 / PITCH as f64;
                cells[i].depth -= depth;
                cells[b].depth += depth;
            }
        }
        for &i in route.iter() {
            let c = &cells[i as usize];
            surface[i as usize] = v2(c.bed + c.depth as f32, c.depth as f32);
        }
        self.revision += 1;
    }
    /// Bed height changes consume space, never water. Recompute from
    /// original columns so a second edit and a reload agree exactly.
    pub fn banks(&mut self, bed: &mut Bed) {
        if bed.changes.is_empty() { return; }
        let mut changed: Vec<i32> = bed.changes.drain(..).map(|s| Self::id(WorldSpec::centre(s))).collect();
        changed.sort_unstable();
        changed.dedup();
        for i in changed {
            let (x, z) = ((i % Self::N) * 8 - WorldSpec::COLUMNS / 2, (i / Self::N) * 8 - WorldSpec::COLUMNS / 2);
            let mut volume = 0.;
            for j in 0..8 { for k in 0..8 {
                let Some(id) = bed.addresses.find(WorldSpec::key(x + k, z + j)) else { continue };
                let c = &bed.cells[id as usize];
                volume += (c.volume() - c.initial) as f64 / CUBIC_METRE as f64;
            } }
            let ground = bed.terrain.as_ref().map_or(0., |t| t.height(Self::position(i)));
            self.cells[i as usize].bed = ground + (volume / Self::AREA as f64) as f32;
            self.show(i);
            self.activate(i);
        }
    }
    /// Buoyancy and drag along every submerged limb.
    fn float_wood(w: &mut World, dt: f32) {
        let mut woke = false;
        let World { water, forest, .. } = w;
        for b in forest.wood.iter_mut().filter(|b| b.hinge < 0) {
            'limbs: for k in 0..b.shape.limbs.len() {
                let l = b.shape.limbs[k];
                if l.role == TreeRole::Foliage { continue; }
                let (a, end) = (b.pose.point(l.a), b.pose.point(l.b));
                let span = distance(a, end);
                let steps = ((span / 0.3).ceil() as i32).max(1);
                for j in 0..steps {
                    let t = (j as f32 + 0.5) / steps as f32;
                    let p = blend(a, end, t);
                    let r = max(0.001, blend(l.r0, l.r1, t));
                    let wet = saturate(0.5 + 0.5 * (water.height(p.xz()) - p.y) / r);
                    if wet == 0. { continue; }
                    if b.resting {
                        if !b.wake() { b.resting = true; continue 'limbs; }
                        woke = true;
                    }
                    let kg = PI * r * r * wet * span / steps as f32 * 1000.;
                    let v = up(water.current(p.xz()), 0.) - b.motion.velocity_at(&b.pose, p);
                    b.motion.impulse(&b.pose, p, kg * dt * (Y * 9.81 + v * min(4., 1.25 + length(v))));
                }
            }
        }
        if woke { forest.rebuild(false); }
    }
    pub fn advance(w: &mut World, dt: f64) {
        w.water.banks(&mut w.bed);
        if dt <= 0. { return; }
        w.water.remainder += dt;
        while w.water.remainder >= Self::TICK - 1.0e-9 {
            w.water.remainder -= Self::TICK;
            Self::barriers(w);
            for _ in 0..2 { w.water.solve((Self::TICK * 0.5) as f32); }
            Self::loads(w);
        }
        Self::float_wood(w, dt as f32);
    }
}
