//! The window, its menus and input. `main` is the application entry.
pub use crate::session::*;
use crate::artifact::*;
use crate::control::Command;
use crate::breaking::Breaking;
use crate::limbing::Limbing;
use crate::mode::{Mode, Start};
use crate::error::{Error, Res, fail};
use crate::metal::{Commands, MTLCommandBuffer, MTLTexture, finish};
use crate::panel_layout::PanelLayout;
use crate::workbench::work;
use objc2::rc::{Retained, autoreleasepool};
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{ClassType, Message, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::*;
use objc2_core_foundation::{CGFloat, CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGAssociateMouseAndMouseCursorPosition;
use objc2_foundation::*;
use objc2_metal_kit::{MTKView, MTKViewDelegate};
use objc2_quartz_core::CAMetalDrawable;
use std::cell::RefCell;
use std::sync::mpsc::{Receiver,SyncSender,sync_channel,TryRecvError};
use crate::pipeline::Drawable;
use crate::profile::Phase;
use std::time::Instant;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Hardware key codes, independent of the keyboard layout.
#[path="guest.rs"]
mod guest;
mod key {
    macro_rules! keys { ($($name:ident $code:literal)*) => { $(pub const $name: u16 = $code;)* } }
    keys! { A 0 S 1 D 2 F 3 H 4 G 5 Z 6 X 7 C 8 V 9 B 11 Q 12 W 13 E 14 R 15 Y 16 T 17
            N1 18 N2 19 N3 20 N4 21 N5 23 EQUAL 24 N9 25 N7 26 MINUS 27 N8 28 O 31 U 32 I 34 P 35 RETURN 36 L 37 J 38 K 40 N 45 M 46
            TAB 48 SPACE 49 DELETE 51 ESCAPE 53 F5 96 F9 101 LEFT 123 RIGHT 124 DOWN 125 UP 126 }
}

/// A dialog that has to run after the game is released, since it
/// processes other events.
enum After { Nothing, Manage(u16), Edit(usize), Restart, Panel(PanelAction), Begin(Start) }

/// The game as the window drives it.
pub struct Play {
    /// Grab the pointer as soon as the main thread has the game back.
    seize: bool,
    remote_view:Viewport,
    guest_renderer:Option<crate::pipeline::RenderLane>,
    pub session: Session,
    lobby: crate::multiplayer::Lobby,
    inspector: Option<crate::observe::Inspector>,
    keys: [bool; 256],
    pub locked: bool,
    tour: bool,
    resume_lock: bool,
    last: f64,
    elapsed: f64,
    before_tour: Eye,
    frames: i32,
    tooltip: String,
    /// The last measured frame and its CPU milliseconds.
    previous: Option<(Submitted, f64)>,
    debt: f64,
}

/// Pointer grab and visibility follow this state exactly once per change.
fn capture_pointer(on: bool) {
    CGAssociateMouseAndMouseCursorPosition(!on);
    if on { NSCursor::hide(); } else { NSCursor::unhide(); }
}

fn pointer_position(view: &IslandView, location: CGPoint, viewport: Viewport) -> V2 {
    let p = view.convertPoint_fromView(location, None);
    let s = view.bounds().size;
    if s.width <= 0. || s.height <= 0. { return v2(-1., -1.); }
    let y = if view.isFlipped() { p.y } else { s.height - p.y };
    viewport.from_view(v2(p.x as f32, y as f32), v2(s.width as f32, s.height as f32))
}

impl Play {
    pub fn new(session: Session) -> Play {
        Play {
            guest_renderer:None, remote_view:Viewport::default(), lobby: Default::default(), inspector:None, keys: [false; 256], locked: false, tour: session.options.looping || session.options.live_test != 0, resume_lock: false,
            last: 0., debt: 0., elapsed: 0., before_tour: session.player, seize: false, frames: 0, tooltip: String::new(), previous: None, session,
        }
    }
    fn live(&self) -> bool { self.session.options.live_test != 0 }
    fn flash_error(&mut self, r: Res) { if let Err(e) = r { self.session.world.actions.flash(e.to_string()); } }
    fn release_keys(&mut self) { self.keys = [false; 256]; Limbing::cancel(&mut self.session.world); }
    fn title(&self) -> String {
        let s = &self.session;
        if s.options.tools { return "Hewn   ·   Tools sandbox   /   G mower   /   F shovel".into(); }
        if s.mode == Mode::War { return "Hewn   ·   War   /   Firing range   /   Game menu to change game".into(); }
        if s.world.terrain.is_some() {
            return format!("Hewn   ·   Valley {}   /   I inventory   /   B build   /   Game menu for worlds", s.options.world_seed);
        }
        let mode = &PLAY_MODES[s.slots.mode];
        format!("Hewn   ·   {}   /   {}", mode.title, mode.hint)
    }
    fn set_locked(&mut self, state: bool) {
        self.session.ui.locked = state;
        if self.locked == state { return; }
        self.locked = state;
        if self.session.world.party.active==0 {capture_pointer(state);}
        if !state {
            self.release_keys();
            let w = &mut self.session.world;
            w.tool.tipping = false;
            w.actions.release();
            w.meadow.mower.powered = false;
        }
    }
    fn stop_tour(&mut self) {
        if self.tour && !self.live() {
            self.tour = false;
            self.session.player = self.before_tour;
            self.session.walker = Walker::default();
        }
    }
    fn close_panel(&mut self) {
        self.session.ui.close();
        self.release_keys();
        self.set_locked(self.resume_lock || self.session.world.housing.active);
    }
    pub fn open_panel(&mut self, view:&IslandView,basket:i32,notes:bool){
        self.panel_for(Some(view),basket,notes);
    }
    fn panel_for(&mut self, view: Option<&IslandView>, basket: i32, notes: bool) {
        self.stop_tour();
        crate::handcraft::Carving::stop(&mut self.session.world);
        self.resume_lock = self.locked;
        self.set_locked(false);
        self.release_keys();
        let ui = &mut self.session.ui;
        ui.hidden = false;
        ui.show(&mut self.session.world, basket);
        ui.open = !notes;
        ui.notes = notes;
        if let Some(view)=view{self.refresh_pointer(view);}
    }
    fn refresh_pointer(&mut self, view: &IslandView) {
        // A drag started under the old layout could now be over a different
        // slot. Leave the object in place and refresh hover at the real cursor.
        self.session.ui.cancel();
        if !self.locked && let Some(window) = view.window() {
            self.session.ui.pointer = self.point(view, window.mouseLocationOutsideOfEventStream());
        }
    }
    /// Interface coordinates of a location in the window.
    fn point(&self, view: &IslandView, location: CGPoint) -> V2 {
        pointer_position(view, location, self.input_view())
    }
    /// Menu actions apply to a game at rest with its panels closed.
    fn prepare_menu_action(&mut self) {
        self.stop_tour();
        self.set_locked(false);
        self.release_keys();
        self.resume_lock = false;
        self.session.ui.close();
        self.session.ui.hidden = false;
    }
    fn open_inventory(&mut self, view: Option<&IslandView>) {
        if !self.session.ui.open { self.panel_for(view, -1, false); }
        self.session.ui.inventory(&mut self.session.world);
    }
    fn open_workshop(&mut self, view: Option<&IslandView>) {
        if !self.session.ui.open { self.panel_for(view, -1, false); }
        let Session { ui, world: w, player, .. } = &mut self.session;
        if ui.survival {
            ui.at_work(w, *player);
            return;
        }
        if w.notebook.job.active() || ui.bench.show_result || !ui.bench.draft.steps.is_empty() { ui.work_view(w); } else { ui.library(w); }
    }
    fn apply_view(&mut self, view: &IslandView, settings: DisplaySettings, aa: AA) {
        let relayout = settings.zoom != self.session.options.display.zoom;
        if !self.session.update_view(aa, settings) { return; }
        if !self.live() && bundled_game() {
            let defaults = NSUserDefaults::standardUserDefaults();
            defaults.setInteger_forKey(settings.zoom as isize, ns_string!("InterfaceSize"));
            defaults.setInteger_forKey(settings.render_scale as isize, ns_string!("WorldResolution"));
            defaults.setInteger_forKey(aa as isize, ns_string!("AntiAliasing"));
        }
        if relayout { self.refresh_pointer(view); }
        self.session.world.actions.flash(format!("World {}%    /    {}    /    Interface {}%", settings.render_scale, AA_NAMES[aa as usize], settings.zoom));
        self.last = seconds();
    }
    pub fn adjust_zoom(&mut self, view: &IslandView, step: i32) {
        let Options { display, aa, .. } = self.session.options;
        let zoom = if step == 0 { DisplaySettings::DEFAULT_ZOOM } else { clamp(display.zoom + step, DisplaySettings::MIN_ZOOM, DisplaySettings::MAX_ZOOM) };
        if zoom != display.zoom { self.apply_view(view, DisplaySettings { zoom, ..display }, aa); }
    }
    /// Take hold of the game that was chosen. The first screen stays until
    /// another world is there to replace it.
    fn choose(&mut self, start: Start) -> After {
        self.resume_lock = false;
        if start != Start::Peace || self.session.mode == Mode::War { return After::Begin(start); }
        self.close_panel();
        self.set_locked(true);
        After::Nothing
    }
    fn first_screen(&mut self) {
        crate::handcraft::Carving::stop(&mut self.session.world);
        Breaking::cancel(&mut self.session.world);
        self.prepare_menu_action();
        self.session.first_screen();
    }
    fn press_panel(&mut self, p: V2, twice: bool, alternate: bool, shift: bool) -> After {
        let Session { ui, world, player, .. } = &mut self.session;
        if let Some(title) = &ui.title { return title.at(p).map_or(After::Nothing, |s| self.choose(s)); }
        if ui.notes {
            if PanelLayout::CLOSE_BUTTON.contains(p) || PanelLayout::CRAFT_BUTTON.contains(p) { self.close_panel(); }
            return After::Nothing;
        }
        let action = ui.press(world, *player, p, twice, alternate, shift, self.keys[key::G as usize] || shift);
        if !ui.open { self.close_panel(); }
        After::Panel(action)
    }
    fn mouse_down(&mut self, view: Option<&IslandView>, p: V2, twice: bool, shift: bool) -> After {
        if self.live() { return After::Nothing; }
        if self.remote_pointer("down",p,V2::ZERO,twice,shift){return After::Nothing}
        if !self.locked && Limbing::cancel(&mut self.session.world) { return After::Nothing; }
        if self.session.world.carving.active() { return After::Nothing; }
        if self.session.ui.open || self.session.ui.notes { return self.press_panel(p, twice, false, shift); }
        let Session { ui, world: w, player, renderer, .. } = &mut self.session;
        if !self.locked {
            if w.body.inspect && w.body.practice && shift && w.drill.is_none() {
                let view = &renderer.hud.viewport;
                let p = (p - Viewport::CENTER) * (2. * view.scale / view.pixels.y);
                let camera = w.body.camera();
                let ray = camera.forward() + (camera.right() * p.x - camera.top() * p.y) * (camera.fov * PI / 360.).tan();
                let target = camera.p + ray * dot(w.body.pose[anatomy::HIPS].origin - camera.p, camera.forward());
                if Archery::incoming_at(w, target, ray) { w.actions.sound(Cue::Twang); } else { w.actions.flash("Need a bow and an arrow"); }
                return After::Nothing;
            }
            if !ui.hidden && !self.tour && !w.body.inspect {
                if PanelLayout::KIT_ENTRY.contains(p) { self.open_inventory(view); return After::Nothing; }
                if PanelLayout::WORK_ENTRY.contains(p) {
                    if ui.survival { self.panel_for(view,-1,false); self.session.ui.read_book(&mut self.session.world); }
                    else { self.open_workshop(view); }
                    return After::Nothing;
                }
            }
            self.stop_tour();
            self.set_locked(true);
            return After::Nothing;
        }
        if ui.survival && !w.housing.active && !valid_item(w.actions.held) && crate::joinery::station(w, *player) {
            self.open_workshop(view); return After::Nothing;
        }
        if !w.housing.active && !valid_item(w.actions.held) && !w.tool.equipped && !w.meadow.mower.equipped {
            let basket = Storage::target(w, *player);
            if basket >= 0 { self.panel_for(view, basket, false); return After::Nothing; }
        }
        Actions::use_(w, *player);
        After::Nothing
    }
    fn mouse_up(&mut self, p: V2, twice: bool, shift: bool) {
        if self.remote_pointer("up",p,V2::ZERO,twice,shift){return}
        let Session { ui, world, player, .. } = &mut self.session;
        if ui.open {
            ui.release(world, *player, p, twice, shift);
            if !ui.open { self.close_panel(); }
        } else if self.locked && !ui.notes { Actions::release_use(world, *player); }
    }
    fn right_mouse_down(&mut self, view: Option<&IslandView>, p: V2, twice: bool, shift: bool) -> After {
        if self.live() { return After::Nothing; }
        if self.remote_pointer("right_down",p,V2::ZERO,twice,shift){return After::Nothing}
        if Limbing::cancel(&mut self.session.world) { return After::Nothing; }
        if self.session.ui.open || self.session.ui.notes { return self.press_panel(p, twice, true, shift); }
        if !self.locked { return After::Nothing; }
        let w = &mut *self.session.world;
        if w.housing.active { Actions::build_mode(w); }
        else if w.actions.drawing_tool() { w.actions.release(); }
        else if w.actions.striking() || (!valid_item(w.actions.held) && !w.tool.equipped && !w.meadow.mower.equipped) { self.open_inventory(view); }
        else if w.tool.equipped { w.tool.tipping = true; w.tool.fling = shift; }
        After::Nothing
    }
    fn mouse_moved(&mut self, p: V2, delta: V2) {
        if self.remote_pointer("move",p,delta,false,false){return}
        let Session { ui, world: w, player, .. } = &mut self.session;
        if !self.locked { ui.pointer = p; }
        else if w.limbing.is_some() { return; }
        else if w.body.inspect {
            let orbit = w.body.orbit + delta.x * 0.006;
            w.body.orbit = orbit - TAU * (orbit / TAU).round();
        } else {
            player.yaw += delta.x * 0.0025;
            player.pitch = clamp(player.pitch - delta.y * 0.0025, -1.54, 1.54);
        }
    }
    fn mouse_dragged(&mut self, p: V2, delta: V2, shift: bool) {
        if self.remote_pointer("drag",p,delta,false,shift){return}
        if !self.session.ui.open { return self.mouse_moved(p, delta); }
        let Session { ui, world, .. } = &mut self.session;
        ui.shift(world, p, p - ui.pointer, self.keys[key::G as usize] || shift);
    }
    /// `notch` is set once per turn of a wheel or swipe on a trackpad.
    fn scroll(&mut self, p: V2, delta: f32, notch: bool, shift: bool) {
        if self.remote(Command::Scroll{x:p.x,y:p.y,delta,shift}){return}
        let Session { ui, world: w, .. } = &mut self.session;
        if ui.notes || w.limbing.is_some() { return; }
        if ui.hands.reading { if notch { ui.turn_leaf(w, if delta > 0. { -1 } else { 1 }); } }
        else if ui.open { ui.scroll(w, p, delta); }
        else if w.body.inspect { w.body.zoom = clamp(w.body.zoom - delta * 0.008, 0.30, 1.4); }
        else if self.locked && w.actions.striking() && !w.housing.active { if notch { Actions::turn_face(w, if delta > 0. { 1 } else { -1 }); } }
        else if w.housing.active && w.housing.free_build {
            w.housing.reach = clamp(w.housing.reach + if shift { 0.003 } else { 0.018 } * delta, 0.55, 3.2);
        }
    }
    fn work_key(&mut self, code: u16, shift: bool) -> After {
        use work::Op;
        let Session { ui, world: w, player, .. } = &mut self.session;
        let w = &mut **w;
        let d = if shift { -1 } else { 1 };
        match code {
            key::P => { ui.inventory(w); return After::Nothing; }
            key::UP | key::DOWN => { ui.library(w); ui.bench.browse(if code == key::UP { -1 } else { 1 }); return After::Nothing; }
            key::F => { ui.library(w); return After::Edit(0); }
            key::L | key::D => { ui.follow(w, code != key::D); return After::Nothing; }
            key::RETURN if ui.catalog => { ui.follow(w, true); return After::Nothing; }
            key::X => { ui.new_work(w, None); return After::Nothing; }
            _ => {}
        }
        if ui.catalog { ui.work_view(w); }
        let b = &mut ui.bench;
        match code {
            key::J | key::K => b.select(w, shift, if code == key::J { -1 } else { 1 }),
            key::S => {
                if b.show_result {
                    b.learn(w, *player);
                    b.refresh(w);
                    if b.show_result { return After::Nothing; }
                }
                return After::Edit(1);
            }
            key::C => return After::Edit(if shift { 3 } else { 2 }),
            key::U => b.learn(w, *player),
            key::A | key::I => if !b.following { b.append(code == key::I); },
            key::DELETE => ui.undo(w),
            key::N | key::M => if !b.following && !b.grouped() { b.show_result = false; b.placeholder(code == key::M, d); },
            key::O => {
                let n = Op::Guide as i32;
                b.operation(w, Op::ALL[((b.cursor.op as i32 + d + n) % n) as usize]);
                ui.using_tool = false;
            }
            key::R => ui.adjust(3, d),
            key::T => ui.adjust(1, d),
            key::Y => ui.adjust(2, d),
            key::LEFT | key::RIGHT => b.cursor.at.z += if code == key::LEFT { -1. } else { 1. } * if shift { 0.1 } else { 0.006 },
            key::EQUAL | key::MINUS => {
                let step = if shift && b.cursor.op != Op::Weave { 5 } else { 1 };
                ui.adjust(0, if code == key::EQUAL { step } else { -step });
            }
            key::V => ui.link(shift),
            key::Z => b.cursor.side = 1 - b.cursor.side,
            key::Q => b.motion = 1 + b.motion % 5,
            key::E => {
                let object = w.survival.inv.find_id(b.a);
                if let Some(a) = object && Actions::use_object(w, &a, Motion::from_index(b.motion as u32).unwrap_or_default(), work::nearest(&a, b.cursor.grip)) {
                    self.close_panel();
                    return After::Nothing;
                }
                ui.bench.status = "Choose an object you can hold".into();
            }
            key::RETURN | key::SPACE => { ui.apply(w, *player, shift); return After::Nothing; }
            _ => {}
        }
        ui.bench.refresh(w);
        After::Nothing
    }
    fn panel_key(&mut self, code: u16, shift: bool, repeat: bool) {
        let Session { ui, world: w, player, .. } = &mut self.session;
        let w = &mut **w;
        if matches!(code, key::ESCAPE | key::TAB | key::I | key::H) { return self.close_panel(); }
        if ui.notes { return; }
        if ui.hands.reading {
            match code {
                key::J => self.close_panel(),
                key::LEFT | key::UP => ui.turn_leaf(w,-1),
                key::RIGHT | key::DOWN => ui.turn_leaf(w,1),
                _ => {}
            }
            return;
        }
        if ui.field() && code == key::J { ui.read_book(w); return; }
        if ui.hands.station && code != key::Q { return; }
        match code {
            key::LEFT | key::A => ui.navigate(w, -1, 0),
            key::RIGHT | key::D => ui.navigate(w, 1, 0),
            key::DOWN | key::S => ui.navigate(w, 0, 1),
            key::UP | key::W => ui.navigate(w, 0, -1),
            key::R => ui.rotate(if shift { -0.48 } else { 0.48 }),
            key::DELETE => ui.back(),
            _ if repeat => {}
            key::Q => if ui.storing() { ui.toggle_side(w); } else if ui.survival { ui.read_book(w); } else { ui.library(w); },
            key::J | key::K => ui.cycle_object(w, if code == key::J { -1 } else { 1 }),
            key::U => ui.unlash(w),
            key::G => if ui.carried && ui.basket < 0 && ui.lineage.is_empty() {
                let object = ui.selected(w);
                if Actions::cast(w, *player, object.as_ref()) { self.close_panel(); }
            },
            key::X => ui.discard(w, *player, shift),
            key::RETURN | key::SPACE | key::E => {
                ui.primary(w, shift);
                if !ui.open { self.close_panel(); }
            }
            _ => {}
        }
    }
    /// Keys that turn a loose part while building without a frame.
    fn free_build_key(&mut self, code: u16, shift: bool) -> bool {
        let h = &mut self.session.world.housing;
        let axis = match code { key::R => Y, key::Y => Z, _ => X };
        match code {
            key::F if h.supports_snap() => h.next_fit(),
            key::H => { if h.supports_snap() { h.fit = Fit::Join; } h.hinged = !h.hinged; }
            key::R | key::Y | key::T if h.supports_snap() => h.tilt += axis * if shift { PI / 180. } else { PI / 12. },
            key::Y | key::T => h.tilt += axis * if shift { -PI / 24. } else { PI / 24. },
            _ => return false,
        }
        true
    }
    /// Keys of the body and forearm trials.
    fn trial_key(&mut self, code: u16, shift: bool) -> Option<After> {
        if let Some(view) = crate::breach::key(&mut self.session.world, code) {
            if let Some(eye) = view { self.session.player = eye; self.session.walker = Default::default(); }
            return Some(After::Nothing);
        }
        let w = &mut *self.session.world;
        if w.housing.active { return None; }
        let step = match code { key::J => -1, key::K => 1, _ => 0 };
        let body = &mut w.body;
        if body.active {
            let practice = body.practice;
            match code {
                key::Q => body.inspect = !body.inspect,
                key::M => {
                    // Muscles first, then what lies beneath, then skin again.
                    let same = body.inspect && body.inside && body.vascular == shift;
                    let deeper = same && !shift && body.peel == 0;
                    body.peel = deeper as u8;
                    (body.inside, body.vascular, body.inspect) = (!same || deeper, shift && !same, true);
                }
                key::R if practice && shift => return Some(After::Restart),
                key::R if practice => {
                    if Archery::incoming(w) { w.actions.sound(Cue::Twang); }
                    else { w.actions.flash(if w.actions.bow.drawing { "Lower the bow first" } else { "Need a bow and an arrow" }); }
                }
                _ if step != 0 && (practice || body.inspect) => {
                    let n = anatomy::TARGET_COUNT as i32;
                    body.target = (body.target as i32 + step).rem_euclid(n) as _;
                }
                _ => return self.arm_key(code, shift, step),
            }
            return Some(After::Nothing);
        }
        self.arm_key(code, shift, step)
    }
    fn arm_key(&mut self, code: u16, shift: bool, step: i32) -> Option<After> {
        let w = &mut *self.session.world;
        if !w.arm.active || (code != key::R && step == 0) { return None; }
        if step != 0 { w.arm.lane = (w.arm.lane + step).rem_euclid(Forearm::LANE_COUNT); }
        else if shift { return Some(After::Restart); }
        else if w.arm.inspecting || w.arm.turn > 0. { w.actions.flash("Q   Return the arm to rest first"); }
        else if w.actions.striking() { w.actions.flash("Equip the bow to try a shot"); }
        else if Archery::incoming(w) { w.actions.sound(Cue::Twang); }
        else { w.actions.flash(if w.actions.bow.drawing || w.arm.reach > 0. { "Lower the bow first" } else { "Need a bow and an arrow" }); }
        Some(After::Nothing)
    }
    fn key_down(&mut self, view: Option<&IslandView>, code: u16, shift: bool, repeat: bool) -> After {
        if self.live() { return After::Nothing; }
        if self.remote(Command::Key{code,down:true,shift,repeat}){return After::Nothing}
        if self.session.world.breaking.is_some() && repeat { return After::Nothing; }
        if self.session.world.limbing.is_some() && code != key::F5 {
            if repeat { return After::Nothing; }
            Limbing::cancel(&mut self.session.world);
            if matches!(code, key::E | key::ESCAPE) { return After::Nothing; }
        }
        if self.session.world.carving.active() && code != key::F5 {
            if matches!(code, key::ESCAPE | key::SPACE | key::W | key::A | key::S | key::D | key::TAB | key::I) {
                crate::handcraft::Carving::stop(&mut self.session.world);
            }
            return After::Nothing;
        }
        if let Some(title) = &mut self.session.ui.title {
            match code {
                key::UP => title.step(-1, 0),
                key::DOWN | key::TAB => title.step(1, 0),
                key::LEFT => title.step(0, -1),
                key::RIGHT => title.step(0, 1),
                key::RETURN | key::SPACE if !repeat => { let s = title.pick; return self.choose(s); }
                key::ESCAPE => self.close_panel(),
                _ => {}
            }
            return After::Nothing;
        }
        if self.session.ui.bench.open {
            if code == key::ESCAPE || code == key::TAB { self.close_panel(); return After::Nothing; }
            if code == key::G { self.keys[code as usize] = true; }
            if repeat && !matches!(code, key::R | key::Y | key::T | key::LEFT | key::RIGHT) { return After::Nothing; }
            return self.work_key(code, shift);
        }
        if repeat && !self.session.ui.open { return After::Nothing; }
        if code == key::J && !self.session.world.body.inspect && self.session.ui.survival && !self.session.ui.open && !self.session.world.meadow.mower.equipped {
            self.panel_for(view,-1,false);
            let s = &mut self.session;
            s.ui.read_book(&mut s.world);
            return After::Nothing;
        }
        if code == key::P { self.open_workshop(view); return After::Nothing; }
        if !self.session.ui.open && self.session.world.housing.free_build && self.free_build_key(code, shift) { return After::Nothing; }
        if self.session.ui.open || self.session.ui.notes { self.panel_key(code, shift, repeat); return After::Nothing; }
        let s = &mut self.session;
        if s.world.party.hosting && matches!(code,key::N7|key::N8|key::N9|key::F9|key::T) {return After::Nothing;}
        // A key beside the ones that choose a tool must not end a battle.
        if s.mode == Mode::War && matches!(code,key::N7|key::N8|key::N9|key::F5|key::F9|key::T) {return After::Nothing;}
        if view.is_none() && matches!(code,key::F5|key::L|key::V|key::O|key::T|key::N7|key::N8|key::N9|key::F9){return After::Nothing;}
        let housing = &mut s.world.housing;
        match code {
            key::ESCAPE => { if housing.active { housing.toggle(); } else { self.set_locked(false); } return After::Nothing; }
            key::T => {
                if self.tour { self.stop_tour(); return After::Nothing; }
                if housing.active { housing.toggle(); }
                self.before_tour = s.player;
                self.set_locked(false);
                self.elapsed = 0.;
                self.tour = true;
                return After::Nothing;
            }
            key::TAB | key::I | key::H => { self.panel_for(view, -1, code == key::H); return After::Nothing; }
            key::U => { s.ui.hidden = !s.ui.hidden; return After::Nothing; }
            key::L => { s.renderer.look = (s.renderer.look + 1) % 4; return After::Nothing; }
            key::V => { s.renderer.inspect = (s.renderer.inspect + 1) % 4; return After::Nothing; }
            key::O => {
                let (display, aa) = (s.options.display, (s.options.aa + 1) % AA_NAMES.len() as i32);
                if let Some(view)=view {self.apply_view(view, display, aa);}
                return After::Nothing;
            }
            _ => {}
        }
        self.stop_tour();
        match code {
            key::N7 | key::N8 | key::N9 | key::F9 => {
                self.session.world.actions.release();
                self.release_keys();
                return After::Manage(code);
            }
            key::F5 => return After::Manage(code),
            _ => {}
        }
        if let Some(after) = self.trial_key(code, shift) { return after; }
        if let Some(k) = self.keys.get_mut(code as usize) { *k = true; }
        self.world_key(view, code, shift);
        After::Nothing
    }
    fn world_key(&mut self, view: Option<&IslandView>, code: u16, shift: bool) {
        let powered = self.session.powered();
        let Session { ui, world: w, player, walker, options, .. } = &mut self.session;
        let (w, eye) = (&mut **w, *player);
        match code {
            key::N1 | key::N2 | key::N3 | key::N4 | key::N5 => { Interface::quick_use(w, if code == key::N5 { 4 } else { (code - key::N1) as i32 }); }
            key::E if !w.housing.active => {
                if shift { Actions::recover_chip(w, eye, false); return; }
                if ui.survival && crate::joinery::station(w,eye) { self.open_workshop(view); return; }
                let id = Storage::target(w, eye);
                if id >= 0 { self.panel_for(view, id, false); return; }
                let moving = [key::W, key::A, key::S, key::D].iter().any(|&k| self.keys[k as usize]);
                if moving || walker.swimming || walker.airborne || !(Limbing::press(w, eye) || Breaking::press(w, eye)) { Actions::interact(w, eye); }
            }
            key::B => {
                w.body.inspect = false;
                Actions::build_mode(w);
                w.housing.free_build = w.housing.active && !shift;
            }
            key::N if ui.survival => {
                if shift { ui.home_hints = !ui.home_hints; }
                else if !w.home.marked() { if !w.housing.active { ui.make_site(w,eye,Form::Bench); } }
                else if w.housing.survey { w.housing.toggle(); }
                else {
                    ui.home_hints = true;
                    Home::work(w, eye);
                    if w.housing.survey { self.set_locked(true); }
                }
            }
            key::Q => {
                if w.housing.active { w.housing.cycle(); }
                else if w.arm.active && !w.actions.bow.drawing && !w.actions.striking() { w.arm.inspecting = !w.arm.inspecting; }
            }
            key::R => if w.housing.active { w.housing.rotate(); },
            key::X => {
                if w.housing.active { Actions::build(w, eye, true); }
                else if w.survival.inv.hauled().is_some() { Actions::set_down(w, eye); }
                else if w.home.aimed(w, eye) { Home::pack_up(w, eye); }
                else if Storage::target(w, eye) >= 0 {
                    if Storage::dismantle(w, eye) { w.actions.sound(Cue::Knock); }
                    let feedback = w.storage.feedback.clone();
                    w.actions.flash(feedback);
                }
            }
            key::C if ui.survival && !w.housing.active => self.open_workshop(view),
            key::C if !w.housing.active => {
                self.open_workshop(view);
                let Session { ui, world, .. } = &mut self.session;
                ui.bench.guide(world, "basket");
                ui.work_view(world);
            }
            key::SPACE => {
                let mower = &mut w.meadow.mower;
                if mower.equipped { mower.powered = !mower.powered; } else { walker.jump(w); }
            }
            key::F if options.tools => {
                let equip = !w.tool.equipped;
                if Actions::equip(w, Item::Count) { w.tool.equipped = equip; w.tool.primitive = false; }
            }
            key::F => { Actions::equip(w, Item::Spade); }
            key::G if !options.tools && !w.housing.active => {
                let object = w.survival.inv.find(if valid_item(w.actions.held) { w.actions.held } else { Item::Stone });
                Actions::cast(w, eye, object.as_ref());
            }
            key::M | key::G => {
                if !powered {
                    w.actions.flash("Powered equipment is available in the tools sandbox");
                    return;
                }
                let equip = !w.meadow.mower.equipped || code == key::G;
                if Actions::equip(w, Item::Count) {
                    let m = &mut w.meadow.mower;
                    (m.equipped, m.primed, m.powered) = (equip, false, false);
                    if code == key::G { *player = w.grass_camera(0.); *walker = Walker::default(); }
                }
            }
            key::J | key::K => {
                let m = &mut w.meadow.mower;
                m.clearance = if code == key::J { max(0.045, m.clearance - 0.025) } else { min(0.237, m.clearance + 0.025) };
            }
            _ => {}
        }
    }
    /// Wall time is credited once. Limit catch-up per presentation while
    /// retaining every outstanding tick, including after a slow collision.
    fn advance(&mut self, now: f64, flags: NSEventModifierFlags) -> Res<f64> {
        let interval = if self.last == 0. { 0. } else { (now-self.last).max(0.) };
        self.last = now;
        if self.live() {
            self.tick(1. / self.session.options.fps as f64, flags,true)?;
        } else {
            self.debt += interval;
            let count = ((self.debt * 120. + 1e-8) as usize).min(6);
            if count == 0 && self.frames == 0 { self.tick(0.,flags,true)?; }
            for i in 0..count {
                self.tick(1. / 120.,flags,i+1==count)?;
                self.debt -= 1. / 120.;
            }
        }
        Ok(interval)
    }
    fn tick(&mut self, step: f64, flags: NSEventModifierFlags,publish:bool) -> Res {
        if self.session.world.party.hosting && self.session.ui.open && self.session.ui.basket>=0 &&
            self.session.ui.basket!=Storage::target(&self.session.world,self.session.player){
            self.session.ui.close();
            self.release_keys();
        }
        self.elapsed += step;
        // Slow motion stretches the whole world, not only the fragments.
        let step = step * self.session.world.ordnance.pace as f64;
        let dt = step as f32;
        let down = |k: u16| self.keys[k as usize] as i32 as f32;
        let turn = v2(down(key::RIGHT) - down(key::LEFT), down(key::UP) - down(key::DOWN));
        let axes = v2(down(key::D) - down(key::A), down(key::W) - down(key::S));
        let game = &mut self.session;
        game.world.housing.assist = !flags.contains(NSEventModifierFlags::Option);
        if game.ui.open || game.ui.notes {game.world.body.effort=0.;game.world.body.moving=0.;}
        if self.tour {
            game.time += dt;
            if game.options.live_test != 0 {
                let t = self.frames as f32 / game.options.live_test as f32;
                game.player = game.animate(t, 1. / game.options.fps as f32)?;
            } else {
                game.player = game.world.camera(0.5 - 0.5 * (self.elapsed * 0.32).cos() as f32);
                game.world.display_tick(game.player, step,publish);
            }
        } else if game.world.carving.active() || (game.world.party.hosting && (game.ui.open || game.ui.notes)) {
            game.time += dt;
            game.world.display_tick(game.player, step,publish);
        } else if !game.ui.open && !game.ui.notes {
            game.time += dt;
            let eye = &mut game.player;
            eye.yaw += 1.7 * dt * turn.x;
            eye.pitch = clamp(eye.pitch + 1.5 * dt * turn.y, -1.54, 1.54);
            game.walker.advance(&mut game.world, eye, axes, flags.contains(NSEventModifierFlags::Shift), flags.contains(NSEventModifierFlags::Control), dt);
            game.world.display_tick(*eye, step,publish);
        } else {
            game.world.actions.notice = max(0., game.world.actions.notice - dt);
            game.world.display_tick(game.player, 0.,publish);
        }
        Ok(())
    }
    fn simulate(&mut self, drawable: Drawable, now: f64, flags: NSEventModifierFlags, stamp: Stamp) -> Res<bool> {
        let begin = seconds();
        self.service();
        let interval = self.advance(now,flags)?;
        let texture = drawable.0.texture();
        let (width,height) = (texture.width() as i32, texture.height() as i32);
        self.session.renderer.drain()?;
        if !self.session.display(width,height) { return Ok(false); }
        let live = self.session.options.live_test;
        let game = &mut self.session;
        game.ui.locked = self.locked || live != 0;
        let overlay = (!self.tour || game.options.hud).then_some(&game.ui);
        let eye = game.world.carving.view(game.player);
        let (cmd,mut snapshot) = game.renderer.prepare_frame(&game.world,eye,game.time,&texture,overlay,0)?;
        snapshot.collected=stamp.frame;
        snapshot.oldest=stamp.oldest;
        let hint = if overlay.is_none_or(|ui| ui.hidden) { "" } else { game.renderer.hud.full_label.as_str() };
        if self.tooltip != hint { self.tooltip = hint.into(); }
        if let Some(i) = &mut self.inspector {
            // Capture has to append its blit after this exact scene.
            game.renderer.encode(&cmd,&texture,&snapshot)?;
            i.poll(game,&cmd,&texture,self.frames,interval);
            cmd.presentDrawable(ProtocolObject::from_ref(&*drawable.0));
            cmd.commit();
        } else {
            game.renderer.publish(cmd.clone(),snapshot,texture,Some(drawable))?;
        }
        let cpu = (seconds() - begin) * 1000.;
        self.frames += 1;
        if live == 0 { return Ok(false); }
        if let Some((Submitted(previous), cpu)) = self.previous.take() {
            finish(&previous)?;
            if self.frames > 1 {
                let gpu = (previous.GPUEndTime() - previous.GPUStartTime()) * 1000.;
                self.session.times.push(FrameTime { cpu, gpu, wall: interval * 1000. });
            }
        }
        let done = self.frames > live;
        if done {
            self.session.renderer.drain()?;
            finish(&cmd)?;
            self.session.stats()?;
            crate::profile::report();
        }
        self.previous = Some((Submitted(cmd), cpu));
        Ok(done)
    }
}

// SAFETY: the coordinator only queries or waits on the previous command,
// after ownership of the renderer has come back from its submitting thread.
struct Submitted(Commands);
unsafe impl Send for Submitted {}

enum Input {
    Motion(V2,V2,Option<bool>),
    Release(u16),
    Scroll(V2,f32,bool,bool),
}
impl Input {
    fn apply(self, game: &mut Play) {
        match self {
            Self::Motion(p,d,None) => game.mouse_moved(p,d),
            Self::Motion(p,d,Some(shift)) => game.mouse_dragged(p,d,shift),
            Self::Release(code) => {
                if game.remote(Command::Key{code,down:false,shift:false,repeat:false}){return}
                if let Some(k) = game.keys.get_mut(code as usize) { *k = false; }
                if code == key::E { Limbing::release(&mut game.session.world); Breaking::release(&mut game.session.world); }
            }
            Self::Scroll(p,d,notch,shift) => game.scroll(p,d,notch,shift),
        }
    }
}

struct Stamp { frame:Option<Instant>, oldest:Option<Instant> }
struct Request {
    stamp:Stamp,
    game: Box<Play>, drawable: Option<Drawable>, now: f64, flags: NSEventModifierFlags, inputs: Vec<Input>,
}
enum Ready {
    Solo(Box<Play>),
    Hosting(std::sync::Arc<std::sync::Mutex<Option<Box<Play>>>>),
}
struct Response { game: Ready, result: Res<bool>, inputs: Vec<Input> }
/// Exactly one owner. Rare synchronous AppKit actions (menus and dialogs)
/// take the owner at a tick boundary after draining older input in order.
pub struct WindowState {
    screen:Option<Retained<NSImageView>>,
    game: Option<Box<Play>>, send: Option<SyncSender<Request>>, receive: Receiver<Response>,
    worker: Option<std::thread::JoinHandle<()>>, inputs: Vec<Input>, spare: Vec<Input>,
    oldest: Option<Instant>, transaction: Option<Receiver<Response>>, refresh_title: bool,
    tooltip: String, viewport: Viewport, size: (i32,i32), result: Res<bool>,
}
impl WindowState {
    fn new(game: Play) -> Self {
        let (send,rx) = sync_channel::<Request>(1);
        let (tx,receive) = sync_channel(1);
        let worker = std::thread::Builder::new().name("hewn-simulation".into()).stack_size(16<<20).spawn(move || {
            while let Ok(Request {mut game,drawable,now,flags,mut inputs,stamp}) = rx.recv() {
                let result = autoreleasepool(|_| {
                    for event in inputs.drain(..) { event.apply(&mut game); }
                    match drawable {
                        Some(drawable)=>game.simulate(drawable,now,flags,stamp),
                        None=>{game.service();game.advance(now,flags).map(|_|false)}
                    }
                });
                if game.session.world.party.hosting && result.is_ok() {
                    // While AppKit has no drawable (including an occluded window),
                    // keep advancing the same simulation on its existing thread.
                    // The main thread takes ownership back between complete ticks.
                    let cell=std::sync::Arc::new(std::sync::Mutex::new(Some(game)));
                    let idle=std::sync::Arc::downgrade(&cell);
                    if tx.send(Response{game:Ready::Hosting(cell),result,inputs}).is_err(){break}
                    while let Some(cell)=idle.upgrade(){
                        let mut guard=cell.lock().unwrap();
                        let Some(game)=guard.as_mut() else{break};
                        if seconds()-game.last>=1./120. {
                            autoreleasepool(|_|{
                                game.service();
                                let r=game.advance(seconds(),flags).map(|_|());
                                game.flash_error(r);
                            });
                        }
                        drop(guard);
                        drop(cell);
                        std::thread::sleep(std::time::Duration::from_millis(2));
                    }
                }else if tx.send(Response {game:Ready::Solo(game),result,inputs}).is_err() { break; }
            }
        }).expect("start simulation coordinator");
        Self { screen:None,oldest:None,transaction:None,refresh_title:false,game:Some(Box::new(game)),send:Some(send),receive,worker:Some(worker),inputs:Vec::with_capacity(128),
            spare:Vec::with_capacity(128),tooltip:String::new(),viewport:Viewport::default(),size:(0,0),result:Ok(false) }
    }
    fn manage(&mut self, run:impl FnOnce(&mut Play) -> Res + Send + 'static) {
        self.acquire();
        let mut game = self.game.take().unwrap();
        let inputs = std::mem::take(&mut self.spare);
        let result = self.result.clone();
        self.transaction = Some(crate::scheduler::transaction(move || autoreleasepool(|_| {
            let change = game.session.renderer.drain().and_then(|_| run(&mut game));
            game.flash_error(change);
            game.session.ui.locked = game.locked;
            game.last = seconds();
            Response { game:Ready::Solo(game), inputs, result }
        })));
    }
    fn accept(&mut self, response:Response) {
        self.refresh_title |= self.transaction.take().is_some();
        self.game = match response.game{
            Ready::Solo(game)=>Some(game),
            Ready::Hosting(cell)=>cell.lock().unwrap().take(),
        };
        self.result = response.result;
        self.spare = response.inputs;
        // The pointer belongs to the main thread, which is this one.
        if let Some(g) = &mut self.game && std::mem::take(&mut g.seize) { g.set_locked(true); }
    }
    fn acquire(&mut self) -> &mut Box<Play> {
        if self.game.is_none() {
            let _wait = Phase::Wait.begin();
            let response = self.transaction.as_ref().unwrap_or(&self.receive).recv().expect("session worker stopped");
            self.accept(response);
        }
        let game = self.game.as_mut().unwrap();
        for event in self.inputs.drain(..) { event.apply(game); }
        game
    }
    fn stamp(&mut self) { if crate::profile::enabled() { self.oldest.get_or_insert_with(Instant::now); } }
    fn input(&mut self, event:Input) {
        self.stamp();
        if self.inputs.len() == 128 { self.acquire(); }
        if let Some(game) = &mut self.game {
            for prior in self.inputs.drain(..) { prior.apply(game); }
            event.apply(game);
        } else { self.inputs.push(event); }
    }
    fn park_host(&mut self){
        if !self.game.as_ref().is_some_and(|g|g.session.world.party.hosting){return}
        let request=Request{game:self.game.take().unwrap(),stamp:Stamp{frame:None,oldest:None},drawable:None,
            now:seconds(), flags:NSEventModifierFlags::empty(),inputs:std::mem::take(&mut self.inputs)};
        if let Err(e)=self.send.as_ref().unwrap().send(request){self.game=Some(e.0.game);}
    }
    fn draw(&mut self, view:&IslandView, app:&mut crate::profile::Span) -> Res<bool> {
        if self.game.is_none() {
            match self.transaction.as_ref().unwrap_or(&self.receive).try_recv() {
                Ok(response) => self.accept(response),
                Err(TryRecvError::Empty) => { app.busy(); return Ok(false); }
                Err(TryRecvError::Disconnected) => fail!("Simulation worker stopped"),
            }
        }
        if self.result.clone()? { return Ok(true); }
        if self.remote_frame(view){return Ok(false)}
        let game = self.game.as_ref().unwrap();
        if self.refresh_title {
            view.set_title(&game.title());
            self.refresh_title = false;
        }
        if self.tooltip != game.tooltip {
            self.tooltip.clone_from(&game.tooltip);
            view.setToolTip((!self.tooltip.is_empty()).then(|| NSString::from_str(&self.tooltip)).as_deref());
        }
        let Some(drawable) = app.drawable(|| view.currentDrawable()) else {
            self.park_host();
            return Ok(false)
        };
        let texture = drawable.texture();
        let size = (texture.width() as i32,texture.height() as i32);
        if self.size != size {
            let game = self.acquire();
            if !game.session.display(size.0,size.1) { return Ok(false); }
            game.refresh_pointer(view);
            self.viewport = game.session.renderer.hud.viewport;
            self.size = size;
        }
        std::mem::swap(&mut self.inputs,&mut self.spare);
        let stamp = Stamp { frame:crate::profile::enabled().then(Instant::now), oldest:self.oldest.take() };
        let request = Request { stamp, game:self.game.take().unwrap(), drawable:Some(Drawable(drawable)),
            now:seconds(),flags:NSEvent::modifierFlags_class(),inputs:std::mem::take(&mut self.spare) };
        self.send.as_ref().unwrap().send(request).map_err(|_| Error::new("Simulation worker stopped"))?;
        Ok(false)
    }
}
impl Drop for WindowState {
    fn drop(&mut self) {
        if let Some(tx) = self.transaction.take() {
            let _ = tx.recv();
        } else if self.game.is_none() {
            // Release the parked host before joining its worker. A response
            // left in the channel would keep the idle tick loop alive.
            drop(self.receive.recv());
        }
        self.send.take();
        if let Some(worker) = self.worker.take() { let _ = worker.join(); }
    }
}

define_class!(
    // SAFETY: MTKView supports subclassing, and IslandView has no Drop.
    #[unsafe(super(MTKView, NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "HewnIslandView"]
    // Boxed because an instance variable may be aligned to 8 bytes at most.
    #[ivars = RefCell<WindowState>]
    pub struct IslandView;

    unsafe impl NSObjectProtocol for IslandView {}

    unsafe impl MTKViewDelegate for IslandView {
        #[unsafe(method(mtkView:drawableSizeWillChange:))]
        fn resized(&self, _view: &MTKView, _size: CGSize) {}
        #[unsafe(method(drawInMTKView:))]
        fn draw(&self, _view: &MTKView) {
            autoreleasepool(|_| {
                // A dialog opened by the game can also ask for a frame.
                let Ok(mut play) = self.ivars().try_borrow_mut() else { return };
                let mut app = Phase::App.begin();
                let done = play.draw(self,&mut app);
                drop(play);
                match done {
                    Ok(false) => {}
                    Ok(true) => if let Some(window) = self.window() { window.close(); },
                    Err(e) => { eprintln!("{e}"); std::process::exit(2); }
                }
            });
        }
    }

    unsafe impl NSWindowDelegate for IslandView {
        #[unsafe(method(windowDidChangeScreen:))]
        fn screen_changed(&self, _n: &NSNotification) { self.update_refresh(); }
        #[unsafe(method(windowDidResignKey:))]
        fn resigned(&self, _n: &NSNotification) {
            let mut play = self.play();
            play.remote(Command::Cancel);
            play.session.ui.cancel();
            play.resume_lock = false;
            play.set_locked(false);
            play.release_keys();
            drop(play);
            self.ivars().borrow_mut().park_host();
        }
        #[unsafe(method(windowWillClose:))]
        fn closing(&self, _n: &NSNotification) {
            self.play().end_party();
            self.play().set_locked(false);
            let _ = self.play().session.renderer.drain();
            NSApplication::sharedApplication(self.mtm()).terminate(None);
        }
    }

    unsafe impl NSMenuItemValidation for IslandView {
        #[unsafe(method(validateMenuItem:))]
        fn validate(&self, item: &NSMenuItem) -> bool { self.validate_item(item) }
    }

    unsafe impl NSMenuDelegate for IslandView {
        #[unsafe(method(menuNeedsUpdate:))]
        fn menu_update(&self, menu: &NSMenu) {
            let play = self.play();
            let size = play.session.renderer.frame.size;
            if size.width != 0 && let Some(item) = menu.itemAtIndex(0) {
                item.setTitle(&NSString::from_str(&format!("Display  {} × {}   ·   Interface  {}%", size.width, size.height, play.session.options.display.zoom)));
            }
        }
    }

    impl IslandView {
        #[unsafe(method(acceptsFirstResponder))]
        fn first_responder(&self) -> bool { true }
        #[unsafe(method(performKeyEquivalent:))]
        fn key_equivalent(&self, e: &NSEvent) -> bool {
            // Also support Command-Plus on shifted and keypad layouts.
            use NSEventModifierFlags as Flags;
            let flags = e.modifierFlags() & (Flags::Command | Flags::Control | Flags::Option);
            if e.r#type() == NSEventType::KeyDown && flags == Flags::Command && e.characters().is_some_and(|c| c.to_string() == "+") {
                self.play().adjust_zoom(self, 5);
                true
            } else { unsafe { msg_send![super(self), performKeyEquivalent: e] } }
        }
        #[unsafe(method_id(hitTest:))]
        fn hit_test(&self,p:CGPoint)->Option<Retained<NSView>>{
            let hit:Option<Retained<NSView>>=unsafe{msg_send![super(self),hitTest:p]};
            if hit.is_some() && self.ivars().try_borrow().is_ok_and(|s|s.screen.is_some()) {
                Some(self.as_super().as_super().retain())
            }else{hit}
        }
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, e: &NSEvent) {
            self.ivars().borrow_mut().stamp();
            let after = { let mut g = self.play(); let p = g.point(self, e.locationInWindow()); g.mouse_down(Some(self), p, e.clickCount() == 2, shift(e)) };
            self.follow_up(after, e);
        }
        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, e: &NSEvent) {
            let mut g = self.play();
            let p = g.point(self, e.locationInWindow());
            g.mouse_up(p, e.clickCount() == 2, shift(e));
        }
        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, e: &NSEvent) {
            let after = { let mut g = self.play(); let p = g.point(self, e.locationInWindow()); g.right_mouse_down(Some(self), p, e.clickCount() == 2, shift(e)) };
            self.follow_up(after, e);
        }
        #[unsafe(method(rightMouseUp:))]
        fn right_mouse_up(&self, _e: &NSEvent) {
            let mut g = self.play();
            if g.remote_pointer("right_up",V2::ZERO,V2::ZERO,false,false){return}
            g.session.ui.cancel();
            g.session.world.tool.tipping = false;
        }
        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, e: &NSEvent) {
            self.queue_pointer(e,|p| Input::Motion(p,delta(e),None));
        }
        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, e: &NSEvent) {
            self.queue_pointer(e,|p| Input::Motion(p,delta(e),Some(shift(e))));
        }
        #[unsafe(method(rightMouseDragged:))]
        fn right_mouse_dragged(&self, e: &NSEvent) { self.mouseDragged(e); }
        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, e: &NSEvent) {
            let y = e.scrollingDeltaY();
            let notch = e.phase() == NSEventPhase::Began || (!e.hasPreciseScrollingDeltas() && y != 0.);
            self.queue_pointer(e,|p| Input::Scroll(p,y as f32,notch,shift(e)));
        }
        #[unsafe(method(keyDown:))]
        fn key_down(&self, e: &NSEvent) {
            self.ivars().borrow_mut().stamp();
            let after = self.play().key_down(Some(self), e.keyCode(), shift(e), e.isARepeat());
            self.follow_up(after, e);
        }
        #[unsafe(method(flagsChanged:))]
        fn flags_changed(&self,e:&NSEvent){
            let f=e.modifierFlags();
            self.play().remote(Command::Modifiers{run:shift(e),crouch:f.contains(NSEventModifierFlags::Control),precision:f.contains(NSEventModifierFlags::Option)});
        }
        #[unsafe(method(keyUp:))]
        fn key_up(&self, e: &NSEvent) { self.ivars().borrow_mut().input(Input::Release(e.keyCode())); }

        #[unsafe(method(zoomInterface:))]
        fn zoom_interface(&self, item: &NSMenuItem) { self.play().adjust_zoom(self, item.tag() as i32); }
        #[unsafe(method(renderScale:))]
        fn render_scale(&self, item: &NSMenuItem) {
            let mut g = self.play();
            let Options { display, aa, .. } = g.session.options;
            g.apply_view(self, DisplaySettings { render_scale: item.tag() as i32, ..display }, aa);
        }
        #[unsafe(method(setAA:))]
        fn set_aa(&self, item: &NSMenuItem) {
            let mut g = self.play();
            let display = g.session.options.display;
            g.apply_view(self, display, item.tag() as i32);
        }
        #[unsafe(method(chooseBody:))]
        fn choose_body(&self, item: &NSMenuItem) {
            let mut g = self.play();
            let build = crate::skin::Build::from_index(item.tag() as usize);
            g.session.options.build = build;
            g.session.world.chosen = build;
            if !g.live() && bundled_game() { NSUserDefaults::standardUserDefaults().setInteger_forKey(item.tag(), ns_string!("Body")); }
        }
        #[unsafe(method(resetDisplay:))]
        fn reset_display(&self, _sender: Option<&AnyObject>) { self.play().apply_view(self, DisplaySettings::default(), AA_MSAA); }
        #[unsafe(method(quitGame:))]
        fn quit_game(&self,_sender:Option<&AnyObject>){
            self.play().end_party();
            NSApplication::sharedApplication(self.mtm()).terminate(None);
        }
        #[unsafe(method(multiplayer:))]
        fn multiplayer(&self,item:&NSMenuItem){if let Err(e)=self.party_menu(item.tag()){self.play().session.world.actions.flash(e.0);}}
        #[unsafe(method(toggleInspection:))]
        fn toggle_inspection(&self,_sender: Option<&AnyObject>){
            let mut g=self.play();
            if g.inspector.take().is_none(){
                match crate::observe::Inspector::start() {
                    Ok(i)=>g.inspector=Some(i),
                    Err(e)=>g.session.world.actions.flash(e.0),
                }
            }
            self.setFramebufferOnly(g.inspector.is_none());
        }
        #[unsafe(method(toggleEstimate:))]
        fn toggle_estimate(&self, _sender: Option<&AnyObject>) {
            let mut g = self.play();
            let Session { ui, world, .. } = &mut g.session;
            world.actions.estimates = !world.actions.estimates;
            if ui.working() { ui.bench.refresh(world); }
        }
        #[unsafe(method(fullScreen:))]
        fn full_screen(&self, sender: Option<&AnyObject>) { if let Some(w) = self.window() { w.toggleFullScreen(sender); } }
        #[unsafe(method(openInventory:))]
        fn menu_inventory(&self, _sender: Option<&AnyObject>) { self.play().open_inventory(Some(self)); }
        #[unsafe(method(openWorkshop:))]
        fn menu_workshop(&self, _sender: Option<&AnyObject>) { self.play().open_workshop(Some(self)); }
        #[unsafe(method(shareDesign:))]
        fn menu_share(&self, item: &NSMenuItem) { self.share_design(item.tag()); }
        #[unsafe(method(selectLandscape:))]
        fn select_landscape(&self, item: &NSMenuItem) { let scene = item.tag() as i32; self.menu_action(move |g| { g.session.change_world(0, scene); Ok(()) }); }
        #[unsafe(method(newValley:))]
        fn menu_new_valley(&self, _sender: Option<&AnyObject>) { self.new_valley(); }
        #[unsafe(method(continueValley:))]
        fn continue_valley(&self, _sender: Option<&AnyObject>) {
            self.menu_action(move |g| { let latest = g.session.latest()?; g.session.valley(0, Some(latest)) });
        }
        #[unsafe(method(openValley:))]
        fn menu_open_valley(&self, _sender: Option<&AnyObject>) { self.open_valley(); }
        #[unsafe(method(saveLandscape:))]
        fn save_landscape(&self, _sender: Option<&AnyObject>) { self.menu_action(move |g| { g.session.save(); Ok(()) }); }
        #[unsafe(method(loadLandscape:))]
        fn load_landscape(&self, _sender: Option<&AnyObject>) { self.menu_action(move |g| { g.session.restore(); Ok(()) }); }
        #[unsafe(method(fieldNotes:))]
        fn field_notes(&self, _sender: Option<&AnyObject>) { let mut g = self.play(); g.prepare_menu_action(); g.open_panel(self,-1,true); g.last = seconds(); }
        #[unsafe(method(switchPractice:))]
        fn switch_practice(&self, item: &NSMenuItem) {
            let mode = item.tag() as usize;
            { let play = self.play(); if play.session.mode == Mode::Survival && mode == play.session.slots.mode { return; } }
            self.menu_action(move |g| {
                if g.session.mode == Mode::War && mode == g.session.slots.mode { return g.session.make_peace(); }
                let scene = g.session.slots.groups[mode].last_scene;
                g.session.change_world(mode, scene);
                Ok(())
            });
        }
        #[unsafe(method(firstScreen:))]
        fn menu_first_screen(&self, _sender: Option<&AnyObject>) { let mut g = self.play(); g.first_screen(); g.last = seconds(); }
        #[unsafe(method(beginGame:))]
        fn menu_begin(&self, item: &NSMenuItem) { let start = Start::ALL[item.tag() as usize]; self.play().prepare_menu_action(); self.begin(start); }
        #[unsafe(method(restartPractice:))]
        fn menu_restart(&self, _sender: Option<&AnyObject>) { self.restart_practice(); }
    }
);

fn shift(e: &NSEvent) -> bool { e.modifierFlags().contains(NSEventModifierFlags::Shift) }
fn delta(e: &NSEvent) -> V2 { v2(e.deltaX() as f32, e.deltaY() as f32) }
fn ns_rect(x: CGFloat, y: CGFloat, w: CGFloat, h: CGFloat) -> CGRect { CGRect::new(CGPoint::new(x, y), CGSize::new(w, h)) }
/// Text a player typed, cut at a character boundary to fit a recipe book.
fn typed(field: &NSTextField, limit: usize) -> String {
    let mut s = field.stringValue().to_string();
    while s.len() > limit { s.pop(); }
    s
}
fn text_field(mtm: MainThreadMarker, frame: CGRect, text: &str) -> Retained<NSTextField> {
    let field = NSTextField::initWithFrame(NSTextField::alloc(mtm), frame);
    field.setStringValue(&NSString::from_str(text));
    field
}
/// Ask a question and return the index of the chosen button.
fn ask(mtm: MainThreadMarker, title: &str, details: &str, buttons: &[&str], accessory: Option<&NSView>, first: Option<&NSTextField>) -> usize {
    let alert = NSAlert::new(mtm);
    alert.setMessageText(&NSString::from_str(title));
    alert.setInformativeText(&NSString::from_str(details));
    alert.setAccessoryView(accessory);
    for b in buttons { alert.addButtonWithTitle(&NSString::from_str(b)); }
    if let Some(field) = first { alert.window().setInitialFirstResponder(Some(field)); }
    (alert.runModal() - NSAlertFirstButtonReturn).max(0) as usize
}
fn chosen(panel: &NSSavePanel) -> Option<PathBuf> {
    (panel.runModal() == NSModalResponseOK).then(|| panel.URL()).flatten().and_then(|u| u.path()).map(|p| p.to_string().into())
}

impl IslandView {
    pub fn new(mtm: MainThreadMarker, session: Session) -> Retained<IslandView> {
        let screen = NSScreen::mainScreen(mtm).map_or(CGSize::new(1440., 900.), |s| s.visibleFrame().size);
        let (native, w, h) = (session.options.native_window(), session.options.width as f64, session.options.height as f64);
        let width = f64::min(f64::min(1280., screen.width * 0.88), f64::min(900., screen.height * 0.86) * w / h);
        let device = session.renderer.device.clone();
        let this = Self::alloc(mtm).set_ivars(RefCell::new(WindowState::new(Play::new(session))));
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: ns_rect(0., 0., width, width * h / w), device: &*device] };
        view.setColorPixelFormat(Renderer::PIXEL);
        view.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable);
        view.setAutoResizeDrawable(native);
        if !native { view.setDrawableSize(CGSize::new(w, h)); }
        view.update_refresh();
        view.setDelegate(Some(ProtocolObject::from_ref(&*view)));
        view
    }
    /// The game. Release it before running a dialog or closing the window.
    pub fn play(&self) -> std::cell::RefMut<'_, Box<Play>> { std::cell::RefMut::map(self.ivars().borrow_mut(),WindowState::acquire) }
    fn queue_pointer(&self, e:&NSEvent, make:impl FnOnce(V2)->Input) {
        let mut state = self.ivars().borrow_mut();
        if let Some(g) = &state.game { state.viewport = g.input_view(); }
        let point = pointer_position(self, e.locationInWindow(), state.viewport);
        state.input(make(point));
    }
    pub fn panel_point(&self, e: &NSEvent) -> V2 { self.play().point(self, e.locationInWindow()) }
    fn set_title(&self, title: &str) { if let Some(w) = self.window() { w.setTitle(&NSString::from_str(title)); } }
    fn update_refresh(&self) {
        let screen = self.window().and_then(|w| w.screen()).or_else(|| NSScreen::mainScreen(self.mtm()));
        let maximum = screen.map_or(0, |s| s.maximumFramesPerSecond());
        let play = self.play();
        let o = &play.session.options;
        let target = if o.live_test != 0 { o.fps as isize } else { 120 };
        self.setPreferredFramesPerSecond(target.min(if maximum > 0 { maximum } else { 60 }));
    }
    pub fn install_menus(&self, bar: &NSMenu) {
        let play = self.play();
        let o = &play.session.options;
        if o.live_test != 0 { return; }
        let mtm = self.mtm();
        let entry = |menu: &NSMenu, title: &str, action: Option<Sel>, key: &str| {
            // SAFETY: the view implements every action that it is the target of.
            unsafe { menu.addItemWithTitle_action_keyEquivalent(&NSString::from_str(title), action, &NSString::from_str(key)) }
        };
        let submenu = |parent: &NSMenu, title: &str| {
            let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(title));
            entry(parent, title, None, "").setSubmenu(Some(&menu));
            menu
        };
        let command = |menu: &NSMenu, title: &str, action: Sel, key: &str, tag: isize| {
            let item = entry(menu, title, Some(action), key);
            unsafe { item.setTarget(Some(self)); }
            item.setTag(tag);
            item
        };
        let separate = |menu: &NSMenu| menu.addItem(&NSMenuItem::separatorItem(mtm));

        let view = submenu(bar, "View");
        view.setDelegate(Some(ProtocolObject::from_ref(self)));
        entry(&view, "Display", None, "");
        separate(&view);
        command(&view, "Larger Interface", sel!(zoomInterface:), "=", 5);
        command(&view, "Smaller Interface", sel!(zoomInterface:), "-", -5);
        command(&view, "Default Interface Size", sel!(zoomInterface:), "0", 0);
        separate(&view);
        let resolution = submenu(&view, "World Resolution");
        for value in DisplaySettings::RENDER_SCALES {
            let label = if value == 100 { "Native (100%)".into() } else { format!("{value}%") };
            command(&resolution, &label, sel!(renderScale:), "", value as isize);
        }
        let aa = submenu(&view, "Anti-Aliasing");
        for (i, name) in AA_NAMES.iter().enumerate() { command(&aa, name, sel!(setAA:), "", i as isize); }
        let body = submenu(&view, "Body");
        for (i, name) in crate::skin::Build::NAMES.iter().enumerate() { command(&body, name, sel!(chooseBody:), "", i as isize); }
        command(&view, "Allow Local Inspection",sel!(toggleInspection:),"",0);
        command(&view, "White Contact Estimates", sel!(toggleEstimate:), "", 0);
        command(&view, "Reset Display Settings", sel!(resetDisplay:), "", 0);
        separate(&view);
        command(&view, "Enter Full Screen", sel!(fullScreen:), "f", 0)
            .setKeyEquivalentModifierMask(NSEventModifierFlags::Command | NSEventModifierFlags::Control);

        if !o.study && !o.tools{
            let party=submenu(bar,"Multiplayer");
            for (tag,title) in guest::MENU.iter().enumerate(){
                if title.is_empty(){separate(&party);}else{command(&party,title,sel!(multiplayer:),"",tag as isize);}
            }
            let aid=submenu(bar,"First Aid");
            for (tag,title) in guest::AID.iter().enumerate(){command(&aid,title,sel!(multiplayer:),"",20+tag as isize);}
        }
        let library = submenu(bar, "Recipes");
        command(&library, "Inventory", sel!(openInventory:), "i", 0);
        command(&library, "Recipes and Workshop", sel!(openWorkshop:), "p", 0);
        for (i, name) in ["Import…", "Export Selected…", "Export Collection…", "Export Entire Library…"].into_iter().enumerate() {
            command(&library, name, sel!(shareDesign:), "", i as isize);
        }

        let game = submenu(bar, "Game");
        if !o.study && !o.tools {
            command(&game, "First Screen", sel!(firstScreen:), "", 0);
            command(&game, "War: Firing Range", sel!(beginGame:), "", Start::Range as isize);
            separate(&game);
            command(&game, "New Valley…", sel!(newValley:), "n", 0);
            command(&game, "Continue Last Saved Valley", sel!(continueValley:), "", 0);
            command(&game, "Open Valley…", sel!(openValley:), "", 0);
            command(&game, "Return to Valley", sel!(selectLandscape:), "", 3);
            separate(&game);
            for (i, name) in ["Sea Arch", "Amber River", "Twilight Tarn"].into_iter().enumerate() { command(&game, name, sel!(selectLandscape:), "", i as isize); }
            separate(&game);
        }
        command(&game, "Save Landscape", sel!(saveLandscape:), "s", 0);
        command(&game, "Load Saved Landscape", sel!(loadLandscape:), "o", 0);
        separate(&game);
        command(&game, "Field Notes", sel!(fieldNotes:), "/", 0);
        if o.tools || o.study || !o.resume.is_empty() { return; }

        let practice = submenu(bar, "Practice");
        for (i, mode) in PLAY_MODES.iter().enumerate() {
            command(&practice, if i == 0 { "Return to Survival" } else { mode.title }, sel!(switchPractice:), "", i as isize);
            if i == 0 { separate(&practice); }
        }
        separate(&practice);
        command(&practice, "Restart Current Practice…", sel!(restartPractice:), "", 0);
    }
    pub fn validate_item(&self, item: &NSMenuItem) -> bool {
        let play = self.play();
        let s = &play.session;
        let (action, tag) = (item.action(), item.tag() as i32);
        let is = |other: Sel| action == Some(other);
        let check = |on: bool| item.setState(if on { NSControlStateValueOn } else { NSControlStateValueOff });
        if is(sel!(multiplayer:)){return play.valid_party(item,tag);}
        if play.lobby.client.is_some(){return is(sel!(fullScreen:)) || is(sel!(quitGame:))}
        if s.world.party.hosting && [sel!(newValley:),sel!(continueValley:),sel!(openValley:),sel!(selectLandscape:),sel!(switchPractice:),sel!(restartPractice:),sel!(loadLandscape:),sel!(firstScreen:),sel!(beginGame:)].contains(&action.unwrap_or(sel!(multiplayer:))){return false}
        // Nobody is anywhere yet to open a pack.
        if s.ui.title.is_some() && (is(sel!(openInventory:)) || is(sel!(openWorkshop:)) || is(sel!(saveLandscape:))) { return false; }
        let zoom = s.options.display.zoom;
        if is(sel!(renderScale:)) { check(tag == s.options.display.render_scale); }
        else if is(sel!(setAA:)) { check(tag == s.options.aa); }
        else if is(sel!(chooseBody:)) { check(tag as usize == s.world.chosen as usize); }
        else if is(sel!(toggleInspection:)) { check(play.inspector.is_some()); }
        else if is(sel!(toggleEstimate:)) { check(s.world.actions.estimates); }
        else if is(sel!(zoomInterface:)) {
            return match tag { 0 => zoom != DisplaySettings::DEFAULT_ZOOM, 1.. => zoom < DisplaySettings::MAX_ZOOM, _ => zoom > DisplaySettings::MIN_ZOOM };
        } else if is(sel!(fullScreen:)) {
            let full = self.window().is_some_and(|w| w.styleMask().contains(NSWindowStyleMask::FullScreen));
            item.setTitle(if full { ns_string!("Exit Full Screen") } else { ns_string!("Enter Full Screen") });
        } else if is(sel!(switchPractice:)) {
            let active = s.mode == Mode::Survival && tag as usize == s.slots.mode;
            check(active);
            return !active;
        } else if is(sel!(restartPractice:)) { return s.mode == Mode::Survival && s.slots.mode != 0; }
        else if is(sel!(saveLandscape:)) || is(sel!(loadLandscape:)) { return s.mode.kept(); }
        else if is(sel!(beginGame:)) && Start::ALL[tag as usize] == Start::Range { item.setTitle(if s.mode == Mode::War { ns_string!("Put the Range Back") } else { ns_string!("War: Firing Range") }); }
        true
    }
    /// Run what an event asked for, now that the game is released.
    fn follow_up(&self, after: After, event: &NSEvent) {
        match after {
            After::Nothing => {}
            After::Manage(code) => self.ivars().borrow_mut().manage(move |g| {
                match code {
                    key::F5 => g.session.save(),
                    key::F9 => g.session.restore(),
                    key::N7 => g.session.switch_to(0),
                    key::N8 => g.session.switch_to(1),
                    _ => g.session.switch_to(2),
                }
                Ok(())
            }),
            After::Edit(mode) => self.edit_design(mode),
            After::Restart => self.restart_practice(),
            After::Begin(start) => self.begin(start),
            After::Panel(action) => match action {
                PanelAction::None => {}
                PanelAction::Rename => self.rename(),
                PanelAction::Write => {
                    let field = text_field(self.mtm(), ns_rect(0.,0.,380.,26.), "");
                    if ask(self.mtm(),"Write in the logbook","Up to 80 characters. Your position will be marked on the map.", &["Save","Cancel"],Some(&field),Some(&field)) == 0 {
                        let s = &mut self.play().session;
                        crate::logbook::write(&mut s.world, s.player, &field.stringValue().to_string());
                        s.ui.hands.leaf = 5;
                    }
                }
                PanelAction::Search => self.edit_design(0),
                PanelAction::Save => self.edit_design(1),
                PanelAction::Size => self.edit_design(2),
                PanelAction::ToolSize => self.edit_design(3),
                PanelAction::Share => {
                    let bar = NSApplication::sharedApplication(self.mtm()).mainMenu();
                    if let Some(menu) = bar.and_then(|b| b.itemWithTitle(ns_string!("Recipes"))).and_then(|i| i.submenu()) {
                        NSMenu::popUpContextMenu_withEvent_forView(&menu, event, self);
                    }
                }
            },
        }
    }
    // AppKit owns pointer lock and dialogs. Only plain values cross to
    // the transaction worker, along with the session at a tick boundary.
    fn menu_action(&self, run: impl FnOnce(&mut Play) -> Res + Send + 'static) {
        self.play().prepare_menu_action();
        self.ivars().borrow_mut().manage(run);
    }
    fn begin(&self, start: Start) { self.ivars().borrow_mut().manage(move |g| { g.session.begin(start)?; g.seize = true; Ok(()) }); }
    fn new_valley(&self) {
        self.play().prepare_menu_action();
        let input = text_field(self.mtm(), ns_rect(0., 0., 270., 24.), "");
        input.setPlaceholderString(Some(ns_string!("Optional seed (decimal digits)")));
        let start = ask(self.mtm(), "Where will you start?", "Leave the seed blank to explore somewhere new. Your current valley will be saved separately.",
            &["Start with empty hands", "Cancel"], Some(&input), Some(&input)) == 0;
        let seed = input.stringValue().to_string();
        self.menu_action(move |g| {
            if !start { return Ok(()); }
            g.session.valley(if seed.is_empty() { Options::random_seed() } else { Options::parse_seed(&seed)? }, None)
        });
    }
    fn open_valley(&self) {
        let worlds = { let mut g = self.play(); g.prepare_menu_action(); g.session.worlds() };
        let panel = NSOpenPanel::openPanel(self.mtm());
        panel.setDirectoryURL(Some(&NSURL::fileURLWithPath(&NSString::from_str(&worlds.to_string_lossy()))));
        panel.setAllowsMultipleSelection(false);
        let path = chosen(&panel);
        self.menu_action(move |g| path.map_or(Ok(()), |p| g.session.valley(0, Some(p))));
    }
    fn restart_practice(&self) {
        let mode = { let mut g = self.play(); if g.session.mode == Mode::War || g.session.slots.mode == 0 { return; } g.prepare_menu_action(); g.session.slots.mode };
        let restart = ask(self.mtm(), "Restart this practice?", "Unsaved changes in this practice will be lost. Survival and saved landscapes stay intact.",
            &["Restart", "Cancel"], None, None) == 0;
        self.menu_action(move |g| {
            if !restart { return Ok(()); }
            g.session.load(0, None, mode, mode)?;
            g.session.slots.groups[mode] = PlayGroup::default();
            g.session.world.actions.flash_for(PLAY_MODES[mode].hint, 7.);
            Ok(())
        });
    }
    fn rename(&self) {
        let object = { let g = self.play(); g.session.ui.selected(&g.session.world) };
        let Some(object) = object else { return };
        let field = text_field(self.mtm(), ns_rect(0., 0., 270., 26.), &object.name);
        if ask(self.mtm(), "Name this piece", "", &["Save", "Cancel"], Some(&field), Some(&field)) != 0 { return; }
        let name = field.stringValue().to_string();
        let w = &mut self.play().session.world;
        if name.len() > 96 { w.actions.flash("Choose a shorter name"); return; }
        let mut changed = (*object).clone();
        changed.name = name;
        w.survival.inv.update_tool(&object, &ArtifactRef::new(changed));
    }
    fn share_design(&self, tag: isize) {
        { let mut g = self.play(); if !g.session.ui.bench.open { g.open_workshop(Some(self)); } }
        let result = if tag == 0 { self.import_designs() } else { self.export_designs(tag) };
        let mut g = self.play();
        match result {
            Ok(Some(status)) => g.session.ui.bench.status = status,
            Ok(None) => {}
            Err(e) => { g.session.ui.bench.status = e.to_string(); g.session.world.actions.flash(e.to_string()); }
        }
        g.last = seconds();
    }
    fn import_designs(&self) -> Res<Option<String>> {
        let panel = NSOpenPanel::openPanel(self.mtm());
        panel.setTitle(Some(ns_string!("Import recipe book")));
        let Some(path) = chosen(&panel) else { return Ok(None) };
        let incoming = files::read(&path)?;
        let current = (*self.play().session.library).clone();
        let known = current.entries.len();
        let next = files::merged(current, &incoming)?;
        let mut rows = String::new();
        for d in incoming.entries.values().take(12) { rows += &format!("{}  ·  {}  ·  {} steps\n", d.name, d.collection, d.steps.len()); }
        if incoming.entries.len() > 12 { rows.push('…'); }
        let title = format!("Import {} new designs?", next.entries.len() - known);
        if ask(self.mtm(), &title, &rows, &["Import", "Cancel"], None, None) != 0 { return Ok(None); }
        self.play().session.save_library(next)?;
        Ok(Some("Imported / existing designs kept".into()))
    }
    fn export_designs(&self, tag: isize) -> Res<Option<String>> {
        let (package, library) = {
            let g = self.play();
            let (book, key) = (&*g.session.library, &g.session.ui.bench.key);
            let selected = book.entries.get(key);
            if tag != 3 && selected.is_none() { fail!("Choose a design first"); }
            let keys: BTreeSet<String> = book.entries.iter()
                .filter(|(k, d)| tag == 3 || *k == key || (tag == 2 && d.collection == selected.unwrap().collection)).map(|(k, _)| k.clone()).collect();
            (book.subset(&keys)?, g.session.library_path())
        };
        let panel = NSSavePanel::savePanel(self.mtm());
        panel.setTitle(Some(ns_string!("Export designs with dependencies")));
        panel.setNameFieldStringValue(ns_string!("Designs.hewnrecipes"));
        let Some(path) = chosen(&panel) else { return Ok(None) };
        let real = |p: &Path| p.canonicalize().ok();
        if real(&path).is_some_and(|p| Some(p) == real(&library)) { fail!("Choose a separate export file"); }
        files::write(&path, &package)?;
        Ok(Some(format!("Exported {} designs", package.entries.len())))
    }
    /// Find, save or size a design. `mode` 3 sizes the tool instead of the target.
    fn edit_design(&self, mode: usize) {
        let mtm = self.mtm();
        let (title, labels, values, revisable) = {
            let g = self.play();
            let b = &g.session.ui.bench;
            let (d, r) = (&b.draft, if mode == 3 { &b.cursor.tool } else { &b.cursor.target });
            match mode {
                0 => ("Find a design", &["Search"][..], vec![b.filter.clone()], false),
                1 => ("Save a recipe", &["Name", "Collection", "Author", "Description"][..],
                    vec![d.name.clone(), d.collection.clone(), d.author.clone(), d.description.clone()], !d.id.is_empty() && !d.id.starts_with("field.")),
                _ => ("Fit and completion", &["Length (m)", "Diameter (m)", "Tolerance (0-2)", "Tip goal (mm)"][..],
                    vec![r.length.to_string(), r.diameter.to_string(), r.tolerance.to_string(), (b.cursor.goal * 1000.).to_string()], false),
            }
        };
        let form = NSView::initWithFrame(NSView::alloc(mtm), ns_rect(0., 0., 422., 36. * labels.len() as f64));
        let fields: Vec<_> = labels.iter().zip(&values).enumerate().map(|(i, (label, value))| {
            let y = (labels.len() - i - 1) as f64 * 36.;
            let label = NSTextField::labelWithString(&NSString::from_str(label), mtm);
            label.setFrame(ns_rect(0., y, 139., 25.));
            form.addSubview(&label);
            let field = text_field(mtm, ns_rect(140., y, 280., 26.), value);
            form.addSubview(&field);
            field
        }).collect();
        let buttons: &[&str] = if mode != 1 { &["Apply", "Cancel"] } else if revisable { &["Save variant", "Save revision", "Cancel"] } else { &["Save variant", "Cancel"] };
        let answer = ask(mtm, title, "", buttons, Some(&form), Some(&fields[0]));
        let mut g = self.play();
        g.last = seconds();
        if answer + 1 >= buttons.len() { return; }
        let result = match mode {
            0 => { let b = &mut g.session.ui.bench; b.filter = typed(&fields[0], 160); b.list(); Ok(()) }
            1 => save_recipe(&mut g.session, &fields, answer == 1),
            _ => size_role(&mut g.session, &fields, mode == 3),
        };
        if let Err(e) = result { g.session.ui.bench.status = e.to_string(); }
    }
}
fn size_role(s: &mut Session, fields: &[Retained<NSTextField>], tool: bool) -> Res {
    let b = &mut s.ui.bench;
    let mut step = b.cursor.clone();
    let role = if tool { &mut step.tool } else { &mut step.target };
    (role.length, role.diameter, role.tolerance) = (fields[0].floatValue(), fields[1].floatValue(), fields[2].floatValue());
    step.goal = fields[3].floatValue() * 0.001;
    if !step.valid(1024) { fail!("Invalid or incompatible recipe book"); }
    b.cursor = step;
    b.refresh(&s.world);
    Ok(())
}
fn save_recipe(s: &mut Session, fields: &[Retained<NSTextField>], revise: bool) -> Res {
    let b = &s.ui.bench;
    let mut saved = b.proposal();
    (saved.name, saved.collection) = (typed(&fields[0], 160), typed(&fields[1], 160));
    if saved.name.is_empty() { fail!("Give the design a name"); }
    (saved.author, saved.description) = (typed(&fields[2], 160), typed(&fields[3], 2048));
    if !b.draft.id.is_empty() { saved.parent = b.draft.key(); }
    let mut next = (*s.library).clone();
    if revise { while next.entries.contains_key(&saved.key()) { saved.revision += 1; } }
    else {
        saved.id = NSUUID::UUID().UUIDString().to_string();
        saved.revision = 1;
    }
    next.entries.insert(saved.key(), saved.clone());
    next.validate()?;
    s.save_library(next)?;
    let b = &mut s.ui.bench;
    b.filter.clear();
    b.key = saved.key();
    b.list();
    b.cursor = saved.steps.pop().ok_or_else(|| Error::new("Empty recipe"))?;
    b.draft = saved;
    b.recorded = false;
    b.refresh(&s.world);
    b.status = "Saved to personal library".into();
    Ok(())
}

fn bundled_game() -> bool { NSBundle::mainBundle().bundleIdentifier().is_some_and(|b| b.to_string() == "game.hewn.prototype") }

fn play(mtm: MainThreadMarker, session: Session) {
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
    let bar = NSMenu::new(mtm);
    let root = NSMenuItem::new(mtm);
    bar.addItem(&root);
    let menu = NSMenu::new(mtm);
    let quit=unsafe { menu.addItemWithTitle_action_keyEquivalent(ns_string!("Quit Hewn"), Some(sel!(quitGame:)), ns_string!("q")) };
    root.setSubmenu(Some(&menu));
    let (native, live) = (session.options.native_window(), session.options.live_test != 0);
    let view = IslandView::new(mtm, session);
    unsafe {quit.setTarget(Some(&view));}
    view.install_menus(&bar);
    app.setMainMenu(Some(&bar));
    let style = NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable | NSWindowStyleMask::Resizable;
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(mtm), view.frame(), style, NSBackingStoreType::Buffered, false)
    };
    unsafe { window.setReleasedWhenClosed(false); }
    window.setContentView(Some(&view));
    view.set_title(&view.play().title());
    if native {
        let available = NSScreen::mainScreen(mtm).map_or(CGSize::new(1440., 900.), |s| s.visibleFrame().size);
        window.setContentMinSize(CGSize::new(f64::min(1010., available.width * 0.88), f64::min(600., available.height * 0.86)));
        window.setCollectionBehavior(NSWindowCollectionBehavior::FullScreenPrimary);
    } else { window.setContentAspectRatio(view.frame().size); }
    window.setDelegate(Some(ProtocolObject::from_ref(&*view)));
    window.setAcceptsMouseMovedEvents(true);
    window.center();
    view.update_refresh();
    if live {
        eprintln!("Frame target {} Hz, display maximum {} Hz", view.preferredFramesPerSecond(), window.screen().map_or(0, |s| s.maximumFramesPerSecond()));
    }
    window.makeFirstResponder(Some(&view));
    window.makeKeyAndOrderFront(None);
    if !live { app.activate(); }
    app.run();
}

/// Keep saves and display settings of the installed application in the
/// usual places. A build run from a terminal stays in its own folder.
fn use_library_folder(o: &mut Options) {
    let support = NSFileManager::defaultManager().URLsForDirectory_inDomains(NSSearchPathDirectory::ApplicationSupportDirectory, NSSearchPathDomainMask::UserDomainMask);
    if let Some(base) = support.firstObject().and_then(|u| u.path()) {
        let base = PathBuf::from(base.to_string());
        if o.save_root == Path::new("Saves") { o.save_root = base.join("Hewn/Saves"); }
    }
    if !o.native_window() || o.live_test != 0 { return; }
    let defaults = NSUserDefaults::standardUserDefaults();
    // Display settings of the application under its first name.
    defaults.addSuiteNamed(ns_string!("game.subw.prototype"));
    let stored = |name: &NSString| defaults.integerForKey(name) as i32;
    let (zoom, scale, aa) = (stored(ns_string!("InterfaceSize")), stored(ns_string!("WorldResolution")), stored(ns_string!("AntiAliasing")));
    if !o.explicit_zoom && (DisplaySettings::MIN_ZOOM..=DisplaySettings::MAX_ZOOM).contains(&zoom) { o.display.zoom = zoom; }
    if !o.explicit_build { o.build = crate::skin::Build::from_index(stored(ns_string!("Body")) as usize); }
    if !o.explicit_scale && DisplaySettings::RENDER_SCALES.contains(&scale) { o.display.render_scale = scale; }
    if !o.explicit_aa && defaults.objectForKey(ns_string!("AntiAliasing")).is_some() && (0..AA_NAMES.len() as i32).contains(&aa) { o.aa = aa; }
}

fn run() -> Res {
    let mtm = MainThreadMarker::new().ok_or_else(|| Error::new("Start on the main thread"))?;
    let mut options = Options::new(std::env::args().skip(1))?;
    if bundled_game() { use_library_folder(&mut options); }
    let mut session = if options.window() {
        crate::scheduler::transaction(move || autoreleasepool(|_| Session::new(options)))
            .recv().map_err(|_| Error::new("World generation stopped"))??
    } else { Session::new(options)? };
    if session.options.window() { play(mtm, session); Ok(()) } else { session.capture() }
}
pub fn main() -> std::process::ExitCode {
    match autoreleasepool(|_| run()) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => { eprintln!("{e}"); std::process::ExitCode::FAILURE }
    }
}
