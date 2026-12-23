pub use crate::world::*;
use crate::error::{fail, Res};

/// Staging for deterministic captures and integration tests. Camera cuts
/// skip travel. Each interaction still checks aim, reach, tools and capacity.
pub struct FieldRun<'a> { pub w: &'a mut World, pub eye: Eye, pub visits: i32, pub working_line: f32 }
impl<'a> FieldRun<'a> {
    pub fn new(w: &'a mut World) -> FieldRun<'a> { let eye = w.camera(0.); FieldRun { w, eye, visits: 0, working_line: 0. } }
    pub fn require(&self, ok: bool, what: &str) -> Res {
        if !ok { fail!("Field run failed at {what} ({})", self.w.actions.message); }
        Ok(())
    }
    /// A crouching player facing a sunlit natural stone. The same
    /// position is reused for each swing, even as the surface recedes.
    pub fn quarry(&self) -> Eye {
        let q = v2(7.383819, 1.499374);
        Eye::new(up(q, self.w.floor(q) + 1.13), 0.923688, -0.468389)
    }
    pub fn building_view(&self) -> Eye { Eye::new(v3(0., self.w.ground(0., 11.5) + 1.58, 11.5), 0., -0.36) }
    pub fn wait(&mut self, seconds: f32) {
        for _ in 0..(seconds * 60.).ceil() as i32 { self.w.step(self.eye, 1. / 60.); }
    }
    pub fn equip(&mut self, item: Item) -> Res {
        let ok = Actions::equip(self.w, item);
        self.require(ok, item_name(item))
    }
    pub fn craft(&mut self, item: Item, count: i32) -> Res {
        for _ in 0..count {
            let ok = Actions::craft(self.w, item);
            self.require(ok, item_name(item))?;
        }
        Ok(())
    }
    /// The player can stand at `p` without being pushed further than 2 cm.
    fn stands(&self, p: V2) -> bool { distance_squared(self.w.constrain(p, p, 0.), p) <= 0.0004 }
    /// Stand on the floor at `p` with the eyes at `height`, facing `target`.
    fn facing(&self, p: V2, height: f32, target: V3) -> Eye {
        let mut e = Eye::at(up(p, self.w.floor(p) + height));
        e.look_at(target);
        e
    }
    pub fn face_source(&mut self, item: Item, tool: Item) -> Res<i32> {
        self.equip(tool)?;
        let w = &*self.w;
        let s = &w.survival;
        let (mut best, mut nearest, mut pos) = (-1, f32::INFINITY, Eye::default());
        let armed = valid_item(tool);
        for (id, node) in s.nodes.iter().enumerate() {
            let id = id as i32;
            if !s.active(id) || node.item() != item || node.tool != tool { continue; }
            let score = distance_squared(s.focus(id), self.eye.p);
            if score >= nearest { continue; }
            for b in if armed { 0 } else { -1 }..16 {
                let mut e;
                if b < 0 { e = s.approach(w, id); } else {
                    let q = node.p.xz() + radial(b as f32 * PI / 8.).xz() * if armed { 0.69 } else { 1.4 };
                    if q.x.abs() > 17.7 || q.y < -1.5 || q.y > 21.9 { continue; }
                    e = self.facing(q, if armed { 1.13 } else { 1.58 }, s.focus(id));
                }
                if w.housing.door_near(e) || Actions::resource(w, e) != id || !self.stands(e.p.xz()) { continue; }
                if armed && !node.objects.iter().any(|object| {
                    e.look_at(forage::resting_frame(node, object, V2::ZERO).origin + Y * 0.015);
                    let h = self.forecast(e);
                    if h.surface != Impact::Source || h.source != id { return false; }
                    let load = EdgeContact::new(&w.actions.edge, &h, tool);
                    load.pressure > 1.3e6 && s.contact(id, h.face).object.is_some_and(|o| load.normal > o.grams as f32 * 0.006)
                }) { continue; }
                pos = e;
                nearest = score;
                best = id;
                break;
            }
        }
        self.require(best >= 0, &format!("find {}", item_name(item)))?;
        self.eye = pos;
        Ok(best)
    }
    pub fn collect(&mut self, item: Item, total: i32, tool: Item) -> Res {
        while !self.w.survival.inv.has(item, total) {
            let old = self.w.survival.inv.count(item);
            self.face_source(item, tool)?;
            if valid_item(tool) {
                self.swing("swing")?;
                self.wait(0.57);
            } else {
                let ok = Actions::interact(self.w, self.eye);
                self.require(ok, "gather")?;
            }
            self.require(self.w.survival.inv.count(item) > old, &format!("collect {}", item_name(item)))?;
            self.visits += 1;
        }
        Ok(())
    }
    pub fn start(&mut self) -> Res {
        for id in 0..3 {
            self.eye.look_at(self.w.survival.focus(id));
            self.require(Actions::resource(self.w, self.eye) == id, &format!("look at starter material {id}"))?;
            let ok = Actions::interact(self.w, self.eye);
            self.require(ok, "starter pickup")?;
            self.visits += 1;
        }
        Ok(())
    }
    pub fn first_tools(&mut self) -> Res {
        use Item::*;
        self.start()?;
        for (item, count) in [(Stone, 1), (Cord, 4), (Axe, 1), (Bow, 1), (Arrow, 1)] { self.craft(item, count)?; }
        Ok(())
    }
    pub fn backpack(&mut self) -> Res {
        use Item::*;
        for (item, total) in [(Stick, 6), (Stone, 3), (Fibre, 18)] { self.collect(item, total, Count)?; }
        for (item, count) in [(Cord, 6), (Pack, 1), (Stone, 2), (Pick, 1), (Spade, 1)] { self.craft(item, count)?; }
        Ok(())
    }
    pub fn stone(&mut self) -> Res { self.collect(Item::Stone, 4, Item::Pick) }
    pub fn supply(&mut self, part: HousePart) -> Res {
        for s in house_cost(part) {
            let missing = s.count - self.w.survival.inv.count(s.item);
            if s.item == Item::Cord && missing > 0 {
                self.collect(Item::Fibre, missing * 2, Item::Count)?;
                self.craft(Item::Cord, missing)?;
            }
        }
        for s in house_cost(part) { self.collect(s.item, s.count, Item::Count)?; }
        Ok(())
    }
    fn begin_building(&mut self) -> Res {
        self.eye = self.building_view();
        if !self.w.housing.active {
            let ok = Actions::build_mode(self.w);
            self.require(ok, "build mode")?;
        }
        Ok(())
    }
    pub fn fit(&mut self) -> Res {
        self.supply(self.w.housing.selected())?;
        self.begin_building()?;
        let ok = Actions::build(self.w, self.eye, false);
        self.require(ok, "place")?;
        self.w.step(self.eye, 1. / 60.);
        Ok(())
    }
    pub fn house(&mut self, count: i32) -> Res {
        for _ in 0..count {
            self.begin_building()?;
            Housing::update(self.w, self.eye);
            self.fit()?;
        }
        if count == 6 { self.require(self.w.housing.sheltered(v2(0., 8.)), "finished shelter")?; }
        Ok(())
    }
    pub fn wood_view(&self, id: i32, limb: i32, s: f32) -> Option<Eye> {
        let w = &*self.w;
        let body = &w.forest.wood[id as usize];
        if !body.resting { return None; }
        let seg = &body.shape.limbs[limb as usize];
        let (a, b) = (body.pose.point(seg.a), body.pose.point(seg.b));
        let q = blend(a, b, s);
        let direction = (b.z - a.z).atan2(b.x - a.x);
        for d in [1.24f32, 0.82, 1.74] {
            for k in 0..12 {
                let p = q.xz() + radial(direction + PI * (0.5 + k as f32 / 6.)).xz() * d;
                if p.x.abs() > 17.92 || p.y < -1.63 || p.y > 21.91 || !self.stands(p) { continue; }
                let test = self.facing(p, 1.58, q);
                if w.housing.door_near(test) || Storage::target(w, test) >= 0 || Actions::embedded(w, test) >= 0 { continue; }
                let hit = Actions::downed(w, test);
                if hit.body == id && hit.plane.limb == limb && hit.plane.valid() && (hit.plane.along - s).abs() * distance(a, b) <= 0.17 {
                    return Some(test);
                }
            }
        }
        None
    }
    pub fn body_of(&self, tree: u64, trunk: bool) -> i32 {
        self.w.forest.wood.iter().position(|b| b.shape.tree_id == tree && treeparts::measure(&b.shape).trunk == trunk).map_or(-1, |i| i as i32)
    }
    /// Kneel alongside the actual fallen trunk. Look for a reachable face
    /// near the working line as subsequent blows expose new surfaces.
    pub fn aim_section(&mut self, index: i32, length: f32, pass: i32) -> bool {
        let body = &self.w.forest.wood[index as usize];
        let stem = &body.shape.limbs[0];
        let (a, b) = (body.pose.point(stem.a), body.pose.point(stem.b));
        let axis = unit(b - a);
        let q = a + axis * min(length, distance(a, b) * 0.86);
        let angle = axis.z.atan2(axis.x) + PI * (0.5 + (pass / 3 % 2) as f32);
        let (mut best, mut eye) = (-1f32, self.eye);
        // Crouch or straighten if the usual stance cannot reach the last fibres.
        for height in [1.13, 1.36, 0.92] {
            if best > 0. { break; }
            for k in 0..30 {
                let j = (k / 2 + pass * 3) % 15;
                let orient = angle + PI * (k % 2) as f32 + 0.145 * (j % 5 - 2) as f32;
                let p = q.xz() + radial(orient).xz() * (0.40 + 0.17 * (j / 5) as f32);
                if !self.stands(p) { continue; }
                let test = self.facing(p, height, q + axis * ((pass % 3 - 1) as f32 * 0.014));
                let hit = self.forecast(test);
                if hit.body != index || wood::selected_limb(&body.shape, hit.face) != 0 { continue; }
                let error = dot(hit.point - q, axis).abs();
                let score = hit.energy / (1. + error * 23.);
                if error > 0.115 || hit.energy < 1. || score < best { continue; }
                eye = test;
                best = score;
                if best > 21. { break; }
            }
        }
        self.eye = eye;
        best > 0.
    }
    pub fn face_section(&mut self, tree: i32, length: f32) -> Res<i32> {
        self.equip(Item::Axe)?;
        let index = self.body_of(self.w.forest.trees[tree as usize].shape.tree_id, true);
        self.require(index >= 0, "locate the fallen tree")?;
        let first = &self.w.forest.wood[index as usize].shape.limbs[0];
        let total = distance(first.a, first.b);
        for offset in [0f32, -0.10, 0.10, -0.21, 0.22, -0.31, 0.41] {
            self.working_line = clamp(length + offset, 0.77, 0.88 * total);
            if self.aim_section(index, self.working_line, 0) { return Ok(index); }
        }
        fail!("Cannot reach the trunk between the forks")
    }
    pub fn section(&mut self, tree: i32, length: f32) -> Res<i32> {
        let index = self.face_section(tree, length)?;
        let i = index as usize;
        let original = self.w.forest.wood[i].id;
        for pass in 0..35 {
            if self.w.forest.wood[i].id != original { break; }
            let ok = self.aim_section(index, self.working_line, pass);
            self.require(ok, "reach lower fibres")?;
            self.chop()?;
            self.step_until(600, |w| w.forest.wood[i].resting);
        }
        self.require(self.w.forest.wood[i].id != original, "remaining fibres parted")?;
        self.step_until(850, |w| w.forest.wood[i].resting);
        self.require(self.w.forest.wood[i].resting, "section rests")?;
        Ok(index)
    }
    fn step_until(&mut self, frames: i32, done: impl Fn(&World) -> bool) {
        for _ in 0..frames {
            if done(self.w) { break; }
            self.w.step(self.eye, 1. / 60.);
        }
    }
    pub fn take_wood(&mut self, index: i32) -> Res<ArtifactRef> {
        let id = self.w.forest.wood[index as usize].id;
        let view = [0.44f32, 0.28, 0.57, 0.16, 0.79].into_iter().find_map(|s| self.wood_view(index, 0, s));
        self.eye = view.unwrap_or(self.eye);
        self.require(view.is_some(), "get a grip on the wood")?;
        let ok = Actions::interact(self.w, self.eye);
        self.require(ok, "lift section")?;
        let part = self.w.survival.inv.find_id(id);
        self.require(part.is_some(), "same section in hand")?;
        self.visits += 1;
        Ok(part.unwrap())
    }
    pub fn gather_brush(&mut self) -> Res {
        self.equip(Item::Count)?;
        let (mut nearest, mut index) = (f32::INFINITY, -1);
        let inv = &self.w.survival.inv;
        for (j, body) in self.w.forest.wood.iter().enumerate() {
            let root = &body.shape.limbs[0];
            if !body.resting || root.role == TreeRole::Trunk { continue; }
            let d = distance_squared(body.pose.point(root.a), self.eye.p);
            if d >= nearest || body.grams > inv.capacity() - inv.grams() { continue; }
            let Some(obj) = body.record.clone().or_else(|| treeparts::to_artifact(&body.shape, body.id)) else { continue };
            if !Housing::fits_brush(&obj) || !inv.can_put(&obj) { continue; }
            if self.wood_view(j as i32, 0, 0.44).is_none() && self.wood_view(j as i32, 0, 0.28).is_none() { continue; }
            index = j as i32;
            nearest = d;
        }
        self.require(index >= 0, "find a leafy branch")?;
        let a = self.take_wood(index)?;
        self.require(Housing::fits_brush(&a), "brushy fork")
    }
    pub fn lace(&mut self) -> Res<bool> {
        self.require(!self.w.housing.houses.is_empty(), "shelter frame")?;
        let p = &self.w.housing.houses[0].plan;
        let Some(slot) = [3, 2, 4, 1, 5].into_iter().find(|&s| p.courses(s) < Housing::max_courses(p.part_at(s))) else { return Ok(false) };
        if !self.w.survival.inv.has(Item::Cord, 1) {
            self.collect(Item::Fibre, 2, Item::Count)?;
            self.craft(Item::Cord, 1)?;
        }
        self.gather_brush()?;
        self.gather_brush()?;
        self.eye = self.building_view();
        let ok = Housing::clad(self.w, self.eye, slot);
        self.require(ok, &format!("lash the boughs {}", self.w.housing.feedback))?;
        self.w.step(self.eye, 1. / 60.);
        Ok(true)
    }
    pub fn cladding(&mut self) -> Res { while self.lace()? {} Ok(()) }
    /// Rehearse the identical fixed-step edge sweep used by the hand.
    /// This is a camera operator looking for a good physical strike.
    pub fn forecast(&self, at: Eye) -> WoodImpact {
        let phase = |j: i32| (0.0001 + j as f32 / 120.) / Actions::PERIOD;
        (0..36).map(|j| Actions::contact_at(self.w, at, phase(j), phase(j + 1), None)).find(|h| h.valid()).unwrap_or_default()
    }
    pub fn cut_site(t: &Tree) -> V3 {
        let l = &t.shape.limbs[0];
        blend(l.a, l.b, saturate((t.base.y + 1.28 - l.a.y) / (l.b.y - l.a.y)))
    }
    /// Level the swing so that its arc meets `target`.
    fn swinging(&self, p: V2, target: V3) -> Eye {
        let mut e = self.facing(p, 1.58, target);
        e.pitch = clamp((target.y - e.p.y) / 0.753, -0.62, 0.6).asin();
        e
    }
    pub fn aim_blow(&mut self, id: i32, n: i32) -> bool {
        let t = &self.w.forest.trees[id as usize];
        if t.falling() || t.cut.felled { return false; }
        let site = Self::cut_site(t);
        for k in 0..24 {
            let offset = if k % 2 != 0 { (k + 1) / 2 } else { -k / 2 };
            let angle = PI * 0.5 + (n % 5 - 2) as f32 * 0.34 + (n / 5) as f32 * PI + 0.217 * offset as f32;
            let p = site.xz() + radial(angle).xz() * if k >= 12 { 0.81 } else if self.w.scene == 2 { 0.881 } else { 0.788 };
            if !self.stands(p) { continue; }
            let test = self.swinging(p, site);
            let hit = self.forecast(test);
            if hit.tree != id || hit.energy < 1. || wood::selected_limb(&t.shape, hit.face) != 0 { continue; }
            self.eye = test;
            return true;
        }
        false
    }
    pub fn aim_post(&mut self, a: &ArtifactRef, target: V3, pass: i32) -> bool {
        let (mut best, mut eye) = (0f32, self.eye);
        for trial in 0..4 * 36 {
            let reach = [0.79f32, 0.86, 0.74, 0.65][trial / 36];
            let angle = PI * 0.5 + (pass % 5 - 2) as f32 * 0.32 + TAU * (trial % 36) as f32 / 36.;
            let p = target.xz() + radial(angle).xz() * reach;
            if !self.stands(p) { continue; }
            let e = self.swinging(p, target);
            let hit = self.forecast(e);
            if hit.surface != Impact::House || hit.energy < 1. { continue; }
            let Some(member) = self.w.housing.member_at(hit.face) else { continue };
            if member.id != a.id { continue; }
            let limb = wood::selected_limb(&a.shape, hit.face - member.first);
            let score = hit.energy / (1. + distance(hit.point, target) * 33.);
            if limb < 0 || !HouseFailure::shaft(&a.shape, limb) || score <= best { continue; }
            best = score;
            eye = e;
            if score > 8.5 { break; }
        }
        self.eye = eye;
        best > 0.
    }
    fn swing(&mut self, what: &str) -> Res {
        let ok = Actions::use_(self.w, self.eye);
        self.require(ok, what)?;
        Actions::release_use(self.w, self.eye);
        Ok(())
    }
    pub fn chop(&mut self) -> Res {
        self.swing("swing axe")?;
        self.wait(0.54);
        Ok(())
    }
    fn severed(&self, id: i32) -> bool { let t = &self.w.forest.trees[id as usize]; t.falling() || t.cut.felled }
    pub fn weaken(&mut self, id: i32, first_pass: i32) -> Res {
        for trial in 0..55 {
            if self.severed(id) { break; }
            let ok = self.aim_blow(id, first_pass + trial);
            self.require(ok, "edge reach")?;
            self.chop()?;
        }
        self.require(self.severed(id), "sever trunk")
    }
    pub fn settle(&mut self, tree: i32) -> Res {
        self.step_until(950, |w| !w.forest.trees[tree as usize].falling());
        self.require(self.w.forest.trees[tree as usize].cut.felled, "grounded tree")
    }
    pub fn fell(&mut self, footing: bool) -> Res<i32> {
        self.eye = self.w.camera(0.);
        let id = self.face_tree(footing)?;
        self.weaken(id, 0)?;
        self.settle(id)?;
        Ok(id)
    }
    pub fn fallen_view(&self, tree: i32, t: f32) -> Eye {
        let root = &self.w.forest.trees[tree as usize];
        let d = root.cut.direction;
        let mut look = root.pivot() + d * (0.38 * root.height);
        look.y = self.w.ground(look.x, look.z) + 0.78;
        let angle = blend(-0.74f32, 0.45, smooth(0., 1., t));
        let mut at = look + (d * angle.sin() - cross(d, Y) * angle.cos()) * (root.height * 0.796);
        at.y = max(look.y + 0.88, self.w.ground(at.x, at.z) + 1.82) + 0.91;
        let mut e = Eye { p: at, yaw: 0., pitch: 0., fov: 51. };
        e.look_at(look);
        e
    }
    /// The crown of `t` straddles the trunk of a neighbour, which could hold
    /// the cut tree upright.
    fn tangled(&self, t: &Tree) -> bool {
        let axis = |l: &TreeLimb| TimberAxis { a: l.a, b: l.b, start: l.r0, end: l.r1, limb: -1 };
        self.w.forest.trees.iter().any(|other| !std::ptr::eq(other, t)
            && distance_squared(other.base.xz(), t.base.xz()) < sq(t.height + other.radius)
            && other.shape.limbs.iter().filter(|l| l.role == TreeRole::Trunk).map(axis).any(|a|
                t.shape.limbs.iter().filter(|l| l.role != TreeRole::Foliage && l.role != TreeRole::Root).map(axis).any(|b| {
                    let st = TimberNeighbor::closest(&a, &b);
                    distance_squared(a.at(st.x), b.at(st.y)) < sq(a.radius(st.x) + b.radius(st.y))
                })))
    }
    pub fn face_tree(&mut self, footing: bool) -> Res<i32> {
        self.equip(Item::Axe)?;
        let (mut best, mut nearest) = (-1, f32::INFINITY);
        for (i, t) in self.w.forest.trees.iter().enumerate() {
            if t.cut.changed || t.shape.limbs.is_empty() { continue; }
            let root = &t.shape.limbs[0];
            if root.role != TreeRole::Trunk || root.b.y - t.base.y < 2.20 { continue; }
            let r = blend(root.r0, root.r1, treeparts::projection(root, Self::cut_site(t)));
            if r < 0.092 || r > if footing { 0.174 } else { 0.169 } { continue; }
            let clearing = distance(t.base.xz(), v2(0., 8.));
            if footing && clearing < 4.7 { continue; }
            if t.base.x.abs() > 15.9 || t.base.z < 0.5 || t.base.z > 19.5 { continue; }
            // Choose a crown with room to fall. Prefer the far side of
            // the clearing when collecting footings.
            let mut d = distance_squared(t.base, self.eye.p);
            // A footing has to be carried away. Prefer a slimmer trunk
            // when the nearer tree would leave a heavy, tangled crown.
            if footing { d += 750. * r; }
            if footing && clearing < 6.7 { d += 1000.; }
            if d >= nearest || self.tangled(t) { continue; }
            best = i as i32;
            nearest = d;
        }
        self.require(best >= 0, "upright tree")?;
        let ok = self.aim_blow(best, 0);
        self.require(ok, "reach bark")?;
        Ok(best)
    }
}
