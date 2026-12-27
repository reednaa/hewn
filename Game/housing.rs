pub use crate::connections::*;
pub use crate::housing_art::*;
pub use crate::housing_contact::*;
pub use crate::housing_failure::*;
pub use crate::housing_stock::*;
use crate::error::FastMap;
use crate::housing_stock::with_bag;
use crate::world::{shaping::{self, Frame}, treeparts, work, workshop, Basket, Downwood, Home, Impact, Mix, Resource, WoodImpact, World, WorldSpec};
use std::sync::Arc;

#[derive(Clone, Copy, Debug)]
struct Target { house: i32, part: HousePart, side: i32 }
impl Default for Target { fn default() -> Self { Target { house: -1, part: HousePart::Empty, side: 0 } } }
#[derive(Clone, Copy, Debug, Default)]
struct Nearby { requested: bool, locked: bool, blocked: bool, missed: bool, aim: V2, eye: V2, site: V2, angle: f32 }

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Fit { #[default] Rest, Embed, Join }

/// A foundation owns a local coordinate system. Subsequent parts snap to it,
/// so repeated building and refitting never accumulate placement error.
///
/// Operations which edit the world take the world itself. The housing is
/// lent out of it for the duration, so nothing they call may read
/// `w.housing`. They act on the player's own pack, and variants ending in
/// `_with` on any other inventory.
pub struct Housing {
    /// Articles knocked out of the frame, reached by `Deref` as well.
    pub release: HouseRelease,
    contact: HouseContact,
    door_mesh: Mesh,
    choice: Target,
    draft: HousePlan,
    trade: HouseTrade,
    turns: i32,
    weaving: bool, repairing: bool,
    weave_slot: i32,
    manual: HousePart,
    nearby: Nearby,

    pub expanded: bool,
    pub field_build: bool,
    pub structure: work::Structure,
    pub free_build: bool, pub hinged: bool, pub survey: bool,
    pub fit: Fit,
    pub assist: bool,
    pub choice_index: i32,
    pub selected_member: u64,
    pub tilt: V3,
    pub reach: f32,
    pub candidate: work::Joint,
    pub solids: Mesh, pub preview: Mesh,
    pub members: Vec<house_art::Member>,
    pub houses: Vec<House>,
    pub revision: i32, pub footprint_revision: i32,
    /// Where the last rebuilds changed something, with their revision.
    changed: Vec<(i32, V3, V3)>,
    pub active: bool, pub valid: bool,
    pub preview_color: C,
    pub title: String, pub cost: String, pub hint: String, pub feedback: String,
}
impl std::ops::Deref for Housing { type Target = HouseRelease; fn deref(&self) -> &HouseRelease { &self.release } }
impl std::ops::DerefMut for Housing { fn deref_mut(&mut self) -> &mut HouseRelease { &mut self.release } }
impl Default for Housing {
    fn default() -> Housing {
        Housing { release: Default::default(), contact: Default::default(), door_mesh: Default::default(), choice: Default::default(),
            draft: Default::default(), trade: Default::default(), turns: 0, weaving: false, repairing: false, weave_slot: 0,
            manual: HousePart::Empty, nearby: Default::default(), expanded: false, field_build: false, structure: Default::default(), free_build: false,
            hinged: false, survey: false, fit: Fit::Rest, assist: true, choice_index: 0, selected_member: 0, tilt: V3::ZERO, reach: 1.8,
            candidate: Default::default(), solids: Default::default(), preview: Default::default(), members: Vec::new(), houses: Vec::new(),
            revision: 0, footprint_revision: 0, changed: Vec::new(), active: false, valid: false, preview_color: READY,
            title: String::new(), cost: String::new(), hint: String::new(), feedback: String::new() }
    }
}

const R: f32 = HousePlan::RADIUS;
const BODY: f32 = HousePlan::BODY_RADIUS;
const TURN: f32 = PI / 12.;
const READY: C = 0x84ffd3;
const REFUSED: C = 0xff997a;

fn describe(list: &[Stack], weave: bool) -> String {
    let names: Vec<String> = list.iter().map(|s| match s.item {
        Item::Stick if weave => format!("{} leafy bough{}", s.count, if s.count == 1 { "" } else { "s" }),
        _ => format!("{} {}", s.count, item_label(s.item, s.count)),
    }).collect();
    names.join("  ")
}
fn access(p: &HousePlan, side: i32) -> HouseRect {
    HouseRect::new(p.world(0., R - 0.08, side), p.right(side), p.front(side), HousePlan::DOOR_HALF + 0.048, 0.573)
}
/// The first loose item accepted by `find`. Its own pickup point must stay
/// reachable once the posts are driven in.
fn loose(w: &World, find: impl Fn(&Resource, V2) -> bool) -> Option<Item> {
    w.survival.nodes.iter().find(|n| n.count() != 0 && !n.flush() && !valid_item(n.tool) && find(n, n.p.xz())).map(|n| n.item())
}
/// Loose material under the open floor remains accessible.
fn loose_at_wall(w: &World, p: &HousePlan, side: i32) -> Option<Item> {
    let wall = HouseRect::new(p.world(0., R, side), p.right(side), p.front(side), R + 0.112, 0.124);
    loose(w, |n, q| wall.touches(q, 0.037) && (p.contains(q, 0.) || n.p.y + n.aim_height() > p.level - 0.08))
}
fn loose_at_post(w: &World, p: &HousePlan) -> Option<Item> {
    loose(w, |_, q| !p.footprint(0.).touches(q, 0.) && (0..4).any(|i| distance_squared(p.post(i), q) < sq(0.373)))
}
fn lock(w: &mut World, plan: &HousePlan) -> House {
    let mut h = House { plan: plan.clone(), footing: Vec::new() };
    for i in 0..4 {
        let q = plan.post(i);
        w.bed.nearby(q, 0.235, |id, cell| if !cell.fixed && distance_squared(cell.site, q) < sq(0.235) { h.footing.push(id); });
        for &id in &h.footing { w.bed.cells[id as usize].fixed = true; }
    }
    h
}
fn unlock(w: &mut World, h: &House) { for &id in &h.footing { w.bed.cells[id as usize].fixed = false; } }
fn first_door(p: &HousePlan) -> i32 { p.panels.iter().position(|&p| p == HousePart::Door).unwrap_or(0) as i32 }
fn blocks_player(mesh: &Mesh, part: HousePart, at: V2, altitude: f32) -> bool {
    let mut candidate = HouseContact::default();
    candidate.add(mesh, 0, 0, part);
    candidate.blocked(mesh, 0, at, altitude, BODY)
}
/// Rock or a standing trunk between two points.
fn scenery(w: &World, a: V3, b: V3) -> bool {
    let mut hit = V3::ZERO;
    w.rock_index.trace(&w.props, a, b, &mut hit) || w.forest.index.trace(&w.forest.standing, a, b, &mut hit)
}
/// Driving a post presses the soil under it into the ring around it.
fn displace(w: &mut World, j: &work::Joint, member: &Artifact) {
    let radius = clamp(member.diameter * 0.5, 0.004, 0.24);
    let bed = &mut w.bed;
    let site = j.pin.xz();
    let foot = bed.at(site);
    let (mut ring, mut core) = (Vec::new(), Vec::new());
    bed.nearby(site, radius + 0.13, |id, c| {
        let d = distance(site, c.site);
        if d > radius + 0.045 && !c.fixed { ring.push(id); }
        if d <= radius || id == foot { core.push(id); }
    });
    if ring.is_empty() { return; }
    let mut soil = Mix::default();
    for id in core {
        let c = &mut bed.cells[id as usize];
        let fraction = min(1., PI * sq(radius) / c.area);
        let units = c.units(max(0., c.elevation() - j.pin.y) * fraction);
        soil += c.extract(units);
        bed.touch(id);
    }
    for (k, &id) in ring.iter().enumerate() {
        let share = soil.take(soil.volume() / (ring.len() - k) as i64);
        bed.deposit(id, &share);
    }
}

impl Housing {
    fn lend<T>(w: &mut World, run: impl FnOnce(&mut Housing, &mut World) -> T) -> T {
        let mut h = std::mem::take(&mut w.housing);
        let result = run(&mut h, w);
        w.housing = h;
        result
    }
    fn reset_selection(&mut self) {
        self.manual = HousePart::Empty;
        self.turns = 0;
        self.weave_slot = 0;
        self.weaving = false;
        self.nearby = Nearby::default();
    }
    fn clear_draft(&mut self) {
        self.reset_selection();
        self.draft = HousePlan::default();
        self.trade = HouseTrade::default();
        self.choice = Target::default();
        self.valid = false;
        self.preview.v.clear();
    }
    fn clear_text(&mut self) { for s in [&mut self.title, &mut self.cost, &mut self.hint, &mut self.feedback] { s.clear(); } }
    fn fail(&mut self, why: impl Into<String>) -> bool { self.feedback = why.into(); false }
    fn plan(&self, id: i32) -> &HousePlan { &self.houses[id as usize].plan }
    /// Every house with its index.
    fn each(&self) -> impl Iterator<Item = (i32, &HousePlan)> { (0..).zip(self.houses.iter().map(|h| &h.plan)) }

    fn in_bounds(&self, p: V2) -> bool {
        if self.expanded { return WorldSpec::inside(p, 0.24); }
        p.x.abs() <= 17.75 && p.y >= -1.45 && p.y <= 21.75
    }
    fn wet(&self, w: &World, q: V2, height: f32) -> bool { if self.expanded { w.water_depth(q) > 0.025 } else { height < 0.08 } }
    fn obstacle(&self, w: &World, area: &HouseRect, own: i32) -> Option<&'static str> {
        if w.trunks.iter().any(|t| area.touches(t.p, t.radius)) { return Some("Tree or rock in the way"); }
        if w.forest.intersects(|q, r| area.touches(q, r)) { return Some("Move the fallen tree first"); }
        for n in &w.survival.nodes {
            if n.count() == 0 || !n.solid() || !area.touches(n.p.xz(), n.radius()) { continue; }
            if n.item() == Item::Log && length_squared(n.axis) > 0.01 {
                let (axis, pole) = (normalize(n.axis), &n.objects[0]);
                let bounds = HouseRect::new(n.p.xz(), axis, v2(-axis.y, axis.x), pole.length * 0.5, 0.5 * pole.diameter + 0.21);
                if !area.overlaps(&bounds) { continue; }
            }
            return Some(if n.tool == Item::Pick { "Mine the outcrop first" } else { "Move the fallen pole first" });
        }
        if w.storage.baskets.iter().any(|b| area.touches(b.p.xz(), Basket::RADIUS)) { return Some("Move the basket first"); }
        if self.each().any(|(i, p)| i != own && area.overlaps(&p.footprint(HousePlan::OVERHANG))) { return Some("Leave space between roofs"); }
        None
    }

    /// Measure the ground under a plan. Returns the side of its first door.
    fn grade(&self, w: &World, e: &Eye, plan: &mut HousePlan) -> Result<i32, String> {
        let (mut lo, mut hi, mut dry) = (f32::INFINITY, f32::NEG_INFINITY, true);
        let mut sample = |q: V2| {
            let h = w.ground(q.x, q.y);
            lo = min(lo, h);
            hi = max(hi, h);
            dry &= !self.wet(w, q, h);
            (h, dry && hi - lo <= 1.7)
        };
        let (mut inside, mut good) = (true, true);
        for i in 0..4 {
            plan.ground[i as usize] = sample(plan.post(i)).0;
            let corner = plan.world(R, R, i);
            good = sample(corner).1;
            inside &= self.in_bounds(corner);
        }
        // The perimeter dismisses most water and cliff sites. Only the
        // survivors need an interior grid for bumps between the supports.
        if inside && good {
            for j in -6..=6i32 {
                for i in -6..=6i32 {
                    if i.abs() + j.abs() != 12 { sample(plan.world(R * i as f32 / 6., R * j as f32 / 6., 0)); }
                }
            }
        }
        plan.level = sample(plan.center).0;
        let fail = |text: &str| Err(text.to_string());
        if !inside { return fail("Choose a site inside the valley"); }
        if !dry { return fail("Choose dry ground"); }
        if hi - lo > 1.7 || (0..4).any(|i| (plan.ground[i] - plan.ground[(i + 1) & 3]).abs() > 1.15) { return fail("Find a gentler slope"); }
        if plan.contains(e.p.xz(), BODY) { return fail("Step clear of the footings"); }
        if let Some(reason) = self.obstacle(w, &plan.footprint(HousePlan::OVERHANG), -1) { return fail(reason); }
        if let Some(item) = loose_at_post(w, plan) { return Err(format!("Gather {} by the post", item_name(item))); }
        let Some(door) = self.entrance(w, plan, -1, e.p.xz(), true) else { return fail("Allow room for a gate") };
        if self.survey {
            if (0..4).any(|k| loose_at_wall(w, plan, k).is_some()) { return fail("Gather loose materials along the walls"); }
            let issue = w.home.check_site(w, *e, plan, door);
            if !issue.is_empty() { return Err(issue); }
        }
        Ok(door)
    }

    /// Search only on an explicit Q press. Keep candidates in view and
    /// within editing reach, and reject blocked sites before sampling soil.
    fn seek(&mut self, w: &World, e: &Eye, aim: V2, angle: f32) -> bool {
        const STRIDE: f32 = 0.25;
        let (forward, right) = (v2(e.yaw.sin(), -e.yaw.cos()), e.right().xz());
        let offsets: &[i32] = if self.turns != 0 { &[0] } else { &[0, 1, -1, 2, -2] };
        let mut best = f32::INFINITY;
        for ring in 0..=9i32 {
            if sq(ring as f32 * STRIDE) >= best { break; }
            for (j, i) in (-ring..=ring).flat_map(|j| (-ring..=ring).map(move |i| (j, i))).filter(|(j, i)| i.abs().max(j.abs()) == ring) {
                let shift = v2(i as f32, j as f32) * STRIDE;
                let at = aim + shift;
                let (depth, side) = (dot(at - e.p.xz(), forward), dot(at - e.p.xz(), right));
                if !self.in_bounds(at) || !(2.46..=5.14).contains(&depth) || side.abs() > 1.85 { continue; }
                for &offset in offsets {
                    let mut score = length_squared(shift) + sq(offset as f32 * 0.373);
                    if score >= best { continue; }
                    let mut trial = HousePlan { center: at, angle: angle + offset as f32 * TURN, ..Default::default() };
                    if self.obstacle(w, &trial.footprint(HousePlan::OVERHANG), -1).is_some() { continue; }
                    let Ok(door) = self.grade(w, e, &mut trial) else { continue };
                    if (0..4).any(|side| loose_at_wall(w, &trial, side).is_some()) { score += 1.; }
                    if score >= best { continue; }
                    self.draft = trial;
                    self.choice.side = door;
                    best = score;
                }
            }
        }
        if !best.is_finite() { return false; }
        self.nearby = Nearby { locked: true, aim, eye: e.p.xz(), site: self.draft.center, angle: self.draft.angle, ..Default::default() };
        true
    }

    fn foundation(&mut self, w: &World, e: &Eye) -> String {
        self.choice = Target { house: -1, part: HousePart::Deck, side: 0 };
        let aim = e.p.xz() + v2(e.yaw.sin(), -e.yaw.cos()) * clamp(3.5 + (e.pitch + 0.36) * 2.5, 2.53, 4.5);
        // Fine adjustments follow the view smoothly. Moving the reticle
        // deliberately releases a site that was found with Q.
        if distance_squared(aim, self.nearby.aim) > sq(0.368) || distance_squared(e.p.xz(), self.nearby.eye) > sq(0.27) {
            self.nearby.locked = false;
            self.nearby.missed = false;
        }
        let angle = e.yaw + ((self.turns + 3) % 6 - 3) as f32 * TURN;
        let n = self.nearby;
        let mut draft = HousePlan { center: if n.locked { n.site } else { aim }, angle: if n.locked { n.angle } else { angle }, ..Default::default() };
        let graded = self.grade(w, e, &mut draft);
        self.draft = draft;
        let mut reason = match graded { Ok(door) => { self.choice.side = door; String::new() } Err(reason) => reason };
        if n.requested && !reason.is_empty() {
            if self.seek(w, e, aim, angle) { reason.clear(); }
            else {
                self.nearby.aim = aim;
                self.nearby.eye = e.p.xz();
                self.nearby.missed = true;
            }
        }
        self.nearby.requested = false;
        self.nearby.blocked = !reason.is_empty();
        if self.nearby.missed && self.nearby.blocked { reason = "Move closer to open ground".into(); }
        reason
    }

    fn landing(&self, w: &World, p: &HousePlan, house: i32, side: i32) -> Option<&'static str> {
        for x in [-0.315, 0., 0.315] {
            let mut previous = None;
            for i in -2..=3 {
                let q = p.world(x, R + 0.225 * i as f32, side);
                let h = w.ground(q.x, q.y);
                if !self.in_bounds(q) || self.wet(w, q, h) || previous.is_some_and(|p: f32| (p - h).abs() > 0.35) { return Some("Gate too steep. R picks another side"); }
                previous = Some(h);
            }
        }
        self.obstacle(w, &access(p, side), house)
    }
    /// The side facing the player if a gate fits there, or else the nearest.
    fn entrance(&self, w: &World, p: &HousePlan, house: i32, eye: V2, avoid_player: bool) -> Option<i32> {
        let first = p.nearest_side(eye);
        let fits = |side: i32| p.panels[side as usize] == HousePart::Empty && self.landing(w, p, house, side).is_none()
            && !(avoid_player && access(p, side).touches(eye, BODY));
        if fits(first) { return Some(first); }
        let far = |side: &i32| distance_squared(p.world(0., R, *side), eye);
        (1..4).map(|k| (first + k) & 3).filter(|&side| fits(side)).min_by(|a, b| far(a).total_cmp(&far(b)))
    }

    fn focus(&self, e: &Eye) -> i32 {
        if let Some((k, _)) = self.each().find(|(_, p)| p.contains(e.p.xz(), 0.)) { return k; }
        let (n, right) = (v2(e.yaw.sin(), -e.yaw.cos()), e.right().xz());
        let (mut best, mut id) = (f32::INFINITY, -1);
        for (k, p) in self.each() {
            let d = p.center - e.p.xz();
            let (depth, side) = (dot(n, d), dot(d, right).abs());
            let score = depth + side * 1.4;
            if (0. ..=5.37).contains(&depth) && side <= R + 0.435 && score < best { best = score; id = k; }
        }
        id
    }
    /// Aim at a panel as a whole, even through an open doorway or window.
    /// Arrow collision below instead uses the exact triangles around each gap.
    fn aim(&self, e: &Eye, id: i32) -> Target {
        let p = self.plan(id);
        let v = e.forward();
        let (mut best, mut found) = (7.65f32, (HousePart::Empty, p.nearest_side(e.p.xz())));
        for i in 0..4 {
            let kind = p.panels[i as usize];
            let speed = dot(v.xz(), p.front(i));
            if kind == HousePart::Empty || speed.abs() < 0.0001 { continue; }
            let time = (R - p.local(e.p.xz(), i).y) / speed;
            if time < 0. || time >= best { continue; }
            let hit = e.p + v * time;
            let rise = hit.y - p.grade(hit.xz());
            if p.local(hit.xz(), i).x.abs() > R + 0.114 || !(0. ..=HousePlan::EAVE).contains(&rise) { continue; }
            best = time;
            found = (kind, i);
        }
        if v.y < -0.0001 {
            let time = (p.level - e.p.y) / v.y;
            if time >= 0. && time < best && p.contains((e.p + v * time).xz(), 0.045) { best = time; found = (HousePart::Deck, 0); }
        }
        if p.roof {
            let local = p.local(e.p.xz(), p.gable);
            let speed = dot(v.xz(), p.right(p.gable));
            let ridge = if house_art::pitched(p, house_art::roof_side(p)) { house_art::RIDGE } else { 2.41 };
            let slope = (house_art::SKIRT - ridge) / house_art::REACH;
            for s in [-1f32, 1.] {
                let dy = v.y - slope * speed * s;
                if dy.abs() < 0.0001 { continue; }
                let time = (p.level + ridge + 0.047 + local.x * s * slope - e.p.y) / dy;
                if time <= 0. || time >= best { continue; }
                let q = p.local((e.p + v * time).xz(), p.gable);
                if q.y.abs() > house_art::REACH + 0.11 || !(0. ..=house_art::REACH + 0.115).contains(&(q.x * s)) { continue; }
                best = time;
                found = (HousePart::Roof, p.gable);
            }
            if found.0 == HousePart::Empty && v.y > 0.12 { found = (HousePart::Roof, p.gable); }
        }
        Target { house: id, part: found.0, side: found.1 }
    }

    /// Repair a damaged frame first, or else weave another pair of boughs.
    fn lace(&mut self, id: i32) -> String {
        let p = self.plan(id);
        let slot = HousePlan::index(self.choice.part, self.choice.side);
        if p.lost[slot as usize] != 0 { self.repairing = true; }
        else if p.courses(slot) >= house_limit(self.choice.part) { return "Full   X unlace   Q change part".into(); }
        else { self.weaving = true; }
        String::new()
    }
    fn choose(&mut self, w: &World, e: &Eye, id: i32) -> String {
        self.weaving = false;
        self.repairing = false;
        if id < 0 || self.manual == HousePart::Deck { return self.foundation(w, e); }
        self.nearby = Nearby::default();
        let p = &self.houses[id as usize].plan;
        self.draft = p.clone();
        let turns = self.turns;
        let at = |part, side| Target { house: id, part, side };
        if p.lost[0] != 0 {
            self.choice = at(HousePart::Deck, 0);
            self.repairing = true;
            return if self.weave_slot != 0 { "Repair the footings first".into() } else { String::new() };
        }
        if self.weave_slot != 0 {
            self.choice = at(p.part_at(self.weave_slot), if self.weave_slot == 5 { p.gable } else { self.weave_slot - 1 });
            return self.lace(id);
        }
        let target = self.aim(e, id);
        if self.manual == HousePart::Empty && turns == 0 && p.lost[HousePlan::index(target.part, target.side) as usize] != 0 {
            self.choice = target;
            self.repairing = true;
            return String::new();
        }
        let mut side = p.nearest_side(e.p.xz());
        let full = p.panel_count() == 4;
        if !full {
            if !p.has_door() { side = self.entrance(w, p, id, e.p.xz(), true).unwrap_or(side); }
            while p.panels[side as usize] != HousePart::Empty { side = (side + 1) & 3; }
        } else if !matches!(target.part, HousePart::Empty | HousePart::Deck | HousePart::Roof) { side = target.side; }
        side = (side + turns) & 3;
        let part = if self.manual != HousePart::Empty { self.manual }
            else if full { if !p.roof || target.part == HousePart::Roof { HousePart::Roof } else { p.panels[side as usize] } }
            else if !p.has_door() { HousePart::Door }
            else if side == (first_door(p) + 2) & 3 { HousePart::Wall } else { HousePart::Window };
        if part != HousePart::Roof {
            self.choice = at(part, side);
            return if part == p.panels[side as usize] { self.lace(id) } else { self.panel(w, e, id, part, side) };
        }
        self.draft.gable = (if p.roof { p.gable } else { first_door(p) } + turns) & 1;
        self.draft.roof = true;
        self.choice = at(part, self.draft.gable);
        if !p.supports_roof() { return "Fit two opposite walls first".into(); }
        if p.roof && p.lost[5] != 0 { self.draft.gable = p.gable; self.choice.side = p.gable; }
        if p.roof && self.draft.gable == p.gable { self.lace(id) } else { String::new() }
    }
    fn panel(&mut self, w: &World, e: &Eye, id: i32, part: HousePart, side: i32) -> String {
        let (p, s) = (&self.houses[id as usize].plan, side as usize);
        if p.panels[s] == part { return "Already fitted".into(); }
        if p.courses(side + 1) != 0 { return "X unlace the boughs before refitting".into(); }
        self.draft.lost[s + 1] = 0;
        self.draft.panels[s] = part;
        self.draft.open[s] = false;
        let draft = &self.draft;
        if draft.panel_count() == 4 && !draft.has_door() { return "Leave a doorway for access".into(); }
        if !draft.has_door() && self.entrance(w, draft, id, e.p.xz(), false).is_none() { return "Keep this side for the entrance".into(); }
        if part == HousePart::Door { if let Some(reason) = self.landing(w, draft, id, side) { return reason.into(); } }
        loose_at_wall(w, draft, side).map_or(String::new(), |item| format!("Gather nearby {} first", item_name(item)))
    }

    fn find_door(&self, e: &Eye) -> Option<(usize, i32)> {
        let (mut found, mut best) = (None, f32::INFINITY);
        let direction = e.forward().xz();
        for (id, p) in self.each() {
            for i in (0..4).filter(|&i| p.gate(i)) {
                let d = p.world(0., R, i) - e.p.xz();
                let dist = length(d);
                if p.local(e.p.xz(), i).x.abs() > 1.34 || dist > 2.62 || (e.p.y - p.level - 1.1).abs() > 2.14 { continue; }
                // Looking at a basket, a dropped item or a rear window must
                // not operate a door behind the player.
                let forward = dot(d, direction);
                if dist > 0.15 && (forward < dist * 0.5 || dot(d, e.right().xz()).abs() > 0.91) { continue; }
                let score = dist - 0.425 * forward;
                if score < best { found = Some((id as usize, i)); best = score; }
            }
        }
        found
    }

    fn rebuild(&mut self) {
        use house_art::Assembly;
        let Housing { contact, members, solids, houses, structure, .. } = self;
        contact.clear();
        let (was, old) = (std::mem::take(members), std::mem::take(&mut solids.v));
        solids.v.reserve(old.len());
        solids.limbs.clear();
        for (id, h) in (0..).zip(houses.iter()) {
            for slot in 0..6 {
                let part = h.plan.part_at(slot);
                if part == HousePart::Empty { continue; }
                let side = match part { HousePart::Deck => 0, HousePart::Roof => h.plan.gable, _ => slot - 1 };
                let start = solids.v.len();
                house_art::draw(&mut Assembly::listed(solids, members, id, slot), &h.plan, part, side);
                contact.add(solids, start, id, part);
            }
        }
        for (i, j) in (0..).zip(&structure.nodes) {
            let start = solids.v.len();
            Assembly::listed(solids, members, -1, i).put(j.article(), &work::opened(j));
            if let Some(cord) = &j.cord {
                let base = structure.nodes[structure.index(j.parent) as usize].article();
                workshop::binding(solids, cord, &shaping::along(j.pin, Y), work::wrap_radius(base, j.article()), 0.068);
                if let Some(m) = members.last_mut() { m.end = solids.v.len() as i32; }
            }
            contact.add(solids, start, -1, HousePart::Deck);
        }
        self.revision += 1;
        self.compare(&was, &old);
    }
    /// Note where members have appeared, gone or taken another shape.
    fn compare(&mut self, was: &[house_art::Member], old: &[Vertex]) {
        let key = |m: &house_art::Member| (m.house, m.slot, m.id);
        let mut before: FastMap<_, Vec<&[Vertex]>> = FastMap::default();
        for m in was { before.entry(key(m)).or_default().push(&old[m.first as usize..m.end as usize]); }
        let revision = self.revision;
        let mut note = |v: &[Vertex]| if let Some(first) = v.first() {
            let (lo, hi) = v.iter().fold((first.pos(), first.pos()), |(lo, hi), v| (vmin(lo, v.pos()), vmax(hi, v.pos())));
            self.changed.push((revision, lo, hi));
        };
        for m in &self.members {
            let now = &self.solids.v[m.first as usize..m.end as usize];
            let same = before.get_mut(&key(m)).and_then(|v| Some(v.swap_remove(v.iter().position(|v| crate::mesh::vertex_bytes(v) == crate::mesh::vertex_bytes(now))?)));
            if same.is_none() { note(now); }
        }
        for v in before.into_values().flatten() { note(v); }
        self.changed.retain(|c| c.0 > revision - 8);
    }
    /// The places that differ from what `revision` looked like, or None if
    /// that is not known any more.
    pub fn changed_since(&self, revision: i32) -> Option<impl Iterator<Item = (V3, V3)>> {
        (revision > 0 && self.revision - revision < 8).then(|| self.changed.iter().filter(move |c| c.0 > revision).map(|c| (c.1, c.2)))
    }

    pub fn next_fit(&mut self) {
        self.fit = match self.fit { Fit::Rest => Fit::Embed, Fit::Embed => Fit::Join, Fit::Join => Fit::Rest };
        self.hinged = false;
    }

    /// Turn a member loose as standing timber or as an ordinary article.
    fn set_free(&mut self, w: &mut World, member: ArtifactRef, pose: Frame) {
        if member.shape.tree_id != 0 && !member.shape.limbs.is_empty() {
            let mut b = Downwood { id: member.id, shape: member.shape.clone(), record: Some(member), pose, ..Default::default() };
            b.resting = !b.wake();
            w.forest.wood.push(b);
        } else { self.release.toss(member, pose, V3::ZERO, V3::ZERO, Mesh::default()); }
    }
    pub fn settle_frame(w: &mut World) { Self::lend(w, |h, w| h.settle(w)) }
    fn settle(&mut self, w: &mut World) {
        let mut changed = false;
        loop {
            let failed = self.structure.unstable(w);
            if failed.is_empty() { break; }
            changed = true;
            for &i in failed.iter().rev() {
                let j = self.structure.nodes.remove(i);
                self.set_free(w, j.article().clone(), work::opened(&j));
                if let Some(cord) = j.cord { self.release.toss(cord, shaping::along(j.pin, Y), V3::ZERO, V3::ZERO, Mesh::default()); }
            }
        }
        if changed {
            w.forest.rebuild(false);
            self.feedback = "Support lost / members released".into();
        }
        self.restore_frame();
    }
    pub fn restore_frame(&mut self) { self.rebuild(); self.footprint_revision += 1; }

    /// Fit `j` to its support. Returns why it cannot stay there, or nothing.
    pub fn supports_snap(&self) -> bool { self.expanded || self.field_build }
    fn seat_issue(&self, w: &World, e: Eye, j: &mut work::Joint, inv: &Inventory) -> Option<String> {
        let issue = |text: &str| Some(text.to_string());
        let Some(member) = j.member.clone().filter(|_| self.structure.nodes.len() < 4096) else { return issue("Choose an available member") };
        if !w.bed.contains(j.pose.origin.xz()) || distance(e.p, j.pose.origin) > 3.4 { return issue("Move closer to the site"); }
        if member.item == Item::Cord || member.item == Item::Fibre { return issue("Bind or weave loose strands first"); }
        if !j.hinge && member.length < 0.02 { return issue("Choose a larger support"); }
        if self.supports_snap() {
            if member.shape.v.iter().any(|v| !w.bed.contains(j.pose.point(v.pos()).xz())) { return issue("Bring the ends inside the valley"); }
            let mut pin = j.pin;
            let gap = self.structure.clearance(w, j, Some(&mut pin));
            j.pin = pin;
            if self.fit != Fit::Embed && gap < -0.008 { return issue("Lift the member clear of the soil"); }
            if self.fit == Fit::Embed {
                if member.length < 0.17 || j.pose.y.y.abs() < 0.63 { return issue("Stand a longer member upright"); }
                if gap > -0.035 || gap < -0.36 { return issue("Sink one end into the soil"); }
                let k = w.bed.at(j.pin.xz());
                if k < 0 || w.bed.cells[k as usize].fixed { return issue("Choose movable soil"); }
                let c = &w.bed.cells[k as usize];
                if c.metres(c.volume()) < -gap { return issue("Reached the base of the soil"); }
                j.capacity = (1. - 0.54 * c.moisture) * 1.35e6 * sq(member.diameter) * min(1., -gap / 0.19);
                if j.capacity <= 0. { return issue("No bearing surface"); }
            }
        }
        if self.supports_snap() && self.fit == Fit::Rest && member.form == Form::Board && j.pose.y.y.abs() < 0.08 {
            let gap = self.structure.clearance(w, j, None);
            if gap.abs() > 0.03 { return issue("Rest the floor on the ground"); }
            j.pose.origin.y -= gap;
            j.pin.y -= gap;
            j.capacity = 5000.;
        } else if member.form == Form::Bench && self.supports_snap() {
            if self.fit != Fit::Rest || j.pose.y.y < 0.95 { return issue("Stand the bench upright on dry ground"); }
            let gap = self.structure.clearance(w, j, None);
            if gap.abs() > 0.03 || w.water_depth(j.pin.xz()) > 0.03 { return issue("Find dry ground beneath the bench"); }
            j.pose.origin.y -= gap;
            j.pin.y -= gap;
            j.capacity = max(900., 1.4e6 * sq(member.diameter) * treeparts::timber(&member.shape).strength);
        } else if !self.supports_snap() || self.fit == Fit::Join {
            let why = self.structure.seat(w, j, inv, self.supports_snap());
            if !why.is_empty() { return Some(why.into()); }
        }
        let mut m = Mesh::default();
        shaping::rigid(&mut m, &member.shape, &j.pose);
        if blocks_player(&m, HousePart::Wall, e.p.xz(), w.ground(e.p.x, e.p.z)) { return issue("Step clear of the member"); }
        if scenery(w, e.p, j.pose.origin) { return issue("Reach is obstructed"); }
        if self.supports_snap() {
            if self.trace(e.p, j.pose.origin).is_some_and(|block| distance(block, j.pose.origin) > 0.035) { return issue("Reach is obstructed"); }
            // Test inset triangle edges so touching faces remain legal.
            let edge = |a: V3, b: V3| {
                let (p, q) = (blend(a, b, 0.08), blend(b, a, 0.08));
                self.trace(p, q).is_some() || scenery(w, p, q)
            };
            for t in m.v.chunks_exact(3) {
                let (a, b, c) = (t[0].pos(), t[1].pos(), t[2].pos());
                if edge(a, b) || edge(b, c) || edge(c, a) { return issue("Overlaps solid material"); }
            }
        }
        None
    }
    pub fn install(w: &mut World, e: Eye, j: work::Joint, inv: &mut Inventory) -> bool { Self::lend(w, |h, w| h.fit_joint(w, e, j, inv)) }
    fn fit_joint(&mut self, w: &mut World, e: Eye, mut j: work::Joint, inv: &mut Inventory) -> bool {
        if let Some(why) = self.seat_issue(w, e, &mut j, inv) { return self.fail(why); }
        let member = j.article().clone();
        let mut next = inv.clone();
        let mut take = |a: &ArtifactRef| next.take_id(a.id).is_some_and(|b| Arc::ptr_eq(a, &b));
        if !take(&member) { return self.fail("Member unavailable"); }
        if !j.cord.as_ref().is_none_or(take) { return self.fail("Cord unavailable"); }
        *inv = next;
        self.selected_member = 0;
        if self.supports_snap() && self.fit == Fit::Rest && member.form != Form::Bench && j.capacity <= 0. {
            self.set_free(w, member, j.pose);
            w.forest.rebuild(false);
            self.feedback = "Released".into();
            return true;
        }
        if self.supports_snap() && self.fit == Fit::Embed {
            displace(w, &j, &member);
            w.bed.update_meshes();
        }
        self.feedback = if j.hinge { "Hinge fitted" } else { "Member placed" }.into();
        self.structure.nodes.push(j);
        self.settle(w);
        self.structure.index(member.id) >= 0
    }
    pub fn free_preview(w: &mut World, e: Eye, inv: &Inventory) { Self::lend(w, |h, w| h.preview_free(w, e, inv)) }
    fn preview_free(&mut self, w: &World, e: Eye, inv: &Inventory) {
        let hauled = inv.hauled();
        let options: Vec<&ArtifactRef> = hauled.iter().chain(inv.stock()).collect();
        self.candidate = Default::default();
        self.valid = false;
        self.title = if self.hinged { "Hinged member" } else { "Free placement" }.into();
        self.hint = "Gather a piece or haul timber".into();
        self.cost.clear();
        self.preview_color = REFUSED;
        if options.is_empty() { return; }
        if let Some(i) = options.iter().position(|a| a.id == self.selected_member) { self.choice_index = i as i32; }
        let member = options[self.choice_index as usize % options.len()].clone();
        self.selected_member = member.id;
        let mut candidate = work::Joint { member: Some(member.clone()), hinge: self.hinged && (!self.supports_snap() || self.fit == Fit::Join),
            pose: work::rotation(self.tilt, e.p + e.forward() * self.reach), ..Default::default() };
        if self.supports_snap() {
            let how = match self.fit { Fit::Join if self.hinged => "Hinge".into(), fit => format!("{fit:?}") };
            self.title = how + if self.assist { "   ·   F change" } else { "   ·   Free aim" };
            if self.assist { self.snap(w, e, &mut candidate, &member); }
        }
        let why = self.seat_issue(w, e, &mut candidate, inv);
        self.valid = why.is_none();
        self.preview_color = if self.valid { READY } else { REFUSED };
        self.hint = why.unwrap_or_else(|| if self.supports_snap() { "Click place   /   R T Y turn   /   Shift fine" } else { "Click to place / H hinge / wheel depth" }.into());
        self.cost = format!("{}   {} g{}", specimen_name(&member), member.grams, if candidate.cord.is_some() { " + cord" } else { "" });
        shaping::rigid(&mut self.preview, &member.shape, &candidate.pose);
        for v in &mut self.preview.v { v.albedo = self.preview_color; }
        self.candidate = candidate;
    }
    /// Bring the member to the first surface under the reticle.
    fn snap(&self, w: &World, e: Eye, candidate: &mut work::Joint, member: &Artifact) {
        let land = w.bed.hit(e.p, e.forward(), 3.14);
        let ground = land.unwrap_or(e.p + e.forward() * 3.14);
        let frame = self.trace(e.p, ground);
        let mut limit = frame.unwrap_or(ground);
        let mut hit = V3::ZERO;
        let rock = w.rock_index.trace(&w.props, e.p, limit, &mut hit);
        if rock { limit = hit; }
        if !rock && frame.is_some() && self.fit == Fit::Join && self.snap_edges(w, e, limit, candidate, member) { return; }
        if rock || frame.is_some() {
            // Move the closest point on the actual member to the surface.
            let pose = &mut candidate.pose;
            pose.origin = limit - e.forward() * (0.5 * member.diameter + 0.002);
            let p = work::nearest(member, shaping::inverse_point(pose, limit));
            pose.origin += limit - pose.point(p) - e.forward() * 0.0015;
        } else if land.is_some() {
            candidate.pose.origin = ground;
            if member.form == Form::Bench && self.fit == Fit::Rest && candidate.pose.y.y > 0.99 {
                let span = 0.32 * shaping::bounds(&member.shape).size().x;
                let foot = |side: f32| {
                    let p = ground + candidate.pose.x * (span * side);
                    w.ground(p.x, p.z)
                };
                let roll = (foot(1.) - foot(-1.)).atan2(2. * span);
                candidate.pose = shaping::combined(&candidate.pose, &work::rotation(Z * roll, V3::ZERO));
            }
            let depth = if self.fit == Fit::Embed { clamp(member.length * 0.18, 0.045, 0.28) } else { -0.002 };
            candidate.pose.origin.y -= self.structure.clearance(w, candidate, None) + depth;
        }
    }
    fn snap_edges(&self, w: &World, eye: Eye, hit: V3, candidate: &mut work::Joint, member: &Artifact) -> bool {
        let Some(parent) = self.structure.nodes.get(self.structure.aim(eye) as usize) else { return false };
        if parent.hinge { return false; }
        let article = parent.article();
        let f = parent.pose;
        let point = shaping::inverse_point(&f, hit);
        let size = shaping::bounds(&member.shape);
        let base = shaping::bounds(&article.shape);
        if crate::joinery::panel(member.form) {
            // Lay an adjacent course against the nearer edge. A post defines
            // the first vertical edge, a finished panel also offers top/bottom.
            let mut axis = 0;
            if !candidate.hinge && crate::joinery::panel(article.form) && point.y.abs() / article.length > point.x.abs() / max(0.01, base.size().x) { axis = 1; }
            let sign = if point[axis] < 0. { -1. } else { 1. };
            // Turn about the touching edge so a corner does not open a
            // triangular gap. The first thatch course starts on the wall cap.
            let roof = member.form == Form::Thatch && article.form != Form::Thatch;
            let (axis, sign) = if roof { (1, 1.) } else { (axis, sign) };
            let mut pose = shaping::combined(&f, &work::rotation(self.tilt, V3::ZERO));
            let mut edge = base.mid();
            let tangent = if axis == 0 { f.x } else { f.y };
            let overhang = if axis == 0 { pose.x } else { pose.y };
            let sin = length(cross(tangent,overhang));
            edge[axis] += sign * (0.5 * (base.size()[axis] + size.size().z * sin) + 0.001);
            if axis == 0 && !crate::joinery::panel(article.form) { edge.y = base.hi.y - 0.5 * size.size().y; }
            pose.origin = f.point(edge) - pose.direction(size.mid()) + overhang * (sign * 0.5 * size.size()[axis]);
            candidate.pose = pose;
            if axis == 0 && pose.y.y > 0.92 {
                let gap = self.structure.clearance(w, candidate, None);
                if gap < 0. || (candidate.hinge && gap < 0.02) {
                    candidate.pose.origin.y += if candidate.hinge { 0.02 } else { 0.002 } - gap;
                }
            }
            return true;
        }
        if !crate::handcraft::wood(member) || f.y.y < 0.85 || point.y < 0.22 * article.length { return false; }
        let a = f.point(Y * base.hi.y);
        let Some(b) = self.structure.nodes.iter().filter(|j| j.article().id != article.id && j.pose.y.y > 0.85 && !j.hinge)
            .map(|j| j.pose.point(Y * shaping::bounds(&j.article().shape).hi.y))
            .filter(|&b| distance(a,b) <= member.length && distance(a,b) >= member.length * 0.55 && (a.y-b.y).abs() < 0.24)
            .min_by(|&b,&c| distance(a,c).total_cmp(&distance(a,b))) else { return false };
        candidate.pose = shaping::along_ref((a + b) * 0.5 + Y * (member.diameter * 0.5 + 0.002), unit(b - a), Y);
        true
    }
    fn salvage(&mut self, w: &mut World, e: Eye, inv: &mut Inventory) -> bool {
        let i = self.structure.aim(e);
        if i < 0 { return self.fail("Aim at a member"); }
        let j = &self.structure.nodes[i as usize];
        let parts: Stock = j.member.iter().chain(&j.cord).cloned().collect();
        if !reclaim_house_stock(inv, &parts) { return self.fail("Make room for the pieces"); }
        self.structure.nodes.remove(i as usize);
        self.feedback = "Member recovered".into();
        self.settle(w);
        true
    }

    pub fn member_at(&self, face: i32) -> Option<&house_art::Member> {
        if face < 0 || face % 3 != 0 { return None; }
        self.members.get(self.members.partition_point(|m| m.end <= face)).filter(|m| face >= m.first)
    }
    pub fn impact(w: &mut World, hit: &WoodImpact) -> bool { Self::lend(w, |h, w| h.strike(w, hit)) }
    fn strike(&mut self, w: &mut World, hit: &WoodImpact) -> bool {
        self.feedback.clear();
        let Some(m) = self.member_at(hit.face).copied() else { return false };
        if hit.surface != Impact::House || !(hit.energy > 0. && hit.energy.is_finite() && hit.momentum >= 0. && hit.momentum.is_finite())
            || ![hit.normal, hit.point, hit.motion].into_iter().all(treeparts::finite) || length_squared(hit.motion) < 0.00001 { return false; }
        if m.house < 0 {
            let slot = m.slot as usize;
            let j = &mut self.structure.nodes[slot];
            let mut energy = hit.energy;
            self.feedback = "Joint strained".into();
            let local = WoodImpact { face: hit.face - m.first, ..hit.clone() };
            if let Some((tie, mut response)) = crate::fracture::fitted(j, &local) {
                energy = (energy - response.spent).max(0.);
                self.feedback = response.message.into();
                w.events.push(serde_json::json!({"event":response.message, "member":j.article().id,
                    "binding":tie, "work_J":response.spent, "pieces":response.pieces.len()}));
                if response.pieces.len() > 1 {
                    let broken = self.structure.nodes.remove(slot);
                    for (part, pose) in response.pieces { self.set_free(w, part, pose); }
                    if tie { self.set_free(w, broken.article().clone(), work::opened(&broken)); }
                    else if let Some(tie) = broken.cord { self.set_free(w, tie, shaping::along(broken.pin, Y)); }
                    w.forest.rebuild(false);
                    self.settle(w);
                    return true;
                }
                let changed = response.pieces.pop().unwrap().0;
                if tie { j.cord = Some(changed); } else { j.member = Some(changed); }
            }
            let damage = j.damage_after(hit.point, energy);
            if let Some(cord) = &mut j.cord { crate::fracture::fray(cord, (damage - j.damage) / j.capacity); }
            j.damage = damage;
            self.settle(w);
            return true;
        }
        let index = m.house as usize;
        let mut damage = HouseFailure::new(&mut self.release, &mut w.forest, &mut self.houses[index].plan, &self.solids, &self.members, m, hit, &mut self.feedback);
        if !damage.run() { return false; }
        if damage.released != 0 { self.footprint_revision += 1; }
        if self.houses[index].plan.stock[0].is_empty() { unlock(w, &self.houses.remove(index)); }
        self.clear_draft();
        self.rebuild();
        true
    }
    pub fn selected(&self) -> HousePart { self.choice.part }
    pub fn selected_side(&self) -> i32 { self.choice.side }
    pub fn selected_house(&self) -> i32 { self.choice.house }
    pub fn proposed(&self) -> &HousePlan { &self.draft }
    pub fn fits_brush(a: &Artifact) -> bool { fits_brush(a) }
    pub fn max_courses(part: HousePart) -> i32 { house_limit(part) }
    pub fn cladding(&self) -> bool { self.weaving }
    pub fn supply_needed(&self) -> &Cost { &self.trade.missing }
    /// A grip on the first gate of the first house.
    pub fn gate_target(&self) -> V3 { self.gate_target_of(0, 0) }
    pub fn gate_target_of(&self, house: i32, side: i32) -> V3 {
        self.houses.get(house as usize).filter(|h| (0..4).contains(&side) && h.plan.gate(side)).map_or(V3::ZERO, |h| house_art::gate_target(&h.plan, side))
    }
    pub fn cover(&self, p: V2) -> f32 {
        let top = self.contact.top(&self.solids, p, HousePart::Roof, f32::NEG_INFINITY, f32::INFINITY);
        // Feet of pitched braces are real timber, but cannot keep rain
        // off a standing player. Test the actual crown above the head.
        let above = |h: &HousePlan| h.roof && h.contains(p, HousePlan::OVERHANG) && top > h.grade(p) + 1.73;
        if self.each().any(|(_, h)| above(h)) { top } else { f32::NEG_INFINITY }
    }

    /// Save plans alongside the terrain and inventory. Footing IDs, draw
    /// buffers, preview, and interaction state are deliberately transient.
    pub fn plans(&self) -> Vec<HousePlan> { self.houses.iter().map(|h| h.plan.clone()).collect() }
    pub fn restore(w: &mut World, saved: &[HousePlan]) -> bool { Self::lend(w, |h, w| h.load(w, saved)) }
    fn valid_plan(&self, p: &HousePlan) -> bool {
        let heights = if self.expanded { -64. ..=170. } else { 0.08..=64. };
        self.in_bounds(p.center) && p.angle.is_finite() && heights.contains(&p.level) && (0..=1).contains(&p.gable)
            && (!p.roof || p.supports_roof()) && (p.panel_count() < 4 || p.has_door())
            && (0..4).all(|s| {
                let (kind, ground) = (p.panels[s], p.ground[s]);
                !matches!(kind, HousePart::Deck | HousePart::Roof) && (kind == HousePart::Door || !p.open[s])
                    && self.in_bounds(p.world(R, R, s as i32)) && ground.is_finite() && ground >= *heights.start()
                    && (ground - p.level).abs() <= 1.7 && (ground - p.ground[(s + 1) & 3]).abs() <= 1.15
            })
    }
    fn load(&mut self, w: &mut World, saved: &[HousePlan]) -> bool {
        let mut used = Stock::new();
        for (i, p) in saved.iter().enumerate() {
            let area = p.footprint(HousePlan::OVERHANG);
            if !self.valid_plan(p) || !validate_house_stock(p, &mut used)
                || saved[..i].iter().any(|b| area.overlaps(&b.footprint(HousePlan::OVERHANG))) { return false; }
        }
        for h in self.houses.drain(..) { unlock(w, &h); }
        self.houses = saved.iter().map(|p| lock(w, p)).collect();
        self.active = false;
        self.survey = false;
        self.clear_draft();
        self.clear_text();
        self.restore_frame();
        true
    }

    pub fn toggle(&mut self) {
        self.active = !self.active;
        self.survey = false;
        self.free_build &= self.active;
        self.clear_draft();
        self.clear_text();
    }
    pub fn cycle(&mut self) {
        if self.free_build { self.choice_index += 1; self.selected_member = 0; return; }
        if !self.active { return; }
        if self.choice.part == HousePart::Deck { self.nearby.requested = self.nearby.blocked; return; }
        self.manual = match if self.manual == HousePart::Empty { self.choice.part } else { self.manual } {
            HousePart::Door => HousePart::Window,
            HousePart::Window => HousePart::Wall,
            HousePart::Wall => HousePart::Roof,
            HousePart::Roof => HousePart::Door,
            _ => HousePart::Empty,
        };
    }
    pub fn rotate(&mut self) {
        if self.free_build { self.tilt.y += TURN; return; }
        if !self.active { return; }
        self.turns = (self.turns + 1) % 12;
        self.nearby.missed = false;
        if self.nearby.locked { self.nearby.angle += TURN; }
    }

    pub fn update(w: &mut World, e: Eye) { with_bag(w, |w, inv| Self::update_with(w, e, inv)); }
    pub fn update_with(w: &mut World, e: Eye, inv: &Inventory) {
        if w.housing.active { Self::lend(w, |h, w| h.refresh(w, e, inv)); }
        else { w.housing.preview.v.clear(); w.housing.valid = false; }
    }
    fn refresh(&mut self, w: &World, e: Eye, inv: &Inventory) {
        self.preview.v.clear();
        if self.free_build { return self.preview_free(w, e, inv); }
        if self.survey { return self.preview_site(w, e, inv); }
        let id = self.focus(&e);
        let mut issue = self.choose(w, &e, id);
        let Target { house, part, side } = self.choice;
        let slot = HousePlan::index(part, side);
        let standing = (house >= 0).then(|| self.plan(house));
        let courses = standing.map_or(0, |p| p.courses(slot));
        let weaving = self.weaving;
        let keep = !self.repairing && !weaving && courses != 0;
        let yard = if weaving || keep { Stock::new() } else { house_yard(w, self.draft.center) };
        let ready = issue.is_empty();
        let fitted = !ready && standing.is_some_and(|p| if part == HousePart::Roof { p.roof && self.draft.gable == p.gable } else { p.panels[side as usize] == part });
        if self.repairing { self.trade.repair(&mut self.draft, slot, inv, &yard); }
        else { self.trade.plan(part, &self.draft.stock[slot as usize], inv, &yard, weaving, keep); }
        let trade = &self.trade;
        if trade.missing.is_empty() { self.draft.stock[slot as usize] = trade.fitted.clone(); }

        self.title = format!("{}{}", if self.repairing { "Repair " } else { "" }, if weaving { weave_name(part) } else { house_name(part) });
        if part != HousePart::Deck && part != HousePart::Roof {
            let normal = self.draft.front(side);
            let right = dot(normal, e.right().xz());
            let far = dot(normal, e.forward().xz()) > 0.;
            self.title += "   /   ";
            self.title += if right > 0.7071 { "Right" } else if right < -0.7071 { "Left" }
                else { match (self.draft.footprint(0.).touches(e.p.xz(), 0.), far) {
                    (true, true) => "Ahead", (true, false) => "Behind", (false, true) => "Far side", (false, false) => "Near side" } };
        }
        self.cost = if fitted { format!("X returns {}", if courses != 0 { describe(brush_cost(), true) } else { describe(house_cost(part), false) }) }
        else {
            let mut cost = describe(&trade.pay, weaving);
            if cost.is_empty() { cost = "Reuse fitted materials".into(); }
            if weaving { cost += &format!("    {} / {}", courses + 1, house_limit(part)); }
            if !trade.staged.is_empty() { cost += &format!("   ({} staged)", trade.staged.len()); }
            if !trade.back.is_empty() { cost += &format!("  +{} back", describe(&trade.back, false)); }
            cost
        };
        if ready {
            issue = match trade.missing.first() {
                Some(first) if weaving && first.item == Item::Stick => format!("Lift {} near the trees", describe(&[*first], true)),
                Some(_) if weaving => "Twist two flax stems into cord".into(),
                Some(_) => format!("Need {}", describe(&trade.missing, false)),
                None if trade.too_heavy => "Make room for returned materials".into(),
                None => issue,
            };
            if trade.missing.iter().any(|s| s.item == Item::Log) && inv.of(Item::Log).iter().any(|pole| !fits_log(part, pole)) {
                issue += if part == HousePart::Deck { "   Shorten or move timber" } else { "   Use long slim poles" };
            }
        }
        self.valid = issue.is_empty();
        self.hint = if !self.valid { issue + if self.nearby.blocked { "   Q find site" } else { "" } }
        else if weaving {
            let pair = &trade.fitted[trade.fitted.len() - 3..];
            let cm = |a: &Artifact| (a.length * 100.).round() as i32;
            format!("{} cm + {} cm    {} g", cm(&pair[0]), cm(&pair[1]), pair.iter().map(|a| a.grams).sum::<i32>())
        } else {
            match part {
                HousePart::Deck if self.nearby.locked => "Nearby site   R turn site",
                HousePart::Deck => "R turn site",
                HousePart::Roof => "R turn roof   Q change part",
                _ => "Q change part   R next side",
            }.into()
        };
        self.preview_color = if self.valid { READY } else if fitted { 0x83ceff } else if ready { 0xffbf4b } else { 0xff6857 };
        if weaving { house_art::lace_guide(&mut self.preview, &self.draft, part, side, courses, self.preview_color); }
        else { house_art::outline(&mut self.preview, &self.draft, part, side, self.preview_color); }
    }
    fn preview_site(&mut self, w: &World, e: Eye, inv: &Inventory) {
        let mut issue = self.foundation(w, &e);
        if issue.is_empty() { issue = Home::shortage(inv); }
        self.valid = issue.is_empty();
        self.title = "Choose a homesite".into();
        self.cost = "Wind spindle    3 sticks + 4 flax".into();
        self.hint = if self.valid { "Click to stake the site and load up to 4 flax".into() } else { issue };
        self.preview_color = if self.valid { READY } else { REFUSED };
        house_art::outline(&mut self.preview, &self.draft, self.choice.part, self.choice.side, self.preview_color);
        Home::mark(&mut self.preview, &self.draft, self.choice.side, self.preview_color);
    }

    pub fn place(w: &mut World, e: Eye) -> bool { with_bag(w, |w, inv| Self::place_with(w, e, inv)) }
    pub fn place_with(w: &mut World, e: Eye, inv: &mut Inventory) -> bool { Self::lend(w, |h, w| h.build(w, e, inv)) }
    fn build(&mut self, w: &mut World, e: Eye, inv: &mut Inventory) -> bool {
        if !self.active { return false; }
        // Re-evaluate on the input edge. A rendered preview may be older than
        // the latest movement, harvest, or terrain edit.
        self.refresh(w, e, inv);
        if !self.valid { let why = self.hint.clone(); return self.fail(why); }
        if self.free_build { let j = self.candidate.clone(); return self.fit_joint(w, e, j, inv); }
        if self.survey {
            if !w.home.stake(inv, &self.draft, self.choice.side) { return self.fail("Gather 3 sticks and 4 flax"); }
            self.toggle();
            self.feedback = "Site marked. Bring poles and stones here with N.".into();
            return true;
        }
        self.commit(w, e, Some(inv))
    }

    /// The site owns deliveries across trips. Recheck the actual terrain,
    /// access and occupied sockets before transferring any of those pieces.
    pub fn fit_delivery(w: &mut World, e: Eye, site: &HousePlan, id: i32, part: HousePart, side: i32, supplies: &mut Stock) -> bool {
        Self::lend(w, |h, w| match h.deliver(w, e, site, Target { house: id, part, side }, supplies) {
            Ok(()) => true,
            Err(why) => { if !why.is_empty() { h.feedback = why; } false }
        })
    }
    /// An empty error leaves the feedback as it is.
    fn deliver(&mut self, w: &mut World, e: Eye, site: &HousePlan, t: Target, supplies: &mut Stock) -> Result<(), String> {
        if self.active || t.part == HousePart::Empty { return Err(String::new()); }
        self.choice = t;
        self.weaving = false;
        let slot = HousePlan::index(t.part, t.side);
        self.draft = if t.house < 0 { site.clone() } else { self.plan(t.house).clone() };
        self.repairing = t.house >= 0 && self.draft.lost[slot as usize] != 0;
        if t.house < 0 {
            let mut draft = std::mem::take(&mut self.draft);
            let graded = self.grade(w, &e, &mut draft);
            self.draft = draft;
            graded?;
        } else if self.repairing {
        } else if t.part == HousePart::Roof {
            if !self.draft.supports_roof() { return Err("Fit two opposite walls first".into()); }
            self.draft.roof = true;
            self.draft.gable = t.side & 1;
        } else {
            let why = self.panel(w, &e, t.house, t.part, t.side);
            if !why.is_empty() { return Err(why); }
        }
        let empty = Inventory::default();
        if self.repairing { self.trade.repair(&mut self.draft, slot, &empty, supplies); }
        else { self.trade.plan(t.part, &Stock::new(), &empty, supplies, false, false); }
        if !self.trade.missing.is_empty() { return Err(format!("Need {}", describe(&self.trade.missing, false))); }
        self.draft.stock[slot as usize] = self.trade.fitted.clone();
        if !self.commit(w, e, None) { return Err(String::new()); }
        supplies.retain(|a| !self.trade.staged.iter().any(|b| Arc::ptr_eq(a, b)));
        Ok(())
    }
    /// Without an inventory the pieces were delivered to the site already.
    fn commit(&mut self, w: &mut World, e: Eye, mut inv: Option<&mut Inventory>) -> bool {
        let Target { house, part, side } = self.choice;
        if distance_squared(e.p.xz(), self.draft.center) < sq(3.8) {
            self.door_mesh.v.clear();
            house_art::draw(&mut house_art::Assembly::new(&mut self.door_mesh), &self.draft, part, side);
            if blocks_player(&self.door_mesh, part, e.p.xz(), w.ground(e.p.x, e.p.z)) { return self.fail("Step clear of the work first"); }
        }
        if let Some(inv) = &mut inv {
            if !use_staged(w, &self.trade.staged) { return self.fail("Staged timber moved"); }
            **inv = std::mem::take(&mut self.trade.after);
        }
        let mut editing = false;
        if house < 0 {
            self.houses.push(lock(w, &self.draft));
            self.footprint_revision += 1;
        } else {
            let p = &mut self.houses[house as usize].plan;
            editing = p.complete();
            if matches!(part, HousePart::Deck | HousePart::Door) || (part != HousePart::Roof && p.panels[side as usize] == HousePart::Door) { self.footprint_revision += 1; }
            *p = self.draft.clone();
        }
        let laced = self.weaving;
        let mut message = format!("{} {}", house_name(part), if laced { "laced" } else { "fitted" });
        let complete = self.draft.complete();
        self.reset_selection();
        self.rebuild();
        match inv {
            None if complete && !editing => message = "Home built. Open the gate with E.".into(),
            None => {}
            Some(_) if complete && !laced => {
                self.toggle();
                if !editing { message = "Frame built. Shift+B to lace leafy boughs".into(); }
            }
            Some(inv) => self.refresh(w, e, inv),
        }
        self.feedback = message;
        true
    }

    /// Scripting selects the same slot as aiming at a fitted panel. The
    /// player still has to be at the site with both boughs and an actual cord.
    pub fn clad(w: &mut World, e: Eye, slot: i32) -> bool { with_bag(w, |w, inv| Self::clad_with(w, e, inv, slot)) }
    pub fn clad_with(w: &mut World, e: Eye, inv: &mut Inventory, slot: i32) -> bool {
        Self::lend(w, |h, w| {
            let id = h.focus(&e);
            if id < 0 || !(1..=5).contains(&slot) { return h.fail("Aim at the shelter first"); }
            if h.plan(id).part_at(slot) == HousePart::Empty { return h.fail("Fit this frame first"); }
            let was_active = h.active;
            if !was_active { h.toggle(); }
            h.weave_slot = slot;
            let ok = h.build(w, e, inv);
            h.weave_slot = 0;
            if !was_active && h.active {
                let message = std::mem::take(&mut h.feedback);
                h.toggle();
                h.feedback = message;
            }
            ok
        })
    }

    pub fn remove(w: &mut World, e: Eye) -> bool { with_bag(w, |w, inv| Self::remove_with(w, e, inv)) }
    pub fn remove_with(w: &mut World, e: Eye, inv: &mut Inventory) -> bool { Self::lend(w, |h, w| h.reclaim(w, e, inv)) }
    fn reclaim(&mut self, w: &mut World, e: Eye, inv: &mut Inventory) -> bool {
        if self.survey { return self.fail("Right-click to cancel the site"); }
        if self.free_build { return self.salvage(w, e, inv); }
        if !self.active { return false; }
        let id = self.focus(&e);
        if id < 0 { return self.fail("Aim at a building to reclaim it"); }
        self.refresh(w, e, inv);
        let mut next = self.plan(id).clone();
        let Target { mut part, mut side, .. } = self.aim(&e, id);
        let c = self.choice;
        if c.house == id && c.part == HousePart::Roof && next.roof && (self.turns != 0 || self.manual == HousePart::Roof) { (part, side) = (HousePart::Roof, next.gable); }
        else if self.turns != 0 && c.house == id && c.part != HousePart::Roof && next.panels[c.side as usize] != HousePart::Empty { (part, side) = (next.panels[c.side as usize], c.side); }
        if part == HousePart::Empty {
            side = next.nearest_side(e.p.xz());
            part = if next.panel_count() == 0 { HousePart::Deck } else { next.panels[side as usize] };
            if part == HousePart::Empty { return self.fail("Aim at a fitted part"); }
        }
        let slot = HousePlan::index(part, side);
        let peel = next.courses(slot) > 0;
        if !peel {
            match part {
                HousePart::Deck if next.panel_count() != 0 || next.roof => return self.fail("Reclaim the roof and walls first"),
                HousePart::Deck if next.contains(e.p.xz(), BODY) => return self.fail("Step off the floor first"),
                HousePart::Deck => {}
                HousePart::Roof => next.roof = false,
                _ if next.bears_roof(side) => return self.fail("That wall supports the roof"),
                _ => { next.panels[side as usize] = HousePart::Empty; next.open[side as usize] = false; }
            }
            next.lost[slot as usize] = 0;
        }
        let installed = &mut next.stock[slot as usize];
        let returned = installed.split_off(if peel { installed.len() - 3 } else { 0 });
        let clear = |w: &World, a: &HouseRect| self.in_bounds(a.p + a.x * a.w) && self.in_bounds(a.p - a.x * a.w)
            && !a.touches(e.p.xz(), BODY + 0.14) && self.obstacle(w, a, id).is_none();
        let Some(set_down) = return_timber(w, self.plan(id), inv, &returned, clear) else { return self.fail("Make room to reclaim materials") };
        if part == HousePart::Deck { unlock(w, &self.houses.remove(id as usize)); } else { self.houses[id as usize].plan = next; }
        if matches!(part, HousePart::Deck | HousePart::Door) { self.footprint_revision += 1; }
        self.feedback = format!("Reclaimed {}", describe(&stock_cost(&returned), peel));
        if set_down != 0 { self.feedback += &format!("   {set_down} set down"); }
        self.reset_selection();
        self.rebuild();
        self.refresh(w, e, inv);
        true
    }
    fn hinge_near(&self, e: Eye) -> Option<usize> {
        let i = self.structure.aim(e);
        (i >= 0 && self.structure.nodes[i as usize].hinge).then_some(i as usize)
    }
    pub fn door_near(&self, e: Eye) -> bool { self.hinge_near(e).is_some() || self.find_door(&e).is_some() }
    pub fn toggle_door(&mut self, e: Eye) -> bool {
        if let Some(i) = self.hinge_near(e) {
            let j = &mut self.structure.nodes[i];
            j.open = !j.open;
            let open = j.open;
            let mut door = Mesh::default();
            shaping::rigid(&mut door, &j.article().shape, &work::opened(j));
            if blocks_player(&door, HousePart::Door, e.p.xz(), e.p.y - 1.58) { j.open = !open; return self.fail("Step clear of swing"); }
            self.rebuild();
            self.feedback = if open { "Hinge opened" } else { "Hinge closed" }.into();
            return true;
        }
        let Some((house, side)) = self.find_door(&e) else { return self.fail("Move closer to the doorway") };
        let p = &mut self.houses[house].plan;
        let q = p.local(e.p.xz(), side);
        let pivot = p.local(house_art::Gate::new(p, side).pivot.xz(), side);
        let hinge = v2(q.x - pivot.x, pivot.y - q.y);
        if hinge.x > 0. && hinge.y > 0. && length_squared(hinge) < sq(p.swing(side) + BODY) { return self.fail("Step clear of the gate swing"); }
        let open = !p.open[side as usize];
        p.open[side as usize] = open;
        self.door_mesh.v.clear();
        house_art::panel(&mut house_art::Assembly::new(&mut self.door_mesh), p, side);
        if blocks_player(&self.door_mesh, HousePart::Door, e.p.xz(), p.grade(e.p.xz())) {
            p.open[side as usize] = !open;
            return self.fail("Step clear of the gate");
        }
        self.rebuild();
        self.feedback = if open { "Door open" } else { "Door closed" }.into();
        true
    }

    pub fn occupied(&self, p: V2) -> bool { self.each().any(|(_, h)| h.contains(p, 0.102)) }
    pub fn fits_basket(&self, p: V2, radius: f32) -> bool {
        radius.is_finite() && radius > 0. && self.each().filter(|(_, h)| h.footprint(0.16).touches(p, radius)).all(|(_, h)| {
            radius < R - 0.16 && h.footprint(-radius - 0.16).touches(p, 0.)
                && !(0..4).any(|i| h.panels[i as usize] == HousePart::Door && access(h, i).touches(p, radius))
        })
    }
    pub fn sheltered(&self, p: V2) -> bool {
        let far = |j: &&work::Joint| distance(j.pin.xz(), p);
        if let Some(j) = self.structure.nodes.iter().filter(|j| j.parent == 0).min_by(|a, b| far(a).total_cmp(&far(b))) {
            let covered = (0..9).filter(|&k| {
                let q = up(p, j.pin.y) + radial(k as f32 * TAU / 9.) * 0.28;
                self.trace(q + Y * 1.65, q + Y * 9.).is_some()
            }).count();
            if covered >= 6 { return true; }
        }
        self.each().any(|(_, h)| h.complete() && h.footprint(-0.08).touches(p, 0.) && h.lost == [0; 6] && h.open == [false; 4])
    }
    pub fn floor(&self, p: V2, terrain: f32) -> f32 { self.contact.top(&self.solids, p, HousePart::Deck, terrain, terrain + 0.284) }

    pub fn constrain(&self, proposed: V2, previous: V2) -> V2 {
        if self.structure.nodes.iter().any(|j| j.parent == 0 && distance(j.pose.origin.xz(), proposed) < 5.
            && self.contact.blocked(&self.solids, -1, proposed, j.pin.y, BODY)) { return previous; }
        if self.houses.is_empty() { return proposed; }
        let blocked = |at: V2| self.each()
            .find(|(i, p)| distance_squared(at, p.center) < sq(3.8) && self.contact.blocked(&self.solids, *i, at, p.grade(at), BODY)).map(|(_, p)| p);
        // Axis slides are measured in the house's own frame. A diagonal
        // cottage permits the same smooth movement as an axis-aligned one.
        let delta = proposed - previous;
        let n = max(1, (length(delta) / 0.118).ceil() as i32);
        let (mut at, step) = (previous, delta / n as f32);
        for _ in 0..n {
            let Some(wall) = blocked(at + step) else { at += step; continue };
            for axis in [wall.right(0), wall.front(0)] {
                let slide = at + axis * dot(step, axis);
                if blocked(slide).is_none() { at = slide; }
            }
        }
        at
    }
    pub fn trace(&self, from: V3, to: V3) -> Option<V3> { self.contact.trace(&self.solids, from, to) }
}

impl Housing {
    /// The building cursor is personal. The structure, its contact indexes
    /// and released members are shared by everyone editing it.
    pub(crate) fn swap_view(&mut self, other: &mut Self) {
        macro_rules! swap { ($($f:ident)*) => {$(std::mem::swap(&mut self.$f,&mut other.$f);)*}; }
        swap!(choice draft trade turns weaving repairing weave_slot manual nearby
              free_build hinged survey fit assist choice_index selected_member tilt
              reach candidate preview active valid preview_color title cost hint feedback);
    }
}
