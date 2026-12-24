//! A winch: a clutch, two pairs of gears, a drum with a brake, and a rope that
//! runs over sheaves to a load. It takes from the shaft that drives it exactly
//! what the load, the rope and the rubbing ask for.
use crate::error::Res;
use crate::machine::Model;
use crate::materials;
use crate::math::{V2, V3, length_squared, v2};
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
    /// The rope has lost what guides or holds it.
    pub adrift: bool,
}
impl Gearing {
    /// `gone` marks the parts that broke off. It may be empty.
    pub fn of(m: &Model, gone: &[bool]) -> Res<Gearing> {
        let z = |n: &str| m.size(n);
        let density = |n: &str| materials::named(n).map_or(0., |s| s.density as f64);
        let turns = |n: &str| m.joint(n).map(|j| m.weigh(j, gone, density).1);
        let lost = |f: &dyn Fn(&str, &str) -> bool| m.parts.iter().zip(gone).any(|(p, gone)| *gone && f(&m.joints[p.joint].name, &p.name));
        let between = z("first pinion teeth")? / z("first wheel teeth")?;
        let ratio = between * z("second pinion teeth")? / z("second wheel teeth")?;
        let (drum, sheave) = (z("drum radius")? + z("rope radius")?, z("sheave radius")? + z("rope radius")?);
        // The rope makes the sheaves turn with the drum.
        let wheels = turns("near sheave")? + turns("far sheave")?;
        let felt = turns("input")? + turns("counter")? * between * between + (turns("drum")? + wheels * (drum / sheave).powi(2)) * ratio * ratio;
        // Any broken wheel or shaft on the way parts the drum from the engine.
        let broken = lost(&|joint, name| matches!(joint, "input" | "counter") || matches!(name, "second wheel" | "drum shaft" | "drum keys"));
        let loose = lost(&|joint, name| joint == "brake" || matches!(name, "brake drum" | "brake post" | "brake post pin" | "drum shaft" | "drum keys"));
        // Without a drum, a sheave or a hook nothing holds the rope.
        let adrift = lost(&|joint, name| matches!(joint, "near sheave" | "far sheave" | "hook") || name.contains("sheave") || matches!(name, "drum" | "drum shaft"));
        Ok(Gearing { ratio, between, drum, sheave, turns: felt.max(0.002), clutch: if broken { 0. } else { 120. }, brake: if loose { 0. } else { 700. }, adrift })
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
impl Load {
    fn motion(&self) -> f64 { 0.5 * self.kg * self.speed * self.speed + self.swing() }
    fn swing(&self) -> f64 { 0.5 * self.kg * length_squared(self.drift) as f64 }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Work {
    /// Joules taken from the shaft, and where they went. `ground` also counts
    /// what the sheave took from a load that was hauled against it.
    pub taken: f64, pub slipped: f64, pub gears: f64, pub sheaves: f64, pub rope: f64, pub brake: f64, pub ground: f64,
    /// Given by blows, less what a load took along that came off.
    pub struck: f64,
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
    /// Inertia of what another machine has fixed to the input shaft.
    pub carries: f64,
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
        let gearing = Gearing::of(model, &[])?;
        let radius = model.size("rope radius")?;
        let area = PI * radius * radius;
        // Three strands leave a good part of the round empty, and twist gives way.
        let cord = &materials::CORD;
        let rope = Rope { stiffness: 0.7 * area * cord.modulus as f64, strength: 0.7 * area * cord.strength as f64, damping: 0.08, slack: 0., parted: false };
        let mut w = Winch { gearing, shaft: Shaft::new(gearing.turns), rope, reach, load, clutch: 0., brake: 1., work: Work::default(), pull: 0., carries: 0., dropped: false, gravity };
        // A few turns stay on the drum. The rest just reaches the hook.
        w.shaft.angle = 1.2 / (gearing.drum * gearing.ratio);
        w.rope.slack = w.span();
        Ok(w)
    }
    pub fn surround(&mut self, gravity: f64) { self.gravity = gravity; }
    /// Parts broke off. What is left carries on as far as it can.
    pub fn refit(&mut self, model: &Model, gone: &[bool]) -> Res {
        let before = self.shaft.energy();
        self.gearing = Gearing::of(model, gone)?;
        self.shaft.inertia = self.gearing.turns + self.carries;
        // Every part took its own share of the motion along.
        self.work.taken -= before - self.shaft.energy();
        if self.gearing.adrift { self.cut(); }
        Ok(())
    }
    /// Fix something to the input shaft that turns with it from now on.
    pub fn carry(&mut self, inertia: f64) {
        let before = self.shaft.energy();
        self.carries = inertia;
        self.shaft.inertia = self.gearing.turns + inertia;
        self.work.taken += self.shaft.energy() - before;
    }
    /// The rope comes apart, and with it goes the load.
    pub fn cut(&mut self) {
        if self.rope.parted { return; }
        self.work.rope += self.rope.energy(self.span());
        (self.rope.parted, self.dropped) = (true, true);
    }
    pub fn drum(&self) -> f64 { self.shaft.angle * self.gearing.ratio }
    pub fn counter(&self) -> f64 { self.shaft.angle * self.gearing.between }
    pub fn wound(&self) -> f64 { self.drum() * self.gearing.drum }
    /// From the last sheave to the hook, along the rope.
    fn line(&self) -> f64 { (self.reach.top - self.load.height).hypot((length_squared(self.load.sway) as f64).sqrt()) }
    pub fn span(&self) -> f64 { self.reach.lead + self.line() }
    /// Joules gained by the load against gravity.
    pub fn lifted(&self) -> f64 { self.load.kg * self.gravity * (self.load.height - self.load.rest) }
    pub fn stored(&self) -> f64 { self.shaft.energy() + self.load.motion() + self.lifted() + self.rope.energy(self.span()) }
    /// Everything it took and neither lost nor stored. Zero if the books are right.
    pub fn balance(&self, first: f64) -> f64 { self.work.taken + self.work.struck - self.work.lost() - (self.stored() - first) }
    /// A blow against the load or the hook, in newton seconds.
    pub fn shove(&mut self, push: V3) {
        let l = &mut self.load;
        if l.kg <= 0. { return; }
        let before = l.motion();
        l.drift += v2(push.x, push.z) / l.kg as f32;
        l.speed += push.y as f64 / l.kg;
        self.work.struck += l.motion() - before;
    }
    /// A blow against something that turns, in newton metre seconds on the input shaft.
    pub fn nudge(&mut self, turn: f64) {
        let before = self.shaft.energy();
        self.shaft.speed += turn / self.shaft.inertia;
        self.work.struck += self.shaft.energy() - before;
    }
    /// From now on this much hangs on the hook, which can sink down to `rest`.
    pub fn hang(&mut self, kg: f64, rest: f64) {
        let before = self.stored();
        (self.load.kg, self.load.rest) = (kg, rest);
        self.work.struck += self.stored() - before;
    }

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
        // How much of a pull along the rope lifts the load, and how much brings it back under the sheave.
        let line = self.line();
        let (up, aside) = ((self.reach.top - self.load.height) / line, self.load.sway / line as f32);
        let parting = (aside.x * self.load.drift.x + aside.y * self.load.drift.y) as f64;
        let (span, rate) = (self.span(), hauled - up * self.load.speed + parting);
        let still = self.rope.energy(span);
        let was = self.rope.parted;
        // The pull in the middle of the step does the work of the whole step.
        let pull = self.rope.pull(span + 0.5 * rate * dt, rate, self.load.kg);
        if self.rope.parted && !was { self.work.rope += still; self.dropped = true; }
        self.pull = pull;
        // It is heavier to pull over a sheave than to let down over it.
        let bend = (1. + Self::BEND * (hauled * 200.).clamp(-1., 1.)).powi(2);
        let at_drum = pull * bend;

        let l = &mut self.load;
        let rise = l.speed;
        let lift = pull * up;
        l.speed += (lift / l.kg.max(1e-6) - self.gravity) * dt;
        let mut climb = 0.5 * (rise + l.speed) * dt;
        if l.height + climb <= l.rest && l.speed < 0. {
            climb = l.rest - l.height;
            // The ground takes the rest of the fall and the weight.
            self.work.ground += 0.5 * l.kg * rise * rise + (lift - l.kg * self.gravity) * climb;
            l.speed = 0.;
        }
        // The hook can't pass the sheave. From there on the rope only stretches.
        let roof = self.reach.top - g.sheave;
        if l.height + climb >= roof && l.speed > 0. {
            climb = roof - l.height;
            self.work.ground += 0.5 * l.kg * rise * rise + (lift - l.kg * self.gravity) * climb;
            l.speed = 0.;
        }
        l.height += climb;
        // Off the ground it swings: a tight rope pulls it back, a slack one lets it fly.
        let before = l.swing();
        if l.height > l.rest + 1e-4 { l.drift -= aside * (pull / l.kg.max(1e-6) * dt) as f32 + l.drift * (0.18 * dt) as f32; }
        else { self.work.ground += before; l.drift = v2(0., 0.); }
        let swung = if l.height > l.rest + 1e-4 { l.swing() - before } else { 0. };
        l.sway += l.drift * dt as f32;

        let from = self.shaft.angle;
        // Teeth and bearings always rub, the brake when it is pressed on.
        let (teeth, brake) = (0.12 + Self::TEETH * at_drum * reach, self.brake * g.brake * g.ratio);
        let (_, heat) = self.shaft.turn_against(-at_drum * reach, teeth + brake, dt);
        self.work.gears += heat * teeth / (teeth + brake);
        self.work.brake += heat * brake / (teeth + brake);
        // The rope is tied to the drum. Once all of it is off, the drum has to stop.
        if self.shaft.angle < 0. && !self.rope.parted {
            self.work.rope += self.shaft.energy() + at_drum * reach * self.shaft.angle;
            (self.shaft.angle, self.shaft.speed) = (0., 0.);
        }
        let wound = (self.shaft.angle - from) * reach;
        self.work.sheaves += (at_drum - pull) * wound;
        // What the drum gave and neither the load nor the stretch took went
        // onto the drum with the stretched rope, or warmed its fibres.
        self.rope.wind(wound, span);
        let now = self.rope.energy(self.span());
        self.work.rope += pull * wound - lift * climb - swung - (now - if self.rope.parted { 0. } else { still });
        taken
    }
}
