pub use crate::forearm::*;
pub use crate::timber_dynamics::*;
pub mod anatomy {
pub use crate::circulation::anatomy::*;
pub use crate::player_physics::anatomy::*;
use super::*;
use crate::shaping::shaping::{self, Frame};
use crate::voronoi;
use std::collections::BTreeMap;
pub struct Target { pub label: &'static str, pub part: Part, pub at: V3, pub behind: bool }
pub const TARGET_COUNT: i32 = TARGETS.len() as i32;
pub const TARGETS: [Target; 33] = {
    const fn t(label: &'static str, part: Part, x: f32, y: f32, z: f32) -> Target { Target { label, part, at: v3(x, y, z), behind: false } }
    const fn rear(label: &'static str, part: Part, x: f32, y: f32, z: f32) -> Target { Target { label, part, at: v3(x, y, z), behind: true } }
    [t("Left lung", CHEST, -0.092, 0.042, 0.), t("Right lung", CHEST, 0.092, 0.042, 0.),
    t("Rib cage", CHEST, 0.083, 0.030, 0.), t("Heart", CHEST, -0.035, -0.049, -0.050),
    t("Liver", BELLY, 0.066, 0.067, -0.020), t("Stomach", BELLY, -0.047, 0.047, -0.036),
    t("Spleen", BELLY, -0.108, 0.068, 0.), rear("Left kidney", BELLY, -0.060, 0.019, 0.051),
    rear("Right kidney", BELLY, 0.060, 0.019, 0.051), t("Intestine", BELLY, 0.036, -0.047, 0.),
    t("Pelvis", HIPS, 0.082, -0.046, 0.), t("Bladder", HIPS, 0., -0.012, -0.037),
    t("Left upper arm", L_ARM, -0.033, 0., 0.), t("Right upper arm", R_ARM, 0.033, 0., 0.),
    t("Left forearm", L_FORE, -0.017, 0., 0.), t("Right tendon", R_FORE, 0.006, -0.066, -0.020),
    t("Left palm", L_HAND, -0.010, 0., 0.), t("Right palm", R_HAND, 0.010, 0., 0.),
    t("Left thigh", L_THIGH, 0., 0., 0.), t("Right thigh", R_THIGH, -0.035, 0., -0.030),
    t("Left knee", L_CALF, 0., 0.185, -0.038), t("Right knee", R_CALF, 0., 0.185, -0.038),
    t("Left shin", L_CALF, 0.008, 0., 0.), t("Right shin", R_CALF, -0.008, 0., 0.),
    t("Left foot", L_FOOT, 0., -0.011, 0.), t("Right foot", R_FOOT, 0., -0.011, 0.),
    rear("Spine", BELLY, 0., 0.013, 0.064), t("Neck", NECK, 0.033, -0.003, 0.),
    t("Left eye", HEAD, -0.032, 0., -0.078), t("Right eye", HEAD, 0.032, 0., -0.078),
    t("Skull", HEAD, 0.026, 0.045, 0.), t("Airway", NECK, 0., -0.003, -0.030),
    t("Forearm vein", L_FORE, -0.018, 0.012, -0.034)]
};
pub type Pose = [Frame; PARTS];
#[derive(Clone, Copy, Debug)]
pub struct Passage { pub initial: f32, pub energy: f32, pub part: i32, pub anchor: V3, pub spent: [f32; PARTS], pub center: [V3; PARTS] }
impl Default for Passage {
    fn default() -> Passage { Passage { initial: 0., energy: 0., part: -1, anchor: V3::ZERO, spent: [0.; PARTS], center: [V3::ZERO; PARTS] } }
}
#[derive(Clone)]
pub struct Human {
    pub care:crate::aid::Care,
    pub active: bool, pub practice: bool, pub inspect: bool, pub inside: bool,
    pub target: i32, pub orbit: f32, pub zoom: f32, pub vascular: bool,
    pub fluid: Blood, pub circuit: Circulation, pub physics: PlayerPhysics,
    pub view: Eye, pub pose: Pose, pub previous: Pose,
    pub stride: f32, pub moving: f32, pub crouch: f32, pub reach: f32, pub breath: f32,
    /// Share of ordinary air pressure that is missing around the head.
    pub thin: f32,
    /// Velocity of the whole body, so that a blow depends on how fast the two
    /// close on each other and not on who does the moving. Not saved.
    pub drift: V3,
    pub blood: f32, pub internal: f32, pub effort: f32,
    /// Tissue damage is local and persistent. The same fibre can only
    /// lose its remaining strength once, even across multiple sections.
    pub wounds: BTreeMap<i32, f32>, pub fibres: BTreeMap<i32, f32>, pub lost: [[f64; TISSUES]; PARTS],
    pub last_part: i32, pub last_tissue: i32, pub priority: i32,
    /// The skin this person wears, and the tool in each hand. Both are set
    /// whenever the person is drawn, and neither is saved.
    pub build: crate::skin::Build, pub hold: [Option<crate::skin::Hold>; 2],
    /// How far the hands are raised to what `place` gave them. Not saved.
    pub lift: f32,
}
impl Default for Human {
    fn default() -> Human {
        Human {
            care:Default::default(), active: false, practice: false, inspect: false, inside: false, target: 0, orbit: 0.22, zoom: 1., vascular: false,
            fluid: Default::default(), circuit: Default::default(), physics: Default::default(),
            view: Default::default(), pose: Default::default(), previous: Default::default(),
            stride: 0., moving: 0., crouch: 0., reach: 0., breath: 1., thin: 0., drift: V3::ZERO, blood: 1., internal: 0., effort: 0.,
            wounds: BTreeMap::new(), fibres: BTreeMap::new(), lost: [[0.; TISSUES]; PARTS],
            last_part: -1, last_tissue: AIR as i32, priority: -1,
            build: Default::default(), hold: [None; 2], lift: 0.,
        }
    }
}
/// The surface point of a section radially outside `p`, and the fraction
/// of the radius at which `p` lies. None beyond the ends of the section.
fn envelope(shape: &Section, p: V3) -> Option<(V3, f32)> {
    if p.y <= shape.front().y || p.y >= shape.back().y { return None; }
    let r = shape.slice(p.y);
    let radial = v3(p.x, 0., p.z - r.back);
    let f = (sq(radial.x / r.x) + sq(radial.z / r.z)).sqrt();
    Some((radial / f + v3(0., p.y, r.back), f))
}
/// Last site seen on a ray, to skip lookups while it stays in one cell.
#[derive(Clone, Copy, PartialEq)]
enum Seen { Air, Severed }
impl Human {
    pub const PITCH: f32 = Forearm::PITCH;
    pub fn site(id: i32) -> V3 {
        Self::PITCH * voronoi::site(v3(((id & 255) - 128) as f32, (((id >> 16) & 255) - 128) as f32, (((id >> 8) & 255) - 128) as f32))
    }
    pub fn address(part: Part, p: V3) -> i32 {
        let a = voronoi::address(p / Self::PITCH);
        ((part as i32) << 24) | ((a.y as i32 + 128) << 16) | ((a.z as i32 + 128) << 8) | (a.x as i32 + 128)
    }
    pub fn damage(&mut self, id: i32, t: Tissue, fraction: f32) {
        let part = (id >> 24) as usize;
        self.fluid.dirty = true;
        self.wounds.insert(id, fraction);
        let d = self.fibres.entry((((part * TISSUES + t) as i32) << 16) | (id & 65535)).or_insert(0.);
        if fraction > *d {
            self.lost[part][t] += (fraction - *d) as f64;
            *d = fraction;
        }
    }
    pub fn function(&self, part: Part, t: Tissue, budget: f32) -> f32 { 1. - saturate(self.lost[part][t] as f32 / budget) }
    pub fn sight(&self, i: usize) -> f32 { self.function(HEAD, if i != 0 { RIGHT_EYE } else { LEFT_EYE }, 9.) }
    pub fn pump(&self) -> f32 { self.function(CHEST, HEART, 85.) }
    pub fn lungs(&self) -> f32 {
        0.5 * (self.function(CHEST, LEFT_LUNG, 125.) + self.function(CHEST, RIGHT_LUNG, 125.)) * self.function(NECK, THROAT, 32.)
    }
    pub fn alert(&self) -> f32 {
        self.function(HEAD, BRAIN, 48.) * smooth(0.19, 0.82, self.blood) * smooth(0.08, 0.55, self.pump())
    }
    pub fn motor(&self) -> f32 { self.alert() * self.function(NECK, SPINAL, 10.) }
    pub fn limb(&self, p: Part) -> f32 {
        let muscle = if p == L_HAND || p == R_HAND { 75. } else { 360. };
        let bone=self.function(p,BONE,27.);
        let support=if self.care.splinted(p) {0.84*max(0.58,bone)}else{bone};
        self.function(p, MUSCLE, muscle) * self.function(p, TENDON, 12.) * self.function(p, NERVE, 10.) * support
    }
    pub fn grip(&self, i: usize) -> f32 { self.motor() * self.limb(L_ARM + i) * self.limb(L_FORE + i) * self.limb(L_HAND + i) }
    pub fn leg(&self, i: usize) -> f32 {
        let spine: f32 = [CHEST, BELLY, HIPS].iter().map(|&p| self.function(p, SPINAL, 10.)).product();
        self.motor() * spine * self.function(HIPS, BONE, 48.) * self.limb(L_THIGH + i) * self.limb(L_CALF + i) * self.limb(L_FOOT + i)
    }
    pub fn pace(&self) -> f32 {
        let (left, right) = (self.leg(0), self.leg(1));
        (0.37 * max(left, right) + 0.63 * min(left, right)) * (0.52 + 0.48 * self.breath)
    }
    pub fn draw(&self) -> f32 { min(self.grip(0), self.grip(1)) * (0.35 + 0.65 * self.breath) }
    pub fn vision(&self) -> f32 { 0.5 * (self.sight(0) + self.sight(1)) * self.alert() }
    /// Total leak rate, into the body cavity or out through the skin.
    pub fn leak(&self, cavity: bool) -> f32 {
        (0..PARTS).map(|i| [VESSEL, VEIN, MUSCLE].iter().map(|&bed| self.leak_from(i, bed, cavity)).sum::<f32>()).sum()
    }
    /// Leak rate of one section from its arteries, its veins or, for
    /// `MUSCLE`, from the capillary beds of all its other tissues.
    fn leak_from(&self, part: Part, bed: Tissue, cavity: bool) -> f32 {
        let d = |t: Tissue| self.lost[part][t] as f32;
        let trunk = part == CHEST || part == BELLY || part == HIPS;
        match bed {
            VESSEL if cavity == trunk => d(VESSEL) * 0.0018,
            VEIN if cavity == trunk => d(VEIN) * 0.0012,
            VESSEL | VEIN => 0.,
            _ if cavity => d(LIVER) * 0.00015 + d(SPLEEN) * 0.00017 + d(HEART) * 0.0004
                + (d(LEFT_KIDNEY) + d(RIGHT_KIDNEY)) * 0.00010 + (d(LEFT_LUNG) + d(RIGHT_LUNG)) * 0.00004
                + (d(STOMACH) + d(BOWEL) + d(BLADDER)) * 0.000023,
            _ => d(SKIN) * 0.00029 + d(MUSCLE) * 0.000065,
        }
    }
    pub fn openings(&mut self) {
        self.fluid.holes.clear();
        let mut vessels = Vec::new();
        for (&id, &loss) in &self.wounds {
            let (part, p) = ((id >> 24) as usize, Self::site(id));
            match sections()[part].at(p) {
                SKIN => self.fluid.open(part as i32, p, skin_normal(part, p), loss),
                VESSEL | VEIN => vessels.push((part as i32, p, loss * 7.)),
                HEART.. => vessels.push((part as i32, p, loss * 0.24)),
                _ => {}
            }
        }
        for (part, p, weight) in vessels { self.fluid.connect(part, p, weight); }
        self.fluid.dirty = false;
    }
    pub fn advance(&mut self, dt: f32, pulling: bool) {
        if self.fluid.dirty { self.openings(); }
        if self.active {
            let cells = circulation().cells.len() as f32;
            self.fluid.init(circulation(), self.blood, self.internal);
            let strength = self.pump();
            self.circuit.pump(&mut self.fluid, dt, strength, self.effort, &self.lost);
            // Only an open wound can bleed.
            for part in if self.wounds.is_empty() { 0..0 } else { 0..PARTS } {
                if self.lost[part].iter().all(|&l| l == 0.) { continue; }
                for (lane, bed) in [(Circulation::ARTERIAL, VESSEL), (Circulation::VENOUS, VEIN), (Circulation::CAPILLARY, MUSCLE)] {
                    let (cavity, open) = (self.leak_from(part, bed, true), self.leak_from(part, bed, false));
                    self.circuit.spill(&mut self.fluid,&mut self.care, part, lane, open + 0.32 * cavity, 0.68 * cavity, dt);
                }
            }
            self.blood = self.fluid.remaining as f32 / cells;
            self.internal = self.fluid.inside as f32 / cells;
        }
        if self.active {self.convalesce(dt);}
        // Below about half an atmosphere the lungs begin to starve.
        let air = min(1., (1. - self.thin) / 0.55);
        let oxygen = self.lungs() * self.pump() * self.blood * air;
        let demand = 0.066 * self.effort + if pulling { 0.073 } else { 0. };
        self.breath = saturate(self.breath + dt * (0.32 * (oxygen - self.breath) - demand * (1. - oxygen)));
    }
    pub fn status(&self) -> &'static str {
        if self.alert() <= 0. { return "Unconscious"; }
        if self.motor() <= 0. { return "Paralysed"; }
        if self.vision() < 0.95 { return "Vision impaired"; }
        let (left, right) = (self.leg(0), self.leg(1));
        if left == 0. && right == 0. { return "Legs unresponsive"; }
        if min(left, right) < 0.9 { return if left < right { "Left leg weak" } else { "Right leg weak" }; }
        let (bow, draw) = (self.grip(0), self.grip(1));
        if min(bow, draw) < 0.9 { return if bow < draw { "Bow hand weak" } else { "Draw hand weak" }; }
        if self.pump() < 0.97 { return "Weak pulse"; }
        if self.lungs() < 0.97 { return "Short of breath"; }
        if self.leak(true) > 0.0003 { return "Internal bleeding"; }
        if self.wounds.is_empty() { "Uninjured" } else if self.fluid.holes.iter().all(|h|self.care.flow(h)==0.) { "Bleeding controlled" } else { "Bleeding" }
    }
    pub fn mark(&self) -> V3 {
        let t = &TARGETS[self.target as usize];
        self.pose[t.part].point(t.at)
    }
    pub fn camera(&self) -> Eye {
        let mut e = self.view;
        if !self.inspect { return e; }
        let hips = self.pose[HIPS].origin;
        let center = blend(hips - Y * 0.041, self.mark(), saturate(1.5 * (1. - self.zoom)));
        let r = self.view.right();
        let f = cross(Y, r);
        let mut lift = 0.16;
        if self.physics.falling { lift += 1.62 * smooth(0.69, 1.42, self.view.p.y - hips.y); }
        e.p = center + ((self.orbit.cos() * f + self.orbit.sin() * r) * 2.76 + Y * lift) * self.zoom;
        e.fov = 44.;
        e.look_at(center);
        e
    }
    /// Pose the body below `eye`. `hold` brings the hands to `left` and `right`.
    pub fn place(&mut self, eye: Eye, left: V3, right: V3, hold: f32) {
        self.previous = self.pose;
        self.view = eye;
        self.lift = hold;
        let x = eye.right();
        let z = cross(x, Y);
        let lean = 0.165 * smooth(0.25, 1.42, -eye.pitch);
        let root = eye.p + z * (0.065 + lean);
        let (legs, grips) = ([self.leg(0), self.leg(1)], [self.grip(0), self.grip(1)]);
        let (moving, crouch) = (self.moving, self.crouch);
        let limp = moving * 0.032 * (legs[0] - legs[1]) * self.stride.cos();
        let pose = &mut self.pose;
        for (p, y, back) in [(HIPS, -0.688, crouch * 0.38), (BELLY, -0.509, crouch * 0.22 - lean * 0.17),
            (CHEST, -0.288, crouch * 0.10 - lean * 0.43), (NECK, -0.122, -lean * 0.80)] {
            pose[p] = Frame { origin: root + Y * (y + limp) + z * back, x, y: Y, z };
        }
        pose[HEAD] = Frame { origin: eye.p - eye.forward() * 0.079, x, y: eye.top(), z: -eye.forward() };
        let pair = |pose: &mut Pose, p: Part, high: V3, mid: V3, low: V3| {
            pose[p] = shaping::along_ref((high + mid) * 0.5, high - mid, x);
            pose[p + 2] = shaping::along_ref((mid + low) * 0.5, mid - low, x);
        };
        for i in 0..2 {
            let side = if i != 0 { 1f32 } else { -1. };
            let swing = side * self.stride.sin() * moving;
            let upstep = max(0., side * self.stride.cos()) * moving * legs[i];
            let hip = pose[HIPS].origin + x * (side * 0.088) - Y * 0.035;
            let ankle = root + x * (side * 0.118) - Y * (1.492 - crouch - 0.096 * upstep) - z * (0.037 + 0.22 * swing * (0.4 + 0.6 * legs[i]));
            let knee = (hip + ankle) * 0.5 - z * max(0.0001, 0.16 - 0.25 * distance_squared(hip, ankle)).sqrt();
            pair(pose, L_THIGH + i, hip, knee, ankle);
            pose[L_FOOT + i] = Frame { origin: ankle - Y * 0.040 - z * 0.065, x, y: Y, z };
            let strength = grips[i];
            let shoulder = pose[CHEST].origin + x * (side * 0.183) + Y * 0.092 + z * (hold * strength * if i != 0 { 0.025 } else { -0.052 });
            let rest = shoulder + x * (side * (0.065 + 0.089 * strength)) - Y * (0.575 - 0.042 * strength) + z * ((0.145 * swing - 0.049) * strength);
            let (aim, palm) = if i != 0 { (right, x) } else { (left, z) };
            let lift = hold * smooth(0., 0.35, strength);
            let wrist = blend(rest, aim + palm * 0.052, lift);
            let axis = unit(wrist - shoulder);
            let fold = blend(z + x * (0.55 * side), if i != 0 { x * side + z * 0.45 } else { x * (side * 0.38) - Y }, lift);
            let bend = unit(fold - axis * dot(fold, axis));
            let elbow = blend(shoulder, wrist, 0.53) + bend * max(0.0001, 0.29 * 0.29 - 0.25 * distance_squared(shoulder, wrist)).sqrt();
            pair(pose, L_ARM + i, shoulder, elbow, wrist);
            let fingers = unit(blend(-axis, palm, lift));
            pose[L_HAND + i] = shaping::along_ref(wrist - fingers * 0.046, fingers, if lift > 0.5 { Y } else { x });
        }
    }
    /// Follow the hips over about 50 ms. A frame rarely holds a whole number
    /// of ticks, so the motion within one tick alone can be twice too fast.
    pub fn follow(&mut self, dt: f32) {
        let v = (self.pose[HIPS].origin - self.previous[HIPS].origin) / dt;
        // Nobody runs or falls this fast. The body was put somewhere else.
        if length_squared(v) > sq(30.) { self.drift = V3::ZERO; return; }
        self.drift += (v - self.drift) * (1. - (-20. * dt).exp());
    }
    pub fn start(&mut self, eye: Eye, trial: bool) {
        self.active = true;
        self.practice = trial;
        self.inspect = trial;
        self.fluid.init(circulation(), self.blood, self.internal);
        self.circuit.init(&self.fluid);
        self.place(eye, V3::ZERO, V3::ZERO, 0.);
        self.previous = self.pose;
        self.drift = V3::ZERO;
    }
    pub fn transfer(&mut self, path: &Passage, velocity: V3, kg: f32) {
        if path.initial <= 0. || kg <= 0. { return; }
        let speed = length(velocity);
        let momentum = kg * speed * (1. - (path.energy / path.initial).sqrt());
        for i in 0..PARTS {
            let spent = path.spent[i];
            if spent <= 0. { continue; }
            let share = spent / max(0.000001, path.initial - path.energy);
            self.physics.impact(i, &self.pose[i], path.center[i] / spent, unit(velocity) * (momentum * share), spent, speed);
        }
    }
    /// Energy that skin and the flesh behind it take from something blunt and
    /// round without tearing. The load spreads over the patch where the two
    /// curves meet, and no fibre opens until all of the patch gives way.
    pub fn resilience(radius: f32) -> f32 {
        const LIMB: f32 = 0.05;
        let patch = radius * LIMB / (radius + LIMB);
        PI * sq(patch / Self::PITCH) * MATERIALS[SKIN].work
    }
    /// A blow from a round of wood `radius` thick. All of it pushes the body.
    /// Only the energy beyond the resilience of the skin opens a wound.
    pub fn blow(&mut self, start: V3, end: V3, radius: f32, energy: f32) -> Passage {
        const EDGE: f32 = 0.015;
        let touch = self.sweep(start, end, 1., EDGE, |_| 0.);
        if touch.part < 0 { return touch; }
        let borne = min(energy, Self::resilience(radius));
        let mut pass = if energy > borne { self.sweep(start, end, 1., EDGE, |_| energy - borne) } else { touch };
        pass.initial = energy;
        pass.spent[touch.part as usize] += borne;
        pass.center[touch.part as usize] += borne * touch.anchor;
        pass
    }
    /// Viscous runoff follows the moving section until the liquid reaches
    /// an edge or pulls far enough away to detach. Preserve tangential motion.
    fn runoff(&self, next: &mut V3, drop: &mut BloodDrop, dt: f32) -> bool {
        if drop.age > 0.84 { return false; }
        let i = drop.part as usize;
        let p = shaping::inverse_point(&self.pose[i], *next);
        let Some((local, f)) = envelope(&sections()[i], p) else { return false };
        if f < 0.1 || distance_squared(p, local) > sq(0.019) { return false; }
        let normal = self.pose[i].direction(skin_normal(i, local));
        let at = self.pose[i].point(local);
        let motion = (at - self.previous[i].point(local)) / dt;
        let relative = drop.v - motion;
        if length_squared(relative) > sq(1.8) { return false; }
        let drag = 16. + 7. * Blood::random(drop.seed.wrapping_add(47));
        drop.v = motion + (relative - normal * dot(relative, normal)) / (1. + drag * dt);
        *next = at + normal * 0.005;
        true
    }
    /// Project a droplet out of material it strikes, losing normal speed
    /// while gravity can still pull it down the moving surface.
    pub fn contact(&self, next: &mut V3, drop: &mut BloodDrop, dt: f32) {
        if drop.film && self.runoff(next, drop, dt) { return; }
        drop.film = false;
        for (i, shape) in sections().iter().enumerate() {
            let p = shaping::inverse_point(&self.pose[i], *next);
            if vabs(p).gt(shape.bounds + 0.006).any() { continue; }
            let Some((local, f)) = envelope(shape, p) else { continue };
            if f >= 1.05 || f < 0.00001 { continue; }
            let normal = self.pose[i].direction(skin_normal(i, local));
            let surface = self.pose[i].point(local);
            let shift = surface - self.previous[i].point(local);
            let motion = shift / max(dt, length(shift) * 0.33);
            let relative = drop.v - motion;
            let speed = dot(relative, normal);
            if speed >= 0. { continue; }
            *next = surface + normal * 0.004;
            drop.v = motion + 0.77 * (relative - normal * (1.08 * speed));
        }
    }
    /// Intersect each moving section in local coordinates, then visit all
    /// candidate intervals in flight order. A rear arm cannot shield a chest.
    /// `enter(t)` runs once, at the first tissue, and returns the energy left there.
    pub fn sweep(&mut self, start: V3, end: V3, fraction: f32, edge: f32, mut enter: impl FnMut(f32) -> f32) -> Passage {
        struct Span { part: Part, a: V3, d: V3, across: V3, first: f32, last: f32, seen: [(i32, Seen); 3] }
        let mut pass = Passage::default();
        let mut spans = Vec::with_capacity(PARTS);
        let (mut begin, mut finish, mut reach) = (1f32, 0f32, 0f32);
        for (p, section) in sections().iter().enumerate() {
            let a = shaping::inverse_point(&self.previous[p], start);
            let d = (shaping::inverse_point(&self.pose[p], end) - a) * fraction;
            let bounds = section.bounds + (edge + Self::PITCH);
            if vmin(a, a + d).gt(bounds).any() || vmax(a, a + d).lt(-bounds).any() { continue; }
            let (mut first, mut last) = (0f32, 1f32);
            for ((a, d), b) in a.array().into_iter().zip(d.array()).zip(bounds.array()) {
                if d.abs() < 1.0e-7 { continue; }
                let (u, v) = ((-b - a) / d, (b - a) / d);
                first = max(first, min(u, v));
                last = min(last, max(u, v));
            }
            if first >= last { continue; }
            begin = min(first, begin);
            finish = max(last, finish);
            let len = length(d);
            reach = max(reach, len);
            let across = unit(cross(d, if d.y.abs() < 0.98 * len { Y } else { X })) * edge;
            spans.push(Span { part: p, a, d, across, first, last, seen: [(-1, Seen::Air); 3] });
        }
        if spans.is_empty() || reach < 1.0e-7 { return pass; }
        let steps = max(1, ((finish - begin) * reach / (Self::PITCH * 0.42)).ceil() as i32);
        for i in 0..steps {
            let t = blend(begin, finish, (i as f32 + 0.5) / steps as f32);
            for (ray, side) in [0f32, -1., 1.].into_iter().enumerate() {
                for span in &mut spans {
                    if t < span.first || t > span.last { continue; }
                    let at = span.a + t * span.d;
                    let id = Self::address(span.part, at + side * span.across);
                    let seen = &mut span.seen[ray];
                    if seen.0 == id { if seen.1 == Seen::Severed { break; } else { continue; } }
                    let paid = self.wounds.get(&id).copied().unwrap_or(0.);
                    if paid >= 1. { *seen = (id, Seen::Severed); break; }
                    let tissue = sections()[span.part].at(Self::site(id));
                    if tissue == AIR { *seen = (id, Seen::Air); continue; }
                    if pass.initial == 0. {
                        pass.initial = enter(t);
                        pass.energy = pass.initial;
                        if pass.energy <= 0. { return Passage { part: span.part as i32, anchor: at, ..pass }; }
                    }
                    let rank = match tissue { VEIN | NERVE | TENDON | VESSEL => 4, SPINAL.. => 5, BONE => 3, MUSCLE => 2, _ => 1 };
                    if rank > self.priority {
                        self.priority = rank;
                        self.last_part = span.part as i32;
                        self.last_tissue = tissue as i32;
                    }
                    let work = MATERIALS[tissue].work;
                    let cost = work * (1. - paid);
                    let used = min(cost, pass.energy);
                    pass.spent[span.part] += used;
                    pass.center[span.part] += used * at;
                    if tissue == SKIN { self.circuit.channels[Circulation::node(span.part, Circulation::CAPILLARY)].leak += 1.35 * used / work; }
                    if cost >= pass.energy {
                        self.damage(id, tissue, min(1., paid + pass.energy / work));
                        return Passage { energy: 0., part: span.part as i32, anchor: at, ..pass };
                    }
                    *seen = (id, Seen::Severed);
                    self.damage(id, tissue, 1.);
                    pass.energy -= cost;
                    break;
                }
            }
        }
        pass
    }
}
}
