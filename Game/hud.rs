pub use crate::panel_art::*;
use crate::error::Res;
use crate::human::anatomy;
use crate::plan_ui::plan_ui;
use palette::{CORAL, CREAM, GOLD, GREY, LEAF, MINT, MUTED, NIGHT, SLATE, TEAL};
use Face::{Body, Book, Mono};
use PanelLayout as L;

/// Cache intersections only. The prompt itself is rebuilt each frame.
/// These are the revisions behind the downed, resource and tree queries.
#[derive(Clone, Default)]
pub struct Aim { eye: Option<Eye>, held: Item, revisions: [i32; 7], targets: HintTargets }
impl Aim {
    pub fn at(&mut self, w: &World, e: Eye) -> &mut HintTargets {
        let now = [w.forest.revision, w.survival.revision, w.housing.revision, w.storage.revision,
            w.stone_damage.revision, w.bed.revision, w.structure_revision];
        let still = self.eye.is_some_and(|s| s.p == e.p && s.pitch == e.pitch && s.yaw == e.yaw);
        if !still || self.held != w.actions.held || self.revisions != now {
            *self = Aim { eye: Some(e), held: w.actions.held, revisions: now, targets: HintTargets::default() };
        }
        &mut self.targets
    }
}
/// A horizontal run of one tissue in a cross section.
struct Run { x: i32, y: i32, width: i32, kind: usize }
fn section_runs(half: i32, mut at: impl FnMut(f32, f32) -> usize) -> Vec<Run> {
    let mut runs = Vec::new();
    for y in -half..half {
        let (mut first, mut last) = (-half, 0);
        for x in -half..=half {
            let kind = if x == half { 0 } else { at(x as f32 + 0.5, y as f32 + 0.5) };
            if kind == last { continue; }
            if last != 0 { runs.push(Run { x: first, y, width: x - first, kind: last }); }
            first = x; last = kind;
        }
    }
    runs
}
fn percent(v: f32) -> String { format!("{}%", (v * 100.).round() as i32) }
fn metres(d: f32) -> i32 { d.ceil() as i32 }

#[derive(Default)]
pub struct HUD {
    pub ink: Ink,
    pub panel_message: String,
    pub aim: Aim,
    arm_runs: Vec<Run>,
    body_target: Option<i32>,
    body_runs: Vec<Run>,
}
impl std::ops::Deref for HUD { type Target = Ink; #[inline(always)] fn deref(&self) -> &Ink { &self.ink } }
impl std::ops::DerefMut for HUD { #[inline(always)] fn deref_mut(&mut self) -> &mut Ink { &mut self.ink } }

impl HUD {
    pub(crate) fn title(&mut self, ui: &Interface, name: &str, prompt: &str) {
        self.fill(rect(-5000., -5000., 10000., 10000.), 0x06171d, 0.43);
        let r = L::PANEL;
        self.bevel_at(rect(r.x - 4., r.y + 6., r.w + 8., r.h + 3.), 10., NIGHT, 0.53);
        self.bevel(r, 8., 0xa38453);
        self.bevel(r.inset(2.), 7., 0x122024);
        self.line(135., 138., 1008., 1., 0x657170, 0.66);
        self.label_in(143., 114., name, 36., CREAM, Book, 0.);
        let quiet = self.panel_message.is_empty();
        let text = if quiet { prompt.to_string() } else { self.panel_message.clone() };
        self.label_fit(427., 110., &text, 17., if quiet { MUTED } else { GOLD }, Body, 0., 634.);
        let close = L::CLOSE_BUTTON;
        self.bevel(close, 4., if close.contains(ui.pointer) { LEAF } else { SLATE });
        self.label_in(close.cx(), 105., "Close", 14., CREAM, Mono, 0.5);
    }
    fn advice(&mut self, w: &World, ui: &Interface) {
        if ui.mode == crate::mode::Mode::War { return self.war_notes(ui); }
        self.title(ui, "Field notes", if ui.survival { "Carve a stone, bind an axe and build your first bench. J opens your logbook." }
            else { "Gather by hand, make a tool, then choose somewhere to build." });
        let ground = w.terrain.is_some();
        let left = [
            ("W A S D", "Move. Hold Shift to run."),
            ("Click / E", "Gather or recover with free hands."),
            ("Right-click", "Open pack. Drop pieces together."),
            ("1  2  3  4  5", "Hands and four pinned items."),
            ("Scroll", "Turn the tool. White shows contact."),
            ("Bow", "Hold to draw. Release to shoot."),
            ("Right hold", "Pour a spade. Add Shift to throw."),
            if ui.survival { ("E  /  P", "Use the crafting bench nearby.") } else { ("C", "Weave a basket on clear ground.") },
            ("Ctrl", "Crouch to reach a fallen limb."),
        ];
        let right = [
            if ground { ("B  /  F  /  H", "Build. Rest, embed or join. Hinge.") } else { ("B  /  H", "Build freely. H toggles a hinge.") },
            ("J", "Open logbook. Scroll to turn pages."),
            if ground { ("R T Y  /  ⌥", "Turn. Option frees aim. Shift refines.") } else { ("R T Y", "Rotate. Wheel changes distance.") },
            ("Q", "Select a piece for placement."),
            ("X", "Release timber or dismantle a part."),
            ("7  8  9", "Cove, river and high lake."),
            ("F5  /  F9", "Save or load the current world."),
            if ui.survival { ("N  /  Shift+N", "Build bench or toggle hints.") } else { ("U  /  T", "Hide the interface or tour the view.") },
            if ui.survival { ("Shift+B", "Edit a house, repair or add brush.") } else { ("Esc", "Close panels or release the mouse.") },
        ];
        self.columns(&left, &right);
        let guidance = if ui.survival { "Twist two fibres for each cord. Bind one to an axe and save two for the bench.".into() } else { w.survival.guidance(Item::Count) };
        self.label(143., 609., &guidance, 18., MINT);
        self.button(ui, (L::CRAFT_BUTTON, "H   Close", true, true));
    }
    /// Two columns of keys and what they do.
    pub(crate) fn columns(&mut self, left: &[(&str, &str)], right: &[(&str, &str)]) {
        for (x, column) in [(143., left), (651., right)] {
            for (row, (keys, note)) in column.iter().enumerate() {
                let y = 204. + row as f32 * 40.;
                self.label_fit(x, y, keys, 16., GOLD, Mono, 0., 148.);
                self.label_fit(x + 154., y, note, 16., CREAM, Body, 0., 321.);
            }
        }
        self.line(143., 560., 993., 1., SLATE, 1.);
    }
    /// Point to a single material or the player's own spindle. Use the
    /// vertical field of view so the cue follows zoom and aspect changes.
    fn bearing(&mut self, e: Eye, p: V3) -> &'static str {
        let d = p - e.p;
        let (ahead, side, rise) = (dot(d, e.forward()), dot(d, e.right()), dot(d, e.top()));
        let limit = Viewport::CENTER - self.viewport.top_left() - v2(30., 95.);
        if ahead > 0. {
            let pos = v2(side, -rise) * (self.focal(e) / ahead);
            if vabs(pos).lt(limit).all() {
                if length(pos) > 36. {
                    let c = pos + Viewport::CENTER;
                    self.bevel(rect(c.x - 6., c.y - 6., 12., 12.), 3., NIGHT);
                    self.bevel(rect(c.x - 4., c.y - 4., 8., 8.), 2., GOLD);
                }
                return "Ahead";
            }
        }
        if dot(d.xz(), cross(Y, e.right()).xz()) < 0. { "Turn around" }
        else if rise.abs() > side.abs() { if rise < 0. { "Look down" } else { "Look up" } }
        else if side < 0. { "Turn left" } else { "Turn right" }
    }
    /// Logical units per unit of slope from the centre of the view.
    fn focal(&self, e: Eye) -> f32 { self.viewport.pixels.y / (2. * self.viewport.scale * (e.fov * PI / 360.).tan()) }
    fn home_guide(&mut self, w: &World, e: Eye) {
        let (home, bag) = (&w.home, &w.survival.inv);
        let resource = Actions::hint_resource(w, e, self.aim.at(w, e));
        let guide = home.guide(w, e, Some(resource));
        let stage = &guide.stage;
        let site = home.marked();
        let (near, done) = (site && home.near(w, e), stage.finished());
        if done && !near && home.feed.is_empty() && !home.finding { return; }
        let cord = stock_count(&home.supplies, Item::Cord);
        let title = if !site { "Build a home" } else if done { "Wind spindle" } else { house_name(stage.part) };
        let title = format!("{}{title}", if stage.repair { "Repair " } else { "" });
        let hint = if guide.node >= 0 && home.aimed(w, e) {
            if guide.deposit { "N   Deliver materials".into() } else { format!("{} flax loaded    /    {cord} cord ready", home.feed.len()) }
        } else if guide.node >= 0 {
            let target = w.survival.focus(guide.node);
            let (name, action) = match guide.want {
                Item::Fibre => ("Blue flax", "Strip blue flax"),
                Item::Stick | Item::Log => ("Wood", "Gather wood"),
                _ => ("Loose stones", "Gather loose stones"),
            };
            let bearing = self.bearing(e, target);
            if resource != guide.node { format!("{name}   {} m   {bearing}", metres(distance(target.xz(), e.p.xz()))) }
            else if w.housing.door_near(e) || Actions::hint_body(w, e, self.aim.at(w, e)) >= 0 || Storage::target(w, e) >= 0 {
                "Approach from the other side".into()
            } else { format!("E   {action}") }
        } else if !site { if valid_item(guide.want) { "Free space to gather" } else { "N   Choose a site for your spindle" }.into() }
        else if !near {
            let bearing = self.bearing(e, home.base(w) + Y * 0.5);
            format!("Spindle   {} m   {bearing}", metres(distance(e.p.xz(), home.position())))
        } else {
            if done { if cord > 0 { "N   Collect cord" } else { "N   Load flax in pairs" } }
            else if guide.waiting { "N   Fit when the cord is ready" }
            else if guide.deposit { "N   Deliver materials" }
            else if valid_item(guide.want) { "Free space or find suitable pieces" }
            else { "N   Fit the next part" }.into()
        };

        let spin = !home.feed.is_empty();
        let more = spin || site;
        self.offset = self.viewport.top_left() + v2(23., 23.);
        self.bevel_at(rect(0., 0., 330., if more { 132. } else { 105. }), 5., NIGHT, 0.91);
        self.label_fit(16., 29., &title, 21., CREAM, Book, 0., 235.);
        if site && !done {
            for i in 0..6 {
                self.line((234 + i * 14) as f32, 19., 10., 6., if i < stage.done { MINT } else if i == stage.done { GOLD } else { SLATE }, 1.);
            }
        } else { self.label_in(314., 28., "Hide  Shift+N", 13., MUTED, Mono, 1.); }
        if done { self.label(16., 59., &format!("Home built    /    {cord} cord ready"), 16., MINT); }
        else {
            for (i, part) in stage.cost.iter().enumerate() {
                let left = (16 + 75 * i) as f32;
                let need = part.count + if part.item == Item::Fibre { guide.extra_flax } else { 0 };
                let have = Home::count(&home.supplies, part.item, stage.part) + Home::count(&bag.of(part.item), part.item, stage.part);
                self.icon(part.item, left + 12., 54., 26.);
                self.label_in(left + 29., 60., &format!("{}/{need}", min(need, have)), 14., if have >= need { MINT } else { CREAM }, Mono, 0.);
            }
        }
        self.label_fit(16., 90., &hint, 16., GOLD, Body, 0., 300.);
        if spin {
            self.label(16., 117., "Twisting cord", 15., MINT);
            self.bar(133., 109., 180., (home.turns * 1000.) as i32, (home.required() * 1000.) as i32);
        } else if site {
            let text = if done { "Two flax make one cord" } else if !near { "N   Find the spindle" }
                else if guide.extra_flax > 0 { "N   Load two flax per cord" }
                else if guide.node >= 0 && guide.deposit { "N   Deliver what you have" } else { "The spindle twists flax into cord" };
            self.label(16., 117., text, 15., MUTED);
        }
        self.offset = V2::ZERO;
    }
    /// A prompt centred on `x`.
    fn chip(&mut self, x: f32, y: f32, text: &str, color: C, alpha: f32) {
        if text.is_empty() { return; }
        let width = min(self.measure(text, 18.) + 36., 1020.);
        self.bevel_at(rect(x - width * 0.5, y - 25., width, 38.), 5., NIGHT, 0.91 * alpha);
        self.label_full(x, y, text, 18., color, Body, 0.5, alpha, 0., width - 28.);
    }
    /// A name on the left of a panel and its value right-aligned at `right`.
    fn row(&mut self, x: f32, right: f32, y: f32, name: &str, color: C, value: &str, tint: C) {
        self.label(x, y, name, 16., color);
        self.label_in(right, y, value, 15., tint, Mono, 1.);
    }
    fn meter(&mut self, x: f32, right: f32, y: f32, name: &str, v: f32, color: C, number: C) {
        self.row(x, right, y, name, CREAM, &percent(v), number);
        self.line(x, y + 8., right - x, 4., SLATE, 1.);
        self.line(x, y + 8., (right - x) * v, 4., color, 1.);
    }
    fn arm_panel(&mut self, arm: &Forearm) {
        const HALF: i32 = 26;
        const SCALE: f32 = 2.4;
        let (cx, cy, pitch) = (104., 193., Forearm::PITCH);
        self.offset = self.viewport.top_left();
        self.bevel_at(rect(23., 84., 357., 233.), 7., NIGHT, 0.94);
        self.label_in(41., 114., "Right forearm", 23., CREAM, Book, 0.);
        self.label_in(361., 113., arm.condition(), 15., if arm.cuts.is_empty() { MINT } else { CORAL }, Body, 1.);
        // Rest tissue sites never change. Generate the horizontal runs
        // once and draw the current lane and damage over them every frame.
        if self.arm_runs.is_empty() {
            self.arm_runs = section_runs(HALF, |x, z| Forearm::tissue(Forearm::site(Forearm::address(v3(x * pitch, 0., z * pitch)))));
        }
        for b in &self.arm_runs {
            self.ink.line(cx + SCALE * b.x as f32, cy + SCALE * b.y as f32, SCALE * b.width as f32, SCALE, Forearm::COLORS[b.kind], 1.);
        }
        let lane = &Forearm::LANES[arm.lane as usize];
        let y = cy + lane.z / pitch * SCALE;
        for i in 0..18 { self.line(cx - 70. + (8 * i) as f32, y, 5., 1.5, CREAM, 1.); }
        for (&id, &loss) in &arm.cuts {
            let p = Forearm::site(id) * (SCALE / pitch);
            self.line(cx + p.x - 1., cy + p.z - 1., 2.7, 2.7, NIGHT, loss);
        }
        self.meter(189., 361., 150., "Draw limit", arm.limit(), MINT, MINT);
        self.meter(189., 361., 198., "Blood", arm.blood, CORAL, CORAL);
        self.label(189., 243., &format!("J / K   {}", lane.title), 16., GOLD);
        self.label(41., 277., "R   Incoming shot      Hold click   Draw", 16., CREAM);
        self.label(41., 302., if arm.inspecting { "Q   Lower arm" } else { "Q   Inspect arm" }, 15., MINT);
        self.label_in(361., 302., "Shift+R   Restart", 15., MUTED, Body, 1.);
        self.offset = V2::ZERO;
    }
    fn human_panel(&mut self, w: &World, ui: &Interface) {
        let b = &w.body;
        let t = &anatomy::TARGETS[b.target as usize];
        let (top, corner) = (self.viewport.top_left(), self.viewport.bottom_right());
        let (full, vessels) = (b.inspect, b.inside && b.vascular);
        self.offset = top;
        self.bevel_at(rect(24., 30., 258., if full { 388. } else { 220. }), 7., NIGHT, 0.94);
        self.label_in(44., 62., if !full { b.status() } else if vessels { "Circulation" } else { "The living body" }, 23., CREAM, Book, 0.);
        if full {
            self.label(44., 89., b.status(), 16., if b.wounds.is_empty() { MINT } else { CORAL });
            self.line(44., 105., 217., 1., SLATE, 1.);
        }
        let meters = [("Blood", b.blood, CORAL), ("Breath", b.breath, 0x8ad7e9), ("Draw", b.draw(), MINT), ("Stride", b.pace(), MINT), ("Vision", b.vision(), MINT)];
        for (i, &(name, v, color)) in meters[..if full { 5 } else { 4 }].iter().enumerate() {
            let y = if full { 133. } else { 95. } + 39. * i as f32;
            self.meter(44., 261., y, name, v, color, if v < 0.995 { GOLD } else { MINT });
        }
        if full {
            self.row(44., 261., 334., "Escaped", CREAM, &format!("{} mL", b.fluid.ml(b.fluid.escaped())), CORAL);
            self.row(44., 261., 359., "Internal loss", CREAM, &format!("{} mL", b.fluid.ml(b.fluid.inside)), CORAL);
            if b.last_part < 0 { self.label(44., 393., "No wounds", 16., MUTED); }
            else {
                let name = if b.last_name.is_empty() { anatomy::MATERIALS[b.last_tissue as usize].name.to_string() } else { b.last_name[..1].to_uppercase() + &b.last_name[1..] };
                let wound = format!("{}   /   {name}", anatomy::NAMES[b.last_part as usize]);
                self.label_fit(44., 393., &wound, 16., CORAL, Body, 0., 217.);
            }
        }
        if let Some(d) = w.drill { self.breach_panel(w, d, full, corner, top); return; }
        self.offset = v2(corner.x - 285., top.y);
        self.bevel_at(rect(0., 30., 261., if full { 324. } else { 132. }), 7., NIGHT, 0.94);
        self.label_in(19., 59., if b.practice { "J / K   Aim" } else { "J / K   Inspect" }, 15., GOLD, Mono, 0.);
        self.label_in(241., 59., &format!("{} / {}", b.target + 1, anatomy::TARGET_COUNT), 13., MUTED, Mono, 1.);
        self.label_in(19., 91., t.label, 24., CREAM, Book, 0.);
        if full { self.body_section(b, t); }
        let y = if full { 329. } else { 133. };
        if b.practice {
            self.label(19., y, "R   Fire arrow", 17., GOLD);
            self.label_in(241., y, &format!("{} left", w.survival.inv.count(Item::Arrow)), 16., CREAM, Mono, 1.);
        } else { self.label(19., 329., "Move mouse to rotate", 16., MINT); }
        if full && vessels {
            let flow = |v: f32| format!("{:.1} L/min", v);
            self.bevel_at(rect(0., 366., 261., 131.), 7., NIGHT, 0.94);
            self.row(19., 241., 394., "Heartbeat", CREAM, &format!("{} bpm", (b.circuit.rate * 60.).round() as i32), GOLD);
            self.row(19., 241., 425., "Arterial flow", CORAL, &flow(b.circuit.output), CREAM);
            self.row(19., 241., 454., "Venous return", 0xb1afff, &flow(b.circuit.return_flow), CREAM);
            self.label(19., 480., "2 mm voxels", 14., MUTED);
        }
        if !full {
            self.offset = top;
            self.bevel_at(rect(24., 258., 258., 60.), 5., NIGHT, 0.90);
            self.label(44., 283., "Q    Inspect      M   Anatomy", 15., CREAM);
            self.label(44., 305., "Shift+R   Restart", 15., MUTED);
            self.offset = V2::ZERO;
            return;
        }
        self.offset = V2::ZERO;
        let e = b.camera();
        let d = b.mark() - e.p;
        let c = Viewport::CENTER + v2(dot(d, e.right()), -dot(d, e.top())) * (self.focal(e) / max(0.05, dot(e.forward(), d)));
        for j in 0..28 {
            let p = c + radial(j as f32 * TAU / 28.).xz() * 13.;
            self.line(p.x - 2., p.y - 2., 4., 4., NIGHT, 1.);
            self.line(p.x - 1., p.y - 1., 2., 2., GOLD, 1.);
        }
        self.line(c.x - 2., c.y - 2., 4., 4., CREAM, 1.);
        let mouse = ui.locked;
        self.keys(v2(top.x + 24., corner.y - 176.), 258., &[("Q     First person", CREAM),
            (if !b.inside || b.vascular { "M    Show muscles" } else if b.peel == 0 { "M    Show bones and organs" } else { "M    Show skin" }, MINT),
            (if vessels { "Shift+M    Show skin" } else { "Shift+M    Show blood vessels" }, CORAL),
            (if mouse { "Mouse   Rotate" } else { "Click   Capture mouse" }, CREAM), ("Scroll   Zoom to target", MUTED)]);
        if b.practice {
            self.keys(v2(corner.x - 285., corner.y - 149.), 261., &[("Hold click   Test draw", CREAM), ("E    Recover arrow", MINT),
                ("Shift+R   Restart", CREAM), (if mouse { "Esc   Free aim" } else { "Shift+click   Shoot here" }, MUTED)]);
        }
    }
    /// The settings of the hull practice, and what caused each wound.
    fn breach_panel(&mut self, w: &World, d: crate::breach::Drill, full: bool, corner: V2, top: V2) {
        self.offset = v2(corner.x - 325., top.y);
        self.bevel_at(rect(0., 30., 301., 262.), 7., NIGHT, 0.94);
        self.label_in(19., 62., "Hull breach", 23., CREAM, Book, 0.);
        let pace = w.ordnance.pace;
        let rows = [("J / K   Hull", format!("{:.0} mm", d.thickness * 1e3)), ("Z / X   Charge", format!("{:.2} kg", d.charge)), ("B / N   Distance", format!("{:.1} cm", d.distance * 100.)),
            ("G   Weapon", if !d.grenade { "Rocket" } else if d.balls { "Grenade, balls" } else { "Grenade" }.into()),
            ("F   Pace", if pace == 1. { "Normal".into() } else { format!("1 / {:.0}", 1. / pace) }),
            ("Q   View", if full { "Outside" } else { "First person" }.into())];
        for (i, (name, value)) in rows.iter().enumerate() { self.row(19., 281., 94. + 28. * i as f32, name, CREAM, value, GOLD); }
        self.label(19., 274., if d.fired { "R   Set up again" } else { "R   Fire" }, 17., MINT);
        if d.fired && w.ordnance.last_burst > 0. {
            let tally = w.ordnance.tally(w.party.active);
            self.bevel_at(rect(0., 304., 301., 62. + 26. * tally.len().max(1) as f32), 7., NIGHT, 0.94);
            self.row(19., 281., 333., "Air left", CREAM, &format!("{:.0} %", w.room.map_or(1., |r| r.air()) * 100.), 0x8ad7e9);
            if tally.is_empty() { self.label(19., 360., "Unhurt", 16., MINT); }
            for (i, (cause, n, joules)) in tally.iter().enumerate() {
                let name = crate::breach::cause(*cause);
                self.row(19., 281., 360. + 26. * i as f32, name, CORAL, &if *cause == engine::ballistics::Origin::Blast { format!("{joules:.0} J") } else { format!("{n} in,  {joules:.0} J") }, CREAM);
            }
        }
        self.offset = V2::ZERO;
    }
    /// A list of controls in a box at `at`.
    fn keys(&mut self, at: V2, width: f32, rows: &[(&str, C)]) {
        self.bevel_at(rect(at.x, at.y, width, 18. + 27. * rows.len() as f32), 6., NIGHT, 0.93);
        for (i, &(text, color)) in rows.iter().enumerate() { self.label(at.x + 19., at.y + 29. + 27. * i as f32, text, 16., color); }
    }
    /// The highlighted plane passes through the actual aim point.
    /// Cache the intact sample colours until the aim changes.
    fn body_section(&mut self, b: &anatomy::Human, t: &anatomy::Target) {
        const HALF: i32 = 42;
        const SCALE: f32 = 1.72;
        let (cx, cy) = (130., 183.);
        let (plan, at) = (b.plan(), b.plan().aim[b.target as usize]);
        let pixel = (max(plan.bounds[t.part].x, plan.bounds[t.part].z) + 0.005) / HALF as f32;
        if self.body_target != Some(b.target) {
            self.body_target = Some(b.target);
            self.body_runs = section_runs(HALF, |x, z| plan.at(t.part, v3(x * pixel, at.y, -z * pixel)));
        }
        for run in &self.body_runs {
            self.ink.line(cx + run.x as f32 * SCALE, cy + run.y as f32 * SCALE, SCALE * run.width as f32, SCALE + 0.18, anatomy::MATERIALS[run.kind].color, 1.);
        }
        let x = cx + SCALE * at.x / pixel;
        for i in -9..=9 { self.line(x - 1., cy + (8 * i) as f32, 2., 4., CREAM, 0.95); }
        for (&id, &loss) in b.wounds.iter().filter(|(id, _)| (**id >> 24) as usize == t.part) {
            let p = anatomy::Human::site(id);
            if (p.y - at.y).abs() < 0.013 {
                self.line(cx + SCALE * p.x / pixel - 1., cy - SCALE * p.z / pixel - 1., 3., 3., NIGHT, loss);
            }
        }
        self.label_in(130., 276., if t.behind { "From behind" } else { "From the front" }, 15., MUTED, Body, 0.5);
        self.line(19., 291., 223., 1., SLATE, 1.);
    }
    fn field(&mut self, w: &World, eye: Eye, ui: &Interface) {
        let (a, inv, h) = (&w.actions, &w.survival.inv, &w.housing);
        let top = self.viewport.top_left();
        let end = self.viewport.bottom_right() - v2(1280., 720.);
        let base = v2(top.x, end.y);
        if let Some(job) = &w.limbing {
            self.chip(640., end.y + 628., &job.hint(), CREAM, 1.);
            if job.pending() {
                self.line(490., end.y + 653., 300., 4., NIGHT, 0.85);
                self.line(490., end.y + 653., 300. * job.progress(), 4., GOLD, 1.);
            }
            return;
        }
        if let Some(job) = &w.breaking {
            self.chip(640., end.y + 628., &job.hint(), CREAM, 1.);
            self.line(490., end.y + 653., 300., 4., NIGHT, 0.85);
            self.line(490., end.y + 653., 300. * job.progress(), 4., GOLD, 1.);
            return;
        }
        if w.carving.active() {
            self.chip(640., end.y + 628., &format!("Carving   ·   {}     /     Space to pause", w.carving.form.label()), CREAM, 1.);
            self.line(490., end.y + 653., 300., 4., NIGHT, 0.85);
            self.line(490., end.y + 653., 300. * w.carving.progress(), 4., GOLD, 1.);
            return;
        }
        if w.body.active && !h.active && (w.body.practice || w.body.inspect) {
            self.human_panel(w, ui);
            if w.body.inspect { return; }
        }
        if !ui.locked {
            self.buttons(ui, &[(L::KIT_ENTRY, "Inventory", true, false), (L::WORK_ENTRY, "Logbook", true, true)]);
            if let Some(t) = &w.terrain { self.chip(640., 539., &format!("Valley {}   /   Game menu for worlds", t.seed), MINT, 1.); }
            return self.chip(640., 580., "Click the landscape to look around", CREAM, 1.);
        }
        if w.terrain.is_some() && !WorldSpec::inside(eye.p.xz(), 1.2) { self.chip(640., top.y + 63., "Edge of the playable valley", GOLD, 1.); }
        let mower = w.meadow.mower.equipped;
        if h.active { self.plan(h, eye, end, base); }
        else {
            if w.arm.active { self.arm_panel(&w.arm); }
            self.offset = v2(0., end.y);
            if mower {
                let m = &w.meadow.mower;
                self.bevel_at(rect(435., 627., 410., 69.), 6., NIGHT, 0.92);
                self.label(455., 654., if m.powered { "Rotor on" } else { "Rotor off" }, 19., if m.powered { MINT } else { CREAM });
                self.label_in(824., 654., &format!("{} mm cut height", (1000f32 * m.clearance).round() as i32), 16., GOLD, Mono, 1.);
                self.label_in(640., 682., "Click   Power          J   Lower          K   Raise", 16., CREAM, Body, 0.5);
            } else { self.belt(w, eye, ui); }
            self.offset = V2::ZERO;
            if ui.survival && ui.home_hints && !mower {
                if w.home.marked() { self.home_guide(w, eye); }
                else if !h.structure.nodes.iter().any(|j| j.article().form == Form::Bench) {
                    let tip = if inv.hauled().is_some_and(|a|a.form == Form::Bench) { "B    Place your bench on dry ground" }
                        else if crate::joinery::axe(inv) {
                            if !inv.has(Item::Cord,2) { "Twist four flax fibres into two cords" }
                            else if inv.hauled().is_some() { "N    Make a crafting bench" }
                            else { "Fell a tree and haul wood with E" }
                        } else if inv.stock().iter().any(|a|crate::handcraft::head(a)) { "Bind wood, cord and the head in Inventory" }
                        else if inv.has(Item::Stone,2) { "I    Drag two stones together to carve" }
                        else { "Find two stones, wood and blue flax" };
                    self.bevel_at(rect(top.x+23.,top.y+24.,383.,81.),6.,NIGHT,0.86);
                    self.cap(top.x+39.,top.y+53.,"FIRST BENCH",GOLD);
                    self.label_fit(top.x+39.,top.y+85.,tip,16.,CREAM,Body,0.,350.);
                }
            }
            if h.sheltered(eye.p.xz()) { self.chip(end.x + 1182., top.y + 58., "Sheltered", MINT, 1.); }
            self.bevel_at(rect(636., 356., 8., 8.), 2., NIGHT, 0.86);
            self.fill(rect(638., 358., 4., 4.), CREAM, 1.);
        }
        if a.bow.drawing {
            self.line(605., 382., 70., 5., NIGHT, 0.81);
            self.line(606., 383., 68. * a.bow.draw, 3., if a.bow.draw > 0.99 { MINT } else { GOLD }, 1.);
        }
        if !h.active && !mower && !w.study {
            self.offset = base;
            self.bevel_at(rect(23., 638., 326., 58.), 5., NIGHT, 0.88);
            let tip = if a.held == Item::Count { "Right-click   Inventory" } else if a.striking() { "Scroll   Turn face" } else { "I   Inventory" };
            self.label(39., 668., tip, 16., CREAM);
            self.label_fit(334., 668., &format!("{} / {} kg", mass(inv.grams()), inv.capacity() / 1000), 14., MINT, Mono, 1., 129.);
            self.bar(39., 679., 294., inv.grams(), inv.capacity());
            self.offset = end;
            self.bevel_at(rect(1006., 638., 251., 58.), 5., NIGHT, 0.88);
            self.label_in(1132., 673., "B   Build       J   Logbook", 17., CREAM, Body, 0.5);
            self.offset = V2::ZERO;
        }
    }
    /// The five quick slots and the prompt for whatever is in view.
    fn belt(&mut self, w: &World, eye: Eye, _ui: &Interface) {
        let (a, inv) = (&w.actions, &w.survival.inv);
        let held = inv.find(a.held);
        for i in 0..5 {
            let object = Interface::shortcut(inv, i);
            let item = object.as_ref().map_or(BELT[i as usize], |a| a.item);
            let available = i == 0 || object.is_some();
            let selected = if w.tool.equipped && !w.tool.primitive { i == 4 }
                else { available && item == a.held && same_object(object.as_ref(), held.as_ref()) };
            let x = (640 + 64 * (i - 2)) as f32;
            let r = rect(x - 29., 638., 58., 58.);
            self.bevel_at(r, 4., if selected { GOLD } else { NIGHT }, if selected { 1. } else { 0.86 });
            if selected { self.bevel(r.inset(2.), 3., TEAL); }
            if object.is_some() { self.preview(rect(x - 16., 649., 40., 42.), object.as_ref()); }
            else if i == 0 { self.icon(item, x + 4., 670., 38.); }
            else { self.label_in(x, 674., "+", 21., GREY, Body, 0.5); }
            self.label_in(x - 22., 656., &(i + 1).to_string(), 14., if selected { GOLD } else if available { CREAM } else { MUTED }, Mono, 0.);
        }
        if a.held == Item::Bow {
            self.bevel_at(rect(810., 652., 82., 34.), 4., NIGHT, 0.91);
            self.icon(Item::Arrow, 829., 669., 26.);
            self.label_in(878., 675., &inv.count(Item::Arrow).to_string(), 17., CREAM, Mono, 1.);
        }
        if w.tool.equipped {
            let load = &w.tool.load;
            self.chip(640., 565., &format!("{:.2} L   {:.2} kg", load.volume() as f32 / LITRE as f32, load.kg()), CREAM, 1.);
        }
        let hint = if Storage::target(w, eye) >= 0 { "E   Open basket".into() } else { Actions::hint(w, eye, Some(self.aim.at(w, eye))) };
        let mut name = if w.tool.equipped { "Spade".into() } else { held.as_ref().map_or_else(|| item_name(a.held).into(), |a| specimen_name(a)) };
        if !hint.is_empty() { name = format!("{name}    /    {hint}"); }
        self.chip(640., 617., &name, CREAM, 1.);
    }
    /// The floor plan, what the next part needs and the building controls.
    fn plan(&mut self, h: &Housing, eye: Eye, end: V2, base: V2) {
        self.offset = end;
        plan_ui(&mut self.ink, h, eye);
        self.offset = base;
        self.bevel_at(rect(31., 480., 435., 205.), 5., NIGHT, 0.91);
        let state = if h.valid { MINT } else { GOLD };
        self.line(32., 490., 3., 185., state, 1.);
        self.label_fit(55., 521., &h.title, 25., CREAM, Book, 0., 393.);
        self.label_fit(55., 556., &h.cost, 17., MUTED, Body, 0., 393.);
        self.label_fit(55., 590., &h.hint, 17., state, Body, 0., 393.);
        let (keys, more) = if h.supports_snap() && h.free_build { ("Q choose   /   X recover   /   H hinge", "Hold Option and scroll for free aim") }
            else if h.survey { ("Q   Find a clear site     R   Turn", "Right-click   Cancel") }
            else { ("Click   Fit part       X   Salvage", "Q   Choose       R   Turn       B   Finish") };
        self.label(55., 631., keys, 17., CREAM);
        self.label(55., 659., more, 16., MUTED);
        self.offset = V2::ZERO;
    }
    /// Dim the periphery on the injured side, leaving the HUD legible.
    fn vignette(&mut self, b: &anatomy::Human) {
        let (p, vision) = (self.viewport.top_left(), b.vision());
        if vision >= 1. { return; }
        let (h, step) = (2. * (360. - p.y), (640. - p.x) / 48.);
        for i in 0..2 {
            let loss = 1. - b.sight(i) * b.alert();
            for j in 0..48 {
                let fade = smooth(0.2, 0.98, j as f32 / 48.);
                let x = 640. + step * if i == 1 { j as f32 } else { -(j + 1) as f32 };
                self.line(x, p.y, step + 0.1, h, 0x080f13, max(1. - 2. * vision, loss * fade));
            }
        }
    }
    /// Lay out the whole interface for one frame.
    /// The words of a film: which stroke it is, how slow, and what was measured.
    fn caption(&mut self, eye: Eye, c: &crate::engine_exhibit::Caption) {
        let (a, b) = (self.viewport.top_left(), self.viewport.bottom_right());
        let (left, right, low) = (a.x + 44., b.x - 44., b.y - 40.);
        if c.strokes > 0. {
            const WIDE: f32 = 156.;
            let r = rect(left - 16., low - 50., WIDE * 4. + 24., 66.);
            self.fill(r, NIGHT, 0.60 * c.strokes);
            // They follow each other in the order of the cycle.
            for (k, name) in ["Intake", "Compression", "Power", "Exhaust"].into_iter().enumerate() {
                let now = [2, 3, 0, 1][k] == c.stroke;
                let x = left + k as f32 * WIDE;
                self.label_full(x, low - 16., name, 21., if now { CREAM } else { MUTED }, Body, 0., c.strokes * if now { 1. } else { 0.62 }, 0., 0.);
                self.line(x, low - 2., WIDE - 20., 3., CREAM, 0.20 * c.strokes);
                if now { self.line(x, low - 2., (WIDE - 20.) * saturate(c.through), 3., GOLD, c.strokes); }
            }
        }
        if c.slower > 1.5 {
            let show = smooth(1.5, 3., c.slower);
            let r = rect(right - 158., a.y + 34., 174., 44.);
            self.fill(r, NIGHT, 0.60 * show);
            self.label_full(right, a.y + 63., &format!("{:.0}× slower", c.slower), 21., CREAM, Body, 1., show, 0., 0.);
        }
        if c.panel > 0. && !c.lines.is_empty() {
            let high = 30. * c.lines.len() as f32;
            let r = rect(right - 292., low - high - 6., 308., high + 22.);
            self.fill(r, NIGHT, 0.60 * c.panel);
            for (k, (name, value)) in c.lines.iter().enumerate() {
                let y = low - high + 22. + 30. * k as f32;
                self.label_full(right - 276., y, name, 19., MUTED, Body, 0., c.panel, 0., 0.);
                self.label_full(right, y, value, 19., CREAM, Body, 1., c.panel, 0., 0.);
            }
        }
        for (p, name, show) in &c.marks {
            let d = *p - eye.p;
            let ahead = dot(d, eye.forward());
            if ahead <= 0. || *show <= 0. { continue; }
            let q = v2(dot(d, eye.right()), -dot(d, eye.top())) * (self.focal(eye) / ahead) + Viewport::CENTER;
            self.label_full(q.x, q.y, name, 19., CREAM, Body, 0.5, *show, 0., 0.);
        }
    }
    pub fn paint(&mut self, w: &World, eye: Eye, ui: &Interface) -> Res {
        let scale = self.viewport.scale;
        self.lettering.begin(scale);
        self.vertices.clear(); self.inspector.start(); self.offset = V2::ZERO;
        self.panel_message.clear();
        self.full_label.clear();
        self.hover = if ui.drag.moving || ui.locked { v2(-1., -1.) } else { ui.pointer };
        if let Some(c) = &w.caption { self.caption(eye, c); return self.failure.take().map_or(Ok(()), Err); }
        let panel = ui.notes || ui.open;
        let (top, notice) = (self.viewport.top_left().y, w.actions.notice);
        if panel && notice > 0. && top > 8. { self.panel_message.clone_from(&w.actions.message); }
        if w.body.active && !w.body.inspect && !panel { self.vignette(&w.body); }
        if !ui.hidden {
            if let Some(title) = &ui.title { self.first_screen(ui, title); }
            else if ui.notes { self.advice(w, ui); }
            else if ui.open { self.ink.panels(w, ui, &self.panel_message); }
            else { self.field(w, eye, ui); }
            if notice > 0. && self.panel_message.is_empty() {
                self.chip(640., if panel { 38. } else { top + 58. }, &w.actions.message, GOLD, smooth(0., 0.25, notice));
            }
        }
        self.failure.take().map_or(Ok(()), Err)
    }
}
