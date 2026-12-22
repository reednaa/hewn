pub use crate::exhibit::*;
use crate::archive;
use crate::error::Res;

/// The Finder app can stage the same starting positions as the film on
/// demand. Powered equipment is confined to a separate sandbox.
#[derive(Clone, Copy, Debug)]
pub struct PlayMode { pub title: &'static str, pub shot: Option<&'static str>, pub hint: &'static str, pub powered_trial: bool }
impl PlayMode {
    pub fn workshop(&self) -> bool { self.shot == Some("workshop") }
    pub fn human(&self) -> bool { self.shot == Some("body") }
    pub fn arm(&self) -> bool { self.shot == Some("arm") }
}
const fn mode(title: &'static str, shot: &'static str, hint: &'static str) -> PlayMode { PlayMode { title, shot: Some(shot), hint, powered_trial: false } }
pub const PLAY_MODES: [PlayMode; 11] = [
    PlayMode { title: "Survival", shot: None, hint: "E to gather   /   I for inventory   /   H for field notes", powered_trial: false },
    mode("Fell a Pine", "practice", "Swing the axe and change your angle to reach the uncut wood."),
    mode("Chip a Boulder", "knap", "Hold Control to crouch, then click to swing the axe."),
    mode("Cut Wood with a Pick", "pickwood", "Click to strike the trunk with the pick."),
    mode("Break a Shelter Post", "ruin", "Swing at the corner post and watch the frame."),
    mode("Brush a Low Pine", "bough", "Walk under the bough to bend it. Click to shear leaves."),
    mode("Cut Meadow Grass", "grasscut", "Hold Control to crouch. Click to cut, then walk through the clippings."),
    PlayMode { title: "Mower Sandbox", shot: Some("mow"), hint: "Click to power the rotor. Walk with W and set blade height with J and K.", powered_trial: true },
    mode("Inventory and Crafting", "workshop", "Drag stone onto stone. Twist fibres, then drop wood onto the head."),
    mode("The Draw Hand", "arm", "J / K   Shot height     R   Incoming arrow     Hold click   Test draw"),
    mode("The Living Body", "body", "J / K   Aim     R   Incoming arrow     M   Anatomy     Q   Change view"),
];
pub fn practice_start(w: &mut World, mode: usize) -> Res<Eye> {
    let play = &PLAY_MODES[mode];
    if play.arm() || play.human() {
        let mut field = FieldRun::new(w);
        field.first_tools()?;
        field.equip(Item::Bow)?;
        let mut eye = w.camera(0.);
        eye.p.y = w.floor(eye.p.xz()) + 1.58;
        if play.human() {
            eye.pitch = 0.;
            w.body.start(eye, true);
        } else {
            w.arm.active = true;
            w.arm.view = eye;
            w.arm.pose = Forearm::position(eye, V3::ZERO, 0., 0.);
        }
        w.actions.notice = 0.;
        w.step(eye, 0.);
        return Ok(eye);
    }
    if play.workshop() {
        // Gather from the actual cove with the usual reach, aim and capacity checks.
        FieldRun::new(w).start()?;
        let eye = w.camera(0.);
        w.step(eye, 0.);
        return Ok(eye);
    }
    if play.powered_trial {
        let eye = w.grass_camera(0.);
        w.meadow.mower.equipped = true;
        w.step(eye, 1. / 60.);
        return Ok(eye);
    }
    let mut route = Exhibit::default();
    let shot = play.shot.unwrap();
    let eye = route.animate(w, shot, 0., 1. / 30.)?;
    Ok(if ImpactStudy::has(shot) { route.impact.player } else { eye })
}

#[derive(Clone, Default)]
pub struct PlayGroup { pub last_scene: i32, pub scenes: [archive::Bytes; 4] }
/// Keep each landscape of each play mode in its own slot. Only inactive
/// worlds keep an archive. A failed load leaves the current slot selected.
#[derive(Clone, Default)]
pub struct PlaySlots { pub groups: [PlayGroup; PLAY_MODES.len()], pub mode: usize }
impl PlaySlots {
    /// `load(world, scene, saved bytes, practice mode to stage)` replaces the live world.
    pub fn select(&mut self, target: usize, scene: i32, world: &mut Box<World>, eye: Eye, time: f32,
                  load: impl FnOnce(&mut Box<World>, i32, &archive::Bytes, usize) -> Res) -> Res {
        let from = if world.terrain.is_some() { 3 } else { world.scene };
        if target == self.mode && scene == from { return Ok(()); }
        let next = &self.groups[target].scenes[scene as usize];
        let snapshot = archive::capture(world, eye, time)?;
        load(world, scene, next, if scene == 0 && next.is_empty() { target } else { 0 })?;
        self.groups[target].scenes[scene as usize] = Vec::new();
        let old = &mut self.groups[self.mode];
        old.last_scene = from;
        old.scenes[from as usize] = snapshot;
        self.mode = target;
        Ok(())
    }
    pub fn prefix(&self) -> String { PLAY_MODES[self.mode].shot.map_or("survival".into(), |shot| format!("practice-{shot}")) }
}
