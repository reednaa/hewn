//! Going from one game to another. The peaceful world is set aside whole
//! while a war lasts, down to the hand on a wound and the foot in the air. A
//! battlefield is never set aside: it is put up again.
use crate::arena::Ground;
use crate::error::Res;
use crate::mode::{Mode, Start};
use crate::practice::PLAY_MODES;
use crate::renderer::seconds;
use crate::session::*;
use crate::title::Title;
use crate::world::*;

/// Every range lies in the same land, so that people can compare shots.
const RANGE_SEED: u64 = 20;

/// The world that waits, and where its player was in the middle of a step.
pub struct Parked { world: Box<World>, player: Eye, time: f32, walker: Walker }

/// Which landscape a world is: 3 for a generated valley.
fn scene_of(w: &World) -> i32 { if w.terrain.is_some() { 3 } else { w.scene } }

impl Session {
    pub(crate) fn stage_war(options: &Options, ground: Ground) -> Res<Staged> {
        let begin = seconds();
        let seed = if options.explicit_world { options.world_seed } else { RANGE_SEED };
        let mut world = Box::<World>::default();
        world.chosen = options.build;
        world.prepare_ground(seed, ground)?;
        if options.sun.y > 0. { world.sun = options.sun; }
        let player = world.camera(0.);
        world.party.start = Some(player);
        Ok(Staged { mode: Mode::War, world, player, walker: None, time: 0., scene: 3, seed, start: 0, destination: 0, begin })
    }
    pub fn begin(&mut self, start: Start) -> Res {
        match start {
            Start::Peace => self.make_peace(),
            Start::Continue => { let latest = self.latest()?; self.valley(0, Some(latest)) }
            Start::Range => self.enter_war(Ground::Range),
        }
    }
    /// The world in play stays there when this fails.
    pub fn enter_war(&mut self, ground: Ground) -> Res {
        let next = Self::stage_war(&self.options, ground)?;
        Self::show(&mut self.renderer, &self.options, &next.world, &self.world)?;
        if self.mode.kept() {
            self.parked = Some(Parked { world: std::mem::take(&mut self.world), player: self.player, time: self.time, walker: self.walker });
        }
        self.adopt(next);
        self.world.actions.flash_for("Firing range   /   10, 25, 50, 100 and 200 metres", 5.);
        Ok(())
    }
    /// Bring back the world that was left, or grow it if it was never seen.
    pub fn make_peace(&mut self) -> Res {
        if self.mode != Mode::War { return Ok(()); }
        let mode = self.slots.mode;
        let Some(p) = self.parked.take() else { return self.grow(mode, self.slots.groups[mode].last_scene); };
        if let Err(e) = Self::show(&mut self.renderer, &self.options, &p.world, &self.world) {
            self.parked = Some(p);
            return Err(e);
        }
        let (scene, seed) = (scene_of(&p.world), self.options.world_seed);
        self.adopt(Staged { mode: Mode::Survival, world: p.world, player: p.player, walker: Some(p.walker), time: p.time, scene, seed, start: 0, destination: mode, begin: seconds() });
        Ok(())
    }
    /// Put a world in play without showing it, and hand back the one that was.
    fn stand_in(&mut self, p: Parked) -> Parked {
        use std::mem::replace;
        Parked { world: replace(&mut self.world, p.world), player: replace(&mut self.player, p.player),
            time: replace(&mut self.time, p.time), walker: replace(&mut self.walker, p.walker) }
    }
    /// Leave a war for another world than the one that waits. Until that is
    /// ready the war goes on, and what waits is neither lost nor shown.
    pub(crate) fn from_war(&mut self, go: impl FnOnce(&mut Self) -> Res) -> Res {
        let Some(p) = self.parked.take() else { return go(self); };
        let war = self.stand_in(p);
        self.mode = Mode::Survival;
        let gone = go(self);
        if gone.is_err() {
            let waits = self.stand_in(war);
            (self.parked, self.mode) = (Some(waits), Mode::War);
            Self::show(&mut self.renderer, &self.options, &self.world, &self.world)?;
        }
        gone
    }
    /// Leave a war for a landscape nobody has been to.
    pub(crate) fn grow(&mut self, mode: usize, scene: i32) -> Res {
        self.load(scene, None, if scene == 0 { mode } else { 0 }, mode)?;
        self.slots.mode = mode;
        if mode != 0 && scene == 0 { self.world.actions.flash_for(PLAY_MODES[mode].hint, 7.); }
        Ok(())
    }
    pub fn waiting(&self) -> bool { self.parked.is_some() }
    /// Is this the very world that waits?
    pub(crate) fn waits(&self, mode: usize, scene: i32) -> bool { mode == self.slots.mode && self.parked.as_ref().is_some_and(|p| scene_of(&p.world) == scene) }
    pub fn scene(&self) -> i32 { scene_of(&self.world) }
    /// Motors belong to the sandbox, whatever was left waiting there.
    pub fn powered(&self) -> bool { self.options.tools || (self.mode == Mode::Survival && PLAY_MODES[self.slots.mode].powered_trial) }
    pub fn first_screen(&mut self) {
        let pick = if self.mode == Mode::War { Start::Range } else { Start::Peace };
        self.ui.title = Some(Title { pick, saved: self.latest().is_ok() });
        self.ui.notes = true;
    }
}
