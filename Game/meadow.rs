pub use crate::blossoms::*;
pub use crate::grass_contact::*;
use engine::rotation::Shaft;
use crate::archive::{check, Archive};
use crate::error::Res;
use crate::stroke::StoneEdge;
use crate::world::World;
use crate::work_ranges::work_each;

impl Stem {
    /// The root height and cell handle are assigned when planted.
    pub(crate) fn shoot(p: V2, tip: V2, normal: V2, height: f32, color: C) -> Stem {
        Stem { base: v4(p.x, 0., p.y, height), shape: v4(tip.x, tip.y, normal.x, normal.y), color, cell: -1,
            bend: height * 0.169, phase: p.x * 1.53 + p.y * 0.841 }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct MowerPose { pub center: V3, pub right: V3, pub front: V3, pub angle: f32 }
impl MowerPose { #[inline] pub fn rotor(&self) -> V3 { let (s, c) = self.angle.sin_cos(); self.right * c + self.front * s } }
#[derive(Clone, Copy, Debug)]
pub struct Mower {
    pub equipped: bool, pub powered: bool, pub primed: bool, pub clearance: f32, pub pose: MowerPose,
    /// Radians a second of the blade. It keeps turning for a while without power.
    pub speed: f32,
}
impl Default for Mower { fn default() -> Self { Self::PARKED } }
impl Mower {
    pub const RADIUS: f32 = 0.382;
    /// Speed that the motor holds.
    pub const SPEED: f32 = TAU * 8.;
    /// A steel bar with the rotor of its motor, in kilogram square metres.
    const INERTIA: f64 = 0.066;
    /// Torque of the motor, of the bearings, and of the air for each square of the speed.
    const MOTOR: f64 = 7.;
    const BEARING: f64 = 0.06;
    const AIR: f64 = 1.5e-4;
    /// Below this the blade only pushes the grass aside.
    const BLUNT: f32 = 0.35 * Self::SPEED;
    /// One step of the blade under its motor, its bearings and the air.
    fn drive(&mut self, dt: f64) -> f32 {
        let mut s = Shaft { speed: self.speed as f64, ..Shaft::new(Self::INERTIA) };
        let short = (Self::SPEED as f64 - s.speed) * Self::INERTIA / dt;
        let motor = if self.powered { short.clamp(0., Self::MOTOR) } else { 0. };
        s.turn_against(motor, Self::BEARING + Self::AIR * s.speed * s.speed, dt);
        self.speed = s.speed as f32;
        s.angle as f32
    }
    /// Take the work of cutting and throwing grass out of the blade.
    fn spend(&mut self, joules: f64) { self.speed = ((self.speed as f64).powi(2) - 2. * joules / Self::INERTIA).max(0.).sqrt() as f32; }
    const PARKED: Mower = Mower { equipped: false, powered: false, primed: false, clearance: 0.096,
        pose: MowerPose { center: V3::ZERO, right: V3::ZERO, front: V3::ZERO, angle: 0. }, speed: 0. };
    pub fn locate(&self, bed: &Bed, eye: Eye, angle: f32) -> MowerPose {
        let floor = |p: V2, fallback: f32| bed.probe(p).unwrap_or(fallback);
        let mut side = eye.right();
        let ahead = cross(Y, side);
        let p = eye.p.xz() + ahead.xz() * 1.21;
        let mid = floor(p, eye.p.y - 1.58);
        let h = [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)].map(|(x, z)| floor(p + side.xz() * (x * 0.398) + ahead.xz() * (z * 0.296), mid));
        // Estimate the cutting plane from the four wheel contacts.
        let dx = (h[1] - h[0] + h[3] - h[2]) / (4. * 0.398);
        let dz = (h[2] + h[3] - h[0] - h[1]) / (4. * 0.296);
        let y = 0.25 * (h[0] + h[1] + h[2] + h[3]) + self.clearance;
        side = unit(side + Y * clamp(dx, -0.51, 0.51));
        let normal = unit(cross(side, ahead + Y * clamp(dz, -0.51, 0.51)));
        MowerPose { center: up(p, y), right: side, front: cross(normal, side), angle }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct SweepFace { pub p: V3, pub a: V3, pub b: V3, pub n: V3, pub inverse: f32 }
impl SweepFace {
    pub fn new(p: V3, q: V3, r: V3) -> SweepFace {
        let (a, b) = (q - p, r - p);
        let n = cross(a, b);
        SweepFace { p, a, b, n, inverse: 1. / max(1.0e-16, length_squared(n)) }
    }
    /// Fraction of the segment at the hit, 2 for a miss.
    #[inline] pub fn intersect(&self, v0: V3, delta: V3) -> f32 {
        let denom = dot(delta, self.n);
        if denom.abs() < 1.0e-11 { return 2.; }
        let t = dot(self.p - v0, self.n) / denom;
        if !(0. ..=1.).contains(&t) { return 2.; }
        let q = v0 - self.p + delta * t;
        let u = dot(cross(q, self.b), self.n) * self.inverse;
        let v = dot(cross(self.a, q), self.n) * self.inverse;
        if u < -0.00001 || v < -0.00001 || u + v > 1.00001 { 2. } else { t }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Root { pub p: V2, pub bound: f32, pub id: i32 }

#[derive(Clone, Debug)]
pub struct Meadow {
    pub stems: Vec<Stem>,
    pub retained: Vec<f32>,
    pub flex: GrassBends,
    pub contact: GrassContact,
    pub flowers: Blossoms,
    candidates: Vec<Root>,
    uprooted: Vec<i32>,
    pub expanded: bool,
    pub stride: i32, pub lines: i32,
    pub start_grid: V2,
    checked: Vec<i32>,
    pub landing_revision: i32,
    pub max_lean: f32,
    max_width: f32,
    pub bins: Vec<Vec<Root>>,
    pub airborne: Vec<Cutting>, pub settled: Vec<Cutting>, pub outside: Vec<Cutting>,
    /// Micrograms of cut grass that withered away, less what has grown again.
    pub withered: i64,
    /// Counts the times that blades grew longer, for the renderer.
    pub grown: i32,
    pub cuts: i32, pub revision: i32, pub bed_revision: i32,
    pub clock: f32,
    pub remainder: f64,
    pub mower: Mower,
    pub random: RNG,
}
impl Default for Meadow {
    fn default() -> Self {
        let n = (Layout::ACROSS * Layout::DOWN) as usize;
        Meadow { checked: vec![0; n], bins: vec![Vec::new(); n], ..Self::vacant() }
    }
}
impl Meadow {
    /// Allocation free placeholder while the meadow is borrowed from its world.
    fn vacant() -> Meadow {
        Meadow { stems: Vec::new(), retained: Vec::new(), flex: GrassBends::default(), contact: GrassContact::default(), flowers: Blossoms::NONE,
            candidates: Vec::new(), uprooted: Vec::new(), expanded: false, stride: Layout::ACROSS, lines: Layout::DOWN,
            start_grid: v2(Layout::X0, Layout::Z0), checked: Vec::new(), landing_revision: 0, max_lean: 0., max_width: 0., bins: Vec::new(),
            airborne: Vec::new(), settled: Vec::new(), outside: Vec::new(), withered: 0, grown: 0, cuts: 0, revision: 0, bed_revision: 0, clock: 0., remainder: 0.,
            mower: Mower::PARKED, random: RNG::new(31973) }
    }
    /// Run `work` with the meadow and its surrounding world side by side.
    fn within<T>(w: &mut World, work: impl FnOnce(&mut Meadow, &World) -> T) -> T {
        let mut m = std::mem::replace(&mut w.meadow, Self::vacant());
        let out = work(&mut m, w);
        w.meadow = m;
        out
    }
    #[inline] pub fn pose(&self, id: i32) -> GrassPose { self.flex.pose(id, self.retained[id as usize]) }
    pub fn archive(&mut self, ar: &mut Archive) -> Res {
        self.flex.archive(ar)?;
        self.contact.archive(ar)?;
        for b in &self.flex.records {
            check(self.retained[b.id as usize] > 0. && (b.pin == 0 || self.contact.fixed.iter().any(|l| l.id == b.pin)))?;
        }
        Ok(())
    }
    /// Accept the present bed and fragments as already accounted for, after a load.
    pub fn restored(&mut self, bed: &Bed) {
        self.bed_revision = bed.revision;
        for (j, seen) in self.checked.iter_mut().enumerate() { *seen = if self.expanded { bed.stamps[j] } else { bed.patches[j].revision }; }
        self.revision += 1;
        self.landing_revision += 1;
    }
    pub fn advance(w: &mut World, eye: Eye, dt: f64) {
        Self::within(w, |m, w| {
            let change = m.flex.revision;
            GrassContact::update(m, w, dt as f32);
            if change != m.flex.revision { m.revision += 1; }
            m.integrate(&w.bed, eye, dt, |p, soil| Self::surface(w, p, soil));
        });
    }
    /// `advance` on bare soil.
    pub fn advance_bed(&mut self, bed: &Bed, eye: Eye, dt: f64) { self.integrate(bed, eye, dt, |_, soil| soil); }
    /// Cover a whole generated valley instead of the study area.
    pub fn expand(&mut self, bed: &Bed) {
        self.expanded = true;
        self.stride = bed.extent.wide();
        self.lines = bed.extent.wide();
        self.start_grid = V2::splat(-bed.extent.half());
        let n = (bed.extent.wide() * bed.extent.wide()) as usize;
        self.checked.resize(n, 0);
        self.bins.resize(n, Vec::new());
    }
    /// Search bin of the roots on one soil cell.
    pub fn bin(&self, bed: &Bed, cell: i32) -> usize {
        (if self.expanded { bed.patch_of(bed.cells[cell as usize].source as i32) } else { Layout::block(cell % Layout::COLS, cell / Layout::COLS) }) as usize
    }
    /// `tip` is the horizontal lean, `normal` the half width of the base.
    pub fn plant(&mut self, bed: &Bed, p: V2, tip: V2, normal: V2, height: f32, color: C) -> bool {
        self.plant_stem(bed, Stem::shoot(p, tip, normal, height, color))
    }
    pub(crate) fn plant_stem(&mut self, bed: &Bed, mut stem: Stem) -> bool {
        stem.cell = bed.at(stem.base.xyz().xz());
        if stem.cell < 0 { return false; }
        stem.base.y = bed.native(stem.cell, stem.base.xyz().xz()) - 0.008;
        self.register(bed, &stem);
        self.stems.push(stem);
        true
    }
    /// Grow the generated valley's grass before flowers or cuts refer to
    /// any of the stems. Keep the original order within every root bin.
    pub(crate) fn plant_field(&mut self, bed: &mut Bed, mut field: Vec<Stem>) {
        debug_assert!(self.expanded && self.retained.len() == self.stems.len());
        field.retain(|s| bed.contains(s.base.xyz().xz()));
        bed.plant_sites(field.iter_mut().map(|s| (s.base.xyz().xz(), &mut s.cell)));
        let mut blocks: Vec<_> = field.chunks_mut(512).collect();
        work_each(&mut blocks, |_, block| {
            for s in block.iter_mut() { s.base.y = bed.native(s.cell, s.base.xyz().xz()) - 0.008; }
        });
        self.retained.reserve(field.len());
        self.flex.slot.reserve(field.len());
        for s in &field { self.register(bed, s); }
        self.stems.append(&mut field);
    }
    fn register(&mut self, bed: &Bed, stem: &Stem) {
        // The two wind waves sum to at most 1.44. The lean and sway
        // curves and their linear segments are bounded by t on [0,1].
        let bound = max(stem.arc(), length(stem.shape.xy()) + 1.58 * stem.bend);
        let bin = self.bin(bed, stem.cell);
        self.bins[bin].push(Root { p: stem.base.xyz().xz(), bound, id: self.retained.len() as i32 });
        self.max_lean = max(self.max_lean, bound);
        self.max_width = max(self.max_width, length(stem.shape.zw()));
        self.retained.push(1.);
        self.flex.slot.push(-1);
    }
    /// Drop the stems which cannot grow, before anything else refers to them.
    pub fn germinate(&mut self, mut keep: impl FnMut(&Stem) -> bool) {
        let mut remap = vec![-1; self.stems.len()];
        let mut write = 0;
        for (i, slot) in remap.iter_mut().enumerate() {
            if keep(&self.stems[i]) {
                *slot = write as i32;
                self.stems[write] = self.stems[i];
                write += 1;
            }
        }
        self.stems.truncate(write);
        self.retained.truncate(write);
        self.flex.slot.truncate(write);
        self.max_lean = 0.;
        for bin in &mut self.bins {
            bin.retain_mut(|root| { root.id = remap[root.id as usize]; root.id >= 0 });
            for root in bin { self.max_lean = max(self.max_lean, root.bound); }
        }
    }
    pub fn ribbon(&self, bed: &Bed, id: i32) -> GrassRibbon {
        let s = &self.stems[id as usize];
        GrassRibbon::new(s, self.pose(id), self.clock, bed.supports[s.cell as usize].x)
    }
    fn bins_near(&self, lo: V2, hi: V2) -> impl Iterator<Item = usize> + '_ {
        const SCALE: f32 = Layout::PER_METRE as f32 / Layout::TILE as f32;
        let a = (lo - self.start_grid - self.max_lean) * SCALE;
        let b = (hi - self.start_grid + self.max_lean) * SCALE;
        let (x0, x1) = ((a.x.floor() as i32).max(0), (b.x.floor() as i32).min(self.stride - 1));
        let (z0, z1) = ((a.y.floor() as i32).max(0), (b.y.floor() as i32).min(self.lines - 1));
        (z0..=z1).flat_map(move |z| (x0..=x1).map(move |x| (x + self.stride * z) as usize))
    }
    /// Visit the rooted blades which can reach a rectangle, in bin order.
    pub fn visit(&self, lo: V2, hi: V2, test: impl FnMut(Root)) {
        self.visit_bins(self.bins_near(lo, hi), lo, hi, test);
    }
    /// Several falling trees can span the valley. Skip the empty space
    /// between their crowns, keeping each overlapping bin exactly once.
    pub(crate) fn visit_trees(&self, lo: V2, hi: V2, trees: &[(V2, V2)], bins: &mut Vec<usize>, test: impl FnMut(Root)) {
        if trees.len() < 2 || length_squared(hi - lo) < sq(12.) { return self.visit(lo, hi, test); }
        bins.clear();
        // bins_near covers the longest blade. Include its half width and
        // the stagger between a planted root and its supporting cell.
        let margin = self.max_width + 2. * Layout::PITCH;
        for &(a, b) in trees { bins.extend(self.bins_near(vmax(lo, a - margin), vmin(hi, b + margin))); }
        bins.sort_unstable();
        bins.dedup();
        self.visit_bins(bins.iter().copied(), lo, hi, test);
    }
    fn visit_bins(&self, bins: impl Iterator<Item = usize>, lo: V2, hi: V2, mut test: impl FnMut(Root)) {
        for bin in bins {
            for root in &self.bins[bin] {
                let cut = self.retained[root.id as usize];
                if cut <= 0. { continue; }
                let r = root.bound * cut + length(self.stems[root.id as usize].shape.zw());
                if !(root.p + r).lt(lo).any() && !(root.p - r).gt(hi).any() { test(*root); }
            }
        }
    }
    /// `visit` for a visitor that cuts or bends the blade it is given.
    fn visit_mut(&mut self, lo: V2, hi: V2, mut test: impl FnMut(&mut Meadow, Root)) {
        let mut roots = std::mem::take(&mut self.candidates);
        roots.clear();
        self.visit(lo, hi, |r| roots.push(r));
        for &r in &roots { test(self, r); }
        self.candidates = roots;
    }
    /// An actual footfall loads a rounded sole at the terrain surface.
    /// Taller blades outside it may also brush the moving shin.
    #[allow(clippy::too_many_arguments)]
    pub fn footprint(&mut self, bed: &Bed, foot: V2, forward: V2, speed: f32, landing: f32, carried: f32, lift: f32) {
        let forward = grass_unit(forward, v2(1., 0.));
        let Some(heel) = bed.probe(foot) else { return };
        let right = v2(forward.y, -forward.x);
        let before = self.flex.revision;
        let duration = clamp(0.394 - 0.061 * speed, 0.082, 0.38);
        self.visit_mut(foot - 0.18, foot + 0.18, |m, root| {
            let id = root.id;
            let stem = m.stems[id as usize];
            let d = root.p - foot;
            let (along, side) = (dot(d, forward), dot(d, right));
            let width = blend(0.042, 0.058, saturate(along * 6. + 0.5));
            let nearest = d - forward * clamp(along, -0.08, 0.09);
            let sole = lift <= 0. && length_squared(nearest) < sq(width);
            let base_y = stem.base.y + bed.supports[stem.cell as usize].x;
            if (base_y - heel).abs() > 0.19 { return; }
            let mut by = GrassPress { gap: 0.011, strength: 1., severity: saturate((speed - 1.) * 0.182 + landing * 0.41 + carried * 0.011),
                direction: forward * (0.62 + 0.11 * speed) + right * clamp(side * 15., -0.91, 0.91), duration, owner: 0 };
            if !sole {
                let r = m.ribbon(bed, id);
                let retained = m.retained[id as usize];
                let mut hit = f32::INFINITY;
                let (bottom, top) = (heel + lift - 0.01, heel + lift + 0.44);
                for k in 0..3 {
                    if retained * 3. <= k as f32 { break; }
                    let (a, b) = (r.p[k], r.at(min(retained, (k + 1) as f32 / 3.)));
                    let delta = b - a;
                    if max(a.y, b.y) < bottom || min(a.y, b.y) > top { continue; }
                    let mut t = dot(foot - a.xz(), delta.xz()) / max(1.0e-10, length_squared(delta.xz()));
                    // Keep only the portion level with the shin. A low
                    // seedling fits under the moving foot until it lands.
                    if delta.y.abs() > 0.000001 {
                        let (lo, hi) = ((bottom - a.y) / delta.y, (top - a.y) / delta.y);
                        t = clamp(t, min(lo, hi), max(lo, hi));
                    }
                    let q = blend(a, b, saturate(t));
                    if distance_squared(q.xz(), foot) < sq(0.067) { hit = min(hit, q.y - base_y); }
                }
                if !hit.is_finite() { return; }
                by.gap = max(0.015, hit * 0.53);
                by.direction = grass_unit(d, forward) + forward * 0.46;
                by.strength = 0.5;
                by.severity = 0.;
            }
            m.flex.press(bed, &stem, id, by);
        });
        if before != self.flex.revision { self.revision += 1; }
    }
    pub fn step_on_grass(w: &mut World, foot: V2, forward: V2, speed: f32, landing: f32, lift: f32) {
        if w.floor(foot) > w.ground(foot.x, foot.y) + 0.02 { return; }
        let carried = w.survival.inv.grams() as f32 * 0.001;
        w.meadow.footprint(&w.bed, foot, forward, speed, landing, carried, lift);
    }
    pub fn weight(&self, c: &Cutting) -> i64 {
        let stem = &self.stems[c.source as usize];
        stem.micrograms(c.hi) - stem.micrograms(c.lo) + self.flowers.carried(c).map_or(0, |h| h.micrograms)
    }
    pub fn standing(&self) -> i64 {
        let blades: i64 = self.stems.iter().zip(&self.retained).map(|(s, &r)| s.micrograms(r)).sum();
        let heads: i64 = self.flowers.heads.iter()
            .filter(|h| self.retained[h.stem as usize] == 1.).map(|h| h.micrograms).sum();
        blades + heads
    }
    fn cuttings(&self) -> impl Iterator<Item = &Cutting> { self.airborne.iter().chain(&self.settled).chain(&self.outside) }
    pub fn total(&self) -> i64 { self.standing() + self.cuttings().map(|c| self.weight(c)).sum::<i64>() + self.withered }
    /// A cut keeps the exact original blade interval. Ordered by source, the
    /// fragments fill [retained,1] without overlap. What is missing withered.
    pub fn conserved(&self) -> bool {
        if self.retained.len() != self.stems.len() { return false; }
        if self.cuttings().any(|c| c.source < 0 || c.source as usize >= self.stems.len() || !(c.lo >= 0. && c.lo < c.hi && c.hi <= 1.)) { return false; }
        let mut pieces: Vec<_> = self.cuttings().map(|c| (c.source, c.lo, c.hi)).collect();
        if pieces.len() != self.cuts as usize { return false; }
        pieces.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut top = self.retained.clone();
        for (id, lo, hi) in pieces {
            if lo < top[id as usize] { return false; }
            top[id as usize] = hi;
        }
        // Every blade and flower once stood whole.
        let whole: i64 = self.stems.iter().map(|s| s.micrograms(1.)).sum::<i64>() + self.flowers.heads.iter().map(|h| h.micrograms).sum::<i64>();
        top.iter().all(|&h| h <= 1.) && self.total() == whole
    }
    pub fn sever(&mut self, id: i32, fraction: f32, base: V3, tip: V3, impulse: V3) {
        let old = self.retained[id as usize];
        if old <= fraction { return; }
        let pose = self.pose(id);
        let mut axis = unit(tip - base);
        if length_squared(axis) < 0.9 { axis = Y; }
        let ribbon = GrassRibbon::new(&self.stems[id as usize], pose, self.clock, 0.);
        self.airborne.push(Cutting { source: id, lo: fraction, hi: old, p: blend(base, tip, 0.5), velocity: impulse, axis,
            spin: self.random.range(-13., 13.), age: 0., pose, time: self.clock, transverse: grass_across(axis, ribbon.width(fraction)) });
        self.retained[id as usize] = fraction;
        if fraction == 0. { self.flex.erase(id); }
        self.cuts += 1;
        self.revision += 1;
    }
    /// Corners of the retained part of span `k` and its material limits.
    #[inline] fn span(live: &GrassRibbon, k: usize, retained: f32) -> (V3, V3, V3, V3, f32, f32) {
        let (low, high) = (k as f32 / 3., min(retained, (k + 1) as f32 / 3.));
        (live.p[k], live.at(high), live.edge[k], live.width(high), low, high)
    }
    /// Grass yields before the blade stops against a hard surface. Follow
    /// each actual cutting point up to that time. The coordinate on the
    /// two triangles of a ribbon gives the precise retained interval.
    pub fn slice(&mut self, bed: &Bed, blade: &StoneEdge, before: &shaping::Frame, after: &shaping::Frame, seconds: f32, stop: f32) {
        if self.stems.is_empty() || stop <= 0. || seconds <= 0. { return; }
        let mut path = Vec::new();
        let mut bounds = shaping::Extents::default();
        for &p in &blade.samples {
            let a = before.point(p);
            let ray = after.point(p) - a;
            if dot(ray, before.x) * blade.cutting < 1.8 * seconds { continue; }
            path.push((a, ray));
            bounds.add(a);
            bounds.add(a + ray * stop);
        }
        if path.is_empty() { return; }
        let (lo, hi) = (bounds.lo, bounds.hi);
        self.visit_mut(lo.xz(), hi.xz(), |m, root| {
            let id = root.id;
            let s = m.stems[id as usize];
            let y = s.base.y + bed.supports[s.cell as usize].x;
            if y + root.bound < lo.y || y - root.bound > hi.y { return; }
            let live = m.ribbon(bed, id);
            let retained = m.retained[id as usize];
            let (mut fraction, mut first) = (retained, stop);
            let mut flight = V3::ZERO;
            for k in 0..3 {
                if k as f32 >= retained * 3. { break; }
                let (a, b, w, v, low, high) = Self::span(&live, k, retained);
                if max(a.y, b.y) < lo.y || min(a.y, b.y) > hi.y { continue; }
                let facets = [SweepFace::new(a - w, a + w, b - v), SweepFace::new(b - v, b + v, a + w)];
                for &(begin, ray) in &path { for (side, f) in facets.iter().enumerate() {
                    let t = f.intersect(begin, ray);
                    if t > first { continue; }
                    let coordinate = dot(cross(f.a, begin - f.p + ray * t), f.n) * f.inverse;
                    let depth = blend(low, high, saturate(if side == 1 { 1. - coordinate } else { coordinate }));
                    if (retained - depth) * s.base.w < 0.0001 { continue; }
                    fraction = depth;
                    first = t;
                    flight = ray * (0.16 / seconds);
                } }
            }
            if fraction < retained {
                fraction = s.interface_at(fraction);
                if length_squared(flight) > 6.25 { flight = unit(flight) * 2.5; }
                m.sever(id, fraction, live.at(fraction), live.at(retained), flight + Y * 0.32);
            }
        });
    }
    /// A loose strip can be hit again. Split only at a material interface
    /// inside the current interval. The flower, if any, stays with the tip.
    /// Returns the lower piece and the tip.
    fn recut(&mut self, sweep: &mut PlantSweep, c: &Cutting) -> Option<(Cutting, Cutting)> {
        let stem = &self.stems[c.source as usize];
        let head = self.flowers.carried(c);
        let reach = (stem.base.w + length(stem.shape.xy()) + 2.6 * stem.bend) * (c.hi - c.lo) + length(stem.shape.zw()) + head.map_or(0., |h| h.radius);
        if !sweep.near(c.p - reach, c.p + reach) { return None; }
        let ribbon = ClippedRibbon::new(stem, c);
        let mut hit = SweepHit::default();
        let mut depth = c.hi;
        for ([p, q, r], start, end) in ribbon.facets() {
            let mut h = SweepHit::default();
            sweep.triangle(p, q, r, &mut h);
            if !h.valid() || h.at >= hit.at { continue; }
            let n = cross(q - p, r - p);
            let t = dot(n, cross(q - p, h.point - p)) / max(1.0e-20, length_squared(n));
            depth = blend(start, end, saturate(t));
            hit = h;
        }
        if let Some(head) = head {
            let mut petal = SweepHit::default();
            self.flowers.test(head, &Blossoms::clipped_frame(&ribbon), sweep, &mut petal);
            if petal.valid() && petal.at < hit.at { hit = petal; depth = 1. - 1. / stem.cells() as f32; }
        }
        if !hit.valid() { return None; }
        let at = stem.interface_at(depth);
        if at <= c.lo || at >= c.hi { return None; }
        let relative = hit.velocity - c.velocity;
        let speed = length(relative);
        let kg = self.weight(c) as f32 * 1.0e-9;
        let work = min(0.5 * kg * sq(speed), sweep.energy - sweep.spent);
        let cost = stem.shear_work(at);
        if speed <= 1.8 || work <= cost || kg <= 0. { return None; }
        let (mut tip, mut base) = (ribbon.interval(*c, at, c.hi), ribbon.interval(*c, c.lo, at));
        if self.weight(&tip) == 0 || self.weight(&base) == 0 { return None; }
        let impulse = min(min(2.6, speed * 0.24), ((work - cost) / kg).sqrt());
        let launch = unit(up(relative.xz(), max(relative.y, 0.25 * speed))) * impulse;
        tip.velocity += launch;
        base.velocity += launch * 0.45;
        tip.spin += self.random.range(-6., 6.);
        base.spin += self.random.range(-6., 6.);
        tip.age = 0.;
        base.age = 0.;
        sweep.spent += cost + kg * sq(impulse);
        sweep.torn += 1;
        self.cuts += 1;
        self.revision += 1;
        Some((base, tip))
    }
    /// Disturb loose clippings.
    pub fn kick(&mut self, sweep: &mut PlantSweep) {
        if sweep.path.is_empty() || sweep.energy <= sweep.spent { return; }
        if sweep.sharp {
            // Visit only pieces present before the sweep. Never hit a
            // newborn seam a second time with the same cutting edge.
            for i in 0..self.airborne.len() {
                let c = self.airborne[i];
                if c.age <= 0. { continue; }
                if let Some((base, tip)) = self.recut(sweep, &c) { self.airborne[i] = base; self.airborne.push(tip); }
            }
        }
        let before = self.settled.len();
        let mut j = 0;
        while j < self.settled.len() {
            let mut c = self.settled[j];
            if sweep.sharp && let Some((base, tip)) = self.recut(sweep, &c) {
                self.airborne.extend([base, tip]);
                self.settled.swap_remove(j);
                continue;
            }
            let Some((velocity, spent)) = self.lift(sweep, &c) else { j += 1; continue };
            c.velocity = velocity;
            c.spin = self.random.range(-12., 12.);
            c.age = 0.;
            sweep.spent += spent;
            self.airborne.push(c);
            self.settled.swap_remove(j);
        }
        if self.settled.len() != before { self.landing_revision += 1; }
    }
    /// Velocity and energy which lift a settled clipping off the ground.
    fn lift(&self, sweep: &PlantSweep, c: &Cutting) -> Option<(V3, f32)> {
        let stem = &self.stems[c.source as usize];
        let head = self.flowers.carried(c);
        let r = (stem.base.w + length(stem.shape.xy()) + stem.bend * 1.5) * (c.hi - c.lo) + length(stem.shape.zw()) + head.map_or(0., |h| h.radius);
        if !sweep.near(c.p - r, c.p + r) { return None; }
        let ribbon = ClippedRibbon::new(stem, c);
        let mut hit = SweepHit::default();
        for ([p, q, r], ..) in ribbon.facets() { sweep.triangle(p, q, r, &mut hit); }
        if let Some(head) = head { self.flowers.test(head, &Blossoms::clipped_frame(&ribbon), sweep, &mut hit); }
        let kg = self.weight(c) as f32 * 1.0e-9;
        let energy = sweep.energy - sweep.spent;
        if !hit.valid() || kg <= 0. || energy <= kg * 0.01 { return None; }
        let speed = min(min(3.1, 0.51 * length(hit.velocity)), (energy / kg).sqrt());
        (speed >= 0.08).then(|| (unit(up(hit.velocity.xz(), max(hit.velocity.y, speed * 1.12))) * speed, kg * speed * speed))
    }
    pub fn brush(&mut self, bed: &Bed, sweep: &mut PlantSweep, only_heads: bool) {
        self.kick(sweep);
        if self.stems.is_empty() || sweep.path.is_empty() { return; }
        let change = self.flex.revision;
        let (lo, hi) = (sweep.bounds.lo, sweep.bounds.hi);
        self.visit_mut(lo.xz(), hi.xz(), |m, root| {
            let id = root.id;
            let stem = m.stems[id as usize];
            let retained = m.retained[id as usize];
            let head = if retained == 1. { m.flowers.find(id).copied() } else { None };
            if only_heads && head.is_none() { return; }
            let y = stem.base.y + bed.supports[stem.cell as usize].x;
            if y + root.bound < lo.y || y - root.bound > hi.y { return; }
            let live = m.ribbon(bed, id);
            let mut hit = SweepHit::default();
            let mut depth = 1f32;
            if let Some(head) = &head {
                m.flowers.test(head, &Blossoms::frame(&live), sweep, &mut hit);
                if hit.valid() { depth = 1. - 1. / stem.cells() as f32; }
            }
            for k in 0..if only_heads { 0 } else { 3 } {
                if k as f32 >= retained * 3. { break; }
                let (a, b, w, v, low, high) = Self::span(&live, k, retained);
                let mut h = SweepHit::default();
                sweep.triangle(a - w, a + w, b - v, &mut h);
                sweep.triangle(b - v, b + v, a + w, &mut h);
                if h.valid() && h.at < hit.at {
                    hit = h;
                    let d = b - a;
                    depth = blend(low, high, saturate(dot(h.point - a, d) / max(1.0e-12, dot(d, d))));
                }
            }
            if !hit.valid() { return; }
            let v = length(hit.velocity);
            let kg = (stem.micrograms(retained) + head.map_or(0, |h| h.micrograms)) as f32 * 1.0e-9;
            let work = min(0.5 * kg * sq(v), sweep.energy - sweep.spent);
            let at = stem.interface_at(depth);
            let cost = stem.shear_work(at);
            if sweep.sharp && v > 1.8 && work > cost {
                if at >= retained { return; }
                let launch = min(min(2.7, v * 0.17), ((work - cost) / max(kg, 1.0e-9)).sqrt());
                m.sever(id, at, live.at(at), live.at(retained), unit(hit.velocity + Y * (0.12 * v)) * launch);
                sweep.spent += cost + kg * sq(launch);
                sweep.torn += 1;
            } else if work > 0. {
                m.flex.press(bed, &stem, id, GrassPress { direction: hit.velocity.xz(), gap: max(0.008, (hit.point.y - y) * 0.46),
                    strength: saturate(v * 0.19), severity: saturate((v - 3.) * 0.09), duration: 0.136, owner: 0 });
                sweep.spent += work * 0.075;
                sweep.bent += 1;
            }
        });
        if change != self.flex.revision { self.revision += 1; }
    }
    /// All three sub-steps fit inside the capsule from a to b.
    /// Preserve bin and stem order for deterministic ejection.
    fn gather(&mut self, a: V3, b: V3) {
        self.candidates.clear();
        let reach = Mower::RADIUS + 0.0002 + distance(a, b);
        let x = ((b.x - self.start_grid.x) * Bed::PER_METRE as f32) as i32;
        let z = ((b.z - self.start_grid.y) * Bed::PER_METRE as f32) as i32;
        let span = ((reach + self.max_lean) * Bed::PER_METRE as f32) as i32 + 2;
        for j in ((z - span) / Bed::TILE).max(0)..=((z + span) / Bed::TILE).min(self.lines - 1) {
            for i in ((x - span) / Bed::TILE).max(0)..=((x + span) / Bed::TILE).min(self.stride - 1) {
                for root in &self.bins[(i + self.stride * j) as usize] {
                    let d2 = length_squared(root.p - b.xz());
                    let retained = self.retained[root.id as usize];
                    if retained <= 0. || d2 > sq(reach + root.bound) { continue; }
                    let mut root = *root;
                    let s = &self.stems[root.id as usize];
                    if self.flex.slot[root.id as usize] < 0 { root.bound = length(s.shape.xy()) + 1.58 * s.bend; }
                    root.bound *= retained;
                    if d2 <= sq(reach + root.bound) { self.candidates.push(root); }
                }
            }
        }
    }
    /// Pass the rotor between two poses through the gathered blades.
    fn mow(&mut self, bed: &Bed, prev: &MowerPose, next: &MowerPose) {
        let (a, b) = (prev.center, next.center);
        let (s, t) = (prev.rotor() * Mower::RADIUS, next.rotor() * Mower::RADIUS);
        let faces = [SweepFace::new(a, a + s, b + t), SweepFace::new(a, b + t, b), SweepFace::new(a, a - s, b - t), SweepFace::new(a, b - t, b)];
        let plane = unit(cross(next.right, next.front));
        let near = b.xz();
        let across = normalize(v2(-t.z, t.x));
        let width = dot((a - b).xz(), across).abs() + dot(s.xz(), across).abs() + 0.0001;
        let low = min(a.y - s.y.abs(), b.y - t.y.abs()) - 0.0001;
        let high = max(a.y + s.y.abs(), b.y + t.y.abs()) + 0.0001;
        let candidates = std::mem::take(&mut self.candidates);
        let mut work = 0.;
        for root in &candidates {
            // Reject roots outside a conservative swept strip before
            // evaluating wind or doing up to twelve triangle tests.
            if dot(root.p - near, across).abs() > width + root.bound { continue; }
            let id = root.id;
            let stem = self.stems[id as usize];
            let offset = bed.supports[stem.cell as usize].x;
            let state = self.pose(id);
            let retained = state.retained;
            if !state.bent() && (stem.base.y + offset > high || stem.base.y + offset + stem.base.w * retained < low) { continue; }
            let mut hit = retained;
            let ribbon = GrassRibbon::new(&stem, state, self.clock, offset);
            for k in 0..3 {
                let (last, end) = (ribbon.p[k], ribbon.p[k + 1]);
                // Only spans crossing the rotor's vertical sweep can meet
                // any of its four triangles. Later spans cannot precede a
                // hit already found closer to the root.
                if k as f32 >= hit * 3. { break; }
                if max(last.y, end.y) < low || min(last.y, end.y) > high { continue; }
                let ray = end - last;
                let local = faces.iter().fold(2f32, |t, f| t.min(f.intersect(last, ray)));
                if local <= 1. { hit = min(hit, (k as f32 + local) / 3.); }
            }
            if (retained - hit) * stem.base.w < 0.005 { continue; }
            hit = stem.interface_at(hit);
            if hit >= retained { continue; }
            let contact = ribbon.at(hit);
            let tangent = cross(plane, contact - b);
            let impulse = tangent * (self.mower.speed * 0.062) + plane * self.random.range(0.39, 1.27) + next.right * self.random.range(0.19, 0.73);
            // Work to part the blade of grass, and to strike off what was above. It
            // is hit at the speed of the blade and loses most of that in the housing.
            let kg = (stem.micrograms(retained) - stem.micrograms(hit)) as f64 * 1e-9;
            let section = stem.micrograms(1.) as f64 * 1e-9 / (crate::materials::PLANT.density * stem.base.w) as f64;
            work += section * crate::materials::PLANT.fracture_energy as f64 + 0.5 * kg * length_squared(tangent * self.mower.speed) as f64;
            self.sever(id, hit, contact, ribbon.at(retained), impulse);
        }
        self.mower.spend(work);
        self.candidates = candidates;
    }
    /// The rock or floor above the soil at a point.
    pub fn surface(w: &World, p: V2, soil: f32) -> f32 { w.housing.floor(p, w.stone_contact.height(w, p, soil)) }
    /// Height at which a cutting rests with its lowest corner on the surface.
    fn support(&self, bed: &Bed, c: &Cutting, floor: f32, level: &impl Fn(V2, f32) -> f32) -> f32 {
        let ribbon = ClippedRibbon::new(&self.stems[c.source as usize], c);
        let mut lift = f32::NEG_INFINITY;
        let mut rest = |q: V3| lift = max(lift, level(q.xz(), bed.probe(q.xz()).unwrap_or(floor)) - q.y);
        for k in 0..ribbon.count { rest(ribbon.p[k] - ribbon.edge[k]); rest(ribbon.p[k] + ribbon.edge[k]); }
        if let Some(head) = self.flowers.carried(c) {
            let f = Blossoms::clipped_frame(&ribbon);
            for p in &self.flowers.points[head.first..head.end] { rest(f.point(p.p)); }
        }
        c.p.y + lift + 0.002
    }
    /// Normal pressure on a broad face and skin friction along it have
    /// different drag coefficients. Integrate quadratic drag in relative
    /// air speed. Even a very fast ejection cannot reverse through zero.
    pub fn drift(&self, c: &mut Cutting, wind: V3, dt: f32) {
        let n = unit(cross(c.axis, c.transverse));
        let v = c.velocity - wind;
        let vn = dot(v, n);
        let tangent = v - vn * n;
        // 36 grams per square metre for grass. A bloom catches the wind
        // across several petal normals irrespective of the stem angle.
        let mut normal = 0.6125 / 0.036;
        let mut skin = 0.052 * normal;
        if let Some(head) = self.flowers.carried(c) {
            let fraction = head.micrograms as f32 / self.weight(c).max(1) as f32;
            normal = blend(normal, 0.6125 / 0.028 * 0.57, fraction);
            skin = blend(skin, 0.6125 / 0.028 * 0.57, fraction);
        }
        c.velocity = wind + n * (vn / (1. + dt * normal * vn.abs())) + tangent / (1. + dt * skin * length(tangent));
    }
    fn fall(&mut self, bed: &Bed, dt: f32, surface: &impl Fn(V2, f32) -> f32) {
        let mut j = 0;
        while j < self.airborne.len() {
            let mut c = self.airborne[j];
            c.age += dt;
            c.velocity.y -= 9.81 * dt;
            let gap = bed.probe(c.p.xz()).map_or(0., |h| c.p.y - h);
            let wind = plant_wind(c.p, self.clock, gap);
            self.drift(&mut c, wind, dt);
            c.p += c.velocity * dt;
            let speed = unit(c.velocity);
            let (sine, cosine) = (c.spin * dt).sin_cos();
            let turn = |v: V3| v * cosine + cross(speed, v) * sine + speed * ((1. - cosine) * dot(v, speed));
            c.axis = unit(turn(c.axis));
            c.transverse = grass_across(c.axis, turn(c.transverse));
            self.airborne[j] = c;
            let Some(soil) = bed.probe(c.p.xz()) else {
                self.outside.push(c);
                self.airborne.swap_remove(j);
                continue;
            };
            let h = surface(c.p.xz(), soil);
            let stem = &self.stems[c.source as usize];
            let span = stem.base.w * (c.hi - c.lo);
            let reach = span + length(stem.shape.xy()) * (c.hi - c.lo) + self.flowers.carried(&c).map_or(0., |h| h.radius);
            if c.p.y > h + reach + 0.012 || c.p.y > self.support(bed, &c, h, surface) { j += 1; continue; }
            let mut lay = c.axis.xz();
            if length_squared(lay) < 0.000001 { lay = c.velocity.xz(); }
            if length_squared(lay) < 0.000001 { lay = v2(1., 0.); }
            lay = normalize(lay);
            let level = |q: V2| bed.probe(q).map_or(h, |soil| surface(q, soil));
            let half = max(0.016, 0.5 * span);
            let rise = level(c.p.xz() + lay * half) - level(c.p.xz() - lay * half);
            c.axis = unit(up(lay * 2. * half, rise));
            c.transverse = unit(cross(c.axis, Y));
            c.p.y = self.support(bed, &c, h, surface);
            c.velocity = V3::ZERO;
            self.settled.push(c);
            self.airborne.swap_remove(j);
        }
    }
    /// A contact point can disappear under a cutting. Lifting ground
    /// pushes the same strip up. A void restores its free trajectory.
    fn resettle(&mut self, bed: &Bed, surface: &impl Fn(V2, f32) -> f32, affected: impl Fn(&Meadow, &Cutting) -> bool) {
        let mut moved = false;
        let mut j = 0;
        while j < self.settled.len() {
            let mut c = self.settled[j];
            if affected(self, &c) && let Some(soil) = bed.probe(c.p.xz()) {
                let level = self.support(bed, &c, soil, surface);
                let gap = c.p.y - level;
                if gap > 0.003 {
                    c.age = 0.;
                    c.velocity = V3::ZERO;
                    self.airborne.push(c);
                    self.settled.swap_remove(j);
                    moved = true;
                    continue;
                }
                if gap.abs() > 0.00001 { self.settled[j].p.y = level; moved = true; }
            }
            j += 1;
        }
        if moved { self.landing_revision += 1; }
    }
    pub fn rock_changed(w: &mut World, low: V2, high: V2) {
        Self::within(w, |m, w| m.resettle(&w.bed, &|p, h| Self::surface(w, p, h), |m, c| {
            let s = &m.stems[c.source as usize];
            let r = s.base.w + length(s.shape.xy());
            (c.p.xz() + r).ge(low).all() && (c.p.xz() - r).le(high).all()
        }));
    }
    fn disturbed(&mut self, bed: &Bed, surface: &impl Fn(V2, f32) -> f32) {
        if self.bed_revision == bed.revision { return; }
        self.bed_revision = bed.revision;
        let mut uprooted = std::mem::take(&mut self.uprooted);
        uprooted.clear();
        let mut changed = vec![false; if self.settled.is_empty() { 0 } else { self.bins.len() }];
        const TILE: f32 = Layout::PITCH * Layout::TILE as f32;
        let (stride, lines) = (self.stride, self.lines);
        let margin = ((self.max_lean + Layout::PITCH * 2.) / TILE).ceil() as i32;
        for j in 0..self.bins.len() {
            let stamp = if self.expanded { bed.stamps[j] } else { bed.patches[j].revision };
            if self.checked[j] == stamp { continue; }
            self.checked[j] = stamp;
            if !changed.is_empty() {
                let (x, z) = (j as i32 % stride, j as i32 / stride);
                for y in (z - margin).max(0)..=(z + margin).min(lines - 1) {
                    changed[(y * stride + (x - margin).max(0)) as usize..=(y * stride + (x + margin).min(stride - 1)) as usize].fill(true);
                }
            }
            uprooted.extend(self.bins[j].iter().map(|r| r.id)
                .filter(|&id| bed.supports[self.stems[id as usize].cell as usize].y > 0.025 && self.retained[id as usize] > 0.));
        }
        uprooted.sort_unstable();
        for &id in &uprooted {
            let ribbon = self.ribbon(bed, id);
            let flight = v3(self.random.range(-0.41, 0.41), 0.62, self.random.range(-0.44, 0.44));
            self.sever(id, 0., ribbon.p[0], ribbon.at(self.retained[id as usize]), flight);
        }
        self.uprooted = uprooted;
        if changed.is_empty() { return; }
        self.resettle(bed, surface, |m, c| {
            let x = clamp(((c.p.x - m.start_grid.x) / TILE) as i32, 0, stride - 1);
            let z = clamp(((c.p.z - m.start_grid.y) / TILE) as i32, 0, lines - 1);
            changed[(z * stride + x) as usize]
        });
    }
    fn integrate(&mut self, bed: &Bed, eye: Eye, dt: f64, surface: impl Fn(V2, f32) -> f32) {
        self.disturbed(bed, &surface);
        let change = self.flex.revision;
        const TICK: f64 = 1. / 120.;
        self.remainder += dt;
        while self.remainder >= TICK - 1.0e-9 {
            self.clock += TICK as f32;
            self.remainder -= TICK;
            if self.mower.equipped { self.drive_mower(bed, eye, TICK as f32); } else { self.mower.primed = false; self.mower.speed = 0.; }
            self.fall(bed, TICK as f32, &surface);
            self.flex.relax(&self.stems, self.clock, TICK as f32);
        }
        if change != self.flex.revision { self.revision += 1; }
        if self.mower.equipped && !self.mower.primed { self.mower.pose = self.mower.locate(bed, eye, 0.); }
    }
    fn drive_mower(&mut self, bed: &Bed, eye: Eye, dt: f32) {
        let old = self.mower.pose;
        let angle = old.angle + self.mower.drive(dt as f64);
        let next = self.mower.locate(bed, eye, angle % TAU);
        if self.mower.primed && self.mower.speed > Mower::BLUNT && distance(old.center, next.center) < 0.57 {
            // Bound the chord error at the tip. Without this step a
            // change in rotor phase misses blades near the outer rim.
            self.gather(old.center, next.center);
            let mut previous = old;
            for sub in 1..=3 {
                let q = sub as f32 / 3.;
                let sample = MowerPose { center: blend(old.center, next.center, q), right: unit(blend(old.right, next.right, q)),
                    front: unit(blend(old.front, next.front, q)), angle: blend(old.angle, angle, q) };
                // Thick growth can slow it down until it no longer cuts.
                if self.mower.speed <= Mower::BLUNT { break; }
                self.mow(bed, &previous, &sample);
                previous = sample;
            }
        }
        self.mower.primed = true;
        self.mower.pose = next;
    }
}
