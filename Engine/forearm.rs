pub use crate::blood::*;
use crate::voronoi;
use crate::shaping::shaping;
use std::collections::BTreeMap;
use std::sync::LazyLock;

pub struct ArmLane { pub title: &'static str, pub z: f32 }
#[derive(Clone, Copy, Debug, Default)]
pub struct ArmPassage { pub initial: f32, pub energy: f32, pub stopped: bool, pub anchor: V3 }
/// The local Y axis runs from elbow to wrist. Only sites with broken
/// bonds need records. Other sites are reconstructed in the rest frame.
#[derive(Clone, Debug)]
pub struct Forearm {
    pub lane: i32, pub active: bool, pub inspecting: bool, pub view: Eye, pub pose: shaping::Frame,
    pub cuts: BTreeMap<i32, f32>,
    /// A cut across a fibre reduces its pull along its entire length.
    /// Repeating the cut farther along it cannot charge the same loss twice.
    pub fibres: BTreeMap<i32, f32>,
    pub lost: [f64; Forearm::COUNT],
    pub blood: f32, pub reach: f32, pub turn: f32, pub fluid: Blood,
}
impl Default for Forearm {
    fn default() -> Forearm {
        Forearm { lane: 2, active: false, inspecting: false, view: Eye::default(), pose: Default::default(), cuts: BTreeMap::new(), fibres: BTreeMap::new(),
            lost: [0.; Self::COUNT], blood: 1., reach: 0., turn: 0., fluid: Blood::default() }
    }
}
impl Forearm {
    pub const AIR: usize = 0;
    pub const SKIN: usize = 1;
    pub const FAT: usize = 2;
    pub const MUSCLE: usize = 3;
    pub const FLEXOR: usize = 4;
    pub const TENDON: usize = 5;
    pub const VESSEL: usize = 6;
    pub const RADIUS: usize = 7;
    pub const ULNA: usize = 8;
    pub const NERVE: usize = 9;
    pub const COUNT: usize = 10;
    pub const COLORS: [C; Self::COUNT] = [0, 0xe9ab83, 0xf4ce86, 0xa55245, 0xcf7060, 0x98dfca, 0xfe4362, 0xffe8bb, 0xffe8bb, 0xf7db57];
    /// Game tuning. Work to open a single 2 mm cell, in joules.
    pub const WORK: [f32; Self::COUNT] = [0., 0.27, 0.055, 0.12, 0.14, 0.22, 0.055, 1.6, 1.6, 0.11];
    pub const PITCH: f32 = 0.002;
    pub const LENGTH: f32 = 0.30;
    pub const WIDTH: i32 = 64;
    pub const ROWS: i32 = 150;
    pub const LANES: [ArmLane; 6] = [ArmLane { title: "Graze", z: -0.048 }, ArmLane { title: "Muscle", z: -0.034 }, ArmLane { title: "Tendon", z: -0.021 },
        ArmLane { title: "Vessel", z: -0.008 }, ArmLane { title: "Bone", z: 0.009 }, ArmLane { title: "Nerve", z: 0.031 }];
    pub const LANE_COUNT: i32 = Self::LANES.len() as i32;
    pub fn grid() -> &'static BloodGrid {
        static LAYOUT: LazyLock<BloodGrid> = LazyLock::new(|| {
            let mut builder = BloodGridBuilder::new(0.006);
            for i in -10i32..=10 { for j in -24i32..=24 { for k in -10i32..=10 {
                let p = v3(i as f32, j as f32, k as f32) * builder.grid.pitch;
                let t = Forearm::tissue(p);
                let bed = (t == Forearm::MUSCLE || t == Forearm::FLEXOR) && hash32(((i + 10) * 1040 + (j + 24) * 21 + k + 10) as u32) % 4 == 0;
                if t == Forearm::VESSEL || bed { builder.add(0, p, t == Forearm::VESSEL, |_| true); }
            } } }
            builder.grid
        });
        &LAYOUT
    }
    #[inline] pub fn radius(y: f32) -> f32 { 0.050 - y * 0.072 }
    pub fn tissue(p: V3) -> usize {
        let (r, d) = (Self::radius(p.y), length(p.xz()));
        if p.y.abs() > 0.5 * Self::LENGTH || d > r { return Self::AIR; }
        if d > r - 0.003 { return Self::SKIN; }
        if d > r - 0.007 { return Self::FAT; }
        // Elliptical cross sections (kind, x, z, a, b), first match wins.
        const CORES: [(usize, f32, f32, f32, f32); 7] = [
            (Forearm::RADIUS, -0.020, 0.009, 0.010, 0.011), (Forearm::ULNA, 0.021, 0.010, 0.010, 0.010),
            (Forearm::TENDON, -0.016, -0.021, 0.005, 0.005), (Forearm::TENDON, -0.002, -0.021, 0.005, 0.005),
            (Forearm::VESSEL, -0.029, -0.008, 0.004, 0.004), (Forearm::NERVE, 0.002, 0.031, 0.005, 0.004),
            (Forearm::FLEXOR, 0.001, -0.032, 0.023, 0.008)];
        CORES.iter().find(|&&(_, x, z, a, b)| sq((p.x - x) / a) + sq((p.z - z) / b) <= 1.).map_or(Self::MUSCLE, |c| c.0)
    }
    /// The site that contains `p`, or -1 outside the lattice.
    pub fn address(p: V3) -> i32 {
        let b = voronoi::address(p / Self::PITCH);
        let (i, j, k) = (b.x as i32 + Self::WIDTH / 2, b.y as i32 + Self::ROWS / 2, b.z as i32 + Self::WIDTH / 2);
        if i < 0 || i >= Self::WIDTH || j < 0 || j >= Self::ROWS || k < 0 || k >= Self::WIDTH { return -1; }
        (j * Self::WIDTH + k) * Self::WIDTH + i
    }
    pub fn site(id: i32) -> V3 {
        let w = Self::WIDTH;
        Self::PITCH * voronoi::site(v3((id % w - w / 2) as f32, (id / (w * w) - Self::ROWS / 2) as f32, (id / w % w - w / 2) as f32))
    }
    pub fn damage(&mut self, id: i32, t: usize, fraction: f32) {
        self.fluid.dirty = true;
        self.cuts.insert(id, fraction);
        let layer = Self::WIDTH * Self::WIDTH;
        let broken = self.fibres.entry(t as i32 * layer + id % layer).or_insert(0.);
        if fraction > *broken {
            self.lost[t] += (fraction - *broken) as f64;
            *broken = fraction;
        }
    }
    #[inline] fn loss(&self, t: usize) -> f32 { self.lost[t] as f32 }
    pub fn limit(&self) -> f32 {
        let ratio = |loss: f32, budget: f32| 1. - saturate(loss / budget);
        let pull = 1. - saturate(0.0009 * self.loss(Self::MUSCLE) + 0.006 * self.loss(Self::FLEXOR));
        let (tendon, control) = (ratio(self.loss(Self::TENDON), 22.), ratio(self.loss(Self::NERVE), 9.));
        let support = ratio(max(self.loss(Self::RADIUS), self.loss(Self::ULNA)), 18.);
        saturate((pull * tendon * control * support * self.blood - 0.20) / 0.67)
    }
    pub fn leak(&self) -> f32 {
        0.00014 * self.loss(Self::SKIN) + 0.000048 * (self.loss(Self::MUSCLE) + self.loss(Self::FLEXOR)) + 0.0026 * self.loss(Self::VESSEL)
    }
    pub fn openings(&mut self) {
        self.fluid.holes.clear();
        let cut = |kind: usize| self.cuts.iter().map(|(&id, &loss)| (Self::site(id), loss)).filter(move |&(p, _)| Self::tissue(p) == kind);
        for (p, loss) in cut(Self::SKIN) { self.fluid.open(0, p, unit(v3(p.x, 0., p.z)), loss); }
        for (p, loss) in cut(Self::VESSEL) { self.fluid.connect(0, p, loss * 5.); }
        self.fluid.dirty = false;
    }
    pub fn advance(&mut self, tick: f32) {
        if self.cuts.is_empty() { return; }
        self.fluid.init(Self::grid(), self.blood, 0.);
        if self.fluid.dirty { self.openings(); }
        let leak = self.leak();
        self.fluid.advance(Self::grid(), tick, 1., leak, 0., 0, V3::ZERO, &mut self.blood);
    }
    pub fn condition(&self) -> &'static str {
        let hurt = |kinds: &[usize]| kinds.iter().any(|&t| self.lost[t] > 0.);
        if hurt(&[Self::NERVE]) { "Nerve damage" }
        else if hurt(&[Self::TENDON]) { "Tendon damage" }
        else if hurt(&[Self::RADIUS, Self::ULNA]) { "Bone damage" }
        else if hurt(&[Self::VESSEL]) { "Vessel leaking" }
        else if hurt(&[Self::FLEXOR, Self::MUSCLE]) { "Muscle wound" }
        else if self.cuts.is_empty() { "Intact" } else { "Grazed" }
    }
    pub fn position(e: Eye, nock: V3, reach: f32, turn: f32) -> shaping::Frame {
        let (f, r, u) = (e.forward(), e.right(), e.top());
        let mut wrist = blend(e.p + f * 0.435 + r * 0.045 - u * 0.142, nock + r * 0.115 - u * 0.018, reach);
        wrist += turn * (u * 0.084 - r * 0.024 + f * 0.044);
        let axis = unit(-r + u * (0.30 - 0.18 * reach) + f * (0.19 + 0.12 * reach));
        let basis = shaping::along_ref(wrist - axis * (Self::LENGTH * 0.5), axis, -f - u * 0.60);
        let (s, c) = (turn * 1.63).sin_cos();
        shaping::Frame { origin: basis.origin, x: basis.x * c + basis.z * s, y: axis, z: basis.z * c - basis.x * s }
    }
    /// Trace in moving material space. A narrow band across the point
    /// samples neighbouring fibres. The first unpaid cell arrests the tip.
    /// `enter(t)` runs once, at the first tissue, and returns the energy left there.
    pub fn sweep(&mut self, from: V3, to: V3, half_edge: f32, mut enter: impl FnMut(f32) -> f32) -> ArmPassage {
        let mut out = ArmPassage::default();
        let d = to - from;
        let extent = v3(0.066, 0.155, 0.066);
        if vmin(from, to).gt(extent).any() || vmax(from, to).lt(-extent).any() { return out; }
        let len = length(d);
        if len < 1.0e-7 { return out; }
        let across = unit(cross(d, if d.y.abs() < 0.98 * len { Y } else { X })) * half_edge;
        let steps = (len / (Self::PITCH * 0.42)).ceil() as i32;
        for i in 0..steps {
            let t = (i as f32 + 0.5) / steps as f32;
            let p = from + d * t;
            for side in [0f32, -1., 1.] {
                let id = Self::address(p + side * across);
                if id < 0 { continue; }
                let kind = Self::tissue(Self::site(id));
                if kind == Self::AIR { continue; }
                let paid = self.cuts.get(&id).copied().unwrap_or(0.);
                if paid >= 1. { continue; }
                if out.initial == 0. {
                    out.initial = enter(t);
                    out.energy = out.initial;
                    if out.energy <= 0. { return out; }
                }
                if kind == Self::SKIN { self.fluid.out_due += 0.86 * (1. - paid); }
                let cost = Self::WORK[kind] * (1. - paid);
                if cost >= out.energy {
                    self.damage(id, kind, min(1., paid + out.energy / Self::WORK[kind]));
                    return ArmPassage { energy: 0., stopped: true, anchor: p, ..out };
                }
                self.damage(id, kind, 1.);
                out.energy -= cost;
            }
        }
        out
    }
}
