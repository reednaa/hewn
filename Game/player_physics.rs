pub use crate::forearm::*;
pub use crate::timber_dynamics::*;
pub mod anatomy {
pub use crate::anatomy::anatomy::*;
use super::*;
use crate::shaping::shaping::{self, Frame};
use crate::stone_contact::TimberWorld;
#[derive(Clone, Default)]
pub struct Segment { pub motion: TimberDynamics, pub offset: Frame }
pub type Frames = [Frame; PARTS];
/// A driven rigid body for each anatomical section. Walking and aiming
/// supply the unloaded frames. Dynamics produces the displacement from them.
#[derive(Clone, Default)]
pub struct PlayerPhysics { pub segments: Vec<Segment>, pub falling: bool }

pub(crate) const GRAMS: [i32; PARTS] = [4600, 1100, 17400, 9500, 9700, 1880, 1880, 1220, 1220, 490, 490, 7600, 7600, 3600, 3600, 1040, 1040];

fn relative(base: &Frame, f: &Frame) -> Frame {
    let local = |v: V3| v3(dot(base.x, v), dot(base.y, v), dot(base.z, v));
    Frame { origin: local(f.origin - base.origin), x: local(f.x), y: local(f.y), z: local(f.z) }
}
fn envelope(section: &Section) -> Mesh {
    let mut shape = Mesh::default();
    let point = |r: Ring, i: i32| {
        let t = TAU * (i % 12) as f32 / 12.;
        v3(r.x * t.cos(), r.y, r.back + r.z * t.sin())
    };
    let (front, back) = (section.front(), section.back());
    for i in 0..12 {
        for pair in section.rings.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            shape.quad(point(a, i), point(b, i), point(b, i + 1), point(a, i + 1), 0, LOOSE);
        }
        shape.tri(v3(0., front.y, front.back), point(front, i), point(front, i + 1), 0, LOOSE);
        shape.tri(v3(0., back.y, back.back), point(back, i + 1), point(back, i), 0, LOOSE);
    }
    shape
}

/// Linear and angular velocity of every section during a joint solve.
struct Motion { v: [V3; PARTS], w: [V3; PARTS] }
/// Relative spin of two sections about one axis.
struct Hinge { i: usize, j: usize, axis: V3, ia: V3, ib: V3, scale: f32 }
impl Hinge {
    fn new(s: &[Segment], pose: &Frames, i: usize, j: usize, axis: V3) -> Hinge {
        let (ia, ib) = (s[i].motion.inverse_inertia(&pose[i], axis), s[j].motion.inverse_inertia(&pose[j], axis));
        Hinge { i, j, axis, ia, ib, scale: 1. / dot(axis, ia + ib) }
    }
    #[inline] fn rate(&self, m: &Motion) -> f32 { dot(self.axis, m.w[self.i] - m.w[self.j]) }
    #[inline] fn impulse(&self, m: &mut Motion, j: f32) { m.w[self.i] += self.ia * j; m.w[self.j] -= self.ib * j; }
    /// Change the relative spin by `delta`.
    #[inline] fn adjust(&self, m: &mut Motion, delta: f32) { self.impulse(m, delta * self.scale); }
}
/// Relative velocity along one axis at a point on each section. Poses stay
/// fixed during a solve, so the arms and inverse inertia are found once.
struct Row { i: usize, j: usize, axis: V3, ra: V3, rb: V3, ia: V3, ib: V3, ma: f32, mb: f32, scale: f32 }
impl Row {
    fn new(s: &[Segment], pose: &Frames, (i, p): (usize, V3), (j, q): (usize, V3), axis: V3) -> Row {
        let (a, b) = (&s[i].motion, &s[j].motion);
        let (ra, rb) = (cross(p - a.center(&pose[i]), axis), cross(q - b.center(&pose[j]), axis));
        let (ia, ib) = (a.inverse_inertia(&pose[i], ra), b.inverse_inertia(&pose[j], rb));
        let (ma, mb) = (1. / a.mass, 1. / b.mass);
        Row { i, j, axis, ra, rb, ia, ib, ma, mb, scale: 1. / (ma + mb + dot(ra, ia) + dot(rb, ib)) }
    }
    #[inline] fn rate(&self, m: &Motion) -> f32 {
        dot(self.axis, m.v[self.i] - m.v[self.j]) + dot(self.ra, m.w[self.i]) - dot(self.rb, m.w[self.j])
    }
    #[inline] fn adjust(&self, m: &mut Motion, delta: f32) {
        let j = delta * self.scale;
        m.v[self.i] += self.axis * (j * self.ma);
        m.w[self.i] += self.ia * j;
        m.v[self.j] -= self.axis * (j * self.mb);
        m.w[self.j] -= self.ib * j;
    }
}
struct Knee { track: [(Hinge, f32); 2], swing: Hinge, lo: f32, hi: f32 }
struct Joint { stop: Option<(Hinge, f32)>, knee: Option<Knee>, socket: [(Row, f32); 3] }

impl PlayerPhysics {
    /// The section each joint hangs from, -1 at the hips.
    pub const PARENT: [i32; PARTS] = [1, 2, 3, 4, -1, 2, 2, 5, 6, 7, 8, 4, 4, 11, 12, 13, 14];
    pub fn fit(&mut self) {
        if !self.segments.is_empty() { return; }
        self.segments = sections().iter().zip(GRAMS).map(|(section, grams)| {
            let mut s = Segment::default();
            assert!(s.motion.fit(&envelope(section), grams), "Cannot fit player section");
            s
        }).collect();
    }
    pub fn impact(&mut self, part: Part, pose: &Frame, local: V3, impulse: V3, work: f32, speed: f32) {
        self.fit();
        self.segments[part].motion.receive_strike(pose, pose.point(local), impulse, work, speed);
    }
    /// A joint is specified in child coordinates. On loss of muscle
    /// control, record the same point and rest orientation in its parent.
    pub fn attachment(part: Part) -> V3 {
        match part {
            L_FOOT.. => v3(0., 0.040, 0.065),
            L_THIGH.. => Y * 0.195,
            L_HAND.. => Y * 0.046,
            L_ARM.. => Y * 0.141,
            HEAD => Y * -0.078,
            NECK => Y * -0.051,
            CHEST => Y * -0.124,
            _ => Y * -0.093,
        }
    }
    /// Every jointed section with its parent.
    fn joints() -> impl DoubleEndedIterator<Item = (Part, Part)> { (0..PARTS).filter(|&i| i != HIPS).map(|i| (i, Self::PARENT[i] as usize)) }
    /// Visit the joints from the hips outwards on even passes, back on odd ones.
    fn sweep_joints(pass: i32, mut visit: impl FnMut(Part, Part)) {
        if pass % 2 != 0 { Self::joints().for_each(|(i, j)| visit(i, j)) } else { Self::joints().rev().for_each(|(i, j)| visit(i, j)) }
    }
    /// Use short chains of spheres inscribed in the moving sections for
    /// self contact. Neighbouring sections overlap by design at the joint.
    /// Returns a row and its separation speed for each overlap.
    fn contacts(&self, pose: &Frames, dt: f32) -> Vec<(Row, f32)> {
        const RADIUS: [f32; PARTS] = [0.083, 0.047, 0.112, 0.092, 0.091, 0.049, 0.049, 0.040, 0.040, 0.034, 0.034, 0.069, 0.069, 0.053, 0.053, 0.044, 0.044];
        let step = |k: usize| {
            let a = &pose[k];
            match k { L_FOOT.. => a.z * 0.072, L_THIGH.. => a.y * 0.135, L_HAND.. => a.y * 0.027, L_ARM.. => a.y * 0.095, CHEST.. => a.x * 0.052, _ => V3::ZERO }
        };
        let mut out = Vec::new();
        for i in 1..PARTS { for j in 0..i {
            if Self::PARENT[i] == j as i32 || Self::PARENT[j] == i as i32 { continue; }
            let (f, g) = (pose[i].origin, pose[j].origin);
            if distance_squared(f, g) > sq(0.52) { continue; }
            let (x, y, reach) = (step(i), step(j), RADIUS[i] + RADIUS[j]);
            let mut best = (sq(reach), V3::ZERO, V3::ZERO);
            for u in -1..=1 { for v in -1..=1 {
                let (p, q) = (f + u as f32 * x, g + v as f32 * y);
                let d = distance_squared(p, q);
                if d < best.0 { best = (d, p, q); }
            } }
            let (d, a, b) = best;
            if d < sq(reach) && d > 1.0e-10 {
                let p = blend(a, b, RADIUS[i] / reach);
                out.push((Row::new(&self.segments, pose, (i, p), (j, p), unit(a - b)), min(1.6, (reach - d.sqrt()) * 0.22 / dt)));
            }
        } }
        out
    }
    fn fall<W: TimberWorld>(&mut self, w: &W, pose: &mut Frames, dt: f32) {
        if !self.falling {
            for (i, j) in Self::joints() { self.segments[i].offset = relative(&pose[j], &pose[i]); }
            self.falling = true;
        }
        let pairs = self.contacts(pose, dt);
        // Angular stops, expressed as maximum swing from the joint's
        // last driven orientation. Prevent inversion under compression.
        const LIMITS: [f32; PARTS] = [0.55, 0.47, 0.34, 0.38, 0., 1.7, 1.7, 1.6, 1.6, 0.92, 0.92, 1.1, 1.1, 1.35, 1.35, 0.66, 0.66];
        let s = &self.segments;
        let mut m = Motion { v: std::array::from_fn(|i| s[i].motion.velocity), w: std::array::from_fn(|i| s[i].motion.omega) };
        // Passive joint resistance. Equal and opposite angular impulses
        // let the whole figure turn freely while limiting relative spin.
        let joints: [Option<Joint>; PARTS] = std::array::from_fn(|i| {
            let j = usize::try_from(Self::PARENT[i]).ok()?;
            let (f, g) = (pose[i], pose[j]);
            let rest = shaping::combined(&g, &s[i].offset);
            let bend = (cross(f.x, rest.x) + cross(f.y, rest.y) + cross(f.z, rest.z)) * 0.5;
            let sine = length(bend);
            let stop = (sine > 1.0e-5).then(|| {
                let cosine = 0.5 * (dot(f.x, rest.x) + dot(f.y, rest.y) + dot(f.z, rest.z) - 1.);
                let gap = sine.atan2(cosine) - LIMITS[i];
                (Hinge::new(s, pose, i, j, bend / sine), gap * (if gap > 0. { 0.32 } else { 1. }) / dt)
            });
            let delta = bend * (if i <= BELLY { 290. } else { 78. }) + (m.w[j] - m.w[i]) * 14.;
            for axis in [X, Y, Z] { Hinge::new(s, pose, i, j, axis).adjust(&mut m, dt * dot(delta, axis)); }
            // Keep the two knee axes aligned. The calf can swing
            // around the thigh's local X axis until the leg straightens.
            let knee = (i == L_CALF || i == R_CALF).then(|| {
                let error = cross(f.x, g.x);
                let angle = dot(f.y, g.z).atan2(dot(f.y, g.y));
                let (lo, hi) = (-2.15 - angle, 0.025 - angle);
                Knee {
                    track: [g.y, g.z].map(|axis| (Hinge::new(s, pose, i, j, axis), dot(error, axis) * (0.27 / dt))),
                    swing: Hinge::new(s, pose, i, j, g.x),
                    lo: lo * (if lo > 0. { 0.28 } else { 1. }) / dt,
                    hi: hi * (if hi < 0. { 0.28 } else { 1. }) / dt,
                }
            });
            let at = Self::attachment(i);
            let (p, q) = (f.point(at), g.point(s[i].offset.point(at)));
            let bias = (q - p) * (0.26 / dt);
            Some(Joint { stop, knee, socket: [X, Y, Z].map(|axis| (Row::new(s, pose, (i, p), (j, q), axis), dot(bias, axis))) })
        });
        // Sequential impulses at the two joint sockets. World contact
        // from the preceding substep propagates up the chain.
        for pass in 0..9 {
            for (row, speed) in &pairs {
                let change = speed - row.rate(&m);
                if change > 0. { row.adjust(&mut m, change); }
            }
            Self::sweep_joints(pass, |i, _| {
                let Some(joint) = &joints[i] else { return };
                if let Some(knee) = &joint.knee {
                    for (hinge, speed) in &knee.track { let rate = hinge.rate(&m); hinge.adjust(&mut m, speed - rate); }
                    let rate = knee.swing.rate(&m);
                    let allowed = clamp(rate, knee.lo, knee.hi);
                    if allowed != rate { knee.swing.adjust(&mut m, allowed - rate); }
                }
                if let Some((hinge, limit)) = &joint.stop {
                    let rate = limit - hinge.rate(&m);
                    if rate > 0. { hinge.adjust(&mut m, rate); }
                }
                for (row, speed) in &joint.socket { let rate = row.rate(&m); row.adjust(&mut m, speed - rate); }
            });
        }
        for (i, (s, pose)) in self.segments.iter_mut().zip(pose.iter_mut()).enumerate() {
            s.motion.velocity = m.v[i];
            s.motion.omega = m.w[i];
            s.motion.wake();
            s.motion.step(w, pose, dt, None, None, &[], &mut ());
        }
        // An abrupt stop at the ground can separate sockets after the
        // velocity solve. Close excess stretch around the common centre
        // of mass without adding momentum or stiffening small motions.
        for pass in 0..4 {
            Self::sweep_joints(pass, |i, j| {
                let at = Self::attachment(i);
                let (p, q) = (pose[i].point(at), pose[j].point(self.segments[i].offset.point(at)));
                let d = distance(p, q);
                if d <= 0.006 { return; }
                let correction = (q - p) * (1. - 0.006 / d);
                let share = GRAMS[i] as f32 / (GRAMS[i] + GRAMS[j]) as f32;
                pose[i].origin += correction * (1. - share);
                pose[j].origin -= correction * share;
            });
        }
    }
    pub fn step<W: TimberWorld>(&mut self, w: &W, pose: &mut Frames, dt: f32, limp: bool) {
        if self.segments.is_empty() || dt <= 0. { return; }
        if limp || self.falling {
            // Resolve the joints after each 240 Hz world contact step.
            for _ in 0..2 { self.fall(w, pose, dt * 0.5); }
            return;
        }
        let goal = *pose;
        for (p, s) in pose.iter_mut().zip(&self.segments) { *p = shaping::combined(p, &s.offset); }
        // Drive the two copies of each joint toward the same displacement.
        // Use the reduced mass at the attachment to avoid kicking a light
        // hand or foot when its much heavier neighbour changes direction.
        for (i, j) in Self::joints() {
            let joint = goal[i].point(Self::attachment(i));
            let p = pose[i].point(shaping::inverse_point(&goal[i], joint));
            let q = pose[j].point(shaping::inverse_point(&goal[j], joint));
            let slip = self.segments[j].motion.velocity_at(&pose[j], q) - self.segments[i].motion.velocity_at(&pose[i], p);
            let force = (q - p) * 6400. + slip * 85.;
            if length_squared(force) < 1.0e-8 { continue; }
            let impulse = force * (dt * Row::new(&self.segments, pose, (i, p), (j, q), unit(force)).scale);
            self.segments[i].motion.impulse(&pose[i], p, impulse);
            self.segments[j].motion.impulse(&pose[j], q, -impulse);
        }
        for ((s, f), g) in self.segments.iter_mut().zip(pose).zip(&goal) {
            let m = &mut s.motion;
            let torque = (cross(f.x, g.x) + cross(f.y, g.y) + cross(f.z, g.z)) * 0.5;
            let delta = m.center(g) - m.center(f);
            if length_squared(delta) + length_squared(torque) < 1.0e-11 && length_squared(m.velocity) + length_squared(m.omega) < 1.0e-8 {
                *f = *g;
                s.offset = Frame::default();
                m.velocity = V3::ZERO;
                m.omega = V3::ZERO;
                continue;
            }
            // The pose controller supports the weight. The shared solver
            // integrates free spin, gravity, world contact and friction.
            // Split the support impulse around the solver's ballistic
            // drift, so a stationary section gains no vertical velocity.
            let support = Y * (0.5 * 9.81 * dt);
            let drive = dt * (delta * 1010. - m.velocity * 25.);
            m.velocity += support + drive;
            m.omega += dt * (torque * 790. - m.omega * 21.);
            m.step(w, f, dt, None, None, &[], &mut ());
            m.velocity += support;
            let slide = f.origin - g.origin;
            f.origin = g.origin + slide * min(1., 0.050 / max(0.001, length(slide)));
            s.offset = relative(g, f);
        }
    }
}
}
