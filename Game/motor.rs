//! An engine that turns fuel into rotation. The gas pushes the piston, the
//! crank turns the push, cams open the valves, a carburettor mixes petrol into
//! the air it draws, a spark lights it. Every number comes from the model and
//! the laws of `Engine/`. Nothing here knows what the next stroke should be.
use crate::burning::{Chamber, Drum, Flame, Zones};
use crate::error::Res;
use crate::gas::*;
use crate::machine::Model;
use crate::materials;
use crate::math::{V3, v3};
use crate::medium::Medium;
use crate::rotation::*;
use std::f64::consts::{PI, TAU};

/// Seconds of one step of the gas and the crank.
pub const TICK: f64 = 5e-5;
const CYCLE: f64 = 2. * TAU;

/// What someone does at the levers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Levers {
    /// Newton metres on the starting handle.
    pub handle: f64,
    pub spark: bool,
    /// Limits the governor. One is fully open.
    pub throttle: f64,
}
impl Default for Levers { fn default() -> Levers { Levers { handle: 0., spark: true, throttle: 1. } } }

/// Joules that came in, went out and changed form since the engine was built.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ledger {
    /// Bound in the petrol that was drawn in, and set free by the flame.
    pub fuel: f64, pub burned: f64,
    /// Carried by the air drawn in, and by what left through the pipe or past the rings.
    pub drawn: f64, pub exhaust: f64,
    pub walls: f64, pub rubbing: f64, pub handle: f64,
    /// Work of the gas on the piston, against the air behind it.
    pub gas: f64, pub behind: f64,
    /// Given to whatever the shaft drives.
    pub work: f64,
    /// Piston and rod against gravity.
    pub lifted: f64,
}
/// The four strokes, by crank angle.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stroke { Power, Exhaust, Intake, Compression }
impl Stroke {
    pub const NAMES: [&str; 4] = ["Power", "Exhaust", "Intake", "Compression"];
    pub fn name(self) -> &'static str { Self::NAMES[self as usize] }
}

/// Sizes and masses taken from the model.
#[derive(Clone, Copy, Debug, Default)]
pub struct Build {
    pub crank: Crank,
    pub bore: f64, pub area: f64, pub stroke: f64,
    /// Heights of the crankshaft, of the crown above the pin and of the roof.
    pub axis: f64, pub crown: f64, pub roof: f64,
    pub intake: Cam, pub exhaust: Cam,
    pub valve: f64, pub port: f64, pub throat: f64, pub pipe: f64,
    pub spark: V3,
    /// Kilograms that slide, and the inertia that turns with the crank.
    pub slides: f64, pub turns: f64,
    pub handle: f64,
    /// Heat that warms the cylinder by a degree, and its surface in the wind.
    pub warms: f64, pub fins: f64,
    /// Thinnest wall around the gas, and the pressure that would burst it.
    pub wall: f64, pub bursts: f64,
}
impl Build {
    pub fn of(m: &Model) -> Res<Build> {
        let z = |n: &str| m.size(n);
        let density = |n: &str| materials::named(n).map_or(0., |s| s.density as f64);
        let weigh = |n: &str| m.joint(n).map(|j| m.weigh(j, density));
        let (bore, stroke, rod) = (z("bore")?, z("stroke")?, z("rod length")?);
        let throw = 0.5 * stroke;
        // The big end goes round with the pin, the small end up and down.
        let (rod_kg, _) = weigh("rod")?;
        let heart = m.parts.iter().filter(|p| p.joint == m.joint("rod").unwrap_or(0)).fold((0., 0.), |a, p| { let kg = p.kg(density(&p.material)); (a.0 + kg, a.1 + kg * p.centre.y as f64) });
        let axis = z("crank height")?;
        let upper = if heart.0 > 0. { ((heart.1 / heart.0 - axis - throw) / rod).clamp(0., 1.) } else { 0.35 };
        let cam = |name: &str| -> Res<Cam> { let (a, b) = (z(&format!("{name} opens"))?, z(&format!("{name} closes"))?); Ok(Cam::between(0.5 * a, 0.5 * b, z("valve lift")?)) };
        let hot = |name: &str| m.parts.iter().filter(|p| p.name.contains(name)).map(|p| p.kg(density(&p.material)) * materials::named(&p.material).map_or(0., |s| s.capacity as f64)).sum::<f64>();
        let wall = z("barrel wall")? + z("liner wall")?;
        Ok(Build {
            crank: Crank { throw, rod }, bore, area: PI * bore * bore / 4., stroke, axis, crown: z("crown height")?, roof: z("deck height")? + z("chamber height")?,
            intake: cam("intake")?, exhaust: cam("exhaust")?,
            valve: z("valve radius")?, port: z("port radius")?, throat: z("throat radius")?, pipe: z("exhaust pipe radius")?,
            spark: v3(z("spark x")? as f32, z("spark y")? as f32, 0.),
            slides: weigh("piston")?.0 + rod_kg * upper,
            turns: weigh("crank")?.1 + rod_kg * (1. - upper) * throw * throw + 0.25 * weigh("cam")?.1,
            handle: weigh("handle")?.1.max(0.02),
            warms: (hot("barrel") + hot("liner") + hot("head") + hot("piston")).max(2000.),
            fins: 0.45,
            wall, bursts: materials::CAST_IRON.strength as f64 * wall / (0.5 * bore),
        })
    }
    /// Height of the crown of the piston.
    pub fn top(&self, angle: f64) -> f64 { self.axis + self.crank.slide(angle).0 + self.crown }
    pub fn volume(&self, angle: f64) -> f64 { self.area * (self.roof - self.top(angle)) }
    pub fn swept(&self) -> f64 { self.area * self.stroke }
}

#[derive(Clone, Debug)]
pub struct Motor {
    pub build: Build,
    pub levers: Levers,
    /// Crankshaft with its flywheels. Angle zero is the top of a power stroke.
    pub shaft: Shaft,
    pub handle: Shaft,
    pub cylinder: Space, pub manifold: Space, pub pipe: Space,
    pub flame: Flame,
    pub governor: Governor,
    /// Kelvin of the metal around the gas.
    pub wall: f64,
    /// Kilograms of petrol in the tank.
    pub petrol: f64,
    pub ledger: Ledger,
    /// Square metres of a hole that shouldn't be there.
    pub breach: f64,
    /// The cylinder has burst.
    pub burst: bool,
    /// Pressure at the worst moment since the last look, and the last burst of exhaust.
    pub peak: f64, pub puff: Stream,
    /// Sparks and flames since the start.
    pub sparks: u32, pub fires: u32,
    /// Seconds since the last spark.
    pub since: f64,
    /// Seconds of one step. `TICK`, unless a test wants a finer one.
    pub tick: f64,
    outside: State, gravity: f64,
    owed: f64,
    /// First guesses for the temperatures.
    warm: [f64; 3],
}
impl Motor {
    /// Petrol a square metre of jet lets through, and the drop to the petrol in the bowl.
    const JET: f64 = 1.08e-6;
    const DROP: f64 = 0.0015;
    /// A second, tiny jet behind the throttle feeds the engine when that is shut.
    const IDLE: f64 = 7.2e-9;
    /// How far before the top the spark comes, in radians.
    const EARLY: f64 = 0.21;
    const KEPT: f64 = 1.3e-4;

    pub fn new(model: &Model, medium: Medium, angle: f64, litres: f64) -> Res<Motor> {
        let build = Build::of(model)?;
        let outside = State::of(medium, 293.);
        let shaft = Shaft { angle, ..Shaft::new(build.turns) };
        Ok(Motor {
            build, levers: Levers::default(), shaft, handle: Shaft { angle, ..Shaft::new(build.handle) },
            cylinder: Space::filled(build.volume(angle), &outside), manifold: Space::filled(Self::KEPT, &outside), pipe: Space::filled(1.1e-3, &outside),
            flame: Flame::default(), governor: Governor { speed: 31.4, droop: 0.05, lag: 0.12, open: 1. },
            wall: 293., petrol: litres * 1e-3 * materials::PETROL.density as f64, ledger: Ledger::default(), breach: 0., burst: false,
            peak: 0., puff: Stream::default(), sparks: 0, fires: 0, since: 1e9, tick: TICK, outside, gravity: -medium.gravity.y as f64, owed: 0., warm: [293.; 3],
        })
    }
    /// The air around the engine. It can thin out or go.
    pub fn surround(&mut self, medium: Medium) { self.outside = State::of(medium, 293.); self.gravity = -medium.gravity.y as f64; }
    pub fn outside(&self) -> &State { &self.outside }
    /// Angle within the four strokes, from the top of the power stroke.
    pub fn phase(&self) -> f64 { self.shaft.angle.rem_euclid(CYCLE) }
    pub fn stroke(&self) -> Stroke { [Stroke::Power, Stroke::Exhaust, Stroke::Intake, Stroke::Compression][(self.phase() / PI) as usize & 3] }
    pub fn lift(&self, cam: &Cam) -> f64 { cam.at(0.5 * self.shaft.angle) }
    /// Where the crank is by now, between two steps.
    pub fn angle(&self) -> f64 { self.shaft.angle + self.shaft.speed * self.owed }
    pub fn rpm(&self) -> f64 { self.shaft.speed * 60. / TAU }
    pub fn gas(&self) -> State { self.cylinder.state_near(self.warm[0]) }
    pub fn zones(&self) -> Zones { self.flame.zones(&self.cylinder) }
    fn turning(&self, angle: f64) -> f64 { self.build.turns + self.build.crank.felt(self.build.slides, angle).0 }
    /// Energy that turns with the crank and slides with the piston.
    pub fn motion(&self) -> f64 { 0.5 * self.turning(self.shaft.angle) * self.shaft.speed * self.shaft.speed }
    /// Everything that came in and hasn't gone out or been stored. Zero if the
    /// books are right. `first` is `stored()` at the start.
    pub fn balance(&self, first: f64) -> f64 {
        let l = &self.ledger;
        l.fuel + l.drawn + l.handle + l.behind - l.exhaust - l.walls - l.rubbing - l.work - l.lifted - (self.stored() - first)
    }
    pub fn stored(&self) -> f64 { self.cylinder.joules + self.manifold.joules + self.pipe.joules + self.motion() + self.handle.energy() }

    /// Run for a time. `load` turns whatever is coupled to the shaft and
    /// returns the work it took, once for each step.
    pub fn advance(&mut self, dt: f64, mut load: impl FnMut(&mut Shaft, f64) -> f64) {
        self.owed += dt;
        let tick = self.tick;
        while self.owed >= tick - 1e-12 {
            self.owed -= tick;
            self.step(tick);
            // The coupled machine sees the crank with all that rides on it.
            let mut s = Shaft { inertia: self.turning(self.shaft.angle), ..self.shaft };
            self.ledger.work += load(&mut s, tick);
            self.shaft.speed = s.speed;
        }
    }
    fn opening(&self, cam: &Cam) -> f64 {
        let lift = self.lift(cam);
        // The ring between valve and seat, until the port itself is narrower.
        0.65 * (TAU * self.build.valve * lift).min(PI * self.build.port * self.build.port)
    }
    fn step(&mut self, dt: f64) {
        let b = self.build;
        self.since += dt;
        // Turn first. The gas does its work over the same small angle.
        let (a0, w0) = (self.shaft.angle, self.shaft.speed);
        let before = self.gas();
        let push = (before.pressure - self.outside.pressure) * b.area;
        let (_, slope, _) = b.crank.slide(a0);
        let weight = b.slides * self.gravity;
        // Rings, skirt and bearings rub harder the more the gas presses.
        let lean = (b.crank.throw * a0.sin() / b.crank.rod).abs();
        let rub = 1.6 + 0.045 * w0.abs() + (75. + 0.07 * push.abs() * lean) * slope.abs() + 0.012 * push.abs() * 0.022;
        let (turn, lost) = if w0 * w0 > 1. { (w0 * dt, rub * w0.abs() * dt) } else {
            // Close to standing still the torque decides which way it goes.
            let (m, d) = b.crank.felt(b.slides, a0);
            let torque = -(push + weight) * slope - 0.5 * d * w0 * w0;
            let mut s = Shaft { angle: a0, speed: w0 + torque / (b.turns + m) * dt, inertia: b.turns + m };
            let e = s.energy();
            drag(&mut s, rub, dt);
            (0.5 * (w0 + s.speed) * dt, e - s.energy())
        };
        let a1 = a0 + turn;
        let grown = b.volume(a1) - b.volume(a0);
        let work = self.cylinder.stretch(b.volume(a1));
        let behind = -self.outside.pressure * grown;
        let lifted = weight * (b.crank.slide(a1).0 - b.crank.slide(a0).0);
        self.ledger.gas += work;
        self.ledger.behind += behind;
        self.ledger.lifted += lifted;
        let energy = 0.5 * self.turning(a0) * w0 * w0 + work + behind - lifted;
        let lost = lost.min(energy.max(0.));
        let energy = energy - lost;
        self.ledger.rubbing += lost;
        let way = if turn != 0. { turn.signum() } else { w0.signum() };
        self.shaft.angle = a1;
        let inertia = self.turning(a1);
        if energy > 0. { self.shaft.speed = way * (2. * energy / inertia).sqrt(); }
        else {
            // It came to rest within this step, a hair before its energy ran out.
            self.shaft.speed = 0.;
            self.ledger.rubbing += energy;
        }
        self.crank_by_hand(inertia, dt);
        self.breathe(dt);
        self.fire(a0, dt);
        self.warm_up(dt);
        let p = self.gas().pressure;
        self.peak = self.peak.max(p);
        if p - self.outside.pressure > b.bursts { self.burst = true; }
    }
    /// The handle drives the crank through a dog that lets go by itself when
    /// the engine runs ahead of it.
    fn crank_by_hand(&mut self, inertia: f64, dt: f64) {
        let h = &mut self.handle;
        // An arm can only follow so fast.
        let force = self.levers.handle * (1. - h.speed / 14.).clamp(0., 1.);
        let e = h.energy();
        h.turn(force, dt);
        self.ledger.handle += h.energy() - e;
        let e = h.energy();
        drag(h, 0.35, dt);
        self.ledger.rubbing += e - h.energy();
        if h.speed > self.shaft.speed && self.levers.handle > 0. {
            let mut s = Shaft { inertia, ..self.shaft };
            self.ledger.rubbing += clutch(h, &mut s, f64::INFINITY, dt);
            self.shaft.speed = s.speed;
        }
    }
    fn breathe(&mut self, dt: f64) {
        let b = self.build;
        let air = self.outside;
        let open = self.governor.advance(self.shaft.speed, dt).min(self.levers.throttle);
        // The narrow throat speeds the air up and lowers its pressure, which
        // draws petrol out of the jet. Both follow the same square root.
        let throat = PI * b.throat * b.throat;
        let gap = (0.012 + 0.988 * open * open) * throat * 0.8;
        let drawn = vent(&mut self.manifold, &air, gap, dt);
        if drawn.kg < 0. {
            self.ledger.drawn -= drawn.joules;
            let speed = -drawn.kg / dt / (air.density.max(1e-9) * throat);
            let suction = 0.5 * air.density * speed * speed - Self::DROP * materials::PETROL.density as f64 * self.gravity;
            let hollow = (air.pressure - self.manifold.state_near(self.warm[2]).pressure).max(0.);
            if self.petrol > 0. {
                let kg = ((Self::JET * suction.max(0.).sqrt() + Self::IDLE * hollow.sqrt()) * (2. * materials::PETROL.density as f64).sqrt() * dt).min(self.petrol);
                self.petrol -= kg;
                let one = { let mut m = [0.; KINDS]; m[FUEL] = 1.; m };
                // Liquid petrol, warmed and turned into vapour by the air around it.
                let joules = kg * (energy(&one, air.temperature).0 + amount(&one) * air.temperature - VAPOUR);
                self.manifold.add(&one, kg, joules);
                self.ledger.fuel += joules;
            }
        } else { self.ledger.exhaust += drawn.joules; }
        let (inlet, outlet) = (self.opening(&b.intake), self.opening(&b.exhaust));
        flow(&mut self.manifold, &mut self.cylinder, inlet, dt);
        flow(&mut self.cylinder, &mut self.pipe, outlet, dt);
        let left = vent(&mut self.pipe, &air, 0.7 * PI * b.pipe * b.pipe, dt);
        self.ledger.exhaust += left.joules;
        self.puff = Stream { kg: left.kg / dt, joules: left.joules / dt };
        // A little always finds its way past the rings, and more through a hole.
        let past = vent(&mut self.cylinder, &air, 2.5e-7 + 0.62 * self.breach, dt);
        self.ledger.exhaust += past.joules;
    }
    fn fire(&mut self, before: f64, dt: f64) {
        let due = |a: f64| ((a + Self::EARLY) / CYCLE).floor();
        if due(self.shaft.angle) > due(before) && self.levers.spark {
            self.sparks += 1;
            self.since = 0.;
            if let Some(f) = Flame::spark(&self.cylinder, self.build.spark) { self.flame = f; self.fires += 1; }
        }
        if self.flame.lit {
            let b = self.build;
            let room = Drum { radius: 0.5 * b.bore, low: b.top(self.shaft.angle), high: b.roof };
            let whirl = 0.35 + 0.30 * self.shaft.speed.abs() * b.stroke / PI;
            let burned = self.flame.advance(&mut self.cylinder, &room, whirl, dt);
            self.ledger.burned += heating(burned);
        }
    }
    fn warm_up(&mut self, dt: f64) {
        let b = self.build;
        let s = self.gas();
        self.warm[0] = s.temperature;
        let height = self.cylinder.volume / b.area;
        let surface = 2. * b.area + PI * b.bore * height;
        let pace = self.shaft.speed.abs() * b.stroke / PI;
        let mut lost = 0.;
        let heat = wall_heat(&s, self.cylinder.volume, pace, self.wall) * surface * dt;
        self.cylinder.joules -= heat;
        lost += heat;
        // The pipe is long and narrow, so it takes a good part of the rest.
        let p = self.pipe.state_near(self.warm[1]);
        self.warm[1] = p.temperature;
        let heat = 45. * 0.13 * (p.temperature - self.wall) * dt;
        self.pipe.joules -= heat;
        lost += heat;
        // The warm inlet dries the mixture.
        let m = self.manifold.state_near(self.warm[2]);
        self.warm[2] = m.temperature;
        let heat = 60. * 0.02 * (m.temperature - self.wall) * dt;
        self.manifold.joules -= heat;
        lost += heat;
        self.ledger.walls += lost;
        let wind = 0.35 + 0.06 * self.shaft.speed.abs();
        self.wall += (lost - cooling(self.wall, &self.outside, wind) * b.fins * dt) / b.warms;
    }
    /// Space that the flame can fill right now.
    pub fn room(&self) -> Drum { Drum { radius: 0.5 * self.build.bore, low: self.build.top(self.angle()), high: self.build.roof } }
    /// Share of the chamber behind the flame.
    pub fn burnt(&self) -> f64 { if self.flame.lit { self.room().ball(self.flame.at, self.flame.radius).0 / self.cylinder.volume } else { spent(&self.cylinder.kg) } }
}
