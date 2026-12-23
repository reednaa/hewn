//! Things that turn and what joins them: shafts, cranks, cams, gears,
//! clutches, brakes and rope drums. Angles are in radians, turning force in
//! newton metres. Everything runs in double precision, because an engine turns
//! many thousand times and its energy has to add up.
use std::f64::consts::PI;

/// Whatever turns as one. Gears that mesh share a shaft here, each at its ratio.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shaft { pub angle: f64, pub speed: f64, pub inertia: f64 }
impl Shaft {
    pub fn new(inertia: f64) -> Shaft { Shaft { inertia, ..Shaft::default() } }
    pub fn energy(&self) -> f64 { 0.5 * self.inertia * self.speed * self.speed }
    /// Add a wheel that turns `ratio` times as fast.
    pub fn geared(mut self, inertia: f64, ratio: f64) -> Shaft { self.inertia += inertia * ratio * ratio; self }
    /// Turn under a torque. Returns the work it did.
    pub fn turn(&mut self, torque: f64, dt: f64) -> f64 {
        let before = self.speed;
        self.speed += torque / self.inertia * dt;
        let way = 0.5 * (before + self.speed) * dt;
        self.angle += way;
        torque * way
    }
    /// Turn under a torque against a bearing or a brake that holds up to
    /// `limit`. Below that it doesn't move at all. Returns the work of the
    /// torque and the heat of the rubbing.
    pub fn turn_against(&mut self, torque: f64, limit: f64, dt: f64) -> (f64, f64) {
        let give = dt / self.inertia;
        let hold = grip(self.speed + torque * give, give, limit);
        let before = self.angle;
        self.turn(torque - hold, dt);
        let way = self.angle - before;
        (torque * way, hold * way)
    }
}
/// Inertia of a solid disc or of a ring between two radii.
pub fn ring(mass: f64, inner: f64, outer: f64) -> f64 { 0.5 * mass * (inner * inner + outer * outer) }

/// A crank and rod that turn a push into rotation. Angle zero is the top.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Crank { pub throw: f64, pub rod: f64 }
impl Crank {
    /// Height of the far end above the shaft, and how fast it changes with the
    /// angle, once and twice.
    pub fn slide(&self, a: f64) -> (f64, f64, f64) {
        let (s, c) = a.sin_cos();
        let (r, l) = (self.throw, self.rod);
        let k = (l * l - r * r * s * s).sqrt();
        let first = -r * s - r * r * s * c / k;
        let second = -r * c - r * r * (c * c - s * s) / k - (r * r * s * c).powi(2) / (k * k * k);
        (r * c + k, first, second)
    }
    pub fn top(&self) -> f64 { self.throw + self.rod }
    /// Inertia that a sliding mass adds at an angle, and its slope.
    pub fn felt(&self, mass: f64, a: f64) -> (f64, f64) {
        let (_, d, e) = self.slide(a);
        (mass * d * d, 2. * mass * d * e)
    }
}

/// A cam that lifts whatever rides on it, once in each turn.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cam { pub middle: f64, pub half: f64, pub lift: f64 }
impl Cam {
    /// A cam that opens at one angle and closes at another.
    pub fn between(opens: f64, closes: f64, lift: f64) -> Cam { Cam { middle: 0.5 * (opens + closes), half: 0.5 * (closes - opens), lift } }
    pub fn at(&self, a: f64) -> f64 {
        let d = (a - self.middle + PI).rem_euclid(2. * PI) - PI;
        if d.abs() >= self.half { 0. } else { self.lift * (0.5 * PI * d / self.half).cos().powi(2) }
    }
}

/// Torque of a joint that rubs: a clutch, a brake or a bearing. It holds until
/// more than `limit` pulls on it, then it slips and turns the rest into heat.
/// `gap` is the difference in speed without it, `give` how fast a newton metre
/// closes that gap in one step.
#[inline] pub fn grip(gap: f64, give: f64, limit: f64) -> f64 { if give <= 0. { 0. } else { (gap / give).clamp(-limit, limit) } }
/// Couple two shafts by friction for one step, after both have felt their own
/// torques. Returns the heat made between them.
pub fn clutch(a: &mut Shaft, b: &mut Shaft, limit: f64, dt: f64) -> f64 {
    if limit <= 0. { return 0.; }
    let gap = a.speed - b.speed;
    let t = grip(gap, (1. / a.inertia + 1. / b.inertia) * dt, limit);
    let before = a.energy() + b.energy();
    a.speed -= t / a.inertia * dt;
    b.speed += t / b.inertia * dt;
    (before - a.energy() - b.energy()).max(0.)
}
/// Hold a shaft against its frame for one step. Returns the heat.
pub fn drag(a: &mut Shaft, limit: f64, dt: f64) -> f64 {
    let before = a.energy();
    a.speed -= grip(a.speed, dt / a.inertia, limit) / a.inertia * dt;
    before - a.energy()
}

/// Weights that fly outwards as they turn and push a sleeve against a spring.
/// The sleeve closes a valve, so a machine holds its speed by itself.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Governor {
    /// Speed at which the valve is half shut, and the share of it between open and shut.
    pub speed: f64, pub droop: f64,
    /// Seconds that the sleeve lags behind.
    pub lag: f64,
    /// Where the valve stands: one is open.
    pub open: f64,
}
impl Governor {
    pub fn advance(&mut self, speed: f64, dt: f64) -> f64 {
        // The pull of the weights grows with the square of the speed.
        let pull = (speed / self.speed).powi(2);
        let want = (0.5 - (pull - 1.) / (2. * self.droop)).clamp(0., 1.);
        self.open += (want - self.open) * (1. - (-dt / self.lag).exp());
        self.open
    }
}

/// A rope that stretches, swings back and parts when it is pulled too hard.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rope {
    /// Force that would stretch it to twice its length, and the force that parts it.
    pub stiffness: f64, pub strength: f64,
    /// Share of critical damping within its fibres.
    pub damping: f64,
    /// Length without load between its two ends.
    pub slack: f64,
    pub parted: bool,
}
impl Rope {
    /// Pull at both ends when it spans `length` and grows by `rate`, with `mass`
    /// hanging on it. A rope cannot push.
    pub fn pull(&mut self, length: f64, rate: f64, mass: f64) -> f64 {
        if self.parted || length <= self.slack || self.slack <= 0. { return 0.; }
        let k = self.stiffness / self.slack;
        let force = (k * (length - self.slack) + 2. * self.damping * (k * mass).sqrt() * rate).max(0.);
        if force > self.strength { self.parted = true; return 0.; }
        force
    }
    /// Wind a stretched piece onto a drum, or let it off again. The piece takes
    /// its share of the stretch along, so it was shorter than it looks.
    pub fn wind(&mut self, piece: f64, length: f64) {
        self.slack -= piece / if self.slack > 0. { (length / self.slack).max(1.) } else { 1. };
    }
    pub fn energy(&self, length: f64) -> f64 {
        if self.parted || length <= self.slack || self.slack <= 0. { 0. } else { 0.5 * self.stiffness / self.slack * (length - self.slack).powi(2) }
    }
}
