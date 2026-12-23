pub use crate::mesh::*;
use crate::world::World;

/// A small articulated mesh. The inner wing carries the load through the
/// downstroke. The wrist trails it on recovery and straightens out in a glide.
pub fn gull(g: &mut Mesh, p: V3, forward: V3, bank: f32, beat: f32, effort: f32, scale: f32) {
    let out = unit(cross(forward, Y));
    let lift = cross(out, forward);
    let right = out * bank.cos() + lift * bank.sin();
    let up = lift * bank.cos() - out * bank.sin();
    let at = |x: f32, y: f32, z: f32| p + scale * (x * right + y * up + z * forward);
    const WHITE: C = 0xf9f8eb;
    const MANTLE: C = 0xa0b6c6;
    const SLATE: C = 0x536281;
    const TIP: C = 0x252f46;
    const FEATHER: Material = LOOSE;
    let panel = |g: &mut Mesh, a: V3, b: V3, c: V3, d: V3, color: C, n: V3| {
        g.tri_n(a, b, c, color, FEATHER, n);
        g.tri_n(a, c, d, color, FEATHER, n);
    };
    let (neck, breast) = (at(0., 0.048, 0.183), at(0., -0.072, 0.063));
    let (back, tail) = (at(0., 0.059, 0.008), at(0., 0.007, -0.226));
    let (crown, beak) = (at(0., 0.092, 0.229), at(0., 0.045, 0.339));
    for s in [-1f32, 1.] {
        let side = right * s;
        let (root, cheek) = (at(s * 0.068, 0.009, 0.014), at(s * 0.044, 0.048, 0.215));
        g.tri_n(tail, back, root, MANTLE, FEATHER, up);
        g.tri_n(tail, root, breast, WHITE, FEATHER, side);
        panel(g, back, root, cheek, neck, WHITE, unit(up + side));
        g.tri_n(breast, cheek, root, WHITE, FEATHER, side);
        g.tri_n(neck, crown, cheek, WHITE, FEATHER, up);
        g.tri_n(crown, cheek, beak, 0xe29b39, FEATHER, up);
        g.tri_n(cheek, breast, beak, WHITE, FEATHER, side);
        g.tri_n(root, at(s * 0.103, 0.016, -0.331), at(0., 0.016, -0.303), WHITE, FEATHER, up);
        let upper = 0.225 + 0.68 * effort * beat.sin();
        let outer = -0.182 + effort * (0.91 * (beat - 0.69).sin() - 0.15);
        let joint = root + 0.315 * scale * (side * upper.cos() + up * upper.sin() + forward * 0.094);
        let wrist = joint + 0.169 * scale * (side * outer.cos() + up * outer.sin() + forward * 0.09);
        let end = wrist + 0.28 * scale * (side * (outer - 0.176).cos() + up * (outer - 0.176).sin() - forward * 0.68);
        let trailing = joint - forward * (0.194 * scale);
        let covert = wrist - forward * (0.158 * scale);
        let n = up * upper.cos() - side * upper.sin();
        panel(g, root + forward * (0.072 * scale), joint, trailing, root - forward * (0.155 * scale), MANTLE, n);
        let n = up * outer.cos() - side * outer.sin();
        panel(g, joint, wrist, covert, trailing, WHITE, n);
        let (finger, brace) = (blend(wrist, end, 0.51), blend(covert, end, 0.49));
        panel(g, wrist, finger, brace, covert, SLATE, n);
        g.tri_n(finger, end, brace, TIP, FEATHER, n);
        g.tri_n(blend(finger, brace, 0.5), end - forward * (0.048 * scale), covert, TIP, FEATHER, n);
    }
}

/// Keep the flock out over the sea, bank into each turn, then stretch the
/// intervals between wingbeats while riding the rising air above the cove.
pub fn seabirds(moving: &mut Mesh, time: f32) {
    const RATE: f32 = 0.431;
    for i in 0..3 {
        let i = i as f32;
        let phase = RATE * time + 0.262 + i * 0.183;
        let (x, z) = (10.23 - 0.86 * i, 4.87 + 0.37 * i);
        let bob = phase * 2. + i * 0.42;
        let p = v3(-5.23 + x * phase.cos(), 6.04 + 0.55 * i + 1.27 * bob.sin(), -13.9 + z * phase.sin());
        let v = unit(v3(-x * phase.sin(), 2.54 * bob.cos(), z * phase.cos()));
        let acceleration = v3(-x * phase.cos(), -5.08 * bob.sin(), -z * phase.sin()) * sq(RATE);
        let bank = -dot(acceleration, unit(cross(v, Y))).atan2(9.81 + acceleration.y);
        let beat = time * (16.8 - 0.19 * i) + 4.57 * i;
        let effort = smooth(0.24, 0.86, (time * 1.31 + i * 2.3).sin());
        gull(moving, p, v, bank, beat, effort, 0.976 - 0.05 * i);
    }
}

pub fn butterfly(g: &mut Mesh, p: V3, forward: V3, angle: f32, span: f32, tint: C) {
    let right = cross(forward, Y);
    let body = forward * (span * 0.45);
    g.tri_n(p - body, p + body - right * span * 0.08, p + body + right * span * 0.08, 0x402729, LOOSE, Y);
    for side in [-1f32, 1.] {
        let arm = span * (right * (side * angle.cos()) + Y * angle.sin());
        let n = Y * angle.cos() - right * (side * angle.sin());
        let tip = p + arm + body * 1.47;
        let front = p + arm * 0.55 + body * 1.52;
        let seam = p + arm * 0.83 + body * 0.11;
        let tail = p + arm * 0.57 - body * 1.12;
        let fold = p + arm * 0.614 + body * 0.69 + n * (0.072 * span);
        g.tri_n(p, front, fold, shade(tint, 1.08), LOOSE, n);
        g.tri_n(fold, front, tip, 0x433848, LOOSE, n);
        g.tri_n(fold, tip, seam, 0x353149, LOOSE, n);
        g.tri_n(p, fold, seam, tint, LOOSE, n);
        g.tri_n(p, tail, seam, shade(tint, 0.86), LOOSE, n);
        g.tri_n(p, p - body * 0.6, tail, tint, LOOSE, n);
    }
}

#[derive(Clone, Copy, Debug)]
pub struct FlowerSite { pub head: V3, pub cell: i32, pub stem: i32 }
impl Default for FlowerSite { fn default() -> Self { FlowerSite { head: V3::ZERO, cell: -1, stem: -1 } } }
#[derive(Clone, Copy, Debug)]
pub struct Insect { pub p: V3, pub v: V3, pub heading: V3, pub wait: f32, pub fade: f32, pub site: i32 }
impl Default for Insect {
    fn default() -> Self { Insect { p: V3::ZERO, v: V3::ZERO, heading: X, wait: 0., fade: 0., site: -1 } }
}

/// Small visual fauna follow existing flower heads. A site references its
/// original support cell, so digging and building retire the same blossoms
/// that disappear in the renderer. No ambient object creates a resource.
#[derive(Clone, Debug)]
pub struct Wildlife {
    /// A conservative height bound for the rock ledges and boulders in
    /// the glade. The insects still read current terrain and live trunks.
    pub cover: Vec<f32>,
    pub sites: Vec<FlowerSite>,
    pub bugs: [Insect; 9],
    pub r: RNG,
    pub revision: i32,
    pub time: f64,
    pub remainder: f64,
}
impl Default for Wildlife {
    fn default() -> Self {
        Wildlife { cover: vec![0.; (Self::ACROSS * Self::ALONG) as usize], sites: vec![FlowerSite::default(); 64], ..Self::vacant() }
    }
}
impl Wildlife {
    pub const ACROSS: i32 = 48;
    pub const ALONG: i32 = 72;
    /// Placeholder without allocations while the real one is being stepped.
    fn vacant() -> Self {
        Wildlife { cover: Vec::new(), sites: Vec::new(), bugs: [Insect::default(); 9], r: RNG::new(0x8d23c), revision: -1, time: 0., remainder: 0. }
    }
    #[inline] fn col(x: f32) -> i32 { clamp(((x + 6.) * 4.) as i32, 0, Self::ACROSS - 1) }
    #[inline] fn row(z: f32) -> i32 { clamp((z * 4.) as i32, 0, Self::ALONG - 1) }
    #[inline] pub fn obstruction(&self, p: V2) -> f32 { self.cover[(Self::col(p.x) + Self::row(p.y) * Self::ACROSS) as usize] }
    pub fn init(&mut self, w: &World) {
        // One candidate per patch, selected from anchored flower triangles.
        for t in w.props.v.chunks_exact(3) {
            let a = &t[0];
            let anchor = a.attrs >> 16;
            let mut cell = anchor as i32 - 1;
            if cell >= 0 { cell = w.anchor_cells.get(cell as usize).copied().unwrap_or(-1); }
            let kind = a.attrs & 255;
            if cell < 0 && (kind == LEAF || kind == STONE) && a.x.abs() < 8. && a.z > -1. && a.z < 19. {
                let (p, q, r) = (t[0].pos(), t[1].pos(), t[2].pos());
                let (lo, hi) = (vmin(p, vmin(q, r)), vmax(p, vmax(q, r)));
                for v in Self::row(lo.z - 0.06)..=Self::row(hi.z + 0.06) {
                    for u in Self::col(lo.x - 0.06)..=Self::col(hi.x + 0.06) {
                        let c = &mut self.cover[(u + v * Self::ACROSS) as usize];
                        *c = max(*c, hi.y);
                    }
                }
            }
            if kind != PETAL || cell < 0 || a.x.abs() > 4.59 || a.z < 2.19 || a.z >= 15.63 { continue; }
            let (i, j) = (((a.x + 4.6) * 0.855) as i32, ((a.z - 2.19) * 0.592) as i32);
            let site = &mut self.sites[(j * 8 + i) as usize];
            if site.cell < 0 || site.head.y < a.y {
                *site = FlowerSite { head: a.pos(), cell, stem: w.meadow.flowers.stem(anchor) };
            }
        }
        self.revision = w.forest.revision;
    }
    fn clear(w: &World, q: V2, margin: f32) -> bool { !w.housing.houses.iter().any(|h| h.plan.contains(q, margin)) }
    fn trunk(w: &World, q: V2) -> bool {
        w.forest.trees.iter().any(|t| !t.cut.felled && length_squared(q - t.base.xz()) < sq(t.radius * 1.34 + 0.137))
    }
    fn bloom(&self, w: &World, id: i32) -> Option<V3> {
        if id < 0 { return None; }
        let s = &self.sites[id as usize];
        if s.cell < 0 { return None; }
        let shift = w.bed.supports[s.cell as usize];
        if shift.y > 0.025 || !Self::clear(w, s.head.xz(), 0.75) { return None; }
        let mut p = s.head + Y * shift.x;
        if s.stem >= 0 {
            if w.meadow.retained[s.stem as usize] < 1. { return None; }
            p = w.meadow.ribbon(&w.bed, s.stem).p[3];
        }
        (p.y >= self.obstruction(p.xz())).then_some(p)
    }
    fn forage(&mut self, w: &World, insect: &mut Insect, eye: V3, i: i32) {
        let z = 4.16 + (i % 4) as f32 * 2.96;
        let mut home = v2(w.path(z) + if i % 2 != 0 { 1.61 } else { -1.61 }, z);
        if w.scene == 2 { home = v2((i % 3 - 1) as f32 * 2.31, 2.87 + (i / 3) as f32 * 1.83); }
        let mut best = 1.0e9f32;
        let mut pick = -1;
        for k in 0..self.sites.len() as i32 {
            let Some(p) = self.bloom(w, k) else { continue };
            if length_squared(p.xz() - eye.xz()) < sq(1.43) || w.party.players.iter().any(|a|a.present() && distance_squared(a.eye.p.xz(),p.xz())<sq(1.43)) { continue; }
            let travel = if insect.site < 0 { 0. } else { length_squared(p.xz() - insect.p.xz()) };
            if travel > sq(3.66) || Self::trunk(w, p.xz()) { continue; }
            if insect.site >= 0 && !Self::clear(w, blend(insect.p.xz(), p.xz(), 0.5), 0.63) { continue; }
            let mut cost = 0.75 * length_squared(p.xz() - home) + 0.28 * travel + self.r.f() * 4.2;
            if k == insect.site { cost += 6.; }
            if cost < best { best = cost; pick = k; }
        }
        if pick >= 0 && insect.site < 0 {
            let p = self.bloom(w, pick).unwrap_or_default();
            insect.p = p + Y * self.r.range(0.168, 0.42);
            insect.v = V3::ZERO;
            insect.fade = 0.;
        }
        if pick >= 0 { insect.site = pick; }
        insect.wait = self.r.range(3.34, 7.61);
    }
    fn pollinate(&mut self, w: &World, eye: V3, dt: f32) {
        let count = match w.scene { 2 => 9, 1 => 2, _ => 3 };
        for i in 0..count {
            let mut b = self.bugs[i];
            self.fly(w, &mut b, i as i32, eye, dt);
            self.bugs[i] = b;
        }
    }
    fn fly(&mut self, w: &World, b: &mut Insect, i: i32, eye: V3, dt: f32) {
        if b.site >= 0 && !Self::clear(w, b.p.xz(), 0.51) { *b = Insect::default(); }
        b.wait -= dt;
        if b.site >= 0 && self.bloom(w, b.site).is_none() { b.wait = 0.; }
        if b.wait <= 0. { self.forage(w, b, eye, i); }
        let Some(mut target) = self.bloom(w, b.site) else {
            b.fade = max(0., b.fade - dt * 3.);
            if b.fade == 0. { b.site = -1; }
            return;
        };
        let t = self.time as f32 + i as f32 * 2.26;
        let hover = if w.scene == 2 { 0.45 } else { 0.18 + 0.104 * (1.84 * t).sin() };
        target += v3(0.152 * (2.04 * t).cos(), hover + 0.049 * (6.7 * t).sin(), 0.14 * (1.66 * t).sin());
        let eye=w.party.players.iter().filter(|a|a.present()).map(|a|a.eye.p).fold(eye,|q,p| if distance_squared(b.p,p)<distance_squared(b.p,q){p}else{q});
        let delta = b.p - eye;
        let alarm = smooth(1.8, 0.66, length(delta));
        let mut desired = (target - b.p) * 2.68 + unit(delta + Y * 0.41) * (alarm * 3.);
        let height = self.obstruction(b.p.xz() + desired.xz() * 0.16);
        desired.y = max(desired.y, (height + 0.19 - b.p.y) * 5.);
        desired *= min(1., (1.21 + 0.74 * alarm) / max(0.001, length(desired)));
        b.v += (desired - b.v) * (dt * 6.1);
        let mut next = b.p + b.v * dt;
        if !Self::clear(w, next.xz(), 0.56) || Self::trunk(w, next.xz()) {
            b.wait = 0.;
            b.v *= -0.42;
            b.fade = max(0., b.fade - dt * 3.);
            return;
        }
        let floor = max(w.ground(next.x, next.z) + 0.177, self.obstruction(next.xz()) + 0.097);
        if floor > next.y + 0.028 {
            next.set_xz(b.p.xz());
            next.y = b.p.y + dt * 0.61;
        } else { next.y = max(next.y, floor); }
        b.p = next;
        b.fade = min(1., b.fade + dt * 1.86);
        if length_squared(b.v.xz()) > 0.035 {
            b.heading = unit(blend(b.heading, unit(up(b.v.xz(), 0.)), dt * 8.));
        }
    }
    /// Advance and draw into `w.moving`.
    pub fn step(w: &mut World, eye: Eye, dt: f64) {
        let mut me = std::mem::replace(&mut w.wildlife, Self::vacant());
        if me.revision < 0 { me.init(w); }
        const TICK: f64 = 1. / 60.;
        me.remainder += clamp(dt, 0., 0.1);
        while me.remainder >= TICK - 1.0e-9 {
            me.remainder -= TICK;
            me.time += TICK;
            me.pollinate(w, eye.p, TICK as f32);
        }
        let mut g = std::mem::take(&mut w.moving);
        me.draw(w, &mut g, eye);
        w.moving = g;
        w.wildlife = me;
    }
    fn draw(&self, w: &World, g: &mut Mesh, eye: Eye) {
        if w.scene == 0 { seabirds(g, self.time as f32); }
        for (i, b) in self.bugs.iter().enumerate() {
            if b.fade == 0. || !Self::clear(w, b.p.xz(), 0.51) { continue; }
            let d = distance(b.p, eye.p);
            let scale = b.fade * smooth(0.78, 1.54, d) * smooth(15., 9., d);
            if scale < 0.01 { continue; }
            let t = self.time as f32 + i as f32 * 2.03;
            if w.scene == 2 {
                let strength = smooth(0.18, 0.91, (t * (1.42 + 0.031 * i as f32)).sin());
                if strength < 0.1 { continue; }
                let size = 0.019 * scale * strength;
                g.sprig(b.p, X * size, Y * size, Z, 0xeafa8b, LAMP);
                g.sprig(b.p, Z * size, Y * size, X, 0xeafa8b, LAMP);
            } else {
                let angle = 0.576 + 0.79 * (t * (39.1 + i as f32)).sin();
                let tint = match i { 0 => 0xffba31, 1 => 0xfff5d1, _ => 0x5bbde6 };
                butterfly(g, b.p, b.heading, angle, 0.062 * scale, tint);
            }
        }
    }
}
