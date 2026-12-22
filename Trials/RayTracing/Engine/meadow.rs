pub use crate::bed::*;

/// Three line segments per blade. The GPU synthesizes the tapered ribbon
/// directly from these parameters. A cut only changes the retained fraction.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Stem {
    /// root.xyz, vertical reach
    pub base: V4,
    /// tip displacement.xz, base half-width vector.xz
    pub shape: V4,
    pub color: C,
    pub cell: i32,
    pub bend: f32, pub phase: f32,
}
const _: () = assert!(size_of::<Stem>() == 48);
impl Stem {
    fn knot(&self, j: i32, time: f32, offset: f32) -> V3 {
        let t = j as f32 / 3.;
        let sway = (self.phase + 1.42 * time).sin() + 0.44 * (0.67 * self.phase + 2.31 * time).sin();
        let delta = self.shape.xy() * (0.21 * t + 0.79 * t * t) + v2(1., 0.43) * (t * t * self.bend * sway);
        self.base.xyz() + up(delta, t * self.base.w + offset)
    }
    /// The taper is linear, so the integral of its remaining width is
    /// proportional to 2t - t^2. Differences of rounded cumulative masses
    /// telescope exactly under repeated cuts.
    pub fn micrograms(&self, t: f32) -> i64 {
        let area = length(self.shape.zw()) * (sq(self.base.w) + length_squared(self.shape.xy())).sqrt();
        (3.6e7 * area as f64 * (2. * t as f64 - t as f64 * t as f64)).round() as i64
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Cutting {
    pub source: i32,
    pub lo: f32, pub hi: f32,
    pub p: V3, pub velocity: V3, pub axis: V3,
    pub spin: f32, pub age: f32,
}
#[derive(Clone, Copy, Default, Debug)]
pub struct MowerPose { pub center: V3, pub right: V3, pub front: V3, pub angle: f32 }
impl MowerPose {
    pub fn rotor(&self) -> V3 { self.right * self.angle.cos() + self.front * self.angle.sin() }
}
#[derive(Clone, Copy, Debug)]
pub struct Mower { pub equipped: bool, pub powered: bool, pub primed: bool, pub clearance: f32, pub pose: MowerPose }
impl Default for Mower {
    fn default() -> Mower { Mower { equipped: false, powered: false, primed: false, clearance: 0.096, pose: MowerPose::default() } }
}
impl Mower {
    pub const RADIUS: f32 = 0.382;
    pub const SPEED: f32 = TAU * 8.;
    fn floor(bed: &Bed, p: V2, fallback: f32) -> f32 {
        let id = bed.at(p);
        if id < 0 { fallback } else { bed.sample(id, p) }
    }
    fn locate(&self, bed: &Bed, eye: Eye, angle: f32) -> MowerPose {
        let mut side = eye.right();
        let ahead = cross(Y, side);
        let p = eye.p.xz() + ahead.xz() * 1.21;
        let mid = Self::floor(bed, p, eye.p.y - 1.58);
        let h: [f32; 4] = std::array::from_fn(|j| {
            let q = p + side.xz() * if j & 1 != 0 { 0.398 } else { -0.398 } + ahead.xz() * if j & 2 != 0 { 0.296 } else { -0.296 };
            Self::floor(bed, q, mid)
        });
        // Estimate the cutting plane from the four wheel contacts.
        let dx = (h[1] - h[0] + h[3] - h[2]) / (4. * 0.398);
        let dz = (h[2] + h[3] - h[0] - h[1]) / (4. * 0.296);
        let y = 0.25 * (h[0] + h[1] + h[2] + h[3]) + self.clearance;
        side = unit(side + Y * clamp(dx, -0.51, 0.51));
        let normal = unit(cross(side, ahead + Y * clamp(dz, -0.51, 0.51)));
        MowerPose { center: up(p, y), right: side, front: cross(normal, side), angle }
    }
}
struct SweepFace { p: V3, a: V3, b: V3, n: V3, inverse: f32 }
impl SweepFace {
    fn new(p: V3, q: V3, r: V3) -> SweepFace {
        let (a, b) = (q - p, r - p);
        let n = cross(a, b);
        SweepFace { p, a, b, n, inverse: 1. / max(1.0e-16, length_squared(n)) }
    }
    /// Fraction along the segment, or 2 for a miss.
    fn intersect(&self, v0: V3, v1: V3) -> f32 {
        let delta = v1 - v0;
        let denom = dot(delta, self.n);
        if denom.abs() < 1.0e-11 { return 2.; }
        let t = dot(self.p - v0, self.n) / denom;
        if t < 0. || t > 1. { return 2.; }
        let q = v0 - self.p + delta * t;
        let u = dot(cross(q, self.b), self.n) * self.inverse;
        let v = dot(cross(self.a, q), self.n) * self.inverse;
        if u < -0.00001 || v < -0.00001 || u + v > 1.00001 { return 2.; }
        t
    }
}
#[derive(Clone, Debug)]
pub struct Meadow {
    pub stems: Vec<Stem>,
    pub retained: Vec<f32>,
    bins: Vec<Vec<i32>>,
    pub airborne: Vec<Cutting>, pub settled: Vec<Cutting>,
    pub outside: i64,
    pub cuts: i32, pub revision: i32, bed_revision: i32,
    pub clock: f32,
    remainder: f64,
    pub mower: Mower,
    random: RNG,
}
impl Default for Meadow {
    fn default() -> Meadow {
        Meadow { stems: vec![], retained: vec![], bins: vec![vec![]; TILES], airborne: vec![], settled: vec![], outside: 0, cuts: 0,
            revision: 0, bed_revision: 0, clock: 0., remainder: 0., mower: Mower::default(), random: RNG::new(31973) }
    }
}
impl Meadow {
    pub fn plant(&mut self, bed: &Bed, p: V2, tip: V2, normal: V2, height: f32, color: C) -> bool {
        let k = bed.at(p);
        if k < 0 { return false; }
        let bin = Layout::block(k % Layout::COLS, k / Layout::COLS);
        self.bins[bin as usize].push(self.stems.len() as i32);
        let y = bed.sample(k, p) - 0.008;
        self.stems.push(Stem { base: v4(p.x, y, p.y, height), shape: v4(tip.x, tip.y, normal.x, normal.y),
            color, cell: k, bend: height * 0.169, phase: p.x * 1.53 + p.y * 0.841 });
        self.retained.push(1.);
        true
    }
    fn weight(&self, c: &Cutting) -> i64 {
        let stem = &self.stems[c.source as usize];
        stem.micrograms(c.hi) - stem.micrograms(c.lo)
    }
    /// Micrograms cut so far, including clippings that left the bed.
    pub fn removed(&self) -> i64 {
        self.outside + self.airborne.iter().chain(&self.settled).map(|c| self.weight(c)).sum::<i64>()
    }
    fn sever(&mut self, id: usize, fraction: f32, base: V3, tip: V3, impulse: V3) {
        let old = self.retained[id];
        if old <= fraction { return; }
        self.retained[id] = fraction;
        let p = blend(base, tip, 0.5);
        self.airborne.push(Cutting { source: id as i32, lo: fraction, hi: old, p, velocity: impulse, axis: unit(tip - base),
            spin: self.random.range(-13., 13.), age: 0. });
        self.cuts += 1;
        self.revision += 1;
    }
    fn sweep(&mut self, bed: &Bed, prev: &MowerPose, next: &MowerPose) {
        let (a, b) = (prev.center, next.center);
        let (s, t) = (prev.rotor() * Mower::RADIUS, next.rotor() * Mower::RADIUS);
        let faces = [SweepFace::new(a, a + s, b + t), SweepFace::new(a, b + t, b), SweepFace::new(a, a - s, b - t), SweepFace::new(a, b - t, b)];
        let plane = unit(cross(next.right, next.front));
        let near = b.xz();
        // The canopy extends beyond the root. Test only bins within reach.
        let radius = 0.96 + distance(a, b);
        let per_metre = Layout::PER_METRE as f32;
        let (x, z) = (((near.x - Layout::X0) * per_metre) as i32, ((near.y - Layout::Z0) * per_metre) as i32);
        let span = (radius * per_metre) as i32 + 2;
        let tile = Layout::TILE;
        for j in max(0, (z - span) / tile)..=min(Layout::DOWN - 1, (z + span) / tile) {
            for i in max(0, (x - span) / tile)..=min(Layout::ACROSS - 1, (x + span) / tile) {
                let bin = (i + Layout::ACROSS * j) as usize;
                for n in 0..self.bins[bin].len() {
                    let id = self.bins[bin][n] as usize;
                    let stem = self.stems[id];
                    let retained = self.retained[id];
                    if retained <= 0. || length_squared(v2(stem.base.x, stem.base.z) - near) > radius * radius { continue; }
                    let offset = bed.supports[stem.cell as usize].x;
                    if stem.base.y + offset > b.y + 0.35 || stem.base.y + offset + stem.base.w * retained < b.y - 0.35 { continue; }
                    let mut hit = retained;
                    let mut last = stem.knot(0, self.clock, offset);
                    let (mut contact, mut tip) = (V3::ZERO, V3::ZERO);
                    for k in 0..3 {
                        let end = stem.knot(k + 1, self.clock, offset);
                        let mut local = 2.;
                        for face in &faces { local = min(local, face.intersect(last, end)); }
                        if local <= 1. && k as f32 + local < hit * 3. {
                            hit = (k as f32 + local) / 3.;
                            contact = blend(last, end, local);
                        }
                        tip = blend(last, end, saturate(3. * retained - k as f32));
                        if 3. * retained <= (k + 1) as f32 { break; }
                        last = end;
                    }
                    if (retained - hit) * stem.base.w < 0.005 { continue; }
                    let tangent = cross(plane, contact - b);
                    let mut impulse = tangent * (Mower::SPEED * 0.062) + plane * self.random.range(0.39, 1.27);
                    impulse += next.right * self.random.range(0.19, 0.73);
                    self.sever(id, hit, contact, tip, impulse);
                }
            }
        }
    }
    fn fall(&mut self, bed: &Bed, dt: f32) {
        let mut j = 0;
        while j < self.airborne.len() {
            let c = &mut self.airborne[j];
            c.age += dt;
            c.velocity.y -= 9.81 * dt;
            c.velocity *= 1. - dt * 1.92;
            c.p += c.velocity * dt;
            let speed = unit(c.velocity);
            c.axis = unit(c.axis + cross(speed, c.axis) * c.spin * dt);
            let id = bed.at(c.p.xz());
            if id < 0 {
                let c = *c;
                self.outside += self.weight(&c);
            } else {
                let h = bed.sample(id, c.p.xz());
                if c.p.y > h + 0.009 { j += 1; continue; }
                c.p.y = h + 0.009;
                c.axis = unit(v3(c.axis.x + 0.013, 0., c.axis.z));
                c.velocity = V3::ZERO;
                self.settled.push(*c);
            }
            self.airborne.swap_remove(j);
        }
    }
    fn disturbed(&mut self, bed: &Bed) {
        if self.bed_revision == bed.revision { return; }
        self.bed_revision = bed.revision;
        for id in 0..self.stems.len() {
            let stem = &self.stems[id];
            let support = bed.supports[stem.cell as usize];
            if self.retained[id] <= 0. || support.y <= 0.025 { continue; }
            let base = stem.base.xyz() + Y * support.x;
            let tip = base + Y * stem.base.w * self.retained[id];
            let impulse = v3(self.random.range(-0.41, 0.41), 0.62, self.random.range(-0.44, 0.44));
            self.sever(id, 0., base, tip, impulse);
        }
        for c in &mut self.settled {
            let id = bed.at(c.p.xz());
            if id >= 0 { c.p.y = min(c.p.y, bed.sample(id, c.p.xz()) + 0.009); }
        }
    }
    pub fn advance(&mut self, bed: &Bed, eye: Eye, dt: f64) {
        self.disturbed(bed);
        const TICK: f64 = 1. / 120.;
        self.remainder += dt;
        while self.remainder >= TICK - 1.0e-9 {
            self.clock += TICK as f32;
            self.remainder -= TICK;
            if self.mower.equipped {
                let mower = self.mower;
                let angle = (mower.pose.angle as f64 + if mower.powered { Mower::SPEED as f64 * TICK } else { 0. }) as f32;
                let next = mower.locate(bed, eye, angle % TAU);
                if mower.primed && mower.powered && distance(mower.pose.center, next.center) < 0.57 {
                    // Bound the chord error at the tip. Without this step a
                    // change in rotor phase misses blades near the outer rim.
                    let mut previous = mower.pose;
                    const STEPS: i32 = 3;
                    for sub in 1..=STEPS {
                        let q = sub as f32 / STEPS as f32;
                        let sample = MowerPose { center: blend(mower.pose.center, next.center, q),
                            right: unit(blend(mower.pose.right, next.right, q)), front: unit(blend(mower.pose.front, next.front, q)),
                            angle: blend(mower.pose.angle, angle, q) };
                        self.sweep(bed, &previous, &sample);
                        previous = sample;
                    }
                }
                self.mower.primed = true;
                self.mower.pose = next;
            } else { self.mower.primed = false; }
            if !self.airborne.is_empty() { self.fall(bed, TICK as f32); }
        }
        if self.mower.equipped && !self.mower.primed { self.mower.pose = self.mower.locate(bed, eye, 0.); }
    }
}
