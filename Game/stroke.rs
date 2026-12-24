pub use crate::assembly::*;
pub use crate::contact::*;
use shaping::{Extents, Frame};

/// The stone edge is sampled from the triangles belonging to the two or
/// three chips bound to the shaft. Nothing in this file targets a tree.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
#[repr(u8)]
pub enum Motion { #[default] Standard, Swing, Thrust, Scrape, Scoop, Draw }
impl Motion {
    pub fn from_index(i: u32) -> Option<Motion> {
        use Motion::*;
        [Standard, Swing, Thrust, Scrape, Scoop, Draw].get(i as usize).copied()
    }
}
/// Contact in the plane perpendicular to the active face. Measure the outer
/// skin, not the bounding box of the head (or the name of the assembly).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ContactProfile { pub span: f32, pub depth: f32, pub area: f32, pub edge: f32, pub point: f32 }
impl ContactProfile {
    pub fn measure(m: &Mesh, axis: V3, tangent: V3, wear: f32) -> ContactProfile {
        let top = m.v.iter().fold(f32::NEG_INFINITY, |t, v| t.max(dot(v.pos(), axis)));
        let side = cross(axis, tangent);
        let (mut lo, mut hi) = (V2::splat(f32::INFINITY), V2::splat(f32::NEG_INFINITY));
        let mut project = |p: V3| {
            let s = v2(dot(p, tangent), dot(p, side));
            lo = vmin(lo, s);
            hi = vmax(hi, s);
        };
        let plane = top - 0.0025;
        for t in m.v.chunks_exact(3) {
            let p = [t[0].pos(), t[1].pos(), t[2].pos()];
            let h = p.map(|p| dot(p, axis) - plane);
            for i in 0..3 {
                let j = (i + 1) % 3;
                if h[i] >= 0. { project(p[i]); }
                if (h[i] >= 0.) != (h[j] >= 0.) { project(blend(p[i], p[j], h[i] / (h[i] - h[j]))); }
            }
        }
        let dims = vmax(hi - lo, V2::splat(0.0015));
        let (span, depth) = (dims.x.max(dims.y), dims.x.min(dims.y) + 0.003 * wear);
        let thin = saturate(1. - depth / 0.023);
        ContactProfile { span, depth, area: clamp(0.32 * span * depth, 0.000017, 0.005),
            edge: saturate((span / depth - 1.2) / 4.) * thin, point: saturate(1. - span / 0.03) * thin }
    }
}
/// The outward face of a hand tool after a number of quarter turns.
fn quarter_axis(quarter: i32) -> V3 { [X, Z, -X, -Z][quarter as usize & 3] }

#[derive(Clone, Debug)]
pub struct StoneEdge {
    pub profile: ContactProfile,
    pub quarter: i32,
    pub mode: Motion,
    pub hard: bool,
    pub tool: u64,
    pub samples: Vec<V3>,
    /// Chip number of a sample, or its vertex in the skin under a custom grip.
    pub flakes: Vec<i32>,
    pub center: V3, pub grip: V3,
    pub loss: i32,
    pub kg: f32, pub width: f32, pub thickness: f32, pub recession: f32, pub flat: f32, pub cutting: f32,
}
impl Default for StoneEdge {
    fn default() -> Self {
        StoneEdge { profile: Default::default(), quarter: 0, mode: Motion::Standard, hard: true, tool: 0, samples: Vec::new(), flakes: Vec::new(),
            center: V3::ZERO, grip: V3::ZERO, loss: 0, kg: 0., width: 0., thickness: 0., recession: 0., flat: 0., cutting: 1. }
    }
}
impl StoneEdge {
    pub fn orient(&self, f: &mut Frame) { for _ in 0..self.quarter { (f.x, f.z) = (-f.z, f.x); } }
    /// Hold any object by hand.
    pub fn grasp(&mut self, a: &Artifact, how: Motion, hand: V3, side: i32) {
        *self = StoneEdge { tool: a.id, mode: how, loss: a.edge_loss(), grip: hand, ..Default::default() };
        let cuboid = shaping::bounds(&a.shape);
        let end = how == Motion::Thrust || a.item == Item::Stick || a.item == Item::Log;
        self.quarter = if end { 0 } else { side % 4 };
        let axis = if end { Y } else { quarter_axis(self.quarter) };
        self.profile = ContactProfile::measure(&a.shape, axis, if end { X } else { Y }, a.wear);
        let reach = dot(cuboid.size(), vabs(axis));
        let top = dot(cuboid.mid(), axis) + 0.5 * reach - min(0.014, reach * 0.17);
        let mut patch = Extents::default();
        self.hard = false;
        for (i, v) in a.shape.v.iter().enumerate() {
            let p = v.pos();
            if dot(p, axis) < top { continue; }
            patch.add(p);
            let stone = matches!(v.attrs & 255, STONE | STEEL | FINISH);
            self.hard |= stone;
            if self.samples.len() < 768 {
                self.samples.push(p);
                self.flakes.push(if stone { i as i32 } else { -1 });
            }
        }
        if self.samples.is_empty() { self.hard = true; return; }
        self.center = patch.mid();
        self.width = max(0.004, if end { patch.size().x } else { patch.size().y });
        self.thickness = self.profile.depth;
        let m = work::measure(a);
        let kg = a.milligrams() as f32 * 1.0e-6;
        let lever = max(0.04, distance(hand, self.center));
        let inertia = m.inertia + kg * (distance_squared(m.center, hand) - distance_squared(m.center, a.grip));
        self.kg = 0.22 + clamp(inertia / sq(lever), 0., kg);
        if how == Motion::Scrape { self.kg *= 0.19; }
        self.flat = if self.hard { 0.0007 } else { 0.005 } + a.wear * 0.005;
        self.cutting = if self.hard { 0.14 + 0.86 * max(self.profile.edge, self.profile.point * 0.5) } else { 0.09 } / (1. + self.flat * 120.);
    }
    /// Broad hard faces transmit a bending impulse to a notch even if
    /// they cannot slice fresh fibres. The crush solver pays for any
    /// material removed before applying residual energy to the section.
    pub fn load_wood(&self, hit: &mut WoodImpact) {
        if self.hard && self.profile.area >= 0.00032 && self.cutting < 0.5 {
            hit.stone = true;
            hit.energy *= 0.72;
        } else {
            hit.energy *= self.cutting;
        }
    }
    /// Hold a crafted tool by its shaft.
    pub fn mount(&mut self, a: &Artifact) {
        *self = StoneEdge { tool: a.id, loss: a.edge_loss(), ..Default::default() };
        let chips = workshop::of(&a.parts, Item::Stone);
        if chips.is_empty() { return; }
        let (mut head, mut original) = (Extents::default(), Extents::default());
        let mut stone = 0f32;
        let mut mounts = Vec::with_capacity(chips.len());
        for (i, chip) in chips.iter().enumerate() {
            stone += chip.milligrams() as f32 * 1.0e-6;
            let m = workshop::stone_mount(a.item, a.length, i as i32, chips.len() as i32, chip);
            for v in &chip.shape.v { head.add(m.point(v.pos())); }
            for v in &chip.original().v { original.add(m.point(v.pos())); }
            mounts.push(m);
        }
        let rim = |e: &Extents| e.hi.x - min(0.026, e.size().x * 0.30);
        // Visit points spaced along each edge near the blade.
        let skin = |m: &Frame, mesh: &Mesh, limit: f32, visit: &mut dyn FnMut(V3)| {
            for t in mesh.v.chunks_exact(3) {
                let v = [0, 1, 2].map(|j| m.point(t[j].pos()));
                if length_squared(cross(v[1] - v[0], v[2] - v[0])) < 1.0e-22 { continue; }
                for e in 0..3 {
                    let (p, q) = (v[e], v[(e + 1) % 3]);
                    if max(p.x, q.x) < limit { continue; }
                    let steps = clamp((distance(p, q) / 0.007).ceil() as i32, 1, 32);
                    for j in 0..=steps {
                        let s = blend(p, q, j as f32 / steps as f32);
                        if s.x >= limit { visit(s); }
                    }
                }
            }
        };
        let mut pristine = Extents::default();
        for (i, (chip, m)) in chips.iter().zip(&mounts).enumerate() {
            skin(m, chip.original(), rim(&original), &mut |p| pristine.add(p));
            skin(m, &chip.shape, rim(&head), &mut |p| {
                if self.samples.iter().all(|&q| distance_squared(p, q) >= sq(0.004)) {
                    self.samples.push(p);
                    self.flakes.push(i as i32);
                }
            });
        }
        if self.samples.is_empty() { return; }
        // Anchor the grip to the ORIGINAL lashings. A missing tip now
        // shortens the reach. It cannot move the entire axe in the hand.
        self.center = pristine.mid();
        self.center.x = original.hi.x;
        self.grip = Y * (self.center.y - clamp(0.68 * a.length, 0.11, 1.03));
        let mut actual = Extents::default();
        for &p in &self.samples { actual.add(p); }
        self.width = actual.size().y;
        self.thickness = actual.size().z;
        self.kg = stone + max(0., a.milligrams() as f32 * 1.0e-6 - stone) / 3. + 0.39;
        self.recession = max(0., original.hi.x - head.hi.x);
        // Removed volume along the edge increases bearing width. Blunt
        // contact spends more work compressing fibres and less cutting.
        let mut volume = 0f32;
        for c in &chips {
            if let Some(s) = &c.mineral_state { volume += shaping::volume_estimate(&s.original) as f32 * c.edge_loss() as f32 / s.initial_mg as f32; }
        }
        self.flat = (volume / max(0.012, pristine.size().y)).sqrt() + 0.23 * self.recession;
        self.cutting = 1. / (1. + self.flat * 240.);
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct StrikePose { pub frame: Frame, pub hand: V3, pub edge: V3 }
pub fn stroke_pose(eye: Eye, blade: &StoneEdge, phase: f32, time: f32, pull: f32) -> StrikePose {
    let (f, r) = (eye.forward(), eye.right());
    let u = cross(r, f);
    if blade.mode != Motion::Standard && blade.mode != Motion::Swing {
        let reach = smooth(0.24, 0.55, phase) * (1. - smooth(0.55, 1., phase));
        let thrust = blade.mode == Motion::Thrust;
        let axis = if thrust { f } else if blade.mode == Motion::Scrape { unit(f + u * (0.26 - 0.55 * reach)) } else {
            let (sin, cos) = (blend(-0.91, 0.15, reach) + 1.28f32).sin_cos();
            unit(u * cos + f * sin)
        };
        let mut pose = shaping::along_ref(V3::ZERO, axis, if thrust { r } else { unit(f - r * 0.15) });
        let mut hand = eye.p + f * (0.32 + reach * if thrust { 0.47 } else { 0.32 }) + r * (0.24 - 0.22 * reach) - u * (0.19 - 0.16 * reach);
        if !thrust { hand += r * (0.28 * (1. - reach)); }
        blade.orient(&mut pose);
        pose.origin = hand - pose.direction(blade.grip);
        return StrikePose { frame: pose, hand, edge: pose.point(blade.center) };
    }
    let handle = blade.center.y - blade.grip.y;
    let idle_hand = eye.p + f * 0.445 + r * 0.303 - u * (0.269 - 0.007 * (time * 2.1).sin());
    let idle_y = unit(u * 0.86 + f * 0.48 - r * 0.147);
    let idle_x = shaping::along_ref(V3::ZERO, idle_y, f * 0.66 - r * 0.98).x;
    let idle_edge = idle_hand + idle_y * handle + idle_x * blade.center.x + cross(idle_x, idle_y) * blade.center.z;
    // The handle swings across the chest. During the cutting arc the
    // knuckles lead, then the edge takes over and follows through.
    let ready = smooth(0., 0.28, phase) * (1. - smooth(0.67, 1., phase));
    let travel = smooth(0.31, 0.545, phase);
    let (sin, cos) = blend(-0.53f32, 0.42, travel).sin_cos();
    let length = if blade.mode == Motion::Swing {
        // Let a crouching player work a low outcrop with a hand stone.
        // Match reach to the working face after a quarter turn.
        0.62 + min(0.47, max(0., handle) * 0.81) + clamp(dot(blade.center - blade.grip, quarter_axis(blade.quarter)), 0., 0.14)
            + 0.24 * (1. - smooth(0.04, 0.35, handle)) * smooth(0.56, 0.93, -f.y)
    } else { 0.62 + min(0.47, handle * 0.81) + min(0.14, blade.center.x) };
    let across = f * sin - r * cos + u * 0.124;
    let strike_x = unit(f * cos + r * sin - u * 0.214);
    let strike_y = unit(across - strike_x * dot(strike_x, across));
    // The final part of the arc goes through the line of sight. Moving
    // closer or changing the angle changes where the real edge meets wood.
    let reach = length + 0.20 * (handle - 0.4) + 0.36 * smooth(0.66, 0.985, -f.y);
    let arc = 1. - smooth(0.03, 0.44, travel);
    let cleave = unit(blend(cross(Y, r), f, smooth(0.42, 0.93, eye.pitch.abs())));
    let path = eye.p + f * 0.753 + cleave * (reach * (0.235 + 0.765 * travel) - 0.753)
        + r * (0.48 * arc + 0.019 - 0.026 * travel) + u * (0.44 * arc + 0.016 - 0.035 * travel);
    let edge = blend(blend(idle_edge, eye.p, pull), path, ready);
    let mut pose = shaping::along_ref(V3::ZERO, unit(blend(idle_y, strike_y, ready)), unit(blend(idle_x, strike_x, ready)));
    blade.orient(&mut pose);
    pose.origin = edge - pose.direction(blade.center);
    StrikePose { frame: pose, hand: pose.point(blade.grip), edge }
}

#[derive(Clone, Debug)]
pub struct WoodImpact {
    pub patient:u64,
    pub point: V3, pub motion: V3, pub edge: V3, pub blade: V3,
    pub span: f32, pub thickness: f32, pub energy: f32, pub momentum: f32,
    pub tree: i32, pub body: i32, pub face: i32,
    pub fraction: f32,
    pub stone: bool,
    pub surface: Impact,
    pub source: i32, pub flake: i32,
    pub material: u32,
    pub tool_point: V3,
    pub tool_pose: Frame,
    pub normal: V3,
    /// Each point is on an actual stone face at the time of contact.
    pub contacts: Vec<V3>,
}
impl Default for WoodImpact {
    fn default() -> Self {
        WoodImpact { patient:0,point: V3::ZERO, motion: V3::ZERO, edge: V3::ZERO, blade: V3::ZERO, span: 0., thickness: 0., energy: 0., momentum: 0.,
            tree: -1, body: -1, face: -1, fraction: 1., stone: false, surface: Impact::Tree, source: -1, flake: -1, material: TIMBER,
            tool_point: V3::ZERO, tool_pose: Frame::default(), normal: V3::ZERO, contacts: Vec::new() }
    }
}
impl WoodImpact {
    pub fn valid(&self) -> bool { (self.tree >= 0 || self.body >= 0 || self.surface != Impact::Tree) && self.face >= 0 && self.energy > 0. }
    pub fn local(&self, frame: &Frame) -> WoodImpact {
        let turn = Frame { origin: V3::ZERO, ..*frame };
        let (at, inverse) = (|p| shaping::inverse_point(frame, p), |p| shaping::inverse_point(&turn, p));
        WoodImpact { patient:0,point: at(self.point), motion: inverse(self.motion), edge: inverse(self.edge), blade: inverse(self.blade),
            normal: inverse(self.normal), contacts: self.contacts.iter().map(|&p| at(p)).collect(), ..*self }
    }
}

/// One solid face which competes for first contact.
#[derive(Clone, Copy, Debug)]
pub struct StrikeCandidate { pub triangle: ContactTriangle, pub surface: Impact, pub source: i32, pub material: u32 }
/// Conservatively bin once per stroke substep. All actual visible solids
/// compete for first contact. The tool type never filters the target.
#[derive(Clone, Debug, Default)]
pub struct StrikeZone { pub near: Vec<StrikeCandidate>, pub lo: V3, pub hi: V3, boxes: Vec<Extents> }
impl StrikeZone {
    const RUN: usize = 12;
    pub fn new(lo: V3, hi: V3) -> StrikeZone { StrikeZone { lo, hi, ..Default::default() } }
    /// Candidates from an indexed mesh.
    pub fn add(&mut self, (m, index): (&Mesh, &ContactIndex), surface: Impact) {
        let near = &mut self.near;
        index.sweep(m, self.lo, self.hi, |t| near.push(StrikeCandidate { triangle: t, surface, source: -1, material: m.v[t.face as usize].attrs & 255 }));
    }
    /// Candidates from a range of vertices.
    pub fn add_range(&mut self, m: &Mesh, begin: i32, end: i32, surface: Impact, source: i32) {
        for (i, t) in m.v[begin as usize..end as usize].chunks_exact(3).enumerate() {
            let (a, b, c) = (t[0].pos(), t[1].pos(), t[2].pos());
            if vmin(a, vmin(b, c)).gt(self.hi).any() || vmax(a, vmax(b, c)).lt(self.lo).any() { continue; }
            self.near.push(StrikeCandidate { triangle: ContactTriangle::new(a, b, c, begin + i as i32 * 3), surface, source, material: t[0].attrs & 255 });
        }
    }
    /// Many thousands of neighbouring triangles can belong to a single deep
    /// notch. Bound runs of them once all candidates are known.
    pub fn finish(&mut self) {
        self.boxes = self.near.chunks(Self::RUN).map(|run| {
            let mut cuboid = Extents::default();
            for c in run {
                let t = &c.triangle;
                for p in [t.p, t.p + t.v, t.p + t.w] { cuboid.add(p); }
            }
            cuboid
        }).collect();
    }
    /// The nearest face on the ray within `limit`, which shrinks to the hit.
    pub fn trace(&self, start: V3, ray: V3, limit: &mut f32) -> Option<&StrikeCandidate> {
        let end = start + ray * *limit;
        let (lo, hi) = (vmin(start, end) - 0.0005, vmax(start, end) + 0.0005);
        let mut touched = None;
        for (cuboid, run) in self.boxes.iter().zip(self.near.chunks(Self::RUN)) {
            if cuboid.lo.gt(hi).any() || cuboid.hi.lt(lo).any() { continue; }
            for c in run { if c.triangle.trace(start, ray, limit) { touched = Some(c); } }
        }
        touched
    }
}

/// What a swept edge needs beyond the shared solids.
pub trait StrokeWorld: ContactWorld {
    /// `add(mesh, first, end, surface, id)` for the parts of buildings
    /// (`House`, -1), resources (`Source`) and baskets (`Basket`) near the box.
    fn strike_faces(&self, _lo: V3, _hi: V3, _add: &mut dyn FnMut(&Mesh, i32, i32, Impact, i32)) {}
    /// First vertex, tree and body of the span of standing timber with `face`.
    fn tree_span(&self, _face: i32) -> Option<(i32, i32, i32)> { None }
    /// The soil column under a point. None in scenes without a bed.
    fn soil_cell(&self, _p: V2) -> Option<i32> { None }
}
/// `driven` is a stroke by hand, otherwise the object is in free flight.
pub fn sweep_edge<W: StrokeWorld + ?Sized>(w: &W, blade: &StoneEdge, prev: &StrikePose, next: &StrikePose, dt: f32, driven: bool) -> WoodImpact {
    let mut strike = WoodImpact::default();
    if blade.samples.is_empty() || dt <= 0. { return strike; }
    let mut bounds = Extents::default();
    for &p in &blade.samples {
        bounds.add(prev.frame.point(p));
        bounds.add(next.frame.point(p));
    }
    let mut zone = StrikeZone::new(bounds.lo - 0.00001, bounds.hi + 0.00001);
    zone.add(w.trees(), Impact::Tree);
    zone.add(w.rocks(), Impact::Rock);
    w.strike_faces(zone.lo, zone.hi, &mut |m, first, end, kind, id| zone.add_range(m, first, end, kind, id));
    zone.finish();
    let mid = bounds.mid();
    let soil = w.soil_cell(mid.xz()).is_some() && zone.lo.y < w.height_at(mid.x, mid.z) + 0.34 + length((zone.hi - zone.lo).xz());
    if zone.near.is_empty() && !soil { return strike; }
    let mut at = 1.00001f32;
    let mut touched = None;
    for (&p, &flake) in blade.samples.iter().zip(&blade.flakes) {
        let a = prev.frame.point(p);
        let ray = next.frame.point(p) - a;
        if driven && blade.mode == Motion::Standard && dot(ray, prev.frame.x) <= 0. { continue; }
        let mut limit = at;
        let mut hit = zone.trace(a, ray, &mut limit);
        let mut earth = false;
        if soil {
            let under = |t: f32| { let q = a + ray * t; q.y <= w.height_at(q.x, q.z) };
            let steps = max(1, (length(ray.xz()) * 48.).ceil() as i32);
            let mut begin = 0f32;
            for j in 1..=steps {
                let mut end = min(limit, j as f32 / steps as f32);
                if under(end) {
                    if !under(begin) {
                        for _ in 0..11 {
                            let t = (begin + end) * 0.5;
                            if under(t) { end = t; } else { begin = t; }
                        }
                        limit = end;
                        earth = true;
                    }
                    break;
                }
                if end >= limit { break; }
                begin = end;
            }
        }
        if earth { hit = None; }
        if (!earth && hit.is_none()) || limit > 1. || limit >= at { continue; }
        at = limit;
        touched = hit;
        strike.point = a + ray * at;
        strike.motion = ray / dt;
        strike.tool_point = p;
        strike.flake = flake;
        strike.face = 0;
    }
    if strike.face < 0 { return strike; }
    if let Some(c) = touched {
        strike.surface = c.surface;
        strike.material = c.material;
        strike.face = c.triangle.face;
        strike.source = c.source;
        strike.normal = unit(c.triangle.normal);
    } else {
        let (q, h) = (strike.point, 0.01);
        strike.surface = Impact::Soil;
        strike.face = w.soil_cell(q.xz()).unwrap_or(-1);
        strike.material = EARTH;
        strike.normal = unit(v3(w.height_at(q.x - h, q.z) - w.height_at(q.x + h, q.z), 2. * h, w.height_at(q.x, q.z - h) - w.height_at(q.x, q.z + h)));
    }
    let blocked = || {
        let (end, mut block) = (strike.point + unit(prev.hand - strike.point) * 0.003, V3::ZERO);
        let (rocks, index) = w.rocks();
        (strike.surface != Impact::House && w.trace_housing(prev.hand, end, &mut block))
            || (strike.surface != Impact::Rock && index.trace(rocks, prev.hand, end, &mut block))
            || (strike.surface != Impact::Fragment && w.trace_fragments(prev.hand, end, &mut block))
            || (strike.surface != Impact::Basket && w.trace_storage(prev.hand, end, &mut block))
            || (strike.surface != Impact::Machine && w.trace_machines(prev.hand, end, &mut block))
    };
    let speed = min(length(strike.motion), if driven { 14. } else { 150. });
    if strike.face < 0 || (driven && blocked()) || speed < if driven { 0.21 } else { 0.0001 } { return WoodImpact::default(); }
    if strike.surface == Impact::Tree {
        if let Some((first, tree, body)) = w.tree_span(strike.face) {
            strike.tree = tree;
            strike.body = body;
            strike.face -= first;
        }
    }
    if dot(strike.normal, strike.motion) > 0. { strike.normal = -strike.normal; }
    strike.fraction = at;
    strike.blade = unit(blend(prev.frame.x, next.frame.x, at));
    strike.edge = unit(blend(prev.frame.y, next.frame.y, at));
    strike.tool_pose = shaping::along_ref(V3::ZERO, strike.edge, strike.blade);
    strike.tool_pose.origin = strike.point - strike.tool_pose.direction(strike.tool_point);
    strike.span = blade.width;
    strike.thickness = blade.thickness;
    let direction = unit(strike.motion);
    strike.motion = direction * speed;
    let alignment = if driven && blade.mode == Motion::Standard { saturate(dot(strike.blade, direction)) } else { 1. };
    strike.momentum = blade.kg * speed;
    strike.energy = 0.5 * blade.kg * sq(speed) * alignment;
    strike.contacts = if driven { blade.samples.iter().map(|&p| blend(prev.frame.point(p), next.frame.point(p), at)).collect() } else { vec![strike.point] };
    strike
}
