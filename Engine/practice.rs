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
pub fn practice_start(w: &mut World, mode: usize) -> Res<Eye> { todo!() }

#[derive(Clone, Default)]
pub struct PlayGroup { pub last_scene: i32, pub scenes: [archive::Bytes; 4] }
/// Keep each landscape of each play mode in its own slot. Only inactive
/// worlds keep an archive. A failed load leaves the current slot selected.
#[derive(Clone, Default)]
pub struct PlaySlots { pub groups: [PlayGroup; PLAY_MODES.len()], pub mode: usize }
impl PlaySlots {
    /// `load(world, scene, saved bytes, practice mode to stage)` replaces the live world.
    pub fn select(&mut self, target: usize, scene: i32, world: &mut Box<World>, eye: Eye, time: f32,
                  load: impl FnOnce(&mut Box<World>, i32, &archive::Bytes, usize) -> Res) -> Res { todo!() }
    pub fn prefix(&self) -> String { match self.mode { 0 => "survival".into(), m => format!("practice-{}", PLAY_MODES[m].shot.unwrap()) } }
}
