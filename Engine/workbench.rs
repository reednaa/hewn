pub use crate::work_session::*;
pub mod work {
    use super::*;
    pub use crate::work_session::work::*;
    use crate::world::shaping::{combined, inverse_point, rigid};
    use std::{cell::RefCell, collections::{BTreeMap, BTreeSet}, rc::Rc, sync::Arc};
    #[derive(Clone, Copy, Debug)]
    pub struct Ingredient { pub kind: Item, pub id: u64 }
    #[derive(Clone)]
    pub struct Bench {
        pub open: bool, pub following: bool, pub show_result: bool,
        /// Shared with the recipe files and the session.
        pub book: Option<Rc<RefCell<Book>>>,
        pub key: String, pub filter: String, pub status: String, pub guide_title: String,
        pub visible: Vec<String>,
        pub draft: Design,
        /// Add step records the current operation immediately. Save should only
        /// append another step if the player changed it after the last addition.
        pub recorded: bool,
        pub previous: Step,
        pub cursor: Step,
        pub a: u64, pub b: u64,
        pub orbit: V3, pub zoom: f32,
        pub preview: Option<ArtifactRef>,
        pub view: shaping::Frame,
        pub frame: shaping::Extents,
        pub scale: f32,
        pub detail: String,
        pub motion: i32,
        pub inputs: Vec<Ingredient>,
        /// Identity of the last preview, so that thumbnails are redrawn.
        stamp: u64,
    }
    impl Default for Bench {
        fn default() -> Self {
            Bench { open: false, following: false, show_result: false, book: None, key: String::new(), filter: String::new(), status: String::new(),
                guide_title: String::new(), visible: Vec::new(), draft: Design::default(), recorded: false, previous: Step::default(),
                cursor: Step::default(), a: 0, b: 0, orbit: V3::ZERO, zoom: 1., preview: None, view: Default::default(), frame: Default::default(),
                scale: 1., detail: String::new(), motion: 1, inputs: Vec::new(), stamp: 0 }
        }
    }
    fn id_of(a: Option<ArtifactRef>) -> u64 { a.map_or(0, |a| a.id) }
    fn role(kind: Item) -> Role { Role { kind, ..Default::default() } }
    impl Bench {
        pub const MODES: [&'static str; 6] = ["", "Swing", "Thrust", "Scrape", "Scoop", "Draw"];
        pub const X: f32 = 489.; pub const Y: f32 = 257.; pub const WIDTH: f32 = 384.; pub const HEIGHT: f32 = 225.;
        pub const ROWS: i32 = 8;
        pub fn already_added(&self) -> bool { self.recorded && !self.draft.steps.is_empty() && self.cursor == self.previous }
        pub fn proposal(&self) -> Design {
            let mut d = self.draft.clone();
            if !self.already_added() { d.steps.push(self.cursor.clone()); }
            d
        }
        pub fn grouped(&self) -> bool { matches!(self.cursor.op, Op::Guide | Op::Basket) }
        pub fn multi_pass(&self) -> bool { self.following && matches!(self.cursor.op, Op::Scrape | Op::Grind) }
        pub fn gather(&mut self, inv: &Inventory) {
            self.inputs.clear();
            if !self.grouped() { return; }
            let kind = self.cursor.target.kind;
            let basket = self.cursor.op == Op::Basket;
            let parts = if basket { Stock::new() } else { inv.ingredients(kind, false) };
            let cost = if basket { Storage::cost().clone() } else { recipe_for(kind).map_or(Cost::new(), |r| r.inputs.to_vec()) };
            for s in cost {
                let group = if parts.is_empty() { inv.of(s.item) } else { workshop::of(&parts, s.item) };
                self.inputs.extend((0..s.count as usize).map(|i| Ingredient { kind: s.item, id: group.get(i).map_or(0, |a| a.id) }));
            }
        }
        pub fn chosen(&self, inv: &Inventory) -> Vec<Option<ArtifactRef>> { self.inputs.iter().map(|part| inv.find_id(part.id)).collect() }
        pub fn seat_head(&mut self, inv: &Inventory) {
            if self.cursor.op != Op::Bind || (self.following && self.key != "field.hatchet@1") { return; }
            let (Some(handle), Some(head)) = (inv.find_id(self.a), inv.find_id(self.b)) else { return };
            if handle.item != Item::Stick || head.item != Item::Stone { return; }
            // Start with coincident contact points on the two actual skins.
            // The player can still slide, rotate or reverse the head.
            let mount = rotation(self.cursor.angles, V3::ZERO);
            let pin = nearest(&handle, Y * (handle.length * 0.37) + X * (handle.diameter * 0.66));
            let seat = nearest(&head, inverse_point(&mount, -X * head.length));
            self.cursor.at = pin - mount.direction(seat);
            self.cursor.grip = -Y * handle.length * 0.37;
        }
        fn refuse(&mut self, why: impl Into<String>) -> bool { self.status = why.into(); false }
        /// `stand_in` is used when `object` is None. Pass `Item::Count` for none.
        pub fn assign(&mut self, w: &mut World, index: i32, object: Option<ArtifactRef>, stand_in: Item) -> bool {
            if self.show_result { return self.refuse("Choose the next action first"); }
            if self.grouped() {
                let slot = usize::try_from(index).ok().filter(|&i| self.inputs.get(i).is_some_and(|s| object.as_ref().is_some_and(|o| o.item == s.kind)));
                let (Some(slot), Some(object)) = (slot, object) else { return self.refuse("Match the material shown in the slot") };
                if let Some(other) = self.inputs.iter().position(|part| part.id == object.id) {
                    let id = self.inputs[slot].id;
                    self.inputs[other].id = id;
                    self.inputs[slot].id = object.id;
                } else {
                    self.inputs[slot].id = object.id;
                    self.status = "Material replaced".into();
                }
                return true;
            }
            let paired = self.cursor.needs_tool();
            if index < 0 || index > paired as i32 { return false; }
            let second = index == 1;
            if let Some(object) = object {
                if paired && object.id == if second { self.a } else { self.b } { return self.refuse("Use two different pieces"); }
                if self.following {
                    let wanted = if second { &self.cursor.tool } else { &self.cursor.target };
                    let job = &mut w.notebook.job;
                    if !job.choose(&w.survival.inv, wanted, object.id, 0).is_some_and(|c| Arc::ptr_eq(&c, &object)) {
                        let why = if wanted.from >= 0 { "This slot uses an earlier result".to_string() }
                            else if wanted.sharp { "Choose a matching sharp edge".into() } else { format!("Choose a fitting {}", item_name(wanted.kind)) };
                        return self.refuse(why);
                    }
                    *(if second { &mut job.tool } else { &mut job.target }) = object.id;
                } else {
                    *self.role_mut(second) = Role { substance: Role::matches(&object), ..role(object.item) };
                }
                *(if second { &mut self.b } else { &mut self.a }) = object.id;
                self.seat_head(&w.survival.inv);
            } else {
                if self.following || !valid_item(stand_in) { return self.refuse("Use real materials when following a recipe"); }
                *self.role_mut(second) = role(stand_in);
                self.placeholder(second, 0);
            }
            self.status.clear();
            true
        }
        fn role_mut(&mut self, second: bool) -> &mut Role { if second { &mut self.cursor.tool } else { &mut self.cursor.target } }
        pub fn operation(&mut self, w: &mut World, op: Op) {
            if self.following { self.following = false; w.notebook.job = Job::default(); }
            let inv = &w.survival.inv;
            let job = &w.notebook.job;
            let (first, second) = (inv.find_id(self.a), inv.find_id(self.b));
            self.inputs.clear();
            self.show_result = false;
            self.status.clear();
            let mut s = Step { op, target: self.cursor.target, tool: self.cursor.tool, ..Default::default() };
            for (role_, held) in [(&mut s.target, &first), (&mut s.tool, &second)] {
                if let Some(held) = held.as_ref().filter(|h| h.item != role_.kind) { *role_ = role(held.item); }
                if role_.from >= self.draft.steps.len() as i32 { role_.from = -1; }
            }
            match op {
                Op::Strike => { s.at.x = 0.19; s.effort = 24.; }
                Op::Scrape | Op::Grind => { s.at = Y * 0.45; s.angles.z = 0.29; s.effort = 18.; }
                Op::Bind => { s.at = Y * first.as_ref().map_or(0.24, |a| 0.37 * a.length); s.angles.z = -PI * 0.5; }
                Op::Weave => s.at = X * 0.32,
                Op::Place => s.side = 1,
                _ => {}
            }
            if matches!(op, Op::Twist | Op::String | Op::Weave) {
                let kind = if op == Op::Twist { Item::Fibre } else { Item::Stick };
                s.target = role(kind);
                s.tool = role(kind);
                if first.is_none_or(|a| a.item != kind) { self.a = 0; }
                if second.is_none_or(|b| b.item != kind) { self.b = 0; }
            }
            if !s.needs_tool() { self.b = 0; s.tool = Role::default(); }
            if self.a == 0 && s.target.from < 0 && s.target.length == 0. { self.a = id_of(job.choose(inv, &s.target, 0, self.b)); }
            if s.needs_tool() && self.b == 0 && s.tool.from < 0 && s.tool.length == 0. { self.b = id_of(job.choose(inv, &s.tool, 0, self.a)); }
            if let Some(obj) = inv.find_id(self.a) { s.target.substance = Role::matches(&obj); }
            if let Some(obj) = inv.find_id(self.b) { s.tool.substance = Role::matches(&obj); }
            self.cursor = s;
            self.seat_head(inv);
        }
        pub fn fresh(&mut self, w: &mut World, object: Option<ArtifactRef>) {
            self.draft = Design::default();
            self.recorded = false;
            self.following = false;
            w.notebook.job = Job::default();
            self.cursor = Step::default();
            let kind = object.as_ref().map_or(Item::Stone, |a| a.item);
            self.a = id_of(object);
            self.b = 0;
            self.zoom = 1.;
            self.orbit = V3::ZERO;
            self.open = true;
            self.operation(w, match kind { Item::Fibre => Op::Twist, Item::Stick => Op::Scrape, Item::Log => Op::Place, Item::Assembly => Op::Unbind, _ => Op::Strike });
            self.refresh(w);
        }
        pub fn list(&mut self) {
            self.visible.clear();
            let Some(book) = &self.book else { return };
            let filter = self.filter.to_ascii_lowercase();
            // Keep the two-stone introduction and its follow-ups together.
            const FIRST: [&str; 4] = ["field.Stone@1", "field.stake@1", "field.Cord@1", "field.hatchet@1"];
            self.visible.extend(book.borrow().entries.iter().filter(|(k, d)| *k != "field.Axe@1" && *k != "field.Pick@1"
                && format!("{} {} {} {}", d.name, d.author, d.collection, d.description).to_ascii_lowercase().contains(&filter)).map(|(k, _)| k.clone()));
            self.visible.sort_by_key(|k| FIRST.iter().position(|f| f == k).unwrap_or(FIRST.len()));
            if !self.visible.contains(&self.key) { self.key = self.visible.first().cloned().unwrap_or_default(); }
        }
        pub fn current(&self) -> i32 { self.visible.iter().position(|k| *k == self.key).unwrap_or(self.visible.len()) as i32 }
        pub fn first(&self) -> i32 { self.current() / Self::ROWS * Self::ROWS }
        pub fn browse(&mut self, delta: i32) {
            let count = self.visible.len() as i32;
            if count > 0 { self.key = self.visible[(self.current() + delta).rem_euclid(count) as usize].clone(); }
        }
        pub fn stage(&mut self, w: &mut World) {
            self.show_result = false;
            let j = &w.notebook.job;
            self.following = j.active();
            if !self.following { return; }
            self.cursor = j.steps[j.done.len()].clone();
            let inv = &w.survival.inv;
            self.gather(inv);
            self.a = 0;
            self.b = 0;
            if self.grouped() { return; }
            self.a = id_of(j.choose(inv, &self.cursor.target, j.target, 0));
            if self.cursor.needs_tool() { self.b = id_of(j.choose(inv, &self.cursor.tool, j.tool, self.a)); }
            self.seat_head(inv);
        }
        pub fn show(&mut self, w: &mut World, selected: Option<ArtifactRef>) {
            self.open = true;
            self.list();
            let inv = &w.survival.inv;
            let lost = |id: u64| inv.find_id(id).is_none();
            if w.notebook.job.active() {
                if self.following && self.grouped() {
                    if self.inputs.iter().any(|part| lost(part.id)) { self.gather(inv); }
                } else if !self.following || lost(self.a) || (self.cursor.needs_tool() && lost(self.b)) { self.stage(w); }
            } else if !self.following && (selected.is_some() || lost(self.a)) {
                let t = selected.or_else(|| inv.find(Item::Stone)).or_else(|| inv.stock().first().cloned());
                self.cursor.target = role(t.as_ref().map_or(Item::Stone, |a| a.item));
                self.a = id_of(t);
                self.b = id_of(w.notebook.job.choose(inv, &self.cursor.tool, 0, self.a));
            }
            self.refresh(w);
        }
        pub fn select(&mut self, w: &mut World, second: bool, delta: i32) {
            if self.show_result { let a = w.survival.inv.find_id(self.a); self.fresh(w, a); }
            if self.grouped() { self.status = "Drag a material into a matching slot".into(); return; }
            let inv = &w.survival.inv;
            let mut options = inv.stock().clone();
            options.extend(inv.hauled());
            let id = if second { self.b } else { self.a };
            let count = options.len() as i32;
            let start = options.iter().position(|a| a.id == id).map_or(if delta > 0 { -1 } else { 0 }, |i| i as i32);
            for step in 1..=count {
                let obj = options[(start + delta * step).rem_euclid(count) as usize].clone();
                if self.assign(w, second as i32, Some(obj), Item::Count) { break; }
            }
        }
        pub fn placeholder(&mut self, second: bool, delta: i32) {
            *(if second { &mut self.b } else { &mut self.a }) = 0;
            let r = self.role_mut(second);
            let kind = Item::from_index((r.kind as i32 + delta).rem_euclid(ITEM_COUNT as i32) as u32).unwrap();
            let (length, diameter) = match kind { Item::Log => (3., 0.085), Item::Stone => (0.11, 0.065), _ => (0.65, 0.034) };
            *r = Role { length, diameter, ..role(kind) };
        }
        pub fn mock(r: &Role) -> ArtifactRef {
            let stone = r.kind == Item::Stone;
            let measure = |want: f32, usual: f32| if want > 0. { want } else { usual };
            let mut m = Artifact { item: r.kind, length: measure(r.length, if stone { 0.12 } else { 0.65 }),
                diameter: measure(r.diameter, if stone { 0.076 } else { 0.04 }), ..Default::default() };
            let (d, l) = (m.diameter, m.length);
            if stone { m.shape.stone(&mut RNG::new(817), V3::ZERO, v3(d, l, d) * 0.5, 0x799fae); }
            else { m.shape.rod(-Y * l * 0.5, Y * l * 0.5, d * 0.5, d * 0.4, 8, 0x648f91, HANDLE); }
            Arc::new(m)
        }
        /// The workpiece with its assembly, guide lines and estimated effect.
        fn model(&self, w: &World, input: &ArtifactRef, u: Option<&ArtifactRef>) -> Mesh {
            let cursor = &self.cursor;
            let mut model = Mesh::default();
            let home = shaping::Frame::default();
            let mark = |m: &mut Mesh| m.cuboid(cursor.grip, X * 0.008, Y * 0.008, Z * 0.008, 0xa8ffcf, HANDLE);
            let tool = || u.cloned().unwrap_or_else(|| Self::mock(&cursor.tool));
            if !self.show_result && cursor.placed() {
                let j = &w.notebook.job;
                let rows = if self.following { &j.steps } else { &self.draft.steps };
                for (i, step) in rows.iter().enumerate() {
                    if !step.placed() || (self.following && i == j.done.len()) { continue; }
                    let installed = if self.following && i < j.done.len() { w.housing.structure.index(j.done[i]) } else { -1 };
                    if installed >= 0 {
                        let actual = &w.housing.structure.nodes[installed as usize];
                        let mut pose = actual.pose;
                        pose.origin -= j.site;
                        rigid(&mut model, &actual.article().shape, &pose);
                    } else { rigid(&mut model, &Self::mock(&step.target).shape, &rotation(step.angles, step.at)); }
                }
                rigid(&mut model, &input.shape, &rotation(cursor.angles, cursor.at));
                return model;
            }
            rigid(&mut model, &input.shape, &home);
            if !self.show_result {
                match cursor.op {
                    Op::Twist => { let strand = tool(); rigid(&mut model, &strand.shape, &rotation(V3::ZERO, X * (input.diameter + strand.diameter))); }
                    Op::Bind => rigid(&mut model, &tool().shape, &rotation(cursor.angles, cursor.at)),
                    Op::Weave => {
                        let rail = tool();
                        rigid(&mut model, &rail.shape, &rotation(V3::ZERO, X * cursor.at.x));
                        let height = 0.83 * min(input.length, rail.length);
                        for i in 0..cursor.strands {
                            let p = Y * (height * ((i as f32 + 0.5) / cursor.strands as f32 - 0.5));
                            if cursor.at.x.abs() > 0.001 { model.rod(p, p + X * cursor.at.x, 0.004, 0.004, 5, 0xd8b464, HANDLE); }
                        }
                    }
                    Op::String => { let limb = tool(); rigid(&mut model, &limb.shape, &shaping::along(-Y * (0.5 * (limb.length + input.length) - 0.105), -Y)); }
                    op if op <= Op::Grind && w.actions.estimates => self.estimate(&mut model, input, u),
                    _ => {}
                }
            }
            if (!self.show_result && cursor.op == Op::Bind) || length_squared(cursor.grip) > 0. { mark(&mut model); }
            model
        }
        fn estimate(&self, model: &mut Mesh, input: &ArtifactRef, tool: Option<&ArtifactRef>) {
            let cursor = &self.cursor;
            if input.matter.iron != 0 {
                Forging::new(input, tool.map(|t| &**t), cursor).draw(model, input);
                let glow = smooth(540., 1200., input.matter.temperature);
                for v in &mut model.v { if v.attrs & 255 == STEEL { v.albedo = mix_color(v.albedo, 0xff792c, glow); } }
                return;
            }
            let n = rotation(cursor.angles, V3::ZERO).x;
            let d = cut_offset(input, cursor, n);
            let method = if cursor.op == Op::Scrape { shaping::Method::Scrape } else { shaping::Method::Strike };
            let r = clamp(input.diameter * 0.007, 0.00022, 0.0016);
            for seam in shaping::fracture(input, &input.shape, n, d, method).seams { model.rod(seam.p, seam.q, r, r, 5, 0xffffff, CONTACT_LINE); }
            let offset = min(input.diameter * 0.16, 0.002 * cursor.effort.sqrt());
            for seam in shaping::fracture(input, &input.shape, n, d + if cursor.side != 0 { offset } else { -offset }, method).seams {
                let count = clamp((distance(seam.p, seam.q) / (r * 6.)) as i32, 1, 16);
                for k in 0..count {
                    let at = |k: f32| blend(seam.p, seam.q, k / count as f32);
                    model.rod(at(k as f32), at(k as f32 + 0.53), r * 0.61, r * 0.61, 4, 0xd2dce1, DAMAGE_LINE);
                }
            }
        }
        pub fn refresh(&mut self, w: &World) {
            let inv = &w.survival.inv;
            let (t, u) = (inv.find_id(self.a), inv.find_id(self.b));
            let input = t.clone().unwrap_or_else(|| Self::mock(&self.cursor.target));
            let model = self.model(w, &input, u.as_ref());
            self.view = rotation(self.orbit, V3::ZERO);
            // Undo the thumbnail camera pitch. Picking uses this same frame.
            let camera = combined(&rotation(-X * 0.157, V3::ZERO), &self.view);
            self.stamp += 1;
            let mut output = Artifact { id: self.stamp, ..Default::default() };
            self.frame = shaping::Extents::default();
            for v in &model.v { self.frame.add(self.view.point(v.pos())); }
            let size = vmax(self.frame.size(), V3::splat(0.00001));
            self.scale = min((Self::WIDTH - 3.) / size.x, (Self::HEIGHT - 3.) / size.y) * self.zoom;
            self.detail = "Drag materials here or plan with models".into();
            let mut finished = None;
            if !self.show_result && self.cursor.op == Op::Guide {
                let kind = self.cursor.target.kind;
                if let Some(r) = recipe_for(kind) {
                    self.detail = r.action.into();
                    let stock = self.chosen(inv);
                    let mut trial = inv.clone();
                    for a in stock.iter().rev().flatten() { trial.prefer(a.id); }
                    if trial.reason(kind, true).is_empty() && kind != Item::Stone {
                        finished = fabricate(kind, &stock.into_iter().flatten().collect::<Stock>()).into_iter().next();
                    }
                }
            } else if let Some(t) = &t { self.detail = self.describe(inv, t, u.as_ref()); }
            rigid(&mut output.shape, finished.as_ref().map_or(&model, |a| &a.shape), &camera);
            self.preview = Some(Arc::new(output));
        }
        fn describe(&self, inv: &Inventory, t: &Artifact, u: Option<&ArtifactRef>) -> String {
            if let (false, Op::Bind, Some(u)) = (self.show_result, self.cursor.op, u) {
                let f = rotation(self.cursor.angles, self.cursor.at);
                if surface_gap(t, &shaping::Frame::default(), u, &f, 0.022).is_none() { return "Gap too wide / bring the surfaces together".into(); }
                let load = inv.find(Item::Cord).map_or(0., |cord| strength(&cord, wrap_radius(t, u)));
                return if load > 0. { format!("Binding strength up to {} N", load as i32) } else { "Select or twist a longer cord".into() };
            }
            let m = measure(t);
            if t.matter.iron != 0 {
                let mm = |f: f32| (f * 1000.) as i32;
                return format!("{} °C    /    {} × {} × {} mm", t.matter.temperature as i32, mm(m.size.x), mm(m.size.y), mm(m.size.z));
            }
            format!("{:.1} cm long    {:.1} mm tip    {:.0} deg edge    {:.2} kg m2", t.length * 100., m.tip * 1000., m.wedge * 180. / PI, m.inertia)
        }
        pub fn point(&mut self, w: &World, pos: V2, grip: bool) {
            if self.show_result && !grip { return; }
            let obj = w.survival.inv.find_id(self.a).unwrap_or_else(|| Self::mock(&self.cursor.target));
            let pixel = (pos - v2(Self::X + Self::WIDTH * 0.5, Self::Y + Self::HEIGHT * 0.5)) / self.scale;
            let mut q = self.frame.mid() + X * pixel.x - Y * pixel.y;
            let free = matches!(self.cursor.op, Op::Bind | Op::Weave) || self.cursor.placed();
            if !grip && free { q.z = self.view.point(self.cursor.at).z; } else {
                // Select the frontmost triangle below the pointer.
                let mut z = f32::NEG_INFINITY;
                for v in obj.shape.v.chunks_exact(3) {
                    let p = self.view.point(v[0].pos());
                    let (u, t) = (self.view.point(v[1].pos()) - p, self.view.point(v[2].pos()) - p);
                    let det = cross(u, t).z;
                    if det.abs() < 1.0e-11 { continue; }
                    let (s, r) = (cross(q - p, t).z / det, cross(u, q - p).z / det);
                    if s >= 0. && r >= 0. && s + r <= 1. { z = z.max((p + u * s + t * r).z); }
                }
                if !z.is_finite() { self.status = "Aim on a visible surface".into(); return; }
                q.z = z;
            }
            let at = inverse_point(&self.view, q);
            self.status.clear();
            if grip { self.cursor.grip = nearest(&obj, at); }
            else if self.cursor.op == Op::Weave { self.cursor.at = X * at.x; }
            else if free { self.cursor.at = at; }
            else {
                let area = shaping::bounds(&obj.shape);
                self.cursor.at = (at - area.mid()) / vmax(area.size(), V3::splat(0.00001));
            }
        }
        pub fn edit(&mut self, w: &mut World, resume: bool) {
            self.show_result = false;
            let Some(book) = self.book.clone() else { return };
            let book = book.borrow();
            let Some(d) = book.entries.get(&self.key) else { return };
            self.guide_title = d.name.clone();
            self.orbit = V3::ZERO;
            self.zoom = 1.;
            self.recorded = false;
            if resume {
                match book.plan(&self.key) {
                    Ok(plan) => w.notebook.job.start(plan),
                    Err(e) => { self.status = e.0; return; }
                }
                self.draft = Design::default();
                self.stage(w);
                self.status.clear();
            } else {
                w.notebook.job = Job::default();
                self.edit_steps(w, d.clone(), "Editing a copy. Save to keep your changes.");
                self.a = 0;
                self.b = 0;
            }
        }
        /// Continue `draft` at its last step.
        fn edit_steps(&mut self, w: &World, mut draft: Design, status: &str) {
            self.cursor = draft.steps.pop().unwrap_or_default();
            self.draft = draft;
            self.following = false;
            self.gather(&w.survival.inv);
            self.status = status.into();
        }
        pub fn guide(&mut self, w: &mut World, id: &str) {
            if self.book.is_none() { return; }
            self.filter.clear();
            self.key = format!("field.{id}@1");
            self.open = true;
            self.list();
            self.edit(w, true);
            self.refresh(w);
        }
        pub fn append(&mut self, include: bool) {
            if self.draft.steps.len() >= 511 { self.status = "Start a new subrecipe".into(); return; }
            if include && self.key.is_empty() { return; }
            let s = if include { Step { op: Op::Include, include: self.key.clone(), ..Default::default() } } else { self.cursor.clone() };
            if !s.valid(self.draft.steps.len() as i32) { self.status = "Choose an earlier output".into(); return; }
            self.draft.steps.push(s);
            self.recorded = true;
            self.previous = self.cursor.clone();
            self.status = "Step added. Set up the next step or save.".into();
        }
        pub fn learn(&mut self, w: &mut World, eye: Eye) {
            let nodes = &w.housing.structure.nodes;
            let mut steps = Vec::new();
            if !self.cursor.placed() { steps = w.notebook.learn(self.a); } else if !nodes.is_empty() {
                let (mut members, mut needed) = (BTreeSet::new(), BTreeSet::new());
                let mut prior = BTreeMap::new();
                let mut area = shaping::Extents::default();
                for n in nodes {
                    if distance(n.pose.origin.xz(), eye.p.xz()) > 6. && !members.contains(&n.parent) { continue; }
                    members.insert(n.article().id);
                    needed.insert(n.article().id);
                    needed.extend(n.cord.as_ref().map(|c| c.id));
                    area.add(n.pose.origin);
                }
                if members.is_empty() { self.status = "Move closer to the structure".into(); return; }
                steps = w.notebook.trace(needed, &mut prior);
                let mut first = area.mid();
                first.y = w.ground(first.x, first.z);
                for n in nodes.iter().filter(|n| members.contains(&n.article().id)) {
                    let mut target = Role::observed(n.article());
                    if let Some(&from) = prior.get(&n.article().id) { target.from = from; }
                    let p = &n.pose;
                    steps.push(Step { op: if n.hinge { Op::Hinge } else { Op::Place }, target, at: p.origin - first, side: (n.parent == 0) as i32,
                        angles: v3(p.y.z.atan2(p.z.z), clamp(-p.x.z, -1., 1.).asin(), p.x.y.atan2(p.x.x)), ..Default::default() });
                }
            }
            if steps.is_empty() { self.status = "No recorded work on this object".into(); return; }
            if steps.len() > 512 { self.status = "Capture a smaller section".into(); return; }
            self.recorded = false;
            self.show_result = false;
            self.edit_steps(w, Design { steps, ..Default::default() }, "History captured. Save to keep these steps.");
        }
        pub fn apply(&mut self, w: &mut World, eye: Eye, repeat: bool) {
            for pass in 1.. {
                let job = &mut w.notebook.job;
                if self.following && job.active() {
                    if !self.cursor.valid(job.done.len() as i32) { self.status = "Invalid step link".into(); return; }
                    let step = job.done.len();
                    job.steps[step] = self.cursor.clone();
                }
                let (op, tool) = (self.cursor.op, self.b);
                let inv = &w.survival.inv;
                if self.grouped() {
                    if let Some(part) = self.inputs.iter().find(|part| inv.find_id(part.id).is_none()) {
                        self.status = format!("Missing {}", item_name(part.kind));
                        return;
                    }
                } else if inv.find_id(self.a).is_none() || (self.cursor.needs_tool() && inv.find_id(self.b).is_none()) {
                    self.status = "Fill the slots with real materials first".into();
                    return;
                }
                let selected = if self.grouped() { self.chosen(inv) } else { Vec::new() };
                let result = perform(w, eye, &self.cursor, self.a, self.b, self.following, &selected);
                self.status = result.message.clone();
                if !result.changed { return; }
                let job = &mut w.notebook.job;
                if !self.following || !result.complete || !job.active() {
                    return self.settle(w, result);
                }
                // Keep the user's striking tool on consecutive passes even
                // when the exchange puts a fresher edge first in the pack.
                let next = &job.steps[job.done.len()];
                if next.op == op && next.tool.from < 0 && tool != 0 && job.choose(&w.survival.inv, &next.tool, tool, result.id).is_some() { job.tool = tool; }
                self.stage(w);
                // Assist only the same operation on the same evolving piece.
                if !repeat || pass >= 32 || !matches!(op, Op::Scrape | Op::Grind) || op != self.cursor.op || self.a != result.id || self.b != tool || tool == 0 { return; }
            }
        }
        /// Show the product of the last pass and prepare the next action.
        fn settle(&mut self, w: &mut World, result: Attempt) {
            if !w.notebook.job.active() { self.following = false; }
            if result.complete && self.cursor.op == Op::Basket {
                self.gather(&w.survival.inv);
                self.status = "Basket placed. Open it to store items.".into();
            }
            self.show_result = result.complete && !self.cursor.placed() && result.id != 0;
            let Some(p) = w.survival.inv.find_id(result.id) else { return };
            self.a = result.id;
            if result.complete {
                if p.matter.iron != 0 && !self.following && self.cursor.op <= Op::Grind {
                    self.show_result = false;
                    self.status.clear();
                } else if result.message == "Work complete" { self.status = format!("{} ready", specimen_name(&p)); }
            } else if self.following {
                self.cursor.target.from = -1;
                let job = &mut w.notebook.job;
                let step = job.done.len();
                job.steps[step] = self.cursor.clone();
            }
            if w.survival.inv.find_id(self.b).is_none() { self.b = 0; }
        }
    }
}
