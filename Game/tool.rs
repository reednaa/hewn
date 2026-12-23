pub use crate::bed::*;
pub use crate::shaping::*;

/// Soil in flight from the blade.
#[derive(Clone, Default, Debug)]
pub struct Parcel { pub p: V3, pub v: V3, pub rotation: V3, pub matter: Mix, pub radius: f32, pub age: f32, pub bounces: i32, pub seed: u32 }

/// Pose of the working end of a spade.
#[derive(Clone, Copy, Debug, Default)]
pub struct Pose { pub tip: V3, pub heel: V3, pub right: V3 }
impl Pose {
    #[inline] pub fn ahead(&self) -> V3 { unit(self.tip - self.heel) }
    #[inline] pub fn normal(&self) -> V3 { unit(cross(self.right, self.ahead())) }
    #[inline] pub fn interpolate(a: Pose, b: Pose, t: f32) -> Pose {
        Pose { tip: blend(a.tip, b.tip, t), heel: blend(a.heel, b.heel, t), right: unit(blend(a.right, b.right, t)) }
    }
}
#[derive(Clone, Debug)]
pub struct Shovel {
    pub width: f32, pub length: f32, pub tip_offset: f32,
    pub capacity: Units,
    pub implement: u64,
    pub load: Mix, pub escaped: Mix,
    pub parcels: Vec<Parcel>,
    pub target: V3, pub direction: V3,
    pub pose: Pose,
    pub random: RNG,
    pub remainder: f64,
    pub resistance: f32, pub progress: f32, pub tilt: f32, pub release: f32,
    pub equipped: bool, pub tipping: bool, pub fling: bool, pub primitive: bool,
    pub ticks: i32, pub strokes: i32,
}
impl Default for Shovel {
    fn default() -> Self {
        Shovel { width: 0.35, length: 0.426, tip_offset: 0., capacity: 12 * LITRE, implement: 0, load: Mix::default(), escaped: Mix::default(),
            parcels: Vec::new(), target: V3::ZERO, direction: V3::ZERO, pose: Pose::default(), random: RNG::new(9139), remainder: 0.,
            resistance: 0., progress: -1., tilt: 0., release: 0., equipped: false, tipping: false, fling: false, primitive: false,
            ticks: 0, strokes: 0 }
    }
}
impl Shovel {
    pub const REACH_TIME: f32 = 0.28;
    pub const SWEEP_TIME: f32 = 0.43;
    pub const LIFT_TIME: f32 = 0.41;
    pub const TICK: f32 = 1. / 120.;
    /// The working end comes from the actual pair of mounted flakes.
    /// The lab shovel is a separate test fixture with a pressed steel blade.
    pub fn fit(&mut self, object: Option<&ArtifactRef>) {
        self.implement = object.map_or(0, |o| o.id);
        self.primitive = object.is_some();
        let Some(object) = object else {
            (self.width, self.length, self.tip_offset, self.capacity) = (0.35, 0.426, 0., 12 * LITRE);
            return;
        };
        let volume = |m3: f32| ((m3 * CUBIC_METRE as f32) as Units).max(1);
        if object.item != Item::Spade {
            let bounds = shaping::bounds(&object.shape);
            let size = bounds.size();
            self.width = min(0.37, size.x);
            self.length = min(0.33, size.y);
            self.tip_offset = bounds.hi.y;
            self.capacity = volume(0.24 * self.width * self.length * min(0.12, size.z));
            return;
        }
        let vertices = |item| object.parts.iter().filter(move |p| p.item == item).map(|p| p.shape.v.len()).sum::<usize>();
        let mut head = shaping::Extents::default();
        for v in object.shape.v.iter().skip(vertices(Item::Stick)).take(vertices(Item::Stone)) { head.add(v.pos()); }
        self.width = clamp(head.size().x, 0.035, 0.37);
        self.length = clamp(head.size().y, 0.035, 0.33);
        self.tip_offset = if head.hi.y.is_finite() { head.hi.y } else { 0. };
        self.capacity = volume(0.047 * self.width * self.length);
    }
    pub fn inventory(&self) -> Mix {
        let mut m = &self.load + &self.escaped;
        for p in &self.parcels { m += &p.matter; }
        m
    }
    #[inline] pub fn busy(&self) -> bool { self.progress >= 0. }
    pub fn start(&mut self, bed: &Bed, eye: Eye) -> bool {
        self.equipped = true;
        if self.busy() || self.load.volume() >= self.capacity || self.tilt > 0.05 { return false; }
        let Some(target) = bed.hit(eye.p, eye.forward(), 2.65) else { return false };
        self.aim(target, eye.right(), &bed.cells[bed.at(target.xz()) as usize]);
        self.progress = 0.;
        self.strokes += 1;
        true
    }
    pub(crate) fn aim(&mut self, target: V3, right: V3, cell: &Column) {
        self.target = target;
        self.direction = unit(cross(Y, right));
        self.resistance = saturate(cell.moisture * 0.32 + if cell.cover() == CLAY { 0.25 } else { 0. } + cell.bearing().pressure / 410000.);
    }
    fn hold(&self, eye: Eye) -> Pose {
        let (f, u, r) = (eye.forward(), eye.top(), eye.right());
        let mut heel = eye.p + f * 0.735 + r * 0.353 - u * 0.307;
        heel += unit(cross(Y, r)) * (self.tilt * 0.298) + Y * (self.tilt * 0.044) + r * self.tilt * 0.086;
        let angle = 0.446 - self.tilt * 0.206;
        let blade = unit(f * angle.cos() + u * angle.sin() - r * 0.187);
        let right = unit(cross(blade, u));
        let roll = self.tilt * 1.42;
        Pose { tip: heel + blade * self.length, heel, right: right * roll.cos() + cross(right, blade) * roll.sin() }
    }
    pub(crate) fn cut(&self, f: f32) -> Pose {
        let bite = if self.primitive { min(0.155, self.length * 0.85) * (1. - 0.41 * self.resistance) } else { 0.155 - 0.064 * self.resistance };
        let tip = self.target + self.direction * ((f - 0.49) * 0.436) - Y * (bite * max(0., (PI * f).sin()).powf(0.8));
        let slope = unit(self.direction + Y * blend(-0.87, -0.54, f) - cross(self.direction, Y) * 0.27);
        Pose { tip, heel: tip - slope * self.length, right: unit(cross(slope, Y)) }
    }
    pub fn locate(&self, eye: Eye) -> Pose {
        if !self.busy() { return self.hold(eye); }
        let f = (self.progress - Self::REACH_TIME) / Self::SWEEP_TIME;
        if f < 0. { return Pose::interpolate(self.hold(eye), self.cut(0.), smooth(0., Self::REACH_TIME, self.progress)); }
        if f <= 1. { return self.cut(f); }
        let up = smooth(0., Self::LIFT_TIME, self.progress - Self::REACH_TIME - Self::SWEEP_TIME);
        let mut p = Pose::interpolate(self.cut(1.), self.hold(eye), up);
        let arc = Y * (0.16 * (up * PI).sin());
        p.heel += arc;
        p.tip += arc;
        p
    }
    /// Depth of the blade below the column under its rounded lip.
    pub(crate) fn bite(&self, site: V2, height: f32) -> Option<f32> {
        let pose = self.pose;
        let delta = site - pose.tip.xz();
        let lateral = dot(delta, pose.right.xz()) / (self.width * 0.5);
        let front = dot(delta, pose.ahead().xz()) + sq(lateral) * 0.048 * min(1., self.width / 0.35);
        if lateral.abs() > 1. || !(-0.048..=0.012).contains(&front) { return None; }
        let lip = pose.tip.y + sq(lateral) * if self.primitive { min(0.062, self.width * 0.14) } else { 0.062 };
        let depth = height - lip;
        (depth >= 0.0002).then_some(depth)
    }
    /// Intersect the leading edge of the blade with the present surface.
    /// A rounded cross section leaves a deeper cut along the centreline.
    fn excavate(&mut self, bed: &mut Bed) {
        bed.nearby_mut(self.pose.tip.xz(), self.width * 0.6 + if self.primitive { 0.055 } else { 0. }, |bed, id| {
            let c = &mut bed.cells[id as usize];
            let Some(depth) = self.bite(c.site, c.elevation()) else { return };
            let amount = c.units(depth).min(self.capacity - self.load.volume());
            if amount < 1 { return; }
            self.load += c.extract(amount);
            bed.touch(id);
        });
    }
    fn emit(&mut self, dt: f32, eye: Eye) {
        if self.load.volume() == 0 { self.release = 0.; return; }
        // Gravity clears the blade faster as its angle approaches vertical.
        self.release += dt * if self.fling { 670. } else { 296. } * smooth(0.13, 0.89, self.tilt);
        let (pose, r) = (self.pose, &mut self.random);
        while self.release >= 1. && self.load.volume() != 0 {
            self.release -= 1.;
            let matter = self.load.take(r.range(29000., 96000.) as Units);
            let radius = (matter.volume() as f32 / CUBIC_METRE as f32 * 0.2387324).cbrt();
            let edge = blend(pose.heel, pose.tip, r.range(0.41, 0.97)) - pose.right * (self.width * 0.46) + pose.normal() * 0.024;
            let speed = if self.fling { 3.78 } else { 0.82 };
            let spread = pose.right * r.range(-0.37, 0.37) + eye.forward() * r.range(-0.31, 0.29);
            let v = spread + unit(cross(Y, eye.right())) * speed + Y * if self.fling { 1.19 } else { -0.24 };
            let rotation = radial(r.f() * TAU);
            self.parcels.push(Parcel { p: edge + Y * radius, v, rotation, matter, radius, age: 0., bounces: 0, seed: r.seed });
        }
    }
    fn integrate(&mut self, bed: &mut Bed, dt: f32) {
        let mut k = 0;
        while k < self.parcels.len() {
            let p = &mut self.parcels[k];
            p.v.y -= 9.81 * dt;
            p.p += p.v * dt;
            p.age += dt;
            let id = bed.at(p.p.xz());
            if id < 0 { self.escaped += self.parcels.swap_remove(k).matter; continue; }
            let surface = bed.sample(id, p.p.xz());
            if p.p.y >= surface + p.radius && p.age <= 5. { k += 1; continue; }
            let c = &bed.cells[id as usize];
            if p.bounces < 1 && p.v.y < -1.55 && c.moisture < 0.78 {
                p.p.y = surface + p.radius;
                p.v *= v3(0.52, -0.13 * (1. - c.moisture), 0.52);
                p.bounces += 1;
                k += 1;
                continue;
            }
            let fixed = c.fixed;
            let p = self.parcels.swap_remove(k);
            if fixed {
                let receiver = bed.receiving_cell(p.p.xz());
                if !bed.deposit(receiver, &p.matter) { self.escaped += p.matter; }
            } else { bed.impact(p.p.xz(), p.radius, p.matter); }
        }
    }
    pub fn advance(&mut self, bed:&mut Bed, eye:Eye, dt:f64){self.advance_inner(bed,eye,dt,Some(|_: V3, _: V3| false))}
    /// The same, in a world where walls can hold the soil.
    pub(crate) fn advance_behind(&mut self, bed:&mut Bed, eye:Eye, dt:f64, held: impl Fn(V3, V3) -> bool){self.advance_inner(bed,eye,dt,Some(held))}
    pub(crate) fn personal(&mut self, bed:&mut Bed, eye:Eye, dt:f64){self.advance_inner(bed,eye,dt,None::<fn(V3, V3) -> bool>)}
    fn advance_inner(&mut self, bed:&mut Bed, eye:Eye, dt:f64, settle:Option<impl Fn(V3, V3) -> bool>){
        self.remainder += dt;
        while self.remainder >= Self::TICK as f64 - 1.0e-9 {
            self.remainder -= Self::TICK as f64;
            self.ticks += 1;
            if self.busy() {
                self.progress += Self::TICK;
                if self.progress > Self::REACH_TIME + Self::SWEEP_TIME + Self::LIFT_TIME { self.progress = -1.; }
            }
            let pouring = self.tipping && !self.busy() && self.equipped;
            self.tilt += clamp(pouring as i32 as f32 - self.tilt, -Self::TICK * 3.75, Self::TICK * 4.12);
            self.pose = self.locate(eye);
            if self.progress >= Self::REACH_TIME && self.progress <= Self::REACH_TIME + Self::SWEEP_TIME { self.excavate(bed); }
            if pouring { self.emit(Self::TICK, eye); } else { self.release = 0.; }
            if let Some(held) = &settle { self.integrate(bed, Self::TICK); bed.settle_behind(held); }
        }
        self.pose = self.locate(eye);
        if settle.is_some() { bed.update_meshes(); }
    }
}
