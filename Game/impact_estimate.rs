pub use crate::edge_wear::*;
use crate::actions::Actions;
use crate::world::World;
use crate::impact_preview::Preview;

const SIDES: usize = 48;
/// The predictor sweeps an uncommitted stroke at the simulation's tick rate.
/// Only the first contact is definite. The second contour expresses the spread
/// of work, without allocating mineral pages or mutating a target.
#[derive(Clone, Debug)]
pub struct ImpactEstimate {
    pub contact: WoodImpact,
    pub along: V3, pub across: V3,
    pub major: f32, pub minor: f32, pub spread: f32,
    pub valid_through: f32,
    /// Two contours. None where there is no material under the tool.
    pub ink: [Option<V3>; 2 * SIDES],
}
impl Default for ImpactEstimate {
    fn default() -> Self {
        ImpactEstimate { contact: WoodImpact::default(), along: V3::ZERO, across: V3::ZERO, major: 0., minor: 0., spread: 0., valid_through: 0., ink: [None; 2 * SIDES] }
    }
}
impl ImpactEstimate {
    fn rings(&self) -> usize { if self.spread < 0.002 { 1 } else { 2 } }
    /// Project ink back onto the contacted mesh. Stop at the edge of the
    /// part instead of letting an ellipse bridge a gap or float off a trunk.
    pub fn project<W: StrokeWorld>(&mut self, w: &W) {
        let (p, n, surface, source) = (self.contact.point, self.contact.normal, self.contact.surface, self.contact.source);
        let extent = self.major + self.spread + 0.035;
        let mut zone = StrikeZone::new(p - extent, p + extent);
        match surface {
            Impact::Tree => zone.add(w.trees(), surface),
            Impact::Rock => zone.add(w.rocks(), surface),
            Impact::House | Impact::Source | Impact::Basket | Impact::Fragment | Impact::Machine => w.strike_faces(p - extent, p + extent, &mut |m, first, end, kind, id| {
                if kind == surface && (kind == Impact::House || id == source) { zone.add_range(m, first, end, kind, id); }
            }),
            _ => {}
        }
        zone.finish();
        let reach = min(0.055, extent);
        let surface_at = |probe: V3| {
            let (start, ray, mut limit) = (probe + n * reach, -n * (2. * reach), 1.001);
            zone.trace(start, ray, &mut limit);
            (limit <= 1.).then(|| start + ray * limit)
        };
        for ring in 0..self.rings() {
            let grow = ring as f32 * self.spread;
            for i in 0..SIDES {
                let (sin, cos) = (i as f32 * TAU / SIDES as f32).sin_cos();
                let rim = p + self.along * (cos * (self.major + grow)) + self.across * (sin * (self.minor + grow));
                let q = if surface == Impact::Soil { Some(v3(rim.x, w.height_at(rim.x, rim.z), rim.z)) } else {
                    surface_at(rim).or_else(|| {
                        // A small chip can fit entirely inside the tool face.
                        // Clip the contact rim to its edge, leaving gaps in
                        // the damage estimate where there is no material.
                        if ring > 0 { return None; }
                        let (mut q, mut lo, mut hi) = (p, 0., 1.);
                        for _ in 0..6 {
                            if self.major * (hi - lo) <= 0.001 { break; }
                            let mid = (lo + hi) * 0.5;
                            if let Some(on) = surface_at(blend(p, rim, mid)) { q = on; lo = mid; } else { hi = mid; }
                        }
                        Some(q)
                    })
                };
                self.ink[i + ring * SIDES] = q.map(|q| q + n * 0.0018);
            }
        }
    }
    pub fn predict(w: &World, eye: Eye, draw_ink: bool) -> ImpactEstimate {
        let mut estimate = ImpactEstimate::default();
        let a = &w.actions;
        if w.tool.equipped && !w.tool.busy() && w.tool.load.volume() == 0 {
            let Some(p) = w.bed.hit(eye.p, eye.forward(), 2.65).filter(|&p| w.housing.trace(eye.p, p).is_none()) else { return estimate };
            estimate.contact = WoodImpact { point: p, normal: Y, face: w.bed.at(p.xz()), surface: Impact::Soil, energy: 1., ..Default::default() };
            (estimate.along, estimate.across) = (eye.right(), cross(Y, eye.right()));
            (estimate.major, estimate.minor, estimate.spread) = (w.tool.width * 0.48, 0.03, 0.08);
            estimate.project(w);
            return estimate;
        }
        if !a.striking() || a.edge.samples.is_empty() || (a.hit && a.swing > 0.) { return estimate; }
        const TICK: f32 = 1. / 120.;
        let mut t = if a.swing > 0. { a.swing } else { 0.0001 };
        while t / Actions::PERIOD <= 0.55 {
            let (start, end) = (t / Actions::PERIOD, (t + TICK) / Actions::PERIOD);
            let now = t;
            t += TICK;
            if end < 0.28 { continue; }
            let hit = Actions::contact_at(w, eye, start, end, None);
            if !hit.valid() { continue; }
            estimate.valid_through = now;
            if draw_ink {
                let load = EdgeContact::new(&a.edge, &hit, a.held);
                let mut dir = cross(hit.normal, hit.edge);
                if length_squared(dir) < 1.0e-7 { dir = cross(hit.normal, if hit.normal.y.abs() < 0.8 { Y } else { X }); }
                estimate.across = unit(dir);
                estimate.along = unit(cross(estimate.across, hit.normal));
                let span = a.edge.profile.span;
                estimate.major = clamp(0.5 * if span != 0. { span } else { hit.span }, 0.009, 0.18);
                estimate.minor = clamp(0.5 * load.area / estimate.major, 0.0045, estimate.major);
                let resistance = if hit.material == STONE { 1.395e7 } else { 1.0e6 };
                estimate.spread = 0.024 * min(8., load.normal / 10.).sqrt() * saturate(1. - resistance / max(1., load.pressure));
            }
            estimate.contact = hit;
            if draw_ink { estimate.project(w); }
            break;
        }
        estimate
    }
    pub fn draw(&self, dst: &mut Mesh) { self.draw_rings(dst, true); }
    fn draw_rings(&self, dst: &mut Mesh, spread: bool) {
        if !self.contact.valid() { return; }
        for ring in 0..if spread { self.rings() } else { 1 } {
            let (r, line) = if ring == 0 { (if spread { 0.0016 } else { 0.001 }, CONTACT_LINE) } else { (0.0011, DAMAGE_LINE) };
            let ink = &self.ink[ring * SIDES..][..SIDES];
            // The spread is dashed.
            for i in (0..SIDES).filter(|i| ring == 0 || i % 4 < 2) {
                if let (Some(a), Some(b)) = (ink[i], ink[(i + 1) % SIDES]) && (1.0e-12..sq(0.035)).contains(&distance_squared(a, b)) {
                    dst.rod(a, b, r, r, 4, 0xffffff, line);
                }
            }
        }
    }
}

/// What the drawn estimate was made from.
#[derive(Clone, Copy, Debug, PartialEq)]
struct AimKey { revisions: [i32; 11], strength: f32, shovel: bool, grip: V3, tool: u64, p: V3, yaw: f32, pitch: f32 }
#[derive(Debug, Default)]
pub struct AimCache { pub marks: Mesh, preview: Preview, key: Option<AimKey>, phase: f32, pub(crate) owed: f32, pub estimate: ImpactEstimate }
impl AimCache {
    /// Whether the marker is still waiting for another batch of surface marks.
    pub fn metrics(&self) -> serde_json::Value {
        let (cells, slices, us) = self.preview.metrics;
        serde_json::json!({"cells":cells,"slices":slices,"worker_us":us,"cancelled":self.preview.cancelled})
    }
    pub(crate) fn forecast(&self) -> Option<crate::impact_preview::Forecast> {
        self.preview.forecast
    }
    pub fn refining(&self) -> bool { self.preview.pending() }

    /// A visible estimate already sampled the same 120 Hz sweep. The
    /// solver never trusts that prediction at contact. A turn, different
    /// grip or intervening object still uses the real sweep and cold path.
    pub fn prepare(w: &mut World, now: Eye) {
        let a = &w.actions;
        if a.swing == 0. || a.hit || a.motion != Motion::Standard || !a.striking() || w.housing.active { w.forest.windup = None; return; }
        if a.swing >= 0.28 * Actions::PERIOD { return; }
        if !a.estimates && let Some(windup) = &mut w.forest.windup { windup.advance(); return; }
        let mut hit = if a.estimates { w.aim.estimate.contact.clone() } else { ImpactEstimate::predict(w, now, false).contact };
        if hit.surface != Impact::Tree || hit.tree < 0 || hit.material == STONE { w.forest.windup = None; return; }
        if w.body.active {
            hit.energy *= sq(w.body.grip(1));
            hit.momentum *= w.body.grip(1);
        }
        w.actions.edge.load_wood(&mut hit);
        w.forest.prepare(&hit);
    }
    pub fn draw(w: &mut World, now: Eye, dt: f32) {
        let a = &w.actions;
        let blocked = w.tool.equipped && (w.tool.busy() || w.tool.load.volume() != 0 || w.tool.tilt > 0.05);
        if w.limbing.is_some() || !a.estimates || blocked || w.housing.active || (!a.striking() && !w.tool.equipped) {
            w.aim.key = None;
            w.aim.preview.clear();
            w.aim.marks.v.clear();
            if let Some(job) = &w.limbing {
                w.aim.estimate = ImpactEstimate::default();
                job.draw(&w.forest, now, &mut w.aim.marks);
            }
            return;
        }
        let key = Some(AimKey {
            revisions: [w.bed.revision, w.forest.revision, w.housing.revision, w.storage.revision, w.survival.revision,
                w.rock_revision, a.quarter, a.edge.loss, a.motion as i32, w.stone_damage.crack_revision,w.forest.debris.solid_revision()],
            strength: if w.body.active { w.body.grip(1) } else { 1. }, shovel: w.tool.equipped,
            grip: a.grip, tool: if w.tool.equipped { w.tool.implement } else { a.edge.tool }, p: now.p, yaw: now.yaw, pitch: now.pitch });
        // During a stationary wind-up every remaining substep before
        // the first possible contact has the identical sweep ahead.
        let (phase, seen) = (a.swing, &w.aim);
        let same_sweep = phase == seen.phase || (seen.phase > 0. && seen.phase <= phase && phase <= seen.estimate.valid_through && !a.hit);
        let refresh = key != seen.key || !same_sweep || w.forest.wood.iter().any(|part| !part.resting);
        if refresh {
            let estimate = ImpactEstimate::predict(w, now, true);
            let (old, next) = (&seen.estimate.contact, &estimate.contact);
            if key != seen.key || old.point != next.point || old.surface != next.surface || old.face != next.face
                || old.source != next.source || old.body != next.body || old.tree != next.tree || old.energy != next.energy {
                w.aim.preview.clear();
            }
            w.aim.estimate = estimate;
            w.aim.key = key;
            w.aim.phase = phase;
        }
        let mut preview = std::mem::take(&mut w.aim.preview);
        preview.advance(w, &w.aim.estimate, dt);
        if refresh || preview.changed() {
            let seen = &mut w.aim;
            seen.marks.v.clear();
            let detailed = preview.draw(&mut seen.marks);
            seen.estimate.draw_rings(&mut seen.marks, !detailed);
        }
        w.aim.preview = preview;
    }
}
