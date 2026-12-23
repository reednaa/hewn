pub use crate::metal_bed::*;
pub use crate::practice::*;
pub use crate::recipe_files::*;
pub use crate::renderer::*;
use crate::archive;
use crate::error::{Error, Res, fail};
use crate::mode::Mode;
use crate::metal::{MTLCommandBuffer, MTLDevice, QueueRef, finish};
use crate::workbench::work;
use objc2::rc::autoreleasepool;
use std::hash::{BuildHasher, RandomState};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const AA_NAMES: [&str; 7] = ["Off", "FXAA", "4x MSAA", "2x2 SSAA", "Temporal", "MSAA + Temporal", "Ultra AA"];

#[derive(Clone, Debug)]
pub struct Options {
    pub mode: Mode, pub explicit_mode: bool,
    /// Ask which game to play before anything else.
    pub first_screen: bool,
    pub display: DisplaySettings,
    /// The body to play as, and whether it was named on the command line.
    pub build: crate::skin::Build, pub explicit_build: bool,
    pub explicit_size: bool, pub explicit_aa: bool, pub explicit_zoom: bool, pub explicit_scale: bool,
    pub width: i32, pub height: i32, pub scene: i32, pub style: i32, pub frames: i32, pub fps: i32, pub benchmark: i32, pub live_test: i32,
    /// Moments that a filmed frame gathers while its shutter is open.
    pub blur: i32,
    /// Open whatever the camera looks at: how far below its surface, how far
    /// around that place, and how many degrees the cut turns away.
    pub open: Option<[f32; 3]>,
    pub start: f32, pub end: f32,
    pub look: i32, pub inspect: i32, pub island: i32, pub aa: i32,
    pub looping: bool, pub study: bool, pub cull: bool, pub hud: bool, pub tools: bool,
    pub generated: bool, pub explicit_world: bool,
    pub world_seed: u64,
    pub sun: V3,
    pub output: String, pub raw: String, pub shot: String, pub report: String, pub resume: String, pub save: String,
    pub save_root: PathBuf,
}
impl Default for Options {
    fn default() -> Options {
        Options {
            mode: Mode::Survival, explicit_mode: false, first_screen: false,
            display: DisplaySettings::default(), build: Default::default(), explicit_build: false, explicit_size: false, explicit_aa: false, explicit_zoom: false, explicit_scale: false,
            width: 1280, height: 720, scene: 0, style: BedStyle::Voronoi as i32, frames: 0, fps: 30, benchmark: 0, live_test: 0, blur: 1, open: None,
            start: 0., end: 1., look: 2, inspect: 0, island: 1, aa: AA_ULTRA,
            looping: false, study: false, cull: true, hud: false, tools: false, generated: false, explicit_world: false, world_seed: 0,
            sun: V3::ZERO, output: String::new(), raw: String::new(), shot: "walk".into(), report: String::new(), resume: String::new(),
            save: String::new(), save_root: "Saves".into(),
        }
    }
}
fn number<T: std::str::FromStr>(option: &str, value: &str) -> Res<T> {
    value.trim().parse().map_err(|_| Error::new(format!("Invalid {option}")))
}
impl Options {
    pub fn parse_seed(text: &str) -> Res<u64> {
        if text.is_empty() || text.len() > 20 || !text.bytes().all(|b| b.is_ascii_digit()) { fail!("A seed needs up to 20 decimal digits"); }
        text.parse().map_err(|_| Error::new("This seed is too large"))
    }
    pub fn random_seed() -> u64 { RandomState::new().hash_one(std::time::SystemTime::now()) }
    /// `args` excludes the name of the program.
    pub fn new(args: impl IntoIterator<Item = String>) -> Res<Options> {
        let mut o = Options::default();
        let mut explicit_fps = false;
        let mut args = args.into_iter();
        while let Some(a) = args.next() {
            let a = a.as_str();
            match a {
                "--tour" => { o.looping = true; continue; }
                "--study" => { o.study = true; continue; }
                "--tools" => { o.tools = true; continue; }
                "--hud" => { o.hud = true; continue; }
                "--no-cull" => { o.cull = false; continue; }
                "--mode" | "--size" | "--aa" | "--render-scale" | "--ui-scale" | "--sun" | "--shot" | "--scene" | "--seed" | "--world-mode" | "--world-size"
                    | "--look" | "--inspect" | "--island" | "--style" | "--time" | "--end" | "--frames" | "--fps" | "--blur" | "--open" | "--png" | "--raw" | "--resume"
                    | "--save" | "--save-dir" | "--body" | "--bench" | "--window-test" | "--report" => {}
                _ => fail!("Unrecognised option {a}"),
            }
            let value = args.next().ok_or_else(|| Error::new(format!("Missing value after {a}")))?;
            let v = value.as_str();
            match a {
                "--size" => {
                    let (w, h) = v.split_once('x').ok_or_else(|| Error::new("Invalid --size"))?;
                    (o.width, o.height, o.explicit_size) = (number(a, w)?, number(a, h)?, true);
                    if !(64..=4096).contains(&o.width) || !(64..=4096).contains(&o.height) { fail!("Invalid --size"); }
                }
                "--mode" => {
                    let Some(m) = Mode::named(v) else { fail!("Use --mode survival or war") };
                    (o.mode, o.explicit_mode) = (m, true);
                }
                "--aa" => {
                    let i = ["off", "fxaa", "msaa", "ssaa", "taa", "hybrid", "ultra"].iter().position(|m| *m == v);
                    let Some(i) = i else { fail!("Select off, fxaa, msaa, ssaa, taa, hybrid or ultra") };
                    (o.aa, o.explicit_aa) = (i as i32, true);
                }
                "--render-scale" => {
                    (o.display.render_scale, o.explicit_scale) = (number(a, v)?, true);
                    if !(50..=100).contains(&o.display.render_scale) { fail!("Use --render-scale 50 through 100"); }
                }
                "--ui-scale" => {
                    (o.display.zoom, o.explicit_zoom) = (number(a, v)?, true);
                    if !(DisplaySettings::MIN_ZOOM..=DisplaySettings::MAX_ZOOM).contains(&o.display.zoom) { fail!("Use --ui-scale 85 through 115"); }
                }
                "--body" => {
                    let Some(i) = crate::skin::Build::NAMES.iter().position(|n| n.eq_ignore_ascii_case(&v)) else { fail!("Use --body man or woman") };
                    (o.build, o.explicit_build) = (crate::skin::Build::from_index(i), true);
                }
                "--sun" => {
                    let p = v.split(',').map(|s| number::<f32>(a, s)).collect::<Res<Vec<f32>>>()?;
                    if p.len() != 3 || p[1] <= 0. || (p[0] == 0. && p[2] == 0.) { fail!("Use --sun x,y,z"); }
                    o.sun = unit(v3(p[0], p[1], p[2]));
                }
                "--scene" => (o.scene, o.explicit_world, o.generated) = (number(a, v)?, true, false),
                "--seed" => (o.world_seed, o.explicit_world, o.generated) = (Self::parse_seed(v)?, true, true),
                "--world-mode" => {
                    if v != "generated" && v != "classic" { fail!("Choose generated or classic"); }
                    (o.generated, o.explicit_world) = (v == "generated", true);
                }
                "--world-size" => if v != "240" { fail!("This build supports 240 metres"); },
                "--look" => o.look = number(a, v)?,
                "--inspect" => o.inspect = number(a, v)?,
                "--island" => o.island = number(a, v)?,
                "--style" => o.style = number(a, v)?,
                "--time" => o.start = number(a, v)?,
                "--end" => o.end = number(a, v)?,
                "--frames" => o.frames = number(a, v)?,
                "--fps" => (o.fps, explicit_fps) = (number(a, v)?, true),
                "--blur" => o.blur = number(a, v)?,
                "--open" => {
                    let mut p = [0., 0.12, 0.];
                    if v.split(',').count() > 3 { fail!("Use --open depth,reach,degrees"); }
                    for (p, s) in p.iter_mut().zip(v.split(',')) { *p = number(a, s)?; }
                    o.open = Some(p);
                }
                "--bench" => o.benchmark = number(a, v)?,
                "--window-test" => o.live_test = number(a, v)?,
                "--save-dir" => o.save_root = v.into(),
                "--shot" => o.shot = value,
                "--png" => o.output = value,
                "--raw" => o.raw = value,
                "--resume" => o.resume = value,
                "--save" => o.save = value,
                _ => o.report = value,
            }
        }
        if o.live_test != 0 && !explicit_fps { o.fps = 60; }
        if o.mode == Mode::War {
            if o.study || o.tools || o.looping || !o.resume.is_empty() || !o.save.is_empty() { fail!("A war has no study, tools, tour or saves"); }
            if !matches!(o.shot.as_str(), "walk" | "spin" | "ground" | "title") { fail!("Use --shot walk, spin, ground or title in a war"); }
        }
        if !(0..=2).contains(&o.scene) || !(0..=3).contains(&o.look) || !(0..=3).contains(&o.inspect) || !(0..=3).contains(&o.style)
            || !(1..=240).contains(&o.fps) || !(1..=64).contains(&o.blur) || o.frames < 0 || o.benchmark < 0 || o.live_test < 0 { fail!("Invalid scene, style or timing"); }
        // Film captures and explicitly sized window benchmarks retain
        // their old defaults. In play, spend the same samples on real pixels.
        if !o.explicit_world && o.native_window() && !o.study && !o.tools && o.live_test == 0 && !o.looping && o.resume.is_empty() && o.shot == "walk" {
            o.generated = true;
            o.world_seed = Self::random_seed();
            o.first_screen = !o.explicit_mode;
        }
        if o.native_window() && !o.explicit_aa { o.aa = AA_MSAA; }
        if !o.native_window() && !o.explicit_zoom { o.display.zoom = 100; }
        Ok(o)
    }
    pub fn native_window(&self) -> bool { self.window() && !(self.live_test != 0 && self.explicit_size) }
    pub fn window(&self) -> bool { self.output.is_empty() && self.raw.is_empty() && self.benchmark == 0 }
}

/// Milliseconds of each measured frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct FrameTime { pub cpu: f64, pub gpu: f64, pub wall: f64 }

/// A landscape that is ready to replace the one in play.
pub(crate) struct Staged {
    pub mode: Mode, pub world: Box<World>, pub player: Eye, pub time: f32, pub scene: i32, pub seed: u64, pub start: usize, pub destination: usize, pub begin: f64,
    /// Set when someone returns in the middle of a step.
    pub walker: Option<Walker>,
}

pub struct Session {
    pub mode: Mode,
    pub(crate) parked: Option<crate::entry::Parked>,
    pub world: Box<World>,
    pub exhibit: Exhibit,
    pub renderer: crate::pipeline::RenderLane,
    pub options: Options,
    pub ui: Interface,
    pub walker: Walker,
    pub player: Eye,
    pub time: f32,
    pub times: Vec<FrameTime>,
    pub slots: PlaySlots,
    pub valley_file: PathBuf,
    /// Shared with the workbench, which lists and opens its designs.
    pub library: Arc<work::Book>,
    pub library_readable: bool,
}

impl Session {
    fn save_directory(&self) -> PathBuf { self.options.save_root.join(format!("v{}", archive::VERSION)) }
    pub fn worlds(&self) -> PathBuf { self.save_directory().join("Worlds") }
    pub fn new_file(&self, seed: u64) -> PathBuf {
        let stem = format!("{}{seed}", if self.options.tools { "tools-" } else { "valley-" });
        (1..).map(|i| self.worlds().join(if i == 1 { format!("{stem}.hewn") } else { format!("{stem}-{i}.hewn") }))
            .find(|path| *path != self.valley_file && !path.exists()).unwrap()
    }
    pub fn latest(&self) -> Res<PathBuf> {
        let saved = |p: &PathBuf| p.is_file() && p.extension().is_some_and(|e| e == "hewn")
            && p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("valley-"));
        std::fs::read_dir(self.worlds()).into_iter().flatten().flatten().map(|e| e.path()).filter(saved)
            .max_by_key(|p| p.metadata().and_then(|m| m.modified()).ok()).ok_or_else(|| Error::new("No saved valley yet"))
    }
    pub fn library_path(&self) -> PathBuf { self.options.save_root.join("Library.hewnrecipes") }
    pub fn save_library(&mut self, next: work::Book) -> Res {
        if !self.library_readable { fail!("Move the unreadable library aside and reopen Hewn"); }
        files::write(&self.library_path(), &next)?;
        self.library = Arc::new(next);
        self.ui.bench.book = Some(self.library.clone());
        self.ui.bench.list();
        Ok(())
    }
    pub fn new(options: Options) -> Res<Session> {
        let mut renderer = Renderer::new()?;
        if !options.native_window() { renderer.configure(options.width, options.height, options.aa, options.display)?; }
        let mut slots = PlaySlots::default();
        let shot = options.shot.as_str();
        let body = matches!(shot, "bleeding" | "flow" | "collapse" | "blood" | "veins" | "crowd" | "body" | "anatomy" | "organs" | "bodyhit" | "bodyview");
        let arm = matches!(shot, "arm" | "armhit");
        if body || arm {
            if options.study || options.scene != 0 { fail!("Use the cove for {} practice", if body { "body" } else { "the arm" }); }
            slots.mode = PLAY_MODES.iter().position(|m| if body { m.human() } else { m.arm() }).unwrap();
        }
        if shot == "breach" { slots.mode = PLAY_MODES.iter().position(|m| m.shot == Some("breach")).unwrap(); }
        let resumed = if options.resume.is_empty() { None } else { Some(archive::load(Path::new(&options.resume))?) };
        let (fresh, arm_hit) = (resumed.is_none(), shot == "armhit");
        let staged = match &resumed {
            None if options.mode == Mode::War => {
                // The valley that waits meanwhile grows when it is first asked for.
                slots.groups[0].last_scene = if options.generated || !options.explicit_world { 3 } else { options.scene };
                Self::stage_war(&options, crate::arena::Ground::Range)?
            }
            None => Self::stage(&options, &renderer.queue, if options.generated { 3 } else { options.scene }, None, slots.mode, slots.mode)?,
            data => Self::stage(&options, &renderer.queue, options.scene, data.as_ref(), 0, slots.mode)?,
        };
        let mut s = Session {
            mode: options.mode, parked: None, world: Box::default(), exhibit: Exhibit::default(), renderer: renderer.into(), options, ui: Interface::default(), walker: Walker::default(),
            player: Eye::default(), time: 0., times: Vec::new(), slots, valley_file: PathBuf::new(),
            library: Arc::new(work::starters()), library_readable: true,
        };
        s.install(staged)?;
        if s.options.first_screen { s.first_screen(); }
        if shot_is(&s.options, "breach") { if fresh && !s.options.native_window() { s.stage_breach(); } }
        else if s.world.body.practice && fresh { s.stage_body()?; }
        if arm_hit && fresh {
            if !Archery::incoming(&mut s.world) { fail!("Could not stage an arrow"); }
            for _ in 0..18 { s.world.step(s.player, 1. / 120.); }
            s.world.arm.inspecting = true;
            for _ in 0..44 { s.world.step(s.player, 1. / 120.); }
        }
        let path = s.library_path();
        if path.exists() {
            let starters = (*s.library).clone();
            match files::read(&path).and_then(|b| files::merged(starters, &b)) {
                Ok(merged) => { s.library = Arc::new(merged); s.ui.bench.book = Some(s.library.clone()); },
                Err(e) => { s.library_readable = false; s.world.actions.flash(e.to_string()); }
            }
        }
        Ok(s)
    }
    /// Fire once for a still. `--time` counts from the burst.
    fn stage_breach(&mut self) {
        let w = &mut *self.world;
        let mut d = w.drill.unwrap_or_default();
        d.fire(w);
        while w.ordnance.last_burst < 0. { w.step(self.player, 1. / 120.); }
        for _ in 0..(self.options.start.clamp(0., 5.) * 120.) as i32 { w.step(self.player, 1. / 120.); }
    }
    fn stage_body(&mut self) -> Res {
        let shot = self.options.shot.as_str();
        let flowing = matches!(shot, "bleeding" | "flow");
        let collapse = shot == "collapse";
        let w = &mut *self.world;
        w.body.vascular = matches!(shot, "blood" | "flow" | "veins");
        w.body.inside = matches!(shot, "anatomy" | "organs") || w.body.vascular;
        w.body.peel = (shot == "organs") as u8;
        if flowing || w.body.vascular { w.body.target = 19; }
        if shot == "veins" { w.body.target = anatomy::TARGET_COUNT - 1; w.body.zoom = 0.32; }
        if shot == "crowd" {
            // A rendering trial. These poses share undamaged sections
            // with the player and have no NPC controller or inventory.
            w.body.orbit = 0.;
            for (row, col) in (0..5i32).flat_map(|row| (-2..=2).map(move |col| (row, col))) {
                if row == 0 && col == 0 { continue; }
                let (r, c) = (row as f32, col as f32);
                let mut e = self.player;
                e.p += self.player.right() * (c * 0.92 + 0.4 * (row % 2) as f32) - self.player.forward() * (1.3 * r);
                e.p.y = w.floor(e.p.xz()) + 1.58;
                e.yaw += 0.33 * (3.1 * r + 1.3 * c).sin();
                let mut person = anatomy::Human { active: true, inspect: true, stride: 0.81 * c + r, moving: 0.5,
                    build: crate::skin::Build::from_index((row + col).rem_euclid(2) as usize), ..Default::default() };
                person.place(e, V3::ZERO, V3::ZERO, 0.);
                w.figures.push(person);
            }
        }
        if shot == "bodyview" { w.body.inspect = false; self.player.pitch = -1.24; }
        if shot == "bodyhit" || flowing || collapse {
            if !flowing { w.body.target = if collapse { 3 } else { 20 }; }
            if !Archery::incoming(w) { fail!("Could not stage a body shot"); }
            let ticks = if flowing { 135 } else if collapse { 315 } else { 0 };
            for _ in 0..ticks { Archery::step(w, 1. / 120., self.player); }
        }
        for _ in 0..22 { w.step(self.player, 1. / 120.); }
        Ok(())
    }
    /// Build or restore a landscape beside the one in play. `start` names a
    /// practice mode to stage, `destination` the mode that will own the world.
    fn stage(options: &Options, queue: &QueueRef, scene: i32, data: Option<&archive::Bytes>, start: usize, destination: usize) -> Res<Staged> {
        let begin = seconds();
        let mut next = Box::<World>::default();
        let (mut scene, mut seed) = (scene, options.world_seed);
        let data = data.filter(|d| !d.is_empty());
        if let Some(found) = data.and_then(|d| archive::world_seed(d)) { scene = 3; seed = found; }
        if scene == 3 {
            if start != 0 { fail!("Open a valley in survival"); }
            next.generate(seed);
        }
        next.scene = scene % 3;
        next.study = options.study;
        next.island = options.island;
        next.chosen = options.build;
        next.style = BedStyle::from_index(options.style);
        if next.terrain.is_some() { next.build(None)?; }
        else {
            let mut caps = MetalBed::new(Some(queue), next.style);
            next.build(Some(&mut caps))?;
        }
        let fresh_survival = destination == 0 && start == 0 && data.is_none() && !options.tools && !options.study
            && options.native_window() && options.shot == "walk";
        if scene != 3 && fresh_survival {
            // Classic practice fixtures keep their measured stock and plans.
            for node in &mut next.survival.nodes {
                match node.item() {
                    Item::Log => node.objects.clear(),
                    Item::Stone if node.tool == Item::Count => for (i, a) in node.objects.iter_mut().enumerate() {
                        *a = forage::loose_stone(a.id, i as i32, node.p.y < 1.);
                    },
                    _ => {}
                }
            }
            Survival::restore_world(&mut next);
        }
        if fresh_survival {
            next.survival.inv.put(crate::logbook::initial());
        }
        if options.sun.y > 0. { next.sun = options.sun; }
        let mut player = if start != 0 { practice_start(&mut next, start)? } else { next.camera(0.) };
        if destination==0 {next.party.start=Some(player);}
        let mut time = 0.;
        if let Some(data) = data {
            archive::resume(&mut next, &mut player, &mut time, data)?;
            // An autosave can contain an active hauler. Once the host
            // reopens the file, every guest starts disconnected.
            for i in 0..next.party.players.len(){
                if next.party.players[i].inv.hauled().is_some() || next.party.hitch==next.party.players[i].id{
                    next.disconnect(i,false);
                }
            }
            let trial = PLAY_MODES[destination].powered_trial;
            if !options.tools && ((next.meadow.mower.equipped && !trial) || (next.tool.equipped
                && (!next.tool.primitive || !next.survival.inv.has(next.actions.held, 1)))) { fail!("Open this save in the tools sandbox"); }
        }
        Ok(Staged { mode: Mode::Survival, world: next, player, walker: None, time, scene, seed, start, destination, begin })
    }
    /// Hand a world to the graphics device. When it has no room for it, the
    /// one in play is handed back, so nobody is left between two worlds.
    pub(crate) fn show(renderer: &mut Renderer, o: &Options, next: &World, now: &World) -> Res {
        // Guests stand in this world. It can't be taken from under them.
        if now.party.hosting { fail!("End the shared session first"); }
        (renderer.look, renderer.inspect, renderer.culling) = (o.look, o.inspect, o.cull);
        let shown = renderer.upload(next);
        if shown.is_err() && (now.terrain.is_some() || !now.bed.cells.is_empty()) && let Err(e) = renderer.upload(now) {
            fail!("No graphics memory is left, and the picture may be wrong. Save, then start again. {e}");
        }
        shown
    }
    fn install(&mut self, next: Staged) -> Res {
        Self::show(&mut self.renderer, &self.options, &next.world, &self.world)?;
        self.adopt(next);
        Ok(())
    }
    /// Take over a world that is already on the device. This can't fail.
    pub(crate) fn adopt(&mut self, next: Staged) {
        self.mode = next.mode;
        // A war leaves no trace in what the peaceful worlds go by.
        if next.mode == Mode::Survival { (self.options.scene, self.options.generated) = (next.scene, next.scene == 3); }
        if next.mode == Mode::Survival && self.options.generated {
            self.options.world_seed = next.seed;
            if self.valley_file.as_os_str().is_empty() { self.valley_file = self.new_file(next.seed); }
        }
        (self.world, self.time, self.player) = (next.world, next.time, next.player);
        self.exhibit = Exhibit::default();
        let o = &self.options;
        self.ui = Interface::default();
        self.ui.bench.book = Some(self.library.clone());
        self.ui.mode = next.mode;
        self.ui.survival = next.mode == Mode::Survival && next.destination == 0 && !o.tools && !o.study;
        let lived = self.ui.survival || next.mode == Mode::War;
        self.world.housing.field_build = lived && o.native_window();
        self.ui.axe_practice = next.mode == Mode::Survival && next.scene == 0 && PLAY_MODES[next.destination].workshop();
        let w = &mut self.world;
        if lived && o.native_window() && o.live_test == 0 && !o.looping && !w.body.active && !w.arm.active {
            w.body.start(self.player, false);
        }
        self.walker = if let Some(walker) = next.walker { walker } else if w.body.active { Walker { stride: w.body.stride, crouch: w.body.crouch, ..Walker::default() } } else { Walker::default() };
        if next.start != 0 && self.ui.axe_practice { self.ui.show(w, -1); }
        let size = self.renderer.frame.size;
        let output = if size.width != 0 { format!("{}x{}", size.width, size.height) } else { "native window".into() };
        let device = &self.renderer.device;
        eprintln!("{} | scene {} | {output} | {} triangles | world {:.2} s | Metal {:.1} MiB", device.name(), next.scene,
            self.renderer.triangles(), seconds() - next.begin, device.currentAllocatedSize() as f64 / 1048576.);
    }
    /// Replace the world. The previous one stays in play when this fails.
    pub fn load(&mut self, scene: i32, data: Option<&archive::Bytes>, start: usize, destination: usize) -> Res {
        let staged = Self::stage(&self.options, &self.renderer.queue, scene, data, start, destination)?;
        self.install(staged)
    }
    pub fn file(&self) -> PathBuf {
        if self.world.terrain.is_some() { return self.valley_file.clone(); }
        let o = &self.options;
        let prefix = if o.study { "study".into() } else if o.tools { "tools".into() } else { self.slots.prefix() };
        self.save_directory().join(format!("{prefix}-{}.hewn", o.scene))
    }
    pub fn change_world(&mut self, mode: usize, scene: i32) {
        if let Err(e) = self.select(mode, scene) { self.world.actions.flash(e.to_string()); }
    }
    fn select(&mut self, mode: usize, scene: i32) -> Res {
        if self.waiting() { return if self.waits(mode, scene) { self.make_peace() } else { self.from_war(|s| s.select(mode, scene)) }; }
        if self.mode == Mode::War { return self.grow(mode, scene); }
        let (options, renderer) = (&self.options, &mut self.renderer);
        let mut staged = None;
        self.slots.select(mode, scene, &mut self.world, self.player, self.time, |now, id, data, start| {
            let next = Self::stage(options, &renderer.queue, id, Some(data), start, mode)?;
            Self::show(renderer, options, &next.world, now)?;
            staged = Some(next);
            Ok(())
        })?;
        if let Some(next) = staged { self.adopt(next); }
        if mode != 0 && scene == 0 { self.world.actions.flash_for(PLAY_MODES[mode].hint, 7.); }
        else { self.world.actions.flash(["Sea arch", "Amber river", "Twilight tarn", "Generated valley"][scene as usize]); }
        Ok(())
    }
    /// Keep the previous landscape reachable. Opening a second valley saves
    /// the one in play before replacing its slot. Never overwrite the file
    /// being read or overwrite an older game when reusing a seed.
    pub fn valley(&mut self, seed: u64, path: Option<PathBuf>) -> Res {
        if self.waiting() { return self.from_war(|s| s.valley(seed, path)); }
        let bytes = path.as_ref().map(|p| archive::load(p)).transpose()?;
        let old = (self.options.world_seed, self.valley_file.clone());
        // Straight from a war there is nothing to keep.
        let kept = self.mode.kept();
        let from = if kept { self.scene() as usize } else { 0 };
        let seed = match &bytes {
            Some(data) => archive::world_seed(data).ok_or_else(|| Error::new("Select a generated world save"))?,
            None => seed,
        };
        let snapshot = if kept { archive::capture(&mut self.world, self.player, self.time)? } else { archive::Bytes::new() };
        let previous = if from == 3 { &snapshot } else { &self.slots.groups[0].scenes[3] };
        if !previous.is_empty() && !old.1.as_os_str().is_empty() && path.as_ref() != Some(&old.1) { archive::store(&old.1, previous)?; }
        self.valley_file = path.unwrap_or_else(|| self.new_file(seed));
        self.options.world_seed = seed;
        if let Err(e) = self.load(3, bytes.as_ref(), 0, 0) {
            (self.options.world_seed, self.valley_file) = old;
            return Err(e);
        }
        if kept && from != 3 {
            let active = &mut self.slots.groups[self.slots.mode];
            active.last_scene = from as i32;
            active.scenes[from] = snapshot;
        }
        self.slots.groups[0].scenes[3] = archive::Bytes::new();
        self.slots.groups[0].last_scene = 3;
        self.slots.mode = 0;
        self.world.actions.flash(format!("Valley  {seed}"));
        Ok(())
    }
    pub fn switch_to(&mut self, scene: i32) { if scene != self.options.scene { self.change_world(self.slots.mode, scene); } }
    fn report(&mut self, result: Res, success: &str) { self.world.actions.flash(result.map_or_else(|e| e.0, |_| success.into())); }
    pub fn save(&mut self) {
        if !self.mode.kept() { self.world.actions.flash("A battlefield is put back, not saved"); return; }
        let result = archive::capture(&mut self.world, self.player, self.time).and_then(|data| archive::store(&self.file(), &data));
        self.report(result, "Landscape saved");
    }
    pub fn restore(&mut self) {
        if !self.mode.kept() { self.world.actions.flash("A battlefield is put back, not saved"); return; }
        let result = self.reload();
        self.report(result, "Landscape restored");
    }
    fn reload(&mut self) -> Res {
        let data = archive::load(&self.file())?;
        self.load(self.options.scene, Some(&data), 0, self.slots.mode)
    }
    /// The current drawable is authoritative, including during a live
    /// resize or the first frame after moving between displays.
    pub fn display(&mut self, width: i32, height: i32) -> bool {
        if width <= 0 || height <= 0 { return false; }
        let size = self.renderer.frame.size;
        if size.width == width && size.height == height { return true; }
        if self.renderer.configure(width, height, self.options.aa, self.options.display).is_err() {
            let fallback = DisplaySettings { render_scale: 70, ..self.options.display };
            if let Err(error) = self.renderer.configure(width, height, AA_OFF, fallback) {
                eprintln!("Cannot draw {width}x{height}. {error}");
                return false;
            }
            self.options.aa = AA_OFF;
            self.options.display = fallback;
            self.world.actions.flash("Low graphics memory. Reduced world resolution.");
        }
        let size = self.renderer.frame.size;
        eprintln!("Display {width}x{height} | world {}x{} | {} | UI {}%", size.world_width, size.world_height,
            AA_NAMES[self.options.aa as usize], self.options.display.zoom);
        true
    }
    pub fn update_view(&mut self, aa: i32, next: DisplaySettings) -> bool {
        let size = self.renderer.frame.size;
        if size.width != 0 && self.renderer.configure(size.width, size.height, aa, next).is_err() {
            self.world.actions.flash("Display setting unavailable at this window size");
            return false;
        }
        self.options.aa = aa;
        self.options.display = next;
        true
    }
    /// Looking down at the path from eye level, where a spade enters.
    fn digging_view(&self) -> Eye {
        let z = 3.45;
        let x = self.world.path(z);
        Eye::new(v3(x, self.world.height(x, z) + 1.58, z), 0., -1.02)
    }
    pub fn view_sun(&self, i: i32) -> Eye {
        match i % 3 { 0 => self.world.camera(0.), 1 => self.world.camera(0.481), _ => self.digging_view() }
    }
    pub fn view(&self, t: f32) -> Res<Eye> {
        let w = &self.world;
        let shot = self.options.shot.as_str();
        // A camera on the route, turned by `yaw` and optionally tilted.
        let at = |s: f32, yaw: f32, pitch: Option<f32>| {
            let mut eye = w.camera(s);
            eye.yaw += yaw;
            if let Some(p) = pitch { eye.pitch = p; }
            eye
        };
        if shot == "survey" {
            return Ok(match clamp((5. * t).round() as i32, 0, 5) {
                3 => at(1., PI, Some(0.16)),
                4 => at(0.76, 0., Some(-1.04)),
                5 => at(0.53, 0., Some(-1.47)),
                step => w.camera(step as f32 * 0.5),
            });
        }
        if (shot == "walk" && w.terrain.is_none()) || matches!(shot, "workshop" | "daypack" | "projects" | "shape" | "templates" | "logbook" | "handwork" | "title") { return Ok(w.camera(t)); }
        if w.body.practice || matches!(shot, "player" | "station" | "arrival" | "arm" | "armhit") { return Ok(self.player); }
        if shot == "macro" {
            let z = 3.41;
            let x = w.path(z);
            let mut eye = at(t, 0., Some(-0.93));
            eye.p = v3(x, w.height(x, z) + 0.55, z);
            return Ok(eye);
        }
        if w.terrain.is_some() {
            let mut e = w.spawn;
            match shot {
                "spin" => e.yaw += TAU * t,
                "ground" => e.pitch = -1.06,
                "walk" => {
                    let p = e.p.xz() + e.forward().xz() * (t * 2.9);
                    e.p = up(p, w.floor(p) + 1.58);
                }
                _ => {}
            }
            return Ok(e);
        }
        Ok(match shot {
            "ground" => at(0.92, 0., Some(-1.06)),
            "back" => at(1., PI, Some(0.16)),
            "side" => at(0.85, 1.35, None),
            "spin" => at(0.6, TAU * t, None),
            _ => fail!("Unknown shot {shot}"),
        })
    }
    /// Advance the staged scene by `dt` and return its camera at `t`.
    /// Drive the same shovel or mower in capture and frame-time trials.
    pub fn tool_trial(w:&mut World,shot:&str,t:f32,step:f64)->Res<Eye> {
        match shot {
            "mow" | "mowside" => {
                let f = smooth(0.085, 0.708, t);
                let operator_eye = w.grass_camera(f);
                w.meadow.mower.equipped = t < 0.761;
                w.meadow.mower.powered = (0.063..0.735).contains(&t);
                w.step(operator_eye, step);
                if shot == "mowside" {
                    let mut observer = Eye::at(operator_eye.p + v3(1.73, -0.35, -0.78));
                    observer.look_at(w.meadow.mower.pose.center + Y * 0.208);
                    return Ok(observer);
                }
                let mut e = w.grass_camera(f - 0.94 * smooth(0.757, 0.981, t));
                e.pitch += 0.327 * smooth(0.821, 1., t);
                Ok(e)
            }
            "dig" | "cut" | "pile" => {
                let z=3.45;
                let x=w.path(z);
                let site=Eye::new(v3(x,w.height(x,z)+1.58,z),0.,-1.02);
                let mut e = site;
                let (a, b) = (smooth(0.328, 0.472, t), smooth(0.699, 0.86, t));
                e.yaw = 0.54 * a - 0.26 * b;
                e.pitch += 0.115 * a - 0.31 * b;
                let shovel = &mut w.tool;
                shovel.equipped = shot != "dig" || t < 0.862;
                if t >= 0.08 && shovel.strokes == 0 { shovel.start(&mut w.bed, e); }
                shovel.tipping = (0.478..0.702).contains(&t);
                if shot != "dig" {
                    shovel.start(&mut w.bed, site);
                    for i in 0..288 {
                        e.yaw = if i < 92 { 0. } else { 0.54 };
                        e.pitch = -1.02;
                        shovel.tipping = shot == "pile" && (98..214).contains(&i);
                        shovel.advance(&mut w.bed, e, 1. / 60.);
                    }
                    e.yaw = if shot == "cut" { 0. } else { 0.27 };
                    e.pitch = -1.14;
                    shovel.equipped = false;
                    shovel.tipping = false;
                }
                w.step(e, step);
                Ok(e)
            }
            _ => fail!("Unknown tool trial"),
        }
    }
    pub fn animate(&mut self, t: f32, dt: f32) -> Res<Eye> {
        let eye = self.act(t, dt)?;
        if let Some([depth, reach, turn]) = self.options.open {
            self.world.look = crate::opened::Opened::ahead(&self.world, eye, depth, reach, turn.to_radians());
            self.world.step(eye, 0.);
        }
        Ok(eye)
    }
    fn act(&mut self, t: f32, dt: f32) -> Res<Eye> {
        let shot = self.options.shot.as_str();
        let step = dt as f64;
        if Exhibit::has(shot) { return self.exhibit.animate(&mut self.world, shot, t, dt); }
        match shot {
            "handwork" => {
                let w = &mut *self.world;
                if !w.body.active {
                    FieldRun::new(w).start()?;
                    w.body.start(self.player,false);
                    let pair = w.survival.inv.of(Item::Stone);
                    if !crate::handcraft::Carving::start(w,pair[0].id,pair[1].id,Form::Axe) { fail!("Cannot carve stone"); }
                    w.carving.elapsed = 0.72 + 1.47 * saturate(t);
                    w.actions.notice = 0.;
                }
                w.step(self.player,step);
                Ok(w.carving.view(self.player))
            }
            "idle" => {
                self.walker.advance(&mut self.world, &mut self.player, V2::ZERO, false, false, dt);
                self.world.step(self.player, step);
                Ok(self.player)
            }
            "breach" => { self.world.step(self.player, step); Ok(self.player) }
            "mow" | "mowside" | "dig" | "cut" | "pile" => Self::tool_trial(&mut self.world,shot,t,step),
            _ => {
                let e = self.view(t)?;
                self.world.step(e, step);
                Ok(e)
            }
        }
    }
    pub fn stats(&self) -> Res {
        let columns: [(&str, fn(&FrameTime) -> f64); 3] = [("CPU", |t| t.cpu), ("GPU", |t| t.gpu), ("Wall", |t| t.wall)];
        for (name, column) in columns {
            if self.times.is_empty() { break; }
            let mut a: Vec<f64> = self.times.iter().map(column).collect();
            a.sort_unstable_by(f64::total_cmp);
            let p = |f: f64| a[(a.len() - 1).min((f * a.len() as f64) as usize)];
            eprintln!("{name:<12}   median {:6.2}  p95 {:6.2}  p99 {:6.2}  max {:7.2}  mean {:6.2} ms",
                p(0.5), p(0.95), p(0.99), a[a.len() - 1], a.iter().sum::<f64>() / a.len() as f64);
        }
        if !self.options.report.is_empty() {
            let mut out = String::from("cpu_ms,gpu_ms,wall_ms\n");
            for t in &self.times { out += &format!("{:.4},{:.4},{:.4}\n", t.cpu, t.gpu, t.wall); }
            if std::fs::write(&self.options.report, out).is_err() { fail!("Report write failed"); }
        }
        Ok(())
    }
    /// Open the panel that a still of the interface shows.
    fn stage_panel(&mut self, t: f32) -> Res {
        let shot = self.options.shot.as_str();
        let (ui, w) = (&mut self.ui, &mut *self.world);
        if shot == "title" && ui.title.is_none() { self.first_screen(); return Ok(()); }
        match shot {
            "station" if !ui.open => {
                if !crate::joinery::nearby(w,self.player) { fail!("Resume a save near a crafting bench"); }
                ui.show(w,-1);
                ui.at_bench(w);
                w.actions.notice = 0.;
            }
            "logbook" if !ui.open => {
                if crate::logbook::current(w).is_none() { w.survival.inv.put(crate::logbook::initial()); }
                ui.show(w, -1);
                ui.read_book(w);
                ui.hands.leaf = (saturate(t) * 5.).round() as usize;
            }
            "templates" | "daypack" | "projects" | "shape" if !ui.open => {
                FieldRun::new(w).start()?;
                w.actions.notice = 0.;
                ui.show(w, -1);
                let Some(stone) = w.survival.inv.find(Item::Stone).map(|a| a.id) else { fail!("No stone gathered") };
                ui.select(w, stone, false, false);
                if shot == "shape" { let a = ui.selected(w); ui.new_work(w, a); }
                if shot == "templates" {
                    let pair = w.survival.inv.of(Item::Stone);
                    ui.pair_in_hand(w, &pair[0], &pair[1]);
                }
                ui.projects = shot == "projects";
            }
            "workshop" if !ui.open => show_hatchet(ui, w)?,
            "pack" => ui.show(w, -1),
            "craft" => {
                ui.show(w, -1);
                ui.bench.key = "field.hatchet@1".into();
                ui.library(w);
            }
            "specimen" | "select" | "inspectbow" | "store" => {
                ui.show(w, if shot == "store" { 0 } else { -1 });
                let kind = match shot { "select" | "store" => Item::Stick, "inspectbow" => Item::Bow, _ => Item::Axe };
                if let Some(id) = w.survival.inv.find(kind).map(|a| a.id) { ui.select(w, id, false, true); }
                ui.rotation = -0.75 + t * TAU;
                if shot == "select" { ui.pair_branch(w); }
            }
            "notes" => ui.notes = true,
            _ => {}
        }
        Ok(())
    }
    /// Render the requested stills, film or benchmark without a window.
    pub fn capture(&mut self) -> Res {
        let frames = if self.options.benchmark != 0 { self.options.benchmark } else { max(1, self.options.frames) };
        let bench = self.options.benchmark > 0;
        let target = self.renderer.texture(self.options.width, self.options.height, Renderer::PIXEL, !bench)?;
        let mut stream: Option<Box<dyn Write>> = match self.options.raw.as_str() {
            "" => None,
            _ if bench => None,
            "-" => Some(Box::new(std::io::stdout().lock())),
            path => Some(Box::new(std::fs::File::create(path).map_err(|_| Error::new("Cannot open BGRA output"))?)),
        };
        let initial = self.time;
        let mut pixels = Vec::new();
        let mut exposure = Exposure::default();
        for i in if bench { -30 } else { 0 }..frames {
            autoreleasepool(|_| -> Res {
                let mut start = seconds();
                let at = max(i, 0);
                let t = blend(self.options.start, self.options.end, at as f32 / max(1, frames - 1) as f32);
                self.time = initial + at as f32 / self.options.fps as f32;
                let sunlight = self.options.shot == "sunlight";
                if sunlight {
                    const LIGHTS: [V3; 6] = [v3(-0.79, 0.66, 0.28), v3(-0.48, 0.93, -0.52), v3(0.71, 0.879, 0.367),
                        v3(-0.59, 0.827, -0.133), v3(-0.84, 0.71, -0.57), v3(0.11, 0.78, -0.85)];
                    self.world.sun = unit(LIGHTS[(at / 3 % 6) as usize]);
                }
                let looks = self.options.shot == "looks";
                if looks { self.renderer.look = at / 3 % 4; self.time = 0.; }
                let still = i < 0 || (i == 0 && (!self.options.resume.is_empty() || self.options.shot == "breach"));
                let moments = if still || bench || frames == 1 { 1 } else { self.exhibit.shutter(self.options.blur) };
                exposure.open();
                for _ in 1..moments {
                    // The shutter is open all the time from one frame to the next.
                    let eye = self.animate(t, 1. / (self.options.fps * moments) as f32)?;
                    let cmd = self.renderer.render(&self.world, eye, self.time, &target, self.options.hud.then_some(&self.ui))?;
                    cmd.commit();
                    finish(&cmd)?;
                    self.renderer.read_into(&target, &mut pixels);
                    exposure.gather(&pixels);
                }
                let eye = if sunlight || looks { self.view_sun(at) }
                    else { self.animate(t, if still { 0. } else { 1. / (self.options.fps * moments) as f32 })? };
                if i == frames - 1 && !self.options.save.is_empty() {
                    if !self.mode.kept() { fail!("A battlefield is put back, not saved"); }
                    archive::store(Path::new(&self.options.save), &archive::capture(&mut self.world, eye, self.time)?)?;
                }
                self.ui.locked = self.options.shot != "arrival";
                self.stage_panel(t)?;
                if frames == 1 && !bench && self.renderer.temporal() {
                    for _ in 0..9 {
                        let preview = self.renderer.render(&self.world, eye, self.time, &target, None)?;
                        preview.commit();
                        finish(&preview)?;
                    }
                }
                if frames == 1 { start = seconds(); }
                let cmd = self.renderer.render(&self.world, eye, self.time, &target, self.options.hud.then_some(&self.ui))?;
                cmd.commit();
                let encoded = seconds();
                finish(&cmd)?;
                let ready = seconds();
                if i < 0 { return Ok(()); }
                self.times.push(FrameTime { cpu: (encoded - start) * 1000., gpu: (cmd.GPUEndTime() - cmd.GPUStartTime()) * 1000., wall: (ready - start) * 1000. });
                if moments > 1 {
                    self.renderer.read_into(&target, &mut pixels);
                    exposure.gather(&pixels);
                    exposure.develop(&mut pixels);
                }
                if !bench && !self.options.output.is_empty() {
                    let name = if frames > 1 { format!("{}-{i:03}.png", self.options.output) } else { self.options.output.clone() };
                    if moments > 1 { std::fs::write(&name, Renderer::encode_png(pixels.clone(), self.options.width as usize, self.options.height as usize)?)?; }
                    else { self.renderer.png(&target, &name)?; }
                }
                if let Some(out) = &mut stream {
                    if moments == 1 { self.renderer.read_into(&target, &mut pixels); }
                    out.write_all(&pixels).map_err(|_| Error::new("BGRA write failed"))?;
                }
                Ok(())
            })?;
        }
        if let Some(mut out) = stream { out.flush().map_err(|_| Error::new("BGRA write failed"))?; }
        self.describe();
        self.stats()
    }
    /// Measured quantities that the captured actions left behind.
    fn describe(&self) {
        let w = &*self.world;
        let forest = &w.forest;
        if forest.cuts != 0 || !forest.debris.chips.is_empty() {
            let fall = &forest.landing;
            let (mut stone, mut timber, mut leaves, mut minerals, mut mineral_mass) = (0, 0, 0, 0, 0i64);
            for part in &forest.debris.chips {
                if part.mineral { minerals += part.atoms.len(); mineral_mass += part.milligrams as i64; }
                else if part.foliage { leaves += 1; }
                else if part.crushed { stone += part.atoms.len(); }
                else { timber += part.atoms.len(); }
            }
            eprintln!("Wood atoms | {timber} edge, {stone} impact | {} fragments, {leaves} leaf fragments | {:.2} J peak stone at {:.3} {:.3} {:.3} | {:.2} J peak earth, {:.4} L displaced | {} moving timber",
                forest.debris.chips.len(), fall.peak_stone, fall.point.x, fall.point.y, fall.point.z, fall.peak_earth,
                fall.displaced as f64 / LITRE as f64, forest.active);
            eprintln!("Branch breaks {} | failed bonds {} | {:.3} MPa peak nominal demand before fracture | {minerals} mineral cells, {:.3} g | edge loss {:.3} g",
                fall.branch_breaks, fall.branch_bonds, fall.peak_strain * Bend::PINE * 0.000001, mineral_mass as f64 * 0.001,
                w.actions.edge.loss as f64 * 0.001);
        }
        let grass = &w.meadow;
        if grass.cuts != 0 {
            eprintln!("{} stems, {} cuts, {} airborne, {} landed, {:.2} g removed", grass.stems.len(), grass.cuts, grass.airborne.len(),
                grass.settled.len(), (grass.total() - grass.standing()) as f64 * 1e-6);
        }
        let tool = &w.tool;
        if tool.strokes != 0 {
            eprintln!("{} strokes | {:.3} kg on blade | {} airborne | {:.3} kg across boundary | {} active cells", tool.strokes, tool.load.kg(),
                tool.parcels.len(), tool.escaped.kg(), w.bed.active.len());
        }
    }
}
/// Light that falls on a film while the shutter is open. Pictures add up as
/// light does, not as the numbers that encode it.
#[derive(Default)]
struct Exposure { sum: Vec<f32>, count: u32, light: Vec<f32> }
impl Exposure {
    fn open(&mut self) {
        if self.light.is_empty() { self.light = (0..256).map(|i| { let v = i as f32 / 255.; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }).collect(); }
        self.count = 0;
    }
    fn gather(&mut self, pixels: &[u8]) {
        if self.count == 0 { self.sum.clear(); self.sum.resize(pixels.len(), 0.); }
        self.count += 1;
        let light: &[f32; 256] = self.light[..].try_into().expect("a table of light");
        for (s, p) in self.sum.iter_mut().zip(pixels) { *s += light[*p as usize]; }
    }
    fn develop(&self, pixels: &mut [u8]) {
        let k = 1. / self.count.max(1) as f32;
        // Steps of the code by light, fine enough to find the nearest one.
        let code: Vec<u8> = (0..=4095).map(|i| { let v = (i as f32 / 4095.).powi(2); (255. * if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1. / 2.4) - 0.055 } + 0.5) as u8 }).collect();
        for (p, s) in pixels.iter_mut().zip(&self.sum) { *p = code[((s * k).sqrt() * 4095. + 0.5) as usize & 4095]; }
    }
}
/// Gather and prepare parts, then open the first hatchet recipe with them.
pub fn show_hatchet(ui: &mut Interface, w: &mut World) -> Res {
    let mut f = FieldRun::new(w);
    f.start()?;
    f.craft(Item::Stone, 1)?;
    f.craft(Item::Cord, 1)?;
    w.actions.notice = 0.;
    ui.show(w, -1);
    ui.bench.key = "field.hatchet@1".into();
    ui.follow(w, true);
    ui.bench.orbit.z = -0.55;
    ui.bench.refresh(w);
    Ok(())
}
fn shot_is(o: &Options, name: &str) -> bool { o.shot == name }
