pub use crate::forearm::*;
pub mod anatomy {
pub use crate::body_blood::anatomy::*;
use super::*;
pub type Lane = usize;
#[derive(Clone, Debug, Default)]
pub struct Channel { pub packets: Vec<u16>, pub capacity: i32, pub rest: f32, pub pressure: f32, pub displacement: f32, pub leak: f32, pub internal: f32 }
impl Channel {
    #[inline] pub fn fill(&self) -> f32 { if self.capacity != 0 { self.packets.len() as f32 / self.capacity as f32 } else { 0. } }
}
#[derive(Clone, Copy, Debug)]
pub struct Edge { pub from: usize, pub to: usize, pub conductance: f32, pub remainder: f32 }
#[derive(Clone, Copy, Debug, Default)]
pub struct Pool { pub part: i32, pub at: V3, pub units: i32 }
/// A packet is a conserved volume, independent of the detail used for drawing.
/// Each packet has exactly one owner until it leaves the circulation. Pressure
/// is in game units. Each edge integrates fractional packet flux between ticks.
#[derive(Clone, Debug)]
pub struct Circulation {
    pub channels: [Channel; Circulation::COUNT], pub edges: Vec<Edge>, pub trapped: Vec<Pool>,
    pub rate: f32, pub output: f32, pub return_flow: f32, pub beats: i32,
}
impl Default for Circulation {
    fn default() -> Circulation {
        Circulation { channels: std::array::from_fn(|_| Channel::default()), edges: Vec::new(), trapped: Vec::new(), rate: 0., output: 0., return_flow: 0., beats: 0 }
    }
}
impl Circulation {
    pub const ARTERIAL: Lane = 0;
    pub const CAPILLARY: Lane = 1;
    pub const VENOUS: Lane = 2;
    pub const LEFT: usize = 3 * PARTS;
    pub const RIGHT: usize = Self::LEFT + 1;
    pub const LUNG_L: usize = Self::RIGHT + 1;
    pub const LUNG_R: usize = Self::LUNG_L + 1;
    pub const COUNT: usize = Self::LUNG_R + 1;
    /// Upstream section of each part. The chest connects to the heart.
    pub const PARENT: [Option<Part>; PARTS] = [Some(NECK), Some(CHEST), None, Some(CHEST), Some(BELLY), Some(CHEST), Some(CHEST), Some(L_ARM), Some(R_ARM),
        Some(L_FORE), Some(R_FORE), Some(HIPS), Some(HIPS), Some(L_THIGH), Some(R_THIGH), Some(L_CALF), Some(R_CALF)];
    #[inline] pub const fn node(part: Part, lane: Lane) -> usize { part * 3 + lane }
    pub fn init(&mut self, blood: &Blood) {
        if !self.edges.is_empty() { return; }
        let mut index = [0i32; PARTS];
        for (i, c) in circulation().cells.iter().enumerate() {
            let k = c.part as usize;
            let lane = index[k] % 10;
            index[k] += 1;
            let id = match rounded()[k].at(c.p) {
                HEART => if i % 2 != 0 { Self::LEFT } else { Self::RIGHT },
                LEFT_LUNG => Self::LUNG_L,
                RIGHT_LUNG => Self::LUNG_R,
                _ => Self::node(k, if lane < 2 { Self::ARTERIAL } else if lane < 6 { Self::CAPILLARY } else { Self::VENOUS }),
            };
            let chamber = &mut self.channels[id];
            chamber.capacity += 1;
            if blood.state[i] == Blood::WET { chamber.packets.push(i as u16); }
        }
        if blood.inside != 0 { self.trapped.push(Pool { part: CHEST as i32, at: V3::ZERO, units: blood.inside }); }
        // Set the branch resistances for a resting flow split between beds.
        let (mut demand, mut downstream) = ([0f32; PARTS], [0f32; PARTS]);
        let edges = &mut self.edges;
        let mut link = |from: usize, to: usize, conductance: f32| edges.push(Edge { from, to, conductance, remainder: 0. });
        let c = &mut self.channels;
        for k in 0..PARTS {
            let depth = std::iter::successors(Self::PARENT[k], |&j| Self::PARENT[j]).count() as f32;
            c[Self::node(k, Self::ARTERIAL)].rest = 1. - 0.064 * depth;
            c[Self::node(k, Self::CAPILLARY)].rest = 0.35;
            c[Self::node(k, Self::VENOUS)].rest = 0.095 + 0.021 * depth;
            demand[k] = 0.048 * c[Self::node(k, Self::CAPILLARY)].capacity as f32;
            for j in std::iter::successors(Some(k), |&j| Self::PARENT[j]) { downstream[j] += demand[k]; }
        }
        c[Self::LEFT].rest = 0.02;
        c[Self::RIGHT].rest = 0.02;
        c[Self::LUNG_L].rest = 0.21;
        c[Self::LUNG_R].rest = 0.21;
        link(Self::LEFT, Self::node(CHEST, Self::ARTERIAL), 680.);
        for k in 0..PARTS {
            let (a, b, v) = (Self::node(k, Self::ARTERIAL), Self::node(k, Self::CAPILLARY), Self::node(k, Self::VENOUS));
            if let Some(j) = Self::PARENT[k] {
                link(Self::node(j, Self::ARTERIAL), a, downstream[k] / 0.064);
                link(v, Self::node(j, Self::VENOUS), downstream[k] / 0.021);
            }
            link(a, b, demand[k] / (c[a].rest - c[b].rest));
            link(b, v, demand[k] / (c[b].rest - c[v].rest));
        }
        link(Self::node(CHEST, Self::VENOUS), Self::RIGHT, 2900.);
        for i in [Self::LUNG_L, Self::LUNG_R] {
            link(Self::RIGHT, i, 1280.);
            link(i, Self::LEFT, 620.);
        }
        self.relax();
    }
    /// Passive pressure of each compartment from its filling.
    fn relax(&mut self) { for c in &mut self.channels { c.pressure = c.rest * sq(c.fill()); } }
    pub fn pump(&mut self, blood: &mut Blood, dt: f32, strength: f32, effort: f32, lost: &[[f64; TISSUES]; PARTS], bore: &[[f32; 2]; PARTS]) {
        self.init(blood);
        if dt <= 0. { return; }
        self.rate = if strength > 0. { (1.26 + 0.83 * effort) * (0.55 + 0.45 * strength) } else { 0. };
        blood.beat += dt * self.rate;
        if blood.beat >= 1. { self.beats += 1; blood.beat -= 1.; }
        let squeeze = strength * sq((PI * saturate(blood.beat / 0.42)).sin());
        self.relax();
        // Both outflow valves require a positive pressure difference.
        // An empty chamber cannot eject, even at full contraction.
        for (id, force) in [(Self::LEFT, 3.45), (Self::RIGHT, 0.79)] {
            let c = &mut self.channels[id];
            c.pressure += force * squeeze * c.fill();
        }
        let (mut ejected, mut returned) = (0i32, 0i32);
        for e in &mut self.edges {
            let [a, b] = self.channels.get_disjoint_mut([e.from, e.to]).expect("edges join two channels");
            let mut conductance = e.conductance;
            if e.from < Self::LEFT {
                if e.to < Self::LEFT { conductance *= 1. + 0.45 * effort; }
                let (lost, bore) = (&lost[e.from / 3], bore[e.from / 3]);
                match e.from % 3 {
                    Self::ARTERIAL => conductance *= 1. - 0.93 * saturate(lost[VESSEL] as f32 / bore[0]),
                    Self::VENOUS => conductance *= 1. - 0.90 * saturate(lost[VEIN] as f32 / bore[1]),
                    _ => {}
                }
            }
            // Limit transfer to the supply present before the next step.
            let flux = dt * conductance * max(0., a.pressure - b.pressure);
            let amount = min(a.packets.len() as f32, e.remainder + flux);
            let n = amount as i32;
            a.displacement = (a.displacement + max(0., amount - e.remainder)) % 4096.;
            e.remainder = amount - n as f32;
            if n == 0 { continue; }
            if e.from == Self::LEFT { ejected += n; }
            if e.to == Self::RIGHT { returned += n; }
            b.packets.extend(a.packets.drain(..n as usize));
        }
        let scale = 60. * 5. / blood.state.len() as f32;
        self.output += scale * ejected as f32 - dt * self.output;
        self.return_flow += scale * returned as f32 - dt * self.return_flow;
    }
    /// A breached vessel can only spend packets present in its own section.
    /// Residual pressure lets blood escape briefly after the heart stops.
    pub fn spill(&mut self, blood: &mut Blood, care:&mut crate::aid::Care, part: Part, lane: Lane, external: f32, internal: f32, dt: f32) {
        let c = &mut self.channels[Self::node(part, lane)];
        let speed = max(0., c.pressure).sqrt();
        let volume = dt * blood.state.len() as f32 * speed;
        c.internal += volume * internal;
        let mut scale=1.;
        if !care.worn.is_empty() || !care.pressure.is_empty(){
            let mut total=0.;let mut open=0.;
            for h in blood.holes.iter().filter(|h|h.part==part as i32){
                total+=h.weight;open+=h.weight*care.flow(h);
            }
            if total>0. {scale=open/total;}
        }
        c.leak += volume * external*scale;
        if scale==0. {c.leak=0.;}
        if c.internal < 1. && c.leak < 1. { return; }
        let part = part as i32;
        let holes: Vec<BloodOpening> = blood.holes.iter().filter(|h| h.part == part).copied().map(|mut h|{h.weight*=care.flow(&h);h}).filter(|h|h.weight>0.).collect();
        let weight: f32 = holes.iter().map(|h| h.weight).sum();
        let mut spent = 0;
        while spent < c.packets.len() && (c.internal >= 1. || c.leak >= 1.) {
            let mut target = Blood::random(blood.serial.wrapping_add(335)) * weight;
            let outlet = holes.iter().find(|h| { target -= h.weight; target <= 0. }).or(holes.last());
            let trap = c.internal >= 1. && (c.internal >= c.leak || outlet.is_none());
            if !trap && outlet.is_none() { break; }
            let id = c.packets[spent] as usize;
            spent += 1;
            blood.remaining -= 1;
            blood.serial = blood.serial.wrapping_add(1);
            c.displacement = (c.displacement + 1.) % 4096.;
            if trap {
                blood.state[id] = Blood::TRAPPED;
                c.internal -= 1.;
                blood.inside += 1;
                match self.trapped.iter_mut().find(|s| s.part == part) {
                    Some(pool) => pool.units += 1,
                    None => self.trapped.push(Pool { part, at: outlet.map_or(V3::ZERO, |h| h.feed), units: 1 }),
                }
            } else if let Some(h) = outlet {
                blood.state[id] = Blood::RELEASED;
                c.leak -= 1.;
                if care.absorb(h){blood.absorbed+=1;continue;}
                blood.eject(h, h.feed, speed * (if lane == Self::ARTERIAL { 1.7 } else { 0.68 }));
            }
        }
        c.packets.drain(..spent);
        if c.packets.is_empty() { c.internal = 0.; c.leak = 0.; }
        if weight == 0. { c.leak = 0.; }
    }
}
}
