pub use crate::housing::*;
pub use crate::plant_sweep::*;
pub use crate::survival::*;
use crate::world::{forage, shaping, work, workshop, Actions, Cue, World};
use engine::rotation::Shaft;
use std::sync::LazyLock;

/// One work site per landscape. A finished house belongs to Housing and
/// survives removal of the spindle. No separate list of completed steps.
#[derive(Clone, Default)]
pub struct Home {
    pub site: HousePlan,
    pub front: i32,
    pub spindle: Stock, pub feed: Stock, pub supplies: Stock,
    pub angle: f32, pub speed: f32, pub turns: f32,
    pub finding: bool,
}
/// The next part to fit and what it takes.
#[derive(Clone, Debug)]
pub struct Stage { pub house: i32, pub side: i32, pub done: i32, pub part: HousePart, pub cost: Cost, pub repair: bool }
impl Default for Stage { fn default() -> Stage { Stage { house: -1, side: 0, done: 0, part: HousePart::Empty, cost: Cost::new(), repair: false } } }
impl Stage {
    pub fn finished(&self) -> bool { self.part == HousePart::Empty }
    pub fn need(&self, item: Item) -> i32 { self.cost.iter().find(|s| s.item == item).map_or(0, |s| s.count) }
}
#[derive(Clone, Debug)]
pub struct Guide { pub stage: Stage, pub node: i32, pub extra_flax: i32, pub deposit: bool, pub waiting: bool, pub want: Item }
impl Default for Guide { fn default() -> Guide { Guide { stage: Stage::default(), node: -1, extra_flax: 0, deposit: false, waiting: false, want: Item::Count } } }

static HARDWARE: LazyLock<Cost> = LazyLock::new(|| vec![Stack::new(Item::Stick, 3), Stack::new(Item::Fibre, 4)]);

impl Home {
    const FRAME: [(crate::cutting::Purpose, i32); 1] = [(crate::cutting::Purpose::Rod(HousePart::Door), 3)];
    /// Mark the site with sticks from the pack, cut to length if need be.
    pub fn found(w: &mut World, inv: &mut Inventory, p: &HousePlan, side: i32) -> bool {
        let Ok(cut) = crate::cutting::missing(inv, &[], &Self::FRAME) else { return false };
        crate::cutting::lent(w, inv, cut, |w, bag| w.home.stake(bag, p, side))
    }
    pub fn hardware() -> &'static Cost { &HARDWARE }
    pub fn marked(&self) -> bool { !self.spindle.is_empty() }
    pub fn position_at(p: &HousePlan, side: i32) -> V2 { p.world(1.05, 1.72, side) }
    pub fn position(&self) -> V2 { Self::position_at(&self.site, self.front) }
    pub fn base(&self, w: &World) -> V3 { let p = self.position(); up(p, w.ground(p.x, p.y)) }
    pub fn near(&self, w: &World, e: Eye) -> bool {
        let q = self.base(w) + Y * 0.48;
        distance_squared(q, e.p) <= sq(3.45) && forage::clear_sight(w, e.p, q)
    }
    pub fn count(stock: &Stock, item: Item, part: HousePart) -> i32 { stock.iter().filter(|a| a.item == item && house_fits(part, a)).count() as i32 }

    pub fn next(&self, h: &Housing) -> Stage {
        use HousePart::*;
        let mut task = Stage { side: self.front, ..Default::default() };
        if let Some((i, p)) = (0..).zip(&h.houses).map(|(i, h)| (i, &h.plan)).find(|(_, p)| p.center == self.site.center) {
            task.house = i;
            task.done = 1 + p.panel_count() + p.roof as i32;
            if let Some(slot) = (0..6).find(|&slot| p.lost[slot as usize] != 0) {
                task.repair = true;
                task.part = p.part_at(slot);
                task.side = match slot { 5 => p.gable, 0 => self.front, _ => slot - 1 };
                let mut lost = p.lost[slot as usize];
                for s in house_cost(task.part) {
                    let missing = (lost & ((1 << s.count) - 1)).count_ones() as i32;
                    lost >>= s.count;
                    if missing != 0 { task.cost.push(Stack::new(s.item, missing)); }
                }
                return task;
            }
            // Put up two bearing frames first so the roof can go on
            // while the sides are still open. Respect any manual builds.
            if p.complete() { return task; }
            if !p.roof && p.supports_roof() {
                task.part = Roof;
                if let Some(k) = p.panels.iter().rposition(|&p| p == Door) { task.side = k as i32; }
            } else if let Some(offset) = [0, 2, 1, 3].into_iter().find(|o| p.panels[((self.front + o) & 3) as usize] == Empty) {
                task.side = (self.front + offset) & 3;
                task.part = if !p.has_door() { Door } else if offset == 2 { Wall } else { Window };
            }
        } else { task.part = Deck; }
        task.cost = house_cost(task.part).to_vec();
        task
    }
    pub fn missing(&self, s: &Stage, item: Item) -> i32 { max(0, s.need(item) - Self::count(&self.supplies, item, s.part)) }
    fn fed(&self) -> i32 { self.feed.len() as i32 / 2 }
    /// Pairs of stems worth loading on the spindle.
    pub fn pairs(&self, s: &Stage) -> i32 {
        let mut wanted = s.need(Item::Cord);
        // Put spare stems to work on the next frame while the player
        // gathers timber. Leave the current panel's raw flax intact.
        if !s.repair && s.done < 5 {
            use HousePart::*;
            let following = [Door, Wall, Roof, Window, Window][s.done as usize];
            wanted += house_cost(following).iter().filter(|r| r.item == Item::Cord).map(|r| r.count).sum::<i32>();
        }
        max(0, min(4, wanted - Self::count(&self.supplies, Item::Cord, s.part)) - self.fed())
    }
    /// Show what can be brought on this trip. Loose flax can serve as
    /// thatch OR be paired on the spindle, never both. `target` is the
    /// resource in view if already known.
    pub fn guide(&self, w: &World, eye: Eye, target: Option<i32>) -> Guide {
        let marked = self.marked();
        let s = if marked { self.next(&w.housing) } else { Stage { part: HousePart::Door, cost: Self::hardware().clone(), ..Default::default() } };
        let mut g = Guide::default();
        if s.finished() { g.stage = s; return g; }
        let inv = &w.survival.inv;
        let carry = |item| Self::count(&inv.of(item), item, s.part);
        g.extra_flax = max(0, self.missing(&s, Item::Cord) - carry(Item::Cord) - self.fed()) * 2;
        let targeted = target.unwrap_or_else(|| Actions::resource(w, eye));
        let mut nearest = f32::INFINITY;
        for item in [Item::Fibre, Item::Stick, Item::Stone, Item::Log] {
            let need = self.missing(&s, item) + if item == Item::Fibre { g.extra_flax } else { 0 };
            if need == 0 { continue; }
            let mut have = carry(item);
            if have < need && let Some(purpose) = Self::purpose(item, s.part) { have = crate::cutting::supply(inv, &purpose, need); }
            if marked && have != 0 && (item != Item::Fibre || self.missing(&s, item) != 0 || have >= 2) { g.deposit = true; }
            if have >= need { continue; }
            if !valid_item(g.want) { g.want = item; }
            for (i, node) in (0..).zip(&w.survival.nodes) {
                if node.item() != item || valid_item(node.tool) || !house_fits(s.part, &node.objects[0]) { continue; }
                let mut d = distance_squared(eye.p, w.survival.focus(i));
                // Favour the two visible bundles on the starting path
                // while in reach. Once you leave, use local finds.
                if w.terrain.is_none() && !marked && i < 3 && d < sq(Survival::REACH + node.radius()) { d *= 0.1; }
                if i == targeted { d = 0.; }
                if d < nearest && w.survival.can_lift(node) { g.node = i; nearest = d; g.want = item; }
            }
        }
        if marked {
            let cord = self.missing(&s, Item::Cord) != 0;
            g.deposit |= cord && carry(Item::Cord) != 0;
            g.waiting = !valid_item(g.want) && !g.deposit && cord && !self.feed.is_empty();
            let full = || inv.hauled().is_some() || inv.grams() as f32 > inv.capacity() as f32 * 0.85;
            if (self.finding && !self.near(w, eye)) || (g.deposit && full()) { g.node = -1; }
        }
        g.stage = s;
        g
    }
    pub fn frame_piece(a: &Artifact) -> bool { house_fits(HousePart::Door, a) && matches!(a.item, Item::Fibre | Item::Stick) }
    /// Why the spindle cannot stand by this entrance, or nothing.
    pub fn check_site(&self, w: &World, e: Eye, p: &HousePlan, side: i32) -> String {
        let q = Self::position_at(p, side);
        let wet = || if w.terrain.is_some() { w.water_depth(q) > 0.015 } else { w.ground(q.x, q.y) < 0.08 };
        if self.marked() { "You already have a spindle" }
        else if distance(q, e.p.xz()) < 0.58 || wet() { "Leave dry space by the entrance" }
        else if w.survival.nodes.iter().any(|n| n.count() != 0 && !n.flush() && distance(n.p.xz(), q) < 0.23 + n.radius()) { "Gather the material by the spindle" }
        else { "" }.into()
    }
    pub fn shortage(inv: &Inventory) -> String {
        match Self::hardware().iter().find(|s| Self::count(inv.stock(), s.item, HousePart::Door) < s.count) {
            Some(s) if s.item == Item::Stick => match crate::cutting::missing(inv, &[], &Self::FRAME) {
                Ok(_) if Self::count(inv.stock(), Item::Fibre, HousePart::Door) >= 4 => "",
                Ok(_) => "Gather four flax stems",
                Err("") => "Gather three straight sticks",
                Err(why) => why,
            },
            Some(_) => "Gather four flax stems",
            None => "",
        }.into()
    }
    pub fn mark(mesh: &mut Mesh, p: &HousePlan, side: i32, c: C) {
        let at = Self::position_at(p, side);
        let foot = up(at, p.grade(at));
        let top = foot + Y * 0.59;
        mesh.rod(foot, top, 0.019, 0.019, 5, c, BLOOM);
        for sign in [1f32, -1.] {
            let d = up(p.right(side) * 0.23, 0.23 * sign);
            mesh.rod(top - d, top + d, 0.015, 0.015, 5, c, BLOOM);
        }
    }
    fn purpose(item: Item, part: HousePart) -> Option<crate::cutting::Purpose> {
        match item {
            Item::Log => Some(crate::cutting::Purpose::Post(part)),
            Item::Stick => Some(crate::cutting::Purpose::Rod(part)),
            _ => None,
        }
    }
    /// Move up to `amount` fitting pieces out of the inventory.
    pub fn shift(inv: &mut Inventory, dest: &mut Stock, part: HousePart, item: Item, amount: i32) -> i32 {
        let before = dest.len();
        for a in inv.of(item) {
            if (dest.len() - before) as i32 >= amount { break; }
            if house_fits(part, &a) { dest.extend(inv.take_id(a.id)); }
        }
        (dest.len() - before) as i32
    }
    pub fn load(&mut self, inv: &mut Inventory, max_pairs: i32) -> i32 {
        let n = min(max_pairs, Self::count(inv.stock(), Item::Fibre, HousePart::Door) / 2);
        Self::shift(inv, &mut self.feed, HousePart::Door, Item::Fibre, n * 2)
    }
    pub fn stake(&mut self, inv: &mut Inventory, p: &HousePlan, side: i32) -> bool {
        if self.marked() { return false; }
        let mut bag = inv.clone();
        let mut frame = Stock::new();
        if !Self::hardware().iter().all(|s| Self::shift(&mut bag, &mut frame, HousePart::Door, s.item, s.count) == s.count) { return false; }
        self.site = p.clone();
        self.front = side;
        self.spindle = frame;
        self.load(&mut bag, 2);
        *inv = bag;
        true
    }
    /// Turns of the spindle for the next cord.
    pub fn required(&self) -> f32 { self.feed.iter().take(2).map(|a| 2.6 * a.length).sum() }
    fn hub(&self, w: &World) -> V3 { self.base(w) + Y * self.hub_height() }
    fn hub_height(&self) -> f32 { self.spindle[0].length - 0.07 }
    /// The wheel as a shaft, the reach of its arms and the area of its vanes.
    fn wheel(&self) -> (Shaft, f32, f32) {
        let radius = 0.25 * (self.spindle[1].length + self.spindle[2].length);
        let kg = |a: &ArtifactRef| a.milligrams() as f64 * 1e-6;
        let arms: f64 = self.spindle[1..3].iter().map(|a| kg(a) * (a.length as f64).powi(2) / 12.).sum();
        let vanes: f64 = self.spindle[3..].iter().map(|v| kg(v) * (0.6 * radius as f64).powi(2)).sum();
        let area = self.spindle[3..].iter().map(|v| v.length * 0.074).sum();
        (Shaft { angle: self.angle as f64, speed: self.speed as f64, ..Shaft::new(arms + vanes) }, radius, area)
    }
    /// Torque that two stems hold against being twisted together, and what the
    /// dry bearing holds anyway.
    fn twisting(&self) -> f64 { 1.5e-4 + self.feed.iter().take(2).map(|a| 300. * (a.diameter as f64).powi(3)).sum::<f64>() }
    /// Wind drives a one-way spindle. Integrate angular travel on the same
    /// fixed steps as the meadow. An idle wheel cannot bank work for later.
    pub fn advance(w: &mut World, eye: Eye, dt: f64) {
        if !w.home.marked() || dt <= 0. { return; }
        if w.home.finding && w.home.near(w, eye) { w.home.finding = false; }
        const TICK: f64 = 1. / 120.;
        let mut t = w.meadow.clock;
        let hub = w.home.hub(w);
        let air = w.medium(hub).density;
        let h = &mut w.home;
        let height = h.hub_height();
        let (mut shaft, radius, area) = h.wheel();
        let mut load = h.twisting();
        let mut left = w.meadow.remainder + dt;
        while left >= TICK - 1.0e-9 {
            left -= TICK;
            t += TICK as f32;
            let wind = length(plant_wind(hub, t, height));
            // Vanes that already run ahead of the wind get no more push from it.
            let push = 0.5 * air * area * radius * wind * (wind - h.speed * radius / 2.2);
            let before = shaft.angle;
            shaft.turn_against(push as f64, load, TICK);
            shaft.speed = shaft.speed.max(0.);
            let travel = max(0., (shaft.angle - before) as f32);
            h.speed = shaft.speed as f32;
            h.angle = (h.angle + travel) % TAU;
            if h.feed.is_empty() { continue; }
            h.turns += travel / TAU;
            if h.turns < h.required() { continue; }
            h.turns -= h.required();
            let stems: Stock = h.feed.drain(..2).collect();
            let cord = workshop::twist(&stems);
            w.notebook.log(work::Record {
                step: work::Step { op: work::Op::Twist, target: work::Role::of(Item::Fibre), tool: work::Role::of(Item::Fibre), ..Default::default() },
                a: stems[0].id, b: stems[1].id, out: cord.id, supplies: vec![],
            });
            h.supplies.push(cord);
            load = h.twisting();
            if h.feed.is_empty() { h.turns = 0.; }
            if distance(eye.p, hub) < 4. { w.actions.sound(Cue::Twist); }
        }
    }

    pub fn aimed(&self, w: &World, eye: Eye) -> bool {
        if !self.marked() || !self.near(w, eye) { return false; }
        let d = self.hub(w) - eye.p;
        dot(d, eye.forward()) > 0. && length(cross(d, eye.forward())) < 0.38
    }
    pub fn pack_up(w: &mut World, eye: Eye) -> bool {
        if !w.home.aimed(w, eye) { return false; }
        let home = std::mem::take(&mut w.home);
        // Leave delivered materials beside the post, including any that
        // never fit in the player's hands together.
        let loose: Stock = [&home.spindle, &home.feed, &home.supplies].into_iter().flatten().cloned().collect();
        for (i, s) in stock_cost(&loose).iter().enumerate() {
            let p = home.position() + home.site.front(home.front) * (0.21 * i as f32);
            let at = up(p, w.ground(p.x, p.y));
            let id = w.survival.drop_stock(at, &workshop::of(&loose, s.item), home.site.right(home.front));
            assert!(id >= 0, "Invalid spindle stock");
        }
        w.actions.flash("Spindle dismantled. Pick up the loose pieces.");
        w.actions.sound(Cue::Drop);
        true
    }
    /// Emit the wheel and everything stacked around it into `w.moving`.
    pub fn draw(w: &mut World) {
        if !w.home.marked() { return; }
        let mut g = std::mem::take(&mut w.moving);
        w.home.emit(w, &mut g);
        w.moving = g;
    }
    fn emit(&self, w: &World, g: &mut Mesh) {
        let post = &self.spindle[0];
        let foot = self.base(w);
        let (out, right) = (up(self.site.front(self.front), 0.), up(self.site.right(self.front), 0.));
        let hub = foot + Y * self.hub_height();
        shaping::rigid(g, &post.shape, &shaping::along_ref(hub - Y * (post.length * 0.5), Y, right));
        // Each crossed arm carries a pair of opposed flax vanes.
        for k in 0..4 {
            let (sin, cos) = (self.angle + k as f32 * PI * 0.5).sin_cos();
            let d = right * cos + Y * sin;
            let tangent = cross(out, d);
            let center = hub + out * (0.035 + 0.024 * (k % 2) as f32);
            let (arm, vane) = (&self.spindle[1 + k % 2], &self.spindle[3 + k]);
            if k < 2 { shaping::rigid(g, &arm.shape, &shaping::along_ref(center, d, out)); }
            workshop::flex_mesh(g, &vane.shape, 0.037, |p| {
                let f = p.y / vane.length + 0.5;
                let r = 0.059 + (0.48 * arm.length - 0.059) * (f * PI).sin();
                let wave = (f * TAU).sin();
                center + d * r + tangent * (0.065 * wave + p.x) + out * (p.z + 0.034 * wave)
            });
        }
        let (mut coil, mut rod, mut small) = (0, 0, 0);
        for obj in self.feed.iter().chain(&self.supplies) {
            match obj.item {
                Item::Cord => {
                    workshop::binding(g, obj, &shaping::along(foot + Y * (0.16 + 0.063 * coil as f32), Y), 0.054, 0.048);
                    coil += 1;
                }
                Item::Log => {
                    let p = self.site.world(1.63 + (rod % 2) as f32 * 0.115, 0., self.front);
                    let run = self.site.front(self.front) * (0.5 * obj.length);
                    let seat = |q: V2| up(q, w.ground(q.x, q.y) + 0.05 + 0.12 * (rod / 2) as f32);
                    let (a, b) = (seat(p - run), seat(p + run));
                    shaping::rigid(g, &obj.shape, &shaping::along_ref((a + b) * 0.5, b - a, right));
                    rod += 1;
                }
                _ => {
                    let pos = foot + right * (0.16 + 0.045 * (small % 6) as f32) + out * (0.048 * (small / 6) as f32);
                    shaping::rigid(g, &obj.shape, &shaping::along_ref(pos + Y * (0.48 * obj.length), Y, right));
                    small += 1;
                }
            }
        }
    }

    /// The spindle is also usable on its own while a frame is underway.
    /// Collecting a cord removes it from the next fitting's available stock.
    pub fn tend(w: &mut World, eye: Eye) -> bool {
        if !w.home.marked() || !w.home.near(w, eye) || valid_item(w.actions.held) || w.housing.active { return false; }
        let World { home, actions, survival, .. } = w;
        let inv = &mut survival.inv;
        let n = if stock_count(&home.supplies, Item::Cord) != 0 {
            let before = home.supplies.len();
            home.supplies.retain(|obj| obj.item != Item::Cord || !inv.put(obj.clone()));
            let n = before - home.supplies.len();
            actions.flash(if n != 0 { format!("Collected {n} cord") } else { "Make room for cord".into() });
            if n != 0 { actions.sound(Cue::Pickup); }
            n as i32
        } else {
            let n = home.load(inv, 4 - home.fed());
            actions.flash(if n != 0 { format!("Loaded {n} flax") } else if home.feed.is_empty() { "Bring two flax per cord".into() } else { "Spinning cord".into() });
            if n != 0 { actions.sound(Cue::Drop); }
            n
        };
        n != 0
    }
    pub fn work(w: &mut World, eye: Eye) -> bool {
        if w.housing.active || w.actions.swing > 0. || w.actions.bow.drawing || w.tool.busy() || w.tool.load.volume() != 0 {
            w.actions.flash("Finish the current action first");
            return false;
        }
        if !w.home.marked() {
            let need = Self::shortage(&w.survival.inv);
            if !need.is_empty() { w.actions.flash(need); return false; }
            if !Actions::build_mode(w) { return false; }
            w.housing.survey = true;
            Housing::update(w, eye);
            if !w.housing.valid { w.housing.cycle(); Housing::update(w, eye); }
            return true;
        }
        if !w.home.near(w, eye) {
            w.home.finding = true;
            w.actions.flash("Return to the spindle by the gate");
            return false;
        }
        w.home.finding = false;
        if valid_item(w.actions.held) && !Actions::equip(w, Item::Count) { return false; }
        let s = w.home.next(&w.housing);
        if s.finished() { return Self::tend(w, eye); }
        let mut delivered = 0;
        for req in &s.cost {
            let need = w.home.missing(&s, req.item);
            let Some(purpose) = Self::purpose(req.item, s.part) else { continue };
            let n = crate::cutting::supply(&w.survival.inv, &purpose, need);
            match crate::cutting::missing(&w.survival.inv, &[], &[(purpose, n)]) {
                Ok(cut) if cut.cuts() => {
                    crate::cutting::work_with(w, cut, |w| {
                        delivered += Self::shift(&mut w.survival.inv, &mut w.home.supplies, s.part, req.item, n);
                        true
                    });
                }
                _ => {}
            }
        }
        {
            let World { home, survival, .. } = &mut *w;
            for req in &s.cost {
                let need = home.missing(&s, req.item);
                delivered += Self::shift(&mut survival.inv, &mut home.supplies, s.part, req.item, need);
            }
            let pairs = home.pairs(&s);
            delivered += home.load(&mut survival.inv, pairs);
        }
        let mut haul = w.actions.haul;
        haul.follow(w, eye);
        w.actions.haul = haul;
        if s.cost.iter().any(|req| w.home.missing(&s, req.item) != 0) {
            w.actions.flash(if delivered != 0 { "Supplies delivered" } else if w.home.feed.is_empty() { "Bring the missing materials" } else { "Spinning cord" });
            if delivered != 0 { w.actions.sound(Cue::Drop); }
            return delivered != 0;
        }
        let mut supplies = std::mem::take(&mut w.home.supplies);
        let site = w.home.site.clone();
        let ok = Housing::fit_delivery(w, eye, &site, s.house, s.part, s.side, &mut supplies);
        w.home.supplies = supplies;
        if ok { w.update_cover(); w.actions.sound(Cue::Build); }
        w.actions.flash(w.housing.feedback.clone());
        ok
    }
}
