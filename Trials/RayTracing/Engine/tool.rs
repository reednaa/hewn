pub use crate::bed::*;

#[derive(Clone, Copy, Debug)]
pub struct Parcel { pub p: V3, pub v: V3, pub matter: Mix, pub radius: f32, pub age: f32, pub bounces: i32, pub seed: u32 }

#[derive(Clone, Copy, Default, Debug)]
pub struct Pose { pub tip: V3, pub heel: V3, pub right: V3 }
impl Pose {
    pub fn ahead(&self) -> V3 { unit(self.tip - self.heel) }
    pub fn normal(&self) -> V3 { unit(cross(self.right, self.ahead())) }
}
fn interpolate(a: Pose, b: Pose, t: f32) -> Pose {
    Pose { tip: blend(a.tip, b.tip, t), heel: blend(a.heel, b.heel, t), right: unit(blend(a.right, b.right, t)) }
}
#[derive(Clone, Debug)]
pub struct Shovel {
    pub load: Mix, pub escaped: Mix,
    pub parcels: Vec<Parcel>,
    target: V3, direction: V3,
    pub pose: Pose,
    random: RNG,
    remainder: f64,
    resistance: f32, progress: f32, pub tilt: f32, release: f32,
    pub equipped: bool, pub tipping: bool,
    pub strokes: i32,
}
impl Default for Shovel {
    fn default() -> Shovel {
        Shovel { load: Mix::default(), escaped: Mix::default(), parcels: vec![], target: V3::ZERO, direction: V3::ZERO, pose: Pose::default(),
            random: RNG::new(9139), remainder: 0., resistance: 0., progress: -1., tilt: 0., release: 0.,
            equipped: false, tipping: false, strokes: 0 }
    }
}
impl Shovel {
    pub const WIDTH: f32 = 0.35;
    pub const LENGTH: f32 = 0.426;
    pub const CAPACITY: Units = 12 * LITRE;
    const REACH_TIME: f32 = 0.28;
    const SWEEP_TIME: f32 = 0.43;
    const LIFT_TIME: f32 = 0.41;
    const TICK: f32 = 1. / 120.;
    pub fn busy(&self) -> bool { self.progress >= 0. }
    pub fn start(&mut self, bed: &Bed, eye: Eye) -> bool {
        self.equipped = true;
        if self.busy() || self.load.volume() >= Self::CAPACITY || self.tilt > 0.05 { return false; }
        let Some(target) = bed.hit(eye.p, eye.forward()) else { return false };
        self.target = target;
        self.direction = unit(cross(Y, eye.right()));
        let cell = &bed.cells[bed.at(target.xz()) as usize];
        self.resistance = cell.moisture * 0.32 + if cell.cover() == CLAY { 0.41 } else { 0. };
        self.progress = 0.;
        self.strokes += 1;
        true
    }
    fn hold(&self, eye: Eye) -> Pose {
        let tilt = self.tilt;
        let (f, u, r) = (eye.forward(), eye.top(), eye.right());
        let mut heel = eye.p + f * 0.735 + r * 0.353 - u * 0.307;
        heel += unit(cross(Y, r)) * (tilt * 0.298) + Y * (tilt * 0.044) + r * tilt * 0.086;
        let angle = 0.446 - tilt * 0.206;
        let blade = unit(f * angle.cos() + u * angle.sin() - r * 0.187);
        let mut right = unit(cross(blade, u));
        let roll = tilt * 1.42;
        right = right * roll.cos() + cross(right, blade) * roll.sin();
        Pose { tip: heel + blade * Self::LENGTH, heel, right }
    }
    fn cut(&self, f: f32) -> Pose {
        let depth = (0.155 - 0.064 * self.resistance) * max(0., (PI * f).sin()).powf(0.8);
        let tip = self.target + self.direction * ((f - 0.49) * 0.436) - Y * depth;
        let side = cross(self.direction, Y);
        let slope = unit(self.direction + Y * blend(-0.87, -0.54, f) - side * 0.27);
        Pose { tip, heel: tip - slope * Self::LENGTH, right: unit(cross(slope, Y)) }
    }
    fn locate(&self, eye: Eye) -> Pose {
        if !self.busy() { return self.hold(eye); }
        let f = (self.progress - Self::REACH_TIME) / Self::SWEEP_TIME;
        if f < 0. { return interpolate(self.hold(eye), self.cut(0.), smooth(0., Self::REACH_TIME, self.progress)); }
        if f <= 1. { return self.cut(f); }
        let up = smooth(0., Self::LIFT_TIME, self.progress - Self::REACH_TIME - Self::SWEEP_TIME);
        let mut p = interpolate(self.cut(1.), self.hold(eye), up);
        let arc = Y * (0.16 * (up * PI).sin());
        p.heel += arc;
        p.tip += arc;
        p
    }
    /// Intersect the leading edge of the blade with the present surface.
    /// A rounded cross section leaves a deeper cut along the centreline.
    fn excavate(&mut self, bed: &mut Bed) {
        let pose = self.pose;
        let ahead = unit(pose.ahead()).xz();
        for id in nearby(pose.tip.xz(), Self::WIDTH * 0.6) {
            let c = &mut bed.cells[id];
            if c.fixed { continue; }
            let delta = c.site - pose.tip.xz();
            let lateral = dot(delta, pose.right.xz()) / (Self::WIDTH * 0.5);
            let front = dot(delta, ahead) + sq(lateral) * 0.048;
            if lateral.abs() > 1. || front > 0.012 || front < -0.048 { continue; }
            let lip = pose.tip.y + sq(lateral) * 0.062;
            let depth = c.elevation() - lip;
            if depth < 0.0002 { continue; }
            let amount = min(c.units(depth), Self::CAPACITY - self.load.volume());
            if amount < 1 { continue; }
            self.load += c.extract(amount);
            bed.touch(id);
        }
    }
    fn emit(&mut self, dt: f32, eye: Eye) {
        if self.load.volume() == 0 { self.release = 0.; return; }
        // Gravity clears the blade faster as its angle approaches vertical.
        let flow = smooth(0.13, 0.89, self.tilt);
        self.release += dt * 296. * flow;
        while self.release >= 1. && self.load.volume() != 0 {
            self.release -= 1.;
            let (pose, random) = (self.pose, &mut self.random);
            let matter = self.load.take(random.range(29000., 96000.) as Units);
            let radius = (matter.volume() as f32 / CUBIC_METRE as f32 * 0.2387324).cbrt();
            let edge = blend(pose.heel, pose.tip, random.range(0.41, 0.97)) - pose.right * (Self::WIDTH * 0.46) + pose.normal() * 0.024;
            let speed = 0.82;
            let spread = pose.right * random.range(-0.37, 0.37) + eye.forward() * random.range(-0.31, 0.29);
            let motion = spread + unit(cross(Y, eye.right())) * speed + Y * -0.24;
            random.skip(1);
            self.parcels.push(Parcel { p: edge + Y * radius, v: motion, matter, radius, age: 0., bounces: 0, seed: random.seed });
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
            let mut done = false;
            if id < 0 {
                self.escaped += p.matter;
                done = true;
            } else {
                let surface = bed.sample(id, p.p.xz());
                if p.p.y < surface + p.radius || p.age > 5. {
                    let c = &bed.cells[id as usize];
                    if p.bounces < 1 && p.v.y < -1.55 && c.moisture < 0.78 {
                        p.p.y = surface + p.radius;
                        p.v.y *= -0.13 * (1. - c.moisture);
                        p.v.x *= 0.52;
                        p.v.z *= 0.52;
                        p.bounces += 1;
                    } else {
                        if c.fixed {
                            let receiver = bed.receiving_cell(p.p.xz());
                            if !bed.deposit(receiver, p.matter) { self.escaped += p.matter; }
                        } else { bed.impact(p.p.xz(), p.radius, p.matter); }
                        done = true;
                    }
                }
            }
            if done { self.parcels.swap_remove(k); } else { k += 1; }
        }
    }
    pub fn advance(&mut self, bed: &mut Bed, eye: Eye, dt: f64) {
        self.remainder += dt;
        while self.remainder >= Self::TICK as f64 - 1e-9 {
            self.remainder -= Self::TICK as f64;
            if self.busy() {
                self.progress += Self::TICK;
                if self.progress > Self::REACH_TIME + Self::SWEEP_TIME + Self::LIFT_TIME { self.progress = -1.; }
            }
            let requested = if self.tipping && !self.busy() && self.equipped { 1. } else { 0. };
            self.tilt += clamp(requested - self.tilt, -Self::TICK * 3.75, Self::TICK * 4.12);
            self.pose = self.locate(eye);
            if self.progress >= Self::REACH_TIME && self.progress <= Self::REACH_TIME + Self::SWEEP_TIME { self.excavate(bed); }
            if requested > 0. { self.emit(Self::TICK, eye); } else { self.release = 0.; }
            self.integrate(bed, Self::TICK);
            bed.settle();
        }
        self.pose = self.locate(eye);
        bed.update_meshes();
    }
}
