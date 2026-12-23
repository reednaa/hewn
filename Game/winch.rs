//! A winch: a clutch, two pairs of gears, a drum with a brake, and a rope that
//! runs over sheaves to a load. It takes from the shaft that drives it exactly
//! what the load, the rope and the rubbing ask for.
use crate::error::Res;
use crate::machine::Model;
use crate::materials;
use crate::math::{V2, v2};
use crate::rotation::*;
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, Default)]
pub struct Gearing {
    /// Turns of the drum for each turn of the shaft, and of the wheel between them.
    pub ratio: f64, pub between: f64,
    /// From the middle of the drum and of a sheave to the middle of the rope.
    pub drum: f64, pub sheave: f64,
    /// Everything that turns, as the input shaft feels it.
    pub turns: f64,
    /// Newton metres the clutch and the brake can hold when fully on.
    pub clutch: f64, pub brake: f64,
}
impl Gearing {
    pub fn of(m: &Model) -> Res<Gearing> {
        let z = |n: &str| m.size(n);
        let density = |n: &str| materials::named(n).map_or(0., |s| s.density as f64);
        let turns = |n: &str| m.joint(n).map(|j| m.weigh(j, density).1);
        let between = z("first pinion teeth")? / z("first wheel teeth")?;
        let ratio = between * z("second pinion teeth")? / z("second wheel teeth")?;
        let (drum, sheave) = (z("drum radius")? + z("rope radius")?, z("sheave radius")? + z("rope radius")?);
        // The rope makes the sheaves turn with the drum.
        let wheels = turns("near sheave")? + turns("far sheave")?;
        let felt = turns("input")? + turns("counter")? * between * between + (turns("drum")? + wheels * (drum / sheave).powi(2)) * ratio * ratio;
        Ok(Gearing { ratio, between, drum, sheave, turns: felt.max(0.002), clutch: 120., brake: 700. })
    }
}

/// Where the rope runs: up from the drum, across, and down to the hook.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reach {
    /// Metres of rope from the drum to the far side of the last sheave, and the height there.
    pub lead: f64, pub top: f64,
}

/// What hangs on the hook.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Load {
    pub kg: f64,
    /// Height of the hook when the load stands on the ground, now, and its speed.
    pub rest: f64, pub height: f64, pub speed: f64,
    /// Swing to the sides, in metres and metres per second.
    pub sway: V2, pub drift: V2,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Work {
    /// Joules taken from the shaft, and where they went.
    pub taken: f64, pub slipped: f64, pub gears: f64, pub sheaves: f64, pub rope: f64, pub brake: f64, pub ground: f64,
}
impl Work { pub fn lost(&self) -> f64 { self.slipped + self.gears + self.sheaves + self.rope + self.brake + self.ground } }

#[derive(Clone, Debug)]
pub struct Winch {
    pub gearing: Gearing,
    /// The input shaft with all it drives. Its angle counts from an empty turn.
    pub shaft: Shaft,
    pub rope: Rope, pub reach: Reach,
    pub load: Load,
    /// How far the clutch and the brake are pressed on, from zero to one.
    pub clutch: f64, pub brake: f64,
    pub work: Work,
    /// Pull on the hook in newtons.
    pub pull: f64,
    /// The load came off, with this speed.
    pub dropped: bool,
    gravity: f64,
}
impl Winch {
    /// Work lost where the rope bends over a sheave.
    const BEND: f64 = 0.04;
    /// Work lost in two pairs of teeth and their bearings.
    const TEETH: f64 = 0.05;

    pub fn new(model: &Model, reach: Reach, load: Load, gravity: f64) -> Res<Winch> {
        let gearing = Gearing::of(model)?;
        let radius = model.size("rope radius")?;
        let area = PI * radius * radius;
        // Three strands leave a good part of the round empty, and twist gives way.
        let cord = &materials::CORD;
        let rope = Rope { stiffness: 0.7 * area * cord.modulus as f64, strength: 0.7 * area * cord.strength as f64, damping: 0.08, slack: 0., parted: false };
        let mut w = Winch { gearing, shaft: Shaft::new(gearing.turns), rope, reach, load, clutch: 0., brake: 1., work: Work::default(), pull: 0., dropped: false, gravity };
        // A few turns stay on the drum. The rest just reaches the hook.
        w.shaft.angle = 1.2 / (gearing.drum * gearing.ratio);
        w.rope.slack = w.span();
        Ok(w)
    }
    pub fn surround(&mut self, gravity: f64) { self.gravity = gravity; }
    pub fn drum(&self) -> f64 { self.shaft.angle * self.gearing.ratio }
    pub fn counter(&self) -> f64 { self.shaft.angle * self.gearing.between }
    pub fn wound(&self) -> f64 { self.drum() * self.gearing.drum }
    pub fn span(&self) -> f64 { self.reach.lead + self.reach.top - self.load.height }
    /// Joules gained by the load against gravity.
    pub fn lifted(&self) -> f64 { self.load.kg * self.gravity * (self.load.height - self.load.rest) }
    pub fn stored(&self) -> f64 { self.shaft.energy() + 0.5 * self.load.kg * self.load.speed * self.load.speed + self.lifted() + self.rope.energy(self.span()) }
    /// Everything it took and neither lost nor stored. Zero if the books are right.
    pub fn balance(&self, first: f64) -> f64 { self.work.taken - self.work.lost() - (self.stored() - first) }
    /// A blow against the load, in newton seconds.
    pub fn shove(&mut self, push: V2) { if self.load.kg > 0. && !self.dropped { self.load.drift += push / self.load.kg as f32; } }

    /// One small step. `drive` is the shaft at the other face of the clutch.
    /// Returns the work taken out of it.
    pub fn step(&mut self, drive: &mut Shaft, dt: f64) -> f64 {
        let g = self.gearing;
        let reach = g.drum * g.ratio;
        let before = drive.energy();
        if self.clutch > 0. { self.work.slipped += clutch(drive, &mut self.shaft, self.clutch * g.clutch, dt); }
        let taken = before - drive.energy();
        self.work.taken += taken;

        // Winding shortens the rope, lifting shortens the way it has to span.
        let hauled = self.shaft.speed * reach;
        let (span, rate) = (self.span(), hauled - self.load.speed);
        let still = self.rope.energy(span);
        let was = self.rope.parted;
        let pull = self.rope.pull(span, rate, self.load.kg);
        if self.rope.parted && !was { self.work.rope += still; self.dropped = true; }
        self.pull = pull;
        // It is heavier to pull over a sheave than to let down over it.
        let bend = (1. + Self::BEND * (hauled * 200.).clamp(-1., 1.)).powi(2);
        let at_drum = pull * bend;

        let l = &mut self.load;
        let rise = l.speed;
        l.speed += (pull / l.kg.max(1e-6) - self.gravity) * dt;
        let mut climb = 0.5 * (rise + l.speed) * dt;
        if l.height + climb <= l.rest && l.speed < 0. {
            climb = l.rest - l.height;
            // The ground takes the rest of the fall and the weight.
            self.work.ground += 0.5 * l.kg * rise * rise + (pull - l.kg * self.gravity) * climb;
            l.speed = 0.;
        }
        l.height += climb;
        // It swings as a weight on the free part of the rope.
        let line = (self.reach.top - l.height).max(0.3);
        if l.height > l.rest + 1e-4 { l.drift -= l.sway * (self.gravity / line * dt) as f32 + l.drift * (0.18 * dt) as f32; }
        else { l.drift = v2(0., 0.); }
        l.sway += l.drift * dt as f32;

        let from = self.shaft.angle;
        // Teeth and bearings always rub, the brake when it is pressed on.
        let (teeth, brake) = (0.12 + Self::TEETH * at_drum * reach, self.brake * g.brake * g.ratio);
        let (_, heat) = self.shaft.turn_against(-at_drum * reach, teeth + brake, dt);
        self.work.gears += heat * teeth / (teeth + brake);
        self.work.brake += heat * brake / (teeth + brake);
        let wound = (self.shaft.angle - from) * reach;
        self.work.sheaves += (at_drum - pull) * wound;
        // What the drum gave and neither the load nor the stretch took went
        // onto the drum with the stretched rope, or warmed its fibres.
        self.rope.wind(wound, span);
        let now = self.rope.energy(self.span());
        self.work.rope += pull * (wound - climb) - (now - if self.rope.parted { 0. } else { still });
        taken
    }
}
