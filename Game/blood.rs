pub use crate::contact::*;
use crate::shaping::shaping;
use crate::error::FastMap;

/// One occupied cell of a `BloodGrid`.
#[derive(Clone, Copy, Debug)]
pub struct BloodCell { pub p: V3, pub part: i32, pub trunk: bool }
/// Blood is coarser than the 2 mm tissue lattice. Each occupied cell
/// carries the same volume. Addresses stay in the moving part's frame.
#[derive(Clone, Debug, Default)]
pub struct BloodGrid { pub cells: Vec<BloodCell>, pub pitch: f32 }
impl BloodGrid { pub fn new(pitch: f32) -> BloodGrid { BloodGrid { cells: Vec::new(), pitch } } }
/// Appends each cell once, in order of first contact.
pub struct BloodGridBuilder { pub grid: BloodGrid, indices: FastMap<i32, usize> }
impl BloodGridBuilder {
    pub fn new(pitch: f32) -> BloodGridBuilder { BloodGridBuilder { grid: BloodGrid::new(pitch), indices: FastMap::default() } }
    pub fn add(&mut self, part: i32, point: V3, trunk: bool, inside: impl Fn(V3) -> bool) {
        let v = point / self.grid.pitch;
        let (x, y, z) = (v.x.round() as i32, v.y.round() as i32, v.z.round() as i32);
        let key = (part << 24) | ((x + 128) << 16) | ((y + 128) << 8) | (z + 128);
        if let Some(&i) = self.indices.get(&key) {
            if trunk { self.grid.cells[i].trunk = true; }
            return;
        }
        let p = v3(x as f32, y as f32, z as f32) * self.grid.pitch;
        if !inside(p) { return; }
        self.indices.insert(key, self.grid.cells.len());
        self.grid.cells.push(BloodCell { p, part, trunk });
    }
    pub fn branch(&mut self, part: i32, a: V3, b: V3, trunk: bool, inside: impl Fn(V3) -> bool) {
        let n = 1 + (distance(a, b) * 2. / self.grid.pitch) as i32;
        for j in 0..=n { self.add(part, blend(a, b, j as f32 / n as f32), trunk, &inside); }
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub struct BloodOpening { pub part: i32, pub p: V3, pub n: V3, pub feed: V3, pub area: f32, pub weight: f32 }
#[derive(Clone, Copy, Debug, Default)]
pub struct BloodDrop { pub part: i32, pub p: V3, pub v: V3, pub mouth: V3, pub normal: V3, pub travel: f32, pub age: f32, pub jet: f32, pub seed: u32, pub film: bool }
#[derive(Clone, Copy, Debug, Default)]
pub struct BloodSpot { pub p: V3, pub units: i32 }
/// Opening, transit through disrupted tissue, detached flight and rest are
/// distinct states. A clot of blood cannot be in two of them at once.
#[derive(Clone, Debug, Default)]
pub struct Blood {
    pub holes: Vec<BloodOpening>, pub drops: Vec<BloodDrop>, pub spots: Vec<BloodSpot>,
    /// One of `Blood::{RELEASED, WET, TRAPPED}` per packet.
    pub state: Vec<u8>,
    pub regenerated:i32, pub absorbed:i32,
    pub remaining: i32, pub inside: i32, pub prior: i32,
    pub out_due: f32, pub in_due: f32, pub beat: f32,
    pub dirty: bool, pub serial: u32,
}
impl Blood {
    pub const RELEASED: u8 = 0;
    pub const WET: u8 = 1;
    pub const TRAPPED: u8 = 2;
    pub fn outside(&self) -> i32 { self.state.len() as i32 - self.inside - self.remaining - self.prior + self.regenerated - self.absorbed }
    pub fn escaped(&self) -> i32 { self.outside() - self.drops.iter().filter(|d| d.travel > 0.).count() as i32 }
    pub fn ml(&self, units: i32) -> i32 {
        if self.state.is_empty() { 0 } else { (5000. * units as f32 / self.state.len() as f32).round() as i32 }
    }
    pub fn pulse(&self) -> f32 {
        0.36 + 1.65 * sq(saturate(1. - (self.beat - 0.16).abs() * 4.)) + 0.51 * sq(saturate(1. - (self.beat - 0.47).abs() * 6.))
    }
    pub fn init(&mut self, grid: &BloodGrid, reserve: f32, cavity: f32) {
        if !self.state.is_empty() { return; }
        let n = grid.cells.len() as i32;
        self.remaining = clamp((reserve * n as f32).round() as i32, 0, n);
        self.inside = clamp((cavity * n as f32).round() as i32, 0, n - self.remaining);
        self.prior = n - self.remaining - self.inside; // loss before packet tracking began
        self.state.resize(n as usize, Self::WET);
        let prior = self.prior as usize;
        self.state[..prior].fill(Self::RELEASED);
        self.state[prior..prior + self.inside as usize].fill(Self::TRAPPED);
    }
    pub fn open(&mut self, part: i32, p: V3, normal: V3, amount: f32) {
        for h in &mut self.holes {
            if h.part == part && distance_squared(h.p, p) < sq(0.014) && dot(normal, h.n) > 0.5 {
                h.area += amount;
                h.p = blend(h.p, p, amount / h.area);
                h.n = unit(blend(h.n, normal, amount / h.area));
                h.feed = h.p;
                h.weight = h.area;
                return;
            }
        }
        self.holes.push(BloodOpening { part, p, n: normal, feed: p, area: amount, weight: amount });
    }
    /// Couple a damaged vessel to its nearest opening on the same part.
    pub fn connect(&mut self, part: i32, p: V3, weight: f32) {
        let mut outlet = None;
        let mut best = f32::INFINITY;
        for h in &mut self.holes {
            if h.part != part { continue; }
            let d = distance_squared(p, h.p);
            if d < best { best = d; outlet = Some(h); }
        }
        if let Some(outlet) = outlet {
            outlet.weight += weight;
            outlet.feed = blend(outlet.feed, p, weight / outlet.weight);
        }
    }
    #[inline] pub fn random(seed: u32) -> f32 { (hash32(seed) >> 8) as f32 / 16777216. }
    /// Drain the nearby blood first. As local supply falls, other filled
    /// branches supply the puncture via the shared circulating volume.
    pub fn drain(&mut self, grid: &BloodGrid, part: i32, source: V3, next: u8, pressure: f32) -> usize {
        let n = self.state.len();
        let mut best = None;
        let mut nearest = f32::INFINITY;
        for (i, (cell, &state)) in grid.cells.iter().zip(&self.state).enumerate() {
            if state != Self::WET || cell.part != part { continue; }
            let d = distance_squared(source, cell.p);
            if d < nearest { nearest = d; best = Some(i); }
        }
        // When the nearby bed is depleted, the pump can replace the
        // outgoing cell with one from the shared supply during this tick.
        // Remove exactly one cell, even when the branch stays full.
        let refill = 0.96 * smooth(sq(0.024), sq(0.065), nearest) * saturate(pressure * 1.4);
        let debit = match best {
            Some(i) if !(Self::random(self.serial.wrapping_add(1495)) < refill) => i,
            _ => {
                let mut i = hash32(self.serial) as usize % n;
                while self.state[i] != Self::WET { i = (i + 1) % n; }
                i
            }
        };
        self.state[debit] = next;
        self.remaining -= 1;
        self.serial = self.serial.wrapping_add(1);
        if next == Self::TRAPPED { self.inside += 1; }
        best.unwrap_or(debit)
    }
    pub fn eject(&mut self, h: &BloodOpening, start: V3, jet: f32) {
        let travel = clamp(distance(start, h.p) / 1.55, 0.009, 0.14);
        self.drops.push(BloodDrop { part: h.part, p: start, v: (h.p - start) / travel, mouth: h.p, normal: h.n, travel, age: 0., jet, seed: self.serial, film: false });
    }
    /// Isolated test volumes, including the standalone arm, have no heart.
    #[allow(clippy::too_many_arguments)]
    pub fn advance(&mut self, grid: &BloodGrid, dt: f32, pressure: f32, external: f32, cavity: f32, cavity_part: i32, cavity_at: V3, reserve: &mut f32) {
        self.beat = (self.beat + dt * 1.36 * pressure) % 1.;
        if self.remaining <= 0 || dt <= 0. { return; }
        let n = self.state.len() as f32;
        let drive = pressure * (0.18 + 0.82 * *reserve);
        let flow = dt * drive * n;
        self.in_due += flow * cavity;
        while self.in_due >= 1. && self.remaining > 0 {
            self.in_due -= 1.;
            self.drain(grid, cavity_part, cavity_at, Self::TRAPPED, 0.);
        }
        if !self.holes.is_empty() {
            let mut total = 0f32;
            for h in &self.holes { total += h.weight; }
            self.out_due += flow * external * (0.60 + 0.64 * self.pulse());
            while self.out_due >= 1. && self.remaining > 0 {
                self.out_due -= 1.;
                let mut which = total * Self::random(self.serial.wrapping_add(335));
                let mut h = self.holes[self.holes.len() - 1];
                for q in &self.holes {
                    which -= q.weight;
                    if which <= 0. { h = *q; break; }
                }
                let i = self.drain(grid, h.part, h.feed, Self::RELEASED, drive);
                let cell = &grid.cells[i];
                let start = if cell.part == h.part { cell.p } else { h.feed };
                // The last segment of the pressure path is the wound tract.
                let jet = (0.38 + 0.8 * saturate(external * 30.)) * drive * (0.46 + self.pulse());
                self.eject(&h, start, jet);
            }
        }
        if self.remaining == 0 { self.in_due = 0.; self.out_due = 0.; }
        *reserve = self.remaining as f32 / n;
    }
    /// A resting cell wets its neighbours as the spot grows. Limit the
    /// search to the pool rim so a long bleeding trail stays inexpensive.
    fn settle<W: ContactWorld + ?Sized>(spots: &mut Vec<BloodSpot>, w: &W, hit: V3, seed: u32) {
        let mut p = hit;
        let ground = w.height_at(p.x, p.z);
        let land = (ground - p.y).abs() < 0.017;
        for k in 0..18u32 {
            let Some(near) = spots.iter_mut().find(|s| distance_squared(p, s.p) < sq(0.019)) else {
                spots.push(BloodSpot { p, units: 1 });
                return;
            };
            if !land || near.units < 3 || k == 17 { near.units += 1; return; }
            let angle = Self::random(seed.wrapping_add(k * 5723)) * TAU;
            p = hit + radial(angle) * (0.019 + 0.012 * k as f32);
            let next = w.height_at(p.x, p.z);
            if (next - ground).abs() > 0.044 { p = hit; continue; }
            p.y = next;
        }
    }
    /// `frame(part, near, previous)` places a section around a place in it.
    /// `contact` may deflect a drop.
    pub fn step<W: ContactWorld + ?Sized>(&mut self, w: &W, dt: f32, frame: impl Fn(i32, V3, bool) -> shaping::Frame, mut contact: impl FnMut(&mut V3, &mut BloodDrop)) {
        let mut i = 0;
        while i < self.drops.len() {
            let d = &mut self.drops[i];
            if d.travel > 0. {
                d.travel -= dt;
                if d.travel > 0. { d.p += dt * d.v; i += 1; continue; }
                let current = frame(d.part, d.mouth, false);
                let normal = current.direction(d.normal);
                let mouth = current.point(d.mouth);
                let mut velocity = (mouth - frame(d.part, d.mouth, true).point(d.mouth)) / dt;
                velocity *= min(1., 3. / max(0.01, length(velocity)));
                let noise = |n: u32| Self::random(d.seed.wrapping_add(n));
                let spread = v3(noise(17), noise(953), noise(7331));
                // Surface tension retains slower cells. Faster ones leave
                // in a narrow stream with a few scattered drops at the rim.
                let film = noise(881) < 0.38;
                let scatter = if noise(183) < 0.75 { 0.12f32 } else { 0.53 };
                let speed = if film { 0. } else { d.jet * (0.67 + 0.50 * noise(491)) };
                d.film = film;
                d.v = velocity + normal * speed + (spread - 0.5) * (if film { 0.10 } else { scatter });
                d.p = mouth + normal * 0.006;
                d.travel = 0.;
            }
            d.age += dt;
            d.v = (d.v - 9.81 * dt * Y) * (1. - 0.30 * dt);
            let mut next = d.p + dt * d.v;
            contact(&mut next, d);
            let mut hit = V3::ZERO;
            if sweep_contact(w, d.p, next, &mut hit) != Impact::Flight {
                let seed = d.seed;
                Self::settle(&mut self.spots, w, hit, seed);
                self.drops.swap_remove(i);
            } else {
                d.p = next;
                i += 1;
            }
        }
    }
}
