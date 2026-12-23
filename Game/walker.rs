pub use crate::world::*;

/// Movement is subdivided to keep the player footprint from tunnelling
/// through a post, door or basket. Vertical camera damping is independent.
#[derive(Clone, Copy, Debug, Default)]
pub struct Walker {
    pub stride: f32, pub step_distance: f32, pub crouch: f32, pub height: f32, pub speed: f32, pub brush_distance: f32,
    pub airborne: bool, pub right_foot: bool, pub swimming: bool,
    pub velocity: V2,
}
impl World {
    /// How much the growth around the legs holds back somebody who walks
    /// there. Zero is open ground, and one halves the pace. Low branches and
    /// arching canes count until they are cut or carried away.
    pub fn tangle(&self, p: V2) -> f32 {
        const LEGS: f32 = 0.42;
        let floor = self.floor(p);
        let mut held = 0.;
        for n in self.survival.nodes.iter().filter(|n| !n.dropped && distance_squared(n.p.xz(), p) < 1. && (n.p.y - floor).abs() < 1.) {
            // A cane that arches back to the ground is a snare. A reed gives way.
            held += n.objects.iter().filter(|a| a.item == Item::Fibre && a.curve > 0.09 && a.length > 0.6).count() as f32 * 0.16;
        }
        // No low limb reaches farther than this from its tree.
        for t in self.plots.standing(p, 20., self.forest.trees.len()).into_iter().flat_map(|r| &self.forest.trees[r]) {
            if distance_squared(t.base.xz(), p) > sq(0.7 * t.height + 1.) { continue; }
            for l in t.shape.limbs.iter().filter(|l| l.role != TreeRole::Trunk && l.role != TreeRole::Root && l.role != TreeRole::Foliage) {
                if min(l.a.y, l.b.y) > floor + 1.1 || max(l.a.y, l.b.y) < floor + 0.1 { continue; }
                let (a, d) = (l.a.xz(), (l.b - l.a).xz());
                let near = a + d * saturate(dot(p - a, d) / max(length_squared(d), 1.0e-6));
                if distance_squared(near, p) < sq(LEGS) { held += min(0.12, 14. * l.r0); }
            }
        }
        min(held, 1.6)
    }
}
impl Walker {
    pub fn jump(&mut self, w: &World) {
        if self.swimming || self.airborne || w.tool.busy() || w.meadow.mower.equipped || w.survival.inv.hauled().is_some() { return; }
        let support = if w.body.active { min(w.body.leg(0), w.body.leg(1)) } else { 1. };
        if support < 0.3 { return; }
        self.airborne = true;
        self.speed = 3.05 * support;
    }
    /// Walking direction and its left-hand normal.
    fn heading(&self, e: &Eye) -> (V2, V2) {
        let ahead = grass_unit(self.velocity, cross(Y, e.right()).xz());
        (ahead, v2(-ahead.y, ahead.x))
    }
    fn footfall(&mut self, w: &mut World, e: &Eye, impact: f32) {
        let (ahead, side) = self.heading(e);
        let foot = e.p.xz() + side * if self.right_foot { 0.101 } else { -0.101 };
        let pace = length(self.velocity);
        w.step_on_soil(foot, ahead, pace, impact);
        Meadow::step_on_grass(w, foot, ahead, pace, impact, 0.);
        w.brush_foot(up(foot, w.floor(foot) + 0.053), ahead, pace, impact);
        self.right_foot = !self.right_foot;
    }
    pub fn advance(&mut self, w: &mut World, e: &mut Eye, mut axes: V2, sprint: bool, mut duck: bool, dt: f32) {
        if w.breaking.is_some() && (self.swimming || self.airborne || axes != V2::ZERO) {
            crate::breaking::Breaking::cancel(w);
        }
        if w.limbing.is_some() {
            if self.swimming || self.airborne || axes != V2::ZERO {
                crate::limbing::Limbing::cancel(w);
            } else if let Some(job) = &w.limbing && !job.pending() {
                axes = job.guide(e, dt);
                duck = true;
            }
        }
        let q = length_squared(axes);
        if q > 1. { axes = normalize(axes); }
        let mut pace: f32 = if w.meadow.mower.equipped { 1.31 } else if duck { 1.25 } else if sprint { 4.35 } else { 2.46 };
        if w.actions.bow.drawing || w.housing.active { pace *= 0.62; }
        if let Some(timber) = w.survival.inv.hauled() {
            let load = timber.grams as f32 * 0.001;
            // Weak arms make the same timber heavier. Dead hands drop it.
            let heave = if w.body.active { max(0.1, w.body.heave()) } else { 1. };
            pace = min(pace, 2.16 / (1. + 0.032 * load / heave));
            if w.body.handless() { Actions::set_down(w, *e); }
        }
        if w.body.active {
            if sprint && w.body.pace() < 0.72 { pace = min(pace, 2.46); }
            pace *= w.body.pace();
        }
        if w.tool.busy() { pace = 0.; }
        let depth = if w.terrain.is_some() { max(0., w.water.height(e.p.xz()) - w.floor(e.p.xz())) } else { 0. };
        self.swimming = depth > if self.swimming { 1.04 } else { 1.19 };
        if self.swimming {
            self.height = max(0., depth - 1.06);
            self.speed = 0.;
            self.airborne = false;
            duck = false;
        }
        let wet = smooth(0.04, 1.12, depth);
        pace *= 1. - 0.54 * wet;
        // A swimmer moves by both arms and legs.
        if self.swimming && w.body.active { pace *= 0.4 + 0.6 * w.body.heave(); }
        if q > 0. && !self.airborne { pace /= 1. + w.tangle(e.p.xz()); }
        let v = e.right().xz() * axes.x + cross(Y, e.right()).xz() * axes.y;
        let drift = if wet > 0. { w.water.current(e.p.xz()) * wet } else { V2::ZERO };
        let start = e.p.xz();
        let mut previous = w.floor(e.p.xz());
        let old_height = self.height - self.crouch;
        let n = max(1, (dt * 120.).ceil() as i32);
        let tick = dt / n as f32;
        for _ in 0..n {
            self.velocity = blend(self.velocity, v * pace + drift, 1. - (-tick * if q > 0.01 { 19. } else { 29. }).exp());
            if length_squared(self.velocity) < 0.0001 { self.velocity = V2::ZERO; }
            let p = e.p.xz();
            if !w.tool.busy() && length_squared(self.velocity) > 0.00001 {
                let mut next = w.constrain(p + self.velocity * tick, p, self.height);
                if distance_squared(next, p) < 0.0000001 {
                    next = w.constrain(p + v2(self.velocity.x * tick, 0.), p, self.height);
                    next = w.constrain(next + v2(0., self.velocity.y * tick), next, self.height);
                }
                e.p.set_xz(next);
            }
            let ground = w.floor(e.p.xz());
            let delta = ground - previous;
            previous = ground;
            if self.swimming {
                self.height = max(0., w.water.height(e.p.xz()) - ground - 1.06);
            } else if self.airborne || delta < -0.22 {
                self.airborne = true;
                self.speed -= 9.81 * tick;
                self.height += self.speed * tick - delta;
                if self.height <= 0. {
                    self.footfall(w, e, max(0., -self.speed));
                    self.height = 0.;
                    self.speed = 0.;
                    self.airborne = false;
                    w.actions.sound(Cue::Footstep);
                }
            } else {
                let travel = distance(p, e.p.xz());
                self.stride = (self.stride + travel * 4.12) % TAU;
                self.step_distance += travel;
                self.brush_distance += travel;
                if self.step_distance > 0.765 {
                    self.step_distance -= 0.765;
                    self.footfall(w, e, 0.);
                    w.actions.sound(Cue::Footstep);
                } else if self.brush_distance >= 0.044 {
                    // Only the moving leg brushes the tops between
                    // footfalls. Pressure at the sole is handled above.
                    self.brush_distance -= 0.044;
                    let t = self.step_distance / 0.765;
                    let (ahead, side) = self.heading(e);
                    let ankle = e.p.xz() + side * (if self.right_foot { 0.101 } else { -0.101 }) - ahead * (0.265 * (1. - t));
                    let lift = 0.024 + 0.34 * t * (1. - t);
                    let pace = length(self.velocity);
                    Meadow::step_on_grass(w, ankle, ahead, pace, 0., lift);
                    w.brush_foot(up(ankle, w.floor(ankle) + 0.053 + lift), ahead, pace, 0.);
                }
            }
        }
        self.crouch = blend(self.crouch, if duck { 0.45 } else { 0. }, 1. - (-dt * 14.).exp());
        if dt > 0. {
            let motion = up(e.p.xz() - start, self.height - self.crouch - old_height) / dt;
            w.part_leaves(up(e.p.xz(), previous + self.height), 1.5 - self.crouch, motion);
        }
        let amplitude = if self.airborne { 0. } else { 0.018 * saturate(length(self.velocity) * 0.61) };
        if w.body.active {
            w.body.stride = self.stride;
            w.body.effort = saturate(length(self.velocity) / 4.35);
            w.body.moving = if self.airborne { 0. } else { saturate(w.body.effort * 2.) };
            w.body.crouch = self.crouch;
        }
        let floor = if w.terrain.is_some() { previous } else { max(previous, -0.8) };
        let target = floor + 1.58 - self.crouch + self.height + amplitude * self.stride.sin();
        e.p.y = blend(e.p.y, target, 1. - (-dt * if self.airborne { 41. } else { 21. }).exp());
    }
}
