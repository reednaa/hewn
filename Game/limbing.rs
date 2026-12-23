//! Assisted limbing chooses the next collar and guides a swing. Only actual
//! blade contact can open a kerf or release a bough.
use crate::shaping::shaping::Frame;
use crate::world::*;

const HOLD: f32 = 0.38;
const WORK_DISTANCE: f32 = 0.63;
const ANGLES: [f32; 5] = [0.32, 0.85, 1.42, 2.15, 2.75];
const MAX_MISSES: usize = ANGLES.len() * 2;
const MAX_PREVIEW_VERTICES: usize = 12000;

/// A detached bough has a main stem too. Follow extensions to their fork
/// when the player sights the outer half of a branch.
fn side_branch(m: &Mesh, mut i: usize) -> Option<usize> {
    while let Some(l) = m.limbs.get(i) {
        if l.parent < 0 || l.role == TreeRole::Trunk {
            break;
        }
        if l.role == TreeRole::Branch {
            return Some(i);
        }
        i = l.parent as usize;
    }
    None
}

#[derive(Clone, Copy)]
struct Collar {
    p: V3,
    axis: V3,
    r: f32,
}

impl Collar {
    fn at(m: &Mesh, i: usize) -> Option<Self> {
        let l = m.limbs.get(i)?;
        if l.role != TreeRole::Branch || l.parent < 0 {
            return None;
        }
        let stem = &m.limbs[l.parent as usize];
        let axis = unit(l.b - l.a);
        // Rods begin inside the parent. Put the kerf just beyond its bark
        // and leave already-cut stubs alone, including after a reload.
        let n = unit(stem.b - stem.a);
        let t = saturate(treeparts::projection(stem, l.a));
        let bark = blend(stem.r0, stem.r1, t);
        let offset = distance(l.a, blend(stem.a, stem.b, t));
        let clearance = max(0., bark - offset) / max(0.45, length(cross(n, axis)));
        let along = clearance + 0.019 + l.r0 * 0.33;
        let len = distance(l.a, l.b);
        if len < along + max(0.025, l.r0 * 0.65) {
            return None;
        }
        Some(Self { p: l.a + axis * along, axis, r: blend(l.r0, l.r1, along / len) })
    }
    fn transform(self, pose: Frame) -> Self {
        Self { p: pose.point(self.p), axis: pose.direction(self.axis), ..self }
    }
    fn ring(self, marks: &mut Mesh) {
        let f = shaping::along_ref(self.p, self.axis, X);
        let at = |i: f32| {
            let (s, c) = (TAU * i / 16.).sin_cos();
            self.p + (f.x * c + f.z * s) * (self.r + 0.005)
        };
        for i in 0..16 {
            marks.rod(at(i as f32), at((i + 1) as f32), 0.0035, 0.0035, 4, 0xffffff, CONTACT_LINE);
        }
    }
}

#[derive(Clone, Copy)]
enum Selection {
    Stem,
    Branch(u32),
}
impl Selection {
    fn from(m: &Mesh, face: i32) -> Option<Self> {
        let i = wood::selected_limb(m, face) as usize;
        let l = m.limbs.get(i)?;
        if l.role == TreeRole::Root {
            return None;
        }
        if let Some(j) = side_branch(m, i) {
            Collar::at(m, j)?;
            return Some(Self::Branch(m.limbs[j].uid));
        }
        let stem = Self::Stem;
        (0..m.limbs.len()).any(|j| stem.includes(m, j)).then_some(stem)
    }
    fn includes(self, m: &Mesh, i: usize) -> bool {
        let l = &m.limbs[i];
        l.role == TreeRole::Branch
            && l.parent >= 0
            && match self {
                Self::Stem => side_branch(m, l.parent as usize).is_none(),
                Self::Branch(uid) => uid == l.uid,
            }
            && Collar::at(m, i).is_some()
    }
    fn queue(self, m: &Mesh) -> Vec<u32> {
        m.limbs.iter().enumerate().filter(|(i, _)| self.includes(m, *i)).map(|(_, l)| l.uid).collect()
    }
    fn label(self) -> &'static str {
        match self {
            Self::Stem => "Limb tree",
            Self::Branch(_) => "Remove branch",
        }
    }
}

/// The hand leads an arc through the collar. Its tangent is the cutting
/// direction. Drawing and the 120 Hz contact sweep use the same transform.
struct Chop {
    center: V3,
    forward: V3,
    handle: V3,
    phase: f32,
    stop: f32,
    released: bool,
}
impl Chop {
    fn new(eye: Eye, c: Collar, attempt: usize) -> Self {
        let reverse = attempt % MAX_MISSES >= ANGLES.len();
        let shoulder = if reverse { 0. } else { 0.34 };
        let towards = unit(c.p - eye.p + Y * 0.24 - eye.right() * shoulder);
        let side = cross(c.axis, towards);
        let side = if length_squared(side) > 0.005 { unit(side) } else { shaping::along_ref(c.p, c.axis, X).x };
        let reference = if reverse { Y } else { eye.right() + Y * 0.75 };
        let side = if dot(side, reference) > 0. { -side } else { side };
        let down = unit(cross(c.axis, side));
        let down = if dot(down, towards) < 0. { -down } else { down };
        let angle = ANGLES[attempt % ANGLES.len()];
        let forward = unit(side * angle.cos() + down * angle.sin());
        let across = cross(c.axis, forward);
        let across = if dot(across, towards) < 0. { -across } else { across };
        let tilt = if reverse { 0. } else { clamp(dot(c.axis, towards), -0.38, 0.38) };
        let handle = unit(across + c.axis * tilt);
        let center = if reverse { c.p + c.axis * min(0.018, c.r * 0.55) } else { c.p };
        Self { center, forward, handle, phase: 0., stop: 1., released: false }
    }
    fn pose(&self, eye: Eye, blade: &StoneEdge, phase: f32) -> StrikePose {
        let ready = smooth(0., 0.28, phase) * (1. - smooth(0.66, 1., phase));
        let angle = blend(-0.93f32, 0.48, smooth(0.28, 0.585, min(phase, self.stop)));
        let (s, c) = angle.sin_cos();
        let x = self.forward * c - self.handle * s;
        let y = self.handle * c + self.forward * s;
        let point = self.center + (y - self.handle) * 0.78;
        let mut frame = Frame::new(V3::ZERO, x, y, cross(x, y));
        let hand = point - frame.direction(blade.center - blade.grip);
        if ready < 1. {
            let idle = stroke_pose(eye, blade, 0., 0., 0.);
            let y = unit(blend(idle.frame.y, y, ready));
            frame = shaping::along_ref(V3::ZERO, y, unit(blend(idle.frame.x, x, ready)));
            frame.origin = blend(idle.hand, hand, ready) - frame.direction(blade.grip);
        } else {
            frame.origin = hand - frame.direction(blade.grip);
        }
        StrikePose { frame, hand: frame.point(blade.grip), edge: frame.point(blade.center) }
    }
}

/// Loose inventory wood keeps its original placement and identity until
/// the first real hit transfers it into the forest physics simulation.
struct Timber<'a> {
    shape: &'a Mesh,
    pose: Frame,
    body: Option<&'a Downwood>,
}
impl Timber<'_> {
    fn frame(&self, i: usize) -> Frame {
        self.body.map_or(self.pose, |b| b.motion.branches.frame(&self.pose, i as i32))
    }
    fn collar(&self, uid: u32) -> Option<Collar> {
        let i = self.shape.limbs.binary_search_by_key(&uid, |l| l.uid).ok()?;
        Some(Collar::at(self.shape, i)?.transform(self.frame(i)))
    }
}

pub struct Limbing {
    held: f32,
    start: Eye,
    tool: u64,
    body: u64,
    source: Option<SourceContact>,
    selection: Selection,
    branches: Vec<u32>,
    total: usize,
    skipped: usize,
    target: Option<Collar>,
    trial: Option<Chop>,
    chop: Option<Chop>,
    attempts: usize,
    misses: usize,
    waiting: f32,
    closest: f32,
    /// Seconds left of a side step, and whether this branch already had one.
    aside: f32,
    stepped: bool,
}
impl Limbing {
    pub fn pending(&self) -> bool {
        self.held < HOLD
    }
    fn equipped(w: &World) -> bool {
        let a = &w.actions;
        matches!(a.held, Item::Axe | Item::Assembly)
            && a.striking()
            && matches!(a.motion, Motion::Standard | Motion::Swing)
            && a.quarter == 0
            && a.swing == 0.
            && !a.edge.samples.is_empty()
            && !w.body.inspect
            && !w.housing.active
            && !w.carving.active()
            && w.survival.inv.hauled().is_none()
            && w.survival.inv.find(a.held).is_some_and(|obj| obj.id == a.edge.tool && crate::joinery::is_axe(&obj))
    }
    pub(crate) fn offer(w: &World, index: i32, face: i32) -> Option<&'static str> {
        if !Self::equipped(w) {
            return None;
        }
        let b = w.forest.wood.get(index as usize)?;
        if b.moving() {
            return None;
        }
        Some(Selection::from(&b.shape, face)?.label())
    }
    fn loose(w: &World, eye: Eye, id: i32) -> Option<(SourceContact, Selection)> {
        if !Self::equipped(w) || !matches!(w.survival.nodes.get(id as usize)?.item(), Item::Log | Item::Stick) {
            return None;
        }
        let (at, face, p) = w.survival.aimed_part(eye, id)?;
        if at.id != id || !Actions::visible(w, eye, p) || w.storage.trace(eye.p, p).is_some() {
            return None;
        }
        let selection = Selection::from(&at.object.as_ref()?.shape, face)?;
        Some((at, selection))
    }
    pub(crate) fn source_offer(w: &World, eye: Eye, id: i32) -> Option<&'static str> {
        Some(Self::loose(w, eye, id)?.1.label())
    }
    /// E is only deferred for a valid selection. A tap still interacts with
    /// the original target. A hold commits once, then the key can be released.
    pub fn press(w: &mut World, eye: Eye) -> bool {
        if w.limbing.is_some() || !Self::equipped(w) || w.housing.door_near(eye) || Actions::embedded(w, eye) >= 0 {
            return false;
        }
        let hit = Actions::downed(w, eye);
        let (body, selection, branches, source) = if let Some(b) = w.forest.wood.get(hit.body as usize) {
            if b.moving() {
                return false;
            }
            let Some(selection) = Selection::from(&b.shape, hit.face) else {
                return false;
            };
            (b.id, selection, selection.queue(&b.shape), None)
        } else {
            let Some((at, selection)) = Self::loose(w, eye, Actions::resource(w, eye)) else {
                return false;
            };
            let Some(a) = &at.object else {
                return false;
            };
            (a.id, selection, selection.queue(&a.shape), Some(at))
        };
        w.limbing = Some(Self {
            held: 0.,
            start: eye,
            tool: w.actions.edge.tool,
            body,
            source,
            selection,
            total: branches.len(),
            branches,
            skipped: 0,
            target: None,
            trial: None,
            chop: None,
            attempts: 0,
            misses: 0,
            waiting: 0.,
            closest: f32::INFINITY,
            aside: 0.,
            stepped: false,
        });
        true
    }
    pub fn release(w: &mut World) {
        if let Some(job) = w.limbing.take_if(|job| job.pending()) {
            Actions::interact(w, job.start);
        }
    }
    /// Stop any lengthy work on wood.
    pub fn cancel(w: &mut World) -> bool {
        if crate::breaking::Breaking::cancel(w) {
            return true;
        }
        let Some(job) = w.limbing.take() else {
            return false;
        };
        if !job.pending() {
            w.actions.flash_for("Limbing stopped", 0.85);
        }
        true
    }
    pub(crate) fn progress(&self) -> f32 {
        saturate(self.held / HOLD)
    }
    pub(crate) fn inspect(&self) -> serde_json::Value {
        serde_json::json!({"wood":self.body,"pending":self.pending(),"total":self.total,"remaining":self.branches.len(),
            "skipped":self.skipped,"cut":self.target.map(|c|crate::observe::xyz(c.p)),"phase":self.chop.as_ref().map(|c|c.phase)})
    }
    pub(crate) fn hint(&self) -> String {
        if self.pending() {
            return format!("Hold E   {}     Release   Take or haul", self.selection.label());
        }
        format!("Limbing   {} / {}     Move, click or Esc to stop", min(self.total, self.total - self.branches.len() + 1), self.total)
    }
    pub(crate) fn pose(&self, eye: Eye, edge: &StoneEdge) -> Option<StrikePose> {
        let chop = self.chop.as_ref()?;
        Some(chop.pose(eye, edge, chop.phase))
    }
    fn timber<'a>(&'a self, forest: &'a Forest) -> Option<Timber<'a>> {
        if let Some(at) = &self.source {
            Some(Timber { shape: &at.object.as_ref()?.shape, pose: at.pose, body: None })
        } else {
            let b = forest.wood.iter().find(|b| b.id == self.body)?;
            Some(Timber { shape: &b.shape, pose: b.pose, body: Some(b) })
        }
    }
    fn on_target(&self, w: &World, hit: &WoodImpact) -> bool {
        if !hit.valid() {
            return false;
        }
        let Some(uid) = self.branches.last() else {
            return false;
        };
        let matches = |shape: &Mesh, face| shape.limbs.get(wood::selected_limb(shape, face) as usize).is_some_and(|l| l.uid == *uid);
        if let Some(source) = &self.source {
            if hit.surface != Impact::Source || hit.source != source.id {
                return false;
            }
            let at = w.survival.contact(hit.source, hit.face);
            return at.object.is_some_and(|a| a.id == self.body && matches(&a.shape, hit.face - at.first));
        }
        hit.surface == Impact::Tree
            && w.forest.wood.get(hit.body as usize).is_some_and(|b| b.id == self.body && !b.moving() && matches(&b.shape, hit.face))
    }
    pub(crate) fn draw(&self, forest: &Forest, eye: Eye, marks: &mut Mesh) {
        if !self.pending() {
            if self.chop.as_ref().is_none_or(|c| c.stop >= 1.)
                && let Some(c) = self.target
            {
                c.ring(marks);
            }
            return;
        }
        let Some(timber) = self.timber(forest) else {
            return;
        };
        let m = timber.shape;
        for &uid in &self.branches {
            if marks.v.len() >= MAX_PREVIEW_VERTICES {
                return;
            }
            if let Some(c) = timber.collar(uid)
                && (distance(c.p, eye.p) < 3. || matches!(self.selection, Selection::Branch(_)))
            {
                c.ring(marks);
            }
        }
        for (i, l) in m.limbs.iter().enumerate() {
            // Ghost the stem that remains. Limit preview geometry even for
            // a deeply notched trunk with a large exposed cut surface.
            if l.role == TreeRole::Foliage || side_branch(m, i).is_some() || marks.v.len() >= MAX_PREVIEW_VERTICES {
                continue;
            }
            let frame = timber.frame(i);
            let (a, b) = (frame.point(l.a), frame.point(l.b));
            let side = unit(cross(b - a, eye.p - a));
            for n in [side, -side] {
                marks.rod(a + n * l.r0, b + n * l.r1, 0.0016, 0.0016, 3, 0xffffff, DAMAGE_LINE);
            }
            if marks.v.len() >= MAX_PREVIEW_VERTICES {
                break;
            }
            for t in m.v[l.first as usize..(l.first + l.count) as usize].chunks_exact(3).take((MAX_PREVIEW_VERTICES - marks.v.len()) / 3) {
                let [a, b, c] = [0, 1, 2].map(|k| frame.point(t[k].pos()));
                let n = face(a, b, c);
                let d = n * 0.002;
                marks.tri_n(a + d, b + d, c + d, 0xffffff, RELEASE_PATCH, n);
            }
        }
    }

    // Use the normal walker for crouching and short steps. Collisions,
    // terrain, water and the player's physical condition still apply.
    pub(crate) fn guide(&self, eye: &mut Eye, dt: f32) -> V2 {
        let Some(c) = self.target else {
            return V2::ZERO;
        };
        let mut aim = *eye;
        aim.look_at(c.p + Y * 0.055);
        let turn = (aim.yaw - eye.yaw + PI).rem_euclid(TAU) - PI;
        eye.yaw += clamp(turn, -4. * dt, 4. * dt);
        eye.pitch = clamp(eye.pitch + clamp(aim.pitch - eye.pitch, -3. * dt, 3. * dt), -1.54, 1.54);
        let delta = c.p.xz() - eye.p.xz();
        let distance = length(delta);
        let stance = Self::reach(c.p - eye.p) - 0.06;
        if self.aside > 0. {
            let v = v2(-delta.y, delta.x) * (0.84 / max(0.05, distance));
            return v2(dot(v, eye.right().xz()), dot(v, cross(Y, eye.right()).xz()));
        }
        if self.trial.is_some() || self.chop.is_some() || distance <= stance {
            return V2::ZERO;
        }
        let mut v = delta * (min(0.84, (distance - stance) * 4.) / distance);
        // Boughs of the same whorl can bar the straight way. Walk round them,
        // first to one side and then further back to the other.
        if self.waiting > 1.1 {
            let (s, c) = if self.waiting < 2.2 { 1.25f32 } else { -1.25 }.sin_cos();
            v = v2(v.x * c - v.y * s, v.x * s + v.y * c);
        }
        v2(dot(v, eye.right().xz()), dot(v, cross(Y, eye.right()).xz()))
    }
    fn reach(delta: V3) -> f32 {
        clamp(max(0., sq(1.35) - sq(delta.y)).sqrt(), 0.32, WORK_DISTANCE)
    }
    fn next(&mut self, skipped: bool) {
        self.branches.pop();
        self.skipped += skipped as usize;
        self.target = None;
        self.trial = None;
        self.attempts = 0;
        self.closest = f32::INFINITY;
        (self.aside, self.stepped) = (0., false);
        self.misses = 0;
        self.waiting = 0.;
    }
    pub(crate) fn tick(w: &mut World, eye: Eye, dt: f32) {
        let Some(mut job) = w.limbing.take() else {
            return;
        };
        if job.advance(w, eye, dt) {
            w.limbing = Some(job);
        }
    }
    fn advance(&mut self, w: &mut World, eye: Eye, dt: f32) -> bool {
        if self.tool != w.actions.edge.tool || w.actions.swing > 0. || w.actions.quarter != 0 || w.housing.active || w.carving.active() {
            return false;
        }
        if self.pending() {
            self.held += dt;
            if self.pending() {
                return true;
            }
            if !Self::equipped(w) {
                return false;
            }
        }
        if self.chop.is_some() {
            return self.swing(w, eye, dt);
        }
        if self.branches.is_empty() {
            if self.skipped != 0 {
                w.actions.flash("Branches out of reach   Try the other side");
            } else {
                w.actions.flash_for(if self.total == 1 { "Branch removed" } else { "Limbing complete" }, 1.4);
            }
            return false;
        }
        if self.aside > 0. {
            self.aside -= dt;
            return true;
        }
        self.waiting += dt;
        let Some(timber) = self.timber(&w.forest) else {
            return false;
        };
        if timber.body.is_some_and(Downwood::moving) {
            if self.waiting > 6. {
                w.actions.flash("Let the wood settle");
                return false;
            }
            return true;
        }
        let last = self.branches.len() - 1;
        let slot = if self.target.is_none() {
            // Approach the nearest remaining junction on the original stem.
            // The forest renumbers limbs and replaces IDs after each split.
            let d = |uid| timber.collar(uid).map_or(f32::INFINITY, |c| distance_squared(eye.p, c.p));
            self.branches.iter().enumerate().min_by(|(_, a), (_, b)| d(**a).total_cmp(&d(**b))).unwrap().0
        } else {
            last
        };
        let collar = timber.collar(self.branches[slot]);
        self.branches.swap(slot, last);
        let Some(c) = collar else {
            self.next(false);
            return true;
        };
        self.target = Some(c);
        let delta = c.p - eye.p;
        // Give a long trunk as much approach time as it needs while the
        // player is making progress. A blocked path must not loop forever.
        if length(delta.xz()) + 0.25 < self.closest {
            self.closest = length(delta.xz());
            self.waiting = 0.;
        }
        if self.waiting > 5. || delta.y > 0.55 || c.p.y + c.r < w.floor(c.p.xz()) - 0.02 {
            self.next(true);
            return true;
        }
        // Prefer a close stance. If a branch blocks the player's feet,
        // a longer shaft can still reach over it from the near side.
        let edge = &w.actions.edge;
        let shaft = distance(edge.center, edge.grip);
        let over = self.waiting > 0.8 && length(delta + Y * 0.24) <= 0.65 + min(0.56, shaft);
        if self.waiting < 0.15
            || (!over && length(delta.xz()) > Self::reach(delta))
            || length(delta) > 1.36
            || dot(eye.forward(), unit(delta)) < 0.96
        {
            return true;
        }
        if w.body.active && w.body.grip(1) < 0.1 {
            w.actions.flash("Cannot grip the axe");
            return false;
        }

        // Probe only one segment per tick and stop at the first obstruction.
        // Replay the sweep on the real stroke, since objects can move.
        let mut chop = self.trial.take().unwrap_or_else(|| {
            let mut trial = Chop::new(eye, c, self.attempts);
            trial.phase = (0.28 * Actions::PERIOD / dt).floor() * dt / Actions::PERIOD;
            self.attempts += 1;
            self.misses += 1;
            trial
        });
        let from = chop.pose(eye, edge, chop.phase);
        chop.phase += dt / Actions::PERIOD;
        let to = chop.pose(eye, edge, chop.phase);
        let preview = sweep_edge(w, edge, &from, &to, dt, true);
        if !preview.valid() && chop.phase < 0.55 {
            self.trial = Some(chop);
            return true;
        }
        if !self.on_target(w, &preview) {
            if self.misses >= MAX_MISSES {
                // Something stands in the way of every swing from here.
                // Try once more from a step further round.
                if self.stepped { self.next(true); } else { (self.aside, self.stepped, self.misses, self.waiting) = (0.8, true, 0, 0.); }
            }
            return true;
        }
        chop.phase = 0.;
        self.chop = Some(chop);
        w.actions.sound(Cue::Swish);
        true
    }
    fn swing(&mut self, w: &mut World, eye: Eye, dt: f32) -> bool {
        let mut chop = self.chop.take().unwrap();
        let phase = chop.phase;
        chop.phase += dt / Actions::PERIOD;
        if chop.stop >= 1. && chop.phase >= 0.28 && phase < 0.585 {
            let from = chop.pose(eye, &w.actions.edge, phase);
            let to = chop.pose(eye, &w.actions.edge, chop.phase);
            let hit = Actions::sweep(w, &from, &to, dt);
            if hit.valid() {
                chop.stop = blend(phase, chop.phase, hit.fraction);
                if self.on_target(w, &hit) {
                    let index = if self.source.is_some() { w.forest.wood.len() } else { hit.body as usize };
                    Actions::resolve_hit(w, hit);
                    let Some(b) = w.forest.wood.get(index) else {
                        return false;
                    };
                    self.source = None;
                    if self.tool != w.actions.edge.tool {
                        return false;
                    }
                    let d = &w.forest.last;
                    if d.removed > 0 || d.failed > 0 {
                        self.misses = 0;
                    }
                    chop.released = d.released;
                    self.body = b.id;
                }
            }
        }
        if chop.phase >= 1. {
            let released = chop.released;
            self.waiting = 0.;
            if released {
                self.next(false);
            } else if self.misses >= MAX_MISSES || self.attempts >= 48 {
                self.next(true);
            }
        } else {
            self.chop = Some(chop);
        }
        true
    }
}
