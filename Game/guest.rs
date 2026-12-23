//! The window and the player socket share the same game input handlers.
use super::*;
use crate::aid::{self, Aid};
use crate::control::{self, Command, Control};
use crate::multiplayer::{self as mp, Client, Reply, Server};
use objc2::AnyThread;
use serde_json::json;
use std::mem::swap;

fn vector(a: [f32; 3]) -> V3 {
    v3(a[0], a[1], a[2])
}
fn object(w: &World, id: &str) -> Res<ArtifactRef> {
    w.survival.inv.stock().iter().find(|a| a.id.to_string() == id).cloned().ok_or_else(|| Error::new("No such item in pack"))
}
fn bounded(ticks: u32) -> Res<u32> {
    if !(1..=1200).contains(&ticks) {
        fail!("Duration must be 1 to 1200 ticks")
    }
    Ok(ticks)
}
fn subject(w: &World, e: Eye, kind: Aid) -> (u64, usize) {
    let b = &w.body;
    let own = (w.party.active, anatomy::TARGETS[b.target as usize].part);
    if b.inspect {
        return own;
    }
    w.party
        .players
        .iter()
        .filter(|p| p.present())
        .flat_map(|p| {
            p.body.pose.iter().enumerate().filter_map(move |(i, frame)| {
                if match kind {
                    Aid::Pressure | Aid::Bandage => !p.body.fluid.holes.iter().any(|h| h.part == i as i32),
                    Aid::Remove => !p.body.care.worn.iter().any(|d| d.part == i),
                    Aid::Splint => i < anatomy::L_ARM,
                } {
                    return None;
                }
                let v = frame.origin - e.p;
                let aim = dot(unit(v), e.forward());
                (length(v) < 2.05 && aim > 0.80 && Actions::visible(w, e, frame.origin)).then_some((aim, p.id, i))
            })
        })
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map_or(own, |(_, id, i)| (id, i))
}
impl Play {
    fn swap_input(&mut self, i: usize) {
        let s = &mut self.session;
        let p = &mut s.world.party.players[i];
        swap(&mut s.player, &mut p.eye);
        swap(&mut s.walker, &mut p.walker);
        swap(&mut s.ui, &mut p.ui);
        swap(&mut self.keys, p.keys.get_or_insert_with(|| Box::new([false; 256])));
        self.locked = !self.locked;
        swap(&mut self.locked, &mut p.unlocked);
        self.locked = !self.locked;
        swap(&mut self.resume_lock, &mut p.resume);
        s.world.switch_actor(i);
    }
    fn command(&mut self, c: &mut Control, name: &str, op: Command) -> Res {
        use Command::*;
        let s = &mut self.session;
        let e = s.player;
        let w = &mut *s.world;
        if w.carving.active() && !matches!(&op, Key { .. } | Cancel | Chat { .. } | Respawn) {
            fail!("Finish or cancel carving")
        }
        let disabled = w.body.physics.falling || w.body.motor() <= 0.;
        if disabled
            && !matches!(
                &op,
                Chat { .. } | Respawn | Cancel | Look { .. } | Key { code: key::Q | key::M | key::J | key::K | key::ESCAPE, .. }
            )
        {
            fail!("Cannot move")
        }
        match op {
            Move { right, forward, ticks, run, crouch } => {
                if right.abs() > 1. || forward.abs() > 1. || s.ui.open || s.ui.notes {
                    fail!("Invalid movement")
                }
                c.ticks = bounded(ticks)?;
                c.run = run;
                c.crouch = crouch;
                c.axes = v2(right, forward);
                c.goal = None;
                c.status = "running".into();
            }
            Walk { to, ticks } => {
                let p = vector(to);
                if !control::in_view(w, e, p) || s.ui.open || s.ui.notes {
                    fail!("Destination is out of view")
                }
                c.ticks = bounded(ticks)?;
                c.run = false;
                c.crouch = false;
                c.goal = Some(p);
                c.status = "running".into();
            }
            Look { yaw, pitch } => {
                if yaw.abs() > TAU || pitch.abs() > 1.54 || w.limbing.is_some() {
                    fail!("Invalid look angle")
                }
                s.player.pitch = pitch;
                s.player.yaw = yaw;
            }
            Aim { at } => {
                if w.limbing.is_some() || !control::in_view(w, e, vector(at)) {
                    fail!("Point is out of view")
                }
                s.player.look_at(vector(at));
            }
            Gather { id } => {
                let Some((k, _, p)) = control::visible_nodes(w, e).find(|(_, n, _)| n.objects[0].id.to_string() == id) else {
                    fail!("Item is no longer visible")
                };
                if w.housing.active || w.carving.active() || s.ui.open || s.ui.notes {
                    fail!("Finish your current work")
                }
                s.player.look_at(p);
                if Actions::resource(w, s.player) != k as i32 || !Actions::harvest(w, k as i32, s.player) {
                    fail!("Item is out of reach or requires a tool")
                }
            }
            Equip { id } => {
                if !match id {
                    Some(id) => Interface::equip(w, Some(&object(w, &id)?)),
                    None => Actions::equip(w, Item::Count),
                } {
                    fail!("Cannot equip")
                }
            }
            Grip { id, motion, hand } => {
                if hand.iter().any(|v| v.abs() > 12.) {
                    fail!("Invalid grip")
                }
                let how = match motion.as_str() {
                    "swing" => Motion::Swing,
                    "thrust" => Motion::Thrust,
                    "scrape" => Motion::Scrape,
                    "scoop" => Motion::Scoop,
                    "draw" => Motion::Draw,
                    _ => fail!("Unknown motion"),
                };
                let a = object(w, &id)?;
                let grip = work::nearest(&a, vector(hand));
                if !Actions::use_object(w, &a, how, grip) {
                    fail!("Cannot grip object")
                }
            }
            Select { id, stored } => {
                let id = id.parse().map_err(|_| Error::new("Invalid item"))?;
                if !s.ui.open || (stored && (s.ui.basket < 0 || Storage::target(w, e) != s.ui.basket)) {
                    fail!("Open inventory or a basket")
                }
                s.ui.select(w, id, stored, true);
                if s.ui.focus != id || s.ui.selected(w).is_none() {
                    fail!("Item unavailable")
                }
            }
            Transfer { id, deposit } => {
                if !s.ui.open || s.ui.basket < 0 || s.ui.basket != Storage::target(w, e) {
                    fail!("Open a basket in reach")
                }
                let id = id.parse().map_err(|_| Error::new("Invalid item"))?;
                s.ui.select(w, id, !deposit, true);
                if s.ui.focus != id || s.ui.carried != deposit || s.ui.selected(w).is_none() {
                    fail!("Item unavailable")
                }
                s.ui.transfer(w, false, -1, 0);
                if w.survival.inv.find_id(id).is_some() == deposit {
                    fail!("Transfer failed")
                }
            }
            Drop { id } => {
                let a = object(w, &id)?;
                if !Actions::discard(w, e, Stack { item: a.item, count: 1 }, a.id) {
                    fail!("Cannot drop")
                }
            }
            Build { tilt, reach, hinged } => {
                if !w.housing.active || !w.housing.free_build || !(0.55..=3.2).contains(&reach) || tilt.iter().any(|v| v.abs() > TAU) {
                    fail!("Invalid placement")
                }
                w.housing.tilt = vector(tilt);
                w.housing.reach = reach;
                w.housing.hinged = hinged;
                Housing::update(w, e);
            }
            Modifiers { run, crouch, precision } => {
                c.run = run;
                c.crouch = crouch;
                w.housing.assist = !precision;
            }
            Place { id } => s.ui.place(w, Some(object(w, &id)?)),
            Throw { id } => {
                if !Actions::cast(w, e, Some(&object(w, &id)?)) {
                    fail!("Cannot throw")
                }
            }
            Use { ticks } => {
                bounded(ticks)?;
                if s.ui.open || s.ui.notes || w.carving.active() || !Actions::use_(w, e) {
                    fail!("Cannot use")
                }
                c.using = ticks;
                c.status = "running".into();
            }
            Key { code, down, shift, repeat } => {
                if code >= 256 {
                    fail!("Invalid key")
                }
                if down {
                    self.key_down(None, code, shift, repeat);
                } else {
                    Input::Release(code).apply(self);
                }
                if !self.session.ui.open && !self.session.ui.notes && matches!(code, key::A | key::W | key::D | key::S) {
                    let held = |k: u16| self.keys[k as usize] as i32 as f32;
                    c.axes = v2(held(key::D) - held(key::A), held(key::W) - held(key::S));
                    c.ticks = if c.axes == V2::ZERO { 0 } else { 1200 };
                    c.goal = None;
                    c.run = shift;
                }
            }
            Pointer { kind, x, y, dx, dy, shift, twice } => {
                if [x, y, dx, dy].iter().any(|n| n.abs() > 8192.) {
                    fail!("Invalid pointer")
                }
                let p = v2(x, y);
                let d = v2(dx, dy);
                match kind.as_str() {
                    "down" => {
                        self.mouse_down(None, p, twice, shift);
                    }
                    "up" => self.mouse_up(p, twice, shift),
                    "right_down" => {
                        self.right_mouse_down(None, p, twice, shift);
                    }
                    "right_up" => {
                        s.ui.cancel();
                        w.tool.tipping = false;
                    }
                    "move" => self.mouse_moved(p, d),
                    "drag" => self.mouse_dragged(p, d, shift),
                    _ => fail!("Unknown pointer action"),
                }
            }
            Scroll { x, y, delta, shift } => {
                if x.abs() > 8192. || y.abs() > 8192. || delta.abs() > 100. {
                    fail!("Invalid scroll")
                }
                self.scroll(v2(x, y), delta, true, shift);
            }
            Bench { at, angles, grip, effort, goal, side, strands } => {
                let b = &mut s.ui.bench;
                let t = work::Step {
                    at: vector(at),
                    angles: vector(angles),
                    grip: vector(grip),
                    effort,
                    goal,
                    side,
                    strands,
                    ..b.cursor.clone()
                };
                if !b.open || !t.valid(1024) {
                    fail!("Invalid workshop step")
                }
                b.cursor = t;
                b.refresh(w);
            }
            Size { tool, length, diameter, tolerance } => {
                let b = &mut s.ui.bench;
                let mut t = b.cursor.clone();
                let r = if tool { &mut t.tool } else { &mut t.target };
                (r.length, r.diameter, r.tolerance) = (length, diameter, tolerance);
                if !b.open || !t.valid(1024) {
                    fail!("Invalid measurements")
                }
                b.cursor = t;
                b.refresh(w);
            }
            Apply { repeat } => {
                if !s.ui.bench.open {
                    fail!("Open the workshop")
                };
                s.ui.apply(w, e, repeat);
            }
            Search { text } => {
                let b = &mut s.ui.bench;
                b.filter = text.chars().take(120).collect();
                b.list();
            }
            Design { name: label, collection, description, revise } => {
                let b = &mut s.ui.bench;
                if !b.open || label.is_empty() || label.len() > 160 || collection.len() > 160 || description.len() > 2048 {
                    fail!("Invalid design")
                }
                let mut d = b.proposal();
                if !b.draft.id.is_empty() {
                    d.parent = b.draft.key();
                }
                (d.name, d.author, d.collection, d.description) = (label, name.into(), collection, description);
                let mut book = b.book.as_deref().cloned().ok_or_else(|| Error::new("No recipe book"))?;
                if !revise || d.id.is_empty() {
                    d.id = NSUUID::UUID().UUIDString().to_string();
                    d.revision = 1;
                }
                while book.entries.contains_key(&d.key()) {
                    d.revision += 1;
                }
                book.entries.insert(d.key(), d.clone());
                book.validate()?;
                b.book = Some(std::sync::Arc::new(book));
                b.key = d.key();
                b.list();
                b.cursor = d.steps.pop().ok_or_else(|| Error::new("Empty design"))?;
                b.draft = d;
                b.recorded = false;
                b.refresh(w);
            }
            Write { text } => {
                if !s.ui.hands.reading {
                    fail!("Open the logbook")
                };
                crate::logbook::write(w, e, &text);
            }
            Rename { text } => {
                let a = s.ui.selected(w).ok_or_else(|| Error::new("Select a piece"))?;
                if text.len() > 96 || text.chars().any(char::is_control) {
                    fail!("Invalid name")
                }
                let mut changed = (*a).clone();
                changed.name = text;
                w.survival.inv.update_tool(&a, &ArtifactRef::new(changed));
            }
            Craft { kind } => {
                aid::craft(
                    w,
                    match kind {
                        Aid::Bandage => Form::Bandage,
                        Aid::Splint => Form::Splint,
                        _ => fail!("Choose a bandage or splint"),
                    },
                )?;
            }
            Treat { kind, patient, part } => {
                let (auto, index) = subject(w, e, kind);
                let id = match patient.as_deref() {
                    Some("self") => w.party.active,
                    Some(v) => v.parse().map_err(|_| Error::new("Invalid patient"))?,
                    None => auto,
                };
                aid::start(w, e, kind, id, part.unwrap_or(index))?;
            }
            Respawn => {
                aid::respawn(w, &mut s.player, &mut s.walker)?;
                *c = Control::default();
                self.release_keys();
            }
            Chat { text } => w.say(name, &text),
            Point => {
                w.point(e)?;
            }
            Cancel => {
                *c = Control::default();
                c.status = "cancelled".into();
                w.party.treatment = None;
                w.actions.clear_swing();
                w.tool.tipping = false;
                s.ui.cancel();
                crate::handcraft::Carving::stop(w);
                self.release_keys();
            }
        }
        Ok(())
    }
    fn guest_frame(&mut self, png: bool) -> Res<Vec<u8>> {
        let s = &mut self.session;
        // Keep host colour inspection, HUD scaling and temporal history private.
        // A single offscreen lane is reused serially by all guest cameras.
        let (x, y) = (1280, 720);
        if self.guest_renderer.is_none() {
            let mut renderer = Renderer::new()?;
            renderer.configure(x, y, AA_OFF, DisplaySettings { zoom: 100, render_scale: 100 })?;
            renderer.upload(&s.world)?;
            self.guest_renderer = Some(renderer.into());
        }
        let renderer = self.guest_renderer.as_mut().unwrap();
        let texture = renderer.texture(x, y, Renderer::PIXEL, true)?;
        let cmd = renderer.render(&s.world, s.world.carving.view(s.player), s.time, &texture, Some(&s.ui))?;
        cmd.commit();
        finish(&cmd)?;
        let pixels = renderer.read(&texture);
        Renderer::encode_image(pixels, x as usize, y as usize, if png { NSBitmapImageFileType::PNG } else { NSBitmapImageFileType::JPEG })
    }
    fn process(&mut self, id: u64, conn: u64, agent: bool, msg: mp::Packet) -> Res<Reply> {
        let lobby = &mut self.lobby;
        if !self.session.ui.survival
            || self.session.slots.mode != 0
            || (if agent { lobby.agents.is_none() } else { lobby.net.is_none() })
            || lobby.denied.contains(&id)
        {
            fail!("Session unavailable")
        }
        let w = &mut *self.session.world;
        let method = msg.method.as_str();
        if method == "join" {
            let i = w.join_player(self.session.player, id, &msg.name, agent)?;
            lobby.live.insert(id, (conn, Instant::now()));
            w.actions.flash(format!("{} joined", w.party.players[i].name));
            return Ok((json!({"ok":true,"id":id.to_string(),"tick":w.party.tick}), vec![]));
        }
        let Some((generation, last)) = lobby.live.get_mut(&id) else { fail!("Join first") };
        if *generation != conn {
            fail!("Expired connection")
        }
        *last = Instant::now();
        let i =
            w.party.players.iter().position(|p| p.id == id && p.online && p.agent == agent).ok_or_else(|| Error::new("No such player"))?;
        if method == "leave" {
            w.disconnect(i, true);
            lobby.live.remove(&id);
            return Ok((json!({"ok":true}), vec![]));
        }
        if !matches!(method, "act" | "observe" | "snapshot" | "frame" | "cancel")
            || msg.commands.len() > 48
            || msg.tick.is_some_and(|t| t > w.party.tick || w.party.tick - t > 600)
        {
            fail!("Invalid or stale command")
        }
        let p = &mut w.party.players[i];
        let name = p.name.clone();
        let mut c = std::mem::take(&mut p.control);
        self.swap_input(i);
        let result = (|| {
            if self.session.ui.open
                && self.session.ui.basket >= 0
                && self.session.ui.basket != Storage::target(&self.session.world, self.session.player)
            {
                self.close_panel();
                self.session.world.actions.flash("Basket moved out of reach");
            }
            if method == "cancel" {
                self.command(&mut c, &name, Command::Cancel)?;
            }
            let mut errors = vec![];
            if agent && !msg.commands.is_empty() {
                c.timeout = 1200;
            }
            for op in msg.commands {
                if let Err(e) = self.command(&mut c, &name, op) {
                    if agent {
                        return Err(e);
                    }
                    self.session.world.actions.flash(e.0.clone());
                    errors.push(e.0);
                }
            }
            if self.session.ui.open || self.session.ui.notes {
                c.ticks = 0;
                c.goal = None;
                c.using = 0;
            }

            self.session.ui.locked = self.locked;
            let frame = if matches!(method, "frame" | "snapshot") { self.guest_frame(agent)? } else { vec![] };
            let s = &self.session;
            let v = Viewport::default();
            let mut state =
                if agent { control::observe(&s.world, s.player, &s.ui, &c) } else { json!({"locked":self.locked,"errors":errors}) };
            state["viewport"] = json!([v.pixels.x, v.pixels.y, v.scale]);
            Ok((state, frame))
        })();
        self.swap_input(i);
        self.session.world.party.players[i].control = c;
        result
    }
    pub(super) fn service(&mut self) {
        if !self.session.world.party.hosting {
            return;
        }
        self.session.world.party.aspect = Viewport::WIDTH / Viewport::HEIGHT;
        for _ in 0..12 {
            let Ok(req) = self.lobby.rx.try_recv() else { break };
            if req.reply.is_closed() {
                continue;
            }
            let frame = matches!(req.msg.method.as_str(), "frame" | "snapshot");
            let result = self.process(req.id, req.connection, req.agent, req.msg).unwrap_or_else(|e| (json!({"error":e.0}), vec![]));
            let _ = req.reply.send(result);
            if frame {
                break;
            }
        }
        let w = &mut self.session.world;
        for i in 0..w.party.players.len() {
            let p = &w.party.players[i];
            let id = p.id;
            if p.online && self.lobby.live.get(&id).is_some_and(|(_, last)| last.elapsed().as_secs() > if p.agent { 180 } else { 15 }) {
                self.lobby.live.remove(&id);
                w.disconnect(i, true);
            }
        }
        if w.party.tick.saturating_sub(self.lobby.last_save) >= 300 * 120 {
            self.lobby.last_save = w.party.tick;
            self.session.save();
        }
    }
}

pub(super) const MENU: &[&str] = &[
    "Host Private World",
    "Copy Invite",
    "Join by Invite…",
    "Find LAN Hosts…",
    "Allow Local Agents",
    "Players…",
    "Leave or End Session",
    "",
    "Send Chat…",
    "Point",
    "Write in Logbook…",
    "Rename Piece…",
];
pub(super) const AID: &[&str] = &[
    "Make Bandage (2 Fibre, 1 Cord)",
    "Make Splint (2 Sticks, 2 Cord)",
    "Hold Pressure",
    "Apply Bandage",
    "Fit Splint",
    "Remove Treatment",
    "Stop Treatment",
    "Respawn Empty-Handed…",
];
impl Play {
    pub(super) fn input_view(&self) -> Viewport {
        if self.lobby.client.is_some() { self.remote_view } else { self.session.renderer.hud.viewport }
    }
    pub(super) fn remote(&mut self, op: Command) -> bool {
        let Some(client) = &self.lobby.client else { return false };
        if client.inputs.try_send(op).is_err() {
            self.end_party();
            self.session.world.actions.flash("Disconnected / input stalled");
        }
        true
    }
    pub(super) fn remote_pointer(&mut self, kind: &str, p: V2, d: V2, twice: bool, shift: bool) -> bool {
        self.lobby.client.is_some() && self.remote(Command::Pointer { kind: kind.into(), x: p.x, y: p.y, dx: d.x, dy: d.y, twice, shift })
    }
    pub(super) fn valid_party(&self, item: &NSMenuItem, tag: i32) -> bool {
        let s = &self.session;
        if tag >= 20 && s.ui.title.is_some() { return false; }
        // Wounds need dressing in any game. Guests are for a shared valley.
        if s.mode == Mode::War { return tag >= 20; }
        if !s.ui.survival || s.slots.mode != 0 || s.options.tools || s.options.study {
            return false;
        }
        let guest = self.lobby.client.is_some();
        let active = guest || s.world.party.hosting;
        match tag {
            0 => !guest && self.lobby.net.is_none(),
            1 => self.lobby.net.is_some(),
            2 | 3 => !active,
            4 => {
                item.setState(if self.lobby.agents.is_some() { NSControlStateValueOn } else { NSControlStateValueOff });
                !guest
            }
            5 => s.world.party.hosting,
            6 | 8 | 9 => active,
            _ => true,
        }
    }
    fn hosting(&mut self) {
        self.stop_tour();
        let live = self.lobby.net.is_some() || self.lobby.agents.is_some();
        // Sharing this world is choosing it.
        if live && self.session.ui.title.is_some() { self.session.ui.close(); }
        let w = &mut self.session.world;
        if !w.party.hosting && live {
            self.lobby.last_save = w.party.tick;
        }
        w.party.hosting = live;
    }
    pub(super) fn end_party(&mut self) {
        if self.lobby.client.is_some() {
            if self.locked {
                capture_pointer(false);
                self.locked = false;
            }
            self.last = seconds();
        }
        let w = &mut self.session.world;
        if w.party.hosting {
            for i in 0..w.party.players.len() {
                if w.party.players[i].present() {
                    w.disconnect(i, false);
                }
            }
            w.party.hosting = false;
            w.party.chat.clear();
            w.party.marks.clear();
            self.session.save();
        }
        self.guest_renderer = None;
        self.lobby = Default::default();
    }
}
impl IslandView {
    fn prompt_party(&self, title: &str, description: &str, limit: usize) -> Option<String> {
        let f = text_field(self.mtm(), ns_rect(0., 0., 360., 26.), "");
        (ask(self.mtm(), title, description, &["OK", "Cancel"], Some(&f), Some(&f)) == 0).then(|| typed(&f, limit))
    }
    pub(super) fn party_menu(&self, tag: isize) -> Res {
        let op = match tag {
            0 | 1 => {
                let mut g = self.play();
                if tag == 0 {
                    g.lobby.net = Some(Server::host(g.lobby.tx.clone(), ([0, 0, 0, 0], 0).into())?);
                    g.hosting();
                }
                let Some(net) = g.lobby.net.as_ref() else { fail!("Start hosting first") };
                let board = NSPasteboard::generalPasteboard();
                board.clearContents();
                // SAFETY: AppKit's exported string type has process lifetime.
                if !board.setString_forType(&NSString::from_str(&net.invite), unsafe { NSPasteboardTypeString }) {
                    fail!("Could not copy invite")
                }
                g.session.world.actions.flash("Private invite copied. Share only with friends.");
                return Ok(());
            }
            2 | 3 => {
                let detail = if tag == 3 {
                    format!("LAN hosts  {}\nPaste the private invite from your host.", mp::browse()?.join(", "))
                } else {
                    "Paste the host's private invite. The address before the first slash can be replaced with a reachable IP and port."
                        .into()
                };
                let Some(invite) = self.prompt_party("Join world", &detail, 4096) else { return Ok(()) };
                let Some(name) = self.prompt_party("Player name", "Your character and pack will stay in this world.", 32) else {
                    return Ok(());
                };
                let mut g = self.play();
                g.prepare_menu_action();
                g.set_locked(false);
                g.lobby.client = Some(Client::connect(&invite, &name)?);
                return Ok(());
            }
            4 => {
                let mut g = self.play();
                if g.lobby.agents.take().is_some() {
                    let w = &mut g.session.world;
                    for i in 0..w.party.players.len() {
                        if w.party.players[i].agent && w.party.players[i].present() {
                            w.disconnect(i, false);
                        }
                    }
                    g.lobby.live.retain(|_, (conn, _)| *conn != 0);
                    if g.lobby.net.is_none() {
                        g.end_party();
                    }
                } else {
                    g.lobby.agents = Some(Server::local(g.lobby.tx.clone())?);
                    g.hosting();
                    g.session.world.actions.flash("Local players enabled / hewn-agent join");
                }
                return Ok(());
            }
            5 => {
                let names = self
                    .play()
                    .session
                    .world
                    .party
                    .players
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.present())
                    .map(|(i, p)| format!("{}   {}{}", i + 1, p.name, if p.agent { " (agent)" } else { "" }))
                    .collect::<Vec<_>>()
                    .join("\n");
                let Some(number) =
                    self.prompt_party("Players", &format!("Host\n{names}\nEnter a guest number to remove them for this session."), 3)
                else {
                    return Ok(());
                };
                let mut g = self.play();
                if let Ok(n) = number.parse::<usize>()
                    && n > 0
                    && let Some(p) = g.session.world.party.players.get(n - 1)
                    && p.present()
                {
                    let id = p.id;
                    g.session.world.disconnect(n - 1, false);
                    g.lobby.live.remove(&id);
                    g.lobby.denied.push(id);
                }
                return Ok(());
            }
            6 => {
                self.play().end_party();
                return Ok(());
            }
            8 | 10 | 11 => {
                let Some(text) = self.prompt_party(
                    match tag {
                        8 => "Send chat",
                        10 => "Write in logbook",
                        _ => "Name selected piece",
                    },
                    "",
                    160,
                ) else {
                    return Ok(());
                };
                match tag {
                    8 => Command::Chat { text },
                    10 => Command::Write { text },
                    _ => Command::Rename { text },
                }
            }
            9 => Command::Point,
            20 | 21 => Command::Craft { kind: if tag == 20 { Aid::Bandage } else { Aid::Splint } },
            22..=25 => Command::Treat {
                kind: [Aid::Pressure, Aid::Bandage, Aid::Splint, Aid::Remove][tag as usize - 22],
                patient: None,
                part: None,
            },
            26 => Command::Cancel,
            27 => {
                if ask(self.mtm(), "Return to the start?", "All gear and your logbook stay here.", &["Respawn", "Cancel"], None, None) != 0
                {
                    return Ok(());
                }
                Command::Respawn
            }
            _ => return Ok(()),
        };
        let mut g = self.play();
        if g.lobby.client.is_some() {
            g.remote(op);
            return Ok(());
        }
        g.command(&mut Control::default(), "Host", op)
    }
}
impl WindowState {
    pub(super) fn remote_frame(&mut self, view: &IslandView) -> bool {
        let g = self.game.as_mut().unwrap();
        let Some(client) = &g.lobby.client else {
            if let Some(screen) = self.screen.take() {
                screen.removeFromSuperview();
                self.refresh_title = true;
            }
            return false;
        };
        let (v, data) = match client.frames.try_recv() {
            Ok(Ok(result)) => result,
            Err(TryRecvError::Empty) => return true,
            error => {
                let message = if let Ok(Err(e)) = error { e.0 } else { "Host closed the world".into() };
                g.end_party();
                g.session.world.actions.flash(message);
                return true;
            }
        };
        if data.is_empty() {
            return true;
        }
        let Some(image) = NSImage::initWithData(NSImage::alloc(), &NSData::with_bytes(&data)) else { return true };
        let screen = self.screen.get_or_insert_with(|| {
            let screen = NSImageView::initWithFrame(NSImageView::alloc(view.mtm()), view.bounds());
            screen.setImageScaling(NSImageScaling::ScaleAxesIndependently);
            screen.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable);
            view.addSubview(&screen);
            view.set_title("Hewn · Guest");
            screen
        });
        screen.setImage(Some(&image));
        let pixels = |i: usize| v["viewport"][i].as_f64().unwrap_or(1.).clamp(0.01, 16384.) as f32;
        g.remote_view = Viewport { pixels: v2(pixels(0), pixels(1)), scale: pixels(2) };
        let lock = v["locked"] == true;
        if lock != g.locked {
            capture_pointer(lock);
            g.locked = lock;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires Metal and local domain sockets"]
    fn live_agent() {
        std::thread::Builder::new()
            .stack_size(16 << 20)
            .spawn(|| {
                autoreleasepool(|_| {
                    let root = std::path::PathBuf::from(format!("/private/tmp/hewn-agent-test-{}", std::process::id()));
                    use std::os::unix::fs::DirBuilderExt;
                    std::fs::DirBuilder::new().mode(0o700).create(&root).unwrap();
                    std::fs::create_dir(root.join(".hewn")).unwrap();
                    let mut options = Options::new(["--scene".into(), "0".into()]).unwrap();
                    options.save_root = root.clone();
                    let mut g = Play::new(Session::new(options).unwrap());
                    assert!(g.session.display(640, 360));
                    g.lobby.agents = Some(Server::local_at(g.lobby.tx.clone(), root.join(".hewn")).unwrap());
                    g.hosting();
                    let host = g.session.player;
                    let pid = std::process::id().to_string();
                    let run = std::thread::spawn(move || {
                        let request = |args: &[&str]| {
                            let out = std::process::Command::new("Scripts/hewn-agent")
                                .env("HOME", &root)
                                .args(["--pid", &pid])
                                .args(args)
                                .output()
                                .unwrap();
                            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
                            serde_json::from_slice::<serde_json::Value>(&out.stdout).unwrap()
                        };
                        let join = request(&["join"]);
                        let initial = request(&["observe"]);
                        assert_eq!(initial["id"], join["id"]);
                        assert_ne!(initial["id"], "0");
                        let first = request(&["act", r#"{"op":"move","forward":-1,"right":0,"ticks":12}"#]);
                        assert_eq!(first["ticks_left"], 12);
                        let after = request(&["wait"]);
                        assert_ne!(initial["eye"]["at"], after["eye"]["at"]);
                        let state = request(&["act", r#"[{"op":"key","code":34,"down":true},{"op":"key","code":34,"down":false}]"#]);
                        assert_eq!(state["ui"]["open"], true);
                        let picture = request(&["snapshot", root.join("view.png").to_str().unwrap()]);
                        assert!(picture["png_bytes"].as_u64().unwrap() > 1024);
                        assert_eq!(request(&["cancel"])["status"], "cancelled");
                        request(&["leave"]);
                        assert_eq!(join["id"], request(&["join"])["id"]);
                        request(&["leave"]);
                        eprintln!("Guest capture in {}", root.display());
                    });
                    let start = Instant::now();
                    while !run.is_finished() {
                        assert!(start.elapsed().as_secs() < 45);
                        g.tick(1. / 120., NSEventModifierFlags::empty(), true).unwrap();
                        g.service();
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                    run.join().unwrap();
                    assert!(!g.session.ui.open && g.session.world.party.active == 0);
                    assert_eq!(g.session.player.p.xz(), host.p.xz());
                    assert!((g.session.player.p.y - host.p.y).abs() < 0.001);
                    g.lobby.net = Some(Server::host(g.lobby.tx.clone(), ([127, 0, 0, 1], 0).into()).unwrap());
                    let invite = &g.lobby.net.as_ref().unwrap().invite;
                    let client = Client::with_key(invite, "Friend", "local human input and capture test".into()).unwrap();
                    client.inputs.send(Command::Chat { text: "hello".into() }).unwrap();
                    let start = Instant::now();
                    loop {
                        assert!(start.elapsed().as_secs() < 15);
                        g.tick(1. / 120., NSEventModifierFlags::empty(), true).unwrap();
                        g.service();
                        if let Ok(res) = client.frames.try_recv() {
                            let (_, data) = res.unwrap();
                            if !data.is_empty() {
                                assert!(data.starts_with(&[255, 216]));
                                break;
                            }
                        }
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                    assert!(g.session.world.party.chat.back().unwrap().ends_with("hello"));
                    // Reconnect the local agent and require rendered frames from
                    // all six network guests while the host remains in the world.
                    let agent = g.session.world.party.players[0].id;
                    let mut join = mp::Packet::new("join");
                    join.name = "Codex".into();
                    g.process(agent, 0, true, join).unwrap();
                    let invite = &g.lobby.net.as_ref().unwrap().invite;
                    let peers: Vec<_> = (0..5)
                        .map(|i| {
                            Client::with_key(invite, &format!("Friend {i}"), format!("other guest joining for load test {i}")).unwrap()
                        })
                        .collect();
                    let mut ready = [false; 5];
                    let start = Instant::now();
                    while !ready.iter().all(|v| *v) {
                        assert!(start.elapsed().as_secs() < 20);
                        g.tick(1. / 120., NSEventModifierFlags::empty(), true).unwrap();
                        g.service();
                        let _ = client.frames.try_recv();
                        for (i, p) in peers.iter().enumerate() {
                            if let Ok(result) = p.frames.try_recv() {
                                ready[i] |= result.unwrap().1.starts_with(&[255, 216]);
                            }
                        }
                        std::thread::sleep(std::time::Duration::from_millis(3));
                    }
                    assert_eq!(g.session.world.party.players.iter().filter(|p| p.online).count(), 7);
                    let mut join = mp::Packet::new("join");
                    join.name = "Overflow".into();
                    assert!(g.process(88, 0, true, join).is_err());
                    eprintln!("All seats occupied. First frames in {:?}", start.elapsed());
                })
            })
            .unwrap()
            .join()
            .unwrap();
    }
}
